//! Motore della registrazione, senza Bluetooth: riceve i pacchetti e l'ora e decide
//! cosa scrivere. Segue Sources/PolarPAP.swift; l'ordine delle operazioni conta.
//! `now` è in nanosecondi Unix, dall'orologio monotono ancorato all'avvio.

use crate::hrv::{Beat, WindowAccumulator};
use crate::quality::{Change, Quality, Reason};
use crate::session::{number, utc, Annotation, SessionInfo, SessionWriter, Stream};
use crate::signal::{EcgFrame, HrPacket};
use crate::system::Awake;
use crate::timeline::{EcgTimeline, RrScreen, RrTimeline};
use std::collections::VecDeque;
use std::io;
use std::path::{Path, PathBuf};

const SECOND: i64 = 1_000_000_000;
/// Tempo concesso dal collegamento per avere l'ECG pronto.
const SETUP_LIMIT: i64 = 35 * SECOND;
/// Eventi tenuti in memoria per lo schermo.
const RECENT_EVENTS: usize = 20;

pub enum Action {
    Reconnect,
    /// Troppo a lungo senza dati validi: chiamare `auto_stop` e scollegare.
    AutoStop,
}

fn position(annotations: &[Annotation], id: u32) -> Result<usize, String> {
    annotations
        .iter()
        .position(|a| a.id == id)
        .ok_or_else(|| "Annotazione non trovata.".into())
}

struct Recording {
    writer: SessionWriter,
    accumulator: WindowAccumulator,
    annotations: Vec<Annotation>,
    last_annotation: u32,
    /// Il computer resta sveglio quanto dura la sessione: stop, errore e uscita la chiudono.
    _awake: Awake,
}

pub struct Recorder {
    connected: bool,
    /// `None` se scollegata o se il rinnovo è già stato chiesto.
    connected_at: Option<i64>,
    device: String,
    firmware: String,
    segment: u32,
    timeline: EcgTimeline,
    rr_timeline: RrTimeline,
    screen: RrScreen,
    quality: Quality,
    last_ecg: Option<i64>,
    last_hr: Option<i64>,
    ecg_ready: bool,
    hr_seen: bool,
    ecg_gap_logged: bool,
    hr_gap_logged: bool,
    recording: Option<Recording>,
    /// Annotazioni dell'ultima registrazione chiusa.
    closed_annotations: Vec<Annotation>,
    /// Cartella appena chiusa come completata, finché qualcuno non la ritira.
    completed: Option<PathBuf>,
    last_clock_warning: i64,
    ticks: u64,
    samples: u64,
    beats: u64,
    error: Option<String>,
    /// Quando e in quale cartella la scrittura si è fermata; fino al prossimo avvio.
    write_failure: Option<(i64, PathBuf)>,
    /// Eventi della sessione in corso o dell'ultima, dal più recente.
    events: VecDeque<(i64, String, String)>,
    /// Inizio e ultimo istante della sessione in corso o dell'ultima.
    session: Option<(i64, i64)>,
}

impl Default for Recorder {
    fn default() -> Self {
        Self {
            connected: false,
            connected_at: None,
            device: "Polar H10".into(),
            firmware: "unknown".into(),
            segment: 0,
            timeline: EcgTimeline::default(),
            rr_timeline: RrTimeline::default(),
            screen: RrScreen::default(),
            quality: Quality::default(),
            last_ecg: None,
            last_hr: None,
            ecg_ready: false,
            hr_seen: false,
            ecg_gap_logged: false,
            hr_gap_logged: false,
            recording: None,
            closed_annotations: Vec::new(),
            completed: None,
            last_clock_warning: 0,
            ticks: 0,
            samples: 0,
            beats: 0,
            error: None,
            write_failure: None,
            events: VecDeque::new(),
            session: None,
        }
    }
}

impl Recorder {
    pub fn connected(&mut self, now: i64, name: &str) {
        self.reset_transport();
        self.connected = true;
        self.connected_at = Some(now);
        self.device = name.into();
        self.segment += 1;
        let detail = format!("{name}; segment={}", self.segment);
        self.event(now, "connected", &detail);
    }

    pub fn disconnected(&mut self, now: i64, reason: &str) {
        self.connected = false;
        self.reset_transport();
        self.event(now, "disconnected", reason);
    }

    pub fn firmware(&mut self, now: i64, value: &str) {
        self.firmware = value.trim_matches(char::is_control).into();
        let value = self.firmware.clone();
        self.event(now, "firmware", &value);
    }

