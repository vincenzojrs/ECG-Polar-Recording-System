//! Sessioni lette da archivi ZIP sintetici: stesso risultato della cartella.

mod common;

use common::{info, TempDir};
use polarpap::library::Library;
use polarpap::night::Night;
use polarpap::session::{utc, SessionWriter, Stream};
use polarpap::sessions::{scan, State};
use polarpap::view::{bounds, chart, detail, Metric};
use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

const SECOND: i64 = 1_000_000_000;
const START: i64 = 1_790_000_000 * SECOND;

/// Dieci minuti di battito ed ECG.
fn session(parent: &Path, start: i64) -> PathBuf {
    let mut w = SessionWriter::new(parent, start, "Polar H10 finta", &info()).unwrap();
    w.event(start, "recording_started", "prova").unwrap();
    for s in 0..600 {
        let ns = start + s * SECOND;
        let at = ns.to_string();
        let mv = format!("0.{}", s % 7);
        let fields = [&at, &utc(ns), "0", "0", &mv, "0", "1", "prova"];
        w.row(Stream::Ecg, ns, &fields).unwrap();
        let fields = [&at, &utc(ns), "60", "true", "1", "prova"];
        w.row(Stream::Hr, ns, &fields).unwrap();
    }
    w.finish(start + 600 * SECOND, "completed").unwrap();
    w.directory().to_path_buf()
}

/// Le voci sono `(nome nell'archivio, contenuto)`.
fn archive(path: &Path, entries: &[(String, Vec<u8>)]) -> PathBuf {
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    for (name, data) in entries {
        zip.start_file(name.as_str(), SimpleFileOptions::default())
            .unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
    path.to_path_buf()
}

/// I file di `folder`, sotto `prefix`.
fn entries(folder: &Path, prefix: &str) -> Vec<(String, Vec<u8>)> {
    fs::read_dir(folder)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            (format!("{prefix}{name}"), fs::read(entry.path()).unwrap())
        })
        .collect()
}

/// I grafici di tutta la notte.
fn whole(path: &Path) -> serde_json::Value {
    let night = Night::load(scan(path, None).unwrap().remove(0)).unwrap();
    let (from, to) = bounds(&night);
    let page = chart(&night, from, to, 600, Metric::Rmssd, true);
    serde_json::to_value(page).unwrap()
}

#[test]
fn zip_uguale_alla_cartella() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let zip = archive(&temp.0.join("notte.zip"), &entries(&folder, "notte/"));
    let page = whole(&zip);
    assert_eq!(page["battito"]["alto"], 60.0);
    assert_eq!(page, whole(&folder));
}

#[test]
fn zip_con_piu_sessioni() {
    let temp = TempDir::new();
    let old = session(&temp.0, START);
    let new = session(&temp.0, START + 7200 * SECOND);
    let mut all = entries(&old, "");
    all.extend(entries(&new, "seconda/"));
    let zip = archive(&temp.0.join("archivio.zip"), &all);

    let list = scan(&zip, None).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].name, "seconda");
    assert_eq!(list[1].name, "archivio.zip");
    assert_eq!(list[0].start_ns, Some(START + 7200 * SECOND));
    assert_eq!(list[1].start_ns, Some(START));

    let library = Library::default();
    let listing = library.list(&zip, None).unwrap();
    assert_eq!(listing.sessioni.len(), 2);
    assert!(listing.sessioni[0].note.contains(&"Da ZIP".to_string()));
    let opened = library.open(listing.sessioni[0].id).unwrap();
    assert_eq!(opened.titolo, "Aperta da archivio ZIP");
    assert_eq!(library.reveal_path(), Some(zip));
}

#[test]
fn voci_del_finder_ignorate() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let mut all = entries(&folder, "notte/");
    all.push((
        "__MACOSX/notte/._session.json".into(),
        b"spazzatura".to_vec(),
    ));
    all.push((
        "__MACOSX/notte/._000_ecg.csv".into(),
        b"spazzatura".to_vec(),
    ));
    all.push(("notte/._session.json".into(), b"spazzatura".to_vec()));
    all.push(("notte/._000_hr.csv".into(), b"spazzatura".to_vec()));
    all.push(("notte/.DS_Store".into(), b"spazzatura".to_vec()));
    let zip = archive(&temp.0.join("finder.zip"), &all);

    let mut list = scan(&zip, None).unwrap();
    assert_eq!(list.len(), 1);
    let summary = list.remove(0);
    assert_eq!(summary.state, State::Completed);
    assert!(summary.unreadable.is_empty());
    let night = Night::load(summary).unwrap();
    assert!(night.unreadable.is_empty());
}

