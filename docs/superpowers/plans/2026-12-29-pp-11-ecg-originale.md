# PP-11: ECG ad alta risoluzione - piano

## Contesto

In parole semplici: oggi in Consultazione l'ECG è solo una panoramica e non si scende sotto i 5 minuti. Con PP-11 si potrà ingrandire qualsiasi punto della notte fino a 10 secondi e vedere i campioni registrati, uno per uno. L'app leggerà dal disco solo quel pezzetto, quindi la risposta deve essere quasi immediata.

Issue #13. Criteri: 30 secondi a fine notte (circa 600 MB) entro 500 ms; valori mostrati uguali agli originali. L'app Swift impiega circa 14,5 secondi, perché rilegge i file dall'inizio (`docs/stato-dell-arte.md`).

## Decisioni

Già prese dal proprietario (2026-12-29):

1. **Partenza dopo i merge: fatti.** La #41 è entrata nel ramo della #40 e la #40 è entrata in `main` il 2026-12-29, con i tre controlli verdi. La issue #12 è rimasta aperta solo perché la #40 diceva `Part of #12`, e il `Closes #12` della #41 non valeva fuori da `main`.
   - **Primo passo, con l'ok a questo piano:** chiudo la issue #12 con un commento che rimanda a #40 e #41. Non spunto le caselle dei criteri: la prova a schermo con una notte vera (`app/README.md`) spetta al proprietario e non mi risulta un esito. Se emergono problemi, si apre una issue a parte.
   - Poi parto da `main` aggiornato, sul ramo `feat/pp-11-ecg-originale`.
2. **Vuoti.** Con i campioni originali la linea si spezza oltre 50 ms senza dati, e a ogni cambio di collegamento. La panoramica resta a 3 secondi.

Dal brief e dal wireframe, da approvare con questo piano:

3. **Soglia:** fino a 30 secondi compresi si vedono i campioni originali, oltre la panoramica ridotta. L'etichetta è sempre scritta.
4. **Intervallo minimo:** da 5 minuti a 10 secondi, l'ampiezza più piccola del brief.
5. **HRV sotto i 5 minuti:** ogni finestra diventa una linea piatta lunga quanto la finestra, come nel wireframe. Oggi il punto sta a metà finestra e quasi sempre cadrebbe fuori, mostrando a torto "Nessun dato".
6. **Nessun file nuovo e nessuna dipendenza nuova.** L'indice sta solo in memoria e si costruisce durante il caricamento, che già legge ogni riga.

## Come funziona

- Al caricamento, per ogni file ECG tenuto, si annota un blocco ogni 1000 righe (circa 8 secondi): byte di inizio e fine, ora minima e massima. Sono circa 4200 blocchi per notte.
- Per una finestra breve si scelgono i blocchi che la toccano, si salta a quel byte e si leggono solo quelle righe.
- Ora minima e massima per blocco, invece di una ricerca binaria, perché le ore possono tornare indietro e i file orari sovrapporsi.
- Da ZIP non si può saltare: si decomprime il file di quell'ora fino al punto, senza interpretare le righe precedenti.

## Attività

Ogni attività: prima il test che fallisce, poi la modifica minima (`tdd`, `ponytail`).

### 1. Lettura del tratto

File: `app/src-tauri/src/source.rs`, `app/src-tauri/src/night.rs`; test in `tests/night.rs`, `tests/zip.rs`.

- `Source::read_at(name, offset, f)`: cartella con `seek`; ZIP scartando i primi `offset` byte.
- `read_ecg`: estrarre l'interpretazione di intestazione e riga in una funzione usata da caricamento e lettura del tratto. I mV si leggono in `f64`; la panoramica resta in `f32`.
- `Night` riceve l'indice (nome del file, posizione delle colonne, blocchi). I file scartati come illeggibili non ci entrano; di un file rovinato ma tenuto entrano solo le righe valide.
- `Night::ecg_samples(from, to) -> io::Result<Vec<Point>>`: una lettura per file, filtro sull'ora, ordine per ora. Se il file è sparito, accorciato o cambiato dà errore, mai valori parziali.

Test:
- valori e ore identici a quelli scritti, a inizio, metà e fine, anche a cavallo di due blocchi e di due file orari;
- file orari sovrapposti e ore all'indietro: nessun campione perso, ordine corretto;
- sessione interrotta con riga rovinata: si leggono i campioni validi prima dell'errore;
- file cancellato o accorciato dopo l'apertura: errore;
- ZIP uguale alla cartella; nessun file scritto o modificato.

