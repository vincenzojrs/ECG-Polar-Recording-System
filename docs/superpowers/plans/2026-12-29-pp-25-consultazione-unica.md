# PP-25 Consultazione unica ed Esporta - piano

> **Per gli agenti:** SKILL RICHIESTA: `subagent-driven-development`. Le tappe usano le caselle (`- [ ]`).

In parole semplici: tutto il lavoro sulla notte passa in Consultazione e un solo pulsante crea lo ZIP per Sleep Guardian. Nove tappe, un commit per tappa, una PR. L'app funziona dopo ogni tappa: le schermate vecchie si tolgono per ultime.

**Obiettivo:** chiudere la issue #52.

**Architettura:** i calcoli stanno nel motore Rust, dove si provano. Nella pagina la logica dell'intervallo visibile sta in un file senza DOM (`vista.js`), il disegno e i gesti in `grafici.js`, la tabella in `registro.js`, la finestra di esportazione in `esporta.js`.

**Tecnologie:** Rust, Tauri 2, HTML/CSS/JS senza librerie, crate `zip` già presente.

**Fonti:** [brief](../../design/brief.md) 4.2, 4.3, 5, 6 e [prototipo](../../design/prototipo/README.md). Se si contraddicono vale il brief.

## Vincoli

- Campioni e file registrati non si modificano; `schema_version` resta 1.
- Le interruzioni non si colmano. "Battiti NN non verificati" e "Non per diagnosi" restano a video.
- La copia con scarto allo stop non cambia. `Sources/` non si tocca.
- Nessuna dipendenza di produzione nuova. Solo dati sintetici.
- Testi in italiano con "-", senza emoji. Colori solo da `tokens.css`.
- Ogni gesto con il mouse ha un'alternativa da tastiera.
- Di Sleep Guardian si copia il comportamento, non il codice: `plot.js` è GPL-3.0-or-later e questa repository non ha una licenza.
- Verifiche di ogni tappa, da `app/src-tauri`: `cargo test --locked`. Alla fine anche `./test.command` dalla radice.

## Scelte di questo piano, da approvare

1. **Intervalli in millisecondi.** `session_chart` riceve istanti numerici invece di testi `hh:mm:ss`. Spariscono i test sui testi scritti in "Da" e "A" e il limite sull'ora ripetuta.
2. **Test della pagina con `node --test`,** solo per `vista.js`, da eseguire in locale. La CI non cambia.
3. **Con "Annotazioni e anomalie" scelto entra `annotations.csv` intero,** rumore automatico compreso. Così senza scarto è identico byte per byte.
4. **Un pacchetto non si sovrascrive:** se il nome esiste prende `-2`, `-3`.
5. **Due testi che il brief non ha:** "Durante una registrazione non si esporta." e "Una sessione chiusa per errore di scrittura non si esporta."

## Casi a rischio

- Notte del ritorno all'ora solare: zoom e punto fissato nell'ora ripetuta vanno all'istante giusto (tappa 1).
- Media in un intervallo ingrandito: ai bordi è uguale a quella della notte intera (tappa 3).
- Notte più corta della durata scelta, o di 10 secondi: l'intervallo resta dentro la notte (tappa 2).
- Seconda esportazione con lo stesso nome: il primo file resta (tappa 7).
- File della sessione cambiati dopo l'apertura: l'esportazione si rifiuta con "La sessione è cambiata o non c'è più: riaprila in Consultazione." (tappa 7).

---

### Tappa 1: motore, intervalli e valori al cursore

**File:** `src/view.rs`, `src/library.rs`, `src/main.rs`; test `tests/view.rs`, `tests/library.rs`; `ui/consultazione.js` (solo le chiamate).

**Produce:**
- `view::window(night: &Night, da_ms: i64, a_ms: i64) -> (i64, i64)` in ns: ordina, allarga a 10 s attorno al centro, riporta dentro la notte.
- `Library::chart(&self, range: Option<(i64, i64)>, columns, hrv, screened)`.
- `view::values(night: &Night, ms: i64, hrv: Metric, screened: bool) -> Values { ora: String, battito: Option<f64>, rr: Option<f64>, hrv: Option<f64>, ecg_mv: Option<f64> }` e il comando `session_values`.

