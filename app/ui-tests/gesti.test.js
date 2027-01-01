"use strict";
// Mouse e tastiera sui grafici di una notte: node --test app/ui-tests/*.test.js
const test = require("node:test");
const assert = require("node:assert/strict");
const gesti = require("../ui/gesti.js");

test("al rilascio: clic, tratto ordinato, o niente se si stava spostando", () => {
  assert.deepEqual(gesti.rilascio({ da: 10, a: 10, mosso: false }), { nome: "clic", da: 10 });
  assert.deepEqual(gesti.rilascio({ da: 30, a: 10, mosso: true }), { nome: "tratto", da: 10, a: 30 });
  assert.equal(gesti.rilascio({ da: 10, a: 30, mosso: true, sposta: true }), null);
  assert.equal(gesti.rilascio({ da: 10, a: 10, mosso: false, sposta: true }), null);
  assert.equal(gesti.rilascio(null), null);
});

const tasto = (key, contesto = { sulGrafico: true }, altro = {}) => gesti.tasto({ key, ...altro }, contesto);

test("i tasti della tabella", () => {
  assert.deepEqual(tasto("Escape"), { nome: "esc" });
  assert.deepEqual(tasto("a"), { nome: "annota" });
  assert.deepEqual(tasto("A"), { nome: "annota" });
  assert.deepEqual(tasto("Enter"), { nome: "invio" });
  assert.deepEqual(tasto("ArrowLeft"), { nome: "sposta", verso: -1 });
  assert.deepEqual(tasto("ArrowRight", {}, { shiftKey: true }), { nome: "passo", verso: 1 });
  assert.deepEqual(tasto("Home"), { nome: "bordo", verso: -1 });
  assert.deepEqual(tasto("End"), { nome: "bordo", verso: 1 });
  assert.equal(tasto("ArrowUp"), null);
  assert.equal(tasto("a", {}, { shiftKey: true }), null);
});

test("Invio, Inizio e Fine valgono solo sul grafico", () => {
  for (const key of ["Enter", "Home", "End"]) assert.equal(tasto(key, { sulGrafico: false }), null);
});

test("Invio tenuto premuto non si ripete, ma il tasto resta preso", () => {
  assert.deepEqual(tasto("Enter", { sulGrafico: true }, { repeat: true }), { nome: "niente" });
});

test("nei campi, con un dialogo o con Alt, Ctrl e Meta i tasti restano al browser", () => {
  for (const key of ["Escape", "a", "ArrowLeft", "Home", "Enter"]) {
    assert.equal(tasto(key, { sulGrafico: true, campo: true }), null);
    assert.equal(tasto(key, { sulGrafico: true, dialogo: true }), null);
    for (const m of ["altKey", "ctrlKey", "metaKey", "defaultPrevented"]) assert.equal(tasto(key, { sulGrafico: true }, { [m]: true }), null);
  }
});

// Due grafici e un documento finti (EventTarget), e un'app che annota ciò che le si chiede.
// Un px vale `disegnato.ms` (10) e la vista parte da 0-10000 su 1000 px, poi segue `mostra`.
function banco(ops = {}) {
  const fatti = [];
  const stato = { punto: null, dialogo: false, disegnato: { ms: 10 }, vista: { da: 0, a: 10000 }, catture: [] };
  const documento = Object.assign(new EventTarget(), { querySelector: () => (stato.dialogo ? {} : null) });
  const grafico = () => Object.assign(new EventTarget(), { setPointerCapture: (id) => stato.catture.push(id) });
  const grafici = [grafico(), grafico()];
  const chiede = (nome) => (...args) => fatti.push([nome, ...args]);
  const comandi = gesti({
    documento,
    grafici,
    disegnato: () => stato.disegnato,
    vista: () => stato.vista,
    mostra: (da, a) => {
      fatti.push(["mostra", da, a]);
      stato.vista = { da, a };
    },
    istante: (el, evento, disegnato) => evento.clientX * disegnato.ms,
    largo: () => 1000,
    selezione: (tratto) => fatti.push(["selezione", tratto]),
    perLaNota: () => false,
    clic: (ms) => fatti.push(["clic", ms]),
    apriNota: chiede("apriNota"),
    punto: () => stato.punto,
    libera: chiede("libera"),
    intera: chiede("intera"),
    annota: chiede("annota"),
    sposta: chiede("sposta"),
    passo: chiede("passo"),
    fissa: chiede("fissa"),
    ...ops,
  });
  const manda = (su, tipo, dati = {}) => {
    const evento = new Event(tipo, { cancelable: true });
    for (const [k, v] of Object.entries({ button: 0, clientX: 0, pointerId: 1, ...dati })) Object.defineProperty(evento, k, { value: v });
    su.dispatchEvent(evento);
    return evento;
  };
  const mouse = (tipo, x, dati) => manda(grafici[0], tipo, { clientX: x, ...dati });
  const trascina = (da, a, dati) => {
    mouse("pointerdown", da, dati);
    mouse("pointermove", a, dati);
    mouse("pointerup", a, dati);
  };
  // Il bersaglio di un tasto: `dentro` sono i selettori che lo contengono.
  const premi = (key, dentro = [".chart"], altro = {}, contiene = () => false) => {
    const evento = new Event("keydown", { cancelable: true });
    const target = { closest: (s) => (dentro.some((d) => s.split(", ").includes(d)) ? {} : null), contains: contiene };
    for (const [k, v] of Object.entries({ key, target, ...altro })) Object.defineProperty(evento, k, { value: v, configurable: true });
    documento.dispatchEvent(evento);
    return evento.defaultPrevented;
  };
  // Ciò che si è chiesto, senza le selezioni.
  const chieste = () => fatti.filter(([nome]) => nome !== "selezione");
  return { fatti, chieste, stato, grafici, comandi, manda, mouse, trascina, premi };
}

