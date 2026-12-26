use polarpap::pmd::{check_settings, Pmd};

// Tipo, numero di valori, valori little-endian: 0 = frequenza, 1 = risoluzione.
const RATE_130: [u8; 4] = [0, 1, 130, 0];
const BITS_14: [u8; 4] = [1, 1, 14, 0];

#[test]
fn impostazioni_presenti() {
    assert_eq!(check_settings(&[RATE_130, BITS_14].concat()), Ok(()));
}

#[test]
fn impostazioni_assenti() {
    assert!(check_settings(&RATE_130).is_err());
    assert!(check_settings(&BITS_14).is_err());
    assert!(check_settings(&[]).is_err());
}

#[test]
fn impostazioni_di_formato_ignoto() {
    let data = [&RATE_130[..], &BITS_14, &[9, 1, 0, 0]].concat();
    assert!(check_settings(&data).is_err());
}

#[test]
fn impostazioni_troncate() {
    assert!(check_settings(&[0, 2, 130, 0]).is_err());
    assert!(check_settings(&[&RATE_130[..], &BITS_14, &[0]].concat()).is_err());
}

const SETTINGS_REQUEST: &[u8] = &[1, 0];
const ECG_START: &[u8] = &[2, 0, 0, 1, 130, 0, 1, 1, 14, 0];

// f0, comando, tipo (0 = ECG), errore, "segue altro", dati.
fn response(op: u8, error: u8, more: u8, data: &[u8]) -> Vec<u8> {
    [&[0xf0, op, 0, error, more], data].concat()
}

fn settings() -> Vec<u8> {
    [RATE_130, BITS_14].concat()
}

#[test]
fn richiesta_impostazioni_poi_avvio() {
    let mut pmd = Pmd::default();
    assert_eq!(pmd.begin(), SETTINGS_REQUEST);
    assert_eq!(pmd.pending(), Some(1));
    let next = pmd.response(&response(1, 0, 0, &settings()));
    assert_eq!(next, Ok(Some(ECG_START)));
    assert_eq!((pmd.pending(), pmd.started()), (Some(2), false));
    assert_eq!(pmd.response(&response(2, 0, 0, &[])), Ok(None));
    assert_eq!((pmd.pending(), pmd.started()), (None, true));
}

#[test]
fn risposta_in_piu_pezzi() {
    let mut pmd = Pmd::default();
    pmd.begin();
    assert_eq!(pmd.response(&response(1, 0, 1, &RATE_130)), Ok(None));
    assert_eq!(pmd.pending(), Some(1));
    assert_eq!(
        pmd.response(&response(1, 0, 0, &BITS_14)),
        Ok(Some(ECG_START))
    );
}

#[test]
fn comando_rifiutato() {
    let mut pmd = Pmd::default();
    pmd.begin();
    pmd.response(&response(1, 0, 0, &settings())).unwrap();
    assert!(pmd.response(&[0xf0, 2, 0, 6]).is_err());
    assert_eq!((pmd.pending(), pmd.started()), (None, false));
}

#[test]
fn risposta_non_attesa_ignorata() {
    let mut pmd = Pmd::default();
    // Nessun comando in corso.
    assert_eq!(pmd.response(&response(1, 0, 0, &settings())), Ok(None));
    pmd.begin();
    let altre: [Vec<u8>; 4] = [
        response(2, 0, 0, &[]), // altro comando
        vec![0xf0, 1, 2, 0, 0], // altro tipo di misura
        vec![0x0f, 1, 0, 0, 0], // non è una risposta
        vec![0xf0, 1, 0],       // troppo corta
    ];
    for r in altre {
        assert_eq!(pmd.response(&r), Ok(None), "{r:?}");
    }
    assert_eq!(pmd.pending(), Some(1));
}
