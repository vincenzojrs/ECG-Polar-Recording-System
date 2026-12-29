// Senza console su Windows nelle build di rilascio.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ble;

use ble::{App, Snapshot};
use polarpap::anomalies::Signal;
use polarpap::library::{Decision, Library, Request};
use polarpap::log::Registro;
use polarpap::shift::Progress;
use polarpap::shift_view::{self, Anteprima, OffsetPreview};
use polarpap::view::{Annotazione, Anomalie, Averages, Chart, Detail, Listing, Metric, Values};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, RunEvent, State, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

// Fuori dal thread della finestra: una sincronizzazione su disco non la blocca.
#[tauri::command(async)]
fn snapshot(app: State<Arc<App>>) -> Snapshot {
    app.snapshot()
}

#[tauri::command]
fn scan(app: State<Arc<App>>) {
    ble::scan(app.inner());
}

#[tauri::command]
fn stop_scan(app: State<Arc<App>>) {
    app.stop_scan();
}

#[tauri::command]
fn connect(app: State<Arc<App>>, id: String) {
    ble::connect(app.inner(), &id);
}

#[tauri::command]
fn disconnect(app: State<Arc<App>>) {
    app.disconnect();
}

/// Apre la finestra di sistema; la scelta vale solo dopo `change_folder`.
#[tauri::command(async)]
fn choose_folder(handle: AppHandle, app: State<Arc<App>>) -> Option<String> {
    let folder = handle
        .dialog()
        .file()
        .set_title("Scegli dove salvare le registrazioni")
        .blocking_pick_folder()?
        .into_path()
        .ok()?;
    app.pick(folder.clone());
    Some(folder.display().to_string())
}

#[tauri::command(async)]
fn change_folder(app: State<Arc<App>>, predefinita: bool) -> Result<(), String> {
    app.use_picked(predefinita)
}

/// Il percorso lo sa solo l'app, e passa come argomento, mai da una shell.
#[tauri::command(async)]
fn reveal(app: State<Arc<App>>, che: String) -> Result<(), String> {
    show(app.reveal_path(&che))
}

fn show(path: Option<std::path::PathBuf>) -> Result<(), String> {
    let Some(path) = path else {
        return Err("Cartella non disponibile.".into());
    };
    #[cfg(target_os = "macos")]
    let shown = std::process::Command::new("/usr/bin/open")
        .arg("-R")
        .arg(&path)
        .status()
        .is_ok_and(|status| status.success());
    // Non provato. Explorer esce con 1 anche quando riesce: conta solo che parta.
    #[cfg(windows)]
    let shown = std::process::Command::new("explorer")
        .arg("/select,")
        .arg(&path)
        .status()
        .is_ok();
    #[cfg(not(any(target_os = "macos", windows)))]
    let shown = false;
    if shown {
        Ok(())
    } else {
        Err("Non riesco a mostrare la cartella.".into())
    }
}

#[tauri::command(async)]
fn start_recording(app: State<Arc<App>>, scarto_s: i64) -> Result<(), String> {
    app.start_recording(scarto_s)
}

#[tauri::command(async)]
fn stop_recording(app: State<Arc<App>>) {
    app.stop_recording();
}

// Scrivono su disco: fuori dal thread della finestra, come lo snapshot.
#[tauri::command(async)]
fn annotate(app: State<Arc<App>>) -> Result<u32, String> {
    app.annotate()
}

#[tauri::command(async)]
fn rename_annotation(app: State<Arc<App>>, id: u32, name: String) -> Result<(), String> {
    app.rename_annotation(id, &name)
}

#[tauri::command(async)]
fn remove_annotation(app: State<Arc<App>>, id: u32) -> Result<(), String> {
    app.remove_annotation(id)
}

// Consultazione: letture e calcoli, mai sul thread della finestra.

fn list(app: &App, library: &Library, path: &Path) -> Result<Listing, String> {
    library.list_live(path, || app.recording_folder())
}

/// La cartella scelta, altrimenti quella delle registrazioni; `None` se manca.
#[tauri::command(async)]
fn list_sessions(app: State<Arc<App>>, library: State<Library>) -> Result<Option<Listing>, String> {
    let path = library.folder().or_else(|| app.folder());
    path.map(|path| list(&app, &library, &path)).transpose()
}

