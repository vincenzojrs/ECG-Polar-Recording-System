"use strict";
// Consultazione: le rimozioni dalla tabella degli avvenimenti. node --test app/ui-tests/*.test.js
const test = require("node:test");
const assert = require("node:assert/strict");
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
  const annotazioni = () => stato.voci.filter((v) => v.nota !== null).map((v) => ({ id: v.nota, codice: v.codice }));
  const motore = {
    snapshot: () => istantanea(),
    list_sessions: () => ({
      cartella: "/dati/prova",
      sessioni: [{ id: "s", nome: "prova", data: "1 gennaio", inizio: "00:00", durata: "1 h", stato: "Completata", note: [], apribile: true }],
    }),
    open_session: () => ({
      chiave: "s", nome: "prova", data: "1 gennaio", giorno: "1 gennaio", inizio: "00:00:00", stato: "Completata",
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
  p.comando = (chiave, azione, box = "voci-righe") =>
    p.$(box).querySelector(`[data-chiave="${chiave}"] [data-azione="${azione}"]`);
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
