//! Il pacchetto ZIP di Esporta, per Sleep Guardian. La sessione si legge soltanto.

use crate::anomalies::find;
use crate::library::confirmed_note;
use crate::night::{self, Night};
use crate::session::{annotation_row, ANNOTATIONS_HEADER};
use crate::sessions::{stream, State};
use crate::shift::{self, copy_csv, copy_csv_from, Counted, RrFilter, BLOCK};
use crate::source::{zip_error, Source};
use crate::view::{anomalies_lost, notes_illegible, Averages};
use jiff::tz::TimeZone;
use jiff::Timestamp;
use serde_json::Value;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

const ANNOTATIONS: &str = "annotations.csv";
const CHANGED: &str = "La sessione è cambiata o non c'è più: riaprila in Consultazione.";
const UNREADABLE_NOTES: &str =
    "annotations.csv non si può leggere: nessun file è stato creato; la sessione non è cambiata.";

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Aggiunge `annotations.csv`: le note salvate e, come confermate, le proposte non
    /// scartate. Il file della sessione non cambia.
    pub notes: bool,
    pub averages: Averages,
    pub offset_ns: i64,
    /// Scarta gli R-R che tornano indietro, come la copia con scarto.
    pub drop_backward_rr: bool,
}

/// Crea il pacchetto accanto alla cartella della sessione, senza sovrascrivere nulla.
/// `progress` riceve la percentuale; `cancel` lo ferma. Se fallisce o si annulla non
/// resta nessun file.
pub fn export(
    night: &Night,
    options: &Options,
    progress: &dyn Fn(u8),
    cancel: &AtomicBool,
) -> Result<PathBuf, String> {
    export_in(night, options, None, progress, cancel)
}

/// Come [`export`], nella cartella `destination`.
pub fn export_in(
    night: &Night,
    options: &Options,
    destination: Option<&Path>,
    progress: &dyn Fn(u8),
    cancel: &AtomicBool,
) -> Result<PathBuf, String> {
    match night.summary.state {
        State::Completed => {}
        State::Interrupted => return Err("Una sessione interrotta non si esporta.".into()),
        State::WriteError => {
            return Err("Una sessione chiusa per errore di scrittura non si esporta.".into())
        }
        State::Recording => return Err("Durante una registrazione non si esporta.".into()),
        State::Unreadable => return Err("Questa sessione non si può leggere.".into()),
    }
    let Source::Folder(folder) = &night.summary.source else {
        return Err("Per esportare estrai prima l'archivio.".into());
    };
    if options.notes && notes_illegible(night) {
        return Err(UNREADABLE_NOTES.into());
    }
    // Un file orario che non si è letto darebbe un pacchetto che Sleep Guardian rifiuta
    // o a cui manca un pezzo.
    let lost = night.unreadable.iter().chain(&night.summary.unreadable);
    if let Some(name) = lost.filter(|n| stream(n).is_some()).min() {
        return Err(format!(
            "Il file {name} non si può leggere: nessun file è stato creato; la sessione non è cambiata."
        ));
    }
    if !unchanged(night, folder, options.notes) {
        return Err(CHANGED.into());
    }
    let parent = match destination {
        Some(chosen) => chosen,
        None => folder.parent().ok_or(CHANGED)?,
    };
    // Dentro la sessione il pacchetto ne cambierebbe i file.
    if parent.starts_with(folder) {
        return Err("Scegli una cartella di destinazione fuori dalla sessione.".into());
    }
    let temporary = parent.join(format!(".PolarPAP-export-{}.tmp", uuid::Uuid::new_v4()));
    let made = write(night, folder, &temporary, options, progress, cancel)
        .and_then(|base| {
            // Ciò che è cambiato mentre si leggeva non entra in un pacchetto.
            if !unchanged(night, folder, options.notes) {
                return Err(io::Error::other(CHANGED));
            }
            stop_if(cancel)?;
            publish_free(&temporary, parent, &base)
        })
        .map_err(|error| {
            if unchanged(night, folder, options.notes) {
                reason(&error)
            } else {
                CHANGED.into()
            }
        });
    // Dopo la pubblicazione è un secondo nome del pacchetto, o non c'è più.
    let _ = fs::remove_file(&temporary);
    if made.is_ok() {
        progress(100);
    }
    made
}

