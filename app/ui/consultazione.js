"use strict";

(() => {
  const { invoke } = window.__TAURI__.core;
  const $ = (id) => document.getElementById(id);

  const SUPERSEDED = "Richiesta superata da un comando successivo.";
  const COPY_FAILED = "Sessione salvata, copia con scarto non riuscita";
  const METRIC_LABELS = {
    rmssd: "HRV - RMSSD (ms)",
    sdrr: "HRV - SDRR (ms)",
    mean_rr: "HRV - R-R medio (ms)",
    pnn50: "HRV - pNN50 (%)",
  };
  const WARN_TITLES = new Set([
    "File illeggibile",
    "Sessione interrotta",
    "Chiusa per errore di scrittura",
  ]);

  let listing = null;
  let listingLoaded = false;
  // La sessione aperta (o in caricamento) e la schermata dell'elenco sono cose distinte.
  let sessionState = null; // null | { loading: true, hint } | { loading: false, detail, chart }
  let viewingList = false;
  // La sessione che tiene il motore: dopo un'apertura fallita si torna a questa.
  let stored = { seq: 0, state: null };
  let hrvMetric = "rmssd";
  let hrvFiltered = true;
  let hrvTableVisible = true;
  // Margini del disegno, uguali nei quattro grafici: così la scala dei tempi coincide.
  const CHARTS = ["battito", "rr", "hrv", "ecg"];
  const LEFT = 48;
  const RIGHT = 30;
  const PLOT = 130;
  const AXIS = 22;
  const LINE = 16;
  let selection = null;
  let listSeq = 0;
  let openSeq = 0;
  let chartSeq = 0;
  let choosing = false;
  // Un elenco chiesto durante la scelta si rilegge alla fine.
  let refreshLater = false;
  // Dall'ultimo aggiornamento della registrazione.
  let registration = null;
  let recordingKey;
  let liveCell = null;

  function text(el, value) {
    if (el.textContent !== value) el.textContent = value;
  }

  // Riscrivere lo stesso valore sarebbe comunque una modifica della pagina.
  function hide(el, hidden) {
    if (el.hidden !== hidden) el.hidden = hidden;
  }

  function clearError() {
    $("cons-errore").hidden = true;
    text($("cons-errore"), "");
  }

  function showError(err) {
    const msg = String(err);
    if (!msg || msg === SUPERSEDED) return;
    $("cons-errore").hidden = false;
    text($("cons-errore"), msg);
  }

  const fromZip = (detail) =>
    detail.titolo === "Aperta da archivio ZIP" ||
    detail.altri.some((a) => a.titolo === "Aperta da archivio ZIP");

  const sessionStatusLabel = (detail) => (fromZip(detail) ? `${detail.stato}, da ZIP` : detail.stato);

  function formatSessionTime(ms, fuso) {
    const utcMatch = /^UTC([+-])(\d{2}):(\d{2})$/.exec(fuso || "");
    if (utcMatch) {
      const sign = utcMatch[1] === "-" ? -1 : 1;
      const offsetMs = sign * (Number(utcMatch[2]) * 3600 + Number(utcMatch[3]) * 60) * 1000;
      const d = new Date(ms + offsetMs);
      const hh = String(d.getUTCHours()).padStart(2, "0");
      const mm = String(d.getUTCMinutes()).padStart(2, "0");
      const ss = String(d.getUTCSeconds()).padStart(2, "0");
      return `${hh}:${mm}:${ss}`;
    }
    try {
      const out = new Intl.DateTimeFormat("en-GB", {
        timeZone: fuso,
        hour: "2-digit",
        minute: "2-digit",
        second: "2-digit",
        hourCycle: "h23",
      }).format(new Date(ms));
      return out.startsWith("24:") ? `00:${out.slice(3)}` : out;
    } catch {
      return new Date(ms).toLocaleTimeString("it-IT", { hour12: false });
    }
  }

  function renderSidebar() {
    // Le aree Postprocessing e Shift lavorano sulla stessa sessione.
    window.areaPost?.session(sessionState);
    window.areaShift?.session(sessionState);
    if (!sessionState) {
      $("sessione-nessuna").hidden = false;
      $("sessione-info").hidden = true;
      return;
    }
    $("sessione-nessuna").hidden = true;
    $("sessione-info").hidden = false;
    if (sessionState.loading) {
      const h = sessionState.hint;
      const label = h?.data ?? h?.nome ?? "";
      $("sessione-data").hidden = !label;
      text($("sessione-data"), label);
      $("sessione-inizio").hidden = !h?.inizio;
      text($("sessione-inizio"), h?.inizio ? `Inizio ${h.inizio}` : "");
      text($("sessione-stato"), "Caricamento...");
      return;
    }
    const d = sessionState.detail;
    $("sessione-data").hidden = false;
    $("sessione-inizio").hidden = false;
    text($("sessione-data"), d.data);
    text($("sessione-inizio"), `Inizio ${d.inizio}`);
    text($("sessione-stato"), sessionStatusLabel(d));
  }

  const isActive = () => !$("area-consultazione").hidden;
  const showingList = () => sessionState === null || viewingList;
  const liveDuration = () =>
    registration?.attiva && registration.durata !== null ? duration(registration.durata) : null;
  const liveText = () => (liveDuration() ? `${liveDuration()}, in corso` : "in corso");

  function showArea(name) {
    for (const area of ["registrazione", "consultazione", "postprocessing", "shift"]) {
      $(`area-${area}`).hidden = area !== name;
      if (area === name) $(`nav-${area}`).setAttribute("aria-current", "page");
      else $(`nav-${area}`).removeAttribute("aria-current");
    }
    window.scrollTo(0, 0);
  }

  function updateVisibility() {
    const inSession = !showingList();
    $("cons-viste").hidden = !inSession;
    $("cons-dettaglio").hidden = !inSession;
    $("cons-nessuna").hidden = inSession || !listingLoaded || listing !== null;
    $("cons-elenco-vuoto").hidden = inSession || !listingLoaded || !listing || listing.sessioni.length > 0;
    $("cons-elenco").hidden = inSession || !listingLoaded || !listing || listing.sessioni.length === 0;
  }

  function renderListing() {
    updateVisibility();
    if (!listingLoaded) return;
    if (!listing) return;
    if (listing.sessioni.length === 0) {
      text(
        $("cons-vuoto-testo"),
        `Cartella: ${listing.cartella}. Scegli un'altra cartella o un archivio ZIP.`,
      );
      return;
    }

    const n = listing.sessioni.length;
    text($("cons-conteggio"), n === 1 ? "1 sessione" : `${n} sessioni`);
    const first = listing.sessioni[0];
    const lastText = first.data
      ? first.inizio
        ? `Ultima: ${first.data}, ${first.inizio}`
        : `Ultima: ${first.data}`
      : `Ultima: ${first.nome}`;
    text($("cons-ultima"), lastText);
    text($("cons-elenco-cartella"), listing.cartella);

    // Le righe si ricreano: il focus resta sulla stessa sessione.
    const focused = $("cons-righe").contains(document.activeElement)
      ? document.activeElement.dataset.nome
      : null;
    liveCell = null;
    const rows = listing.sessioni.map((riga) => {
      const tr = document.createElement("tr");

      const th = document.createElement("th");
      th.scope = "row";
      const main = document.createElement("strong");
      main.className = riga.data ? "riga-data" : "riga-data path";
      main.textContent = riga.data ?? riga.nome;
      th.append(main);
      if (riga.data && riga.inizio) {
        th.append(`Inizio ${riga.inizio}`);
      }
      tr.append(th);

      const durationCell = tr.insertCell();
      if (riga.stato === "In registrazione") {
        liveCell = durationCell;
        durationCell.textContent = liveText();
      } else {
        durationCell.textContent = riga.durata ?? "non disponibile";
      }
      tr.insertCell().textContent = riga.stato;
      tr.insertCell().textContent = riga.note.length ? riga.note.join(", ") : "-";

      const actionCell = tr.insertCell();
      const btn = document.createElement("button");
      btn.type = "button";
      btn.textContent = "Apri";
      btn.disabled = !riga.apribile;
      btn.dataset.nome = riga.nome;
      // Con l'ora: nello stesso giorno le sessioni possono essere più d'una.
      const when = riga.inizio ? `${riga.data}, inizio ${riga.inizio}` : riga.data;
      btn.setAttribute(
        "aria-label",
        riga.data ? `Apri la sessione del ${when}` : `Apri la sessione ${riga.nome}`,
      );
      btn.addEventListener("click", () => openSession(riga));
      actionCell.append(btn);
      return tr;
    });
    $("cons-righe").replaceChildren(...rows);
    if (focused) {
      [...$("cons-righe").querySelectorAll("button")].find((b) => b.dataset.nome === focused)?.focus();
    }
  }

  function focusCurrentRoot() {
    if (!isActive()) return;
    if (!showingList()) {
      $("cons-titolo").focus();
    } else if (!listingLoaded) {
      $("cons-titolo-pagina").focus();
    } else if (!listing) {
      $("cons-apri-cartella-nessuna").focus();
    } else if (listing.sessioni.length === 0) {
      $("cons-apri-cartella-vuota").focus();
    } else {
      $("cons-elenco-titolo").focus();
    }
  }

  function setActiveView(view) {
    const isCharts = view === "grafici";
    $("vista-grafici").setAttribute("aria-pressed", String(isCharts));
    $("vista-eventi").setAttribute("aria-pressed", String(!isCharts));
    $("cons-vista-grafici").hidden = !isCharts;
    $("cons-vista-eventi").hidden = isCharts;
  }

  function renderHrvTable(chart) {
    const card = $("cons-hrv-scheda");
    if (!chart) {
      card.hidden = true;
      return;
    }
    card.hidden = false;
    text($("cons-col-rr-nota"), chart.nota_rr_medio);
    text($("cons-hrv-nota"), chart.nota_hrv);

    const hasRows = chart.finestre.length > 0;
    $("cons-hrv-scroll").hidden = !hasRows;
    $("cons-hrv-vuoto").hidden = hasRows;

    const val = (v) => (v === null || v === undefined ? "non disponibile" : String(v));
    const rows = chart.finestre.map((w) => {
      const tr = document.createElement("tr");
      const th = document.createElement("th");
      th.scope = "row";
      th.textContent = w.ora;
      tr.append(th);
      for (const cell of [
        val(w.rr_medio),
        val(w.sdrr),
        val(w.rmssd),
        val(w.pnn50),
        val(w.copertura),
        String(w.segnalati),
        w.valori,
      ]) {
        tr.insertCell().textContent = cell;
      }
      return tr;
    });
    $("cons-hrv-righe").replaceChildren(...rows);
  }

  const loaded = () => (sessionState && !sessionState.loading ? sessionState : null);
  const chartCanvas = (name) => $(`cons-grafico-${name}`);
  // Larghezza in pixel della parte disegnata: Rust riduce le curve a queste colonne.
  // Con i grafici nascosti la larghezza è 0: vale l'ultima vista, o 800 colonne.
  let lastColumns = 800;
  function columns() {
    const width = Math.round(chartCanvas("battito").clientWidth - LEFT - RIGHT);
    if (width > 0) lastColumns = width;
    return lastColumns;
  }

  function placeholder(canvas, status, message) {
    status.hidden = false;
    text(status, message);
    canvas.style.height = "";
    canvas.setAttribute("aria-label", message);
  }

  function drawChart(name) {
    const state = loaded();
    paint(chartCanvas(name), $(`cons-stato-${name}`), name, state?.chart, {
      failed: state?.failed,
      fuso: state?.detail.fuso,
      selection,
      note: name === "ecg" && state?.chart
        ? $(state.chart.ecg_originale ? "cons-ecg-originale" : "cons-ecg-ridotta").textContent
        : "",
    });
  }

  // Il grafico `name` di `chart`; con una media, l'originale resta sottile sotto di lei.
  // `points` sono le proposte di anomalia, cerchi vuoti o pieni; `meanName` dice che
  // cos'è la linea spessa.
  function paint(canvas, status, name, chart, options) {
    const { failed, fuso, selection = null, note = "", points = [], meanName = "media mobile" } = options;
    if (!chart) return placeholder(canvas, status, failed ? "Non disponibile" : "Caricamento...");
    const curve = chart[name];
    const mean = chart.media?.[name];
    const marks = chart.segni.filter((m) => m.grafico === null || m.grafico === name);
    if (curve.tratti.length === 0) {
      const lost = marks.filter((m) => m.tipo === "non_disponibile").map((m) => m.testo);
      return placeholder(canvas, status, ["Nessun dato", ...lost].join(". "));
    }
    status.hidden = true;
    const width = canvas.clientWidth;
    // Nascosto: si ridisegna quando torna visibile.
    if (!width) return;

    // I colori vengono dal foglio di stile a ogni disegno, così seguono il tema.
    const css = getComputedStyle(canvas);
    const color = (token) => css.getPropertyValue(token).trim();
    const g = canvas.getContext("2d");
    const font = `13px ${css.fontFamily}`;
    g.font = font;
    const plotWidth = width - LEFT - RIGHT;
    const x = (ms) => LEFT + ((ms - chart.da_ms) / (chart.a_ms - chart.da_ms)) * plotWidth;
    const inside = (ms) => Math.max(LEFT, Math.min(LEFT + plotWidth, x(ms)));

    // Ogni scritta nella prima riga in cui non ne copre un'altra.
    // Una scritta che ne coprirebbe una uguale non si ripete: il segno resta disegnato.
    const ends = [];
    const written_to = new Map();
    const labels = [...marks]
      .sort((a, b) => a.da_ms - b.da_ms)
      .flatMap((mark) => {
        // Una nota lunghissima si taglia prima di misurarla.
        let label = mark.testo.slice(0, 200);
        if (g.measureText(label).width > width - 4) {
          while (label && g.measureText(`${label}...`).width > width - 4) label = label.slice(0, -1);
          label += "...";
        }
        const size = g.measureText(label).width;
        const left = Math.max(0, Math.min(inside(mark.da_ms), width - size - 2));
        if (written_to.get(label) + 8 > left) return [];
        written_to.set(label, left + size);
        let row = ends.findIndex((end) => end + 8 <= left);
        if (row < 0) row = ends.push(0) - 1;
        ends[row] = left + size;
        return { label, left, row, type: mark.tipo };
      });
    const top = ends.length * LINE + 6;
    const height = top + PLOT + AXIS;
    const ratio = window.devicePixelRatio || 1;
    canvas.style.height = `${height}px`;
    canvas.width = width * ratio;
    canvas.height = height * ratio;
    g.scale(ratio, ratio);
    g.clearRect(0, 0, width, height);
    g.font = font;

    // Con un solo valore la curva sta a metà.
    const flat = curve.alto - curve.basso < (name === "ecg" ? 0.1 : 1);
    // Solo l'ECG scende sotto zero.
    const low = !flat ? curve.basso : name === "ecg" ? curve.basso - 1 : Math.max(curve.basso - 1, 0);
    const high = flat ? curve.alto + 1 : curve.alto;
    const y = (v) => top + PLOT - 6 - ((v - low) / (high - low)) * (PLOT - 12);

    g.fillStyle = color("--superficie-quieta");
    g.fillRect(LEFT, top, plotWidth, PLOT);
    g.strokeStyle = color("--bordo-comando");
    g.fillStyle = color("--testo-secondario");
    g.lineWidth = 1;
    const line = (x1, y1, x2, y2) => {
      g.beginPath();
      g.moveTo(x1, y1);
      g.lineTo(x2, y2);
      g.stroke();
    };
    // Su una scala stretta senza decimali due tacche avrebbero lo stesso numero.
    const digits = { ecg: 2, hrv: 1 }[name] ?? (high - low < 3 ? 1 : 0);
    g.textAlign = "right";
    g.textBaseline = "middle";
    for (const v of [high, (high + low) / 2, low]) {
      line(LEFT, y(v), LEFT + plotWidth, y(v));
      g.fillText(v.toLocaleString("it-IT", { maximumFractionDigits: digits, useGrouping: false }), LEFT - 6, y(v));
    }
    g.textAlign = "center";
    let free = 0;
    for (const tick of chart.tacche) {
      const at = x(tick.ms);
      line(at, top, at, top + PLOT);
      const half = g.measureText(tick.testo).width / 2;
      if (at - half < free) continue;
      g.fillText(tick.testo, at, top + PLOT + AXIS / 2);
      free = at + half + 6;
    }

    // Fondi dei segni, sotto la curva.
    for (const mark of marks) {
      const from = inside(mark.da_ms);
      const span = Math.max(mark.a_ms === null ? 0 : inside(mark.a_ms) - from, 0);
      if (mark.tipo === "interruzione") {
        g.fillStyle = color("--superficie");
        g.fillRect(from, top, span, PLOT);
      } else if (mark.tipo === "annotazione" && mark.a_ms !== null) {
        g.fillStyle = color("--accento-tenue");
        g.fillRect(from, top, Math.max(span, 2), PLOT);
        g.fillStyle = color("--accento");
        g.fillRect(from, top, Math.max(span, 2), 4);
      } else if (mark.tipo === "non_disponibile") {
        g.fillStyle = color("--avviso-fondo");
        g.fillRect(from, top, span, PLOT);
        g.strokeStyle = color("--avviso-bordo");
        g.setLineDash([2, 3]);
        g.strokeRect(from, top + 0.5, span, PLOT - 1);
        g.setLineDash([]);
      } else if (mark.tipo === "non_valido") {
        const wide = Math.max(span, 4);
        g.save();
        g.beginPath();
        g.rect(from, top, wide, PLOT);
        g.clip();
        g.strokeStyle = color("--bordo-campo");
        for (let at = from - PLOT; at < from + wide; at += 8) line(at, top + PLOT, at + PLOT, top);
        g.restore();
      }
    }

    // La curva: di ogni colonna il minimo e il massimo; i tratti restano separati.
    const trace = ({ tratti }, stroke, thickness) => {
      g.strokeStyle = g.fillStyle = stroke;
      g.lineWidth = thickness;
      g.lineJoin = "round";
      for (const part of tratti) {
        g.beginPath();
        part.forEach(([ms, min, max], i) => {
          if (i === 0) g.moveTo(x(ms), y(min));
          else g.lineTo(x(ms), y(min));
          if (max !== min) g.lineTo(x(ms), y(max));
        });
        g.stroke();
        // Un punto isolato non ha una linea: si disegna un quadratino.
        const side = thickness * 2.5;
        if (part.length === 1) {
          for (const v of [part[0][1], part[0][2]]) g.fillRect(x(part[0][0]) - side / 2, y(v) - side / 2, side, side);
        }
      }
    };
    trace(curve, css.color, mean ? 1 : 1.2);
    if (mean) trace(mean, color("--testo"), 2.5);

    g.lineWidth = 2;
    for (const point of points) {
      g.fillStyle = color(point.full ? "--testo" : "--superficie");
      g.strokeStyle = color("--testo");
      g.beginPath();
      g.arc(x(point.ms), y(point.value), 5, 0, 2 * Math.PI);
      g.fill();
      g.stroke();
    }

    // Bordi di interruzioni e annotazioni di un istante, sopra la curva.
    for (const mark of marks) {
      if (mark.tipo === "interruzione") {
        g.strokeStyle = color("--testo-secondario");
        g.lineWidth = 1;
        g.setLineDash([4, 3]);
        for (const at of [mark.da_ms, mark.a_ms]) {
          if (at !== null && at >= chart.da_ms && at <= chart.a_ms) line(x(at), top, x(at), top + PLOT);
        }
        g.setLineDash([]);
      } else if (mark.tipo === "annotazione" && mark.a_ms === null) {
        g.strokeStyle = color("--accento");
        g.lineWidth = 2;
        line(x(mark.da_ms), top, x(mark.da_ms), top + PLOT);
      }
    }

    g.textAlign = "left";
    for (const { label, left, row, type } of labels) {
      g.fillStyle = color(type === "annotazione" ? "--accento-forte" : "--testo-secondario");
      g.fillText(label, left, row * LINE + LINE / 2);
    }

    if (selection && selection.to !== null) {
      g.globalAlpha = 0.35;
      g.fillStyle = color("--accento");
      g.fillRect(inside(selection.from), top, inside(selection.to) - inside(selection.from), PLOT);
      g.globalAlpha = 1;
    }
    const title = name === "hrv" ? METRIC_LABELS[chart.metric] : { battito: "Battito, bpm", rr: "R-R, ms", ecg: "ECG, mV" }[name];
    const written = marks.length ? `. Segni: ${[...new Set(marks.map((m) => m.testo))].join(", ")}` : "";
    const source = note ? `. ${note}` : "";
    const averaged = mean ? `, originale e ${meanName}` : "";
    const full = points.filter((point) => point.full).length;
    const circled = points.length ? `. Proposte: ${points.length - full} da decidere, ${full} confermate` : "";
    const range = `da ${formatSessionTime(chart.da_ms, fuso)} a ${formatSessionTime(chart.a_ms, fuso)}`;
    canvas.setAttribute("aria-label", `Grafico ${title}${averaged}, ${range}${written}${circled}${source}`);
  }

  const clockTime = (ms) => formatSessionTime(ms, sessionState.detail.fuso);
  const drawCharts = () => CHARTS.forEach(drawChart);

  function renderCharts() {
    const state = loaded();
    const chart = state?.chart ?? null;
    const metric = chart?.metric ?? hrvMetric;

    $("cons-hrv-controlli").hidden = !chart;
    text($("cons-hrv-titolo"), METRIC_LABELS[metric]);
    $("cons-hrv-nota-rr").hidden = !chart || metric !== "mean_rr";
    text($("cons-hrv-nota-rr"), chart?.nota_rr_medio ?? "");
    const only = chart?.finestre.length === 1 ? chart.finestre[0] : null;
    hide($("cons-hrv-una"), !(only && only.da_ms <= chart.da_ms && only.a_ms >= chart.a_ms));
    const original = Boolean(chart?.ecg_originale);
    hide($("cons-ecg-originale"), !original);
    hide($("cons-ecg-ridotta"), original);
    drawCharts();
    renderHrvTable(chart);
  }

  function renderEventsAndNotes(detail) {
    hide($("cons-modifica"), detail.non_annotabile !== null);

    const hasEvents = detail.eventi.length > 0;
    $("cons-eventi-vuoto").hidden = hasEvents;
    $("cons-eventi-box").hidden = !hasEvents;
    if (hasEvents) {
      const rows = detail.eventi.map((e) => {
        const tr = document.createElement("tr");
        const th = document.createElement("th");
        th.scope = "row";
        th.textContent = e.ora;
        tr.append(th);
        tr.insertCell().textContent = e.evento;
        tr.insertCell().textContent = e.dettaglio;
        return tr;
      });
      $("cons-eventi-righe").replaceChildren(...rows);
    }

    const hasNotes = detail.annotazioni.length > 0;
    $("cons-annotazioni-vuoto").hidden = hasNotes;
    $("cons-annotazioni-box").hidden = !hasNotes;
    if (hasNotes) {
      const rows = detail.annotazioni.map((a) => {
        const tr = document.createElement("tr");
        const th = document.createElement("th");
        th.scope = "row";
        th.textContent = a.inizio;
        tr.append(th);
        for (const cell of [a.fine ?? "-", a.tipo, a.nota ?? "-", a.origine]) {
          tr.insertCell().textContent = cell;
        }
        return tr;
      });
      $("cons-annotazioni-righe").replaceChildren(...rows);
    }
  }

  // L'intervallo serve la notte intera: si attiva quando è arrivata.
  function renderIntervalCard() {
    const ready = Boolean(loaded()?.fullRange);
    $("cons-intervallo").classList.toggle("spento", !ready);
    $("cons-intervallo-spento").hidden = ready;
    $("cons-intervallo-attivo").hidden = !ready;
  }

  function renderDetail() {
    updateVisibility();
    if (!sessionState) return;

    if (sessionState.loading) {
      const h = sessionState.hint;
      $("cons-stato").className = "msg stato-pannello";
      $("cons-giorno").hidden = !h?.data;
      text($("cons-giorno"), h?.data ?? "");
      text($("cons-livello"), "Informazione");
      text($("cons-titolo"), "Caricamento della sessione...");
      text($("cons-testo"), "Leggo battito, R-R, HRV, eventi e panoramica ECG.");
      text(
        $("cons-durata"),
        h?.durata ?? (h?.stato === "Interrotta" ? "non disponibile" : "In caricamento"),
      );
      $("cons-durata").className = "forte";
      $("cons-inizio-riga").hidden = !h?.inizio;
      text($("cons-inizio-riga"), h?.inizio ? `Ora di inizio: ${h.inizio}` : "");
      $("cons-dettaglio-extra").hidden = true;
      $("cons-dettaglio-extra").replaceChildren();

      renderIntervalCard();
      $("cons-errore-intervallo").hidden = true;

      text($("cons-info-data"), h?.data ?? "In caricamento");
      $("cons-info-fascia-box").hidden = true;
      $("cons-info-fuso-box").hidden = true;
      $("cons-info-stato").hidden = true;
      text($("cons-info-cartella"), h?.nome ?? "In caricamento");
      $("cons-cartella-azioni").hidden = true;

      $("cons-battito-medio").className = "soft";
      text($("cons-battito-medio"), "In caricamento");
      $("cons-interruzioni").className = "soft";
      text($("cons-interruzioni"), "In caricamento");
      $("cons-in-totale-box").hidden = true;

      for (const id of ["vista-grafici", "vista-eventi"]) $(id).disabled = true;
      setActiveView("grafici");
      renderCharts();
      return;
    }

    const d = sessionState.detail;
    for (const id of ["vista-grafici", "vista-eventi"]) $(id).disabled = false;
    $("cons-stato").className =
      d.livello === "warn" ? "msg stato-pannello warn" : "msg stato-pannello";
    $("cons-giorno").hidden = !d.giorno;
    text($("cons-giorno"), d.giorno);
    text($("cons-livello"), d.livello === "warn" ? "Attenzione" : "Informazione");
    text($("cons-titolo"), d.titolo);
    text($("cons-testo"), d.testo);

    const durMissing = d.durata === null;
    $("cons-durata").className = durMissing ? "soft" : "big";
    text($("cons-durata"), d.durata ?? "non disponibile");
    $("cons-inizio-riga").hidden = false;
    text($("cons-inizio-riga"), `Ora di inizio: ${d.inizio}`);

    const extra = $("cons-dettaglio-extra");
    const items = d.altri.map((a) => {
      const box = document.createElement("div");
      box.className = WARN_TITLES.has(a.titolo) ? "msg warn" : "msg";
      const strong = document.createElement("strong");
      strong.textContent = a.titolo;
      const p = document.createElement("p");
      p.textContent = a.testo;
      box.append(strong, p);
      return box;
    });
    if (d.ultimo_dato) {
      const p = document.createElement("p");
      p.className = "forte";
      p.textContent = d.ultimo_dato;
      items.push(p);
    }
    extra.replaceChildren(...items);
    extra.hidden = items.length === 0;

    renderIntervalCard();

    text($("cons-info-data"), d.data);
    $("cons-info-fascia-box").hidden = false;
    text($("cons-info-fascia"), d.fascia);
    $("cons-info-fuso-box").hidden = false;
    text($("cons-info-fuso"), d.fuso);
    $("cons-info-stato").hidden = false;
    text($("cons-info-stato"), `Stato: ${sessionStatusLabel(d)}`);
    text($("cons-info-cartella"), d.nome);
    $("cons-cartella-azioni").hidden = false;

    $("cons-battito-medio").className = d.battito_medio === null ? "soft" : "big";
    text(
      $("cons-battito-medio"),
      d.battito_medio === null ? "non disponibile" : `${d.battito_medio} bpm`,
    );
    $("cons-interruzioni").className = d.interruzioni === null ? "soft" : "big";
    text(
      $("cons-interruzioni"),
      d.interruzioni === null ? "non disponibile" : String(d.interruzioni),
    );
    $("cons-in-totale-box").hidden = d.in_totale === null;
    text($("cons-in-totale"), d.in_totale ?? "");

    renderEventsAndNotes(d);
    if (sessionState.chart) {
      updateIntervalControls();
    } else {
      $("cons-errore-intervallo").hidden = true;
      $("cons-da").value = d.inizio;
      $("cons-a").value = d.fine;
    }
    renderCharts();
  }

  const atFull = (chart, full) => chart.da_ms - full.da_ms < 1000 && full.a_ms - chart.a_ms < 1000;

  // La scelta di "Ampiezza" che corrisponde a ciò che è disegnato.
  function widthOf(chart, full) {
    const near = (seconds) => Math.abs(chart.a_ms - chart.da_ms - seconds * 1000) < 1000;
    const width = ["3600", "300", "30", "10"].find((s) => near(Number(s)));
    return full && atFull(chart, full) ? "all" : (width ?? "altro");
  }

  function updateIntervalControls() {
    const { detail, chart, fullRange: full, range } = sessionState;
    const whole = range.da === null;
    $("cons-da").value = whole ? detail.inizio : clockTime(chart.da_ms);
    $("cons-a").value = whole ? detail.fine : clockTime(chart.a_ms);

    $("cons-ampiezza").value = widthOf(chart, full);

    const focused = document.activeElement;
    $("cons-prev").disabled = !full || chart.da_ms - full.da_ms < 1000;
    $("cons-next").disabled = !full || full.a_ms - chart.a_ms < 1000;
    // Un pulsante che si spegne lascia il focus a quello accanto.
    if ((focused === $("cons-prev") || focused === $("cons-next")) && focused.disabled) {
      const other = focused === $("cons-prev") ? $("cons-next") : $("cons-prev");
      (other.disabled ? $("cons-mostra") : other).focus();
    }
  }

  async function loadChart(da, a) {
    const state = loaded();
    if (!state) return;
    const oSeq = openSeq;
    const cSeq = ++chartSeq;
    const metric = hrvMetric;
    state.wanted = { da, a };
    try {
      const chart = await invoke("session_chart", {
        da,
        a,
        colonne: columns(),
        valore: metric,
        filtrati: hrvFiltered,
      });
      if (oSeq !== openSeq || cSeq !== chartSeq) return;
      $("cons-errore-intervallo").hidden = true;
      text($("cons-errore-intervallo"), "");
      state.chart = { ...chart, metric };
      state.range = { da, a };
      state.failed = false;
      if (da === null && a === null) state.fullRange = { da_ms: chart.da_ms, a_ms: chart.a_ms };
      renderIntervalCard();
      updateIntervalControls();
      renderCharts();
    } catch (err) {
      if (oSeq !== openSeq || cSeq !== chartSeq) return;
      state.wanted = state.range;
      if (state.chart === null) {
        state.failed = true;
        renderCharts();
        showError(err);
      } else {
        $("cons-ampiezza").value = widthOf(state.chart, state.fullRange);
        $("cons-errore-intervallo").hidden = false;
        text($("cons-errore-intervallo"), String(err));
      }
    }
  }

  // Da e A in millisecondi: si scrivono al secondo, dentro la notte.
  function showRange(from, to) {
    const state = loaded();
    const full = state?.fullRange;
    if (!full) return;
    const first = Math.floor(full.da_ms / 1000);
    const last = Math.floor(full.a_ms / 1000);
    // Sotto i 10 secondi non si scende.
    if (last - first < 10) return loadChart(null, null);
    let start = Math.floor(from / 1000);
    let end = Math.ceil(to / 1000);
    if (end - start < 10) {
      start = Math.floor((start + end) / 2) - 5;
      end = start + 10;
    }
    const length = Math.min(end - start, last - first);
    start = Math.max(first, Math.min(start, last - length));
    return loadChart(start * 1000, (start + length) * 1000);
  }

  function chooseWidth() {
    const chart = loaded()?.chart;
    const value = $("cons-ampiezza").value;
    if (value === "all") return loadChart(null, null);
    if (chart) showRange(chart.da_ms, chart.da_ms + Number(value) * 1000);
  }

  function move(direction) {
    const chart = loaded()?.chart;
    if (!chart) return;
    const span = chart.a_ms - chart.da_ms;
    showRange(chart.da_ms + direction * span, chart.a_ms + direction * span);
  }

  // shortcut: converte le ore di Da e A nella pagina, finché questi campi restano.
  function showTyped() {
    const full = loaded()?.fullRange;
    if (!full) return loadChart(null, null);
    const typed = ["cons-da", "cons-a"].map((id) => $(id).value.trim());
    if (!typed.every((value) => /^([01]\d|2[0-3])(:[0-5]\d){2}$/.test(value))) {
      $("cons-errore-intervallo").hidden = false;
      return text($("cons-errore-intervallo"), "Scrivi le ore nel formato hh:mm:ss.");
    }
    const seconds = (value) => value.split(":").reduce((sum, part) => sum * 60 + Number(part), 0);
    // Come nel motore di prima: "A" si cerca da "Da" in poi.
    const after = (start, value) => {
      const passed = (seconds(value) - seconds(clockTime(start)) + 86400) % 86400;
      // Un'ora in più o in meno al cambio dell'ora; vale il primo passaggio.
      const found = [passed - 3600, passed, passed + 3600]
        .map((s) => start + s * 1000)
        .find((ms) => ms >= start && clockTime(ms) === value);
      return found ?? start + passed * 1000;
    };
    const from = after(full.da_ms, typed[0]);
    return loadChart(from, after(from, typed[1]));
  }

  // Dopo un salvataggio in Postprocessing: tabella e segni nei grafici.
  function notesChanged(detail) {
    const state = loaded();
    if (state?.detail !== detail) return;
    renderEventsAndNotes(detail);
    loadChart(state.wanted.da, state.wanted.a);
  }

  function timeAt(canvas, chart, event) {
    const box = canvas.getBoundingClientRect();
    const share = (event.clientX - box.left - LEFT) / (box.width - LEFT - RIGHT);
    return chart.da_ms + Math.max(0, Math.min(1, share)) * (chart.a_ms - chart.da_ms);
  }

  // Il trascinamento sul grafico dato da `chartOf`: `select` lo mostra mentre si muove,
  // `done` riceve i due istanti, con `to` nullo per un clic senza movimento.
  function draggable(canvas, chartOf, select, done) {
    let drag = null;
    canvas.addEventListener("pointerdown", (e) => {
      const chart = chartOf();
      if (e.button !== 0 || !chart) return;
      canvas.setPointerCapture(e.pointerId);
      drag = { x: e.clientX, from: timeAt(canvas, chart, e), to: null };
    });
    canvas.addEventListener("pointermove", (e) => {
      const chart = chartOf();
      if (!drag || !chart) return;
      if (drag.to === null && Math.abs(e.clientX - drag.x) < 4) return;
      drag.to = timeAt(canvas, chart, e);
      select(drag);
    });
    canvas.addEventListener("pointerup", () => {
      const ended = drag;
      drag = null;
      if (!ended) return;
      if (ended.to !== null) select(null);
      done(ended.from, ended.to);
    });
    canvas.addEventListener("pointercancel", () => {
      drag = null;
      select(null);
    });
  }

  // Trascinare ingrandisce; da tastiera ci sono Da, A e Mostra.
  for (const name of CHARTS) {
    draggable(
      chartCanvas(name),
      () => loaded()?.chart,
      (next) => {
        selection = next;
        drawCharts();
      },
      (from, to) => to !== null && showRange(Math.min(from, to), Math.max(from, to)),
    );
  }

  // Nuovo disegno quando cambia la larghezza (anche al ritorno sulla vista) o il tema.
  let drawnWidth = 0;
  new ResizeObserver(([entry]) => {
    const width = entry.contentRect.width;
    if (width && width !== drawnWidth) drawCharts();
    drawnWidth = width;
  }).observe($("cons-vista-grafici"));
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", drawCharts);

  function render() {
    renderSidebar();
    if (sessionState) renderDetail();
    renderListing();
  }

  async function refreshListing() {
    // Con la scelta in corso il motore la scarterebbe per l'elenco della cartella di prima.
    if (choosing) {
      refreshLater = true;
      return;
    }
    const seq = ++listSeq;
    try {
      const res = await invoke("list_sessions");
      if (seq !== listSeq) return;
      listing = res;
      text($("cons-nessuna-titolo"), "Nessuna cartella scelta");
    } catch (err) {
      if (seq !== listSeq || String(err) === SUPERSEDED) return;
      listing = null;
      text($("cons-nessuna-titolo"), "Cartella non leggibile");
      showError(err);
    }
    listingLoaded = true;
    renderListing();
  }

  async function chooseSessions(zip) {
    if (choosing) return;
    choosing = true;
    try {
      const res = await invoke("choose_sessions", { zip });
      // Annullata: l'elenco eventualmente in arrivo resta valido.
      if (res === null) return;
      ++listSeq;
      clearError();
      listing = res;
      listingLoaded = true;
      viewingList = true;
      renderListing();
      focusCurrentRoot();
    } catch (err) {
      showError(err);
    } finally {
      choosing = false;
      if (refreshLater) {
        refreshLater = false;
        refreshListing();
      }
    }
  }

  // Con un'annotazione scritta a metà si chiede prima di lasciare la sessione.
  const mayLeave = () => window.areaAnnotazioni.confirmLeave();

  // Vince sempre l'ultimo comando: una risposta superata non cambia la schermata.
  async function openWith(hint, command, args) {
    clearError();
    const seq = ++openSeq;
    ++chartSeq;
    sessionState = { loading: true, hint };
    viewingList = false;
    renderSidebar();
    renderDetail();
    $("cons-titolo").focus();
    let state = null;
    let failure = null;
    try {
      const detail = await invoke(command, args);
      state = { loading: false, detail, chart: null, range: { da: null, a: null }, fullRange: null };
      state.wanted = state.range;
      // Il motore l'ha aperta anche se intanto la pagina ha chiesto altro.
      if (seq > stored.seq) stored = { seq, state };
    } catch (err) {
      failure = String(err);
    }
    if (seq !== openSeq) return;
    if (state) {
      sessionState = state;
      renderSidebar();
      renderDetail();
    } else {
      sessionState = stored.state;
      viewingList = true;
      render();
      await refreshListing();
      if (seq !== openSeq) return;
      if (failure !== SUPERSEDED) showError(failure);
      focusCurrentRoot();
    }
    if (sessionState && !sessionState.chart) await loadChart(null, null);
  }

  async function openSession(riga) {
    if (await mayLeave()) return openWith(riga, "open_session", { id: riga.id });
  }

  async function openLast() {
    if (!(await mayLeave())) return;
    showArea("consultazione");
    return openWith(null, "open_last");
  }

  function returnToList() {
    clearError();
    viewingList = true;
    render();
    focusCurrentRoot();
    refreshListing();
  }

  async function closeSession() {
    if (!(await mayLeave())) return;
    clearError();
    stored = { seq: ++openSeq, state: null };
    ++chartSeq;
    sessionState = null;
    viewingList = false;
    showArea("consultazione");
    render();
    focusCurrentRoot();
    try {
      await invoke("close_session");
    } catch (err) {
      showError(err);
    }
    await refreshListing();
  }

  function enter() {
    showArea("consultazione");
    viewingList = false;
    clearError();
    render();
    refreshListing();
  }

  async function reveal(command) {
    clearError();
    try {
      await invoke(command);
    } catch (err) {
      showError(err);
    }
  }

  // L'avviso di ciò che succede in Registrazione, visibile da Consultazione.
  function banner(view, pageError) {
    const r = view.registrazione;
    const autoStop = !r.attiva && view.collegamento === "chiusa";
    const copyFailed = r.copie_fallite.length > 0;
    // Errori di Registrazione che vivono solo nella sua pagina.
    const local = r.errore?.includes(pageError) ? "" : pageError;
    const shown = r.attiva || autoStop || r.errore !== null || copyFailed || local !== "";
    const box = $("avviso-registrazione");
    const hadFocus = box.contains(document.activeElement);
    hide(box, !shown);
    if (!shown) {
      // Il titolo dell'area che è a video.
      if (hadFocus) document.querySelector("main > section:not([hidden]) h1")?.focus();
      return;
    }
    const problem = r.attiva && (view.stato.livello !== "info" || r.non_valido_s !== null);
    let title = "Registrazione in corso";
    if (!r.attiva && autoStop) {
      title = view.stato.titolo;
    } else if (!r.attiva && r.errore !== null) {
      // L'errore resta fino al prossimo avvio, il titolo dello stato no.
      title = r.scritta ? "Registrazione fermata: errore di scrittura" : "Errore di scrittura";
    } else if (!r.attiva) {
      title = copyFailed ? COPY_FAILED : "Errore in Registrazione";
    } else if (problem && view.stato.titolo !== title) {
      title = `${title} - ${view.stato.titolo}`;
    }
    text($("avviso-reg-titolo"), title);
    // A registrazione finita: l'errore e, se il titolo dice altro, la copia non riuscita.
    const alsoCopy = copyFailed && (autoStop || r.errore !== null);
    const ended = [r.errore, alsoCopy ? `${COPY_FAILED}.` : ""].filter(Boolean).join(" ");
    const lines = [
      ["avviso-reg-durata", r.attiva && r.durata !== null ? `Durata ${duration(r.durata)}` : ""],
      ["avviso-reg-scarto", r.attiva && r.scarto !== null ? `Scarto ${signed(r.scarto)}` : ""],
      ["avviso-reg-dettaglio", r.attiva ? (problem ? countdown(r) : "") : ended],
    ];
    lines.push(["avviso-reg-errore", local]);
    for (const [id, value] of lines) {
      hide($(id), !value);
      text($(id), value);
    }
  }

  // Ogni 200 ms: tocca solo l'avviso e la durata della riga in registrazione.
  function tick(view, pageError) {
    registration = view.registrazione;
    banner(view, pageError);
    if (liveCell) text(liveCell, liveText());
    // Avvio, stop e copia creata cambiano le cartelle: l'elenco si rilegge.
    const key = `${registration.attiva}|${registration.copia?.esito}`;
    if (recordingKey !== undefined && key !== recordingKey && listingLoaded) refreshListing();
    recordingKey = key;
  }

  $("nav-consultazione").addEventListener("click", enter);
  $("nav-registrazione").addEventListener("click", () => showArea("registrazione"));
  $("nav-postprocessing").addEventListener("click", () => {
    showArea("postprocessing");
    window.areaPost.enter();
  });
  $("cons-modifica").addEventListener("click", () => {
    showArea("postprocessing");
    window.areaPost.enter("annotazioni");
    $("post-titolo-pagina").focus();
  });
  $("post-vai-consultazione").addEventListener("click", enter);
  $("post-consultazione").addEventListener("click", enter);
  $("nav-shift").addEventListener("click", () => {
    showArea("shift");
    window.areaShift.enter();
  });
  $("shift-vai-consultazione").addEventListener("click", enter);
  $("shift-consultazione").addEventListener("click", enter);
  $("vai-registrazione").addEventListener("click", () => {
    showArea("registrazione");
    $("titolo").focus();
  });
  $("apri-consultazione").addEventListener("click", openLast);
  $("chiudi-sessione").addEventListener("click", closeSession);
  $("cons-torna-elenco").addEventListener("click", returnToList);
  for (const where of ["nessuna", "vuota", "elenco", "dettaglio"]) {
    $(`cons-apri-cartella-${where}`).addEventListener("click", () => chooseSessions(false));
    $(`cons-apri-zip-${where}`).addEventListener("click", () => chooseSessions(true));
  }
  $("cons-mostra-cartella-elenco").addEventListener("click", () => reveal("reveal_sessions_folder"));
  $("cons-mostra-sessione").addEventListener("click", () => reveal("reveal_session"));
  $("vista-grafici").addEventListener("click", () => setActiveView("grafici"));
  $("vista-eventi").addEventListener("click", () => setActiveView("eventi"));
  $("cons-hrv-toggle").addEventListener("click", () => {
    hrvTableVisible = !hrvTableVisible;
    $("cons-hrv-tabella-box").hidden = !hrvTableVisible;
    $("cons-hrv-toggle").setAttribute("aria-expanded", String(hrvTableVisible));
    text($("cons-hrv-toggle"), hrvTableVisible ? "Nascondi tabella" : "Mostra tabella");
  });
  for (const id of ["cons-hrv-valore", "cons-hrv-filtrati"]) {
    $(id).addEventListener("change", () => {
      hrvMetric = $("cons-hrv-valore").value;
      hrvFiltered = $("cons-hrv-filtrati").value === "true";
      // Resta l'intervallo mostrato, o quello appena chiesto.
      const wanted = loaded()?.wanted;
      if (wanted) loadChart(wanted.da, wanted.a);
    });
  }

  $("cons-ampiezza").addEventListener("change", chooseWidth);
  $("cons-prev").addEventListener("click", () => move(-1));
  $("cons-next").addEventListener("click", () => move(1));
  $("cons-mostra").addEventListener("click", showTyped);
  for (const id of ["cons-da", "cons-a"]) {
    $(id).addEventListener("keydown", (e) => e.key === "Enter" && showTyped());
  }

  window.consultazione = {
    tick,
    paint,
    draggable,
    notesChanged,
    fromZip,
    clock: formatSessionTime,
    columns: (canvas) => Math.round(canvas.clientWidth - LEFT - RIGHT),
  };
})();
