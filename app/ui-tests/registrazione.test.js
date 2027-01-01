"use strict";
// Registrazione: le note in attesa di essere eliminate e i comandi. node --test app/ui-tests/*.test.js
const test = require("node:test");
const assert = require("node:assert/strict");
const { pagina, istantanea } = require("./pagina.js");

const NOTA = { id: 1, ora_ms: 1_000_000, nome: "" };

// Il motore: una registrazione con una nota.
function registratore(extra = {}) {
  const stato = { attiva: true, annotazioni: [NOTA] };
  const motore = {
    snapshot: () => istantanea({ attiva: stato.attiva, annotazioni: stato.attiva ? stato.annotazioni : [] }),
    remove_annotation: () => {
      if (!stato.attiva) throw "Si annota solo durante la registrazione.";
      stato.annotazioni = [];
    },
    stop_recording: () => (stato.attiva = false),
    start_recording: () => (stato.attiva = true),
    ...extra,
  };
  return { stato, motore };
}
const elimina = (p) => p.$("elenco-annotazioni").querySelector("button");

// Una nota di un'altra notte, in attesa in Consultazione, che non si riesce a scrivere.
const notteRotta = (p) =>
  p.window.avvenimenti.attese.avvia("notte:altra:7", async () => { throw "disco pieno"; }, () => {});

test("\"Ferma registrazione\" non dipende dalle rimozioni di Consultazione", async () => {
  const { motore } = registratore();
  const p = await pagina(motore);
  notteRotta(p);
  await p.premi(p.$("stop"));
  assert.ok(p.chiamate.includes("stop_recording"));
  // Il comando non l'ha toccata: aspetta ancora i suoi 5 secondi.
  assert.notEqual(p.window.avvenimenti.attese.trascorso("notte:altra:7"), null);
});

// L'errore del motore e come si legge a schermo.
const DISCO = "Non riesco a scrivere annotations.csv (disco pieno).";
const NON_ELIMINATA = `La nota non è stata eliminata: ${DISCO}`;
const discoPieno = { remove_annotation: () => { throw `Nota non salvata. ${DISCO}`; } };

test("rimozione fallita: l'elenco delle note dice che la nota non è stata eliminata", async () => {
  const p = await pagina(registratore(discoPieno).motore);
  await p.premi(elimina(p));
  await p.avanti(5000);
  assert.equal(p.visibile("errore-annotazione"), NON_ELIMINATA);
});

test("rimozione fallita: un altro comando non parte e lo dice una volta sola", async () => {
  const p = await pagina(registratore(discoPieno).motore);
  await p.premi(elimina(p));
  await p.premi(p.$("mostra-cartella"));
  assert.ok(!p.chiamate.includes("reveal"));
  const messaggio = `Il comando "Mostra nella cartella" non è partito. ${NON_ELIMINATA}`;
  assert.equal(p.visibile("errore-file"), messaggio);
  // La fascia di Consultazione non ripete l'errore dell'elenco.
  await p.premi(p.$("nav-consultazione"));
  await p.avanti(200);
  assert.equal(p.visibile("avviso-reg-errore"), messaggio);
});

test("rimozione fallita: \"Ferma registrazione\" ferma al primo clic e avvisa che la nota resta", async () => {
  const p = await pagina(registratore(discoPieno).motore);
  await p.premi(elimina(p));
  await p.premi(p.$("stop"));
  const ordine = p.chiamate.filter((c) => c === "remove_annotation" || c === "stop_recording");
  assert.deepEqual(ordine, ["remove_annotation", "stop_recording"]);
  await p.avanti(600);
  assert.equal(p.visibile("nota-rimasta"), NON_ELIMINATA);
  assert.equal(p.visibile("errore-file"), "");
  await p.premi(p.$("registra"));
  await p.avanti(400);
  assert.equal(p.visibile("nota-rimasta"), "");
});

test("falliscono la rimozione e lo stop: si leggono entrambi", async () => {
  const p = await pagina(registratore({ ...discoPieno, stop_recording: () => { throw "stop non riuscito"; } }).motore);
  await p.premi(elimina(p));
  await p.premi(p.$("stop"));
  await p.avanti(600);
  assert.equal(p.visibile("nota-rimasta"), NON_ELIMINATA);
  assert.equal(p.visibile("errore-file"), "stop non riuscito");
  assert.equal(p.visibile("errore-annotazione"), "");
});

