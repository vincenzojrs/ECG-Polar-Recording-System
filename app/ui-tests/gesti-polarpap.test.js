"use strict";
// I gesti della tabella comune, sulla notte di PolarPAP. node --test app/ui-tests/*.test.js
const test = require("node:test");
const assert = require("node:assert/strict");
const { pagina, istantanea } = require("./pagina.js");

// La notte dura 1.000 secondi e il tracciato è largo 1.000 px: un px è un secondo.
const SINISTRA = 44;
const LARGA = SINISTRA + 1000 + 8;

const curva = (da, a) => ({ tratti: [[[da, 1, 2], [a, 1, 2]]], basso: 0, alto: 3 });
const grafico = ({ da, a }) => {
  da ??= 0;
  a ??= 1_000_000;
  return {
    da_ms: da, a_ms: a, battito: curva(da, a), rr: curva(da, a), hrv: curva(da, a), ecg: curva(da, a),
    segni: [], finestre: [], tacche: [], media: null, ecg_originale: false, nota_rr_medio: "", nota_hrv: "",
  };
};

// `fine` è l'ultimo istante della notte. Con `p.ferma` il motore non risponde più sui grafici.
async function aperta({ voci = [], fine = 1_000_000 } = {}) {
  const chieste = [];
  let ferma = false;
  const p = await pagina({
    snapshot: () => istantanea(),
    list_sessions: () => ({
      cartella: "/dati/prova",
      sessioni: [{ id: "s", nome: "prova", data: "01/01/2030", inizio: "00:00:00", durata: "16 min", stato: "Completata", note: [], apribile: true }],
    }),
    open_session: () => ({
      chiave: "s", nome: "prova", data: "01/01/2030", giorno: "1 gennaio", inizio: "00:00:00", stato: "Completata",
      titolo: "Completata", testo: "", altri: [], fuso: "UTC", fascia: "prova", durata: "16 min", battito_medio: 60,
      interruzioni: 0, in_totale: null, ultimo_dato: null, fine_auto: null, non_annotabile: null,
      annotazioni_illeggibili: false, annotazioni: [],
    }),
    session_log: () => ({
      voci, errore: null, incompleta: false, da_decidere: 0, eventi_persi: false,
      scartate_perse: false, sola_lettura: null, annotazioni: [],
    }),
    session_chart: (args) => {
      chieste.push(args);
      return ferma ? new Promise(() => {}) : grafico({ da: args.da, a: args.a ?? fine });
    },
    session_values: () => ({ battito: 60, rr: 1000, hrv: 40, ecg_mv: null }),
  });
  await p.premi(p.$("nav-consultazione"));
  await p.premi(p.$("cons-righe").querySelector("button"));
  await p.avanti(600);

  const tela = p.$("cons-grafico-battito");
  tela.clientWidth = LARGA;
  tela.getBoundingClientRect = () => ({ left: 0, top: 0, right: LARGA, bottom: 200, width: LARGA, height: 200 });
  // Il primo disegno è arrivato senza larghezza.
  p.window.consultazione.drawCharts();
  await p.avanti(0);

  const evento = (secondo, altro) => ({ button: 0, pointerId: 1, clientX: SINISTRA + secondo, clientY: 100, shiftKey: false, ...altro });
  const gesto = async (tipo, secondo, altro) => {
    tela.emetti(tipo, evento(secondo, altro));
    await p.avanti(0);
  };
  Object.assign(p, {
    trattieni: () => (ferma = true),
    gesto,
    async clic(secondo, altro) {
      await gesto("pointerdown", secondo, altro);
      await gesto("pointerup", secondo, altro);
    },
    async trascina(da, a, altro) {
      await gesto("pointerdown", da, altro);
      await gesto("pointermove", a, altro);
      await gesto("pointerup", a, altro);
    },
    // Il tratto chiesto per ultimo al motore, in secondi; `null` è la notte intera.
    vista() {
      const { da, a } = chieste.at(-1);
      return da === null ? null : [da / 1000, a / 1000];
    },
    // L'ora del punto fissato, come la legge chi non vede il cursore.
    punto: () => /\d\d:\d\d:\d\d/.exec(p.$("cons-punto").textContent)?.[0] ?? null,
    async sulGrafico(key, altro) {
      tela.parentElement.focus();
      return p.tasto(key, altro);
    },
    nota() {
      const box = p.$("cons-finestrella");
      const [inizio, fine] = box.querySelectorAll("input");
      return box.querySelector("textarea").visibile ? [inizio.value, fine.value] : null;
    },
    tela,
  });
  return p;
}