**Regole:** battito e R-R sono il punto più vicino entro 4 s; HRV è la finestra che contiene l'istante; ECG è il campione più vicino entro 1/130 s, da chiedere solo se la vista è di 30 s o meno. Dove non c'è dato il campo è `None`.

- [ ] Test: `finestra_corta_si_allarga_a_dieci_secondi`, `finestra_fuori_notte_rientra`, `valori_nel_buco_mancano`, `valori_nell_ora_ripetuta_sono_del_secondo_passaggio`.
- [ ] Vederli fallire, implementare, vederli passare, commit.

### Tappa 2: durate, zoom, cursore e tastiera

**File:** nuovi `ui/vista.js`, `ui/grafici.js`, `ui/tests/vista.test.js`; `ui/consultazione.js`, `index.html`, `style.css`.

**Produce (`vista.js`, funzioni pure, tempi in ms):**
- `SPANS = ["all", 3600000, 600000, 300000, 120000, 30000, 10000]`
- `go(state, start, span, remember = true) -> state`, con `state = {origin, end, start, stop, history}`; storia di 50 viste.
- `shift(state, direction)` sposta dell'80% della vista; `undo(state)`; `whole(state)`.

**Test:**
```js
test("la vista minima è 10 secondi", () => assert.equal(width(go(s, s.origin, 1000)), 10000));
test("la vista non esce dalla notte", () => assert.equal(go(s, s.end - 1000, 60000).stop, s.end));
test("notte più corta della durata: resta intera", () => assert.equal(width(go(short, 0, 3600000)), short.end - short.origin));
test("Indietro e Avanti spostano dell'80%", () => assert.equal(shift(go(s, s.origin, 100000), 1).start, s.origin + 80000));
test("Annulla zoom torna alla vista di prima", () => assert.deepEqual(width(undo(go(s, s.origin, 10000))), width(s)));
```

**Gesti:** quelli della colonna "Senza annotazione aperta" del brief 4.2, tranne doppio clic e "Annota alle" (tappa 6). Cursore e selezione sono elementi sopra il canvas: muoverli non ridisegna le curve. Da tastiera: grafico con `tabindex="0"`; Invio fissa il punto al centro; Maiusc con le frecce lo sposta di 1/100 della vista, almeno 1 s; frecce senza Maiusc spostano la vista; Esc libera il punto, poi torna alla notte intera. Nei campi i tasti restano del campo.

**Via:** riquadro "Intervallo", `cons-da`, `cons-a`, `cons-mostra`, `cons-ampiezza`. Al loro posto il riquadro Zoom: durate, intervallo mostrato, Indietro, Avanti, "Annulla zoom".

- [ ] Test rossi con `node --test app/ui/tests/`, implementazione, test verdi.
- [ ] Prova a mano sull'app con sessioni inventate: ogni riga della tabella dei gesti, poi solo tastiera. Commit.

### Tappa 3: motore, medie nell'intervallo mostrato

**File:** `src/view.rs`, `src/library.rs`, `src/main.rs`; test `tests/view.rs`, `tests/media_riferimento.py`.

**Produce:**
- `pub struct Averages { pub hr: Option<u32>, pub rr: Option<u32>, pub hrv: Option<usize> }` (`Deserialize`, `Default`).
- `Library::chart(..., averages: Averages)`; `session_chart` la riceve come `medie`.
- Valori ammessi: secondi `10..=300` a passi di 10; finestre `3, 5, 7, 9`. Altrimenti "Ampiezza non valida.".

**Test:** `media_ammette_solo_le_ampiezze_del_brief` (0, 5, 15, 310 e finestre 4, 11 rifiutate); `media_a_10_e_300_secondi_uguale_al_riferimento`; `media_hrv_a_9_finestre_uguale_al_riferimento`; `media_ingrandita_uguale_alla_notte_intera_ai_bordi` (battito, R-R e HRV).

