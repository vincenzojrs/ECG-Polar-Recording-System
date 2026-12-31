//! Il pacchetto ZIP di Esporta, dalla sessione sintetica di riferimento.

mod common;

use common::{read, TempDir};
use polarpap::night::Night;
use polarpap::package::{export, Options};
use polarpap::sessions::{scan, State};
use polarpap::shift::create_copy;
use polarpap::view::Averages;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const OFFSET: i64 = 90_000_000_000;

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn files(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    names(folder)
        .into_iter()
        .map(|n| (n.clone(), fs::read(folder.join(n)).unwrap()))
        .collect()
}

/// La sessione di riferimento, copiata in una cartella temporanea.
fn source(temp: &TempDir) -> PathBuf {
    let folder = temp.0.join("originale");
    fs::create_dir(&folder).unwrap();
    let expected = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Tests/golden/expected");
    for (name, content) in files(&expected) {
        fs::write(folder.join(name), content).unwrap();
    }
    folder
}

fn load(path: &Path) -> Night {
    Night::load(scan(path, None).unwrap().remove(0)).unwrap()
}

fn options(offset_ns: i64) -> Options {
    Options {
        notes: false,
        averages: Averages::default(),
        offset_ns,
        drop_backward_rr: false,
    }
}

fn make(night: &Night, options: &Options) -> Result<PathBuf, String> {
    export(night, options, &|_| {}, &AtomicBool::new(false))
}

fn unzip(path: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut zip = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut entry = zip.by_index(i).unwrap();
            let mut content = Vec::new();
            entry.read_to_end(&mut content).unwrap();
            (entry.name().unwrap().into_owned(), content)
        })
        .collect()
}

#[test]
fn senza_scarto_i_csv_sono_identici() {
    let temp = TempDir::new();
    let source = source(&temp);
    let package = make(&load(&source), &options(0)).unwrap();

    assert_eq!(package.parent(), Some(temp.0.as_path()));
    let name = package.file_name().unwrap().to_str().unwrap();
    assert!(name.len() == 28 && name.ends_with("_export.zip"), "{name}");
    assert!(unzip(&package) == files(&source), "file diversi");
    assert_eq!(names(&temp.0), [name, "originale"]);
}

#[test]
fn con_scarto_i_csv_sono_identici_alla_copia_shifted() {
    for (offset, filter) in [(OFFSET, false), (OFFSET, true), (0, true)] {
        let temp = TempDir::new();
        let source = source(&temp);
        // Una riga R-R che torna indietro, e una nota istantanea.
        let rr = read(&source, "001_rr.csv");
        let first = rr.lines().nth(1).unwrap().to_string();
        fs::write(source.join("001_rr.csv"), format!("{rr}{first}\n")).unwrap();
        let note = "start_unix_ns,type,end_unix_ns,value,quality,segment\n1790000010000000000,manual,,\"nota, finta\",manual,1\n";
        fs::write(source.join("annotations.csv"), note).unwrap();

        let made = make(
            &load(&source),
            &Options {
                notes: true,
                drop_backward_rr: filter,
                ..options(offset)
            },
        );
        let package = unzip(&made.unwrap());
        let copy = create_copy(&source, offset, filter, &|_, _| {}).unwrap();
        let copy = files(&copy.folder);

        assert_eq!(
            package.keys().collect::<Vec<_>>(),
            copy.keys().collect::<Vec<_>>()
        );
        for name in copy.keys().filter(|n| n.ends_with(".csv")) {
            let mut expected = copy[name].clone();
            // La proposta di battito della sessione di riferimento entra come confermata.
            if name == "annotations.csv" {
                let proposal = format!(
                    "{},anomaly_hr,{},\"118 bpm, mediana 60 bpm\",confirmed,3\n",
                    1_790_000_051_177_456_789 + offset,
                    1_790_000_057_552_456_790 + offset
                );
                expected.extend(proposal.into_bytes());
            }
            assert!(
                package[name] == expected,
                "{name}, {offset}, {filter}: byte diversi"
            );
        }
        let value = |bytes: &[u8]| {
            let mut value: serde_json::Value = serde_json::from_slice(bytes).unwrap();
            let object = value.as_object_mut().unwrap();
            object.remove("time_shift_created_at_unix_ns");
            value
        };
        assert_eq!(
            value(&package["session.json"]),
            value(&copy["session.json"])
        );
    }
}

fn session(package: &Path) -> serde_json::Value {
    serde_json::from_slice(&unzip(package)["session.json"]).unwrap()
}

#[test]
fn medie_in_session_json() {
    for offset in [0, OFFSET] {
        let temp = TempDir::new();
        let averages = Averages {
            hr: Some(300),
            rr: Some(60),
            hrv: Some(3),
        };
        let options = Options {
            averages,
            ..options(offset)
        };
        let package = make(&load(&source(&temp)), &options).unwrap();
        let session = session(&package);
        assert_eq!(
            session["moving_averages"],
            serde_json::json!([
                {"signal": "hr", "window_seconds": 300},
                {"signal": "rr", "window_seconds": 60},
                {"signal": "hrv", "window_seconds": 900}
            ])
        );
        assert_eq!(session["schema_version"], 1);
    }
}