    pub fn error(&mut self, now: i64, detail: &str) {
        self.event(now, "bluetooth_or_parse_error", detail);
    }

    /// Stato del Bluetooth diverso da acceso, con il numero usato da macOS.
    pub fn bluetooth_state(&mut self, now: i64, state: u8) {
        self.event(now, "bluetooth_state", &state.to_string());
    }

    pub fn ecg(&mut self, now: i64, frame: &EcgFrame) {
        let mapped = self.timeline.map(frame, now, self.recording.is_some());
        if let Some(issue) = mapped.issue {
            self.event(now, issue, &format!("sensor_ns={}", frame.last_sensor_ns));
            self.segment += 1;
            self.screen = RrScreen::default();
        }
        self.last_ecg = Some(now);
        self.ecg_gap_logged = false;
        if self.timeline.calibration_frames() >= 10 {
            self.ecg_ready = true;
        }
        let (segment, mut written) = (self.segment.to_string(), 0);
        self.write(now, |r| {
            let received = now.to_string();
            for (i, &uv) in frame.microvolts.iter().enumerate() {
                let time = mapped.unix[i];
                if time < r.writer.start_ns() {
                    continue;
                }
                r.writer.row(
                    Stream::Ecg,
                    now,
                    &[
                        &time.to_string(),
                        &utc(time),
                        &mapped.sensor[i].to_string(),
                        &uv.to_string(),
                        &number(Some(f64::from(uv) / 1000.0)),
                        &received,
                        &segment,
                        "sensor_relative_mac_anchor_estimated",
                    ],
                )?;
                written += 1;
            }
            Ok(())
        });
        self.samples += written;
        if self.recording() {
            let change = self.quality.samples(now, &frame.microvolts);
            self.quality_event(now, change);
        }
    }

    pub fn hr(&mut self, now: i64, packet: &HrPacket) {
        self.last_hr = Some(now);
        self.hr_seen = true;
        self.hr_gap_logged = false;
        if self.recording() {
            self.quality.contact(packet.contact);
        }
        let contact = packet
            .contact
            .map_or_else(|| "unknown".to_string(), |c| c.to_string());
        let bpm = packet.bpm.to_string();
        let segment = self.segment.to_string();
        self.write(now, |r| {
            r.writer.row(
                Stream::Hr,
                now,
                &[
                    &now.to_string(),
                    &utc(now),
                    &bpm,
                    &contact,
                    &segment,
                    "mac_notification_receipt",
                ],
            )
        });
        if packet.rr.is_empty() {
            return;
        }
        let (times, reanchored) = self.rr_timeline.map(&packet.rr, now);
        if reanchored {
            self.event(
                now,
                "rr_time_reanchor",
                "BLE timing gap; new beat-time estimate",
            );
            self.segment += 1;
            self.screen = RrScreen::default();
        }
        for (&raw, &time) in packet.rr.iter().zip(&times) {
            let (accepted, reason) = self.screen.classify(raw, packet.contact);
            let Some(r) = &self.recording else { continue };
            if time < r.writer.start_ns() {
                continue;
            }
            if time < r.accumulator.start_ns() {
                self.event(
                    now,
                    "hrv_late_rr",
                    "RR remains in raw CSV but arrived after its HRV window was closed",
                );
            }
            let beat = Beat {
                ns: time,
                raw,
                accepted,
                segment: self.segment,
            };
            let segment = self.segment.to_string();
            self.write(now, |r| {
                // Le finestre chiuse da questo battito si scrivono prima della sua riga.
                for window in r.accumulator.append(beat) {
                    r.writer.window(&window)?;
                }
                r.writer.row(
                    Stream::Rr,
                    now,
                    &[
                        &time.to_string(),
                        &utc(time),
                        &raw.to_string(),
                        &number(Some(beat.ms())),
                        &bpm,
                        &now.to_string(),
                        &contact,
                        &accepted.to_string(),
                        reason,
                        &segment,
                        "cumulative_rr_mac_receipt_anchor_estimated",
                    ],
                )
            });
            if self.recording.is_some() {
                self.beats += 1;
            }
        }
    }

