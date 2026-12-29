//! Collegamento con la fascia e stato mostrato a schermo.
//! La sequenza e le protezioni seguono Sources/PolarPAP.swift.
//! I pacchetti passano al motore di registrazione (`polarpap::recorder`).

use btleplug::api::{
    bleuuid::uuid_from_u16, Central, CentralEvent, CentralState, Characteristic, Manager as _,
    Peripheral as _, RetrievePeripheralsOptions, ScanFilter, WriteType,
};
use btleplug::platform::{Adapter, Manager, Peripheral, PeripheralId};
use futures::StreamExt;
use polarpap::arrivals::Arrivals;
use polarpap::folder;
use polarpap::pmd::{Pmd, STOP_ECG};
use polarpap::quality::Reason;
use polarpap::recorder::{Action, Recorder};
use polarpap::session::SessionInfo;
use polarpap::shift::{Copies, CopyState, ManualState, Progress};
use polarpap::signal::{EcgFrame, HrPacket};
use polarpap::system::{wall_ns, Clock};
use serde::Serialize;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tauri::async_runtime::{channel, spawn, Receiver, Sender};
use tokio::time::{interval, sleep, timeout, Instant, MissedTickBehavior};

const PMD_SERVICE: u128 = 0xFB005C80_02E7_F387_1CAD_8ACD2D8DF0C8;
const PMD_CONTROL: u128 = 0xFB005C81_02E7_F387_1CAD_8ACD2D8DF0C8;
const PMD_DATA: u128 = 0xFB005C82_02E7_F387_1CAD_8ACD2D8DF0C8;
const HR_MEASUREMENT: u16 = 0x2A37;
const BATTERY_LEVEL: u16 = 0x2A19;
const FIRMWARE: u16 = 0x2A26;
/// 10 secondi a 130 Hz.
const ECG_WINDOW: usize = 1300;

const SCAN_TIME: Duration = Duration::from_secs(20);
const SETUP_TIME: Duration = Duration::from_secs(35);
const COMMAND_TIME: Duration = Duration::from_secs(12);
const ECG_GAP: Duration = Duration::from_secs(3);
const HR_GAP: Duration = Duration::from_secs(4);
const RETRY_WAIT: Duration = Duration::from_secs(3);
/// Ricerca della fascia nota, se il sistema non la restituisce da solo.
const FIND_TIME: Duration = Duration::from_secs(10);
/// Motore di registrazione: un passo ogni 200 ms, anche a fascia scollegata.
const STEP: Duration = Duration::from_millis(200);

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

/// Il punto del collegamento, come valore: il titolo a video può cambiare.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Nessun collegamento: ricerca, scelta, scollegata.
    #[default]
    Altro,
    Preparazione,
    Calibrazione,
    Ecg,
    EcgInterrotto,
    Riconnessione,
    /// Appena dopo lo stop automatico.
    Chiusa,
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
    collegamento: Phase,
    // Un avviso per tipo di pacchetto: il primo valido toglie solo il proprio.
    errore_ecg: Option<&'static str>,
    errore_battito: Option<&'static str>,
    ricerca: bool,
    collegata: bool,
    fasce: Vec<Device>,
    battito: Option<u16>,
    /// Ultimo intervallo R-R ricevuto, in ms.
    rr_ms: Option<u16>,
    contatto: Option<bool>,
    batteria: Option<u8>,
    ecg: VecDeque<f64>,
}

impl View {
    fn new(stato: Status) -> Self {
        Self {
            stato,
            collegamento: Phase::Altro,
            errore_ecg: None,
            errore_battito: None,
            ricerca: false,
            collegata: false,
            fasce: Vec::new(),
            battito: None,
            rr_ms: None,
            contatto: None,
            batteria: None,
            ecg: VecDeque::new(),
        }
    }

    fn hr(&mut self, packet: &HrPacket) {
        self.errore_battito = None;
        self.battito = Some(packet.bpm).filter(|&bpm| bpm > 0);
        self.contatto = packet.contact;
        // La fascia manda gli R-R in 1/1024 di secondo.
        let last = packet
            .rr
            .last()
            .map(|&rr| ((u32::from(rr) * 1000 + 512) / 1024) as u16);
        self.rr_ms = self.battito.and(last.or(self.rr_ms));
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
    recorder: Recorder,
    /// Il motore chiede di rifare il collegamento (ECG o battito fermi).
    reconnect: bool,
    device_id: String,
    /// Dove sta `preferenze.json`; senza, la scelta non si salva.
    config_dir: Option<PathBuf>,
    default_folder: Option<PathBuf>,
    /// Scelta valida solo per la prossima registrazione.
    next_folder: Option<PathBuf>,
    /// Scelta nella finestra di sistema, non ancora confermata.
    picked: Option<PathBuf>,
    /// La cartella della registrazione in corso o dell'ultima.
    used_folder: Option<PathBuf>,
    /// Perché il collegamento è caduto l'ultima volta.
    lost_reason: String,
    /// Perché l'ultima registrazione si è chiusa da sola; fino alla successiva.
    notice: Option<String>,
    /// Scarto dell'orologio PAP dell'ultima registrazione avviata.
    offset_ns: i64,
    /// Ultima sessione completata e se ne nasce la copia; fino alla registrazione successiva.
    closed: Option<(PathBuf, bool)>,
}

impl Inner {
    /// La scelta per la sola prossima registrazione, finché la cartella esiste.
    fn next_folder(&self) -> Option<&PathBuf> {
        self.next_folder.as_ref().filter(|folder| folder.is_dir())
    }

    /// Dove andrà la prossima registrazione; `None` se non scelta o non più raggiungibile.
    fn folder(&self) -> Option<PathBuf> {
        let default = || {
            self.default_folder
                .as_ref()
                .filter(|folder| folder.is_dir())
        };
        self.next_folder().or_else(default).cloned()
    }

    /// Durante la registrazione quella in uso, altrimenti la scelta.
    fn shown_folder(&self) -> Option<PathBuf> {
        if self.recorder.recording() {
            self.used_folder.clone()
        } else {
            self.folder()
        }
    }

    /// Lo stato a video: quello del collegamento, sostituito da quello della
    /// registrazione quando dice di più.
    fn shown_status(&self) -> Status {
        let recorder = &self.recorder;
        let recording = recorder.recording();
        match self.view.collegamento {
            Phase::Riconnessione if recording => status(
                "alert",
                "Collegamento perso: riconnessione in corso",
                format!(
                    "{} La registrazione continua. I dati mancanti restano vuoti. Lo stop automatico vale anche con la fascia disconnessa.",
                    self.lost_reason
                ),
            ),
            Phase::EcgInterrotto if recording => status(
                "alert",
                "ECG interrotto",
                "Nessun ECG da più di 3 secondi. La registrazione continua, il tratto resta vuoto.",
            ),
            Phase::Ecg | Phase::Altro if recording => signal_status(recorder),
            Phase::Ecg | Phase::Altro if !self.view.ricerca && recorder.is_connected() => {
                if let Some((ns, _)) = recorder.write_failure() {
                    status(
                        "alert",
                        "Registrazione fermata: errore di scrittura",
                        format!(
                            "Impossibile scrivere nella cartella alle {}. La fascia resta collegata. Conserva la cartella della sessione e controlla lo spazio libero su disco.",
                            local_time(ns)
                        ),
                    )
                } else if recorder.can_start() && self.folder().is_none() {
                    status(
                        "warn",
                        "Scegli la cartella",
                        "La fascia è pronta. Per avviare serve una cartella dove salvare la sessione.",
                    )
                } else {
                    self.view.stato.clone()
                }
            }
            _ => self.view.stato.clone(),
        }
    }

