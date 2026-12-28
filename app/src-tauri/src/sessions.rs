//! Elenco delle sessioni registrate. Per restare rapido legge solo `session.json`,
//! i file eventi e l'intestazione degli altri CSV. Nessun file viene scritto.

use crate::csv;
use crate::session::{Stream, ANNOTATIONS_HEADER, STREAMS};
use crate::source::{open_zip, zip_error, Source};
use jiff::tz::{Offset, TimeZone};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, BufRead, Read as _};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Completed,
    Interrupted,
    WriteError,
    Recording,
    Unreadable,
}

/// Tratti da `disconnected` a `connected`.
#[derive(Clone, Debug, PartialEq)]
pub struct Interruptions {
    pub count: usize,
    /// `None` se non si può sapere: sessione finita scollegata senza una fine, o
    /// eventi illeggibili.
    pub total_ns: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct Summary {
    pub source: Source,
    pub name: String,
    pub start_ns: Option<i64>,
    pub end_ns: Option<i64>,
    pub state: State,
    pub device: String,
    pub zone: TimeZone,
    pub interruptions: Interruptions,
    pub auto_stop_ns: Option<i64>,
    pub unreadable: Vec<String>,
}

const MAX_SESSION_JSON: usize = 1024 * 1024;

pub fn is_zip(path: &Path) -> bool {
    !path.is_dir()
        && path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

/// Le sessioni di `path` (una sessione, una cartella che ne contiene o un file `.zip`),
/// dalla più recente. `recording` è la cartella della registrazione in corso.
pub fn scan(path: &Path, recording: Option<&Path>) -> io::Result<Vec<Summary>> {
    if is_zip(path) {
        return scan_zip(path);
    }
    let mut folders = Vec::new();
    if path.join("session.json").is_file() {
        folders.push(path.to_path_buf());
    } else {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            // Le cartelle nascoste comprendono le copie con scarto non ancora finite.
            let hidden = entry.file_name().to_string_lossy().starts_with('.');
            if !hidden && entry.path().join("session.json").is_file() {
                folders.push(entry.path());
            }
        }
    }
    let recording = recording.and_then(|p| p.canonicalize().ok());
    let mut list: Vec<Summary> = folders
        .into_iter()
        .map(|folder| {
            let live = recording.is_some() && folder.canonicalize().ok() == recording;
            let name = folder.file_name().unwrap_or_default().to_string_lossy();
            let name = name.into_owned();
            let source = Source::Folder(folder);
            summary(source.clone(), name.clone(), live).unwrap_or_else(|_| unreadable(source, name))
        })
        .collect();
    sort_summaries(&mut list);
    Ok(list)
}

fn scan_zip(archive: &Path) -> io::Result<Vec<Summary>> {
    let mut zip = open_zip(archive)?;
    let mut prefixes = BTreeSet::new();
    for i in 0..zip.len() {
        let file = zip.by_index_raw(i).map_err(zip_error)?;
        let encrypted = file.encrypted();
        let entry = file.name().map_err(zip_error)?;
        if entry
            .split('/')
            .any(|part| part == "__MACOSX" || part.starts_with('.'))
        {
            continue;
        }
        if encrypted {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "L'archivio ZIP è protetto da password.",
            ));
        }
        if entry == "session.json" {
            prefixes.insert(String::new());
        } else if let Some(dir) = entry.strip_suffix("/session.json") {
            prefixes.insert(format!("{dir}/"));
        }
    }
    drop(zip);
    let archive_buf = archive.to_path_buf();
    let archive_name = archive
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut list: Vec<Summary> = prefixes
        .into_iter()
        .map(|prefix| {
            let name = prefix
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| archive_name.clone());
            let source = Source::Zip {
                archive: archive_buf.clone(),
                prefix,
            };
            summary(source.clone(), name.clone(), false)
                .unwrap_or_else(|_| unreadable(source, name))
        })
        .collect();
    sort_summaries(&mut list);
    Ok(list)
}

fn sort_summaries(list: &mut [Summary]) {
    list.sort_by(|a, b| {
        b.start_ns
            .cmp(&a.start_ns)
            .then_with(|| a.name.cmp(&b.name))
    });
}

fn unreadable(source: Source, name: String) -> Summary {
    Summary {
        source,
        name,
        start_ns: None,
        end_ns: None,
        state: State::Unreadable,
        device: String::new(),
        zone: TimeZone::UTC,
        interruptions: Interruptions {
            count: 0,
            total_ns: None,
        },
        auto_stop_ns: None,
        unreadable: vec!["session.json".into()],
    }
}

fn invalid() -> io::Error {
    io::Error::from(io::ErrorKind::InvalidData)
}

