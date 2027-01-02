//! File di una sessione: schema_version 1, come SessionWriter in Sources/SignalCore.swift.
//! Intestazioni, nomi, tipi JSON e testi fissi restano identici a quelli dell'app attuale.

use crate::hrv::HrvWindow;
use crate::system::{os_version, Clock, CLOCK_SOURCE};
use jiff::tz::TimeZone;
use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

const HOUR_NS: i64 = 3_600_000_000_000;
const BLOCK: usize = 65_536;

#[derive(Clone, Copy)]
pub enum Stream {
    Ecg,
    Rr,
    Hr,
    Hrv,
    Events,
    Clock,
}

/// Nome e intestazione, nell'ordine di `Stream`.
pub(crate) const STREAMS: [(&str, &str); 6] = [
    ("ecg", "timestamp_unix_ns,timestamp_utc,polar_timestamp_ns,ecg_uv,ecg_mv,frame_received_unix_ns,connection_segment,timestamp_method"),
    ("rr", "timestamp_unix_ns,timestamp_utc,rr_raw_1_1024_s,rr_ms,hr_bpm,received_unix_ns,sensor_contact,screen_accepted,screen_reason,connection_segment,timestamp_method"),
    ("hr", "timestamp_unix_ns,timestamp_utc,hr_bpm,sensor_contact,connection_segment,timestamp_method"),
    ("hrv", "window_start_unix_ns,window_start_utc,window_end_unix_ns,window_duration_s,complete_window,rr_count,accepted_count,coverage_fraction,accepted_fraction,usable_heuristic,mean_rr_ms,hr_from_mean_rr_bpm,sdrr_ms,rmssd_rr_ms,pnn50_rr_pct,successive_pairs,sdnn_candidate_ms,rmssd_candidate_ms,pnn50_candidate_pct,candidate_pairs,nn_verified"),
    ("events", "timestamp_unix_ns,timestamp_utc,event,detail"),
    ("clock", "timestamp_unix_ns,timestamp_utc,wall_clock_unix_ns,uptime_ns,polar_frame_timestamp_ns,ecg_mapping_offset_ns,connection_segment"),
];

pub(crate) const ANNOTATIONS_HEADER: &str = "start_unix_ns,type,end_unix_ns,value,quality,segment";

/// Le anomalie scartate: stanno a parte, fuori dalle annotazioni.
pub(crate) const ANOMALIES_HEADER: &str = "start_unix_ns,type";

/// Ciò che la sessione sa del computer e della fascia.
#[derive(Clone)]
pub struct SessionInfo {
    pub device_id: String,
    pub app_version: String,
    pub operating_system: String,
    pub time_zone: String,
    pub utc_offset_s: i32,
    pub clock_anchor_unix_ns: i64,
    pub clock_anchor_uptime_ns: u64,
    pub monotonic_clock_source: &'static str,
    pub synthetic: bool,
}

impl SessionInfo {
    /// Dati veri di questo computer, letti all'avvio di una registrazione.
    pub fn current(device_id: String, clock: &Clock) -> Self {
        let zone = TimeZone::system();
        Self {
            device_id,
            app_version: env!("CARGO_PKG_VERSION").into(),
            operating_system: os_version(),
            // Sleep Guardian richiede il nome IANA del fuso; senza, rifiuta la sessione.
            time_zone: zone.iana_name().unwrap_or("Etc/Unknown").into(),
            utc_offset_s: zone.to_offset(jiff::Timestamp::now()).seconds(),
            clock_anchor_unix_ns: clock.anchor_unix_ns(),
            clock_anchor_uptime_ns: clock.anchor_uptime_ns(),
            monotonic_clock_source: CLOCK_SOURCE,
            synthetic: false,
        }
    }
}

pub fn number(value: Option<f64>) -> String {
    match value {
        Some(v) if v.is_finite() => format!("{v:.6}"),
        _ => String::new(),
    }
}

pub fn csv(value: &str) -> String {
    let text: String = value
        .chars()
        .filter(|&c| c >= ' ' || matches!(c, '\t' | '\n' | '\r'))
        .collect();
    format!("\"{}\"", text.replace('"', "\"\""))
}

/// Data ISO 8601 al millisecondo. Swift passa da un `Double` in secondi e arrotonda.
pub fn utc(ns: i64) -> String {
    let ms = (ns as f64 / 1e9 * 1000.0).round() as i64;
    jiff::Timestamp::from_millisecond(ms)
        .map(|t| format!("{t:.3}"))
        .unwrap_or_default()
}

/// Un'annotazione segnata durante la registrazione.
#[derive(Clone, Debug)]
pub struct Annotation {
    pub id: u32,
    pub start_ns: i64,
    pub name: String,
    pub segment: u32,
}

