//! Collegamento con la fascia e stato mostrato a schermo.
//! La sequenza e le protezioni seguono Sources/PolarPAP.swift.

use btleplug::api::{
    bleuuid::uuid_from_u16, Central, CentralEvent, CentralState, Characteristic, Manager as _,
    Peripheral as _, ScanFilter, WriteType,
};
use btleplug::platform::{Adapter, Manager, Peripheral};
use futures::StreamExt;
use polarpap::pmd::{Pmd, STOP_ECG};
use polarpap::signal::{EcgFrame, HrPacket};
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tauri::async_runtime::{channel, spawn, Receiver, Sender};
use tokio::time::{interval, sleep, timeout, Instant};

const PMD_SERVICE: u128 = 0xFB005C80_02E7_F387_1CAD_8ACD2D8DF0C8;
const PMD_CONTROL: u128 = 0xFB005C81_02E7_F387_1CAD_8ACD2D8DF0C8;
const PMD_DATA: u128 = 0xFB005C82_02E7_F387_1CAD_8ACD2D8DF0C8;
const HR_MEASUREMENT: u16 = 0x2A37;
const BATTERY_LEVEL: u16 = 0x2A19;
/// 10 secondi a 130 Hz.
const ECG_WINDOW: usize = 1300;

const SCAN_TIME: Duration = Duration::from_secs(20);
const SETUP_TIME: Duration = Duration::from_secs(35);
const COMMAND_TIME: Duration = Duration::from_secs(12);
const ECG_GAP: Duration = Duration::from_secs(3);
const HR_GAP: Duration = Duration::from_secs(4);

#[derive(Clone, Serialize)]
pub struct Status {
    livello: &'static str,
    titolo: &'static str,
    testo: String,
}

fn status(livello: &'static str, titolo: &'static str, testo: impl Into<String>) -> Status {
    Status {
        livello,
        titolo,
        testo: testo.into(),
    }
}

#[derive(Clone, Serialize)]
pub struct Device {
    id: String,
    nome: String,
    dbm: Option<i16>,
}

/// `None` e vettore vuoto vogliono dire "non disponibile", mai zero.
#[derive(Clone, Serialize)]
pub struct View {
    stato: Status,
    // Un avviso per tipo di pacchetto: il primo valido toglie solo il proprio.
    errore_ecg: Option<&'static str>,
    errore_battito: Option<&'static str>,
    ricerca: bool,
    collegata: bool,
    fasce: Vec<Device>,
    battito: Option<u16>,
    contatto: Option<bool>,
    batteria: Option<u8>,
    ecg: VecDeque<f64>,
}

impl View {
    fn new(stato: Status) -> Self {
        Self {
            stato,
            errore_ecg: None,
            errore_battito: None,
            ricerca: false,
            collegata: false,
            fasce: Vec::new(),
            battito: None,
            contatto: None,
            batteria: None,
            ecg: VecDeque::new(),
        }
    }
}

struct Inner {
    view: View,
    /// Cambia a ogni comando: le attività superate non scrivono più lo stato.
    generation: u64,
    /// Lasciarlo cadere ferma l'attività in corso.
    stop: Option<Sender<()>>,
    adapter: Option<Adapter>,
    found: Vec<Peripheral>,
}

impl Inner {
    fn begin(&mut self) -> (u64, Receiver<()>) {
        let (sender, receiver) = channel(1);
        self.stop = Some(sender);
        self.generation += 1;
        (self.generation, receiver)
    }
}

pub struct App(Mutex<Inner>);

impl Default for App {
    fn default() -> Self {
        Self(Mutex::new(Inner {
            view: View::new(ready_to_search()),
            generation: 0,
            stop: None,
            adapter: None,
            found: Vec::new(),
        }))
    }
}

fn ready_to_search() -> Status {
    status(
        "info",
        "Bluetooth pronto",
        "Indossa la fascia, inumidisci gli elettrodi e cerca il Polar H10.",
    )
}

fn choose_device() -> Status {
    status(
        "info",
        "Seleziona la fascia",
        "Scegli la fascia dall'elenco e premi Collega.",
    )
}

fn disconnected(reason: impl std::fmt::Display) -> Status {
    status(
        "warn",
        "Disconnessa",
        format!("{reason} Puoi cercare di nuovo."),
    )
}

impl App {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn view(&self) -> View {
        self.lock().view.clone()
    }

