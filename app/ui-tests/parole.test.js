"use strict";
// Le parole a schermo sono quelle della tabella "Testi" del design system: node --test app/ui-tests/*.test.js
// Si leggono i testi di index.html, degli script propri e del motore (test esclusi). Nomi di
// comandi, campi, file e selettori non sono testi a schermo e non contano.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const VIETATE = /(?<![\w.#-])(scart[oi]|scartat[oaie]|segnapost[oi]|marcator[ei]|voc[ei]|event[oi]|annotazion[ei]|offset|rimuovi|rimoss[aoie]|SleepGuardian)(?![\w-])|Con lo scarto/i;
// Testi letterali che restano: sono valori scambiati tra motore e interfaccia, non si leggono.
const ECCEZIONI = new Set(["Scartata"]);
// Nei sorgenti una parola sola tutta minuscola è un identificatore ("rimuovi", "offset"):
// in index.html invece si legge.
const aSchermo = (testo, sorgente = true) =>
  VIETATE.test(testo) && !ECCEZIONI.has(testo) && !(sorgente && /^[a-z0-9_]+$/.test(testo));

const base = path.join(__dirname, "..");
const leggi = (nome) => fs.readFileSync(path.join(base, nome), "utf8");

function pagina() {
  const html = leggi("ui/index.html").replace(/<!--[\s\S]*?-->/g, "");
  const attributi = [...html.matchAll(/(?:aria-label|placeholder|title)="([^"]*)"/g)].map((m) => m[1]);
  return [...attributi, ...html.split(/<[^>]*>/)];
}

// I testi tra virgolette di un sorgente, senza commenti né inserti `${...}` e `{...}`.
function letterali(sorgente) {
  const pezzi = sorgente.matchAll(/\/\/.*|\/\*[\s\S]*?\*\/|b?'(?:\\.|[^'\\\n])'|"(?:\\[\s\S]|[^"\\])*"|'(?:\\.|[^'\\\n])*'|`(?:\\[\s\S]|[^`\\])*`|\/(?![/*])(?:\\.|\[(?:\\.|[^\]\\])*\]|[^/\\\n])+\//g);
  return [...pezzi].map((m) => m[0]).filter((p) => /^["'`]/.test(p))
    .map((p) => p.slice(1, -1).replace(/\$?\{[^{}]*\}/g, " "));
}

test("nessuna parola vietata nei testi a schermo", () => {
  const copie = require("./design.json").file;
  const script = fs.readdirSync(path.join(base, "ui")).filter((n) => n.endsWith(".js") && !copie[`ui/${n}`]);
  const motore = fs.readdirSync(path.join(base, "src-tauri/src")).filter((n) => n.endsWith(".rs"));
  const testi = [
    ...pagina().map((t) => ["index.html", t.trim()]),
    ...script.flatMap((n) => letterali(leggi(`ui/${n}`)).map((t) => [n, t])),
    ...motore.flatMap((n) => letterali(leggi(`src-tauri/src/${n}`).split("#[cfg(test)]\nmod ")[0]).map((t) => [n, t])),
  ];
  assert.ok(testi.length > 500);
  assert.deepEqual(testi.filter(([file, testo]) => aSchermo(testo, file !== "index.html")), []);
});

test("il controllo vede un testo vietato e lascia stare gli identificatori", () => {
  for (const testo of ["Scarto non valido", "Voci non disponibili.", "Rimuovi nota delle 22:00", "SleepGuardian", "Nessun evento.", "Le scartate", "nota scartata"]) {
    assert.ok(aSchermo(testo), testo);
  }
  for (const testo of ["rimuovi", "annotazione", "#voci-righe", "annotations.csv", "Scarta il testo", "errore-scarto"]) {
    assert.ok(!aSchermo(testo), testo);
  }
  // In index.html anche una parola sola, minuscola, si legge.
  assert.ok(aSchermo("evento", false));
});