    fn begin(&mut self) -> (u64, Receiver<()>) {
        let (sender, receiver) = channel(1);
        self.stop = Some(sender);
        self.generation += 1;
        (self.generation, receiver)
    }
}

pub struct App {
    inner: Mutex<Inner>,
    clock: Clock,
    copies: Copies,
}

impl Default for App {
    fn default() -> Self {
        Self {
            inner: Mutex::new(Inner {
                view: View::new(ready_to_search()),
                generation: 0,
                stop: None,
                adapter: None,
                found: Vec::new(),
                recorder: Recorder::default(),
                reconnect: false,
                device_id: String::new(),
                config_dir: None,
                default_folder: None,
                next_folder: None,
                picked: None,
                used_folder: None,
                lost_reason: String::new(),
                notice: None,
                offset_ns: 0,
                closed: None,
            }),
            clock: Clock::new(),
            copies: Copies::default(),
        }
    }
}

#[derive(Serialize)]
pub struct Registration {
    attiva: bool,
    pronta: bool,
    cartella: Option<String>,
    /// La cartella vale solo per la prossima registrazione (o per quella in corso).
    solo_prossima: bool,
    durata: Option<i64>,
    campioni: u64,
    battiti: u64,
    errore: Option<String>,
    segnale: Option<&'static str>,
    avviso: Option<String>,
    /// Secondi del conteggio verso lo stop automatico.
    non_valido_s: Option<i64>,
    /// Secondi di segnale buono che non hanno ancora azzerato il conteggio.
    buono_da_s: Option<i64>,
    /// La cartella con i dati scritti prima di un errore di scrittura.
    scritta: Option<String>,
    /// Secondi di scarto della registrazione in corso.
    scarto: Option<i64>,
    originale: Option<String>,
    copia: Option<Copy>,
    copie_fallite: Vec<Failure>,
    /// Inizio della sessione in corso o dell'ultima chiusa, in ms Unix.
    inizio_ms: Option<i64>,
    /// Eventi recenti, dal più recente.
    eventi: Vec<Event>,
    /// Annotazioni della registrazione in corso, dalla più vecchia.
    annotazioni: Vec<Note>,
}

#[derive(Serialize)]
pub struct Note {
    id: u32,
    ora_ms: i64,
    nome: String,
}

#[derive(Serialize)]
pub struct Event {
    ora_ms: i64,
    nome: String,
    /// In italiano, o vuoto: il dettaglio interno in inglese non va a schermo.
    /// Per "annotation" è il nome scritto da chi registra.
    dettaglio: String,
}

fn reason_text(reason: Reason) -> &'static str {
    match reason {
        Reason::NoContact => "contatto assente",
        Reason::MissingData => "nessun ECG",
        Reason::Flat => "segnale piatto",
        Reason::Noise => "rumore",
    }
}

fn event_text(name: &str, detail: &str) -> &'static str {
    match name {
        "invalid_data_start" => [
            Reason::NoContact,
            Reason::MissingData,
            Reason::Flat,
            Reason::Noise,
        ]
        .into_iter()
        .find(|r| detail.starts_with(&format!("reason={};", r.as_str())))
        .map_or("", reason_text),
        "auto_stop" => "15 minuti senza dati validi",
        "write_error" => "Impossibile scrivere nella cartella",
        _ => "",
    }
}

#[derive(Serialize)]
pub struct Failure {
    sessione: String,
    motivo: String,
}

#[derive(Serialize)]
pub struct Copy {
    esito: &'static str,
    /// La cartella creata; vuoto finché la copia è in corso.
    dettaglio: String,
}

#[derive(Serialize)]
pub struct Snapshot {
    #[serde(flatten)]
    view: View,
    registrazione: Registration,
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
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn snapshot(&self) -> Snapshot {
        let inner = self.lock();
        let recorder = &inner.recorder;
        let copy = |esito, dettaglio| Some(Copy { esito, dettaglio });
        let copia = match &inner.closed {
            Some((_, true)) => match self.copies.state() {
                CopyState::None => None,
                CopyState::Running => copy("in_corso", String::new()),
                // Sta in `copie_fallite`, che non dipende dall'ultima registrazione.
                CopyState::Failed(_) => None,
                CopyState::Done(folder) => copy("creata", folder.display().to_string()),
            },
            _ => None,
        };
        let errore = recorder.failure().map(|error| {
            // Una sessione non completata non si copia: va detto.
            if inner.offset_ns != 0 && !recorder.recording() {
                format!("{error} Copia con scarto non creata: la sessione non è completata.")
            } else {
                error.to_string()
            }
        });
        let session = recorder.last_session();
        // Le annotazioni stanno negli eventi solo a video, non in 000_events.csv.
        let mut eventi: Vec<Event> = recorder
            .session_annotations()
            .iter()
            .rev()
            .map(|a| Event {
                ora_ms: a.start_ns / 1_000_000,
                nome: "annotation".into(),
                dettaglio: a.name.clone(),
            })
            .chain(recorder.recent_events().map(|(ns, name, detail)| Event {
                ora_ms: ns / 1_000_000,
                nome: name.into(),
                dettaglio: event_text(name, detail).into(),
            }))
            .collect();
        eventi.sort_by_key(|e| std::cmp::Reverse(e.ora_ms));
        let now = self.clock.now();
        let mut view = inner.view.clone();
        view.stato = inner.shown_status();
        // Finché il titolo è quello dello stop automatico l'avviso lo ripeterebbe.
        let notice = inner.notice.clone();
        let avviso = notice.filter(|_| view.collegamento != Phase::Chiusa);
        Snapshot {
            view,
            registrazione: Registration {
                attiva: recorder.recording(),
                pronta: recorder.can_start(),
                cartella: inner.shown_folder().map(|f| f.display().to_string()),
                solo_prossima: if recorder.recording() {
                    inner.used_folder != inner.default_folder
                } else {
                    inner.next_folder().is_some()
                },
                durata: recorder.elapsed_s(now).or(session.map(|s| s.1)),
                inizio_ms: session.map(|s| s.0 / 1_000_000),
                eventi,
                annotazioni: recorder
                    .annotations()
                    .iter()
                    .map(|a| Note {
                        id: a.id,
                        ora_ms: a.start_ns / 1_000_000,
                        nome: a.name.clone(),
                    })
                    .collect(),
                campioni: recorder.samples(),
                battiti: recorder.beats(),
                errore,
                segnale: recorder.signal_problem().map(reason_text),
                avviso,
                non_valido_s: recorder.invalid_s(now),
                buono_da_s: recorder.good_s(),
                scritta: recorder
                    .write_failure()
                    .map(|(_, folder)| folder.display().to_string()),
                scarto: recorder
                    .recording()
                    .then_some(inner.offset_ns / 1_000_000_000),
                originale: inner.closed.as_ref().map(|c| c.0.display().to_string()),
                copia,
                copie_fallite: self
                    .copies
                    .failures()
                    .into_iter()
                    .map(|f| Failure {
                        sessione: f.session,
                        motivo: f.reason,
                    })
                    .collect(),
            },
        }
    }

