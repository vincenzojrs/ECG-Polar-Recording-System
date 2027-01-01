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
    style: { valori: {}, setProperty(k, v) { this.valori[k] = v; } },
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
  menu.altre(0);
  assert.equal(nota.hidden, true);
  menu.altre(1);
  assert.equal(nota.textContent, "Un altro fuori dal filtro andrà in export.");
  menu.altre(28);
  assert.equal(nota.textContent, "Altri 28 fuori dal filtro andranno in export.");
  menu.altre(3, true);
  assert.equal(nota.textContent, "Altre 3 fuori dal filtro andranno in export.");
  menu.altre(1, true);
  assert.equal(nota.textContent, "Un'altra fuori dal filtro andrà in export.");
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

// Un orologio a mano: i timer scattano quando il test lo manda avanti.
function orologio() {
  let adesso = 0;
  let numero = 0;
  const attivi = new Map();
  return {
    now: () => adesso,
    setTimeout(fai, dopo) { attivi.set(++numero, { fai, a: adesso + dopo }); return numero; },
    clearTimeout(id) { attivi.delete(id); },
    async avanti(ms) {
      adesso += ms;
      for (const [id, t] of [...attivi]) {
        if (t.a > adesso) continue;
        attivi.delete(id);
        t.fai();
      }
      for (let i = 0; i < 20; i++) await null;
    },
  };
}

// Le attese con un registro di ciò che succede; `lenta` è un comando che risponde a mano.
function banco() {
  const tempo = orologio();
  const fatti = [];
  const attese = avv.rimozioni({ tempo });
  let cambi = 0;
  attese.ascolta(() => cambi++);
  const togli = (id) => attese.avvia(id, async () => { fatti.push(id); }, (e) => fatti.push(`no ${id}: ${e}`));
  const lenta = (id) => {
    let fine;
    attese.avvia(id, () => { fatti.push(id); return new Promise((ok, no) => { fine = { ok, no }; }); }, (e) => fatti.push(`no ${id}: ${e}`));
    return () => fine;
  };
  return { tempo, fatti, attese, togli, lenta, cambi: () => cambi };
}

test("rimozione: parte dopo 5 secondi, non prima", async () => {
  const { tempo, fatti, attese, togli, cambi } = banco();
  togli("a");
  assert.equal(cambi(), 1);
  assert.equal(attese.trascorso("a"), 0);
  await tempo.avanti(4999);
  assert.deepEqual(fatti, []);
  assert.equal(attese.trascorso("a"), 4999);
  await tempo.avanti(1);
  assert.deepEqual(fatti, ["a"]);
  assert.equal(attese.trascorso("a"), null);
  assert.equal(cambi(), 2);
});

test("rimozione: con Ripristina non parte mai", async () => {
  const { tempo, fatti, attese, togli } = banco();
  togli("a");
  await tempo.avanti(3000);
  assert.equal(attese.ripristina("a"), true);
  assert.equal(attese.trascorso("a"), null);
  await tempo.avanti(10000);
  assert.deepEqual(fatti, []);
  assert.equal(await attese.subito(), true);
  assert.deepEqual(fatti, []);
});

test("rimozione: la stessa X due volte vale una", async () => {
  const { tempo, fatti, togli } = banco();
  togli("a");
  await tempo.avanti(2000);
  togli("a");
  await tempo.avanti(3000);
  assert.deepEqual(fatti, ["a"]);
});

test("rimozione: due insieme partono una alla volta e nessuna si perde", async () => {
  const { tempo, fatti, lenta } = banco();
  const a = lenta("a");
  const b = lenta("b");
  await tempo.avanti(5000);
  // La seconda aspetta che la prima abbia risposto.
  assert.deepEqual(fatti, ["a"]);
  a().ok();
  await tempo.avanti(0);
  assert.deepEqual(fatti, ["a", "b"]);
  b().ok();
});

test("rimozione: prima di cambiare sessione o esportare parte subito e si aspetta", async () => {
  const { tempo, fatti, attese, togli, lenta } = banco();
  const a = lenta("a");
  togli("b");
  let esito = "in corso";
  const fine = attese.subito().then((ok) => (esito = ok));
  await tempo.avanti(0);
  // Partita senza aspettare i 5 secondi, ma chi esporta aspetta la risposta.
  assert.deepEqual([fatti, esito], [["a"], "in corso"]);
  // Già partita: non si ripristina più.
  assert.equal(attese.ripristina("a"), false);
  a().ok();
  await fine;
  assert.deepEqual([fatti, esito], [["a", "b"], true]);
  await tempo.avanti(10000);
  assert.deepEqual(fatti, ["a", "b"]);
});

test("rimozione: aspetta anche quella già partita alla scadenza", async () => {
  const { tempo, attese, lenta } = banco();
  const a = lenta("a");
  await tempo.avanti(5000);
  let finita = false;
  const fine = attese.subito().then(() => (finita = true));
  await tempo.avanti(0);
  assert.equal(finita, false);
  a().ok();
  await fine;
  assert.equal(finita, true);
});

test("rimozione: se il comando fallisce la riga torna, con il messaggio, e chi aspetta lo sa", async () => {
  const { tempo, fatti, attese, togli, lenta, cambi } = banco();
  const a = lenta("a");
  togli("b");
  const fine = attese.subito();
  await tempo.avanti(0);
  a().no("disco pieno");
  assert.equal(await fine, false);
  assert.deepEqual(fatti, ["a", "no a: disco pieno", "b"]);
  assert.equal(attese.trascorso("a"), null);
  assert.ok(cambi() >= 4);
  // Si può riprovare.
  togli("a");
  await tempo.avanti(5000);
  assert.equal(fatti.at(-1), "a");
});

test("il pulsante Ripristina porta il tempo già passato, e un doppio clic non lo preme", () => {
  dom();
  const fatti = [];
  const nodo = avv.ripristino(1200, "Ripristina N1", () => fatti.push("via"));
  assert.deepEqual([nodo.textContent, nodo.dataset.azione, nodo.attributi["aria-label"]], ["Ripristina", "ripristina", "Ripristina N1"]);
  assert.equal(nodo.style.valori["--trascorso"], "-1200ms");
  // Il secondo clic del doppio clic sulla X cade qui.
  nodo.ascolti.click({ detail: 2 });
  assert.deepEqual(fatti, []);
  nodo.ascolti.click({ detail: 1 });
  assert.deepEqual(fatti, ["via"]);
});
