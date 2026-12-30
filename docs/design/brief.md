# Brief di design - PolarPAP 2.0

In parole semplici: un'app per computer che registra di notte il segnale del cuore da una fascia toracica e permette di rileggerlo il mattino. Serve disegnarne l'interfaccia definitiva partendo dal wireframe in scala di grigi, approvato il 27/12/2026 (`wireframe/index.html`, da aprire in un browser). Struttura, comandi e testi vengono da lì. Questo testo basta anche da solo.

**Aggiornamento del 29/12/2026.** Le aree sono due: Registrazione e Consultazione. Postprocessing e Shift confluiscono in Consultazione e l'esportazione EDF+ esce dal prodotto. Per Registrazione restano i riquadri di prima. Per Consultazione vale il [prototipo](prototipo/README.md), che sostituisce i wireframe `Cons-*`, `Post-*` e `Shift-*`.

## 1. Cos'è e per chi

- App desktop (Mac e Windows) con interfaccia web, in italiano. I dati restano sul computer.
- È per chi dorme con un apparecchio PAP (ventilazione a pressione positiva per le apnee) e vuole affiancare ai dati del PAP quelli del cuore.
- La fascia è il Polar H10, collegata in Bluetooth.
- È uno strumento di esplorazione personale, non un dispositivo medico: nessun testo deve suggerire una diagnosi.

## 2. Contesto d'uso

- **La sera:** si indossa la fascia, si collega, si controlla il segnale, si avvia e si va a letto. Serve capire in pochi secondi se tutto è a posto, anche con poca luce e a distanza.
- **La notte:** nessuno guarda lo schermo. L'app tiene sveglio il computer, si ricollega da sola e non emette suoni.
- **Il mattino:** si controlla com'è andata, si rilegge la notte, si annotano tratti, si crea la copia con l'orario corretto.
- Finestra di riferimento: larghezza da 1120 a 1440 px e oltre, minimo 900 px. Niente layout per telefono.

## 3. Glossario

| Termine | Significato | Unità |
|---|---|---|
| ECG | Tracciato elettrico del cuore, 130 campioni al secondo | mV |
| Battito | Frequenza cardiaca inviata dalla fascia | bpm |
| R-R | Tempo tra due battiti | ms |
| HRV | Variabilità degli intervalli R-R, calcolata su finestre di 5 minuti: R-R medio, SDRR, RMSSD (ms), pNN50 (%) | ms, % |
| R-R filtrati (candidati) | R-R rimasti dopo aver escluso in automatico quelli sospetti; i grezzi sono tutti quelli ricevuti. Restano non verificati | ms |
| Battiti NN | Battiti di origine normale. L'app non li verifica: va sempre scritto | - |
| Contatto | La fascia dice se tocca la pelle: buono o da controllare | - |
| Segnale non valido | Contatto assente, ECG rumoroso o dati mancanti. Un R-R irregolare da solo non basta | - |
| Scarto | Differenza costante tra l'orologio del computer e quello del PAP, con segno. Proposta: + vuol dire che l'orologio del PAP è avanti rispetto al computer e la copia si sposta in avanti; - il contrario | durata con segno, per esempio +2 min 30 s |
| Sessione | Una registrazione: una cartella `PolarPAP-<inizio UTC>-<6 caratteri>` (per esempio `PolarPAP-2026-01-15T21-15-00.000Z-000000`) con `session.json` e, per ogni ora, i file `000_ecg.csv`, `000_rr.csv`, `000_hr.csv`, `000_hrv.csv`, `000_events.csv`, `000_clock.csv` (poi `001_...`) | - |
| Sessione interrotta | Registrazione mai chiusa, per esempio per un arresto forzato: i dati scritti restano leggibili | - |
| Pacchetto | File ZIP creato da "Esporta", da importare in Sleep Guardian: contiene in un solo file tutto ciò che si è scelto | - |
| Sleep Guardian | Altro programma dello stesso utente che legge queste sessioni e le confronta con il PAP | - |

