//! Sessione aperta, su cartelle sintetiche scritte dal registratore.
// Le FIFO, che fermano un caricamento a metà, esistono solo su Unix.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

mod common;

use common::{info, TempDir};
use polarpap::library::{Library, Request, SUPERSEDED};
use polarpap::recorder::Recorder;
use polarpap::session::{utc, SessionWriter, Stream};
use polarpap::signal::{EcgFrame, HrPacket};
use polarpap::view::{Averages, Metric};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;

const SECOND: i64 = 1_000_000_000;
const START: i64 = 1_790_000_000 * SECOND;

/// Una sessione completata di un'ora.
fn session(parent: &Path, start: i64) -> PathBuf {
    let mut writer = SessionWriter::new(parent, start, "Polar H10 finta", &info()).unwrap();
    writer.finish(start + 3600 * SECOND, "completed").unwrap();
    writer.directory().to_path_buf()
}

fn name(folder: &Path) -> String {
    folder.file_name().unwrap().to_string_lossy().into_owned()
}

/// Avvia l'apertura di `id` e la tiene ferma a metà mentre `during` agisce.
#[cfg(unix)]
fn while_opening(
    library: &Library,
    folder: &Path,
    id: u64,
    during: impl FnOnce(),
) -> Result<String, String> {
    let file = folder.join("000_rr.csv");
    fs::remove_file(&file).unwrap();
    assert!(Command::new("mkfifo")
        .arg(&file)
        .status()
        .unwrap()
        .success());
    std::thread::scope(|scope| {
        let opening = scope.spawn(|| library.open(id).map(|d| d.nome));
        // Torna solo quando il caricamento ha aperto il file.
        let writer = File::options().write(true).open(&file).unwrap();
        during();
        drop(writer);
        opening.join().unwrap()
    })
}

#[cfg(unix)]
#[test]
fn l_ultima_apertura_vince() {
    let temp = TempDir::new();
    let old = session(&temp.0, START);
    let new = session(&temp.0, START + 7200 * SECOND);
    let library = Library::default();
    let list = library.list(&temp.0, None).unwrap().sessioni;

    let first = while_opening(&library, &old, list[1].id, || {
        library.open(list[0].id).unwrap();
    });

    assert_eq!(first, Err(SUPERSEDED.into()));
    assert_eq!(library.reveal_path(), Some(new));
}

#[cfg(unix)]
#[test]
fn un_apertura_rifiutata_supera_quella_in_corso() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let library = Library::default();
    let list = library.list(&temp.0, None).unwrap().sessioni;

    let opened = while_opening(&library, &folder, list[0].id, || {
        assert!(library.open(list[0].id + 100).is_err());
    });

    assert_eq!(opened, Err(SUPERSEDED.into()));
    assert_eq!(library.reveal_path(), None);
}

#[cfg(unix)]
#[test]
fn chiusa_durante_il_caricamento_resta_chiusa() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let library = Library::default();
    let list = library.list(&temp.0, None).unwrap().sessioni;

    let opened = while_opening(&library, &folder, list[0].id, || library.close());

    assert_eq!(opened, Err(SUPERSEDED.into()));
    assert_eq!(library.reveal_path(), None);
}

#[cfg(unix)]
#[test]
fn l_ultimo_elenco_vince() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let other = TempDir::new();
    session(&other.0, START);
    let file = folder.join("000_rr.csv");
    fs::remove_file(&file).unwrap();
    assert!(Command::new("mkfifo")
        .arg(&file)
        .status()
        .unwrap()
        .success());
    let library = Library::default();

    let first = std::thread::scope(|scope| {
        let listing = scope.spawn(|| library.list(&temp.0, None).map(|l| l.cartella));
        let writer = File::options().write(true).open(&file).unwrap();
        let newer = library.list(&other.0, None).unwrap().sessioni[0].id;
        drop(writer);
        (listing.join().unwrap(), newer)
    });

    let (first, newer) = first;
    assert_eq!(first, Err(SUPERSEDED.into()));
    assert!(library.open(newer).is_ok());
}