    /// All'avvio dell'app: rilegge la cartella predefinita.
    pub fn load_folder(&self, config_dir: PathBuf) {
        let mut inner = self.lock();
        inner.default_folder = folder::load(&config_dir);
        inner.config_dir = Some(config_dir);
    }

    pub fn pick(&self, folder: PathBuf) {
        self.lock().picked = Some(folder);
    }

    /// Conferma la cartella scelta nella finestra di sistema.
    pub fn use_picked(&self, predefinita: bool) -> Result<(), String> {
        let picked = self.lock().picked.take();
        match picked {
            Some(folder) => self.set_folder(folder, predefinita),
            None => Ok(()),
        }
    }

    /// Durante la registrazione la cartella non si cambia.
    pub fn set_folder(&self, folder: PathBuf, predefinita: bool) -> Result<(), String> {
        let mut inner = self.lock();
        if inner.recorder.recording() {
            return Err("Durante la registrazione la cartella non si cambia.".into());
        }
        if !predefinita {
            inner.next_folder = Some(folder);
            return Ok(());
        }
        inner.next_folder = None;
        inner.default_folder = Some(folder.clone());
        match &inner.config_dir {
            Some(config_dir) => folder::save(config_dir, &folder).map_err(|error| {
                format!("Cartella scelta, ma non salvata come predefinita: {error}.")
            }),
            None => Ok(()),
        }
    }

    /// Le sole cartelle che si possono mostrare: nessun percorso arriva dalla pagina.
    pub fn reveal_path(&self, che: &str) -> Option<PathBuf> {
        let inner = self.lock();
        match che {
            "cartella" => inner.shown_folder(),
            // La sessione chiusa, o quella fermata da un errore di scrittura.
            "originale" => inner.closed.as_ref().map(|c| c.0.clone()).or_else(|| {
                let failed = inner.recorder.write_failure();
                failed.map(|(_, folder)| folder.to_path_buf())
            }),
            "copia" => match (&inner.closed, self.copies.state()) {
                (Some((_, true)), CopyState::Done(folder)) => Some(folder),
                _ => None,
            },
            _ => None,
        }
    }

    /// La cartella della sessione in corso: il blocco si rilascia subito.
    pub fn recording_folder(&self) -> Option<PathBuf> {
        self.lock().recorder.folder().map(Into::into)
    }

    /// Dove andrà la prossima registrazione, da cui parte Consultazione.
    pub fn folder(&self) -> Option<PathBuf> {
        self.lock().folder()
    }

    pub fn recording(&self) -> bool {
        self.lock().recorder.recording()
    }

    /// `offset_s`: quanto l'orologio del PAP è avanti rispetto al computer.
    pub fn start_recording(&self, offset_s: i64) -> Result<(), String> {
        let Some(offset_ns) = offset_s.checked_mul(1_000_000_000) else {
            return Err("Scarto fuori dai limiti.".into());
        };
        let mut inner = self.lock();
        let Some(parent) = inner.folder() else {
            return Err("Scegli prima la cartella.".into());
        };
        let info = SessionInfo::current(inner.device_id.clone(), &self.clock);
        let (now, uptime) = (self.clock.now(), self.clock.uptime());
        if inner.recorder.can_start() {
            inner.offset_ns = offset_ns;
            inner.closed = None;
        }
        inner
            .recorder
            .start(now, wall_ns(), uptime, &parent, &info)?;
        inner.used_folder = Some(parent);
        inner.next_folder = None;
        inner.notice = None;
        inner.view.stato = recording_status();
        Ok(())
    }

    /// L'ora è quella del comando, non quella in cui il motore si libera.
    pub fn annotate(&self) -> Result<u32, String> {
        let now = self.clock.now();
        self.lock().recorder.annotate(now)
    }

    pub fn rename_annotation(&self, id: u32, name: &str) -> Result<(), String> {
        self.lock().recorder.rename_annotation(id, name)
    }

    pub fn remove_annotation(&self, id: u32) -> Result<(), String> {
        self.lock().recorder.remove_annotation(id)
    }

    /// Un errore di chiusura resta nel motore e viene mostrato a schermo.
    pub fn stop_recording(&self) {
        let mut inner = self.lock();
        if !inner.recorder.recording() {
            return;
        }
        let _ = inner.recorder.stop(self.clock.now());
        self.copy_completed(&mut inner);
        if inner.recorder.ecg_ready() {
            inner.view.stato = ready();
        }
    }

    /// Dopo una chiusura: se la sessione è completata, avvia la copia con il suo scarto.
    fn copy_completed(&self, inner: &mut Inner) {
        if let Some(folder) = inner.recorder.take_completed() {
            self.copies.start(folder.clone(), inner.offset_ns);
            inner.closed = Some((folder, inner.offset_ns != 0));
        }
    }

    /// La registrazione in corso, chiudendosi, creerà una copia.
    pub fn will_copy(&self) -> bool {
        self.lock().offset_ns != 0
    }

    /// La copia dell'area Shift. Il blocco si tiene fino all'avvio, così nel frattempo
    /// non parte una registrazione.
    pub fn create_shift_copy(
        &self,
        source: PathBuf,
        offset_ns: i64,
        drop_backward_rr: bool,
    ) -> Result<(), String> {
        let inner = self.lock();
        if inner.recorder.recording() {
            return Err("Durante una registrazione non si creano copie.".into());
        }
        if !self
            .copies
            .start_manual(source, offset_ns, drop_backward_rr)
        {
            return Err("Una copia è già in corso.".into());
        }
        Ok(())
    }

    pub fn shift_progress(&self) -> Option<Progress> {
        self.copies.manual()
    }

    pub fn shift_folder(&self) -> Option<PathBuf> {
        self.copies.manual_folder()
    }

    /// Prima di uscire: chiude la sessione e aspetta le copie. `false` se qualcosa
    /// va ancora mostrato: una copia fallita o una registrazione avviata nel frattempo.
    pub fn quit(&self) -> bool {
        let copying = self
            .shift_progress()
            .is_some_and(|p| p.stato == ManualState::InCorso);
        self.stop_recording();
        self.copies.wait();
        // Una copia dall'area Shift che fallisce ora si vede come quella dello stop.
        if copying {
            self.copies.report_manual_failure();
        }
        self.copies.failures().is_empty() && !self.recording()
    }

    fn tick(&self) {
        let mut inner = self.lock();
        let (now, uptime) = (self.clock.now(), self.clock.uptime());
        match inner.recorder.tick(now, wall_ns(), uptime) {
            Some(Action::Reconnect) => inner.reconnect = true,
            Some(Action::AutoStop) => {
                let reason = inner.recorder.signal_problem();
                // Un errore di chiusura resta nel motore e viene mostrato a schermo.
                let closed = inner.recorder.auto_stop(now).is_ok();
                self.copy_completed(&mut inner);
                // Scollegare ferma i tentativi: la sessione è finita.
                self.drop_link(&mut inner);
                if closed {
                    inner.notice = Some(auto_stop_notice(now));
                    inner.view.stato = auto_stop_status(now, reason);
                    inner.view.collegamento = Phase::Chiusa;
                }
            }
            None => {}
        }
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
        if !inner.view.collegata || inner.recorder.recording() {
            return;
        }
        self.drop_link(&mut inner);
    }