**Come si scrivono i tempi.** Le ore del giorno sono in formato `hh:mm:ss` (per esempio 22:15:00). Le durate hanno sempre le unità (per esempio 6 min 12 s, 1 h 12 min 44 s), compresi conteggi e scarto. Così non si confondono.

## 4. Struttura

Barra laterale con due voci, Registrazione e Consultazione, più il riquadro **Sessione aperta** (data, ora di inizio, stato, "Chiudi sessione"). La sessione aperta è una sola.

Come si apre, si cambia e si chiude:

- **Si apre** in Consultazione: "Apri" su una riga dell'elenco, oppure "Apri ZIP...". Anche "Apri in Consultazione", dopo la fine di una registrazione, apre la sessione appena chiusa. Una sessione in registrazione non si apre.
- **Si cambia** aprendone un'altra. "Torna all'elenco" mostra l'elenco, dove stanno "Apri cartella..." e "Apri ZIP...", e lascia aperta la sessione corrente finché non se ne sceglie un'altra.
- **Si chiude** con "Chiudi sessione" nella barra laterale: si torna all'elenco in Consultazione.
- Passando a Registrazione e tornando la sessione resta la stessa.

Ogni schermata ha la stessa impostazione: in testa un pannello principale con titolo, spiegazione, un valore in evidenza (di solito la durata) e il comando principale; accanto, un riquadro con i comandi secondari; sotto, riquadri, grafici e tabelle. Fa eccezione la sessione aperta in Consultazione: in testa c'è il riquadro del titolo, con giorno e ora di inizio (per esempio "15-16 gennaio 2026 alle 23:00", capitolo 4.2).

Una registrazione in corso resta visibile da ogni area, con un avviso in alto (stato, durata, scarto, "Vai alla registrazione") e l'indicazione "(in corso)" nel menu. Anche stop automatico ed errori di salvataggio si vedono da ogni area.

### 4.1 Registrazione

Scopo: collegare la fascia, controllare il segnale, registrare.

| Elemento | Contenuto |
|---|---|
| Fascia | Elenco delle fasce trovate (nome, forza del segnale in dBm), Cerca, Collega, Scollega, batteria in %. Durante la registrazione il riquadro si chiude; riaperto mostra nome, segnale radio e batteria, con Cerca e Scollega spenti |
| Stato | Messaggio principale (tabella al capitolo 5) |
| Comando | Durata, ora di inizio, Avvia / Ferma registrazione. Avvia è attivo solo con fascia pronta e cartella scelta, anche dopo una registrazione terminata o fermata da un errore |
| Scarto dell'orologio PAP | Verso (+ o -), ore, minuti, secondi. Accanto al campo è scritto: "+ : l'orologio del PAP è avanti rispetto al computer, la copia si sposta in avanti" (proposta da confermare). Si imposta prima; durante il riquadro si chiude e, riaperto, è bloccato. Con scarto zero non nasce nessuna copia; altrimenti allo stop, anche automatico, nasce una copia con gli orari spostati e l'originale resta intatto. Il titolo del riquadro mostra lo scarto, anche a riquadro chiuso: quello scritto prima, quello in uso durante |
| Annotazione | "Segna adesso", attivo solo durante la registrazione: fissa subito l'ora, il nome si scrive dopo. Ogni annotazione si può rinominare o eliminare. Prima dell'avvio il riquadro è spento e dice "Si attiva quando avvii la registrazione". Sta sempre a destra del messaggio di stato |
| Valori dal vivo | Battito (bpm) e ultimo R-R (ms). Dall'avvio in poi anche contatto e segnale valido o non valido |
| ECG dal vivo | Ultimi 10 secondi, mV |
| Eventi recenti | Ora, evento, dettaglio, annotazioni comprese. Il riquadro c'è sempre: prima dell'avvio ha solo le intestazioni |
| Cartella | Percorso scelto, Cambia cartella, Mostra nella cartella. Al primo avvio si sceglie la cartella predefinita. Cambiandola si decide se vale solo per la prossima registrazione o se diventa la nuova predefinita. Durante la registrazione il riquadro si chiude; riaperto mostra percorso, nota e comandi: Cambia cartella è spento, Mostra nella cartella resta attivo. Con la scelta per una sola volta la nota dice "Vale solo per questa registrazione." |