#[test]
fn la_sessione_in_registrazione_non_si_apre() {
    let temp = TempDir::new();
    let mut writer = SessionWriter::new(&temp.0, START, "Polar H10 finta", &info()).unwrap();
    writer.flush(true).unwrap();
    let library = Library::default();

    let list = library.list(&temp.0, Some(writer.directory())).unwrap();

    let row = &list.sessioni[0];
    assert_eq!((row.stato, row.apribile), ("In registrazione", false));
    assert_eq!(row.note, ["Si apre dopo lo stop"]);
    assert_eq!(
        library.open(row.id).map(|d| d.nome),
        Err("La sessione è in registrazione: si apre dopo lo stop.".into())
    );
    assert_eq!(library.reveal_path(), None);
}

#[test]
fn registrazione_avviata_durante_l_elenco_non_risulta_interrotta() {
    let temp = TempDir::new();
    let mut writer = SessionWriter::new(&temp.0, START, "Polar H10 finta", &info()).unwrap();
    writer.flush(true).unwrap();
    // Alla prima domanda non si registra ancora, poi sì.
    let mut asked = 0;
    let recording = || {
        asked += 1;
        (asked > 1).then(|| writer.directory().to_path_buf())
    };

    let list = Library::default().list_live(&temp.0, recording).unwrap();

    assert_eq!(list.sessioni[0].stato, "In registrazione");
}

#[test]
fn list_live_superato_non_sovrascrive_il_nuovo_elenco() {
    let temp = TempDir::new();
    let mut writer = SessionWriter::new(&temp.0, START, "Polar H10 finta", &info()).unwrap();
    writer.flush(true).unwrap();
    let other = TempDir::new();
    session(&other.0, START);
    let library = Library::default();
    let mut newer = None;
    let mut asked = 0;
    let recording = || {
        asked += 1;
        if asked == 1 {
            return None;
        }
        newer = Some(library.list(&other.0, None).unwrap().sessioni[0].id);
        Some(writer.directory().to_path_buf())
    };

    let result = library.list_live(&temp.0, recording);

    assert_eq!(result.map(|l| l.cartella), Err(SUPERSEDED.into()));
    assert!(library.open(newer.unwrap()).is_ok());
}

/// Il caricamento fallisce dopo "Chiudi sessione": l'errore non riguarda più nessuno.
#[cfg(unix)]
#[test]
fn un_apertura_superata_non_riporta_il_suo_errore() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let file = folder.join("000_events.csv");
    fs::remove_file(&file).unwrap();
    assert!(Command::new("mkfifo")
        .arg(&file)
        .status()
        .unwrap()
        .success());
    let library = Library::default();

    let opened = std::thread::scope(|scope| {
        let opening = scope.spawn(|| library.open_path(&folder).map(|d| d.nome));
        let writer = File::options().write(true).open(&file).unwrap();
        library.close();
        fs::rename(&folder, temp.0.join("spostata")).unwrap();
        drop(writer);
        opening.join().unwrap()
    });

    assert_eq!(opened, Err(SUPERSEDED.into()));
}

#[test]
fn righe_dell_elenco() {
    let temp = TempDir::new();
    let mut writer = SessionWriter::new(&temp.0, START, "Polar H10 finta", &info()).unwrap();
    for (s, event) in [(10, "disconnected"), (20, "connected"), (3000, "auto_stop")] {
        writer.event(START + s * SECOND, event, "prova").unwrap();
    }
    writer.finish(START + 3725 * SECOND, "completed").unwrap();
    let broken = temp.0.join("rotta");
    fs::create_dir(&broken).unwrap();
    fs::write(broken.join("session.json"), "{").unwrap();

    let list = Library::default().list(&temp.0, None).unwrap();

    assert_eq!(list.cartella, temp.0.display().to_string());
    let row = &list.sessioni[0];
    assert_eq!(row.data.as_deref(), Some("21/09/2026"));
    assert_eq!(row.inizio.as_deref(), Some("16:13:20"));
    assert_eq!(row.durata.as_deref(), Some("1 h 2 min 5 s"));
    assert_eq!((row.stato, row.apribile), ("Completata", true));
    assert_eq!(row.note, ["Stop automatico", "1 interruzione"]);
    let row = &list.sessioni[1];
    assert_eq!((row.stato, row.apribile), ("Illeggibile", false));
    assert_eq!((&row.data, &row.durata), (&None, &None));
    assert!(row.note.is_empty());
}

