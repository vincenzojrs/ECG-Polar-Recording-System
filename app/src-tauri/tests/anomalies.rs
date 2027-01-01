//! Anomalie proposte su dati sintetici: la regola, le decisioni e i file.

mod common;

use common::{info, read, TempDir};
use polarpap::anomalies::{find, Proposal, Signal};
use polarpap::library::{Decision, Library};
use polarpap::night::Night;
use polarpap::package::{export, Options};
use polarpap::session::{SessionWriter, Stream};
use polarpap::sessions::scan;
use polarpap::view::{Anomalia, Anomalie, Averages, Detail};
use std::fs::{self, File};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

const SECOND: i64 = 1_000_000_000;
const START: i64 = 1_790_000_000_000_000_000;

/// L'istante a `second` secondi dall'inizio.
fn at(second: i64) -> i64 {
    START + second * SECOND
}

/// Una sessione completata, lunga `seconds`, con le righe scritte da `fill`.
fn session(parent: &Path, seconds: i64, fill: impl FnOnce(&mut SessionWriter)) -> PathBuf {
    let mut w = SessionWriter::new(parent, START, "Polar H10 finta", &info()).unwrap();
    fill(&mut w);
    w.finish(at(seconds), "completed").unwrap();
    w.directory().to_path_buf()
}

fn hr(w: &mut SessionWriter, second: i64, bpm: f64, segment: u32) {
    let ns = at(second);
    let fields = [
        &ns.to_string(),
        "",
        &bpm.to_string(),
        "true",
        &segment.to_string(),
        "test",
    ];
    w.row(Stream::Hr, ns, &fields).unwrap();
}

fn rr(w: &mut SessionWriter, second: i64, ms: f64, accepted: bool) {
    let ns = at(second);
    let fields = [
        &ns.to_string(),
        "",
        "1024",
        &ms.to_string(),
        "60",
        "",
        "true",
        &accepted.to_string(),
        "test",
        "1",
        "test",
    ];
    w.row(Stream::Rr, ns, &fields).unwrap();
}

/// La finestra numero `index` di 5 minuti, con il suo RMSSD filtrato.
fn hrv(w: &mut SessionWriter, index: i64, rmssd: f64, usable: bool) {
    let (start, end) = (at(index * 300), at((index + 1) * 300));
    let (start_text, end_text, value) = (start.to_string(), end.to_string(), rmssd.to_string());
    let usable = usable.to_string();
    let fields = [
        &start_text,
        "",
        &end_text,
        "300",
        "true",
        "300",
        "300",
        "1",
        "1",
        &usable,
        "1000",
        "60",
        "10",
        &value,
        "0",
        "299",
        "10",
        &value,
        "0",
        "299",
        "false",
    ];
    w.row(Stream::Hrv, end - 1, &fields).unwrap();
}

fn load(folder: &Path) -> Night {
    Night::load(scan(folder, None).unwrap().remove(0)).unwrap()
}

/// Le proposte di una sessione sintetica.
fn found(seconds: i64, fill: impl FnOnce(&mut SessionWriter)) -> Vec<Proposal> {
    let temp = TempDir::new();
    find(&load(&session(&temp.0, seconds, fill)))
}

fn proposal(signal: Signal, start: i64, end: Option<i64>, value: f64, median: f64) -> Proposal {
    Proposal {
        signal,
        start_ns: start,
        end_ns: end,
        // Il valore più lontano è il primo, salvo dove il test dice altro; per l'HRV
        // sta a metà finestra.
        at_ns: match signal {
            Signal::Rmssd => start + 150 * SECOND,
            _ => start,
        },
        value,
        median,
    }
}

/// Un battito al secondo per `seconds`, a 60 salvo dove dice `other`.
fn beats(w: &mut SessionWriter, seconds: i64, other: &[(i64, f64)]) {
    for second in 0..seconds {
        let bpm = other.iter().find(|o| o.0 == second).map_or(60.0, |o| o.1);
        hr(w, second, bpm, 1);
    }
}

#[test]
fn picco_di_battito_proposto() {
    let list = found(600, |w| {
        beats(
            w,
            600,
            &[(300, 80.0), (301, 82.0), (302, 81.0), (500, 40.0)],
        )
    });
    assert_eq!(
        list,
        [
            Proposal {
                at_ns: at(301),
                ..proposal(Signal::Hr, at(300), Some(at(302) + 1), 82.0, 60.0)
            },
            proposal(Signal::Hr, at(500), None, 40.0, 60.0),
        ]
    );
}

#[test]
fn scarto_sotto_soglia_no() {
    let list = found(600, |w| {
        beats(w, 600, &[(100, 74.9), (300, 75.0), (500, 45.1)])
    });
    assert_eq!(list, [proposal(Signal::Hr, at(300), None, 75.0, 60.0)]);
    // R-R: il 25 % della mediana.
    let list = found(600, |w| {
        for second in 0..600 {
            let ms = match second {
                100 => 1249.0,
                300 => 750.0,
                _ => 1000.0,
            };
            rr(w, second, ms, true);
        }
    });
    assert_eq!(list, [proposal(Signal::Rr, at(300), None, 750.0, 1000.0)]);
}

