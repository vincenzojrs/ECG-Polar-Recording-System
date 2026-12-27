//! Il motore contro i file prodotti dal codice dell'app Swift (Tests/golden.command).
#![cfg(target_os = "macos")]

mod common;

use common::{info, json, read, TempDir};
use polarpap::recorder::Recorder;
use polarpap::session::utc;
use polarpap::signal::{EcgFrame, HrPacket};
use std::path::{Path, PathBuf};
use std::process::Command;

const ANCHOR: i64 = 1_790_000_000_123_456_789;
const UPTIME: u64 = 5_000_000_000_000;

fn repo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn replay(recorder: &mut Recorder, parent: &Path) -> PathBuf {
    let mut info = info();
    info.time_zone = "UTC".into();
    info.clock_anchor_unix_ns = ANCHOR;
    info.clock_anchor_uptime_ns = UPTIME;
    info.synthetic = false;
    let packets = std::fs::read_to_string(repo("Tests/golden/packets.txt")).unwrap();
    let (mut next_tick, mut offset, mut folder) = (200_i64, 0_i64, None);
    for line in packets.lines() {
        let mut parts = line.splitn(3, ' ');
        let ms: i64 = parts.next().unwrap().parse().unwrap();
        let verb = parts.next().unwrap();
        let argument = parts.next().unwrap_or("");
        let at = |ms: i64| ANCHOR + ms * 1_000_000;
        let uptime = |ms: i64| UPTIME + ms as u64 * 1_000_000;
        while next_tick <= ms {
            let now = at(next_tick);
            recorder.tick(now, now + offset, uptime(next_tick));
            next_tick += 200;
        }
        let now = at(ms);
        match verb {
            "connect" => recorder.connected(now, "SYNTHETIC H10"),
            "ecg" => recorder.ecg(now, &EcgFrame::decode(&hex(argument)).unwrap()),
            "hr" => recorder.hr(now, &HrPacket::decode(&hex(argument)).unwrap()),
            "firmware" => recorder.firmware(now, &argument.replace("\\0", "\0")),
            "start" => {
                let started = recorder.start(now, now + offset, uptime(ms), parent, &info);
                folder = Some(started.unwrap());
            }
            "wall" => offset = argument.parse::<i64>().unwrap() * 1_000_000,
            "disconnect" => recorder.disconnected(now, argument),
            "stop" => recorder.stop(now).unwrap(),
            _ => panic!("azione sconosciuta: {verb}"),
        }
    }
    assert_eq!(recorder.failure(), None);
    folder.unwrap()
}

fn validate(folder: &Path, live: bool) {
    let mut command = Command::new("python3");
    command.arg(repo("Tests/validate_session.py")).arg(folder);
    if live {
        command.arg("--live");
    }
    let output = command.output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["errors"], serde_json::json!([]), "{report}");
    assert!(output.status.success());
}

/// Differenze volute dai file Swift (PP-19, piano del ticket). Righe contate da 1,
/// con l'intestazione: (file, prima, ultima, scostamento dell'orario in ns, del segmento).
const SHIFTED: &[(&str, usize, usize, i64, i64)] = &[
    // Buchi ECG: Swift riparte dall'arrivo, qui la somma delle durate continua.
    ("000_rr.csv", 4, 4, -1_144_882_812, 0),
    ("000_rr.csv", 5, 101, -1_099_765_624, 0),
    // Primo riaggancio rinviato di 5 s.
    ("000_rr.csv", 102, 106, -6_099_664_045, -1),
    ("000_rr.csv", 107, 295, 29_835_937, 0),
    // Il secondo riaggancio di Swift non serve più.
    ("000_rr.csv", 296, 317, 475_789_098, -1),
    ("000_rr.csv", 318, 356, 0, -1),
    // Con un riaggancio in meno la numerazione dei segmenti scala di uno.
    ("000_clock.csv", 34, 362, 0, -1),
    ("000_ecg.csv", 396, 863, 0, -1),
    ("000_hr.csv", 103, 107, 0, -1),
    ("000_hr.csv", 297, 353, 0, -1),
    ("001_clock.csv", 2, 7, 0, -1),
    ("001_ecg.csv", 2, 37, 0, -1),
    ("001_hr.csv", 2, 62, 0, -1),
    // Stesso motivo dei buchi ECG, sul buco dopo la riconnessione.
    ("001_rr.csv", 2, 62, -44_664_055, -1),
];

/// Righe di eventi e HRV diverse, per intero; `None` se la riga Swift sparisce.
const REPLACED: &[(&str, usize, Option<&str>)] = &[
    (
        "000_events.csv",
        8,
        Some(
            r#"1790000119465456789,2026-09-21T14:15:19.465Z,"rr_time_reanchor","BLE timing gap; new beat-time estimate""#,
        ),
    ),
    ("000_events.csv", 9, None),
    (
        "000_events.csv",
        22,
        Some(
            r#"1790003568123456789,2026-09-21T15:12:48.123Z,"connected","SYNTHETIC H10; segment=5""#,
        ),
    ),
    (
        "000_hrv.csv",
        2,
        Some("1790000008123456789,2026-09-21T14:13:28.123Z,1790000308123456789,300.000000,true,294,288,0.978154,0.979592,true,998.116629,60.113215,108.246162,162.520303,2.068966,290,16.782317,28.524193,0.000000,282,false"),
    ),
];

