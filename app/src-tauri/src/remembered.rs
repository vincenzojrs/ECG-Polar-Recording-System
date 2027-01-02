//! Lo Shift temporale scelto per una sessione, in `polarpap.json` nella sua cartella:
//! `{"versione":1,"scarto_pap_ns":"-150000000000"}`. A zero il file non c'è.

use crate::session::replace_file;
use crate::source::Source;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, Read as _};
use std::path::Path;

const FILE: &str = "polarpap.json";
const SECOND: i64 = 1_000_000_000;
const MAX_SECONDS: u64 = 86_400;
const INVALID: &str = "Shift temporale non valido";
const UNREADABLE: &str = "polarpap.json non si legge, o viene da una versione più recente: lo Shift temporale parte da zero e la scelta non verrà ricordata. Il file resta com'è.";
const NOT_SAVED: &str = "Non riesco a scrivere polarpap.json: lo Shift temporale non è stato salvato. La registrazione non è cambiata. Controlla spazio e permessi, poi premi Invio o esci dal campo per riprovare.";

/// Ciò che la pagina trova all'apertura.
#[derive(Debug, Default, Serialize)]
pub struct Remembered {
    pub secondi: i64,
    /// Perché il file non vale; allora non si sovrascrive e non si toglie.
    pub avviso: Option<&'static str>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Written {
    versione: u32,
    scarto_pap_ns: String,
}

/// Lo scarto in secondi di `folder`, zero senza il file.
fn read(folder: &Path) -> Result<i64, &'static str> {
    let file = match File::open(folder.join(FILE)) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(_) => return Err(UNREADABLE),
    };
    let mut content = Vec::new();
    file.take(4096)
        .read_to_end(&mut content)
        .map_err(|_| UNREADABLE)?;
    // Serde leggerebbe una struttura anche da un elenco.
    if !content.trim_ascii_start().starts_with(b"{") {
        return Err(UNREADABLE);
    }
    let written: Written = serde_json::from_slice(&content).map_err(|_| UNREADABLE)?;
    let ns: i64 = written.scarto_pap_ns.parse().map_err(|_| UNREADABLE)?;
    let valid = written.versione == 1
        && ns % SECOND == 0
        && ns.unsigned_abs() <= MAX_SECONDS * SECOND as u64;
    valid.then_some(ns / SECOND).ok_or(UNREADABLE)
}

/// Da un archivio ZIP non si legge: lì non si ricorda.
pub fn load(source: &Source) -> Remembered {
    let Source::Folder(folder) = source else {
        return Remembered::default();
    };
    match read(folder) {
        Ok(secondi) => Remembered {
            secondi,
            avviso: None,
        },
        Err(reason) => Remembered {
            secondi: 0,
            avviso: Some(reason),
        },
    }
}

pub(crate) fn save(folder: &Path, seconds: i64) -> Result<(), &'static str> {
    if seconds.unsigned_abs() > MAX_SECONDS {
        return Err(INVALID);
    }
    // Un file che non si capisce resta com'è.
    read(folder)?;
    let written = if seconds == 0 {
        match fs::remove_file(folder.join(FILE)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    } else {
        let value = Written {
            versione: 1,
            scarto_pap_ns: (seconds * SECOND).to_string(),
        };
        serde_json::to_string(&value)
            .map_err(io::Error::from)
            .and_then(|text| replace_file(folder, FILE, (text + "\n").as_bytes()))
    };
    written.map_err(|_| NOT_SAVED)
}
