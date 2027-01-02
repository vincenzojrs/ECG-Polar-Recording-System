//! La tabella unica di eventi, annotazioni e anomalie, su dati sintetici.

mod common;

use common::{info, read, TempDir};
use polarpap::anomalies::Signal;
use polarpap::library::{Decision, Library};
use polarpap::log::{Categoria, Origine, Voce};
use polarpap::session::{SessionWriter, Stream};
use polarpap::view::{Famiglia, Metric};
use std::path::{Path, PathBuf};

const SECOND: i64 = 1_000_000_000;
const START: i64 = 1_790_000_000_000_000_000;

/// L'istante a `second` secondi dall'inizio.
fn at(second: i64) -> i64 {
    START + second * SECOND
}

fn ms(second: i64) -> i64 {
    at(second) / 1_000_000
}

/// Una sessione completata, lunga `seconds`, con le righe scritte da `fill`.
fn session(parent: &Path, seconds: i64, fill: impl FnOnce(&mut SessionWriter)) -> PathBuf {
    let mut w = SessionWriter::new(parent, START, "Polar H10 finta", &info()).unwrap();
    fill(&mut w);
    w.finish(at(seconds), "completed").unwrap();
    w.directory().to_path_buf()
}

/// Un battito al secondo a 60, salvo dove dice `other`.
fn beats(w: &mut SessionWriter, seconds: i64, other: &[(i64, f64)]) {
    for second in 0..seconds {
        let bpm = other.iter().find(|o| o.0 == second).map_or(60.0, |o| o.1);
        let ns = at(second);
        let fields = [&ns.to_string(), "", &bpm.to_string(), "true", "1", "test"];
        w.row(Stream::Hr, ns, &fields).unwrap();
    }
}

fn open(folder: &Path) -> (Library, String) {
    let library = Library::default();
    let key = library.open_path(folder).unwrap().chiave;
    (library, key)
}

/// Secondo, voce e dettaglio.
fn texts(rows: &[Voce]) -> Vec<(i64, &str, &str)> {
    rows.iter()
        .map(|r| ((r.ms - ms(0)) / 1000, &*r.voce, &*r.dettaglio))
        .collect()
}

#[test]
fn righe_in_ordine_di_tempo() {
    let temp = TempDir::new();
    let folder = session(&temp.0, 1200, |w| {
        w.event(at(0), "recording_started", "").unwrap();
        w.event(at(100), "disconnected", "Disconnected").unwrap();
        w.event(at(250), "connected", "").unwrap();
        w.event(at(400), "invalid_data_start", "reason=no_contact")
            .unwrap();
        w.event(at(460), "invalid_data_end", "").unwrap();
        w.event(at(1100), "disconnected", "").unwrap();
        w.event(at(1200), "recording_stopped", "").unwrap();
    });
    let (library, key) = open(&folder);
    let notes = library
        .save_annotation(&key, None, &clock(&library, 300), "", "movement", "")
        .unwrap();
    let rows = library.log(&key).unwrap().voci;
    assert_eq!(
        texts(&rows),
        [
            (0, "Avvio", "Registrazione avviata"),
            (
                100,
                "Interruzione",
                "2 min 30 s, fascia ricollegata da sola"
            ),
            (300, "Movimento", ""),
            (400, "Segnale non valido", "Contatto assente, 1 min 0 s"),
            (1100, "Interruzione", "Fascia non ricollegata"),
            (1200, "Fine", "Fermata a mano, sessione completata"),
        ]
    );
    let families: Vec<_> = rows.iter().map(|r| r.famiglia).collect();
    assert_eq!(
        families,
        [
            None,
            Some(Famiglia::Assente),
            Some(Famiglia::Tuoi),
            Some(Famiglia::Sospetto),
            Some(Famiglia::Assente),
            None,
        ]
    );
    let interruption = &rows[1];
    assert_eq!(interruption.fine.as_deref(), Some(&*clock(&library, 250)));
    assert_eq!(interruption.ora, clock(&library, 100));
    assert_eq!(
        (
            interruption.origine,
            interruption.categoria,
            interruption.nota
        ),
        (Origine::Evento, Categoria::Evento, None)
    );
    let note = &rows[2];
    assert_eq!(
        (
            note.origine,
            note.categoria,
            note.nota,
            note.codice.as_deref()
        ),
        (
            Origine::AMano,
            Categoria::Annotazione,
            Some(notes[0].id),
            Some("movement")
        )
    );
    assert_eq!(
        (note.fine.as_deref(), rows[4].fine.as_deref()),
        (None, None)
    );
}

/// L'ora a video dell'istante a `second` secondi.
#[test]
fn l_interruzione_dice_il_motivo() {
    let temp = TempDir::new();
    let folder = session(&temp.0, 1200, |w| {
        w.event(at(100), "disconnected", "The strap disconnected")
            .unwrap();
        w.event(at(250), "connected", "").unwrap();
        // Un motivo di macOS finisce già con il punto.
        w.event(at(1100), "disconnected", "Synthetic system reason.")
            .unwrap();
    });
    let (library, key) = open(&folder);
    let rows = library.log(&key).unwrap().voci;
    assert_eq!(
        texts(&rows),
        [
            (
                100,
                "Interruzione",
                "La fascia si è disconnessa. 2 min 30 s, fascia ricollegata da sola"
            ),
            (
                1100,
                "Interruzione",
                "Synthetic system reason. Fascia non ricollegata"
            ),
        ]
    );
}

