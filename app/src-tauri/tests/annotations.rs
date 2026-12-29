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

const HEADER: &str = "start_unix_ns,type,end_unix_ns,value,quality,segment\n";

#[test]
fn correggere_la_nota_non_sposta_inizio_fine_e_segmento() {
    let temp = TempDir::new();
    let folder = session(&temp.0);
    // Ore con le frazioni, e un segmento diverso da quello che darebbero i dati.
    let (start, end) = (
        at("2026-01-15T23:40:00") + 123,
        at("2026-01-15T23:40:00") + 456,
    );
    std::fs::write(
        folder.join("annotations.csv"),
        format!("{HEADER}{start},manual,{end},\"\",manual,7\n"),
    )
    .unwrap();
    let (library, detail) = open(&folder);
    let id = detail.annotazioni[0].id;

    library
        .save_annotation(
            &detail.chiave,
            Some(id),
            "23:40:00",
            "23:40:00",
            "manual",
            "tosse",
        )
        .unwrap();
    assert_eq!(
        read(&folder, "annotations.csv"),
        format!("{HEADER}{start},manual,{end},\"tosse\",manual,7\n")
    );

    // Con un inizio nuovo il segmento è quello dell'ultimo dato fino a lì.
    library
        .save_annotation(&detail.chiave, Some(id), "22:30:00", "", "manual", "tosse")
        .unwrap();
    let start = at("2026-01-15T22:30:00");
    assert_eq!(
        read(&folder, "annotations.csv"),
        format!("{HEADER}{start},manual,,\"tosse\",manual,1\n")
    );
}

#[test]
fn il_segmento_e_quello_dell_ultimo_dato_fino_all_inizio() {
    let temp = TempDir::new();
    let folder = session(&temp.0);
    let (library, detail) = open(&folder);
    // Prima di ogni dato, sul secondo di un dato, dopo l'ultimo.
    for time in ["22:15:00", "23:00:00", "23:30:00"] {
        library
            .save_annotation(&detail.chiave, None, time, "", "manual", "")
            .unwrap();
    }
    let segments: Vec<String> = read(&folder, "annotations.csv")
        .lines()
        .skip(1)
        .map(|row| row.rsplit(',').next().unwrap().into())
        .collect();
    assert_eq!(segments, ["1", "2", "2"]);
}

#[test]
fn ore_non_valide_fuori_dalla_notte_o_uguali_sono_rifiutate() {
    let temp = TempDir::new();
    let folder = session(&temp.0);
    let (library, detail) = open(&folder);
    let save = |inizio: &str, fine: &str| {
        library.save_annotation(&detail.chiave, None, inizio, fine, "manual", "")
    };
    let format = "Scrivi le ore nel formato hh:mm:ss.";
    let outside = "L'ora non è nella notte registrata.";
    for (inizio, fine, error) in [
        ("", "", format),
        ("23:00", "", format),
        ("23:00:00", "24:00:00", format),
        ("12:00:00", "", outside),
        ("05:56:21", "", outside),
        ("23:00:00", "22:59:59", outside),
        ("23:00:00", "06:00:00", outside),
        (
            "23:00:00",
            "23:00:00",
            "La fine è uguale all'inizio: lasciala vuota per un istante.",
        ),
    ] {
        assert_eq!(
            save(inizio, fine).err().as_deref(),
            Some(error),
            "{inizio} {fine}"
        );
    }
    assert!(!folder.join("annotations.csv").exists());
    assert!(library
        .save_annotation(&detail.chiave, None, "23:00:00", "", "rumore", "")
        .is_err());

    // I bordi della notte, un secondo di durata e la mezzanotte.
    save("22:15:00", "").unwrap();
    save("05:56:20", "").unwrap();
    save("23:00:00", "23:00:01").unwrap();
    save("23:59:00", "00:01:00").unwrap();
    assert!(read(&folder, "annotations.csv").contains(&format!(
        "{},manual,{},",
        at("2026-01-15T23:59:00"),
        at("2026-01-16T00:01:00")
    )));
}
