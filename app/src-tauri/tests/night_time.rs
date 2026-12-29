//! Tempi su una notte sintetica di 9 ore. Da lanciare a parte:
//! `cargo test --release --locked --test night_time -- --ignored --nocapture`

mod common;

use common::{info, TempDir};
use polarpap::hrv::{Beat, HrvWindow};
use polarpap::library::Library;
use polarpap::night::Night;
use polarpap::session::{number, utc, SessionWriter, Stream};
use polarpap::sessions::scan;
use polarpap::view::{bounds, chart, detail, Metric};
use std::fs::{self, File};
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

const SECOND: i64 = 1_000_000_000;
const START: i64 = 1_790_000_000 * SECOND;
const SECONDS: i64 = 9 * 3600;

fn write_night(w: &mut SessionWriter) {
    w.event(START, "recording_started", "prova").unwrap();
    for s in 0..SECONDS {
        let now = START + s * SECOND;
        let received = now.to_string();
        for i in 0..130 {
            let ns = now + i * SECOND / 130;
            let uv = (i * 37 % 400) - 200;
            let fields = [
                &ns.to_string(),
                &utc(ns),
                &(ns - START).to_string(),
                &uv.to_string(),
                &number(Some(uv as f64 / 1000.0)),
                &received,
                "1",
                "sensor_relative_mac_anchor_estimated",
            ];
            w.row(Stream::Ecg, now, &fields).unwrap();
        }
        let method = "mac_notification_receipt";
        let fields = [&received, &utc(now), "60", "true", "1", method];
        w.row(Stream::Hr, now, &fields).unwrap();
        let fields = [
            &received,
            &utc(now),
            "1024",
            "1000.000000",
            "60",
            &received,
            "true",
            "true",
            "ok",
            "1",
            "cumulative_rr_mac_receipt_anchor_estimated",
        ];
        w.row(Stream::Rr, now, &fields).unwrap();
        if s % 10 == 0 {
            let fields = [&received, &utc(now), &received, "0", "0", "0", "1"];
            w.row(Stream::Clock, now, &fields).unwrap();
        }
        if s % 300 == 299 {
            let start = START + (s - 299) * SECOND;
            let beats = (0..300)
                .map(|i| Beat {
                    ns: start + i * SECOND,
                    raw: 1024,
                    accepted: true,
                    segment: 1,
                })
                .collect();
            w.window(&HrvWindow {
                start_ns: start,
                end_ns: start + 300 * SECOND,
                beats,
                complete: true,
            })
            .unwrap();
        }
    }
    w.finish(START + SECONDS * SECOND, "completed").unwrap();
}

