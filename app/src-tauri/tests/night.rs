//! Caricamento di una notte, su cartelle sintetiche scritte dal registratore.

mod common;

use common::{info, TempDir};
use polarpap::hrv::{Beat, HrvWindow};
use polarpap::night::{Lost, Night, Point};
use polarpap::session::{utc, Annotation, SessionWriter, Stream};
use polarpap::sessions::{scan, Summary};
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

const SECOND: i64 = 1_000_000_000;
const HOUR: i64 = 3_600 * SECOND;
const START: i64 = 1_790_000_000 * SECOND;

fn writer(parent: &Path) -> SessionWriter {
    SessionWriter::new(parent, START, "Polar H10 finta", &info()).unwrap()
}

/// Le funzioni qui sotto scrivono nell'ora di `now`; `ns` è l'ora della riga.
fn ecg(w: &mut SessionWriter, now: i64, ns: i64, mv: &str) {
    let fields = [&ns.to_string(), &utc(ns), "0", "0", mv, "0", "1", "prova"];
    w.row(Stream::Ecg, now, &fields).unwrap();
}

fn hr(w: &mut SessionWriter, ns: i64, bpm: &str) {
    let fields = [&ns.to_string(), &utc(ns), bpm, "true", "1", "prova"];
    w.row(Stream::Hr, ns, &fields).unwrap();
}

fn rr(w: &mut SessionWriter, ns: i64) {
    let at = ns.to_string();
    let fields = [
        &at,
        &utc(ns),
        "1024",
        "1000.000000",
        "60",
        &at,
        "true",
        "true",
        "ok",
        "1",
        "prova",
    ];
    w.row(Stream::Rr, ns, &fields).unwrap();
}

fn hrv(w: &mut SessionWriter, start: i64) {
    let beat = Beat {
        ns: start + SECOND,
        raw: 1024,
        accepted: true,
        segment: 1,
    };
    w.window(&HrvWindow {
        start_ns: start,
        end_ns: start + 300 * SECOND,
        beats: vec![beat],
        complete: true,
    })
    .unwrap();
}

fn finish(mut w: SessionWriter, end: i64) -> PathBuf {
    w.finish(end, "completed").unwrap();
    w.directory().to_path_buf()
}

fn interrupt(mut w: SessionWriter) -> PathBuf {
    w.flush(true).unwrap();
    w.directory().to_path_buf()
}

fn summary(folder: &Path) -> Summary {
    scan(folder, None).unwrap().remove(0)
}

fn load(folder: &Path) -> Night {
    Night::load(summary(folder)).unwrap()
}

fn append(folder: &Path, name: &str, text: &str) {
    let path = folder.join(name);
    let mut file = fs::File::options().append(true).open(path).unwrap();
    file.write_all(text.as_bytes()).unwrap();
}

fn point(ns: i64, value: f64) -> Point {
    Point {
        ns,
        value,
        segment: 1,
    }
}

fn lost(file: &str, chart: &'static str, hour: u64, kept_ns: Option<i64>) -> Lost {
    Lost {
        file: file.into(),
        chart,
        hour,
        kept_ns,
    }
}

#[test]
fn notte_completa() {
    let temp = TempDir::new();
    let mut w = writer(&temp.0);
    w.event(START, "recording_started", "prova").unwrap();
    hr(&mut w, START + SECOND, "60");
    rr(&mut w, START + SECOND);
    hrv(&mut w, START);
    let night = load(&finish(w, START + 301 * SECOND));

    assert_eq!(night.hr, [point(START + SECOND, 60.0)]);
    assert_eq!(night.rr, [point(START + SECOND, 1000.0)]);
    let row = &night.hrv[0];
    assert_eq!(row.window_start_ns, START);
    assert_eq!(row.window_end_ns, START + 300 * SECOND);
    assert_eq!((row.rr_count, row.accepted_count), (1, 1));
    assert_eq!(row.mean_rr_ms, Some(1000.0));
    assert_eq!(row.sdrr_ms, None);
    assert!(row.complete_window && !row.usable_heuristic && !row.nn_verified);
    let event = &night.events[0];
    assert_eq!(
        (event.ns, &*event.name, &*event.detail),
        (START, "recording_started", "prova")
    );
    assert!(night.unreadable.is_empty());
}

