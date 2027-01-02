"use strict";
// Consultazione: le rimozioni dalla tabella degli avvenimenti. node --test app/ui-tests/*.test.js
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { pagina, istantanea } = require("./pagina.js");

const riga = (dati) => ({
  fine: null, dettaglio: "", proposta: null, punto: null, segnale: null, nota: null, codice: null, ...dati,
});
const nota = (id) => riga({
  ms: id * 1000, ora: `00:00:0${id}`, voce: "Nota", famiglia: "tuoi", categoria: "annotazione",
  nota: id, codice: "manual", dettaglio: `testo ${id}`,
});
const anomalia = (id) => riga({
  ms: id * 1000, ora: `00:00:0${id}`, voce: "Battito alto", famiglia: "rilevati", categoria: "anomalia",
  proposta: { segnale: "hr", inizio: id }, segnale: "hr",
});

// Una sessione aperta con queste voci; `extra` cambia ciò che il motore risponde.
async function aperta(voci = [nota(1), nota(2)], extra = {}) {
  const stato = { voci };
  const annotazioni = () => stato.voci.filter((v) => v.nota !== null).map((v) => ({ id: v.nota, codice: v.codice, inizio: v.ora }));
  const motore = {
    snapshot: () => istantanea(),
    list_sessions: () => ({
      cartella: "/dati/prova",
      sessioni: [{ id: "s", nome: "prova", data: "01/01/2030", inizio: "00:00:00", durata: "1 h", stato: "Completata", note: [], apribile: true }],
    }),
    open_session: () => ({
      chiave: "s", nome: "prova", data: "01/01/2030", inizio: "00:00:00", stato: "Completata",
      titolo: "Completata", testo: "", altri: [], fuso: "UTC", fascia: "prova", durata: "1 h", battito_medio: 60,
      interruzioni: 0, in_totale: null, ultimo_dato: null, fine_auto: null, non_annotabile: null,
      annotazioni_illeggibili: false, annotazioni: annotazioni(),
    }),
    session_log: () => ({
      voci: [...stato.voci], errore: null, incompleta: false, da_decidere: 0, eventi_persi: false,
      scartate_perse: false, sola_lettura: null, annotazioni: annotazioni(),
    }),
    remove_session_annotation: ({ id }) => {
      stato.voci = stato.voci.filter((v) => v.nota !== id);
      return annotazioni();
    },
    close_session: () => null,
    ...extra,
  };
  const p = await pagina(motore);
  await p.premi(p.$("nav-consultazione"));
  await p.premi(p.$("cons-righe").querySelector("button"));
  await p.avanti(600);
  p.stato = stato;
  p.sessione = motore.open_session;
  p.comando = (chiave, azione, box = "voci-righe") =>
    p.$(box).querySelector(`[data-chiave="${chiave}"] ${azione === "vai" ? ".voce-riga" : `[data-azione="${azione}"]`}`);
  return p;
}
const DISCO = "Non riesco a scrivere annotations.csv (disco pieno)";
const ROTTO = `La nota non è stata eliminata: ${DISCO}`;
const rotta = { remove_session_annotation: () => { throw `Nota non salvata. ${DISCO}`; } };

test("rimozione fallita: in tabella e nella colonna si legge che la nota non è stata eliminata", async () => {
  const p = await aperta(undefined, rotta);
  await p.premi(p.comando("nota-1", "rimuovi"));
  await p.avanti(6000);
  assert.equal(p.$("voci-errore").textContent, ROTTO);
  assert.equal(p.$("colonna-errore").textContent, ROTTO);
});

test("rimozione fallita premendo \"Apri\": l'errore compare nell'elenco", async () => {
  const p = await aperta(undefined, rotta);
  await p.premi(p.comando("nota-1", "rimuovi"));
  await p.premi(p.$("cons-torna-elenco"));
  await p.premi(p.$("cons-righe").querySelector("button"));
  assert.equal(p.visibile("cons-errore"), ROTTO);
  assert.equal(p.chiamate.filter((c) => c === "open_session").length, 1);
});

test("rimozione fallita premendo \"Chiudi sessione\" da Registrazione: l'errore compare", async () => {
  const p = await aperta(undefined, rotta);
  await p.premi(p.comando("nota-1", "rimuovi"));
  await p.premi(p.$("nav-registrazione"));
  await p.premi(p.$("chiudi-sessione"));
  assert.equal(p.visibile("cons-errore"), ROTTO);
  assert.ok(!p.chiamate.includes("close_session"));
});

test("rimozione fallita premendo \"Esporta\": l'errore compare e l'esportazione non si apre", async () => {
  const p = await aperta(undefined, rotta);
  await p.premi(p.comando("nota-1", "rimuovi"));
  await p.premi(p.$("cons-esporta"));
  assert.equal(p.visibile("cons-errore"), ROTTO);
  assert.equal(p.$("finestra-esporta").open, false);
});