Le regole di PP-13 non cambiano. `session_average` resta finché esiste Postprocessing.

- [ ] Test rossi, implementazione, test verdi, commit.

### Tappa 4: medie nei grafici e riquadro HRV

**File:** `ui/consultazione.js`, `grafici.js`, `index.html`, `style.css`.

- Casella "Media mobile" in Battito, R-R e HRV; slider "Ampiezza" visibile solo a media accesa (10-300 passo 10; 3-9 passo 2 con scritta "3 finestre, 15 min"). Partenza: 60 s e 3 finestre.
- Slider e legenda occupano sempre il loro spazio (`visibility`, non `hidden`).
- Titolo HRV sopra "Valore" e "Calcolata su"; "Battiti NN non verificati. Non per diagnosi." in piccolo, in basso a destra.
- Il cursore scrive "Battito 74 bpm, media 64,7": la media è quella della curva disegnata.

- [ ] Prova a mano: accendere, spegnere e regolare non sposta nulla. Commit.

### Tappa 5: motore, tabella unica

**File:** nuovo `src/log.rs`; `src/lib.rs`, `library.rs`, `main.rs`; test `tests/log.rs`.

**Produce:**
- `log::rows(night: &Night) -> Vec<Voce>`, con `Voce { ms: i64, ora: String, fine: Option<String>, voce: String, dettaglio: String, origine: Origine, categoria: Categoria, nota: Option<u64>, proposta: Option<Proposta>, punto: Option<Punto> }`.
- `Origine`: `Evento`, `AMano`, `Automatico`, `Suggerita`, `Confermata`, `Scartata`. `Categoria`: `Evento`, `Annotazione`, `Anomalia`, `Scartata`.
- `Proposta { segnale, inizio }` come in `decide_anomaly`; `Punto { grafico, ms, valore }` per i cerchi sui grafici.
- Comando `session_log(chiave) -> Vec<Voce>`: chiama prima `Library::anomalies`, così il rumore si scrive come oggi.

**Test:** `righe_in_ordine_di_tempo`, `confermata_compare_una_volta_sola` (non anche come annotazione), `scartata_solo_tra_le_scartate`, `rumore_e_automatico`, `sessione_interrotta_ha_solo_eventi_e_annotazioni`.

- [ ] Test rossi, implementazione, test verdi, commit.

### Tappa 6: tabella, annotazioni e anomalie in Consultazione

**File:** nuovo `ui/registro.js`; `ui/annotazioni.js` (resta solo il modulo), `consultazione.js`, `grafici.js`, `index.html`, `style.css`. Via `ui/anomalie.js`.

- Riquadro espandibile "Eventi, annotazioni e anomalie" con filtri e conteggi; "Tutto" senza le scartate; regola delle anomalie sempre scritta.
- Clic sull'ora: `go` sui due minuti attorno, senza fissare il punto.
- Si annota con "Annota", "Annota alle hh:mm:ss", doppio clic; ad annotazione aperta valgono i gesti della seconda colonna del brief.
- Dopo una decisione il focus va alla proposta seguente; dopo "Rimuovi" a "Conferma rimozione".
- Restano: conferma con modulo non salvato, blocchi per ZIP e sessioni interrotte, testi del capitolo 5.
- Le viste "Grafici" ed "Eventi e annotazioni" spariscono.

- [ ] Prova a mano: creare, modificare, rimuovere; confermare, scartare, annullare; da tastiera. Commit.

### Tappa 7: motore, pacchetto ZIP

**File:** nuovo `src/package.rs`; `src/shift.rs` (la copia di un CSV scrive su un `Write`), `shift_view.rs`, `lib.rs`; test nuovo `tests/package.rs`.

**Produce:**
- `package::Options { notes: bool, averages: Averages, offset_ns: i64, drop_backward_rr: bool }`
- `package::export(night: &Night, options: &Options, progress: &dyn Fn(u8), cancel: &AtomicBool) -> Result<PathBuf, String>`
- `shift_view::offset_preview(summary: &Summary, offset_s: i64) -> OffsetPreview { nuovo_inizio, nuova_fine, gia_applicato, in_totale }`