test("clic: fissa il punto; sotto i 5 px è ancora un clic", async () => {
  const p = await aperta();
  await p.clic(100);
  assert.equal(p.punto(), "00:01:40");
  await p.trascina(300, 304);
  assert.equal(p.punto(), "00:05:00");
  assert.equal(p.vista(), null);
});

test("clic su una barretta: il punto va al suo istante e la sua riga è scelta", async () => {
  const voce = {
    ms: 200_000, ora: "00:03:20", voce: "Anomalia battito", famiglia: "rilevati", categoria: "anomalia", fine: null, dettaglio: "",
    segnale: "hr", proposta: { segnale: "hr", inizio: "200" }, punto: { grafico: "battito", ms: 200_000, valore: 80, fine_ms: null }, nota: null, codice: null,
  };
  const p = await aperta({ voci: [voce] });
  await p.clic(203, { clientY: p.tela.marks[0].y + 2 });
  assert.equal(p.punto(), "00:03:20");
  assert.equal(p.$("colonna-righe").querySelector(".voce-riga").getAttribute("aria-current"), "true");
});

test("trascinamento: ingrandisce il tratto, che si vede mentre si trascina", async () => {
  const p = await aperta();
  await p.gesto("pointerdown", 600);
  await p.gesto("pointermove", 200);
  const ombra = p.tela.parentElement.querySelector(".ingrandisci");
  assert.equal(ombra.visibile, true);
  await p.gesto("pointerup", 200);
  assert.equal(ombra.visibile, false);
  assert.deepEqual(p.vista(), [200, 600]);
});

test("Maiusc e trascinamento: sposta la vista, senza fissare il punto", async () => {
  const p = await aperta();
  await p.trascina(200, 600);
  await p.trascina(500, 400, { shiftKey: true });
  // 100 px su 1.000 sono un decimo dei 400 s.
  assert.deepEqual(p.vista(), [240, 640]);
  assert.equal(p.punto(), null);
});

test("doppio clic: apre la nota su quell'istante; con Maiusc no", async () => {
  const p = await aperta();
  await p.gesto("dblclick", 100, { shiftKey: true });
  assert.equal(p.nota(), null);
  await p.gesto("dblclick", 100);
  assert.deepEqual(p.nota(), ["00:01:40", ""]);
});

test("con la nota aperta clic sceglie l'istante, trascinamento l'intervallo, doppio clic come il clic", async () => {
  const p = await aperta();
  await p.gesto("dblclick", 100);
  await p.clic(300);
  assert.deepEqual(p.nota(), ["00:05:00", ""]);
  await p.trascina(400, 500);
  assert.deepEqual(p.nota(), ["00:06:40", "00:08:20"]);
  await p.gesto("dblclick", 700);
  assert.deepEqual(p.nota(), ["00:06:40", "00:08:20"]);
  assert.equal(p.vista(), null);
  assert.equal(p.punto(), null);
});

test("Esc: toglie il punto; senza punto torna alla notte intera", async () => {
  const p = await aperta();
  await p.trascina(200, 600);
  await p.clic(100);
  await p.sulGrafico("Escape");
  assert.equal(p.punto(), null);
  assert.deepEqual(p.vista(), [200, 600]);
  await p.sulGrafico("Escape");
  assert.equal(p.vista(), null);
});

test("A: apre la nota sul punto fissato; senza punto non fa nulla", async () => {
  const p = await aperta();
  assert.equal((await p.sulGrafico("a")).defaultPrevented, false);
  assert.equal(p.nota(), null);
  await p.clic(100);
  await p.sulGrafico("a");
  assert.deepEqual(p.nota(), ["00:01:40", ""]);
});

