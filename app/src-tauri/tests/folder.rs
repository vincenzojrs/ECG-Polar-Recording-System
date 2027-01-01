mod common;

use common::TempDir;
use polarpap::folder::{load, load_export, save, save_export};
use std::fs;

#[test]
fn salva_e_rilegge() {
    let temp = TempDir::new();
    // La cartella di configurazione al primo avvio non esiste ancora.
    let config = temp.0.join("config");
    assert_eq!(load(&config), None);
    save(&config, &temp.0).unwrap();
    assert_eq!(load(&config), Some(temp.0.clone()));
    let text = fs::read_to_string(config.join("preferenze.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json, serde_json::json!({ "cartella": temp.0 }));
}

#[test]
fn cartella_mancante_non_si_usa() {
    let temp = TempDir::new();
    save(&temp.0, &temp.0.join("cancellata")).unwrap();
    assert_eq!(load(&temp.0), None);
}

#[test]
fn file_illeggibile_vale_nessuna_scelta() {
    let temp = TempDir::new();
    for content in ["", "{", "[]", "{\"cartella\":3}"] {
        fs::write(temp.0.join("preferenze.json"), content).unwrap();
        assert_eq!(load(&temp.0), None, "{content}");
    }
}

#[test]
fn le_due_cartelle_stanno_insieme() {
    let temp = TempDir::new();
    let (config, other) = (temp.0.join("config"), temp.0.join("export"));
    fs::create_dir(&other).unwrap();
    assert_eq!(load_export(&config), None);

    save_export(&config, &other).unwrap();
    save(&config, &temp.0).unwrap();
    assert_eq!(load(&config), Some(temp.0.clone()));
    assert_eq!(load_export(&config), Some(other.clone()));

    // Cambiare l'una non perde l'altra.
    save_export(&config, &temp.0).unwrap();
    assert_eq!(load(&config), Some(temp.0.clone()));
    assert_eq!(load_export(&config), Some(temp.0.clone()));
}
