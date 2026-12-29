# Brief di design - PolarPAP 2.0

In parole semplici: un'app per computer che registra di notte il segnale del cuore da una fascia toracica e permette di rileggerlo il mattino. Serve disegnarne l'interfaccia definitiva partendo dal wireframe in scala di grigi, approvato il 27/12/2026 (`wireframe/index.html`, da aprire in un browser). Struttura, comandi e testi vengono da lì. Questo testo basta anche da solo.

## 1. Cos'è e per chi

- App desktop (Mac e Windows) con interfaccia web, in italiano. I dati restano sul computer.
- È per chi dorme con un apparecchio PAP (ventilazione a pressione positiva per le apnee) e vuole affiancare ai dati del PAP quelli del cuore.
- La fascia è il Polar H10, collegata in Bluetooth.
- È uno strumento di esplorazione personale, non un dispositivo medico: nessun testo deve suggerire una diagnosi.

## 2. Contesto d'uso

- **La sera:** si indossa la fascia, si collega, si controlla il segnale, si avvia e si va a letto. Serve capire in pochi secondi se tutto è a posto, anche con poca luce e a distanza.
- **La notte:** nessuno guarda lo schermo. L'app tiene sveglio il computer, si ricollega da sola e non emette suoni.
- **Il mattino:** si controlla com'è andata, si rilegge la notte, si annotano tratti, si crea la copia con l'orario corretto.
- Finestra di riferimento: larghezza da 1120 a 1440 px e oltre. Niente layout per telefono.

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
| EDF+ | Formato di file standard per scambiare segnali e annotazioni con altri programmi | - |
| Sleep Guardian | Altro programma dello stesso utente che legge queste sessioni e le confronta con il PAP | - |

**Come si scrivono i tempi.** Le ore del giorno sono in formato `hh:mm:ss` (per esempio 22:15:00). Le durate hanno sempre le unità (per esempio 6 min 12 s, 1 h 12 min 44 s), compresi conteggi e scarto. Così non si confondono.

## 4. Struttura

Barra laterale con quattro voci, più il riquadro **Sessione aperta** (data, ora di inizio, stato, "Chiudi sessione"). La sessione aperta è una sola ed è condivisa da Consultazione, Postprocessing e Shift.

Come si apre, si cambia e si chiude:

- **Si apre** in Consultazione: "Apri" su una riga dell'elenco, oppure "Apri ZIP...". Anche "Apri in Consultazione", dopo la fine di una registrazione, apre la sessione appena chiusa. Una sessione in registrazione non si apre.
- **Si cambia** aprendone un'altra. "Torna all'elenco" e "Apri cartella..." mostrano l'elenco e lasciano aperta la sessione corrente finché non se ne sceglie un'altra.
- **Si chiude** con "Chiudi sessione" nella barra laterale: si torna all'elenco in Consultazione; Postprocessing e Shift mostrano "Nessuna sessione aperta".
- Passando tra le aree la sessione resta la stessa.

Ogni schermata ha la stessa impostazione: in testa un pannello principale con titolo, spiegazione, un valore in evidenza (di solito la durata) e il comando principale; accanto, un riquadro con i comandi secondari; sotto, riquadri, grafici e tabelle. Con una sessione aperta, il giorno sta in testa al pannello principale (per esempio "15-16 gennaio 2026").

Una registrazione in corso resta visibile da ogni area, con un avviso in alto (stato, durata, scarto, "Vai alla registrazione") e l'indicazione "(in corso)" nel menu. Anche stop automatico ed errori di salvataggio si vedono da ogni area.

### 4.1 Registrazione

Scopo: collegare la fascia, controllare il segnale, registrare.