// "Modifica" sulla nota 1 e, se c'è `testo`, lo si scrive senza salvare.
async function inModifica(testo) {
  const p = await aperta();
  await p.premi(p.comando("nota-1", "modifica"));
  p.campo = p.$("cons-finestrella").querySelector("textarea");
  if (testo !== undefined) {
    p.campo.value = testo;
    p.campo.emetti("input");
  }
  await p.premi(p.comando("nota-1", "rimuovi"));
  p.domanda = p.$("finestra-modulo");
  p.risposta = async (valore) => {
    await p.premi(p.domanda.querySelectorAll("button").find((b) => b.value === valore));
    await p.avanti(6000);
  };
  return p;
}

test("X sulla nota in modifica con testo non salvato: \"Continua a scrivere\" non elimina nulla", async () => {
  const p = await inModifica("bozza");
  assert.equal(p.domanda.open, true);
  await p.avanti(6000);
  assert.ok(!p.chiamate.includes("remove_session_annotation"));
  await p.risposta("");
  assert.ok(!p.chiamate.includes("remove_session_annotation"));
  assert.equal(p.campo.value, "bozza");
  assert.equal(p.campo.visibile, true);
});

test("X sulla nota in modifica: \"Scarta il testo\" avvia la rimozione", async () => {
  const p = await inModifica("bozza");
  await p.risposta("scarta");
  assert.equal(p.campo.visibile, false);
  assert.ok(p.chiamate.includes("remove_session_annotation"));
});

test("X sulla nota in modifica senza modifiche: nessuna domanda", async () => {
  const p = await inModifica();
  assert.equal(p.domanda.open, false);
  assert.equal(p.campo.visibile, false);
  await p.avanti(6000);
  assert.ok(p.chiamate.includes("remove_session_annotation"));
});

// "Rimuovi" dalla tabella e i 5 secondi.
async function rimuovi(p, id) {
  await p.premi(p.comando(`nota-${id}`, "rimuovi"));
  await p.avanti(6000);
}
const aFuoco = (p) => p.document.activeElement;

test("dopo la rimozione il focus va allo stesso comando della riga vicina", async () => {
  const p = await aperta([nota(1), nota(2), nota(3)]);
  await rimuovi(p, 2);
  assert.equal(aFuoco(p), p.comando("nota-3", "rimuovi"));
  await rimuovi(p, 3);
  assert.equal(aFuoco(p), p.comando("nota-1", "rimuovi"));
});

test("se la riga vicina non ha quel comando, il focus va al suo comando dell'ora", async () => {
  const p = await aperta([nota(1), anomalia(2)]);
  await rimuovi(p, 1);
  assert.equal(aFuoco(p), p.comando("hr-2", "vai"));
});

test("a tabella vuota il focus va al filtro scelto", async () => {
  const p = await aperta([nota(1)]);
  await rimuovi(p, 1);
  assert.equal(aFuoco(p), p.$("voci-filtri").querySelector('[data-filtro="all"]'));
});

test("allo scadere il focus si sposta senza far scorrere la pagina", async () => {
  for (const voci of [[nota(1), nota(2)], [nota(1)]]) {
    const p = await aperta(voci);
    await rimuovi(p, 1);
    assert.notEqual(aFuoco(p), p.document.body);
    assert.equal(aFuoco(p).opzioniFocus?.preventScroll, true);
  }
});

test("rimozione non riuscita: il focus resta sulla riga", async () => {
  const p = await aperta(undefined, rotta);
  await rimuovi(p, 1);
  assert.equal(aFuoco(p), p.comando("nota-1", "rimuovi"));
});

test("chi intanto è altrove non si vede portare via il focus", async () => {
  const p = await aperta();
  await p.premi(p.comando("nota-1", "rimuovi"));
  p.$("nav-registrazione").focus();
  await p.avanti(6000);
  assert.equal(aFuoco(p), p.$("nav-registrazione"));
});

// I grafici vuoti bastano perché la colonna a fianco elenchi le voci.
const grafico = () => {
  const vuoto = { tratti: [], alto: 0, basso: 0 };
  return { da_ms: 0, a_ms: 10000, battito: vuoto, rr: vuoto, hrv: vuoto, ecg: vuoto, segni: [], finestre: [], tacche: [], media: null, ecg_originale: false };
};

test("sull'anomalia eliminata resta solo il recupero, che prende il focus", async () => {
  const voce = anomalia(1);
  const decide_anomaly = ({ decisione }) => {
    voce.categoria = decisione === "discard" ? "scartata" : "anomalia";
    return { annotazioni: [] };
  };
  const p = await aperta([voce], { session_chart: grafico, decide_anomaly });
  const comandi = () => p.$("colonna-righe").querySelectorAll("button").filter((b) => b.dataset.azione);
  await p.premi(p.comando("hr-1", "discard", "colonna-righe"));
  assert.deepEqual(comandi().map((b) => b.dataset.azione), ["undo"]);
  assert.equal(aFuoco(p), comandi()[0]);
  await p.premi(comandi()[0]);
  assert.deepEqual(comandi().map((b) => b.dataset.azione), ["discard"]);
  assert.equal(aFuoco(p), comandi()[0]);
});