test("\"Ferma registrazione\" a mano elimina subito la nota in attesa, prima dello stop", async () => {
  const { motore } = registratore();
  const p = await pagina(motore);
  await p.premi(elimina(p));
  await p.premi(p.$("stop"));
  const ordine = p.chiamate.filter((c) => c === "remove_annotation" || c === "stop_recording");
  assert.deepEqual(ordine, ["remove_annotation", "stop_recording"]);
  assert.equal(p.visibile("nota-rimasta"), "");
});

const RIMASTA = "La nota non è stata eliminata: la registrazione si è chiusa prima";

test("stop automatico entro i 5 secondi: la nota resta, si dice, e \"Avvia\" parte al primo clic", async () => {
  const { stato, motore } = registratore();
  const p = await pagina(motore);
  await p.premi(elimina(p));
  await p.avanti(1000);
  stato.attiva = false;
  await p.avanti(400);
  assert.equal(p.visibile("nota-rimasta"), RIMASTA);
  assert.equal(p.window.avvenimenti.attese.trascorso("reg:1"), null);
  await p.avanti(10000);
  // L'attesa è chiusa: il motore non viene più chiamato e il messaggio resta.
  assert.ok(!p.chiamate.includes("remove_annotation"));
  assert.equal(p.visibile("nota-rimasta"), RIMASTA);
  await p.premi(p.$("registra"));
  assert.ok(p.chiamate.includes("start_recording"));
  await p.avanti(400);
  assert.equal(p.visibile("nota-rimasta"), "");
});

test("la registrazione si chiude mentre la rimozione è già partita: la nota resta e si dice", async () => {
  const { stato, motore } = registratore();
  motore.remove_annotation = () => {
    stato.attiva = false;
    throw "Si annota solo durante la registrazione.";
  };
  const p = await pagina(motore);
  await p.premi(elimina(p));
  await p.avanti(5400);
  assert.equal(p.visibile("nota-rimasta"), RIMASTA);
  await p.premi(p.$("registra"));
  assert.ok(p.chiamate.includes("start_recording"));
});

// La prima rimozione di ogni nota fallisce, la seconda riesce; lo stop non riesce e la
// registrazione resta aperta.
function discoPienoUnaVolta(note) {
  const viste = new Set();
  const { stato, motore } = registratore({ stop_recording: () => { throw "stop non riuscito"; } });
  stato.annotazioni = note;
  motore.remove_annotation = ({ id }) => {
    if (!viste.has(id)) {
      viste.add(id);
      throw `Nota non salvata. ${DISCO}`;
    }
    stato.annotazioni = stato.annotazioni.filter((n) => n.id !== id);
  };
  return motore;
}
const eliminaNota = (p, i) => p.$("elenco-annotazioni").querySelectorAll("li")[i].querySelector("button");

test("l'avviso della nota rimasta sparisce quando un secondo \"Elimina\" riesce", async () => {
  const p = await pagina(discoPienoUnaVolta([NOTA]));
  await p.premi(elimina(p));
  await p.premi(p.$("stop"));
  await p.avanti(600);
  assert.equal(p.visibile("nota-rimasta"), NON_ELIMINATA);
  await p.premi(elimina(p));
  await p.avanti(5000);
  assert.equal(p.visibile("nota-rimasta"), "");
});

test("con due note rimaste l'avviso resta finché non sono eliminate entrambe", async () => {
  const p = await pagina(discoPienoUnaVolta([NOTA, { id: 2, ora_ms: 2_000_000, nome: "" }]));
  await p.premi(eliminaNota(p, 0));
  await p.premi(eliminaNota(p, 1));
  await p.premi(p.$("stop"));
  await p.avanti(600);
  await p.premi(eliminaNota(p, 0));
  await p.avanti(5000);
  assert.equal(p.visibile("nota-rimasta"), NON_ELIMINATA);
  await p.premi(eliminaNota(p, 0));
  await p.avanti(5000);
  assert.equal(p.visibile("nota-rimasta"), "");
});

test("la nota non eliminata si legge sia in Registrazione sia in Consultazione, anche dopo lo stop", async () => {
  const p = await pagina(registratore(discoPieno).motore);
  await p.premi(elimina(p));
  await p.premi(p.$("stop"));
  await p.avanti(600);
  assert.equal(p.visibile("nota-rimasta"), NON_ELIMINATA);
  await p.premi(p.$("nav-consultazione"));
  await p.avanti(200);
  assert.equal(p.visibile("avviso-reg-errore"), NON_ELIMINATA);
});