Sono vietati durante la registrazione: cambiare fascia, scollegare, cambiare cartella.

Deciso il 28/12/2026: la schermata ha gli stessi riquadri, nello stesso ordine, prima e durante la registrazione. Deciso il 29/12/2026: all'avvio Fascia, Cartella e Scarto si chiudono, si possono riaprire con la freccia e tornano aperti allo stop. Per il resto, dove i wireframe `Reg-*.html` mostrano riquadri ridotti a una riga, nascosti o disposti in altro modo, sono superati.

### 4.2 Consultazione

Scopo: rileggere una sessione, annotarla, decidere sulle anomalie, impostare lo scarto ed esportare. Tutto sta in una sola schermata. I campioni registrati non si modificano mai.

**Aprire**

- Si apre una cartella (di una sessione o che ne contiene) o un archivio ZIP.
- Elenco: inizio, durata, stato (Completata, Interrotta, In registrazione), note (stop automatico, interruzioni, file illeggibile, da ZIP). La sessione in registrazione non si apre fino allo stop.
- Tempi attesi: grafici entro 2 secondi e una finestra di 30 secondi entro 500 ms, anche per una notte di circa 600 MB. Aprire l'elenco non rallenta una registrazione.

**Dall'alto in basso**

| Riquadro | Contenuto |
|---|---|
| Sopra | "Torna all'elenco" |
| Riquadro del titolo | Giorno e ora di inizio, **Esporta** (azione principale) e, in piccolo, stato, fascia, fuso orario e cartella con "Mostra nella cartella"; se non si può annotare, il motivo. Sotto, gli avvisi solo se c'è un problema |
| Valori | Durata, Battito medio e Interruzioni (numero e tempo totale), tre riquadri della stessa misura |
| Shift | Espandibile. Verso, ore, minuti, secondi, nuovo inizio e nuova fine, filtro "Escludi gli R-R che tornano indietro nel tempo" |
| Zoom | Intervallo mostrato, Indietro, Avanti, "Annulla zoom", durate, "Comandi" con gesti e tasti |
| Grafici e voci | Battito (bpm), R-R (ms), HRV (ms, %), ECG (mV); sopra i primi tre una barretta per anomalia, larga quanto l'anomalia, piena se confermata e vuota se da decidere. A destra, da 1000 px, la colonna delle voci dell'intervallo, alta quanto il riquadro del Battito |
| Eventi, annotazioni e anomalie | Espandibile. Una sola tabella |
| Finestre HRV | Espandibile. La tabella delle finestre |

**Shift**

- Imposta lo scarto e basta: non crea copie da sé. Si applica quando si esporta.
- Il testo accanto ai campi resta "+ : l'orologio del PAP è avanti rispetto al computer, la copia si sposta in avanti".
- Uno scarto non valido si segnala nel riquadro e blocca l'esportazione.
- Si spostano tutti gli orari assoluti e UTC, annotazioni comprese. Valori del segnale, tempo relativo della fascia e tempo monotono restano uguali. L'HRV resta calcolata sull'originale.

**Eventi, annotazioni e anomalie**

