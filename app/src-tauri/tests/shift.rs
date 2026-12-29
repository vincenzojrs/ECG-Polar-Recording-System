//! Copia con gli orari spostati, contro quella di Sources/TimeShift.swift (Tests/golden.command).

mod common;

use common::{info, json, read, TempDir};
use polarpap::anomalies::Signal;
use polarpap::library::{Decision, Library};
use polarpap::session::{SessionWriter, Stream};
use polarpap::shift::{create_copy, create_shifted_copy, Copies, CopyState, ManualState};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn repo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// La sessione di riferimento, copiata in una cartella temporanea.
fn source(temp: &TempDir) -> PathBuf {
    let folder = temp.0.join("originale");
    fs::create_dir(&folder).unwrap();
    let expected = repo("Tests/golden/expected");
    for name in names(&expected) {
        fs::copy(expected.join(&name), folder.join(&name)).unwrap();
    }
    folder
}

fn ns(value: &serde_json::Value) -> i64 {
    value.as_str().unwrap().parse().unwrap()
}

#[test]
fn copia_come_quella_dell_app_swift() {
    let temp = TempDir::new();
    let swift = repo("Tests/golden/expected-shift");
    let mut want = json(&swift);
    let offset = ns(&want["time_shift_offset_ns"]);
    let copy = create_shifted_copy(&source(&temp), offset).unwrap();

    assert_eq!(names(&copy), names(&swift));
    for name in names(&swift).iter().filter(|n| n.ends_with(".csv")) {
        let (have, want) = (read(&copy, name), read(&swift, name));
        for (i, (h, w)) in have.lines().zip(want.lines()).enumerate() {
            assert_eq!(h, w, "{name}, riga {}", i + 1);
        }
        assert!(have == want, "{name}: byte diversi");
    }

    let mut have = json(&copy);
    assert!(have["time_zone"].is_string());
    assert!(have["utc_offset_at_start_s"].is_i64());
    assert!(ns(&have["time_shift_created_at_unix_ns"]) > 0);
    for key in [
        "time_zone",
        "utc_offset_at_start_s",
        "time_shift_created_at_unix_ns",
    ] {
        want.as_object_mut().unwrap().remove(key).unwrap();
        have.as_object_mut().unwrap().remove(key).unwrap();
    }
    assert_eq!(have, want);
    let name = copy.file_name().unwrap().to_str().unwrap();
    assert!(name.len() == 25 && name.ends_with("_shifted"), "{name}");
}

#[test]
fn originale_intatto_e_scarto_positivo() {
    let temp = TempDir::new();
    let source = source(&temp);
    let files = |folder: &Path| -> Vec<(String, Vec<u8>)> {
        names(folder)
            .into_iter()
            .map(|n| (n.clone(), fs::read(folder.join(n)).unwrap()))
            .collect()
    };
    let before = files(&source);
    let offset = 90_000_000_000;
    let copy = create_shifted_copy(&source, offset).unwrap();

    assert!(files(&source) == before, "originale modificato");
    let start = |folder: &Path| ns(&json(folder)["start_unix_ns"]);
    assert_eq!(start(&copy), start(&source) + offset);
    let output = Command::new("python3")
        .arg(repo("Tests/validate_session.py"))
        .arg(&copy)
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["errors"], serde_json::json!([]), "{report}");
}

#[test]
fn scarto_zero_o_sessione_non_completata_senza_copia() {
    let temp = TempDir::new();
    let source = source(&temp);
    assert!(create_shifted_copy(&source, 0).is_err());
    let metadata = read(&source, "session.json").replace("\"completed\"", "\"write_error\"");
    fs::write(source.join("session.json"), metadata).unwrap();
    assert!(create_shifted_copy(&source, 1_000_000_000).is_err());
    assert_eq!(names(&temp.0), ["originale"]);
}

#[test]
fn errore_senza_copie_parziali() {
    let temp = TempDir::new();
    let source = source(&temp);
    // L'ultimo CSV: gli altri sono già stati scritti quando l'errore arriva.
    let broken = read(&source, "001_rr.csv") + "x,x,1,1,60,1,true,true,ok,1,x\n";
    fs::write(source.join("001_rr.csv"), broken).unwrap();
    assert!(create_shifted_copy(&source, 1_000_000_000).is_err());
    assert_eq!(names(&temp.0), ["originale"]);
}