#[test]
fn la_panoramica_conserva_i_picchi() {
    let temp = TempDir::new();
    let mut w = writer(&temp.0);
    for i in 0..26 {
        let mv = if i == 7 { "2.000000" } else { "0.000000" };
        ecg(&mut w, START, START + i * 7_692_307, mv);
    }
    let night = load(&finish(w, START + SECOND));

    let max: Vec<f32> = night.ecg.iter().map(|b| b.max).collect();
    assert_eq!(max, [2.0, 0.0]);
    assert_eq!(night.ecg[0].min, 0.0);
    assert_eq!(night.ecg[1].ns - night.ecg[0].ns, SECOND / 10);
}

#[test]
fn file_orari_sovrapposti_ordinati_per_ora() {
    let temp = TempDir::new();
    let mut w = writer(&temp.0);
    let boundary = START + HOUR;
    ecg(&mut w, START, boundary + 1, "1.000000");
    // Ricevuto dopo il cambio dell'ora, ma più vecchio.
    ecg(&mut w, boundary, boundary - SECOND, "0.000000");
    ecg(&mut w, boundary, boundary + 2, "3.000000");
    let night = load(&finish(w, boundary + SECOND));

    let ecg: Vec<_> = night.ecg.iter().map(|b| (b.ns, b.min, b.max)).collect();
    assert_eq!(ecg, [(boundary - SECOND, 0.0, 0.0), (boundary, 1.0, 3.0)]);
}

#[test]
fn riga_finale_troncata_scartata() {
    let temp = TempDir::new();
    let mut w = writer(&temp.0);
    ecg(&mut w, START, START, "0.000000");
    hr(&mut w, START, "60");
    let folder = finish(w, START + SECOND);
    append(&folder, "000_ecg.csv", "17900000");
    append(&folder, "000_hr.csv", "17900000");
    let night = load(&folder);

    assert_eq!(night.ecg.len(), 1);
    assert_eq!(night.hr.len(), 1);
    assert!(night.unreadable.is_empty());
}

#[test]
fn riga_ecg_oltre_il_limite_rende_il_file_illeggibile() {
    let temp = TempDir::new();
    let mut w = writer(&temp.0);
    ecg(&mut w, START, START, "0.000000");
    let folder = finish(w, START + SECOND);
    // Una riga oltre 4096 byte senza a capo non è un troncamento normale.
    append(&folder, "000_ecg.csv", &"x".repeat(8192));
    let night = load(&folder);

    assert_eq!(night.unreadable, ["000_ecg.csv"]);
    assert!(night.ecg.is_empty());
}

#[test]
fn riga_finale_troncata_tra_virgolette_con_a_capo() {
    let temp = TempDir::new();
    let mut w = writer(&temp.0);
    w.event(START, "recording_started", "prova").unwrap();
    let note = Annotation {
        id: 1,
        start_ns: START,
        name: "intera".into(),
        segment: 1,
    };
    w.save_annotations(&[note]).unwrap();
    let folder = finish(w, START + SECOND);
    let tail = "1790000000000000000,x,\"disconnected\",\"riga uno\nriga due";
    append(&folder, "000_events.csv", tail);
    let tail = "1790000000000000000,manual,,\"riga uno\nriga due";
    append(&folder, "annotations.csv", tail);
    let night = load(&folder);

    assert_eq!(night.events.len(), 1);
    assert_eq!(night.annotations.len(), 1);
    assert!(night.unreadable.is_empty());
}