// ---- La notte aperta con i componenti comuni ----

const righe = (p, box = "voci-righe") => p.$(box).children;
const celle = (tr) => tr.children.map((td) => td.textContent);
const fermi = (p, box) => righe(p, box).filter((r) => r.querySelectorAll("button").some((b) => b.tabIndex === 0)).length;

test("testata e menu: il titolo della notte, l'ora di inizio accanto, lo stato solo se non è \"Completata\"", async () => {
  const p = await aperta();
  assert.equal(p.$("cons-titolo").textContent, "Notte tra il 31 dicembre 2029 e il 1 gennaio 2030");
  assert.equal(p.$("cons-info-inizio").textContent, "00:00");
  assert.equal(p.$("cons-info-stato-box").hidden, true);
  assert.equal(p.$("sessione-data").textContent, "Notte tra il 31 dicembre 2029 e il 1 gennaio 2030");
  assert.equal(p.$("sessione-inizio").textContent, "Dalle 00:00, 1 h");
  assert.equal(p.$("sessione-stato").hidden, true);
});

test("la colonna mostra il testo della nota, intero nel title, e il tipo se non c'è", async () => {
  const p = await aperta([nota(1), anomalia(2)], { session_chart: grafico });
  const [prima, seconda] = righe(p, "colonna-righe").map((li) => li.querySelector(".avv-testo"));
  assert.deepEqual([prima.textContent, prima.title], ["testo 1", "testo 1"]);
  assert.equal(seconda.textContent, "Battito alto");
});

test("la colonna è un solo fermo del Tab e si scorre con Su e Giù", async () => {
  const p = await aperta([nota(1), nota(2), nota(3)], { session_chart: grafico });
  assert.equal(fermi(p, "colonna-righe"), 1);
  p.comando("nota-1", "vai", "colonna-righe").focus();
  await p.tasto("ArrowDown");
  assert.equal(p.document.activeElement, p.comando("nota-2", "vai", "colonna-righe"));
  assert.equal(p.document.activeElement.getAttribute("aria-current"), "true");
  await p.tasto("ArrowUp");
  assert.equal(p.document.activeElement, p.comando("nota-1", "vai", "colonna-righe"));
  assert.equal(fermi(p, "colonna-righe"), 1);
});

test("accanto a \"Nel tratto visibile\" quante righe in elenco e, a parte, quante eliminate", async () => {
  const p = await aperta([nota(1), { ...anomalia(2), categoria: "scartata" }], { session_chart: grafico });
  assert.equal(p.$("colonna-conta").textContent, "1 in elenco, 1 eliminato");
  assert.equal(p.$("voci-sommario").textContent, "1 in elenco, 1 eliminato");
});

test("tabella: Inizio, Fine, Avvenimento, Dettaglio; un'anomalia di un solo valore non ha la Fine", async () => {
  const p = await aperta([{ ...anomalia(1), fine: "00:00:05", dettaglio: "82 bpm, mediana 60 bpm" }, anomalia(2)]);
  assert.deepEqual(celle(righe(p)[0]).slice(0, 4), ["00:00:01", "00:00:05", "Battito alto", "82 bpm, mediana 60 bpm"]);
  assert.deepEqual(celle(righe(p)[1]).slice(0, 4), ["00:00:02", "-", "Battito alto", "-"]);
  assert.deepEqual(righe(p)[0].querySelectorAll("button").map((b) => b.getAttribute("aria-label")), [
    "00:00:01, Battito alto, 82 bpm, mediana 60 bpm",
    "Elimina l'anomalia Battito alto delle 00:00:01",
  ]);
});

test("tabella: un clic su tutta la riga fissa il punto senza cambiare la durata, Esc lo toglie; un solo fermo del Tab", async () => {
  const chieste = [];
  const p = await aperta([nota(1), nota(2), nota(3)], {
    session_chart: (args) => (chieste.push(args), grafico()),
    session_values: () => ({ battito: 60, rr: 1000, hrv: 40, ecg_mv: null }),
  });
  const prima = chieste.length;
  assert.equal(fermi(p, "voci-righe"), 1);
  // Il clic sulla cella del dettaglio arriva alla riga.
  righe(p)[1].emetti("click", { target: righe(p)[1].children[3] });
  await p.avanti(0);
  assert.match(p.$("cons-punto").textContent, /00:00:02/);
  assert.equal(chieste.length, prima);
  assert.equal(p.document.activeElement, p.comando("nota-2", "vai"));
  assert.equal(p.document.activeElement.getAttribute("aria-current"), "true");
  await p.tasto("ArrowDown");
  assert.equal(p.document.activeElement, p.comando("nota-3", "vai"));
  assert.match(p.$("cons-punto").textContent, /00:00:03/);
  await p.tasto("Escape");
  assert.equal(p.$("cons-punto").textContent, "");
  assert.equal(p.$("voci-righe").querySelectorAll("button").filter((b) => b.getAttribute("aria-current")).length, 0);
});