| Elemento | Contenuto |
|---|---|
| Fascia | Elenco delle fasce trovate (nome, forza del segnale in dBm), Cerca, Collega, Scollega, batteria in %. Durante la registrazione restano nome, segnale radio e batteria; Cerca e Scollega sono spenti |
| Stato | Messaggio principale (tabella al capitolo 5) |
| Comando | Durata, ora di inizio, Avvia / Ferma registrazione. Avvia è attivo solo con fascia pronta e cartella scelta, anche dopo una registrazione terminata o fermata da un errore |
| Scarto dell'orologio PAP | Verso (+ o -), ore, minuti, secondi. Accanto al campo è scritto: "+ : l'orologio del PAP è avanti rispetto al computer, la copia si sposta in avanti" (proposta da confermare). Si imposta prima, resta visibile e bloccato durante. Con scarto zero non nasce nessuna copia; altrimenti allo stop, anche automatico, nasce una copia con gli orari spostati e l'originale resta intatto. La riga "Scarto impostato: ..." è la stessa prima e durante |
| Annotazione | "Segna adesso", attivo solo durante la registrazione: fissa subito l'ora, il nome si scrive dopo. Ogni annotazione si può rinominare o eliminare. Prima dell'avvio il riquadro è spento e dice "Si attiva quando avvii la registrazione". Sta sempre a destra del messaggio di stato |
| Valori dal vivo | Battito (bpm) e ultimo R-R (ms). Dall'avvio in poi anche contatto e segnale valido o non valido |
| ECG dal vivo | Ultimi 10 secondi, mV |
| Eventi recenti | Ora, evento, dettaglio, annotazioni comprese. Il riquadro c'è sempre: prima dell'avvio ha solo le intestazioni |
| Cartella | Percorso scelto, Cambia cartella, Mostra nella cartella. Al primo avvio si sceglie la cartella predefinita. Cambiandola si decide se vale solo per la prossima registrazione o se diventa la nuova predefinita. Durante la registrazione restano percorso, nota e comandi; Cambia cartella è spento, Mostra nella cartella resta attivo. Con la scelta per una sola volta la nota dice "Vale solo per questa registrazione." |

Sono vietati durante la registrazione: cambiare fascia, scollegare, cambiare cartella.

Deciso il 28/12/2026: la schermata ha gli stessi riquadri, nello stesso ordine, prima e durante la registrazione. Dove i wireframe `Reg-*.html` mostrano riquadri ridotti a una riga, nascosti o disposti in altro modo, sono superati.

### 4.2 Consultazione (sola lettura)

Scopo: guardare le sessioni senza poterle modificare. Etichetta fissa **Sola lettura**: vale per quest'area, non per la sessione. La stessa sessione aperta si può poi annotare in Postprocessing o copiare in Shift.

- Si apre una cartella (di una sessione o che ne contiene) o un archivio ZIP.
- Elenco: inizio, durata, stato (Completata, Interrotta, In registrazione), note (stop automatico, interruzioni, file illeggibile, da ZIP). La sessione in registrazione non si apre fino allo stop.
- Dettaglio: inizio, durata, battito medio (bpm), numero di interruzioni, fuso orario, fascia. Due viste: Grafici, Eventi e annotazioni. Il riquadro Cartella ha "Mostra nella cartella", per vedere i file nel sistema.
- Grafici: Battito (bpm), R-R (ms), HRV (ms, %), ECG (mV). Intervallo: tutta la notte, 1 ora, 5 minuti, 30 secondi, 10 secondi; campi "Da" e "A" con Mostra, precedente, successivo, trascinamento per ingrandire. Sopra un'annotazione compare la sua nota; se manca, il tipo.
- ECG: oltre 30 secondi è una **panoramica ridotta**, che non mostra con affidabilità i singoli battiti; fino a 30 secondi mostra i **campioni originali**. L'etichetta va sempre scritta.
- HRV: scelta tra R-R filtrati (candidati) e R-R grezzi; tabella delle finestre con copertura, R-R segnalati, disponibilità dei valori.
- Le annotazioni di una sessione salvata si leggono qui e si modificano solo in Postprocessing.
- Una sessione da ZIP qui si consulta soltanto. Il comando "Estrai in una cartella..." non sta in Consultazione: sta in Postprocessing e in Shift, quando la sessione aperta viene da ZIP. Dopo l'estrazione resta aperta la stessa sessione.
- Tempi attesi: grafici entro 2 secondi e una finestra di 30 secondi entro 500 ms, anche per una notte di circa 600 MB. Aprire l'elenco non rallenta una registrazione.

### 4.3 Postprocessing

Scopo: lavorare sulla sessione aperta senza cambiare i campioni originali. Quattro strumenti.

