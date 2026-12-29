"use strict";

// L'area Shift: l'anteprima e la copia della sessione aperta in Consultazione.
(() => {
  const { invoke } = window.__TAURI__.core;
  const $ = (id) => document.getElementById(id);
  const PREVIEW_TEXT = "Allinea la linea del tempo dei dati, non sincronizza gli apparecchi.";
  const ONLY_COMPLETED = "Lo Shift accetta solo sessioni completate.";

  let state = null; // la sessione di Consultazione: null | { loading } | { detail }
  let detail = null;
  // Il testo del campo; `null` è l'inizio della sessione.
  let typed = null;
  let preview = null;
  let asked = 0;
  // L'ultima copia, e il numero di quella vista a video o già superata.
  let progress = null;
  let seen = null;
  let dismissed = null;
  let recording = false;
  let busy = false;
  let polling = false;
  let failure = "";

  function text(element, value) {
    if (element.textContent !== value) element.textContent = value;
  }

  // Un valore mancante si scrive, non si mostra come zero.
  function value(id, content, big = "") {
    $(id).className = content === null ? "soft" : big;
    text($(id), content ?? "non disponibile");
  }

  function show(id, message) {
    $(id).hidden = !message;
    text($(id), message);
  }

  const running = () => progress?.stato === "in_corso";
  // La copia da mostrare: quella di questa sessione, finché non si cambia un valore.
  const mine = () =>
    progress && preview && progress.chiave === preview.chiave && progress.numero !== dismissed ? progress : null;

  function heading(copy) {
    if (copy?.stato === "in_corso") return ["info", "Creazione della copia...", "La sessione originale resta invariata."];
    if (copy?.stato === "creata") return ["info", "Copia creata", "La sessione originale è invariata."];
    if (copy?.stato === "fallita") {
      const reason = copy.motivo.replace(/\.?$/, ".");
      return ["alert", "Copia non creata", `Motivo: ${reason} Nessuna cartella parziale è stata lasciata; l'originale è intatto.`];
    }
    if (preview.stato === "interrotta") return ["warn", "Sessione interrotta: non si può spostare", ONLY_COMPLETED];
    if (preview.stato === "non_completata") return ["warn", "Sessione non completata: non si può spostare", ONLY_COMPLETED];
    if (preview.stato === "zip") {
      return ["warn", "Sessione aperta da ZIP", "La copia nasce accanto all'originale: estrai prima l'archivio in una cartella."];
    }
    if (preview.gia_applicato) {
      return ["warn", "Scarto già applicato", `Questa sessione è già una copia con scarto ${preview.gia_applicato}. Un nuovo scarto si somma a quello. Sleep Guardian legge lo scarto dalla sessione e non lo applica una seconda volta.`];
    }
    return ["info", "Anteprima", PREVIEW_TEXT];
  }

  function note(copy) {
    if (recording) return "Durante una registrazione non si creano copie.";
    if (running() && !copy) return "Una copia è già in corso.";
    if (preview.stato === "scarto_zero") {
      return "Scarto zero: non c'è niente da copiare. Con il filtro R-R attivo la copia si può creare.";
    }
    return preview.in_totale && !copy ? `In totale ${preview.in_totale}.` : "";
  }

  function render() {
    const ready = Boolean(detail && preview);
    $("shift-sessione").hidden = !ready;
    $("shift-nessuna").hidden = ready;
    const loading = Boolean(state?.loading || (detail && !preview));
    text($("shift-nessuna-titolo"), loading ? "Caricamento della sessione..." : "Nessuna sessione aperta");
    $("shift-nessuna-testo").hidden = $("shift-vai-consultazione").hidden = loading;
    if (!ready) return;

    const copy = mine();
    const [level, title, body] = heading(copy);
    $("shift-stato").className = `msg stato-pannello ${level}`;
    text($("shift-livello"), { info: "Informazione", warn: "Attenzione", alert: "Allarme" }[level]);
    text($("shift-titolo"), title);
    text($("shift-testo"), body);
    text($("shift-giorno"), preview.giorno);

    value("shift-scarto", preview.scarto, "big");
    text($("shift-nuovo"), preview.nuovo_inizio ?? "non disponibile");
    const focused = document.activeElement;
    $("shift-crea").hidden = preview.stato === "zip";
    $("shift-crea").disabled = preview.stato !== "pronta" || recording || running();
    text($("shift-crea"), copy?.stato === "fallita" ? "Riprova" : "Crea copia");
    show("shift-nota", note(copy));
    show("shift-errore", failure);

    $("shift-avanzamento").hidden = copy?.stato !== "in_corso";
    if (copy?.stato === "in_corso") {
      text($("shift-percentuale"), `${copy.percentuale} %`);
      $("shift-progresso").value = copy.percentuale;
    }
    const made = copy?.stato === "creata";
    $("shift-riuscita").hidden = !made;
    if (made) {
      text($("shift-creata"), copy.cartella);
      $("shift-esclusi-box").hidden = copy.rr_esclusi === null;
      text($("shift-esclusi"), String(copy.rr_esclusi ?? ""));
    }
    // Visto solo se l'area è a video: altrimenti l'esito aspetta.
    if (copy && !running() && !$("area-shift").hidden) seen = copy.numero;
    $("shift-consultazione").hidden = preview.stato !== "interrotta";

    const locked = ["interrotta", "non_completata", "zip"].includes(preview.stato) || copy?.stato === "in_corso";
    $("shift-inizio").disabled = $("shift-filtro").disabled = locked;
    const invalid = preview.stato === "data_non_valida";
    $("shift-inizio").setAttribute("aria-invalid", String(invalid));
    text($("shift-formato"), invalid ? "Inserisci una data e un'ora valide: gg/mm/aaaa, hh:mm:ss." : "Formato gg/mm/aaaa, hh:mm:ss");
    text($("shift-fuso"), preview.fuso);

    text($("shift-nome"), preview.sessione);
    text($("shift-stato-sessione"), preview.stato_sessione);
    value("shift-durata", preview.durata);
    text($("shift-fascia"), preview.fascia);
    // A copia creata il nome vero può avere un "-2".
    const folder = made ? copy.cartella : preview.cartella;
    value("shift-cartella", folder, "forte path");
    text($("shift-cartella-nota"), folder === null ? "Non verrà creata nessuna cartella." : "Nasce accanto alla sessione di partenza, che resta invariata.");

    const when = preview.gia_applicato ? "attuale" : "originale";
    text($("shift-etichetta-inizio"), `Inizio ${when}`);
    text($("shift-etichetta-fine"), `Fine ${when}`);
    value("shift-originale-inizio", preview.inizio, "big");
    value("shift-originale-fine", preview.fine, "big");
    value("shift-nuovo-inizio", preview.nuovo_inizio, "big");
    value("shift-nuova-fine", preview.nuova_fine, "big");

    // Il comando con il focus si è spento: il focus va al titolo.
    if (focused === $("shift-crea") && ($("shift-crea").disabled || $("shift-crea").hidden)) $("shift-titolo").focus();
  }

  async function load() {
    if (!detail) return;
    const order = ++asked;
    try {
      const found = await invoke("shift_preview", { nuovoInizio: typed, filtro: $("shift-filtro").checked });
      if (order !== asked) return;
      preview = found;
      if (typed === null && preview) $("shift-inizio").value = preview.campo;
    } catch (error) {
      failure = String(error);
    }
    render();
  }

  async function poll() {
    if (polling) return;
    polling = true;
    const before = running() ? progress.numero : null;
    try {
      progress = await invoke("shift_progress");
      render();
    } finally {
      polling = false;
    }
    // A copia finita il focus va al comando che serve ora.
    const done = mine();
    const here = [document.body, $("shift-titolo")].includes(document.activeElement);
    if (before !== done?.numero || running() || !here || $("area-shift").hidden) return;
    $(done.stato === "creata" ? "shift-mostra" : "shift-crea").focus();
  }

  function session(next) {
    state = next;
    const opened = next && !next.loading ? next.detail : null;
    if (opened !== detail) {
      detail = opened;
      typed = preview = null;
      ++asked;
      failure = "";
      $("shift-filtro").checked = false;
      $("shift-inizio").value = "";
      // Un esito già visto non torna alla riapertura.
      if (progress && progress.numero === seen) dismissed = seen;
      load();
    }
    render();
  }

  function enter() {
    render();
    load();
    poll();
  }

  function tick(view) {
    const active = view.registrazione.attiva;
    if (active !== recording) {
      recording = active;
      render();
    }
    if (running()) poll();
  }

  // Un valore cambiato riporta all'anteprima: si scarta solo l'esito di questa sessione.
  function changed() {
    const copy = mine();
    if (copy && !running()) dismissed = copy.numero;
    failure = "";
    load();
  }

  $("shift-inizio").addEventListener("input", () => {
    typed = $("shift-inizio").value;
    changed();
  });
  $("shift-filtro").addEventListener("change", changed);

  // Come in Registrazione: il secondo clic di un doppio clic non conta.
  $("shift-crea").addEventListener("click", async () => {
    if (busy || !preview) return;
    busy = true;
    failure = "";
    $("shift-titolo").focus();
    try {
      await invoke("shift_create", {
        chiave: preview.chiave,
        nuovoInizio: $("shift-inizio").value,
        filtro: $("shift-filtro").checked,
      });
      dismissed = null;
      await poll();
    } catch (error) {
      failure = String(error);
    } finally {
      render();
      setTimeout(() => (busy = false), 500);
    }
  });

  $("shift-mostra").addEventListener("click", async () => {
    failure = "";
    try {
      await invoke("shift_reveal");
    } catch (error) {
      failure = String(error);
    }
    render();
  });

  window.areaShift = { session, enter, tick };
})();
