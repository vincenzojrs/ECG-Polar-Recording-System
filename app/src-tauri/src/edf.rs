//! Esportazione EDF+C di ECG e annotazioni. La sessione si legge soltanto.

use crate::night::{Night, Note, Point};
use crate::sessions::{State, Summary};
use crate::source::Source;
use crate::view::{kind, notes_illegible, zoned};
use jiff::tz::TimeZone;
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

const SECOND: i64 = 1_000_000_000;
/// Campioni ECG per record.
const RECORD: usize = 130;
/// Oltre questo salto di orario il tratto è un altro.
const GAP_NS: i64 = 100_000_000;
const BAD_VALUE: &str = "Un valore dell'ECG non sta nei 16 bit di EDF+.";
const NO_ECG: &str = "Non ci sono campioni ECG da esportare.";
const INTERRUPTED: &str = "Esportazione non disponibile per una sessione interrotta.";
const UNREADABLE_ECG: &str = "L'ECG della sessione non si può leggere. Nessun file è stato creato; la sessione non è cambiata.";
const UNREADABLE_NOTES: &str =
    "annotations.csv non si può leggere: nessun file è stato creato; la sessione non è cambiata.";
const NOT_WRITTEN: &str = "Non riesco a scrivere il file nella cartella scelta. Nessun file parziale è da usare; la sessione non è cambiata.";

/// Crea i file della sessione accanto alla sua cartella o al suo archivio, senza
/// sovrascrivere nulla. `progress` riceve la percentuale. Se fallisce non resta nessun
/// file nuovo.
pub fn export(night: &Night, progress: &dyn Fn(u8)) -> Result<Vec<PathBuf>, String> {
    let summary = &night.summary;
    if summary.state == State::Interrupted {
        return Err(INTERRUPTED.into());
    }
    if notes_illegible(night) {
        return Err(UNREADABLE_NOTES.into());
    }
    if night.unreadable.iter().any(|f| f.ends_with("_ecg.csv")) {
        return Err(UNREADABLE_ECG.into());
    }
    // La lettura vale il 60 per cento.
    let samples = night
        .ecg_rows(i64::MIN, i64::MAX, &|done, of| {
            progress((done * 60 / of) as u8)
        })
        .map_err(|_| UNREADABLE_ECG)?;
    let files = encode(&samples, &night.annotations, &summary.zone)
        .map_err(|why| format!("{why} Nessun file è stato creato; la sessione non è cambiata."))?;
    progress(60);
    let (folder, stem) = destination(summary).ok_or(NOT_WRITTEN)?;
    write(&folder, &stem, &files, progress).map_err(|_| NOT_WRITTEN.into())
}

/// La cartella dove nascono i file e il loro nome, senza estensione.
fn destination(summary: &Summary) -> Option<(PathBuf, String)> {
    let (path, name) = match &summary.source {
        Source::Folder(path) => (path, Path::new(&summary.name)),
        Source::Zip { archive, .. } => {
            let name = Path::new(&summary.name);
            // Una sessione in cima all'archivio ne ha il nome, con `.zip`.
            let top = archive.file_name() == Some(name.as_os_str());
            let stem = if top {
                name.file_stem()?
            } else {
                name.as_os_str()
            };
            (archive, Path::new(stem))
        }
    };
    // Solo l'ultimo pezzo: un nome preso da un archivio non porta altrove.
    let stem = name.file_name()?.to_str()?;
    Some((path.parent()?.into(), stem.into()))
}

/// `stem.edf`, oppure `stem-1.edf`, `stem-2.edf`...; se un nome esiste, tutti prendono
/// `stem (2)`, `(3)`...
fn free_names(folder: &Path, stem: &str, count: usize) -> Vec<PathBuf> {
    let mut attempt = 1;
    loop {
        let stem = match attempt {
            1 => stem.to_string(),
            n => format!("{stem} ({n})"),
        };
        let names: Vec<PathBuf> = (1..=count)
            .map(|i| match count {
                1 => folder.join(format!("{stem}.edf")),
                _ => folder.join(format!("{stem}-{i}.edf")),
            })
            .collect();
        if names.iter().all(|path| path.symlink_metadata().is_err()) {
            return names;
        }
        attempt += 1;
    }
}