/// Scrittura atomica: un file temporaneo nella stessa cartella, poi il cambio di nome.
pub(crate) fn replace_file(directory: &Path, name: &str, content: &[u8]) -> io::Result<()> {
    let temporary = directory.join(format!(".{name}.tmp"));
    let mut file = File::create(&temporary)?;
    file.write_all(content)?;
    file.sync_all()?;
    fs::rename(temporary, directory.join(name))
}

/// Tra virgolette solo se serve.
fn bare(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) {
        csv(text)
    } else {
        text.into()
    }
}

/// Una riga di `annotations.csv`, senza a capo. Il testo è sempre tra virgolette, gli
/// altri campi solo se serve.
pub(crate) fn annotation_row(
    start_ns: i64,
    kind: &str,
    end_ns: Option<i64>,
    value: &str,
    quality: &str,
    segment: &str,
) -> String {
    let end = end_ns.map_or(String::new(), |ns| ns.to_string());
    let (kind, quality, segment) = (bare(kind), bare(quality), bare(segment));
    format!("{start_ns},{kind},{end},{},{quality},{segment}", csv(value))
}

/// Sostituisce `annotations.csv` con l'intestazione e `rows`; torna il contenuto scritto.
pub(crate) fn write_annotations(
    directory: &Path,
    rows: impl IntoIterator<Item = String>,
) -> io::Result<Vec<u8>> {
    let mut content = format!("{ANNOTATIONS_HEADER}\n");
    for row in rows {
        content += &row;
        content.push('\n');
    }
    replace_file(directory, "annotations.csv", content.as_bytes())?;
    Ok(content.into_bytes())
}

/// Sostituisce `anomalies.csv` con l'intestazione e le scartate; torna il contenuto scritto.
pub(crate) fn write_anomalies(
    directory: &Path,
    discarded: &[(String, i64)],
) -> io::Result<Vec<u8>> {
    let mut content = format!("{ANOMALIES_HEADER}\n");
    for (kind, start_ns) in discarded {
        content += &format!("{start_ns},{}\n", bare(kind));
    }
    replace_file(directory, "anomalies.csv", content.as_bytes())?;
    Ok(content.into_bytes())
}

/// Scrive a blocchi; in memoria restano solo le righe non ancora passate al sistema.
/// Ogni ora ha la sua serie completa di CSV con intestazione.
pub struct SessionWriter {
    directory: PathBuf,
    start_ns: i64,
    files: [Option<File>; 6],
    pending: [Vec<u8>; 6],
    hour: i64,
    closed: bool,
    metadata: Value,
}

