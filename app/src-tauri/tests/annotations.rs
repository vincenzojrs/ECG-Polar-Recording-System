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

/// Nome e contenuto di ogni file.
fn contents(folder: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .map(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read(path).unwrap())
        })
        .collect();
    files.sort();
    files
}

/// Il motivo del rifiuto di una creazione e di una rimozione, senza file toccati.
fn refused(library: &Library, folder: &Path, key: &str, id: u64) -> String {
    let before = contents(folder);
    let save = library.save_annotation(key, None, "23:00:00", "", "manual", "no");
    let remove = library.remove_annotation(key, id);
    assert_eq!(contents(folder), before);
    let reason = save.err().expect("salvata");
    assert!(remove.is_err());
    reason
}

#[test]
fn interrotta_e_file_illeggibile_non_si_annotano() {
    let temp = TempDir::new();
    let folder = session(&temp.0);
    let json = read(&folder, "session.json").replace("\"completed\"", "\"recording\"");
    std::fs::write(folder.join("session.json"), json).unwrap();
    let (library, detail) = open(&folder);
    let reason = "Annotazioni non disponibili per una sessione interrotta.";
    assert_eq!(detail.non_annotabile, Some(reason));
    assert_eq!(refused(&library, &folder, &detail.chiave, 1), reason);

    // Intestazione diversa, riga incompleta in coda, virgolette aperte.
    for content in [
        "start_unix_ns,type,end_unix_ns,value,quality,segment,altro\n",
        "start_unix_ns,type,end_unix_ns,value,quality,segment\n10,manual,,\"\",manual,1",
        "start_unix_ns,type,end_unix_ns,value,quality,segment\n10,manual,,\"aperta,manual,1\n",
        "rovinato\n",
    ] {
        let folder = session(&temp.0);
        std::fs::write(folder.join("annotations.csv"), content).unwrap();
        let (library, detail) = open(&folder);
        let reason = "annotations.csv non si può leggere: non lo sovrascrivo.";
        assert_eq!(detail.non_annotabile, Some(reason), "{content:?}");
        assert_eq!(refused(&library, &folder, &detail.chiave, 1), reason);
    }
}

#[test]
fn una_sessione_chiusa_per_errore_di_scrittura_si_annota() {
    let temp = TempDir::new();
    let folder = session(&temp.0);
    let json = read(&folder, "session.json").replace("\"completed\"", "\"write_error\"");
    std::fs::write(folder.join("session.json"), json).unwrap();
    let (library, detail) = open(&folder);
    assert_eq!(detail.stato, "Chiusa per errore di scrittura");
    assert_eq!(detail.non_annotabile, None);
    library
        .save_annotation(&detail.chiave, None, "23:00:00", "", "manual", "ok")
        .unwrap();
}

#[test]
fn file_cambiato_sul_disco_o_altra_sessione_rifiutati() {
    let temp = TempDir::new();
    let folder = session(&temp.0);
    let other = session(&temp.0);
    let (library, detail) = open(&folder);
    let changed = "La sessione aperta è cambiata: nessuna modifica.";
    let other_key = other.display().to_string();
    assert_eq!(refused(&library, &folder, &other_key, 1), changed);
    assert!(!other.join("annotations.csv").exists());

    let on_disk = "annotations.csv è cambiato sul disco dopo l'apertura: non lo sovrascrivo. Riapri la sessione in Consultazione.";
    // Comparso dopo l'apertura, poi cambiato dopo una scrittura, poi sparito.
    std::fs::write(folder.join("annotations.csv"), HEADER).unwrap();
    assert_eq!(refused(&library, &folder, &detail.chiave, 1), on_disk);
    let (library, detail) = open(&folder);
    let list = library
        .save_annotation(&detail.chiave, None, "23:00:00", "", "manual", "a")
        .unwrap();
    let row = "10,manual,,\"altrove\",manual,1\n";
    std::fs::write(folder.join("annotations.csv"), format!("{HEADER}{row}")).unwrap();
    assert_eq!(
        refused(&library, &folder, &detail.chiave, list[0].id),
        on_disk
    );
    std::fs::remove_file(folder.join("annotations.csv")).unwrap();
    assert_eq!(
        refused(&library, &folder, &detail.chiave, list[0].id),
        on_disk
    );

    library.close();
    assert_eq!(
        refused(&library, &folder, &detail.chiave, list[0].id),
        changed
    );
}