#[test]
fn nomi_gia_presenti() {
    let temp = TempDir::new();
    let source = source(&temp);
    let first = create_shifted_copy(&source, 1_000_000_000).unwrap();
    let second = create_shifted_copy(&source, 1_000_000_000).unwrap();
    let name = |p: &Path| p.file_name().unwrap().to_str().unwrap().to_string();
    assert_eq!(name(&second), format!("{}-2", name(&first)));
}

#[test]
fn copie_con_scarto_zero_non_fa_nulla() {
    let temp = TempDir::new();
    let copies = Copies::default();
    copies.start(source(&temp), 0);
    copies.wait();
    assert_eq!(copies.state(), CopyState::None);
    assert_eq!(names(&temp.0), ["originale"]);
}

#[test]
fn copie_attendono_e_riportano_l_esito() {
    let temp = TempDir::new();
    let copies = Copies::default();
    copies.start(source(&temp), 1_000_000_000);
    copies.wait();
    let CopyState::Done(copy) = copies.state() else {
        panic!("{:?}", copies.state());
    };
    assert_eq!(json(&copy)["time_shift_offset_ns"], "1000000000");

    copies.start(temp.0.join("manca"), 1_000_000_000);
    copies.wait();
    let state = copies.state();
    assert!(matches!(state, CopyState::Failed(_)), "{state:?}");
}

/// Un CSV che è una pipe tiene la copia in corso finché il test non ci scrive.
#[cfg(unix)]
#[test]
fn ogni_attesa_aspetta_la_copia_in_corso() {
    let temp = TempDir::new();
    let source = source(&temp);
    let pipe = source.join("002_ecg.csv");
    assert!(Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .unwrap()
        .success());
    let copies = Copies::default();
    copies.start(source, 1_000_000_000);
    std::thread::scope(|scope| {
        let pause = || std::thread::sleep(std::time::Duration::from_millis(200));
        let first = scope.spawn(|| copies.wait());
        pause();
        let second = scope.spawn(|| copies.wait());
        pause();
        let early = second.is_finished();
        fs::write(&pipe, "timestamp_unix_ns\n").unwrap();
        first.join().unwrap();
        assert!(!early, "la seconda attesa non ha aspettato la copia");
    });
    assert!(matches!(copies.state(), CopyState::Done(_)));
}

const ANNOTATIONS: &str = "start_unix_ns,type,end_unix_ns,value,quality,segment\n";

#[test]
fn la_copia_contiene_le_annotazioni_spostate() {
    let temp = TempDir::new();
    let source = source(&temp);
    let rows = "1000,manual,4000,\"Perdita, \"\"forte\"\"\",manual,1\n";
    fs::write(
        source.join("annotations.csv"),
        format!("{ANNOTATIONS}{rows}"),
    )
    .unwrap();
    let copy = create_shifted_copy(&source, 1_000_000_000).unwrap();
    assert_eq!(
        read(&copy, "annotations.csv"),
        format!("{ANNOTATIONS}1000001000,manual,1000004000,\"Perdita, \"\"forte\"\"\",manual,1\n")
    );
}

#[test]
fn fine_vuota_resta_vuota() {
    let temp = TempDir::new();
    let source = source(&temp);
    let rows = "1000,manual,,\"\",manual,1\n";
    fs::write(
        source.join("annotations.csv"),
        format!("{ANNOTATIONS}{rows}"),
    )
    .unwrap();
    let copy = create_shifted_copy(&source, 1_000_000_000).unwrap();
    assert_eq!(
        read(&copy, "annotations.csv"),
        format!("{ANNOTATIONS}1000001000,manual,,,manual,1\n")
    );
}

#[test]
fn orario_vuoto_negli_altri_file_resta_un_errore() {
    let temp = TempDir::new();
    let source = source(&temp);
    let header = "start_unix_ns,end_unix_ns\n";
    fs::write(source.join("002_events.csv"), format!("{header}1000,\n")).unwrap();
    assert!(create_shifted_copy(&source, 1_000_000_000).is_err());
    fs::remove_file(source.join("002_events.csv")).unwrap();
    // Nelle annotazioni l'inizio resta obbligatorio.
    fs::write(source.join("annotations.csv"), format!("{header},\n")).unwrap();
    assert!(create_shifted_copy(&source, 1_000_000_000).is_err());
    assert_eq!(names(&temp.0), ["originale"]);
}