test("sotto i 5 px è un clic, dal primo grafico o dal secondo", () => {
  const { chieste, trascina, manda, grafici } = banco();
  trascina(100, 104);
  manda(grafici[1], "pointerdown", { clientX: 200 });
  manda(grafici[1], "pointerup", { clientX: 200 });
  assert.deepEqual(chieste(), [["clic", 1000], ["clic", 2000]]);
});

test("da 5 px si trascina e al rilascio si ingrandisce, anche all'indietro", () => {
  const { fatti, trascina } = banco();
  trascina(300, 295);
  assert.deepEqual(fatti, [["selezione", [2950, 3000]], ["selezione", null], ["mostra", 2950, 3000]]);
});

test("con la nota aperta clic e tratto sono suoi, e si sa da quale grafico", () => {
  const presi = [];
  const { chieste, trascina, grafici } = banco({ perLaNota: (da, a, disegnato, grafico) => (presi.push([da, a, grafico]), true) });
  trascina(100, 100);
  trascina(100, 200);
  assert.deepEqual(presi, [[1000, null, grafici[0]], [1000, 2000, grafici[0]]]);
  assert.deepEqual(chieste(), []);
});

test("un tratto in più passi vale sul disegno di quando si è premuto, anche se cambia", () => {
  const presi = [];
  const { fatti, stato, mouse } = banco({ perLaNota: (da, a, disegnato) => (presi.push([da, a, disegnato]), false) });
  const premuto = stato.disegnato;
  mouse("pointerdown", 100);
  mouse("pointermove", 200);
  stato.disegnato = { ms: 20 };
  mouse("pointermove", 300);
  mouse("pointerup", 300);
  assert.deepEqual(fatti, [["selezione", [1000, 2000]], ["selezione", [1000, 3000]], ["selezione", null], ["mostra", 1000, 3000]]);
  assert.equal(presi[0][2], premuto);
});

test("premendo, il grafico si prende il puntatore", () => {
  const { stato, mouse } = banco();
  mouse("pointerdown", 100, { pointerId: 7 });
  assert.deepEqual(stato.catture, [7]);
});

test("Maiusc e trascina sposta la vista, e non diventa un clic", () => {
  const { chieste, mouse, trascina } = banco();
  const shift = { shiftKey: true };
  mouse("pointerdown", 500, shift);
  mouse("pointermove", 400, shift);
  mouse("pointermove", 300, shift);
  mouse("pointerup", 300, shift);
  // Ogni passo si conta dalla vista di partenza, non da quella appena spostata.
  assert.deepEqual(chieste(), [["mostra", 1000, 11000], ["mostra", 2000, 12000]]);
  trascina(500, 500, shift);
  assert.equal(chieste().length, 2);
});

test("il doppio clic fissa il punto e apre la nota lì, senza ingrandire; con Maiusc niente", () => {
  const { chieste, trascina, mouse } = banco();
  trascina(100, 100);
  trascina(101, 101);
  mouse("dblclick", 101);
  assert.deepEqual(chieste(), [["clic", 1000], ["clic", 1010], ["apriNota", 1010]]);
  mouse("dblclick", 101, { shiftKey: true });
  assert.equal(chieste().length, 3);
});

test("pointercancel e annulla() buttano il trascinamento", () => {
  for (const butta of [(b) => b.mouse("pointercancel", 200), (b) => b.comandi.annulla()]) {
    const b = banco();
    b.mouse("pointerdown", 100);
    b.mouse("pointermove", 200);
    butta(b);
    b.mouse("pointerup", 200);
    assert.deepEqual(b.fatti.slice(0, 2), [["selezione", [1000, 2000]], ["selezione", null]]);
    assert.deepEqual(b.chieste(), []);
  }
});

