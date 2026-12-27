//! Copia di una sessione completata con tutti gli orari spostati di uno scarto costante,
//! come Sources/TimeShift.swift senza il filtro R-R. L'originale non viene toccato; i CSV
//! si leggono a flusso, perché una notte arriva a centinaia di MB.

use crate::session::utc;
use jiff::tz::TimeZone;
use jiff::Timestamp;
use serde_json::Value;
use std::fs::{self, File};
use std::io::{self, BufRead as _, BufReader, BufWriter, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread::JoinHandle;

const BLOCK: usize = 65_536;
const CSV_KINDS: [&str; 6] = ["ecg", "rr", "hr", "hrv", "events", "clock"];
/// Note della sessione: non c'è sempre, e le note istantanee non hanno una fine.
const ANNOTATIONS: &str = "annotations.csv";
const TIME_KEYS: [&str; 3] = ["start_unix_ns", "end_unix_ns", "mac_clock_unix_anchor_ns"];

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

/// Crea accanto a `source` la copia spostata di `offset_ns` e ne restituisce la cartella.
/// Se qualcosa va storto non resta nessuna cartella nuova.
pub fn create_shifted_copy(source: &Path, offset_ns: i64) -> io::Result<PathBuf> {
    if offset_ns == 0 {
        return Err(invalid("Scarto zero: non c'è niente da copiare."));
    }
    let metadata: Value = serde_json::from_slice(&fs::read(source.join("session.json"))?)?;
    if metadata["status"] != "completed" {
        return Err(invalid("La sessione non è completata."));
    }
    let start: i64 = metadata["start_unix_ns"]
        .as_str()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| invalid("session.json senza inizio valido."))?;
    let target = start
        .checked_add(offset_ns)
        .ok_or_else(|| invalid("Scarto fuori dai limiti."))?;
    let target_time = Timestamp::from_nanosecond(target.into())
        .map_err(|_| invalid("Scarto fuori dai limiti."))?;
    let zone = TimeZone::system();
    let base = format!(
        "{}_shifted",
        zone.to_datetime(target_time).strftime("%Y-%m-%d_%H%M%S")
    );
    let parent = source
        .parent()
        .ok_or_else(|| invalid("Cartella non valida."))?;
    let staging = parent.join(format!(".PolarPAP-shift-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&staging)?;

    let finished = write_copy(
        source,
        &staging,
        &metadata,
        offset_ns,
        start,
        target_time,
        &zone,
    )
    .and_then(|()| publish(&staging, parent, &base));
    if finished.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    finished
}

fn write_copy(
    source: &Path,
    staging: &Path,
    metadata: &Value,
    offset_ns: i64,
    start: i64,
    target_time: Timestamp,
    zone: &TimeZone,
) -> io::Result<()> {
    copy_csv_files(source, staging, offset_ns)?;
    let mut adjusted = shift_times(metadata, offset_ns)?;
    let old_zone = metadata.get("time_zone").and_then(Value::as_str);
    adjusted["time_shift_applied"] = true.into();
    adjusted["time_shift_tool_version"] = "0.1.4".into();
    adjusted["time_shift_source_start_unix_ns"] = start.to_string().into();
    adjusted["time_shift_target_start_unix_ns"] = target_time.as_nanosecond().to_string().into();
    adjusted["time_shift_offset_ns"] = offset_ns.to_string().into();
    adjusted["time_shift_created_at_unix_ns"] = crate::system::wall_ns().to_string().into();
    if let Some(old_zone) = old_zone {
        adjusted["time_shift_source_time_zone"] = old_zone.into();
    }
    adjusted["time_zone"] = zone.iana_name().unwrap_or("Etc/Unknown").into();
    adjusted["utc_offset_at_start_s"] = zone.to_offset(target_time).seconds().into();
    let mut file = File::create(staging.join("session.json"))?;
    file.write_all(&serde_json::to_vec_pretty(&adjusted)?)?;
    file.sync_all()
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

fn copy_csv_files(source: &Path, destination: &Path, offset_ns: i64) -> io::Result<()> {
    let mut names = Vec::new();
    for entry in fs::read_dir(source)? {
        let name = entry?.file_name();
        let Some(text) = name.to_str().filter(|n| !n.starts_with('.')) else {
            continue;
        };
        let Some((stem, extension)) = text.rsplit_once('.') else {
            continue;
        };
        let kind: Vec<&str> = stem.split('_').filter(|p| !p.is_empty()).skip(1).collect();
        if extension.eq_ignore_ascii_case("csv") && CSV_KINDS.contains(&kind.join("_").as_str()) {
            names.push(name);
        }
    }
    if names.is_empty() {
        return Err(invalid("Nessun file CSV di PolarPAP nella cartella."));
    }
    if source.join(ANNOTATIONS).try_exists()? {
        names.push(ANNOTATIONS.into());
    }
    names.sort();
    for name in names {
        copy_csv(&source.join(&name), &destination.join(&name), offset_ns)?;
    }
    Ok(())
}

/// Stessa lettura di TimeShift.swift: virgolette raddoppiate, a capo CR, LF o CRLF.
fn copy_csv(source: &Path, destination: &Path, offset_ns: i64) -> io::Result<()> {
    let name = source.file_name().unwrap_or_default().to_string_lossy();
    let mut input = BufReader::with_capacity(BLOCK, File::open(source)?);
    let mut table = Table {
        output: BufWriter::with_capacity(BLOCK, File::create_new(destination)?),
        header: Vec::new(),
        offset_ns,
        name: &name,
    };
    let (mut field, mut row) = (Vec::new(), Vec::new());
    let (mut quoted, mut quote_seen, mut after_quote, mut skip_lf) = (false, false, false, false);
    loop {
        let chunk = input.fill_buf()?;
        if chunk.is_empty() {
            break;
        }
        for &byte in chunk {
            if std::mem::take(&mut skip_lf) && byte == b'\n' {
                continue;
            }
            if quoted {
                if quote_seen {
                    quote_seen = false;
                    if byte == b'"' {
                        field.push(byte);
                        continue;
                    }
                    (quoted, after_quote) = (false, true);
                } else {
                    match byte {
                        b'"' => quote_seen = true,
                        _ => field.push(byte),
                    }
                    continue;
                }
            }
            if after_quote && !matches!(byte, b',' | b'\n' | b'\r') {
                return Err(invalid(format!("Testo dopo le virgolette in {name}.")));
            }
            match byte {
                b'"' => {
                    if !field.is_empty() || after_quote {
                        return Err(invalid(format!("Virgolette fuori posto in {name}.")));
                    }
                    quoted = true;
                }
                b',' => row.push(std::mem::take(&mut field)),
                b'\n' | b'\r' => {
                    row.push(std::mem::take(&mut field));
                    table.row(&mut row)?;
                    skip_lf = byte == b'\r';
                }
                _ => field.push(byte),
            }
            after_quote = false;
        }
        let length = chunk.len();
        input.consume(length);
    }
    if quoted && !quote_seen {
        return Err(invalid(format!("Virgolette non chiuse in {name}.")));
    }
    // Ultima riga senza a capo, oppure file vuoto (che non ha intestazione).
    if !field.is_empty() || !row.is_empty() || table.header.is_empty() {
        row.push(field);
        table.row(&mut row)?;
    }
    table.output.into_inner()?.sync_all()
}

/// Un CSV in scrittura: la prima riga ricevuta è l'intestazione.
struct Table<'a> {
    output: BufWriter<File>,
    header: Vec<String>,
    offset_ns: i64,
    name: &'a str,
}

impl Table<'_> {
    fn row(&mut self, row: &mut Vec<Vec<u8>>) -> io::Result<()> {
        let name = self.name;
        let mut fields = row
            .drain(..)
            .map(String::from_utf8)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| invalid(format!("Testo non UTF-8 in {name}.")))?;
        if self.header.is_empty() {
            if !fields.iter().any(|h| h.ends_with("_unix_ns")) {
                return Err(invalid(format!("Nessuna colonna di orari in {name}.")));
            }
            self.header.clone_from(&fields);
        } else {
            self.shift(&mut fields)?;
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
                    reason: failure_reason(error, source.join(ANNOTATIONS).exists()),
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
        "Spazio su disco insufficiente per la copia: liberalo e creala con PolarPAP.".into()
    } else {
        error.to_string()
    }
}

/// Il motivo in elenco: se rimanda a PolarPAP, avvisa di ciò che la sua copia non ha.
fn failure_reason(error: &io::Error, annotated: bool) -> String {
    let mut reason = message(error);
    if annotated && error.kind() == io::ErrorKind::StorageFull {
        reason.push_str(" La copia fatta con PolarPAP non contiene le annotazioni.");
    }
    reason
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
            "Spazio su disco insufficiente per la copia: liberalo e creala con PolarPAP."
        );
        assert_eq!(message(&invalid("altro motivo")), "altro motivo");
        assert_eq!(
            failure_reason(&full, true),
            "Spazio su disco insufficiente per la copia: liberalo e creala con PolarPAP. La copia fatta con PolarPAP non contiene le annotazioni."
        );
        assert_eq!(failure_reason(&full, false), message(&full));
        assert_eq!(
            failure_reason(&invalid("altro motivo"), true),
            "altro motivo"
        );
    }
}