#[test]
fn valori_vicini_una_sola_proposta() {
    let list = found(600, |w| {
        beats(
            w,
            600,
            &[(100, 80.0), (130, 90.0), (300, 80.0), (331, 80.0)],
        );
        // L'R-R negli stessi istanti resta una proposta a parte.
        for second in 0..600 {
            rr(w, second, if second == 100 { 500.0 } else { 1000.0 }, true);
        }
    });
    assert_eq!(
        list,
        [
            Proposal {
                at_ns: at(130),
                ..proposal(Signal::Hr, at(100), Some(at(130) + 1), 90.0, 60.0)
            },
            proposal(Signal::Rr, at(100), None, 500.0, 1000.0),
            proposal(Signal::Hr, at(300), None, 80.0, 60.0),
            proposal(Signal::Hr, at(331), None, 80.0, 60.0),
        ]
    );
}

#[test]
fn mediana_non_attraversa_interruzioni() {
    // Un minuto a 90 dopo un cambio di collegamento, o dopo 10 secondi senza dati:
    // con una mediana sola sarebbe tutto fuori soglia.
    for (from, segment) in [(600, 2), (610, 1)] {
        let list = found(700, |w| {
            beats(w, 600, &[]);
            for second in from..from + 60 {
                hr(w, second, 90.0, segment);
            }
        });
        assert_eq!(list, [], "{from} {segment}");
    }
}

#[test]
fn tratto_non_valido_escluso() {
    let list = found(900, |w| {
        // Dentro il tratto: un picco e un minuto a 100.
        let other: Vec<_> = (300..360).map(|s| (s, 100.0)).collect();
        beats(w, 900, &other);
        w.event(at(300), "invalid_data_start", "reason=flat")
            .unwrap();
        w.event(at(360), "invalid_data_end", "").unwrap();
    });
    assert_eq!(list, []);
}

#[test]
fn rr_rifiutati_ignorati() {
    let night = |accepted| {
        found(600, |w| {
            for second in 0..600 {
                if second == 300 {
                    rr(w, second, 1900.0, accepted);
                } else {
                    rr(w, second, 1000.0, true);
                }
            }
        })
    };
    assert_eq!(night(false), []);
    assert_eq!(
        night(true),
        [proposal(Signal::Rr, at(300), None, 1900.0, 1000.0)]
    );
}

#[test]
fn rmssd_solo_finestre_utilizzabili() {
    let list = found(13 * 300, |w| {
        for index in 0..13 {
            match index {
                4 => hrv(w, index, 60.0, true),
                6 => hrv(w, index, 80.0, true),
                10 => hrv(w, index, 200.0, false),
                _ => hrv(w, index, 40.0, true),
            }
        }
    });
    assert_eq!(
        list,
        [
            proposal(Signal::Rmssd, at(1200), Some(at(1500)), 60.0, 40.0),
            proposal(Signal::Rmssd, at(1800), Some(at(2100)), 80.0, 40.0),
        ]
    );
}

#[test]
fn pochi_valori_nessuna_proposta() {
    let list = found(3600, |w| {
        beats(w, 9, &[(4, 100.0)]);
        hrv(w, 0, 40.0, true);
        hrv(w, 1, 100.0, true);
    });
    assert_eq!(list, []);
}

#[test]
fn mediana_zero_nessuna_proposta() {
    let list = found(5 * 300, |w| {
        for index in 0..5 {
            hrv(w, index, if index == 2 { 80.0 } else { 0.0 }, true);
        }
    });
    assert_eq!(list, []);
}

const HEADER: &str = "start_unix_ns,type,end_unix_ns,value,quality,segment\n";
const DISCARDED: &str = "start_unix_ns,type\n";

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

fn open(folder: &Path) -> (Library, Detail) {
    let library = Library::default();
    let detail = library.open_path(folder).unwrap();
    (library, detail)
}

/// Ora, stato, valore e mediana.
fn rows(list: &[Anomalia]) -> Vec<(i64, &str, Option<&str>, Option<&str>)> {
    list.iter()
        .map(|a| {
            let second = (a.inizio.parse::<i64>().unwrap() - START) / SECOND;
            (second, a.stato, a.valore.as_deref(), a.mediana.as_deref())
        })
        .collect()
}

const HIGH: (i64, &str, Option<&str>, Option<&str>) =
    (300, "Da decidere", Some("82 bpm"), Some("60 bpm"));
const LOW: (i64, &str, Option<&str>, Option<&str>) =
    (500, "Da decidere", Some("40 bpm"), Some("60 bpm"));

fn decide(
    library: &Library,
    key: &str,
    second: i64,
    decision: Decision,
) -> Result<Anomalie, String> {
    library.decide(key, Signal::Hr, at(second), decision)
}