/// Apre la finestra di sistema (cartella o archivio ZIP); `None` se si annulla.
#[tauri::command(async)]
fn choose_sessions(
    handle: AppHandle,
    app: State<Arc<App>>,
    library: State<Library>,
    zip: Option<bool>,
) -> Result<Option<Listing>, String> {
    let dialog = handle.dialog().file();
    let picked = if zip.unwrap_or(false) {
        dialog
            .set_title("Scegli un archivio ZIP")
            .add_filter("Archivio ZIP", &["zip"])
            .blocking_pick_file()
    } else {
        dialog
            .set_title("Scegli una sessione o la cartella che le contiene")
            .blocking_pick_folder()
    }
    .and_then(|file| file.into_path().ok());
    let Some(path) = picked else {
        return Ok(None);
    };
    let listing = list(&app, &library, &path)?;
    library.remember(&path);
    Ok(Some(listing))
}

#[tauri::command(async)]
fn open_session(library: State<Library>, id: u64) -> Result<Detail, String> {
    library.open(id)
}

/// La sessione appena chiusa.
#[tauri::command(async)]
fn open_last(app: State<Arc<App>>, library: State<Library>) -> Result<Detail, String> {
    match app.reveal_path("originale") {
        Some(path) => library.open_path(&path),
        None => Err("Nessuna sessione appena chiusa.".into()),
    }
}

#[tauri::command(async)]
fn session_chart(
    library: State<Library>,
    da: Option<i64>,
    a: Option<i64>,
    colonne: usize,
    valore: Metric,
    filtrati: bool,
    medie: Option<Averages>,
) -> Result<Chart, String> {
    let averages = medie.unwrap_or_default();
    library.chart(da.zip(a), colonne, valore, filtrati, averages)
}

#[tauri::command(async)]
fn session_values(
    library: State<Library>,
    ms: i64,
    valore: Metric,
    filtrati: bool,
    ecg: bool,
) -> Result<Values, String> {
    library.values(ms, valore, filtrati, ecg)
}

#[tauri::command(async)]
fn session_average(
    library: State<Library>,
    colonne: usize,
    valore: Metric,
    filtrati: bool,
    secondi: u32,
    finestre: usize,
) -> Result<Chart, String> {
    library.average(colonne, valore, filtrati, secondi, finestre)
}

#[tauri::command(async)]
fn close_session(library: State<Library>) {
    library.close();
}

#[tauri::command(async)]
fn reveal_session(library: State<Library>) -> Result<(), String> {
    show(library.reveal_path())
}

#[tauri::command(async)]
fn reveal_sessions_folder(app: State<Arc<App>>, library: State<Library>) -> Result<(), String> {
    show(library.folder().or_else(|| app.folder()))
}

// Postprocessing: le annotazioni della sessione aperta, non quelle dal vivo.

/// Senza `id` ne crea una.
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
fn save_session_annotation(
    library: State<Library>,
    chiave: String,
    id: Option<u64>,
    inizio: String,
    fine: String,
    tipo: String,
    nota: String,
    inizio_ms: Option<i64>,
    fine_ms: Option<i64>,
) -> Result<Vec<Annotazione>, String> {
    let chosen = (inizio_ms, fine_ms);
    library.save_annotation_at(&chiave, id, &inizio, &fine, &tipo, &nota, chosen)
}

#[tauri::command(async)]
fn remove_session_annotation(
    library: State<Library>,
    chiave: String,
    id: u64,
) -> Result<Vec<Annotazione>, String> {
    library.remove_annotation(&chiave, id)
}

/// Aprendole, il rumore mancante si scrive in `annotations.csv`.
#[tauri::command(async)]
fn session_anomalies(library: State<Library>, chiave: String) -> Result<Anomalie, String> {
    library.anomalies(&chiave)
}

#[tauri::command(async)]
fn session_log(library: State<Library>, chiave: String) -> Result<Registro, String> {
    library.log(&chiave)
}

