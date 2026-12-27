mod common;

use common::{info, json, read, TempDir};
use polarpap::hrv::{Beat, WindowAccumulator};
use polarpap::session::{csv, number, utc, SessionWriter, Stream};

const START: i64 = 1_790_000_000_000_000_000;

#[test]
fn testi_e_numeri_come_nell_app_swift() {
    assert_eq!(csv("x,y"), "\"x,y\"");
    assert_eq!(csv("5.0.0\0"), "\"5.0.0\"");
    assert_eq!(number(Some(1000.0 / 3.0)), "333.333333");
    assert_eq!(number(Some(0.0)), "0.000000");
    assert_eq!(number(Some(f64::NAN)), "");
    assert_eq!(number(None), "");
    // Swift passa da un Double in secondi e arrotonda al millisecondo.
    assert_eq!(utc(999_999_999), "1970-01-01T00:00:01.000Z");
    assert_eq!(utc(START), "2026-09-21T14:13:20.000Z");
    assert_eq!(utc(START + 123_000_000), "2026-09-21T14:13:20.123Z");
    assert_eq!(utc(START + 2_999_900), "2026-09-21T14:13:20.003Z");
}

#[test]
fn rotazione_oraria_virgolette_e_chiusura() {
    let temp = TempDir::new();
    let mut writer = SessionWriter::new(&temp.0, START, "Synthetic", &info()).unwrap();
    let folder = writer.directory().to_path_buf();
    let name = folder.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with("SYNTHETIC-PolarPAP-2026-09-21T14-13-20.000Z-"));
    assert_eq!(json(&folder)["status"], "recording");

    writer
        .event(START, "test_event", "a,b\n\"quoted\"")
        .unwrap();
    let mut accumulator = WindowAccumulator::new(START);
    accumulator.append(Beat {
        ns: START + 1_000_000_000,
        raw: 1024,
        accepted: true,
        segment: 1,
    });
    for window in accumulator.advance(START + 300_000_000_000) {
        writer.window(&window).unwrap();
    }
    writer
        .event(START + 3_600_000_000_000, "rotation", "hour one")
        .unwrap();
    // Un R-R stimato può cadere prima dell'ora già chiusa: non si riapre il file.
    writer
        .row(Stream::Hr, START + 3_599_000_000_000, &["late"])
        .unwrap();
    writer
        .finish(START + 3_601_000_000_000, "completed")
        .unwrap();

    for file in ["000_ecg.csv", "001_ecg.csv", "000_hrv.csv", "001_clock.csv"] {
        assert!(folder.join(file).exists(), "{file}");
    }
    assert!(read(&folder, "000_events.csv").contains("\"a,b\n\"\"quoted\"\"\""));
    assert!(read(&folder, "001_hr.csv").ends_with("late\n"));
    assert!(read(&folder, "000_hrv.csv").contains(",300.000000,true,1,1,"));
    let metadata = json(&folder);
    assert_eq!(metadata["status"], "completed");
    assert_eq!(metadata["synthetic"], true);
    assert_eq!(metadata["schema_version"], 1);
    assert_eq!(
        metadata["end_unix_ns"],
        (START + 3_601_000_000_000).to_string()
    );
    assert!(writer.event(START, "late", "no").is_err());
}

#[test]
fn non_sovrascrive_un_file_esistente() {
    let temp = TempDir::new();
    let mut writer = SessionWriter::new(&temp.0, START, "Synthetic", &info()).unwrap();
    let folder = writer.directory().to_path_buf();
    std::fs::write(folder.join("001_rr.csv"), "intatto").unwrap();
    assert!(writer
        .event(START + 3_600_000_000_000, "rotation", "")
        .is_err());
    writer
        .finish(START + 3_600_000_000_000, "write_error")
        .unwrap();
    assert_eq!(read(&folder, "001_rr.csv"), "intatto");
    assert_eq!(json(&folder)["status"], "write_error");
}
