//! Testi a video degli eventi tecnici; nei file restano in inglese.

/// Titolo e dettaglio di un evento tecnico. Un dettaglio che non si riconosce resta com'è.
pub fn technical(name: &str, detail: &str) -> Option<(&'static str, String)> {
    let as_is = || detail.to_string();
    Some(match name {
        "firmware" => ("Firmware della fascia", as_is()),
        "bluetooth_state" => ("Stato del Bluetooth", bluetooth_state(detail)),
        "bluetooth_or_parse_error" => ("Errore della fascia", reason(detail).unwrap_or_else(as_is)),
        "ecg_notifications_missing" => ("ECG mancante", "Nessun ECG da più di 3 secondi".into()),
        "hr_notifications_missing" => (
            "Battito mancante",
            "Nessun battito da più di 4 secondi".into(),
        ),
        "reconnect_requested" => (
            "Riconnessione richiesta",
            "Battito fermo da più di 12 secondi".into(),
        ),
        "mac_clock_changed" => (
            "Ora del computer cambiata",
            clock_drift(detail).unwrap_or_else(as_is),
        ),
        "rr_time_reanchor" => (
            "Orario degli R-R riallineato",
            "Pausa nei dati dalla fascia".into(),
        ),
        "hrv_late_rr" => (
            "R-R arrivato tardi",
            "Resta nel file, non entra nell'HRV di quella finestra".into(),
        ),
        "sensor_clock_reset" => ("Orologio della fascia ripartito", String::new()),
        "ecg_gap_or_clock_discontinuity" => (
            "Salto nell'ECG",
            "Manca un tratto o è cambiato l'orologio della fascia".into(),
        ),
        _ => return None,
    })
}

/// Il motivo scritto in `disconnected` o in un errore; `None` se non aggiunge nulla.
pub fn reason(detail: &str) -> Option<String> {
    let shown = match detail {
        "" | "Disconnected" => return None,
        "The strap disconnected" => "La fascia si è disconnessa",
        "The strap stopped sending data" => "La fascia ha smesso di inviare dati",
        "No usable data, reconnecting" => "La fascia ha smesso di inviare dati utili",
        "Bluetooth turned off" => "Il Bluetooth è stato spento",
        "Bluetooth is no longer available" => "Il Bluetooth non è più disponibile",
        "Bluetooth communication error" => "Errore di comunicazione con la fascia",
        "Polar measurement command timed out. Disconnect and retry." => {
            "Il comando ECG non ha avuto risposta"
        }
        "Polar ECG command rejected. Close other sensor apps and reconnect." => {
            "Comando ECG rifiutato: chiudi le altre app che usano la fascia"
        }
        "Polar ECG service missing. Check that this is an H10 with current firmware." => {
            "Servizio ECG Polar assente"
        }
        "Connection setup timed out; retrying." => {
            "ECG non pronto in tempo: collegamento da rifare"
        }
        "Unsupported/truncated ECG frame (expected Polar raw type 0)" => {
            "Pacchetto ECG non leggibile"
        }
        "Truncated HR packet" => "Pacchetto del battito non leggibile",
        other => other,
    };
    Some(shown.to_string())
}

/// Il numero di stato usato da CoreBluetooth.
fn bluetooth_state(detail: &str) -> String {
    let Ok(state) = detail.parse::<i64>() else {
        return detail.to_string();
    };
    match state {
        4 => "Spento",
        3 => "Senza permesso",
        2 => "Non supportato",
        1 => "In riavvio",
        _ => "Sconosciuto",
    }
    .into()
}

/// Secondi al decimo: l'avviso scatta già sopra 0,25 s.
fn clock_drift(detail: &str) -> Option<String> {
    let value = detail.strip_prefix("wall-minus-monotonic-anchor-ns=")?;
    let ns: i64 = value.split(';').next()?.parse().ok()?;
    let seconds = (ns as f64 / 1e8).round() / 10.0;
    let seconds = seconds.to_string().replace('.', ",");
    Some(format!(
        "Differenza di {seconds} s; i tempi registrati non cambiano"
    ))
}
