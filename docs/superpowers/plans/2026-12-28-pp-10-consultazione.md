# PP-10: consultazione in sola lettura - piano

> **Per gli agenti:** `subagent-driven-development`; un subagente economico scrive con `tdd` e `ponytail`, un revisore indipendente usa `ponytail-review` (AGENTS.md).

In parole semplici: una nuova sezione dell'app apre le notti già registrate e ne mostra elenco, grafici, eventi e annotazioni, senza poter toccare i file. Quasi tutto il lavoro (leggere, calcolare, scegliere i testi) si controlla con test automatici. Lo schermo serve solo per le ultime due attività.

**Obiettivo:** issue #12.

**Architettura:** il motore Rust legge i file, prepara curve già ridotte alla larghezza del grafico e decide i testi. La pagina disegna soltanto. Lo stato della consultazione è separato da quello della registrazione, con un blocco proprio.

**Riferimento:** `docs/design/brief.md` capitoli 4, 4.2, 5 e 6; `docs/design/wireframe/Cons-*.html`; `docs/design/stile.md`; misure in `docs/stato-dell-arte.md`.

**Partenza:** da `main` dopo le PR #37 (PP-21) e #38 (PP-22), che toccano gli stessi file. Se non sono ancora unite, da `feat/pp-22-registrazione`, con la PR verso quel ramo. I blocchi della issue (#5, #9) sono chiusi.

## Decisioni da approvare

Nessuna attività parte prima dell'ok. Se una risposta cambia, cambia solo l'attività indicata.

| N. | Domanda | Consiglio | Attività |
|---|---|---|---|
| 1 | **Dipendenza nuova.** Per leggere gli ZIP serve la libreria `zip` (licenza MIT). Alternative: scrivere noi il lettore, oppure rimandare gli ZIP | Sì a `zip` 9, senza funzioni predefinite, con la sola `deflate-flate2-zlib-rs`. Un lettore nostro costerebbe di più e sbaglierebbe più facilmente | 5 |
| 2 | **Formati persistenti.** Salvare su disco un indice per riaprire più in fretta? E ricordare l'ultima cartella consultata? | No a entrambi: nessun file nuovo, `preferenze.json` invariato. Consultazione parte dalla cartella delle registrazioni, se c'è. L'indice si ripropone solo se le misure superano 2 secondi | 2, 4 |
| 3 | **Confine con PP-11.** Il wireframe ha anche 30 e 10 secondi con i campioni originali, che sono il ticket #13 | Qui l'intervallo minimo è 5 minuti e l'ECG è sempre "Panoramica ridotta". 30 e 10 secondi arrivano con PP-11 | 3, 6 |
| 4 | **Sessione chiusa per errore di scrittura** (`write_error`): il brief non dice come mostrarla | Stato "Chiusa per errore di scrittura", livello attenzione. Si apre e si consulta come le altre | 1, 3 |
| 5 | **HRV sugli R-R filtrati.** I file contengono SDRR, RMSSD e pNN50 filtrati, ma l'R-R medio solo grezzo. Il wireframe non lo distingue | Mostrare sempre l'R-R medio del file con la scritta "da R-R grezzi". Non si calcola un valore nuovo | 3, 6 |
| 6 | **Direzione grafica.** | Struttura del wireframe e soli token esistenti: curve in `dato-rosa`, annotazioni in azzurro, interruzioni tratteggiate, dati non validi a righe oblique, sempre con la scritta. Nessun colore nuovo | 6, 7 |
| 7 | **Una o due PR.** La regola è una PR per ticket | Due, come eccezione: la prima (attività 1-5, `Part of #12`) non cambia nulla a video e si unisce senza prove a schermo; la seconda (6-7, `Closes #12`) aspetta la tua verifica | tutte |

Scelte minori già prese nel piano, da correggere se non vanno:

- Una curva si spezza al cambio di collegamento, dopo 3 secondi senza ECG e dopo 4 senza battito o R-R: le soglie con cui il registratore segna già le mancanze.
- "Interruzione" è un tratto da `disconnected` a `connected`. Se la sessione finisce con la fascia scollegata, l'interruzione conta; il totale arriva alla fine della sessione, o è "non disponibile" se la sessione è interrotta.
- "Dati non validi" nei grafici va dall'ora di `invalid_data_start` a quella di `invalid_data_end`: circa 5 secondi dopo l'inizio reale.

