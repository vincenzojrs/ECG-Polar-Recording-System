//! Variabilità R-R e finestre di cinque minuti, come in Sources/SignalCore.swift.

const WINDOW_NS: i64 = 300_000_000_000;

#[derive(Clone, Copy)]
pub struct Beat {
    pub ns: i64,
    pub raw: u16,
    pub accepted: bool,
    pub segment: u32,
}

impl Beat {
    pub fn ms(&self) -> f64 {
        f64::from(self.raw) * 1000.0 / 1024.0
    }
}

pub struct Variability {
    pub mean: Option<f64>,
    pub sd: Option<f64>,
    pub rmssd: Option<f64>,
    pub pnn50: Option<f64>,
    pub pairs: usize,
}

impl Variability {
    pub fn compute(beats: &[Beat], screened: bool) -> Self {
        let used: Vec<f64> = beats
            .iter()
            .filter(|b| !screened || b.accepted)
            .map(Beat::ms)
            .collect();
        if used.is_empty() {
            return Self {
                mean: None,
                sd: None,
                rmssd: None,
                pnn50: None,
                pairs: 0,
            };
        }
        let mean = used.iter().fold(0.0, |a, v| a + v) / used.len() as f64;
        let sd = (used.len() > 1).then(|| {
            let squares = used.iter().fold(0.0, |a, v| a + (v - mean) * (v - mean));
            (squares / (used.len() - 1) as f64).sqrt()
        });
        let diffs: Vec<f64> = beats
            .windows(2)
            .filter(|pair| {
                let (a, b) = (&pair[0], &pair[1]);
                // Mai coppie successive attraverso una perdita o una riconnessione.
                a.segment == b.segment
                    && (!screened || a.accepted && b.accepted)
                    && ((b.ns - a.ns) as f64 / 1e6 - b.ms()).abs() < f64::max(25.0, b.ms() * 0.05)
            })
            .map(|pair| pair[1].ms() - pair[0].ms())
            .collect();
        let count = diffs.len() as f64;
        Self {
            mean: Some(mean),
            sd,
            rmssd: (!diffs.is_empty())
                .then(|| (diffs.iter().fold(0.0, |a, d| a + d * d) / count).sqrt()),
            pnn50: (!diffs.is_empty())
                .then(|| 100.0 * diffs.iter().filter(|d| d.abs() > 50.0).count() as f64 / count),
            pairs: diffs.len(),
        }
    }
}

pub struct HrvWindow {
    pub start_ns: i64,
    pub end_ns: i64,
    pub beats: Vec<Beat>,
    pub complete: bool,
}

impl HrvWindow {
    pub fn coverage(&self) -> f64 {
        let ms = self.beats.iter().fold(0.0, |a, b| a + b.ms());
        f64::min(1.0, ms / ((self.end_ns - self.start_ns) as f64 / 1e6))
    }

    pub fn accepted(&self) -> usize {
        self.beats.iter().filter(|b| b.accepted).count()
    }

    pub fn accepted_fraction(&self) -> f64 {
        if self.beats.is_empty() {
            0.0
        } else {
            self.accepted() as f64 / self.beats.len() as f64
        }
    }

    pub fn usable(&self) -> bool {
        self.complete
            && self.coverage() >= 0.90
            && self.accepted_fraction() >= 0.95
            && self.beats.len() >= 30
    }

    pub fn raw(&self) -> Variability {
        Variability::compute(&self.beats, false)
    }

    pub fn screened(&self) -> Variability {
        Variability::compute(&self.beats, true)
    }
}

pub struct WindowAccumulator {
    start_ns: i64,
    beats: Vec<Beat>,
}

impl WindowAccumulator {
    pub fn new(start_ns: i64) -> Self {
        Self {
            start_ns,
            beats: Vec::new(),
        }
    }

    pub fn start_ns(&self) -> i64 {
        self.start_ns
    }

    pub fn len(&self) -> usize {
        self.beats.len()
    }

    pub fn is_empty(&self) -> bool {
        self.beats.is_empty()
    }

    pub fn advance(&mut self, ns: i64) -> Vec<HrvWindow> {
        let mut out = Vec::new();
        while ns >= self.start_ns + WINDOW_NS {
            out.push(HrvWindow {
                start_ns: self.start_ns,
                end_ns: self.start_ns + WINDOW_NS,
                beats: std::mem::take(&mut self.beats),
                complete: true,
            });
            self.start_ns += WINDOW_NS;
        }
        out
    }

    pub fn append(&mut self, beat: Beat) -> Vec<HrvWindow> {
        let out = self.advance(beat.ns);
        if beat.ns >= self.start_ns {
            self.beats.push(beat);
        }
        out
    }

    pub fn partial(&self, end_ns: i64) -> Option<HrvWindow> {
        (end_ns > self.start_ns && !self.beats.is_empty()).then(|| HrvWindow {
            start_ns: self.start_ns,
            end_ns,
            beats: self.beats.clone(),
            complete: false,
        })
    }
}
