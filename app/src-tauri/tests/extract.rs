//! Estrazione di una sessione aperta da ZIP, con archivi sintetici.

mod common;

use common::{archive, corrupt_entry_payload, entries, session, TempDir, SECOND, START};
use polarpap::extract::extract;
use polarpap::sessions::scan;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Nome e byte di tutto ciò che sta in `folder`, nascosti compresi.
fn files(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    fs::read_dir(folder)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            (name, fs::read(entry.path()).unwrap())
        })
        .collect()
}

fn empty(parent: &Path, name: &str) -> PathBuf {
    let folder = parent.join(name);
    fs::create_dir(&folder).unwrap();
    folder
}

/// Estrae la prima sessione dell'elenco di `zip`.
fn first(zip: &Path, parent: &Path) -> Result<PathBuf, String> {
    extract(&scan(zip, None).unwrap()[0], parent)
}

fn nothing(folder: &Path) -> bool {
    fs::read_dir(folder).unwrap().next().is_none()
}

#[test]
fn estrae_i_file_identici() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    fs::write(folder.join("anomalies.csv"), "start_unix_ns,type\n").unwrap();
    let zip = archive(&temp.0.join("archivio.zip"), &entries(&folder, "notte/"));
    let before = fs::read(&zip).unwrap();
    let parent = empty(&temp.0, "fuori");

    let made = first(&zip, &parent).unwrap();

    assert_eq!(made, parent.join("notte"));
    assert_eq!(files(&made), files(&folder));
    assert_eq!(fs::read(&zip).unwrap(), before);
    assert_eq!(fs::read_dir(&parent).unwrap().count(), 1);
}

#[test]
fn solo_la_sessione_scelta() {
    let temp = TempDir::new();
    let old = session(&temp.0, START);
    let new = session(&temp.0, START + 7200 * SECOND);
    let mut all = entries(&old, "vecchia/");
    all.extend(entries(&new, "notte/"));
    for extra in [
        "notte/altro/dentro.csv",
        "notte/.DS_Store",
        "__MACOSX/notte/._session.json",
        "sciolto.txt",
    ] {
        all.push((extra.into(), b"spazzatura".to_vec()));
    }
    let zip = archive(&temp.0.join("archivio.zip"), &all);
    let parent = empty(&temp.0, "fuori");

    let made = first(&zip, &parent).unwrap();

    assert_eq!(made, parent.join("notte"));
    assert_eq!(files(&made), files(&new));
}

#[test]
fn non_sovrascrive() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let zip = archive(&temp.0.join("archivio.zip"), &entries(&folder, "notte/"));
    let parent = empty(&temp.0, "fuori");
    // Anche una cartella vuota, che la rinomina sostituirebbe.
    let taken = empty(&parent, "notte");

    let made = first(&zip, &parent).unwrap();

    assert_eq!(made, parent.join("notte-2"));
    assert!(nothing(&taken));
    assert_eq!(first(&zip, &parent).unwrap(), parent.join("notte-3"));
}

#[test]
fn archivio_senza_cartella_interna() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let zip = archive(&temp.0.join("mia notte.zip"), &entries(&folder, ""));
    let parent = empty(&temp.0, "fuori");

    let made = first(&zip, &parent).unwrap();

    assert_eq!(made, parent.join("mia notte"));
    assert_eq!(files(&made), files(&folder));
}

#[test]
fn voce_rovinata_non_lascia_nulla() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let zip = archive(&temp.0.join("rotto.zip"), &entries(&folder, "notte/"));
    let mut raw = fs::read(&zip).unwrap();
    corrupt_entry_payload(&mut raw, "notte/000_hr.csv");
    fs::write(&zip, raw).unwrap();
    let parent = empty(&temp.0, "fuori");

    let reason = first(&zip, &parent).unwrap_err();

    assert_eq!(
        reason,
        "L'archivio ZIP è rovinato o non valido: non ho estratto nulla."
    );
    assert!(nothing(&parent));
}

#[test]
fn nome_pericoloso() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let mut all = entries(&folder, "notte/");
    all.push(("notte/a\\..\\x.csv".into(), b"fuori".to_vec()));
    let zip = archive(&temp.0.join("archivio.zip"), &all);
    let parent = empty(&temp.0, "fuori");

    let reason = first(&zip, &parent).unwrap_err();

    assert_eq!(
        reason,
        "L'archivio ZIP contiene un nome non valido: non ho estratto nulla."
    );
    assert!(nothing(&parent));
}
