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

// Il nome che lo stop lascia fuori dal file, come si legge a schermo.
const perso = (nome) => `Nome non salvato per la nota delle ${new Date(NOTA.ora_ms).toLocaleTimeString("it-IT")}: "${nome}".`;
const volte = (testo, parte) => testo.split(parte).length - 1;
const ferme = (p) => p.chiamate.filter((c) => c === "stop_recording").length;
const rifiutato = () => { throw `Nota non salvata. ${DISCO}`; };
const scrivi = (p, nome) => {
  const campo = p.$("elenco-annotazioni").querySelector("input");
  campo.focus();
  campo.value = nome;
  campo.emetti("input");
  return campo;
};

// In Registrazione e poi in Consultazione il testo si legge una volta sola.
async function siLegge(p, atteso) {
  await p.avanti(600);
  assert.equal(p.visibile("errore-file"), atteso);
  assert.equal(p.visibile("errore-annotazione"), "");
  await p.premi(p.$("nav-consultazione"));
  await p.avanti(200);
  assert.equal(p.visibile("avviso-reg-errore"), atteso);
  await p.premi(p.$("nav-registrazione"));
}

test("\"Ferma registrazione\" ferma al primo clic anche con un nome non salvato, poi lo si legge", async () => {
  for (const extra of [{ rename_annotation: rifiutato }, { ...discoPieno, rename_annotation: rifiutato }]) {
    const p = await pagina(registratore(extra).motore);
    // Anche dopo un'eliminazione fallita, con il nome riscritto.
    if (extra.remove_annotation) {
      await p.premi(elimina(p));
      await p.avanti(5000);
    }
    scrivi(p, "bozza");
    await p.premi(p.$("stop"));
    assert.equal(ferme(p), 1);
    await siLegge(p, perso("bozza"));
    assert.ok(p.$("nota-rimasta").hidden);
    assert.equal(ferme(p), 1);
    // Con la registrazione successiva il testo va via.
    await p.premi(p.$("registra"));
    await p.avanti(600);
    assert.equal(p.visibile("errore-file"), "");
  }
});

test("la registrazione si chiude da sola, anche per errore di scrittura: il nome non salvato si legge", async () => {
  for (const errore of [null, "Errore di scrittura: disco pieno."]) {
    const { stato, motore } = registratore();
    const chiusa = motore.snapshot;
    motore.snapshot = () => {
      const vista = chiusa();
      if (!stato.attiva) vista.registrazione.errore = errore;
      return vista;
    };
    const p = await pagina(motore);
    scrivi(p, "mai salvato");
    stato.attiva = false;
    await p.avanti(600);
    assert.equal(p.visibile("errore-file"), [errore, perso("mai salvato")].filter(Boolean).join(" "));
    await p.premi(p.$("nav-consultazione"));
    await p.avanti(200);
    const avviso = p.$("avviso-registrazione").textContent;
    assert.equal(volte(avviso, perso("mai salvato")), 1, avviso);
  }
});

test("un salvataggio in corso allo stop automatico: se riesce il testo va via, se fallisce resta", async () => {
  for (const riesce of [true, false]) {
    let rispondi;
    const { stato, motore } = registratore({
      rename_annotation: () => new Promise((si, no) => (rispondi = riesce ? si : () => no("disco pieno"))),
    });
    const p = await pagina(motore);
    scrivi(p, "in corso").emetti("blur");
    await p.avanti(200);
    stato.attiva = false;
    await p.avanti(600);
    assert.equal(p.visibile("errore-file"), perso("in corso"));
    rispondi();
    await p.avanti(600);
    await siLegge(p, riesce ? "" : perso("in corso"));
  }
});

test("il nome di una nota eliminata davvero non si riporta", async () => {
  // A mano, con l'eliminazione in attesa; da sola, con l'eliminazione già partita.
  const p = await pagina(registratore({ rename_annotation: rifiutato }).motore);
  scrivi(p, "via");
  await p.premi(elimina(p));
  await p.premi(p.$("stop"));
  await siLegge(p, "");

  let eliminata;
  const { stato, motore } = registratore({
    rename_annotation: rifiutato,
    remove_annotation: () => new Promise((si) => (eliminata = si)),
  });
  const q = await pagina(motore);
  scrivi(q, "via");
  await q.premi(elimina(q));
  await q.avanti(5000);
  stato.attiva = false;
  await q.avanti(600);
  eliminata();
  await q.avanti(600);
  await siLegge(q, "");
});

test("\"Ferma registrazione\" ritenta il salvataggio del nome: se riesce non c'è nessun avviso", async () => {
  let guasto = true;
  const scritti = [];
  const p = await pagina(registratore({
    rename_annotation: ({ name }) => {
      if (guasto) throw `Nota non salvata. ${DISCO}`;
      scritti.push(name);
    },
  }).motore);
  scrivi(p, "ritentato").emetti("blur");
  await p.avanti(200);
  assert.match(p.visibile("errore-annotazione"), /disco pieno/);
  guasto = false;
  await p.premi(p.$("stop"));
  assert.deepEqual(scritti, ["ritentato"]);
  assert.equal(ferme(p), 1);
  await siLegge(p, "");
});