#[test]
fn id_di_un_elenco_vecchio_rifiutato() {
    let temp = TempDir::new();
    session(&temp.0, START);
    let library = Library::default();
    let old = library.list(&temp.0, None).unwrap().sessioni[0].id;

    let new = library.list(&temp.0, None).unwrap().sessioni[0].id;

    assert_ne!(old, new);
    assert_eq!(
        library.open(old).map(|d| d.nome),
        Err("L'elenco è cambiato: scegli di nuovo la sessione.".into())
    );
    assert!(library.open(new).is_ok());
}

#[test]
fn un_nuovo_elenco_lascia_aperta_la_sessione() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let other = TempDir::new();
    let library = Library::default();
    let id = library.list(&temp.0, None).unwrap().sessioni[0].id;
    assert_eq!(library.open(id).unwrap().nome, name(&folder));

    library.list(&other.0, None).unwrap();

    assert_eq!(library.reveal_path(), Some(folder));
}

#[test]
fn si_ricorda_solo_la_cartella_scelta() {
    let temp = TempDir::new();
    let library = Library::default();

    library.list(&temp.0, None).unwrap();
    assert_eq!(library.folder(), None);

    library.remember(&temp.0);
    library.list(&TempDir::new().0, None).unwrap();
    assert_eq!(library.folder(), Some(temp.0.clone()));
}

#[test]
fn apertura_da_percorso_e_grafico_di_tutta_la_notte() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let library = Library::default();
    let chart = |range| library.chart(range, 800, Metric::Rmssd, false, Averages::default());
    let span = |c: polarpap::view::Chart| (c.da_ms, c.a_ms);
    assert_eq!(
        chart(None).map(span),
        Err("Nessuna sessione aperta.".into())
    );

    assert_eq!(library.open_path(&folder).unwrap().nome, name(&folder));

    let start = START / 1_000_000;
    assert_eq!(chart(None).map(span), Ok((start, start + 3_600_000)));
    assert_eq!(
        chart(Some((start, start + 300_000))).map(span),
        Ok((start, start + 300_000))
    );
    library.close();
    assert_eq!(library.reveal_path(), None);
}

#[test]
fn cartella_sparita_da_un_errore() {
    let temp = TempDir::new();
    let gone = temp.0.join("sparita");
    let library = Library::default();
    let error = Err("Non riesco a leggere la cartella.".to_string());

    assert_eq!(library.list(&gone, None).map(|l| l.cartella), error);
    assert_eq!(library.open_path(&gone).map(|d| d.nome), error);

    // Sparita dopo l'elenco.
    let folder = session(&temp.0, START);
    let id = library.list(&temp.0, None).unwrap().sessioni[0].id;
    fs::remove_dir_all(folder).unwrap();
    assert_eq!(
        library.open(id).map(|d| d.nome),
        Err("Questa sessione non si può leggere.".into())
    );
}