#[test]
fn orario_assurdo_non_riserva_memoria() {
    let temp = TempDir::new();
    let mut w = writer(&temp.0);
    ecg(&mut w, START, START, "0.000000");
    ecg(&mut w, START, START + 200 * 365 * 24 * HOUR, "0.000000");
    assert_eq!(load(&finish(w, START + SECOND)).ecg.len(), 2);
}

/// Due ore, con battito, R-R e HRV in entrambe.
fn two_hours(w: &mut SessionWriter) {
    for start in [START, START + HOUR] {
        hr(w, start + SECOND, "60");
        rr(w, start + SECOND);
        hrv(w, start);
    }
}

#[test]
fn file_rovinato_lascia_gli_altri() {
    let temp = TempDir::new();
    let mut w = writer(&temp.0);
    two_hours(&mut w);
    let folder = finish(w, START + HOUR + 301 * SECOND);
    append(&folder, "001_rr.csv", "rovinata\n");
    let night = load(&folder);

    assert_eq!(night.unreadable, ["001_rr.csv"]);
    assert_eq!(night.rr, [point(START + SECOND, 1000.0)]);
    assert_eq!(night.hrv.len(), 1);
    assert_eq!(night.hrv[0].window_start_ns, START);
    assert_eq!(night.hr.len(), 2);
    // Di quell'ora non resta nulla: né R-R né HRV.
    let whole = |chart| lost("001_rr.csv", chart, 1, None);
    assert_eq!(night.lost, [whole("rr"), whole("hrv")]);
}

#[test]
fn file_mancante_illeggibile() {
    let temp = TempDir::new();
    let mut w = writer(&temp.0);
    two_hours(&mut w);
    let folder = finish(w, START + HOUR + 301 * SECOND);
    fs::remove_file(folder.join("000_rr.csv")).unwrap();
    let night = load(&folder);

    assert_eq!(night.unreadable, ["000_rr.csv"]);
    assert_eq!(night.hrv.len(), 1);
    assert_eq!(night.hrv[0].window_start_ns, START + HOUR);
}

#[test]
fn interrotta_tiene_le_righe_dell_ultima_ora() {
    let temp = TempDir::new();
    let mut w = writer(&temp.0);
    two_hours(&mut w);
    let folder = interrupt(w);
    for hour in ["000", "001"] {
        append(&folder, &format!("{hour}_hr.csv"), "rovinata\n");
    }
    // Virgolette aperte in un file senza virgolette: rovinato, non troncato.
    append(&folder, "001_rr.csv", "\"\n1,2\n");
    fs::remove_file(folder.join("001_clock.csv")).unwrap();
    let night = load(&folder);

    // L'ora 0 di `hr` è persa; nell'ultima restano le righe prima, con la segnalazione.
    assert_eq!(night.hr, [point(START + HOUR + SECOND, 60.0)]);
    assert_eq!(night.rr.len(), 2);
    assert_eq!(night.hrv.len(), 2);
    // Nell'ultima ora il buco comincia dopo l'ultima riga tenuta.
    let kept = Some(START + HOUR + SECOND);
    assert_eq!(
        night.lost,
        [
            lost("000_hr.csv", "battito", 0, None),
            lost("001_hr.csv", "battito", 1, kept),
            lost("001_rr.csv", "rr", 1, kept),
        ]
    );
    assert_eq!(night.unreadable, ["000_hr.csv", "001_hr.csv", "001_rr.csv"]);
}

#[test]
fn interrotta_intestazione_rr_rovinata_senza_hrv_dell_ora() {
    let temp = TempDir::new();
    let mut w = writer(&temp.0);
    two_hours(&mut w);
    let folder = interrupt(w);
    fs::write(folder.join("001_rr.csv"), "a,b\n").unwrap();
    // La riga finale troncata non è un errore.
    append(&folder, "001_hr.csv", "17900000");
    let night = load(&folder);

    assert_eq!(night.unreadable, ["001_rr.csv"]);
    assert_eq!(night.hr.len(), 2);
    assert_eq!(night.hrv.len(), 1);
    let whole = |chart| lost("001_rr.csv", chart, 1, None);
    assert_eq!(night.lost, [whole("rr"), whole("hrv")]);
    assert_eq!(night.hrv[0].window_start_ns, START);
}