#[test]
fn zip_non_lascia_file() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let box_dir = temp.0.join("archivi");
    fs::create_dir(&box_dir).unwrap();
    let zip = archive(&box_dir.join("notte.zip"), &entries(&folder, "notte/"));
    let before: Vec<_> = fs::read_dir(&box_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();

    let summary = scan(&zip, None).unwrap().remove(0);
    let night = Night::load(summary).unwrap();
    let (from, to) = bounds(&night);
    let _ = detail(&night);
    let _ = chart(&night, from, to, 600, Metric::Rmssd, true);

    let after: Vec<_> = fs::read_dir(&box_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(before, after);
}

#[test]
fn zip_rovinato_da_un_errore() {
    let temp = TempDir::new();
    let bad = temp.0.join("rovinato.zip");
    fs::write(&bad, b"non e un archivio zip valido").unwrap();

    let err = scan(&bad, None).unwrap_err().to_string();
    assert!(err.contains("ZIP") && err.contains("rovinato"), "{err}");

    let lib_err = Library::default().list(&bad, None).err().unwrap();
    assert!(
        lib_err.contains("ZIP") && lib_err.contains("rovinato"),
        "{lib_err}"
    );
}

/// Imposta il bit "encrypted" (bit 0 dei flag) in tutti gli header di un archivio ZIP.
fn mark_encrypted(bytes: &mut [u8]) {
    for i in 0..bytes.len().saturating_sub(10) {
        if &bytes[i..i + 4] == b"PK\x03\x04" {
            bytes[i + 6] |= 0x01;
        } else if &bytes[i..i + 4] == b"PK\x01\x02" {
            bytes[i + 8] |= 0x01;
        }
    }
}

#[test]
fn zip_protetto_da_password_da_un_errore() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let zip = archive(&temp.0.join("protetto.zip"), &entries(&folder, "notte/"));
    let mut raw = fs::read(&zip).unwrap();
    mark_encrypted(&mut raw);
    fs::write(&zip, raw).unwrap();

    let err = scan(&zip, None).unwrap_err().to_string();
    assert!(err.contains("password"), "{err}");

    let lib_err = Library::default().list(&zip, None).err().unwrap();
    assert!(lib_err.contains("password"), "{lib_err}");
}

#[test]
fn session_json_oltre_un_mb_rifiutato() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let mut all = entries(&folder, "notte/");
    let padding = "x".repeat(1_048_576);
    let big_json = format!(
        "{{\"schema_version\":1,\"status\":\"completed\",\"start_unix_ns\":\"{START}\",\"device_name\":\"{padding}\"}}"
    );
    assert!(big_json.len() > 1_048_576);
    for (name, data) in &mut all {
        if name == "notte/session.json" {
            *data = big_json.as_bytes().to_vec();
        }
    }
    let zip = archive(&temp.0.join("enorme.zip"), &all);

    let list = scan(&zip, None).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].state, State::Unreadable);
    assert!(Night::load(list.into_iter().next().unwrap()).is_err());
}

#[test]
fn zip_con_prefisso_punto_barra() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let mut all = entries(&folder, "./");
    all.push(("./.DS_Store".into(), b"spazzatura".to_vec()));
    let zip = archive(&temp.0.join("punto.zip"), &all);

    let mut list = scan(&zip, None).unwrap();
    assert_eq!(list.len(), 1);
    let summary = list.remove(0);
    assert_eq!(summary.name, "punto.zip");
    assert_eq!(summary.state, State::Completed);
    assert!(summary.unreadable.is_empty());
    let night = Night::load(summary).unwrap();
    assert!(night.unreadable.is_empty());
    assert_eq!(night.hr.len(), 600);

    let sub = archive(&temp.0.join("sub.zip"), &entries(&folder, "./notte/"));
    let sub_list = scan(&sub, None).unwrap();
    assert_eq!(sub_list.len(), 1);
    assert_eq!(sub_list[0].name, "notte");
    assert_eq!(sub_list[0].state, State::Completed);

    let mut raw = fs::read(&zip).unwrap();
    mark_encrypted(&mut raw);
    fs::write(&zip, raw).unwrap();
    let err = scan(&zip, None).unwrap_err().to_string();
    assert!(err.contains("password"), "{err}");
}

