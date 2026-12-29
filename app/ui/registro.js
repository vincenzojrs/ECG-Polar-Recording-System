"use strict";

// La tabella di Consultazione: eventi, annotazioni e anomalie della sessione aperta,
// con le azioni sulle righe. Le righe arrivano in ordine da Rust.
(() => {
  const { invoke } = window.__TAURI__.core;
  const $ = (id) => document.getElementById(id);
  // Il vuoto di un filtro di cui non si sa il numero.
  const UNKNOWN = {
    all: "Voci non disponibili.",
    evento: "Eventi non disponibili.",
    annotazione: "Annotazioni non disponibili.",
    anomalia: "Anomalie non disponibili.",
    scartata: "Anomalie scartate non disponibili.",
  };
  const EMPTY = {
    all: "Nessun evento registrato.",
    evento: "Nessun evento registrato.",
    annotazione: "Nessuna annotazione in questa sessione.",
    anomalia: "Nessuna anomalia in questa notte.",
    scartata: "Nessuna anomalia scartata.",
  };

  let detail = null;
  let last = null; // l'ultima sessione mostrata
  let data = null; // la risposta del motore
  let failed = ""; // l'ultima lettura o azione non riuscita
  let filter = "all";
  let removing = null; // l'annotazione in attesa di conferma
  let asked = 0;
  let busy = false;

  const rows = () => (data ? window.vista.rowsOf(data.voci, filter) : []);
  // Ciò che ritrova una riga dopo un nuovo disegno.
  const key = (row) => (row.proposta ? `${row.proposta.segnale}-${row.proposta.inizio}` : `nota-${row.nota}`);
  const rowButton = (row, action) => $("voci-righe").querySelector(`[data-chiave="${key(row)}"] [data-azione="${action}"]`);
  const filterButton = () => $("voci-filtri").querySelector(`[data-filtro="${filter}"]`);

  function message(id, content) {
    if ($(id).hidden !== !content) $(id).hidden = !content;
    if ($(id).textContent !== content) $(id).textContent = content;
  }

  function button(label, name, action, onClick) {
    const element = document.createElement("button");
    element.type = "button";
    element.textContent = label;
    if (name) element.setAttribute("aria-label", name);
    element.dataset.azione = action;
    element.addEventListener("click", onClick);
    return element;
  }

  function actions(row) {
    const of = `${row.voce} delle ${row.ora}`;
    if (row.nota !== null) {
      if (removing === row.nota) {
        return [
          button("Conferma rimozione", "", "conferma", (e) => {
            // Il secondo clic di un doppio clic su "Rimuovi" non conferma.
            if (e.detail <= 1) remove(row);
          }),
          button("Annulla", "", "annulla", () => ask(null, row)),
        ];
      }
      return [
        button("Modifica", `Modifica annotazione delle ${row.ora}`, "modifica", () => window.areaAnnotazioni.edit(row)),
        button("Rimuovi", `Rimuovi annotazione delle ${row.ora}`, "rimuovi", () => ask(row.nota, row)),
      ];
    }
    if (!row.proposta) return [];
    // Il secondo clic di un doppio clic non decide sulla riga che prende il posto.
    const choose = (action) => (e) => e.detail <= 1 && decide(row, action);
    if (row.origine === "Suggerita") {
      return [
        button("Conferma", `Conferma la proposta ${of}`, "confirm", choose("confirm")),
        button("Scarta", `Scarta la proposta ${of}`, "discard", choose("discard")),
      ];
    }
    return [button("Annulla decisione", `Annulla la decisione sulla proposta ${of}`, "undo", choose("undo"))];
  }

  function line(row) {
    const tr = document.createElement("tr");
    tr.dataset.chiave = key(row);
    const th = document.createElement("th");
    th.scope = "row";
    const time = button(row.ora, `Vai alle ${row.ora} nei grafici`, "vai", () => window.consultazione.goTo(row.ms));
    time.className = "ora";
    th.append(time);
    tr.append(th);
    for (const cell of [row.fine ?? "-", row.voce, row.dettaglio || "-", row.origine]) {
      tr.insertCell().textContent = cell;
    }
    const last = tr.insertCell();
    const found = actions(row);
    if (!found.length) {
      last.textContent = "-";
      return tr;
    }
    const box = document.createElement("div");
    box.className = "azioni";
    box.append(...found);
    last.append(box);
    return tr;
  }

  // Di un file che non si legge non si sa quante siano le righe.
  const notesLost = () => Boolean(detail?.annotazioni_illeggibili);
  const interrupted = () => detail?.stato === "Interrotta";

  function summary() {
    if (data) return window.vista.summary(data, notesLost(), interrupted());
    return failed ? "Anomalie non disponibili." : "Cerco le anomalie...";
  }

  function render() {
    message("voci-sommario", summary());
    message("voci-errore", failed || data?.errore || "");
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
    const shown = rows();
    let empty = "";
    if (counts && !shown.length) empty = counts[filter] === null ? UNKNOWN[filter] : EMPTY[filter];
    message("voci-vuoto", empty);
    $("voci-box").hidden = shown.length === 0;
    $("voci-righe").replaceChildren(...shown.map(line));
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
      removing = null;
      window.consultazione.notesChanged(target, found.annotazioni);
    } catch (error) {
      if (target !== detail || order !== asked) return;
      failed = String(error);
    }
    render();
    // I cerchi delle anomalie.
    window.consultazione.drawCharts();
  }

  // La riga chiede conferma; con `null` torna com'era.
  function ask(id, row) {
    removing = id;
    failed = "";
    render();
    rowButton(row, id === null ? "rimuovi" : "conferma")?.focus();
  }

  async function remove(row) {
    if (busy) return;
    busy = true;
    const target = detail;
    const list = rows();
    const at = list.indexOf(row);
    try {
      const notes = await invoke("remove_session_annotation", { chiave: target.chiave, id: row.nota });
      window.consultazione.notesChanged(target, notes);
      window.areaAnnotazioni.removed(row.nota);
      if (target !== detail) return;
      await refresh();
      // Il focus passa all'annotazione vicina, la successiva se c'è.
      const near = [...list.slice(at + 1), ...list.slice(0, Math.max(at, 0)).reverse()].find((other) => other.nota !== null);
      ((near && rowButton(near, "modifica")) ?? filterButton()).focus();
    } catch (error) {
      if (target !== detail) return;
      failed = String(error);
      render();
      rowButton(row, "conferma")?.focus();
    } finally {
      busy = false;
    }
  }

  async function decide(row, action) {
    if (busy) return;
    busy = true;
    const target = detail;
    // Dopo una decisione il focus va alla proposta da decidere che segue.
    const near = window.vista.nextProposal(rows(), row);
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
      const focus = action === "undo"
        ? rowButton(row, "confirm")
        : (near && rowButton(near, "confirm")) ?? rowButton(row, "undo");
      (focus ?? filterButton()).focus();
    } catch (error) {
      if (target !== detail) return;
      failed = String(error);
      render();
      rowButton(row, action)?.focus();
    } finally {
      busy = false;
    }
  }

  // Le proposte da cerchiare sul grafico `name`: vuote da decidere, piene se confermate.
  function points(name, chart) {
    // Quelle HRV sono calcolate sull'RMSSD degli R-R filtrati.
    if (name === "hrv" && !(chart.metric === "rmssd" && chart.filtrati)) return [];
    return (data?.voci ?? [])
      .filter((row) => row.categoria === "anomalia" && row.punto?.grafico === name)
      .filter((row) => row.punto.ms >= chart.da_ms && row.punto.ms <= chart.a_ms)
      .map((row) => ({ ms: row.punto.ms, value: row.punto.valore, full: row.origine === "Confermata" }));
  }

  // Un'altra sessione, o nessuna: si rilegge.
  function session(next) {
    if (next === detail) return;
    detail = next;
    data = null;
    failed = "";
    // Il filtro resta se torna la stessa sessione, dopo un'apertura non riuscita.
    if (next && next !== last) {
      last = next;
      filter = "all";
    }
    removing = null;
    ++asked;
    $("cons-voci").hidden = !detail;
    render();
    if (detail) refresh();
  }

  // Ridà il focus alla riga dell'annotazione `id`; `false` se non è a video.
  function focusNote(id) {
    const found = $("cons-voci").open ? rowButton({ proposta: null, nota: id }, "modifica") : null;
    found?.focus();
    return Boolean(found);
  }

  for (const element of $("voci-filtri").children) {
    element.addEventListener("click", () => {
      filter = element.dataset.filtro;
      removing = null;
      render();
    });
  }
  $("cons-voci").hidden = true;

  window.registro = { session, refresh, points, focusNote, settled };
})();