impl SessionWriter {
    pub fn new(
        parent: &Path,
        start_ns: i64,
        device_name: &str,
        info: &SessionInfo,
    ) -> io::Result<Self> {
        let suffix = uuid::Uuid::new_v4().to_string()[..6].to_uppercase();
        let prefix = if info.synthetic { "SYNTHETIC-" } else { "" };
        let time = utc(start_ns).replace(':', "-");
        let directory = parent.join(format!("{prefix}PolarPAP-{time}-{suffix}"));
        fs::create_dir_all(&directory)?;
        let metadata = json!({
            "schema_version": 1, "app_version": info.app_version, "status": "recording", "synthetic": info.synthetic,
            "start_unix_ns": start_ns.to_string(), "device_name": device_name, "device_id": info.device_id,
            "time_zone": info.time_zone, "utc_offset_at_start_s": info.utc_offset_s,
            "mac_clock_unix_anchor_ns": info.clock_anchor_unix_ns.to_string(), "mac_clock_uptime_anchor_ns": info.clock_anchor_uptime_ns.to_string(),
            "monotonic_clock_source": info.monotonic_clock_source,
            "ecg_sample_rate_hz": 130, "ecg_timestamp_method": "sensor_relative_time_anchored_to_Mac_receipt_minimum_during_preview; fixed_BLE_latency_unknown",
            "rr_timestamp_method": "cumulative_RR_anchored_to_notification_receipt; estimated_not_absolute_sensor_beat_time",
            "hr_timestamp_method": "Mac_notification_receipt",
            "clock_accuracy": "No guaranteed absolute BLE latency; review clock CSV for drift. Mac and PAP clocks assumed equal by user; no automatic PAP synchronization.",
            "pap_clock_assumption": "Same displayed local time as Mac; CSV uses UTC, convert explicitly when importing PAP wall-clock data.",
            "hrv_window_seconds": 300, "hrv_screen": "RR 300..2000ms; contact not false; within 20 percent of median of up to 11 previous in-range RR after first 5; no interpolation; adjacent pairs never bridged across rejected beats/gaps",
            "hrv_usable_rule": "complete 300s window; >=90 percent RR-duration coverage; >=95 percent screen accepted; >=30 RR",
            "nn_verified": false, "purpose": "Personal recording and exploratory analysis; no diagnostic validation",
            "operating_system": info.operating_system,
        });
        let mut writer = Self {
            directory,
            start_ns,
            files: Default::default(),
            pending: Default::default(),
            hour: -1,
            closed: false,
            metadata,
        };
        writer.save_metadata()?;
        writer.rotate(start_ns)?;
        Ok(writer)
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    pub fn start_ns(&self) -> i64 {
        self.start_ns
    }

    fn save_metadata(&self) -> io::Result<()> {
        let content = serde_json::to_vec_pretty(&self.metadata)?;
        replace_file(&self.directory, "session.json", &content)
    }

    /// Riscrive `annotations.csv` per intero: note dal vivo, istanti senza fine.
    pub fn save_annotations(&self, annotations: &[Annotation]) -> io::Result<()> {
        let rows = annotations.iter().map(|a| {
            let segment = a.segment.to_string();
            annotation_row(a.start_ns, "manual", None, &a.name, "manual", &segment)
        });
        write_annotations(&self.directory, rows).map(drop)
    }

    fn rotate(&mut self, ns: i64) -> io::Result<()> {
        let target = self.hour.max(((ns - self.start_ns) / HOUR_NS).max(0));
        if target == self.hour {
            return Ok(());
        }
        self.flush(true)?;
        self.files = Default::default();
        self.hour = target;
        for (slot, (name, header)) in self.files.iter_mut().zip(STREAMS) {
            let path = self.directory.join(format!("{target:03}_{name}.csv"));
            // create_new: mai sovrascrivere un file esistente.
            let mut file = File::options().write(true).create_new(true).open(path)?;
            writeln!(file, "{header}")?;
            *slot = Some(file);
        }
        Ok(())
    }

    pub fn row(&mut self, stream: Stream, ns: i64, fields: &[&str]) -> io::Result<()> {
        let index = stream as usize;
        if self.closed || self.files[index].is_none() {
            return Err(io::Error::other("Recording file is closed"));
        }
        self.rotate(ns)?;
        let pending = &mut self.pending[index];
        pending.extend_from_slice(fields.join(",").as_bytes());
        pending.push(b'\n');
        if pending.len() > BLOCK {
            self.flush(false)?;
        }
        Ok(())
    }

    pub fn event(&mut self, ns: i64, name: &str, detail: &str) -> io::Result<()> {
        self.row(
            Stream::Events,
            ns,
            &[&ns.to_string(), &utc(ns), &csv(name), &csv(detail)],
        )
    }

    pub fn window(&mut self, w: &HrvWindow) -> io::Result<()> {
        let (r, s, usable) = (w.raw(), w.screened(), w.usable());
        let candidate = |v: Option<f64>| number(v.filter(|_| usable));
        let fields = [
            w.start_ns.to_string(),
            utc(w.start_ns),
            w.end_ns.to_string(),
            number(Some((w.end_ns - w.start_ns) as f64 / 1e9)),
            w.complete.to_string(),
            w.beats.len().to_string(),
            w.accepted().to_string(),
            number(Some(w.coverage())),
            number(Some(w.accepted_fraction())),
            usable.to_string(),
            number(r.mean),
            number(r.mean.filter(|&m| m > 0.0).map(|m| 60000.0 / m)),
            number(r.sd),
            number(r.rmssd),
            number(r.pnn50),
            r.pairs.to_string(),
            candidate(s.sd),
            candidate(s.rmssd),
            candidate(s.pnn50),
            s.pairs.to_string(),
            "false".to_string(),
        ];
        let fields: Vec<&str> = fields.iter().map(String::as_str).collect();
        self.row(Stream::Hrv, self.start_ns.max(w.end_ns - 1), &fields)
    }

    /// Passa al sistema le righe in attesa; con `sync` le porta anche su disco.
    pub fn flush(&mut self, sync: bool) -> io::Result<()> {
        for (file, pending) in self.files.iter_mut().zip(&mut self.pending) {
            if let Some(file) = file {
                file.write_all(pending)?;
                pending.clear();
                if sync {
                    file.sync_all()?;
                }
            }
        }
        Ok(())
    }

    pub fn finish(&mut self, end_ns: i64, status: &str) -> io::Result<()> {
        if self.closed {
            return Ok(());
        }
        self.flush(true)?;
        self.files = Default::default();
        self.closed = true;
        self.metadata["status"] = status.into();
        self.metadata["end_unix_ns"] = end_ns.to_string().into();
        self.save_metadata()
    }
}
