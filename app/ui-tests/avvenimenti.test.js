"use strict";
// Gli avvenimenti della notte: node --test app/ui-tests/*.test.js
const test = require("node:test");
const assert = require("node:assert/strict");
global.window = { etichette: require("../ui/etichette.js") };
const avv = require("../ui/avvenimenti.js");

const voce = (famiglia, da_ms, a_ms = null, testo = famiglia) => ({ famiglia, da_ms, a_ms, testo });

test("le famiglie sono quattro, sempre in questo ordine", () => {
  assert.deepEqual(avv.FAMIGLIE.map(([, nome]) => nome), ["Rilevati", "Tuoi", "Sospetto", "Assente"]);
  assert.deepEqual(avv.conta([], 0, 100), { rilevati: 0, tuoi: 0, sospetto: 0, assente: 0 });
});

test("si contano per famiglia solo quelli del tratto visibile", () => {
  const voci = [
    voce("rilevati", 150, 160), voce("rilevati", 500, 600), voce("tuoi", 120),
    voce("sospetto", 90, 110), voce("assente", 0, 1000),
  ];
  assert.deepEqual(avv.conta(voci, 100, 200), { rilevati: 1, tuoi: 1, sospetto: 1, assente: 1 });
});

test("ai bordi: la fine è esclusa, un istante al primo millisecondo è dentro", () => {
  const dentro = (da, a) => avv.nelTratto([voce("tuoi", da, a)], 100, 200).length;
  assert.equal(dentro(100, null), 1);
  assert.equal(dentro(199, null), 1);
  assert.equal(dentro(200, null), 0);
  assert.equal(dentro(99, null), 0);
  assert.equal(dentro(50, 100), 0);
  assert.equal(dentro(200, 300), 0);
  assert.equal(dentro(50, 101), 1);
  // Un tratto che non dura nulla vale come un istante.
  assert.equal(dentro(100, 100), 1);
});

const geo = { da: 0, a: 1000, sinistra: 50, larghezza: 1000, alto: 48, altezza: 100 };

test("il motivo si legge solo sulle zone di sospetto e assente", () => {
  const voci = [
    voce("sospetto", 100, 200, "Saturazione"), voce("assente", 150, 300, "Interruzione"),
    voce("tuoi", 400, 500, "Acqua"), voce("rilevati", 600, 700, "Breve"),
  ];
  assert.equal(avv.motivo(voci, geo, 160, 60), "Saturazione");
  assert.equal(avv.motivo(voci, geo, 220, 60), "Saturazione\nInterruzione");
  assert.equal(avv.motivo(voci, geo, 500, 60), null);
  assert.equal(avv.motivo(voci, geo, 700, 60), null);
  // Fuori dal riquadro del segnale niente.
  assert.equal(avv.motivo(voci, geo, 160, 10), null);
});

// Un contesto di disegno che annota i rettangoli riempiti.
function tela() {
  const fatti = [];
  const g = new Proxy({ fillStyle: "", measureText: (t) => ({ width: t.length * 6 }) }, {
    get: (o, k) => (k in o ? o[k] : (...args) => fatti.push([k, o.fillStyle, ...args])),
  });
  return { g, fatti };
}

test("le barrette stanno in alto, larghe almeno 4 px, e portano la loro voce", () => {
  const { g } = tela();
  const { barrette, scritte } = avv.sopra(g, [voce("rilevati", 100, 101), voce("tuoi", 500, null, "Acqua")], geo, (t) => t);
  assert.deepEqual(barrette.map((b) => [b.x, b.w, b.famiglia]), [[150, 4, "rilevati"]]);
  assert.deepEqual(scritte.map((s) => s.labels[0].label), ["Acqua"]);
});

test("il sospetto va sotto la curva, l'assente sopra e la copre", () => {
  const voci = [voce("sospetto", 100, 200), voce("assente", 300, 400)];
  const sotto = tela();
  avv.sfondo(sotto.g, voci, geo, (t) => t);
  assert.ok(sotto.fatti.some(([k]) => k === "clip"));
  assert.ok(!sotto.fatti.some(([k, stile]) => k === "fillRect" && stile === "--dato-passato"));
  const sopra = tela();
  avv.sopra(sopra.g, voci, geo, (t) => t);
  assert.deepEqual(
    sopra.fatti.filter(([k, stile]) => k === "fillRect" && stile === "--dato-passato").map((f) => f.slice(2)),
    [[350, 48, 100, 100]],
  );
});

test("nella miniatura solo le zone grigie", () => {
  const { g, fatti } = tela();
  avv.miniatura(g, [voce("sospetto", 10, 20), voce("tuoi", 30, 40), voce("assente", 50, 50)], (ms) => ms, 36, (t) => t);
  assert.deepEqual(fatti.filter(([k]) => k === "fillRect").map((f) => f.slice(2)), [[10, 0, 10, 36], [50, 0, 1, 36]]);
});