#[test]
fn conferma_scrive_in_annotations() {
    let temp = TempDir::new();
    let folder = peaks(&temp.0);
    let (library, detail) = open(&folder);
    let key = &detail.chiave;
    let found = library.anomalies(key).unwrap();
    assert_eq!(rows(&found.proposte), [HIGH, LOW]);
    assert_eq!(
        (found.da_decidere, found.confermate, found.sola_lettura),
        (Some(2), Some(0), None)
    );
    // Senza rumore, aprire lo strumento non crea file.
    assert!(!folder.join("annotations.csv").exists());

    decide(&library, key, 300, Decision::Confirm).unwrap();
    let after = decide(&library, key, 500, Decision::Confirm).unwrap();
    let written = format!(
        "{HEADER}{},anomaly_hr,{},\"82 bpm, mediana 60 bpm\",confirmed,1\n{},anomaly_hr,,\"40 bpm, mediana 60 bpm\",confirmed,1\n",
        at(300),
        at(302) + 1,
        at(500)
    );
    assert_eq!(read(&folder, "annotations.csv"), written);
    assert_eq!((after.da_decidere, after.confermate), (Some(0), Some(2)));
    let note = &after.annotazioni[0];
    assert_eq!(
        (&*note.tipo, &*note.origine, note.modificabile),
        ("Anomalia battito", "Confermata a mano", false)
    );
    assert!(!folder.join("anomalies.csv").exists());

    // Confermare di nuovo non duplica.
    decide(&library, key, 300, Decision::Confirm).unwrap();
    assert!(decide(&library, key, 100, Decision::Confirm).is_err());
    assert_eq!(read(&folder, "annotations.csv"), written);
    let (library, detail) = open(&folder);
    let found = library.anomalies(&detail.chiave).unwrap();
    let states: Vec<_> = found.proposte.iter().map(|a| a.stato).collect();
    assert_eq!(states, ["Confermata a mano"; 2]);
}

#[test]
fn scarto_scrive_solo_anomalies_e_non_ricompare() {
    let temp = TempDir::new();
    let folder = peaks(&temp.0);
    let (library, detail) = open(&folder);
    let after = decide(&library, &detail.chiave, 300, Decision::Discard).unwrap();
    assert_eq!(rows(&after.proposte), [LOW]);
    let gone = [(300, "Scartata", Some("82 bpm"), Some("60 bpm"))];
    assert_eq!(rows(&after.scartate), gone);
    assert_eq!(
        read(&folder, "anomalies.csv"),
        format!("{DISCARDED}{},anomaly_hr\n", at(300))
    );
    assert!(!folder.join("annotations.csv").exists());
    decide(&library, &detail.chiave, 300, Decision::Discard).unwrap();
    assert!(decide(&library, &detail.chiave, 300, Decision::Confirm).is_err());

    let (library, detail) = open(&folder);
    let found = library.anomalies(&detail.chiave).unwrap();
    assert_eq!(rows(&found.proposte), [LOW]);
    assert_eq!(rows(&found.scartate), gone);
    assert_eq!(found.da_decidere, Some(1));
}

#[test]
fn annulla_conferma_e_scarto() {
    let temp = TempDir::new();
    let folder = peaks(&temp.0);
    let (library, detail) = open(&folder);
    let key = &detail.chiave;
    decide(&library, key, 300, Decision::Confirm).unwrap();
    decide(&library, key, 500, Decision::Discard).unwrap();
    decide(&library, key, 300, Decision::Undo).unwrap();
    let after = decide(&library, key, 500, Decision::Undo).unwrap();
    assert_eq!(rows(&after.proposte), [HIGH, LOW]);
    assert!(after.scartate.is_empty());
    assert_eq!(read(&folder, "annotations.csv"), HEADER);
    assert_eq!(read(&folder, "anomalies.csv"), DISCARDED);
    // Senza una decisione non c'è nulla da annullare.
    decide(&library, key, 300, Decision::Undo).unwrap();
}

/// Venti minuti con rumore tra 100 e 520 s, poi contatto assente e segnale piatto.
fn noisy(parent: &Path) -> PathBuf {
    session(parent, 1200, |w| {
        for (from, to, reason) in [
            (100, 520, "noise"),
            (600, 700, "no_contact"),
            (800, 900, "flat"),
        ] {
            let detail = format!("reason={reason}; since_unix_ns={}", at(from - 5));
            w.event(at(from), "invalid_data_start", &detail).unwrap();
            let detail = format!("since_unix_ns={}", at(to - 5));
            w.event(at(to), "invalid_data_end", &detail).unwrap();
        }
    })
}

#[test]
fn rumore_scritto_una_volta() {
    let temp = TempDir::new();
    let folder = noisy(&temp.0);
    let (library, detail) = open(&folder);
    // Aprire la sessione non scrive.
    assert!(!folder.join("annotations.csv").exists());
    let found = library.anomalies(&detail.chiave).unwrap();
    let written = format!("{HEADER}{},noise,{},\"\",automatic,1\n", at(95), at(515));
    assert_eq!(read(&folder, "annotations.csv"), written);
    let noise: Vec<_> = found
        .rumore
        .iter()
        .map(|r| (&*r.durata, &*r.origine))
        .collect();
    assert_eq!(noise, [("7 min 0 s", "Automatico")]);
    assert_eq!(found.tratti_rumore, Some(1));
    assert_eq!(found.rumore_totale.as_deref(), Some("7 min 0 s"));
    let note = &found.annotazioni[0];
    assert_eq!((&*note.tipo, &*note.origine), ("Rumore", "Automatico"));

    library.anomalies(&detail.chiave).unwrap();
    let (library, detail) = open(&folder);
    let found = library.anomalies(&detail.chiave).unwrap();
    assert_eq!(read(&folder, "annotations.csv"), written);
    assert_eq!(found.rumore.len(), 1);
}