/// Errore se la sessione non si può aprire.
fn summary(source: Source, name: String, live: bool) -> io::Result<Summary> {
    let mut json = Vec::new();
    source.read("session.json", &mut |input| {
        input
            .take((MAX_SESSION_JSON + 1) as u64)
            .read_to_end(&mut json)
            .map(drop)
    })?;
    if json.len() > MAX_SESSION_JSON {
        return Err(invalid());
    }
    let json: Value = serde_json::from_slice(&json)?;
    if json["schema_version"] != 1 {
        return Err(invalid());
    }
    let time = |key: &str| json[key].as_str().and_then(|s| s.parse::<i64>().ok());
    let state = match json["status"].as_str() {
        Some("completed") => State::Completed,
        Some("write_error") => State::WriteError,
        Some("recording") if live => State::Recording,
        Some("recording") => State::Interrupted,
        _ => return Err(invalid()),
    };
    let mut summary = Summary {
        start_ns: Some(time("start_unix_ns").ok_or_else(invalid)?),
        end_ns: time("end_unix_ns"),
        state,
        device: json["device_name"].as_str().unwrap_or_default().into(),
        zone: zone(&json),
        unreadable: Vec::new(),
        ..unreadable(source, name)
    };

    let mut open = None;
    let mut total = 0_i64;
    let mut events_lost = false;
    let names = summary.source.names()?;
    // Il registratore crea gli eventi di ogni ora: senza, le interruzioni non si conoscono.
    // Fa eccezione l'ultima ora di una sessione interrotta, dopo la prima.
    let found: BTreeSet<_> = names.iter().filter_map(|n| stream(n)).collect();
    let last = found.iter().map(|&(hour, _)| hour).max().unwrap_or(0);
    let hours: BTreeSet<_> = found.iter().map(|&(hour, _)| hour).chain([0]).collect();
    for hour in hours {
        let excused = state == State::Interrupted && hour == last && hour != 0;
        if !excused && !found.contains(&(hour, Stream::Events as usize)) {
            events_lost = true;
            summary.unreadable.push(format!("{hour:03}_events.csv"));
        }
    }
    for file in names {
        let Some(header) = header(&file) else {
            continue;
        };
        let events = header == STREAMS[Stream::Events as usize].1;
        let read = if events {
            read_events(&summary.source, &file, &mut |ns, event, _| match event {
                "disconnected" if open.is_none() => {
                    open = Some(ns);
                    summary.interruptions.count += 1;
                }
                "connected" => {
                    if let Some(from) = open.take() {
                        total = total.saturating_add(ns.saturating_sub(from));
                    }
                }
                "auto_stop" => summary.auto_stop_ns = Some(ns),
                _ => {}
            })
        } else {
            check_header(&summary.source, &file, header)
        };
        if read.is_err() {
            events_lost |= events;
            summary.unreadable.push(file);
        }
    }
    let total = match (open, summary.end_ns) {
        (None, _) => Some(total),
        (Some(from), Some(end)) => Some(total.saturating_add(end.saturating_sub(from))),
        (Some(_), None) => None,
    };
    summary.interruptions.total_ns = total.filter(|_| !events_lost);
    Ok(summary)
}

/// Il nome del fuso, se vale; altrimenti lo scarto all'inizio.
fn zone(json: &Value) -> TimeZone {
    let named = json["time_zone"]
        .as_str()
        .and_then(|name| TimeZone::get(name).ok())
        .filter(|zone| !zone.is_unknown());
    named.unwrap_or_else(|| {
        let seconds = json["utc_offset_at_start_s"].as_i64();
        let offset = seconds
            .and_then(|s| i32::try_from(s).ok())
            .and_then(|s| Offset::from_seconds(s).ok());
        TimeZone::fixed(offset.unwrap_or(Offset::UTC))
    })
}

/// L'intestazione attesa per `annotations.csv` o `NNN_tipo.csv`; `None` per gli altri file.
fn header(file: &str) -> Option<&'static str> {
    if file == "annotations.csv" {
        return Some(ANNOTATIONS_HEADER);
    }
    let (hour, kind) = file.strip_suffix(".csv")?.split_once('_')?;
    let hour_ok = !hour.is_empty() && hour.bytes().all(|b| b.is_ascii_digit());
    let stream = STREAMS.iter().find(|(name, _)| *name == kind)?;
    hour_ok.then_some(stream.1)
}

/// Ora e tipo (posizione in `STREAMS`) di `NNN_tipo.csv`.
pub(crate) fn stream(file: &str) -> Option<(u64, usize)> {
    let (hour, kind) = file.strip_suffix(".csv")?.split_once('_')?;
    let kind = STREAMS.iter().position(|(name, _)| *name == kind)?;
    Some((hour.parse().ok()?, kind))
}

fn check_header(source: &Source, file: &str, header: &str) -> io::Result<()> {
    source.read(file, &mut |input| {
        let mut line = Vec::new();
        // Un file rovinato senza a capo non va letto per intero.
        let limit = header.len() as u64 + 2;
        input.take(limit).read_until(b'\n', &mut line)?;
        if line.trim_ascii_end() != header.as_bytes() {
            return Err(invalid());
        }
        Ok(())
    })
}

/// Passa a `row` ora, nome e dettaglio di ogni evento.
pub(crate) fn read_events(
    source: &Source,
    file: &str,
    row: &mut dyn FnMut(i64, &str, &str),
) -> io::Result<()> {
    let columns = ["timestamp_unix_ns", "event", "detail"];
    source.read(file, &mut |input| {
        csv::table(input, file, &columns, &mut |fields| {
            row(
                fields[0].parse().map_err(|_| invalid())?,
                fields[1],
                fields[2],
            );
            Ok(())
        })
        .map(drop)
    })
}