    /// Da chiamare ogni 200 ms, anche a fascia scollegata.
    pub fn tick(&mut self, now: i64, wall: i64, uptime: u64) -> Option<Action> {
        self.ticks += 1;
        if let Some(r) = &self.recording {
            self.session = Some((r.writer.start_ns(), now));
        }
        let silent = |last: Option<i64>, limit: i64| last.is_some_and(|t| now - t > limit * SECOND);
        let mut action = None;
        // Prima del controllo sul buco, come in PolarPAP: agisce dal passo successivo.
        if !self.ecg_ready && self.connected_at.is_some_and(|t| now - t > SETUP_LIMIT) {
            self.connected_at = None;
            self.error(now, "Connection setup timed out; retrying.");
            action = Some(Action::Reconnect);
        }
        if silent(self.last_ecg, 3) && !self.ecg_gap_logged {
            self.ecg_gap_logged = true;
            self.ecg_ready = false;
            self.event(
                now,
                "ecg_notifications_missing",
                "No ECG for more than 3 seconds",
            );
        }
        if silent(self.last_hr, 4) && !self.hr_gap_logged {
            self.hr_gap_logged = true;
            self.event(
                now,
                "hr_notifications_missing",
                "No HR for more than 4 seconds",
            );
        }
        if self.connected && silent(self.last_hr, 12) {
            self.last_hr = None;
            self.event(
                now,
                "reconnect_requested",
                "HR stream stalled for more than 12 seconds",
            );
            action = Some(Action::Reconnect);
        }
        if self.ticks % 5 == 0 {
            let sync = self.ticks % 50 == 0;
            self.write(now, |r| {
                // Due secondi per gli R-R in ritardo prima di chiudere la finestra.
                for window in r.accumulator.advance(now - 2 * SECOND) {
                    r.writer.window(&window)?;
                }
                r.writer.flush(sync)
            });
            if sync {
                self.clock_row(now, wall, uptime);
            }
        }
        if self.recording() {
            let change = self.quality.step(now);
            self.quality_event(now, change);
            // Un errore di disco appena avvenuto ha già chiuso la sessione.
            if self.recording() && self.quality.expired(now) {
                action = Some(Action::AutoStop);
            }
        }
        action
    }

    /// Avvia una sessione in una cartella nuova dentro `parent`.
    pub fn start(
        &mut self,
        now: i64,
        wall: i64,
        uptime: u64,
        parent: &Path,
        info: &SessionInfo,
    ) -> Result<PathBuf, String> {
        if !self.can_start() {
            return Err("Attendi ECG e battito prima di registrare.".into());
        }
        self.error = None;
        self.write_failure = None;
        self.events.clear();
        self.closed_annotations.clear();
        self.session = None;
        let writer = match SessionWriter::new(parent, now, &self.device, info) {
            Ok(writer) => writer,
            Err(error) => {
                self.disk_failure(now, error);
                return Err(self.error.clone().unwrap_or_default());
            }
        };
        let folder = writer.directory().to_path_buf();
        self.session = Some((writer.start_ns(), now));
        self.recording = Some(Recording {
            writer,
            accumulator: WindowAccumulator::new(now),
            annotations: Vec::new(),
            last_annotation: 0,
            _awake: Awake::new(),
        });
        (self.samples, self.beats) = (0, 0);
        self.quality.start(now);
        let detail = format!(
            "firmware={}; Mac/PAP same local clock assumed; NN not verified",
            self.firmware
        );
        self.event(now, "recording_started", &detail);
        self.clock_row(now, wall, uptime);
        match &self.error {
            Some(error) => Err(error.clone()),
            None => Ok(folder),
        }
    }

    /// Fissa l'ora `now`; il nome si scrive dopo. Restituisce l'identificativo.
    pub fn annotate(&mut self, now: i64) -> Result<u32, String> {
        let segment = self.segment;
        let mut id = 0;
        self.edit_annotations(|last, annotations| {
            id = last + 1;
            annotations.push(Annotation {
                id,
                start_ns: now,
                name: String::new(),
                segment,
            });
            Ok(())
        })?;
        Ok(id)
    }

    pub fn rename_annotation(&mut self, id: u32, name: &str) -> Result<(), String> {
        self.edit_annotations(|_, annotations| {
            let i = position(annotations, id)?;
            annotations[i].name = name.into();
            Ok(())
        })
    }

    pub fn remove_annotation(&mut self, id: u32) -> Result<(), String> {
        self.edit_annotations(|_, annotations| {
            let i = position(annotations, id)?;
            annotations.remove(i);
            Ok(())
        })
    }

    /// Le annotazioni della sessione in corso, dalla più vecchia.
    pub fn annotations(&self) -> &[Annotation] {
        self.recording.as_ref().map_or(&[], |r| &r.annotations)
    }

    /// Quelle della registrazione in corso o, dopo la chiusura, dell'ultima.
    pub fn session_annotations(&self) -> &[Annotation] {
        self.recording
            .as_ref()
            .map_or(&self.closed_annotations, |r| &r.annotations)
    }