#[test]
#[ignore = "scrive circa 570 MB"]
fn notte_di_nove_ore_entro_due_secondi() {
    let temp = TempDir::new();
    let parent = temp.0.join("notte");
    let mut w = SessionWriter::new(&parent, START, "Polar H10 finta", &info()).unwrap();
    write_night(&mut w);
    let bytes: u64 = fs::read_dir(w.directory())
        .unwrap()
        .map(|entry| entry.unwrap().metadata().unwrap().len())
        .sum();
    println!("notte: {} MB", bytes / 1_000_000);

    for attempt in ["prima", "seconda"] {
        let clock = Instant::now();
        let summary = scan(&parent, None).unwrap().remove(0);
        let night = Night::load(summary).unwrap();
        let loaded = clock.elapsed();
        // La vista completa: dettaglio e grafici di tutta la notte.
        let (from, to) = bounds(&night);
        let page = detail(&night);
        let full = chart(&night, from, to, 4000, Metric::Rmssd, true);
        let elapsed = clock.elapsed();
        println!(
            "elenco e caricamento, {attempt} volta: {loaded:?}; con la vista completa: {elapsed:?}"
        );
        assert_eq!(page.battito_medio, Some(60));
        assert_eq!(full.ecg.tratti.iter().map(Vec::len).sum::<usize>(), 4000);
        assert!(night.unreadable.is_empty());
        assert_eq!(night.hr.len(), SECONDS as usize);
        assert_eq!(night.ecg.len(), SECONDS as usize * 10);
        assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
    }

    let many = temp.0.join("elenco");
    for n in 0..30 {
        let start = START + n * 24 * 3600 * SECOND;
        let mut w = SessionWriter::new(&many, start, "Polar H10 finta", &info()).unwrap();
        // Nove ore di file, con gli eventi di una notte.
        for minute in 0..9 * 60 {
            let ns = start + minute * 60 * SECOND;
            w.event(ns, "firmware", "prova").unwrap();
        }
        w.finish(start + SECONDS * SECOND, "completed").unwrap();
    }
    let clock = Instant::now();
    let list = scan(&many, None).unwrap();
    println!("elenco di 30 sessioni: {:?}", clock.elapsed());
    assert_eq!(list.len(), 30);

    last_thirty_seconds(w.directory(), "cartella");

    // Misure su ZIP: stessa notte di 9 ore e stesso elenco di 30 sessioni.
    let night_zip = temp.0.join("notte.zip");
    {
        let mut zip = ZipWriter::new(File::create(&night_zip).unwrap());
        add_folder_to_zip(&mut zip, w.directory(), "notte/");
        zip.finish().unwrap();
    }
    println!(
        "notte ZIP: {} MB",
        fs::metadata(&night_zip).unwrap().len() / 1_000_000
    );
    let clock = Instant::now();
    let summary = scan(&night_zip, None).unwrap().remove(0);
    let night = Night::load(summary).unwrap();
    let loaded = clock.elapsed();
    let (from, to) = bounds(&night);
    let page = detail(&night);
    let full = chart(&night, from, to, 4000, Metric::Rmssd, true);
    let elapsed = clock.elapsed();
    println!("elenco e caricamento da ZIP: {loaded:?}; con la vista completa: {elapsed:?}");
    assert_eq!(page.battito_medio, Some(60));
    assert_eq!(full.ecg.tratti.iter().map(Vec::len).sum::<usize>(), 4000);
    assert!(night.unreadable.is_empty());
    assert_eq!(night.hr.len(), SECONDS as usize);
    assert_eq!(night.ecg.len(), SECONDS as usize * 10);

    last_thirty_seconds(&night_zip, "ZIP");

    let many_zip = temp.0.join("elenco.zip");
    {
        let mut zip = ZipWriter::new(File::create(&many_zip).unwrap());
        for entry in fs::read_dir(&many).unwrap() {
            let entry = entry.unwrap();
            let prefix = format!("{}/", entry.file_name().to_string_lossy());
            add_folder_to_zip(&mut zip, &entry.path(), &prefix);
        }
        zip.finish().unwrap();
    }
    let clock = Instant::now();
    let list = scan(&many_zip, None).unwrap();
    println!("elenco di 30 sessioni da ZIP: {:?}", clock.elapsed());
    assert_eq!(list.len(), 30);
}

/// Gli ultimi 30 secondi con i campioni originali, entro 500 ms e uguali ai generati.
fn last_thirty_seconds(path: &Path, what: &str) {
    let library = Library::default();
    library.open_path(path).unwrap();
    let end = (START + SECONDS * SECOND) / 1_000_000;
    let last = (end - 30_000, end);
    let clock = Instant::now();
    let page = library
        .chart(Some(last), 800, Metric::Rmssd, true, Default::default())
        .unwrap();
    let elapsed = clock.elapsed();
    println!("ultimi 30 secondi da {what}: {elapsed:?}");
    assert!(page.ecg_originale);
    let points = page.ecg.tratti.concat();
    assert_eq!(points.len(), 3900);
    let expected = (SECONDS - 30..SECONDS).flat_map(|s| {
        (0..130).map(move |i| {
            let ns = START + s * SECOND + i * SECOND / 130;
            let mv = ((i * 37 % 400) - 200) as f64 / 1000.0;
            [(ns / 1_000_000) as f64, mv, mv]
        })
    });
    assert!(points.into_iter().eq(expected));
    assert!(elapsed < Duration::from_millis(500), "{elapsed:?}");
}

fn add_folder_to_zip(zip: &mut ZipWriter<File>, folder: &Path, prefix: &str) {
    let options = SimpleFileOptions::default();
    for entry in fs::read_dir(folder).unwrap() {
        let entry = entry.unwrap();
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        zip.start_file(name, options).unwrap();
        let mut file = File::open(entry.path()).unwrap();
        io::copy(&mut file, zip).unwrap();
    }
}