    fn update(&self, generation: u64, change: impl FnOnce(&mut Inner)) {
        let mut inner = self.lock();
        if inner.generation == generation {
            change(&mut inner);
        }
    }

    pub fn stop_scan(&self) {
        let mut inner = self.lock();
        if !inner.view.ricerca {
            return;
        }
        inner.begin();
        inner.stop = None;
        inner.view.ricerca = false;
        inner.view.stato = if inner.view.fasce.is_empty() {
            ready_to_search()
        } else {
            choose_device()
        };
    }

    pub fn disconnect(&self) {
        let mut inner = self.lock();
        if !inner.view.collegata {
            return;
        }
        inner.begin();
        inner.stop = None;
        inner.view = View::new(disconnected("Fascia scollegata."));
    }
}

pub fn scan(app: &Arc<App>) {
    let mut inner = app.lock();
    if inner.view.collegata || inner.view.ricerca {
        return;
    }
    let (generation, mut stop) = inner.begin();
    inner.adapter = None;
    inner.found.clear();
    inner.view = View::new(status(
        "info",
        "Ricerca in corso",
        "Cerco il Polar H10. La ricerca si ferma dopo 20 secondi.",
    ));
    inner.view.ricerca = true;

    let app = app.clone();
    spawn(async move {
        let mut adapter = None;
        let end = tokio::select! {
            _ = stop.recv() => None,
            end = search(&app, generation, &mut adapter) => Some(end),
        };
        if let Some(adapter) = adapter {
            let _ = adapter.stop_scan().await;
        }
        if let Some(end) = end {
            app.update(generation, |inner| {
                inner.view.ricerca = false;
                inner.view.stato = match end {
                    Err(problem) => problem,
                    Ok(()) if inner.view.fasce.is_empty() => status(
                        "warn",
                        "Nessuna fascia trovata",
                        "Controlla che la fascia sia indossata, con gli elettrodi umidi e non collegata a un'altra app.",
                    ),
                    Ok(()) => choose_device(),
                };
            });
        }
    });
}

fn bluetooth_off() -> Status {
    status(
        "warn",
        "Bluetooth spento",
        "Accendi il Bluetooth nelle impostazioni del computer, poi cerca di nuovo.",
    )
}

fn unavailable(_: btleplug::Error) -> Status {
    status(
        "warn",
        "Bluetooth non disponibile",
        "Controlla che il Bluetooth sia acceso e che PolarPAP abbia il permesso di usarlo, poi cerca di nuovo.",
    )
}

fn explain(error: btleplug::Error) -> Status {
    match error {
        btleplug::Error::PermissionDenied => status(
            "warn",
            "Permesso Bluetooth mancante",
            "Consenti a PolarPAP di usare il Bluetooth nelle impostazioni del sistema, poi cerca di nuovo.",
        ),
        other => unavailable(other),
    }
}

async fn open_adapter() -> Result<Adapter, Status> {
    // Due tentativi: un permesso appena negato si riconosce solo ricreando l'adattatore.
    for _ in 0..2 {
        let manager = Manager::new().await.map_err(explain)?;
        let adapters = manager.adapters().await.map_err(explain)?;
        let Some(adapter) = adapters.into_iter().next() else {
            break;
        };
        for _ in 0..25 {
            match adapter.adapter_state().await.map_err(explain)? {
                CentralState::PoweredOn => return Ok(adapter),
                CentralState::PoweredOff => return Err(bluetooth_off()),
                CentralState::Unknown => sleep(Duration::from_millis(200)).await,
            }
        }
    }
    Err(unavailable(btleplug::Error::NoAdapterAvailable))
}

