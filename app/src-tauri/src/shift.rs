//! Copia di una sessione completata con tutti gli orari spostati di uno scarto costante,
//! come Sources/TimeShift.swift, con il suo filtro facoltativo degli R-R che tornano
//! indietro. L'originale non viene toccato; i CSV si leggono a flusso, perché una notte
//! arriva a centinaia di MB.

use crate::session::utc;
use jiff::tz::TimeZone;
use jiff::Timestamp;
use serde::Serialize;
use serde_json::Value;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread::JoinHandle;

pub(crate) const BLOCK: usize = 65_536;
const CSV_KINDS: [&str; 6] = ["ecg", "rr", "hr", "hrv", "events", "clock"];
/// Note della sessione: non c'è sempre, e le note istantanee non hanno una fine.
const ANNOTATIONS: &str = "annotations.csv";
/// Le anomalie scartate: senza, nella copia ricomparirebbero. Non c'è sempre.
const ANOMALIES: &str = "anomalies.csv";
const TIME_KEYS: [&str; 3] = ["start_unix_ns", "end_unix_ns", "mac_clock_unix_anchor_ns"];

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

/// Una copia riuscita.
#[derive(Clone, Debug)]
pub struct Created {
    pub folder: PathBuf,
    /// Righe R-R escluse dal filtro; zero senza filtro.
    pub dropped_rr: u64,
}

/// La copia senza filtro, quella dello stop della registrazione.
pub fn create_shifted_copy(source: &Path, offset_ns: i64) -> io::Result<PathBuf> {
    create_copy(source, offset_ns, false, &|_, _| {}).map(|made| made.folder)
}

/// Il nome, senza l'eventuale `-2`, di una copia che inizia a `start`.
pub(crate) fn folder_name(zone: &TimeZone, start: Timestamp) -> String {
    format!(
        "{}_shifted",
        zone.to_datetime(start).strftime("%Y-%m-%d_%H%M%S")
    )
}