test("il tasto destro e un grafico non ancora disegnato non fanno niente", () => {
  const { chieste, stato, trascina, mouse, premi } = banco();
  trascina(100, 200, { button: 2 });
  stato.disegnato = null;
  trascina(100, 200);
  mouse("dblclick", 100);
  assert.equal(premi("ArrowLeft"), false);
  assert.deepEqual(chieste(), []);
});

test("il puntatore si racconta all'app mentre si muove e quando esce", () => {
  const visti = [];
  const { mouse, grafici } = banco({ passa: (evento, el) => visti.push([evento?.clientX ?? null, el]) });
  mouse("pointermove", 30);
  mouse("pointerleave", 30);
  mouse("pointerdown", 30);
  mouse("pointerleave", 30);
  assert.deepEqual(visti, [[30, grafici[0]], [null, grafici[0]]]);
});

test("i tasti chiamano le operazioni dell'app e fermano il browser", () => {
  const { fatti, stato, premi } = banco();
  assert.equal(premi("Escape"), true);
  stato.punto = 50;
  premi("Escape");
  premi("a");
  premi("Enter");
  premi("ArrowLeft");
  premi("ArrowRight", [], { shiftKey: true });
  premi("Home");
  premi("End");
  assert.deepEqual(fatti, [["intera"], ["libera"], ["annota"], ["clic", 50], ["sposta", -1], ["passo", 1], ["fissa", 0], ["fissa", 10000]]);
});

test("i tasti restano al browser nei campi, con un dialogo, fuori dalla vista o sui pulsanti del grafico", () => {
  let attivo = true;
  const { fatti, stato, premi } = banco({ attivo: () => attivo });
  assert.equal(premi("ArrowLeft", ["input"]), false);
  assert.equal(premi("ArrowLeft", ["[contenteditable]"]), false);
  assert.equal(premi("Enter", [".chart", "button"]), false);
  assert.equal(premi("Enter", [".chart", "summary"]), false);
  stato.dialogo = true;
  assert.equal(premi("ArrowLeft"), false);
  stato.dialogo = false;
  attivo = false;
  assert.equal(premi("ArrowLeft"), false);
  assert.deepEqual(fatti, []);
});

test("A che non può aprire niente lascia il tasto al browser", () => {
  const { premi } = banco({ annota: () => false });
  assert.equal(premi("a"), false);
});

test("con la nota aperta Invio sceglie il centro per la nota, senza fissare il punto", () => {
  const presi = [];
  const { fatti, premi } = banco({ perLaNota: (da, a) => (presi.push([da, a]), true) });
  assert.equal(premi("Enter"), true);
  assert.deepEqual([presi, fatti], [[[5000, null]], []]);
});

test("Invio usa il punto fissato se si vede, altrimenti il centro", () => {
  const presi = [];
  let aperta = false;
  const { chieste, stato, premi } = banco({ perLaNota: (da) => (aperta && presi.push(da), aperta) });
  for (const punto of [2000, 0, 10000, 20000, null]) {
    stato.punto = punto;
    premi("Enter");
  }
  assert.deepEqual(chieste().map(([, ms]) => ms), [2000, 0, 10000, 5000, 5000]);
  aperta = true;
  stato.punto = 2000;
  premi("Enter");
  assert.deepEqual(presi, [2000]);
});

test("Invio dice alla nota il grafico col focus, se si capisce", () => {
  const visti = [];
  const { grafici, premi } = banco({ perLaNota: (da, a, disegnato, grafico) => (visti.push(grafico), true) });
  premi("Enter", [".chart"], {}, (nodo) => nodo === grafici[1]);
  premi("Enter");
  assert.deepEqual(visti, [grafici[1], undefined]);
});

test("la nota sa se l'istante viene dal mouse o da Invio", () => {
  const visti = [];
  const { trascina, premi } = banco({ perLaNota: (da, a, disegnato, grafico, evento) => (visti.push(evento?.type), true) });
  trascina(100, 100);
  trascina(100, 200);
  premi("Enter");
  assert.deepEqual(visti, ["pointerup", "pointerup", undefined]);
});

test("A tenuto premuto non scrive nella nota appena aperta, una A nuova sì", () => {
  const { chieste, premi } = banco();
  premi("a");
  assert.equal(premi("a", ["textarea"], { repeat: true }), true);
  assert.equal(premi("A", ["textarea"], { repeat: true }), true);
  assert.equal(premi("a", [".chart"], { repeat: true }), true);
  assert.equal(chieste().length, 1);
  // Una pressione nuova: il rilascio c'è stato, anche se non si è visto (finestra senza fuoco).
  assert.equal(premi("a", ["textarea"]), false);
  assert.equal(premi("a", ["textarea"], { repeat: true }), false);
});

test("le ripetizioni di A restano libere se non è stata lei ad aprire la nota", () => {
  const { premi } = banco({ annota: () => false });
  premi("a");
  assert.equal(premi("a", ["textarea"], { repeat: true }), false);
});