#[test]
fn rumore_fino_alla_chiusura() {
    let temp = TempDir::new();
    let folder = session(&temp.0, 600, |w| {
        let detail = format!("reason=noise; since_unix_ns={}", at(295));
        w.event(at(300), "invalid_data_start", &detail).unwrap();
        w.event(at(600), "invalid_data_end", "session_closed")
            .unwrap();
    });
    for _ in 0..2 {
        let (library, detail) = open(&folder);
        library.anomalies(&detail.chiave).unwrap();
    }
    assert_eq!(
        read(&folder, "annotations.csv"),
        format!("{HEADER}{},noise,{},\"\",automatic,1\n", at(295), at(600))
    );
}

#[test]
fn senza_eventi_nessun_rumore() {
    let temp = TempDir::new();
    let folder = peaks(&temp.0);
    let (library, detail) = open(&folder);
    let found = library.anomalies(&detail.chiave).unwrap();
    assert!(found.rumore.is_empty());
    assert_eq!((found.errore, found.rumore_totale), (None, None));
    assert!(!folder.join("annotations.csv").exists());
}

/// Nome e contenuto di ogni file.
fn contents(folder: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .map(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, fs::read(path).unwrap())
        })
        .collect();
    files.sort();
    files
}

/// Il motivo per cui conferma, scarto e annullamento non scrivono nulla.
fn refused(library: &Library, folder: &Path, key: &str) -> String {
    let before = contents(folder);
    let mut reasons: Vec<_> = [Decision::Confirm, Decision::Discard, Decision::Undo]
        .into_iter()
        .map(|decision| decide(library, key, 300, decision).err().expect("scritto"))
        .collect();
    assert_eq!(contents(folder), before);
    reasons.dedup();
    assert_eq!(reasons.len(), 1, "{reasons:?}");
    reasons.remove(0)
}

#[test]
fn zip_e_interrotta_non_scrivono() {
    let temp = TempDir::new();
    let folder = noisy(&temp.0);
    let zip = temp.0.join("notte.zip");
    let mut writer = zip::ZipWriter::new(fs::File::create(&zip).unwrap());
    for (name, data) in contents(&folder) {
        writer
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(&data).unwrap();
    }
    writer.finish().unwrap();
    let before = fs::read(&zip).unwrap();
    let (library, detail) = open(&zip);
    let found = library.anomalies(&detail.chiave).unwrap();
    let reason = "Per decidere sulle anomalie estrai prima l'archivio.";
    assert_eq!(found.sola_lettura.as_deref(), Some(reason));
    // Il rumore si vede, ma non è scritto.
    assert_eq!(found.rumore.len(), 1);
    assert_eq!(refused(&library, &folder, &detail.chiave), reason);
    assert_eq!(fs::read(&zip).unwrap(), before);

    let json = read(&folder, "session.json").replace("\"completed\"", "\"recording\"");
    fs::write(folder.join("session.json"), json).unwrap();
    let before = contents(&folder);
    let (library, detail) = open(&folder);
    let reason = "Anomalie non disponibili per una sessione interrotta.";
    assert_eq!(
        library.anomalies(&detail.chiave).err().as_deref(),
        Some(reason)
    );
    assert_eq!(refused(&library, &folder, &detail.chiave), reason);
    assert_eq!(contents(&folder), before);
}

#[test]
fn file_cambiato_o_illeggibile_intatto() {
    let temp = TempDir::new();
    for (name, content) in [
        ("annotations.csv", "rovinato\n"),
        ("anomalies.csv", "rovinato\n"),
        ("anomalies.csv", "start_unix_ns,type,altro\n"),
        ("anomalies.csv", "start_unix_ns,type\n10,anomaly_hr"),
    ] {
        let folder = peaks(&temp.0);
        fs::write(folder.join(name), content).unwrap();
        let (library, detail) = open(&folder);
        let reason = format!("{name} non si può leggere: non lo sovrascrivo.");
        let found = library.anomalies(&detail.chiave).unwrap();
        assert_eq!(found.sola_lettura.as_ref(), Some(&reason), "{content:?}");
        assert_eq!(refused(&library, &folder, &detail.chiave), reason);
    }

    for (name, content) in [("annotations.csv", HEADER), ("anomalies.csv", DISCARDED)] {
        let folder = peaks(&temp.0);
        let (library, detail) = open(&folder);
        fs::write(folder.join(name), content).unwrap();
        let reason = format!("{name} è cambiato sul disco dopo l'apertura: non lo sovrascrivo. Riapri la sessione in Consultazione.");
        assert_eq!(refused(&library, &folder, &detail.chiave), reason);
    }

    // Anche il rumore non si scrive sopra: si vede il motivo.
    let folder = noisy(&temp.0);
    let (library, detail) = open(&folder);
    fs::write(folder.join("annotations.csv"), HEADER).unwrap();
    let found = library.anomalies(&detail.chiave).unwrap();
    assert!(found
        .errore
        .unwrap()
        .starts_with("annotations.csv è cambiato"));
    assert_eq!(read(&folder, "annotations.csv"), HEADER);

    library.close();
    assert_eq!(
        refused(&library, &folder, &detail.chiave),
        "La sessione aperta è cambiata: nessuna modifica."
    );
}