/// Crea accanto a `source` la copia spostata di `offset_ns`. Con `drop_backward_rr` nei
/// soli `*_rr.csv` si scarta ogni riga con orario minore dell'ultimo accettato, e lo
/// scarto può essere zero. `progress` riceve i byte dei CSV letti e il totale.
/// Se qualcosa va storto non resta nessuna cartella nuova.
pub fn create_copy(
    source: &Path,
    offset_ns: i64,
    drop_backward_rr: bool,
    progress: &dyn Fn(u64, u64),
) -> io::Result<Created> {
    if offset_ns == 0 && !drop_backward_rr {
        return Err(invalid("Scarto zero: non c'è niente da copiare."));
    }
    let metadata: Value = serde_json::from_slice(&fs::read(source.join("session.json"))?)?;
    if metadata["status"] != "completed" {
        return Err(invalid("La sessione non è completata."));
    }
    let (start, target_time) = target(&metadata, offset_ns)?;
    let zone = TimeZone::system();
    let base = folder_name(&zone, target_time);
    let parent = source
        .parent()
        .ok_or_else(|| invalid("Cartella non valida."))?;
    let staging = parent.join(format!(".PolarPAP-shift-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&staging)?;

    let mut filter = drop_backward_rr.then(RrFilter::default);
    let finished = copy_csv_files(source, &staging, offset_ns, filter.as_mut(), progress)
        .and_then(|()| {
            let dropped = filter.as_ref().map(|f| f.dropped);
            let adjusted =
                adjusted_metadata(&metadata, offset_ns, dropped, (start, target_time), &zone)?;
            let mut file = File::create(staging.join("session.json"))?;
            file.write_all(&serde_json::to_vec_pretty(&adjusted)?)?;
            file.sync_all()
        })
        .and_then(|()| publish(&staging, parent, &base));
    if finished.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    finished.map(|folder| Created {
        folder,
        dropped_rr: filter.map_or(0, |f| f.dropped),
    })
}

/// L'inizio scritto in `session.json` e quello spostato di `offset_ns`.
pub(crate) fn target(metadata: &Value, offset_ns: i64) -> io::Result<(i64, Timestamp)> {
    let start: i64 = metadata["start_unix_ns"]
        .as_str()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| invalid("session.json senza inizio valido."))?;
    let target = start
        .checked_add(offset_ns)
        .ok_or_else(|| invalid("Scarto fuori dai limiti."))?;
    let target_time = Timestamp::from_nanosecond(target.into())
        .map_err(|_| invalid("Scarto fuori dai limiti."))?;
    Ok((start, target_time))
}

/// `session.json` di una copia: orari spostati e, con il filtro (`dropped`), le righe escluse.
pub(crate) fn adjusted_metadata(
    metadata: &Value,
    offset_ns: i64,
    dropped: Option<u64>,
    (start, target_time): (i64, Timestamp),
    zone: &TimeZone,
) -> io::Result<Value> {
    let mut adjusted = shift_times(metadata, offset_ns)?;
    if let Some(dropped) = dropped {
        adjusted["rr_timestamp_filter"] = serde_json::json!({
            "method": "drop_before_last_accepted_v1",
            "dropped_rows": dropped,
            "hrv_source": "original_unfiltered_rr",
            "original_files_preserved": true,
        });
    }
    // A scarto zero la copia solo filtrata non è una copia spostata.
    if offset_ns != 0 {
        mark_shifted(&mut adjusted, metadata, offset_ns, start, target_time, zone);
    }
    Ok(adjusted)
}

fn mark_shifted(
    adjusted: &mut Value,
    metadata: &Value,
    offset_ns: i64,
    start: i64,
    target_time: Timestamp,
    zone: &TimeZone,
) {
    adjusted["time_shift_applied"] = true.into();
    adjusted["time_shift_tool_version"] = "0.1.4".into();
    adjusted["time_shift_source_start_unix_ns"] = start.to_string().into();
    adjusted["time_shift_target_start_unix_ns"] = target_time.as_nanosecond().to_string().into();
    adjusted["time_shift_offset_ns"] = offset_ns.to_string().into();
    adjusted["time_shift_created_at_unix_ns"] = crate::system::wall_ns().to_string().into();
    if let Some(old_zone) = metadata.get("time_zone").and_then(Value::as_str) {
        adjusted["time_shift_source_time_zone"] = old_zone.into();
    }
    adjusted["time_zone"] = zone.iana_name().unwrap_or("Etc/Unknown").into();
    adjusted["utc_offset_at_start_s"] = zone.to_offset(target_time).seconds().into();
}

/// Stato del filtro R-R, che vale attraverso i file in ordine di nome.
#[derive(Default)]
pub(crate) struct RrFilter {
    last: Option<i64>,
    pub(crate) dropped: u64,
}

impl RrFilter {
    fn accepts(&mut self, time: i64) -> bool {
        if self.last.is_some_and(|last| time < last) {
            self.dropped += 1;
            return false;
        }
        self.last = Some(time);
        true
    }
}

/// Dà alla cartella finita il primo nome libero: `base`, poi `base-2`, `base-3`.
fn publish(staging: &Path, parent: &Path, base: &str) -> io::Result<PathBuf> {
    let mut destination = parent.join(base);
    let mut number = 2;
    while destination.exists() {
        destination = parent.join(format!("{base}-{number}"));
        number += 1;
    }
    fs::rename(staging, &destination)?;
    Ok(destination)
}

/// Il tipo di `NNN_tipo.csv`, come lo ricava TimeShift.swift.
pub(crate) fn csv_kind(name: &str) -> Option<String> {
    let (stem, extension) = name.rsplit_once('.')?;
    let kind: Vec<&str> = stem.split('_').filter(|p| !p.is_empty()).skip(1).collect();
    extension
        .eq_ignore_ascii_case("csv")
        .then(|| kind.join("_"))
}

fn copy_csv_files(
    source: &Path,
    destination: &Path,
    offset_ns: i64,
    mut filter: Option<&mut RrFilter>,
    progress: &dyn Fn(u64, u64),
) -> io::Result<()> {
    let mut names = Vec::new();
    for entry in fs::read_dir(source)? {
        let name = entry?.file_name();
        let Some(text) = name.to_str().filter(|n| !n.starts_with('.')) else {
            continue;
        };
        if csv_kind(text).is_some_and(|kind| CSV_KINDS.contains(&kind.as_str())) {
            names.push(name);
        }
    }
    if names.is_empty() {
        return Err(invalid("Nessun file CSV di PolarPAP nella cartella."));
    }
    for name in [ANNOTATIONS, ANOMALIES] {
        if source.join(name).try_exists()? {
            names.push(name.into());
        }
    }
    names.sort();
    let mut total = 0;
    for name in &names {
        total += fs::metadata(source.join(name))?.len();
    }
    let mut done = 0;
    for name in names {
        let kind = name.to_str().and_then(csv_kind);
        let filter = filter
            .as_deref_mut()
            .filter(|_| kind.as_deref() == Some("rr"));
        let mut count = |bytes: usize| {
            done += bytes as u64;
            progress(done, total);
            Ok(())
        };
        let from = source.join(&name);
        let file = File::create_new(destination.join(&name))?;
        let mut output = BufWriter::with_capacity(BLOCK, file);
        copy_csv(&from, &mut output, offset_ns, filter, &mut count)?;
        output.into_inner()?.sync_all()?;
    }
    Ok(())
}

/// Un file che dice quanti byte ha letto; un errore di chi conta ferma la lettura.
pub(crate) struct Counted<'a>(
    pub(crate) File,
    pub(crate) &'a mut dyn FnMut(usize) -> io::Result<()>,
);

