# Stato dell'arte - PP-02

## In parole semplici

PolarPAP registra bene: scrive una notte molto più in fretta di quanto i dati arrivino. Fatica invece a rileggerla: per vedere 30 secondi di ECG a fine notte servono circa 14,5 secondi, contro il mezzo secondo richiesto da PP-11.

Rispetto agli strumenti simili mancano soprattutto il riconoscimento del rumore, le annotazioni, la correzione degli R-R e le metriche HRV in frequenza. I primi due hanno già un ticket.

Le proposte riguardano la nuova app: il proprietario punta su quella. Le misure restano quelle di PolarPAP e fanno da riferimento.

## Cosa fa PolarPAP oggi

| Area | Stato | Riferimento |
|---|---|---|
| Registrazione | ECG a 130 Hz, battito e R-R, file CSV ruotati ogni ora, Mac tenuto sveglio | `Sources/SignalCore.swift`, `Sources/PolarPAP.swift` |
| Riconnessione | Automatica, dopo 3 secondi | `lostConnection` in `Sources/PolarPAP.swift` |
| Qualità del segnale | Contatto della fascia e filtro sugli R-R. Nessun riconoscimento del rumore nell'ECG | `RRScreen` |
| HRV | Finestre di 5 minuti, solo dominio del tempo, `nn_verified=false` | `Variability`, `HRVWindow` |
| Consultazione | Grafici di ECG, R-R, battito e HRV con zoom, eventi e file | `Sources/Sessions.swift`, `Sources/AppUI.swift` |
| Annotazioni, esportazione EDF+, stop automatico | Assenti | - |
| Orario | Copia con scarto applicato, originale intatto | `Sources/TimeShift.swift` |
| Piattaforma | macOS 14 o successivo, Apple Silicon | `README.md` |

## Confronto

Fonti consultate il 2026-12-26. "Non verificato" significa che la pagina letta non lo dice, non che la funzione manchi.

