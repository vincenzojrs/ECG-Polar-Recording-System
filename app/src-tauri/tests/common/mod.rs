//! Cartelle e dati sintetici per i test.
#![allow(dead_code)]

use polarpap::session::{utc, SessionInfo, SessionWriter, Stream};
use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

pub const SECOND: i64 = 1_000_000_000;
pub const START: i64 = 1_790_000_000 * SECOND;

pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new() -> Self {
        let path = std::env::temp_dir().join(format!("polarpap-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn info() -> SessionInfo {
    SessionInfo {
        device_id: "synthetic".into(),
        app_version: "2.0.0".into(),
        operating_system: "test".into(),
        time_zone: "Europe/Rome".into(),
        utc_offset_s: 3600,
        clock_anchor_unix_ns: 1_790_000_000_000_000_000,
        clock_anchor_uptime_ns: 5_000_000_000_000,
        monotonic_clock_source: polarpap::system::CLOCK_SOURCE,
        synthetic: true,
    }
}

pub fn read(folder: &Path, name: &str) -> String {
    fs::read_to_string(folder.join(name)).unwrap()
}

pub fn json(folder: &Path) -> serde_json::Value {
    serde_json::from_str(&read(folder, "session.json")).unwrap()
}

/// Dieci minuti di battito ed ECG.
pub fn session(parent: &Path, start: i64) -> PathBuf {
    let mut w = SessionWriter::new(parent, start, "Polar H10 finta", &info()).unwrap();
    w.event(start, "recording_started", "prova").unwrap();
    for s in 0..600 {
        let ns = start + s * SECOND;
        let at = ns.to_string();
        let mv = format!("0.{}", s % 7);
        let fields = [&at, &utc(ns), "0", "0", &mv, "0", "1", "prova"];
        w.row(Stream::Ecg, ns, &fields).unwrap();
        let fields = [&at, &utc(ns), "60", "true", "1", "prova"];
        w.row(Stream::Hr, ns, &fields).unwrap();
    }
    w.finish(start + 600 * SECOND, "completed").unwrap();
    w.directory().to_path_buf()
}

/// Le voci sono `(nome nell'archivio, contenuto)`.
pub fn archive(path: &Path, entries: &[(String, Vec<u8>)]) -> PathBuf {
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    for (name, data) in entries {
        zip.start_file(name.as_str(), SimpleFileOptions::default())
            .unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
    path.to_path_buf()
}

/// I file di `folder`, sotto `prefix`.
pub fn entries(folder: &Path, prefix: &str) -> Vec<(String, Vec<u8>)> {
    fs::read_dir(folder)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            (format!("{prefix}{name}"), fs::read(entry.path()).unwrap())
        })
        .collect()
}

/// Corrompe l'ultimo byte dei dati compressi di `target` lasciando intatta la directory centrale.
pub fn corrupt_entry_payload(bytes: &mut [u8], target: &str) {
    for i in 0..bytes.len().saturating_sub(30) {
        if &bytes[i..i + 4] == b"PK\x03\x04" {
            let compressed = u32::from_le_bytes(bytes[i + 18..i + 22].try_into().unwrap()) as usize;
            let name_len = u16::from_le_bytes(bytes[i + 26..i + 28].try_into().unwrap()) as usize;
            let extra_len = u16::from_le_bytes(bytes[i + 28..i + 30].try_into().unwrap()) as usize;
            let name_start = i + 30;
            if &bytes[name_start..name_start + name_len] == target.as_bytes() {
                assert!(compressed > 10);
                let data_start = name_start + name_len + extra_len;
                bytes[data_start + compressed - 1] ^= 0xff;
                return;
            }
        }
    }
    panic!("voce {target} non trovata nello ZIP");
}
