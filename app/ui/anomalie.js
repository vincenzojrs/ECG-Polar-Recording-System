"use strict";

// Lo strumento Anomalie di Postprocessing: proposte, decisioni e rumore della sessione aperta.
(() => {
  const { invoke } = window.__TAURI__.core;
  const $ = (id) => document.getElementById(id);
  // Il grafico di ogni segnale, tra quelli che `paint` sa disegnare.
  const GRAPHS = { hr: "battito", rr: "rr", rmssd: "hrv" };
  const TITLES = { hr: "Battito (bpm)", rr: "R-R filtrati, candidati (ms)", rmssd: "HRV - RMSSD (ms)" };

  let detail = null;
  let data = null; // la risposta del motore: proposte, scartate, rumore
  let failed = ""; // perché le anomalie non si leggono
  let chart = null;
  let chartFailed = false;
  let asked = 0;
  let askedChart = 0;
  let busy = false;

  const active = () => !$("area-postprocessing").hidden && !$("anom-vista").hidden;
  const key = (row) => `${row.segnale}-${row.inizio}`;

  function message(id, content) {
    $(id).hidden = !content;
    $(id).textContent = content;
  }

  // Un valore che non si sa si scrive, non si mostra come zero.
  function count(id, content) {
    $(id).className = content === null ? "soft" : "big";
    $(id).textContent = content === null ? "non disponibile" : String(content);
  }

  function cells(head, rest) {
    const tr = document.createElement("tr");
    const th = document.createElement("th");
    th.scope = "row";
    th.textContent = head;
    tr.append(th);
    for (const cell of rest) tr.insertCell().textContent = cell;
    return tr;
  }

  function button(row, action, label, verb) {
    const element = document.createElement("button");
    element.type = "button";
    element.textContent = label;
    element.dataset.azione = action;
    element.setAttribute("aria-label", `${verb} ${row.nome} delle ${row.ora}`);
    element.addEventListener("click", (e) => {
      // Il secondo clic di un doppio clic non decide sulla riga che prende il posto.
      if (e.detail <= 1) decide(row, action);
    });
    return element;
  }

  function proposal(row) {
    const tr = cells(row.ora, [row.nome, row.valore ?? "non disponibile", row.mediana ?? "non disponibile", row.stato]);
    tr.dataset.chiave = key(row);
    const last = tr.insertCell();
    if (data.sola_lettura) {
      last.textContent = "-";
      return tr;
    }
    const box = document.createElement("div");
    box.className = "azioni";
    if (row.stato === "Da decidere") {
      box.append(
        button(row, "confirm", "Conferma", "Conferma la proposta"),
        button(row, "discard", "Scarta", "Scarta la proposta"),
      );
    } else {
      box.append(button(row, "undo", "Annulla", "Annulla la decisione sulla proposta"));
    }
    last.append(box);
    return tr;
  }

  function render() {
    const list = data?.proposte ?? [];
    const gone = data?.scartate ?? [];
    const noise = data?.rumore ?? [];
    count("anom-da-decidere", data ? data.da_decidere : null);
    count("anom-confermate", data ? data.confermate : null);
    count("anom-tratti", data ? data.tratti_rumore : null);
    $("anom-totale-box").hidden = !data?.rumore_totale;
    $("anom-totale").textContent = data?.rumore_totale ?? "";
    message("anom-bloccata", data?.sola_lettura ?? "");
    message("anom-errore", failed || data?.errore || "");
    // Ciò che non si legge non è "nessuna anomalia".
    const empty = !data
      ? failed ? "Anomalie non disponibili." : "Cerco le anomalie..."
      : data.incompleta
        ? `Una parte dei dati non si può leggere: ${list.length ? "possono mancare delle proposte." : "non si sa se ci sono anomalie."}`
        : list.length ? "" : gone.length ? "Nessuna proposta in elenco: le scartate sono qui sotto." : "Nessuna anomalia in questa notte.";
    message("anom-vuoto", empty);
    $("anom-tabella").hidden = list.length === 0;
    $("anom-righe").replaceChildren(...list.map(proposal));
    $("anom-scartate").hidden = gone.length === 0;
    $("anom-righe-scartate").replaceChildren(...gone.map(proposal));
    const unknown = data?.tratti_rumore === null;
    message("anom-rumore-vuoto", !data ? "" : unknown ? "Eventi illeggibili: il rumore non è noto per intero." : noise.length ? "" : "Nessun tratto di rumore segnato.");
    $("anom-rumore").hidden = noise.length === 0;
    $("anom-righe-rumore").replaceChildren(...noise.map((row) => cells(row.inizio, [row.fine, row.durata, row.origine])));
    // In sola lettura il rumore si vede ma non viene scritto.
    $("anom-rumore-nota").hidden = Boolean(data?.sola_lettura || data?.errore);
    draw();
  }

  function draw() {
    const signal = $("anom-segnale").value;
    $("anom-titolo-grafico").textContent = TITLES[signal];
    const shown = chart?.segnale === signal ? chart : null;
    const points = (data?.proposte ?? [])
      .filter((row) => row.segnale === signal && row.punto)
      .map((row) => ({ ms: row.punto[0], value: row.punto[1], full: row.stato !== "Da decidere" }));
    window.consultazione.paint($("anom-grafico"), $("anom-stato-grafico"), GRAPHS[signal], shown, {
      failed: chartFailed,
      fuso: detail?.fuso,
      points,
      meanName: "mediana mobile",
    });
  }

  // La risposta vale per la sessione a cui è stata chiesta, anche se non è più a video.
  function apply(target, order, next) {
    if (JSON.stringify(target.annotazioni) !== JSON.stringify(next.annotazioni)) {
      target.annotazioni = next.annotazioni;
      window.consultazione.notesChanged(target);
      window.areaAnnotazioni.notesChanged(target);
      if (target === detail) window.areaPost.notesChanged();
    }
    if (target !== detail || order !== asked) return false;
    data = next;
    failed = "";
    render();
    return true;
  }

  async function load() {
    const target = detail;
    const order = ++asked;
    try {
      apply(target, order, await invoke("session_anomalies", { chiave: target.chiave }));
    } catch (error) {
      if (target !== detail || order !== asked) return;
      data = null;
      failed = String(error);
      render();
    }
  }

  async function loadChart() {
    const signal = $("anom-segnale").value;
    const order = ++askedChart;
    const columns = window.consultazione.columns($("anom-grafico"));
    try {
      const found = await invoke("session_anomaly_chart", { segnale: signal, colonne: columns > 0 ? columns : 800 });
      if (order !== askedChart) return;
      chart = { ...found, metric: "rmssd", segnale: signal };
      chartFailed = false;
      message("anom-errore-grafico", "");
    } catch (error) {
      if (order !== askedChart) return;
      chart = null;
      chartFailed = true;
      message("anom-errore-grafico", String(error));
    }
    draw();
  }

  const rowButton = (row, action) =>
    $("area-postprocessing").querySelector(`#anom-vista [data-chiave="${key(row)}"] [data-azione="${action}"]`);

  async function decide(row, action) {
    if (busy) return;
    busy = true;
    const target = detail;
    const order = ++asked;
    // Dopo una decisione il focus va alla proposta da decidere che segue.
    const at = data.proposte.findIndex((other) => key(other) === key(row));
    const waiting = (other) => other.stato === "Da decidere";
    const near = data.proposte.slice(at + 1).find(waiting) ?? data.proposte.slice(0, Math.max(at, 0)).reverse().find(waiting);
    try {
      const next = await invoke("decide_anomaly", {
        chiave: target.chiave,
        segnale: row.segnale,
        inizio: row.inizio,
        decisione: action,
      });
      if (!apply(target, order, next)) return;
      const focus = action === "undo"
        ? rowButton(row, "confirm")
        : (near && rowButton(near, "confirm")) ?? rowButton(row, "undo");
      (focus ?? $("anom-titolo-proposte")).focus();
    } catch (error) {
      if (target === detail) message("anom-errore", String(error));
    } finally {
      busy = false;
    }
  }

  // Un'altra sessione, o nessuna: si riparte.
  function session(next) {
    detail = next;
    data = null;
    chart = null;
    failed = "";
    chartFailed = false;
    ++asked;
    ++askedChart;
    message("anom-errore-grafico", "");
    render();
  }

  // Aprire lo strumento segna il rumore: solo a video.
  function show() {
    if (!detail || !active()) return;
    render();
    load();
    if (chart) draw();
    else loadChart();
  }

  $("anom-segnale").addEventListener("change", () => {
    draw();
    loadChart();
  });

  // Nuovo disegno quando cambia la larghezza (anche al ritorno sull'area) o il tema.
  let drawnWidth = 0;
  new ResizeObserver(([entry]) => {
    const width = entry.contentRect.width;
    if (width && width !== drawnWidth) draw();
    drawnWidth = width;
  }).observe($("anom-vista"));
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => detail && draw());

  window.areaAnomalie = { session, show };
})();