    /// Cambia l'elenco e lo salva. Se il salvataggio fallisce, elenco e file restano com'erano.
    fn edit_annotations(
        &mut self,
        change: impl FnOnce(u32, &mut Vec<Annotation>) -> Result<(), String>,
    ) -> Result<(), String> {
        let Some(r) = &mut self.recording else {
            return Err("Si annota solo durante la registrazione.".into());
        };
        let mut annotations = r.annotations.clone();
        change(r.last_annotation, &mut annotations)?;
        r.writer.save_annotations(&annotations).map_err(|error| {
            format!("Annotazione non salvata. Non riesco a scrivere annotations.csv ({error}): controlla spazio e permessi, poi riprova.")
        })?;
        let newest = annotations.iter().map(|a| a.id).max().unwrap_or(0);
        r.last_annotation = r.last_annotation.max(newest);
        r.annotations = annotations;
        Ok(())
    }

    pub fn stop(&mut self, now: i64) -> Result<(), String> {
        self.close(now, None)
    }

    /// Chiude la sessione come completata, con il motivo negli eventi.
    pub fn auto_stop(&mut self, now: i64) -> Result<(), String> {
        let since = self.quality.counting_since().unwrap_or(now);
        let reason = format!("15 minutes without valid data; since_unix_ns={since}");
        self.close(now, Some(&reason))
    }

    fn close(&mut self, now: i64, auto: Option<&str>) -> Result<(), String> {
        let open = self.quality.invalid().is_some();
        let Some(mut r) = self.recording.take() else {
            return Ok(());
        };
        self.session = Some((r.writer.start_ns(), now));
        self.closed_annotations = std::mem::take(&mut r.annotations);
        let detail = format!("ecg_samples={}; rr_intervals={}", self.samples, self.beats);
        let mut close = || -> io::Result<()> {
            for window in r.accumulator.advance(now) {
                r.writer.window(&window)?;
            }
            // L'ultimo tratto, parziale, senza metriche qualificate.
            if let Some(window) = r.accumulator.partial(now) {
                r.writer.window(&window)?;
            }
            if open {
                r.writer.event(now, "invalid_data_end", "session_closed")?;
            }
            if let Some(reason) = auto {
                r.writer.event(now, "auto_stop", reason)?;
            }
            r.writer.event(now, "recording_stopped", &detail)?;
            r.writer.finish(now, "completed")
        };
        let closed = close();
        if closed.is_ok() {
            // La riga "invalid_data_end" di chiusura resta solo nel file: a video
            // direbbe che il segnale è tornato valido.
            if let Some(reason) = auto {
                self.remember(now, "auto_stop", reason);
            }
            self.remember(now, "recording_stopped", &detail);
            self.completed = Some(r.writer.directory().to_path_buf());
        }
        closed.map_err(|error| {
            let text = format!(
                "Impossibile chiudere i file: {error}. Conserva la cartella della sessione."
            );
            self.error = Some(text.clone());
            self.write_failed(now, r.writer.directory());
            text
        })
    }

    /// La cartella dell'ultima sessione chiusa come completata, una volta sola.
    pub fn take_completed(&mut self) -> Option<PathBuf> {
        self.completed.take()
    }

    pub fn can_start(&self) -> bool {
        self.recording.is_none() && self.connected && self.ecg_ready && self.hr_seen
    }

    /// Fascia collegata, anche se l'ECG non è ancora pronto.
    pub fn is_connected(&self) -> bool {
        self.connected
    }

    pub fn ecg_ready(&self) -> bool {
        self.ecg_ready
    }

    pub fn recording(&self) -> bool {
        self.recording.is_some()
    }

    /// La cartella della sessione in corso.
    pub fn folder(&self) -> Option<&Path> {
        self.recording.as_ref().map(|r| r.writer.directory())
    }

    /// Secondi dall'avvio, se si sta registrando.
    pub fn elapsed_s(&self, now: i64) -> Option<i64> {
        let r = self.recording.as_ref()?;
        Some(((now - r.writer.start_ns()) / SECOND).max(0))
    }

    /// Motivo del tratto non valido in corso, solo in registrazione.
    pub fn signal_problem(&self) -> Option<Reason> {
        self.quality.invalid().filter(|_| self.recording())
    }

    /// Secondi del conteggio verso lo stop automatico, se è in corso.
    pub fn invalid_s(&self, now: i64) -> Option<i64> {
        let since = self.quality.counting_since().filter(|_| self.recording())?;
        Some(((now - since) / SECOND).max(0))
    }