const RR: &str = "timestamp_unix_ns,timestamp_utc,rr_ms\n";

/// Righe R-R sintetiche con i soli orari indicati.
fn rr(folder: &Path, file: &str, times: &[i64]) {
    let rows: String = times.iter().map(|t| format!("{t},x,1000\n")).collect();
    fs::write(folder.join(file), format!("{RR}{rows}")).unwrap();
}

fn first_column(folder: &Path, file: &str) -> Vec<i64> {
    let text = read(folder, file);
    let rows = text.lines().skip(1);
    rows.map(|l| l.split(',').next().unwrap().parse().unwrap())
        .collect()
}

fn contents(folder: &Path) -> Vec<(String, Vec<u8>)> {
    let files = names(folder).into_iter();
    files
        .map(|n| (n.clone(), fs::read(folder.join(n)).unwrap()))
        .collect()
}

fn silent(_: u64, _: u64) {}

#[test]
fn il_filtro_scarta_gli_rr_indietro_anche_a_cavallo_di_due_file() {
    let temp = TempDir::new();
    let source = source(&temp);
    rr(&source, "000_rr.csv", &[1000, 3000, 2000, 3000]);
    rr(&source, "001_rr.csv", &[2500, 4000]);
    let before = contents(&source);

    let made = create_copy(&source, 1_000_000_000, true, &silent).unwrap();

    assert_eq!(made.dropped_rr, 2);
    // Un orario uguale all'ultimo accettato resta.
    assert_eq!(
        first_column(&made.folder, "000_rr.csv"),
        [1_000_001_000, 1_000_003_000, 1_000_003_000]
    );
    assert_eq!(first_column(&made.folder, "001_rr.csv"), [1_000_004_000]);
    assert_eq!(
        json(&made.folder)["rr_timestamp_filter"],
        serde_json::json!({
            "method": "drop_before_last_accepted_v1",
            "dropped_rows": 2,
            "hrv_source": "original_unfiltered_rr",
            "original_files_preserved": true
        })
    );
    assert!(contents(&source) == before, "originale modificato");
}

#[test]
fn scarto_zero_solo_con_il_filtro() {
    let temp = TempDir::new();
    let source = source(&temp);
    rr(&source, "000_rr.csv", &[2000, 1000]);
    rr(&source, "001_rr.csv", &[3000]);
    assert!(create_copy(&source, 0, false, &silent).is_err());
    assert_eq!(names(&temp.0), ["originale"]);

    let made = create_copy(&source, 0, true, &silent).unwrap();

    assert_eq!(made.dropped_rr, 1);
    assert_eq!(first_column(&made.folder, "000_rr.csv"), [2000]);
    let (mut have, want) = (json(&made.folder), json(&source));
    let filter = have.as_object_mut().unwrap().remove("rr_timestamp_filter");
    assert_eq!(filter.unwrap()["dropped_rows"], 1);
    // Nessun campo time_shift_* e fuso invariato.
    assert_eq!(have, want);
}

#[test]
fn avanzamento_non_decrescente_fino_al_totale() {
    let temp = TempDir::new();
    let source = source(&temp);
    let seen = std::cell::RefCell::new(Vec::new());
    create_copy(&source, 1_000_000_000, false, &|done, total| {
        seen.borrow_mut().push((done, total))
    })
    .unwrap();
    let seen = seen.into_inner();
    let total: u64 = names(&source)
        .iter()
        .filter(|n| n.ends_with(".csv"))
        .map(|n| fs::metadata(source.join(n)).unwrap().len())
        .sum();
    assert!(seen.iter().all(|&(_, t)| t == total), "{seen:?}");
    assert!(seen.windows(2).all(|w| w[0].0 <= w[1].0), "{seen:?}");
    assert_eq!(seen.last(), Some(&(total, total)));
}