    fn drop_link(&self, inner: &mut Inner) {
        inner.begin();
        inner.stop = None;
        if inner.recorder.is_connected() {
            inner
                .recorder
                .disconnected(self.clock.now(), "Disconnected");
        }
        inner.view = View::new(disconnected("Fascia scollegata."));
    }
}

fn local_time(ns: i64) -> String {
    jiff::Timestamp::from_nanosecond(ns.into())
        .map(|t| {
            let local = jiff::tz::TimeZone::system().to_datetime(t);
            local.strftime("%H:%M:%S").to_string()
        })
        .unwrap_or_default()
}

fn auto_stop_notice(now: i64) -> String {
    let time = local_time(now);
    format!("Registrazione chiusa da sola alle {time}: 15 minuti senza dati validi. I file sono salvati.")
}

fn auto_stop_status(now: i64, reason: Option<Reason>) -> Status {
    // Le parole del brief: per i dati mancanti differiscono da quelle degli eventi.
    let reason = reason.map_or_else(String::new, |r| match r {
        Reason::MissingData => " (dati mancanti)".into(),
        other => format!(" ({})", reason_text(other)),
    });
    status(
        "alert",
        "Registrazione chiusa automaticamente",
        format!(
            "Motivo: 15 minuti continui di dati non validi{reason}. Chiusa alle {} come completata. Non mi riconnetto. Il computer può tornare in stop.",
            local_time(now)
        ),
    )
}

/// Il titolo di una registrazione con il collegamento a posto.
fn signal_status(recorder: &Recorder) -> Status {
    let text = "La registrazione continua. Nessun suono, solo questo avviso.";
    match recorder.signal_problem() {
        Some(Reason::Noise) => status(
            "alert",
            "Segnale non valido: rumore",
            "Il salto tipico tra campioni ECG supera la soglia.",
        ),
        Some(Reason::NoContact) => status(
            "alert",
            "Segnale non valido: contatto assente",
            "La fascia segnala che non tocca la pelle. Controlla la fascia.",
        ),
        Some(Reason::Flat) => status("alert", "Segnale non valido: segnale piatto", text),
        Some(Reason::MissingData) => status("alert", "Segnale non valido: nessun ECG", text),
        None if recorder.good_s().is_some() => status(
            "warn",
            "Segnale buono, conteggio non ancora azzerato",
            "Il conteggio si azzera dopo almeno 1 minuto di dati buoni.",
        ),
        None => recording_status(),
    }
}

pub fn run_clock(app: Arc<App>) {
    spawn(async move {
        let mut step = interval(STEP);
        // Dopo uno stop del computer basta un passo, non tutti quelli persi.
        step.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            step.tick().await;
            app.tick();
        }
    });
}

fn ready() -> Status {
    status("info", "Pronta", "ECG a 130 Hz in arrivo dalla fascia.")
}

fn recording_status() -> Status {
    status(
        "info",
        "Registrazione in corso",
        "ECG, battito e R-R salvati sul computer. Il computer resta sveglio.",
    )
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
    let name = inner.view.fasce.iter().find(|d| d.id == id);
    let name = name.map_or_else(|| "Polar H10".to_string(), |d| d.nome.clone());
    let (generation, mut stop) = inner.begin();
    inner.device_id = id.to_uppercase();
    inner.view.ricerca = false;
    inner.view.collegata = true;
    inner.view.stato = preparing();
    inner.view.collegamento = Phase::Preparazione;

    let app = app.clone();
    spawn(async move {
        let _ = adapter.stop_scan().await;
        let id = peripheral.id();
        // Si riprova finché non si preme "Scollega" (che lascia cadere `stop`).
        let mut radio = Radio {
            adapter: Some(adapter),
            peripheral: Some(peripheral),
            off_logged: false,
        };
        loop {
            let mut link = Link::default();
            let end = tokio::select! {
                _ = stop.recv() => None,
                end = attempt(&app, generation, &id, &name, &mut radio, &mut link) => Some(end),
            };
            if let Some(peripheral) = &radio.peripheral {
                close(peripheral, &link).await;
            }
            // btleplug dimentica la fascia a ogni disconnessione: non si riusa.
            radio.peripheral = None;
            let Some(Err(end)) = end else {
                break;
            };
            app.lost(generation, end);
            tokio::select! {
                _ = stop.recv() => break,
                _ = sleep(RETRY_WAIT) => {}
            }
        }
    });
}

fn preparing() -> Status {
    status(
        "info",
        "Preparazione ECG",
        "Lettura dei servizi di battito e misura della fascia.",
    )
}

/// Perché il collegamento è finito: frase per lo schermo ed eventuale riga
/// `bluetooth_or_parse_error` del file, in inglese come nell'app attuale.
struct End {
    screen: String,
    log: Option<&'static str>,
}

impl End {
    fn new(screen: impl Into<String>, log: Option<&'static str>) -> Self {
        Self {
            screen: screen.into(),
            log,
        }
    }
}

fn lost_link(screen: &str) -> End {
    End::new(screen, None)
}

impl App {
    fn lost(&self, generation: u64, end: End) {
        let now = self.clock.now();
        self.update(generation, |inner| {
            if let Some(detail) = end.log {
                inner.recorder.error(now, detail);
            }
            if inner.recorder.is_connected() {
                inner.recorder.disconnected(now, "Disconnected");
            }
            let fasce = std::mem::take(&mut inner.view.fasce);
            inner.view = View::new(status(
                "warn",
                "Riconnessione",
                format!(
                    "{} Ritento tra pochi secondi; i dati mancanti restano vuoti.",
                    end.screen
                ),
            ));
            inner.view.collegata = true;
            inner.view.collegamento = Phase::Riconnessione;
            inner.view.fasce = fasce;
            inner.lost_reason = end.screen;
        });
    }
}

/// Adattatore e fascia in uso fra un tentativo e l'altro.
struct Radio {
    adapter: Option<Adapter>,
    peripheral: Option<Peripheral>,
    off_logged: bool,
}

/// Ritrova la fascia dall'identificativo: prima chiedendola al sistema, poi
/// con un adattatore nuovo e una ricerca.
async fn locate(id: &PeripheralId, radio: &mut Radio) -> Result<Peripheral, Status> {
    if let Some(peripheral) = &radio.peripheral {
        return Ok(peripheral.clone());
    }
    if let Some(adapter) = &radio.adapter {
        if adapter.adapter_state().await.map_err(explain)? == CentralState::PoweredOff {
            return Err(bluetooth_off());
        }
        let options = RetrievePeripheralsOptions {
            identifiers: Some(vec![id.clone()]),
            services: None,
        };
        // Non disponibile su tutti i sistemi: in quel caso si cerca.
        if let Ok(known) = adapter.retrieve_peripherals(options).await {
            if let Some(peripheral) = known.into_iter().find(|p| p.id() == *id) {
                return Ok(peripheral);
            }
        }
    }
    radio.adapter = None;
    let adapter = radio.adapter.insert(open_adapter().await?);
    let mut events = adapter.events().await.map_err(explain)?;
    adapter
        .start_scan(ScanFilter::default())
        .await
        .map_err(explain)?;
    let found = timeout(FIND_TIME, async {
        while let Some(event) = events.next().await {
            if let CentralEvent::DeviceDiscovered(seen) | CentralEvent::DeviceUpdated(seen) = event
            {
                if seen == *id {
                    return adapter.peripheral(id).await.ok();
                }
            }
        }
        None
    })
    .await;
    let _ = adapter.stop_scan().await;
    found
        .ok()
        .flatten()
        .ok_or_else(|| status("warn", "Riconnessione", "Fascia non trovata."))
}