### 2. Grafico

File: `app/src-tauri/src/view.rs`, `app/src-tauri/src/library.rs`; test in `tests/view.rs`, `tests/library.rs`.

- `range`: minimo 10 secondi, errore "L'intervallo minimo è 10 secondi.".
- `Chart` riceve `ecg_originale: bool`. La firma di `view::chart` non cambia: `Library::chart`, fino a 30 secondi, legge i campioni senza tenere il blocco e sostituisce la curva ECG.
- Curva originale: riuso di `Grid::curve` senza riduzione a colonne, vuoti oltre 50 ms.
- `ticks`: aggiungere i passi di 2, 5, 10, 15 e 30 secondi.
- HRV sotto i 5 minuti: due punti per finestra, un tratto separato per ciascuna.
- Errore di lettura: "Non riesco a leggere i campioni originali di questo intervallo.". Il grafico di prima resta a video.

Test:
- 30 secondi danno 3900 punti anche con 100 colonne, con minimo uguale a massimo; 31 secondi danno la panoramica;
- 9 secondi rifiutati, 10 accettati;
- vuoto di 120 ms spezzato, campioni a 9 ms uniti, cambio di collegamento spezzato;
- tacche a 10 e 30 secondi; quelle da 5 minuti in su invariate;
- HRV a 10 secondi: linea piatta col valore della finestra; a cavallo di due finestre, due tratti; finestra non disponibile, nessuna linea.

### 3. Schermata

File: `app/ui/index.html`, `app/ui/consultazione.js`, `app/README.md`.

- Ampiezza: aggiungere "30 secondi" e "10 secondi". In `showRange` il minimo passa da 300 a 10 secondi; in `widthOf` si aggiungono le due ampiezze, con tolleranza sotto il secondo.
- Etichetta ECG: "Campioni originali, 130 al secondo" oppure "Panoramica ridotta: non mostra con affidabilità i singoli battiti.", in base a `ecg_originale` e aggiunta anche alla descrizione per i lettori di schermo.
- HRV: se una sola finestra copre l'intervallo, "Una sola finestra di 5 minuti copre tutto questo intervallo.".
- README: aggiornare il passo 8 della prova, aggiungere il controllo di 30 secondi a fine notte, togliere il limite "sempre una panoramica ridotta". Limite nuovo: dalla notte intera il trascinamento è grossolano (un pixel vale circa 30 secondi), per un punto preciso servono "Da" e "A" o un secondo ingrandimento.

### 4. Tempi

File: `app/src-tauri/tests/night_time.rs`.

- Sulla notte sintetica di 9 ore (circa 570 MB), ultimi 30 secondi tramite `Library`: sotto 500 ms da cartella e da ZIP, con 3900 punti uguali a quelli generati.
- Il caricamento deve restare sotto i 2 secondi di PP-10; riportare tempi prima e dopo.
- Se lo ZIP supera 500 ms mi fermo e porto le alternative al proprietario.

## Consegna

1. A blocchi chiusi: copiare questo piano in `docs/superpowers/plans/`, primo commit "PP-11: piano approvato".
2. Un subagente economico sviluppa le attività 1-4; un revisore indipendente di fascia alta usa `ponytail-review` sul commit finale. Massimo tre cicli.
3. Una PR verso `main` con `Closes #13`, comandi ed esiti, tempi, limiti, rischio, ritorno, modelli e skill. Niente emoji né trattini lunghi, nemmeno nella riga di attribuzione. Il merge spetta al proprietario.

## Verifica

- `./test.command` e `./Tests/golden.command`.
- In `app/src-tauri`: `cargo test --locked`, `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`.
- `cargo test --release --locked --test night_time -- --ignored --nocapture`.
- Pagina in Chromium con risposte sintetiche: 10 e 30 secondi, vuoto breve, errore di lettura, HRV con una finestra; 900, 1120 e 1440 px, chiaro e scuro, tastiera.
- Prova del proprietario nell'app con una notte vera: 30 secondi a fine notte. Il test misura il motore, non il disegno nella finestra di macOS.

## Rischi e ritorno

- Rischio principale: la modifica a `read_ecg`, usata anche dalla panoramica. La coprono i test esistenti di `tests/night.rs` e `tests/zip.rs`, che restano invariati.
- `schema_version` 1, `preferenze.json` e `Sources/` non cambiano.
- Per tornare indietro si annulla il merge.
