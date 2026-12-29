mod common;

use common::{info, json, read, TempDir};
use polarpap::quality::Reason;
use polarpap::recorder::{Action, Recorder};
use polarpap::signal::{EcgFrame, HrPacket};
use std::path::PathBuf;

const T0: i64 = 1_790_000_000_000_000_000;
const HOUR: i64 = 3_600_000_000_000;

fn at(ms: i64) -> i64 {
    T0 + ms * 1_000_000
}

fn frame(i: i64) -> EcgFrame {
    EcgFrame {
        last_sensor_ns: 1_000_000_000 + i * 276_923_077,
        microvolts: vec![5; 36],
    }
}

fn beat() -> HrPacket {
    HrPacket::decode(&[0x10, 60, 0, 4]).unwrap()
}

fn tick(recorder: &mut Recorder, ms: i64) -> bool {
    matches!(recorder.tick(at(ms), at(ms), 0), Some(Action::Reconnect))
}

/// Fascia collegata, con ECG e battito in arrivo.
fn ready() -> Recorder {
    let mut recorder = Recorder::default();
    recorder.connected(at(0), "SYNTHETIC H10");
    for i in 0..10 {
        recorder.ecg(at(i * 277), &frame(i));
    }
    recorder.hr(at(2600), &beat());
    recorder
}

fn start(recorder: &mut Recorder, temp: &TempDir) -> PathBuf {
    recorder
        .start(at(2800), at(2800), 0, &temp.0, &info())
        .unwrap()
}

#[test]
fn si_registra_solo_con_ecg_calibrato_e_battito() {
    let temp = TempDir::new();
    let mut recorder = Recorder::default();
    recorder.connected(at(0), "SYNTHETIC H10");
    for i in 0..9 {
        recorder.ecg(at(i * 277), &frame(i));
    }
    recorder.hr(at(2400), &beat());
    assert!(!recorder.ecg_ready());
    assert!(recorder
        .start(at(2500), at(2500), 0, &temp.0, &info())
        .is_err());
    recorder.ecg(at(2500), &frame(9));
    assert!(recorder.can_start());
    recorder.disconnected(at(2600), "Disconnected");
    assert!(!recorder.can_start());
    assert_eq!(std::fs::read_dir(&temp.0).unwrap().count(), 0);
}

#[test]
fn battito_fermo_chiede_di_ricollegare_una_volta() {
    let mut recorder = ready();
    assert!(!tick(&mut recorder, 14_600));
    assert!(tick(&mut recorder, 14_700));
    assert!(!tick(&mut recorder, 30_000));
}

/// Come PolarPAP: 35 secondi dopo il collegamento, senza ECG pronto, si rifà tutto.
#[test]
fn ecg_fermo_con_battito_vivo_chiede_di_ricollegare() {
    let temp = TempDir::new();
    let mut recorder = ready();
    let folder = start(&mut recorder, &temp);
    let mut asked = Vec::new();
    for ms in (3000..=60_000).step_by(200) {
        recorder.hr(at(ms), &beat());
        if tick(&mut recorder, ms) {
            asked.push(ms);
        }
    }
    assert_eq!(asked, [35_200]);
    recorder.stop(at(60_000)).unwrap();
    let events = read(&folder, "000_events.csv");
    let row = "\"bluetooth_or_parse_error\",\"Connection setup timed out; retrying.\"";
    assert_eq!(events.matches(row).count(), 1, "{events}");
}

#[test]
fn ecg_mai_pronto_chiede_di_ricollegare_e_quello_regolare_no() {
    let mut silent = Recorder::default();
    silent.connected(at(0), "SYNTHETIC H10");
    assert!(!tick(&mut silent, 35_000));
    assert!(tick(&mut silent, 35_200));

    let mut regular = ready();
    for i in 10..200 {
        regular.ecg(at(i * 277), &frame(i));
        regular.hr(at(i * 277), &beat());
        assert!(!tick(&mut regular, i * 277));
    }
}