async fn attempt(
    app: &App,
    generation: u64,
    id: &PeripheralId,
    name: &str,
    radio: &mut Radio,
    link: &mut Link,
) -> Result<(), End> {
    let peripheral = match locate(id, radio).await {
        Ok(peripheral) => peripheral,
        Err(problem) => {
            // Stato 4 di CoreBluetooth: spento. Una riga sola finché resta spento.
            if problem.titolo != bluetooth_off().titolo {
                return Err(lost_link(&problem.testo));
            }
            if !radio.off_logged {
                radio.off_logged = true;
                let now = app.clock.now();
                app.update(generation, |inner| inner.recorder.bluetooth_state(now, 4));
            }
            return Err(lost_link("Bluetooth spento: accendilo."));
        }
    };
    radio.off_logged = false;
    radio.peripheral = Some(peripheral.clone());
    let adapter = radio.adapter.as_ref().expect("aperto da locate");
    stream(app, generation, adapter, &peripheral, name, link).await
}

/// Ferma l'ECG e scollega, anche se il collegamento era a metà.
async fn close(peripheral: &Peripheral, link: &Link) {
    if let (true, Some(control)) = (link.pmd.started(), &link.control) {
        let stop_ecg = peripheral.write(control, &STOP_ECG, WriteType::WithResponse);
        let _ = timeout(Duration::from_secs(2), stop_ecg).await;
    }
    let _ = timeout(Duration::from_secs(5), peripheral.disconnect()).await;
}

/// Il testo della libreria è in inglese: a schermo va una frase fissa.
fn ble_error(_: btleplug::Error) -> End {
    End::new(
        "Errore di comunicazione con la fascia.",
        Some("Bluetooth communication error"),
    )
}

fn command_timeout() -> End {
    End::new(
        "Il comando ECG non ha avuto risposta.",
        Some("Polar measurement command timed out. Disconnect and retry."),
    )
}

async fn command(
    peripheral: &Peripheral,
    control: &Characteristic,
    bytes: &[u8],
) -> Result<(), End> {
    let write = peripheral.write(control, bytes, WriteType::WithResponse);
    match timeout(COMMAND_TIME, write).await {
        Ok(result) => result.map_err(ble_error),
        Err(_) => Err(command_timeout()),
    }
}

