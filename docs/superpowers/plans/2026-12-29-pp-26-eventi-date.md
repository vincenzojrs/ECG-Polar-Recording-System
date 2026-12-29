# PP-26: eventi tecnici leggibili e date nello Shift - piano

> Esecuzione secondo `AGENTS.md`: un subagente leggero sviluppa con `tdd` e `ponytail`, un revisore indipendente controlla il commit finale.

**Obiettivo:** la nuova app dice che cosa è andato storto e mostra il giorno quando si sposta l'orario.

**Architettura:** un solo modulo traduce un evento (nome e dettaglio) in titolo e dettaglio italiani, usato dalla Registrazione e dalla Consultazione. Il collegamento perso scrive il motivo che l'app conosce. L'anteprima dello Shift riceve data e ora, originali e spostate.

**Spec:** issue #57.

## Vincoli

- `schema_version` 1 e colonne invariati. Cambia solo il testo di `detail` nelle nuove righe `disconnected`.
- Nessun file esistente viene modificato. `btleplug` e `Sources/` non si toccano.
- Testi a video in italiano. Nei file il testo resta in inglese, come gli altri dettagli.
- Solo dati sintetici.

## Testi da approvare

| Evento nel file | Titolo a video | Dettaglio a video |
|---|---|---|
| `firmware` | Firmware della fascia | il numero di versione |
| `bluetooth_state` | Stato del Bluetooth | Spento (4), Senza permesso (3), Non supportato (2), In riavvio (1), Sconosciuto (altri) |
| `bluetooth_or_parse_error` | Errore della fascia | vedi sotto |
| `ecg_notifications_missing` | ECG mancante | Nessun ECG da più di 3 secondi |
| `hr_notifications_missing` | Battito mancante | Nessun battito da più di 4 secondi |
| `reconnect_requested` | Riconnessione richiesta | Battito fermo da più di 12 secondi |
| `mac_clock_changed` | Ora del computer cambiata | Differenza di N s; i tempi registrati non cambiano |
| `rr_time_reanchor` | Orario degli R-R riallineato | Pausa nei dati dalla fascia |
| `hrv_late_rr` | R-R arrivato tardi | Resta nel file, non entra nell'HRV di quella finestra |
| `sensor_clock_reset` | Orologio della fascia ripartito | - |
| `ecg_gap_or_clock_discontinuity` | Salto nell'ECG | Manca un tratto o è cambiato l'orologio della fascia |

| Testo scritto in `detail` (`disconnected` ed errori) | A video |
|---|---|
| `The strap disconnected` | La fascia si è disconnessa |
| `The strap stopped sending data` | La fascia ha smesso di inviare dati |
| `No usable data, reconnecting` | La fascia ha smesso di inviare dati utili |
| `Bluetooth turned off` | Il Bluetooth è stato spento |
| `Bluetooth is no longer available` | Il Bluetooth non è più disponibile |
| `Bluetooth communication error` | Errore di comunicazione con la fascia |
| `Polar measurement command timed out. Disconnect and retry.` | Il comando ECG non ha avuto risposta |
| `Polar ECG command rejected. Close other sensor apps and reconnect.` | Comando ECG rifiutato: chiudi le altre app che usano la fascia |
| `Polar ECG service missing. Check that this is an H10 with current firmware.` | Servizio ECG Polar assente |
| `Connection setup timed out; retrying.` | ECG non pronto in tempo: collegamento da rifare |
| `Unsupported/truncated ECG frame (expected Polar raw type 0)` | Pacchetto ECG non leggibile |
| `Truncated HR packet` | Pacchetto del battito non leggibile |

- Un testo diverso da questi (per esempio il motivo di macOS in una notte registrata con PolarPAP) si mostra com'è scritto, in inglese.
- Il solo `Disconnected` delle notti già registrate non aggiunge nulla.
- In Consultazione la riga "Interruzione" antepone il motivo: "<motivo>. 2 min 30 s, fascia ricollegata da sola", e allo stesso modo con "Fascia non ricollegata" e "Fine non nota".

## Limiti

- Su Mac, spegnendo il Bluetooth la riga `disconnected` dice "La fascia si è disconnessa"; il Bluetooth spento compare nella riga `bluetooth_state` successiva.
- "Scollegata a mano" non serve: durante una registrazione non si può scollegare.
- "Eventi recenti" continua a partire dall'avvio della registrazione (PP-23).