#[test]
fn senza_medie_il_campo_non_ce() {
    let temp = TempDir::new();
    let source = source(&temp);
    // Anche se la sessione viene da un pacchetto che le aveva.
    let text = read(&source, "session.json").replacen('{', "{\"moving_averages\": [],", 1);
    fs::write(source.join("session.json"), text).unwrap();
    let package = make(&load(&source), &options(0)).unwrap();
    assert!(session(&package).get("moving_averages").is_none());
}

#[test]
fn anomalies_csv_resta_fuori() {
    let temp = TempDir::new();
    let source = source(&temp);
    let discarded = "start_unix_ns,type\n1790000010000000000,hr_high\n";
    fs::write(source.join("anomalies.csv"), discarded).unwrap();
    let note = "start_unix_ns,type,end_unix_ns,value,quality,segment\n";
    fs::write(source.join("annotations.csv"), note).unwrap();
    let night = load(&source);

    let without = unzip(&make(&night, &options(0)).unwrap());
    assert!(!without.contains_key("annotations.csv") && !without.contains_key("anomalies.csv"));
    let with = make(
        &night,
        &Options {
            notes: true,
            ..options(OFFSET)
        },
    );
    let with = unzip(&with.unwrap());
    assert!(with.contains_key("annotations.csv") && !with.contains_key("anomalies.csv"));
}

#[test]
fn il_secondo_pacchetto_non_sovrascrive() {
    let temp = TempDir::new();
    let night = load(&source(&temp));
    let first = make(&night, &options(0)).unwrap();
    let kept = fs::read(&first).unwrap();
    let second = make(&night, &options(0)).unwrap();
    let third = make(&night, &options(0)).unwrap();

    let stem = first.file_stem().unwrap().to_str().unwrap();
    assert_eq!(second, temp.0.join(format!("{stem}-2.zip")));
    assert_eq!(third, temp.0.join(format!("{stem}-3.zip")));
    assert!(
        fs::read(&first).unwrap() == kept,
        "primo pacchetto cambiato"
    );
    assert_eq!(names(&temp.0).len(), 4);
}

const CHANGED: &str = "La sessione è cambiata o non c'è più: riaprila in Consultazione.";

/// Tutto, scarto, filtro, note e medie.
fn everything() -> Options {
    Options {
        notes: true,
        averages: Averages {
            hr: Some(60),
            rr: None,
            hrv: None,
        },
        offset_ns: OFFSET,
        drop_backward_rr: true,
    }
}

fn append(path: &Path, text: &str) {
    let mut file = fs::OpenOptions::new().append(true).open(path).unwrap();
    file.write_all(text.as_bytes()).unwrap();
}

#[test]
fn errore_di_scrittura_non_lascia_file() {
    let temp = TempDir::new();
    let source = source(&temp);
    // L'ultimo CSV: gli altri sono già nel pacchetto quando l'errore arriva.
    append(
        &source.join("001_rr.csv"),
        "1790000010000000000,x,1,1,60,x,true,true,ok,1,x\n",
    );
    let before = files(&source);

    assert!(make(&load(&source), &options(OFFSET)).is_err());
    assert_eq!(names(&temp.0), ["originale"]);
    assert!(files(&source) == before, "originale modificato");
}

#[cfg(unix)]
#[test]
fn cartella_non_scrivibile_dice_il_rimedio() {
    use std::os::unix::fs::PermissionsExt as _;
    let temp = TempDir::new();
    let night = load(&source(&temp));
    let mode = |mode| fs::set_permissions(&temp.0, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o555);
    let made = make(&night, &options(0));
    mode(0o755);
    assert_eq!(
        made.unwrap_err(),
        "Non riesco a scrivere il pacchetto: controlla il disco e la cartella, poi riprova."
    );
    assert_eq!(names(&temp.0), ["originale"]);
}

#[test]
fn annullato_non_lascia_file() {
    let temp = TempDir::new();
    let night = load(&source(&temp));
    for options in [options(0), everything()] {
        let cancel = AtomicBool::new(false);
        let made = export(
            &night,
            &options,
            &|_| cancel.store(true, Ordering::Relaxed),
            &cancel,
        );
        assert_eq!(made.unwrap_err(), "Esportazione annullata.");
        assert_eq!(names(&temp.0), ["originale"]);
    }
}