#[tauri::command(async)]
fn session_anomaly_chart(
    library: State<Library>,
    segnale: Signal,
    colonne: usize,
) -> Result<Chart, String> {
    library.anomaly_chart(segnale, colonne)
}

#[tauri::command(async)]
fn decide_anomaly(
    library: State<Library>,
    chiave: String,
    segnale: Signal,
    inizio: String,
    decisione: Decision,
) -> Result<Anomalie, String> {
    // Testo, non numero: in JavaScript i nanosecondi si perderebbero.
    let start_ns = inizio.parse().map_err(|_| "Proposta non valida.")?;
    library.decide(&chiave, segnale, start_ns, decisione)
}

// Esportazione EDF+ della sessione aperta.

/// Torna i nomi dei file creati; la percentuale arriva su `avanzamento`.
#[tauri::command(async)]
fn export_edf(
    library: State<Library>,
    chiave: String,
    avanzamento: Channel<u8>,
) -> Result<Vec<String>, String> {
    library.export(&chiave, &|percent| {
        let _ = avanzamento.send(percent);
    })
}

#[tauri::command(async)]
fn reveal_export(library: State<Library>, chiave: String) -> Result<(), String> {
    show(library.exported_path(&chiave))
}

// Esporta: il pacchetto ZIP della sessione aperta, con lo scarto del riquadro Shift.

/// `None` se non c'è una sessione aperta.
#[tauri::command(async)]
fn shift_offset(library: State<Library>, scarto_s: i64) -> Option<OffsetPreview> {
    let summary = library.opened()?;
    Some(shift_view::offset_preview(&summary, scarto_s))
}

/// Torna il nome del file creato; la percentuale arriva su `avanzamento`.
#[tauri::command(async)]
fn export_package(
    app: State<Arc<App>>,
    library: State<Library>,
    chiave: String,
    opzioni: Request,
    avanzamento: Channel<u8>,
) -> Result<String, String> {
    library.export_package(&chiave, opzioni, app.recording(), &|percent| {
        let _ = avanzamento.send(percent);
    })
}

#[tauri::command]
fn cancel_export(library: State<Library>) {
    library.cancel_export();
}

#[tauri::command(async)]
fn reveal_package(library: State<Library>, chiave: String) -> Result<(), String> {
    show(library.package_path(&chiave))
}

// Shift: la copia della sessione aperta.

/// `None` se non c'è una sessione aperta.
#[tauri::command(async)]
fn shift_preview(
    library: State<Library>,
    nuovo_inizio: Option<String>,
    filtro: bool,
) -> Option<Anteprima> {
    let summary = library.opened()?;
    Some(shift_view::preview(
        &summary,
        nuovo_inizio.as_deref(),
        filtro,
    ))
}

/// `chiave` è la sessione mostrata al clic.
#[tauri::command(async)]
fn shift_create(
    app: State<Arc<App>>,
    library: State<Library>,
    chiave: String,
    nuovo_inizio: String,
    filtro: bool,
) -> Result<(), String> {
    let Some(summary) = library.opened() else {
        return Err("Nessuna sessione aperta.".into());
    };
    let (source, offset_ns) = shift_view::request(&summary, &chiave, &nuovo_inizio, filtro)?;
    app.create_shift_copy(source, offset_ns, filtro)
}

#[tauri::command(async)]
fn shift_progress(app: State<Arc<App>>) -> Option<Progress> {
    app.shift_progress()
}

#[tauri::command(async)]
fn shift_reveal(app: State<Arc<App>>) -> Result<(), String> {
    show(app.shift_folder())
}

/// Vero dalla domanda di conferma fino a quando sessione e copie sono chiuse.
static ASKING: AtomicBool = AtomicBool::new(false);

/// Uscire ora perderebbe la registrazione o l'avviso di una copia fallita.
fn must_confirm(handle: &AppHandle) -> bool {
    ASKING.load(Ordering::SeqCst) || handle.state::<Arc<App>>().recording()
}