#[test]
fn eventi_di_collegamento_nel_file() {
    let temp = TempDir::new();
    let mut recorder = ready();
    let folder = start(&mut recorder, &temp);
    recorder.bluetooth_state(at(3000), 4);
    recorder.error(at(3100), "synthetic failure");
    recorder.tick(at(20_000), at(20_000), 0);
    assert_eq!(recorder.elapsed_s(at(20_000)), Some(17));
    recorder.stop(at(20_000)).unwrap();
    let events = read(&folder, "000_events.csv");
    for expected in [
        "\"bluetooth_state\",\"4\"",
        "\"bluetooth_or_parse_error\",\"synthetic failure\"",
        "\"reconnect_requested\",\"HR stream stalled for more than 12 seconds\"",
    ] {
        assert!(events.contains(expected), "{expected}");
    }
    assert!(!recorder.recording());
    assert_eq!(recorder.elapsed_s(at(21_000)), None);
}

#[test]
fn errore_di_scrittura_termina_la_sessione_ma_non_il_collegamento() {
    let temp = TempDir::new();
    let mut recorder = ready();
    let folder = start(&mut recorder, &temp);
    // Il file dell'ora successiva esiste già: il cambio di file non può riuscire.
    std::fs::write(folder.join("001_ecg.csv"), "intatto").unwrap();
    std::fs::write(folder.join("001_hr.csv"), "intatto").unwrap();
    recorder.hr(at(2800) + HOUR, &beat());
    assert!(!recorder.recording());
    assert!(recorder
        .failure()
        .unwrap()
        .contains("Registrazione interrotta"));
    assert_eq!(json(&folder)["status"], "write_error");
    assert_eq!(read(&folder, "001_hr.csv"), "intatto");
    // Il collegamento continua, il messaggio resta e si può registrare di nuovo.
    for i in 10..20 {
        recorder.ecg(at(i * 277) + HOUR, &frame(i));
    }
    recorder.tick(at(6000) + HOUR, at(6000) + HOUR, 0);
    assert!(recorder.failure().is_some() && recorder.can_start());
    recorder.stop(at(7000) + HOUR).unwrap();
    assert_eq!(json(&folder)["status"], "write_error");
}

#[test]
fn cartella_non_scrivibile() {
    let mut recorder = ready();
    let missing = PathBuf::from("/dev/null/nessuna");
    assert!(recorder
        .start(at(2800), at(2800), 0, &missing, &info())
        .is_err());
    assert!(!recorder.recording());
    assert!(recorder.failure().is_some() && recorder.can_start());
}

/// Pacchetto `i` con un segnale regolare, o con rumore di ±300 µV.
fn signal(i: i64, noisy: bool) -> EcgFrame {
    let sample = |n: i64| match (noisy, n % 130, n % 2) {
        (true, _, 0) => -300,
        (true, _, _) => 300,
        (false, 65, _) => 1000,
        (false, _, odd) => odd as i32 * 10,
    };
    EcgFrame {
        microvolts: (i * 36..(i + 1) * 36).map(sample).collect(),
        ..frame(i)
    }
}

/// Pacchetti ECG, battito e passi del motore per i pacchetti `range`.
fn feed(recorder: &mut Recorder, range: std::ops::Range<i64>, noisy: bool) {
    for i in range {
        recorder.ecg(at(i * 277), &signal(i, noisy));
        recorder.hr(at(i * 277), &beat());
        recorder.tick(at(i * 277), at(i * 277), 0);
    }
}

/// Passi ogni 200 ms finché il motore chiede lo stop; restituisce quando.
fn auto_stop_at(recorder: &mut Recorder, from: i64) -> Option<i64> {
    (1..=5000)
        .map(|k| from + k * 200)
        .find(|&ms| matches!(recorder.tick(at(ms), at(ms), 0), Some(Action::AutoStop)))
}

#[test]
fn inizio_e_fine_del_tratto_sono_negli_eventi() {
    let temp = TempDir::new();
    let mut recorder = ready();
    let folder = start(&mut recorder, &temp);
    feed(&mut recorder, 11..60, true);
    assert_eq!(recorder.signal_problem(), Some(Reason::Noise));
    feed(&mut recorder, 60..110, false);
    assert_eq!(recorder.signal_problem(), None);
    recorder.stop(at(110 * 277)).unwrap();
    let events = read(&folder, "000_events.csv");
    for name in [
        "\"invalid_data_start\",\"reason=noise; since_unix_ns=",
        "\"invalid_data_end\",\"since_unix_ns=",
    ] {
        assert_eq!(events.matches(name).count(), 1, "{events}");
    }
}