#[test]
fn scrittura_fallita_file_ed_elenco_intatti() {
    let temp = TempDir::new();
    let folder = peaks(&temp.0);
    let (library, detail) = open(&folder);
    let key = &detail.chiave;
    // Cartelle al posto dei file temporanei: non si può scrivere.
    fs::create_dir(folder.join(".annotations.csv.tmp")).unwrap();
    fs::create_dir(folder.join(".anomalies.csv.tmp")).unwrap();
    let before = contents(&folder);
    for (decision, file) in [
        (Decision::Confirm, "annotations.csv"),
        (Decision::Discard, "anomalies.csv"),
    ] {
        let message = format!("Non riesco a scrivere {file}: la decisione non è stata salvata. Controlla spazio e permessi, poi riprova.");
        assert_eq!(decide(&library, key, 300, decision).err(), Some(message));
    }
    assert_eq!(contents(&folder), before);
    let found = library.anomalies(key).unwrap();
    assert_eq!(rows(&found.proposte), [HIGH, LOW]);
}

#[test]
fn righe_sconosciute_conservate() {
    let temp = TempDir::new();
    let folder = peaks(&temp.0);
    let unknown = format!("{DISCARDED}5,anomaly_nuova\n");
    fs::write(folder.join("anomalies.csv"), &unknown).unwrap();
    // Una conferma che la regola di oggi non proporrebbe.
    let old = format!(
        "{},anomaly_rr,,\"700 ms, mediana 1000 ms\",confirmed,1",
        at(100)
    );
    fs::write(folder.join("annotations.csv"), format!("{HEADER}{old}\n")).unwrap();
    let (library, detail) = open(&folder);
    let found = library.anomalies(&detail.chiave).unwrap();
    let kept = (100, "Confermata a mano", Some("700 ms"), Some("1000 ms"));
    assert_eq!(rows(&found.proposte), [kept, HIGH, LOW]);
    assert!(found.scartate.is_empty());

    decide(&library, &detail.chiave, 300, Decision::Discard).unwrap();
    assert_eq!(
        read(&folder, "anomalies.csv"),
        format!("{unknown}{},anomaly_hr\n", at(300))
    );
    // Si può annullare anche la conferma non più proposta.
    let after = library
        .decide(&detail.chiave, Signal::Rr, at(100), Decision::Undo)
        .unwrap();
    assert_eq!(rows(&after.proposte), [LOW]);
    assert_eq!(read(&folder, "annotations.csv"), HEADER);
}

#[test]
fn decisioni_in_parallelo() {
    let temp = TempDir::new();
    let others: Vec<(i64, f64)> = (1..=20).map(|n| (n * 60, 90.0)).collect();
    let folder = session(&temp.0, 1300, |w| beats(w, 1300, &others));
    let (library, detail) = open(&folder);
    std::thread::scope(|scope| {
        for n in 1..=20 {
            let (library, key) = (&library, &detail.chiave);
            let decision = if n % 2 == 0 {
                Decision::Confirm
            } else {
                Decision::Discard
            };
            scope.spawn(move || decide(library, key, n * 60, decision).unwrap());
        }
    });
    let (library, detail) = open(&folder);
    let found = library.anomalies(&detail.chiave).unwrap();
    assert_eq!((found.confermate, found.scartate.len()), (Some(10), 10));
    assert_eq!(found.da_decidere, Some(0));
}

#[test]
fn campioni_identici_byte_per_byte() {
    let temp = TempDir::new();
    let folder = session(&temp.0, 1200, |w| {
        beats(w, 600, &[(300, 90.0)]);
        rr(w, 10, 1000.0, true);
        hrv(w, 0, 40.0, true);
        w.event(
            at(700),
            "invalid_data_start",
            &format!("reason=noise; since_unix_ns={}", at(695)),
        )
        .unwrap();
        w.event(at(800), "invalid_data_end", "").unwrap();
    });
    let before = contents(&folder);
    let (library, detail) = open(&folder);
    library.anomalies(&detail.chiave).unwrap();
    for decision in [
        Decision::Confirm,
        Decision::Undo,
        Decision::Discard,
        Decision::Undo,
    ] {
        decide(&library, &detail.chiave, 300, decision).unwrap();
    }
    let mut after = contents(&folder);
    after.retain(|(name, _)| name != "annotations.csv" && name != "anomalies.csv");
    assert_eq!(after, before);
}

#[test]
fn il_cerchio_sta_sul_valore_piu_lontano() {
    let temp = TempDir::new();
    let folder = peaks(&temp.0);
    let (library, detail) = open(&folder);
    let found = library.anomalies(&detail.chiave).unwrap();
    let first = &found.proposte[0];
    assert_eq!(first.inizio, at(300).to_string());
    assert_eq!(first.punto, Some([(at(301) / 1_000_000) as f64, 82.0]));
}

