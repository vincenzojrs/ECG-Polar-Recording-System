//! Lo Shift temporale ricordato in `polarpap.json`, su cartelle sintetiche.

mod common;

use common::{archive, json, session, TempDir, START};
use polarpap::library::{Library, Request};
use polarpap::view::Detail;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const FILE: &str = "polarpap.json";
const TMP: &str = ".polarpap.json.tmp";

fn open(library: &Library, path: &Path) -> Detail {
    library.open_path(path).unwrap()
}

/// Tutti i file di una cartella, con il contenuto.
fn files(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.path().is_file())
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            (name, fs::read(entry.path()).unwrap())
        })
        .collect()
}

fn saved(folder: &Path) -> serde_json::Value {
    serde_json::from_slice(&fs::read(folder.join(FILE)).unwrap()).unwrap()
}

#[test]
fn lo_shift_si_ritrova_con_il_segno_ed_e_di_una_sola_sessione() {
    let temp = TempDir::new();
    let first = session(&temp.0, START);
    let second = session(&temp.0, START + 7200 * common::SECOND);
    let library = Library::default();

    let detail = open(&library, &first);
    assert_eq!((detail.scarto.secondi, detail.scarto.avviso), (0, None));
    library.save_shift(&detail.chiave, -150).unwrap();
    assert_eq!(
        fs::read_to_string(first.join(FILE)).unwrap(),
        "{\"versione\":1,\"scarto_pap_ns\":\"-150000000000\"}\n"
    );
    let detail = open(&library, &second);
    assert_eq!(detail.scarto.secondi, 0);
    library.save_shift(&detail.chiave, 3600).unwrap();

    let library = Library::default();
    assert_eq!(open(&library, &first).scarto.secondi, -150);
    assert_eq!(open(&library, &second).scarto.secondi, 3600);
}

#[test]
fn lo_shift_di_una_sessione_non_piu_aperta_non_si_scrive_in_un_altra() {
    let temp = TempDir::new();
    let first = session(&temp.0, START);
    let second = session(&temp.0, START + 7200 * common::SECOND);
    let library = Library::default();
    let old = open(&library, &first).chiave;
    open(&library, &second);

    assert!(library.save_shift(&old, 60).is_err());
    assert!(!first.join(FILE).exists() && !second.join(FILE).exists());
}

#[test]
fn a_zero_il_file_non_c_e() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let before = files(&folder);
    let library = Library::default();
    let key = open(&library, &folder).chiave;

    library.save_shift(&key, 0).unwrap();
    assert_eq!(files(&folder), before);
    library.save_shift(&key, 60).unwrap();
    library.save_shift(&key, 0).unwrap();
    assert_eq!(files(&folder), before);
}

#[test]
fn oltre_24_ore_si_rifiuta() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let library = Library::default();
    let key = open(&library, &folder).chiave;

    library.save_shift(&key, -86_400).unwrap();
    for seconds in [86_401, -86_401, i64::MIN] {
        assert_eq!(
            library.save_shift(&key, seconds).unwrap_err(),
            "Shift temporale non valido"
        );
    }
    assert_eq!(saved(&folder)["scarto_pap_ns"], "-86400000000000");
}

#[test]
fn un_file_illeggibile_o_piu_recente_non_si_tocca_mai() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let library = Library::default();
    for content in [
        "",
        "{",
        "[]",
        r#"{"versione":2,"scarto_pap_ns":"1000000000"}"#,
        r#"{"versione":2,"altro":true}"#,
        r#"{"versione":0,"scarto_pap_ns":"1000000000"}"#,
        r#"[1,"60000000000"]"#,
        r#"{"scarto_pap_ns":"1000000000"}"#,
        r#"{"versione":1}"#,
        r#"{"versione":1,"scarto_pap_ns":1000000000}"#,
        r#"{"versione":1,"scarto_pap_ns":"1500000000"}"#,
        r#"{"versione":1,"scarto_pap_ns":"86401000000000"}"#,
        r#"{"versione":1,"scarto_pap_ns":"1000000000","altro":1}"#,
    ] {
        fs::write(folder.join(FILE), content).unwrap();
        let detail = open(&library, &folder);
        assert_eq!(detail.scarto.secondi, 0, "{content}");
        let warning = detail.scarto.avviso.expect(content);
        assert!(warning.contains("non verrà ricordat"), "{warning}");
        for seconds in [60, 0] {
            assert_eq!(
                library.save_shift(&detail.chiave, seconds),
                Err(warning.to_string()),
                "{content}"
            );
        }
        assert_eq!(fs::read_to_string(folder.join(FILE)).unwrap(), content);
    }
    // Diventato illeggibile dopo l'apertura: lo stesso.
    fs::remove_file(folder.join(FILE)).unwrap();
    let key = open(&library, &folder).chiave;
    fs::write(folder.join(FILE), "{").unwrap();
    assert!(library.save_shift(&key, 60).is_err());
    assert_eq!(fs::read_to_string(folder.join(FILE)).unwrap(), "{");
}

#[cfg(unix)]
#[test]
fn un_file_senza_permesso_di_lettura_non_si_tocca() {
    use std::os::unix::fs::PermissionsExt as _;
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let file = folder.join(FILE);
    let content = r#"{"versione":1,"scarto_pap_ns":"60000000000"}"#;
    fs::write(&file, content).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    let library = Library::default();

    let detail = open(&library, &folder);
    assert_eq!(detail.scarto.secondi, 0);
    assert!(detail.scarto.avviso.is_some());
    for seconds in [120, 0] {
        assert!(library.save_shift(&detail.chiave, seconds).is_err());
    }

    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), content);
}

