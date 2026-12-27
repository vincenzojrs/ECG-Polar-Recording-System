// Senza console su Windows nelle build di rilascio.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ble;

use ble::{App, Snapshot};
use std::sync::Arc;
use tauri::{Manager, State};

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

fn main() {
    let builder = tauri::Builder::default()
        .manage(Arc::new(App::default()))
        .setup(|app| {
            ble::run_clock(app.state::<Arc<App>>().inner().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            snapshot, scan, stop_scan, connect, disconnect
        ]);
    // Il menu predefinito di macOS ha voci (Modifica, Aiuto) che qui non farebbero nulla.
    #[cfg(target_os = "macos")]
    let builder = builder.menu(|handle| {
        use tauri::menu::{Menu, PredefinedMenuItem as Item, Submenu};
        let app = Submenu::with_items(
            handle,
            "PolarPAP 2.0",
            true,
            &[
                &Item::hide(handle, Some("Nascondi PolarPAP 2.0"))?,
                &Item::separator(handle)?,
                &Item::quit(handle, Some("Esci da PolarPAP 2.0"))?,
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
    });
    builder
        .run(tauri::generate_context!())
        .expect("avvio dell'app non riuscito");
}
