# Armonizzazione di EMGPAP e PolarPAP, con navigatore dei grafici

## Context

In parole semplici: le due app devono somigliarsi di più ed essere più semplici da usare. Si tolgono bottoni, si aggiunge un navigatore in basso, si annota solo in negativo, e ogni sensore EMG arriva in SleepGuardian con il suo nome.

Base: `main` di entrambe le repository (in PolarPAP fare prima `git fetch` e controllare che contenga la PR 64).

## Cose da sapere prima di approvare

- **Anomalie mai guardate.** In PolarPAP tutto ciò che non ha la ✕ va in export come "confermata". In SleepGuardian non si distinguono da quelle controllate (scelta tua).
- **Zoom precedente.** "Annulla zoom" sparisce: si torna alla notte intera con il pulsante o con Esc, non passo per passo.
- **Durate fisse.** Spariscono 1 ora, 10 min, 30 s, 10 s: si ingrandisce con + e -, dai bordi del riquadro o trascinando sul grafico.
- **Media EMG in export.** SleepGuardian la riceve come secondo canale, non solo come impostazione.

## Navigatore (entrambe le app)

Pannello in sovraimpressione in basso, compatto:

```
[Annota alle hh:mm:ss]                      01:10:00 - 02:10:00
[Notte intera] [+][-] [ notte in piccolo ====[  vista  ]====== ] [<][>]
                        ore sotto la striscia
```

- Miniatura della notte: battito in PolarPAP, segnale in EMGPAP. Riquadro blu sulla vista: si trascina per spostarsi, dai bordi si ingrandisce (minimo 10 s, come oggi). Un clic fuori dal riquadro centra lì la vista.
- Segni blu per voci e punto fissato (blu dell'app, non il rosso del mockup).
- `<` e `>`: voce precedente e successiva in tutta la notte, saltando quelle con ✕. Lo zoom non cambia. In EMGPAP seguono il filtro Lunghe / Brevi / Punte.
- `+` e `-`: dimezzano o raddoppiano il tratto, attorno al punto fissato se visibile, altrimenti al centro.
- "Annota alle" sta nel pannello, solo con un punto fissato. Il modulo della nota si apre sopra il pannello.
- Si vede solo quando almeno un grafico è a schermo.
- Gesti sul grafico e tastiera invariati. Riquadro e bordi usabili anche con le frecce della tastiera.
- Via: riga "Dalle... alle...", Indietro, Avanti, Annulla zoom, durate, "Comandi". Niente titolo né "Sincronizzato".

Codice:
- PolarPAP: nuovo `app/ui/navigatore.js`; riusa `go`, `shift`, `whole`, `reveal` di `app/ui/vista.js` e `setView` di `consultazione.js`; sta nel contenitore `.barra-nota`. Via `history`, `undo`, `SPANS`.
- EMGPAP: stesso componente in `app/ui/navigatore.js`; riusa `vai` e `vistaGrafico` di `consultazione.js`; sta in `#rev-note`. Via `storia`.
- La miniatura usa la prima risposta a notte intera (`session_chart`, `grafico`), senza richieste in più.
- Per `<` `>` in EMGPAP serve da Rust l'elenco completo degli istanti: `voci()` si ferma a 500 per tipo.

## Il resto, già deciso

**Grafica**
- Testi di riepilogo da 12 a 13 px (anche nel navigatore).
- Box Shift: misure di EMGPAP, riassunto e freccia a destra come PolarPAP. Da aperto, tabella "Originale / Con lo scarto" anche in EMGPAP (`Shift` in `consultazione.rs` deve dare anche gli orari originali).
- PolarPAP, copia già spostata: "Già spostata di -30 s" nel box e nella finestra Esporta (dato `gia_applicato`, già presente).

**Colonna a destra**
- Ogni riga: ora, nome, ✓ (già acceso) e ✕. Con ✕ resta barrata; ✓ la recupera. Niente dettaglio a comparsa.
- Note a mano: solo ✕, con la conferma di oggi. Modifica resta nella tabella in basso.
- EMGPAP: filtro con default "Lunghe" e conteggio delle altre voci che andranno in export. `Grafico` deve dare anche i segnaposti cancellati in vista.
- PolarPAP:
  - `decide` in `library.rs`: ✕ deve valere anche su una confermata.
  - `package.rs`: `annotations.csv` del pacchetto = note salvate più proposte non scartate (`anomalies::find`), come `confirmed`, con lo stesso shift. I file della sessione non cambiano.
  - Via i testi "da decidere" da tabella, barrette e finestra Esporta.
  - Se una parte dei dati non si legge, Esporta avvisa che mancano proposte.

**Media mobile in EMGPAP**
- Stessi controlli di PolarPAP, da 1 a 60 s, partenza 10 s. Calcolo in Rust, senza i campioni difettosi e senza attraversare i buchi.
- Export: casella "Medie mobili", secondo canale (`canale` in `esportazione.rs`, `float32`).
- Curva blu dei segnaposti in entrambe, originale grigio sotto. Nel tema scuro controllo il contrasto e, se è poco leggibile, ti mostro un blu più chiaro.

**Nome del sensore (EMGPAP)**
- Campo "Sensore" a testo libero, con i nomi già usati come suggerimento. Salvato come campo nuovo in `sessione.json` (`scrivi_campo` in `sessione.rs`).
- Diventa il nome del canale in SleepGuardian (oggi fisso "EMG massetere", che resta il valore se vuoto) e parte del nome dello ZIP.
- Uso consigliato: un logger con la sua SD per sensore, etichettati uguali, una scheda importata alla volta. Il logger non cambia ora.

**Cartella di destinazione (PolarPAP)**
- Come in EMGPAP, con "Cambia..."; all'inizio propone accanto alla sessione e ricorda la scelta.
- `folder.rs`: oggi `save` riscrive tutto `preferenze.json`, va aggiunta la chiave senza perdere quella della registrazione. Il file provvisorio va creato nella destinazione, che può essere un altro disco.

## Ordine dei lavori

Un ticket per PR, in ciascuna app (`EP-` in EMGPAP, `PP-` in PolarPAP):

1. Ritocchi grafici: testi, Shift, scritta dello scarto, via "Comandi".
2. Colonna ✓ e ✕, conferma automatica in PolarPAP.
3. Navigatore.
4. Media mobile in EMGPAP, curva blu in entrambe.
5. Nome del sensore (EMGPAP), cartella di destinazione (PolarPAP).

Metodo di `AGENTS.md`: subagente leggero con TDD e Ponytail, revisore indipendente, merge tuo. Solo dati sintetici su GitHub. Le issue le crei tu con `/to-tickets`; questo piano va prima in `docs/superpowers/plans/` di entrambe le repository.

## Verifica

- Test: `cargo test --locked` da `app/src-tauri/`; in PolarPAP anche `./test.command` e `node --test app/ui-tests/*.test.js` (la CI non lo esegue).
- Test nuovi: passi di zoom e voce precedente/successiva; export PolarPAP con proposta intatta, scartata e con shift; media EMG con buchi e difetti; nome sensore nel manifest; due sensori con lo stesso orario danno due sessioni; preferenze con entrambe le cartelle.
- Prova nell'app con `cargo run` e notte sintetica (`cargo run --example genera_notte` in EMGPAP): schermate chiare e scure del navigatore a finestra larga e a 900 px.
- Un pacchetto per app importato in SleepGuardian: anomalie, canali e nomi.
- La prova su Windows non è possibile: lì si verifica solo la compilazione.