| Strumento | Cosa è | Rumore e qualità | Correzione R-R | Metriche HRV | Piattaforme e costo |
|---|---|---|---|---|---|
| [HRV Logger](https://apps.apple.com/us/app/id683984776) | Registratore R-R | Filtro a soglia, finestre rumorose nascondibili | Sì, opzionale | Tempo, frequenza, DFA alpha 1 | iOS, watchOS, Mac M1 (non verificato dall'autore); 9,99 USD |
| [Kubios HRV Scientific](https://www.kubios.com/hrv-scientific/) | Analisi HRV | Rilevamento automatico, sensibilità regolabile | Sì, automatica | Tempo, frequenza, non lineari | Windows, macOS; 685 EUR l'anno, 395 accademico; versione Lite gratuita non commerciale |
| [NeuroKit2](https://neuropsychology.github.io/NeuroKit/functions/ecg.html) | Libreria Python | Indice di qualità ECG da 0 a 1 | Sì, metodo Lipponen e Tarvainen 2019 | Tempo, frequenza, non lineari ([README](https://github.com/neuropsychology/NeuroKit)) | Python; licenza MIT |
| [EDFbrowser](https://www.teuniz.net/edfbrowser/) | Visore EDF e BDF | Filtri; rilevamento non verificato | Non verificato | Non verificato | Linux, Windows; GPLv3 |
| [WFDB](https://physionet.org/content/wfdb/) | Libreria e strumenti PhysioNet | Non verificato | Non verificato | Non verificato | Linux, macOS, Windows; GPLv3 |
| [bleakheart](https://github.com/fsmeraldi/bleakheart) | Libreria Python per Polar | Non verificato | Non verificato | Non verificato | Python; MPL-2.0 |
| [OpenHRV](https://github.com/JanCBrammer/OpenHRV) | Biofeedback HRV | Non verificato | Non verificato | HRV filtrata | Provato su Ubuntu; prezzo non verificato |

### Note per strumento

- **HRV Logger**: si riconnette da solo quando la fascia cade, esporta in CSV o in un formato per Kubios, permette di annotare eventi e dichiara prove oltre le 24 ore.
- **Kubios**: importa EDF, EDF+, FIT e CSV ed esporta CSV, PDF e MAT. Corregge in automatico battiti mancanti, in più o fuori posto.
- **NeuroKit2**: non registra. Può fare da [calcolo indipendente](https://github.com/neuropsychology/NeuroKit) per controllare i risultati di PolarPAP.
- **EDFbrowser**: dichiara di gestire file grandi, fa zoom trascinando un rettangolo, ha un editor di annotazioni con import ed export. Rileva i battiti (Pan-Tompkins) ed esporta gli intervalli R-R, quindi può servire da secondo controllo dopo un'esportazione EDF+. L'autore non supporta il Mac, ma indica istruzioni di compilazione e un pacchetto di terze parti.
- **WFDB**: le annotazioni hanno un [formato binario compatto](https://physionet.org/physiotools/wag/annot-5.htm), non leggibile come testo.
- **bleakheart**: legge ECG e R-R dall'H10. La registrazione nella memoria della fascia non è supportata.
- **OpenHRV**: registra in CSV e permette annotazioni con orario durante la registrazione. La riconnessione è manuale.

Polar Sensor Logger è escluso: la sua scheda ufficiale non è risultata leggibile.

Nessuna delle pagine lette descrive uno stop automatico per segnale non valido.

## Prestazioni di oggi

### Metodo

Comando: `./benchmark.command` (9 ore, `Tests/Benchmark.swift`). Genera dati sintetici nel formato dell'app, controlla che vengano riletti correttamente e poi misura. Ogni misura gira in un processo separato, cinque volte.

Macchina: Apple M4 Pro, 24 GiB, macOS 27.2.1. Notte di 9 ore, 567 MB, circa 4,2 milioni di campioni ECG.

### Risultati

| Operazione | Prima (ms) | Mediana (ms) | Massimo (ms) | Picco di memoria (MB) |
|---|---|---|---|---|
| Scrittura della notte | 36262 | 36582 | 36969 | 12 |
| Elenco, 1 sessione | 39 | 46 | 46 | 12 |
| Elenco, 30 sessioni | 1116 | 1115 | 1121 | 17 |
| Apertura della sessione | 3880 | 3874 | 3880 | 1167 |
| ECG 30 s, inizio notte | 18 | 21 | 22 | 11 |
| ECG 30 s, fine notte | 12876 | 14550 | 17937 | 573 |
| Copia con orario spostato | 27562 | 27562 | 34129 | 584 |

### Cosa dicono

1. **ECG a fine notte**
   In parole semplici: più il punto è tardi nella notte, più si aspetta.
   Circa 29 volte oltre la soglia di PP-11 (500 ms). `ecgWindow` legge tutti i file dall'inizio e scompone ogni riga fino al punto richiesto.
2. **Apertura della sessione**
   In parole semplici: quasi 4 secondi e oltre 1 GB di memoria.
   Sopra la soglia di 2 s di PP-10, che riguarda la nuova app e i grafici a video. `detail` carica R-R, battito e HRV per intero e scorre due volte l'ECG.
3. **Elenco delle sessioni**
   In parole semplici: con un mese di notti l'app si blocca per circa un secondo.
   `scan` legge tutti i file del battito e gli eventi di ogni sessione, sul thread principale, anche all'avvio e allo stop della registrazione. Lì arrivano anche i pacchetti Bluetooth: è un rischio di orari di ricezione in ritardo, non misurato.
4. **Copia con orario spostato**
   In parole semplici: circa mezzo minuto e mezzo gigabyte di memoria.
   Il commento in `Sources/TimeShift.swift` dice che la memoria resta limitata, ma il picco misurato è 584 MB. Ipotesi non verificata: oggetti temporanei rilasciati solo a fine operazione.
5. **Scrittura**
   In parole semplici: nessun problema.
   Circa 885 volte più veloce del tempo reale.

## Proposte

Costo: S un intervento piccolo in un punto, M più punti o una scelta di progetto, L un lavoro grande. I costi sono stime.

| N. | Proposta | Priorità | Costo | Ticket |
|---|---|---|---|---|
| 1 | Accesso diretto al tratto di ECG | Alta | S | PP-11 |
| 2 | Elenco sessioni che non blocca la registrazione | Alta | S | PP-10 |
| 3 | Riconoscere il rumore | Alta | M | PP-08 |
| 4 | Aprire la sessione leggendo solo il necessario | Alta | M | PP-10 |
| 5 | Copia con orario a memoria limitata | Media | S | PP-09, PP-12 |
| 6 | Annotazioni | Media | M | PP-14 |
| 7 | Esportazione EDF+ | Media | M | PP-16 |
| 8 | Correzione degli artefatti R-R | Media | M | Nuovo, da approvare |
| 9 | HRV nel dominio della frequenza | Bassa | M | Nuovo, da approvare |

1. **Accesso diretto al tratto di ECG**
   In parole semplici: saltare subito al punto richiesto.
   Beneficio: da circa 14 s a un tempo simile a quello di inizio notte (atteso, non misurato). Si può saltare i file orari precedenti e cercare la posizione nel file, senza cambiare il formato. Va tenuto conto che i file ruotati possono sovrapporsi nel tempo.
2. **Elenco sessioni che non blocca la registrazione**
   In parole semplici: l'elenco non deve fermare la registrazione.
   Beneficio: evitare nella nuova app il blocco atteso in PolarPAP all'avvio e allo stop, dedotto dal codice (circa 1 s di lettura con 30 sessioni). PP-10 lo richiede già.
3. **Riconoscere il rumore**
   In parole semplici: capire quando quello che arriva non è un ECG.
   Beneficio: dati non validi segnalati subito e base per lo stop automatico. Kubios, HRV Logger e NeuroKit2 offrono controlli simili. La soglia resta quella del ticket.
4. **Aprire la sessione leggendo solo il necessario**
   In parole semplici: mostrare subito il riassunto e caricare il resto quando serve.
   Beneficio: meno attesa e memoria. PP-10 fissa il tempo (2 s) ma nessun limite di memoria: il criterio andrebbe aggiunto, se il proprietario approva.
5. **Copia con orario a memoria limitata**
   In parole semplici: la copia non deve occupare mezzo gigabyte.
   Beneficio: meno rischio su Mac con poca memoria. In PolarPAP la causa non è confermata: nella nuova app va misurata la memoria. PP-09 e PP-12 non hanno un criterio su questo: andrebbe aggiunto, se il proprietario approva.
6. **Annotazioni**
   In parole semplici: scrivere note sugli istanti della notte.
   Beneficio: contesto leggibile anche da Sleep Guardian. Il CSV previsto da PP-14 resta leggibile come testo, a differenza del formato WFDB.
7. **Esportazione EDF+**
   In parole semplici: aprire i dati con altri programmi.
   Beneficio: EDFbrowser e Kubios leggono EDF+. Dalla [specifica](https://www.edfplus.info/specs/edfplus.html): una registrazione con interruzioni va marcata `EDF+D` e l'ora di inizio è quella locale, senza campo per il fuso. Va deciso e documentato in PP-16.
8. **Correzione degli artefatti R-R**
   In parole semplici: distinguere battiti persi o doppi da variazioni vere.
   Beneficio: HRV più affidabile. I valori originali devono restare. Tocca il significato del segnale, quindi decide il proprietario.
9. **HRV nel dominio della frequenza**
   In parole semplici: aggiungere LF e HF alle misure attuali.
   Beneficio: allineamento a HRV Logger, Kubios e NeuroKit2. Utile solo dopo la proposta 8.

PP-13 e PP-15 restano come sono: la ricerca non aggiunge elementi.

## Idee escluse

| Idea | Motivo |
|---|---|
| Confronto con la PAP e trend tra notti | Stanno in Sleep Guardian |
| Cambiare il formato dei file | `schema_version` 1 non cambia |
| Esportazione in formato WFDB | EDF+ copre l'apertura con altri programmi |
| Biofeedback respiratorio | Non serve a una registrazione notturna |
| Registrazione da telefono o nel cloud | L'app è locale e da computer |

## Limiti

- Misurati lettura, calcolo e scrittura. Non il disegno dei grafici né il Bluetooth.
- La cache del disco non è stata svuotata: "Prima" non è un'apertura a freddo.
- Le 30 sessioni dell'elenco sono collegamenti agli stessi file: con file distinti il tempo può essere più alto.
- ECG a fine notte varia molto tra le ripetizioni (fino a 17,9 s): causa non indagata.
- Il benchmark scrive su disco a blocchi di 64 KB; l'app anche ogni secondo, con sincronizzazione ogni 10. In una prova del revisore su 1 ora la differenza è stata di circa il 2%.
- La notte sintetica è regolare, senza disconnessioni né rumore.
- I risultati valgono per un solo Mac. Il benchmark non gira in CI.
- Il confronto si basa sulle pagine dei prodotti: nessuno strumento è stato installato o provato.