/// Il file Swift con le sole differenze dichiarate sopra.
fn declared(name: &str, swift: &str) -> String {
    let header: Vec<&str> = swift.lines().next().unwrap().split(',').collect();
    let mut text = String::new();
    for (i, line) in swift.lines().enumerate() {
        let number = i + 1;
        let replaced = REPLACED.iter().find(|r| r.0 == name && r.1 == number);
        let shifted = SHIFTED
            .iter()
            .find(|s| s.0 == name && (s.1..=s.2).contains(&number));
        let line = match (replaced, shifted) {
            (Some(&(_, _, None)), _) => continue,
            (Some(&(_, _, Some(new))), _) => new.to_string(),
            (None, Some(&(_, _, _, offset, segment))) => {
                let mut fields: Vec<String> = line.split(',').map(String::from).collect();
                let column = header.iter().position(|&h| h == "connection_segment");
                let column = column.unwrap();
                fields[column] = (fields[column].parse::<i64>().unwrap() + segment).to_string();
                if offset != 0 {
                    let time = fields[0].parse::<i64>().unwrap() + offset;
                    (fields[0], fields[1]) = (time.to_string(), utc(time));
                }
                fields.join(",")
            }
            (None, None) => line.to_string(),
        };
        text.push_str(&line);
        text.push('\n');
    }
    text
}

#[test]
fn file_come_quelli_dell_app_swift_salvo_le_differenze_dichiarate() {
    let temp = TempDir::new();
    let folder = replay(&mut Recorder::default(), &temp.0);
    let expected = repo("Tests/golden/expected");

    let mut names: Vec<_> = std::fs::read_dir(&expected)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    let mut got: Vec<_> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    got.sort();
    assert_eq!(got, names);
    for name in names.iter().filter(|n| n.ends_with(".csv")) {
        let want = declared(name, &read(&expected, name));
        let mut have = read(&folder, name);
        // L'app Swift non scrive questi eventi: si tolgono solo queste righe.
        if name.ends_with("_events.csv") {
            let new = ["invalid_data_start", "invalid_data_end", "auto_stop"];
            have = have
                .split_inclusive('\n')
                .filter(|l| !new.iter().any(|e| l.contains(&format!("\"{e}\""))))
                .collect();
        }
        for (i, (w, h)) in want.lines().zip(have.lines()).enumerate() {
            assert_eq!(h, w, "{name}, riga {}", i + 1);
        }
        assert!(have == want, "{name}: lunghezza diversa");
    }

    let (mut want, mut have) = (json(&expected), json(&folder));
    // Campi che dipendono dall'app e dal computer: conta il tipo, non il valore.
    assert!(have["utc_offset_at_start_s"].is_i64());
    for key in [
        "app_version",
        "device_id",
        "operating_system",
        "time_zone",
        "utc_offset_at_start_s",
    ] {
        assert!(want.as_object_mut().unwrap().remove(key).is_some(), "{key}");
        let value = have.as_object_mut().unwrap().remove(key).unwrap();
        assert!(value.is_string() || value.is_i64(), "{key}");
    }
    assert_eq!(have, want);
    validate(&folder, false);
}

/// Il test rilancia sé stesso: il figlio registra e termina di colpo.
#[test]
fn chiusura_forzata_lascia_dati_leggibili() {
    const CHILD: &str = "POLARPAP_CRASH_DIR";
    if let Ok(parent) = std::env::var(CHILD) {
        let mut recorder = Recorder::default();
        let at = |ms: i64| ANCHOR + ms * 1_000_000;
        recorder.connected(at(0), "SYNTHETIC H10");
        let frame = |i: i64| EcgFrame {
            last_sensor_ns: 1_000_000_000 + i * 276_923_077,
            microvolts: vec![5; 36],
        };
        let beat = HrPacket::decode(&[0x10, 60, 0, 4]).unwrap();
        recorder.hr(at(0), &beat);
        for i in 0..10 {
            recorder.ecg(at(i * 277), &frame(i));
        }
        recorder
            .start(at(2800), at(2800), UPTIME, Path::new(&parent), &info())
            .unwrap();
        for i in 10..40 {
            recorder.ecg(at(i * 277), &frame(i));
            recorder.hr(at(i * 277), &beat);
            recorder.tick(at(i * 277), at(i * 277), UPTIME);
        }
        std::process::abort();
    }

    let temp = TempDir::new();
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "chiusura_forzata_lascia_dati_leggibili"])
        .env(CHILD, &temp.0)
        .output()
        .unwrap()
        .status;
    assert!(!status.success());
    let folder = std::fs::read_dir(&temp.0).unwrap().next().unwrap().unwrap();
    let folder = folder.path();
    assert_eq!(json(&folder)["status"], "recording");
    assert!(json(&folder).get("end_unix_ns").is_none());
    for name in ["000_ecg.csv", "000_hr.csv", "000_rr.csv", "000_events.csv"] {
        let text = read(&folder, name);
        assert!(text.ends_with('\n') && text.lines().count() > 1, "{name}");
    }
    validate(&folder, true);
}
