"use strict";
// Lo Shift temporale ricordato per sessione. node --test app/ui-tests/*.test.js
const test = require("node:test");
const assert = require("node:assert/strict");
const { pagina, istantanea } = require("./pagina.js");

const ZIP = "Aperta da archivio ZIP";
const ILLEGGIBILE = "polarpap.json non si legge: la scelta non verrà ricordata.";
const NON_SCRITTO = "Non riesco a scrivere polarpap.json";

// Come il vero passaggio al motore: una copia in JSON.
const copia = (valore) => JSON.parse(JSON.stringify(valore));

// Due sessioni, "a" e "b": `ricordati` è lo Shift che il motore trova in ciascuna.
async function aperta({ a = {}, b = {}, ...extra } = {}) {
  const ricordati = { a, b };
  const salvati = []; // ciò che si chiede di scrivere
  const visti = []; // gli scarti delle anteprime
  const motore = {
    snapshot: () => istantanea(),
    list_sessions: () => ({
      cartella: "/dati/prova",
      sessioni: ["a", "b"].map((id) => ({ id, nome: id, data: "01/01/2030", inizio: "00:00:00", durata: "1 h", stato: "Completata", note: [], apribile: true })),
    }),
    open_session: ({ id }) => ({
      chiave: id, nome: id, data: "01/01/2030", inizio: "00:00:00", stato: "Completata",
      titolo: "Completata", testo: "", altri: [], fuso: "UTC", fascia: "prova", durata: "1 h", battito_medio: 60,
      interruzioni: 0, in_totale: null, ultimo_dato: null, fine_auto: null, non_annotabile: null,
      annotazioni_illeggibili: false, annotazioni: [],
      ...ricordati[id].dettaglio,
      scarto: { secondi: ricordati[id].secondi ?? 0, avviso: ricordati[id].avviso ?? null },
    }),
    session_log: () => ({ voci: [], errore: null, incompleta: false, da_decidere: 0, eventi_persi: false, scartate_perse: false, sola_lettura: null, annotazioni: [] }),
    shift_offset: ({ scartoS }) => (visti.push(scartoS), { pacchetto: "prova_export.zip", gia_applicato: null }),
    remember_shift: (args) => {
      salvati.push(copia(args));
      ricordati[args.chiave].secondi = args.scartoS;
      return null;
    },
    export_folder: () => "/dati",
    close_session: () => null,
    ...extra,
  };
  const p = await pagina(motore);
  await p.premi(p.$("nav-consultazione"));
  Object.assign(p, { salvati, visti });
  p.apri = async (indice) => {
    await p.premi(p.$("cons-torna-elenco"));
    await p.premi(p.$("cons-righe").children[indice].querySelector("button"));
    await p.avanti(600);
  };
  p.campi = () => ["verso", "ore", "minuti", "secondi"].map((id) => p.$(`sh-${id}`).value);
  // Come la pagina: "input" mentre si scrive, "change" a valore finito.
  p.scrivi = async (campo, valore, { lascia = true } = {}) => {
    p.$(`sh-${campo}`).value = valore;
    p.$(`sh-${campo}`).emetti("input");
    if (lascia) p.$(`sh-${campo}`).emetti("change");
    await p.avanti(0);
  };
  p.titolo = () => p.$("sh-sommario").textContent;
  await p.apri(0);
  return p;
}

test("all'apertura lo Shift ricordato è nei campi, col segno, e ogni sessione ha il suo", async () => {
  const p = await aperta({ a: { secondi: -150 }, b: { secondi: 3600 } });
  assert.deepEqual(p.campi(), ["-", "0", "2", "30"]);
  assert.equal(p.titolo(), "-2 min 30 s");
  assert.equal(p.visti.at(-1), -150);
  assert.match(p.$("sh-nota").textContent, /resta ricordato per questa sessione/);
  await p.apri(1);
  assert.deepEqual(p.campi(), ["+", "1", "0", "0"]);
  assert.equal(p.visti.at(-1), 3600);
  await p.apri(0);
  assert.deepEqual(p.campi(), ["-", "0", "2", "30"]);
  assert.deepEqual(p.salvati, [], "aprire non scrive");
});

test("un valore valido si salva col segno, anche zero; uno non valido no e resta scritto", async () => {
  const p = await aperta();
  await p.scrivi("minuti", "2");
  await p.scrivi("verso", "-");
  await p.scrivi("minuti", "0");
  assert.deepEqual(p.salvati, [
    { chiave: "a", scartoS: 120 },
    { chiave: "a", scartoS: -120 },
    { chiave: "a", scartoS: 0 },
  ]);
  for (const [campo, valore] of [["ore", "25"], ["secondi", ""], ["minuti", "60"]]) {
    await p.scrivi(campo, valore);
    assert.match(p.visibile("sh-errore"), /^Shift temporale non valido.*al massimo 24 ore/, `${campo} ${valore}`);
    assert.equal(p.$(`sh-${campo}`).value, valore);
    await p.scrivi(campo, "0");
  }
  assert.equal(p.salvati.length, 6, "solo i ritorni a zero");
  await p.scrivi("ore", "24");
  assert.equal(p.salvati.at(-1).scartoS, -86400);
  assert.equal(p.visibile("sh-errore"), "");
  await p.scrivi("secondi", "1");
  assert.equal(p.salvati.at(-1).scartoS, -86400);
  await p.premi(p.$("cons-esporta"));
  assert.match(p.visibile("zip-errore"), /^Shift temporale non valido/);
});