- **Media mobile** su battito, R-R e HRV, con ampiezza scelta. L'originale resta visibile sotto la media; le interruzioni restano vuote. L'ECG non si smussa. Non modifica i file. Le ampiezze del wireframe (30 secondi, 1 minuto, 5 minuti; 3 o 5 finestre per HRV) sono esempi.
- **Annotazioni** su un istante o un intervallo: creare (dal grafico o dal modulo), modificare, rimuovere con conferma. Campi a video: inizio, fine facoltativa, tipo, nota. Si salvano nel file `annotations.csv` della sessione. Deciso il 29/12/2026: i tipi sono Risveglio (`awakening`), Movimento (`movement`) e Nota (`manual`, che come origine si legge "Manuale"); si annota anche una sessione chiusa per errore di scrittura, non una interrotta né una da ZIP; con un modulo non salvato, chiudere la sessione o aprirne un'altra chiede conferma, mentre all'uscita dall'app il testo si perde; un clic sul grafico scrive l'inizio e svuota la fine, un trascinamento riempie entrambi.
- **Anomalie** proposte su battito, R-R e HRV con la mediana mobile della stessa notte: ognuna si conferma o si scarta, le scartate non ricompaiono. La regola è sempre spiegata a video e non è una diagnosi. I tratti di rumore sono segnati in automatico, con etichetta "Automatico", distinti dalle conferme manuali. Deciso il 29/12/2026: battito almeno 15 bpm e R-R filtrati almeno il 25% dalla mediana dei 5 minuti attorno, RMSSD almeno il 50% dalla mediana di circa 1 ora (valori di partenza, non validati); le scartate stanno in `anomalies.csv` nella cartella della sessione; il rumore si scrive quando si apre lo strumento, con inizio e fine veri (`since_unix_ns`) e non quelli in cui l'app se ne è accorta, gli stessi che per ogni dato non valido escludono le proposte; conferma e scarto si possono annullare.
- **Esportazione EDF+** di ECG e annotazioni in un file separato. A video: le interruzioni restano interruzioni; gli orari sono locali e il formato non ha un campo per il fuso; da una copia con scarto escono gli orari spostati.

### 4.4 Shift

Scopo: creare una copia di una sessione completata con l'orario corretto.

1. Sessione di partenza (cartella, stato, durata, fascia).
2. Nuovo orario di inizio, formato `gg/mm/aaaa, hh:mm:ss`, fuso del computer.
3. Anteprima prima di creare: inizio e fine originali e nuovi, scarto, nome della nuova cartella (`AAAA-MM-GG_hhmmss_shifted`).
4. Filtro facoltativo "Escludi gli R-R che tornano indietro nel tempo".
5. Crea copia.

Nei riquadri di inizio e fine si vede solo l'ora: il giorno sta in testa alla schermata.

Si spostano tutti gli orari assoluti e UTC, annotazioni comprese. Valori del segnale, tempo relativo della fascia e tempo monotono restano uguali. L'HRV resta calcolata sull'originale.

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
| Copia fallita | Sessione salvata, copia con scarto non riuscita | L'originale è completo e intatto. Spazio su disco insufficiente per la copia: liberalo e creala dall'area Shift. | allarme |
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
| Completata | Riepilogo e viste | - |
| Buchi nei dati | Buchi nei dati | 2 interruzioni, 4 min 30 s in totale. Le curve restano spezzate: i buchi non si colmano. |
| Interrotta | Sessione interrotta | La registrazione non è stata chiusa. Si consultano i dati scritti fino all'interruzione; il resto non esiste. Lo Shift non è disponibile. Durata: non disponibile. Interruzioni contate dagli eventi scritti. A video: "Ultimo dato scritto: 02:41:07. Nessuna curva, evento o annotazione dopo." |
| Da ZIP | Aperta da archivio ZIP | Si può consultare. Per annotare o creare una copia con scarto, prima estrai l'archivio in una cartella. |
| File illeggibile | File illeggibile | Il file (nome, per esempio 001_rr.csv) non si può leggere. Gli altri dati restano disponibili; R-R e HRV di quell'ora sono non disponibili. Nessun file è stato modificato. |
| Chiusa per stop | Perché è finita | Stop automatico alle 03:47:12 dopo 15 minuti continui di dati non validi. Il rumore registrato resta nei file. |

