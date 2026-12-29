//! L'anteprima dello scarto e il nome vero della copia, con sessioni sintetiche.

mod common;

use common::{json, TempDir};
use jiff::tz::TimeZone;
use polarpap::sessions::{scan, Summary};
use polarpap::shift::create_shifted_copy;
use polarpap::shift_view::offset_preview_in;
use std::fs;
use std::path::Path;

fn rome() -> TimeZone {
    TimeZone::get("Europe/Rome").unwrap()
}

/// Ora di Roma in nanosecondi, per esempio "2026-01-15T22:15:00".
fn at(local: &str) -> i64 {
    let time: jiff::civil::DateTime = local.parse().unwrap();
    let zoned = time.in_tz("Europe/Rome").unwrap();
    i64::try_from(zoned.timestamp().as_nanosecond()).unwrap()
}

fn write(folder: &Path, status: &str, start: i64, end: i64, extra: &str) {
    fs::create_dir_all(folder).unwrap();
    let end = if status == "recording" {
        String::new()
    } else {
        format!("\"end_unix_ns\":\"{end}\",")
    };
    let text = format!(
        "{{\"schema_version\":1,\"status\":\"{status}\",\"start_unix_ns\":\"{start}\",{end}{extra}\"device_name\":\"Polar H10 finta\",\"time_zone\":\"Europe/Rome\"}}"
    );
    fs::write(folder.join("session.json"), text).unwrap();
    fs::write(
        folder.join("000_events.csv"),
        "timestamp_unix_ns,event,detail\n",
    )
    .unwrap();
}

/// La notte dell'esempio: dalle 22:15:00,412 alle 05:56:20,900.
fn night(temp: &TempDir) -> Summary {
    let folder = temp.0.join("originale");
    let start = at("2026-01-15T22:15:00.412");
    write(
        &folder,
        "completed",
        start,
        at("2026-01-16T05:56:20.900"),
        "",
    );
    one(&folder)
}

fn one(folder: &Path) -> Summary {
    scan(folder, None).unwrap().remove(0)
}

fn show(value: &Option<String>) -> &str {
    value.as_deref().unwrap_or("-")
}

#[test]
fn anteprima_dallo_scarto() {
    let temp = TempDir::new();
    let summary = night(&temp);
    let shown = offset_preview_in(&rome(), &summary, 150);
    assert_eq!(show(&shown.inizio), "15/01/2026 22:15:00");
    assert_eq!(show(&shown.fine), "16/01/2026 05:56:20");
    assert_eq!(show(&shown.nuovo_inizio), "15/01/2026 22:17:30");
    assert_eq!(show(&shown.nuova_fine), "16/01/2026 05:58:50");
    assert_eq!(show(&shown.pacchetto), "2026-01-15_221730_export.zip");
    assert_eq!((shown.gia_applicato, shown.in_totale), (None, None));
    let back = offset_preview_in(&rome(), &summary, -900);
    assert_eq!(show(&back.nuovo_inizio), "15/01/2026 22:00:00");
    let day_before = offset_preview_in(&rome(), &summary, -86400);
    assert_eq!(show(&day_before.nuovo_inizio), "14/01/2026 22:15:00");

    let open = temp.0.join("interrotta");
    write(&open, "recording", at("2026-01-15T22:15:00"), 0, "");
    let shown = offset_preview_in(&rome(), &one(&open), 150);
    assert_eq!((shown.fine, shown.nuova_fine), (None, None));

    let folder = temp.0.join("copia");
    let extra = "\"time_shift_offset_ns\":\"150000000000\",";
    let start = at("2026-01-15T22:17:30");
    write(
        &folder,
        "completed",
        start,
        at("2026-01-16T05:58:50"),
        extra,
    );
    let shown = offset_preview_in(&rome(), &one(&folder), 30);
    assert_eq!(show(&shown.gia_applicato), "+2 min 30 s");
    assert_eq!(show(&shown.in_totale), "+3 min 0 s");
}

#[test]
fn copia_creata_con_il_nome_vero() {
    let temp = TempDir::new();
    let summary = night(&temp);
    let folder = temp.0.join("originale");
    fs::write(folder.join("000_rr.csv"), "timestamp_unix_ns\n1\n").unwrap();
    let mut made = Vec::new();
    for _ in 0..2 {
        let copy = create_shifted_copy(&folder, 1_000_000_000).unwrap();
        made.push(copy.file_name().unwrap().to_str().unwrap().to_string());
    }
    assert_eq!(made[1], format!("{}-2", made[0]));
    assert_eq!(
        json(&temp.0.join(&made[1]))["time_shift_offset_ns"],
        "1000000000"
    );
    assert_eq!(summary.name, "originale");
}