#[test]
fn rr_irregolari_con_ecg_regolare_nessun_evento() {
    let temp = TempDir::new();
    let mut recorder = ready();
    let folder = start(&mut recorder, &temp);
    for i in 11..200 {
        // R-R alternati di 600 e 1100 ms (614 e 1126 in 1/1024 di secondo).
        let rr: u16 = if i % 2 == 0 { 614 } else { 1126 };
        let [low, high] = rr.to_le_bytes();
        recorder.ecg(at(i * 277), &signal(i, false));
        recorder.hr(
            at(i * 277),
            &HrPacket::decode(&[0x10, 60, low, high]).unwrap(),
        );
        recorder.tick(at(i * 277), at(i * 277), 0);
    }
    recorder.stop(at(200 * 277)).unwrap();
    let events = read(&folder, "000_events.csv");
    assert!(!events.contains("invalid_data_start"), "{events}");
}

#[test]
fn stop_automatico_a_fascia_scollegata() {
    let temp = TempDir::new();
    let mut recorder = ready();
    let folder = start(&mut recorder, &temp);
    feed(&mut recorder, 11..40, false);
    let last_ecg = 39 * 277;
    recorder.disconnected(at(last_ecg + 100), "Disconnected");
    let stop = auto_stop_at(&mut recorder, last_ecg);
    assert_eq!(stop, Some(last_ecg + 900_000));
    recorder.auto_stop(at(last_ecg + 900_000)).unwrap();
    assert!(!recorder.recording());
    assert_eq!(recorder.signal_problem(), None);
    let session = json(&folder);
    assert_eq!(session["status"], "completed");
    assert_eq!(
        session["end_unix_ns"],
        at(last_ecg + 900_000).to_string().as_str()
    );
    let events = read(&folder, "000_events.csv");
    let row = format!(
        "\"auto_stop\",\"15 minutes without valid data; since_unix_ns={}\"",
        at(last_ecg)
    );
    let auto = events.find(&row).expect(&events);
    assert!(
        auto < events.find("\"recording_stopped\"").unwrap(),
        "{events}"
    );
}

#[test]
fn stop_manuale_chiude_il_tratto() {
    let temp = TempDir::new();
    let mut recorder = ready();
    let folder = start(&mut recorder, &temp);
    feed(&mut recorder, 11..60, true);
    recorder.stop(at(60 * 277)).unwrap();
    let events = read(&folder, "000_events.csv");
    let row = "\"invalid_data_end\",\"session_closed\"";
    assert_eq!(events.matches(row).count(), 1, "{events}");
}

#[test]
fn nuova_registrazione_riparte_da_zero() {
    let temp = TempDir::new();
    let mut recorder = ready();
    start(&mut recorder, &temp);
    recorder.disconnected(at(3000), "Disconnected");
    let stopped = auto_stop_at(&mut recorder, 3000).unwrap();
    recorder.auto_stop(at(stopped)).unwrap();

    recorder.connected(at(stopped), "SYNTHETIC H10");
    for i in 0..10 {
        recorder.ecg(at(stopped + i * 277), &signal(i, false));
    }
    recorder.hr(at(stopped + 2600), &beat());
    recorder
        .start(at(stopped + 2800), at(stopped + 2800), 0, &temp.0, &info())
        .unwrap();
    assert!(!matches!(
        recorder.tick(at(stopped + 3000), at(stopped + 3000), 0),
        Some(Action::AutoStop)
    ));
    assert_eq!(recorder.signal_problem(), None);
}

