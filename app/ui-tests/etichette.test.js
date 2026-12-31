"use strict";
// Le etichette su una riga sola: node --test app/ui-tests/*.test.js
const test = require("node:test");
const assert = require("node:assert/strict");
const etichette = require("../ui/etichette.js");

const count = (n) => 10 + 6 * String(n).length;
const item = (x, label, w = 50) => ({ x, w, label });

test("le etichette lontane restano scritte, in ordine di posizione", () => {
  assert.deepEqual(etichette([item(200, "b"), item(20, "a")], 600, count), [
    { x: 20, left: 20, w: 50, labels: ["a"] },
    { x: 200, left: 200, w: 50, labels: ["b"] },
  ]);
});

test("quelle troppo vicine diventano un numero, con dentro i loro testi", () => {
  assert.deepEqual(etichette([item(100, "a"), item(120, "b"), item(130, "c"), item(400, "d")], 600, count), [
    { x: 100, left: 100, w: 16, labels: ["a", "b", "c"] },
    { x: 400, left: 400, w: 50, labels: ["d"] },
  ]);
});

test("un gruppo nato a destra che arriva sul precedente lo assorbe", () => {
  const found = etichette([item(10, "a"), item(70, "b", 300), item(90, "c")], 600, count);
  assert.deepEqual(found.map((g) => g.labels), [["a"], ["b", "c"]]);
});

test("al bordo destro restano dentro il grafico", () => {
  assert.equal(etichette([item(590, "a")], 600, count)[0].left, 550);
  const found = etichette([item(500, "a"), item(590, "b")], 600, count);
  assert.deepEqual(found.map((g) => g.labels), [["a", "b"]]);
});

test("lo schema: prima la riga dei trattini, sotto quella delle scritte, poi il riquadro", () => {
  assert.equal(etichette.BAR_TOP + etichette.BAR_HIGH <= etichette.MARKS, true);
  assert.equal(etichette.PLOT_TOP, etichette.MARKS + etichette.NAMES);
});

test("il numero sotto il puntatore si cerca solo nella riga delle scritte", () => {
  const groups = etichette([item(100, "a"), item(110, "b")], 600, count);
  const y = etichette.MARKS + 8;
  assert.equal(etichette.at(groups, 105, y), groups[0]);
  assert.equal(etichette.at(groups, 105, etichette.MARKS - 4), null);
  assert.equal(etichette.at(groups, 300, y), null);
  assert.equal(etichette.at(etichette([item(100, "a")], 600, count), 105, y), null);
});

test("il trattino disegnato è alto quanto quello che il puntatore cerca", () => {
  assert.equal(etichette.BAR_HIGH, require("../ui/vista.js").MARK_HIGH);
});