fn clock(library: &Library, second: i64) -> String {
    let value = library.values(ms(second), Metric::Rmssd, true, false);
    value.unwrap().ora
}

/// Dieci minuti di battito con un tratto a 80-82 a 300 s e un valore a 40 a 500 s.
fn peaks(parent: &Path) -> PathBuf {
    session(parent, 600, |w| {
        beats(
            w,
            600,
            &[(300, 80.0), (301, 82.0), (302, 81.0), (500, 40.0)],
        )
    })
}

/// Secondo, origine e categoria.
fn states(rows: &[Voce]) -> Vec<(i64, Origine, Categoria)> {
    rows.iter()
        .map(|r| ((r.ms - ms(0)) / 1000, r.origine, r.categoria))
        .collect()
}

#[test]
fn confermata_compare_una_volta_sola() {
    let temp = TempDir::new();
    let folder = peaks(&temp.0);
    let (library, key) = open(&folder);
    let rows = library.log(&key).unwrap().voci;
    assert_eq!(
        states(&rows),
        [
            (300, Origine::Suggerita, Categoria::Anomalia),
            (500, Origine::Suggerita, Categoria::Anomalia),
        ]
    );
    // Una conferma scritta da una versione di prima.
    let confirmed = format!(
        "start_unix_ns,type,end_unix_ns,value,quality,segment\n{},anomaly_hr,{},\"82 bpm, mediana 60 bpm\",confirmed,1\n",
        at(300),
        at(302) + 1
    );
    std::fs::write(folder.join("annotations.csv"), confirmed).unwrap();
    let (library, key) = open(&folder);
    let rows = library.log(&key).unwrap().voci;
    assert_eq!(
        states(&rows),
        [
            (300, Origine::Confermata, Categoria::Anomalia),
            (500, Origine::Suggerita, Categoria::Anomalia),
        ]
    );
    assert!(rows.iter().all(|r| r.famiglia == Some(Famiglia::Rilevati)));
    // La colonna filtra per segnale, anche dove non si può decidere.
    assert!(rows.iter().all(|r| r.segnale == Some(Signal::Hr)));
    let row = &rows[0];
    assert_eq!(
        (&*row.voce, &*row.dettaglio, row.nota),
        ("Anomalia battito", "82 bpm, mediana 60 bpm", None)
    );
    assert_eq!(row.fine.as_deref(), Some(&*clock(&library, 302)));
    let proposal = row.proposta.as_ref().unwrap();
    assert_eq!(
        (proposal.segnale, &proposal.inizio),
        (Signal::Hr, &at(300).to_string())
    );
    let point = row.punto.as_ref().unwrap();
    assert_eq!(
        (point.grafico, point.ms, point.valore),
        ("battito", ms(301), 82.0)
    );
    // La barretta va dall'inizio alla fine; un valore solo non ne ha.
    assert_eq!(point.fine_ms, Some(ms(302)));
    assert_eq!(rows[1].fine, None);
    assert_eq!(rows[1].punto.as_ref().unwrap().fine_ms, None);
}

#[test]
fn scartata_solo_tra_le_scartate() {
    let temp = TempDir::new();
    let (library, key) = open(&peaks(&temp.0));
    library
        .decide(&key, Signal::Hr, at(500), Decision::Discard)
        .unwrap();
    let rows = library.log(&key).unwrap().voci;
    assert_eq!(
        states(&rows),
        [
            (300, Origine::Suggerita, Categoria::Anomalia),
            (500, Origine::Scartata, Categoria::Scartata),
        ]
    );
    // Si può annullare.
    assert!(rows[1].proposta.is_some());
}

/// Rumore tra 95 e 515 s, agli orari veri, con un battito alto a 700 s.
fn noisy(w: &mut SessionWriter) {
    beats(w, 1200, &[(700, 90.0)]);
    let detail = format!("reason=noise; since_unix_ns={}", at(95));
    w.event(at(100), "invalid_data_start", &detail).unwrap();
    let detail = format!("since_unix_ns={}", at(515));
    w.event(at(520), "invalid_data_end", &detail).unwrap();
}

#[test]
fn rumore_e_automatico() {
    let temp = TempDir::new();
    let folder = session(&temp.0, 1200, noisy);
    let (library, key) = open(&folder);
    // Due volte: la riga è una sola prima e dopo la scrittura del file.
    for _ in 0..2 {
        let rows = library.log(&key).unwrap().voci;
        assert_eq!(
            texts(&rows),
            [
                (95, "Rumore", "7 min 0 s di dati non validi"),
                (700, "Anomalia battito", "90 bpm, mediana 60 bpm"),
            ]
        );
        let noise = &rows[0];
        assert_eq!(noise.famiglia, Some(Famiglia::Sospetto));
        assert_eq!(rows[1].famiglia, Some(Famiglia::Rilevati));
        assert_eq!(
            (noise.origine, noise.categoria, noise.nota),
            (Origine::Automatico, Categoria::Evento, None)
        );
        assert_eq!(noise.fine.as_deref(), Some(&*clock(&library, 515)));
    }
    assert!(read(&folder, "annotations.csv").contains(",noise,"));
}

