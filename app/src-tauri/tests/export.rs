//! Esportazione EDF+ dalla sessione aperta, su cartelle e archivi sintetici.

mod common;

use common::{info, TempDir};
use polarpap::library::Library;
use polarpap::session::{utc, SessionWriter, Stream};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

const SECOND: i64 = 1_000_000_000;
const START: i64 = 1_790_000_000 * SECOND;

/// Due secondi di ECG per ogni tratto, a 10 secondi l'uno dall'altro.
fn session(parent: &Path, tracts: i64) -> PathBuf {
    let mut w = SessionWriter::new(parent, START, "Polar H10 finta", &info()).unwrap();
    for tract in 0..tracts {
        for i in 0..260 {
            let ns = START + tract * 10 * SECOND + i * SECOND / 130;
            let segment = (tract + 1).to_string();
            let fields = [
                &ns.to_string(),
                &utc(ns),
                "0",
                "5",
                "0.005",
                "0",
                &segment,
                "x",
            ];
            w.row(Stream::Ecg, ns, &fields).unwrap();
        }
    }
    w.finish(START + 60 * SECOND, "completed").unwrap();
    w.directory().to_path_buf()
}

fn open(path: &Path) -> (Library, String) {
    let library = Library::default();
    let id = library.list(path, None).unwrap().sessioni[0].id;
    let detail = library.open(id).unwrap();
    (library, detail.chiave)
}

fn export(path: &Path) -> Result<Vec<String>, String> {
    let (library, key) = open(path);
    library.export(&key, &|_| {})
}

/// Nomi e contenuti dei file di una cartella; le sottocartelle senza contenuto.
fn files(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    fs::read_dir(folder)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            (name, fs::read(entry.path()).unwrap_or_default())
        })
        .collect()
}