## Casi da controllare

- Dettaglio vuoto, sconosciuto o malformato (`wall-minus-monotonic-anchor-ns=abc`): nessun errore, si mostra il testo com'è.
- Nome di evento mai visto: resta "Avviso tecnico".
- Scarto che porta l'inizio al giorno prima: la data cambia.
- Sessione interrotta: la fine, originale e spostata, è "non disponibile".
- Notte del cambio d'ora: data e ora seguono il fuso, lo scarto resta in secondi.

## Attività 1: testi degli eventi

**File:** nuovo `app/src-tauri/src/event_text.rs` e riga in `lib.rs`; `view.rs` (`events`), `log.rs` (`events`), `ble.rs` (`Event`, `event_text`), `app/ui/app.js` (`events`). Test: `app/src-tauri/tests/event_text.rs`, `tests/view.rs`, `tests/log.rs`.

**Interfaccia:** `pub fn technical(name: &str, detail: &str) -> Option<(&'static str, String)>` (titolo, dettaglio) per gli undici eventi; `pub fn reason(detail: &str) -> Option<String>` per la seconda tabella, `None` per vuoto e `Disconnected`. `Event` in `ble.rs` riceve `titolo: Option<&'static str>`; la pagina usa `e.titolo ?? EVENTS[e.nome] ?? "Avviso tecnico"`.

- [ ] Test `gli_eventi_tecnici_hanno_titolo_e_dettaglio`: le righe delle due tabelle, i casi malformati, un nome sconosciuto che dà `None`. Verificare che fallisca.
- [ ] In `tests/view.rs`: la riga `03:02:00` che oggi attende "Avviso tecnico" resta tale solo se il nome è sconosciuto; aggiungere righe per due eventi tecnici. In `tests/log.rs`: la riga "Interruzione" con un motivo noto e con `Disconnected`. Verificare che fallisca.
- [ ] Scrivere il codice minimo, `cargo test --locked` verde, commit.

## Attività 2: motivo della disconnessione

**File:** `app/src-tauri/src/ble.rs`. Test: nel modulo `tests` dello stesso file.

**Interfaccia:** `End` riceve `reason: &'static str`, il testo per il file. `lost_link(screen, reason)`; per `End::new(screen, Some(log))` il motivo è `log`. `lost` passa `end.reason` a `disconnected`. `drop_link` resta com'è.

- [ ] Test `il_collegamento_perso_scrive_il_motivo`: in registrazione, `lost(generation, lost_link("...", "The strap disconnected"))` produce in `000_events.csv` la riga `disconnected,The strap disconnected`. Verificare che fallisca.
- [ ] Scrivere il codice minimo, test verdi, commit.

## Attività 3: date nell'anteprima dello Shift

**File:** `shift_view.rs`, `app/ui/index.html` (riquadro `cons-shift`), `app/ui/esporta.js`. Test: `tests/shift_view.rs`.

**Interfaccia:** `OffsetPreview` riceve `inizio` e `fine: Option<String>` (originali); tutti e quattro nel formato `%d/%m/%Y %H:%M:%S`. A video due righe, "Inizio" e "Fine", con le colonne "Originale" e "Con lo scarto".

- [ ] Aggiornare `anteprima_dallo_scarto` con date e ore (le attese cambiano per specifica): inizio `15/01/2026 22:15:00`, con 150 s `15/01/2026 22:17:30`, fine `16/01/2026 05:58:50`; aggiungere uno scarto di `-86400` che dà `14/01/2026 22:15:00`. Verificare che fallisca.
- [ ] Scrivere il codice minimo, test verdi.
- [ ] Controllo a video con una sessione sintetica: scarto zero, positivo, negativo oltre la mezzanotte, valore non valido. Commit.

## Chiusura

- [ ] `docs/parita.md`: le righe PP-26 diventano coperte e il motivo è descritto secondo A1. `app/README.md`: prova a mano di eventi e Shift.
- [ ] `./test.command`, `./Tests/golden.command`, `node --test app/ui-tests/*.test.js`, `cargo test --locked`.
- [ ] PR con `Closes #57` e revisione indipendente sul commit finale.
