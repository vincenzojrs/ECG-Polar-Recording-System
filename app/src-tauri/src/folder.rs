//! Le cartelle scelte (registrazioni ed esportazione), in `preferenze.json` nella cartella
//! di configurazione.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const FILE: &str = "preferenze.json";
const RECORDINGS: &str = "cartella";
const EXPORTS: &str = "cartella_esportazione";

/// La cartella delle registrazioni, solo se esiste ancora. Un file illeggibile vale come
/// nessuna scelta.
pub fn load(config_dir: &Path) -> Option<PathBuf> {
    chosen(config_dir, RECORDINGS)
}

pub fn save(config_dir: &Path, folder: &Path) -> io::Result<()> {
    keep(config_dir, RECORDINGS, folder)
}

/// Dove va il pacchetto di Esporta; senza, accanto alla sessione.
pub fn load_export(config_dir: &Path) -> Option<PathBuf> {
    chosen(config_dir, EXPORTS)
}

pub fn save_export(config_dir: &Path, folder: &Path) -> io::Result<()> {
    keep(config_dir, EXPORTS, folder)
}

fn saved(config_dir: &Path) -> serde_json::Map<String, serde_json::Value> {
    fs::read_to_string(config_dir.join(FILE))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn chosen(config_dir: &Path, key: &str) -> Option<PathBuf> {
    let folder = PathBuf::from(saved(config_dir).get(key)?.as_str()?);
    folder.is_dir().then_some(folder)
}

/// Scrive una scelta senza perdere le altre.
fn keep(config_dir: &Path, key: &str, folder: &Path) -> io::Result<()> {
    let folder = folder
        .to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "percorso non UTF-8"))?;
    fs::create_dir_all(config_dir)?;
    let mut all = saved(config_dir);
    all.insert(key.into(), folder.into());
    fs::write(
        config_dir.join(FILE),
        serde_json::Value::Object(all).to_string(),
    )
}
