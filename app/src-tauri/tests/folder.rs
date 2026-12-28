mod common;

use common::TempDir;
use polarpap::folder::{load, save};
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
