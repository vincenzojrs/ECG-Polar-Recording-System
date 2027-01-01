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
