"use strict";
// La finestrella dell'annotazione: node --test app/ui-tests/*.test.js
const test = require("node:test");
const assert = require("node:assert/strict");
const annota = require("../ui/annota.js");

const view = { width: 1120, height: 760 };
const size = { width: 320, height: 400 };
const point = (x, top = 200) => ({ left: x, right: x, top });

test("la finestrella si apre a sinistra del cursore", () => {
  assert.deepEqual(annota.position(point(700), size, view), { x: 368, y: 200 });
});

test("a destra solo se a sinistra non c'è spazio", () => {
  assert.equal(annota.position(point(200), size, view).x, 212);
});

test("resta dentro la finestra", () => {
  assert.equal(annota.position(point(700, 600), size, view).y, 352);
  assert.equal(annota.position(point(700, -90), size, view).y, 8);
});

test("con un tratto largo sta dal lato con più posto, senza uscire", () => {
  assert.equal(annota.position({ left: 250, right: 1000, top: 200 }, size, view).x, 8);
  assert.equal(annota.position({ left: 150, right: 850, top: 200 }, size, view).x, 792);
});

test("si sposta solo se coprirebbe il punto", () => {
  const current = { x: 368, y: 200 };
  assert.deepEqual(annota.position(point(900, 50), size, view, current), current);
  assert.deepEqual(annota.position(point(500), size, view, current), { x: 168, y: 200 });
});

test("una scelta rapida mette la parola nel testo, dove sta il cursore", () => {
  assert.deepEqual(annota.insert("", "Picco", 0, 0), { text: "Picco", caret: 5 });
  assert.deepEqual(annota.insert("dopo", "Picco", 4, 4), { text: "dopo Picco", caret: 10 });
  assert.deepEqual(annota.insert("a b", "Nota", 2, 2), { text: "a Nota b", caret: 6 });
});
