"use strict";

(() => {
  const { invoke } = window.__TAURI__.core;
  const $ = (id) => document.getElementById(id);

  const SUPERSEDED = "Richiesta superata da un comando successivo.";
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
  let chartDrawer = null;
  let listSeq = 0;
  let openSeq = 0;
  let chartSeq = 0;
  let choosing = false;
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

  function sessionStatusLabel(detail) {
    const fromZip =
      detail.titolo === "Aperta da archivio ZIP" ||
      detail.altri.some((a) => a.titolo === "Aperta da archivio ZIP");
    return fromZip ? `${detail.stato}, da ZIP` : detail.stato;
  }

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
    const cons = name === "consultazione";
    $("area-consultazione").hidden = !cons;
    $("area-registrazione").hidden = cons;
    for (const area of ["registrazione", "consultazione"]) {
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
      btn.setAttribute(
        "aria-label",
        riga.data ? `Apri la sessione del ${riga.data}` : `Apri la sessione ${riga.nome}`,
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

  function renderChartBox(statusId, curva, loading, formatBound) {
    const status = $(statusId);
    if (loading) {
      status.hidden = false;
      text(status, "Caricamento...");
      return;
    }
    if (chartDrawer) return;
    status.hidden = false;
    if (!curva || curva.tratti.length === 0) {
      text(status, "Nessun dato");
      return;
    }
    const pts = curva.tratti.reduce((acc, t) => acc + t.length, 0);
    text(status, `Dati caricati (${pts} punti, ${formatBound(curva.basso)} - ${formatBound(curva.alto)})`);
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

  function renderCharts() {
    const loading = !sessionState || sessionState.loading || !sessionState.chart;
    const chart = sessionState && !sessionState.loading ? sessionState.chart : null;

    $("cons-hrv-controlli").hidden = loading;
    text($("cons-hrv-titolo"), METRIC_LABELS[hrvMetric]);
    $("cons-hrv-nota-rr").hidden = loading || hrvMetric !== "mean_rr";
    text($("cons-hrv-nota-rr"), chart?.nota_rr_medio ?? "da R-R grezzi");

    if (!loading && chart && chartDrawer) {
      chartDrawer(chart, {
        detail: sessionState.detail,
        metric: hrvMetric,
        filtered: hrvFiltered,
      });
    } else {
      const intFmt = (v) => String(Math.round(v));
      const ecgFmt = (v) => v.toFixed(2);
      renderChartBox("cons-stato-battito", chart?.battito, loading, intFmt);
      renderChartBox("cons-stato-rr", chart?.rr, loading, intFmt);
      renderChartBox("cons-stato-hrv", chart?.hrv, loading, intFmt);
      renderChartBox("cons-stato-ecg", chart?.ecg, loading, ecgFmt);
    }

    renderHrvTable(chart);
  }

  function renderEventsAndNotes(detail) {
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

      $("cons-intervallo").classList.add("spento");
      $("cons-intervallo-spento").hidden = false;
      $("cons-intervallo-attivo").hidden = true;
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

    $("cons-intervallo").classList.remove("spento");
    $("cons-intervallo-spento").hidden = true;
    $("cons-intervallo-attivo").hidden = false;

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
      updateIntervalControls(sessionState.chart, sessionState.range.da === null);
    } else {
      $("cons-errore-intervallo").hidden = true;
      $("cons-da").value = d.inizio;
      $("cons-a").value = d.fine;
    }
    renderCharts();
  }

  function updateIntervalControls(chart, isFull) {
    const d = sessionState.detail;
    const full = sessionState.fullRange;
    $("cons-da").value = isFull ? d.inizio : formatSessionTime(chart.da_ms, d.fuso);
    $("cons-a").value = isFull ? d.fine : formatSessionTime(chart.a_ms, d.fuso);

    const spanMs = chart.a_ms - chart.da_ms;
    const atFull =
      full && chart.da_ms - full.da_ms < 1000 && full.a_ms - chart.a_ms < 1000;
    if (atFull) {
      $("cons-ampiezza").value = "all";
    } else if (Math.abs(spanMs - 3_600_000) <= 1000) {
      $("cons-ampiezza").value = "3600";
    } else if (Math.abs(spanMs - 300_000) <= 1000) {
      $("cons-ampiezza").value = "300";
    }

    $("cons-prev").disabled = !full || chart.da_ms - full.da_ms < 1000;
    $("cons-next").disabled = !full || full.a_ms - chart.a_ms < 1000;
  }

  async function loadChart(da, a) {
    if (!sessionState || sessionState.loading) return;
    const state = sessionState;
    const oSeq = openSeq;
    const cSeq = ++chartSeq;
    try {
      const chart = await invoke("session_chart", {
        da,
        a,
        colonne: 800,
        valore: hrvMetric,
        filtrati: hrvFiltered,
      });
      if (oSeq !== openSeq || cSeq !== chartSeq) return;
      $("cons-errore-intervallo").hidden = true;
      text($("cons-errore-intervallo"), "");
      state.chart = chart;
      state.range = { da, a };
      if (da === null && a === null) state.fullRange = { da_ms: chart.da_ms, a_ms: chart.a_ms };
      updateIntervalControls(chart, da === null && a === null);
      renderCharts();
    } catch (err) {
      if (oSeq !== openSeq || cSeq !== chartSeq) return;
      if (state.chart === null) {
        showError(err);
      } else {
        $("cons-errore-intervallo").hidden = false;
        text($("cons-errore-intervallo"), String(err));
      }
    }
  }

  function render() {
    renderSidebar();
    if (sessionState) renderDetail();
    renderListing();
  }

  async function refreshListing() {
    const seq = ++listSeq;
    try {
      const res = await invoke("list_sessions");
      if (seq !== listSeq) return;
      listing = res;
    } catch (err) {
      if (seq !== listSeq || String(err) === SUPERSEDED) return;
      listing = null;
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
    }
  }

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

  const openSession = (riga) => openWith(riga, "open_session", { id: riga.id });

  function openLast() {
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
  function banner(view) {
    const r = view.registrazione;
    const autoStop = !r.attiva && view.collegamento === "chiusa";
    const copyFailed = r.copie_fallite.length > 0;
    const shown = r.attiva || autoStop || r.errore !== null || copyFailed;
    const box = $("avviso-registrazione");
    const hadFocus = box.contains(document.activeElement);
    hide(box, !shown);
    if (!shown) {
      if (hadFocus) $("cons-titolo-pagina").focus();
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
      title = "Sessione salvata, copia con scarto non riuscita";
    } else if (problem && view.stato.titolo !== title) {
      title = `${title} - ${view.stato.titolo}`;
    }
    text($("avviso-reg-titolo"), title);
    const lines = [
      ["avviso-reg-durata", r.attiva && r.durata !== null ? `Durata ${duration(r.durata)}` : ""],
      ["avviso-reg-scarto", r.attiva && r.scarto !== null ? `Scarto ${signed(r.scarto)}` : ""],
      ["avviso-reg-dettaglio", r.attiva ? (problem ? countdown(r) : "") : (r.errore ?? "")],
    ];
    for (const [id, value] of lines) {
      hide($(id), !value);
      text($(id), value);
    }
  }

  // Ogni 200 ms: tocca solo l'avviso e la durata della riga in registrazione.
  function tick(view) {
    registration = view.registrazione;
    banner(view);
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
      if (sessionState?.range) loadChart(sessionState.range.da, sessionState.range.a);
    });
  }

  window.consultazione = { tick };
})();