test("tabella: oltre 500 righe si mostrano le prime 500 e si dice quante mancano", async () => {
  const p = await aperta(Array.from({ length: 502 }, (_, i) => nota(i + 1)));
  assert.equal(righe(p).length, 500);
  assert.equal(p.visibile("voci-altre"), "Altri 2: restringi con i filtri");
});

test("con \"Rilevati\" il select filtra per tipo, ed è lo stesso filtro della colonna", async () => {
  const rr = { ...anomalia(2), voce: "Anomalia R-R", segnale: "rr", proposta: { segnale: "rr", inizio: 2 } };
  const p = await aperta([anomalia(1), rr, nota(3)], { session_chart: grafico });
  assert.equal(p.$("voci-tipo").hidden, true);
  await p.premi(p.$("voci-filtri").querySelector('[data-filtro="rilevati"]'));
  assert.equal(p.$("voci-tipo").hidden, false);
  p.$("voci-tipo").value = "rr";
  p.$("voci-tipo").emetti("change");
  await p.avanti(0);
  assert.deepEqual(righe(p).map((tr) => tr.dataset.chiave), ["rr-2"]);
  assert.deepEqual(righe(p, "colonna-righe").map((li) => li.dataset.chiave), ["rr-2", "nota-3"]);
  assert.equal(p.$("cons-fianco").querySelector('[data-colonna="rr"]').getAttribute("aria-pressed"), "true");
});

test("sotto i 1000 px i dettagli della sessione partono chiusi in \"Dettagli\", da 1000 px aperti", async () => {
  for (const largo of [false, true]) {
    const p = await pagina({ snapshot: () => istantanea() }, { largo });
    assert.equal(p.$("cons-dettagli").open, largo);
  }
});

test("il conteggio della colonna e gli eliminati contano tutto il tratto, non il filtro", async () => {
  const rr = { ...anomalia(2), proposta: { segnale: "rr", inizio: 2 }, segnale: "rr" };
  const p = await aperta([anomalia(1), rr, { ...anomalia(3), categoria: "scartata" }], { session_chart: grafico });
  await p.premi(p.$("cons-fianco").querySelector('[data-colonna="rr"]'));
  assert.equal(righe(p, "colonna-righe").length, 1);
  assert.equal(p.$("colonna-conta").textContent, "2 in elenco, 1 eliminato");
});

test("colonna: la nota eliminata lascia il focus alla riga vicina, non al titolo", async () => {
  const p = await aperta([nota(1), nota(2), nota(3)], { session_chart: grafico });
  const rimuovi = async (id) => {
    await p.premi(p.comando(`nota-${id}`, "rimuovi", "colonna-righe"));
    await p.avanti(6000);
  };
  await rimuovi(2);
  assert.equal(aFuoco(p), p.comando("nota-3", "rimuovi", "colonna-righe"));
  await rimuovi(3);
  assert.equal(aFuoco(p), p.comando("nota-1", "rimuovi", "colonna-righe"));
  await rimuovi(1);
  assert.equal(aFuoco(p), p.$("colonna-titolo"));
});