## Vincoli

- Nessun file scritto o modificato, nemmeno temporaneo: gli ZIP si leggono a flusso, senza estrarli.
- File di sessione `schema_version` 1 invariati. `Sources/` non cambia.
- Nessun percorso arriva dalla pagina: solo identificativi dell'elenco e finestre di sistema.
- Dato assente: "non disponibile", mai zero. I buchi non si colmano.
- L'HRV porta sempre "Battiti NN non verificati. Non per diagnosi."
- Ore nel fuso della sessione (`time_zone`). Se il nome non è valido, vale `utc_offset_at_start_s`.
- Testi dal capitolo 5 del brief, trattino `-`, niente emoji. Solo dati sintetici.

## Attenzione in revisione

1. Ultima riga troncata da un arresto forzato: un orario tagliato è ancora un numero valido. Una riga finale senza a capo si scarta sempre.
2. Copia con scarto: `since_unix_ns` nel dettaglio degli eventi resta all'orario originale. Si usa solo l'ora della riga.
3. Un orario assurdo in un file non deve far riservare memoria enorme: la panoramica è un elenco dei soli tratti presenti.
4. Seconda sessione aperta mentre la prima si carica, o "Chiudi sessione" durante il caricamento: vince l'ultimo comando.
5. ZIP creato dal Finder: le voci `__MACOSX/` e `._*` si ignorano.
6. Notte con il cambio dell'ora: "02:30:00" può esistere due volte. Vale la prima dopo l'inizio.

## File

| File | Compito |
|---|---|
| `app/src-tauri/src/csv.rs` (nuovo) | lettura CSV a flusso, estratta da `shift.rs` |
| `app/src-tauri/src/source.rs` (nuovo) | file di una sessione, da cartella o ZIP |
| `app/src-tauri/src/sessions.rs` (nuovo) | elenco e riepilogo |
| `app/src-tauri/src/night.rs` (nuovo) | caricamento di una notte |
| `app/src-tauri/src/view.rs` (nuovo) | intervalli, curve ridotte, tabelle e testi |
| `app/src-tauri/src/library.rs` (nuovo) | elenco corrente e sessione aperta |
| `shift.rs`, `recorder.rs`, `ble.rs`, `main.rs`, `lib.rs` | collegamenti |
| `app/ui/consultazione.js` (nuovo), `index.html`, `app.js`, `style.css` | schermata |

Per ogni attività: test rosso, modifica minima, `cargo test --locked` verde, commit.

# Prima parte: senza schermo

## Attività 1: elenco

**File:** `csv.rs`, `source.rs`, `sessions.rs`, `shift.rs`; test `tests/csv.rs`, `tests/sessions.rs`.

**Interfacce:**
- `csv::read(input: &mut dyn BufRead, name: &str, row: &mut dyn FnMut(Vec<String>) -> io::Result<()>) -> io::Result<()>`, con gli errori di oggi; `shift.rs` la usa.
- `Source::{Folder(PathBuf), Zip { archive: PathBuf, prefix: String }}` con `names() -> io::Result<Vec<String>>` e `read(name: &str, f: &mut dyn FnMut(&mut dyn BufRead) -> io::Result<()>) -> io::Result<()>`. La variante `Zip` arriva con l'attività 5.
- `sessions::scan(path: &Path, recording: Option<&Path>) -> io::Result<Vec<Summary>>`, dalla più recente.
- `Summary { source, name: String, start_ns: Option<i64>, end_ns: Option<i64>, state: State, device: String, zone: TimeZone, interruptions: Interruptions { count: usize, total_ns: Option<i64> }, auto_stop_ns: Option<i64>, unreadable: Vec<String> }`.
- `State::{Completed, Interrupted, WriteError, Recording, Unreadable}`. `Recording` solo se il percorso è quello passato in `recording`; altrimenti `status` "recording" vale `Interrupted`.

Per restare rapido l'elenco legge solo `session.json`, i file eventi e l'intestazione degli altri CSV. Le cartelle senza `session.json` si ignorano. `session.json` non valido o `schema_version` diverso da 1: `Unreadable`, non si apre.