**Regole:** nome `AAAA-MM-GG_hhmmss_export.zip` con l'inizio spostato, accanto alla sessione; si scrive come `.PolarPAP-export-<uuid>.tmp` e si rinomina alla fine. Dentro `session.json` e `NNN_*.csv`; `annotations.csv` se `notes`; mai `anomalies.csv`. Scarto zero senza filtro: byte copiati. Altrimenti stesso codice della copia di oggi, campi `time_shift_*` compresi. `moving_averages` come nel brief: assente senza medie; `hrv` è il numero di finestre per 300 secondi.

**Test:**
- `senza_scarto_i_csv_sono_identici`
- `con_scarto_i_csv_sono_identici_alla_copia_shifted` (anche con il filtro R-R)
- `medie_in_session_json` (`[{"signal":"hr","window_seconds":300},{"signal":"rr","window_seconds":60},{"signal":"hrv","window_seconds":900}]`) e `senza_medie_il_campo_non_ce`
- `anomalies_csv_resta_fuori`
- `il_secondo_pacchetto_non_sovrascrive`
- `errore_di_scrittura_non_lascia_file`, `annullato_non_lascia_file`, `la_sessione_non_cambia`
- `interrotta_write_error_e_zip_rifiutati`, `file_cambiato_dopo_apertura_rifiutato`

- [ ] Test rossi, implementazione, test verdi, commit.

### Tappa 8: riquadro Shift e finestra Esporta

**File:** nuovo `ui/esporta.js`; `ui/index.html`, `consultazione.js`, `style.css`; `src/main.rs`, `library.rs`.

**Produce i comandi:** `shift_offset(scarto_s)`, `export_package(chiave, opzioni, avanzamento) -> String`, `cancel_export()`, `reveal_export(chiave)`.

- Riquadro Shift espandibile: verso, ore, minuti, secondi (stessa validazione di `typedOffset` in `app.js`), nuovo inizio e fine, filtro R-R, avviso con la somma se c'è già uno scarto.
- "Esporta" in testata. Finestre di scelta, in corso, non riuscita e riuscita, con i testi del brief; "Riprova" ripete le stesse scelte.
- Pulsante spento, con il motivo accanto: interrotta, ZIP, errore di scrittura, registrazione in corso.

- [ ] Test: `non_si_esporta_durante_una_registrazione` in `tests/library.rs`.
- [ ] Prova a mano delle quattro finestre.
- [ ] Un pacchetto sintetico passa `prepare` e `channels` di `engine/polar.js` di Sleep Guardian, eseguito in una cartella temporanea. Commit.

### Tappa 9: pulizia e disposizione finale

**Via:** `ui/postprocessing.js`, `esportazione.js`, `shift.js`; `src/edf.rs`, `tests/edf.rs`, `tests/export.rs`; la copia dell'area Shift (`start_manual`, `Progress`, `shift_preview`, `shift_create`, `shift_progress`, `shift_reveal`) con i suoi test; `session_average`, `session_anomalies`, `session_anomaly_chart` se senza chiamanti. Restano `create_shifted_copy`, `Copies::start` e i loro test.

- Menu con due voci. Riquadri di Consultazione nell'ordine del brief 4.2.
- Testo della copia fallita: "Spazio su disco insufficiente per la copia: liberalo, poi esporta la sessione con lo Shift, in Consultazione."
- `app/README.md`: nuovo percorso, prove a mano, limiti superati tolti.

- [ ] `grep -rniE "postprocessing|edf|start_manual|area-shift" app/ui app/src-tauri/src app/README.md` non trova nulla.
- [ ] `cargo test --locked`, `node --test app/ui/tests/`, `./test.command`, `cargo tauri build --bundles app`. Commit.

## Consegna

Revisione indipendente (modello di fascia alta, contesto pulito) sul commit finale, con `ponytail-review`; al massimo tre cicli. Poi PR con `Closes #52`: comandi ed esiti, limiti, rischio, ritorno (revert del merge), modelli e skill usati. Il merge è del proprietario.