test("\"non disponibile\" ha lo stesso aspetto in tutti i riquadri", async () => {
  const motore = await aperta();
  const p = await aperta(undefined, {
    open_session: () => ({ ...motore.sessione(), battito_medio: null, interruzioni: null }),
  });
  const css = fs.readFileSync(path.join(__dirname, "..", "ui", "style.css"), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
  const [, selettore] = /([^{}]+)\{ font-size: 13px; font-weight: 400; \}/.exec(css);
  const vestiti = p.document.querySelectorAll(selettore.trim());
  for (const id of ["cons-battito-medio", "cons-interruzioni"]) {
    assert.equal(p.$(id).textContent, "non disponibile");
    assert.ok(vestiti.includes(p.$(id)), id);
  }
});

const FILTRO = "Escludi gli R-R che tornano indietro nel tempo";
const casellaFiltro = (p) =>
  p.document.querySelectorAll("label").find((l) => l.textContent.includes(FILTRO)).querySelector("input");
const esportatore = (inviate) => ({
  shift_offset: () => ({ pacchetto: "prova_export.zip", gia_applicato: null }),
  export_folder: () => "/dati",
  export_package: ({ opzioni }) => (inviate.push({ ...opzioni }), "prova_export.zip"),
});

test("a parità di scelte Esporta chiede lo stesso pacchetto, con e senza il filtro degli R-R", async () => {
  for (const filtro of [false, true]) {
    const inviate = [];
    const p = await aperta(undefined, esportatore(inviate));
    p.$("sh-minuti").value = "1";
    p.$("sh-secondi").value = "30";
    p.$("sh-secondi").emetti("input");
    // La casella c'è solo dopo l'apertura della finestra o già nella pagina: si sceglie lì.
    await p.premi(p.$("cons-esporta"));
    casellaFiltro(p).checked = filtro;
    // La casella nel riquadro Shift valeva dall'apertura: si riapre.
    await p.premi(p.$("zip-chiudi"));
    await p.premi(p.$("cons-esporta"));
    await p.premi(p.$("zip-conferma"));
    assert.deepEqual(inviate, [{ note: true, medie: null, scarto_s: 90, filtro }]);
  }
});

test("nei 5 secondi il riassunto conta la nota tra gli eliminati, i filtri le righe mostrate", async () => {
  const p = await aperta([nota(1), nota(2)]);
  await p.premi(p.comando("nota-1", "rimuovi"));
  assert.equal(p.$("voci-sommario").textContent, "1 in elenco, 1 eliminato");
  assert.equal(p.$("voci-filtri").querySelector('[data-filtro="all"] span').textContent, "2");
  await p.premi(p.comando("nota-1", "ripristina"));
  assert.equal(p.$("voci-sommario").textContent, "2 in elenco");
});

test("ritrovare la riga con il focus in colonna non fa una ricerca per ogni riga", async () => {
  const p = await aperta(Array.from({ length: 300 }, (_, i) => ({ ...nota(i), ms: i, nota: i })), { session_chart: grafico });
  await p.premi(p.comando("nota-200", "vai", "colonna-righe"));
  const colonna = p.$("colonna-righe");
  let ricerche = 0;
  const cerca = colonna.querySelector.bind(colonna);
  colonna.querySelector = (s) => (ricerche++, cerca(s));
  // Un'attesa qualunque rifà le righe senza spostare il focus.
  p.window.avvenimenti.attese.avvia("altra", async () => {}, () => {});
  await p.avanti(0);
  assert.equal(aFuoco(p), p.comando("nota-200", "vai", "colonna-righe"));
  assert.ok(ricerche < 10, `${ricerche} ricerche`);
});

test("una nuova nota è \"Nota\": le scelte hanno l'etichetta \"Tipo\" e nessuna è scelta", async () => {
  const salvate = [];
  const p = await aperta(undefined, {
    session_chart: grafico,
    save_session_annotation: (inviata) => (salvate.push(inviata.tipo), []),
  });
  p.window.areaAnnotazioni.open(1000);
  const finestrella = p.$("cons-finestrella");
  const scelte = finestrella.querySelector(".annota-scelte");
  assert.equal(finestrella.querySelector(".annota-etichetta").textContent, "Tipo");
  assert.deepEqual(scelte.children.map((b) => [b.textContent, b.getAttribute("aria-pressed")]),
    [["Risveglio", "false"], ["Movimento", "false"]]);
  finestrella.querySelector("form").emetti("submit");
  await p.avanti(600);
  assert.deepEqual(salvate, ["manual"]);
});

test("l'elenco: titoli della notte, stato solo se non è \"Completata\", \"Apri ZIP\" accanto ad \"Apri cartella\"", async () => {
  const sessione = (dati) => ({ id: dati.nome, data: "15/01/2026", inizio: "22:46:12", durata: "8 h", stato: "Completata", note: [], apribile: true, ...dati });
  const p = await pagina({
    snapshot: () => istantanea(),
    list_sessions: () => ({ cartella: "/dati/prova", sessioni: [
      sessione({ nome: "a" }),
      sessione({ nome: "b", stato: "Interrotta", inizio: "10:00:00", durata: null, note: ["1 interruzione"] }),
      sessione({ nome: "rotta", data: null, inizio: null, durata: null, stato: "Illeggibile", apribile: false }),
    ] }),
  });
  await p.premi(p.$("nav-consultazione"));
  const righe = p.$("cons-righe").children;
  const celle = righe.map((tr) => tr.children.map((c) => c.textContent));
  assert.equal(celle[0].length, 3);
  assert.equal(celle[0][0], "Notte tra il 15 e il 16 gennaio 2026Inizio 22:46");
  assert.equal(celle[1][0], "15 gennaio 2026Inizio 10:00Interrotta1 interruzione");
  assert.equal(celle[2][0], "rottaIlleggibile");
  // Come in EMGPAP: la sessione che non si apre non ha il pulsante.
  assert.equal(righe[2].querySelector("button"), null);
  assert.equal(celle[1][1], "non disponibile");
  assert.equal(righe[0].querySelector("button").getAttribute("aria-label"), "Apri Notte tra il 15 e il 16 gennaio 2026, inizio 22:46");
  for (const dove of ["nessuna", "vuota", "elenco"]) {
    const cartella = p.$(`cons-apri-cartella-${dove}`);
    assert.equal(cartella.nextElementSibling, p.$(`cons-apri-zip-${dove}`), dove);
  }
});

test("Esporta: scelte, Orari, Pacchetto, Salva in, pulsanti; il filtro degli R-R sta qui e non nello Shift", async () => {
  const p = await aperta(undefined, esportatore([]));
  await p.premi(p.$("cons-esporta"));
  const finestra = p.$("finestra-esporta");
  assert.ok(!p.$("cons-shift").textContent.includes(FILTRO));
  const tutto = finestra.textContent;
  const ordine = ["Esporta per Sleep Guardian", "Segnali originali", "Note e avvenimenti", "Medie mobili", FILTRO,
    "Toglie quei valori dalla copia esportata.", "Orari", "Pacchetto", "Salva in", "Cambia...", "Annulla", "Esporta"];
  let da = 0;
  for (const testo of ordine) {
    const at = tutto.indexOf(testo, da);
    assert.ok(at >= 0, testo);
    da = at + testo.length;
  }
});

const scelta = (p, nome) => p.$("cons-finestrella").querySelector(".annota-scelte").children.find((b) => b.textContent === nome);
const salvare = async (p) => {
  p.$("cons-finestrella").querySelector("form").emetti("submit");
  await p.avanti(600);
};
const risveglio = { ...nota(1), codice: "awakening" };

test("il tipo scelto si toglie premendolo di nuovo, anche modificando un risveglio: si salva \"manual\"", async () => {
  for (const [voce, premi, atteso] of [
    [null, 2, "manual"], [null, 1, "awakening"], [risveglio, 1, "manual"], [risveglio, 0, "awakening"],
  ]) {
    const salvate = [];
    const p = await aperta(voce ? [voce] : undefined, {
      session_chart: grafico,
      save_session_annotation: (inviata) => (salvate.push(inviata.tipo), []),
    });
    if (voce) await p.premi(p.comando("nota-1", "modifica"));
    else p.window.areaAnnotazioni.open(1000);
    for (let i = 0; i < premi; i++) await p.premi(scelta(p, "Risveglio"));
    await salvare(p);
    assert.deepEqual(salvate, [atteso], `${voce ? "modifica" : "nuova"}, ${premi} volte`);
  }
});

test("Esporta non riuscita: motivo e rassicurazione nello stesso riquadro, \"Riprova\" con le stesse scelte; un'altra sessione azzera il filtro", async () => {
  const inviate = [];
  const p = await aperta(undefined, {
    session_chart: grafico,
    ...esportatore(inviate),
    export_package: ({ opzioni }) => {
      inviate.push(JSON.parse(JSON.stringify(opzioni)));
      throw "Spazio su disco insufficiente";
    },
    choose_export_folder: () => "/altrove",
  });
  p.$("cons-media-battito").checked = true;
  p.$("cons-media-battito").emetti("change");
  await p.avanti(600);
  await p.premi(p.$("cons-esporta"));
  p.$("zip-note").checked = false;
  casellaFiltro(p).checked = true;
  await p.premi(p.$("zip-conferma"));
  const messaggio = "Spazio su disco insufficiente. La sessione è invariata e non è rimasto nessun file incompleto. Riprova usa le stesse scelte.";
  assert.equal(p.visibile("zip-errore"), messaggio);
  assert.equal(p.visibile("zip-testo"), "");
  await p.premi(p.$("zip-cambia"));
  assert.equal(p.visibile("zip-errore"), messaggio);
  await p.premi(p.$("zip-conferma"));
  assert.equal(inviate.length, 2);
  assert.deepEqual(inviate[1], inviate[0]);
  assert.equal(inviate[0].note, false);
  assert.equal(inviate[0].filtro, true);
  assert.notEqual(inviate[0].medie, null);
  await p.premi(p.$("zip-chiudi"));
  await p.premi(p.$("chiudi-sessione"));
  await p.premi(p.$("cons-righe").querySelector("button"));
  await p.avanti(600);
  await p.premi(p.$("cons-esporta"));
  assert.equal(casellaFiltro(p).checked, false);
});

// Una registrazione con la nota delle 00:00:01, che poi si rilegge in Consultazione.
test("l'avviso della nota rimasta va via quando la si elimina in Consultazione", async () => {
  // La cartella dell'originale: anche con i separatori di Windows.
  for (const [scadenza, originale] of [[false, "/dati/prova/prova"], [true, "/dati/prova/prova"], [false, "C:\\dati\\prova"]]) {
    let attiva = true;
    // Due note alla stessa ora: finché ne resta una, l'avviso resta.
    const p = await aperta([nota(1), nota(2), { ...nota(3), ora: "00:00:01" }], {
      snapshot: () => istantanea({
        attiva,
        originale: attiva ? null : originale,
        annotazioni: attiva ? [{ id: 9, ora_ms: new Date(2030, 0, 1, 0, 0, 1).getTime(), nome: "" }] : [],
      }),
      remove_annotation: () => { throw "Nota non salvata. disco pieno"; },
      stop_recording: () => (attiva = false),
    });
    await p.premi(p.$("nav-registrazione"));
    await p.avanti(200);
    await p.premi(p.$("elenco-annotazioni").querySelector("button"));
    // Fallita premendo "Ferma", oppure già allo scadere dei 5 secondi.
    if (scadenza) await p.avanti(6000);
    await p.premi(p.$("stop"));
    await p.avanti(600);
    assert.equal(p.visibile("nota-rimasta"), "La nota non è stata eliminata: disco pieno", `scadenza ${scadenza}`);
    await p.premi(p.$("nav-consultazione"));
    // La Registrazione è nascosta: si legge l'avviso in cima a Consultazione.
    await p.avanti(200);
    assert.equal(p.visibile("avviso-reg-errore"), "La nota non è stata eliminata: disco pieno");
    // Un'altra nota non lo toglie.
    await p.premi(p.comando("nota-2", "rimuovi"));
    await p.avanti(6000);
    assert.equal(p.visibile("avviso-reg-errore"), "La nota non è stata eliminata: disco pieno");
    await p.premi(p.comando("nota-1", "rimuovi"));
    await p.avanti(6000);
    assert.equal(p.visibile("avviso-reg-errore"), "La nota non è stata eliminata: disco pieno", "ne resta una");
    await p.premi(p.comando("nota-3", "rimuovi"));
    await p.avanti(6000);
    assert.ok(p.$("nota-rimasta").hidden);
    assert.ok(p.$("avviso-registrazione").hidden, p.visibile("avviso-reg-errore"));
  }
});

test("l'avviso della nota rimasta resta se si elimina la nota della stessa ora di un'altra sessione", async () => {
  let attiva = true;
  const p = await aperta(undefined, {
    snapshot: () => istantanea({
      attiva,
      originale: attiva ? null : "/dati/prova/altra",
      annotazioni: attiva ? [{ id: 9, ora_ms: new Date(2030, 0, 1, 0, 0, 1).getTime(), nome: "" }] : [],
    }),
    remove_annotation: () => { throw "Nota non salvata. disco pieno"; },
    stop_recording: () => (attiva = false),
  });
  await p.premi(p.$("nav-registrazione"));
  await p.avanti(200);
  await p.premi(p.$("elenco-annotazioni").querySelector("button"));
  await p.premi(p.$("stop"));
  await p.avanti(600);
  await p.premi(p.$("nav-consultazione"));
  await p.premi(p.comando("nota-1", "rimuovi"));
  await p.avanti(6000);
  assert.equal(p.visibile("avviso-reg-errore"), "La nota non è stata eliminata: disco pieno");
});

test("registrazione chiusa con l'eliminazione in corso: l'avviso va via eliminando la nota in Consultazione", async () => {
  let attiva = true, rifiuta;
  const p = await aperta(undefined, {
    snapshot: () => istantanea({
      attiva,
      originale: attiva ? null : "/dati/prova/prova",
      annotazioni: attiva ? [{ id: 9, ora_ms: new Date(2030, 0, 1, 0, 0, 1).getTime(), nome: "" }] : [],
    }),
    remove_annotation: () => new Promise((_, no) => (rifiuta = no)),
  });
  await p.premi(p.$("nav-registrazione"));
  await p.avanti(200);
  await p.premi(p.$("elenco-annotazioni").querySelector("button"));
  await p.avanti(6000);
  // Si chiude da sola: l'elenco sparisce, poi risponde il motore.
  attiva = false;
  await p.avanti(600);
  assert.equal(p.$("elenco-annotazioni").children.length, 0);
  rifiuta("Si annota solo durante la registrazione.");
  await p.avanti(600);
  assert.ok(!p.$("nota-rimasta").hidden);
  await p.premi(p.$("nav-consultazione"));
  await p.premi(p.comando("nota-1", "rimuovi"));
  await p.avanti(6000);
  assert.ok(p.$("nota-rimasta").hidden);
});

test("con lo Shift non valido il motivo resta anche dopo \"Cambia...\"", async () => {
  const p = await aperta(undefined, { ...esportatore([]), choose_export_folder: () => "/altrove" });
  p.$("sh-minuti").value = "-1";
  p.$("sh-minuti").emetti("input");
  await p.premi(p.$("cons-esporta"));
  const motivo = p.visibile("zip-errore");
  assert.match(motivo, /^Shift temporale non valido/);
  await p.premi(p.$("zip-cambia"));
  assert.equal(p.visibile("zip-errore"), motivo);
  assert.ok(p.$("zip-conferma").disabled);
});

test("il nome non salvato va via se poi la nota si elimina in Consultazione", async () => {
  let attiva = true;
  const p = await aperta(undefined, {
    snapshot: () => istantanea({
      attiva,
      originale: attiva ? null : "/dati/prova/prova",
      annotazioni: attiva ? [{ id: 9, ora_ms: new Date(2030, 0, 1, 0, 0, 1).getTime(), nome: "" }] : [],
    }),
    rename_annotation: () => { throw "Nota non salvata. disco pieno"; },
    stop_recording: () => (attiva = false),
  });
  await p.premi(p.$("nav-registrazione"));
  await p.avanti(200);
  p.$("elenco-annotazioni").querySelector("input").value = "bozza";
  await p.premi(p.$("stop"));
  await p.avanti(600);
  await p.premi(p.$("nav-consultazione"));
  await p.avanti(200);
  assert.match(p.visibile("avviso-reg-errore"), /"bozza"/);
  await p.premi(p.comando("nota-1", "rimuovi"));
  await p.avanti(6000);
  assert.equal(p.visibile("avviso-reg-errore"), "");
});

// Due note prese in Registrazione, alle 00:00:01 e 00:00:02, i cui nomi lo stop non salva.
async function nomiPersi(voci, extra = {}) {
  let attiva = true;
  const alle = (s) => new Date(2030, 0, 1, 0, 0, s).getTime();
  const p = await aperta(voci, {
    snapshot: () => istantanea({
      attiva,
      originale: attiva ? null : "/dati/prova/prova",
      annotazioni: attiva ? [{ id: 8, ora_ms: alle(1), nome: "" }, { id: 9, ora_ms: alle(2), nome: "" }] : [],
    }),
    rename_annotation: () => { throw "Nota non salvata. disco pieno"; },
    stop_recording: () => (attiva = false),
    ...extra,
  });
  await p.premi(p.$("nav-registrazione"));
  await p.avanti(200);
  // La più recente è in alto.
  const [seconda, prima] = p.$("elenco-annotazioni").querySelectorAll("input");
  prima.value = "uno";
  seconda.value = "due";
  await p.premi(p.$("stop"));
  await p.avanti(600);
  await p.premi(p.$("nav-consultazione"));
  await p.avanti(200);
  p.persi = () => [...p.visibile("avviso-reg-errore").matchAll(/"(\w+)"/g)].map((m) => m[1]).sort();
  return p;
}

test("due nomi persi a ore diverse: eliminandone una resta l'altro", async () => {
  const p = await nomiPersi();
  assert.deepEqual(p.persi(), ["due", "uno"]);
  await p.premi(p.comando("nota-1", "rimuovi"));
  await p.avanti(6000);
  assert.deepEqual(p.persi(), ["due"]);
});

test("un nome dato in un'altra sessione, alla stessa ora, non toglie l'avviso", async () => {
  let attiva = true;
  const p = await aperta([nota(1), nota(2)], {
    snapshot: () => istantanea({
      attiva,
      originale: attiva ? null : "/dati/prova/altra",
      annotazioni: attiva ? [{ id: 9, ora_ms: new Date(2030, 0, 1, 0, 0, 1).getTime(), nome: "" }] : [],
    }),
    rename_annotation: () => { throw "Nota non salvata. disco pieno"; },
    stop_recording: () => (attiva = false),
    save_session_annotation: () => [{ id: 1, codice: "manual", inizio: "00:00:01", nota: "nome" }],
  });
  await p.premi(p.$("nav-registrazione"));
  await p.avanti(200);
  p.$("elenco-annotazioni").querySelector("input").value = "bozza";
  await p.premi(p.$("stop"));
  await p.avanti(600);
  await p.premi(p.$("nav-consultazione"));
  await p.premi(p.comando("nota-1", "modifica"));
  await salvare(p);
  await p.avanti(600);
  assert.match(p.visibile("avviso-reg-errore"), /"bozza"/);
});

test("il nome non salvato va via quando quella nota riceve un nome in Consultazione", async () => {
  const note = (nomi) => nomi.map(([id, s, nota]) => ({ id, codice: "manual", inizio: `00:00:0${s}`, nota }));
  // Salva la nota 1 e il motore risponde con queste note.
  for (const [dopo, restano] of [
    [[[1, 1, "nome"], [2, 2, null]], ["due"]],
    // Senza un nome, o con un'altra nota senza nome alla stessa ora, l'avviso resta.
    [[[1, 1, null], [2, 2, null]], ["due", "uno"]],
    [[[1, 1, "nome"], [3, 1, null], [2, 2, null]], ["due", "uno"]],
    // Spostata a un'altra ora, è sempre quella nota.
    [[[2, 2, null], [1, 5, "nome"]], ["due"]],
    [[[2, 2, null], [1, 5, null]], ["due", "uno"]],
  ]) {
    const p = await nomiPersi([nota(1), nota(2)], { save_session_annotation: () => note(dopo) });
    await p.premi(p.comando("nota-1", "modifica"));
    await salvare(p);
    await p.avanti(600);
    assert.deepEqual(p.persi(), restano, JSON.stringify(dopo));
  }
});