#[test]
fn elencare_non_ferma_la_registrazione() {
    let temp = TempDir::new();
    for i in 0..30 {
        session(&temp.0, START + i * 7200 * SECOND);
    }
    let recordings = TempDir::new();
    let at = |ms: i64| START + ms * 1_000_000;
    let frame = |i: i64| EcgFrame {
        last_sensor_ns: 1_000_000_000 + i * 276_923_077,
        microvolts: vec![5; 36],
    };
    let beat = HrPacket::decode(&[0x10, 60, 0, 4]).unwrap();
    let mut recorder = Recorder::default();
    recorder.connected(at(0), "SYNTHETIC H10");
    for i in 0..10 {
        recorder.ecg(at(i * 277), &frame(i));
    }
    recorder.hr(at(2600), &beat);
    let written = recorder
        .start(at(2800), at(2800), 0, &recordings.0, &info())
        .unwrap();
    for i in 10..12 {
        recorder.ecg(at(i * 277), &frame(i));
    }
    let before = recorder.samples();
    let library = Library::default();

    // Dal dodicesimo pacchetto i campioni sono tutti successivi all'avvio.
    let mut frames = 0;
    std::thread::scope(|scope| {
        let listing = scope.spawn(|| library.list(&temp.0, None).unwrap().sessioni.len());
        while frames < 100 || !listing.is_finished() {
            recorder.ecg(at((12 + frames) * 277), &frame(12 + frames));
            frames += 1;
        }
        assert_eq!(listing.join().unwrap(), 30);
    });
    recorder.stop(at((12 + frames) * 277)).unwrap();

    let rows = common::read(&written, "000_ecg.csv").lines().count() - 1;
    assert_eq!(recorder.samples() - before, frames as u64 * 36);
    assert_eq!(rows as u64, recorder.samples());
}

/// Un minuto di ECG a 130 Hz, spostato di 1 ms: `(ns, microvolt, collegamento)`.
fn minute() -> Vec<(i64, i64, u32)> {
    (0..60 * 130)
        .map(|i| (START + 1_000_000 + i * SECOND / 130, i % 301 - 150, 1))
        .collect()
}

/// La sessione con quei campioni, aperta.
fn opened(parent: &Path, samples: &[(i64, i64, u32)]) -> (Library, PathBuf) {
    let mut writer = SessionWriter::new(parent, START, "Polar H10 finta", &info()).unwrap();
    for &(ns, uv, segment) in samples {
        let at = ns.to_string();
        let mv = format!("{:.6}", uv as f64 / 1000.0);
        let segment = segment.to_string();
        let fields = [&at, &utc(ns), "0", "0", &mv, "0", &segment, "prova"];
        writer.row(Stream::Ecg, START, &fields).unwrap();
    }
    writer.finish(START + 3600 * SECOND, "completed").unwrap();
    let folder = writer.directory().to_path_buf();
    let library = Library::default();
    library.open_path(&folder).unwrap();
    (library, folder)
}

/// Dall'inizio della notte per `seconds` secondi.
fn until(library: &Library, seconds: i64) -> Result<polarpap::view::Chart, String> {
    let start = START / 1_000_000;
    let range = Some((start, start + seconds * 1000));
    library.chart(range, 100, Metric::Rmssd, true, Averages::default())
}

#[test]
fn fino_a_30_secondi_i_campioni_originali() {
    let temp = TempDir::new();
    let (library, _) = opened(&temp.0, &minute());

    let chart = until(&library, 30).unwrap();
    assert!(chart.ecg_originale);
    let points = chart.ecg.tratti.concat();
    assert_eq!(chart.ecg.tratti.len(), 1);
    assert_eq!(points.len(), 3900);
    for (point, (ns, uv, _)) in points.iter().zip(minute()) {
        let mv = uv as f64 / 1000.0;
        assert_eq!(*point, [(ns / 1_000_000) as f64, mv, mv]);
    }
    assert_eq!((chart.ecg.basso, chart.ecg.alto), (-0.15, 0.15));

    let chart = until(&library, 31).unwrap();
    assert!(!chart.ecg_originale);
    assert!(chart.ecg.tratti.concat().len() <= 100);
}

#[test]
fn i_vuoti_spezzano_la_curva_originale() {
    let temp = TempDir::new();
    let at = |ms: i64, segment| (START + ms * 1_000_000, 5, segment);
    // 9 ms uniti, 50 ms ancora uniti, 120 ms spezzati; poi cambia il collegamento.
    let samples = [at(1, 1), at(10, 1), at(60, 1), at(180, 1), at(188, 2)];
    let (library, _) = opened(&temp.0, &samples);

    let chart = until(&library, 10).unwrap();

    let lengths: Vec<usize> = chart.ecg.tratti.iter().map(Vec::len).collect();
    assert_eq!(lengths, [3, 1, 1]);
}