#[test]
fn contatto_assente_apre_un_tratto_e_il_ricollegamento_lo_dimentica() {
    let temp = TempDir::new();
    let mut recorder = ready();
    let folder = start(&mut recorder, &temp);
    // Contatto previsto dalla fascia ma non rilevato.
    let loose = HrPacket::decode(&[0x14, 60, 0, 4]).unwrap();
    for i in 11..40 {
        recorder.ecg(at(i * 277), &signal(i, false));
        recorder.hr(at(i * 277), &loose);
        recorder.tick(at(i * 277), at(i * 277), 0);
    }
    assert_eq!(recorder.signal_problem(), Some(Reason::NoContact));

    // Dopo il ricollegamento, prima del nuovo battito, il contatto di prima non vale più.
    recorder.disconnected(at(40 * 277), "Disconnected");
    recorder.connected(at(41 * 277), "SYNTHETIC H10");
    for i in 41..80 {
        recorder.ecg(at(i * 277), &signal(i, false));
        recorder.tick(at(i * 277), at(i * 277), 0);
    }
    assert_eq!(recorder.signal_problem(), None);
    recorder.stop(at(80 * 277)).unwrap();
    let events = read(&folder, "000_events.csv");
    let row = "\"invalid_data_start\",\"reason=no_contact; since_unix_ns=";
    assert_eq!(events.matches(row).count(), 1, "{events}");
}

#[test]
fn errore_di_disco_non_diventa_stop_automatico() {
    let temp = TempDir::new();
    let mut recorder = ready();
    let folder = start(&mut recorder, &temp);
    std::fs::write(folder.join("001_events.csv"), "intatto").unwrap();
    recorder.disconnected(at(2900), "Disconnected");
    // Un'ora dopo senza ECG: lo stop sarebbe dovuto, ma la scrittura fallisce prima.
    let late = at(2800) + HOUR;
    assert!(!matches!(
        recorder.tick(late, late, 0),
        Some(Action::AutoStop)
    ));
    assert!(!recorder.recording());
    assert!(recorder.failure().is_some());
}

/// Orari dei battiti scritti nel file.
fn rr_times(folder: &std::path::Path) -> Vec<i64> {
    read(folder, "000_rr.csv")
        .lines()
        .skip(1)
        .map(|l| l.split(',').next().unwrap().parse().unwrap())
        .collect()
}

#[test]
fn orari_rr_crescenti_dopo_discontinuita_e_riconnessione() {
    let temp = TempDir::new();
    let mut recorder = ready();
    let folder = start(&mut recorder, &temp);
    // Battiti di un secondo arrivati ogni 100 ms: le stime vanno avanti sull'arrivo.
    let burst = |recorder: &mut Recorder, from: i64| {
        for k in 0..4 {
            recorder.hr(at(from + k * 100), &beat());
        }
    };
    burst(&mut recorder, 3000);
    recorder.ecg(at(3400), &frame(20));
    burst(&mut recorder, 3500);
    recorder.disconnected(at(4000), "Disconnected");
    recorder.connected(at(4100), "SYNTHETIC H10");
    burst(&mut recorder, 4200);
    recorder.stop(at(5000)).unwrap();
    assert!(read(&folder, "000_events.csv").contains("ecg_gap_or_clock_discontinuity"));
    let times = rr_times(&folder);
    assert_eq!(times.len(), 12);
    assert!(times.is_sorted(), "{times:?}");
}

#[test]
fn raffica_rr_dopo_un_buco_ecg_mantiene_gli_orari_veri() {
    let temp = TempDir::new();
    let mut recorder = ready();
    let folder = start(&mut recorder, &temp);
    recorder.hr(at(3600), &beat());
    recorder.hr(at(4600), &beat());
    // Blocco di 10 s: tornano l'ECG, con un buco, e poi insieme i battiti dal 5600 al 14600.
    recorder.ecg(at(15_000), &frame(60));
    for k in 0..10 {
        recorder.hr(at(15_000 + k), &beat());
    }
    recorder.hr(at(15_600), &beat());
    recorder.stop(at(16_000)).unwrap();
    assert!(read(&folder, "000_events.csv").contains("ecg_gap_or_clock_discontinuity"));
    let expected: Vec<i64> = (0..13).map(|k| at(3600 + k * 1000)).collect();
    assert_eq!(rr_times(&folder), expected);
}

