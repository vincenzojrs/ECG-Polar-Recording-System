# PP-20: layout di Registrazione - piano

> **Per gli agenti:** usare `subagent-driven-development`; un subagente economico scrive con `tdd` e `ponytail`, un revisore indipendente controlla con `ponytail-review` (AGENTS.md).

In parole semplici: la schermata Registrazione prende la forma del wireframe approvato e mostra quattro dati che oggi mancano (ora di inizio, ultimo R-R, segnale, eventi recenti).

**Obiettivo:** issue #33.

**Architettura:** il motore Rust espone i dati mancanti nello snapshot; `app/ui/` viene riscritta nella struttura del wireframe. Nessuna dipendenza nuova.

**Riferimento:** `docs/design/brief.md` e `docs/design/wireframe/Reg-*.html`; `docs/design/stile.md` per l'aspetto.

## Vincoli

- Parte da `main` dopo l'unione della PR #32.
- File di sessione `schema_version` 1 invariati: `./Tests/golden.command` e `cargo test --locked` passano.
- La CSP (`default-src 'self'`) blocca gli stili in linea: dal wireframe si copia la struttura, non il codice.
- Nessun colore scritto a mano: solo i token.
- Testi in italiano, trattino `-`, niente emoji. Dato assente: "non disponibile", mai zero.
- La finestra minima resta 900 px: sotto 1120 px le colonne vanno a capo.
- Consultazione, Postprocessing e Shift: voci di menu disattivate. "Sessione aperta": "Nessuna sessione aperta".
- La nota "Registrazione personale esplorativa: battiti NN non verificati, non per diagnosi." resta (vedi Decisioni).

## Attenzione in revisione

1. Fascia scollegata durante la registrazione: ultimo R-R e contatto tornano "non disponibile", gli eventi restano.
2. Seconda registrazione: eventi, ora di inizio e durata della precedente non restano.
3. Errore di scrittura: durata, ora di inizio ed eventi restano visibili.
4. Molti eventi in una notte instabile: l'elenco in memoria non cresce oltre 20.
5. Focus e menu aperto della fascia non si perdono con l'aggiornamento ogni 200 ms, tabella compresa.

## Attività 1: dati nello snapshot

**File:** `app/src-tauri/src/recorder.rs`, `app/src-tauri/src/ble.rs`; test in `app/src-tauri/tests/recorder.rs` e nel modulo di test di `ble.rs`.

**Interfacce prodotte:**
- `Recorder::recent_events(&self) -> impl Iterator<Item = (i64, &str, &str)>`: ora in ns, nome, dettaglio; dal più recente, al massimo 20, solo in registrazione; si svuota a ogni avvio.
- `Recorder::last_session(&self) -> Option<(i64, i64)>`: inizio in ns e durata in secondi della sessione in corso o dell'ultima chiusa.
- `View.rr_ms: Option<u16>`: ultimo valore di `HrPacket.rr` (unità di 1/1024 s) convertito in ms; `None` quando lo è il battito.
- `Registration.inizio_ms: Option<i64>`, `Registration.eventi: Vec<Event { ora_ms: i64, nome: String, dettaglio: String }>`; `Registration.durata` resta valorizzata dopo la chiusura.

**Test da scrivere prima:**
- `eventi_recenti_partono_dall_avvio`: dopo `start`, il primo elemento è `recording_started`.
- `eventi_recenti_al_massimo_venti`: dopo 30 eventi la lunghezza è 20 e il primo è l'ultimo scritto.
- `un_nuovo_avvio_svuota_gli_eventi`.
- `la_durata_resta_dopo_lo_stop`: stop dopo 90 s, `last_session().unwrap().1 == 90`.
- `rr_in_millisecondi`: `rr = [1024]` dà `Some(1000)`.

Passi: test rosso, modifica minima, `cargo test --locked` verde, commit.

## Attività 2: struttura della schermata

**File:** `app/ui/index.html`, `app/ui/style.css`, `app/ui/app.js`.

Ordine, come in `Reg-Pronta.html`: menu laterale; pannello principale (stato, durata, ora di inizio, Avvia o Ferma) con a fianco lo scarto; fascia e cartella; battito e ultimo R-R (con contatto e segnale dall'avvio); ECG; eventi recenti. In registrazione scarto, fascia e cartella diventano le righe compatte di `Reg-InCorso.html`. Il riquadro "Annotazione" non si mette.

- Durata come nel brief: `1 h 12 min 44 s`. Ora: `hh:mm:ss`.
- "Registra" diventa "Avvia registrazione", "Ferma" diventa "Ferma registrazione".
- Segnale: "Valido" se `registrazione.segnale` è nullo, altrimenti "Non valido" con il motivo.
- Nomi degli eventi a video: `recording_started` Avvio; `recording_stopped` Fine; `auto_stop` Stop automatico; `connected` Fascia collegata; `disconnected` Fascia scollegata; `invalid_data_start` Dati non validi; `invalid_data_end` Segnale di nuovo valido; gli altri "Avviso tecnico". Il dettaglio interno in inglese non si mostra, salvo una frase italiana per i motivi già tradotti in `ble.rs`.
- Si conservano gli `id` e la logica di focus, doppio clic, scarto e copie fallite di `app.js`.

**Verifica** (non ci sono test dell'interfaccia e non si aggiungono dipendenze): pagina in Chromium con snapshot inventati e la CSP dell'app, stati Da cercare, Pronta, In corso, Rumore, Terminata, a 900, 1120 e 1440 px, chiaro e scuro; nessun errore in console né scorrimento orizzontale; percorso da tastiera. Poi prova del proprietario sul Mac con la fascia.

## Decisioni del proprietario (piano approvato il 27/12/2026)

1. La nota su battiti NN e diagnosi, assente nel wireframe, resta in fondo alla pagina.
2. Gli eventi recenti si vedono solo dall'avvio.