/// Cosa lo strumento dice di sapere: proposte, confermate, tratti di rumore.
fn known(folder: &Path) -> (bool, Option<usize>, Option<usize>, Option<usize>) {
    let (library, detail) = open(folder);
    let found = library.anomalies(&detail.chiave).unwrap();
    (
        found.incompleta,
        found.da_decidere,
        found.confermate,
        found.tratti_rumore,
    )
}

#[test]
fn con_file_illeggibili_i_conteggi_non_si_sanno() {
    let temp = TempDir::new();
    let complete = (false, Some(2), Some(0), Some(0));
    assert_eq!(known(&peaks(&temp.0)), complete);
    // Senza battito, R-R o HRV mancano proposte; il rumore viene dagli eventi.
    for file in ["000_hr.csv", "000_rr.csv", "000_hrv.csv"] {
        let folder = peaks(&temp.0);
        fs::write(folder.join(file), "rovinato\n").unwrap();
        assert_eq!(known(&folder), (true, None, Some(0), Some(0)), "{file}");
    }
    // Con eventi persi non si sa nemmeno il rumore.
    let folder = peaks(&temp.0);
    fs::write(folder.join("000_events.csv"), "rovinato\n").unwrap();
    assert_eq!(known(&folder), (true, None, Some(0), None));
    let (library, detail) = open(&folder);
    let found = library.anomalies(&detail.chiave).unwrap();
    assert_eq!(found.rumore_totale, None);
    // Una conferma resta contata anche se il battito non si legge più.
    let folder = peaks(&temp.0);
    let (library, detail) = open(&folder);
    decide(&library, &detail.chiave, 300, Decision::Confirm).unwrap();
    fs::write(folder.join("000_hr.csv"), "rovinato\n").unwrap();
    assert_eq!(known(&folder), (true, None, Some(1), Some(0)));
    // L'ECG non entra nella ricerca.
    let folder = peaks(&temp.0);
    fs::write(folder.join("000_ecg.csv"), "rovinato\n").unwrap();
    assert_eq!(known(&folder), complete);
}

/// Il battito sale di 0,125 a secondo, con un valore a 200 a `spike`.
fn ramp(spike: i64) -> Vec<Proposal> {
    found(400, |w| {
        for second in 0..400 {
            let bpm = 60.0 + 0.125 * second as f64;
            hr(w, second, if second == spike { 200.0 } else { bpm }, 1);
        }
    })
}

#[test]
fn la_mediana_prende_cinque_minuti() {
    // Ai bordi conta solo mezza finestra: 150 s compresi. Un secondo in più o in meno
    // cambia la mediana.
    assert_eq!(ramp(0), [proposal(Signal::Hr, at(0), None, 200.0, 69.5)]);
    assert_eq!(
        ramp(399),
        [proposal(Signal::Hr, at(399), None, 200.0, 100.5)]
    );
}

#[test]
fn la_mediana_hrv_prende_sei_finestre_per_lato() {
    for (spike, median) in [(0, 104.0), (19, 116.0)] {
        let list = found(20 * 300, |w| {
            for index in 0..20 {
                let value = 100.0 + index as f64;
                hrv(w, index, if index == spike { 1000.0 } else { value }, true);
            }
        });
        let start = at(spike * 300);
        let end = Some(start + 300 * SECOND);
        assert_eq!(list, [proposal(Signal::Rmssd, start, end, 1000.0, median)]);
    }
}

#[test]
fn bastano_dieci_valori_e_tre_finestre() {
    let beats_of = |count| found(600, |w| beats(w, count, &[(4, 100.0)]));
    assert_eq!(beats_of(9), []);
    assert_eq!(
        beats_of(10),
        [proposal(Signal::Hr, at(4), None, 100.0, 60.0)]
    );
    let windows = |count| {
        found(3600, |w| {
            for index in 0..count {
                hrv(w, index, if index == 1 { 200.0 } else { 40.0 }, true);
            }
        })
    };
    assert_eq!(windows(2), []);
    let third = proposal(Signal::Rmssd, at(300), Some(at(600)), 200.0, 40.0);
    assert_eq!(windows(3), [third]);
}

#[test]
fn nel_rumore_vero_non_si_propone_nulla() {
    // Il rumore vero va da 395 a 495 s; gli eventi sono scritti 5 s dopo.
    let temp = TempDir::new();
    let folder = session(&temp.0, 700, |w| {
        beats(w, 700, &[(396, 100.0), (497, 90.0)]);
        let detail = format!("reason=noise; since_unix_ns={}", at(395));
        w.event(at(400), "invalid_data_start", &detail).unwrap();
        let detail = format!("since_unix_ns={}", at(495));
        w.event(at(500), "invalid_data_end", &detail).unwrap();
    });
    assert_eq!(
        find(&load(&folder)),
        [proposal(Signal::Hr, at(497), None, 90.0, 60.0)]
    );
    let (library, detail) = open(&folder);
    let found = library.anomalies(&detail.chiave).unwrap();
    assert_eq!(found.rumore_totale.as_deref(), Some("1 min 40 s"));
    // Consultazione resta agli orari degli eventi.
    let ms = |second| at(second) / 1_000_000;
    let night = load(&folder);
    let (from, to) = polarpap::view::bounds(&night);
    let metric = polarpap::view::Metric::Rmssd;
    let page = polarpap::view::chart(&night, from, to, 600, metric, true);
    let invalid = page.segni.iter().find(|s| s.tipo == "non_valido").unwrap();
    assert_eq!((invalid.da_ms, invalid.a_ms), (ms(400), Some(ms(500))));
}

