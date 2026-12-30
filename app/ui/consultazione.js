"use strict";

(() => {
  const { invoke } = window.__TAURI__.core;
  const $ = (id) => document.getElementById(id);

  const { METRIC_LABELS } = window.grafici;
  const SUPERSEDED = "Richiesta superata da un comando successivo.";
  const COPY_FAILED = "Sessione salvata, copia con scarto non riuscita";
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
  const CHARTS = ["battito", "rr", "hrv", "ecg"];
  let listSeq = 0;
  let openSeq = 0;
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

  const ZIP_TITLE = "Aperta da archivio ZIP";
  const fromZip = (detail) =>
    detail.titolo === ZIP_TITLE || detail.altri.some((a) => a.titolo === ZIP_TITLE);

  const sessionStatusLabel = (detail) => (fromZip(detail) ? `${detail.stato}, da ZIP` : detail.stato);

  function renderSidebar() {
    // Tabella e modulo valgono per la sessione caricata.
    window.areaAnnotazioni.session(loaded()?.detail ?? null);
    window.registro.session(loaded()?.detail ?? null);
    window.areaEsporta.session(loaded()?.detail ?? null);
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
    for (const area of ["registrazione", "consultazione"]) {
      $(`area-${area}`).hidden = area !== name;
      if (area === name) $(`nav-${area}`).setAttribute("aria-current", "page");
      else $(`nav-${area}`).removeAttribute("aria-current");
    }
    window.scrollTo(0, 0);
  }

  function updateVisibility() {
    const inSession = !showingList();
    $("cons-dettaglio").hidden = !inSession;
    $("cons-esporta-box").hidden = !inSession;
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

  const AVERAGED = ["battito", "rr", "hrv"];
  const amplitude = (name) => Number($(`cons-ampiezza-${name}`).value);
  const chosenAverage = (name) => ($(`cons-media-${name}`).checked ? amplitude(name) : null);

  // Le medie accese, come le vuole il motore.
  const averages = () => ({ hr: chosenAverage("battito"), rr: chosenAverage("rr"), hrv: chosenAverage("hrv") });

  // Slider e legenda tengono il loro spazio anche a media spenta: nulla si sposta.
  function renderAverage(name) {
    const visibility = $(`cons-media-${name}`).checked ? "visible" : "hidden";
    const label = window.vista[name === "hrv" ? "windows" : "seconds"](amplitude(name));
    $(`cons-ampiezza-${name}`).setAttribute("aria-valuetext", label);
    text($(`cons-ampiezza-${name}-testo`), label);
    $(`cons-ampiezza-${name}-box`).style.visibility = visibility;
    $(`cons-legenda-${name}`).style.visibility = visibility;
  }

  const loaded = () => (sessionState && !sessionState.loading ? sessionState : null);
  const chartCanvas = (name) => $(`cons-grafico-${name}`);
  // Larghezza in pixel della parte disegnata: Rust riduce le curve a queste colonne.
  // Con i grafici nascosti la larghezza è 0: vale l'ultima vista, o 800 colonne.
  let lastColumns = 800;
  function columns() {
    const width = window.grafici.columns(chartCanvas("battito"));
    if (width > 0) lastColumns = width;
    return lastColumns;
  }

  function drawChart(name) {
    const state = loaded();
    window.grafici.paint(chartCanvas(name), $(`cons-stato-${name}`), name, state?.chart, {
      failed: state?.failed,
      fuso: state?.detail.fuso,
      points: state?.chart ? window.registro.points(name, state.chart) : [],
      note: name === "ecg" && state?.chart
        ? $(state.chart.ecg_originale ? "cons-ecg-originale" : "cons-ecg-ridotta").textContent
        : "",
    });
  }

  const clockTime = (ms) => window.grafici.clock(ms, sessionState.detail.fuso);
  function drawCharts() {
    CHARTS.forEach(drawChart);
    window.registro.viewChanged(loaded()?.chart, loaded()?.failed);
    cursor.refresh();
  }

  const cursor = window.grafici.interactive({
    names: CHARTS,
    canvas: chartCanvas,
    chart: () => loaded()?.chart,
    view: () => loaded()?.view,
    setView,
    point: () => loaded()?.point ?? null,
    setPoint,
    query: () => ({ session: loaded(), fuso: loaded()?.detail.fuso, valore: hrvMetric, filtrati: hrvFiltered }),
    values: ({ fuso, ...args }) => invoke("session_values", args),
    announce: (message) => text($("cons-punto"), message),
    pick: (from, to, end) => window.areaAnnotazioni.pick(from, to, end),
    draft: () => window.areaAnnotazioni.draft(),
    open: (ms) => window.areaAnnotazioni.open(ms),
  });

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

  const durations = () => [...$("cons-durate").children];
  const isWhole = (view) => view.start === view.origin && view.stop === view.end;
  // La durata scelta, o "Notte intera": è lì che va il focus di un comando che sparisce.
  const chosenDuration = () =>
    durations().find((button) => button.getAttribute("aria-pressed") === "true") ?? durations()[0];

  // Il riquadro Zoom: si attiva quando è arrivata la notte intera.
  function renderZoom() {
    const view = loaded()?.view;
    const focused = document.activeElement;
    const whole = !view || isWhole(view);
    durations().forEach((button, i) => {
      const span = window.vista.SPANS[i];
      button.disabled = !view;
      const pressed = view && (whole ? span === "all" : view.stop - view.start === span);
      button.setAttribute("aria-pressed", String(Boolean(pressed)));
    });
    $("cons-zoom-comandi").hidden = whole;
    if (!whole) {
      text($("cons-intervallo-mostrato"), `Dalle ${clockTime(view.start)} alle ${clockTime(view.stop)}`);
      $("cons-prev").disabled = view.start <= view.origin;
      $("cons-next").disabled = view.stop >= view.end;
      $("cons-annulla-zoom").disabled = !view.history.length;
    }
    // Un pulsante che sparisce o si spegne lascia il focus a quello accanto.
    if ($("cons-zoom-comandi").contains(focused) && (whole || focused.disabled)) {
      const other = [$("cons-prev"), $("cons-next")].find((button) => !button.disabled);
      (!whole && other ? other : chosenDuration()).focus();
    }
  }

  function zoomError(message) {
    $("cons-errore-zoom").hidden = !message;
    text($("cons-errore-zoom"), message);
  }

  function renderDetail() {
    updateVisibility();
    extractButton.remove();
    extractReason.remove();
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

      renderZoom();
      zoomError("");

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

      renderAnnotate();
      renderCharts();
      return;
    }

    const d = sessionState.detail;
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
    // Il riquadro ZIP è il titolo del pannello oppure uno degli altri avvisi.
    if (d.titolo === ZIP_TITLE) $("cons-stato").querySelector(".comando").append(extractButton);
    else items[d.altri.findIndex((a) => a.titolo === ZIP_TITLE)]?.append(extractButton);
    if (extractButton.parentNode) extractButton.after(extractReason);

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

    renderAnnotate();
    renderZoom();
    if (!sessionState.chart) zoomError("");
    renderCharts();
  }

  // "Annota", con il motivo se non si può, e "Annota alle" sul punto fissato.
  function renderAnnotate() {
    const state = loaded();
    const blocked = state?.detail.non_annotabile ?? "";
    $("cons-annota").disabled = !state || Boolean(blocked);
    hide($("cons-annota-bloccata"), !blocked);
    text($("cons-annota-bloccata"), blocked);
    const point = state?.point ?? null;
    const at = $("cons-annota-alle");
    const focused = document.activeElement === at;
    hide(at, point === null || Boolean(blocked) || window.areaAnnotazioni.isOpen());
    if (point !== null) text(at, `Annota alle ${clockTime(point)}`);
    if (focused && at.hidden && !window.areaAnnotazioni.isOpen()) $("cons-annota").focus({ preventScroll: true });
  }

  // Il modulo si è aperto, chiuso o ha cambiato tratto.
  function formChanged() {
    renderAnnotate();
    cursor.refresh();
  }

  // Un clic sull'ora di una riga: i due minuti attorno, senza fissare il punto.
  function goTo(ms) {
    zoom((view) => window.vista.around(view, ms));
  }

  // Una richiesta per volta; se intanto cambia la vista o il valore HRV, poi l'ultima.
  async function loadChart() {
    const state = loaded();
    if (!state) return;
    state.stale = true;
    if (state.busy) return;
    state.busy = true;
    while (state.stale && loaded() === state) {
      state.stale = false;
      const view = state.view;
      const metric = hrvMetric;
      const filtered = hrvFiltered;
      // La notte intera si chiede senza istanti.
      const all = !view || isWhole(view);
      try {
        const chart = await invoke("session_chart", {
          da: all ? null : view.start,
          a: all ? null : view.stop,
          colonne: columns(),
          valore: metric,
          filtrati: filtered,
          medie: averages(),
        });
        if (loaded() !== state) {
          state.stale = true;
          break;
        }
        zoomError("");
        state.chart = { ...chart, metric, filtrati: filtered };
        state.failed = false;
        state.view ??= window.vista.night(chart.da_ms, chart.a_ms);
        state.shown = view ?? state.view;
        renderZoom();
        renderCharts();
      } catch (err) {
        // Un'altra sessione si sta aprendo: se si torna a questa, si richiede.
        if (loaded() !== state) state.stale = true;
        if (loaded() !== state || state.stale || String(err) === SUPERSEDED) continue;
        if (state.chart === null) {
          state.failed = true;
          renderCharts();
          showError(err);
        } else {
          state.view = state.shown;
          renderZoom();
          zoomError(String(err));
        }
      }
    }
    state.busy = false;
  }

  function setView(view) {
    const state = loaded();
    if (!state?.view || view === state.view) return;
    state.view = view;
    renderZoom();
    loadChart();
  }

  // `change` riceve la vista di adesso; prima della notte intera non si fa nulla.
  function zoom(change) {
    const view = loaded()?.view;
    if (view) setView(change(view));
  }

  function setPoint(ms) {
    const state = loaded();
    if (!state) return;
    state.point = ms;
    renderAnnotate();
    cursor.refresh();
  }

  // I tasti sui grafici. Nei campi restano del campo.
  function onKey(e) {
    const view = loaded()?.view;
    if (!view || !isActive() || showingList()) return;
    if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || document.querySelector("dialog[open]")) return;
    if (e.target.closest?.("input, select, textarea")) return;
    const point = loaded().point;
    const center = Math.round((view.start + view.stop) / 2);
    const direction = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    if (e.key === "Escape") {
      if (point !== null) setPoint(null);
      else zoom(window.vista.whole);
    } else if (e.key === "Enter" && e.target.classList?.contains("chart")) {
      // Come il clic.
      if (!window.areaAnnotazioni.pick(center, null, view.stop)) setPoint(center);
    } else if (direction && e.shiftKey) {
      setPoint(window.vista.step(view, point ?? center, direction));
    } else if (direction) {
      setView(window.vista.shift(view, direction));
    } else {
      return;
    }
    e.preventDefault();
  }

  // L'elenco nuovo vale per la sessione a cui è stato chiesto, anche se non è più a video.
  function notesChanged(detail, notes) {
    if (JSON.stringify(detail.annotazioni) === JSON.stringify(notes)) return;
    detail.annotazioni = notes;
    if (loaded()?.detail !== detail) return;
    loadChart();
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

  // "Estrai in una cartella...", per una sessione aperta da ZIP: uno solo, spostato
  // nel riquadro che dice da dove viene.
  let extracting = false;
  const extractButton = document.createElement("button");
  extractButton.type = "button";
  const extractReason = document.createElement("p");
  extractReason.id = "cons-estrai-motivo";
  extractReason.className = "soft";
  extractButton.setAttribute("aria-describedby", extractReason.id);

  function renderExtract() {
    const reason = registration?.attiva ? "Durante una registrazione non si estrae." : "";
    extractButton.disabled = extracting || Boolean(reason);
    text(extractButton, extracting ? "Estrazione in corso..." : "Estrai in una cartella...");
    hide(extractReason, !reason);
    text(extractReason, reason);
  }

  async function extractSession() {
    const detail = loaded()?.detail;
    if (!detail || extracting) return;
    clearError();
    const seq = openSeq;
    extracting = true;
    renderExtract();
    let state = null;
    try {
      // `null`: la scelta della cartella è stata annullata.
      const opened = await invoke("extract_session", { chiave: detail.chiave });
      if (opened) state = freshState(opened);
    } catch (err) {
      if (String(err) !== SUPERSEDED) showError(err);
    }
    extracting = false;
    renderExtract();
    if (state && seq >= stored.seq) stored = { seq, state };
    // Intanto si è aperta o chiusa un'altra sessione: la schermata non cambia.
    if (seq !== openSeq) return;
    if (!state) {
      extractButton.focus();
      return;
    }
    sessionState = state;
    cursor.reset();
    renderSidebar();
    renderDetail();
    $("cons-titolo").focus();
    await loadChart();
  }

  extractButton.addEventListener("click", extractSession);
  renderExtract();

  // `view` è la vista chiesta, `shown` quella disegnata; `point` il punto fissato.
  const freshState = (detail) => ({ loading: false, detail, chart: null, view: null, shown: null, point: null });

  // Con un'annotazione scritta a metà si chiede prima di lasciare la sessione.
  const mayLeave = () => window.areaAnnotazioni.confirmLeave();

  // Vince sempre l'ultimo comando: una risposta superata non cambia la schermata.
  async function openWith(hint, command, args) {
    clearError();
    const seq = ++openSeq;
    sessionState = { loading: true, hint };
    viewingList = false;
    renderSidebar();
    renderDetail();
    cursor.reset();
    $("cons-titolo").focus();
    let state = null;
    let failure = null;
    try {
      const detail = await invoke(command, args);
      state = freshState(detail);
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
    // Anche la vista rimasta senza risposta mentre si apriva l'altra sessione.
    if (sessionState && (!sessionState.chart || sessionState.stale)) await loadChart();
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
    sessionState = null;
    cursor.reset();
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
    window.areaEsporta.recording(registration.attiva);
    renderExtract();
    banner(view, pageError);
    if (liveCell) text(liveCell, liveText());
    // Avvio, stop e copia creata cambiano le cartelle: l'elenco si rilegge.
    const key = `${registration.attiva}|${registration.copia?.esito}`;
    if (recordingKey !== undefined && key !== recordingKey && listingLoaded) refreshListing();
    recordingKey = key;
  }

  $("nav-consultazione").addEventListener("click", enter);
  $("nav-registrazione").addEventListener("click", () => showArea("registrazione"));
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
  $("cons-annota").addEventListener("click", () => window.areaAnnotazioni.open(null));
  $("cons-annota-alle").addEventListener("click", () => window.areaAnnotazioni.open(loaded()?.point ?? null));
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
      // Resta la vista mostrata, o quella appena chiesta.
      loadChart();
    });
  }

  for (const name of AVERAGED) {
    for (const [id, event] of [[`cons-media-${name}`, "change"], [`cons-ampiezza-${name}`, "input"]]) {
      $(id).addEventListener(event, () => {
        renderAverage(name);
        loadChart();
      });
    }
    renderAverage(name);
  }

  durations().forEach((button, i) => {
    button.addEventListener("click", () =>
      zoom((view) => window.vista.go(view, view.start, window.vista.SPANS[i])),
    );
  });
  $("cons-prev").addEventListener("click", () => zoom((view) => window.vista.shift(view, -1)));
  $("cons-next").addEventListener("click", () => zoom((view) => window.vista.shift(view, 1)));
  $("cons-annulla-zoom").addEventListener("click", () => zoom(window.vista.undo));
  document.addEventListener("keydown", onKey);

  const { clock } = window.grafici;
  window.consultazione = {
    tick,
    notesChanged,
    formChanged,
    drawCharts,
    goTo,
    fromZip,
    averages,
    showsRmssd: () => hrvMetric === "rmssd" && hrvFiltered,
    showError,
    clock,
  };
})();
