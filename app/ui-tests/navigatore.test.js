"use strict";
// Il navigatore dei grafici: node --test app/ui-tests/*.test.js
const test = require("node:test");
const assert = require("node:assert/strict");
const nav = require("../ui/navigatore.js");

const HOUR = 3600000;
const night = { origin: 1_000_000, end: 1_000_000 + 8 * HOUR };
const at = (ms) => night.origin + ms;
const view = (from, length) => ({ start: at(from), stop: at(from + length) });

test("+ e - dimezzano e raddoppiano attorno al punto fissato visibile", () => {
  const hour = view(2 * HOUR, HOUR);
  const point = at(2 * HOUR + 600000);
  assert.deepEqual(nav.zoom(night, hour, 0.5, point), { start: point - 900000, stop: point + 900000 });
  assert.deepEqual(nav.zoom(night, hour, 2, point), { start: point - HOUR, stop: point + HOUR });
});

test("senza punto, o con il punto fuori vista, il passo di zoom è attorno al centro", () => {
  const hour = view(2 * HOUR, HOUR);
  const half = view(2 * HOUR + 900000, 1800000);
  assert.deepEqual(nav.zoom(night, hour, 0.5, null), half);
  assert.deepEqual(nav.zoom(night, hour, 0.5, at(6 * HOUR)), half);
});

test("lo zoom si ferma a 10 secondi e alla notte intera, senza uscirne", () => {
  assert.deepEqual(nav.zoom(night, view(HOUR, 15000), 0.5, null), view(HOUR + 2500, 10000));
  assert.deepEqual(nav.zoom(night, view(HOUR, 6 * HOUR), 2, null), view(0, 8 * HOUR));
  assert.deepEqual(nav.zoom(night, view(0, HOUR), 2, null), view(0, 2 * HOUR));
  // Una notte più corta di 10 secondi resta intera.
  assert.deepEqual(nav.zoom({ origin: 0, end: 5000 }, { start: 0, stop: 5000 }, 0.5, null), { start: 0, stop: 5000 });
});

test("il riquadro si sposta e si ingrandisce dai bordi, dentro la notte", () => {
  const hour = view(2 * HOUR, HOUR);
  assert.deepEqual(nav.drag(night, hour, "finestra", HOUR), view(3 * HOUR, HOUR));
  assert.deepEqual(nav.drag(night, hour, "finestra", -5 * HOUR), view(0, HOUR));
  assert.deepEqual(nav.drag(night, hour, "inizio", -HOUR), view(HOUR, 2 * HOUR));
  assert.deepEqual(nav.drag(night, hour, "fine", HOUR), view(2 * HOUR, 2 * HOUR));
  // I bordi non si scavalcano: restano almeno 10 secondi.
  assert.deepEqual(nav.drag(night, hour, "inizio", 2 * HOUR), view(3 * HOUR - 10000, 10000));
  assert.deepEqual(nav.drag(night, hour, "fine", -2 * HOUR), view(2 * HOUR, 10000));
  assert.deepEqual(nav.drag(night, hour, "fine", 9 * HOUR), view(2 * HOUR, 6 * HOUR));
});

const marks = [at(HOUR), at(3 * HOUR), at(5 * HOUR)];

test("voce precedente e successiva dal punto fissato, in tutta la notte", () => {
  const hour = view(3 * HOUR - 600000, HOUR);
  assert.equal(nav.neighbour(marks, hour, at(3 * HOUR), 1), at(5 * HOUR));
  assert.equal(nav.neighbour(marks, hour, at(3 * HOUR), -1), at(HOUR));
  assert.equal(nav.neighbour(marks, view(5 * HOUR, HOUR), at(5 * HOUR), 1), null);
});

test("senza un punto a video si parte dal tratto mostrato", () => {
  const whole = view(0, 8 * HOUR);
  assert.equal(nav.neighbour(marks, whole, null, 1), at(HOUR));
  assert.equal(nav.neighbour(marks, whole, null, -1), at(5 * HOUR));
  const middle = view(2 * HOUR, 2 * HOUR);
  assert.equal(nav.neighbour(marks, middle, at(7 * HOUR), 1), at(3 * HOUR));
  assert.equal(nav.neighbour(marks, middle, null, -1), at(3 * HOUR));
  assert.equal(nav.neighbour([], middle, null, 1), null);
});

test("il salto a una voce non cambia lo zoom: a video resta la vista, se no la centra", () => {
  const hour = view(2 * HOUR, HOUR);
  assert.deepEqual(nav.reveal(night, hour, at(2 * HOUR + 1000)), hour);
  assert.deepEqual(nav.reveal(night, hour, at(5 * HOUR)), view(4.5 * HOUR, HOUR));
  assert.deepEqual(nav.reveal(night, hour, at(0)), view(0, HOUR));
});

// Un DOM finto quanto basta per sapere in che ordine il pannello mette i comandi.
function finto() {
  const node = (tag) => ({
    tag, children: [], attrs: {}, dataset: {}, style: {}, textContent: "", className: "",
    classList: { add() {}, toggle() {} },
    append(...c) { this.children.push(...c); },
    setAttribute(k, v) { this.attrs[k] = v; },
    addEventListener() {},
  });
  return node;
}

test("l'ordine è Annota, Notte intera, +, -, <, >, miniatura", () => {
  const node = finto();
  global.document = { createElement: node };
  global.ResizeObserver = class { observe() {} };
  const root = node("div");
  nav(root, {});
  delete global.document;
  delete global.ResizeObserver;
  // I simboli sono disegnati, non scritti: al centro del pulsante per costruzione.
  const label = (el) => {
    if (!el.children.length) return el.textContent;
    assert.equal(el.textContent, "");
    assert.equal(el.attrs["aria-label"] !== undefined, true);
    assert.match(el.className, /navigatore-simbolo/);
    const [icona] = el.children;
    assert.equal(icona.attrs["aria-hidden"], "true");
    return icona.className.replace("avv-icona avv-icona--", "");
  };
  const names = (el) => (el.tag === "button" ? [label(el)]
    : el.className === "navigatore-striscia" ? ["miniatura"] : el.children.flatMap(names));
  assert.deepEqual(names(root), ["Annota", "Notte intera", "piu", "meno", "sinistra", "destra", "miniatura"]);
});

test("i tasti avanti e indietro parlano di avvenimenti", () => {
  const node = finto();
  global.document = { createElement: node };
  global.ResizeObserver = class { observe() {} };
  const root = node("div");
  nav(root, {});
  delete global.document;
  delete global.ResizeObserver;
  const nomi = (el) => [el.attrs["aria-label"], ...el.children.flatMap(nomi)];
  const tutti = nomi(root);
  assert.ok(tutti.includes("Avvenimento precedente"));
  assert.ok(tutti.includes("Avvenimento successivo"));
});
