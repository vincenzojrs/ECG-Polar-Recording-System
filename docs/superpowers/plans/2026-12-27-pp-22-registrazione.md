# PP-22: cartella, conteggio verso lo stop e messaggi - piano

> **Per gli agenti:** `subagent-driven-development`; un subagente economico scrive con `tdd` e `ponytail`, un revisore indipendente usa `ponytail-review` (AGENTS.md).

In parole semplici: la cartella scelta viene ricordata, durante un disturbo si vede quanto manca allo stop, e ogni stato ha il suo titolo.

**Obiettivo:** issue #36. Parte da `main` dopo PP-21 (stessi file).

**Riferimento:** `docs/design/brief.md` capitoli 4.1 e 5, `docs/design/wireframe/Reg-*.html`.

## Vincoli

- File di sessione `schema_version` 1 invariati.
- Nessuna dipendenza nuova: preferenza con `serde_json` nella cartella di configurazione di Tauri; "Mostra nella cartella" con `open -R` (Mac) ed `explorer /select,` (Windows, non provato), percorso passato come argomento, mai in una shell.
- Si mostra solo la cartella scelta o quella di una sessione creata dall'app: il comando non accetta percorsi dalla pagina.
- Testi presi dal capitolo 5 del brief.

## Attenzione in revisione

1. Cartella predefinita cancellata o su un disco scollegato: "Scegli la cartella", Avvia spento.
2. File di preferenza illeggibile: l'app parte come al primo avvio.
3. Cartella scelta "solo per la prossima": dopo quella registrazione torna la predefinita.
4. Tratto buono sotto 1 minuto: il conteggio a video resta, come quello del motore.
5. Fascia scollegata durante il conteggio: il conteggio continua.

## Attività 1: cartella

**File:** nuovo `app/src-tauri/src/folder.rs`, `ble.rs`, `main.rs`; test `tests/folder.rs`.

**Interfacce:** `load(config_dir: &Path) -> Option<PathBuf>` (solo se la cartella esiste), `save(config_dir: &Path, folder: &Path) -> io::Result<()>`; `App::set_folder(folder: PathBuf, predefinita: bool)`; comandi `choose_folder`, `change_folder(predefinita)`, `reveal(che: "cartella" | "originale" | "copia")`.

**Test prima:** `salva_e_rilegge`, `cartella_mancante_non_si_usa`, `file_illeggibile_vale_nessuna_scelta`, `solo_la_prossima_torna_alla_predefinita`.

## Attività 2: conteggio e stati

**File:** `quality.rs`, `recorder.rs`, `ble.rs`; test `tests/quality.rs`, `tests/recorder.rs`.

**Interfacce:** `Quality::good_since() -> Option<i64>` (accanto a `counting_since`); `Registration.non_valido_s: Option<i64>`, `buono_da_s: Option<i64>`; evento solo in memoria "Errore di scrittura" in `recent_events`.

**Test prima:** `conteggio_uguale_a_quello_dello_stop`, `breve_tratto_buono_non_azzera`, `errore_di_scrittura_compare_tra_gli_eventi`.

## Attività 3: schermata

**File:** `app/ui/`, `app/README.md`.

Titoli e testi per registrazione, rumore, contatto assente, ritorno breve, stop automatico, errore di scrittura; finestra "Cambia cartella" con la casella "Rendila predefinita"; "Mostra nella cartella". L'etichetta della fascia non deve più dipendere dal testo del titolo di stato: lo snapshot espone `pronta`/`riconnessione` come valore.

**Verifica:** `cargo test --locked`, `./test.command`, schermate con dati inventati, tastiera; prova del proprietario su Mac (cartella ricordata, "Mostra nella cartella", conteggio con la fascia staccata).

## Decisione del proprietario (piano approvato il 27/12/2026)

La cartella predefinita si salva in `preferenze.json`, nella cartella di configurazione dell'app, con il solo campo `cartella`.