/// Prima tutto in file nascosti, poi i nomi veri.
fn write(
    folder: &Path,
    stem: &str,
    files: &[Vec<u8>],
    progress: &dyn Fn(u8),
) -> io::Result<Vec<PathBuf>> {
    let names = free_names(folder, stem, files.len());
    let mut hidden = Vec::new();
    let mut made = Vec::new();
    let written = (|| {
        for (i, content) in files.iter().enumerate() {
            let temporary = folder.join(format!(".{}.edf.tmp", uuid::Uuid::new_v4()));
            let mut file = File::create_new(&temporary)?;
            hidden.push(temporary);
            file.write_all(content)?;
            file.sync_all()?;
            progress((60 + (i + 1) * 40 / files.len()) as u8);
        }
        for (temporary, name) in hidden.iter().zip(&names) {
            publish(temporary, name)?;
            made.push(name.clone());
        }
        Ok(())
    })();
    let failed = written.is_err();
    for path in hidden.iter().chain(made.iter().filter(|_| failed)) {
        let _ = fs::remove_file(path);
    }
    written.map(|()| made)
}

/// Dà a `temporary` il nome `path` solo se è libero.
fn publish(temporary: &Path, path: &Path) -> io::Result<()> {
    match fs::hard_link(temporary, path) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => {
            // Dischi senza collegamenti fisici (exFAT, rete).
            // shortcut: tra il controllo e la rinomina un altro programma potrebbe
            // creare lo stesso nome; servirebbe una chiamata diversa per ogni sistema.
            match path.symlink_metadata() {
                Ok(_) => Err(error),
                Err(_) => fs::rename(temporary, path),
            }
        }
        other => other,
    }
}

/// Il contenuto dei file, uno per ogni tratto continuo di ECG. `samples` è nell'ordine
/// dei file della sessione.
pub fn encode(
    samples: &[Point],
    notes: &[Note],
    zone: &TimeZone,
) -> Result<Vec<Vec<u8>>, &'static str> {
    if samples.is_empty() {
        return Err(NO_ECG);
    }
    let tracts: Vec<&[Point]> = samples
        .chunk_by(|a, b| a.segment == b.segment && b.ns > a.ns && b.ns - a.ns <= GAP_NS)
        .collect();
    let starts: Vec<i64> = tracts.iter().map(|tract| tract[0].ns).collect();
    let placed = place(notes, &starts);
    tracts
        .iter()
        .zip(placed)
        .map(|(tract, notes)| {
            let values = tract
                .iter()
                .map(|p| digital(p.value))
                .collect::<Result<Vec<_>, _>>()?;
            let duration = record_duration(tract);
            Ok(file(tract[0].ns, &values, &duration, &notes, zone))
        })
        .collect()
}

/// Una annotazione in un file: ora vera, durata e testo.
type Placed = (i64, Option<i64>, String);

/// Le annotazioni di ogni tratto: ognuna va nel tratto più recente iniziato non dopo di
/// lei, e un intervallo si ripete nei tratti successivi che raggiunge.
fn place(notes: &[Note], starts: &[i64]) -> Vec<Vec<Placed>> {
    let mut placed = vec![Vec::new(); starts.len()];
    for note in notes {
        let visible = |c: char| !c.is_control() && !c.is_whitespace();
        let chosen = if note.text.chars().any(visible) {
            note.text.clone()
        } else {
            kind(&note.kind)
        };
        let text: String = chosen.chars().filter(|c| !c.is_control()).collect();
        let begun = (0..starts.len()).filter(|&i| starts[i] <= note.start_ns);
        let home = begun.max_by_key(|&i| starts[i]).unwrap_or(0);
        let lasts = |from: i64| note.end_ns.map(|end| (end - from).max(0));
        placed[home].push((note.start_ns, lasts(note.start_ns), text.clone()));
        for (i, &start) in starts.iter().enumerate() {
            if i != home && start > note.start_ns && note.end_ns.is_some_and(|end| end > start) {
                placed[i].push((start, lasts(start), text.clone()));
            }
        }
    }
    placed
}

/// I secondi di un record di `RECORD` campioni, alla frequenza misurata nel tratto,
/// nei massimi decimali che stanno negli 8 caratteri dell'intestazione.
fn record_duration(tract: &[Point]) -> String {
    let (Some(first), Some(last)) = (tract.first(), tract.last()) else {
        return "1".into();
    };
    if tract.len() < 10 * RECORD {
        return "1".into();
    }
    let span = (last.ns - first.ns) as f64 / SECOND as f64;
    let duration = span * RECORD as f64 / (tract.len() - 1) as f64;
    let mut decimals = 6;
    let mut text = format!("{duration:.decimals$}");
    while text.len() > 8 && decimals > 0 {
        decimals -= 1;
        text = format!("{duration:.decimals$}");
    }
    if text.contains('.') {
        text = text.trim_end_matches('0').trim_end_matches('.').into();
    }
    text
}