test("un salvataggio fallito si dice, il valore resta; quello dopo che riesce toglie il messaggio", async () => {
  let guasto = true;
  const p = await aperta({ remember_shift: () => { if (guasto) throw NON_SCRITTO; return null; } });
  await p.scrivi("minuti", "2");
  assert.equal(p.visibile("sh-salvataggio"), NON_SCRITTO);
  assert.ok(p.$("cons-shift").open);
  assert.equal(p.$("sh-minuti").value, "2");
  guasto = false;
  await p.scrivi("minuti", "3");
  assert.equal(p.visibile("sh-salvataggio"), "");
});

// Il motore che risponde quando lo dice il test.
function lento() {
  const attese = [];
  return {
    attese,
    remember_shift: (args) => new Promise((si, no) => attese.push({ args: copia(args), si, no })),
  };
}

test("le scritture vanno una alla volta e prima di cambiare sessione si aspettano", async () => {
  const { attese, remember_shift } = lento();
  const p = await aperta({ remember_shift, b: { secondi: 5 } });
  await p.scrivi("minuti", "1");
  await p.scrivi("minuti", "15");
  assert.deepEqual(attese.map((a) => a.args), [{ chiave: "a", scartoS: 60 }]);
  await p.premi(p.$("cons-torna-elenco"));
  await p.premi(p.$("cons-righe").children[1].querySelector("button"));
  const aperte = () => p.chiamate.filter((c) => c === "open_session").length;
  assert.equal(aperte(), 1);
  attese[0].si();
  await p.avanti(0);
  assert.deepEqual(attese[1].args, { chiave: "a", scartoS: 900 });
  assert.equal(aperte(), 1);
  attese[1].si();
  await p.avanti(600);
  assert.equal(aperte(), 2);
  assert.deepEqual(p.campi(), ["+", "0", "0", "5"]);
});

test("un valore scritto e non ancora confermato si salva lasciando la sessione", async () => {
  const p = await aperta();
  await p.scrivi("minuti", "2", { lascia: false });
  assert.deepEqual(p.salvati, []);
  await p.apri(1);
  assert.deepEqual(p.salvati, [{ chiave: "a", scartoS: 120 }]);
});

test("se la scrittura fallisce mentre si lascia la sessione si resta, col messaggio; al secondo tentativo si va", async () => {
  const { attese, remember_shift } = lento();
  const p = await aperta({ remember_shift });
  await p.scrivi("minuti", "2");
  await p.premi(p.$("chiudi-sessione"));
  attese[0].no(NON_SCRITTO);
  await p.avanti(600);
  assert.ok(!p.chiamate.includes("close_session"));
  assert.equal(p.visibile("sh-salvataggio"), NON_SCRITTO);
  assert.equal(p.visibile("cons-errore"), NON_SCRITTO);
  assert.equal(p.$("sh-minuti").value, "2");
  await p.premi(p.$("chiudi-sessione"));
  assert.ok(p.chiamate.includes("close_session"));
  assert.equal(attese.length, 1);
});

test("file illeggibile: Shift a zero, il box si apre, si dice che non verrà ricordato e non si scrive", async () => {
  const p = await aperta({ a: { avviso: ILLEGGIBILE } });
  assert.ok(p.$("cons-shift").open);
  assert.equal(p.visibile("sh-file"), ILLEGGIBILE);
  assert.deepEqual(p.campi(), ["+", "0", "0", "0"]);
  assert.ok(!p.$("sh-nota").textContent.includes("ricordato"));
  await p.scrivi("minuti", "2");
  assert.equal(p.titolo(), "+2 min 0 s");
  await p.apri(1);
  assert.deepEqual(p.salvati, []);
  assert.equal(p.visibile("sh-file"), "");
  assert.ok(!p.$("cons-shift").open);
});

test("da ZIP lo Shift funziona, non si scrive e lo si dice", async () => {
  const p = await aperta({ a: { dettaglio: { titolo: ZIP } } });
  assert.ok(!p.$("sh-corpo").hidden);
  assert.match(p.$("sh-motivo").textContent, /non viene ricordato/);
  assert.ok(!p.$("sh-nota").textContent.includes("ricordato"));
  await p.scrivi("minuti", "2");
  assert.equal(p.titolo(), "+2 min 0 s");
  assert.equal(p.visti.at(-1), 120);
  assert.ok(p.$("cons-esporta").disabled);
  await p.apri(1);
  assert.deepEqual(p.salvati, []);
});

test("Esporta applica lo Shift ricordato, con il segno che si vede", async () => {
  const chieste = [];
  const p = await aperta({ a: { secondi: -150 }, export_package: ({ opzioni }) => (chieste.push(opzioni), "prova_export.zip") });
  await p.premi(p.$("cons-esporta"));
  assert.match(p.$("zip-orari").textContent, /-2 min 30 s/);
  await p.premi(p.$("zip-conferma"));
  assert.equal(chieste[0].scarto_s, -150);
});
