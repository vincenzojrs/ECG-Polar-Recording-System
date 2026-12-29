# PP-24 - Estrarre una sessione aperta da ZIP - piano

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** da una sessione aperta da ZIP, "Estrai in una cartella..." crea la cartella della sessione e la lascia aperta, pronta per annotazioni ed Esporta.

**Architecture:** un modulo Rust `extract` copia i file della sessione in una cartella provvisoria nascosta e la rinomina solo alla fine. `Library` controlla che la sessione sia ancora quella a video e apre la cartella nata. La pagina aggiunge il pulsante nel riquadro "Aperta da archivio ZIP".

**Tech Stack:** Rust (crate `zip` e `uuid` già presenti), Tauri 2, JavaScript senza librerie. Nessuna dipendenza nuova.

**Spec:** issue #43 e `docs/design/brief.md`, riga "Da ZIP"; prototipo `docs/design/prototipo/Cons-DaZIP.html`. La issue cita "Shift e Postprocessing": non esistono più, il pulsante sta in Consultazione.

## Global Constraints

- L'archivio di partenza resta intatto.
- Se l'estrazione fallisce non resta una cartella parziale.
- Non si sovrascrive mai nulla.
- `schema_version` 1 non cambia: i file escono identici byte per byte.
- Testi in italiano, trattino `-`, niente emoji. Solo dati sintetici nei test.

## Comportamento

- Il pulsante apre la scelta della cartella di destinazione. Annullando non succede nulla.
- Lì nasce una cartella con il nome della sessione (quello mostrato in Consultazione; se è il nome dell'archivio, senza `.zip`). Se esiste già: `-2`, `-3`.
- Si estraggono solo i file di quella sessione: quelli direttamente nella sua cartella dentro lo ZIP, non nascosti. `anomalies.csv` compreso, se c'è.
- Alla fine resta aperta la stessa sessione, ora da cartella. L'elenco resta quello dello ZIP.
- Durante l'estrazione il pulsante è disattivato e dice "Estrazione in corso...". Niente barra di avanzamento né annullamento.
- Se intanto si apre o si chiude un'altra sessione, la cartella nasce lo stesso ma non si apre.
- Durante una registrazione non si estrae, come per Esporta: pulsante disattivato con il motivo accanto (deciso dal proprietario in revisione).

## Review Focus

- Disco pieno o permesso negato a metà: errore in italiano, nessuna cartella, nemmeno nascosta.
- Voce rovinata (CRC errato): come sopra.
- Archivio cambiato o cancellato dopo l'apertura: non si estrae.
- Nomi con `\` o `..` (su Windows uscirebbero dalla cartella): l'estrazione fallisce.
- Uscita dall'app a metà: può restare una cartella nascosta `.PolarPAP-extract-*`; l'elenco la ignora. Va scritto nei limiti del README.

## Punti di test da approvare

1. `extract::extract` (integrazione, ZIP sintetici): contenuto, nome, errori.
2. `Library::extract` (integrazione): la sessione resta aperta ed è annotabile.
3. La pagina si prova a mano: non c'è un banco di prova per la finestra.

---

### Task 1: estrazione in una cartella

**Files:**
- Create: `app/src-tauri/src/extract.rs`
- Modify: `app/src-tauri/src/lib.rs`
- Test: `app/src-tauri/tests/extract.rs` (riusa gli aiuti di `tests/zip.rs`, spostati in `tests/common`)

**Interfaces:**
- Produces: `pub fn extract(summary: &Summary, parent: &Path) -> Result<PathBuf, String>`

- [ ] **Step 1: test che falliscono**

| Test | Verifica |
|---|---|
| `estrae_i_file_identici` | stessi nomi e stessi byte della cartella di origine; l'archivio ha byte invariati |
| `solo_la_sessione_scelta` | con due sessioni, cartelle annidate, `__MACOSX` e file nascosti nello ZIP escono solo i file della sessione |
| `non_sovrascrive` | se `notte` esiste, nasce `notte-2` e `notte` resta com'era |
| `archivio_senza_cartella_interna` | la cartella prende il nome dell'archivio senza `.zip` |
| `voce_rovinata_non_lascia_nulla` | errore e destinazione vuota, file nascosti compresi |
| `nome_pericoloso` | una voce `a\..\x.csv` dà errore e destinazione vuota |

- [ ] **Step 2:** `cargo test --locked --test extract` da `app/src-tauri/` - FAIL, `extract` non esiste
- [ ] **Step 3:** implementare `extract`: provvisoria `parent/.PolarPAP-extract-<uuid>.tmp`, copia con `Source::read`, `sync_all`, poi rinomina sul primo nome libero; a ogni errore si toglie la provvisoria
- [ ] **Step 4:** stesso comando - PASS
- [ ] **Step 5:** commit `PP-24: estrazione di una sessione da ZIP`

### Task 2: la sessione resta aperta

**Files:**
- Modify: `app/src-tauri/src/library.rs`
- Test: `app/src-tauri/tests/extract.rs`

**Interfaces:**
- Consumes: `extract::extract`
- Produces: `pub fn extract(&self, chiave: &str, parent: &Path) -> Result<Detail, String>`

- [ ] **Step 1: test che falliscono**

| Test | Verifica |
|---|---|
| `dopo_l_estrazione_si_annota` | `chiave` del nuovo `Detail` è la cartella, `non_annotabile` è `None`, stessi `inizio` e `durata` |
| `archivio_cambiato_non_si_estrae` | riscritto l'archivio dopo l'apertura: errore, destinazione vuota |
| `chiave_superata` | chiusa la sessione: errore, destinazione vuota |

- [ ] **Step 2:** `cargo test --locked --test extract` - FAIL
- [ ] **Step 3:** `current(chiave)`, confronto con `night.stamps`, `extract`, poi `open_path`; se nel frattempo la sessione è cambiata si torna `SUPERSEDED`
- [ ] **Step 4:** stesso comando - PASS
- [ ] **Step 5:** commit `PP-24: la sessione estratta resta aperta`

### Task 3: pulsante e documentazione

**Files:**
- Modify: `app/src-tauri/src/main.rs`, `app/ui/consultazione.js`, `app/README.md`

**Interfaces:**
- Consumes: `Library::extract`
- Produces: comando `extract_session(chiave: String) -> Result<Option<Detail>, String>`, `None` se si annulla; finestra di sistema "Scegli dove estrarre la sessione", aperta sulla cartella dell'archivio

- [ ] **Step 1:** comando e registrazione in `generate_handler!`
- [ ] **Step 2:** pulsante "Estrai in una cartella..." nel riquadro "Aperta da archivio ZIP"; errori in `cons-errore`; dopo l'estrazione il focus va su `cons-titolo`
- [ ] **Step 3:** README: passo di prova in "Prova di Shift ed Esporta", via il limite "va estratta a mano", aggiunto quello della cartella nascosta
- [ ] **Step 4:** `./test.command`, `cargo test --locked`, `cargo clippy --locked --all-targets -- -D warnings`, `node --test app/ui-tests/*.test.js` - tutti senza errori
- [ ] **Step 5:** prova a mano con uno ZIP sintetico: estrai, annota, esporta; poi annulla la scelta; commit `PP-24: comando Estrai in Consultazione`