impl Read for Counted<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let length = self.0.read(buffer)?;
        (self.1)(length)?;
        Ok(length)
    }
}

pub(crate) fn copy_csv(
    source: &Path,
    output: &mut dyn io::Write,
    offset_ns: i64,
    filter: Option<&mut RrFilter>,
    count: &mut dyn FnMut(usize) -> io::Result<()>,
) -> io::Result<()> {
    let name = source.file_name().unwrap_or_default().to_string_lossy();
    let mut input = BufReader::with_capacity(BLOCK, Counted(File::open(source)?, count));
    let mut table = Table {
        filter,
        output,
        header: Vec::new(),
        offset_ns,
        name: &name,
    };
    crate::csv::read(&mut input, &name, &mut |row| table.row(row))
}

/// Un CSV in scrittura: la prima riga ricevuta è l'intestazione.
struct Table<'a> {
    output: &'a mut dyn io::Write,
    header: Vec<String>,
    offset_ns: i64,
    filter: Option<&'a mut RrFilter>,
    name: &'a str,
}

impl Table<'_> {
    fn row(&mut self, mut fields: Vec<String>) -> io::Result<()> {
        let name = self.name;
        if self.header.is_empty() {
            if !fields.iter().any(|h| h.ends_with("_unix_ns")) {
                return Err(invalid(format!("Nessuna colonna di orari in {name}.")));
            }
            self.header.clone_from(&fields);
        } else {
            self.shift(&mut fields)?;
            if let Some(filter) = self.filter.as_deref_mut() {
                let time = self
                    .header
                    .iter()
                    .position(|h| h == "timestamp_unix_ns")
                    .and_then(|i| fields[i].parse().ok())
                    .ok_or_else(|| invalid(format!("Orario R-R non valido in {name}.")))?;
                if !filter.accepts(time) {
                    return Ok(());
                }
            }
        }
        for (i, field) in fields.iter().enumerate() {
            if i > 0 {
                self.output.write_all(b",")?;
            }
            if field.contains([',', '"', '\n', '\r']) {
                write!(self.output, "\"{}\"", field.replace('"', "\"\""))?;
            } else {
                self.output.write_all(field.as_bytes())?;
            }
        }
        self.output.write_all(b"\n")
    }

    fn shift(&self, fields: &mut [String]) -> io::Result<()> {
        let name = self.name;
        if fields.len() != self.header.len() {
            return Err(invalid(format!(
                "Riga con campi in numero errato in {name}."
            )));
        }
        for (field, header) in fields.iter_mut().zip(&self.header) {
            let open_end = name == ANNOTATIONS && header == "end_unix_ns" && field.is_empty();
            if header.ends_with("_unix_ns") && !open_end {
                *field = field
                    .parse::<i64>()
                    .ok()
                    .and_then(|v| v.checked_add(self.offset_ns))
                    .ok_or_else(|| invalid(format!("Orario non valido in {name}.")))?
                    .to_string();
            }
        }
        // Le date leggibili si ricalcolano dagli orari già spostati.
        for (i, header) in self.header.iter().enumerate() {
            let Some(base) = header.strip_suffix("_utc") else {
                continue;
            };
            let time = self
                .header
                .iter()
                .position(|h| h.strip_suffix("_unix_ns") == Some(base))
                .and_then(|j| fields[j].parse().ok())
                .ok_or_else(|| invalid(format!("Data senza orario in {name}.")))?;
            fields[i] = utc(time);
        }
        Ok(())
    }
}