**Test prima:**
- `elenco_dalla_piu_recente`, `cartella_di_una_sola_sessione`, `cartella_vuota_senza_errori`.
- `interrotta_se_non_e_quella_in_corso`: stessa cartella, `Interrupted` con `None` e `Recording` con il suo percorso.
- `due_disconnessioni_di_fila_sono_una_interruzione`: `disconnected` a 10 s e 20 s, `connected` a 40 s: `count == 1`, `total_ns == Some(30_000_000_000)`.
- `scollegata_alla_fine`: conta 1; totale fino alla fine se completata, `None` se interrotta.
- `json_rovinato_resta_in_elenco`, `intestazione_rovinata_segnalata`: `unreadable == ["001_rr.csv"]`.
- I test di `tests/shift.rs` e `tests/golden.rs` passano senza modifiche.

## Attività 2: caricare una notte

**File:** `night.rs`; test `tests/night.rs`, `tests/night_time.rs`.

**Interfacce:**
- `Night::load(summary: Summary) -> io::Result<Night>`.
- `Night { summary, hr: Vec<Point>, rr: Vec<Point>, ecg: Vec<Bucket>, hrv: Vec<HrvRow>, events: Vec<EventRow>, annotations: Vec<Note>, unreadable: Vec<String>, last_ns: Option<i64> }`.
- `Point { ns: i64, value: f64, segment: u32 }`; `Bucket { ns: i64, min: f32, max: f32, segment: u32 }`, uno ogni 100 ms con dati, in mV.
- `HrvRow` ha i campi del CSV, con `Option<f64>` per i valori vuoti. `EventRow { ns, name, detail }`. `Note { start_ns, end_ns: Option<i64>, kind, text, quality }`.

Colonne cercate per nome. Al massimo 4 thread, un file per volta ciascuno, per non togliere tutto il processore a una registrazione. L'ECG si legge riga per riga senza il lettore generale. I file orari possono sovrapporsi: alla fine si ordina per ora.

Regole per i file rovinati:
- riga non valida: il file intero è illeggibile, gli altri restano; se è `NNN_rr.csv` si ignora anche `NNN_hrv.csv`, come dice il brief;
- in una sessione interrotta, nell'ultima ora, si tengono le righe prima di quella rovinata;
- file mancante in un'ora: illeggibile, salvo l'ultima ora di una sessione interrotta.

**Test prima:**
- `la_panoramica_conserva_i_picchi`: un solo campione a 2 mV tra zeri dà un `Bucket` con `max == 2.0`.
- `riga_finale_troncata_scartata`: `17900000` a fine file, senza a capo, non diventa un punto.
- `orario_assurdo_non_riserva_memoria`: due campioni a 200 anni di distanza danno 2 `Bucket`.
- `file_rovinato_lascia_gli_altri`: `001_rr.csv` rovinato, HRV dell'ora 1 assente, battito presente.
- `interrotta_fino_all_ultimo_dato`: `last_ns` è l'ora più recente tra tutti i file.
- `annotazioni_istante_e_intervallo`, `senza_annotazioni`, `nota_con_virgola_e_virgolette`.
- `nessun_file_cambia`: contenuto, date e nomi uguali prima e dopo `scan` e `load`; su Unix funziona anche con cartella in sola lettura.

**Tempi:** `tests/night_time.rs`, `#[ignore]`, crea con `SessionWriter` una notte sintetica di 9 ore (circa 570 MB) e verifica `load` più una vista completa entro 2 secondi, anche la prima volta; stampa i tempi dell'elenco di 30 sessioni. Comando: `cargo test --release --locked --test night_time -- --ignored --nocapture`. Esito e memoria di picco vanno nella PR. Oltre 2 secondi: ci si ferma e si torna alla decisione 2.

## Attività 3: intervalli, curve e testi

**File:** `view.rs`; test `tests/view.rs`. Dopo la 2.