/// Da mV al valore di 16 bit in µV, senza perdita.
fn digital(mv: f64) -> Result<i16, &'static str> {
    let uv = mv * 1000.0;
    let value = uv.round();
    let fits = (-32768.0..=32767.0).contains(&value) && (uv - value).abs() < 1e-6;
    fits.then_some(value as i16).ok_or(BAD_VALUE)
}

fn field(out: &mut Vec<u8>, width: usize, text: &str) {
    out.extend(format!("{text:<width$.width$}").bytes());
}

fn file(
    start_ns: i64,
    values: &[i16],
    duration: &str,
    notes: &[Placed],
    zone: &TimeZone,
) -> Vec<u8> {
    let at = zoned(zone, start_ns);
    let fraction = start_ns.rem_euclid(SECOND);
    let records = values.len().div_ceil(RECORD);
    // La linea del tempo del file è quella dichiarata nell'intestazione.
    let record_s: f64 = duration.parse().unwrap_or(1.0);
    let time = |sample: usize| {
        fraction + (sample as f64 * record_s * SECOND as f64 / RECORD as f64).round() as i64
    };
    let mut tals: Vec<String> = (0..records)
        .map(|k| format!("{}\x14\x14\0", signed(time(k * RECORD))))
        .collect();
    // Le annotazioni possono stare in qualsiasi record: se ne mettono in parti uguali.
    // shortcut: i record hanno tutti la misura del più pieno; con note di migliaia di
    // caratteri il file cresce molto, allora servirà accorciarle o distribuirle meglio.
    let per_record = notes.len().div_ceil(records).max(1);
    for (tals, notes) in tals.iter_mut().zip(notes.chunks(per_record)) {
        for (at, duration, text) in notes {
            // Dall'ora dell'intestazione, al secondo intero.
            let onset = at - (start_ns - fraction);
            *tals += &tal(onset, *duration, text);
        }
    }
    let end = records * RECORD;
    if values.len() < end {
        let missing = time(end) - time(values.len());
        tals[records - 1] += &tal(time(values.len()), Some(missing), "Riempimento");
    }
    let note_samples = tals.iter().map(String::len).max().unwrap_or(0).div_ceil(2);

    let mut out = Vec::new();
    let day = at.strftime("%d-%b-%Y").to_string().to_uppercase();
    for (width, text) in [
        (8, "0"),
        (80, "X X X X"),
        (80, &format!("Startdate {day} X X PolarPAP")),
        (8, &at.strftime("%d.%m.%y").to_string()),
        (8, &at.strftime("%H.%M.%S").to_string()),
        (8, "768"),
        (44, "EDF+C"),
        (8, &records.to_string()),
        (8, duration),
        (4, "2"),
    ] {
        field(&mut out, width, text);
    }
    let signals: [(usize, [&str; 2]); 10] = [
        (16, ["ECG", "EDF Annotations"]),
        (80, ["", ""]),
        (8, ["uV", ""]),
        (8, ["-32768", "-1"]),
        (8, ["32767", "1"]),
        (8, ["-32768", "-32768"]),
        (8, ["32767", "32767"]),
        (80, ["", ""]),
        (8, [&RECORD.to_string(), &note_samples.to_string()]),
        (32, ["", ""]),
    ];
    for (width, texts) in signals {
        for text in texts {
            field(&mut out, width, text);
        }
    }
    for (k, tal) in tals.iter().enumerate() {
        for i in k * RECORD..(k + 1) * RECORD {
            out.extend(values.get(i).copied().unwrap_or(0).to_le_bytes());
        }
        let end = out.len() + note_samples * 2;
        out.extend(tal.bytes());
        out.resize(end, 0);
    }
    out
}

/// Una annotazione: inizio e durata in nanosecondi.
fn tal(onset: i64, duration: Option<i64>, text: &str) -> String {
    let duration = duration.map_or(String::new(), |d| {
        format!("\x15{}", seconds(d.unsigned_abs()))
    });
    format!("{}{duration}\x14{text}\x14\0", signed(onset))
}

/// Secondi con il segno, senza zeri finali.
fn signed(ns: i64) -> String {
    let sign = if ns < 0 { '-' } else { '+' };
    format!("{sign}{}", seconds(ns.unsigned_abs()))
}

fn seconds(ns: u64) -> String {
    let text = format!("{}.{:09}", ns / 1_000_000_000, ns % 1_000_000_000);
    text.trim_end_matches('0').trim_end_matches('.').into()
}
