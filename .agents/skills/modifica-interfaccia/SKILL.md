---
name: modifica-interfaccia
description: Comune o locale - decide se una modifica all'interfaccia va nel design system comune a Sleep Guardian, PolarPAP ed EMGPAP o solo in un'app, e la porta dove serve. Usala prima di toccare ciò che si vede o si usa in una delle tre app - aspetto, disposizione, testi a schermo, gesti e tasti, comportamento di un comando - anche per correggere un difetto o per un pezzo nuovo.
---

# Modifica all'interfaccia: comune o locale

Le tre app hanno un solo design system. L'**originale** sta in Sleep Guardian; PolarPAP ed EMGPAP ne tengono **copie** identiche. Ogni modifica riceve un **verdetto** prima del codice: **comune** (si cambia l'originale e si propaga), **locale** (si cambia una sola app), **eccezione** (una sola app diversa dalla regola, per scelta del proprietario) o **dubbia** (decide il proprietario).

| App | Repository `vincenzojrs/` | File locali |
|---|---|---|
| Sleep Guardian | `SleepGuardian` | `app/`, tranne gli originali |
| PolarPAP | `ECG-Polar-Recording-System` | `app/ui/`, tranne le copie elencate in `app/ui-tests/design.json`; i testi a schermo stanno anche in `app/src-tauri/src/` |
| EMGPAP | `EMG-Cleaning-System` | come PolarPAP |

Gli originali sono quelli elencati in `ORIGINALI` di `tools/design.js`. Attenzione: in Sleep Guardian `app/tokens.css` e `app/componenti.css` sono originali, anche se sembrano file dell'app. Lo stile locale lì è `app/style.css`.

## 1. Preparare

1. Trova le tre repository: sono cartelle sorelle, con il nome della tabella. Da un worktree la cartella principale è `dirname "$(git rev-parse --path-format=absolute --git-common-dir)"`, e le sorelle le stanno accanto. Controlla nome e remoto: una copia della v1 può avere lo stesso remoto. Se ne manca una, chiedi dove sta; senza, fermati al verdetto e dillo.
2. `git fetch` in tutte e tre. Leggi da `origin/main` (`git show`, `git grep`): le cartelle aperte possono essere su un altro ramo.
3. Leggi in Sleep Guardian `docs/design/README.md`, la pagina dell'app (`sleepguardian.md`, `polarpap.md` o `emgpap.md`) e, in `componenti.md`, le voci dei pezzi coinvolti.

Fatto quando sai dire, per ogni pezzo nominato nella richiesta, in quale file sta in ognuna delle tre app, o che lì non c'è. Cerca anche con altri nomi: lo stesso pezzo può chiamarsi `.cursore` in un'app e `.cursor` in un'altra.

## 2. Dare il verdetto

Dividi una richiesta mista e dai un verdetto a ogni parte. Vale la prima riga che corrisponde.

| Caso | Verdetto |
|---|---|
| Non si capisce quale pezzo, e la risposta cambia dove va la modifica | **Dubbia** |
| Il proprietario vuole diversa una sola app, su un pezzo o una regola comune, e la differenza non dipende dai dati | **Eccezione** |
| Dipende dai dati di quell'app, o riguarda una sua schermata o un contenuto scritto nella sua pagina, e le regole comuni restano come sono | **Locale** |
| Cambia un originale o una regola di `docs/design/README.md`: valori, parole, gesti e tasti, eliminazione, disposizione della notte, accessibilità | **Comune** |
| Il pezzo è locale ma un'altra app ne ha uno uguale o equivalente, o ora serve anche a lei | **Comune**: si promuove nell'originale |
| Pezzo nuovo che serve a una sola app | **Locale**, fatto con i token e le classi comuni |
| Nessuna delle righe sopra | **Dubbia** |