#[test]
fn avanzamento_fino_a_cento() {
    let temp = TempDir::new();
    let night = load(&source(&temp));
    for options in [options(0), everything()] {
        let seen = RefCell::new(Vec::new());
        export(
            &night,
            &options,
            &|p| seen.borrow_mut().push(p),
            &AtomicBool::new(false),
        )
        .unwrap();
        let seen = seen.into_inner();
        assert!(seen.windows(2).all(|w| w[0] < w[1]), "{seen:?}");
        assert!(seen.len() > 1 && seen.last() == Some(&100), "{seen:?}");
    }
}

#[test]
fn la_sessione_non_cambia() {
    let temp = TempDir::new();
    let source = source(&temp);
    let note = "start_unix_ns,type,end_unix_ns,value,quality,segment\n";
    fs::write(source.join("annotations.csv"), note).unwrap();
    let before = files(&source);
    make(&load(&source), &everything()).unwrap();
    assert!(files(&source) == before, "originale modificato");
}

#[test]
fn interrotta_write_error_e_zip_rifiutati() {
    let temp = TempDir::new();
    let source = source(&temp);
    let completed = read(&source, "session.json");
    let refused = |night: &Night| make(night, &options(0)).unwrap_err();
    for (status, reason) in [
        ("recording", "Una sessione interrotta non si esporta."),
        (
            "write_error",
            "Una sessione chiusa per errore di scrittura non si esporta.",
        ),
    ] {
        let text = completed.replace("\"completed\"", &format!("\"{status}\""));
        fs::write(source.join("session.json"), text).unwrap();
        assert_eq!(refused(&load(&source)), reason);
    }
    fs::write(source.join("session.json"), completed).unwrap();

    let mut live = load(&source);
    live.summary.state = State::Recording;
    assert_eq!(refused(&live), "Durante una registrazione non si esporta.");

    let archive = temp.0.join("notte.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
    for (name, content) in files(&source) {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(&content).unwrap();
    }
    zip.finish().unwrap();
    assert_eq!(
        refused(&load(&archive)),
        "Per esportare estrai prima l'archivio."
    );
    assert_eq!(names(&temp.0), ["notte.zip", "originale"]);
}

#[test]
fn file_cambiato_dopo_apertura_rifiutato() {
    type Change = fn(&Path);
    let changes: [(&str, Change); 5] = [
        ("campioni", |s| append(&s.join("000_ecg.csv"), "\n")),
        ("metadati", |s| append(&s.join("session.json"), "\n")),
        ("file sparito", |s| {
            fs::remove_file(s.join("001_hr.csv")).unwrap()
        }),
        ("note", |s| append(&s.join("annotations.csv"), "\n")),
        ("cartella sparita", |s| fs::remove_dir_all(s).unwrap()),
    ];
    for (what, change) in changes {
        let temp = TempDir::new();
        let source = source(&temp);
        let note = "start_unix_ns,type,end_unix_ns,value,quality,segment\n";
        fs::write(source.join("annotations.csv"), note).unwrap();
        let night = load(&source);
        change(&source);
        assert_eq!(make(&night, &everything()).unwrap_err(), CHANGED, "{what}");
        assert!(names(&temp.0).len() <= 1, "{what}");
    }
}

#[test]
fn cambiata_durante_l_esportazione_rifiutata() {
    let temp = TempDir::new();
    let source = source(&temp);
    let night = load(&source);
    let changed = Cell::new(false);
    let made = export(
        &night,
        &options(0),
        &|_| {
            if !changed.replace(true) {
                append(&source.join("000_clock.csv"), "\n");
            }
        },
        &AtomicBool::new(false),
    );
    assert_eq!(made.unwrap_err(), CHANGED);
    assert_eq!(names(&temp.0), ["originale"]);
}

#[test]
fn note_illeggibili_solo_se_scelte() {
    let temp = TempDir::new();
    let source = source(&temp);
    fs::write(source.join("annotations.csv"), "rovinato\n").unwrap();
    let night = load(&source);
    assert_eq!(
        make(&night, &everything()).unwrap_err(),
        "annotations.csv non si può leggere: nessun file è stato creato; la sessione non è cambiata."
    );
    make(&night, &options(0)).unwrap();
}

#[test]
fn file_orario_rovinato_o_mancante_non_si_esporta() {
    type Damage = fn(&Path);
    let damages: [(&str, Damage); 2] = [
        ("000_hr.csv", |s| {
            append(&s.join("000_hr.csv"), "rovinata\n")
        }),
        ("001_rr.csv", |s| {
            fs::remove_file(s.join("001_rr.csv")).unwrap()
        }),
    ];
    for (file, damage) in damages {
        for offset in [0, OFFSET] {
            let temp = TempDir::new();
            let source = source(&temp);
            damage(&source);
            assert_eq!(
                make(&load(&source), &options(offset)).unwrap_err(),
                format!("Il file {file} non si può leggere: nessun file è stato creato; la sessione non è cambiata."),
                "{offset}"
            );
            assert_eq!(names(&temp.0), ["originale"]);
        }
    }
}
