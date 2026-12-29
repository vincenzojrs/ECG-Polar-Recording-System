"use strict";

// La vista dei grafici: quale tratto della notte si guarda. Tempi in millisecondi, senza DOM.
(() => {
  const SPANS = ["all", 3600000, 600000, 300000, 120000, 30000, 10000];
  const SHORTEST = 10000;

  const night = (origin, end) => ({ origin, end, start: origin, stop: end, history: [] });

  // La vista di `span` (o "all") da `start`, dentro la notte. Se non cambia nulla è la stessa.
  function go(state, start, span, remember = true) {
    const total = state.end - state.origin;
    const length = span === "all" ? total : Math.min(total, Math.max(SHORTEST, Math.round(span)));
    const from = Math.max(state.origin, Math.min(state.end - length, Math.round(start)));
    if (from === state.start && from + length === state.stop) return state;
    const history = remember ? [...state.history, [state.start, state.stop]].slice(-50) : state.history;
    return { ...state, start: from, stop: from + length, history };
  }

  // Spostarsi non è uno zoom: "Annulla zoom" non lo ripercorre.
  function shift(state, direction) {
    const length = state.stop - state.start;
    return go(state, state.start + direction * 0.8 * length, length, false);
  }

  function undo(state) {
    if (!state.history.length) return state;
    const [start, stop] = state.history.at(-1);
    return { ...state, start, stop, history: state.history.slice(0, -1) };
  }

  const whole = (state) => go(state, state.origin, "all");

  // Il punto fissato dopo un passo da tastiera: resta nella vista, così si vede.
  // Da fuori vista si riparte dal centro.
  function step(state, point, direction) {
    const by = Math.max(1000, Math.round((state.stop - state.start) / 100));
    const from = point >= state.start && point <= state.stop ? point : Math.round((state.start + state.stop) / 2);
    return Math.max(state.start, Math.min(state.stop, from + direction * by));
  }

  // Il valore di una curva disegnata `{tratti: [[ms, min, max]]}` all'istante `ms`, lungo
  // la linea: da max di un punto a min del successivo. Fuori dai tratti non c'è.
  function meanAt(curve, ms) {
    for (const part of curve?.tratti ?? []) {
      if (ms < part[0][0] || ms > part.at(-1)[0]) continue;
      const next = part.findIndex((p) => p[0] >= ms);
      const [at, low, high] = part[next];
      if (at === ms) return (low + high) / 2;
      const [before, , from] = part[next - 1];
      return from + ((low - from) * (ms - before)) / (at - before);
    }
    return null;
  }

  const AROUND = 120000;
  // I due minuti attorno a `ms`.
  const around = (state, ms) => go(state, ms - AROUND / 2, AROUND);

  // Gli istanti scelti sul grafico per un'annotazione: secondi interi, senza superare
  // `end`, la fine della vista. `to` è nullo per un istante.
  function picked(from, to, end) {
    const last = Math.floor(end / 1000);
    const start = Math.min(last, Math.floor(Math.min(from, to ?? from) / 1000));
    const stop = to === null ? start : Math.min(last, Math.ceil(Math.max(from, to) / 1000));
    return { from: start * 1000, to: stop > start ? stop * 1000 : null };
  }

  // Le righe della tabella sotto un filtro: "all" o una categoria.
  const rowsOf = (rows, filter) =>
    rows.filter((row) => (filter === "all" ? row.categoria !== "scartata" : row.categoria === filter));

  // La proposta da decidere dopo `row`, o la più vicina prima.
  function nextProposal(rows, row) {
    const at = rows.indexOf(row);
    const waiting = (other) => other.origine === "Suggerita" && other.proposta !== null;
    return rows.slice(at + 1).find(waiting) ?? rows.slice(0, Math.max(at, 0)).reverse().find(waiting);
  }

  // Le ampiezze delle medie mobili, come si leggono accanto allo slider.
  const seconds = (s) => [s >= 60 && `${Math.floor(s / 60)} min`, s % 60 && `${s % 60} s`].filter(Boolean).join(" ");
  // Ogni finestra HRV copre 5 minuti.
  const windows = (n) => `${n} finestre, ${n * 5} min`;

  const vista = { SPANS, night, go, shift, undo, whole, step, around, picked, rowsOf, nextProposal, meanAt, seconds, windows };
  if (typeof module === "object") module.exports = vista;
  else window.vista = vista;
})();
