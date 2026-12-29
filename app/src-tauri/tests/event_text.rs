//! Titoli e dettagli italiani degli eventi tecnici.

use polarpap::event_text::{reason, technical};

#[test]
fn gli_eventi_tecnici_hanno_titolo_e_dettaglio() {
    let check = |name: &str, detail: &str, title: &str, shown: &str| {
        assert_eq!(
            technical(name, detail),
            Some((title, shown.to_string())),
            "{name} {detail}"
        );
    };
    check("firmware", "3.1.1", "Firmware della fascia", "3.1.1");
    for (state, shown) in [
        ("4", "Spento"),
        ("3", "Senza permesso"),
        ("2", "Non supportato"),
        ("1", "In riavvio"),
        ("0", "Sconosciuto"),
        ("7", "Sconosciuto"),
        ("abc", "abc"),
        ("", ""),
    ] {
        check("bluetooth_state", state, "Stato del Bluetooth", shown);
    }
    check(
        "bluetooth_or_parse_error",
        "Truncated HR packet",
        "Errore della fascia",
        "Pacchetto del battito non leggibile",
    );
    check(
        "bluetooth_or_parse_error",
        "Synthetic unknown text",
        "Errore della fascia",
        "Synthetic unknown text",
    );
    check("bluetooth_or_parse_error", "", "Errore della fascia", "");
    check(
        "ecg_notifications_missing",
        "No ECG for more than 3 seconds",
        "ECG mancante",
        "Nessun ECG da più di 3 secondi",
    );
    check(
        "hr_notifications_missing",
        "No HR for more than 4 seconds",
        "Battito mancante",
        "Nessun battito da più di 4 secondi",
    );
    check(
        "reconnect_requested",
        "HR stream stalled for more than 12 seconds",
        "Riconnessione richiesta",
        "Battito fermo da più di 12 secondi",
    );
    for (drift, seconds) in [
        ("120000000000", "120"),
        ("-3000000000", "-3"),
        ("300000000", "0,3"),
    ] {
        check(
            "mac_clock_changed",
            &format!("wall-minus-monotonic-anchor-ns={drift}; timeline retained"),
            "Ora del computer cambiata",
            &format!("Differenza di {seconds} s; i tempi registrati non cambiano"),
        );
    }
    for malformed in ["wall-minus-monotonic-anchor-ns=abc", "Synthetic", ""] {
        check(
            "mac_clock_changed",
            malformed,
            "Ora del computer cambiata",
            malformed,
        );
    }
    check(
        "rr_time_reanchor",
        "BLE timing gap; new beat-time estimate",
        "Orario degli R-R riallineato",
        "Pausa nei dati dalla fascia",
    );
    check(
        "hrv_late_rr",
        "synthetic",
        "R-R arrivato tardi",
        "Resta nel file, non entra nell'HRV di quella finestra",
    );
    check(
        "sensor_clock_reset",
        "synthetic",
        "Orologio della fascia ripartito",
        "",
    );
    check(
        "ecg_gap_or_clock_discontinuity",
        "synthetic",
        "Salto nell'ECG",
        "Manca un tratto o è cambiato l'orologio della fascia",
    );
    assert_eq!(technical("synthetic_unknown", "x"), None);

    for (written, shown) in [
        ("The strap disconnected", "La fascia si è disconnessa"),
        (
            "The strap stopped sending data",
            "La fascia ha smesso di inviare dati",
        ),
        (
            "No usable data, reconnecting",
            "La fascia ha smesso di inviare dati utili",
        ),
        ("Bluetooth turned off", "Il Bluetooth è stato spento"),
        (
            "Bluetooth is no longer available",
            "Il Bluetooth non è più disponibile",
        ),
        (
            "Bluetooth communication error",
            "Errore di comunicazione con la fascia",
        ),
        (
            "Polar measurement command timed out. Disconnect and retry.",
            "Il comando ECG non ha avuto risposta",
        ),
        (
            "Polar ECG command rejected. Close other sensor apps and reconnect.",
            "Comando ECG rifiutato: chiudi le altre app che usano la fascia",
        ),
        (
            "Polar ECG service missing. Check that this is an H10 with current firmware.",
            "Servizio ECG Polar assente",
        ),
        (
            "Connection setup timed out; retrying.",
            "ECG non pronto in tempo: collegamento da rifare",
        ),
        (
            "Unsupported/truncated ECG frame (expected Polar raw type 0)",
            "Pacchetto ECG non leggibile",
        ),
        ("Truncated HR packet", "Pacchetto del battito non leggibile"),
        ("Synthetic system reason.", "Synthetic system reason."),
    ] {
        assert_eq!(reason(written).as_deref(), Some(shown), "{written}");
    }
    assert_eq!(reason(""), None);
    assert_eq!(reason("Disconnected"), None);
}