**Interfacce:**
- `range(night: &Night, da: &str, a: &str) -> Result<(i64, i64), String>` da `hh:mm:ss`; `A` prima di `Da` vale il giorno dopo. Errori: formato, fuori dalla notte, meno di 5 minuti.
- `chart(night: &Night, from_ns: i64, to_ns: i64, columns: usize, hrv: Metric, screened: bool) -> Chart`; `columns` limitato tra 100 e 4000. `Metric::{Rmssd, Sdrr, MeanRr, Pnn50}`.
- `Chart { da_ms, a_ms, tacche: Vec<Tacca { ms, testo }>, battito, rr, hrv, ecg: Curva, segni: Vec<Segno>, finestre: Vec<Finestra> }`; `Curva { tratti: Vec<Vec<[f64; 3]>>, basso: f64, alto: f64 }` con punti `[ms, minimo, massimo]`; `Segno { tipo: "interruzione" | "non_valido" | "annotazione", da_ms, a_ms: Option<i64>, testo }`.
- `detail(night: &Night) -> Detail`: giorno ("15-16 gennaio 2026"), titolo, testo e livello dello stato, durata, battito medio, interruzioni, fascia, fuso, eventi e annotazioni pronti per le tabelle.

Se valgono più stati insieme, il titolo segue quest'ordine: errore di scrittura, interrotta, file illeggibile, stop automatico, buchi nei dati, da ZIP. Gli altri restano sotto, con il loro testo. Livello informazione, tranne errore di scrittura, interrotta e file illeggibile (attenzione).

Eventi con i nomi del wireframe ("Collegamento perso", "Ricollegata"), gli altri come in Registrazione. `invalid_data_end` con dettaglio `session_closed` non dice "di nuovo valido", ma "Tratto non valido fino alla chiusura". I dettagli interni in inglese non si mostrano. Tipo `manual`: "Manuale"; gli altri tipi come scritti.

Filtrati: valori solo se `usable_heuristic`, con motivo ("interruzione", "finestra incompleta", "copertura sotto il 90 %", "troppi R-R segnalati"). Grezzi: i valori presenti nel file.

**Test prima:**
- `un_buco_spezza_la_curva`, `cambio_di_collegamento_spezza_la_curva`, `picco_isolato_resta_nella_riduzione`.
- `nessun_dato_curva_vuota`: `tratti` vuoto, nessuno zero.
- `da_a_oltre_mezzanotte`, `ora_ripetuta_al_cambio_dell_ora`, `intervallo_troppo_corto_rifiutato`.
- `fuso_non_valido_usa_lo_scarto_iniziale`, `giorno_a_cavallo_del_mese`: "31 gennaio - 1 febbraio 2026".
- `copia_con_scarto_segna_il_rumore_all_ora_della_riga`.
- `interrotta_durata_non_disponibile`, `stop_automatico_dice_perche`, `piu_stati_insieme`.
- `filtrati_non_usabili_con_motivo`, `r_r_medio_dichiarato_grezzo`.

## Attività 4: sessione aperta e comandi

**File:** `library.rs`, `recorder.rs`, `ble.rs`, `main.rs`; test `tests/library.rs`. Dopo la 3.

**Interfacce:**
- `Library` (gestita da Tauri accanto ad `App`): `list(&self, path: &Path, recording: Option<&Path>) -> Result<Listing, String>`, `open(&self, id: u64) -> Result<Detail, String>`, `open_path(&self, path: &Path) -> Result<Detail, String>`, `chart(...) -> Result<Chart, String>`, `close(&self)`, `reveal_path(&self) -> Option<PathBuf>`. Gli `id` non si riusano.
- `App::recording_folder() -> Option<PathBuf>`: legge e rilascia subito il blocco della registrazione. `App::folder() -> Option<PathBuf>` per la cartella iniziale.
- Comandi `(async)`: `list_sessions`, `choose_sessions` (finestra di sistema), `open_session(id)`, `open_last` (la sessione appena chiusa, da `App::reveal_path("originale")`), `session_chart(da, a, colonne, valore, filtrati)`, `close_session`, `reveal_session`. Il codice che apre il Finder diventa una funzione comune con `reveal`.

Letture e calcoli avvengono fuori da ogni blocco. `open` prende un numero d'ordine e salva il risultato solo se è ancora l'ultimo.

**Test prima:**
- `l_ultima_apertura_vince`, `chiusa_durante_il_caricamento_resta_chiusa`.
- `la_sessione_in_registrazione_non_si_apre`, `id_di_un_elenco_vecchio_rifiutato`.
- `un_nuovo_elenco_lascia_aperta_la_sessione`, `cartella_sparita_da_un_errore`.
- `elencare_non_ferma_la_registrazione`: mentre un thread elenca 30 sessioni, un `Recorder` sintetico scrive; alla fine non manca nessuna riga. L'assenza di blocchi in comune la controlla il revisore: `Library` non riceve `App`.

