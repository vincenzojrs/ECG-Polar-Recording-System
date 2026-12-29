# PolarPAP 2.0 (in sviluppo)

App Tauri che collega un Polar H10, mostra ECG, battito, contatto e batteria e registra negli stessi file di PolarPAP (`schema_version` 1). In Consultazione rilegge le sessioni registrate, da cartella o da archivio ZIP, senza modificare nessun file. In Postprocessing mostra la media mobile di battito, R-R e HRV sopra le curve originali, permette di scrivere, correggere e togliere annotazioni, propone le anomalie da confermare o scartare, segna i tratti di rumore ed esporta ECG e annotazioni in EDF+. In Shift crea una copia di una sessione completata con l'orario corretto. PolarPAP (cartella principale della repository) resta in uso finché questa app non raggiunge la parità. Non è per diagnosi.

La versione Windows si compila nei controlli automatici ma **non è provata**.

## Compilare e avviare (Mac)

Servono Rust (1.97 o successivo), gli strumenti a riga di comando di Xcode e la CLI di Tauri (`cargo install tauri-cli --version "^2" --locked`). Dalla cartella `app/`:

```sh
cargo tauri build --bundles app
open "src-tauri/target/release/bundle/macos/PolarPAP 2.0.app"
```

L'app va avviata dal pacchetto `.app`: contiene la descrizione dell'uso del Bluetooth che macOS richiede. La firma è locale ("ad hoc"), quindi dopo una nuova compilazione macOS può chiedere di nuovo il permesso.

Test, da `app/src-tauri/`: `cargo test --locked` (serve anche `python3`). Il confronto usa i file di `Tests/golden/expected/`, prodotti dal codice dell'app Swift: si verificano con `./Tests/golden.command` (dalla cartella principale) e si aggiornano con `--write`.

## Prova con la fascia

Prima di iniziare chiudi PolarPAP e le altre app che usano la fascia. Indossa la fascia con gli elettrodi umidi.

1. Al primo "Cerca" macOS chiede il permesso Bluetooth: consenti. Se la ricerca non parte, premi di nuovo "Cerca".
2. La fascia compare nell'elenco con nome e dBm. La ricerca si ferma da sola dopo 20 secondi; "Ferma ricerca" la interrompe prima.
3. "Collega": lo stato passa da "Preparazione ECG" a "Pronta"; compaiono ECG, battito, contatto e batteria.
4. Solleva la fascia dalla pelle: il contatto diventa "Controlla la fascia" o non disponibile.
5. "Scollega": stato "Disconnessa", valori "non disponibile".
6. Ricollega, poi togli la fascia o allontanati: lo stato diventa "Riconnessione" e l'app ritenta finché non premi "Scollega". Riavvicinati: torna "Pronta" da sola.
7. Spegni il Bluetooth e premi "Cerca": "Bluetooth spento".
8. Riaccendi il Bluetooth, collega la fascia e chiudi l'app a fascia collegata. Riaprila: "Cerca" deve ritrovare la fascia e "Collega" deve riportare a "Pronta".

## Prova della registrazione

