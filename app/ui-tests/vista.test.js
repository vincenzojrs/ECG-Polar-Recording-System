"use strict";
// La vista dei grafici: node --test app/ui-tests/*.test.js
const test = require("node:test");
const assert = require("node:assert/strict");
const vista = require("../ui/vista.js");
const { go, night } = vista;

const HOUR = 3600000;
const s = night(1_000_000, 1_000_000 + 8 * HOUR);
const short = night(0, 5000);
const width = (state) => state.stop - state.start;

test("la vista minima è 10 secondi", () => assert.equal(width(go(s, s.origin, 1000)), 10000));
test("la vista non esce dalla notte", () => {
  assert.equal(go(s, s.end - 1000, 60000).stop, s.end);
  assert.equal(go(s, 0, 60000).start, s.origin);
});
test("notte più corta della durata: resta intera", () => assert.equal(width(go(short, 0, HOUR)), short.end - short.origin));
test("le durate del brief", () => assert.deepEqual(vista.SPANS, ["all", 3600000, 600000, 300000, 120000, 30000, 10000]));
test("Indietro e Avanti spostano dell'80%", () => {
  const view = go(s, s.origin, 100000);
  assert.equal(vista.shift(view, 1).start, s.origin + 80000);
  assert.equal(vista.shift(vista.shift(view, 1), -1).start, s.origin);
});
test("spostarsi non è uno zoom: non entra in Annulla zoom", () => {
  const view = go(s, s.origin, 100000);
  assert.equal(vista.shift(view, 1).history.length, 1);
});
test("Annulla zoom torna alla vista di prima", () => {
  const hour = go(s, s.origin + HOUR, HOUR);
  assert.equal(width(vista.undo(go(s, s.origin, 10000))), width(s));
  assert.deepEqual(vista.undo(go(hour, hour.start, 10000)), hour);
  assert.equal(vista.undo(s), s);
});
test("la storia tiene 50 viste", () => {
  let view = s;
  for (let i = 1; i <= 60; i++) view = go(view, s.origin + i * 1000, 10000);
  assert.equal(view.history.length, 50);
});
test("Notte intera si può annullare; sulla notte intera non fa nulla", () => {
  const view = go(s, s.origin + HOUR, HOUR);
  assert.equal(width(vista.whole(view)), width(s));
  assert.deepEqual(vista.undo(vista.whole(view)), { ...view, history: view.history });
  assert.equal(vista.whole(s), s);
});
test("Maiusc e frecce spostano il punto di 1/100 della vista, almeno 1 s, dentro la notte", () => {
  const view = go(s, s.origin, HOUR);
  assert.equal(vista.step(view, s.origin + 60000, 1), s.origin + 96000);
  assert.equal(vista.step(go(s, s.origin, 10000), s.origin + 5000, -1), s.origin + 4000);
  assert.equal(vista.step(view, s.origin, -1), s.origin);
});
test("il punto spostato da tastiera resta nella vista", () => {
  const view = go(s, s.origin + HOUR, HOUR);
  assert.equal(vista.step(view, view.stop - 1000, 1), view.stop);
  assert.equal(vista.step(view, view.start + 1000, -1), view.start);
});
test("un punto fuori vista riparte dal centro", () => {
  const view = go(s, s.origin + HOUR, HOUR);
  const center = view.start + HOUR / 2;
  assert.equal(vista.step(view, s.origin, 1), center + 36000);
  assert.equal(vista.step(view, s.end, -1), center - 36000);
});

// Due tratti separati da un'interruzione; la seconda colonna del primo ha minimo e massimo.
const curve = { tratti: [[[1000, 60, 60], [2000, 62, 64], [3000, 66, 66]], [[8000, 70, 70]]] };
test("la media al cursore è quella della linea disegnata", () => {
  assert.equal(vista.meanAt(curve, 1000), 60);
  assert.equal(vista.meanAt(curve, 1500), 61);
  assert.equal(vista.meanAt(curve, 2000), 63);
  assert.equal(vista.meanAt(curve, 2500), 65);
  assert.equal(vista.meanAt(curve, 3000), 66);
  assert.equal(vista.meanAt(curve, 8000), 70);
});
test("dove la media non è disegnata non ha valore", () => {
  for (const ms of [0, 3001, 5000, 7999, 9000]) assert.equal(vista.meanAt(curve, ms), null);
  assert.equal(vista.meanAt({ tratti: [] }, 1000), null);
  assert.equal(vista.meanAt(undefined, 1000), null);
});
test("le ampiezze si scrivono in secondi, minuti o finestre", () => {
  assert.deepEqual([10, 60, 90, 300].map(vista.seconds), ["10 s", "1 min", "1 min 30 s", "5 min"]);
  assert.equal(vista.windows(3), "3 finestre, 15 min");
  assert.equal(vista.windows(9), "9 finestre, 45 min");
});
