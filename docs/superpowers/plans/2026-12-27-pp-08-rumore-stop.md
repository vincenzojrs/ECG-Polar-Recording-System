# PP-08: rumore e stop automatico - piano

> Per gli agenti: ciclo di `AGENTS.md` (sviluppatore con `tdd` e `ponytail`, revisore indipendente sul commit finale). Passi con casella `- [ ]`.

**Obiettivo:** la nuova app riconosce i dati non validi e dopo 15 minuti chiude la sessione da sola.

**Architettura:** un modulo puro `quality.rs` giudica il segnale; `Recorder` lo interroga a ogni passo, scrive gli eventi e chiede lo stop con una `Action`; `ble.rs` lo esegue e scollega la fascia.

**Specifica:** issue #10 (PP-08), più le scelte del proprietario riportate sotto.

## Vincoli

- `schema_version` 1 invariato: nessuna colonna, file o campo nuovo. Solo tre nomi di evento nuovi.
- Nessuna dipendenza nuova. `Sources/` non cambia.
- Interfaccia in italiano con gli stili esistenti; testi nei file in inglese, come oggi.
- Solo dati sintetici.

## Regole

| Regola | Valore |
|---|---|
| Blocco giudicato | 130 campioni ECG (1 secondo) |
| Rumore | mediana delle differenze assolute tra campioni vicini > 100 µV |
| Linea piatta | tutti i campioni del blocco identici |
| Contatto | ultimo pacchetto del battito con contatto `false` (assente non conta) |
| Dati mancanti | nessun ECG da più di 3 s |
| Inizio di un tratto non valido | 5 s non validi di fila |
| Fine del tratto | 5 s validi di fila |
| Azzeramento del conteggio | 60 s dalla fine del tratto senza un nuovo tratto |
| Stop | tratto aperto e 15 min dall'inizio del primo tratto del conteggio |

Precedenza dei motivi: `no_contact`, `missing_data`, `flat`, `noise`. Un tratto conserva il motivo iniziale.

Eventi:

- `invalid_data_start`: `reason=<motivo>; since_unix_ns=<inizio>`
- `invalid_data_end`: `since_unix_ns=<ritorno dei dati validi>`; a sessione chiusa con tratto aperto, `session_closed`
- `auto_stop`: `15 minutes without valid data; since_unix_ns=<inizio conteggio>`, seguito dal solito `recording_stopped`; stato `completed`

L'ora della riga è quella in cui l'app decide; l'inizio reale sta in `since_unix_ns`.

## Due scelte approvate dal proprietario

1. **5 secondi anche per aprire un tratto.** Con l'apertura al primo secondo cattivo e il conteggio dal primo dato non valido, un disturbo di un secondo ogni 50 avrebbe fermato una notte buona dopo 15 minuti.
2. **Il confronto con Swift ignora i tre eventi nuovi.** I pacchetti di riferimento contengono contatto assente e ECG mancante, e l'app Swift non scrive questi eventi. Il test toglie solo quelle tre righe; tutto il resto resta identico byte per byte. Il replay ignora la richiesta di stop, quindi la sessione di riferimento non si chiude prima.

## Casi da non sbagliare

- Disturbi isolati per tutta la notte: nessun tratto, nessuno stop (compito 1).
- Mac in stop oltre 15 minuti, con un pacchetto ECG elaborato prima del passo: il buco conta lo stesso (compito 1).
- Fascia mai più trovata: lo stop arriva, finiscono i tentativi e il Mac può riposare (compiti 2 e 3).
- Stop manuale a tratto aperto: la fine è negli eventi (compito 2).
- Nuova registrazione dopo uno stop automatico: conteggio da zero (compito 2).

---

### Compito 1: giudizio del segnale

**File:** nuovo `app/src-tauri/src/quality.rs`; `app/src-tauri/src/lib.rs` (`pub mod quality;`); nuovo `app/src-tauri/tests/quality.rs`.

**Produce:**

```rust
pub enum Reason { NoContact, MissingData, Flat, Noise }   // as_str(): no_contact, missing_data, flat, noise
pub enum Change { Started { reason: Reason, since: i64 }, Ended { since: i64 } }

impl Quality {                                            // Default
    pub fn start(&mut self, now: i64);                    // azzera tratto e conteggio
    pub fn samples(&mut self, now: i64, uv: &[i32]) -> Option<Change>;
    pub fn contact(&mut self, contact: Option<bool>);
    pub fn link_reset(&mut self);                         // svuota blocco e contatto, non il conteggio
    pub fn step(&mut self, now: i64) -> Option<Change>;
    pub fn invalid(&self) -> Option<Reason>;              // motivo del tratto aperto
    pub fn counting_since(&self) -> Option<i64>;
    pub fn expired(&self, now: i64) -> bool;
}
```

`samples` controlla il buco rispetto al pacchetto precedente prima di aggiornare l'ora.