#[test]
fn se_la_scrittura_fallisce_file_ed_elenco_restano_com_erano() {
    let temp = TempDir::new();
    let folder = session(&temp.0);
    let (library, detail) = open(&folder);
    let list = library
        .save_annotation(&detail.chiave, None, "23:00:00", "", "manual", "a")
        .unwrap();
    let before = contents(&folder);
    // Una cartella al posto del file temporaneo: non si può scrivere.
    let blocker = folder.join(".annotations.csv.tmp");
    std::fs::create_dir(&blocker).unwrap();
    let save = library.save_annotation(
        &detail.chiave,
        Some(list[0].id),
        "23:00:00",
        "",
        "manual",
        "b",
    );
    assert_eq!(
        save.err().as_deref(),
        Some("Non riesco a scrivere annotations.csv. La nota resta nel modulo: controlla spazio e permessi, poi riprova. I campioni non sono stati toccati.")
    );
    assert_eq!(
        library
            .remove_annotation(&detail.chiave, list[0].id)
            .err()
            .as_deref(),
        Some("Non riesco a scrivere annotations.csv: l'annotazione non è stata rimossa. Controlla spazio e permessi, poi riprova.")
    );
    assert_eq!(contents(&folder), before);

    std::fs::remove_dir(&blocker).unwrap();
    let list = library
        .save_annotation(&detail.chiave, None, "23:30:00", "", "manual", "c")
        .unwrap();
    assert_eq!(
        rows(&list),
        [
            ("23:00:00", None, "Nota", Some("a")),
            ("23:30:00", None, "Nota", Some("c")),
        ]
    );
}

#[test]
fn le_righe_non_manuali_non_si_modificano_e_restano_identiche() {
    let temp = TempDir::new();
    let folder = session(&temp.0);
    let night = at("2026-01-16T02:34:00");
    // Un tipo sconosciuto, un a capo tra virgolette, campi scritti in modo diverso dal nostro.
    let automatic = [
        format!(
            "{night},noise,{},\"ECG rumoroso\",automatic,1",
            night + SECOND
        ),
        format!(
            "{},\"boh, nuovo\",,\"due\nrighe\",automatic,3",
            night + 2 * SECOND
        ),
        format!("{},boh,,,\"automatic\",09", night + 3 * SECOND),
    ];
    std::fs::write(
        folder.join("annotations.csv"),
        format!(
            "{HEADER}{}\r\n{}\n{}\n",
            automatic[0], automatic[1], automatic[2]
        ),
    )
    .unwrap();
    let (library, detail) = open(&folder);
    assert!(detail.annotazioni.iter().all(|a| !a.modificabile));
    let id = detail.annotazioni[0].id;
    assert_eq!(
        refused_edit(&library, &detail, id),
        "Questa annotazione non si può modificare."
    );
    assert!(library.remove_annotation(&detail.chiave, id).is_err());

    library
        .save_annotation(&detail.chiave, None, "23:00:00", "", "manual", "mia")
        .unwrap();
    assert_eq!(
        read(&folder, "annotations.csv"),
        format!(
            "{HEADER}{},manual,,\"mia\",manual,2\n{}\n{}\n{}\n",
            at("2026-01-15T23:00:00"),
            automatic[0],
            automatic[1],
            automatic[2]
        )
    );
}

fn refused_edit(library: &Library, detail: &Detail, id: u64) -> String {
    library
        .save_annotation(&detail.chiave, Some(id), "23:00:00", "", "manual", "no")
        .err()
        .expect("modificata")
}

#[test]
fn due_rimozioni_della_stessa_nota_ne_tolgono_una_sola() {
    let temp = TempDir::new();
    let folder = session(&temp.0);
    let (library, detail) = open(&folder);
    let save = || {
        library
            .save_annotation(&detail.chiave, None, "23:00:00", "", "manual", "uguale")
            .unwrap()
    };
    let first = save()[0].id;
    save();
    library.remove_annotation(&detail.chiave, first).unwrap();
    assert!(library.remove_annotation(&detail.chiave, first).is_err());
    // L'identificativo non torna, nemmeno dopo aver tolto tutto e riaperto.
    assert_eq!(open(&folder).1.annotazioni.len(), 1);
    assert!(save().iter().all(|a| a.id != first));
}

