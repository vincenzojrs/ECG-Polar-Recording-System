"use strict";
// Gli stili propri dell'app, quelli che non sono copie del design comune.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

test("negli stili propri nessun colore scritto a mano, nessun testo sotto 12 px, nessun peso 700", () => {
  const ui = path.join(__dirname, "..", "ui");
  const { file } = require("./design.json");
  const propri = fs.readdirSync(ui).filter((nome) => nome.endsWith(".css") && !file[`ui/${nome}`]);
  assert.deepEqual(propri, ["style.css"]);
  for (const nome of [...propri, "index.html"]) {
    const testo = fs.readFileSync(path.join(ui, nome), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
    assert.deepEqual(testo.match(/#[0-9a-f]{3,8}\b(?=[^{}]*[;}])|\b(rgba?|hsla?)\(/gi), null, nome);
    const corpi = [...testo.matchAll(/font(?:-size)?:[^;}]*?(\d+(?:\.\d+)?)px/g)].map((m) => Number(m[1]));
    assert.deepEqual(corpi.filter((px) => px < 12), [], nome);
    assert.deepEqual(testo.match(/font(?:-weight)?:\s*(?:[789]00|bold)/g), null, nome);
  }
});

test("senza avvisi lo spazio sotto la testata è uno solo, anche sotto i 1000 px", () => {
  const leggi = (nome) => fs.readFileSync(path.join(__dirname, "..", "ui", nome), "utf8");
  // Il riquadro vuoto è un figlio in più: si tira su di quanto è il `gap` di .ap-principale.
  const gap = [...leggi("componenti.css").matchAll(/\.ap-principale\{[^}]*?gap:(var\([\w-]+\))/g)].map((m) => m[1]);
  const su = [...leggi("style.css").matchAll(/#cons-avvisi:empty \{ margin-top: calc\(-1 \* (var\([\w-]+\))\)/g)].map((m) => m[1]);
  assert.equal(gap.length, 2);
  assert.deepEqual(su, gap);
});

const leggiPagina = () => fs.readFileSync(path.join(__dirname, "..", "ui", "index.html"), "utf8");

test("ogni errore ha lo stesso posto di stile (ap-errore) e \"Non è per diagnosi\" chiude il menu", async () => {
  const { pagina } = require("./pagina.js");
  const p = await pagina({});
  const errori = p.document.querySelectorAll('[role="alert"]').filter((e) => !e.closest(".annota"));
  assert.ok(errori.length > 5);
  assert.deepEqual(errori.filter((e) => !e.classList.contains("ap-errore")).map((e) => e.id), []);
  const piede = p.document.querySelector("aside").children.at(-1);
  assert.ok(piede.classList.contains("ap-piede"));
  assert.equal(piede.textContent.trim(), "Non è per diagnosi");
  assert.ok(!leggiPagina().includes("Qualcosa non ha funzionato"));
});

test("componenti.css viene dopo style.css: Fascia a 14 px e riquadro spento lo battono per specificità", () => {
  const css = fs.readFileSync(path.join(__dirname, "..", "ui", "style.css"), "utf8");
  assert.match(css, /\.dati \.ap-valore \{ font-size: 14px;/);
  assert.match(css, /\.ap-scheda\.spento \{[^}]*border-style: dashed;/);
});

test("il pulsante di conferma di Esporta è quello principale", async () => {
  const { pagina } = require("./pagina.js");
  const p = await pagina({});
  assert.ok(p.$("zip-conferma").classList.contains("ap-btn--principale"));
});
