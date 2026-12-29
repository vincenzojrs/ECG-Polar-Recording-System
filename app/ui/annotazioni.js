"use strict";

// Lo strumento Annotazioni di Postprocessing: modulo, grafico ed elenco della sessione aperta.
(() => {
  const { invoke } = window.__TAURI__.core;
  const $ = (id) => document.getElementById(id);
  const FIELDS = ["inizio", "fine", "tipo", "nota"];
  const CONFIRMED = "Confermata a mano";
  const EMPTY = { inizio: "", fine: "", tipo: "awakening", nota: "" };
  // L'inizio dei messaggi del motore per un file che non si riesce a scrivere.
  const WRITE_FAILED = "Non riesco a scrivere annotations.csv";

  let detail = null;
  let editing = null; // l'identificativo dell'annotazione in modifica
  let removing = null; // quello in attesa di conferma
  let pristine = EMPTY; // il modulo com'era prima di scriverci
  let failed = ""; // il salvataggio non riuscito, mostrato in testa
  let busy = false;
  let pending = null; // la sessione di cui si aspetta la risposta a un salvataggio
  let chart = null;
  let chartFailed = false;
  let asked = 0;
  let selection = null;

  const values = () => Object.fromEntries(FIELDS.map((name) => [name, $(`ann-${name}`).value]));
  const same = (a, b) => FIELDS.every((name) => a[name] === b[name]);
  const dirty = () => Boolean(detail) && !same(values(), pristine);
  // Fino alla risposta il modulo non cambia: ciò che si vede è ciò che si sta salvando.
  const locked = () => pending !== null && pending === detail;
  const active = () => !$("area-postprocessing").hidden && !$("ann-vista").hidden;

  function message(id, content) {
    $(id).hidden = !content;
    $(id).textContent = content;
  }

  // Riempie il modulo, per una nuova annotazione o per modificare `row`.
  function fill(row) {
    editing = row?.id ?? null;
    const next = row ? { inizio: row.inizio, fine: row.fine ?? "", tipo: row.codice, nota: row.nota ?? "" } : EMPTY;
    for (const name of FIELDS) $(`ann-${name}`).value = next[name];
    // Ciò che i campi tengono davvero: un tipo sconosciuto o un a capo non fanno "non salvato".
    pristine = values();
    failed = "";
    message("ann-errore", "");
    renderForm();
  }

  function renderForm() {
    $("ann-titolo-modulo").textContent = editing === null ? "Nuova annotazione" : "Modifica annotazione";
    $("ann-salva").textContent = failed ? "Riprova" : "Salva";
    const blocked = detail?.non_annotabile ?? "";
    message("ann-bloccata", blocked);
    $("ann-form").hidden = Boolean(blocked);
    // Sola lettura e non spenti: il focus resta dov'è.
    for (const name of ["inizio", "fine", "nota"]) $(`ann-${name}`).readOnly = locked();
    for (const option of $("ann-tipo").options) option.disabled = locked() && !option.selected;
  }

  function heading() {
    if (failed) return ["Annotazione non salvata", failed, true];
    return ["Annotazioni", "Trascina sul grafico per scegliere un intervallo, oppure scrivi inizio e fine nel modulo.", false];
  }

  function button(label, name, onClick) {
    const element = document.createElement("button");
    element.type = "button";
    element.textContent = label;
    if (name) element.setAttribute("aria-label", name);
    element.addEventListener("click", onClick);
    return element;
  }

  const rowButton = (id, action) => $("ann-righe").querySelector(`[data-id="${id}"] [data-azione="${action}"]`);

  function actions(row) {
    const box = document.createElement("div");
    box.className = "azioni";
    const add = (action, element) => {
      element.dataset.azione = action;
      box.append(element);
    };
    if (removing === row.id) {
      add("conferma", button("Conferma rimozione", "", (e) => {
        // Il secondo clic di un doppio clic su "Rimuovi" non conferma.
        if (e.detail <= 1) remove(row.id);
      }));
      add("annulla", button("Annulla", "", () => ask(null, row.id)));
    } else {
      add("modifica", button("Modifica", `Modifica annotazione delle ${row.inizio}`, () => edit(row)));
      add("rimuovi", button("Rimuovi", `Rimuovi annotazione delle ${row.inizio}`, () => ask(row.id, row.id)));
    }
    return box;
  }

  function renderList() {
    const list = detail.annotazioni;
    const blocked = Boolean(detail.non_annotabile);
    // Di un file che non si legge non si sa quante siano: non è zero.
    const unknown = blocked && list.length === 0;
    const manual = list.filter((row) => row.modificabile).length;
    // Le anomalie confermate non sono né note manuali né righe automatiche.
    const automatic = list.filter((row) => !row.modificabile && row.origine !== CONFIRMED).length;
    for (const [id, count] of [["ann-manuali", manual], ["ann-automatiche", automatic]]) {
      $(id).className = unknown ? "soft" : "big";
      $(id).textContent = unknown ? "non disponibile" : String(count);
    }
    message("ann-vuoto", list.length ? "" : unknown ? "Annotazioni non disponibili." : "Nessuna annotazione in questa sessione. Creane una dal modulo o trascinando su un grafico.");
    $("ann-tabella").hidden = list.length === 0;
    $("ann-righe").replaceChildren(...list.map((row) => {
      const tr = document.createElement("tr");
      tr.dataset.id = row.id;
      const th = document.createElement("th");
      th.scope = "row";
      th.textContent = row.inizio;
      tr.append(th);
      for (const cell of [row.fine ?? "-", row.tipo, row.nota ?? "-", row.origine]) {
        tr.insertCell().textContent = cell;
      }
      const last = tr.insertCell();
      if (row.origine === CONFIRMED) last.textContent = "Si annulla in Anomalie";
      else if (!row.modificabile) last.textContent = "Tratto automatico";
      else if (!blocked) last.append(actions(row));
      return tr;
    }));
  }

  // La riga `id` chiede conferma; con `null` torna com'era. `row` è quella da cui si parte.
  function ask(id, row) {
    removing = id;
    message("ann-errore-elenco", "");
    renderList();
    rowButton(row, id === null ? "rimuovi" : "conferma").focus();
  }

  async function edit(row) {
    if (locked()) return;
    // La riga già nel modulo non si ricarica: ciò che si è scritto resta.
    if (row.id !== editing) {
      if (!(await confirmLeave())) return;
      fill(row);
    }
    window.areaPost.render();
    $("ann-inizio").focus();
  }

  // L'elenco nuovo vale per la sessione a cui è stato chiesto, anche se non è più a video.
  function apply(target, list) {
    target.annotazioni = list;
    window.consultazione.notesChanged(target);
    if (target !== detail) return false;
    window.areaPost.notesChanged();
    renderList();
    load();
    return true;
  }

  async function save(event) {
    event.preventDefault();
    if (busy || !detail || detail.non_annotabile) return;
    busy = true;
    const target = detail;
    const sent = values();
    const id = editing;
    message("ann-errore", "");
    pending = target;
    renderForm();
    try {
      const list = await invoke("save_session_annotation", { chiave: target.chiave, id, ...sent });
      pending = null;
      removing = null;
      if (!apply(target, list)) return;
      fill(null);
      window.areaPost.render();
      (id === null ? $("ann-inizio") : rowButton(id, "modifica"))?.focus();
    } catch (error) {
      pending = null;
      if (target !== detail) return;
      const text = String(error);
      failed = text.startsWith(WRITE_FAILED) ? text : "";
      message("ann-errore", failed ? "" : text);
      renderForm();
      window.areaPost.render();
    } finally {
      // Come altrove: il secondo clic di un doppio clic non conta.
      setTimeout(() => (busy = false), 500);
    }
  }

  async function remove(id) {
    if (busy) return;
    busy = true;
    const target = detail;
    const at = target.annotazioni.findIndex((row) => row.id === id);
    try {
      const list = await invoke("remove_session_annotation", { chiave: target.chiave, id });
      removing = null;
      message("ann-errore-elenco", "");
      if (!apply(target, list)) return;
      if (editing === id) fill(null);
      window.areaPost.render();
      // Il focus passa alla riga vicina, la successiva se c'è.
      const near = [...list.slice(at), ...list.slice(0, at).reverse()].find((row) => row.modificabile);
      (near ? rowButton(near.id, "modifica") : $("ann-inizio")).focus();
    } catch (error) {
      if (target === detail) message("ann-errore-elenco", String(error));
    } finally {
      busy = false;
    }
  }

  function draw() {
    const name = $("ann-segnale").value;
    $("ann-titolo-grafico").textContent = $("ann-segnale").selectedOptions[0].textContent;
    message("ann-nota-hrv", name === "hrv" ? (chart?.nota_hrv ?? "") : "");
    window.consultazione.paint($("ann-grafico"), $("ann-stato-grafico"), name, chart, {
      failed: chartFailed,
      fuso: detail?.fuso,
      selection,
    });
  }

  // Tutta la notte. Vale l'ultima richiesta.
  async function load() {
    if (!detail || !active()) {
      chart = null;
      ++asked;
      return;
    }
    const order = ++asked;
    const columns = window.consultazione.columns($("ann-grafico"));
    try {
      const found = await invoke("session_chart", {
        da: null,
        a: null,
        colonne: columns > 0 ? columns : 800,
        valore: "rmssd",
        filtrati: true,
      });
      if (order !== asked) return;
      chart = { ...found, metric: "rmssd" };
      chartFailed = false;
      message("ann-errore-grafico", "");
    } catch (error) {
      if (order !== asked) return;
      chart = null;
      chartFailed = true;
      message("ann-errore-grafico", String(error));
    }
    draw();
  }

  // Un'altra sessione, o nessuna: modulo ed elenco ripartono.
  function session(next) {
    detail = next;
    removing = null;
    chart = null;
    chartFailed = false;
    ++asked;
    for (const id of ["ann-errore-elenco", "ann-errore-grafico"]) message(id, "");
    fill(null);
    if (detail) renderList();
  }

  function show() {
    renderForm();
    if (chart) draw();
    else {
      draw();
      load();
    }
  }

  // `true` se si può lasciare il modulo: è pulito, o l'utente accetta di perderlo.
  function confirmLeave() {
    if (!dirty()) return Promise.resolve(true);
    const dialog = $("finestra-modulo");
    dialog.returnValue = "";
    dialog.showModal();
    return new Promise((resolve) => {
      dialog.addEventListener("close", () => resolve(dialog.returnValue === "scarta"), { once: true });
    });
  }

  $("ann-form").addEventListener("submit", save);
  $("ann-annulla").addEventListener("click", () => {
    if (locked()) return;
    fill(null);
    window.areaPost.render();
    $("ann-inizio").focus();
  });
  $("ann-segnale").addEventListener("change", draw);

  // Un clic scrive l'inizio e svuota la fine; un trascinamento riempie entrambi.
  window.consultazione.draggable(
    $("ann-grafico"),
    () => (detail && !detail.non_annotabile && !locked() ? chart : null),
    (next) => {
      selection = next;
      draw();
    },
    (from, to) => {
      // Un trascinamento iniziato prima di "Salva" non scrive.
      if (!chart || locked()) return;
      // Secondi interi, senza uscire dalla notte.
      const last = Math.floor(chart.a_ms / 1000);
      const clock = (second) => window.consultazione.clock(second * 1000, detail.fuso);
      const start = Math.min(last, Math.floor(Math.min(from, to ?? from) / 1000));
      const end = to === null ? start : Math.min(last, Math.ceil(Math.max(from, to) / 1000));
      $("ann-inizio").value = clock(start);
      $("ann-fine").value = end > start ? clock(end) : "";
    },
  );

  // Nuovo disegno quando cambia la larghezza (anche al ritorno sull'area) o il tema.
  let drawnWidth = 0;
  new ResizeObserver(([entry]) => {
    const width = entry.contentRect.width;
    if (width && width !== drawnWidth) draw();
    drawnWidth = width;
  }).observe($("ann-vista"));
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => detail && draw());

  // Lo strumento Anomalie ha scritto in annotations.csv.
  function notesChanged(target) {
    if (target !== detail) return;
    removing = null;
    chart = null;
    ++asked;
    renderList();
  }

  window.areaAnnotazioni = { session, show, heading, confirmLeave, notesChanged };
})();
