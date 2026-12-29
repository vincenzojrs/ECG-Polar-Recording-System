# PP-14: Annotazioni manuali - piano

## Contesto

In parole semplici: su una notte già registrata si potranno scrivere, correggere e togliere note, su un istante o un intervallo. Vanno in `annotations.csv`, lo stesso file che oggi riempie "Segna adesso". I segnali registrati non si toccano.

Issue #16, blocco #12 chiuso, nessun assegnatario. Specifica: `docs/design/brief.md` 4.3 e wireframe `Post-Annotazioni`, `Post-AnnVuota`, `Post-Rimozione`, `Post-SalvataggioFallito`, `Post-DaZIP`, `Post-Interrotta`.

Esiste già (PP-21, PP-10, PP-12, PP-13): scrittura dal vivo, lettura, disegno nei grafici, copia con scarto con fine vuota. Manca la modifica dopo la registrazione.

## Decisioni del proprietario (29/12/2026)

1. Tipi: Risveglio = `awakening`, Movimento = `movement`, Nota = `manual`. `manual` a video diventa "Nota" come tipo e resta "Manuale" come origine. I file esistenti non cambiano.
2. Una sessione chiusa per errore di scrittura si può annotare. Interrotte e ZIP no.
3. Con un modulo non salvato, chiudere la sessione o aprirne un'altra chiede conferma. All'uscita dall'app il testo si perde (limite scritto nel README).
4. Un clic sul grafico scrive "Inizio" e svuota "Fine"; il trascinamento riempie entrambi.

## Regole

- **Formato**: colonne invariate, `quality` = `manual`, fine vuota per un istante, intervallo con fine esclusa. `schema_version` resta 1.
- **Ore**: `hh:mm:ss` nel fuso della sessione, dentro la notte; una fine prima dell'inizio vale il giorno dopo. Fine uguale all'inizio: errore. Nessuna durata minima.
- **Precisione**: se il testo di un'ora non cambia, restano i nanosecondi originali. Correggere solo la nota non sposta l'istante.
- **Segmento**: quello dell'ultimo dato registrato fino all'inizio (se manca, il primo della sessione); si ricalcola solo se l'inizio cambia.
- **Righe non manuali** (serviranno a PP-15): "Tratto automatico", non modificabili, riscritte identiche, anche con un tipo sconosciuto.
- **Salvataggio**: file temporaneo, poi sostituzione. Se fallisce, file, elenco e modulo restano com'erano e il pulsante diventa "Riprova".
- **Niente sovrascritture alla cieca**: se `annotations.csv` è illeggibile, o è cambiato sul disco dopo l'apertura, non si scrive e l'app dice perché.
- Il file nasce alla prima nota. Tolta l'ultima resta la sola intestazione, come oggi.

## Modifiche

**1. Motore** (`app/src-tauri/src/`)
- `session.rs`: `replace_file` e `csv` si riusano; una sola funzione scrive le righe, usata anche dal registratore.
- `night.rs`: `Note` conserva anche `segment`, com'è scritto, e un identificativo mai riusato. L'elenco diventa modificabile senza ricaricare la notte.
- `view.rs`: conversione delle ore riusando `clock`, `first_at` e `bounds`; nomi dei tipi in `kind`; `Annotazione` con identificativo, codice del tipo e `modificabile`; `Detail` con chiave della sessione e motivo per cui non si può annotare.
- `library.rs`: `save_annotation` (crea o modifica) e `remove_annotation`. Controllano che la sessione sia quella mostrata, scrivono una alla volta senza tenere il blocco della libreria e restituiscono l'elenco aggiornato.
- `main.rs`: due comandi asincroni, con nomi distinti da quelli dal vivo.

**2. Schermata** (`app/ui/`)
- `index.html`, `style.css`: strumento "Annotazioni" attivo, con modulo, conteggi, un grafico con "Segnale mostrato" (battito, R-R, HRV - RMSSD) e tabella con Modifica e Rimuovi con conferma.
- Nuovo `annotazioni.js` per lo strumento; `postprocessing.js` passa solo da uno strumento all'altro.
- `consultazione.js`: si riusano `paint`, `session_chart` e il trascinamento, estratto in una funzione comune. Dopo un salvataggio si aggiornano anche tabella e grafici di Consultazione e la media mobile. Pulsante "Modifica in Postprocessing", come in `Cons-Eventi`.
- Conferma del modulo non salvato con un `<dialog>`, come per la cartella.
- Tutto da tastiera: Rimuovi porta il focus a Conferma rimozione, poi alla riga vicina.

**3. Documenti**
- `app/README.md`: tabella dei valori di `type` e `quality`, prova a mano, limiti.
- `docs/design/brief.md` e `docs/design/wireframe/README.md`: le decisioni qui sopra, tolte da "da decidere".
- Questo piano in `docs/superpowers/plans/2026-12-29-pp-14-annotazioni.md`.

## Punti di test (da approvare con il piano)

Prima il test che fallisce, poi il codice. Tramite `Library`, su cartelle sintetiche:

- Creare istante e intervallo, modificare, rimuovere; alla riapertura sono uguali, anche con virgole, virgolette, a capo e accenti.
- Modificare solo la nota di "Segna adesso" lascia inizio e segmento identici.
- Ore non valide, fuori dalla notte, fine uguale all'inizio; intervallo oltre la mezzanotte.
- ZIP, interrotta, file illeggibile o cambiato sul disco, sessione diversa da quella mostrata: rifiuto e file intatto. Errore di scrittura: file ed elenco intatti. `write_error`: accettata.
- Le righe automatiche e di tipo sconosciuto restano identiche.
- Due rimozioni della stessa nota ne tolgono una sola.
- Tutti gli altri file della sessione restano identici byte per byte.
- La copia con scarto contiene le note create qui, spostate (`tests/shift.rs`).

La pagina non ha test automatici: si prova con dati sintetici e motore simulato a 900, 1120 e 1440 px, tema chiaro e scuro, mouse e tastiera.

## Fuori perimetro

Anomalie e rumore automatico (PP-15), estrazione da ZIP (#43), annotazioni in Eventi recenti (#39), zoom in Postprocessing, lettura in Sleep Guardian. Nessuna dipendenza nuova; `Sources/` non cambia.

Limite noto: nella notte del ritorno all'ora solare, l'ora ripetuta vale la prima volta, anche dal grafico, come in Consultazione.

## Esecuzione

1. Ramo `feat/pp-14-annotazioni` da `origin/main` aggiornato (PP-13 è già unita).
2. Un subagente economico sviluppa motore, poi schermata, poi documenti, con `tdd` e `ponytail`.
3. Un revisore indipendente di fascia alta, a contesto pulito, ripete i test e applica `ponytail-review` sul commit finale. Massimo tre cicli.
4. PR con `Closes #16`, evidenze, limiti e ritorno indietro (revert: i file già scritti restano leggibili). Il merge resta al proprietario.

Dopo il merge proporrò il testo da scrivere in SleepGuardian#94 (tipi e fine vuota), da pubblicare solo con il tuo ok.

## Verifica

- Da `app/src-tauri/`: `cargo test --locked`, `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`.
- Dalla radice: `./test.command` e `./Tests/golden.command`.
- Prova a mano del proprietario nell'app compilata: creare, modificare, togliere, riaprire, creare la copia con Shift e ritrovare le note spostate.
