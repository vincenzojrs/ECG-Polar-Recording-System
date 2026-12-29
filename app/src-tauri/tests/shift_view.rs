//! L'anteprima e la richiesta di copia dell'area Shift, con sessioni sintetiche.

mod common;

use common::{json, read, TempDir};
use jiff::tz::TimeZone;
use polarpap::sessions::{scan, Summary};
use polarpap::shift::{Copies, ManualState};
use polarpap::shift_view::{offset_preview_in, preview_in, request_in, Anteprima};
use polarpap::source::Source;
use std::fs;
use std::path::{Path, PathBuf};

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

fn view(summary: &Summary, text: &str) -> Anteprima {
    preview_in(&rome(), summary, Some(text), false)
}

fn show(value: &Option<String>) -> &str {
    value.as_deref().unwrap_or("-")
}

#[test]
fn anteprima_della_nuova_ora() {
    let temp = TempDir::new();
    let summary = night(&temp);
    let shown = view(&summary, "15/01/2026, 22:17:30");
    assert_eq!(shown.stato, "pronta");
    assert_eq!(shown.giorno, "15-16 gennaio 2026");
    assert_eq!(shown.sessione, "originale");
    assert_eq!(shown.stato_sessione, "Completata");
    assert_eq!(shown.fascia, "Polar H10 finta");
    assert_eq!(shown.fuso, "Europe/Rome");
    assert_eq!(shown.campo, "15/01/2026, 22:15:00");
    assert_eq!(show(&shown.durata), "7 h 41 min 20 s");
    assert_eq!(show(&shown.inizio), "22:15:00");
    assert_eq!(show(&shown.fine), "05:56:20");
    assert_eq!(show(&shown.nuovo_inizio), "22:17:30");
    assert_eq!(show(&shown.nuova_fine), "05:58:50");
    assert_eq!(show(&shown.scarto), "+2 min 30 s");
    assert_eq!(show(&shown.cartella), "2026-01-15_221730_shifted");
    assert_eq!(shown.gia_applicato, None);
    // Il nuovo inizio è esattamente il secondo scritto.
    assert_eq!(shown.offset_ns, Some(149_588_000_000));
}

#[test]
fn il_secondo_mostrato_vale_scarto_zero() {
    let temp = TempDir::new();
    let summary = night(&temp);
    for text in [None, Some("15/01/2026, 22:15:00")] {
        let shown = preview_in(&rome(), &summary, text, false);
        assert_eq!(shown.stato, "scarto_zero");
        assert_eq!(show(&shown.scarto), "0 s");
        assert_eq!(shown.offset_ns, Some(0));
        assert_eq!(shown.cartella, None);
    }
    let filtered = preview_in(&rome(), &summary, None, true);
    assert_eq!(filtered.stato, "pronta");
    assert_eq!(show(&filtered.cartella), "2026-01-15_221500_shifted");
}

#[test]
fn scarto_negativo_oltre_la_mezzanotte() {
    let temp = TempDir::new();
    let folder = temp.0.join("notte");
    let start = at("2026-01-16T00:00:10");
    write(&folder, "completed", start, at("2026-01-16T01:00:00"), "");
    let shown = view(&one(&folder), "15/01/2026, 23:59:40");
    assert_eq!(show(&shown.scarto), "-30 s");
    assert_eq!(shown.offset_ns, Some(-30_000_000_000));
    assert_eq!(show(&shown.cartella), "2026-01-15_235940_shifted");
    assert_eq!(show(&shown.nuova_fine), "00:59:30");
}

#[test]
fn data_non_valida() {
    let temp = TempDir::new();
    let summary = night(&temp);
    for text in [
        "",
        "31/02/2026, 22:17:30",
        "15/01/2026 22:17:30",
        "15/01/2026, 24:00:00",
        "5/1/2026, 22:17:30",
        "15/01/9999, 22:17:30",
        // Ora che non esiste: il passaggio all'ora legale.
        "29/03/2026, 02:30:00",
    ] {
        let shown = view(&summary, text);
        assert_eq!(shown.stato, "data_non_valida", "{text}");
        assert_eq!(shown.offset_ns, None, "{text}");
        assert_eq!(shown.scarto, None, "{text}");
        assert_eq!(shown.nuovo_inizio, None, "{text}");
        assert_eq!(shown.cartella, None, "{text}");
        assert_eq!(show(&shown.inizio), "22:15:00");
    }
}

#[test]
fn ora_doppia_vale_la_seconda() {
    let temp = TempDir::new();
    let folder = temp.0.join("notte");
    // Le 02:28:00 della seconda volta, con l'ora solare: 01:28:00 UTC.
    let utc = |text: &str| {
        let time: jiff::Timestamp = text.parse().unwrap();
        i64::try_from(time.as_nanosecond()).unwrap()
    };
    let start = utc("2026-10-25T01:28:00Z");
    write(&folder, "completed", start, at("2026-10-25T06:00:00"), "");
    let shown = view(&one(&folder), "25/10/2026, 02:30:30");
    assert_eq!(shown.offset_ns, Some(150_000_000_000));
    assert_eq!(show(&shown.scarto), "+2 min 30 s");
}

