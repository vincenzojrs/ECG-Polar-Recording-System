"use strict";

// Il modulo dell'annotazione di Consultazione: nuova o modifica, in basso.
(() => {
  const { invoke } = window.__TAURI__.core;
  const $ = (id) => document.getElementById(id);
  const FIELDS = ["inizio", "fine", "tipo", "nota"];
  const EMPTY = { inizio: "", fine: "", tipo: "awakening", nota: "" };
  // L'inizio dei messaggi del motore per un file che non si riesce a scrivere.
  const WRITE_FAILED = "Non riesco a scrivere annotations.csv";

  let detail = null;
  let editing = null; // l'identificativo dell'annotazione in modifica
  let pristine = EMPTY; // il modulo com'era prima di scriverci
  let draft = null; // il tratto scelto sui grafici, in millisecondi
  // Gli istanti scelti sui grafici, finché il campo non è riscritto a mano: nell'ora
  // ripetuta il solo testo non dice quale passaggio.
  let chosen = { inizio: null, fine: null };
  let busy = false;
  let pending = null; // la sessione di cui si aspetta la risposta a un salvataggio
  let opener = null; // dove torna il focus alla chiusura
  let noticeTimer = null;

  const isOpen = () => !$("ann-form").hidden;
  const values = () => Object.fromEntries(FIELDS.map((name) => [name, $(`ann-${name}`).value]));
  const same = (a, b) => FIELDS.every((name) => a[name] === b[name]);
  const dirty = () => isOpen() && !same(values(), pristine);
  // Fino alla risposta il modulo non cambia: ciò che si vede è ciò che si sta salvando.
  const locked = () => pending !== null && pending === detail;
  const clock = (ms) => window.consultazione.clock(ms, detail.fuso);

  function notice(content) {
    clearTimeout(noticeTimer);
    $("ann-esito").textContent = content;
    if (content) noticeTimer = setTimeout(() => ($("ann-esito").textContent = ""), 6000);
  }

  // `failed` distingue il file che non si scrive, che si riprova, da un'ora sbagliata.
  function showError(content, failed = false) {
    $("ann-errore").hidden = !content;
    $("ann-errore-titolo").hidden = !failed;
    $("ann-errore-testo").textContent = content;
    $("ann-salva").textContent = failed ? "Riprova" : "Salva";
  }

  function lock() {
    // Sola lettura e non spenti: il focus resta dov'è.
    for (const name of ["inizio", "fine", "nota"]) $(`ann-${name}`).readOnly = locked();
    for (const option of $("ann-tipo").options) option.disabled = locked() && !option.selected;
  }

  // Riempie il modulo, per una nuova annotazione o per modificare `row` della tabella.
  function fill(row, start = "") {
    editing = row?.nota ?? null;
    const next = row
      ? { inizio: row.ora, fine: row.fine ?? "", tipo: row.codice, nota: row.dettaglio }
      : { ...EMPTY, inizio: start };
    for (const name of FIELDS) $(`ann-${name}`).value = next[name];
    chosen = { inizio: null, fine: null };
    // Ciò che i campi tengono davvero: un tipo sconosciuto o un a capo non fanno "non salvato".
    pristine = values();
    $("ann-titolo-modulo").textContent = editing === null ? "Nuova annotazione" : "Modifica annotazione";
    showError("");
    lock();
  }

  function show() {
    if (!isOpen()) opener = document.activeElement;
    $("ann-form").hidden = false;
    notice("");
    window.consultazione.formChanged();
    $("ann-inizio").focus({ preventScroll: true });
  }

  function hide() {
    if (!isOpen()) return;
    $("ann-form").hidden = true;
    editing = draft = null;
    window.consultazione.formChanged();
  }

  // Il focus torna alla riga modificata, o a chi ha aperto il modulo se c'è ancora.
  function giveBack(id) {
    if (id !== null && window.registro.focusNote(id)) return;
    // Senza chi l'ha aperto: "Annota alle" se c'è, se no il primo grafico.
    const at = $("cons-annota-alle");
    const fallback = at.hidden ? $("cons-grafico-battito").parentElement : at;
    const back = opener?.isConnected && !opener.hidden && opener !== document.body ? opener : fallback;
    back.focus({ preventScroll: true });
  }

  // "Annota alle" e il doppio clic.
  function open(ms) {
    if (!detail || detail.non_annotabile) return;
    // Ciò che si sta scrivendo resta.
    if (isOpen()) return $("ann-inizio").focus({ preventScroll: true });
    const start = Math.floor(ms / 1000) * 1000;
    fill(null, clock(start));
    draft = { from: start, to: null };
    chosen.inizio = start;
    show();
  }

  // `true` se il modulo mostra `row`.
  async function edit(row) {
    if (locked()) return;
    // La riga già nel modulo non si ricarica: ciò che si è scritto resta.
    if (!isOpen() || row.nota !== editing) {
      if (!(await confirmLeave())) return;
      fill(row);
      draft = null;
    }
    show();
    return true;
  }

  // Con il modulo aperto un clic scrive l'inizio e svuota la fine, un trascinamento
  // riempie entrambi. `true` se il gesto è del modulo.
  function pick(from, to, end) {
    if (!isOpen()) return false;
    // Un trascinamento iniziato prima di "Salva" non scrive.
    if (locked()) return true;
    draft = window.vista.picked(from, to, end);
    chosen = { inizio: draft.from, fine: draft.to };
    $("ann-inizio").value = clock(draft.from);
    $("ann-fine").value = draft.to === null ? "" : clock(draft.to);
    window.consultazione.formChanged();
    return true;
  }

  async function save(event) {
    event.preventDefault();
    if (busy || !detail) return;
    busy = true;
    const target = detail;
    const sent = values();
    const exact = { inizioMs: chosen.inizio, fineMs: chosen.fine };
    const id = editing;
    showError("");
    pending = target;
    lock();
    try {
      const notes = await invoke("save_session_annotation", { chiave: target.chiave, id, ...sent, ...exact });
      pending = null;
      window.consultazione.notesChanged(target, notes);
      if (target !== detail) return;
      hide();
      notice(`Annotazione delle ${sent.inizio} salvata: è nella tabella e sui grafici.`);
      await window.registro.refresh();
      giveBack(id);
    } catch (error) {
      pending = null;
      if (target !== detail) return;
      const text = String(error);
      showError(text, text.startsWith(WRITE_FAILED));
      lock();
    } finally {
      // Il secondo clic di un doppio clic non conta.
      setTimeout(() => (busy = false), 500);
    }
  }

  // L'annotazione `id` non c'è più.
  function removed(id) {
    if (isOpen() && editing === id) hide();
  }

  // Un'altra sessione, o nessuna.
  function session(next) {
    if (next === detail) return;
    hide();
    detail = next;
    notice("");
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
    const id = editing;
    hide();
    giveBack(id);
  });
  // Scritte a mano, le ore non sono più il tratto disegnato.
  for (const name of ["inizio", "fine"]) {
    $(`ann-${name}`).addEventListener("input", () => {
      draft = null;
      chosen[name] = null;
      window.consultazione.formChanged();
    });
  }

  window.areaAnnotazioni = { session, open, edit, pick, removed, isOpen, confirmLeave, draft: () => draft };
})();