- Una sola tabella in ordine di tempo: ora, fine, voce, dettaglio, origine, azioni. Filtri con il numero di righe: Tutto, Eventi, Annotazioni, Anomalie, Scartate. "Tutto" non comprende le scartate.
- Un clic sull'ora in tabella, o su una voce nella colonna, fissa il cursore sull'evento senza cambiare la durata; se l'evento è fuori vista i grafici scorrono fin lì.
- Nella colonna la voce scelta mostra dettaglio e pulsanti sulla stessa riga; "Scarta" e "Rimuovi" sono una "X". Dopo un'azione la scelta e il cursore passano alla voce vicina. Si annota con "Annota alle", in basso, o con il doppio clic sul grafico.
- **Annotazioni**: su un istante o un intervallo. Campi: inizio, fine facoltativa, tipo, nota. Si modificano e si rimuovono, con conferma. Appena salvate compaiono nella tabella e sui grafici. Stanno in `annotations.csv`. Tipi: Risveglio (`awakening`), Movimento (`movement`), Nota (`manual`). Sopra un'annotazione compare la nota; se manca, il tipo. Si annota anche una sessione chiusa per errore di scrittura, non una interrotta né una da ZIP. Con un modulo non salvato, chiudere la sessione o aprirne un'altra chiede conferma; all'uscita dall'app il testo si perde.
- **Anomalie**: proposte su battito, R-R e HRV con la mediana mobile della stessa notte. Ognuna si conferma o si scarta e la decisione si può annullare; le scartate non ricompaiono tra le proposte. La regola è sempre spiegata a video e non è una diagnosi. Soglie e file restano quelli decisi il 29/12/2026: battito almeno 15 bpm e R-R filtrati almeno il 25% dalla mediana dei 5 minuti attorno, RMSSD almeno il 50% dalla mediana di circa 1 ora (valori di partenza, non validati); le confermate vanno in `annotations.csv`, le scartate in `anomalies.csv`.
- **Rumore**: segnato in automatico, con origine "Automatico" e gli orari veri (`since_unix_ns`).

**Zoom e cursore, come in Sleep Guardian**

Durate: Notte intera, 1 ora, 10 minuti, 5 minuti, 2 minuti, 30 secondi, 10 secondi. Non ci sono campi "Da" e "A". Il riferimento per i dettagli è `app/plot.js` e `app/night.js` di Sleep Guardian.

| Gesto | Senza annotazione aperta | Con l'annotazione aperta |
|---|---|---|
| Muovere il mouse | Linea su tutti i grafici, con valore in alto e ora in basso | Uguale |
| Trascinare | Ingrandisce il tratto | Sceglie inizio e fine |
| Clic | Fissa il punto: ora e valori restano fermi su tutti i grafici e compare "Annota alle hh:mm:ss". Un altro clic lo sposta | Sceglie l'inizio e svuota la fine |
| Doppio clic | Apre l'annotazione su quell'istante | Come il clic |
| Maiusc e trascinare | Sposta la vista | Sposta la vista |
| Frecce, Indietro, Avanti | Spostano dell'80% della vista | Uguale, ma dentro un campo le frecce restano del campo |
| Esc | Libera il punto; se non c'è, torna alla notte intera | Dentro un campo non fa nulla sui grafici |

- "Annulla zoom" torna alla vista precedente.
- Un trascinamento sotto i 5 px è un clic. La vista minima è 10 secondi.
- Se la vista non contiene il punto fissato, il cursore non si vede finché non si libera o si sposta il punto.

**Medie mobili**

- Un comando in ogni riquadro di Battito, R-R e HRV. L'ECG non si smussa.
- Ampiezza con uno slider, che si vede solo a media accesa: da 10 secondi a 5 minuti, a passi di 10 secondi, per battito e R-R; 3, 5, 7 o 9 finestre (15-45 minuti) per l'HRV, perché ogni valore copre già 5 minuti.
- L'originale resta visibile sotto la media; le interruzioni restano vuote.
- Accendere, spegnere o regolare la media non sposta nulla: slider e legenda hanno sempre il loro spazio.
- È una vista: non modifica i file.

**HRV ed ECG**

- HRV: il titolo del riquadro sta sopra le scelte "Valore" e "Calcolata su" (R-R filtrati o grezzi). "Battiti NN non verificati. Non per diagnosi." sta in piccolo, in `testo-secondario`, in basso a destra sotto il grafico, nello stesso riquadro.
- ECG: oltre 30 secondi è una **panoramica ridotta**, che non mostra con affidabilità i singoli battiti; fino a 30 secondi mostra i **campioni originali**. L'etichetta va sempre scritta.

### 4.3 Esporta

Scopo: dare a Sleep Guardian un solo file con tutti i dati. È l'unica esportazione.

- I segnali originali ci sono sempre. Si sceglie che cosa aggiungere; si può esportare anche senza aggiungere nulla.

