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

// Un DOM minimo: quanto serve al menu di destra.
function dom() {
  const nodo = (tag) => ({
    tag, children: [], dataset: {}, attributi: {}, ascolti: {}, className: "", textContent: "", hidden: false,
    classList: { add(c) { this.nodo.className = `${this.nodo.className} ${c}`.trim(); } },
    append(...figli) { this.children.push(...figli); },
    replaceChildren(...figli) { this.children = figli; },
    setAttribute(k, v) { this.attributi[k] = v; },
    addEventListener(tipo, fai) { this.ascolti[tipo] = fai; },
  });
  const crea = (tag) => {
    const n = nodo(tag);
    n.classList.nodo = n;
    return n;
  };
  global.document = { createElement: crea };
  return crea;
}
const tutti = (n) => [n, ...n.children.flatMap(tutti)];
const per = (radice, id) => tutti(radice).find((n) => n.id === id);

test("il menu ha riepilogo, titolo col conteggio, filtri, nota, errore, vuoto ed elenco, in quest'ordine", () => {
  const radice = dom()("section");
  const scelti = [];
  const menu = avv.menu(radice, {
    filtri: [["tutte", "Tutte"], ["lunga", "Lunghe"], ["breve", "Brevi"], ["punta", "Punte"]],
    classeErrore: "ap-errore",
    scegli: (valore) => scelti.push(valore),
  });
  assert.deepEqual(
    tutti(radice).map((n) => n.id).filter(Boolean),
    ["avv-legenda", "colonna-titolo", "colonna-conta", "colonna-altre", "colonna-errore", "colonna-vuota", "colonna-righe"],
  );
  assert.deepEqual(tutti(radice).filter((n) => n.textContent).map((n) => n.textContent),
    ["Riepilogo segnaposti", "Nel tratto visibile", "Tutte", "Lunghe", "Brevi", "Punte"]);
  assert.equal(per(radice, "colonna-errore").className, "ap-errore");
  const filtri = tutti(radice).filter((n) => n.dataset.colonna);
  filtri[2].ascolti.click();
  assert.deepEqual(scelti, ["breve"]);
  menu.filtro("breve");
  assert.deepEqual(filtri.map((n) => n.attributi["aria-pressed"]), ["false", "false", "true", "false"]);
});

test("il conteggio e la nota di ciò che il filtro nasconde", () => {
  const radice = dom()("section");
  const menu = avv.menu(radice, { filtri: [["tutte", "Tutte"]], scegli() {} });
  menu.conta(31);
  assert.equal(per(radice, "colonna-conta").textContent, "31 voci");
  menu.conta(1);
  assert.equal(per(radice, "colonna-conta").textContent, "1 voce");
  // Se non si sa, niente numero.
  menu.conta(null);
  assert.equal(per(radice, "colonna-conta").textContent, "");
  const nota = per(radice, "colonna-altre");
  menu.altre(0, "Un altro segnaposto", "segnaposti", "Altri");
  assert.equal(nota.hidden, true);
  menu.altre(1, "Un altro segnaposto", "segnaposti", "Altri");
  assert.equal(nota.textContent, "Un altro segnaposto del tratto, fuori dal filtro, andrà comunque in export.");
  menu.altre(28, "Un altro segnaposto", "segnaposti", "Altri");
  assert.equal(nota.textContent, "Altri 28 segnaposti del tratto, fuori dal filtro, andranno comunque in export.");
  assert.equal(nota.hidden, false);
});

test("una riga: ora, tipo e comandi tondi con il nome per esteso e l'icona senza testo", () => {
  dom();
  const fatto = [];
  const croce = avv.tasto("elimina", "stato", "Elimina S1", () => fatto.push("via"));
  assert.deepEqual([croce.dataset.azione, croce.attributi["aria-label"], croce.title, croce.type], ["stato", "Elimina S1", "Elimina S1", "button"]);
  assert.equal(tutti(croce).some((n) => n.textContent), false);
  assert.equal(croce.children[0].className, "avv-icona avv-icona--elimina");
  croce.ascolti.click({});
  assert.deepEqual(fatto, ["via"]);
  const riga = avv.riga({ chiave: "s1", ora: "01:23:45", tipo: "Breve", scelta: true, sbarrata: true, comandi: [croce], scegli: () => fatto.push("scelta") });
  assert.equal(riga.dataset.chiave, "s1");
  assert.equal(riga.className, "avv-riga avv-riga--eliminata");
  const [voceRiga, comandi] = riga.children;
  assert.equal(voceRiga.className, "voce-riga");
  assert.equal(voceRiga.attributi["aria-current"], "true");
  assert.deepEqual(voceRiga.children.map((n) => n.textContent), ["01:23:45", "Breve", "eliminato"]);
  assert.deepEqual(comandi.children, [croce]);
  voceRiga.ascolti.click({});
  assert.deepEqual(fatto, ["via", "scelta"]);
});
