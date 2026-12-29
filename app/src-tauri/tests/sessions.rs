//! Elenco delle sessioni registrate, su cartelle sintetiche scritte dal registratore.

mod common;

use common::{info, TempDir};
use polarpap::session::SessionWriter;
use polarpap::sessions::{scan, State, Summary};
use polarpap::source::Source;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

const SECOND: i64 = 1_000_000_000;
const START: i64 = 1_790_000_000 * SECOND;

/// Una sessione con gli eventi dati (secondi dall'inizio), chiusa se `end` c'è.
fn session(parent: &Path, start: i64, events: &[(i64, &str)], end: Option<(i64, &str)>) -> PathBuf {
    let mut writer = SessionWriter::new(parent, start, "Polar H10 finta", &info()).unwrap();
    for &(s, name) in events {
        writer.event(start + s * SECOND, name, "prova").unwrap();
    }
    match end {
        Some((s, status)) => writer.finish(start + s * SECOND, status).unwrap(),
        None => writer.flush(true).unwrap(),
    }
    writer.directory().to_path_buf()
}

fn one(folder: &Path) -> Summary {
    let mut list = scan(folder, None).unwrap();
    assert_eq!(list.len(), 1);
    list.remove(0)
}

#[test]
fn elenco_dalla_piu_recente() {
    let temp = TempDir::new();
    let old = session(&temp.0, START, &[], Some((60, "completed")));
    let new = session(
        &temp.0,
        START + 100 * SECOND,
        &[],
        Some((60, "write_error")),
    );
    fs::create_dir(temp.0.join("altro")).unwrap();
    // La copia con scarto ancora in preparazione non si elenca.
    fs::create_dir(temp.0.join(".PolarPAP-shift-prova")).unwrap();
    fs::copy(
        old.join("session.json"),
        temp.0.join(".PolarPAP-shift-prova/session.json"),
    )
    .unwrap();

    let list = scan(&temp.0, None).unwrap();

    let sources: Vec<_> = list.iter().map(|s| s.source.clone()).collect();
    assert_eq!(sources, [Source::Folder(new), Source::Folder(old.clone())]);
    assert_eq!(list[0].state, State::WriteError);
    let s = &list[1];
    assert_eq!(s.state, State::Completed);
    assert_eq!(s.name, old.file_name().unwrap().to_str().unwrap());
    assert_eq!(
        (s.start_ns, s.end_ns),
        (Some(START), Some(START + 60 * SECOND))
    );
    assert_eq!(s.device, "Polar H10 finta");
    assert_eq!(s.zone.iana_name(), Some("Europe/Rome"));
    assert_eq!(s.interruptions.count, 0);
    assert_eq!(s.interruptions.total_ns, Some(0));
    assert_eq!(s.auto_stop_ns, None);
    assert!(s.unreadable.is_empty());
}

#[test]
fn cartella_di_una_sola_sessione() {
    let temp = TempDir::new();
    let folder = session(
        &temp.0,
        START,
        &[(50, "auto_stop")],
        Some((50, "completed")),
    );
    let summary = one(&folder);
    assert_eq!(summary.source, Source::Folder(folder));
    assert_eq!(summary.auto_stop_ns, Some(START + 50 * SECOND));
}

#[test]
fn cartella_vuota_senza_errori() {
    let temp = TempDir::new();
    assert!(scan(&temp.0, None).unwrap().is_empty());
}

#[test]
fn interrotta_se_non_e_quella_in_corso() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START, &[], None);
    assert_eq!(one(&folder).state, State::Interrupted);
    let list = scan(&temp.0, Some(&folder)).unwrap();
    assert_eq!(list[0].state, State::Recording);
    assert_eq!(list[0].end_ns, None);
}

#[test]
fn due_disconnessioni_di_fila_sono_una_interruzione() {
    let temp = TempDir::new();
    let events = [
        (10, "disconnected"),
        (20, "disconnected"),
        (40, "connected"),
    ];
    let summary = one(&session(&temp.0, START, &events, Some((60, "completed"))));
    assert_eq!(summary.interruptions.count, 1);
    assert_eq!(summary.interruptions.total_ns, Some(30_000_000_000));
}

#[test]
fn scollegata_alla_fine() {
    let temp = TempDir::new();
    let events = [(10, "disconnected")];
    let completed = one(&session(&temp.0, START, &events, Some((60, "completed"))));
    assert_eq!(completed.interruptions.count, 1);
    assert_eq!(completed.interruptions.total_ns, Some(50 * SECOND));
    let interrupted = one(&session(&temp.0, START, &events, None));
    assert_eq!(interrupted.interruptions.count, 1);
    assert_eq!(interrupted.interruptions.total_ns, None);
}

