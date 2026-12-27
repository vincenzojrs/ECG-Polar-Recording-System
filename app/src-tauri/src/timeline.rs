//! Orari di campioni e battiti e filtro R-R, come in Sources/SignalCore.swift.

use crate::signal::EcgFrame;

#[derive(Default)]
pub struct EcgTimeline {
    previous_sensor: Option<i64>,
    offset_ns: Option<i64>,
    calibration_frames: u32,
}

pub struct EcgMapping {
    pub sensor: Vec<i64>,
    pub unix: Vec<i64>,
    pub issue: Option<&'static str>,
}

impl EcgTimeline {
    pub fn previous_sensor(&self) -> Option<i64> {
        self.previous_sensor
    }

    pub fn offset_ns(&self) -> Option<i64> {
        self.offset_ns
    }

    pub fn calibration_frames(&self) -> u32 {
        self.calibration_frames
    }

    pub fn map(&mut self, frame: &EcgFrame, receipt_ns: i64, frozen: bool) -> EcgMapping {
        let n = frame.microvolts.len();
        let nominal = 1e9 / 130.0;
        let (mut dt, mut issue) = (nominal, None);
        if let Some(previous) = self.previous_sensor {
            let span = frame.last_sensor_ns - previous;
            let expected = nominal * n as f64;
            if span <= 0 {
                issue = Some("sensor_clock_reset");
                self.offset_ns = None;
            } else if (span as f64 - expected).abs() < expected * 0.20 {
                dt = span as f64 / n as f64;
            } else {
                issue = Some("ecg_gap_or_clock_discontinuity");
            }
        }
        // In anteprima si tiene il ritardo di arrivo più basso; in registrazione è fermo.
        let candidate = receipt_ns - frame.last_sensor_ns;
        let offset = match self.offset_ns {
            Some(offset) if frozen => offset,
            Some(offset) => offset.min(candidate),
            None => candidate,
        };
        self.offset_ns = Some(offset);
        self.previous_sensor = Some(frame.last_sensor_ns);
        self.calibration_frames += 1;
        let sensor: Vec<i64> = (0..n)
            .map(|i| frame.last_sensor_ns - ((n - 1 - i) as f64 * dt).round() as i64)
            .collect();
        let unix = sensor.iter().map(|s| s + offset).collect();
        EcgMapping {
            sensor,
            unix,
            issue,
        }
    }
}

#[derive(Default)]
pub struct RrScreen {
    history: Vec<f64>,
}

impl RrScreen {
    /// Euristica trasparente: non riconosce battiti ectopici e non cambia il dato grezzo.
    pub fn classify(&mut self, raw: u16, contact: Option<bool>) -> (bool, &'static str) {
        let ms = f64::from(raw) * 1000.0 / 1024.0;
        if contact == Some(false) {
            return (false, "no_sensor_contact");
        }
        if !(300.0..=2000.0).contains(&ms) {
            return (false, "outside_300_2000ms");
        }
        let mut sorted = self.history.clone();
        sorted.sort_by(f64::total_cmp);
        let median = sorted.get(sorted.len() / 2).copied().unwrap_or(ms);
        let ok = self.history.len() < 5 || (ms - median).abs() <= 0.2 * median;
        self.history.push(ms);
        if self.history.len() > 11 {
            self.history.remove(0);
        }
        let reason = if ok {
            "candidate_only_not_verified_NN"
        } else {
            "over_20pct_recent_median"
        };
        (ok, reason)
    }
}

#[derive(Default)]
pub struct RrTimeline {
    last_beat_ns: Option<i64>,
    last_receipt_ns: Option<i64>,
}

impl RrTimeline {
    /// Orari stimati dei battiti e se è stato necessario riancorarli all'arrivo.
    pub fn map(&mut self, raw: &[u16], received_ns: i64) -> (Vec<i64>, bool) {
        if raw.is_empty() {
            return (Vec::new(), false);
        }
        let durations: Vec<i64> = raw
            .iter()
            .map(|&v| (f64::from(v) * 1e9 / 1024.0).round() as i64)
            .collect();
        let total: i64 = durations.iter().sum();
        let (mut newest, mut reanchored) = (received_ns, false);
        if let (Some(previous), Some(receipt)) = (self.last_beat_ns, self.last_receipt_ns) {
            let candidate = previous + total;
            if received_ns > receipt
                && received_ns - receipt < 3_000_000_000
                && (candidate - received_ns).abs() <= 1_500_000_000
            {
                newest = candidate;
            } else {
                reanchored = true;
            }
        }
        let mut t = newest - total;
        let times = durations
            .iter()
            .map(|d| {
                t += d;
                t
            })
            .collect();
        (self.last_beat_ns, self.last_receipt_ns) = (Some(newest), Some(received_ns));
        (times, reanchored)
    }
}
