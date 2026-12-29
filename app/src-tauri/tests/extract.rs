//! Estrazione di una sessione aperta da ZIP, con archivi sintetici.

mod common;

use common::{archive, corrupt_entry_payload, entries, session, TempDir, SECOND, START};
use polarpap::extract::extract;
use polarpap::library::{Library, SUPERSEDED};
use polarpap::night::Night;
use polarpap::sessions::scan;
use polarpap::view::Detail;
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
    extract(&night(zip), parent, &|| {})
}

/// La notte della prima sessione dell'elenco di `zip`.
fn night(zip: &Path) -> Night {
    Night::load(scan(zip, None).unwrap().remove(0)).unwrap()
}

/// Sessione e scelta della cartella senza nulla in mezzo.
fn extract_open(library: &Library, chiave: &str, parent: &Path) -> Result<Detail, String> {
    let pending = library.begin_extract(chiave)?;
    library.extract(pending, parent, false)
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

#[test]
fn dopo_l_estrazione_si_annota() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let zip = archive(&temp.0.join("notte.zip"), &entries(&folder, "notte/"));
    let parent = empty(&temp.0, "fuori");
    let library = Library::default();
    let before = library.open_path(&zip).unwrap();

    let after = extract_open(&library, &before.chiave, &parent).unwrap();

    assert_eq!(after.chiave, parent.join("notte").display().to_string());
    assert_eq!(after.non_annotabile, None);
    assert_eq!(
        (&after.inizio, &after.durata),
        (&before.inizio, &before.durata)
    );
    assert_eq!(library.reveal_path(), Some(parent.join("notte")));
    library
        .save_annotation(&after.chiave, None, &after.inizio, "", "manual", "prova")
        .unwrap();
}

#[test]
fn archivio_cambiato_non_si_estrae() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let zip = archive(&temp.0.join("notte.zip"), &entries(&folder, "notte/"));
    let parent = empty(&temp.0, "fuori");
    let library = Library::default();
    let detail = library.open_path(&zip).unwrap();
    let reason = "L'archivio ZIP è cambiato o non c'è più: riapri la sessione.";

    let mut all = entries(&folder, "notte/");
    all.push(("notte/altro.txt".into(), b"nuovo".to_vec()));
    archive(&zip, &all);
    let changed = extract_open(&library, &detail.chiave, &parent);
    assert_eq!(changed.err().as_deref(), Some(reason));

    fs::remove_file(&zip).unwrap();
    let gone = extract_open(&library, &detail.chiave, &parent);
    assert_eq!(gone.err().as_deref(), Some(reason));
    assert!(nothing(&parent));
}

#[test]
fn chiave_superata() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let zip = archive(&temp.0.join("notte.zip"), &entries(&folder, "notte/"));
    let parent = empty(&temp.0, "fuori");
    let library = Library::default();
    let detail = library.open_path(&zip).unwrap();
    library.close();

    let refused = extract_open(&library, &detail.chiave, &parent);

    assert_eq!(
        refused.err().as_deref(),
        Some("La sessione aperta è cambiata: nessuna modifica.")
    );
    assert!(nothing(&parent));
}

#[test]
fn archivio_sostituito_durante_la_copia() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let zip = archive(&temp.0.join("notte.zip"), &entries(&folder, "notte/"));
    let night = night(&zip);
    let parent = empty(&temp.0, "fuori");
    // Stessi nomi, altro contenuto: ogni voce resta leggibile e con il CRC giusto.
    let mut other = entries(&folder, "notte/");
    for (_, data) in other.iter_mut().filter(|e| e.0.ends_with(".csv")) {
        data.extend_from_slice(b"altro\n");
    }

    let made = extract(&night, &parent, &|| {
        archive(&zip, &other);
    });

    assert_eq!(
        made.unwrap_err(),
        "L'archivio ZIP è cambiato o non c'è più: riapri la sessione."
    );
    assert!(nothing(&parent));
}

#[test]
fn altra_sessione_aperta_durante_la_scelta() {
    let temp = TempDir::new();
    let old = session(&temp.0, START);
    let new = session(&temp.0, START + 7200 * SECOND);
    let mut all = entries(&old, "vecchia/");
    all.extend(entries(&new, "nuova/"));
    let zip = archive(&temp.0.join("archivio.zip"), &all);
    let parent = empty(&temp.0, "fuori");
    let library = Library::default();
    let rows = library.list(&zip, None).unwrap().sessioni;
    let first = library.open(rows[0].id).unwrap();

    let pending = library.begin_extract(&first.chiave).unwrap();
    // La finestra di scelta è aperta: stesso archivio, quindi stessa chiave.
    let second = library.open(rows[1].id).unwrap();
    assert_eq!(second.chiave, first.chiave);
    let refused = library.extract(pending, &parent, false);

    assert_eq!(refused.err().as_deref(), Some(SUPERSEDED));
    assert!(nothing(&parent));
}

#[test]
fn durante_una_registrazione_non_si_estrae() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let zip = archive(&temp.0.join("notte.zip"), &entries(&folder, "notte/"));
    let parent = empty(&temp.0, "fuori");
    let library = Library::default();
    let detail = library.open_path(&zip).unwrap();

    let pending = library.begin_extract(&detail.chiave).unwrap();
    let refused = library.extract(pending, &parent, true);

    assert_eq!(
        refused.err().as_deref(),
        Some("Durante una registrazione non si estrae.")
    );
    assert!(nothing(&parent));
}
