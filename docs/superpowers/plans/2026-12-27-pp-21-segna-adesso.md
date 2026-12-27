# PP-21: "Segna adesso" - piano

> **Per gli agenti:** `subagent-driven-development`; un subagente economico scrive con `tdd` e `ponytail`, un revisore indipendente usa `ponytail-review` (AGENTS.md).

In parole semplici: mentre registri, un clic fissa l'ora; il nome si scrive dopo. Le note finiscono in `annotations.csv`, anche nella copia con scarto.

**Piano approvato dal proprietario il 27/12/2026.**

**Obiettivo:** issue #35. Parte da `main` dopo l'unione della PR #34.

**Riferimento:** `docs/design/brief.md` cap. 4.1, `docs/design/wireframe/Reg-InCorso.html`.

## Vincoli

- Colonne: `start_unix_ns,type,end_unix_ns,value,quality,segment`. Note dal vivo: `type=manual`, `value`=nome (anche vuoto), `end_unix_ns` vuoto, `quality=manual`.
- Il file nasce alla prima annotazione. Senza annotazioni la sessione è identica a oggi e `./Tests/golden.command` passa.
- A ogni modifica il file si riscrive intero in un file temporaneo nella stessa cartella e poi lo sostituisce: una chiusura forzata non lo lascia a metà.
- Si annota, rinomina ed elimina solo durante la registrazione (dopo: PP-14).
- Nessuna dipendenza nuova; testi in italiano, trattino `-`, niente emoji.

## Attenzione in revisione

1. Disco pieno al salvataggio: messaggio "Annotazione non salvata", la registrazione continua.
2. Nome con virgole, virgolette, a capo o accenti: si rilegge uguale.
3. Copia con scarto con `end_unix_ns` vuoto: riesce e lascia il campo vuoto.
4. Stop automatico mentre si scrive un nome: il nome non salvato non corrompe il file.
5. L'aggiornamento ogni 200 ms non cancella il testo che si sta scrivendo né sposta il focus.

## Attività 1: file e motore

**File:** `app/src-tauri/src/session.rs`, `recorder.rs`; test in `tests/recorder.rs`.

**Interfacce:** `Recorder::annotate(now: i64) -> Result<u32, String>` (identificativo), `rename_annotation(id: u32, name: &str) -> Result<(), String>`, `remove_annotation(id: u32) -> Result<(), String>`, `annotations() -> &[Annotation { id: u32, start_ns: i64, name: String, segment: u32 }]`.

**Test prima:** `annotare_crea_il_file_con_una_riga`, `senza_annotazioni_il_file_non_esiste`, `rinominare_con_virgole_e_virgolette`, `eliminare_toglie_la_riga`, `fuori_registrazione_si_rifiuta`, `errore_di_scrittura_non_ferma_la_registrazione`.

## Attività 2: copia con scarto

**File:** `app/src-tauri/src/shift.rs`; test in `tests/shift.rs`.

Oggi la copia prende solo i file di `CSV_KINDS` (nomi `NNN_tipo.csv`): `annotations.csv` resterebbe fuori. Va copiato quando esiste, spostando `start_unix_ns` e `end_unix_ns`; solo in questo file un orario finale vuoto resta vuoto.

**Test prima:** `la_copia_contiene_le_annotazioni_spostate`, `fine_vuota_resta_vuota`, `orario_vuoto_negli_altri_file_resta_un_errore`.

## Attività 3: schermata

**File:** `app/src-tauri/src/ble.rs`, `main.rs`, `app/ui/`.

Comandi `annotate`, `rename_annotation`, `remove_annotation`; `Registration.annotazioni` nello snapshot. Riquadro "Annotazione" accanto al pannello principale: fuori registrazione spento con "Si attiva quando avvii la registrazione"; in registrazione "Segna adesso" e l'elenco (ora, nome modificabile, Elimina con conferma). Dopo il clic il focus va al campo del nome.

**Verifica:** `cargo test --locked`, `./test.command`, schermate con dati inventati a 900, 1120 e 1440 px, chiaro e scuro, percorso da tastiera; poi prova del proprietario.