#[test]
fn sessione_completata_dopo_stop_e_dopo_stop_automatico() {
    let temp = TempDir::new();
    let mut recorder = ready();
    let folder = start(&mut recorder, &temp);
    assert_eq!(recorder.take_completed(), None);
    recorder.stop(at(3000)).unwrap();
    assert_eq!(recorder.take_completed(), Some(folder));
    assert_eq!(recorder.take_completed(), None);

    let temp = TempDir::new();
    let mut recorder = ready();
    let folder = start(&mut recorder, &temp);
    recorder.auto_stop(at(3000)).unwrap();
    assert_eq!(recorder.take_completed(), Some(folder));
    assert_eq!(recorder.take_completed(), None);
}

#[test]
fn errore_di_scrittura_senza_sessione_completata() {
    let temp = TempDir::new();
    let mut recorder = ready();
    let folder = start(&mut recorder, &temp);
    std::fs::write(folder.join("001_ecg.csv"), "intatto").unwrap();
    recorder.hr(at(2800) + HOUR, &beat());
    assert!(recorder.failure().is_some());
    recorder.stop(at(3000) + HOUR).unwrap();
    assert_eq!(recorder.take_completed(), None);
}

#[test]
fn eventi_recenti_partono_dall_avvio() {
    let temp = TempDir::new();
    let mut recorder = ready();
    // Prima dell'avvio non si tiene nulla.
    assert_eq!(recorder.recent_events().count(), 0);
    start(&mut recorder, &temp);
    let (ns, name, _) = recorder.recent_events().next().unwrap();
    assert_eq!((ns, name), (at(2800), "recording_started"));
}

#[test]
fn eventi_recenti_al_massimo_venti() {
    let temp = TempDir::new();
    let mut recorder = ready();
    start(&mut recorder, &temp);
    for i in 0..30 {
        recorder.error(at(3000 + i), &format!("sintetico {i}"));
    }
    assert_eq!(recorder.recent_events().count(), 20);
    let (ns, name, detail) = recorder.recent_events().next().unwrap();
    assert_eq!(
        (ns, name, detail),
        (at(3029), "bluetooth_or_parse_error", "sintetico 29")
    );
}

#[test]
fn un_nuovo_avvio_svuota_gli_eventi() {
    let temp = TempDir::new();
    let mut recorder = ready();
    start(&mut recorder, &temp);
    recorder.error(at(3000), "sintetico");
    recorder.stop(at(4000)).unwrap();
    // Dopo la chiusura l'elenco resta, con la fine in testa, e non cresce più.
    recorder.error(at(4500), "a sessione chiusa");
    let names: Vec<&str> = recorder.recent_events().map(|e| e.1).collect();
    assert_eq!(
        names,
        [
            "recording_stopped",
            "bluetooth_or_parse_error",
            "recording_started"
        ]
    );
    recorder
        .start(at(5000), at(5000), 0, &temp.0, &info())
        .unwrap();
    let names: Vec<&str> = recorder.recent_events().map(|e| e.1).collect();
    assert_eq!(names, ["recording_started"]);
    assert_eq!(recorder.last_session(), Some((at(5000), 0)));
}

#[test]
fn la_durata_resta_dopo_lo_stop() {
    let temp = TempDir::new();
    let mut recorder = ready();
    assert_eq!(recorder.last_session(), None);
    start(&mut recorder, &temp);
    recorder.tick(at(12_800), at(12_800), 0);
    assert_eq!(recorder.last_session(), Some((at(2800), 10)));
    recorder.stop(at(92_800)).unwrap();
    assert_eq!(recorder.last_session().unwrap().1, 90);
    recorder.tick(at(200_000), at(200_000), 0);
    assert_eq!(recorder.last_session(), Some((at(2800), 90)));
}

/// Stop con il segnale non valido: il file chiude il tratto, ma a video il segnale
/// non è tornato valido.
#[test]
fn chiusura_nel_tratto_non_valido_non_dice_segnale_tornato() {
    let temp = TempDir::new();
    let mut recorder = ready();
    start(&mut recorder, &temp);
    feed(&mut recorder, 11..60, true);
    recorder.auto_stop(at(60 * 277)).unwrap();
    let names: Vec<&str> = recorder.recent_events().map(|e| e.1).collect();
    assert_eq!(
        names[..3],
        ["recording_stopped", "auto_stop", "invalid_data_start"]
    );
}

