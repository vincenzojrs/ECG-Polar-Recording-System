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

// Un DOM finto quanto basta per aprire la finestrella; `tutti()` sono i nodi creati.
function finestrella(options) {
  const creati = [];
  const nodo = (tag) => ({
    tag, children: [], attributi: {}, ascolti: {}, style: {}, className: "", textContent: "", value: "", hidden: false,
    append(...figli) { this.children.push(...figli); },
    setAttribute(k, v) { this.attributi[k] = v; },
    addEventListener(tipo, fn) { this.ascolti[tipo] = fn; },
  });
  const prima = global.document;
  global.document = { createElement: (tag) => (creati.push(nodo(tag)), creati.at(-1)), addEventListener() {} };
  const finestra = annota(nodo("div"), options);
  global.document = prima;
  const gruppo = creati.find((n) => n.className === "annota-scelte");
  return { finestra, creati, gruppo };
}
const scelte = [{ label: "Apnea", tipo: "apnea" }, { label: "Risveglio", tipo: "risveglio" }];

test("le scelte rapide hanno l'etichetta scritta sopra, che dà il nome al gruppo", () => {
  const { finestra, gruppo } = finestrella({ choices: scelte, etichettaScelte: "Tipo" });
  const figli = finestra.element.children;
  const etichetta = figli[figli.indexOf(gruppo) - 1];
  assert.equal(etichetta.textContent, "Tipo");
  assert.equal(gruppo.attributi["aria-labelledby"], etichetta.id);
  assert.ok(etichetta.id);
  assert.equal(gruppo.attributi["aria-label"], undefined);
});

test("senza etichettaScelte il gruppo si chiama Scelte rapide e non c'è testo", () => {
  const { finestra, gruppo, creati } = finestrella({ choices: scelte });
  assert.equal(gruppo.attributi["aria-label"], "Scelte rapide");
  assert.equal(creati.some((n) => n.className === "annota-etichetta"), false);
  assert.ok(finestra.element.children.includes(gruppo));
});

test("una nota nuova non suggerisce nessun tipo", () => {
  const { finestra, gruppo } = finestrella({ choices: scelte });
  finestra.open({ title: "Nuova nota", inizio: "01:00:00", tipo: "" });
  assert.deepEqual(gruppo.children.map((b) => b.attributi["aria-pressed"]), ["false", "false"]);
});

test("premere di nuovo il tipo scelto lo toglie, anche in una nota che lo aveva già", () => {
  const { finestra, gruppo } = finestrella({ choices: scelte });
  const premuti = () => gruppo.children.map((b) => b.attributi["aria-pressed"]);
  finestra.open({ title: "Modifica nota", inizio: "01:00:00", tipo: "risveglio" });
  assert.deepEqual(premuti(), ["false", "true"]);
  gruppo.children[1].ascolti.click({ detail: 1 });
  assert.deepEqual(premuti(), ["false", "false"]);
  gruppo.children[0].ascolti.click({ detail: 1 });
  assert.deepEqual(premuti(), ["true", "false"]);
});

test("il secondo clic di un doppio clic non toglie il tipo appena scelto", () => {
  const { finestra, gruppo } = finestrella({ choices: scelte });
  finestra.open({ title: "Nuova nota", inizio: "01:00:00", tipo: "" });
  gruppo.children[1].ascolti.click({ detail: 1 });
  gruppo.children[1].ascolti.click({ detail: 2 });
  assert.equal(gruppo.children[1].attributi["aria-pressed"], "true");
});
