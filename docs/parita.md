# Parità tra PolarPAP e PolarPAP 2.0 - PP-17

## In parole semplici

La nuova app (PolarPAP 2.0) copre le funzioni principali di PolarPAP. Prima di passare vanno corrette due differenze ([PP-26](https://github.com/vincenzojrs/ECG-Polar-Recording-System/issues/57)), registrata una notte vera e provati copia e incolla. Il passaggio lo decide il proprietario.

Il confronto è stato fatto il 2026-12-29 leggendo il codice delle due app (`Sources/` e `app/`), non usandole con la fascia. "Coperta" vuol dire che la funzione c'è nel codice della nuova app, non che sia stata provata in una notte vera.

## Registrazione

| Funzione di PolarPAP | PolarPAP 2.0 |
|---|---|
| Ricerca di 20 secondi, nome e dBm, collega e scollega | Coperta |
| Stato, batteria, contatto, battito, ultimo R-R, ECG degli ultimi 10 secondi | Coperta |
| Riconnessione dopo 3 secondi, ripetizione se la preparazione supera 35 secondi | Coperta |
| Avvisi di ECG o battito mancanti e riconnessione se il battito si ferma | Coperta |
| Avvio e stop, durata trascorsa, scelta della cartella | Coperta |
| File `schema_version` 1: ECG, battito, R-R, HRV, eventi, orologio | Coperta. Il confronto automatico con i file prodotti dal codice Swift passa |
| Mac tenuto sveglio, conferma in uscita a registrazione in corso | Coperta |
| Eventi recenti | Solo dall'avvio della registrazione, per scelta (PP-23). Coperta in parte, da correggere ([PP-26](https://github.com/vincenzojrs/ECG-Polar-Recording-System/issues/57)) |
| Accesso alla cartella dal Finder | Coperta, con "Mostra nella cartella" |

## Consultazione

| Funzione di PolarPAP | PolarPAP 2.0 |
|---|---|
| Aprire una sessione o la cartella che le contiene | Coperta, anche da ZIP |
| Elenco con inizio, durata e stato | Coperta |
| Battito medio, interruzioni e tempo totale | Coperta, nella sessione aperta |
| Grafici di ECG, R-R, battito e HRV, grezza o filtrata | Coperta |
| Zoom trascinando, durate fisse, avanti e indietro, ritorno alla notte intera | Diversa per scelta (PP-25): vista minima di 10 secondi, in PolarPAP di 1 secondo. Il cursore di posizione e il menu del tasto destro sono sostituiti da Maiusc e trascinamento, "Annulla zoom" ed Esc |
| Campioni ECG originali fino a 30 secondi | Coperta |
| Finestre HRV con copertura e R-R segnalati | Coperta. I quattro valori in evidenza sono sostituiti dalla tabella e dal cursore |
| Eventi della sessione | Coperta in parte, da correggere ([PP-26](https://github.com/vincenzojrs/ECG-Polar-Recording-System/issues/57)) |

## Orario

| Funzione di PolarPAP | PolarPAP 2.0 |
|---|---|
| Copia con orario spostato di una sessione salvata | Diversa per scelta (PP-25): "Esporta" crea un pacchetto ZIP con lo scarto applicato, non una cartella |
| Anteprima di inizio e fine | Coperta in parte, da correggere ([PP-26](https://github.com/vincenzojrs/ECG-Polar-Recording-System/issues/57)) |
| Filtro facoltativo degli R-R che tornano indietro | Coperta, nel riquadro "Shift"; si applica con "Esporta" |
| Originale invariato | Coperta |

La nuova app sa anche creare la copia in una cartella `_shifted` allo stop della registrazione, con lo scarto impostato prima.

## Escluse per scelta del proprietario

Decise il 2026-12-29.

| Funzione di PolarPAP | Cosa resta nella nuova app |
|---|---|
| Elenco dei file di una sessione, con dimensioni e apertura del singolo file | "Mostra nella cartella" |
| Nuovo inizio scritto come data e ora nello Shift | Scarto in verso, ore, minuti e secondi |
| Battito medio e numero di file nelle righe dell'elenco | Battito medio nella sessione aperta |
| Cmd+R per avviare e fermare la registrazione | I pulsanti. In PolarPAP Cmd+R ferma la registrazione senza chiedere conferma |
| Nome della fascia nelle righe dell'elenco | Nella sessione aperta |
| Pulsante per aggiornare l'elenco | L'elenco si aggiorna rientrando in Consultazione |
| Numero di R-R e di letture del battito sopra i grafici | Nessuno |
| Ora di fine nella testata della sessione | Evento "Fine" |
| Opzione di riga di comando `--hardware-test` | La prova con la fascia descritta in `app/README.md` |

## Da correggere prima del passaggio

Decise il 2026-12-29, in [PP-26](https://github.com/vincenzojrs/ECG-Polar-Recording-System/issues/57).

1. **Eventi tecnici**
   In parole semplici: quando qualcosa va storto, la nuova app spesso non dice che cosa.
   Firmware, stato del Bluetooth, errori Bluetooth, ECG o battito mancanti, riconnessione richiesta, salti dell'orologio della fascia, R-R arrivati tardi, cambio dell'ora del Mac e riallineamento degli R-R compaiono come "Avviso tecnico", senza dettaglio. Nei file della sessione restano.
   Il motivo di una disconnessione non compare tra gli eventi e non resta nei file: la nuova app scrive sempre `Disconnected`, PolarPAP scrive il motivo dato da macOS quando c'è. Deciso il 2026-12-29: la nuova app scriverà il motivo come PolarPAP.

2. **Anteprima dello Shift**
   In parole semplici: si vede la nuova ora ma non il giorno.
   PolarPAP mostra data e ora, originali e spostate, affiancate. La nuova app mostra solo l'ora di "Nuovo inizio" e "Nuova fine": uno scarto che passa la mezzanotte non si nota.

## Da provare prima del passaggio

1. **Copia e incolla**
   In parole semplici: nei campi di testo potrebbero non funzionare.
   La nuova app non ha il menu Modifica di macOS (`app/src-tauri/src/main.rs`), che di norma attiva Cmd+C, Cmd+V e Cmd+A. È un sospetto dal codice, non provato. Prova: con una sessione aperta, "Annota", scrivi nel campo "Nota", copia e incolla. Prova anche a selezionare e copiare un messaggio di errore e il dettaglio di un evento, che in PolarPAP si possono copiare.

2. **Notte vera**
   In parole semplici: una notte registrata con la nuova app, controllata e letta da Sleep Guardian.
   - Chiudi PolarPAP e le altre app che usano la fascia.
   - Compila e avvia la nuova app come in [`app/README.md`](../app/README.md), registra la notte e ferma.
   - Dalla radice: `python3 Tests/validate_session.py <cartella della sessione>` non deve dare errori.
   - In Consultazione apri la sessione, premi "Esporta" e importa il file in Sleep Guardian.
   - Riporta nella issue solo l'esito. Nessun file, dato o percorso della notte va nella repository o nella issue.

## Il passaggio

Lo decide il proprietario dopo le correzioni e le due prove. La rimozione dell'app Swift non fa parte di questo ticket: `Tests/golden.command` usa il suo codice per produrre i file di riferimento, e `build.command`, `test.command` e `benchmark.command` la compilano o la misurano.
