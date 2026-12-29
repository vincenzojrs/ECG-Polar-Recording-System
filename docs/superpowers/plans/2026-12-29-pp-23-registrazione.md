# PP-23: Registrazione con disposizione fissa e annotazioni negli eventi - piano

> **Per gli agenti:** `subagent-driven-development`; un subagente economico scrive con `tdd` e `ponytail`, un revisore indipendente usa `ponytail-review` (AGENTS.md). Passi con caselle `- [ ]`.

In parole semplici: la schermata Registrazione resta uguale prima e durante la registrazione, e le annotazioni compaiono anche tra gli eventi recenti.

**Obiettivo:** issue #39. Parte da `main` a `614c688`, ramo `feat/pp-23-registrazione`.

**Architettura:** il motore tiene le annotazioni anche dopo la chiusura e le unisce agli eventi nell'istantanea; il resto è HTML, CSS e `app.js`.

**Riferimento:** issue #39, `docs/design/brief.md` capitolo 4.1.

## Vincoli

- `000_events.csv`, `annotations.csv` e `schema_version` 1 invariati: la riga "Annotazione" esiste solo a video.
- Nessuna dipendenza nuova.
- Durante la registrazione fascia, cartella e scarto non si cambiano. Il rifiuto del motore per la cartella (`set_folder`) resta.
- I wireframe approvati non si modificano: il brief dice dove sono superati.

## Attenzione in revisione

1. Nome dell'annotazione con minuscola iniziale o con `<`: a video resta com'è, come testo.
2. Più di 20 annotazioni: hanno tutte la loro riga; il limite di 20 vale solo per gli eventi tecnici.
3. Errore di scrittura: le annotazioni già salvate restano in Eventi recenti.
4. Nuovo avvio: nessuna annotazione della sessione precedente.
5. Finestra a 900 px con allarme lungo ("Collegamento perso: riconnessione in corso"): Annotazione resta a destra, senza scorrimento orizzontale.

## Attività 1: annotazioni negli eventi recenti

**File:** `app/src-tauri/src/recorder.rs`, `app/src-tauri/src/ble.rs` (anche i test, nel modulo `tests`), `app/ui/app.js`.

**Interfacce:**
- `Recorder::session_annotations(&self) -> &[Annotation]`: quelle della registrazione in corso o, dopo la chiusura, dell'ultima. Si conservano in `close` e nel ramo dell'errore di scrittura, si svuotano in `start`. `annotations()` e `registrazione.annotazioni` non cambiano.
- `snapshot().registrazione.eventi`: aggiunge `Event { ora_ms, nome: "annotation", dettaglio: <nome> }` per ogni annotazione, dal più recente.

- [ ] **Passo 1: test che fallisce** (`ble.rs`)

```rust
#[test]
fn annotazioni_negli_eventi_recenti() {
    let temp = TempDir::new();
    let app = ready_app(&temp);
    app.start_recording(0).unwrap();
    let first = app.annotate().unwrap();
    let second = app.annotate().unwrap();
    let notes = |app: &App| -> Vec<String> {
        let events = app.snapshot().registrazione.eventi;
        assert!(events.windows(2).all(|w| w[0].ora_ms >= w[1].ora_ms));
        events.into_iter().filter(|e| e.nome == "annotation").map(|e| e.dettaglio).collect()
    };
    assert_eq!(notes(&app), ["", ""]);
    app.rename_annotation(first, "maschera").unwrap();
    app.remove_annotation(second).unwrap();
    assert_eq!(notes(&app), ["maschera"]);
    app.stop_recording();
    assert_eq!(notes(&app), ["maschera"]);
    connect_synthetic(&app);
    app.start_recording(0).unwrap();
    assert!(notes(&app).is_empty());
}
```

Con lo stesso schema: `tutte_le_annotazioni_hanno_una_riga` (25 annotazioni, 25 righe) e, in `tests/recorder.rs`, `errore_di_scrittura_conserva_le_annotazioni` (dopo l'errore `session_annotations()` ha ancora la riga salvata).

- [ ] **Passo 2:** `cargo test --locked` in `app/src-tauri`: i nuovi test falliscono.
- [ ] **Passo 3:** modifica minima del motore e dello snapshot.
- [ ] **Passo 4:** in `app.js`, `EVENTS.annotation = "Annotazione"`; per questa riga il dettaglio non passa da `capital()`.
- [ ] **Passo 5:** `cargo test --locked` passa, compresi i test esistenti senza modificarli.
- [ ] **Passo 6:** commit `PP-23: annotazioni negli eventi recenti`.

## Attività 2: disposizione fissa

**File:** `app/ui/index.html`, `app/ui/app.js`, `app/ui/style.css`, `docs/design/brief.md`, `app/README.md`.

Aspetto soltanto: senza test automatici dell'interfaccia, verifica con schermate.

- [ ] **Passo 1:** Annotazione sempre a destra: `#area-registrazione > .testa` diventa una griglia `minmax(0, 2fr) minmax(260px, 1fr)`. La `.testa` di Consultazione non cambia.
- [ ] **Passo 2:** togliere `compact()`, le sue tre chiamate e le regole `.compatta`.
- [ ] **Passo 3:** durante la registrazione, spenti e non nascosti: "Cerca", "Scollega" (già così), "Cambia cartella", campi dello scarto (già così). Nome, segnale radio e batteria della fascia restano. "Mostra nella cartella" resta attivo. La riga "Scarto impostato: ..." non cambia testo all'avvio.
- [ ] **Passo 4:** con la cartella scelta solo per una volta, durante la registrazione la nota dice "Vale solo per questa registrazione."
- [ ] **Passo 5:** `#riquadro-eventi` sempre visibile; prima dell'avvio solo le intestazioni.
- [ ] **Passo 6:** aggiornare il brief 4.1 (righe Fascia, Cartella, Eventi recenti, Annotazione; dove i wireframe `Reg-*.html` sono superati, decisione del 28/12/2026) e, se serve, `app/README.md`.
- [ ] **Passo 7:** schermate con dati inventati a 900 e 1120 px, chiaro e scuro, prima e durante, più riconnessione: stessi riquadri, stesso ordine, nessuno scorrimento orizzontale. Controllo da tastiera: all'avvio il focus va su "Ferma registrazione".
- [ ] **Passo 8:** `cargo test --locked`, `./test.command`; commit `PP-23: stessa disposizione prima e durante la registrazione`.

## Dopo

PR con `Closes #39`, revisione indipendente sul commit finale, prova del proprietario su Mac. Ritorno indietro: revert del merge.

## Scelte da confermare con il piano

1. Dopo lo stop le annotazioni restano in Eventi recenti fino al nuovo avvio, come gli altri eventi.
2. Tutte le annotazioni hanno una riga, anche oltre le 20 degli eventi tecnici.
3. "Mostra nella cartella" resta attivo durante la registrazione: non cambia nulla.
4. Testo nuovo "Vale solo per questa registrazione."
