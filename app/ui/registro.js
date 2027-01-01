"use strict";

// La tabella di Consultazione (gli avvenimenti della notte), la colonna a fianco dei grafici
// con la legenda e le azioni sulle righe. Le righe arrivano in ordine da Rust.
(() => {
  const { invoke } = window.__TAURI__.core;
  const attese = window.avvenimenti.attese; // le rimozioni nei loro 5 secondi
  const $ = (id) => document.getElementById(id);
  // Il vuoto di un filtro di cui non si sa il numero.
  const UNKNOWN = {
    all: "Avvenimenti non disponibili.",
    rilevati: "Anomalie non disponibili.",
    tuoi: "Note non disponibili.",
    sospetto: "Avvenimenti non disponibili.",
    assente: "Avvenimenti non disponibili.",
    eliminati: "Anomalie eliminate non disponibili.",
  };
  const EMPTY = {
    all: "Non ci sono avvenimenti.",
    rilevati: "Nessuna anomalia in questa notte.",
    tuoi: "Nessuna nota in questa sessione.",
    sospetto: "Nessun tratto sospetto.",
    assente: "Nessun tratto assente.",
    eliminati: "Nessuna anomalia eliminata.",
  };

  // Come si dice una rimozione non riuscita, qui e in Registrazione. Il "Nota non salvata."
  // del motore, per una rimozione, porta fuori strada.
  const notRemoved = (error) => `La nota non è stata eliminata: ${String(error).replace(/^Nota non salvata\. /, "")}`;

  let detail = null;
  let last = null; // l'ultima sessione mostrata
  let data = null; // la risposta del motore
  let failed = ""; // l'ultima lettura o azione non riuscita
  let filter = "all";
  let removalError = ""; // l'ultima rimozione non riuscita: una rilettura non la cancella
  let lastFailure = ""; // la stessa, anche di una sessione non più a video
  let asked = 0;
  let busy = false;
  let drawn = null; // l'intervallo dei grafici disegnati, `{da_ms, a_ms}`
  let chartFailed = false;
  let editedIn = null; // l'elenco da cui è partito l'ultimo "Modifica"
  let chosen = null; // la voce scelta nella colonna, come `key`
  let marks = []; // i segni dei grafici disegnati: sospetto, assente e tuoi per la legenda
  let signal = "tutte"; // il filtro della colonna per tipo di anomalia

  // Il tipo vale solo con "Rilevati" scelto, ed è lo stesso filtro della colonna.
  const rows = () => {
    if (!data) return [];
    const found = window.vista.rowsOf(data.voci, filter);
    return filter === "rilevati" ? window.vista.ofSignal(found, signal) : found;
  };
  // Ciò che ritrova una riga dopo un nuovo disegno.
  // Senza proposta né annotazione (ZIP, sessione interrotta) vale il posto della riga.
  const key = (row) => {
    if (row.proposta) return `${row.proposta.segnale}-${row.proposta.inizio}`;
    return row.nota === null ? `riga-${data.voci.indexOf(row)}` : `nota-${row.nota}`;
  };
  // La tabella e la colonna hanno le stesse righe e le stesse azioni: `box` dice dove si è.
  const viewRows = () => (data && drawn ? window.vista.inView(data.voci, drawn.da_ms, drawn.a_ms) : []);
  // La voce scelta resta in colonna anche se il filtro la nasconderebbe.
  const filtered = (found) => {
    const kept = new Set(window.vista.ofSignal(found, signal));
    return found.filter((row) => kept.has(row) || key(row) === chosen);
  };
  const sideRows = () => filtered(viewRows());
  const inSide = (box) => box === $("colonna-righe");
  const listOf = (box) => (inSide(box) ? sideRows() : rows());
  const pendingKey = (id) => `notte:${detail.chiave}:${id}`;
  const rowButton = (row, action, box = $("voci-righe")) => box.querySelector(`[data-chiave="${key(row)}"] [data-azione="${action}"]`);
  // Dove va il focus quando in un elenco non resta una riga a cui darlo.
  const fallback = (box) =>
    inSide(box) ? $("colonna-titolo") : $("voci-filtri").querySelector(`[data-filtro="${filter}"]`);

  function message(id, content) {
    if ($(id).hidden !== !content) $(id).hidden = !content;
    if ($(id).textContent !== content) $(id).textContent = content;
  }

  const waits = (row) => row.nota !== null && attese.trascorso(pendingKey(row.nota)) !== null;
  const struck = (row) => row.categoria === "scartata" || waits(row);

  // I comandi di una riga, gli stessi in colonna e in tabella: `box` dice dove sta.
  function actions(row, box) {
    const of = `${row.voce} delle ${row.ora}`;
    if (row.nota !== null) {
      const waiting = attese.trascorso(pendingKey(row.nota));
      if (waiting !== null) {
        return [window.avvenimenti.ripristino(waiting, `Ripristina la nota delle ${row.ora}`, () => {
          if (attese.ripristina(pendingKey(row.nota))) rowButton(row, "modifica", box)?.focus();
        })];
      }
      const change = async () => {
        // La finestrella sta accanto alla voce sui grafici.
        if (inSide(box)) follow(row);
        // Con "Continua a scrivere" resta l'elenco di prima.
        if (await window.areaAnnotazioni.edit(row)) editedIn = box;
      };
      return [
        window.avvenimenti.tasto("modifica", "modifica", `Modifica nota delle ${row.ora}`, change),
        window.avvenimenti.tasto("elimina", "rimuovi", `Elimina la nota delle ${row.ora}`, () => remove(row, box)),
      ];
    }
    if (!row.proposta) return [];
    // Un rilevato si elimina e basta: per correggerlo si crea una nota.
    return row.categoria === "scartata"
      ? [window.avvenimenti.tasto("recupera", "undo", `Recupera l'anomalia ${of}`, () => decide(row, "undo", box))]
      : [window.avvenimenti.tasto("elimina", "discard", `Elimina l'anomalia ${of}`, () => decide(row, "discard", box))];
  }

  // Un clic su una riga fissa lì il punto, senza cambiare la durata.
  function pickRow(row) {
    choose(row);
    window.consultazione.goTo(row);
  }

  const line = (row) =>
    window.avvenimenti.rigaTabella({
      chiave: key(row),
      ora: row.ora,
      fine: row.fine,
      nome: row.voce,
      dettaglio: row.dettaglio,
      sbarrata: struck(row),
      comandi: actions(row, $("voci-righe")),
      scegli: () => pickRow(row),
    });

  // La voce scelta: la sua riga si evidenzia e la sua barretta si contorna.
  function choose(row) {
    const next = key(row);
    if (next === chosen) return;
    chosen = next;
    render();
    window.consultazione.drawCharts();
  }

  // La riga scelta viene in vista nell'elenco della colonna, senza muovere la pagina.
  function show(chiave) {
    const list = $("colonna-righe");
    const found = list.querySelector(`[data-chiave="${chiave}"]`)?.getBoundingClientRect();
    if (!found) return;
    const box = list.getBoundingClientRect();
    list.scrollTop += Math.min(0, found.top - box.top) || Math.max(0, found.bottom - box.bottom);
  }

  // Una riga della colonna: il testo della nota, o il tipo se il testo manca.
  const item = (row) =>
    window.avvenimenti.riga({
      chiave: key(row),
      ora: row.ora,
      tipo: row.voce,
      testo: row.famiglia === "tuoi" ? row.dettaglio : "",
      scelta: key(row) === chosen,
      sbarrata: struck(row),
      comandi: actions(row, $("colonna-righe")),
      scegli: () => {
        pickRow(row);
        show(key(row));
      },
    });

  // Su e giù, nella colonna o in tabella: la riga accanto diventa la scelta.
  const stepTo = (shown, chiave) => {
    const row = shown.find((other) => key(other) === chiave);
    if (row) pickRow(row);
    return row;
  };

  // Da una barretta sul grafico: la sua riga viene in vista.
  function chooseMark(row) {
    choose(row);
    show(key(row));
  }

  // Esc toglie il punto e la scelta.
  function unchoose() {
    if (chosen === null) return;
    chosen = null;
    render();
    window.consultazione.drawCharts();
  }

  // Dopo un'azione in colonna la scelta passa alla voce vicina, e con lei il cursore.
  function follow(row) {
    choose(row);
    window.consultazione.goTo(row);
  }

  // Di un file che non si legge non si sa quante siano le righe.
  const notesLost = () => Boolean(detail?.annotazioni_illeggibili);
  const interrupted = () => detail?.stato === "Interrotta";

  function summary() {
    // Nei 5 secondi la nota conta già tra gli eliminati, come nella colonna.
    if (data) return window.vista.summary(data, notesLost(), interrupted(), data.voci.filter(waits).length);
    return failed ? "Anomalie non disponibili." : "Cerco le anomalie...";
  }

  // Ciò che non si legge, o non è ancora disegnato, non è "nessuna".
  function sideEmpty(shown) {
    if (!data) return summary();
    if (!drawn) return chartFailed ? "Avvenimenti non disponibili." : "In caricamento";
    if (shown.length) return "";
    const unknown = notesLost() || data.da_decidere === null || data.incompleta;
    return unknown ? "Avvenimenti non disponibili." : "Nessuna anomalia o nota in questo intervallo.";
  }

  function renderSide() {
    const box = $("colonna-righe");
    // Le righe si ricreano: il focus resta sullo stesso pulsante, o almeno nella colonna.
    const focused = box.contains(document.activeElement) ? document.activeElement : null;
    const before = focused ? [...box.children].map((li) => li.dataset.chiave) : [];
    const shown = sideRows();
    menu.filtro(signal);
    message("colonna-vuota", sideEmpty(shown));
    // Con file persi il numero non si sa.
    const known = data && drawn && !notesLost() && data.da_decidere !== null && !data.incompleta;
    // Il conteggio è di tutto il tratto, qualunque sia il filtro.
    const gone = viewRows().filter(struck).length;
    menu.conta(known ? viewRows().length - gone : null, gone);
    // Le anomalie che il filtro nasconde vanno in export lo stesso.
    const hidden = viewRows().filter((row) => row.categoria !== "scartata" && !shown.includes(row)).length;
    menu.altre(hidden, true);
    box.replaceChildren(...shown.map(item));
    window.avvenimenti.giro(box, chosen);
    if (focused) refocus(focused, before, box);
  }

  const anomalies = () =>
    (data?.voci ?? []).filter((row) => row.famiglia === "rilevati" && row.categoria !== "scartata");

  // La legenda conta il tratto visibile: le anomalie dalle righe, il resto dai segni.
  function legend() {
    let counts = null;
    if (drawn) {
      const events = [
        ...anomalies().map((row) => ({ famiglia: "rilevati", da_ms: row.ms, a_ms: row.punto?.fine_ms ?? null })),
        // Un file perso ha un segno per ogni grafico che serviva: si conta una volta.
        ...new Map(marks.filter((mark) => mark.famiglia !== "rilevati")
          .map((mark) => [`${mark.famiglia} ${mark.da_ms} ${mark.testo}`, mark])).values(),
      ];
      counts = window.avvenimenti.conta(events, drawn.da_ms, drawn.a_ms);
      if (!data || data.da_decidere === null || data.incompleta) counts.rilevati = null;
      if (notesLost()) counts.tuoi = null;
      if (!data || data.eventi_persi) counts.sospetto = counts.assente = null;
    }
    for (const id of ["avv-legenda", "avv-legenda-riga"]) window.avvenimenti.legenda($(id), counts);
  }

  // I grafici sono stati ridisegnati. La colonna si rifà solo se l'intervallo è cambiato.
  function viewChanged(chart, failed = false) {
    marks = chart?.segni ?? [];
    const same = chart?.da_ms === drawn?.da_ms && chart?.a_ms === drawn?.a_ms && failed === chartFailed;
    if (same) return legend();
    drawn = chart ? { da_ms: chart.da_ms, a_ms: chart.a_ms } : null;
    chartFailed = failed;
    renderSide();
    legend();
  }

  // Un elenco si è ricreato: il focus che era lì torna sulla sua riga o, se non c'è più, su
  // quella vicina (la seguente, poi la precedente): stesso comando, altrimenti quello dell'ora.
  function refocus(focused, before, box) {
    const at = before.indexOf(focused.closest("[data-chiave]").dataset.chiave);
    const byKey = new Map([...box.children].map((row) => [row.dataset.chiave, row]));
    const near = [...before.slice(at), ...before.slice(0, at).reverse()].find((chiave) => byKey.has(chiave));
    const row = byKey.get(near);
    const action = (name) => name && row?.querySelector(`[data-azione="${name}"]`);
    const { azione } = focused.dataset;
    // "Ripristina" sta al posto di "Rimuovi".
    const same = azione === "ripristina" ? "rimuovi" : azione;
    // Succede anche da sé, allo scadere: la pagina resta dov'è l'utente.
    (action(azione) || action(same) || row?.querySelector(".voce-riga") || fallback(box)).focus({ preventScroll: true });
  }

  function render() {
    // Solo se il focus è nella tabella: a chi è altrove non si toglie.
    const body = $("voci-righe");
    const focused = body.contains(document.activeElement) ? document.activeElement : null;
    const before = focused ? [...body.children].map((tr) => tr.dataset.chiave) : [];
    message("voci-sommario", summary());
    // Anche in cima alla colonna: la tabella sta sotto i grafici.
    for (const id of ["voci-errore", "colonna-errore"]) message(id, removalError || failed || data?.errore || "");
    message("voci-bloccata", data?.sola_lettura ?? "");
    // Ciò che non si legge non è "nessuna anomalia".
    const some = data?.voci.some((row) => row.categoria === "anomalia");
    message("voci-incompleta", data?.incompleta
      ? `Una parte dei dati non si può leggere: ${some ? "possono mancare delle proposte." : "non si sa se ci sono anomalie."}`
      : "");
    const counts = data ? window.vista.counts(data, notesLost(), interrupted()) : null;
    for (const element of $("voci-filtri").children) {
      const name = element.dataset.filtro;
      const count = counts ? String(counts[name] ?? "non disponibile") : failed ? "non disponibile" : "-";
      element.querySelector("span").textContent = count;
      element.setAttribute("aria-pressed", String(name === filter));
    }
    $("voci-tipo").hidden = filter !== "rilevati";
    $("voci-tipo").value = signal;
    const { viste: shown, altre } = window.avvenimenti.taglia(rows());
    message("voci-altre", altre);
    let empty = "";
    if (counts && !shown.length) empty = counts[filter] === null ? UNKNOWN[filter] : EMPTY[filter];
    message("voci-vuoto", empty);
    $("voci-box").hidden = shown.length === 0;
    $("voci-righe").replaceChildren(...shown.map(line));
    window.avvenimenti.giro($("voci-righe"), chosen);
    renderSide();
    legend();
    if (focused) refocus(focused, before, body);
  }

  // L'ultima lettura chiesta.
  let loading = Promise.resolve();
  const refresh = () => (loading = read());

  // La tabella quando non c'è più una lettura in corso.
  async function settled() {
    for (let seen; seen !== loading; ) await (seen = loading);
    return data;
  }

  // Rilegge la tabella; vale l'ultima richiesta. Aprendo la sessione il motore segna il rumore.
  async function read() {
    const target = detail;
    const order = ++asked;
    try {
      const found = await invoke("session_log", { chiave: target.chiave });
      if (target !== detail || order !== asked) return;
      data = found;
      failed = "";
      window.consultazione.notesChanged(target, found.annotazioni);
    } catch (error) {
      if (target !== detail || order !== asked) return;
      failed = String(error);
    }
    render();
    // Le barrette delle anomalie.
    window.consultazione.drawCharts();
  }

  // Oltre la fine dei grafici la colonna sale fuori dalla finestra: si riportano a video la colonna
  // (col messaggio in cima) e poi il pulsante, che il messaggio può aver spinto oltre il fondo.
  // Scorrere il messaggio stesso, che è `sticky`, in WebKit si ferma prima.
  const revealError = (box, button) => {
    if (!inSide(box)) return;
    $("cons-fianco").scrollIntoView({ block: "nearest" });
    button?.scrollIntoView({ block: "nearest" });
  };

  // Senza domande: la riga resta barrata 5 secondi, poi la nota va via.
  async function remove(row, box) {
    const target = detail;
    const id = row.nota;
    // Se la finestrella la sta modificando, si chiude.
    if (!(await window.areaAnnotazioni.release(id)) || target !== detail) return;
    failed = removalError = "";
    attese.avvia(pendingKey(id), async () => {
      const notes = await invoke("remove_session_annotation", { chiave: target.chiave, id });
      window.consultazione.notesChanged(target, notes);
      window.areaAnnotazioni.removed(id);
      window.notaEliminata(target.nome, row.ora, notes);
      if (target === detail) await refresh();
    }, (error) => {
      lastFailure = notRemoved(error);
      if (target !== detail) return;
      removalError = lastFailure;
      render();
      revealError(box, rowButton(row, "rimuovi", box));
    });
    rowButton(row, "ripristina", box)?.focus();
  }

  // Le righe si rifanno quando un'attesa nasce o finisce.
  attese.ascolta(render);

  async function decide(row, action, box) {
    if (busy) return;
    busy = true;
    const target = detail;
    // Dalla tabella la riga scartata sparisce: il focus va all'anomalia che segue.
    const near = window.vista.nextProposal(listOf(box), row);
    try {
      const next = await invoke("decide_anomaly", {
        chiave: target.chiave,
        segnale: row.proposta.segnale,
        inizio: row.proposta.inizio,
        decisione: action,
      });
      window.consultazione.notesChanged(target, next.annotazioni);
      if (target !== detail) return;
      await refresh();
      // In colonna la riga resta al suo posto, con il comando opposto.
      const opposite = action === "undo" ? "discard" : "undo";
      const focus =
        rowButton(row, action, box) ?? (inSide(box) ? rowButton(row, opposite, box) : near && rowButton(near, "discard", box));
      (focus ?? fallback(box)).focus();
    } catch (error) {
      if (target !== detail) return;
      failed = String(error);
      render();
      const button = rowButton(row, action, box);
      button?.focus();
      revealError(box, button);
    } finally {
      busy = false;
    }
  }

  // Le barrette delle anomalie, le stesse su ogni grafico, qualunque sia il segnale d'origine.
  function points(chart) {
    return anomalies()
      .filter((row) => row.ms <= chart.a_ms && (row.punto?.fine_ms ?? row.ms) >= chart.da_ms)
      .map((row) => ({
        da_ms: row.ms,
        a_ms: row.punto?.fine_ms ?? null,
        // Dove va il cursore con un clic: il punto, tenuto nel tratto visibile.
        ms: Math.max(chart.da_ms, Math.min(chart.a_ms, row.punto?.ms ?? row.ms)),
        selected: key(row) === chosen,
        label: [row.voce, row.dettaglio].filter(Boolean).join(", "),
        choose: () => chooseMark(row),
      }));
  }

  // Le voci di tutta la notte per il navigatore, senza le scartate: l'istante di ognuna.
  const marked = () => window.vista.ofSignal(data?.voci ?? [], signal).filter((row) => row.categoria === "anomalia" || row.categoria === "annotazione");
  const instantOf = (row) => row.punto?.ms ?? row.ms;
  const instants = () => marked().map(instantOf);
  function chooseAt(ms) {
    const row = marked().find((other) => instantOf(other) === ms);
    if (row) chooseMark(row);
  }

  // Un'altra sessione, o nessuna: si rilegge.
  function session(next) {
    if (next === detail) return;
    detail = next;
    data = null;
    drawn = null;
    chartFailed = false;
    editedIn = null;
    chosen = null;
    failed = "";
    // Il filtro resta se torna la stessa sessione, dopo un'apertura non riuscita.
    if (next && next !== last) {
      last = next;
      filter = "all";
      signal = "tutte";
    }
    removalError = "";
    ++asked;
    $("cons-voci").hidden = !detail;
    render();
    if (detail) refresh();
  }

  // Ridà il focus alla riga dell'annotazione `id`; `false` se non è a video.
  function focusNote(id) {
    const note = { proposta: null, nota: id };
    // Chi ha modificato dalla colonna resta lì, anche con la tabella aperta.
    // Sotto 1000 px la colonna non è a video e non può prendere il focus.
    const found = inSide(editedIn) && $("cons-fianco").getClientRects().length
      ? rowButton(note, "modifica", editedIn)
      : $("cons-voci").open
        ? rowButton(note, "modifica")
        : null;
    found?.focus();
    return Boolean(found);
  }

  /* Il menu di destra, uguale in EMGPAP. */
  const menu = window.avvenimenti.menu($("cons-fianco"), {
    filtri: [["tutte", "Tutte"], ["hr", "Battito"], ["rr", "R-R"], ["rmssd", "HRV"]],
    classeErrore: "ap-errore",
    scegli: chooseSignal,
  });

  function chooseSignal(value) {
    signal = value;
    // Il filtro vale anche per la voce scelta: con il nuovo può non comparire.
    chosen = null;
    render();
    // Le barrette restano tutte; cambia il contorno, e "<" e ">" seguono il filtro.
    window.consultazione.drawCharts();
  }
  $("voci-tipo").addEventListener("change", () => chooseSignal($("voci-tipo").value));

  for (const element of $("voci-filtri").children) {
    element.addEventListener("click", () => {
      filter = element.dataset.filtro;
      render();
    });
  }
  $("cons-voci").hidden = true;
  // In WebKit premere il mouse su un pulsante toglie il focus: il secondo clic di un doppio
  // clic lo farebbe perdere, e con lui le frecce.
  $("colonna-righe").addEventListener("mousedown", (e) => e.detail > 1 && e.preventDefault());
  // Su e giù scorrono le righe senza cambiare l'intervallo, che cambierebbe l'elenco.
  window.avvenimenti.frecce($("colonna-righe"), (chiave) => {
    if (stepTo(sideRows(), chiave)) show(chiave);
  });
  window.avvenimenti.frecce($("voci-righe"), (chiave) => stepTo(rows(), chiave));

  const removalFailure = () => lastFailure;

  window.registro = { notRemoved, removalFailure, session, refresh, unchoose, viewChanged, points, instants, chooseAt, focusNote, settled };
})();