#[test]
fn sessioni_che_non_si_spostano() {
    let temp = TempDir::new();
    let folder = temp.0.join("interrotta");
    write(&folder, "recording", at("2026-01-12T23:02:30"), 0, "");
    let interrupted = view(&one(&folder), "15/01/2026, 22:17:30");
    assert_eq!(interrupted.stato, "interrotta");
    assert_eq!(interrupted.stato_sessione, "Interrotta");
    assert_eq!(show(&interrupted.inizio), "23:02:30");
    assert_eq!(interrupted.fine, None);
    assert_eq!(interrupted.durata, None);
    assert_eq!(interrupted.offset_ns, None);

    let folder = temp.0.join("errore");
    write(
        &folder,
        "write_error",
        at("2026-01-12T23:00:00"),
        at("2026-01-13T01:00:00"),
        "",
    );
    let failed = view(&one(&folder), "15/01/2026, 22:17:30");
    assert_eq!(failed.stato, "non_completata");
    assert_eq!(failed.offset_ns, None);

    let mut zipped = night(&temp);
    zipped.source = Source::Zip {
        archive: temp.0.join("sintetica.zip"),
        prefix: String::new(),
    };
    let shown = view(&zipped, "15/01/2026, 22:17:30");
    assert_eq!(shown.stato, "zip");
    assert_eq!(shown.offset_ns, None);
    assert_eq!(shown.cartella, None);
}

#[test]
fn scarto_gia_applicato_e_somma() {
    let temp = TempDir::new();
    let folder = temp.0.join("copia");
    let start = at("2026-01-15T22:17:30");
    let extra = "\"time_shift_offset_ns\":\"149588000000\",";
    write(
        &folder,
        "completed",
        start,
        at("2026-01-16T05:58:50"),
        extra,
    );
    let shown = view(&one(&folder), "15/01/2026, 22:18:00");
    assert_eq!(shown.stato_sessione, "Completata, copia");
    assert_eq!(show(&shown.gia_applicato), "+2 min 30 s");
    assert_eq!(show(&shown.scarto), "+30 s");
    assert_eq!(show(&shown.in_totale), "+3 min 0 s");
}

fn request(summary: &Summary, key: &str, text: &str) -> Result<(PathBuf, i64), String> {
    request_in(&rome(), summary, key, text, false)
}

#[test]
fn richiesta_solo_della_sessione_mostrata_e_invariata() {
    let temp = TempDir::new();
    let summary = night(&temp);
    let text = "15/01/2026, 22:17:30";
    let key = view(&summary, text).chiave;
    let folder = temp.0.join("originale");
    assert_eq!(
        request(&summary, &key, text),
        Ok((folder.clone(), 149_588_000_000))
    );
    assert!(request(&summary, "altra", text).is_err());
    assert!(request(&summary, &key, "ieri").is_err());
    assert!(request(&summary, &key, "15/01/2026, 22:15:00").is_err());

    let original = read(&folder, "session.json");
    let start = summary.start_ns.unwrap();
    let moved = original.replace(&start.to_string(), &(start + 1).to_string());
    fs::write(folder.join("session.json"), moved).unwrap();
    assert!(request(&summary, &key, text).is_err());
    fs::write(folder.join("session.json"), &original).unwrap();
    assert!(request(&summary, &key, text).is_ok());

    fs::rename(&folder, temp.0.join("spostata")).unwrap();
    assert!(request(&summary, &key, text).is_err());
    assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 1);
}

#[test]
fn copia_creata_con_il_nome_vero() {
    let temp = TempDir::new();
    let summary = night(&temp);
    let folder = temp.0.join("originale");
    fs::write(folder.join("000_rr.csv"), "timestamp_unix_ns\n1\n").unwrap();
    let copies = Copies::default();
    let mut made = Vec::new();
    for _ in 0..2 {
        assert!(copies.start_manual(folder.clone(), 1_000_000_000, false));
        copies.wait();
        let progress = copies.manual().unwrap();
        assert_eq!(progress.stato, ManualState::Creata);
        made.push(progress.cartella.unwrap());
    }
    assert_eq!(made[1], format!("{}-2", made[0]));
    assert_eq!(
        json(&temp.0.join(&made[1]))["time_shift_offset_ns"],
        "1000000000"
    );
    assert_eq!(summary.name, "originale");
}

#[test]
fn anteprima_dallo_scarto() {
    let temp = TempDir::new();
    let summary = night(&temp);
    let shown = offset_preview_in(&rome(), &summary, 150);
    assert_eq!(show(&shown.nuovo_inizio), "22:17:30");
    assert_eq!(show(&shown.nuova_fine), "05:58:50");
    assert_eq!(show(&shown.pacchetto), "2026-01-15_221730_export.zip");
    assert_eq!((shown.gia_applicato, shown.in_totale), (None, None));
    let back = offset_preview_in(&rome(), &summary, -900);
    assert_eq!(show(&back.nuovo_inizio), "22:00:00");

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