#[test]
fn ogni_dato_non_valido_vale_agli_orari_veri() {
    for reason in ["flat", "no_contact", "missing_data"] {
        let temp = TempDir::new();
        let folder = session(&temp.0, 700, |w| {
            beats(w, 700, &[(396, 100.0), (497, 90.0)]);
            let detail = format!("reason={reason}; since_unix_ns={}", at(395));
            w.event(at(400), "invalid_data_start", &detail).unwrap();
            let detail = format!("since_unix_ns={}", at(495));
            w.event(at(500), "invalid_data_end", &detail).unwrap();
        });
        assert_eq!(
            find(&load(&folder)),
            [proposal(Signal::Hr, at(497), None, 90.0, 60.0)],
            "{reason}"
        );
        let (library, detail) = open(&folder);
        library.anomalies(&detail.chiave).unwrap();
        // Si salva solo il rumore.
        assert!(!folder.join("annotations.csv").exists(), "{reason}");
    }
}

#[test]
fn in_un_originale_l_inizio_vero_vale_anche_dopo_una_lunga_sospensione() {
    let temp = TempDir::new();
    let folder = session(&temp.0, 700, |w| {
        // Il disturbo a 396 sta nel tratto, scritto solo al risveglio.
        beats(w, 700, &[(396, 100.0), (600, 90.0)]);
        let detail = format!("reason=missing_data; since_unix_ns={}", at(395));
        w.event(at(500), "invalid_data_start", &detail).unwrap();
        let detail = format!("since_unix_ns={}", at(499));
        w.event(at(505), "invalid_data_end", &detail).unwrap();
    });
    assert_eq!(
        find(&load(&folder)),
        [proposal(Signal::Hr, at(600), None, 90.0, 60.0)]
    );
}

#[test]
fn scartare_vale_anche_su_una_confermata() {
    let temp = TempDir::new();
    let folder = peaks(&temp.0);
    let (library, detail) = open(&folder);
    let key = &detail.chiave;
    decide(&library, key, 300, Decision::Confirm).unwrap();

    let after = decide(&library, key, 300, Decision::Discard).unwrap();

    assert_eq!(rows(&after.proposte), [LOW]);
    assert_eq!(
        rows(&after.scartate),
        [(300, "Scartata", Some("82 bpm"), Some("60 bpm"))]
    );
    assert_eq!(read(&folder, "annotations.csv"), HEADER);
    assert_eq!(
        read(&folder, "anomalies.csv"),
        format!("{DISCARDED}{},anomaly_hr\n", at(300))
    );
}

#[test]
fn recupero_rifiutato_se_la_regola_non_propone_piu() {
    let temp = TempDir::new();
    let folder = peaks(&temp.0);
    // Una conferma che la regola di oggi non proporrebbe.
    let old = format!(
        "{},anomaly_rr,,\"700 ms, mediana 1000 ms\",confirmed,1",
        at(100)
    );
    fs::write(folder.join("annotations.csv"), format!("{HEADER}{old}\n")).unwrap();
    let (library, detail) = open(&folder);
    let key = &detail.chiave;
    let undo =
        |library: &Library, key: &str| library.decide(key, Signal::Rr, at(100), Decision::Undo);
    library
        .decide(key, Signal::Rr, at(100), Decision::Discard)
        .unwrap();
    let before = contents(&folder);

    assert_eq!(
        undo(&library, key).err().as_deref(),
        Some("Non posso recuperare questa anomalia: l'app oggi non la propone più e dello scarto restano solo ora e tipo. Resta tra le eliminate.")
    );

    assert_eq!(contents(&folder), before);
    let (library, detail) = open(&folder);
    assert!(undo(&library, &detail.chiave).is_err());
    let found = library.anomalies(&detail.chiave).unwrap();
    assert_eq!(rows(&found.scartate), [(100, "Scartata", None, None)]);
    assert_eq!(rows(&found.proposte), [HIGH, LOW]);
}