/// Prepara la fascia e legge i dati. Termina solo con il motivo della fine.
async fn stream(
    app: &App,
    generation: u64,
    adapter: &Adapter,
    peripheral: &Peripheral,
    name: &str,
    link: &mut Link,
) -> Result<(), End> {
    app.update(generation, |inner| inner.reconnect = false);
    let mut events = adapter.events().await.map_err(ble_error)?;
    let setup = async {
        peripheral.connect().await.map_err(ble_error)?;
        let now = app.clock.now();
        app.update(generation, |inner| {
            inner.recorder.connected(now, name);
            inner.view.stato = preparing();
            inner.view.collegamento = Phase::Preparazione;
        });
        peripheral.discover_services().await.map_err(ble_error)?;
        let all = peripheral.characteristics();
        let find = |uuid: u128| all.iter().find(|c| c.uuid.as_u128() == uuid);
        let in_pmd = |uuid| find(uuid).filter(|c| c.service_uuid.as_u128() == PMD_SERVICE);
        let (Some(control), Some(data)) = (in_pmd(PMD_CONTROL), in_pmd(PMD_DATA)) else {
            return Err(End::new(
                "Servizio ECG Polar assente. Controlla che sia un H10 con firmware aggiornato.",
                Some("Polar ECG service missing. Check that this is an H10 with current firmware."),
            ));
        };
        // Le letture vengono prima delle notifiche, che così non aspettano in coda.
        if let Some(battery) = find(uuid_from_u16(BATTERY_LEVEL).as_u128()) {
            if let Ok(value) = peripheral.read(battery).await {
                let level = value.first().copied().filter(|&v| v <= 100);
                app.update(generation, |inner| inner.view.batteria = level);
            }
        }
        if let Some(firmware) = find(uuid_from_u16(FIRMWARE).as_u128()) {
            if let Ok(value) = peripheral.read(firmware).await {
                let text = std::str::from_utf8(&value).unwrap_or("unknown");
                let now = app.clock.now();
                app.update(generation, |inner| inner.recorder.firmware(now, text));
            }
        }
        let stream = peripheral.notifications().await.map_err(ble_error)?;
        let clock = app.clock;
        let notifications = Arrivals::new(stream, move || clock.now());
        // Le notifiche di controllo e dati devono essere attive prima del primo comando.
        peripheral.subscribe(control).await.map_err(ble_error)?;
        peripheral.subscribe(data).await.map_err(ble_error)?;
        link.control = Some(control.clone());
        let first = link.pmd.begin();
        command(peripheral, control, first).await?;
        // Il battito per ultimo: i suoi primi orari ancorano tutti gli R-R del tratto.
        if let Some(hr) = find(uuid_from_u16(HR_MEASUREMENT).as_u128()) {
            peripheral.subscribe(hr).await.map_err(ble_error)?;
        }
        Ok((control.clone(), notifications))
    };
    let (control, mut notifications) = timeout(SETUP_TIME, setup).await.map_err(|_| {
        End::new(
            "Preparazione della fascia non completata in tempo.",
            Some("Connection setup timed out; retrying."),
        )
    })??;

    let mut command_sent = Instant::now();
    let (mut last_ecg, mut last_hr) = (None::<Instant>, None::<Instant>);
    let mut tick = interval(STEP);
    loop {
        tokio::select! {
            notification = notifications.next() => {
                // L'ora è quella di arrivo, segnata da `Arrivals`.
                let Some((now, n)) = notification else {
                    return Err(lost_link("La fascia ha smesso di inviare dati."));
                };
                let uuid = n.uuid.as_u128();
                if uuid == PMD_CONTROL {
                    let response = link.pmd.response(&n.value).map_err(|reason| {
                        End::new(reason, Some("Polar ECG command rejected. Close other sensor apps and reconnect."))
                    })?;
                    if let Some(next) = response {
                        command(peripheral, &control, next).await?;
                        command_sent = Instant::now();
                    }
                } else if uuid == PMD_DATA && n.value.first() == Some(&0) {
                    match EcgFrame::decode(&n.value) {
                        Ok(frame) => {
                            last_ecg = Some(Instant::now());
                            let started = link.pmd.started();
                            app.update(generation, |inner| {
                                inner.recorder.ecg(now, &frame);
                                let ready_now = started && inner.recorder.ecg_ready();
                                let recording = inner.recorder.recording();
                                let view = &mut inner.view;
                                view.errore_ecg = None;
                                view.ecg.extend(frame.microvolts.iter().map(|&v| f64::from(v) / 1000.0));
                                let excess = view.ecg.len().saturating_sub(ECG_WINDOW);
                                view.ecg.drain(..excess);
                                view.collegamento = if ready_now {
                                    Phase::Ecg
                                } else {
                                    Phase::Calibrazione
                                };
                                view.stato = match (ready_now, recording) {
                                    (true, true) => recording_status(),
                                    (true, false) => ready(),
                                    (false, _) => status(
                                        "info",
                                        "Calibrazione del tempo",
                                        "Raccolta dei primi pacchetti ECG.",
                                    ),
                                };
                            });
                        }
                        Err(error) => app.update(generation, |inner| {
                            inner.recorder.error(now, "Unsupported/truncated ECG frame (expected Polar raw type 0)");
                            inner.view.errore_ecg = Some(error);
                        }),
                    }
                } else if uuid == uuid_from_u16(HR_MEASUREMENT).as_u128() {
                    match HrPacket::decode(&n.value) {
                        Ok(hr) => {
                            last_hr = Some(Instant::now());
                            app.update(generation, |inner| {
                                inner.recorder.hr(now, &hr);
                                inner.view.hr(&hr);
                            });
                        }
                        Err(error) => app.update(generation, |inner| {
                            inner.recorder.error(now, "Truncated HR packet");
                            inner.view.errore_battito = Some(error);
                        }),
                    }
                }
            }
            event = events.next() => match event {
                Some(CentralEvent::DeviceDisconnected(id)) if id == peripheral.id() => {
                    return Err(lost_link("La fascia si è disconnessa."));
                }
                // Su macOS btleplug segnala la disconnessione prima dello spegnimento.
                #[cfg(target_os = "windows")]
                Some(CentralEvent::StateUpdate(CentralState::PoweredOff)) => {
                    let now = app.clock.now();
                    app.update(generation, |inner| inner.recorder.bluetooth_state(now, 4));
                    return Err(lost_link("Il Bluetooth è stato spento."));
                }
                Some(_) => {}
                None => return Err(lost_link("Il Bluetooth non è più disponibile.")),
            },
            _ = tick.tick() => {
                if link.pmd.pending().is_some() && command_sent.elapsed() > COMMAND_TIME {
                    return Err(command_timeout());
                }
                if app.lock().reconnect {
                    return Err(lost_link("La fascia ha smesso di inviare dati utili."));
                }
                if last_ecg.is_some_and(|t| t.elapsed() > ECG_GAP) {
                    app.update(generation, |inner| {
                        inner.view.ecg.clear();
                        inner.view.stato = status("alert", "ECG interrotto", "Nessun ECG da più di 3 secondi.");
                        inner.view.collegamento = Phase::EcgInterrotto;
                    });
                }
                if last_hr.is_some_and(|t| t.elapsed() > HR_GAP) {
                    app.update(generation, |inner| {
                        inner.view.battito = None;
                        inner.view.rr_ms = None;
                        inner.view.contatto = None;
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("polarpap-ble-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn frame(i: i64) -> EcgFrame {
        EcgFrame {
            last_sensor_ns: 1_000_000_000 + i * 276_923_077,
            microvolts: vec![5; 36],
        }
    }

    /// App con cartella scelta e fascia sintetica pronta, senza Tauri né Bluetooth.
    fn ready_app(temp: &TempDir) -> App {
        let app = App::default();
        app.set_folder(temp.0.clone(), true).unwrap();
        connect_synthetic(&app);
        app
    }

    fn connect_synthetic(app: &App) {
        let now = app.clock.now();
        let mut inner = app.lock();
        inner.recorder.connected(now, "SYNTHETIC H10");
        for i in 0..10 {
            inner.recorder.ecg(now, &frame(i));
        }
        inner
            .recorder
            .hr(now, &HrPacket::decode(&[0x10, 60, 0, 4]).unwrap());
    }

    /// La cartella della sessione in corso, l'unica ancora "recording".
    fn open_session(parent: &Path) -> PathBuf {
        std::fs::read_dir(parent)
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| {
                std::fs::read_to_string(p.join("session.json"))
                    .unwrap()
                    .contains("\"recording\"")
            })
            .unwrap()
    }

    /// Un CSV senza colonne di orari: la copia di questa sessione non può riuscire.
    fn spoil(session: &Path) {
        std::fs::write(session.join("999_ecg.csv"), "x\n").unwrap();
    }

    fn created(app: &App) -> PathBuf {
        app.copies.wait();
        let copy = app.snapshot().registrazione.copia.unwrap();
        assert_eq!(copy.esito, "creata", "{}", copy.dettaglio);
        PathBuf::from(copy.dettaglio)
    }

    fn shown(app: &App) -> (Option<String>, bool) {
        let r = app.snapshot().registrazione;
        (r.cartella, r.solo_prossima)
    }

    fn folder_text(folder: &Path) -> Option<String> {
        Some(folder.display().to_string())
    }

    #[test]
    fn solo_la_prossima_torna_alla_predefinita() {
        let (config, default, other) = (TempDir::new(), TempDir::new(), TempDir::new());
        let app = App::default();
        app.load_folder(config.0.clone());
        app.set_folder(default.0.clone(), true).unwrap();
        app.set_folder(other.0.clone(), false).unwrap();
        assert_eq!(shown(&app), (folder_text(&other.0), true));
        connect_synthetic(&app);
        app.start_recording(0).unwrap();
        // Durante la registrazione la cartella è quella in uso e non si cambia.
        assert!(app.set_folder(default.0.clone(), true).is_err());
        app.pick(default.0.clone());
        assert!(app.use_picked(false).is_err());
        assert_eq!(shown(&app).0, folder_text(&other.0));
        app.stop_recording();
        assert_eq!(shown(&app), (folder_text(&default.0), false));
    }

    #[test]
    fn la_predefinita_resta_dopo_la_riapertura_e_se_sparisce_si_sceglie() {
        let (config, default) = (TempDir::new(), TempDir::new());
        let app = App::default();
        app.load_folder(config.0.clone());
        app.set_folder(default.0.clone(), true).unwrap();

        let app = App::default();
        app.load_folder(config.0.clone());
        assert_eq!(shown(&app).0, folder_text(&default.0));
        std::fs::remove_dir_all(&default.0).unwrap();
        connect_synthetic(&app);
        assert_eq!(shown(&app).0, None);
        assert!(app.start_recording(0).is_err());
        assert!(!app.recording());
    }

    #[test]
    fn se_la_cartella_per_la_prossima_sparisce_vale_la_predefinita() {
        let (default, other) = (TempDir::new(), TempDir::new());
        let app = App::default();
        app.set_folder(default.0.clone(), true).unwrap();
        app.set_folder(other.0.clone(), false).unwrap();
        std::fs::remove_dir_all(&other.0).unwrap();
        assert_eq!(shown(&app), (folder_text(&default.0), false));
        connect_synthetic(&app);
        app.start_recording(0).unwrap();
        assert_eq!(shown(&app), (folder_text(&default.0), false));
        assert!(open_session(&default.0).exists());
    }

    #[test]
    fn la_cartella_in_registrazione_si_sa_solo_mentre_registra() {
        let temp = TempDir::new();
        let app = App::default();
        app.set_folder(temp.0.clone(), true).unwrap();
        assert_eq!(app.folder(), Some(temp.0.clone()));
        connect_synthetic(&app);
        assert_eq!(app.recording_folder(), None);
        app.start_recording(0).unwrap();
        assert_eq!(app.recording_folder(), Some(open_session(&temp.0)));
        app.stop_recording();
        assert_eq!(app.recording_folder(), None);
    }

    #[test]
    fn si_mostrano_solo_cartelle_note_all_app() {
        let temp = TempDir::new();
        let app = App::default();
        assert_eq!(app.reveal_path("cartella"), None);
        app.set_folder(temp.0.clone(), false).unwrap();
        connect_synthetic(&app);
        assert_eq!(app.reveal_path("cartella"), Some(temp.0.clone()));
        assert_eq!(app.reveal_path("originale"), None);
        app.start_recording(60).unwrap();
        let session = open_session(&temp.0);
        app.stop_recording();
        let copy = created(&app);
        assert_eq!(app.reveal_path("originale"), Some(session));
        assert_eq!(app.reveal_path("copia"), Some(copy));
        assert_eq!(app.reveal_path("/etc"), None);
    }

    #[test]
    fn in_registrazione_non_si_creano_copie() {
        let temp = TempDir::new();
        let app = ready_app(&temp);
        app.start_recording(0).unwrap();
        let session = open_session(&temp.0);
        assert!(app
            .create_shift_copy(session.clone(), 1_000_000_000, false)
            .is_err());
        assert!(app.shift_progress().is_none());
        app.stop_recording();
        app.create_shift_copy(session, 1_000_000_000, false)
            .unwrap();
        // L'uscita aspetta anche questa copia.
        assert!(app.quit());
        assert_eq!(app.shift_progress().unwrap().stato, ManualState::Creata);
        assert!(app.shift_folder().is_some());
    }

    #[cfg(unix)]
    #[test]
    fn una_copia_shift_fallita_durante_l_uscita_trattiene_l_app() {
        let (temp, source) = (TempDir::new(), TempDir::new());
        let session = source.0.join("notte");
        std::fs::create_dir(&session).unwrap();
        std::fs::write(
            session.join("session.json"),
            r#"{"status":"completed","start_unix_ns":"1000"}"#,
        )
        .unwrap();
        // Un CSV che è una pipe tiene la copia in corso finché non ci si scrive.
        let pipe = session.join("000_ecg.csv");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        let app = ready_app(&temp);
        app.create_shift_copy(session, 1_000_000_000, false)
            .unwrap();
        app.start_recording(0).unwrap();
        let stays = std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(200));
                std::fs::write(&pipe, "x\n").unwrap();
            });
            !app.quit()
        });
        assert!(stays, "l'app esce senza mostrare il fallimento");
        let shown = app.snapshot().registrazione.copie_fallite;
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].sessione, "notte");
        assert!(shown[0].motivo.contains("000_ecg.csv"));
    }

    fn title(app: &App) -> &'static str {
        app.snapshot().view.stato.titolo
    }

    /// Pacchetti ECG sintetici di 36 campioni, regolari o con rumore di ±300 µV.
    fn feed(app: &App, from: i64, packets: std::ops::Range<i64>, noisy: bool) {
        let mut inner = app.lock();
        for i in packets {
            let sample = |n: i64| match (noisy, n % 2) {
                (true, 0) => -300,
                (true, _) => 300,
                (false, odd) => odd as i32 * 10,
            };
            let frame = EcgFrame {
                microvolts: (i * 36..(i + 1) * 36).map(sample).collect(),
                ..frame(i)
            };
            inner.recorder.ecg(from + i * 276_923_077, &frame);
        }
    }

    #[test]
    fn titoli_durante_la_registrazione() {
        let temp = TempDir::new();
        let app = ready_app(&temp);
        app.start_recording(0).unwrap();
        assert_eq!(title(&app), "Registrazione in corso");
        let from = app.clock.now();
        feed(&app, from, 10..80, true);
        let shown = app.snapshot();
        assert_eq!(shown.view.stato.titolo, "Segnale non valido: rumore");
        assert_eq!(shown.view.stato.livello, "alert");
        assert!(shown.registrazione.non_valido_s.is_some());
        feed(&app, from, 80..180, false);
        let shown = app.snapshot();
        assert_eq!(
            shown.view.stato.titolo,
            "Segnale buono, conteggio non ancora azzerato"
        );
        assert!(shown.registrazione.buono_da_s.is_some());
        app.stop_recording();
        assert_eq!(app.snapshot().registrazione.non_valido_s, None);
    }

    #[test]
    fn contatto_assente_ha_il_suo_titolo() {
        let temp = TempDir::new();
        let app = ready_app(&temp);
        app.start_recording(0).unwrap();
        let from = app.clock.now();
        // Contatto previsto dalla fascia ma non rilevato.
        let loose = HrPacket::decode(&[0x14, 60, 0, 4]).unwrap();
        app.lock().recorder.hr(from, &loose);
        feed(&app, from, 10..80, false);
        assert_eq!(title(&app), "Segnale non valido: contatto assente");
    }

    #[test]
    fn collegamento_perso_in_registrazione() {
        let temp = TempDir::new();
        let app = ready_app(&temp);
        let generation = app.lock().generation;
        app.lost(generation, lost_link("La fascia si è disconnessa."));
        assert_eq!(title(&app), "Riconnessione");
        assert_eq!(app.snapshot().view.collegamento, Phase::Riconnessione);

        let app = ready_app(&temp);
        app.start_recording(0).unwrap();
        let generation = app.lock().generation;
        app.lost(generation, lost_link("La fascia si è disconnessa."));
        let shown = app.snapshot();
        assert_eq!(
            shown.view.stato.titolo,
            "Collegamento perso: riconnessione in corso"
        );
        assert!(shown
            .view
            .stato
            .testo
            .contains("La registrazione continua."));
        app.stop_recording();
        assert_eq!(title(&app), "Riconnessione");
    }

    #[test]
    fn stop_automatico_ha_il_suo_titolo_con_il_motivo() {
        let temp = TempDir::new();
        let app = ready_app(&temp);
        app.start_recording(0).unwrap();
        let past = app.clock.now() - 16 * 60 * 1_000_000_000;
        app.lock().recorder.ecg(past, &frame(10));
        app.tick();
        let shown = app.snapshot();
        assert_eq!(
            shown.view.stato.titolo,
            "Registrazione chiusa automaticamente"
        );
        assert!(shown.view.stato.testo.contains("(dati mancanti)"));
        assert_eq!(shown.view.collegamento, Phase::Chiusa);
        assert_eq!(shown.registrazione.avviso, None);
        // Cercando di nuovo lo stato cambia: il motivo resta nell'avviso.
        app.lock().view = View::new(ready_to_search());
        let shown = app.snapshot().registrazione;
        assert!(shown.avviso.unwrap().contains("15 minuti"));
    }

    #[test]
    fn errore_di_scrittura_ha_il_suo_titolo_e_la_cartella() {
        let temp = TempDir::new();
        let app = ready_app(&temp);
        app.start_recording(0).unwrap();
        let session = open_session(&temp.0);
        std::fs::write(session.join("001_hr.csv"), "intatto").unwrap();
        let later = app.clock.now() + 3600 * 1_000_000_000;
        app.lock()
            .recorder
            .hr(later, &HrPacket::decode(&[0x10, 60, 0, 4]).unwrap());
        let shown = app.snapshot();
        assert_eq!(
            shown.view.stato.titolo,
            "Registrazione fermata: errore di scrittura"
        );
        let r = shown.registrazione;
        assert_eq!(r.scritta, Some(session.display().to_string()));
        assert_eq!(r.eventi[0].nome, "write_error");
        assert_eq!(r.eventi[0].dettaglio, "Impossibile scrivere nella cartella");
        assert_eq!(app.reveal_path("originale"), Some(session));
    }

    #[test]
    fn senza_cartella_la_fascia_pronta_chiede_di_sceglierla() {
        let app = App::default();
        connect_synthetic(&app);
        assert_eq!(title(&app), "Scegli la cartella");
    }

    #[test]
    fn rr_in_millisecondi() {
        let mut view = View::new(ready_to_search());
        // Battito 60 e un R-R di 1024/1024 di secondo.
        view.hr(&HrPacket::decode(&[0x10, 60, 0, 4]).unwrap());
        assert_eq!(view.rr_ms, Some(1000));
        // Un pacchetto senza R-R non cancella l'ultimo ricevuto.
        view.hr(&HrPacket::decode(&[0x00, 60]).unwrap());
        assert_eq!(view.rr_ms, Some(1000));
        // Senza battito non c'è nemmeno l'R-R.
        view.hr(&HrPacket::decode(&[0x10, 0, 0, 4]).unwrap());
        assert_eq!(view.rr_ms, None);
    }

    #[test]
    fn riconnessione_conserva_il_nome_della_fascia() {
        let app = App::default();
        app.lock().view.fasce.push(Device {
            id: "a".into(),
            nome: "Polar H10 SINTETICA".into(),
            dbm: Some(-58),
        });
        let generation = app.lock().generation;
        app.lost(generation, lost_link("La fascia si è disconnessa."));
        let view = app.snapshot();
        assert_eq!(view.view.fasce.len(), 1);
        assert_eq!(view.view.fasce[0].nome, "Polar H10 SINTETICA");
    }

    #[test]
    fn istantanea_con_inizio_durata_ed_eventi_in_italiano() {
        let temp = TempDir::new();
        let app = ready_app(&temp);
        let before = app.snapshot().registrazione;
        assert_eq!((before.inizio_ms, before.durata), (None, None));
        assert!(before.eventi.is_empty());

        app.start_recording(0).unwrap();
        // Ultimo ECG di 16 minuti fa: il passo successivo segna il tratto e chiude da solo.
        let past = app.clock.now() - 16 * 60 * 1_000_000_000;
        app.lock().recorder.ecg(past, &frame(10));
        app.tick();

        let after = app.snapshot().registrazione;
        assert!(after.inizio_ms.is_some() && after.durata.is_some());
        let seen: Vec<(&str, &str)> = after
            .eventi
            .iter()
            .map(|e| (e.nome.as_str(), e.dettaglio.as_str()))
            .collect();
        assert_eq!(seen[0], ("recording_stopped", ""));
        assert_eq!(seen[1], ("auto_stop", "15 minuti senza dati validi"));
        assert_eq!(seen[2], ("invalid_data_start", "nessun ECG"));
        assert_eq!(seen.last(), Some(&("recording_started", "")));
    }

    #[test]
    fn annotazioni_nell_istantanea_solo_in_registrazione() {
        let temp = TempDir::new();
        let app = ready_app(&temp);
        assert!(app.annotate().is_err());
        app.start_recording(0).unwrap();
        let first = app.annotate().unwrap();
        let second = app.annotate().unwrap();
        app.rename_annotation(first, "Maschera").unwrap();
        app.remove_annotation(second).unwrap();
        let shown = app.snapshot().registrazione.annotazioni;
        let seen: Vec<(u32, &str)> = shown.iter().map(|a| (a.id, a.nome.as_str())).collect();
        assert_eq!(seen, [(first, "Maschera")]);
        assert!(shown[0].ora_ms > 0);
        app.stop_recording();
        assert!(app.snapshot().registrazione.annotazioni.is_empty());
    }

    #[test]
    fn annotazioni_negli_eventi_recenti() {
        let temp = TempDir::new();
        let app = ready_app(&temp);
        app.start_recording(0).unwrap();
        let first = app.annotate().unwrap();
        let second = app.annotate().unwrap();
        let notes = |app: &App| -> Vec<String> {
            let events = app.snapshot().registrazione.eventi;
            assert!(events.windows(2).all(|w| w[0].ora_ms >= w[1].ora_ms));
            events
                .into_iter()
                .filter(|e| e.nome == "annotation")
                .map(|e| e.dettaglio)
                .collect()
        };
        assert_eq!(notes(&app), ["", ""]);
        app.rename_annotation(first, "maschera").unwrap();
        app.remove_annotation(second).unwrap();
        assert_eq!(notes(&app), ["maschera"]);
        app.stop_recording();
        assert_eq!(notes(&app), ["maschera"]);
        connect_synthetic(&app);
        app.start_recording(0).unwrap();
        assert!(notes(&app).is_empty());
    }

    #[test]
    fn tutte_le_annotazioni_hanno_una_riga() {
        let temp = TempDir::new();
        let app = ready_app(&temp);
        app.start_recording(0).unwrap();
        for _ in 0..25 {
            app.annotate().unwrap();
        }
        let events = app.snapshot().registrazione.eventi;
        assert_eq!(events.iter().filter(|e| e.nome == "annotation").count(), 25);
    }

    #[test]
    fn stop_manuale_avvia_la_copia() {
        let temp = TempDir::new();
        let app = ready_app(&temp);
        app.start_recording(60).unwrap();
        app.stop_recording();
        assert!(created(&app).join("session.json").exists());
    }

    #[test]
    fn stop_automatico_avvia_la_copia() {
        let temp = TempDir::new();
        let app = ready_app(&temp);
        app.start_recording(60).unwrap();
        // Ultimo ECG di 16 minuti fa: il passo successivo chiude da solo.
        let past = app.clock.now() - 16 * 60 * 1_000_000_000;
        app.lock().recorder.ecg(past, &frame(10));
        app.tick();
        assert!(!app.recording());
        assert!(created(&app).join("session.json").exists());
    }

    #[test]
    fn copia_fallita_resta_visibile_dopo_le_registrazioni_successive() {
        let temp = TempDir::new();
        let app = ready_app(&temp);
        app.start_recording(60).unwrap();
        let first = open_session(&temp.0);
        spoil(&first);
        app.stop_recording();
        app.copies.wait();
        let name = first.file_name().unwrap().to_str().unwrap();
        let failed = |app: &App| -> Vec<String> {
            let failures = app.snapshot().registrazione.copie_fallite;
            failures.into_iter().map(|f| f.sessione).collect()
        };
        assert_eq!(failed(&app), [name]);

        connect_synthetic(&app);
        app.start_recording(60).unwrap();
        assert_eq!(failed(&app), [name], "durante la registrazione");
        app.stop_recording();
        created(&app);
        assert_eq!(failed(&app), [name], "dopo una copia riuscita");
    }

    #[test]
    fn uscita_consentita_solo_senza_copie_fallite() {
        let temp = TempDir::new();
        let app = ready_app(&temp);
        app.start_recording(60).unwrap();
        assert!(app.quit());

        connect_synthetic(&app);
        app.start_recording(60).unwrap();
        spoil(&open_session(&temp.0));
        assert!(!app.quit());
        assert!(!app.recording());
    }
}