#[test]
fn eventi_rovinati_come_nell_elenco() {
    let temp = TempDir::new();
    let mut w = writer(&temp.0);
    w.event(START, "disconnected", "prova").unwrap();
    let folder = interrupt(w);
    append(&folder, "000_events.csv", "rovinata\n");
    let night = load(&folder);

    assert_eq!(night.summary.interruptions.total_ns, None);
    assert_eq!(night.summary.unreadable, ["000_events.csv"]);
    assert_eq!(night.unreadable, ["000_events.csv"]);
    assert_eq!(night.events.len(), 1);
}

#[test]
fn primo_file_eventi_mancante_come_nell_elenco() {
    let temp = TempDir::new();
    let folder = interrupt(writer(&temp.0));
    fs::remove_file(folder.join("000_events.csv")).unwrap();
    let night = load(&folder);

    assert_eq!(night.summary.unreadable, ["000_events.csv"]);
    assert_eq!(night.unreadable, ["000_events.csv"]);
}

#[test]
fn eventi_mancanti_di_un_ora_come_nell_elenco() {
    let temp = TempDir::new();
    let mut w = writer(&temp.0);
    two_hours(&mut w);
    let folder = finish(w, START + HOUR + 301 * SECOND);
    fs::remove_file(folder.join("001_events.csv")).unwrap();
    let night = load(&folder);

    assert_eq!(night.summary.unreadable, ["001_events.csv"]);
    assert_eq!(night.summary.interruptions.total_ns, None);
    assert_eq!(night.unreadable, ["001_events.csv"]);
}

#[test]
fn eventi_mancanti_nell_ultima_ora_di_un_interrotta() {
    let temp = TempDir::new();
    let mut w = writer(&temp.0);
    two_hours(&mut w);
    let folder = interrupt(w);
    fs::remove_file(folder.join("001_events.csv")).unwrap();
    let night = load(&folder);

    assert!(night.summary.unreadable.is_empty());
    assert_eq!(night.summary.interruptions.total_ns, Some(0));
    assert!(night.unreadable.is_empty());
}

#[test]
fn valori_non_finiti_rovinano_il_file() {
    let temp = TempDir::new();
    let mut w = writer(&temp.0);
    two_hours(&mut w);
    hr(&mut w, START + HOUR + 2 * SECOND, "NaN");
    let folder = finish(w, START + HOUR + 301 * SECOND);
    let rr = fs::read_to_string(folder.join("000_rr.csv")).unwrap();
    fs::write(folder.join("000_rr.csv"), rr.replace("1000.000000", "inf")).unwrap();
    let path = folder.join("000_hrv.csv");
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains(",1000.000000,"));
    fs::write(path, text.replacen(",1000.000000,", ",NaN,", 1)).unwrap();
    let night = load(&folder);

    assert_eq!(
        night.unreadable,
        ["000_hrv.csv", "000_rr.csv", "001_hr.csv"]
    );
}

#[test]
fn battito_zero_non_e_un_valore() {
    let temp = TempDir::new();
    let mut w = writer(&temp.0);
    hr(&mut w, START, "0");
    hr(&mut w, START + SECOND, "60");
    let night = load(&finish(w, START + 2 * SECOND));

    assert_eq!(night.hr, [point(START + SECOND, 60.0)]);
    assert!(night.unreadable.is_empty());
}