## Attività 5: archivi ZIP

**File:** `source.rs`, `Cargo.toml`, `Cargo.lock`; test `tests/zip.rs`. Dipende dalla decisione 1.

`scan` accetta un file `.zip`: ogni cartella interna (o la radice) con `session.json` è una sessione, anche più d'una. Ogni thread apre l'archivio per conto suo. Un archivio protetto da password o rovinato dà un errore in italiano. `session.json` oltre 1 MB è rifiutato.

**Test prima:** `zip_uguale_alla_cartella` (stesso `Chart`), `zip_con_piu_sessioni`, `voci_del_finder_ignorate`, `zip_rovinato_da_un_errore`, `zip_non_lascia_file` (cartella dell'archivio identica prima e dopo).

**Verifica:** i tempi dell'attività 2 anche su ZIP, riportati nella PR. La issue non fissa un limite per gli ZIP. La build Windows dei controlli automatici passa.

**Fine della prima PR:** `./test.command`, `./Tests/golden.command`, `cargo test --locked`. Il menu Consultazione resta spento: a video non cambia nulla e non serve la prova del proprietario.

# Seconda parte: schermata

## Attività 6: menu, elenco e dettaglio senza grafici

**File:** `index.html`, `consultazione.js`, `app.js`, `style.css`, `app/README.md`.

- Menu: Registrazione e Consultazione attive. L'avviso di registrazione in corso si vede da Consultazione, con stato, durata, scarto e "Vai alla registrazione"; anche stop automatico ed errori di salvataggio.
- "Sessione aperta" nel menu, con "Chiudi sessione". Dopo lo stop, "Apri in Consultazione".
- Stati di `Cons-Nessuna`, `ElencoVuoto`, `Elenco`, `Caricamento`, `Dettaglio`, `Eventi`, `Interrotta`, `FileIlleggibile`, `ChiusaPerStop`, `DaZIP`; tabella delle finestre HRV.
- Non si mettono i comandi verso Postprocessing e Shift, che non esistono ancora.
- L'aggiornamento ogni 200 ms della registrazione non ridisegna Consultazione e non sposta il focus.

## Attività 7: grafici

**File:** `consultazione.js`, `index.html`, `style.css`. Dopo la 6.

Quattro grafici in `canvas` con la stessa scala dei tempi. Ampiezza: Tutta la notte, 1 ora, 5 minuti; Da, A, Mostra, Precedente, Successivo; trascinamento per ingrandire. Da e A sono l'alternativa da tastiera. Segni con la scritta sopra; colori solo dai token. Una risposta superata da una richiesta più recente si scarta.

**Verifica delle attività 6 e 7, senza il proprietario:** pagina in Chromium con risposte inventate e la CSP dell'app; tutti gli stati a 900, 1120 e 1440 px, chiaro e scuro; percorso da tastiera; nessun errore in console né scorrimento orizzontale. Schermate nella PR.

**Prova del proprietario (circa 10 minuti, passi in `app/README.md`):** aprire una cartella e uno ZIP, una sessione interrotta, ingrandire un tratto, aprire l'elenco durante una registrazione.

## Rischi

- **Tempi:** l'app attuale impiega circa 3,9 secondi e oltre 1 GB di memoria. Lettura in parallelo e panoramica compatta dovrebbero bastare, ma va misurato: per questo i tempi stanno nell'attività 2, prima di costruire il resto.
- **Copia con scarto:** estrarre il lettore CSV tocca `shift.rs`. Lo coprono i test di confronto esistenti.
- **Registrazione avviata da PolarPAP (Swift) nella stessa cartella:** questa app non la riconosce e la mostra "Interrotta". Si legge soltanto, quindi non fa danni; va scritto nei limiti del README.
- **Tornare indietro:** si annulla la PR. Nessun file dell'utente è stato creato o cambiato.

## Copertura della issue

| Criterio | Dove |
|---|---|
| Nessun file scritto o modificato | attività 2 e 5 (`nessun_file_cambia`, `zip_non_lascia_file`) |
| Sessione interrotta aperta e segnalata | attività 1, 2, 3; a video 6 |
| Circa 600 MB, grafici entro 2 secondi | attività 2 (misura); disegno nella 7 |
| L'elenco non rallenta la registrazione | attività 1 e 4; prova del proprietario |