### Postprocessing

| Stato | Titolo | Testo e azioni |
|---|---|---|
| Nessuna sessione | Nessuna sessione aperta | Apri una sessione in Consultazione: resta aperta anche qui. Vai a Consultazione. |
| Media mobile | Media mobile | Linea grigia sottile: originale. Linea nera spessa: media mobile. Le interruzioni restano vuote. |
| Annotazioni | Annotazioni (modulo, grafico, elenco) | Trascina sul grafico per scegliere un intervallo, oppure scrivi inizio e fine nel modulo. Nei grafici compare la tua nota; se manca, il tipo. Salvate in annotations.csv. |
| Rimozione | (nella riga dell'elenco) | Conferma rimozione, Annulla. |
| Nessuna annotazione | Annotazioni | Nessuna annotazione in questa sessione. Creane una dal modulo o trascinando su un grafico. |
| Salvataggio fallito | Annotazione non salvata | Non riesco a scrivere annotations.csv. La nota resta nel modulo: controlla spazio e permessi, poi riprova. I campioni non sono stati toccati. Riprova. |
| Da ZIP | Sessione aperta da ZIP | Per annotare o decidere sulle anomalie estrai prima l'archivio. Media mobile ed esportazione restano disponibili. Estrai in una cartella. |
| Interrotta | Sessione interrotta | Puoi vedere la media mobile. Annotazioni, anomalie ed esportazione non sono disponibili per una sessione interrotta. |
| Anomalie | Proposte "Da decidere" o "Confermata a mano" | Conferma, Scarta. Le scartate non ricompaiono. Nessun campione viene cancellato. |
| Nessuna anomalia | Proposte | Nessuna anomalia in questa notte. |
| Rumore | Rumore segnato in automatico | Non serve confermarlo. Va in annotations.csv come rumore automatico, distinto dalle conferme manuali. |
| Esportazione | Esportazione EDF+ | Esporta ECG e annotazioni in un file separato. |
| In corso | Esportazione in corso... | Barra di avanzamento, pulsante disattivato. |
| Riuscita | Esportazione riuscita | Creato (nome).edf. La sessione non è cambiata. Mostra nella cartella. |
| Fallita | Esportazione non riuscita | Non riesco a scrivere il file nella cartella scelta. Nessun file parziale è da usare; la sessione non è cambiata. Riprova. |

### Shift

| Stato | Titolo | Testo e azioni |
|---|---|---|
| Nessuna sessione | Nessuna sessione aperta | Come in Postprocessing. |
| Anteprima | Anteprima | Allinea la linea del tempo dei dati, non sincronizza gli apparecchi. Crea copia. |
| Data non valida | (sotto il campo) | Inserisci una data e un'ora valide: gg/mm/aaaa, hh:mm:ss. Crea copia disattivato. |
| Scarto zero | (accanto al pulsante) | Scarto zero: non c'è niente da copiare. Con il filtro R-R attivo la copia si può creare. |
| Durante una registrazione | (accanto al pulsante) | Durante una registrazione non si creano copie. |
| Interrotta | Sessione interrotta: non si può spostare | Lo Shift accetta solo sessioni completate. |
| Scarto già applicato | Scarto già applicato | Questa sessione è già una copia con scarto +2 min 30 s. Un nuovo scarto si somma a quello. Sleep Guardian legge lo scarto dalla sessione e non lo applica una seconda volta. Accanto al pulsante, la somma: "In totale +3 min 0 s." |
| Da ZIP | Sessione aperta da ZIP | La copia nasce accanto all'originale: estrai prima l'archivio in una cartella. |
| In corso | Creazione della copia... | Barra di avanzamento, pulsante disattivato. |
| Riuscita | Copia creata | La sessione originale è invariata. Nuova cartella: (nome). R-R esclusi: (numero), se il filtro è attivo. |
| Errore | Copia non creata | Motivo (esempio: riga CSV non valida in un file). Nessuna cartella parziale è stata lasciata; l'originale è intatto. Riprova. |

## 6. Regole da non violare

1. Assente non è zero: si scrive "non disponibile". I buchi nei dati non si colmano e le curve restano spezzate.
2. L'HRV porta sempre "Battiti NN non verificati" e "Non per diagnosi".
3. I campioni e i file registrati non si modificano mai. Postprocessing aggiunge `annotations.csv` e `anomalies.csv` nella cartella della sessione; Shift e l'esportazione EDF+ creano file nuovi.
4. Nell'area Consultazione non si scrive e non si modifica nessun file. Il limite riguarda l'area, non la sessione.
5. Stati e gravità si capiscono dal testo, non solo da colore o tono. Vale anche con i colori definitivi.
6. Tutto si usa da tastiera, con focus sempre visibile. Ogni azione sui grafici fatta con il mouse ha un'alternativa da tastiera. Dopo un comando il focus va a un elemento vicino sensato (per esempio da Avvia a Ferma e viceversa, da Rimuovi a Conferma rimozione, dopo una decisione alla proposta successiva), mai all'inizio della pagina.
7. Nessun suono durante la notte.
8. Testi in italiano, chiari e brevi, con il trattino "-"; niente emoji.
9. Nessuna risorsa scaricata dalla rete; nessun dato personale negli esempi.

## 7. Fuori perimetro

Non vanno disegnati: confronto con i dati del PAP, andamenti tra più notti (stanno in Sleep Guardian), correzione degli R-R, HRV in frequenza, account, sincronizzazione, layout per telefono.

## 8. Cosa deve consegnare il designer

- Schermate delle quattro aree a 1120 e 1440 px, con tutti gli stati del capitolo 5.
- Componenti: barra laterale, riquadro sessione, avviso di registrazione, messaggi di stato a livelli (informazione, attenzione, allarme), valori dal vivo, grafici (originale, media mobile, interruzioni, annotazioni, anomalie, rumore), tabelle, moduli, finestra di conferma.
- Stati di ogni comando: normale, attivo, disattivato, con focus.
- Gerarchia leggibile la sera in ambiente buio.
- Struttura e testi del wireframe sono approvati: ogni modifica va proposta a parte, con il motivo.

## 9. Cosa manca e cosa è da decidere

Mancano:

- Colori, tipografia, spaziature: verranno dal design system di Sleep Guardian, ma come applicarli è ancora da valutare. Fino ad allora si lavora in grigi e non si inventa una palette.
- Nome definitivo e icona dell'app.

Da decidere (non inventare una risposta; il designer può proporre, dichiarandolo):

- Ampiezze delle medie mobili.
- Livello (informazione, attenzione, allarme) di ogni stato di Registrazione: quello in tabella è la proposta del wireframe.
- Tema scuro e leggibilità a distanza.
- Priorità tra problemi simultanei, per esempio rumore e ECG interrotto insieme.
- Conteggio verso lo stop durante disconnessione ed ECG interrotto: come si mostra. È già deciso che i dati mancanti sono non validi e che lo stop vale anche con la fascia disconnessa.
- Se un tratto buono inferiore a 1 minuto conta nei 15 minuti. È già deciso che non azzera il conteggio.
- Cosa viene ricordato tra un avvio e l'altro dell'app (per esempio cartella, scarto, sessione aperta).
- Quali HRV e R-R mostrare aprendo una copia con il filtro R-R. È già deciso che i valori HRV nei file restano quelli calcolati sull'originale.
- Il segno dello scarto: la proposta "+ = orologio del PAP avanti rispetto al computer, copia spostata in avanti" va confermata dal proprietario.
- Come appare una sessione chiusa per errore di scrittura (stato `write_error`) in elenco, Consultazione, Postprocessing e Shift (è già deciso che si può annotare). Lo Shift dell'app attuale (PolarPAP per Mac, che questa sostituirà) accetta solo sessioni completate.
- Se rimettere due avvisi che il wireframe approvato non mostra: in Registrazione la nota fissa (coperchio aperto, battiti NN non verificati, non per diagnosi); in Shift, che nella copia l'HRV resta calcolata sull'originale.
- Se dopo un errore di scrittura nasce la copia con scarto. Il wireframe propone di no, perché la sessione non è completata.
