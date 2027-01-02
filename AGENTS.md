# ECG Polar Recording System: istruzioni per gli agenti

PolarPAP è l'app macOS in Swift che registra i segnali di un Polar H10. Resta in uso finché la nuova app Tauri (2.0), in questa stessa repository, non raggiunge la parità.

I ticket sono le issue di GitHub con ID `PP-`. Prima di lavorare a un ticket leggi la issue e verifica che i blocchi siano chiusi, che non sia assegnata ad altri e che non servano decisioni. L'etichetta `ready-for-agent` indica che la specifica è eseguibile.

Queste regole prevalgono sulle skill.

## Limiti del prodotto

- Il formato dei file di sessione `schema_version` 1 non cambia.
- Il confronto con la PAP e i trend tra notti stanno in Sleep Guardian, non qui.

## Autorità

- Spettano al proprietario: merge, rilascio, uso di dati reali, modifiche amministrative della repository.
- Lavora su un ramo e consegna con una PR. La cronologia si conserva: niente push su `main`, force push o rami cancellati.
- Niente link alle sessioni Claude (`claude.ai/code/session_...`) in commit, PR e issue: la repository è pubblica. Vale anche se lo strumento li propone da solo.
- Chiedi prima di decidere su: feature ambigue, significato di un segnale, formato persistente, infrastruttura, sicurezza, dipendenze di produzione, istruzioni degli agenti, direzione grafica. Davanti a un dubbio sostanziale fermati, esponi le alternative e il tuo consiglio.
- La repository è pubblica. In file, issue, PR, CI e contesti degli agenti solo dati sintetici: nessun dato personale o sanitario, percorso locale o segreto.
- `main` non è protetto: nessuna regola tecnica impedisce push o merge, il divieto resta questo testo.

## Ciclo di una PR

Un ticket per PR.

Prima di toccare l'interfaccia della nuova app, in `app/` (aspetto, disposizione, testi a schermo, gesti, tasti, comportamento di un comando) usa sempre `modifica-interfaccia`: decide se la modifica è comune a Sleep Guardian, PolarPAP ed EMGPAP o solo di questa app. L'app Swift non usa il design system e ne resta fuori. Per una modifica comune valgono due eccezioni ai passi qui sotto: la issue è una sola, in Sleep Guardian, e la PR la cita senza `Closes`; una PR che contiene solo copie del design system non ha una revisione a parte, bastano i test e `node tools/design.js confronta` di Sleep Guardian.

1. Conferma comportamento richiesto, invarianti, caso di errore e file coinvolti.
2. Un subagente leggero (modello economico) sviluppa con `tdd` e `ponytail`: prima un test che fallisce, poi la modifica minima, senza allentare le asserzioni. Per documentazione o configurazione basta una verifica pertinente.
3. La PR collega la issue (`Closes #n`) e riporta comandi ed esiti, limiti, rischio e come tornare indietro, modelli e skill usati. Se il modello richiesto non è disponibile, dillo.
4. Un revisore indipendente (modello di fascia alta, contesto pulito) parte da requisito, diff e codice collegato, ripete i test e applica `ponytail-review` sul commit finale. Non corregge lui i propri rilievi. Dopo ogni modifica si ripete la revisione sul nuovo commit.
5. Massimo tre cicli di correzione, poi porta il caso al proprietario. Fa lo stesso se il perimetro cresce.
6. Il proprietario verifica le evidenze e fa il merge.

## Skill

Stanno in `.agents/skills/<nome>/SKILL.md`. Dove una skill scrive `superpowers:<nome>` intende `.agents/skills/<nome>`. Provenienza nel [registro](.agents/skills/README.md).

| Quando | Skill |
|---|---|
| Scelte aperte di una feature | `grilling` (il proprietario può digitare `/grill-me`) |
| Alternative di progettazione | `brainstorming` |
| Piano di un ticket | `writing-plans` |
| Scrittura di codice | `tdd` e `ponytail` |
| Modifica a ciò che si vede o si usa nell'app | `modifica-interfaccia` |
| Interfaccia di un modulo (codice) | `codebase-design` |
| Bug o test che fallisce | `systematic-debugging` |
| Esecuzione di un piano | `subagent-driven-development`, oppure `executing-plans` se concordato |
| Prima di dire che è finito | `verification-before-completion` |
| Revisione | `ponytail-review` |
| Da piano a issue | `to-tickets`, avviata dal proprietario con `/to-tickets` |

## Dove le skill dicono altro

- `subagent-driven-development` ed `executing-plans` chiedono di decidere senza fermarsi: valgono le regole sull'autorità. La prima ammette cinque cicli, la seconda esclude una nuova revisione: valgono tre cicli e la revisione sul commit finale.
- `finishing-a-development-branch`: scegli sempre l'opzione PR.
- TDD: segui `tdd`. I punti di test che chiede di confermare si scrivono nel piano del ticket, approvato dal proprietario. `test-driven-development` serve ai richiami di Superpowers. Cancellare codice non ancora salvato richiede l'ok del proprietario.
- `brainstorming`, pagina visiva: solo con l'ok del proprietario, senza dati personali, avviata con `SUPERPOWERS_DISABLE_TELEMETRY=1` (altrimenti carica un logo da un sito esterno).
- `find-polluter.sh` richiede `npm test`, che qui non c'è: darebbe un falso esito pulito.
- `setup-matt-pocock-skills` (la avvia il proprietario): l'etichetta `ready-for-agent` esiste già e `triage` non è inclusa. Scrivi in `AGENTS.md`.
- Niente emoji, anche dove il formato di una skill le prevede.

## Testi e verifiche

- Testi del progetto in italiano, con il trattino `-` e senza emoji. Il `README.md` esistente è in inglese e resta così.
- Dalla radice, su un Mac Apple Silicon: `./test.command` esegue i test ([`verify.yml`](.github/workflows/verify.yml) lo ripete a ogni PR), `./build.command` compila l'app.
