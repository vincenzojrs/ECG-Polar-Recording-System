//! Annotazioni scritte dopo la registrazione, sulla sessione aperta nella libreria.

mod common;

use common::{info, read, TempDir};
use polarpap::library::Library;
use polarpap::session::{SessionWriter, Stream};
use polarpap::view::{Annotazione, Detail};
use std::path::{Path, PathBuf};

const SECOND: i64 = 1_000_000_000;

/// L'istante di un'ora locale di Roma.
fn at(local: &str) -> i64 {
    let time: jiff::civil::DateTime = local.parse().unwrap();
    let zoned = time.in_tz("Europe/Rome").unwrap();
    i64::try_from(zoned.timestamp().as_nanosecond()).unwrap()
}

/// Dalle 22:15:00.25 alle 05:56:20, con un battito nel collegamento 1 alle 22:15:10
/// e uno nel 2 alle 23:00:00.
fn session(parent: &Path) -> PathBuf {
    let start = at("2026-01-15T22:15:00") + SECOND / 4;
    let mut w = SessionWriter::new(parent, start, "Polar H10 finta", &info()).unwrap();
    for (ns, segment) in [
        (at("2026-01-15T22:15:10"), "1"),
        (at("2026-01-15T23:00:00"), "2"),
    ] {
        let fields = [&ns.to_string(), "", "55", "true", segment, "test"];
        w.row(Stream::Hr, ns, &fields).unwrap();
    }
    w.finish(at("2026-01-16T05:56:20"), "completed").unwrap();
    w.directory().to_path_buf()
}

fn open(folder: &Path) -> (Library, Detail) {
    let library = Library::default();
    let detail = library.open_path(folder).unwrap();
    (library, detail)
}

/// Inizio, fine, tipo e nota di ogni riga.
fn rows(list: &[Annotazione]) -> Vec<(&str, Option<&str>, &str, Option<&str>)> {
    list.iter()
        .map(|a| {
            (
                a.inizio.as_str(),
                a.fine.as_deref(),
                a.tipo.as_str(),
                a.nota.as_deref(),
            )
        })
        .collect()
}

#[test]
fn istante_e_intervallo_creati_modificati_e_rimossi_restano_alla_riapertura() {
    let temp = TempDir::new();
    let folder = session(&temp.0);
    let (library, detail) = open(&folder);
    let key = &detail.chiave;
    let note = "Alzato, \"per bere\"\npoi di nuovo giù";

    library
        .save_annotation(key, None, "23:40:00", "23:52:00", "awakening", note)
        .unwrap();
    let list = library
        .save_annotation(key, None, "22:50:10", "", "movement", "")
        .unwrap();
    let both = [
        ("22:50:10", None, "Movimento", None),
        ("23:40:00", Some("23:52:00"), "Risveglio", Some(note)),
    ];
    assert_eq!(rows(&list), both);
    assert!(list
        .iter()
        .all(|a| a.modificabile && a.origine == "Manuale"));
    assert_eq!(rows(&open(&folder).1.annotazioni), both);
    assert!(read(&folder, "annotations.csv").starts_with(&format!(
        "start_unix_ns,type,end_unix_ns,value,quality,segment\n{},movement,,\"\",manual,1\n",
        at("2026-01-15T22:50:10")
    )));

    let id = list[1].id;
    let list = library
        .save_annotation(key, Some(id), "23:41:00", "", "manual", "è tardi")
        .unwrap();
    assert_eq!(list[1].id, id);
    let changed = [both[0], ("23:41:00", None, "Nota", Some("è tardi"))];
    assert_eq!(rows(&list), changed);
    assert_eq!(rows(&open(&folder).1.annotazioni), changed);

    let list = library.remove_annotation(key, id).unwrap();
    assert_eq!(rows(&list), both[..1]);
    let list = library.remove_annotation(key, list[0].id).unwrap();
    assert!(list.is_empty());
    assert_eq!(
        read(&folder, "annotations.csv"),
        "start_unix_ns,type,end_unix_ns,value,quality,segment\n"
    );
}