    /// Secondi di segnale buono che non hanno ancora azzerato il conteggio.
    pub fn good_s(&self) -> Option<i64> {
        self.quality
            .good_for()
            .filter(|_| self.recording())
            .map(|ns| (ns / SECOND).max(0))
    }

    pub fn write_failure(&self) -> Option<(i64, &Path)> {
        self.write_failure
            .as_ref()
            .map(|(ns, folder)| (*ns, folder.as_path()))
    }

    /// Ora, nome e dettaglio degli eventi scritti dall'avvio, dal più recente.
    pub fn recent_events(&self) -> impl Iterator<Item = (i64, &str, &str)> {
        self.events
            .iter()
            .map(|(ns, name, detail)| (*ns, name.as_str(), detail.as_str()))
    }

    /// Inizio in ns e durata in secondi della sessione in corso o dell'ultima chiusa.
    pub fn last_session(&self) -> Option<(i64, i64)> {
        self.session
            .map(|(start, end)| (start, ((end - start) / SECOND).max(0)))
    }

    pub fn samples(&self) -> u64 {
        self.samples
    }

    pub fn beats(&self) -> u64 {
        self.beats
    }

    /// Ultimo errore di disco; resta fino al prossimo avvio.
    pub fn failure(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn reset_transport(&mut self) {
        self.connected_at = None;
        self.timeline = EcgTimeline::default();
        self.rr_timeline.reset();
        self.screen = RrScreen::default();
        self.quality.link_reset();
        (self.last_ecg, self.last_hr) = (None, None);
        (self.ecg_ready, self.hr_seen) = (false, false);
        (self.ecg_gap_logged, self.hr_gap_logged) = (false, false);
    }

    fn write(&mut self, now: i64, op: impl FnOnce(&mut Recording) -> io::Result<()>) {
        if let Some(Err(error)) = self.recording.as_mut().map(op) {
            self.disk_failure(now, error);
        }
    }

    fn remember(&mut self, now: i64, name: &str, detail: &str) {
        self.events.push_front((now, name.into(), detail.into()));
        self.events.truncate(RECENT_EVENTS);
    }

    fn event(&mut self, now: i64, name: &str, detail: &str) {
        if self.recording() {
            self.remember(now, name, detail);
        }
        self.write(now, |r| r.writer.event(now, name, detail));
    }

    fn quality_event(&mut self, now: i64, change: Option<Change>) {
        match change {
            Some(Change::Started { reason, since }) => {
                let detail = format!("reason={}; since_unix_ns={since}", reason.as_str());
                self.event(now, "invalid_data_start", &detail);
            }
            Some(Change::Ended { since }) => {
                let detail = format!("since_unix_ns={since}");
                self.event(now, "invalid_data_end", &detail);
            }
            None => {}
        }
    }

    fn clock_row(&mut self, now: i64, wall: i64, uptime: u64) {
        let optional = |v: Option<i64>| v.map(|v| v.to_string()).unwrap_or_default();
        let fields = [
            now.to_string(),
            utc(now),
            wall.to_string(),
            uptime.to_string(),
            optional(self.timeline.previous_sensor()),
            optional(self.timeline.offset_ns()),
            self.segment.to_string(),
        ];
        let fields: Vec<&str> = fields.iter().map(String::as_str).collect();
        self.write(now, |r| r.writer.row(Stream::Clock, now, &fields));
        let drift = wall - now;
        if drift.abs() > 250_000_000 && now - self.last_clock_warning > 60 * SECOND {
            self.last_clock_warning = now;
            let detail = format!("wall-minus-monotonic-anchor-ns={drift}; timeline retained");
            self.event(now, "mac_clock_changed", &detail);
        }
    }

    /// L'evento resta solo in memoria: il disco non si può più scrivere.
    fn write_failed(&mut self, now: i64, folder: &Path) {
        self.write_failure = Some((now, folder.to_path_buf()));
        self.remember(now, "write_error", "");
    }

    fn disk_failure(&mut self, now: i64, error: io::Error) {
        self.error = Some(format!(
            "Registrazione interrotta: {error}. Conserva la cartella della sessione e controlla lo spazio libero sul disco."
        ));
        if let Some(mut r) = self.recording.take() {
            self.session = Some((r.writer.start_ns(), now));
            self.closed_annotations = std::mem::take(&mut r.annotations);
            // Se anche la chiusura fallisce, resta lo stato "recording" su disco.
            let _ = r.writer.finish(now, "write_error");
            self.write_failed(now, r.writer.directory());
        }
    }
}