/// I file della sessione sono ancora quelli letti all'apertura; con `notes` anche
/// `annotations.csv` e `anomalies.csv` sono quelli che l'app conosce.
fn unchanged(night: &Night, folder: &Path, notes: bool) -> bool {
    let source = &night.summary.source;
    let same = source
        .names()
        .is_ok_and(|names| night::stamps(source, &names) == night.stamps);
    let kept = |name: &str, known: &Option<Vec<u8>>| match fs::read(folder.join(name)) {
        Ok(content) => Some(content) == *known,
        Err(error) => error.kind() == io::ErrorKind::NotFound && known.is_none(),
    };
    same && (!notes
        || kept(ANNOTATIONS, &night.annotations_file)
            && (anomalies_lost(night) || kept("anomalies.csv", &night.discarded_file)))
}

/// `annotations.csv` del pacchetto quando ci sono proposte da aggiungere; `None` se basta
/// il file della sessione. Senza sapere quali sono scartate non si aggiunge nulla.
fn with_proposals(night: &Night) -> Option<String> {
    if anomalies_lost(night) {
        return None;
    }
    let row = |n: &night::Note| match n.row.as_str() {
        "" => annotation_row(
            n.start_ns, &n.kind, n.end_ns, &n.text, &n.quality, &n.segment,
        ),
        row => row.into(),
    };
    let added: Vec<_> = find(night)
        .into_iter()
        .filter(|p| {
            let same = |kind: &str, start| kind == p.signal.kind() && start == p.start_ns;
            !night.discarded.iter().any(|d| same(&d.0, d.1))
                && !night
                    .annotations
                    .iter()
                    .any(|n| n.quality == "confirmed" && same(&n.kind, n.start_ns))
        })
        .map(|p| confirmed_note(night, &p))
        .collect();
    if added.is_empty() {
        return None;
    }
    let mut notes: Vec<_> = night.annotations.iter().chain(&added).collect();
    notes.sort_by_key(|n| n.start_ns);
    let rows: String = notes.into_iter().map(|n| row(n) + "\n").collect();
    Some(format!("{ANNOTATIONS_HEADER}\n{rows}"))
}

fn stop_if(cancel: &AtomicBool) -> io::Result<()> {
    if cancel.load(Ordering::Relaxed) {
        return Err(io::Error::other("Esportazione annullata."));
    }
    Ok(())
}

/// Scrive il pacchetto in `temporary` e torna il nome che deve prendere, senza `.zip`.
fn write(
    night: &Night,
    folder: &Path,
    temporary: &Path,
    options: &Options,
    progress: &dyn Fn(u8),
    cancel: &AtomicBool,
) -> io::Result<String> {
    let metadata_bytes = fs::read(folder.join("session.json"))?;
    let metadata: Value = serde_json::from_slice(&metadata_bytes)?;
    let start = shift::target(&metadata, options.offset_ns)?;
    let zone = TimeZone::system();
    let mut names = night.summary.source.names()?;
    names.retain(|n| stream(n).is_some() || (options.notes && n == ANNOTATIONS));
    let merged = options.notes.then(|| with_proposals(night)).flatten();
    if merged.is_some() {
        names.retain(|n| n != ANNOTATIONS);
    }
    let mut total = merged.as_ref().map_or(0, |content| content.len() as u64);
    for name in &names {
        total += fs::metadata(folder.join(name))?.len();
    }

    let mut zip = ZipWriter::new(BufWriter::new(File::create_new(temporary)?));
    let entry = SimpleFileOptions::default();
    let shifted = options.offset_ns != 0 || options.drop_backward_rr;
    let mut filter = options.drop_backward_rr.then(RrFilter::default);
    let (mut done, mut shown) = (0, 0);
    // I byte letti; il 100 arriva solo con il pacchetto al suo posto.
    let mut count = |bytes: usize| {
        done += bytes as u64;
        let percent = (done.saturating_mul(100) / total.max(1)).min(99) as u8;
        if percent > shown {
            shown = percent;
            progress(percent);
        }
        stop_if(cancel)
    };
    for name in names {
        zip.start_file(&name, entry).map_err(zip_error)?;
        let from = folder.join(&name);
        if shifted {
            let filter = filter.as_mut().filter(|_| name.ends_with("_rr.csv"));
            let mut output = BufWriter::with_capacity(BLOCK, &mut zip);
            copy_csv(&from, &mut output, options.offset_ns, filter, &mut count)?;
            output.flush()?;
        } else {
            let input = Counted(File::open(from)?, &mut count);
            io::copy(&mut BufReader::with_capacity(BLOCK, input), &mut zip)?;
        }
    }
    if let Some(content) = merged {
        zip.start_file(ANNOTATIONS, entry).map_err(zip_error)?;
        if shifted {
            let mut output = BufWriter::with_capacity(BLOCK, &mut zip);
            let (bytes, offset) = (content.as_bytes(), options.offset_ns);
            copy_csv_from(bytes, ANNOTATIONS, &mut output, offset, None, &mut count)?;
            output.flush()?;
        } else {
            io::copy(&mut Counted(content.as_bytes(), &mut count), &mut zip)?;
        }
    }
    let mut adjusted = if shifted {
        let dropped = filter.map(|f| f.dropped);
        shift::adjusted_metadata(&metadata, options.offset_ns, dropped, start, &zone)?
    } else {
        metadata.clone()
    };
    set_averages(&mut adjusted, options.averages);
    zip.start_file("session.json", entry).map_err(zip_error)?;
    if !shifted && adjusted == metadata {
        zip.write_all(&metadata_bytes)?;
    } else {
        zip.write_all(&serde_json::to_vec_pretty(&adjusted)?)?;
    }
    zip.finish().map_err(zip_error)?.into_inner()?.sync_all()?;
    Ok(name(start.1, &zone))
}