test("Invio sul grafico: il punto fissato se si vede, altrimenti il centro", async () => {
  const p = await aperta();
  await p.clic(100);
  await p.sulGrafico("Enter");
  assert.equal(p.punto(), "00:01:40");
  await p.trascina(400, 600);
  await p.sulGrafico("Enter");
  assert.equal(p.punto(), "00:08:20");
});

test("Invio con la nota aperta sceglie l'istante", async () => {
  const p = await aperta();
  await p.gesto("dblclick", 100);
  await p.sulGrafico("Enter");
  assert.deepEqual(p.nota(), ["00:08:20", ""]);
});

test("frecce: spostano la vista; con Maiusc spostano il punto", async () => {
  const p = await aperta();
  await p.trascina(200, 600);
  await p.sulGrafico("ArrowRight");
  assert.deepEqual(p.vista(), [520, 920]);
  await p.sulGrafico("ArrowLeft");
  assert.deepEqual(p.vista(), [200, 600]);
  await p.clic(0);
  await p.sulGrafico("ArrowRight", { shiftKey: true });
  assert.equal(p.punto(), "00:03:24");
  await p.sulGrafico("ArrowLeft", { shiftKey: true });
  assert.equal(p.punto(), "00:03:20");
});

test("Inizio e Fine sul grafico: il punto va ai bordi della vista", async () => {
  const p = await aperta();
  await p.trascina(200, 600);
  await p.sulGrafico("Home");
  assert.equal(p.punto(), "00:03:20");
  await p.sulGrafico("End");
  assert.equal(p.punto(), "00:10:00");
});

test("nei campi, con una finestra aperta e in Registrazione i tasti non fanno nulla", async () => {
  const p = await aperta();
  await p.clic(100);
  p.$("cons-ampiezza-battito").focus();
  assert.equal((await p.tasto("Escape")).defaultPrevented, false);
  p.$("finestra-modulo").showModal();
  assert.equal((await p.tasto("Escape")).defaultPrevented, false);
  p.$("finestra-modulo").close();
  p.$("nav-registrazione").focus();
  await p.premi(p.$("nav-registrazione"));
  assert.equal((await p.tasto("Escape")).defaultPrevented, false);
  assert.equal(p.punto(), "00:01:40");
});

test("Invio con la nota aperta e il grafico ancora in arrivo: l'ora è quella della vista chiesta", async () => {
  const p = await aperta();
  await p.trascina(200, 600);
  await p.gesto("dblclick", 300);
  p.trattieni();
  await p.sulGrafico("ArrowRight");
  await p.sulGrafico("Enter");
  // La vista chiesta è 520-920, a video c'è ancora 200-600.
  assert.deepEqual(p.nota(), ["00:12:00", ""]);
});

test("sessione cambiata tra pointerdown e pointerup: il trascinamento è annullato", async () => {
  const p = await aperta();
  await p.gesto("pointerdown", 200);
  await p.gesto("pointermove", 600);
  await p.premi(p.$("cons-torna-elenco"));
  await p.premi(p.$("cons-righe").querySelector("button"));
  await p.avanti(600);
  await p.gesto("pointerup", 600);
  assert.equal(p.vista(), null);
});

test("grafico cambiato durante il trascinamento: vale quello di quando il tasto è sceso", async () => {
  const p = await aperta();
  await p.trascina(200, 600);
  await p.gesto("pointerdown", 250);
  await p.sulGrafico("ArrowRight");
  await p.avanti(600);
  await p.gesto("pointermove", 750);
  await p.gesto("pointerup", 750);
  assert.deepEqual(p.vista(), [300, 500]);
});

test("nota: un tratto fino al bordo non va oltre l'ultimo secondo della notte", async () => {
  const p = await aperta({ fine: 999_500 });
  await p.gesto("dblclick", 100);
  await p.trascina(900, 1000);
  assert.equal(p.nota()[1], "00:16:39");
});
