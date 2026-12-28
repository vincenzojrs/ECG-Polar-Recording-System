//! La cartella predefinita, in `preferenze.json` nella cartella di configurazione.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const FILE: &str = "preferenze.json";

/// La cartella salvata, solo se esiste ancora. Un file illeggibile vale come nessuna scelta.
pub fn load(config_dir: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(config_dir.join(FILE)).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let folder = PathBuf::from(json.get("cartella")?.as_str()?);
    folder.is_dir().then_some(folder)
}

pub fn save(config_dir: &Path, folder: &Path) -> io::Result<()> {
    let folder = folder
        .to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "percorso non UTF-8"))?;
    fs::create_dir_all(config_dir)?;
    let json = serde_json::json!({ "cartella": folder });
    fs::write(config_dir.join(FILE), json.to_string())
}