/// Chiede conferma prima di uscire a registrazione in corso, una domanda per volta.
fn confirm_quit(handle: &AppHandle) {
    if ASKING.swap(true, Ordering::SeqCst) {
        return;
    }
    let on_answer = handle.clone();
    let message = if handle.state::<Arc<App>>().will_copy() {
        "I file della registrazione vengono chiusi prima di uscire. Poi viene creata la copia con lo scarto."
    } else {
        "I file della registrazione vengono chiusi prima di uscire."
    };
    handle
        .dialog()
        .message(message)
        .title("Fermare la registrazione e chiudere?")
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Ferma e chiudi".into(),
            "Continua a registrare".into(),
        ))
        // La risposta arriva su un thread del plugin, non su quello della finestra:
        // qui si può aspettare la copia senza bloccare la schermata.
        .show(move |stop| {
            // Con una copia fallita l'app resta aperta; la chiusura successiva esce.
            let exit = stop && on_answer.state::<Arc<App>>().quit();
            ASKING.store(false, Ordering::SeqCst);
            if exit {
                on_answer.exit(0);
            }
        });
}

fn main() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Arc::new(App::default()))
        .manage(Library::default())
        .setup(|app| {
            if let Ok(config_dir) = app.path().app_config_dir() {
                app.state::<Arc<App>>().load_folder(config_dir);
            }
            ble::run_clock(app.state::<Arc<App>>().inner().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if must_confirm(window.app_handle()) {
                    api.prevent_close();
                    confirm_quit(window.app_handle());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            snapshot,
            scan,
            stop_scan,
            connect,
            disconnect,
            choose_folder,
            change_folder,
            reveal,
            start_recording,
            stop_recording,
            annotate,
            rename_annotation,
            remove_annotation,
            list_sessions,
            choose_sessions,
            open_session,
            open_last,
            session_chart,
            session_values,
            session_average,
            close_session,
            reveal_session,
            reveal_sessions_folder,
            save_session_annotation,
            remove_session_annotation,
            session_anomalies,
            session_log,
            session_anomaly_chart,
            decide_anomaly,
            export_edf,
            reveal_export,
            shift_offset,
            export_package,
            cancel_export,
            reveal_package,
            shift_preview,
            shift_create,
            shift_progress,
            shift_reveal
        ]);
    // Il menu predefinito di macOS ha voci (Modifica, Aiuto) che qui non farebbero nulla.
    // "Esci" è una voce propria: quella predefinita chiude senza chiedere.
    #[cfg(target_os = "macos")]
    let builder = builder
        .menu(|handle| {
            use tauri::menu::{Menu, MenuItem, PredefinedMenuItem as Item, Submenu};
            let app = Submenu::with_items(
                handle,
                "PolarPAP 2.0",
                true,
                &[
                    &Item::hide(handle, Some("Nascondi PolarPAP 2.0"))?,
                    &Item::separator(handle)?,
                    &MenuItem::with_id(
                        handle,
                        "quit",
                        "Esci da PolarPAP 2.0",
                        true,
                        Some("CmdOrCtrl+Q"),
                    )?,
                ],
            )?;
            let window = Submenu::with_items(
                handle,
                "Finestra",
                true,
                &[
                    &Item::minimize(handle, Some("Riduci a icona"))?,
                    &Item::close_window(handle, Some("Chiudi finestra"))?,
                ],
            )?;
            Menu::with_items(handle, &[&app, &window])
        })
        .on_menu_event(|handle, event| {
            if event.id() == "quit" {
                if must_confirm(handle) {
                    confirm_quit(handle);
                } else {
                    handle.exit(0);
                }
            }
        });
    builder
        .build(tauri::generate_context!())
        .expect("avvio dell'app non riuscito")
        .run(|handle, event| match event {
            RunEvent::ExitRequested {
                code: None, api, ..
            } if must_confirm(handle) => {
                api.prevent_exit();
                confirm_quit(handle);
            }
            // Spegnimento o uscita dal sistema: la sessione si chiude comunque,
            // e le copie in corso finiscono prima di uscire.
            // Un'esportazione si annulla: non resta il suo file provvisorio.
            RunEvent::Exit => {
                let library = handle.state::<Library>();
                let _no_more = library.stop_export();
                handle.state::<Arc<App>>().quit();
            }
            _ => {}
        });
}