/// Sposta gli orari di `session.json`, a qualunque profondità.
fn shift_times(value: &Value, offset_ns: i64) -> io::Result<Value> {
    Ok(match value {
        Value::Object(object) => {
            let mut changed = serde_json::Map::new();
            for (key, child) in object {
                let time = child
                    .as_str()
                    .filter(|_| TIME_KEYS.contains(&key.as_str()))
                    .and_then(|s| s.parse::<i64>().ok());
                let child = match time {
                    Some(ns) => ns
                        .checked_add(offset_ns)
                        .ok_or_else(|| invalid("Orario fuori dai limiti in session.json."))?
                        .to_string()
                        .into(),
                    None => shift_times(child, offset_ns)?,
                };
                changed.insert(key.clone(), child);
            }
            Value::Object(changed)
        }
        Value::Array(values) => values
            .iter()
            .map(|v| shift_times(v, offset_ns))
            .collect::<io::Result<Vec<_>>>()?
            .into(),
        other => other.clone(),
    })
}

/// Esito dell'ultima copia avviata.
#[derive(Debug, PartialEq)]
pub enum CopyState {
    None,
    Running,
    Done(PathBuf),
    Failed(String),
}

/// Le copie in corso, ognuna in un thread con la sessione e lo scarto ricevuti all'avvio.
#[derive(Default)]
pub struct Copies {
    running: Mutex<Running>,
    /// Tenuto durante l'attesa: anche una seconda attesa aspetta le copie in corso.
    joining: Mutex<()>,
    failures: Arc<Mutex<Vec<CopyFailure>>>,
}

/// La copia chiesta dall'area Shift: sta a parte da quelle dello stop.
struct Manual {
    number: u64,
    source: PathBuf,
    filtered: bool,
    percent: AtomicU8,
    result: OnceLock<io::Result<Created>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ManualState {
    InCorso,
    Creata,
    Fallita,
}

/// L'ultima copia chiesta dall'area Shift, come la mostra la pagina.
#[derive(Clone, Debug, Serialize)]
pub struct Progress {
    /// Cambia a ogni copia.
    pub numero: u64,
    /// La cartella di partenza, come `Anteprima::chiave`.
    pub chiave: String,
    pub stato: ManualState,
    pub percentuale: u8,
    /// Il nome della cartella creata.
    pub cartella: Option<String>,
    /// Solo con il filtro R-R.
    pub rr_esclusi: Option<u64>,
    pub motivo: Option<String>,
}

/// Una copia non riuscita, con il nome della cartella di partenza.
#[derive(Clone, Debug, PartialEq)]
pub struct CopyFailure {
    pub session: String,
    pub reason: String,
}

#[derive(Default)]
struct Running {
    threads: Vec<JoinHandle<()>>,
    last: Option<Arc<OnceLock<io::Result<PathBuf>>>>,
    manual: Option<Arc<Manual>>,
}

impl Copies {
    fn lock(&self) -> MutexGuard<'_, Running> {
        self.running.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Con scarto zero non nasce nessuna copia.
    pub fn start(&self, source: PathBuf, offset_ns: i64) {
        if offset_ns == 0 {
            return;
        }
        let result = Arc::new(OnceLock::new());
        let slot = result.clone();
        let failures = self.failures.clone();
        let thread = std::thread::spawn(move || {
            let copy = create_shifted_copy(&source, offset_ns);
            // Prima l'elenco, poi l'esito: chi vede "fallita" la trova già elencata.
            if let Err(error) = &copy {
                let session = source.file_name().unwrap_or_default();
                let mut failures = failures.lock().unwrap_or_else(|e| e.into_inner());
                failures.push(CopyFailure {
                    session: session.to_string_lossy().into_owned(),
                    reason: message(error),
                });
            }
            let _ = slot.set(copy);
        });
        let mut running = self.lock();
        running.threads.push(thread);
        running.last = Some(result);
    }

    pub fn state(&self) -> CopyState {
        match self.lock().last.as_ref().map(|result| result.get()) {
            None => CopyState::None,
            Some(None) => CopyState::Running,
            Some(Some(Ok(folder))) => CopyState::Done(folder.clone()),
            Some(Some(Err(error))) => CopyState::Failed(message(error)),
        }
    }

