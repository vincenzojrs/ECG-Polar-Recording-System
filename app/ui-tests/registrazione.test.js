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
});

test("se la rimozione di una nota della registrazione fallisce, il comando non parte e si dice perché", async () => {
  const { motore } = registratore({ remove_annotation: () => { throw "disco pieno"; } });
  const p = await pagina(motore);
  await p.premi(elimina(p));
  await p.premi(p.$("stop"));
  assert.ok(!p.chiamate.includes("stop_recording"));
  assert.equal(
    p.visibile("errore-file"),
    "Il comando \"Ferma registrazione\" non è partito: una nota non è stata eliminata. disco pieno",
  );
});

test("\"Ferma registrazione\" a mano elimina subito la nota in attesa, prima dello stop", async () => {
  const { motore } = registratore();
  const p = await pagina(motore);
  await p.premi(elimina(p));
  await p.premi(p.$("stop"));
  const ordine = p.chiamate.filter((c) => c === "remove_annotation" || c === "stop_recording");
  assert.deepEqual(ordine, ["remove_annotation", "stop_recording"]);
});