#[test]
fn errore_di_scrittura_lascia_durata_ed_eventi() {
    let temp = TempDir::new();
    let mut recorder = ready();
    let folder = start(&mut recorder, &temp);
    std::fs::write(folder.join("001_hr.csv"), "intatto").unwrap();
    recorder.hr(at(2800) + HOUR, &beat());
    assert!(!recorder.recording());
    assert_eq!(recorder.last_session(), Some((at(2800), 3600)));
    assert!(recorder.recent_events().any(|e| e.1 == "recording_started"));
}

#[test]
fn errore_di_scrittura_conserva_le_annotazioni() {
    let temp = TempDir::new();
    let mut recorder = ready();
    let folder = start(&mut recorder, &temp);
    let id = recorder.annotate(at(3000)).unwrap();
    std::fs::write(folder.join("001_hr.csv"), "intatto").unwrap();
    recorder.hr(at(2800) + HOUR, &beat());
    assert!(!recorder.recording());
    assert_eq!(recorder.session_annotations().len(), 1);
    assert_eq!(recorder.session_annotations()[0].id, id);
}

const ANNOTATIONS: &str = "start_unix_ns,type,end_unix_ns,value,quality,segment\n";

#[test]
fn annotare_crea_il_file_con_una_riga() {
    let temp = TempDir::new();
    let mut recorder = ready();
    let folder = start(&mut recorder, &temp);
    recorder.annotate(at(3000)).unwrap();
    assert_eq!(
        read(&folder, "annotations.csv"),
        format!("{ANNOTATIONS}{},manual,,\"\",manual,1\n", at(3000))
    );
}

#[test]
fn senza_annotazioni_il_file_non_esiste() {
    let temp = TempDir::new();
    let mut recorder = ready();
    let folder = start(&mut recorder, &temp);
    recorder.stop(at(4000)).unwrap();
    assert!(!folder.join("annotations.csv").exists());
}

#[test]
fn rinominare_con_virgole_e_virgolette() {
    let temp = TempDir::new();
    let mut recorder = ready();
    let folder = start(&mut recorder, &temp);
    let first = recorder.annotate(at(3000)).unwrap();
    let second = recorder.annotate(at(4000)).unwrap();
    let name = "Perdita d'aria, \"forte\"\nperché sì";
    recorder.rename_annotation(first, name).unwrap();
    assert_ne!(first, second);
    assert_eq!(recorder.annotations()[0].name, name);
    let quoted = "\"Perdita d'aria, \"\"forte\"\"\nperché sì\"";
    assert_eq!(
        read(&folder, "annotations.csv"),
        format!(
            "{ANNOTATIONS}{},manual,,{quoted},manual,1\n{},manual,,\"\",manual,1\n",
            at(3000),
            at(4000)
        )
    );
}

#[test]
fn eliminare_toglie_la_riga() {
    let temp = TempDir::new();
    let mut recorder = ready();
    let folder = start(&mut recorder, &temp);
    let first = recorder.annotate(at(3000)).unwrap();
    let second = recorder.annotate(at(4000)).unwrap();
    recorder.remove_annotation(second).unwrap();
    assert_eq!(
        read(&folder, "annotations.csv"),
        format!("{ANNOTATIONS}{},manual,,\"\",manual,1\n", at(3000))
    );
    // Un identificativo eliminato non torna su un'altra annotazione.
    assert_ne!(recorder.annotate(at(5000)).unwrap(), second);
    assert!(recorder.remove_annotation(second).is_err());
    assert!(recorder.rename_annotation(second, "x").is_err());
    assert_eq!(recorder.annotations()[0].id, first);
}

#[test]
fn fuori_registrazione_si_rifiuta() {
    let temp = TempDir::new();
    let mut recorder = ready();
    assert!(recorder.annotate(at(2700)).is_err());
    let folder = start(&mut recorder, &temp);
    let id = recorder.annotate(at(3000)).unwrap();
    recorder.stop(at(4000)).unwrap();
    let saved = read(&folder, "annotations.csv");
    assert!(recorder.annotate(at(5000)).is_err());
    assert!(recorder.rename_annotation(id, "tardi").is_err());
    assert!(recorder.remove_annotation(id).is_err());
    assert!(recorder.annotations().is_empty());
    assert_eq!(read(&folder, "annotations.csv"), saved);
}