#[test]
fn interrotta_fino_all_ultimo_dato() {
    let temp = TempDir::new();
    let mut w = writer(&temp.0);
    w.event(START + 5 * SECOND, "connected", "prova").unwrap();
    hr(&mut w, START + 10 * SECOND, "60");
    ecg(&mut w, START, START + 20 * SECOND, "0.000000");
    let at = START + 30 * SECOND;
    let fields = [&at.to_string(), &utc(at), "0", "0", "", "", "1"];
    w.row(Stream::Clock, at, &fields).unwrap();
    assert_eq!(load(&interrupt(w)).last_ns, Some(at));
}

#[test]
fn annotazioni_istante_e_intervallo() {
    let temp = TempDir::new();
    let folder = finish(writer(&temp.0), START + SECOND);
    fs::write(
        folder.join("annotations.csv"),
        "start_unix_ns,type,end_unix_ns,value,quality,segment\n\
         30,manual,40,\"intervallo\",manual,1\n\
         10,manual,,\"istante\",manual,1\n",
    )
    .unwrap();
    let notes: Vec<_> = load(&folder)
        .annotations
        .into_iter()
        .map(|n| (n.start_ns, n.end_ns, n.kind, n.text, n.quality))
        .collect();
    let note = |start, end, text: &str| (start, end, "manual".into(), text.into(), "manual".into());
    assert_eq!(
        notes,
        [note(10, None, "istante"), note(30, Some(40), "intervallo")]
    );
}

#[test]
fn senza_annotazioni() {
    let temp = TempDir::new();
    let night = load(&finish(writer(&temp.0), START + SECOND));
    assert!(night.annotations.is_empty());
    assert!(night.unreadable.is_empty());
}

#[test]
fn nota_con_virgola_e_virgolette() {
    let temp = TempDir::new();
    let w = writer(&temp.0);
    let name = "tosse, \"forte\"\ndue volte";
    let note = Annotation {
        id: 1,
        start_ns: START,
        name: name.into(),
        segment: 1,
    };
    w.save_annotations(&[note]).unwrap();
    let night = load(&finish(w, START + SECOND));
    assert_eq!(night.annotations[0].text, name);
}

/// Nome, contenuto e data di modifica di ogni file.
fn snapshot(folder: &Path) -> Vec<(String, Vec<u8>, std::time::SystemTime)> {
    let mut files: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            (
                entry.file_name().into_string().unwrap(),
                fs::read(entry.path()).unwrap(),
                entry.metadata().unwrap().modified().unwrap(),
            )
        })
        .collect();
    files.sort();
    files
}

#[test]
fn nessun_file_cambia() {
    let temp = TempDir::new();
    let mut w = writer(&temp.0);
    two_hours(&mut w);
    w.save_annotations(&[]).unwrap();
    let folder = interrupt(w);
    append(&folder, "001_events.csv", "troncata");
    let before = snapshot(&folder);
    #[cfg(unix)]
    let mode = |mode| {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&folder, fs::Permissions::from_mode(mode)).unwrap();
    };
    #[cfg(unix)]
    mode(0o500);

    let night = load(&folder);

    #[cfg(unix)]
    mode(0o700);
    assert_eq!(night.hr.len(), 2);
    assert_eq!(snapshot(&folder), before);
}

/// Il campione numero `i` scritto a partire da `from`, a 130 Hz.
fn sample(from: i64, i: i64) -> Point {
    let ns = from + i * SECOND / 130;
    point(ns, (i % 977) as f64 / 1000.0 - 0.4)
}

fn write_samples(w: &mut SessionWriter, now: i64, samples: &[Point]) {
    for p in samples {
        ecg(w, now, p.ns, &format!("{:.6}", p.value));
    }
}

/// I campioni attesi in `[from, to]`, con i mV riletti dal testo scritto.
fn between(samples: &[Point], from: i64, to: i64) -> Vec<Point> {
    samples
        .iter()
        .filter(|p| (from..=to).contains(&p.ns))
        .map(|p| point(p.ns, format!("{:.6}", p.value).parse().unwrap()))
        .collect()
}

