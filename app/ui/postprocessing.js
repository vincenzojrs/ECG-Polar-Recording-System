"use strict";

// L'area Postprocessing: gli strumenti sulla sessione aperta in Consultazione, e la
// media mobile. Le annotazioni stanno in annotazioni.js, le anomalie in anomalie.js, l'esportazione
// in esportazione.js.
(() => {
  const { invoke } = window.__TAURI__.core;
  const $ = (id) => document.getElementById(id);
  const CHARTS = ["battito", "rr", "hrv"];
  const GAPS = "Le interruzioni restano vuote.";
  const INVALID = "I tratti segnati Dati non validi non entrano nella media.";
  // Il numero di interruzioni manca quando gli eventi sono illeggibili.
  const EVENTS_LOST = "Eventi illeggibili: i tratti non validi possono mancare e la media può includerli.";

  let state = null; // la sessione di Consultazione: null | { loading } | { detail }
  let detail = null;
  // Il grafico disegnato, con le scelte con cui è stato chiesto.
  let chart = null;
  let failed = false;
  let asked = 0;
  let tool = "media"; // "media" | "annotazioni" | "anomalie" | "esporta"

  function text(element, value) {
    if (element.textContent !== value) element.textContent = value;
  }

  // Un valore mancante si scrive, non si mostra come zero.
  function value(id, content, big = "big") {
    $(id).className = content === null ? "soft" : big;
    text($(id), content === null ? "non disponibile" : String(content));
  }

  const active = () => !$("area-postprocessing").hidden && tool === "media";
  // ZIP e sessioni interrotte non si annotano: lo strumento si spegne. Le anomalie di
  // uno ZIP si guardano; quelle di una sessione interrotta no.
  const annotatable = () => detail.stato !== "Interrotta" && !window.consultazione.fromZip(detail);
  const available = (name) =>
    name === "annotazioni" ? annotatable() : name === "media" || detail.stato !== "Interrotta";

  function draw() {
    for (const name of CHARTS) {
      window.consultazione.paint($(`post-grafico-${name}`), $(`post-stato-${name}`), name, chart, {
        failed,
        fuso: detail?.fuso,
      });
    }
  }

  function heading() {
    if (tool === "annotazioni") return window.areaAnnotazioni.heading();
    if (tool === "esporta") return window.areaEsportazione.heading();
    if (tool === "anomalie" && !window.consultazione.fromZip(detail)) {
      return ["Anomalie", "Un valore viene proposto quando si allontana dalla mediana mobile della stessa notte."];
    }
    if (detail.stato === "Interrotta") {
      return ["Sessione interrotta", "Puoi vedere la media mobile. Annotazioni, anomalie ed esportazione non sono disponibili per una sessione interrotta."];
    }
    if (window.consultazione.fromZip(detail)) {
      return ["Sessione aperta da ZIP", "Per annotare o decidere sulle anomalie estrai prima l'archivio. Media mobile ed esportazione restano disponibili."];
    }
    return ["Media mobile", "Linea sottile: originale. Linea spessa: media mobile."];
  }

  function renderCharts() {
    const seconds = chart && { 30: "30 secondi", 60: "1 minuto", 300: "5 minuti" }[chart.secondi];
    for (const name of CHARTS) {
      const width = name === "hrv" ? chart && `${chart.finestre_media} finestre` : seconds;
      text($(`post-media-${name}`), width ? `Media mobile: ${width}` : "");
    }
    const metric = chart?.metric ?? $("post-hrv-valore").value;
    text($("post-hrv-titolo"), `HRV - ${$("post-hrv-valore").querySelector(`[value="${metric}"]`).textContent}`);
    $("post-hrv-nota-rr").hidden = !chart || metric !== "mean_rr";
    text($("post-hrv-nota-rr"), chart?.nota_rr_medio ?? "");
    draw();
  }

  function render() {
    $("post-sessione").hidden = $("post-strumenti").hidden = !detail;
    $("post-nessuna").hidden = Boolean(detail);
    const loading = Boolean(state?.loading);
    text($("post-nessuna-titolo"), loading ? "Caricamento della sessione..." : "Nessuna sessione aperta");
    $("post-nessuna-testo").hidden = $("post-vai-consultazione").hidden = loading;
    if (!detail) return;

    for (const name of ["annotazioni", "anomalie", "esporta"]) {
      $(`post-strumento-${name}`).disabled = !available(name);
    }
    if (!available(tool)) tool = "media";
    for (const name of ["media", "annotazioni", "anomalie", "esporta"]) {
      $(`post-strumento-${name}`).setAttribute("aria-pressed", String(tool === name));
    }
    const notes = tool === "annotazioni";
    const anomalies = tool === "anomalie";
    const exporting = tool === "esporta";
    for (const id of ["ann-modulo", "ann-vista", "ann-conteggi", "ann-dove"]) $(id).hidden = !notes;
    for (const id of ["anom-fianco", "anom-vista", "anom-conteggi", "anom-dove"]) $(id).hidden = !anomalies;
    for (const id of ["post-media-fianco", "post-grafici", "post-legenda", "post-battito-card"]) {
      $(id).hidden = notes || anomalies || exporting;
    }
    $("post-conteggi").hidden = anomalies;
    for (const id of ["exp-crea", "exp-fianco", "exp-vista", "exp-conteggi"]) $(id).hidden = !exporting;
    $("post-consultazione").hidden = exporting;
    if (notes || anomalies || exporting) $("post-errore").hidden = true;

    const [title, body, alert] = heading();
    $("post-pannello").className = alert ? "msg stato-pannello alert" : "msg stato-pannello";
    text($("post-livello"), alert ? "Allarme" : "Informazione");
    text($("post-titolo"), title);
    const media = `${body} ${GAPS} ${detail.interruzioni === null ? EVENTS_LOST : INVALID}`;
    // Anche la mediana delle anomalie dipende dai tratti non validi.
    const lost = tool === "anomalie" && detail.interruzioni === null;
    const missed = EVENTS_LOST.replace("media", "mediana");
    text($("post-testo"), tool === "media" ? media : lost ? `${body} ${missed}` : body);
    text($("post-giorno"), detail.giorno);
    value("post-durata", detail.durata);
    text($("post-inizio"), `Ora di inizio: ${detail.inizio}`);
    text($("post-sessione-data"), `${detail.data}, ${detail.inizio}`);
    text($("post-cartella"), detail.nome);
    value("post-battito-medio", detail.battito_medio === null ? null : `${detail.battito_medio} bpm`);
    value("post-interruzioni", detail.interruzioni);
    $("post-in-totale-box").hidden = detail.in_totale === null;
    text($("post-in-totale"), detail.in_totale ?? "");
    renderCharts();
    window.areaEsportazione.render(exporting);
  }

  // Si calcola solo ad area a video. Vale l'ultima richiesta.
  async function load() {
    if (!detail || !active()) return;
    const order = ++asked;
    const columns = window.consultazione.columns($("post-grafico-battito"));
    const metric = $("post-hrv-valore").value;
    const secondi = Number($("post-secondi").value);
    const finestre = Number($("post-finestre").value);
    try {
      const found = await invoke("session_average", {
        colonne: columns > 0 ? columns : 800,
        valore: metric,
        filtrati: $("post-hrv-filtrati").value === "true",
        secondi,
        finestre,
      });
      if (order !== asked) return;
      chart = { ...found, metric, secondi, finestre_media: finestre };
      failed = false;
      $("post-errore").hidden = true;
    } catch (error) {
      if (order !== asked) return;
      failed = true;
      chart = null;
      $("post-errore").hidden = false;
      text($("post-errore"), String(error));
    }
    renderCharts();
  }

  function session(next) {
    state = next;
    const opened = next && !next.loading ? next.detail : null;
    if (opened !== detail) {
      detail = opened;
      chart = null;
      failed = false;
      ++asked;
      $("post-errore").hidden = true;
      window.areaAnnotazioni.session(detail);
      window.areaAnomalie.session(detail);
      window.areaEsportazione.session(detail);
      render();
      show();
      return;
    }
    render();
  }

  // Si calcola ciò che serve allo strumento a video.
  function show() {
    if (tool === "annotazioni") window.areaAnnotazioni.show();
    else if (tool === "anomalie") window.areaAnomalie.show();
    else if (tool === "esporta") window.areaEsportazione.show();
    else if (!chart) load();
  }

  function enter(next = tool) {
    tool = next;
    render();
    show();
  }

  // La media si ricalcola quando torna a video.
  function notesChanged() {
    chart = null;
    ++asked;
  }

  $("post-strumento-media").addEventListener("click", () => enter("media"));
  $("post-strumento-annotazioni").addEventListener("click", () => enter("annotazioni"));
  $("post-strumento-anomalie").addEventListener("click", () => enter("anomalie"));
  $("post-strumento-esporta").addEventListener("click", () => enter("esporta"));

  for (const id of ["post-secondi", "post-finestre", "post-hrv-valore", "post-hrv-filtrati"]) {
    $(id).addEventListener("change", load);
  }

  // Nuovo disegno quando cambia la larghezza (anche al ritorno sull'area) o il tema.
  let drawnWidth = 0;
  new ResizeObserver(([entry]) => {
    const width = entry.contentRect.width;
    if (width && width !== drawnWidth) draw();
    drawnWidth = width;
  }).observe($("post-grafici"));
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => detail && draw());

  window.areaPost = { session, enter, render, notesChanged };
})();
