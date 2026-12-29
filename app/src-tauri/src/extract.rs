//! Estrae in una cartella una sessione aperta da archivio ZIP. L'archivio si legge soltanto
//! e i file escono identici.

use crate::night::{stamps, Night};
use crate::shift;
use crate::source::Source;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

pub(crate) const ARCHIVE_CHANGED: &str =
    "L'archivio ZIP è cambiato o non c'è più: riapri la sessione.";

/// L'archivio è ancora quello letto all'apertura.
pub(crate) fn unchanged(night: &Night) -> bool {
    let source = &night.summary.source;
    source
        .names()
        .is_ok_and(|names| stamps(source, &names) == night.stamps)
}

/// Crea in `parent` la cartella della sessione e ne torna il percorso. Se qualcosa va
/// storto non resta nessuna cartella nuova. `copied` è chiamata dopo ogni file.
pub fn extract(night: &Night, parent: &Path, copied: &dyn Fn()) -> Result<PathBuf, String> {
    let summary = &night.summary;
    let source = &summary.source;
    let Source::Zip { archive, .. } = source else {
        return Err("Questa sessione è già in una cartella.".into());
    };
    let mut folder = summary.name.as_str();
    // Senza una cartella interna la sessione ha il nome dell'archivio.
    if archive.file_name() == Some(OsStr::new(folder)) {
        folder = archive
            .file_stem()
            .and_then(OsStr::to_str)
            .unwrap_or(folder);
    }
    let names = source.names().map_err(reason)?;
    if !safe(folder) || !names.iter().all(|name| safe(name)) {
        return Err("L'archivio ZIP contiene un nome non valido: non ho estratto nulla.".into());
    }
    // Finché non è completa la cartella è nascosta: l'elenco la ignora.
    let staging = parent.join(format!(".PolarPAP-extract-{}.tmp", uuid::Uuid::new_v4()));
    fs::create_dir(&staging).map_err(reason)?;
    let made = copy(source, &names, &staging, copied)
        .and_then(|()| {
            // Cambiato durante la copia, ne uscirebbe una sessione mista.
            if !unchanged(night) {
                return Err(io::ErrorKind::InvalidData.into());
            }
            shift::publish(&staging, parent, folder)
        })
        .map_err(|error| {
            if unchanged(night) {
                reason(error)
            } else {
                ARCHIVE_CHANGED.into()
            }
        });
    if made.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    made
}

/// Un solo componente del percorso, anche dove `\` separa le cartelle.
fn safe(name: &str) -> bool {
    !name.contains('\\') && Path::new(name).file_name() == Some(OsStr::new(name))
}

fn copy(source: &Source, names: &[String], folder: &Path, copied: &dyn Fn()) -> io::Result<()> {
    for name in names {
        // Si legge fino in fondo: è lì che lo ZIP controlla il CRC.
        source.read(name, &mut |input| {
            let mut output = File::create_new(folder.join(name))?;
            io::copy(input, &mut output)?;
            output.sync_all()
        })?;
        copied();
    }
    Ok(())
}

fn reason(error: io::Error) -> String {
    if error.kind() == io::ErrorKind::StorageFull {
        "Lo spazio sul disco non basta: non ho estratto nulla. Libera spazio, poi riprova.".into()
    } else if error.raw_os_error().is_some() || error.kind() == io::ErrorKind::PermissionDenied {
        "Non riesco a estrarre la sessione: controlla il disco e la cartella, poi riprova.".into()
    } else {
        "L'archivio ZIP è rovinato o non valido: non ho estratto nulla.".into()
    }
}