| Voce | Contenuto | Quando è spenta |
|---|---|---|
| Segnali originali | ECG, battito, R-R e HRV con i valori registrati, più eventi e orologio | Mai: è una riga fissa, "Sempre inclusi" |
| Annotazioni e anomalie | Annotazioni e anomalie confermate. Le anomalie da decidere restano fuori, e la finestra dice quante sono | Se non ce ne sono |
| Medie mobili | Le impostazioni delle medie accese (segnale e ampiezza), non le curve: Sleep Guardian le ricalcola dagli originali | Se nessuna media è accesa |

- Lo **Shift non è una scelta**: se nel riquadro c'è uno scarto, vale per tutto il pacchetto. La riga "Orari" lo dice.
- Nome: `AAAA-MM-GG_hhmmss_export.zip`, con l'ora di inizio già spostata.
- Il pacchetto nasce accanto alla cartella della sessione. Si scrive con un nome provvisorio e prende quello definitivo solo alla fine: se fallisce o si annulla non resta nessun file incompleto.
- "Riprova" riparte con le stesse scelte.
- Contenuto dello ZIP: `session.json`, i file `NNN_*.csv` e, se scelte, le annotazioni in `annotations.csv`. `anomalies.csv` (le scartate) resta fuori.
- Con uno scarto `session.json` ha i campi `time_shift_*` di oggi.
- Le medie stanno in un campo facoltativo di `session.json`; `schema_version` resta 1. Deciso il 29/12/2026:

```json
"moving_averages": [
  {"signal": "hr", "window_seconds": 300},
  {"signal": "rr", "window_seconds": 60},
  {"signal": "hrv", "window_seconds": 900}
]
```

