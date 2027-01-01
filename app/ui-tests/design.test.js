"use strict";
// Le copie del design system non si toccano nell'app: node --test app/ui-tests/*.test.js
// design.json e questo file li scrive `node tools/design.js copia` di Sleep Guardian.
const test = require("node:test");
const assert = require("node:assert/strict");
const { createHash } = require("node:crypto");
const fs = require("node:fs");
const path = require("node:path");

const base = path.join(__dirname, "..");
// Nei file di testo CRLF conta come LF, come in tools/design.js.
function impronta(nome) {
  let dati = fs.readFileSync(path.join(base, nome));
  if (!nome.endsWith(".woff2")) dati = Buffer.from(dati.toString("latin1").replace(/\r\n/g, "\n"), "latin1");
  return createHash("sha256").update(dati).digest("hex");
}

test("le copie del design system sono quelle di Sleep Guardian", () => {
  const { file } = JSON.parse(fs.readFileSync(path.join(__dirname, "design.json"), "utf8"));
  const guasti = Object.entries(file).flatMap(([nome, attesa]) => {
    if (!fs.existsSync(path.join(base, nome))) return [`manca: ${nome}`];
    return impronta(nome) === attesa ? [] : [`modificato nell'app: ${nome}`];
  });
  assert.ok(!guasti.length, `${guasti.join("\n")}\nLe copie non si modificano nell'app: si cambia in Sleep Guardian e si ricopia (node tools/design.js copia <cartella ui>).`);
});