/// Lo scarto di una confermata scrive due file: se la scrittura di `blocked` fallisce, la
/// conferma resta, anche alla riapertura, e riprovando lo scarto riesce.
fn half_written(blocked: &str) {
    let temp = TempDir::new();
    let folder = peaks(&temp.0);
    // Una confermata che la regola propone e una che non propone più.
    let old = format!(
        "{},anomaly_rr,,\"700 ms, mediana 1000 ms\",confirmed,1",
        at(100)
    );
    fs::write(folder.join("annotations.csv"), format!("{HEADER}{old}\n")).unwrap();
    let (library, detail) = open(&folder);
    let key = &detail.chiave;
    decide(&library, key, 300, Decision::Confirm).unwrap();
    let confirmed = read(&folder, "annotations.csv");
    let both = [(Signal::Hr, at(300)), (Signal::Rr, at(100))];

    // Una cartella al posto del file temporaneo: quel file non si scrive.
    let obstacle = folder.join(format!(".{blocked}.tmp"));
    fs::create_dir(&obstacle).unwrap();
    for (signal, start) in both {
        let failed = library.decide(key, signal, start, Decision::Discard);
        assert!(failed.err().unwrap().contains(blocked));
    }
    assert_eq!(read(&folder, "annotations.csv"), confirmed);

    let old = (100, "Confermata a mano", Some("700 ms"), Some("1000 ms"));
    let high = (300, "Confermata a mano", Some("82 bpm"), Some("60 bpm"));
    let (again, reopened) = open(&folder);
    for (library, key) in [(&library, key), (&again, &reopened.chiave)] {
        let found = library.anomalies(key).unwrap();
        assert_eq!(rows(&found.proposte), [old, high, LOW]);
        assert_eq!(rows(&found.scartate), []);
    }
    assert!(packaged(&folder, 0)
        .unwrap()
        .contains(&confirmed[HEADER.len()..]));

    fs::remove_dir(&obstacle).unwrap();
    // Senza riaprire la sessione.
    for (signal, start) in both {
        library
            .decide(key, signal, start, Decision::Discard)
            .unwrap();
    }
    let found = library.anomalies(key).unwrap();
    assert_eq!(rows(&found.proposte), [LOW]);
    assert_eq!(found.scartate.len(), 2);
    assert_eq!(read(&folder, "annotations.csv"), HEADER);
    assert_eq!(
        read(&folder, "anomalies.csv"),
        format!(
            "{DISCARDED}{},anomaly_hr\n{},anomaly_rr\n",
            at(300),
            at(100)
        )
    );
}

#[test]
fn scarto_di_una_confermata_se_anomalies_non_si_scrive() {
    half_written("anomalies.csv");
}

#[test]
fn scarto_di_una_confermata_se_annotations_non_si_scrive() {
    half_written("annotations.csv");
}

/// `annotations.csv` del pacchetto creato con lo scarto `offset_s`.
fn packaged(folder: &Path, offset_s: i64) -> Option<String> {
    let options = Options {
        notes: true,
        averages: Averages::default(),
        offset_ns: offset_s * SECOND,
        drop_backward_rr: false,
    };
    let made = export(&load(folder), &options, &|_| {}, &AtomicBool::new(false)).unwrap();
    let mut zip = zip::ZipArchive::new(File::open(made).unwrap()).unwrap();
    let mut content = String::new();
    zip.by_name("annotations.csv")
        .ok()?
        .read_to_string(&mut content)
        .unwrap();
    Some(content)
}

fn high(second: i64) -> String {
    format!(
        "{},anomaly_hr,{},\"82 bpm, mediana 60 bpm\",confirmed,1\n",
        at(second),
        at(second + 2) + 1
    )
}

fn low(second: i64) -> String {
    format!(
        "{},anomaly_hr,,\"40 bpm, mediana 60 bpm\",confirmed,1\n",
        at(second)
    )
}

#[test]
fn pacchetto_le_proposte_intatte_sono_confermate() {
    let temp = TempDir::new();
    let folder = peaks(&temp.0);
    let before = contents(&folder);

    let written = packaged(&folder, 0).unwrap();

    assert_eq!(written, format!("{HEADER}{}{}", high(300), low(500)));
    assert_eq!(contents(&folder), before, "la sessione non cambia");
}

#[test]
fn pacchetto_con_scartata_confermata_nota_e_scarto() {
    let temp = TempDir::new();
    let folder = peaks(&temp.0);
    let note = format!("{},manual,,\"nota finta\",manual,1\n", at(400));
    std::fs::write(folder.join("annotations.csv"), format!("{HEADER}{note}")).unwrap();
    let (library, detail) = open(&folder);
    decide(&library, &detail.chiave, 300, Decision::Discard).unwrap();
    let before = contents(&folder);

    let written = packaged(&folder, 90).unwrap();

    // Con lo scarto le righe sono riscritte come nella copia, con le virgolette solo se servono.
    let moved = format!("{},manual,,nota finta,manual,1\n", at(490));
    assert_eq!(written, format!("{HEADER}{moved}{}", low(590)));
    assert_eq!(contents(&folder), before, "la sessione non cambia");

    // Confermata a mano: entra una volta sola.
    let (library, detail) = open(&folder);
    decide(&library, &detail.chiave, 500, Decision::Confirm).unwrap();
    assert_eq!(
        packaged(&folder, 0).unwrap(),
        format!("{HEADER}{note}{}", low(500))
    );
}

#[test]
fn pacchetto_senza_sapere_le_scartate_non_aggiunge_proposte() {
    let temp = TempDir::new();
    let folder = peaks(&temp.0);
    std::fs::write(folder.join("anomalies.csv"), "rovinato\n").unwrap();

    assert_eq!(packaged(&folder, 0), None);
}