#[test]
fn righe_windows_e_campi_tra_virgolette_tengono_i_valori() {
    let temp = TempDir::new();
    let source = source(&temp);
    fs::write(
        source.join("000_rr.csv"),
        "\"timestamp_unix_ns\",timestamp_utc,screen_reason\r\n\"5000\",x,\"a, \"\"b\"\"\"\r\n4000,x,c\r\n",
    )
    .unwrap();
    rr(&source, "001_rr.csv", &[6000]);
    let made = create_copy(&source, 1_000_000_000, true, &silent).unwrap();
    assert_eq!(made.dropped_rr, 1);
    assert_eq!(
        read(&made.folder, "000_rr.csv"),
        "timestamp_unix_ns,timestamp_utc,screen_reason\n\
         1000005000,1970-01-01T00:00:01.000Z,\"a, \"\"b\"\"\"\n"
    );
}

#[test]
fn copia_filtrata_come_quella_dell_app_swift() {
    let temp = TempDir::new();
    let source = temp.0.join("originale");
    fs::create_dir(&source).unwrap();
    let input = repo("Tests/golden/filter-source");
    for name in names(&input) {
        fs::copy(input.join(&name), source.join(&name)).unwrap();
    }
    let swift = repo("Tests/golden/expected-filter");
    let mut want = json(&swift);
    let offset = ns(&want["time_shift_offset_ns"]);

    let made = create_copy(&source, offset, true, &silent).unwrap();

    assert_eq!(made.dropped_rr, 2);
    assert_eq!(names(&made.folder), names(&swift));
    for name in names(&swift).iter().filter(|n| n.ends_with(".csv")) {
        assert_eq!(read(&made.folder, name), read(&swift, name), "{name}");
    }
    let mut have = json(&made.folder);
    assert_eq!(have["time_shift_source_time_zone"], "UTC");
    for key in [
        "time_shift_source_time_zone",
        "time_zone",
        "utc_offset_at_start_s",
        "time_shift_created_at_unix_ns",
    ] {
        want.as_object_mut().unwrap().remove(key).unwrap();
        have.as_object_mut().unwrap().remove(key).unwrap();
    }
    assert_eq!(have, want);
}

/// Una copia chiesta dall'area Shift non tocca l'esito di quella dello stop.
#[cfg(unix)]
#[test]
fn una_sola_copia_dall_area_shift_per_volta() {
    let temp = TempDir::new();
    let source = source(&temp);
    let pipe = source.join("002_ecg.csv");
    assert!(Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .unwrap()
        .success());
    let copies = Copies::default();
    assert!(copies.manual().is_none());
    assert!(copies.start_manual(source.clone(), 1_000_000_000, true));
    let running = copies.manual().unwrap();
    assert_eq!(running.stato, ManualState::InCorso);
    assert_eq!(running.chiave, source.display().to_string());
    assert!(!copies.start_manual(source.clone(), 2_000_000_000, false));
    fs::write(&pipe, "timestamp_unix_ns\n").unwrap();
    copies.wait();

    let done = copies.manual().unwrap();
    assert_eq!(done.stato, ManualState::Creata);
    assert_eq!(done.percentuale, 100);
    assert_eq!(done.rr_esclusi, Some(0));
    let folder = copies.manual_folder().unwrap();
    assert_eq!(
        folder.file_name().unwrap().to_str(),
        done.cartella.as_deref()
    );
    assert_eq!(json(&folder)["time_shift_offset_ns"], "1000000000");
    assert_eq!(copies.state(), CopyState::None);
    assert!(copies.failures().is_empty());
}

#[test]
fn copia_dall_area_shift_non_riuscita() {
    let temp = TempDir::new();
    let source = source(&temp);
    fs::write(source.join("001_rr.csv"), "x\n").unwrap();
    let copies = Copies::default();
    assert!(copies.start_manual(source, 1_000_000_000, false));
    copies.wait();
    let failed = copies.manual().unwrap();
    assert_eq!(failed.stato, ManualState::Fallita);
    assert!(failed.motivo.unwrap().contains("001_rr.csv"));
    assert_eq!(failed.cartella, None);
    assert!(copies.manual_folder().is_none());
    assert!(copies.failures().is_empty());
    assert_eq!(names(&temp.0), ["originale"]);
    // Dopo un errore si può riprovare.
    assert!(copies.start_manual(temp.0.join("originale"), 1_000_000_000, false));
}