#[test]
fn campioni_originali_uguali_a_quelli_scritti() {
    let temp = TempDir::new();
    let mut w = writer(&temp.0);
    let boundary = START + HOUR;
    // Due file orari di 2500 campioni: ogni blocco è di 1000 righe.
    let first: Vec<Point> = (0..2500)
        .map(|i| sample(boundary - 20 * SECOND, i))
        .collect();
    let second: Vec<Point> = (0..2500).map(|i| sample(boundary, i)).collect();
    write_samples(&mut w, START, &first);
    write_samples(&mut w, boundary, &second);
    let night = load(&finish(w, boundary + 30 * SECOND));
    let all = [first.clone(), second].concat();

    for (from, to) in [
        (first[0].ns, first[10].ns),
        (first[990].ns, first[1010].ns),
        (first[2400].ns, boundary + SECOND),
        (boundary + 19 * SECOND, boundary + 30 * SECOND),
        (START, boundary + 30 * SECOND),
    ] {
        let found = night.ecg_samples(from, to).unwrap();
        assert!(!found.is_empty());
        assert_eq!(found, between(&all, from, to));
    }
    assert_eq!(night.ecg_samples(START, START + SECOND).unwrap(), []);
}

#[test]
fn campioni_con_file_sovrapposti_e_ore_all_indietro() {
    let temp = TempDir::new();
    let mut w = writer(&temp.0);
    let boundary = START + HOUR;
    let late: Vec<Point> = (0..1500).map(|i| sample(boundary, i)).collect();
    // Scritti dopo, nel file dell'ora successiva, ma più vecchi e poi sovrapposti.
    let back: Vec<Point> = (0..1500)
        .map(|i| sample(boundary - 5 * SECOND + 1, i))
        .collect();
    write_samples(&mut w, START, &late);
    write_samples(&mut w, boundary, &back);
    let night = load(&finish(w, boundary + 30 * SECOND));
    let mut all = [late, back].concat();
    all.sort_by_key(|p| p.ns);

    let (from, to) = (boundary - 2 * SECOND, boundary + 8 * SECOND);
    assert_eq!(
        night.ecg_samples(from, to).unwrap(),
        between(&all, from, to)
    );
}

#[test]
fn campioni_validi_prima_della_riga_rovinata() {
    let temp = TempDir::new();
    let mut w = writer(&temp.0);
    let valid: Vec<Point> = (0..1500).map(|i| sample(START, i)).collect();
    write_samples(&mut w, START, &valid);
    let folder = interrupt(w);
    append(&folder, "000_ecg.csv", "rovinata\n");
    let night = load(&folder);

    assert_eq!(night.unreadable, ["000_ecg.csv"]);
    let found = night.ecg_samples(START, START + HOUR).unwrap();
    assert_eq!(found, between(&valid, START, START + HOUR));
}

#[test]
fn campioni_di_un_file_cancellato_accorciato_o_cambiato_danno_errore() {
    let temp = TempDir::new();
    let mut w = writer(&temp.0);
    let samples: Vec<Point> = (0..1500).map(|i| sample(START, i)).collect();
    write_samples(&mut w, START, &samples);
    let folder = finish(w, START + 20 * SECOND);
    let path = folder.join("000_ecg.csv");
    let text = fs::read(&path).unwrap();
    // Anche un tratto che sta prima del punto cambiato.
    let read = |night: &Night| night.ecg_samples(START, START + SECOND);

    let night = load(&folder);
    fs::write(&path, &text[..text.len() / 2]).unwrap();
    assert!(read(&night).is_err());

    fs::write(&path, &text).unwrap();
    let night = load(&folder);
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    let file = fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(later).unwrap();
    assert!(read(&night).is_err());

    let night = load(&folder);
    assert!(read(&night).is_ok());
    fs::remove_file(&path).unwrap();
    assert!(read(&night).is_err());
}