/// Il nome del pacchetto, senza `.zip`, dall'inizio già spostato.
pub(crate) fn name(start: Timestamp, zone: &TimeZone) -> String {
    let start = zone.to_datetime(start);
    format!("{}_export", start.strftime("%Y-%m-%d_%H%M%S"))
}

/// Il motivo a video: quelli scritti qui e in `shift` sono già in italiano, quelli del
/// sistema no.
fn reason(error: &io::Error) -> String {
    if error.kind() == io::ErrorKind::StorageFull {
        "Non riesco a scrivere il pacchetto: lo spazio sul disco non basta. Libera spazio, poi riprova.".into()
    } else if error.raw_os_error().is_some() || error.kind() == io::ErrorKind::PermissionDenied {
        "Non riesco a scrivere il pacchetto: controlla il disco e la cartella, poi riprova.".into()
    } else {
        error.to_string()
    }
}

/// Il campo facoltativo `moving_averages`; per l'HRV la finestra è il numero di valori
/// per 300 secondi.
fn set_averages(metadata: &mut Value, averages: Averages) {
    let chosen = [
        ("hr", averages.hr.map(u64::from)),
        ("rr", averages.rr.map(u64::from)),
        ("hrv", averages.hrv.map(|n| n as u64 * 300)),
    ];
    let list: Vec<Value> = chosen
        .into_iter()
        .filter_map(|(signal, window)| {
            window.map(|w| serde_json::json!({"signal": signal, "window_seconds": w}))
        })
        .collect();
    if let Some(object) = metadata.as_object_mut() {
        object.remove("moving_averages");
        if !list.is_empty() {
            object.insert("moving_averages".into(), list.into());
        }
    }
}

/// Il primo nome libero: `base.zip`, poi `base-2.zip`, `base-3.zip`.
fn publish_free(temporary: &Path, parent: &Path, base: &str) -> io::Result<PathBuf> {
    let mut destination = parent.join(format!("{base}.zip"));
    let mut number = 2;
    loop {
        match publish(temporary, &destination) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                destination = parent.join(format!("{base}-{number}.zip"));
                number += 1;
            }
            done => return done.map(|()| destination),
        }
    }
}

/// Dà a `temporary` il nome `path` solo se è libero.
pub(crate) fn publish(temporary: &Path, path: &Path) -> io::Result<()> {
    match fs::hard_link(temporary, path) {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => {
            // Dischi senza collegamenti fisici (exFAT, rete).
            // shortcut: tra il controllo e la rinomina un altro programma potrebbe
            // creare lo stesso nome; servirebbe una chiamata diversa per ogni sistema.
            match path.symlink_metadata() {
                Ok(_) => Err(io::ErrorKind::AlreadyExists.into()),
                Err(_) => fs::rename(temporary, path),
            }
        }
        other => other,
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
            reason(&full),
            "Non riesco a scrivere il pacchetto: lo spazio sul disco non basta. Libera spazio, poi riprova."
        );
    }
}