#[test]
fn session_json_di_un_mb_esatto_accettato() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let mut all = entries(&folder, "notte/");
    let prefix = format!(
        "{{\"schema_version\":1,\"status\":\"completed\",\"start_unix_ns\":\"{START}\",\"device_name\":\""
    );
    let suffix = "\"}";
    let padding = "x".repeat(1_048_576 - prefix.len() - suffix.len());
    let exact_json = format!("{prefix}{padding}{suffix}");
    assert_eq!(exact_json.len(), 1_048_576);
    for (name, data) in &mut all {
        if name == "notte/session.json" {
            *data = exact_json.as_bytes().to_vec();
        }
    }
    let zip = archive(&temp.0.join("esatto.zip"), &all);

    let mut list = scan(&zip, None).unwrap();
    assert_eq!(list.len(), 1);
    let summary = list.remove(0);
    assert_eq!(summary.state, State::Completed);
    assert_eq!(summary.device.len(), padding.len());
    assert!(Night::load(summary).is_ok());
}

/// Corrompe l'ultimo byte dei dati compressi di `target` lasciando intatta la directory centrale.
fn corrupt_entry_payload(bytes: &mut [u8], target: &str) {
    for i in 0..bytes.len().saturating_sub(30) {
        if &bytes[i..i + 4] == b"PK\x03\x04" {
            let compressed = u32::from_le_bytes(bytes[i + 18..i + 22].try_into().unwrap()) as usize;
            let name_len = u16::from_le_bytes(bytes[i + 26..i + 28].try_into().unwrap()) as usize;
            let extra_len = u16::from_le_bytes(bytes[i + 28..i + 30].try_into().unwrap()) as usize;
            let name_start = i + 30;
            if &bytes[name_start..name_start + name_len] == target.as_bytes() {
                assert!(compressed > 10);
                let data_start = name_start + name_len + extra_len;
                bytes[data_start + compressed - 1] ^= 0xff;
                return;
            }
        }
    }
    panic!("voce {target} non trovata nello ZIP");
}

#[test]
fn csv_corrotto_nello_zip_lascia_gli_altri() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let zip = archive(&temp.0.join("corrotto.zip"), &entries(&folder, "notte/"));
    let mut raw = fs::read(&zip).unwrap();
    corrupt_entry_payload(&mut raw, "notte/000_hr.csv");
    fs::write(&zip, raw).unwrap();

    let summary = scan(&zip, None).unwrap().remove(0);
    assert_eq!(summary.state, State::Completed);
    let night = Night::load(summary).unwrap();
    assert_eq!(night.unreadable, ["000_hr.csv"]);
    assert!(night.hr.is_empty());
    assert_eq!(night.ecg.len(), 600);
}

#[test]
fn campioni_da_zip_uguali_alla_cartella() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let box_dir = temp.0.join("archivi");
    fs::create_dir(&box_dir).unwrap();
    let zip = archive(&box_dir.join("notte.zip"), &entries(&folder, "notte/"));
    let samples = |path: &Path| {
        let night = Night::load(scan(path, None).unwrap().remove(0)).unwrap();
        night
            .ecg_samples(START + 100 * SECOND, START + 130 * SECOND)
            .unwrap()
    };
    let before = fs::read(&zip).unwrap();

    let found = samples(&zip);

    assert_eq!(found.len(), 31);
    assert_eq!(found, samples(&folder));
    assert_eq!(fs::read(&zip).unwrap(), before);
    assert_eq!(fs::read_dir(&box_dir).unwrap().count(), 1);
}

#[test]
fn da_zip_non_si_annota() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let zip = archive(&temp.0.join("notte.zip"), &entries(&folder, "notte/"));
    let before = fs::read(&zip).unwrap();
    let library = Library::default();
    let detail = library.open_path(&zip).unwrap();
    let reason = "Per annotare estrai prima l'archivio.";
    assert_eq!(detail.non_annotabile, Some(reason));
    let saved = library.save_annotation(&detail.chiave, None, "23:00:00", "", "manual", "no");
    assert_eq!(saved.err().as_deref(), Some(reason));
    assert!(library.remove_annotation(&detail.chiave, 1).is_err());
    assert_eq!(fs::read(&zip).unwrap(), before);
}

#[test]
fn da_zip_le_annotazioni_illeggibili_si_dicono() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let illegible = |annotations: &str, name: &str| {
        fs::write(folder.join("annotations.csv"), annotations).unwrap();
        let zip = archive(&temp.0.join(name), &entries(&folder, ""));
        let library = Library::default();
        let id = library.list(&zip, None).unwrap().sessioni[0].id;
        library.open(id).unwrap().annotazioni_illeggibili
    };
    assert!(illegible("rotto\n", "rotto.zip"));
    let header = "start_unix_ns,type,end_unix_ns,value,quality,segment\n";
    assert!(!illegible(header, "sano.zip"));
}
