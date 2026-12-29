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

  const vista = { SPANS, night, go, shift, undo, whole, step };
  if (typeof module === "object") module.exports = vista;
  else window.vista = vista;
})();