#[test]
fn campioni_illeggibili_danno_un_errore() {
    let temp = TempDir::new();
    let (library, folder) = opened(&temp.0, &minute());
    fs::remove_file(folder.join("000_ecg.csv")).unwrap();

    let error = until(&library, 10).map(|c| c.da_ms);
    assert_eq!(
        error,
        Err("Non riesco a leggere i campioni originali di questo intervallo.".into())
    );
    // La panoramica è già in memoria.
    assert!(until(&library, 40).is_ok());
}

#[test]
fn valori_al_cursore_con_il_campione_ecg_vicino() {
    let temp = TempDir::new();
    let start = START / 1_000_000;
    let at = |library: &Library, ms| library.values(start + ms, Metric::Rmssd, true, true);
    assert_eq!(
        at(&Library::default(), 0).map(|v| v.ecg_mv),
        Err("Nessuna sessione aperta.".into())
    );
    // Campioni a 1 ms (-0,15 mV) e a 9 ms (-0,149 mV), poi più nulla.
    let samples = [(1, -150), (9, -149)].map(|(ms, uv)| (START + ms * 1_000_000, uv, 1));
    let (library, folder) = opened(&temp.0, &samples);

    let ecg = |ms| at(&library, ms).map(|v| v.ecg_mv);
    assert_eq!(ecg(4), Ok(Some(-0.15)));
    assert_eq!(ecg(6), Ok(Some(-0.149)));
    // Senza richiesta il campione c'è ma non si legge.
    let unasked = library.values(start + 4, Metric::Rmssd, true, false);
    assert_eq!(unasked.map(|v| v.ecg_mv), Ok(None));
    // Oltre 1/130 di secondo non c'è campione.
    assert_eq!(ecg(17), Ok(None));
    fs::remove_file(folder.join("000_ecg.csv")).unwrap();
    assert_eq!(ecg(4), Ok(None));
}

#[test]
fn media_ammette_solo_le_ampiezze_del_brief() {
    let temp = TempDir::new();
    let folder = session(&temp.0, START);
    let library = Library::default();
    library.open_path(&folder).unwrap();
    let media = |averages| {
        let page = library.chart(None, 800, Metric::Rmssd, true, averages);
        page.map(|page| page.media.is_some())
    };
    let hr = |s| Averages {
        hr: Some(s),
        ..Default::default()
    };
    let rr = |s| Averages {
        rr: Some(s),
        ..Default::default()
    };
    let hrv = |n| Averages {
        hrv: Some(n),
        ..Default::default()
    };
    assert_eq!(media(Averages::default()), Ok(false));
    for good in [
        hr(10),
        hr(300),
        rr(10),
        rr(300),
        hrv(3),
        hrv(5),
        hrv(7),
        hrv(9),
    ] {
        assert_eq!(media(good), Ok(true));
    }
    let seconds = [0, 5, 15, 310].into_iter().flat_map(|s| [hr(s), rr(s)]);
    for bad in seconds.chain([0, 4, 11].map(hrv)) {
        assert_eq!(media(bad), Err("Ampiezza non valida.".into()));
    }
}

/// Una sessione completata di un'ora, aperta; torna anche la chiave per esportarla.
fn open_one(parent: &Path) -> (Library, String) {
    session(parent, START);
    let library = Library::default();
    let id = library.list(parent, None).unwrap().sessioni[0].id;
    let key = library.open(id).unwrap().chiave;
    (library, key)
}

fn request() -> Request {
    Request {
        note: false,
        medie: None,
        scarto_s: 0,
        filtro: false,
    }
}

/// Tutto ciò che sta nella cartella delle sessioni, file nascosti compresi.
fn entries(parent: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(parent)
        .unwrap()
        .map(|e| name(&e.unwrap().path()))
        .collect();
    names.sort();
    names
}

#[test]
fn non_si_esporta_durante_una_registrazione() {
    let temp = TempDir::new();
    let (library, key) = open_one(&temp.0);
    let before = entries(&temp.0);

    let refused = library.export_package(&key, request(), true, &|_| {});

    assert_eq!(
        refused,
        Err("Durante una registrazione non si esporta.".into())
    );
    assert_eq!(entries(&temp.0), before);
    assert_eq!(library.package_path(&key), None);
}