test("un nome non salvato su una nota da eliminare non trattiene \"Ferma registrazione\"", async () => {
  const guasti = { ...discoPieno, rename_annotation: () => { throw `Nota non salvata. ${DISCO}`; } };
  for (const attesa of [0, 5000]) {
    const p = await pagina(registratore(guasti).motore);
    const campo = p.$("elenco-annotazioni").querySelector("input");
    campo.focus();
    campo.value = "bozza";
    await p.premi(elimina(p));
    // In attesa, oppure già fallita allo scadere.
    await p.avanti(attesa);
    await p.premi(p.$("stop"));
    assert.ok(p.chiamate.includes("stop_recording"), `dopo ${attesa} ms`);
  }
});

test("eliminare una nota sposta il focus senza far saltare la pagina", async () => {
  for (const note of [[NOTA, { id: 2, ora_ms: 2_000_000, nome: "" }], [NOTA]]) {
    const { stato, motore } = registratore();
    stato.annotazioni = note;
    motore.remove_annotation = ({ id }) => (stato.annotazioni = stato.annotazioni.filter((n) => n.id !== id));
    const p = await pagina(motore);
    await p.premi(elimina(p));
    assert.equal(p.document.activeElement.dataset.azione, "ripristina");
    assert.equal(p.document.activeElement.opzioniFocus?.preventScroll, true, "Ripristina");
    await p.avanti(5000);
    assert.equal(p.document.activeElement.opzioniFocus?.preventScroll, true, "allo scadere");
    assert.notEqual(p.document.activeElement, p.document.body);
  }
});

test("un nome riscritto dopo un'eliminazione fallita trattiene di nuovo \"Ferma\" la prima volta", async () => {
  const guasti = { ...discoPieno, rename_annotation: () => { throw `Nota non salvata. ${DISCO}`; } };
  const p = await pagina(registratore(guasti).motore);
  await p.premi(elimina(p));
  await p.avanti(5000);
  const campo = p.$("elenco-annotazioni").querySelector("input");
  campo.value = "di nuovo";
  campo.emetti("input");
  await p.premi(p.$("stop"));
  assert.ok(!p.chiamate.includes("stop_recording"));
});

test("l'errore delle note sta sotto l'elenco: comparendo non sposta \"Elimina\"", async () => {
  const p = await pagina(registratore().motore);
  assert.equal(p.$("elenco-annotazioni").nextElementSibling, p.$("errore-annotazione"));
});

// Dopo un'eliminazione fallita la nota si tiene: allo stop non si dice più che non è stata eliminata.
async function tenuta(tieni) {
  const { motore } = registratore({ ...discoPieno, rename_annotation: () => null });
  const p = await pagina(motore);
  await p.premi(elimina(p));
  await p.avanti(5000);
  await tieni(p);
  await p.premi(p.$("stop"));
  await p.avanti(600);
  assert.ok(p.chiamate.includes("stop_recording"));
  assert.ok(p.$("nota-rimasta").hidden, p.$("nota-rimasta").textContent);
  await p.premi(p.$("nav-consultazione"));
  await p.avanti(200);
  assert.ok(p.$("avviso-registrazione").hidden, p.visibile("avviso-reg-errore"));
}

test("nota tenuta riscrivendo il nome: allo stop nessun avviso di eliminazione", () => tenuta(async (p) => {
  const campo = p.$("elenco-annotazioni").querySelector("input");
  campo.value = "tengo";
  campo.emetti("input");
  campo.emetti("blur");
  await p.avanti(600);
}));

test("nota tenuta con \"Elimina\" e poi \"Ripristina\": allo stop nessun avviso di eliminazione", () => tenuta(async (p) => {
  await p.premi(elimina(p));
  await p.premi(p.$("elenco-annotazioni").querySelector('[data-azione="ripristina"]'));
}));

// Il nome riscritto non si salva: la nota si tiene lo stesso, e ciò che manca è il nome.
test("nota tenuta con un nome che non si salva: il secondo \"Ferma\" dice il nome, non l'eliminazione", async () => {
  const guasti = { ...discoPieno, rename_annotation: () => { throw `Nota non salvata. ${DISCO}`; } };
  const p = await pagina(registratore(guasti).motore);
  await p.premi(elimina(p));
  await p.avanti(5000);
  const campo = p.$("elenco-annotazioni").querySelector("input");
  campo.value = "tengo";
  campo.emetti("input");
  await p.premi(p.$("stop"));
  await p.avanti(600);
  await p.premi(p.$("stop"));
  await p.avanti(600);
  assert.ok(p.chiamate.includes("stop_recording"));
  await p.premi(p.$("nav-consultazione"));
  await p.avanti(200);
  const avviso = p.visibile("avviso-reg-errore");
  assert.match(avviso, /^Nome non salvato per la nota delle .*"tengo"\.$/);
  assert.ok(p.$("nota-rimasta").hidden);
});
