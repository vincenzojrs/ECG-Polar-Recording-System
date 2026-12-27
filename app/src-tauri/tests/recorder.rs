mod common;

use common::{info, json, read, TempDir};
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