fn names(folder: &Path) -> Vec<String> {
    files(folder).into_keys().collect()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn accanto_alla_sessione_senza_sovrascrivere() {
    let temp = TempDir::new();
    let folder = session(&temp.0, 1);
    let name = folder.file_name().unwrap().to_str().unwrap();
    let before = files(&folder);
    let (library, key) = open(&folder);

    let note = library.save_annotation(&key, None, "16:13:21", "", "awakening", "sveglio");
    note.unwrap();
    let annotated = files(&folder);
    let steps = std::cell::RefCell::new(Vec::new());
    let made = library
        .export(&key, &|p| steps.borrow_mut().push(p))
        .unwrap();
    assert_eq!(made, [format!("{name}.edf")]);
    assert_eq!(steps.borrow().last(), Some(&100));
    assert!(steps.borrow().is_sorted());
    assert_eq!(
        library.exported_path(&key),
        Some(temp.0.join(format!("{name}.edf")))
    );
    let first = fs::read(temp.0.join(&made[0])).unwrap();
    assert!(text(&first).contains("sveglio"));

    assert_eq!(
        library.export(&key, &|_| {}).unwrap(),
        [format!("{name} (2).edf")]
    );
    assert_eq!(fs::read(temp.0.join(&made[0])).unwrap(), first);
    assert_eq!(
        names(&temp.0),
        [
            name.into(),
            format!("{name} (2).edf"),
            format!("{name}.edf")
        ]
    );
    assert_eq!(files(&folder), annotated);
    assert_eq!(before.len() + 1, annotated.len());
}

#[test]
fn piu_tratti_prendono_insieme_il_numero() {
    let temp = TempDir::new();
    let folder = session(&temp.0, 2);
    let name = folder.file_name().unwrap().to_str().unwrap();
    fs::write(temp.0.join(format!("{name}-2.edf")), "di un altro").unwrap();

    assert_eq!(
        export(&folder).unwrap(),
        [format!("{name} (2)-1.edf"), format!("{name} (2)-2.edf")]
    );
    let other = fs::read(temp.0.join(format!("{name}-2.edf"))).unwrap();
    assert_eq!(other, b"di un altro");
}

#[test]
fn da_zip_accanto_all_archivio() {
    let temp = TempDir::new();
    let source = TempDir::new();
    let folder = session(&source.0, 1);
    for (archive, prefix, made) in [("a.zip", "notte/", "notte.edf"), ("b.zip", "", "b.edf")] {
        let path = temp.0.join(archive);
        let mut zip = ZipWriter::new(File::create(&path).unwrap());
        for (name, data) in files(&folder) {
            zip.start_file(format!("{prefix}{name}"), SimpleFileOptions::default())
                .unwrap();
            zip.write_all(&data).unwrap();
        }
        zip.finish().unwrap();
        let before = fs::read(&path).unwrap();

        assert_eq!(export(&path).unwrap(), [made]);
        assert!(temp.0.join(made).is_file());
        assert_eq!(fs::read(&path).unwrap(), before);
    }
}

/// Con `damage` sulla sessione l'esportazione fallisce e non crea nulla.
fn refused(damage: impl FnOnce(&Path)) -> String {
    let temp = TempDir::new();
    let folder = session(&temp.0, 2);
    damage(&folder);
    let before = (names(&temp.0), files(&folder));
    let error = export(&folder).unwrap_err();
    assert_eq!((names(&temp.0), files(&folder)), before);
    error
}

fn replace(file: &Path, from: &str, to: &str) {
    let content = fs::read_to_string(file).unwrap();
    fs::write(file, content.replacen(from, to, 1)).unwrap();
}

#[test]
fn dati_illeggibili_nessun_file() {
    // Una riga rovinata, un valore oltre i 16 bit nel secondo tratto, un file che manca.
    let error = refused(|f| replace(&f.join("000_ecg.csv"), ",0.005,", ",boh,"));
    assert!(error.contains("ECG"), "{error}");
    let error = refused(|f| {
        let file = f.join("000_ecg.csv");
        replace(&file, ",5,0.005,0,2,", ",40000,40.000,0,2,");
    });
    assert!(error.contains("16 bit"), "{error}");
    refused(|f| fs::remove_file(f.join("000_ecg.csv")).unwrap());
    let error = refused(|f| fs::write(f.join("annotations.csv"), "rotto\n").unwrap());
    assert!(error.contains("annotations.csv"), "{error}");
    // Una riga finale troncata si perderebbe in silenzio.
    refused(|f| {
        let text = "start_unix_ns,type,end_unix_ns,value,quality,segment\n1,manual";
        fs::write(f.join("annotations.csv"), text).unwrap();
    });
    refused(|f| {
        replace(&f.join("session.json"), "\"completed\"", "\"recording\"");
    });
}

#[test]
fn senza_annotazioni_solo_ecg() {
    let temp = TempDir::new();
    let folder = session(&temp.0, 1);
    assert!(!folder.join("annotations.csv").exists());
    let made = export(&folder).unwrap();
    let edf = fs::read(temp.0.join(&made[0])).unwrap();
    // Due record di 260 byte di ECG più i soli tempi dei record; nessuna durata.
    assert!(edf.len() < 768 + 2 * 300);
    assert!(!edf.contains(&0x15));
}

#[test]
fn fallimento_a_meta_nessun_residuo() {
    let temp = TempDir::new();
    let folder = session(&temp.0, 2);
    let name = folder.file_name().unwrap().to_str().unwrap();
    let before = files(&folder);
    let (library, key) = open(&folder);
    // Il secondo nome compare dopo la scelta dei nomi: il primo file va tolto.
    let done = Cell::new(false);
    let error = library.export(&key, &|percent| {
        if percent == 100 && !done.replace(true) {
            fs::write(temp.0.join(format!("{name}-2.edf")), "di un altro").unwrap();
        }
    });
    assert!(error.unwrap_err().starts_with("Non riesco a scrivere"));
    assert_eq!(names(&temp.0), [name.into(), format!("{name}-2.edf")]);
    assert_eq!(files(&folder), before);
    assert_eq!(library.exported_path(&key), None);
}

#[test]
fn da_zip_le_annotazioni_illeggibili_si_dicono() {
    let temp = TempDir::new();
    let folder = session(&temp.0, 1);
    let illegible = |annotations: &str, archive: &str| {
        let path = temp.0.join(archive);
        let mut zip = ZipWriter::new(File::create(&path).unwrap());
        fs::write(folder.join("annotations.csv"), annotations).unwrap();
        for (name, data) in files(&folder) {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(&data).unwrap();
        }
        zip.finish().unwrap();
        let library = Library::default();
        let id = library.list(&path, None).unwrap().sessioni[0].id;
        library.open(id).unwrap().annotazioni_illeggibili
    };
    assert!(illegible("rotto\n", "rotto.zip"));
    let header = "start_unix_ns,type,end_unix_ns,value,quality,segment\n";
    assert!(!illegible(header, "sano.zip"));
}
