"use strict";

// L'annotazione di Consultazione, nuova o da modificare, nella finestrella di annota.js.
(() => {
  const { invoke } = window.__TAURI__.core;
  const $ = (id) => document.getElementById(id);
  // L'inizio dei messaggi del motore per un file che non si riesce a scrivere.
  const WRITE_FAILED = "Non riesco a scrivere annotations.csv";

  let detail = null;
  let editing = null; // l'identificativo dell'annotazione in modifica
  let draft = null; // il tratto scelto sui grafici, in millisecondi
  // Gli istanti scelti sui grafici, finché il campo non è riscritto a mano: nell'ora
  // ripetuta il solo testo non dice quale passaggio.
  let chosen = { inizio: null, fine: null };
  let marked = null; // il tratto accanto a cui sta la finestrella, `{from, to}`
  let busy = false;
  let pending = null; // la sessione di cui si aspetta la risposta a un salvataggio
  let opener = null; // dove torna il focus alla chiusura
  let back = null; // chi ridà il focus a un pulsante che è stato ridisegnato
  let noticeTimer = null;

  const finestra = window.annota($("cons-finestrella"), {
    choices: [
      { label: "Risveglio", tipo: "awakening" },
      { label: "Movimento", tipo: "movement" },
    ],
    etichettaScelte: "Tipo",
    submit: save,
    cancel,
    edited,
  });
  const isOpen = () => finestra.isOpen();
  // Fino alla risposta la finestrella non cambia: ciò che si vede è ciò che si sta salvando.
  const locked = () => pending !== null && pending === detail;
  const clock = (ms) => window.consultazione.clock(ms, detail.fuso);

  function notice(content) {
    clearTimeout(noticeTimer);
    $("ann-esito").textContent = content;
    if (content) noticeTimer = setTimeout(() => ($("ann-esito").textContent = ""), 6000);
  }

  // Accanto al tratto scelto, senza coprirlo.
  function place() {
    if (isOpen() && marked) finestra.place(window.consultazione.locate(marked.from, marked.to));
  }

  // Riempie la finestrella: la riga `row` della tabella, o una nuova annotazione su `times`.
  function fill(row, times = null) {
    if (!isOpen()) {
      opener = document.activeElement;
      back = null;
    }
    editing = row?.nota ?? null;
    draft = times;
    chosen = { inizio: times?.from ?? null, fine: times?.to ?? null };
    marked = times ?? { from: row.ms, to: row.punto?.fine_ms ?? null };
    finestra.open({
      title: row ? "Modifica nota" : "Nuova nota",
      inizio: row ? row.ora : clock(times.from),
      fine: row ? row.fine ?? "" : times.to === null ? "" : clock(times.to),
      tipo: row ? row.codice : "",
      nota: row ? row.dettaglio : "",
    });
    finestra.lock(locked());
  }

  function show() {
    notice("");
    window.consultazione.formChanged();
    finestra.focus();
  }

  function hide() {
    if (!isOpen()) return;
    finestra.close();
    editing = draft = marked = null;
    window.consultazione.formChanged();
  }

  // Il focus torna alla riga modificata, o a chi ha aperto la finestrella se c'è ancora.
  function giveBack(id) {
    if (id !== null && window.registro.focusNote(id)) return;
    if (back?.()) return;
    // Senza chi l'ha aperta: "Annota" se è acceso, se no il primo grafico.
    const at = $("cons-annota");
    const fallback = at.disabled ? $("cons-grafico-battito").parentElement : at;
    const kept = opener?.isConnected && !opener.hidden && !opener.disabled && opener !== document.body;
    (kept ? opener : fallback).focus({ preventScroll: true });
  }

  // "Annota", il tasto A e il doppio clic.
  function open(ms) {
    if (!detail || detail.non_annotabile) return;
    // Ciò che si sta scrivendo resta.
    if (isOpen()) return finestra.focus();
    fill(null, { from: Math.floor(ms / 1000) * 1000, to: null });
    show();
  }

  // `true` se la finestrella mostra `row`.
  async function edit(row) {
    if (locked()) return;
    // Chi la modifica la vuole: la sua rimozione in attesa si annulla.
    window.avvenimenti.attese.ripristina(`notte:${detail.chiave}:${row.nota}`);
    // La riga già aperta non si ricarica: ciò che si è scritto resta.
    if (!isOpen() || row.nota !== editing) {
      if (!(await confirmLeave())) return;
      fill(row);
    }
    show();
    return true;
  }

  // Con la finestrella aperta un clic scrive l'inizio e svuota la fine, un trascinamento
  // riempie entrambi. `true` se il gesto è suo.
  function pick(from, to, end) {
    if (!isOpen()) return false;
    // Un trascinamento iniziato prima di "Salva" non scrive.
    if (locked()) return true;
    draft = marked = window.vista.picked(from, to, end);
    chosen = { inizio: draft.from, fine: draft.to };
    finestra.set({ inizio: clock(draft.from), fine: draft.to === null ? "" : clock(draft.to) });
    window.consultazione.formChanged();
    return true;
  }

  // Scritte a mano, le ore non sono più il tratto disegnato.
  function edited(name) {
    if (name === "nota") return;
    draft = null;
    chosen[name] = null;
    window.consultazione.formChanged();
  }

  // "Annulla" lascia la bozza; Esc, che si preme di riflesso, prima chiede.
  async function cancel(byKey) {
    if (locked() || (byKey && !(await confirmLeave()))) return;
    const id = editing;
    hide();
    giveBack(id);
  }

  async function save({ inizio, fine, tipo, nota }) {
    if (busy || !detail) return;
    busy = true;
    const target = detail;
    // Senza una scelta è una "Nota".
    const sent = { inizio, fine, tipo: tipo || "manual", nota };
    const exact = { inizioMs: chosen.inizio, fineMs: chosen.fine };
    const id = editing;
    const before = target.annotazioni.find((n) => n.id === id);
    finestra.error("");
    pending = target;
    finestra.lock(true);
    if (id !== null) window.avvenimenti.attese.ripristina(`notte:${target.chiave}:${id}`);
    try {
      const notes = await invoke("save_session_annotation", { chiave: target.chiave, id, ...sent, ...exact });
      pending = null;
      window.consultazione.notesChanged(target, notes);
      if (before && notes.find((n) => n.id === id)?.nota) window.notaNominata(target.nome, before.inizio, notes);
      if (target !== detail) return;
      hide();
      notice(`Nota delle ${inizio} salvata: è nella tabella e sui grafici.`);
      await window.registro.refresh();
      giveBack(id);
    } catch (error) {
      pending = null;
      if (target !== detail) return;
      const text = String(error);
      // Il file che non si scrive si riprova, un'ora sbagliata si corregge.
      finestra.error(text, text.startsWith(WRITE_FAILED));
      finestra.lock(false);
      place();
    } finally {
      // Il secondo clic di un doppio clic non conta.
      setTimeout(() => (busy = false), 500);
    }
  }

  // L'annotazione `id` non c'è più.
  function removed(id) {
    if (isOpen() && editing === id) hide();
  }

  // Prima di rimuovere `id`: la finestrella che lo modifica si chiude, ma una bozza si perde
  // solo se l'utente la scarta. `false`: la nota resta. Con un salvataggio in corso il testo
  // non si perde e non si chiede.
  async function release(id) {
    if (!isOpen() || editing !== id) return true;
    if (!locked() && !(await confirmLeave())) return false;
    hide();
    return true;
  }

  // Un'altra sessione, o nessuna.
  function session(next) {
    if (next === detail) return;
    hide();
    detail = next;
    notice("");
  }

  // `true` se si può lasciare la bozza: è pulita, o l'utente accetta di perderla.
  function confirmLeave() {
    if (!finestra.dirty()) return Promise.resolve(true);
    const dialog = $("finestra-modulo");
    dialog.returnValue = "";
    dialog.showModal();
    return new Promise((resolve) => {
      dialog.addEventListener("close", () => resolve(dialog.returnValue === "scarta"), { once: true });
    });
  }

  window.addEventListener("resize", place);

  window.areaAnnotazioni = { session, open, edit, pick, release, removed, place, isOpen, confirmLeave, draft: () => draft };
})();