/// Il motivo a video di una copia dall'area Shift di `source`.
fn manual_reason(source: PathBuf) -> String {
    let copies = Copies::default();
    assert!(copies.start_manual(source, 1_000_000_000, false));
    copies.wait();
    copies.manual().unwrap().motivo.unwrap()
}

#[cfg(unix)]
#[test]
fn errori_di_sistema_in_italiano() {
    use std::os::unix::fs::PermissionsExt as _;

    let temp = TempDir::new();
    let source = source(&temp);
    let locked = source.join("000_ecg.csv");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    assert_eq!(
        manual_reason(source.clone()),
        "Permesso negato: controlla di poter leggere la sessione e scrivere accanto a essa."
    );
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o600)).unwrap();

    // Una cartella al posto di un CSV: la lettura fallisce con un errore del sistema.
    fs::create_dir(source.join("002_ecg.csv")).unwrap();
    assert_eq!(
        manual_reason(source),
        "Errore di sistema durante la copia: controlla il disco e la cartella, poi riprova."
    );
    assert_eq!(names(&temp.0), ["originale"]);
}

#[test]
fn la_copia_contiene_le_note_scritte_dopo_la_registrazione() {
    let temp = TempDir::new();
    let start = 1_790_000_000_000_000_000;
    let mut w = SessionWriter::new(&temp.0, start, "Polar H10 finta", &info()).unwrap();
    w.finish(start + 3_600_000_000_000, "completed").unwrap();
    let library = Library::default();
    let detail = library.open_path(w.directory()).unwrap();
    let note = "Tosse, \"forte\"";
    library
        .save_annotation(
            &detail.chiave,
            None,
            &detail.inizio,
            &detail.fine,
            "awakening",
            note,
        )
        .unwrap();

    let copy = create_shifted_copy(w.directory(), 1_000_000_000).unwrap();
    let moved = library.open_path(&copy).unwrap();
    let row = &moved.annotazioni[0];
    assert_eq!((&row.nota, row.modificabile), (&Some(note.into()), true));
    assert_eq!(
        (&row.inizio, row.fine.as_deref()),
        (&moved.inizio, Some(moved.fine.as_str()))
    );
    assert_eq!(
        read(&copy, "annotations.csv").lines().nth(1).unwrap(),
        format!(
            "{},awakening,{},\"Tosse, \"\"forte\"\"\",manual,1",
            start + 1_000_000_000,
            start + 3_601_000_000_000_i64
        )
    );
}

#[test]
fn copia_porta_le_scartate_spostate() {
    let temp = TempDir::new();
    let start = 1_790_000_000_000_000_000;
    let mut w = SessionWriter::new(&temp.0, start, "Polar H10 finta", &info()).unwrap();
    for second in 0..600 {
        let ns = start + second * 1_000_000_000;
        let bpm = if second == 300 { "90" } else { "60" };
        let fields = [&ns.to_string(), "", bpm, "true", "1", "test"];
        w.row(Stream::Hr, ns, &fields).unwrap();
    }
    w.finish(start + 600_000_000_000, "completed").unwrap();
    let library = Library::default();
    let detail = library.open_path(w.directory()).unwrap();
    let spike = start + 300_000_000_000;
    library
        .decide(&detail.chiave, Signal::Hr, spike, Decision::Discard)
        .unwrap();

    let copy = create_shifted_copy(w.directory(), 1_000_000_000).unwrap();
    assert_eq!(
        read(&copy, "anomalies.csv"),
        format!("start_unix_ns,type\n{},anomaly_hr\n", spike + 1_000_000_000)
    );
    let moved = library.open_path(&copy).unwrap();
    let found = library.anomalies(&moved.chiave).unwrap();
    assert!(found.proposte.is_empty());
    assert_eq!(found.scartate.len(), 1);
}