1. Senza una cartella scelta "Avvia registrazione" è spento: premi "Scegli cartella..." (diventa la predefinita), poi avvia. "Scollega", "Cerca" e "Cambia cartella" si disattivano; i riquadri restano gli stessi, nello stesso ordine.
2. Registra almeno 10 minuti e premi "Ferma registrazione". Dalla cartella principale: `python3 Tests/validate_session.py <cartella della sessione>` non deve dare errori.
3. Durante una registrazione allontanati per poco e torna: si ricollega e la sessione resta una sola. Poi allontanati per almeno 5 minuti e torna: stesso risultato.
4. Durante una registrazione spegni e riaccendi il Bluetooth: stesso risultato.
5. Lascia il Mac fermo oltre il tempo di stop: resta sveglio. Dopo "Ferma registrazione" può andare in stop.
6. Durante una registrazione chiudi la finestra, o premi Cmd+Q: chiede conferma. Poi forza l'uscita: le righe già scritte restano.
7. Durante una registrazione tieni la fascia indossata per 5 minuti: non devono comparire avvisi "Dati non validi".
8. Stacca la fascia: dopo pochi secondi compare l'avviso; rimettila: l'avviso sparisce dopo un minuto di segnale buono.
9. Staccala di nuovo e aspetta 16 minuti: la sessione si chiude da sola, compare "Registrazione chiusa automaticamente", l'app non si ricollega e il Mac può andare in stop.
10. In `000_events.csv` (o nel file dell'ora corrispondente) devono esserci `invalid_data_start`, `invalid_data_end` e `auto_stop`.

## Prova della cartella e del conteggio

1. Scegli la cartella, chiudi l'app e riaprila: la cartella è la stessa.
2. "Cambia cartella", "Sfoglia..." senza la spunta: dopo una registrazione torna la predefinita. Con "Rendila predefinita" resta anche dopo la riapertura.
3. Rinomina la cartella predefinita dal Finder: compare "Nessuna cartella scelta" e "Avvia" si spegne.
4. "Mostra nella cartella" apre il Finder sulla cartella, sull'originale e sulla copia.
5. In registrazione stacca la fascia: il conteggio sale. Rimettila per meno di un minuto: "Segnale buono, conteggio non ancora azzerato". Oltre il minuto il conteggio sparisce.

La cartella predefinita si salva in `preferenze.json`, nella cartella di configurazione dell'app.

## Prova dello scarto

Lo scarto è quanto l'orologio del PAP è avanti (+) o indietro (-) rispetto al computer. Non si ricorda tra un avvio e l'altro.

1. Con scarto zero registra e ferma: compare solo la cartella originale.
2. Imposta + 0 h 2 min 30 s e registra: i campi dello scarto restano visibili e bloccati. Premi "Ferma registrazione": compaiono l'originale e la copia `AAAA-MM-GG_hhmmss_shifted`, con l'ora spostata avanti di 2 min 30 s.
3. Ripeti con il segno -: l'ora della copia è indietro.
4. Svuota un campo, oppure scrivi un numero negativo o con decimali, e premi "Avvia registrazione": compare "Scarto non valido" e la registrazione non parte.
5. Con uno scarto diverso da zero premi Cmd+Q durante la registrazione: la conferma nomina la copia. "Ferma e chiudi": riaprendo la cartella ci sono originale e copia, senza cartelle nascoste `.PolarPAP-shift-*`.
6. Con uno scarto diverso da zero lascia la fascia staccata fino allo stop automatico: la copia nasce comunque.
7. Dalla cartella principale: `python3 Tests/validate_session.py <cartella della copia>` non deve dare errori.

Le annotazioni ("Segna adesso", nome facoltativo) si salvano dal vivo in `annotations.csv` nella cartella della sessione; la copia con scarto di questa app le sposta.

La copia fatta allo stop sposta tutti gli orari e non filtra gli R-R. Se la copia fallisce (per esempio disco pieno) l'originale resta intatto e compare "Sessione salvata, copia con scarto non riuscita" con il nome della sessione; l'avviso resta fino alla chiusura dell'app. Se succede dopo "Ferma e chiudi", l'app resta aperta: la chiusura successiva esce.

## Prova dello Shift

1. Senza una sessione aperta, "Shift" dice "Nessuna sessione aperta". Apri in Consultazione una sessione completata e torna in Shift: il campo mostra il suo inizio, lo scarto è "0 s" e "Crea copia" è spento.
2. Scrivi un nuovo inizio (`gg/mm/aaaa, hh:mm:ss`, fuso del computer): controlla inizio, fine, scarto e nome della nuova cartella. Con una data che non esiste compare l'avviso sotto il campo.
3. "Crea copia": nasce la cartella accanto all'originale; "Mostra nella cartella" la apre. Dalla cartella principale: `python3 Tests/validate_session.py <cartella della copia>` non deve dare errori, e l'originale resta com'era.
4. Con lo stesso nuovo inizio crea la copia anche con l'area Shift di PolarPAP e confronta i file CSV (le annotazioni le ha solo quella di questa app).
5. Spunta "Escludi gli R-R che tornano indietro nel tempo": la copia si può creare anche con scarto zero e a video compare il numero di R-R esclusi.
6. Su una notte intera controlla che la percentuale avanzi. Durante una registrazione "Crea copia" è spento.
7. Apri uno ZIP, una sessione interrotta e una copia già spostata: la schermata dice perché non si può, o quale scarto è già applicato.

## Prova della consultazione

1. Apri "Consultazione": compare l'elenco della cartella delle registrazioni. "Apri cartella..." e "Apri ZIP..." ne scelgono un'altra; "Mostra nella cartella" la apre nel Finder.
2. Apri una sessione completata: controlla giorno, durata, battito medio, interruzioni e la vista "Eventi e annotazioni". La barra laterale mostra la sessione aperta.
3. "Torna all'elenco" la lascia aperta: la voce "Consultazione" del menu riporta lì. "Chiudi sessione" la chiude.
4. Apri uno ZIP di una sessione (per esempio creato dal Finder con "Comprimi"): compare "Da ZIP".
5. Forza l'uscita durante una registrazione, riapri l'app e apri quella sessione: "Sessione interrotta", con l'ora dell'ultimo dato scritto.
6. Durante una registrazione apri "Consultazione": in alto compaiono stato, durata, scarto e "Vai alla registrazione"; la sessione in corso non si apre.
7. Dopo "Ferma registrazione" premi "Apri in Consultazione": si apre la sessione appena chiusa.
8. Nei grafici trascina su un tratto per ingrandirlo (sotto i 10 secondi si allarga a 10). Prova "Ampiezza", "Precedente", "Successivo" e, da tastiera, "Da" e "A" con "Mostra" o Invio. Fino a 30 secondi sopra l'ECG compare "Campioni originali, 130 al secondo", oltre "Panoramica ridotta".
9. Nella scheda HRV cambia "Valore" e "Calcolata su": l'intervallo mostrato resta quello.
10. Ripeti l'apertura con una notte intera e controlla che i grafici compaiano entro 2 secondi.
11. Sulla stessa notte scrivi in "Da" e "A" gli ultimi 30 secondi: il tracciato con i campioni originali deve comparire entro mezzo secondo.

## Prova della media mobile

1. Senza una sessione aperta, "Postprocessing" dice "Nessuna sessione aperta". Apri in Consultazione una sessione e torna: per battito, R-R e HRV compaiono l'originale sottile e la media spessa, sull'intera notte.
2. Cambia "Battito e R-R" (30 secondi, 1 minuto, 5 minuti) e "HRV" (3 o 5 finestre): cambiano la media e la scritta accanto al titolo, non l'originale.
3. Cambia "Valore" e "Calcolata su" nella scheda HRV.
4. Su una sessione con interruzioni o dati non validi la media non li attraversa; nei tratti "Dati non validi" la media manca.
5. Con uno ZIP e con una sessione interrotta la media si vede e il testo dice che cosa non è disponibile.
6. Restringi e allarga la finestra: i grafici si ridisegnano. "Chiudi sessione" e riapri un'altra: non resta niente della precedente.

La media è centrata. Per battito e R-R è la media semplice dei punti entro metà ampiezza, presi solo dallo stesso tratto, che finisce a un cambio di collegamento, dopo più di 4 s senza punti o a un tratto non valido; ai bordi la finestra si accorcia. Per l'HRV è la media della finestra di 5 minuti e di quelle accanto (1 o 2 per lato); una finestra che tocca un tratto non valido non ha media.

## Prova delle annotazioni

1. Apri in Consultazione una sessione completata, vai in "Eventi e annotazioni" e premi "Modifica in Postprocessing" (oppure scegli "Postprocessing" e "Annotazioni").
2. Fai un clic sul grafico: si riempie "Inizio". Trascina: si riempiono "Inizio" e "Fine". Scrivi una nota e salva, con il pulsante o con Invio. Creane una anche scrivendo le ore a mano, senza fine.
3. Con "Modifica" cambia solo la nota: le ore restano quelle. Con "Rimuovi" e "Conferma rimozione" togline una. Controlla la nota nei grafici di Consultazione e della media mobile.
4. Chiudi la sessione e riaprila: l'elenco è quello di prima.
5. Con del testo nel modulo premi "Chiudi sessione", oppure apri un'altra sessione: l'app chiede conferma.
6. Crea in Shift una copia con un nuovo orario e aprila: le annotazioni sono spostate.
7. Con uno ZIP e con una sessione interrotta "Annotazioni" è spento.

Le annotazioni stanno in `annotations.csv`, nella cartella della sessione (`start_unix_ns,type,end_unix_ns,value,quality,segment`). `end_unix_ns` vuoto vuol dire un istante; in un intervallo la fine è esclusa. `value` è la nota, `segment` il collegamento dell'ultimo dato registrato fino all'inizio.

| Colonna | Valore | A video |
|---|---|---|
| `type` | `awakening` | Risveglio |
| `type` | `movement` | Movimento |
| `type` | `manual` | Nota (anche le annotazioni di "Segna adesso") |
| `quality` | `manual` | Origine "Manuale": si può modificare e togliere |

Le righe con un'altra `quality` non si modificano da qui e vengono riscritte identiche, anche con un tipo sconosciuto. Quelle confermate in "Anomalie" si annullano lì.

## Prova delle anomalie

1. Apri in Consultazione una sessione completata, vai in "Postprocessing" e scegli "Anomalie". Controlla la regola, i conteggi, il grafico con "Segnale mostrato" e le tabelle delle proposte e del rumore.
2. Conferma una proposta e scartane un'altra: il cerchio confermato diventa pieno, la scartata passa in "Scartate". Controlla la riga "Confermata a mano" in Annotazioni e in Consultazione.
3. Chiudi la sessione e riaprila: le decisioni restano e le scartate non sono tra le proposte.
4. Con "Annulla" rimetti da decidere sia una confermata sia una scartata.
5. Ripeti solo da tastiera: dopo una decisione il focus va alla proposta da decidere che segue.
6. Crea in Shift una copia con un nuovo orario e aprila: confermate, scartate e rumore sono spostati.
7. Con uno ZIP proposte e rumore si vedono senza pulsanti; con una sessione interrotta "Anomalie" è spento.

### La regola

| Segnale | Confronto | Mediana mobile | Proposto se lo scarto è almeno |
|---|---|---|---|
| Battito | ogni valore | 5 minuti centrati sul valore | 15 bpm |
| R-R filtrati (candidati) | ogni R-R accettato | 5 minuti centrati | 25% della mediana |
| HRV - RMSSD (candidati) | ogni finestra utilizzabile di 5 minuti | la finestra e fino a 6 per lato, circa 1 ora | 50% della mediana |

Sono valori di partenza, **non validati**, e non sono una diagnosi. La mediana non attraversa interruzioni, cambi di collegamento, più di 4 s senza dati e tratti non validi, dentro i quali non si propone nulla. Servono almeno 10 valori (3 finestre per l'HRV) e una mediana maggiore di zero. Battito e R-R fuori soglia a non più di 30 secondi l'uno dall'altro, nello stesso tratto, sono una sola proposta, con il valore più lontano e la sua mediana.

### I file

Le decisioni si scrivono solo per sessioni da cartella completate o chiuse per errore di scrittura. In `annotations.csv`:

| Riga | `type` | `end_unix_ns` | `value` | `quality` |
|---|---|---|---|---|
| Anomalia confermata | `anomaly_hr`, `anomaly_rr`, `anomaly_rmssd` | esclusa; vuota per un solo valore; per l'HRV la fine della finestra | es. `72 bpm, mediana 60 bpm` | `confirmed` |
| Rumore | `noise` | fine del tratto | vuoto | `automatic` |

Le scartate stanno a parte, in `anomalies.csv` (`start_unix_ns,type`), che nasce al primo scarto. Una proposta si riconosce da tipo e istante di inizio. Il rumore si scrive quando si apre lo strumento, dagli eventi `invalid_data_start` con `reason=noise` (non contatto assente, dati mancanti o segnale piatto). Inizio e fine sono quelli veri, `since_unix_ns` degli eventi di inizio e di fine (in una copia con scarto, più lo scarto); se manca, per esempio alla chiusura della sessione, o, in una copia con scarto, precede l'evento di oltre 20 s, vale l'ora dell'evento. In "Anomalie" tutti i tratti non validi, di qualunque motivo, usano questi orari: lì non si propone nulla e la mediana si interrompe. In `annotations.csv` finisce solo il rumore. `schema_version` resta 1.

## Prova dell'esportazione EDF+

1. Apri in Consultazione una sessione completata con almeno un'annotazione, vai in "Postprocessing" e scegli "Esportazione EDF+".
2. "Esporta EDF+": compare la percentuale, poi "Esportazione riuscita" con i nomi dei file, che nascono accanto alla cartella della sessione. "Mostra nella cartella" li mostra. La sessione resta com'era.
3. Esporta di nuovo: i file precedenti restano e i nuovi hanno " (2)" nel nome.
4. Apri i file in EDFbrowser: controlla tracciato, ora di inizio e annotazioni. Con un'interruzione devono esserci due o più file.
5. Con uno ZIP i file nascono accanto all'archivio; con una sessione interrotta lo strumento è spento.
6. Togli il permesso di scrittura alla cartella che contiene la sessione ed esporta: "Esportazione non riuscita", nessun file nuovo, "Riprova".

### Il formato

- Un file EDF+C per ogni tratto continuo di ECG: `<nome sessione>.edf`, oppure `<nome>-1.edf`, `<nome>-2.edf`... Se un nome esiste già, tutta l'esportazione prende ` (2)`, ` (3)`...: nulla viene sovrascritto. Il tratto cambia quando cambia `connection_segment`, l'orario salta di oltre 100 ms o non cresce. Tra un file e l'altro non si inventa segnale.
- Due segnali: `ECG` in `uV` (i 16 bit sono i µV registrati, senza perdita) ed `EDF Annotations`. I valori vengono dai campioni dei CSV; un file illeggibile o un valore fuori da -32768..32767 µV fa fallire l'esportazione.
- Record di 130 campioni, con la durata calcolata dalla frequenza misurata nel tratto (1 s sotto i 1300 campioni). L'ultimo record si completa con zeri, segnati dall'annotazione `Riempimento`.
- Intestazione senza dati personali né nome della fascia: paziente `X X X X`, registrazione `Startdate dd-MMM-yyyy X X PolarPAP`.
- Data e ora di inizio sono **locali**, nel fuso della sessione, al secondo intero; la frazione di secondo è nel tempo del primo record. Il formato non ha un campo per il fuso. Gli orari di segnale e annotazioni si contano in secondi trascorsi da quell'inizio, anche attraverso il cambio dell'ora legale.
- Annotazioni: tutte le righe di `annotations.csv`, con la nota o, se manca, il tipo. Ognuna sta nel file del tratto iniziato per ultimo prima di lei, con l'orario vero anche se cade in un'interruzione; un intervallo che continua si ripete nei file seguenti, dall'inizio del tratto. Il rumore c'è solo se è già scritto, cioè dopo aver aperto "Anomalie".

### Con MNE

Provato con `mne` 1.13.2 su file sintetici: campioni identici e annotazioni allineate al segnale. Però:

- `meas_date` non ha la frazione di secondo (gli orari assoluti risultano in anticipo di meno di 1 s) e considera l'ora locale come UTC;
- `read_raw_edf` scarta, con un avviso, le annotazioni prima o dopo il segnale del file (per esempio in un'interruzione) e taglia gli intervalli che ne escono. `mne.read_annotations` le legge tutte.

## Limiti

Uguali a PolarPAP:

- Una sessione interrotta (uscita forzata, mancanza di corrente) lascia CSV leggibili ma senza `end_unix_ns`, e Sleep Guardian la rifiuta.
- Le ultime righe non ancora passate al sistema (fino a circa un secondo) si perdono con un'uscita forzata.
- Le voci "Esci" del Dock e l'uscita dall'account chiudono la sessione senza chiedere conferma.
- Non c'è ancora l'RMSSD a schermo.

Solo di questa app:

- Uscendo dall'app durante un'esportazione può restare un file nascosto `.<codice>.edf.tmp`, e con più tratti solo una parte dei file. La sessione non cambia.
- Il nome dei file a video, prima di esportare, è quello previsto: quanti saranno si sa dopo aver letto l'ECG.
- Il testo scritto nel modulo di un'annotazione e non salvato si perde uscendo dall'app, senza domande.
- Le soglie delle anomalie non sono validate: vanno provate su notti vere.
- Le notti registrate con PolarPAP (app Swift) non hanno rumore segnato.
- Se al rumore segue senza pausa un contatto assente o dati mancanti, tutto il tratto resta segnato come rumore.
- Se mancano dati di battito, R-R o HRV, o si sono persi eventi, "Anomalie" non dà il conteggio di quelle da decidere: le proposte possono mancare. Le confermate, lette da `annotations.csv`, restano contate. Con eventi persi non si sa nemmeno quanto rumore c'è.
- In una copia di una copia con scarto, per il rumore non ancora scritto valgono le ore degli eventi, circa 5 s dopo il tratto reale: lo scarto della prima copia non si sa più. Se quello scarto è sotto i 20 s, gli orari possono risultare sbagliati di altrettanto.
- I grafici di Consultazione e la media mobile mostrano i tratti non validi alle ore degli eventi: differiscono di circa 5 s da quelli di "Anomalie".
- Solo nelle copie con scarto: se un evento è scritto oltre 20 s dopo l'istante che descrive (il Mac in sospensione, che lo scrive al risveglio, o pacchetti della fascia molto radi), anche "Anomalie" usa l'ora dell'evento.
- Una copia con scarto fatta dall'app Swift non porta `anomalies.csv`: lì le scartate ricomparirebbero.
- Sulle anomalie non si decide se `annotations.csv` o `anomalies.csv` sono illeggibili o cambiati sul disco dopo l'apertura.
- L'app non scrive `annotations.csv` se è illeggibile (anche per una riga finale incompleta o un'intestazione diversa) o se è cambiato sul disco dopo l'apertura: in questo caso va riaperta la sessione.
- Nella notte del ritorno all'ora solare, un'annotazione scritta o scelta dal grafico nell'ora ripetuta vale la prima volta.
- In una registrazione più lunga di 24 ore, un'ora di un'annotazione scritta o scelta sul grafico vale il primo giorno: correggere l'inizio di una nota del secondo giorno la sposta al primo.
- Il tratto "Dati non validi" è scritto quando l'app se ne accorge, circa 5 s dopo l'inizio reale: in Postprocessing quei secondi entrano nella media. Anche la fine è scritta circa 5 s dopo, quindi circa 5 s di segnale buono ne restano esclusi.
- In Postprocessing non si ingrandisce un intervallo e l'ECG non si smussa. Le ampiezze scelte non si ricordano tra un avvio e l'altro.
- I grafici sono ridotti alle colonne disponibili quando si calcolano: allargando molto la finestra si ridisegnano gli stessi punti, fino a un nuovo cambio di scelta.
- Se la copia è in corso, l'uscita aspetta che finisca. Con "Ferma e chiudi", se fallisce una copia chiesta dall'area Shift l'app resta aperta e il motivo compare in Registrazione, come per la copia allo stop. Se però fallisce mentre è ancora aperta la domanda "Fermare la registrazione e chiudere?", l'app esce senza dirlo. Senza conferma (nessuna registrazione, o "Esci" dal Dock) la finestra può non rispondere per qualche secondo e un fallimento non viene mostrato. Un'uscita forzata può lasciare una cartella nascosta `.PolarPAP-shift-*` incompleta; l'originale resta intatto.
- In Shift il nuovo inizio si scrive al secondo intero: rifare da lì una copia fallita allo stop può dare orari diversi di meno di 1 s da quelli che avrebbe avuto.
- In Shift un'ora che si ripete (ritorno all'ora solare) vale la seconda delle due, come in PolarPAP; la prima si può avere solo lasciando l'inizio com'è.
- Lo "scarto già applicato" è quello scritto in `session.json`, cioè dell'ultima copia: dopo più copie una dall'altra non è la somma di tutte.
- Una sessione aperta da ZIP va estratta a mano prima dello Shift.
- Se dei battiti si perdono con il collegamento attivo, quelli successivi hanno un orario stimato in anticipo di quanto è lungo il vuoto. Se il ritardo supera 1,5 secondi per almeno 5 secondi, l'orario viene riancorato all'arrivo; uno scarto più piccolo (per esempio un solo battito perso) può restare fino alla riconnessione. Una differenza tra battiti successivi può scavalcare il vuoto ed entrare nell'HRV.
- In Consultazione, dalla notte intera, il trascinamento è grossolano (un pixel vale circa 30 secondi): per un punto preciso servono "Da" e "A" o un secondo ingrandimento.
- "Da" e "A" sono a secondi interi: l'ultima frazione di secondo della notte non si può ingrandire e si vede solo nella panoramica.
- Una sessione che un'altra app sta ancora registrando appare "Interrotta": fino a 30 secondi gli intervalli dell'ora in corso possono dare errore. Conviene riaprirla a registrazione finita.
- Nella notte del ritorno all'ora solare un'ora si ripete: in Consultazione la seconda volta non si può scegliere, né con "Da" e "A", né con "Precedente" e "Successivo", né trascinando. Trascinando lì si vede la prima, senza avviso.
- Una registrazione avviata da PolarPAP nella stessa cartella non è riconosciuta come in corso: Consultazione la mostra "Interrotta" (la legge soltanto).