#[test]
fn gli_altri_file_della_sessione_restano_identici() {
    let temp = TempDir::new();
    let folder = session(&temp.0);
    let before = contents(&folder);
    let (library, detail) = open(&folder);
    let list = library
        .save_annotation(&detail.chiave, None, "23:00:00", "", "manual", "a")
        .unwrap();
    library
        .save_annotation(
            &detail.chiave,
            Some(list[0].id),
            "23:00:01",
            "",
            "movement",
            "b",
        )
        .unwrap();
    library
        .remove_annotation(&detail.chiave, list[0].id)
        .unwrap();
    let mut after = contents(&folder);
    after.retain(|(name, _)| name != "annotations.csv");
    assert_eq!(after, before);
}

#[test]
fn i_salvataggi_in_parallelo_non_si_perdono() {
    let temp = TempDir::new();
    let folder = session(&temp.0);
    let (library, detail) = open(&folder);
    std::thread::scope(|scope| {
        for n in 0..20 {
            let (library, key) = (&library, &detail.chiave);
            scope.spawn(move || {
                let note = format!("nota {n}");
                library
                    .save_annotation(key, None, "23:00:00", "", "manual", &note)
                    .unwrap();
            });
        }
    });
    assert_eq!(open(&folder).1.annotazioni.len(), 20);
}

/// Una sessione completata e senza dati tra due ore di Roma, aperta.
fn empty_night(parent: &Path, start: &str, end: &str) -> (PathBuf, Library, Detail) {
    let mut w = SessionWriter::new(parent, at(start), "Polar H10 finta", &info()).unwrap();
    w.finish(at(end), "completed").unwrap();
    let folder = w.directory().to_path_buf();
    let (library, detail) = open(&folder);
    (folder, library, detail)
}

#[test]
fn nell_ora_ripetuta_vale_il_primo_passaggio() {
    // Il 25 ottobre 2026 a Roma le 02:00-03:00 passano due volte.
    let temp = TempDir::new();
    let (folder, library, detail) =
        empty_night(&temp.0, "2026-10-25T01:00:00", "2026-10-25T05:00:00");

    library
        .save_annotation(&detail.chiave, None, "02:30:00", "", "manual", "")
        .unwrap();

    // Le prime 02:30 sono 90 minuti dopo l'inizio.
    let first = at("2026-10-25T01:00:00") + 90 * 60 * SECOND;
    assert!(read(&folder, "annotations.csv").contains(&format!("\n{first},manual,")));
}

#[test]
fn l_istante_scelto_sul_grafico_resta_quello() {
    let temp = TempDir::new();
    let (folder, library, detail) =
        empty_night(&temp.0, "2026-10-25T01:00:00", "2026-10-25T05:00:00");
    let first = at("2026-10-25T01:00:00") + 90 * 60 * SECOND;
    let second = first + 3600 * SECOND;
    let save = |inizio, fine, istanti| {
        library
            .save_annotation_at(&detail.chiave, None, inizio, fine, "manual", "", istanti)
            .unwrap();
    };
    let written = |row: String| {
        let file = read(&folder, "annotations.csv");
        assert!(file.contains(&format!("\n{row}")), "{row}: {file}");
    };
    let ms = |ns: i64| Some(ns / 1_000_000);

    // Le seconde 02:30, e un tratto che finisce dieci secondi dopo.
    save(
        "02:30:00",
        "02:30:10",
        (ms(second), ms(second + 10 * SECOND)),
    );
    written(format!("{second},manual,{},", second + 10 * SECOND));
    // Un istante che non è l'ora scritta non vale: resta la regola del testo.
    save("02:40:00", "", (ms(second), None));
    written(format!("{},manual,,", first + 600 * SECOND));
    // La fine scritta a mano segue l'inizio scelto.
    save("02:30:00", "02:50:00", (ms(second), None));
    written(format!("{second},manual,{},", second + 1200 * SECOND));
}

#[test]
fn l_ora_inesistente_e_rifiutata() {
    // Il 29 marzo 2026 a Roma si salta da 01:59:59 a 03:00:00.
    let temp = TempDir::new();
    let (folder, library, detail) =
        empty_night(&temp.0, "2026-03-28T23:00:00", "2026-03-29T06:00:00");

    let save = library.save_annotation(&detail.chiave, None, "02:30:00", "", "manual", "");

    assert_eq!(
        save.err().as_deref(),
        Some("L'ora non è nella notte registrata.")
    );
    assert!(!folder.join("annotations.csv").exists());
}