async fn search(app: &App, generation: u64, slot: &mut Option<Adapter>) -> Result<(), Status> {
    let adapter = slot.insert(open_adapter().await?);
    let mut events = adapter.events().await.map_err(explain)?;
    adapter
        .start_scan(ScanFilter::default())
        .await
        .map_err(explain)?;
    app.update(generation, |inner| inner.adapter = Some(adapter.clone()));

    let end = sleep(SCAN_TIME);
    tokio::pin!(end);
    loop {
        let event = tokio::select! {
            _ = &mut end => return Ok(()),
            event = events.next() => event,
        };
        match event {
            // Il segnale in dBm arriva con gli annunci successivi alla scoperta.
            Some(
                CentralEvent::DeviceDiscovered(id)
                | CentralEvent::DeviceUpdated(id)
                | CentralEvent::ManufacturerDataAdvertisement { id, .. }
                | CentralEvent::ServiceDataAdvertisement { id, .. }
                | CentralEvent::ServicesAdvertisement { id, .. },
            ) => {
                let Ok(peripheral) = adapter.peripheral(&id).await else {
                    continue;
                };
                let Ok(Some(properties)) = peripheral.properties().await else {
                    continue;
                };
                let Some(name) = properties.local_name.or(properties.advertisement_name) else {
                    continue;
                };
                if !name.to_lowercase().contains("polar h10") {
                    continue;
                }
                app.update(generation, |inner| {
                    let id = id.to_string();
                    match inner.view.fasce.iter_mut().find(|d| d.id == id) {
                        Some(known) => known.dbm = known.dbm.or(properties.rssi),
                        None => {
                            inner.found.push(peripheral);
                            inner.view.fasce.push(Device {
                                id,
                                nome: name,
                                dbm: properties.rssi,
                            });
                        }
                    }
                });
            }
            Some(CentralEvent::StateUpdate(CentralState::PoweredOff)) => {
                return Err(bluetooth_off())
            }
            Some(_) => {}
            None => return Err(unavailable(btleplug::Error::NoAdapterAvailable)),
        }
    }
}

/// Quello che serve per chiudere bene il collegamento, anche se interrotto a metà.
#[derive(Default)]
struct Link {
    pmd: Pmd,
    control: Option<Characteristic>,
}

pub fn connect(app: &Arc<App>, id: &str) {
    let mut inner = app.lock();
    if inner.view.collegata {
        return;
    }
    let peripheral = inner.found.iter().find(|p| p.id().to_string() == id);
    let (Some(peripheral), Some(adapter)) = (peripheral.cloned(), inner.adapter.clone()) else {
        return;
    };
    let (generation, mut stop) = inner.begin();
    inner.view.ricerca = false;
    inner.view.collegata = true;
    inner.view.stato = status(
        "info",
        "Preparazione ECG",
        "Lettura dei servizi di battito e misura della fascia.",
    );

    let app = app.clone();
    spawn(async move {
        let _ = adapter.stop_scan().await;
        let mut link = Link::default();
        let end = tokio::select! {
            _ = stop.recv() => None,
            reason = stream(&app, generation, &adapter, &peripheral, &mut link) => Some(reason),
        };
        if let (true, Some(control)) = (link.pmd.started(), &link.control) {
            let stop_ecg = peripheral.write(control, &STOP_ECG, WriteType::WithResponse);
            let _ = timeout(Duration::from_secs(2), stop_ecg).await;
        }
        let _ = timeout(Duration::from_secs(5), peripheral.disconnect()).await;
        if let Some(Err(reason)) = end {
            app.update(generation, |inner| {
                inner.found.clear();
                inner.view = View::new(disconnected(reason));
            });
        }
    });
}

/// Il testo della libreria è in inglese: a schermo va una frase fissa.
fn ble_error(_: btleplug::Error) -> String {
    "Errore di comunicazione con la fascia.".into()
}

async fn command(
    peripheral: &Peripheral,
    control: &Characteristic,
    bytes: &[u8],
) -> Result<(), String> {
    let write = peripheral.write(control, bytes, WriteType::WithResponse);
    match timeout(COMMAND_TIME, write).await {
        Ok(result) => result.map_err(ble_error),
        Err(_) => Err("Il comando ECG non ha avuto risposta.".into()),
    }
}

