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

  let host = {
    isActive: () => false,
    showArea: () => {},
    recordingDuration: () => null,
  };

  let listing = null;
  let listingLoaded = false;
  let listingDirty = false;
  let sessionState = null; // null | { loading: true, hint } | { loading: false, detail, chart, fullRange }
  let activeView = "grafici";
  let hrvMetric = "rmssd";
  let hrvFiltered = true;
  let hrvTableVisible = true;

  let listSeq = 0;
  let openSeq = 0;
  let chartSeq = 0;
  let chartDrawer = null;

  function text(el, value) {
    if (el.textContent !== value) el.textContent = value;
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

  function updateVisibility() {
    const inSession = sessionState !== null;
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

    const recDur = host.recordingDuration();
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

      let durText = riga.durata ?? "non disponibile";
      if (riga.stato === "In registrazione") {
        const liveDur = riga.durata ?? recDur;
        durText = liveDur ? `${liveDur}, in corso` : "in corso";
      }
      tr.insertCell().textContent = durText;
      tr.insertCell().textContent = riga.stato;
      tr.insertCell().textContent = riga.note.length ? riga.note.join(", ") : "-";

      const actionCell = tr.insertCell();
      const btn = document.createElement("button");
      btn.type = "button";
      btn.textContent = "Apri";
      btn.disabled = !riga.apribile;
      btn.setAttribute(
        "aria-label",
        riga.data ? `Apri la sessione del ${riga.data}` : `Apri la sessione ${riga.nome}`,
      );
      btn.addEventListener("click", () => openSession(riga));
      actionCell.append(btn);
      return tr;
    });
    $("cons-righe").replaceChildren(...rows);
  }

  function focusCurrentRoot() {
    if (!host.isActive()) return;
    if (sessionState) {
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
    activeView = view;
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

      setActiveView("grafici");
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
      sessionState.chart = chart;
      if (da === null && a === null) {
        sessionState.fullRange = { da_ms: chart.da_ms, a_ms: chart.a_ms };
      }
      updateIntervalControls(chart, da === null && a === null);
      renderCharts();
    } catch (err) {
      if (oSeq !== openSeq || cSeq !== chartSeq) return;
      const msg = String(err);
      if (!msg || msg === SUPERSEDED) return;
      if ($("cons-intervallo-attivo").hidden) {
        showError(msg);
      } else {
        $("cons-errore-intervallo").hidden = false;
        text($("cons-errore-intervallo"), msg);
      }
    }
  }

  async function refreshListing({ focus = false } = {}) {
    const seq = ++listSeq;
    try {
      const res = await invoke("list_sessions");
      if (seq !== listSeq) return;
      clearError();
      listing = res;
      listingLoaded = true;
      listingDirty = false;
      renderListing();
      if (focus) focusCurrentRoot();
    } catch (err) {
      if (seq !== listSeq) return;
      listingLoaded = true;
      renderListing();
      showError(err);
    }
  }

  async function chooseSessions(zip) {
    const seq = ++listSeq;
    try {
      const res = await invoke("choose_sessions", { zip });
      if (seq !== listSeq || res === null) return;
      clearError();
      listing = res;
      listingLoaded = true;
      listingDirty = false;
      if (sessionState !== null) {
        ++openSeq;
        ++chartSeq;
        sessionState = null;
        renderSidebar();
      }
      renderListing();
      focusCurrentRoot();
    } catch (err) {
      if (seq !== listSeq) return;
      showError(err);
    }
  }

  async function finishOpen(seq, promise) {
    try {
      const detail = await promise;
      if (seq !== openSeq) return;
      clearError();
      sessionState = { loading: false, detail, chart: null, fullRange: null };
      renderSidebar();
      renderDetail();
      await loadChart(null, null);
      if (seq !== openSeq) return;
      if (host.isActive()) $("cons-titolo").focus();
    } catch (err) {
      if (seq !== openSeq) return;
      const msg = String(err);
      if (msg === SUPERSEDED) return;
      sessionState = null;
      renderSidebar();
      renderListing();
      if (!listingLoaded) await refreshListing();
      showError(msg);
      focusCurrentRoot();
    }
  }

  async function openSession(riga) {
    clearError();
    const seq = ++openSeq;
    ++chartSeq;
    sessionState = { loading: true, hint: riga };
    renderSidebar();
    renderDetail();
    if (host.isActive()) $("cons-titolo").focus();
    await finishOpen(seq, invoke("open_session", { id: riga.id }));
  }

  async function openLast() {
    clearError();
    host.showArea("consultazione");
    const seq = ++openSeq;
    ++chartSeq;
    sessionState = { loading: true, hint: null };
    renderSidebar();
    renderDetail();
    $("cons-titolo").focus();
    await finishOpen(seq, invoke("open_last"));
  }

  async function returnToList() {
    clearError();
    ++openSeq;
    ++chartSeq;
    // "Torna all'elenco" leaves the session open in Rust and in the sidebar?
    // Wait: brief chapter 4 says "'Torna all'elenco' e 'Apri cartella...' mostrano l'elenco
    // e lasciano aperta la sessione corrente finché non se ne sceglie un'altra."
    // Let's handle viewing the list while keeping session open if already loaded!
    // Wait: in `updateVisibility()`, `inSession` was checking `sessionState !== null`.
    // Let's keep `viewingList` distinct from `sessionState`!
  }
})();