#[test]
fn sessione_interrotta_ha_solo_eventi_e_annotazioni() {
    let temp = TempDir::new();
    let folder = {
        let mut w = SessionWriter::new(&temp.0, START, "Polar H10 finta", &info()).unwrap();
        w.event(at(0), "recording_started", "").unwrap();
        noisy(&mut w);
        w.flush(true).unwrap();
        w.directory().to_path_buf()
    };
    let (library, key) = open(&folder);
    let table = library.log(&key).unwrap();
    // Le anomalie non si cercano: non sono zero, non si sanno.
    assert_eq!((table.da_decidere, table.scartate_perse), (None, true));
    assert!(!table.eventi_persi);
    let rows = table.voci;
    assert_eq!(
        texts(&rows),
        [
            (0, "Avvio", "Registrazione avviata"),
            (95, "Rumore", "7 min 0 s di dati non validi"),
        ]
    );
    assert!(rows.iter().all(|r| r.categoria == Categoria::Evento));
    assert!(!folder.join("annotations.csv").exists());
}

#[test]
fn rumore_non_scritto_e_in_errore() {
    use std::fs::{set_permissions, Permissions};
    use std::os::unix::fs::PermissionsExt;
    let temp = TempDir::new();
    let folder = session(&temp.0, 1200, noisy);
    let (library, key) = open(&folder);
    set_permissions(&folder, Permissions::from_mode(0o555)).unwrap();
    let table = library.log(&key);
    set_permissions(&folder, Permissions::from_mode(0o755)).unwrap();
    let table = table.unwrap();
    let reason = "Non riesco a scrivere annotations.csv: il rumore non è stato segnato. \
        Controlla spazio e permessi, poi riprova.";
    assert_eq!(table.errore.as_deref(), Some(reason));
    assert_eq!((table.incompleta, table.sola_lettura), (false, None));
    // La riga resta, dagli eventi.
    assert_eq!(table.voci[0].voce, "Rumore");
    assert!(!folder.join("annotations.csv").exists());
    assert!(table.annotazioni.is_empty());
    // Riuscita la scrittura, l'errore sparisce.
    let written = library.log(&key).unwrap();
    assert_eq!(written.errore, None);
    // La pagina riceve anche l'elenco com'è dopo la scrittura del rumore.
    assert_eq!(written.annotazioni[0].tipo, "Rumore");
}

#[test]
fn con_file_illeggibili_la_tabella_lo_dice() {
    let temp = TempDir::new();
    let spoiled = |file: &str| {
        let folder = session(&temp.0, 1200, |w| {
            w.event(at(0), "recording_started", "").unwrap();
            beats(w, 1200, &[]);
        });
        std::fs::write(folder.join(file), "rovinato\n").unwrap();
        let (library, key) = open(&folder);
        let table = library.log(&key).unwrap();
        (table.da_decidere, table.eventi_persi, table.scartate_perse)
    };
    assert_eq!(spoiled("000_ecg.csv"), (Some(0), false, false));
    assert_eq!(spoiled("000_events.csv"), (None, true, false));
    assert_eq!(spoiled("anomalies.csv"), (None, false, true));
}

#[test]
fn un_file_illeggibile_e_una_riga_di_assente() {
    let temp = TempDir::new();
    let folder = session(&temp.0, 1200, |w| {
        w.event(at(0), "recording_started", "").unwrap();
        beats(w, 1200, &[]);
    });
    std::fs::write(folder.join("000_hr.csv"), "rovinato\n").unwrap();
    let (library, key) = open(&folder);
    let rows = library.log(&key).unwrap().voci;
    let lost: Vec<_> = rows
        .iter()
        .filter(|r| r.famiglia == Some(Famiglia::Assente))
        .map(|r| (&*r.voce, &*r.dettaglio, r.categoria))
        .collect();
    assert_eq!(
        lost,
        [("File non disponibile", "000_hr.csv", Categoria::Evento)]
    );
}

#[test]
fn un_file_per_due_grafici_e_una_riga_sola() {
    let temp = TempDir::new();
    let folder = session(&temp.0, 1200, |w| {
        w.event(at(0), "recording_started", "").unwrap();
        beats(w, 1200, &[]);
    });
    // Gli R-R servono al grafico R-R e a quello HRV.
    std::fs::write(folder.join("000_rr.csv"), "rovinato\n").unwrap();
    let (library, key) = open(&folder);
    let rows = library.log(&key).unwrap().voci;
    let lost: Vec<_> = rows
        .iter()
        .filter(|r| r.famiglia == Some(Famiglia::Assente))
        .map(|r| &*r.dettaglio)
        .collect();
    assert_eq!(lost, ["000_rr.csv"]);
}