#[test]
fn una_sessione_non_completata_non_si_scrive() {
    let temp = TempDir::new();
    let library = Library::default();
    for (i, status) in ["write_error", "recording"].into_iter().enumerate() {
        let folder = session(&temp.0, START + i as i64 * 7200 * common::SECOND);
        let mut metadata = json(&folder);
        metadata["status"] = status.into();
        fs::write(folder.join("session.json"), metadata.to_string()).unwrap();
        let key = open(&library, &folder).chiave;

        assert_eq!(
            library.save_shift(&key, 60).unwrap_err(),
            "Lo Shift temporale accetta solo sessioni completate."
        );
        assert!(!folder.join(FILE).exists(), "{status}");
    }
}

#[test]
fn la_scrittura_passa_da_un_file_provvisorio() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let library = Library::default();
    let key = open(&library, &folder).chiave;
    library.save_shift(&key, 60).unwrap();
    // Il provvisorio non si può creare: quello di prima resta intero.
    fs::create_dir(folder.join(TMP)).unwrap();

    let error = library.save_shift(&key, 120).unwrap_err();

    assert!(
        error.starts_with("Non riesco a scrivere polarpap.json"),
        "{error}"
    );
    assert!(
        error.ends_with("poi premi Invio o esci dal campo per riprovare."),
        "{error}"
    );
    assert_eq!(saved(&folder)["scarto_pap_ns"], "60000000000");
}

#[test]
fn un_provvisorio_rimasto_non_da_fastidio_e_non_si_esporta() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    fs::write(folder.join(TMP), "{\"vers").unwrap();
    let library = Library::default();
    let detail = open(&library, &folder);
    assert_eq!((detail.scarto.secondi, detail.scarto.avviso), (0, None));
    let package = export(&library, &detail.chiave, &folder, 0);
    assert!(!entries(&package)
        .keys()
        .any(|n| n.contains("polarpap.json")));
    library.save_shift(&detail.chiave, 60).unwrap();
    assert!(!folder.join(TMP).exists());
}

fn export(library: &Library, key: &str, folder: &Path, seconds: i64) -> PathBuf {
    let request = Request {
        note: true,
        medie: None,
        scarto_s: seconds,
        filtro: false,
    };
    let name = library
        .export_package(key, request, false, &|_| {})
        .unwrap();
    folder.parent().unwrap().join(name)
}

fn entries(package: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut zip = zip::ZipArchive::new(fs::File::open(package).unwrap()).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut entry = zip.by_index(i).unwrap();
            let mut content = Vec::new();
            std::io::Read::read_to_end(&mut entry, &mut content).unwrap();
            (entry.name().unwrap().to_string(), content)
        })
        .collect()
}

#[test]
fn il_pacchetto_e_la_copia_sono_identici_con_e_senza_il_file() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let original = files(&folder);
    let library = Library::default();
    let key = open(&library, &folder).chiave;
    let plain = export(&library, &key, &folder, 0);
    let plain = (fs::read(&plain).unwrap(), fs::remove_file(&plain).unwrap()).0;

    // Scritto a sessione aperta: l'esportazione non la dà per cambiata.
    library.save_shift(&key, -150).unwrap();
    let with = export(&library, &key, &folder, 0);
    assert_eq!(fs::read(with).unwrap(), plain);
    let copy = polarpap::shift::create_shifted_copy(&folder, -150 * common::SECOND).unwrap();
    assert!(!files(&copy).contains_key(FILE));

    let mut after = files(&folder);
    assert!(after.remove(FILE).is_some());
    assert_eq!(after, original);
}

#[test]
fn il_segno_nel_file_e_quello_che_l_esportazione_applica() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let library = Library::default();
    let key = open(&library, &folder).chiave;
    library.save_shift(&key, -150).unwrap();
    let written = saved(&folder)["scarto_pap_ns"].clone();

    let seconds = open(&library, &folder).scarto.secondi;
    let package = entries(&export(&library, &key, &folder, seconds));

    let exported: serde_json::Value = serde_json::from_slice(&package["session.json"]).unwrap();
    assert_eq!(exported["time_shift_offset_ns"], written);
    assert_eq!(
        exported["start_unix_ns"],
        (START - 150 * common::SECOND).to_string()
    );
    assert_eq!(json(&folder)["start_unix_ns"], START.to_string());
}

#[test]
fn da_zip_lo_shift_non_si_ricorda() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let beside = TempDir::new();
    let mut inside: Vec<(String, Vec<u8>)> = files(&folder).into_iter().collect();
    inside.push((
        FILE.into(),
        br#"{"versione":1,"scarto_pap_ns":"60000000000"}"#.to_vec(),
    ));
    let zip = archive(&beside.0.join("notte.zip"), &inside);
    let before = files(&beside.0);
    let library = Library::default();

    let detail = open(&library, &zip);
    assert_eq!((detail.scarto.secondi, detail.scarto.avviso), (0, None));
    library.save_shift(&detail.chiave, 60).unwrap();
    library.save_shift(&detail.chiave, 0).unwrap();

    assert_eq!(files(&beside.0), before);
    assert_eq!(fs::read_dir(&beside.0).unwrap().count(), 1);
}