#[test]
fn nella_copia_il_rumore_vero_e_spostato() {
    let temp = TempDir::new();
    let start = 1_790_000_000_000_000_000;
    let at = |second: i64| start + second * 1_000_000_000;
    let mut w = SessionWriter::new(&temp.0, start, "Polar H10 finta", &info()).unwrap();
    let detail = format!("reason=noise; since_unix_ns={}", at(95));
    w.event(at(100), "invalid_data_start", &detail).unwrap();
    let detail = format!("since_unix_ns={}", at(195));
    w.event(at(200), "invalid_data_end", &detail).unwrap();
    w.finish(at(600), "completed").unwrap();
    // Oltre il minuto: senza sommare lo scarto `since` non sarebbe credibile.
    let offset = 3_600_000_000_000;
    let expected = format!(
        "start_unix_ns,type,end_unix_ns,value,quality,segment\n{},noise,{},\"\",automatic,1\n",
        at(95) + offset,
        at(195) + offset
    );
    let library = Library::default();
    // Copiata prima di aprire le anomalie: il rumore si calcola sulla copia.
    let copy = create_shifted_copy(w.directory(), offset).unwrap();
    let moved = library.open_path(&copy).unwrap();
    library.anomalies(&moved.chiave).unwrap();
    assert_eq!(read(&copy, "annotations.csv"), expected);

    // Copiata dopo: la riga spostata non si duplica.
    let detail = library.open_path(w.directory()).unwrap();
    library.anomalies(&detail.chiave).unwrap();
    let copy = create_shifted_copy(w.directory(), offset).unwrap();
    let moved = library.open_path(&copy).unwrap();
    let found = library.anomalies(&moved.chiave).unwrap();
    assert_eq!(found.rumore.len(), 1);
    assert_eq!(read(&copy, "annotations.csv").lines().count(), 2);

    // In una copia di una copia lo scarto di prima non si sa: restano le ore degli
    // eventi, ma il rumore già scritto non si duplica.
    let again = create_shifted_copy(&copy, offset).unwrap();
    let moved = library.open_path(&again).unwrap();
    let found = library.anomalies(&moved.chiave).unwrap();
    assert_eq!(found.rumore.len(), 1);
    assert_eq!(read(&again, "annotations.csv").lines().count(), 2);
}

/// Una sessione con un tratto di rumore tra i secondi veri `from` e `to`, scritto negli
/// eventi 5 s dopo.
fn noisy(parent: &Path, start: i64, from: i64, to: i64) -> PathBuf {
    let at = |second: i64| start + second * 1_000_000_000;
    let mut w = SessionWriter::new(parent, start, "Polar H10 finta", &info()).unwrap();
    let detail = format!("reason=noise; since_unix_ns={}", at(from));
    w.event(at(from + 5), "invalid_data_start", &detail)
        .unwrap();
    let detail = format!("since_unix_ns={}", at(to));
    w.event(at(to + 5), "invalid_data_end", &detail).unwrap();
    w.finish(at(600), "completed").unwrap();
    w.directory().to_path_buf()
}

fn open_anomalies(library: &Library, folder: &Path) {
    let detail = library.open_path(folder).unwrap();
    library.anomalies(&detail.chiave).unwrap();
}

#[test]
fn in_una_copia_di_una_copia_il_rumore_ha_l_ora_dell_evento() {
    let temp = TempDir::new();
    let start = 1_790_000_000_000_000_000;
    let second = 1_000_000_000;
    let source = noisy(&temp.0, start, 95, 195);
    // Con il primo scarto perso, `since` cadrebbe 35 s prima dell'evento.
    let copy = create_shifted_copy(&source, 30 * second).unwrap();
    let again = create_shifted_copy(&copy, 3600 * second).unwrap();
    open_anomalies(&Library::default(), &again);
    let moved = start + 3630 * second;
    assert_eq!(
        read(&again, "annotations.csv").lines().nth(1).unwrap(),
        format!(
            "{},noise,{},\"\",automatic,1",
            moved + 100 * second,
            moved + 200 * second
        )
    );
}

#[test]
fn un_rumore_che_tocca_quello_scritto_non_si_duplica() {
    let temp = TempDir::new();
    let second = 1_000_000_000;
    // Dura quanto il ritardo degli eventi: il ricalcolato comincia dove finisce lo scritto.
    let source = noisy(&temp.0, 1_790_000_000_000_000_000, 95, 100);
    let library = Library::default();
    let copy = create_shifted_copy(&source, 3600 * second).unwrap();
    open_anomalies(&library, &copy);
    let again = create_shifted_copy(&copy, 3600 * second).unwrap();
    open_anomalies(&library, &again);
    assert_eq!(read(&again, "annotations.csv").lines().count(), 2);
}