#[test]
fn riga_finale_senza_a_capo_scartata() {
    // Troncata dentro le virgolette, o con tutti i campi ma senza a capo.
    for tail in [
        "1790000030000000000,x,\"disconn",
        "1790000030000000000,x,\"disconnected\",\"\"",
    ] {
        let temp = TempDir::new();
        let folder = session(&temp.0, START, &[], None);
        let path = folder.join("000_events.csv");
        let mut file = fs::File::options().append(true).open(path).unwrap();
        file.write_all(tail.as_bytes()).unwrap();
        let summary = one(&folder);
        assert_eq!(summary.interruptions.count, 0);
        assert!(summary.unreadable.is_empty());
    }
}

#[test]
fn json_rovinato_resta_in_elenco() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START, &[], Some((60, "completed")));
    let good = fs::read_to_string(folder.join("session.json")).unwrap();
    for bad in [
        "{",
        &good.replace("\"schema_version\": 1", "\"schema_version\": 2"),
    ] {
        fs::write(folder.join("session.json"), bad).unwrap();
        let summary = one(&folder);
        assert_eq!(summary.state, State::Unreadable);
        assert_eq!(summary.unreadable, ["session.json"]);
        assert_eq!(summary.start_ns, None);
    }
}

#[test]
fn intestazione_rovinata_segnalata() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START, &[], Some((60, "completed")));
    fs::write(folder.join("001_rr.csv"), "a,b\n").unwrap();
    let summary = one(&folder);
    assert_eq!(summary.state, State::Completed);
    assert_eq!(summary.unreadable, ["001_events.csv", "001_rr.csv"]);
}

#[test]
fn eventi_illeggibili_senza_totale() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START, &[], Some((60, "completed")));
    let path = folder.join("000_events.csv");
    let mut file = fs::File::options().append(true).open(path).unwrap();
    file.write_all(b"non_un_orario,x,y,z\n").unwrap();
    let summary = one(&folder);
    assert_eq!(summary.unreadable, ["000_events.csv"]);
    assert_eq!(summary.interruptions.total_ns, None);
}

#[test]
fn fuso_sconosciuto_usa_lo_scarto_del_file() {
    let temp = TempDir::new();
    let mut info = info();
    info.time_zone = "Etc/Unknown".into();
    let writer = SessionWriter::new(&temp.0, START, "Polar H10 finta", &info).unwrap();
    let zone = one(writer.directory()).zone;
    let time = jiff::Timestamp::from_nanosecond(START.into()).unwrap();
    assert_eq!(zone.to_offset(time).seconds(), 3600);
}

#[test]
fn eventi_mancanti_senza_totale() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START, &[], Some((60, "completed")));
    fs::remove_file(folder.join("000_events.csv")).unwrap();
    let summary = one(&folder);
    assert_eq!(summary.unreadable, ["000_events.csv"]);
    assert_eq!(summary.interruptions.total_ns, None);
}

#[test]
fn intestazione_delle_annotazioni_controllata() {
    let temp = TempDir::new();
    let mut writer = SessionWriter::new(&temp.0, START, "Polar H10 finta", &info()).unwrap();
    writer.save_annotations(&[]).unwrap();
    writer.finish(START + SECOND, "completed").unwrap();
    let folder = writer.directory();
    assert!(one(folder).unreadable.is_empty());
    fs::write(folder.join("annotations.csv"), "a,b\n").unwrap();
    let summary = one(folder);
    assert_eq!(summary.unreadable, ["annotations.csv"]);
    assert_eq!(summary.interruptions.total_ns, Some(0));
}

#[test]
fn riga_troncata_tra_virgolette_con_a_capo_scartata() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START, &[], Some((60, "completed")));
    let path = folder.join("000_events.csv");
    let mut file = fs::File::options().append(true).open(path).unwrap();
    file.write_all(b"1790000030000000000,x,\"disconnected\",\"riga uno\nriga due")
        .unwrap();
    let summary = one(&folder);
    assert!(summary.unreadable.is_empty());
    assert_eq!(summary.interruptions.total_ns, Some(0));
}

#[test]
fn intestazione_senza_a_capo_segnalata() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START, &[], Some((60, "completed")));
    let hr = folder.join("000_hr.csv");
    let header = fs::read_to_string(&hr).unwrap();
    let header = header.lines().next().unwrap();
    fs::write(&hr, header).unwrap();
    let summary = one(&folder);
    assert_eq!(summary.unreadable, ["000_hr.csv"]);
}

#[test]
fn eventi_fuori_ordine_ordinati_prima_del_conteggio() {
    let temp = TempDir::new();
    let events = [(40, "connected"), (10, "disconnected")];
    let summary = one(&session(&temp.0, START, &events, Some((60, "completed"))));
    assert_eq!(summary.interruptions.count, 1);
    assert_eq!(summary.interruptions.total_ns, Some(30 * SECOND));
}

#[test]
fn rotazione_durante_registrazione_non_segna_eventi_mancanti() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START, &[], None);
    let hr = fs::read_to_string(folder.join("000_hr.csv")).unwrap();
    fs::write(folder.join("001_hr.csv"), hr).unwrap();
    let summary = scan(&folder, Some(&folder)).unwrap().remove(0);
    assert_eq!(summary.state, State::Recording);
    assert!(summary.unreadable.is_empty());
}
