# PolarPAP 2.0 (in sviluppo)

App Tauri che collega un Polar H10, mostra ECG, battito, contatto e batteria e registra negli stessi file di PolarPAP (`schema_version` 1). In Consultazione rilegge le sessioni registrate, da cartella o da archivio ZIP, senza modificare i campioni: mostra le medie mobili, permette di annotare e di eliminare o recuperare le anomalie proposte, imposta lo Shift temporale (di quanto l'orologio del PAP è avanti o indietro) ed esporta un pacchetto ZIP per Sleep Guardian. PolarPAP (cartella principale della repository) resta in uso finché questa app non raggiunge la parità. Non è per diagnosi.

La versione Windows si compila nei controlli automatici ma **non è provata**.

## Compilare e avviare (Mac)

Servono Rust (1.97 o successivo), gli strumenti a riga di comando di Xcode e la CLI di Tauri (`cargo install tauri-cli --version "^2" --locked`). Dalla cartella `app/`:

```sh
cargo tauri build --bundles app
open "src-tauri/target/release/bundle/macos/PolarPAP 2.0.app"
```

L'app va avviata dal pacchetto `.app`: contiene la descrizione dell'uso del Bluetooth che macOS richiede. La firma è locale ("ad hoc"), quindi dopo una nuova compilazione macOS può chiedere di nuovo il permesso.

Test, da `app/src-tauri/`: `cargo test --locked` (serve anche `python3`). Il confronto usa i file di `Tests/golden/expected/`, prodotti dal codice dell'app Swift: si verificano con `./Tests/golden.command` (dalla cartella principale) e si aggiornano con `--write`. La logica dell'interfaccia (zoom, navigatore, gesti, tabella, rimozioni delle note) si prova dalla cartella principale con `node --test app/ui-tests/*.test.js`, che la CI ripete su macOS. I file del design comune in `ui/` sono copie di Sleep Guardian: non si modificano a mano (`node tools/design.js copia` da Sleep Guardian), e un test fallisce se una cambia. Gli aggiustamenti stanno in `ui/style.css`.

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

1. Senza una cartella scelta "Avvia registrazione" è spento: premi "Scegli cartella..." (diventa la predefinita), poi avvia. "Scollega", "Cerca" e "Cambia cartella" si disattivano; "Fascia", "Cartella" e "Shift temporale" si chiudono, restano nello stesso ordine e si riaprono con la freccia (un riquadro riaperto resta aperto) o da soli allo stop.
2. Registra almeno 10 minuti e premi "Ferma registrazione". Dalla cartella principale: `python3 Tests/validate_session.py <cartella della sessione>` non deve dare errori.
3. Durante una registrazione allontanati per poco e torna: si ricollega e la sessione resta una sola. Poi allontanati per almeno 5 minuti e torna: stesso risultato.
4. Durante una registrazione spegni e riaccendi il Bluetooth: stesso risultato.
5. Lascia il Mac fermo oltre il tempo di stop: resta sveglio. Dopo "Ferma registrazione" può andare in stop.
6. Durante una registrazione chiudi la finestra, o premi Cmd+Q: chiede conferma. Poi forza l'uscita: le righe già scritte restano.
7. Durante una registrazione tieni la fascia indossata per 5 minuti: non devono comparire avvisi "Dati non validi".
8. Stacca la fascia: dopo pochi secondi compare l'avviso; rimettila: l'avviso sparisce dopo un minuto di segnale buono.
9. Staccala di nuovo e aspetta 16 minuti: la sessione si chiude da sola, compare "Registrazione chiusa automaticamente", l'app non si ricollega e il Mac può andare in stop.
10. In `000_events.csv` (o nel file dell'ora corrispondente) devono esserci `invalid_data_start`, `invalid_data_end` e `auto_stop`.

11. Negli "Avvenimenti recenti" e, dopo lo stop, in Consultazione ogni riga ha un nome e, dove serve, un motivo in italiano: nessun "Avviso tecnico". Allontanandoti, negli "Avvenimenti recenti" compare "Fascia scollegata" con il motivo (per esempio "La fascia si è disconnessa"); in Consultazione lo stesso motivo apre la riga "Interruzione" ("La fascia si è disconnessa. 2 min 30 s, fascia ricollegata da sola"); spegnendo il Bluetooth segue "Stato del Bluetooth", "Spento". In `000_events.csv` il `detail` di `disconnected` è in inglese (per esempio `The strap disconnected`).

## Prova delle note in registrazione

Nel riquadro "Nota" "Segna adesso" fissa l'ora; il nome si scrive dopo e si salva lasciando il campo o con Invio.

1. Premi "Elimina" su una nota: la riga resta barrata 5 secondi con "Ripristina", poi la nota sparisce. "Ripristina", o scrivere nel campo del nome, annulla. Non c'è una domanda di conferma.
2. Premi "Elimina" e, entro i 5 secondi, "Ferma registrazione": la nota viene eliminata subito, poi la registrazione si ferma. Gli altri comandi della Registrazione fanno lo stesso.
3. La nota resta nel file, con un avviso fisso che sparisce al nuovo avvio, in due casi:
   - la registrazione si chiude da sola entro i 5 secondi: "La nota non è stata eliminata: la registrazione si è chiusa prima";
   - l'eliminazione fallisce premendo "Ferma registrazione" (per esempio disco pieno): si ferma lo stesso al primo clic e l'avviso dice il motivo. Se la registrazione è rimasta aperta, l'avviso sparisce anche quando la nota viene poi eliminata davvero.
4. Se l'eliminazione fallisce con un altro comando, quel comando non parte e il messaggio dice perché.
5. Con un nome non ancora salvato "Ferma registrazione" ferma al primo clic. Se il salvataggio non riesce, dopo lo stop si legge "Nome non salvato per la nota delle ...", con il testo, in Registrazione e in Consultazione, fino all'avvio successivo. Lo stesso quando la registrazione si chiude da sola.
6. Uscendo dall'app durante i 5 secondi la nota resta.

## Prova della cartella e del conteggio

1. Scegli la cartella, chiudi l'app e riaprila: la cartella è la stessa.
2. "Cambia cartella", "Sfoglia..." senza la spunta: dopo una registrazione torna la predefinita. Con "Rendila predefinita" resta anche dopo la riapertura.
3. Rinomina la cartella predefinita dal Finder: compare "Nessuna cartella scelta" e "Avvia" si spegne.
4. "Mostra nella cartella" apre il Finder sulla cartella, sull'originale e sulla copia.
5. In registrazione stacca la fascia: il conteggio sale. Rimettila per meno di un minuto: "Segnale buono, conteggio non ancora azzerato". Oltre il minuto il conteggio sparisce.

La cartella predefinita delle registrazioni e quella di esportazione si salvano in `preferenze.json`, nella cartella di configurazione dell'app.

## Prova dello Shift temporale in registrazione

Lo Shift temporale è quanto l'orologio del PAP è avanti (+) o indietro (-) rispetto al computer. Non si ricorda tra un avvio e l'altro.

1. Con Shift temporale zero registra e ferma: compare solo la cartella originale.
2. Imposta + 0 h 2 min 30 s e registra: il riquadro si chiude e il suo titolo mostra "+2 min 30 s"; riaprendolo, i campi sono bloccati. Premi "Ferma registrazione": compaiono l'originale e la copia `AAAA-MM-GG_hhmmss_shifted`, con l'ora spostata avanti di 2 min 30 s.
3. Ripeti con il segno -: l'ora della copia è indietro.
4. Svuota un campo, oppure scrivi un numero negativo o con decimali, e premi "Avvia registrazione": compare "Shift temporale non valido" e la registrazione non parte.
5. Con uno Shift diverso da zero premi Cmd+Q durante la registrazione: la conferma nomina la copia. "Ferma e chiudi": riaprendo la cartella ci sono originale e copia, senza cartelle nascoste `.PolarPAP-shift-*`.
6. Con uno Shift diverso da zero lascia la fascia staccata fino allo stop automatico: la copia nasce comunque.
7. Dalla cartella principale: `python3 Tests/validate_session.py <cartella della copia>` non deve dare errori.

Le annotazioni ("Segna adesso", nome facoltativo) si salvano dal vivo in `annotations.csv` nella cartella della sessione; la copia con Shift temporale di questa app le sposta.

La copia fatta allo stop sposta tutti gli orari e non filtra gli R-R. Se la copia fallisce (per esempio disco pieno) l'originale resta intatto e compare "Sessione salvata, copia con Shift temporale non riuscita" con il nome della sessione; con il disco pieno il testo dice "Spazio su disco insufficiente per la copia: liberalo, poi esporta la sessione con lo Shift temporale, in Consultazione."; l'avviso resta fino alla chiusura dell'app. Se succede dopo "Ferma e chiudi", l'app resta aperta: la chiusura successiva esce.

## Prova della consultazione

1. Il menu a sinistra ha "Registrazione" e "Consultazione", la sessione aperta e in fondo "Non è per diagnosi". Apri "Consultazione": compare l'elenco della cartella delle registrazioni, con "Sessione" (titolo della notte, "Inizio" e, solo se non è "Completata", lo stato), "Durata" e "Azioni". "Apri cartella..." e "Apri ZIP..." ne scelgono un'altra; "Mostra nella cartella" la apre nel Finder.
2. Apri una sessione completata. Dall'alto: la testata con "Elenco", il titolo della notte ("Notte tra il 15 e il 16 gennaio 2026" per un inizio dalle 18:00 alle 04:59, il giorno negli altri orari), "Mostra nella cartella" ed "Esporta", e i dati: ora di inizio, stato (solo se non è "Completata"), "Fine" (solo se chiusa da sola), fascia, fuso orario e cartella, più il motivo se non si può annotare (sotto i 1000 px i dati sono chiusi in "Dettagli"); i riquadri "Durata", "Battito medio" e "Interruzioni"; "Shift temporale"; i grafici di battito, R-R, HRV ed ECG, con in basso il navigatore; a destra (finestra di almeno 1000 px) la colonna degli avvenimenti; "Avvenimenti della notte"; "Finestre HRV", chiuso all'apertura. La colonna ha "Riepilogo avvenimenti" con i conteggi "Rilevati", "Tuoi", "Sospetto" e "Assente" del tratto visibile, "Nel tratto visibile" con quante righe sono in elenco e quante eliminate, i filtri "Tutte", "Battito", "R-R" e "HRV" e l'elenco, con il testo delle note. Sotto i 1000 px restano i quattro conteggi sopra il primo grafico e al posto della colonna si usa la tabella. Il menu a sinistra resta fermo e mostra la sessione aperta.
3. "Torna all'elenco" la lascia aperta: la voce "Consultazione" del menu riporta lì. "Chiudi sessione" la chiude.
4. Apri uno ZIP di una sessione (per esempio creato dal Finder con "Comprimi"): compare l'avviso "Aperta da archivio ZIP".
5. Forza l'uscita durante una registrazione, riapri l'app e apri quella sessione: "Sessione interrotta", con l'ora dell'ultimo dato scritto.
6. Durante una registrazione apri "Consultazione": in alto compaiono stato, durata, Shift temporale e "Vai alla registrazione"; la sessione in corso non si apre.
7. Dopo "Ferma registrazione" premi "Apri in Consultazione": si apre la sessione appena chiusa.
8. Nei grafici muovi il mouse (linea, valori e ora), trascina per ingrandire (sotto i 10 secondi si allarga a 10), con Maiusc per spostarti, e fai un clic per fissare il punto. Il doppio clic apre la nota. Da tastiera Esc toglie il punto (senza punto torna alla notte intera), "A" apre la nota sul punto, le frecce spostano la vista e con Maiusc il punto; con il fuoco su un grafico Invio fissa il punto (o tiene quello fissato, se si vede) e Inizio e Fine lo portano ai bordi della vista. Fino a 30 secondi sopra l'ECG compare "Campioni originali, 130 al secondo", oltre "Panoramica ridotta". Su ogni grafico con una curva ci sono le stesse quattro famiglie: le anomalie ("Rilevati") sono barrette blu in alto, le note ("Tuoi") un triangolo con la scritta, "Sospetto" è rigato e "Assente" grigio pieno; passando sulle ultime due si legge il motivo. Un grafico con "Nessun dato" non le mostra.
9. Nel navigatore trascina il riquadro blu e i suoi bordi (minimo 10 secondi), fai un clic fuori per centrare lì la vista, usa "Notte intera", "+" e "-" (attorno al punto fissato, se si vede), "<" e ">" (voce precedente e successiva di tutta la notte: note e anomalie non eliminate, secondo il filtro del menu, senza cambiare lo zoom). Riquadro e bordi rispondono anche alle frecce. Il primo pulsante, più grande, è "Annota", spento finché non fissi un punto. Il navigatore si vede solo quando almeno un grafico è a schermo; nella miniatura restano le zone grigie. Le scritte vicine sopra un grafico diventano un numero, che al passaggio del mouse dice cosa contiene e ingrandendo si separa.
10. Nel riquadro HRV cambia "Valore" e "Calcolata su": l'intervallo mostrato resta quello.
11. Ripeti l'apertura con una notte intera e controlla che i grafici compaiano entro 2 secondi e che l'intervallo di 30 secondi compaia entro mezzo secondo.

## Prova della media mobile

1. In un riquadro di battito, R-R o HRV accendi "Media mobile": la media blu e spessa compare sopra l'originale sottile e grigio; compaiono cursore "Ampiezza" e legenda, senza spostare nulla. L'ECG non ha il comando.
2. Cambia l'ampiezza: per battito e R-R da 10 secondi a 5 minuti, a passi di 10 secondi; per l'HRV 3, 5, 7 o 9 finestre (15-45 minuti). Cambiano la media e l'etichetta, non l'originale.
3. Ingrandisci un tratto: ai bordi la media è quella della notte intera. Passando col mouse compare anche il valore medio.
4. Su una sessione con interruzioni o dati non validi la media non li attraversa.

La media è centrata. Per battito e R-R è la media semplice dei punti entro metà ampiezza, presi solo dallo stesso tratto, che finisce a un cambio di collegamento, dopo più di 4 s senza punti o a un tratto non valido; ai bordi della notte la finestra si accorcia. Per l'HRV è la media della finestra di 5 minuti e di quelle accanto (da 1 a 4 per lato); una finestra che tocca un tratto non valido non ha media. È solo una vista: non modifica i file.

## Prova delle annotazioni

1. Apri una sessione completata. Fissa un punto e premi "Annota" nel navigatore (spento senza un punto) o il tasto A, oppure fai un doppio clic su un grafico: accanto al cursore, a sinistra se c'è spazio, si apre la finestrella.
2. Con la finestrella aperta un clic sul grafico scrive "Inizio", un trascinamento "Inizio" e "Fine". Nessun "Tipo" è scelto in partenza: senza scelta è una "Nota"; con un clic scegli "Risveglio" o "Movimento" (premendolo di nuovo lo togli e torna "Nota"), scrivi una nota e salva, con "Salva" o con Invio. Esc la chiude, chiedendo conferma se hai scritto qualcosa, e il punto resta fissato; "Annulla" la chiude subito. Creane una anche scrivendo le ore a mano, senza fine. Compare subito nella tabella, nel menu e sui grafici.
3. In "Avvenimenti della notte" un clic sull'ora fissa il cursore sull'evento senza cambiare la durata; se è fuori vista i grafici scorrono fin lì. "Modifica" (nel menu, la matita) riapre la finestrella: si cambiano ore, tipo e testo.
4. "Elimina" (nel menu, la X) non chiede conferma: la riga resta barrata 5 secondi con "Ripristina", poi la nota viene eliminata. Il riassunto della colonna la conta subito tra gli eliminati. Se la finestrella la sta modificando con testo non salvato, prima compare "Nota non salvata": "Continua a scrivere" non elimina nulla.
5. Entro i 5 secondi "Apri", "Chiudi sessione", "Esporta" o "Estrai in una cartella..." la eliminano subito. Se l'eliminazione non riesce il comando non parte, la nota resta e compare "La nota non è stata eliminata", con il motivo. Uscendo dall'app entro i 5 secondi la nota resta.
6. Prova i filtri della tabella: "Tutto", "Rilevati", "Tuoi", "Sospetto", "Assente" ed "Eliminati".
7. Chiudi la sessione e riaprila: l'elenco è quello di prima.
8. Con del testo nella finestrella premi "Chiudi sessione", oppure apri un'altra sessione: l'app chiede conferma.
9. Con uno ZIP e con una sessione interrotta non si annota: il motivo è nel riquadro del titolo.

Le annotazioni stanno in `annotations.csv`, nella cartella della sessione (`start_unix_ns,type,end_unix_ns,value,quality,segment`). `end_unix_ns` vuoto vuol dire un istante; in un intervallo la fine è esclusa. `value` è la nota, `segment` il collegamento dell'ultimo dato registrato fino all'inizio.

| Colonna | Valore | A video |
|---|---|---|
| `type` | `awakening` | Risveglio |
| `type` | `movement` | Movimento |
| `type` | `manual` | Nota (anche le annotazioni di "Segna adesso") |
| `quality` | `manual` | Si può modificare ed eliminare |

Le righe con un'altra `quality` non si modificano da qui e vengono riscritte identiche, anche con un tipo sconosciuto. Le anomalie confermate si tolgono con "Elimina".

## Prova delle anomalie

1. Apri una sessione completata e il riquadro "Avvenimenti della notte": controlla la regola, i conteggi, le anomalie (filtro "Rilevati") e le righe "Rumore" (filtro "Sospetto").
2. Un'anomalia si elimina e basta: per correggerla si crea una nota. Con la X sparisce la barretta blu; in tabella passa sotto "Eliminati", nel menu la riga resta barrata, e "Recupera" la riporta com'era. Un clic ovunque sulla riga porta il cursore sull'evento senza cambiare la durata; in colonna e in tabella le frecce su e giù passano alle righe accanto. In tabella, con "Rilevati", un select filtra per tipo (lo stesso filtro della colonna); oltre 500 righe si chiede di restringere con i filtri. Se un filtro del menu nasconde delle anomalie, il menu dice quante andranno comunque in export.
3. Un'anomalia confermata in una versione precedente che la regola di oggi non propone più si può eliminare, ma non recuperare: "Recupera" lo dice e la lascia tra le eliminate.
4. Chiudi la sessione e riaprila: le eliminate restano eliminate.
5. Con uno ZIP le anomalie si vedono senza pulsanti; con una sessione interrotta le proposte non si cercano.

### La regola

| Segnale | Confronto | Mediana mobile | Proposto se la differenza è almeno |
|---|---|---|---|
| Battito | ogni valore | 5 minuti centrati sul valore | 15 bpm |
| R-R filtrati (candidati) | ogni R-R accettato | 5 minuti centrati | 25% della mediana |
| HRV - RMSSD (candidati) | ogni finestra utilizzabile di 5 minuti | la finestra e fino a 6 per lato, circa 1 ora | 50% della mediana |

Sono valori di partenza, **non validati**, e non sono una diagnosi. La mediana non attraversa interruzioni, cambi di collegamento, più di 4 s senza dati e tratti non validi, dentro i quali non si propone nulla. Servono almeno 10 valori (3 finestre per l'HRV) e una mediana maggiore di zero. Battito e R-R fuori soglia a non più di 30 secondi l'uno dall'altro, nello stesso tratto, sono una sola proposta, con il valore più lontano e la sua mediana.

### I file

Le decisioni si scrivono solo per sessioni da cartella completate o chiuse per errore di scrittura. In `annotations.csv`:

| Riga | `type` | `end_unix_ns` | `value` | `quality` |
|---|---|---|---|---|
| Anomalia confermata a mano (versioni precedenti) o nel pacchetto | `anomaly_hr`, `anomaly_rr`, `anomaly_rmssd` | esclusa; vuota per un solo valore; per l'HRV la fine della finestra | es. `72 bpm, mediana 60 bpm` | `confirmed` |
| Rumore | `noise` | fine del tratto | vuoto | `automatic` |

Le eliminate ("scartate" nei file) stanno a parte, in `anomalies.csv` (`start_unix_ns,type`), che nasce alla prima eliminazione; eliminare una confermata toglie la sua riga da `annotations.csv`, dopo aver scritto `anomalies.csv`: se una delle due scritture fallisce la conferma resta e si può riprovare. Una proposta si riconosce da tipo e istante di inizio. Il rumore si scrive quando si apre la sessione, dagli eventi `invalid_data_start` con `reason=noise` (non contatto assente, dati mancanti o segnale piatto). Inizio e fine sono quelli veri, `since_unix_ns` degli eventi di inizio e di fine (in una copia con Shift temporale, più lo Shift); se manca, per esempio alla chiusura della sessione, o, in una copia con Shift, precede l'evento di oltre 20 s, vale l'ora dell'evento. Per le anomalie tutti i tratti non validi, di qualunque motivo, usano questi orari: lì non si propone nulla e la mediana si interrompe. In `annotations.csv` finisce solo il rumore. `schema_version` resta 1.

## Prova di Shift temporale ed Esporta

1. In una sessione completata apri "Shift temporale": la prima volta lo Shift è zero. Scrivi verso, ore, minuti e secondi: cambia la colonna "Con lo shift" di "Inizio" e "Fine", accanto a "Originale", con data e ora. Con "-" e uno Shift che passa la mezzanotte cambia anche il giorno. Un valore vuoto, negativo, con decimali, o minuti e secondi oltre 59 o più di 24 ore danno "Shift temporale non valido". Lo Shift temporale non crea nulla: vale quando si esporta. Chiudi la sessione e riaprila: lo Shift è quello scritto, e un'altra sessione ha il suo. Da uno ZIP funziona ma non si ricorda: dopo "Estrai" va scritto di nuovo. Se il salvataggio fallisce, Invio o l'uscita dal campo riprovano.
2. Accendi almeno una media e premi "Esporta": controlla, in ordine, le scelte "Segnali originali" (sempre inclusi), "Note e avvenimenti" (con quante ne entrano, e un avviso se una parte dei dati non si legge), "Medie mobili" ed "Escludi gli R-R che tornano indietro nel tempo" (spento in partenza, toglie quei valori dalla copia esportata), poi "Orari", "Pacchetto" con il nome `AAAA-MM-GG_hhmmss_export.zip` e "Salva in" con "Cambia...".
3. "Esporta": compare la percentuale, poi "Esportazione riuscita". "Mostra nella cartella" mostra il file, in "Salva in": all'inizio la cartella che contiene la sessione; con "Cambia..." un'altra (non dentro la sessione), ricordata alla riapertura. La sessione resta com'era.
4. Esporta di nuovo: il primo file resta e il secondo prende `-2`.
5. Estrai il pacchetto e, dalla cartella principale, `python3 Tests/validate_session.py <cartella estratta>` non deve dare errori. Senza Shift e senza filtro i CSV sono identici a quelli della sessione.
6. Ripeti con uno Shift e con "Escludi gli R-R che tornano indietro nel tempo": orari spostati e campi `time_shift_*` in `session.json`. Importa il file in Sleep Guardian.
7. Su una notte intera premi "Annulla esportazione" a metà: non resta nessun file, né nascosto. Poi togli il permesso di scrittura alla cartella che contiene la sessione ed esporta: "Esportazione non riuscita", "Riprova".
8. Con uno ZIP, una sessione interrotta, una chiusa per errore di scrittura e durante una registrazione "Esporta" è spento, con il motivo accanto. Con una copia già spostata "Shift temporale" avvisa "Shift già applicato".
9. Apri uno ZIP di una sessione completata: nel riquadro "Aperta da archivio ZIP" premi "Estrai in una cartella..." e annulla la scelta: non succede nulla. Ripeti e scegli una cartella: nasce lì la cartella della sessione (se il nome è preso, con `-2`), resta aperta la stessa sessione, ora annotabile ed esportabile; l'elenco resta quello dello ZIP e l'archivio non cambia. Durante una registrazione il pulsante è spento, con il motivo accanto, e si riattiva allo stop.

Il pacchetto contiene `session.json`, i file `NNN_*.csv` e, se scelto, `annotations.csv`: le note salvate (rumore compreso) più le proposte non eliminate, come `confirmed` e con lo stesso Shift; `anomalies.csv` resta fuori. I file della sessione non cambiano. Se `anomalies.csv` non si legge non si aggiunge nessuna proposta. Le medie stanno nel campo facoltativo `moving_averages` di `session.json`, come impostazioni e non come curve; la media HRV entra solo con RMSSD sugli R-R filtrati a video. `schema_version` resta 1.

### Lo Shift ricordato

Sta in `polarpap.json`, nella cartella della sessione:

```json
{"versione":1,"scarto_pap_ns":"-150000000000"}
```

`scarto_pap_ns` è una stringa con i nanosecondi, con il segno (`-` vuol dire indietro), a secondi interi e al massimo di 24 ore in valore assoluto. A zero il file non c'è. Si scrive con un provvisorio (`.polarpap.json.tmp`) e un cambio di nome. Un file illeggibile, di un'altra forma o di una versione più recente non si sovrascrive e non si toglie: lo Shift parte da zero e l'app lo dice. Il file non entra nel pacchetto né nella copia con Shift temporale; `session.json` e i CSV non cambiano. PolarPAP (app Swift) lo ignora. Il riquadro Shift temporale in Registrazione non lo legge e non lo scrive.

## Limiti

Uguali a PolarPAP:

- Una sessione interrotta (uscita forzata, mancanza di corrente) lascia CSV leggibili ma senza `end_unix_ns`, e Sleep Guardian la rifiuta.
- Le ultime righe non ancora passate al sistema (fino a circa un secondo) si perdono con un'uscita forzata.
- Le voci "Esci" del Dock e l'uscita dall'account chiudono la sessione senza chiedere conferma.
- Non c'è ancora l'RMSSD a schermo durante la registrazione.

Solo di questa app:

- Lo Shift scritto in Consultazione si salva a valore finito (lasciando il campo, o cambiando sessione): uscendo dall'app con il cursore ancora nel campo l'ultimo valore non si salva.
- Un'uscita forzata durante un'esportazione può lasciare un file nascosto `.PolarPAP-export-<codice>.tmp`. La sessione non cambia.
- Il testo scritto nella finestrella di una nota e non salvato si perde uscendo dall'app, senza domande.
- Un'eliminazione, o il salvataggio di un nome, che non riceve risposta blocca i comandi della Registrazione, "Ferma registrazione" compreso.
- "Recupera" non può riportare un'anomalia che l'app non propone più (regola cambiata o dati non più leggibili): dell'eliminazione restano solo ora e tipo.
- Le soglie delle anomalie non sono validate: vanno provate su notti vere.
- Le anomalie mai guardate entrano nel pacchetto come confermate: Sleep Guardian non le distingue da quelle controllate.
- Le notti registrate con PolarPAP (app Swift) non hanno rumore segnato.
- Se al rumore segue senza pausa un contatto assente o dati mancanti, tutto il tratto resta segnato come rumore.
- Se mancano dati di battito, R-R o HRV, o si sono persi eventi, il conteggio delle anomalie non è disponibile: le proposte possono mancare. Le confermate, lette da `annotations.csv`, restano contate. Con eventi persi non si sa nemmeno quanto rumore c'è.
- In una copia di una copia con Shift temporale, per il rumore non ancora scritto valgono le ore degli eventi, circa 5 s dopo il tratto reale: lo Shift della prima copia non si sa più. Se quello Shift è sotto i 20 s, gli orari possono risultare sbagliati di altrettanto.
- I grafici mostrano i tratti non validi alle ore degli eventi: differiscono di circa 5 s da quelli usati per il rumore e le anomalie.
- Il tratto "Dati non validi" è scritto quando l'app se ne accorge, circa 5 s dopo l'inizio reale: quei secondi entrano nella media mobile. Anche la fine è scritta circa 5 s dopo, quindi circa 5 s di segnale buono ne restano esclusi.
- Solo nelle copie con Shift temporale: se un evento è scritto oltre 20 s dopo l'istante che descrive (il Mac in sospensione, che lo scrive al risveglio, o pacchetti della fascia molto radi), anche la ricerca delle anomalie usa l'ora dell'evento.
- Una copia con Shift fatta dall'app Swift non porta `anomalies.csv`: lì le scartate ricomparirebbero.
- Sulle anomalie non si decide se `annotations.csv` o `anomalies.csv` sono illeggibili o cambiati sul disco dopo l'apertura.
- L'app non scrive `annotations.csv` se è illeggibile (anche per una riga finale incompleta o un'intestazione diversa) o se è cambiato sul disco dopo l'apertura: in questo caso va riaperta la sessione.
- Nella notte del ritorno all'ora solare, un'ora scritta a mano in un'annotazione, nell'ora ripetuta, vale la prima volta; quella scelta dal grafico vale l'istante scelto.
- In una registrazione più lunga di 24 ore, un'ora di un'annotazione scritta a mano vale il primo giorno: correggere l'inizio di una nota del secondo giorno la sposta al primo.
- I grafici sono ridotti alle colonne disponibili quando si calcolano: allargando molto la finestra si ridisegnano gli stessi punti, fino a un nuovo cambio di scelta.
- Se allo stop la copia con Shift temporale è in corso, l'uscita aspetta che finisca; se fallisce con "Ferma e chiudi", l'app resta aperta. Un'uscita forzata può lasciare una cartella nascosta `.PolarPAP-shift-*` incompleta; l'originale resta intatto.
- Lo "Shift già applicato" è quello scritto in `session.json`, cioè dell'ultima copia: dopo più copie una dall'altra non è la somma di tutte.
- Un'uscita dall'app durante l'estrazione da ZIP può lasciare una cartella nascosta `.PolarPAP-extract-<codice>.tmp`, che l'elenco ignora. L'archivio resta intatto.
- Se dei battiti si perdono con il collegamento attivo, quelli successivi hanno un orario stimato in anticipo di quanto è lungo il vuoto. Se il ritardo supera 1,5 secondi per almeno 5 secondi, l'orario viene riancorato all'arrivo; una differenza più piccola (per esempio un solo battito perso) può restare fino alla riconnessione. Una differenza tra battiti successivi può scavalcare il vuoto ed entrare nell'HRV.
- In Consultazione, dalla notte intera, il trascinamento è grossolano (un pixel vale circa 30 secondi): per un punto preciso serve un secondo ingrandimento.
- Una sessione che un'altra app sta ancora registrando appare "Interrotta": fino a 30 secondi gli intervalli dell'ora in corso possono dare errore. Conviene riaprirla a registrazione finita.
- Una registrazione avviata da PolarPAP nella stessa cartella non è riconosciuta come in corso: Consultazione la mostra "Interrotta" (la legge soltanto).
