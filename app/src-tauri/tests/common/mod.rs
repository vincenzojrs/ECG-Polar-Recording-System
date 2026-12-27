//! Cartelle e dati sintetici per i test.
#![allow(dead_code)]

use polarpap::session::SessionInfo;
use std::fs;
use std::path::{Path, PathBuf};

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