- `signal` è `hr`, `rr` o `hrv`; per l'HRV la finestra è il numero di valori per 300 secondi. Senza medie il campo non c'è. Per l'HRV vale solo l'RMSSD sugli R-R filtrati, l'unico che Sleep Guardian mostra.
- Vicino alle interruzioni la curva di Sleep Guardian può differire di poco: le due app hanno regole diverse.
- La sessione di partenza resta invariata.
- Non si esporta una sessione interrotta né una aperta da ZIP: il pulsante è disattivato, con il motivo accanto.
- In Sleep Guardian la lettura di annotazioni e medie è la [issue #94](https://github.com/vincenzojrs/SleepGuardian/issues/94).

## 5. Stati e testi a video

Ogni messaggio ha un titolo e una spiegazione. Gli esempi con numeri sono sintetici.

### Registrazione

La colonna "Livello" è una **proposta** del wireframe, non una decisione: informazione (bordo sottile), attenzione (bordo tratteggiato), allarme (bordo doppio). Titolo e testo dicono comunque cosa succede.

| Stato | Titolo | Testo e azioni | Livello (proposta) |
|---|---|---|---|
| Da cercare | Bluetooth pronto | Indossa la fascia, inumidisci gli elettrodi e cerca il Polar H10. | informazione |
| Bluetooth spento | Bluetooth spento | Accendi il Bluetooth nelle impostazioni del computer, poi cerca di nuovo. Cerca resta attivo. | attenzione |
| Senza permesso | Permesso Bluetooth mancante | Consenti a PolarPAP di usare il Bluetooth nelle impostazioni del sistema, poi cerca di nuovo. Cerca resta attivo. | attenzione |
| Ricerca | Ricerca in corso | Cerco il Polar H10. La ricerca si ferma dopo 20 secondi. Azione: Ferma ricerca. | informazione |
| Nessuna fascia | Nessuna fascia trovata | Controlla che la fascia sia indossata, con gli elettrodi umidi e non collegata a un'altra app. | attenzione |
| Fascia trovata | Seleziona la fascia | Scegli la fascia dall'elenco e premi Collega. | informazione |
| Preparazione | Preparazione ECG | Lettura dei servizi di battito e misura della fascia. | informazione |
| Calibrazione | Calibrazione dell'orario | Raccolta dei primi pacchetti prima di registrare. Il pulsante di avvio si attiva alla fine. | informazione |
| Pronta | Pronta | ECG a 130 Hz, orario agganciato. Puoi avviare la registrazione. | informazione |
| Primo avvio | Scegli la cartella predefinita | Qui verranno salvate le tue registrazioni. Te lo chiediamo solo al primo avvio: potrai cambiarla quando vuoi da Registrazione. Azione: Scegli cartella. | nessuno |
| Cambia cartella | Vuoi cambiare cartella? | Finestra: cartella attuale, nuova cartella, Sfoglia, casella "Rendila predefinita" ("Senza la spunta vale solo per la prossima registrazione."). Annulla, Cambia cartella. | finestra di conferma |
| Senza cartella | Scegli la cartella | La fascia è pronta. Per avviare serve una cartella dove salvare la sessione. | attenzione |
| Registrazione | Registrazione in corso | ECG, battito e R-R salvati sul computer. Il computer resta sveglio. | informazione |
| Riconnessione | Collegamento perso: riconnessione in corso | La registrazione continua. I dati mancanti restano vuoti. Lo stop automatico vale anche con la fascia disconnessa. Segnale "Non valido" (dati mancanti); battito, R-R, contatto ed ECG non disponibili. | allarme |
| ECG interrotto | ECG interrotto | Nessun ECG da più di 3 secondi. La registrazione continua, il tratto resta vuoto. Segnale "Non valido"; battito, R-R e contatto restano visibili; nel grafico il tratto mancante è vuoto e dice "Nessun dato". | allarme |
| Rumore | Segnale non valido: rumore | Il salto tipico tra campioni ECG supera la soglia. "Dati non validi da 6 min 12 s. La registrazione si chiude da sola a 15 min. Nessun suono, solo questo avviso." | allarme |
| Contatto assente | Segnale non valido: contatto assente | La fascia segnala che non tocca la pelle. Controlla la fascia. Stesso conteggio del rumore. | allarme |
| Ritorno breve | Segnale buono, conteggio non ancora azzerato | Buono da 32 s. Il conteggio si azzera dopo almeno 1 minuto di dati buoni. "Conteggio a 6 min 12 s su 15 min". | attenzione |
| Stop automatico | Registrazione chiusa automaticamente | Motivo: 15 minuti continui di dati non validi (rumore, contatto assente o dati mancanti). Chiusa alle 03:47:12 come completata. Non mi riconnetto. Il computer può tornare in stop. Azione: Apri in Consultazione; sotto, originale ed eventuale copia. Avvia è spento: "Per una nuova registrazione cerca e collega la fascia." | allarme |
| Terminata | Registrazione terminata | La sessione è completata e salvata. Originale ed eventuale copia; Apri in Consultazione. Avvia resta attivo se fascia e cartella sono a posto. | informazione |
| Copia fallita | Sessione salvata, copia con scarto non riuscita | L'originale è completo e intatto. Spazio su disco insufficiente per la copia: liberalo, poi esporta la sessione con lo Shift, in Consultazione. | allarme |
| Errore di scrittura | Registrazione fermata: errore di scrittura | Impossibile scrivere nella cartella alle 00:18:20. La fascia resta collegata. Conserva la cartella della sessione e controlla lo spazio libero su disco. A video: durata raggiunta, evento "Errore di scrittura", cartella con i dati scritti e, se c'è uno scarto, "Copia con scarto non creata: la sessione non è completata." Avvia resta attivo. | allarme |
| Uscita durante la registrazione | Fermare la registrazione e uscire? | Finestra di conferma: "I file verranno chiusi prima di uscire." (più la copia, se c'è uno scarto). Continua a registrare (predefinita), Ferma ed esci. | finestra di conferma |

Dopo il ritorno al segnale buono, lo stato torna quello normale di registrazione.

### Consultazione

| Stato | Titolo o contenuto | Testo |
|---|---|---|
| Nessuna cartella | Nessuna cartella scelta | Apri una sessione, la cartella che le contiene o un archivio ZIP. |
| Elenco vuoto | Nessuna sessione in questa cartella | Scegli un'altra cartella o un archivio ZIP. |
| Elenco | Tabella "Sessioni" | - |
| Caricamento | Caricamento della sessione... | Leggo battito, R-R, HRV, eventi e panoramica ECG. |
| Completata | Riepilogo, strumenti e grafici | - |
| Buchi nei dati | Buchi nei dati | 2 interruzioni, 4 min 30 s in totale. Le curve restano spezzate: i buchi non si colmano. |
| Interrotta | Sessione interrotta | La registrazione non è stata chiusa. Si consultano i dati scritti fino all'interruzione; il resto non esiste. Lo Shift non è disponibile. Durata: non disponibile. Interruzioni contate dagli eventi scritti. A video: "Ultimo dato scritto: 02:41:07. Nessuna curva, evento o annotazione dopo." |
| Da ZIP | Aperta da archivio ZIP | Si può consultare. Per annotare o esportare, prima estrai l'archivio in una cartella. Estrai in una cartella. |
| File illeggibile | File illeggibile | Il file (nome, per esempio 001_rr.csv) non si può leggere. Gli altri dati restano disponibili; R-R e HRV di quell'ora sono non disponibili. Nessun file è stato modificato. |
| Chiusa per stop | Perché è finita | Stop automatico alle 03:47:12 dopo 15 minuti continui di dati non validi. Il rumore registrato resta nei file. |

### Strumenti di Consultazione

| Stato | Titolo | Testo e azioni |
|---|---|---|
| Media mobile | (legenda sotto il grafico) | Originale, Media mobile. |
| Annotazione salvata | (avviso in basso) | Annotazione delle 01:19:32 salvata: è nella tabella e sui grafici. |
| Ora non valida | (nel modulo) | Scrivi le ore nel formato hh:mm:ss. |
| Rimozione | (nella riga della tabella) | Conferma rimozione, Annulla. |
| Salvataggio fallito | Annotazione non salvata | Non riesco a scrivere annotations.csv. La nota resta nel modulo: controlla spazio e permessi, poi riprova. I campioni non sono stati toccati. Riprova. |
| Anomalia proposta | Origine "Suggerita" | Conferma, Scarta. |
| Anomalia decisa | Origine "Confermata" o "Scartata" | Annulla decisione. |
| Scarto non valido | (nel riquadro Shift) | Scarto non valido: scrivi numeri interi senza segno, con minuti e secondi da 0 a 59. |

### Esporta

| Stato | Titolo | Testo e azioni |
|---|---|---|
| Scelta | Esporta per SleepGuardian | SleepGuardian riceve un solo file con tutti i dati. Scegli che cosa aggiungere ai segnali originali; la sessione di partenza resta invariata. Annulla, Esporta. |
| Orari | Orari | Come registrati: nessuno scarto nella box Shift. Oppure: Shift di +2 min 30 s: si applica a tutto il pacchetto. |
| Scarto non valido | (errore) | Scarto non valido: correggilo nella box Shift prima di esportare. Esporta disattivato. |
| In corso | Esportazione in corso... | Preparo il pacchetto. La sessione di partenza resta invariata. Barra con percentuale. Annulla esportazione. |
| Non riuscita | Esportazione non riuscita | Motivo e rimedio, per esempio: Non riesco a scrivere il pacchetto: lo spazio sul disco non basta. Libera spazio, poi riprova. Poi: La sessione di partenza è invariata e non è rimasto nessun file incompleto. Le tue scelte sono ancora qui. Chiudi, Riprova. |
| Riuscita | Esportazione riuscita | La sessione di partenza è invariata. Importa questo file in SleepGuardian. Pacchetto, contenuto. Chiudi, Mostra nella cartella. |
| Interrotta | (accanto al pulsante) | Una sessione interrotta non si esporta. |
| Da ZIP | (accanto al pulsante) | Per esportare estrai prima l'archivio. |

## 6. Regole da non violare

1. Assente non è zero: si scrive "non disponibile". I buchi nei dati non si colmano e le curve restano spezzate.
2. L'HRV porta sempre "Battiti NN non verificati" e "Non per diagnosi".
3. I campioni e i file registrati non si modificano mai. Consultazione aggiunge solo `annotations.csv` e `anomalies.csv` nella cartella della sessione; Esporta crea un file nuovo.
4. Guardare non scrive: zoom, cursore, medie mobili e scarto non toccano i file della sessione. Fa eccezione il rumore, che si segna da solo in `annotations.csv`.
5. Stati e gravità si capiscono dal testo, non solo da colore o tono. Vale anche con i colori definitivi.
6. Tutto si usa da tastiera, con focus sempre visibile. Ogni azione sui grafici fatta con il mouse ha un'alternativa da tastiera. Dopo un comando il focus va a un elemento vicino sensato (per esempio da Avvia a Ferma e viceversa, da Rimuovi a Conferma rimozione, dopo una decisione alla proposta successiva), mai all'inizio della pagina.
7. Nessun suono durante la notte.
8. Testi in italiano, chiari e brevi, con il trattino "-"; niente emoji.
9. Nessuna risorsa scaricata dalla rete; nessun dato personale negli esempi.

## 7. Fuori perimetro

Non vanno disegnati: confronto con i dati del PAP, andamenti tra più notti (stanno in Sleep Guardian), correzione degli R-R, HRV in frequenza, account, sincronizzazione, layout per telefono.

## 8. Cosa deve consegnare il designer

- Schermate delle due aree a 900, 1120 e 1440 px, con tutti gli stati del capitolo 5.
- Componenti: barra laterale, riquadro sessione, avviso di registrazione, messaggi di stato a livelli (informazione, attenzione, allarme), valori dal vivo, grafici (originale, media mobile, interruzioni, annotazioni, anomalie, rumore), tabelle, moduli, finestra di conferma.
- Stati di ogni comando: normale, attivo, disattivato, con focus.
- Gerarchia leggibile la sera in ambiente buio.
- Struttura e testi del wireframe sono approvati: ogni modifica va proposta a parte, con il motivo.

## 9. Cosa manca e cosa è da decidere

Mancano:

- Colori, tipografia, spaziature: verranno dal design system di Sleep Guardian, ma come applicarli è ancora da valutare. Fino ad allora si lavora in grigi e non si inventa una palette.
- Nome definitivo e icona dell'app.

Da decidere (non inventare una risposta; il designer può proporre, dichiarandolo):

- Esportare durante una registrazione: oggi lo Shift non crea copie mentre si registra. Proposta: stessa regola per Esporta, con il motivo accanto al pulsante.
- Sessione che ha già uno scarto: oggi lo Shift avvisa e mostra la somma. Proposta: stesso avviso nel riquadro Shift.
- Livello (informazione, attenzione, allarme) di ogni stato di Registrazione: quello in tabella è la proposta del wireframe.
- Tema scuro e leggibilità a distanza.
- Priorità tra problemi simultanei, per esempio rumore e ECG interrotto insieme.
- Conteggio verso lo stop durante disconnessione ed ECG interrotto: come si mostra. È già deciso che i dati mancanti sono non validi e che lo stop vale anche con la fascia disconnessa.
- Se un tratto buono inferiore a 1 minuto conta nei 15 minuti. È già deciso che non azzera il conteggio.
- Cosa viene ricordato tra un avvio e l'altro dell'app (per esempio cartella, scarto, sessione aperta).
- Quali HRV e R-R mostrare aprendo una copia con il filtro R-R. È già deciso che i valori HRV nei file restano quelli calcolati sull'originale.
- Il segno dello scarto: la proposta "+ = orologio del PAP avanti rispetto al computer, copia spostata in avanti" va confermata dal proprietario.
- Come appare una sessione chiusa per errore di scrittura (stato `write_error`) in elenco e in Consultazione (è già deciso che si può annotare). Lo Shift dell'app attuale (PolarPAP per Mac, che questa sostituirà) accetta solo sessioni completate.
- Se rimettere due avvisi che il wireframe approvato non mostra: in Registrazione la nota fissa (coperchio aperto, battiti NN non verificati, non per diagnosi); nello Shift, che nella copia l'HRV resta calcolata sull'originale.
- Se dopo un errore di scrittura nasce la copia con scarto. Il wireframe propone di no, perché la sessione non è completata.
