# PolarPAP 2.0 - wireframe

Versione approvata il 27/12/2026. Definisce struttura, comandi e testi delle schermate; i grigi non sono lo stile definitivo.

Apri `index.html` in un browser. Non serve la rete. I collegamenti tra le schermate funzionano.

- Colori, caratteri e spaziature non sono decisi: se ne occupa PP-18 (#20).

## Screenshot

**Registrazione**

| Pronta | In corso |
|---|---|
| ![Pronta](screenshot/Reg-Pronta.png) | ![In corso](screenshot/Reg-InCorso.png) |

| Segnale non valido: rumore | Terminata |
|---|---|
| ![Segnale non valido: rumore](screenshot/Reg-Rumore.png) | ![Terminata](screenshot/Reg-Terminata.png) |

**Consultazione**

| Elenco sessioni | Dettaglio di una notte |
|---|---|
| ![Elenco sessioni](screenshot/Cons-Elenco.png) | ![Dettaglio di una notte](screenshot/Cons-Dettaglio.png) |

**Postprocessing**

| Annotazioni | Anomalie |
|---|---|
| ![Annotazioni](screenshot/Post-Annotazioni.png) | ![Anomalie](screenshot/Post-Anomalie.png) |

| Esportazione EDF+ |
|---|
| ![Esportazione EDF+](screenshot/Post-Esportazione.png) |

**Shift**

| Anteprima |
|---|
| ![Anteprima](screenshot/Shift-Anteprima.png) |

## Da sapere

- Dati e nomi negli esempi sono sintetici.
- "Segna adesso" è solo disegnato. Comportamento previsto: fissa subito l'ora, poi si scrive il nome; ogni annotazione si può rinominare o eliminare.
- Nei grafici, sopra un'annotazione, compare la nota; se manca, il tipo.

## Differenze dal brief

Il brief è quello di #23, tolto da `main` con #25 e non ancora aggiornato.

- Consultazione: tolta la vista "File"; nella scheda "Cartella" c'è "Mostra nella cartella".
- Registrazione: non c'è la nota fissa (coperchio aperto, battiti NN non verificati, non per diagnosi).
- Shift: non è scritto che nella copia l'HRV resta calcolata sull'originale; di inizio e fine si vede solo l'ora, il giorno sta in testa alla schermata.
- Registrazione: aggiunte annotazione dal vivo, scelta della cartella al primo avvio e cartella predefinita.

## Ancora da decidere

**Registrazione**

- Livello di ogni stato (qui: la proposta del brief)
- Segno dello scarto
- Priorità tra problemi simultanei
- Conteggio verso lo stop durante disconnessione ed ECG interrotto
- Se un tratto buono sotto 1 minuto conta nei 15 minuti
- Tema scuro e distanza
- Copia dopo un errore di scrittura (qui: no)

**Consultazione**

- Come appare una sessione chiusa per errore di scrittura
- Quali HRV e R-R mostrare in una copia con filtro R-R
- Cosa si ricorda tra un avvio e l'altro

**Postprocessing**

- Ampiezze delle medie mobili
- Ampiezza e soglia delle anomalie
- Tipi di annotazione
- Se si annullano conferma e scarto
- Modulo non salvato quando si chiude la sessione

**Shift**

- Segno dello scarto
- Come trattare una sessione chiusa per errore di scrittura

## Schermate

### Registrazione

**Percorso principale**

- Pronta: `Reg-Pronta.html`
- Registrazione in corso: `Reg-InCorso.html`
- Registrazione terminata: `Reg-Terminata.html`

**Collegare la fascia**

- Da cercare: `Reg-DaCercare.html`
- Ricerca: `Reg-Ricerca.html`
- Fascia trovata: `Reg-FasciaTrovata.html`
- Preparazione: `Reg-Preparazione.html`
- Calibrazione: `Reg-Calibrazione.html`

**Prima di partire: cosa manca**

- Bluetooth spento: `Reg-BluetoothSpento.html`
- Senza permesso: `Reg-SenzaPermesso.html`
- Nessuna fascia: `Reg-NessunaFascia.html`
- Senza cartella: `Reg-SenzaCartella.html`
- Primo avvio: `Reg-PrimoAvvio.html`
- Cambia cartella: `Reg-CambiaCartella.html`

**Problemi durante la notte**

- Riconnessione: `Reg-Riconnessione.html`
- ECG interrotto: `Reg-ECGInterrotto.html`
- Rumore: `Reg-Rumore.html`
- Contatto assente: `Reg-ContattoAssente.html`
- Ritorno breve: `Reg-RitornoBreve.html`

**Chiusura**

- Stop automatico: `Reg-StopAutomatico.html`
- Copia fallita: `Reg-CopiaFallita.html`
- Errore di scrittura: `Reg-ErroreScrittura.html`
- Uscita durante la registrazione: `Reg-Uscita.html`

**A 1120 px**

- Pronta - 1120: `Reg-1120-Pronta.html`
- Registrazione in corso - 1120: `Reg-1120-InCorso.html`

### Consultazione

**Percorso principale**

- Elenco sessioni, con registrazione in corso: `Cons-Elenco.html`
- Completata, con buchi nei dati: `Cons-Dettaglio.html`
- ECG ravvicinato, campioni originali: `Cons-ECG-10-secondi.html`
- Eventi e annotazioni: `Cons-Eventi.html`

**Prima di aprire una sessione**

- Nessuna cartella: `Cons-Nessuna.html`
- Elenco vuoto: `Cons-ElencoVuoto.html`
- Caricamento: `Cons-Caricamento.html`

**Sessioni particolari**

- Sessione interrotta: `Cons-Interrotta.html`
- Chiusa per stop automatico: `Cons-ChiusaPerStop.html`
- Da ZIP: `Cons-DaZIP.html`
- File illeggibile: `Cons-FileIlleggibile.html`

**A 1120 px**

- Completata - 1120: `Cons-1120-Dettaglio.html`

### Postprocessing

**I quattro strumenti**

- Media mobile: `Post-Media.html`
- Annotazioni: `Post-Annotazioni.html`
- Anomalie e rumore: `Post-Anomalie.html`
- Esportazione EDF+: `Post-Esportazione.html`

**Annotazioni e casi vuoti**

- Nessuna sessione: `Post-Nessuna.html`
- Nessuna annotazione: `Post-AnnVuota.html`
- Conferma di rimozione: `Post-Rimozione.html`
- Salvataggio fallito: `Post-SalvataggioFallito.html`

**Sessioni particolari**

- Sessione da ZIP: `Post-DaZIP.html`
- Sessione interrotta: `Post-Interrotta.html`
- Nessuna anomalia: `Post-NessunaAnomalia.html`

**Esito dell'esportazione**

- Esportazione in corso: `Post-ExpInCorso.html`
- Esportazione riuscita: `Post-ExpRiuscita.html`
- Esportazione fallita: `Post-ExpFallita.html`

**A 1120 px**

- Annotazioni - 1120: `Post-1120-Annotazioni.html`

### Shift

**Creare la copia**

- Anteprima: `Shift-Anteprima.html`
- Creazione in corso: `Shift-InCorso.html`
- Copia creata: `Shift-Riuscita.html`
- Copia non creata: `Shift-Errore.html`

**Controlli prima di creare**

- Data non valida: `Shift-DataNonValida.html`
- Scarto zero: `Shift-ScartoZero.html`
- Durante una registrazione: `Shift-DuranteRegistrazione.html`
- Scarto già applicato: `Shift-GiaApplicato.html`

**Sessioni che non si possono spostare**

- Nessuna sessione: `Shift-Nessuna.html`
- Sessione interrotta: `Shift-Interrotta.html`
- Sessione da ZIP: `Shift-DaZIP.html`

**A 1120 px**

- Anteprima - 1120: `Shift-1120-Anteprima.html`

### Componenti

**Componenti**

- Componenti: `Componenti.html`