/// Prepara la fascia e legge i dati. Termina solo con il motivo della fine.
async fn stream(
    app: &App,
    generation: u64,
    adapter: &Adapter,
    peripheral: &Peripheral,
    link: &mut Link,
) -> Result<(), String> {
    let mut events = adapter.events().await.map_err(ble_error)?;
    let started = Instant::now();
    let setup = async {
        peripheral.connect().await.map_err(ble_error)?;
        peripheral.discover_services().await.map_err(ble_error)?;
        let all = peripheral.characteristics();
        let find = |uuid: u128| all.iter().find(|c| c.uuid.as_u128() == uuid);
        let in_pmd = |uuid| find(uuid).filter(|c| c.service_uuid.as_u128() == PMD_SERVICE);
        let (Some(control), Some(data)) = (in_pmd(PMD_CONTROL), in_pmd(PMD_DATA)) else {
            return Err(
                "Servizio ECG Polar assente. Controlla che sia un H10 con firmware aggiornato."
                    .to_string(),
            );
        };
        let notifications = peripheral.notifications().await.map_err(ble_error)?;
        // Le notifiche di controllo e dati devono essere attive prima del primo comando.
        peripheral.subscribe(control).await.map_err(ble_error)?;
        peripheral.subscribe(data).await.map_err(ble_error)?;
        if let Some(hr) = find(uuid_from_u16(HR_MEASUREMENT).as_u128()) {
            peripheral.subscribe(hr).await.map_err(ble_error)?;
        }
        if let Some(battery) = find(uuid_from_u16(BATTERY_LEVEL).as_u128()) {
            if let Ok(value) = peripheral.read(battery).await {
                let level = value.first().copied().filter(|&v| v <= 100);
                app.update(generation, |inner| inner.view.batteria = level);
            }
        }
        link.control = Some(control.clone());
        let first = link.pmd.begin();
        command(peripheral, control, first).await?;
        Ok((control.clone(), notifications))
    };
    let (control, mut notifications) = timeout(SETUP_TIME, setup)
        .await
        .map_err(|_| "Preparazione della fascia non completata in tempo.".to_string())??;

    let mut command_sent = Instant::now();
    let (mut last_ecg, mut last_hr) = (None::<Instant>, None::<Instant>);
    let mut tick = interval(Duration::from_millis(200));
    loop {
        tokio::select! {
            notification = notifications.next() => {
                let Some(n) = notification else {
                    return Err("La fascia ha smesso di inviare dati.".into());
                };
                let uuid = n.uuid.as_u128();
                if uuid == PMD_CONTROL {
                    if let Some(next) = link.pmd.response(&n.value)? {
                        command(peripheral, &control, next).await?;
                        command_sent = Instant::now();
                    }
                } else if uuid == PMD_DATA && n.value.first() == Some(&0) {
                    match EcgFrame::decode(&n.value) {
                        Ok(frame) => {
                            last_ecg = Some(Instant::now());
                            let ready = link.pmd.started();
                            app.update(generation, |inner| {
                                let view = &mut inner.view;
                                view.errore_ecg = None;
                                view.ecg.extend(frame.microvolts.iter().map(|&v| f64::from(v) / 1000.0));
                                let excess = view.ecg.len().saturating_sub(ECG_WINDOW);
                                view.ecg.drain(..excess);
                                if ready {
                                    view.stato = status("info", "Pronta", "ECG a 130 Hz in arrivo dalla fascia.");
                                }
                            });
                        }
                        Err(error) => app.update(generation, |inner| inner.view.errore_ecg = Some(error)),
                    }
                } else if uuid == uuid_from_u16(HR_MEASUREMENT).as_u128() {
                    match HrPacket::decode(&n.value) {
                        Ok(hr) => {
                            last_hr = Some(Instant::now());
                            app.update(generation, |inner| {
                                inner.view.errore_battito = None;
                                inner.view.battito = Some(hr.bpm).filter(|&bpm| bpm > 0);
                                inner.view.contatto = hr.contact;
                            });
                        }
                        Err(error) => app.update(generation, |inner| inner.view.errore_battito = Some(error)),
                    }
                }
            }
            event = events.next() => match event {
                Some(CentralEvent::DeviceDisconnected(id)) if id == peripheral.id() => {
                    return Err("La fascia si è disconnessa.".into());
                }
                // Su macOS btleplug segnala la disconnessione prima dello spegnimento.
                #[cfg(target_os = "windows")]
                Some(CentralEvent::StateUpdate(CentralState::PoweredOff)) => {
                    return Err("Il Bluetooth è stato spento.".into());
                }
                Some(_) => {}
                None => return Err("Il Bluetooth non è più disponibile.".into()),
            },
            _ = tick.tick() => {
                if link.pmd.pending().is_some() && command_sent.elapsed() > COMMAND_TIME {
                    return Err("Il comando ECG non ha avuto risposta.".into());
                }
                if last_ecg.is_none() && started.elapsed() > SETUP_TIME {
                    return Err("Nessun ECG dalla fascia.".into());
                }
                if last_ecg.is_some_and(|t| t.elapsed() > ECG_GAP) {
                    app.update(generation, |inner| {
                        inner.view.ecg.clear();
                        inner.view.stato = status("alert", "ECG interrotto", "Nessun ECG da più di 3 secondi.");
                    });
                }
                if last_hr.is_some_and(|t| t.elapsed() > HR_GAP) {
                    app.update(generation, |inner| {
                        inner.view.battito = None;
                        inner.view.contatto = None;
                    });
                }
            }
        }
    }
}