#[test]
fn il_pacchetto_e_della_sessione_confermata() {
    let temp = TempDir::new();
    let (library, key) = open_one(&temp.0);

    // Chiusa a metà: si finisce quella che era aperta alla conferma.
    let made = library
        .export_package(&key, request(), false, &|_| library.close())
        .unwrap();

    assert!(made.ends_with("_export.zip"), "{made}");
    assert_eq!(library.package_path(&key), Some(temp.0.join(&made)));
    assert_eq!(library.package_path("altra"), None);
    assert!(library
        .export_package(&key, request(), false, &|_| {})
        .is_err());
}

#[test]
fn ampiezze_e_scarti_assurdi_non_passano() {
    let temp = TempDir::new();
    let (library, key) = open_one(&temp.0);
    let before = entries(&temp.0);
    let export = |request| library.export_package(&key, request, false, &|_| {});
    let averages = |hr, rr, hrv| Request {
        medie: Some(Averages { hr, rr, hrv }),
        ..request()
    };

    for wrong in [
        averages(Some(5), None, None),
        averages(None, Some(310), None),
        averages(None, Some(15), None),
        averages(None, None, Some(4)),
    ] {
        assert_eq!(export(wrong), Err("Ampiezza non valida.".into()));
    }
    for scarto_s in [i64::MAX, i64::MIN, i64::MAX / 1_000_000_000] {
        assert!(export(Request {
            scarto_s,
            ..request()
        })
        .is_err());
    }
    assert_eq!(entries(&temp.0), before);
}

#[test]
fn annullata_o_interrotta_dalla_chiusura_non_lascia_file() {
    let temp = TempDir::new();
    let (library, key) = open_one(&temp.0);
    let before = entries(&temp.0);

    let cancelled = library.export_package(&key, request(), false, &|_| library.cancel_export());
    assert_eq!(cancelled, Err("Esportazione annullata.".into()));
    assert_eq!(entries(&temp.0), before);

    // All'uscita dall'app: `stop_export` torna solo a esportazione finita.
    let (started, wait) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        let library = &library;
        scope.spawn(move || {
            let slow = |_| {
                let _ = started.send(());
                std::thread::sleep(std::time::Duration::from_millis(100));
            };
            let _ = library.export_package(&key, request(), false, &slow);
        });
        wait.recv().unwrap();
        let _stopped = library.stop_export();
        assert_eq!(entries(&temp.0), before);
    });
}

#[test]
fn il_pacchetto_va_nella_cartella_scelta() {
    let temp = TempDir::new();
    let (library, key) = open_one(&temp.0);
    // All'inizio si propone accanto alla sessione.
    assert_eq!(library.export_folder(), Some(temp.0.clone()));
    let other = TempDir::new();
    library.set_export_folder(Some(other.0.clone()));
    assert_eq!(library.export_folder(), Some(other.0.clone()));
    let before = entries(&temp.0);
    let seen = std::cell::RefCell::new(Vec::new());

    let made = library
        .export_package(&key, request(), false, &|_| {
            seen.borrow_mut().extend(entries(&other.0))
        })
        .unwrap();

    // Anche il file provvisorio nasce nella destinazione, che può essere un altro disco.
    assert!(
        seen.borrow().iter().any(|n| n.ends_with(".tmp")),
        "{seen:?}"
    );
    assert_eq!(entries(&other.0), std::slice::from_ref(&made));
    assert_eq!(library.package_path(&key), Some(other.0.join(&made)));
    assert_eq!(entries(&temp.0), before);
}

#[test]
fn il_pacchetto_non_entra_nella_cartella_della_sessione() {
    let temp = TempDir::new();
    let (library, key) = open_one(&temp.0);
    let folder = PathBuf::from(&key);
    let before = entries(&folder);
    library.set_export_folder(Some(folder.clone()));

    let refused = library.export_package(&key, request(), false, &|_| {});

    assert_eq!(
        refused,
        Err("Scegli una cartella di destinazione fuori dalla sessione.".into())
    );
    assert_eq!(entries(&folder), before);
}