#[test]
fn errore_di_scrittura_non_ferma_la_registrazione() {
    let temp = TempDir::new();
    let mut recorder = ready();
    let folder = start(&mut recorder, &temp);
    let id = recorder.annotate(at(3000)).unwrap();
    let saved = read(&folder, "annotations.csv");
    // Una cartella al posto del file temporaneo: la scrittura non può riuscire.
    let temporary = folder.join(".annotations.csv.tmp");
    std::fs::create_dir(&temporary).unwrap();
    let error = recorder.annotate(at(3100)).unwrap_err();
    assert!(error.starts_with("Annotazione non salvata"), "{error}");
    assert!(recorder.rename_annotation(id, "nome").is_err());
    assert!(recorder.remove_annotation(id).is_err());
    assert_eq!(read(&folder, "annotations.csv"), saved);
    assert_eq!(recorder.annotations().len(), 1);
    assert_eq!(recorder.annotations()[0].name, "");
    assert!(recorder.recording() && recorder.failure().is_none());
    std::fs::remove_dir(&temporary).unwrap();
    recorder.rename_annotation(id, "nome").unwrap();
}

#[test]
fn conteggio_uguale_a_quello_dello_stop() {
    let temp = TempDir::new();
    let mut recorder = ready();
    assert_eq!(recorder.invalid_s(at(2600)), None);
    start(&mut recorder, &temp);
    feed(&mut recorder, 11..40, false);
    assert_eq!(recorder.invalid_s(at(39 * 277)), None);
    // Fascia staccata: il conteggio parte dall'ultimo ECG e continua.
    let last_ecg = 39 * 277;
    recorder.disconnected(at(last_ecg + 100), "Disconnected");
    let stop = auto_stop_at(&mut recorder, last_ecg).unwrap();
    assert_eq!(recorder.invalid_s(at(stop - 200)), Some(899));
    assert_eq!(recorder.invalid_s(at(stop)), Some(900));
    assert_eq!(recorder.good_s(), None);
    recorder.auto_stop(at(stop)).unwrap();
    assert_eq!(recorder.invalid_s(at(stop)), None);
}

#[test]
fn breve_tratto_buono_non_azzera() {
    let temp = TempDir::new();
    let mut recorder = ready();
    start(&mut recorder, &temp);
    feed(&mut recorder, 11..100, true);
    let now = at(99 * 277);
    let counted = recorder.invalid_s(now).unwrap();
    assert_eq!(recorder.good_s(), None, "tratto ancora aperto");

    // Circa 30 secondi buoni: il tratto si chiude, il conteggio resta.
    feed(&mut recorder, 100..208, false);
    let now = at(207 * 277);
    assert_eq!(recorder.signal_problem(), None);
    assert!(recorder.invalid_s(now).unwrap() >= counted + 29);
    assert!((28..=31).contains(&recorder.good_s().unwrap()));

    // Oltre il minuto si azzera tutto.
    feed(&mut recorder, 208..340, false);
    let now = at(339 * 277);
    assert_eq!((recorder.invalid_s(now), recorder.good_s()), (None, None));
}

#[test]
fn errore_di_scrittura_compare_tra_gli_eventi() {
    let temp = TempDir::new();
    let mut recorder = ready();
    let folder = start(&mut recorder, &temp);
    assert_eq!(recorder.write_failure(), None);
    std::fs::write(folder.join("001_hr.csv"), "intatto").unwrap();
    recorder.hr(at(2800) + HOUR, &beat());
    let (ns, name, _) = recorder.recent_events().next().unwrap();
    assert_eq!((ns, name), (at(2800) + HOUR, "write_error"));
    assert_eq!(
        recorder.write_failure(),
        Some((at(2800) + HOUR, folder.as_path()))
    );
    // Solo in memoria: nel file non compare.
    assert!(!read(&folder, "000_events.csv").contains("write_error"));
    recorder.ecg(at(3000) + HOUR, &frame(10));
    assert_eq!(recorder.recent_events().next().unwrap().1, "write_error");
}