Il verdetto dice dove va la modifica, non che aspetto avrà. Se il posto è chiaro ma il risultato no (ammette più letture, c'è già, contraddice una definizione), dai il verdetto e poi fai la domanda. Una misura vaga come "un po'" non è un dubbio: proponi tu il valore.

Nominare un'app non basta per l'eccezione: "in PolarPAP i pulsanti sono piccoli" dice dove il proprietario l'ha visto, "solo in PolarPAP" o "in PolarPAP non deve" dice che la vuole diversa. Un difetto trovato in una copia è un difetto dell'originale: comune.

Scrivi il verdetto prima di qualsiasi modifica:

> Comune / Locale / Dubbia / Eccezione: [motivo in una frase]. Tocca: [file e app; se dubbia, le ipotesi e il verdetto di ciascuna].

Poi:

- **Locale**: passo 3, senza aspettare l'ok se il risultato è chiaro.
- **Comune**: passo 4. Serve l'ok del proprietario al piano.
- **Dubbia**: esponi le alternative, il tuo consiglio, e aspetta.
- **Eccezione**: avvisa una volta che le app si allontanano, di' quali oggi seguono la regola e proponi la versione comune. Se il proprietario conferma, è una modifica locale: passo 3, e l'eccezione con il suo motivo va nella pagina dell'app. Se richiede qualcosa che gli originali non permettono, per esempio un altro colore o un altro tasto, dillo nell'avviso: l'aggiunta all'originale è una modifica comune, e serve l'ok anche per quella.

## 3. Locale

Cambia solo i file locali dell'app e segui il ciclo PR del suo `AGENTS.md`. Se `docs/design/` descrive ciò che cambi (la pagina dell'app, ma anche `componenti.md` o `notte.html`), aggiornalo: sta in Sleep Guardian, quindi serve anche lì una PR, collegata alla stessa issue dell'app.

Fatto quando i test dell'app passano, compreso `design.test.js` se l'app tiene copie.

## 4. Comune

1. **Piano.** Di' cosa cambia in ciascuna delle tre app e quali copie sono già indietro: i commit sugli originali dopo `origine` di `design.json` arriveranno con questa copia. Sleep Guardian usa già `tokens.css` e `componenti.css`, ma ha versioni proprie dei pezzi di `docs/design/comuni/`: se c'è l'equivalente si adegua nella stessa PR; se è un lavoro grande o richiede una scelta, proponi una issue. Aspetta l'ok.
2. **Issue.** Una sola, in Sleep Guardian, per tutte le PR.
3. **Originale.** In un worktree di Sleep Guardian da `origin/main`: test, modifica, regole in `docs/design/`, esempio nel catalogo. Un pezzo promosso va accanto a quelli simili: in `app/componenti.css` se lo usa anche Sleep Guardian, in `docs/design/comuni/ui/` se serve solo ai grafici di PolarPAP ed EMGPAP. Commit: la copia parte solo da originali salvati.
4. **Anteprima.** Apri tu nel browser la pagina con la modifica già fatta: `docs/design/notte.html?app=polarpap` e `?app=emgpap` per la notte, `docs/design/catalogo.html` per gli altri pezzi. Prima controlla che la pagina usi davvero il pezzo cambiato: alcuni li disegna per conto suo, e mostrerebbe l'aspetto vecchio. In quel caso adegua la pagina nella stessa PR. Servila dalla radice del worktree con un server locale. Aspetta l'ok sull'aspetto.
5. **Revisione** indipendente e completa dell'originale, prima di copiare: così un rilievo non obbliga a ricopiare nelle app.
6. **Copie.** In un worktree da `origin/main` di ogni app: `node tools/design.js copia <worktree dell'app>/app/ui`, lanciato dal worktree di Sleep Guardian. Togli dallo `style.css` dell'app ciò che è diventato comune, e cerca nel resto della repository, README compresi, la parola o il valore cambiato. `confronta` non deve trovare differenze e i test dell'app devono passare. Se la PR contiene solo copie, questo basta; se tocca altro codice dell'app, revisione completa anche lì.
7. **PR collegate.** Una per repository. Ognuna cita la issue (`vincenzojrs/SleepGuardian#n`, senza `Closes`), le altre PR e l'ordine di merge: prima Sleep Guardian, poi le app. Se l'originale cambia ancora, ricopia in tutte e due.

Fatto quando ogni app è a posto: ha la sua PR, oppure hai scritto perché non le serve. I merge sono del proprietario; la issue si chiude quando tutte le PR sono unite.

`copia` si ferma se una copia è stata modificata nell'app. Porta quella modifica nell'originale; `--sovrascrivi` la perde, quindi solo con l'ok del proprietario.
