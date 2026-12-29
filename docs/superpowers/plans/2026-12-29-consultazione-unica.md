# Consultazione unica ed Esporta - piano di consegna

In parole semplici: dal prototipo al codice. Postprocessing e Shift spariscono come aree, il loro lavoro passa in Consultazione e un solo pulsante crea il pacchetto per SleepGuardian. Cinque ticket, uno per PR, in quest'ordine.

**Fonti:** [brief](../../design/brief.md) 4.2, 4.3, 5 e 6; [prototipo](../../design/prototipo/README.md). Se si contraddicono vale il brief.

## Deciso dal proprietario (29/12/2026)

1. Due aree: Registrazione e Consultazione. L'esportazione EDF+ si toglie.
2. Cursore, zoom e gesti come in SleepGuardian (`app/plot.js`, `app/night.js`).
3. Lo Shift imposta lo scarto; si applica solo esportando.
4. Il pacchetto è un solo ZIP e contiene sempre i segnali originali.
5. Le medie si esportano come impostazioni in `session.json`, campo `moving_averages`.

## Invarianti

- I campioni e i file registrati non si modificano. `schema_version` resta 1.
- Le interruzioni non si colmano. "Battiti NN non verificati" e "Non per diagnosi" restano a video.
- La copia con scarto creata allo stop della registrazione non cambia.
- `Sources/` (app Swift) non si tocca. Solo dati sintetici.
- Ogni gesto con il mouse ha un'alternativa da tastiera.
- L'app funziona dopo ogni ticket: le aree vecchie si tolgono per ultime.

## Ticket proposti

Le sigle sono provvisorie: vanno confermate creando le issue.

### PP-25 - Grafici di Consultazione: durate, zoom e cursore

Dipende da: niente. File: `app/ui/consultazione.js`, `index.html`, `style.css`.

- [ ] Sette durate; via i campi "Da" e "A".
- [ ] Tutti i gesti della tabella in 4.2, tranne quelli dell'annotazione aperta (PP-27).
- [ ] Cursore comune ai quattro grafici, con valore e ora. Un clic lo ferma, Esc lo libera.
- [ ] "Annulla zoom" torna alla vista precedente.
- [ ] Il cursore non ridisegna le curve.

### PP-26 - Medie mobili nei grafici e box HRV

Dipende da: PP-25. File: `view.rs`, `main.rs` (`session_average`), `consultazione.js`.

- [ ] Comando in Battito, R-R e HRV, con slider visibile solo a media accesa.
- [ ] Da 10 a 300 secondi a passi di 10; HRV 3, 5, 7 o 9 finestre. Le regole di calcolo di PP-13 non cambiano.
- [ ] Risultati uguali al calcolo indipendente anche alle nuove ampiezze estreme.
- [ ] Accendere, spegnere e regolare non sposta nulla.
- [ ] Titolo HRV sopra le scelte; avviso piccolo in basso a destra.

### PP-27 - Tabella unica: eventi, annotazioni e anomalie

Dipende da: PP-25. File: `annotazioni.js`, `anomalie.js`, `consultazione.js`.

- [ ] Una tabella con filtri e conteggi; un clic sull'ora porta i grafici ai due minuti attorno.
- [ ] Si annota da grafico, pulsante e tastiera; la nuova riga compare subito nella tabella e sui grafici.
- [ ] Anomalie: Conferma, Scarta, Annulla decisione. File e soglie di PP-15 non cambiano.
- [ ] Restano la conferma con un modulo non salvato e i blocchi per ZIP e sessioni interrotte.

### PP-28 - Riquadro Shift ed Esporta

Dipende da: PP-26, PP-27. File: `shift.rs`, `shift_view.rs`, un modulo nuovo per il pacchetto, `main.rs`, `consultazione.js`.

- [ ] Riquadro Shift con anteprima di inizio e fine, filtro R-R ed errore di validazione.
- [ ] ZIP con il contenuto di 4.3. Lo scarto usa lo stesso codice della copia di oggi.
- [ ] Prova: senza scarto i CSV nello ZIP sono identici byte per byte a quelli della sessione.
- [ ] Prova: con scarto i CSV sono identici a quelli della copia `_shifted`.
- [ ] Prova: disco pieno e annullamento non lasciano file, e la sessione non cambia.
- [ ] Schermate: scelta, in corso, non riuscita, riuscita.
- [ ] Un pacchetto sintetico si importa in SleepGuardian (`prepare` e `channels` di `engine/polar.js`).

### PP-29 - Togliere Postprocessing, Shift ed EDF+

Dipende da: PP-28. File: `postprocessing.js`, `esportazione.js`, `shift.js`, `edf.rs`, `tests/edf.rs`, `tests/export.rs`, `main.rs`, `index.html`, `app/README.md`.

- [ ] Menu con due voci. Nessun codice, comando o testo rimasto delle aree tolte.
- [ ] La copia allo stop funziona come prima: cambia solo il rimando a "Shift" se fallisce.
- [ ] `app/README.md` descrive il nuovo percorso e la prova a mano.

**Dopo:** PP-24 (#43), l'estrazione da ZIP, va riscritta: il comando ora sta in Consultazione.

## Da decidere prima di PP-28

- Esportare durante una registrazione. Consiglio: no, come lo Shift di oggi.
- Sessione che ha già uno scarto. Consiglio: stesso avviso di oggi, con la somma.

## In SleepGuardian

La lettura di annotazioni e medie è la [issue #94](https://github.com/vincenzojrs/SleepGuardian/issues/94). Può procedere in parallelo: finché non è pronta il pacchetto si importa e quei dati vengono ignorati.