    /// Avvia la copia dell'area Shift; `false` se ne è già in corso una.
    pub fn start_manual(&self, source: PathBuf, offset_ns: i64, drop_backward_rr: bool) -> bool {
        let mut running = self.lock();
        let previous = running.manual.as_ref();
        if previous.is_some_and(|m| m.result.get().is_none()) {
            return false;
        }
        let manual = Arc::new(Manual {
            number: previous.map_or(1, |m| m.number + 1),
            source,
            filtered: drop_backward_rr,
            percent: AtomicU8::new(0),
            result: OnceLock::new(),
        });
        let job = manual.clone();
        running.threads.push(std::thread::spawn(move || {
            let made = create_copy(&job.source, offset_ns, job.filtered, &|done, total| {
                let percent = done.saturating_mul(100) / total.max(1);
                job.percent.store(percent.min(100) as u8, Ordering::Relaxed);
            });
            let _ = job.result.set(made);
        }));
        running.manual = Some(manual);
        true
    }

    pub fn manual(&self) -> Option<Progress> {
        let manual = self.lock().manual.clone()?;
        let mut progress = Progress {
            numero: manual.number,
            chiave: manual.source.display().to_string(),
            stato: ManualState::InCorso,
            percentuale: manual.percent.load(Ordering::Relaxed),
            cartella: None,
            rr_esclusi: None,
            motivo: None,
        };
        match manual.result.get() {
            None => {}
            Some(Ok(made)) => {
                progress.stato = ManualState::Creata;
                let name = made.folder.file_name().unwrap_or_default();
                progress.cartella = Some(name.to_string_lossy().into_owned());
                progress.rr_esclusi = manual.filtered.then_some(made.dropped_rr);
            }
            Some(Err(error)) => {
                progress.stato = ManualState::Fallita;
                progress.motivo = Some(manual_reason(error));
            }
        }
        Some(progress)
    }

    /// Aggiunge la copia dell'area Shift, se è fallita, a `failures`.
    pub fn report_manual_failure(&self) {
        let manual = self.lock().manual.clone();
        let (Some(manual), Some(reason)) = (manual, self.manual().and_then(|p| p.motivo)) else {
            return;
        };
        let session = manual.source.file_name().unwrap_or_default();
        let mut failures = self.failures.lock().unwrap_or_else(|e| e.into_inner());
        failures.push(CopyFailure {
            session: session.to_string_lossy().into_owned(),
            reason,
        });
    }

    /// La cartella creata dall'ultima copia dell'area Shift.
    pub fn manual_folder(&self) -> Option<PathBuf> {
        let manual = self.lock().manual.clone()?;
        let made = manual.result.get()?.as_ref().ok()?;
        Some(made.folder.clone())
    }

    /// Tutte le copie non riuscite dall'avvio dell'app.
    pub fn failures(&self) -> Vec<CopyFailure> {
        let failures = self.failures.lock().unwrap_or_else(|e| e.into_inner());
        failures.clone()
    }

    /// Torna quando tutte le copie avviate sono finite.
    pub fn wait(&self) {
        let _joining = self.joining.lock().unwrap_or_else(|e| e.into_inner());
        let threads = std::mem::take(&mut self.lock().threads);
        for thread in threads {
            let _ = thread.join();
        }
    }
}

/// Il testo a video di una copia fallita.
fn message(error: &io::Error) -> String {
    if error.kind() == io::ErrorKind::StorageFull {
        "Spazio su disco insufficiente per la copia: liberalo e creala dall'area Shift.".into()
    } else {
        error.to_string()
    }
}

/// Il motivo a video di una copia dell'area Shift: quelli scritti qui sono già in
/// italiano, quelli del sistema no.
fn manual_reason(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::StorageFull => {
            "Spazio su disco insufficiente per la copia: liberalo e riprova.".into()
        }
        io::ErrorKind::PermissionDenied => {
            "Permesso negato: controlla di poter leggere la sessione e scrivere accanto a essa."
                .into()
        }
        _ if error.raw_os_error().is_some() => {
            "Errore di sistema durante la copia: controlla il disco e la cartella, poi riprova."
                .into()
        }
        _ => error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disco_pieno_in_italiano() {
        // ENOSPC, come lo restituisce il sistema.
        #[cfg(unix)]
        let full = io::Error::from_raw_os_error(libc::ENOSPC);
        #[cfg(not(unix))]
        let full = io::Error::from(io::ErrorKind::StorageFull);
        assert_eq!(
            message(&full),
            "Spazio su disco insufficiente per la copia: liberalo e creala dall'area Shift."
        );
        assert_eq!(message(&invalid("altro motivo")), "altro motivo");
    }
}
