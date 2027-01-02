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
  p.premiTasto = async (campo, key) => {
    p.$(`sh-${campo}`).emetti("keydown", { key });
    await p.avanti(0);
  };
  p.esci = async (campo) => {
    p.$(`sh-${campo}`).emetti("blur");
    await p.avanti(0);
  };
  p.ricordato = () => p.$("sh-nota").textContent.includes("resta ricordato");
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
  assert.equal(p.titolo(), "+2 min");
  await p.apri(1);
  assert.deepEqual(p.salvati, []);
  assert.equal(p.visibile("sh-file"), "");
  assert.ok(!p.$("cons-shift").open);
});

test("da ZIP lo Shift funziona, non si scrive e lo si dice", async () => {
  const p = await aperta({ a: { dettaglio: { titolo: ZIP } } });
  assert.ok(!p.$("sh-corpo").hidden);
  assert.match(p.$("sh-motivo").textContent, /non viene ricordato.*dopo.*scrivi(lo)? di nuovo/i);
  assert.ok(!p.$("sh-nota").textContent.includes("ricordato"));
  await p.scrivi("minuti", "2");
  assert.equal(p.titolo(), "+2 min");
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

test("dopo un salvataggio fallito, Invio o l'uscita dal campo riprovano lo stesso valore", async () => {
  for (const riprova of [(p) => p.premiTasto("minuti", "Enter"), (p) => p.esci("minuti")]) {
    let guasto = true;
    const chiesti = [];
    const p = await aperta({ remember_shift: ({ scartoS }) => { chiesti.push(scartoS); if (guasto) throw NON_SCRITTO; return null; } });
    await p.scrivi("minuti", "2");
    assert.ok(!p.ricordato(), "fallito");
    await riprova(p);
    assert.deepEqual(chiesti, [120, 120]);
    assert.ok(!p.ricordato());
    guasto = false;
    await riprova(p);
    assert.deepEqual(chiesti, [120, 120, 120]);
    assert.equal(p.visibile("sh-salvataggio"), "");
    assert.ok(p.ricordato());
    await riprova(p);
    await p.premiTasto("minuti", "a");
    assert.equal(chiesti.length, 3, "riuscito, non si ripete");
  }
});

test("mentre una scrittura è in corso uscire dal campo non ne accoda un'altra", async () => {
  const { attese, remember_shift } = lento();
  const p = await aperta({ remember_shift });
  await p.scrivi("minuti", "2");
  attese[0].no(NON_SCRITTO);
  await p.avanti(0);
  await p.esci("minuti");
  await p.esci("minuti");
  attese[1].si();
  await p.avanti(0);
  assert.equal(attese.length, 2);
});

test("l'errore di salvataggio non passa a un'altra sessione", async () => {
  const chiesti = [];
  const p = await aperta({ remember_shift: ({ chiave }) => { chiesti.push(chiave); throw NON_SCRITTO; } });
  await p.scrivi("minuti", "2");
  await p.apri(1);
  assert.equal(p.visibile("sh-salvataggio"), "");
  assert.ok(p.ricordato());
  await p.esci("minuti");
  assert.deepEqual(chiesti, ["a"]);
});

test("un errore che arriva quando la sessione è già un'altra non si mostra", async () => {
  const { attese, remember_shift } = lento();
  const p = await aperta({ remember_shift });
  await p.scrivi("minuti", "2");
  p.window.areaEsporta.session({ chiave: "b", stato: "Completata", titolo: "", altri: [], scarto: { secondi: 0, avviso: null } });
  attese[0].no(NON_SCRITTO);
  await p.avanti(0);
  assert.equal(p.visibile("sh-salvataggio"), "");
  assert.ok(p.ricordato());
});

test("le anteprime arrivate in ordine sbagliato non coprono l'ultima", async () => {
  const attese = [];
  const p = await aperta({ shift_offset: ({ scartoS }) => new Promise((si) => attese.push({ scartoS, si })) });
  await p.scrivi("minuti", "1");
  await p.scrivi("minuti", "15");
  for (const a of [...attese].reverse()) a.si({ nuovo_inizio: `+${a.scartoS}`, pacchetto: null, gia_applicato: null });
  await p.avanti(0);
  assert.equal(p.$("sh-inizio").textContent, "+900");
  assert.equal(p.titolo(), "+15 min");
});

test("finché non arriva la prima anteprima non si vede quella della sessione di prima", async () => {
  let ferma = false;
  const p = await aperta({
    a: { secondi: 60 },
    shift_offset: () => (ferma ? new Promise(() => {}) : { inizio: "22:00:00", fine: "06:00:00", nuovo_inizio: "22:01:00", nuova_fine: "06:01:00", gia_applicato: null }),
  });
  assert.equal(p.titolo(), "+1 min");
  ferma = true;
  await p.apri(1);
  assert.equal(p.titolo(), "");
  for (const id of ["inizio-originale", "fine-originale", "inizio", "fine"]) assert.equal(p.$(`sh-${id}`).textContent, "", id);
});

test("una sessione non completata non scrive", async () => {
  const p = await aperta({ a: { dettaglio: { stato: "Chiusa per errore di scrittura" } } });
  await p.scrivi("minuti", "2");
  await p.premiTasto("minuti", "Enter");
  await p.apri(1);
  assert.deepEqual(p.salvati, []);
});

test("con un valore non valido \"Con lo shift\" mostra \"-\"", async () => {
  const p = await aperta();
  await p.scrivi("ore", "25");
  assert.deepEqual([p.$("sh-inizio").textContent, p.$("sh-fine").textContent], ["-", "-"]);
});

test("il valore col segno omette le parti a zero, nel riassunto, in Esporta e in Registrazione", async () => {
  for (const [secondi, testo] of [[3600, "+1 h"], [-3605, "-1 h 5 s"], [600, "+10 min"], [3720, "+1 h 2 min"]]) {
    const p = await aperta({ a: { secondi }, snapshot: () => istantanea({ attiva: true, scarto: secondi }) });
    await p.avanti(200);
    assert.equal(p.titolo(), testo);
    assert.equal(p.$("scarto-impostato").textContent, testo);
    assert.ok(p.$("avviso-reg-scarto").textContent.endsWith(` ${testo}`), p.$("avviso-reg-scarto").textContent);
  }
  for (const [secondi, testo] of [[3600, "+1 h"], [-3605, "-1 h 5 s"]]) {
    const p = await aperta({ a: { secondi } });
    await p.premi(p.$("cons-esporta"));
    assert.ok(p.$("zip-orari").textContent.includes(`${testo}:`), p.$("zip-orari").textContent);
  }
  const p = await aperta({ snapshot: () => istantanea({ attiva: true, scarto: 0 }) });
  await p.avanti(200);
  assert.equal(p.$("scarto-impostato").textContent, "0 s");
});

test("dopo \"Estrai\" lo Shift scritto nello ZIP non si porta nella cartella", async () => {
  const p = await aperta({
    a: { dettaglio: { titolo: ZIP } },
    extract_session: () => ({
      chiave: "estratta", nome: "a", data: "01/01/2030", inizio: "00:00:00", stato: "Completata",
      titolo: "Completata", testo: "", altri: [], fuso: "UTC", fascia: "prova", durata: "1 h", battito_medio: 60,
      interruzioni: 0, in_totale: null, ultimo_dato: null, fine_auto: null, non_annotabile: null,
      annotazioni_illeggibili: false, annotazioni: [], scarto: { secondi: 0, avviso: null },
    }),
  });
  await p.scrivi("minuti", "2");
  await p.premi(p.$("cons-avvisi").querySelector("button"));
  await p.avanti(600);
  assert.deepEqual(p.campi(), ["+", "0", "0", "0"]);
  assert.deepEqual(p.salvati, []);
});