- [ ] **Test che falliscono.** Segnali sintetici: regolare = base alternata 0/10 µV con un picco di 1000 µV ogni 130 campioni; rumore = -300/+300 alternati; piatto = 5 costante.
  - `ecg_regolare_e_valido`: 20 minuti, nessun `Change`, `expired` falso.
  - `rumore_piatto_contatto_e_dati_mancanti_aprono_un_tratto`: un caso per motivo; `Started` a 5 s con `since` all'inizio del disturbo.
  - `soglia_del_rumore`: differenze di 100 µV valide, di 101 µV no.
  - `il_tratto_si_chiude_dopo_5_secondi_buoni`: nessun `Ended` a 4 s; `Ended` a 5 s.
  - `stop_a_15_minuti_non_prima`: `expired` falso a 14:59, vero a 15:00.
  - `un_buon_tratto_sotto_il_minuto_non_azzera`: 59 s buoni conservano `counting_since`; 60 s lo azzerano.
  - `disturbi_isolati_non_contano`: 1 s di rumore ogni 50 s per 20 minuti, nessun `Change`.
  - `il_buco_conta_anche_se_il_pacchetto_arriva_prima_del_passo`: ECG, salto di 20 minuti, `samples`, `step`: `expired` vero.
- [ ] Eseguire `cargo test --locked --test quality` da `app/src-tauri/`: fallisce perché il modulo manca.
- [ ] Scrivere `quality.rs`.
- [ ] Stesso comando: superato.
- [ ] Commit `PP-08: giudizio del segnale`.

### Compito 2: eventi e stop nel motore

**File:** `app/src-tauri/src/recorder.rs`; `app/src-tauri/tests/recorder.rs`; `app/src-tauri/tests/golden.rs`.

**Consuma:** `Quality` del compito 1.

**Produce:** `Action::AutoStop`; `Recorder::auto_stop(&mut self, now: i64) -> Result<(), String>`; `Recorder::signal_problem(&self) -> Option<Reason>` (solo in registrazione). `tick` restituisce `AutoStop` con precedenza su `Reconnect`. Eventi e conteggio esistono solo in registrazione.

- [ ] **Test che falliscono:**
  - `inizio_e_fine_del_tratto_sono_negli_eventi`: rumore poi regolare; le due righe una volta sola; `signal_problem` torna `None`.
  - `rr_irregolari_con_ecg_regolare_nessun_evento`: R-R alternati 600/1100 ms, nessun `invalid_data_start`.
  - `stop_automatico_a_fascia_scollegata`: `disconnected`, soli `tick`; `AutoStop` a 15:00 dall'ultimo ECG; dopo `auto_stop` stato `completed`, `end_unix_ns` presente, `auto_stop` prima di `recording_stopped`, `recording()` falso.
  - `stop_manuale_chiude_il_tratto`: `invalid_data_end` con `session_closed`.
  - `nuova_registrazione_riparte_da_zero`: nessun `AutoStop` subito dopo il nuovo avvio.
- [ ] `cargo test --locked --test recorder`: i nuovi falliscono.
- [ ] Implementare in `recorder.rs`; `reset_transport` chiama `link_reset`.
- [ ] In `golden.rs` togliere dagli eventi ottenuti le sole righe con `"invalid_data_start"`, `"invalid_data_end"`, `"auto_stop"` prima del confronto.
- [ ] `cargo test --locked`: tutto superato, nessun'altra asserzione modificata.
- [ ] Commit `PP-08: eventi dei tratti non validi e stop automatico`.

### Compito 3: schermo, collegamento e prova

**File:** `app/src-tauri/src/ble.rs`; `app/ui/index.html`, `app/ui/app.js`; `app/README.md`.

- [ ] `App::tick`: su `AutoStop` chiama `auto_stop`, poi `disconnect` (ferma i tentativi), e salva l'avviso in `Inner`; `start_recording` lo cancella.
- [ ] `Registration` espone `segnale: Option<&str>` e `avviso: Option<String>`.
- [ ] Nella scheda Registrazione, con `.msg.warn`:
  - segnale: `Dati non validi: <contatto assente | nessun ECG | segnale piatto | rumore>. Dopo 15 minuti la registrazione si chiude da sola.`
  - avviso: `Registrazione chiusa da sola alle HH:MM: 15 minuti senza dati validi. I file sono salvati.` (ora locale), fino alla registrazione successiva.
- [ ] README, "Prova della registrazione": fascia indossata 5 minuti senza avvisi; fascia staccata, l'avviso compare e sparisce rimettendola; staccata per 16 minuti, la sessione si chiude, il messaggio resta, non si ricollega e il Mac può andare in stop; `invalid_data_*` e `auto_stop` in `000_events.csv` (o nell'ora corrispondente).
- [ ] Verifiche: `cargo test --locked`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `cargo tauri build --bundles app`, `./Tests/golden.command`, `./test.command`; `validate_session.py` su una sessione sintetica con stop automatico.
- [ ] Commit `PP-08: stato del segnale a video e stop automatico`, poi PR con `Closes #10`.

## Limiti

- La soglia di 100 µV è di partenza: solo la prova con la fascia dice se è giusta.
- Un tratto rumoroso sotto i 5 secondi non viene segnalato; resta nei file.
- `ble.rs` non ha test automatici: scollegamento dopo lo stop verificato solo a mano.
- Il motivo dello stop non si rivede dopo aver riaperto l'app: lo mostrerà PP-10.
- Ritorno indietro: revert del merge.
