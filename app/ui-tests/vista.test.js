"use strict";
// La vista dei grafici: node --test app/ui-tests/*.test.js
const test = require("node:test");
const assert = require("node:assert/strict");
const vista = require("../ui/vista.js");
const { go, night } = vista;

const HOUR = 3600000;
const s = night(1_000_000, 1_000_000 + 8 * HOUR);
const short = night(0, 5000);
const width = (state) => state.stop - state.start;

test("la vista minima è 10 secondi", () => assert.equal(width(go(s, s.origin, 1000)), 10000));
test("la vista non esce dalla notte", () => {
  assert.equal(go(s, s.end - 1000, 60000).stop, s.end);
  assert.equal(go(s, 0, 60000).start, s.origin);
});
test("notte più corta della durata: resta intera", () => assert.equal(width(go(short, 0, HOUR)), short.end - short.origin));
test("le frecce spostano la vista dell'80%", () => {
  const view = go(s, s.origin, 100000);
  assert.equal(vista.shift(view, 1).start, s.origin + 80000);
  assert.equal(vista.shift(vista.shift(view, 1), -1).start, s.origin);
});
test("Esc torna alla notte intera; sulla notte intera non fa nulla", () => {
  const view = go(s, s.origin + HOUR, HOUR);
  assert.equal(width(vista.whole(view)), width(s));
  assert.equal(vista.whole(s), s);
});
test("Maiusc e frecce spostano il punto di 1/100 della vista, almeno 1 s, dentro la notte", () => {
  const view = go(s, s.origin, HOUR);
  assert.equal(vista.step(view, s.origin + 60000, 1), s.origin + 96000);
  assert.equal(vista.step(go(s, s.origin, 10000), s.origin + 5000, -1), s.origin + 4000);
  assert.equal(vista.step(view, s.origin, -1), s.origin);
});
test("il punto spostato da tastiera resta nella vista", () => {
  const view = go(s, s.origin + HOUR, HOUR);
  assert.equal(vista.step(view, view.stop - 1000, 1), view.stop);
  assert.equal(vista.step(view, view.start + 1000, -1), view.start);
});
test("un punto fuori vista riparte dal centro", () => {
  const view = go(s, s.origin + HOUR, HOUR);
  const center = view.start + HOUR / 2;
  assert.equal(vista.step(view, s.origin, 1), center + 36000);
  assert.equal(vista.step(view, s.end, -1), center - 36000);
});

// Due tratti separati da un'interruzione; la seconda colonna del primo ha minimo e massimo.
const curve = { tratti: [[[1000, 60, 60], [2000, 62, 64], [3000, 66, 66]], [[8000, 70, 70]]] };
test("la media al cursore è quella della linea disegnata", () => {
  assert.equal(vista.meanAt(curve, 1000), 60);
  assert.equal(vista.meanAt(curve, 1500), 61);
  assert.equal(vista.meanAt(curve, 2000), 63);
  assert.equal(vista.meanAt(curve, 2500), 65);
  assert.equal(vista.meanAt(curve, 3000), 66);
  assert.equal(vista.meanAt(curve, 8000), 70);
});
test("dove la media non è disegnata non ha valore", () => {
  for (const ms of [0, 3001, 5000, 7999, 9000]) assert.equal(vista.meanAt(curve, ms), null);
  assert.equal(vista.meanAt({ tratti: [] }, 1000), null);
  assert.equal(vista.meanAt(undefined, 1000), null);
});
test("le ampiezze si scrivono in secondi, minuti o finestre", () => {
  assert.deepEqual([10, 60, 90, 300].map(vista.seconds), ["10 s", "1 min", "1 min 30 s", "5 min"]);
  assert.equal(vista.windows(3), "3 finestre, 15 min");
  assert.equal(vista.windows(9), "9 finestre, 45 min");
});


test("la scelta sul grafico è di secondi interi e non esce dalla vista", () => {
  assert.deepEqual(vista.picked(2500, null, 9000), { from: 2000, to: null });
  assert.deepEqual(vista.picked(7200, 2500, 9000), { from: 2000, to: 8000 });
  assert.deepEqual(vista.picked(2100, 9999, 9500), { from: 2000, to: 9000 });
  // Dentro lo stesso secondo è un istante.
  assert.deepEqual(vista.picked(2000, 2000, 9000), { from: 2000, to: null });
});

const proposal = (inizio, origine = "Suggerita") => ({
  categoria: origine === "Scartata" ? "scartata" : "anomalia",
  origine,
  famiglia: "rilevati",
  proposta: { segnale: "hr", inizio },
});
const note = { categoria: "annotazione", famiglia: "tuoi", origine: "A mano", proposta: null };
const table = [proposal("1"), note, proposal("2", "Scartata"), proposal("3", "Confermata"), proposal("4")];

test("Tutto non comprende le eliminate, gli altri filtri una famiglia sola", () => {
  assert.deepEqual(vista.rowsOf(table, "all"), [table[0], note, table[3], table[4]]);
  assert.deepEqual(vista.rowsOf(table, "rilevati"), [table[0], table[3], table[4]]);
  assert.deepEqual(vista.rowsOf(table, "eliminati"), [table[2]]);
  assert.deepEqual(vista.rowsOf(table, "tuoi"), [note]);
  assert.deepEqual(vista.rowsOf(table, "sospetto"), []);
  // Gli eventi tecnici senza famiglia stanno solo in "Tutto".
  const tecnico = { categoria: "evento", famiglia: null };
  const rumore = { categoria: "evento", famiglia: "sospetto" };
  assert.deepEqual(vista.rowsOf([tecnico, rumore], "all"), [tecnico, rumore]);
  assert.deepEqual(vista.rowsOf([tecnico, rumore], "sospetto"), [rumore]);
});

test("dopo uno scarto tocca all'anomalia che segue, o a quella prima", () => {
  assert.equal(vista.nextProposal(table, table[0]), table[3]);
  assert.equal(vista.nextProposal(table, table[4]), table[3]);
  assert.equal(vista.nextProposal([table[0], note], table[0]), undefined);
});

const answer = { voci: table, da_decidere: 2, eventi_persi: false, scartate_perse: false };

test("i conteggi dei filtri e il sommario", () => {
  assert.deepEqual(vista.counts(answer, false), { all: 4, rilevati: 3, tuoi: 1, sospetto: 0, assente: 0, eliminati: 1 });
  assert.equal(vista.summary(answer, false), "4 voci");
});

test("ciò che non si legge non è zero: il conteggio non c'è", () => {
  const events = vista.counts({ ...answer, eventi_persi: true, da_decidere: null }, false);
  assert.deepEqual([events.all, events.sospetto, events.assente, events.rilevati, events.eliminati], [null, null, null, null, 1]);
  assert.equal(vista.counts({ ...answer, scartate_perse: true, da_decidere: null }, false).eliminati, null);
  assert.equal(vista.counts(answer, true).tuoi, null);
  assert.equal(vista.summary({ ...answer, da_decidere: null }, false), "4 voci, anomalie: non disponibile");
  assert.equal(vista.summary({ ...answer, eventi_persi: true, da_decidere: null }, false), "Voci: non disponibile, anomalie: non disponibile");
});

test("sessione interrotta: mancano solo anomalie e scartate, il resto si conta", () => {
  const data = { ...answer, voci: [note, proposal("3", "Confermata")], da_decidere: null, scartate_perse: true };
  assert.deepEqual(vista.counts(data, false, true), { all: 2, rilevati: null, tuoi: 1, sospetto: 0, assente: 0, eliminati: null });
  assert.equal(vista.summary(data, false, true), "2 voci, anomalie: non disponibile");
  // Gli altri file rovinati contano come sempre.
  assert.equal(vista.counts({ ...data, eventi_persi: true }, false, true).all, null);
  assert.equal(vista.counts(data, true, true).all, null);
});

test("esportazione non riuscita: niente frasi contraddittorie o ripetute", () => {
  const fixed = "La sessione di partenza è invariata e non è rimasto nessun file incompleto. Le tue scelte sono ancora qui.";
  assert.deepEqual(vista.exportFailure("Non riesco a scrivere il pacchetto: controlla il disco e la cartella, poi riprova."), { text: fixed, retry: true });
  for (const changed of ["La sessione è cambiata o non c'è più: riaprila in Consultazione.", "La sessione aperta è cambiata: nessuna modifica."]) {
    assert.deepEqual(vista.exportFailure(changed), { text: "", retry: false });
  }
  const damaged = "Il file 000_hr.csv non si può leggere: nessun file è stato creato; la sessione non è cambiata.";
  assert.deepEqual(vista.exportFailure(damaged), { text: "Le tue scelte sono ancora qui.", retry: true });
});

test("lo scarto scritto: solo interi senza segno, minuti e secondi fino a 59", () => {
  assert.equal(vista.offsetSeconds("+", "0", "2", "30"), 150);
  assert.equal(vista.offsetSeconds("-", "1", "0", "5"), -3605);
  for (const wrong of ["", "-1", "1.5", "60"]) assert.equal(vista.offsetSeconds("+", "0", wrong, "0"), null);
  assert.equal(vista.offsetSeconds("+", "0", "0", "60"), null);
});

test("perche' non si esporta: prima la sessione, poi la registrazione", () => {
  assert.equal(vista.exportBlock("Completata", false, false), "");
  assert.equal(vista.exportBlock("Completata", false, true), "Durante una registrazione non si esporta.");
  assert.equal(vista.exportBlock("Interrotta", true, true), "Una sessione interrotta non si esporta.");
  assert.equal(vista.exportBlock("Chiusa per errore di scrittura", false, false), "Una sessione chiusa per errore di scrittura non si esporta.");
  assert.equal(vista.exportBlock("Completata", true, false), "Per esportare estrai prima l'archivio.");
});

test("annotazioni e anomalie del pacchetto: tutte le non scartate sono confermate", () => {
  const famiglie = { annotazione: "tuoi", anomalia: "rilevati", scartata: "rilevati" };
  const voce = (categoria, origine) => ({ categoria, origine, famiglia: famiglie[categoria] ?? null });
  const manual = { codice: "manual" };
  const noise = { codice: "noise" };
  const data = {
    voci: [voce("annotazione", "A mano"), voce("annotazione", "A mano"), voce("anomalia", "Confermata"), voce("anomalia", "Suggerita"), voce("scartata", "Scartata"), voce("evento", "Evento")],
  };
  assert.deepEqual(vista.exportNotes(data, [manual, manual, manual]), { any: true, text: "2 note, 2 anomalie." });
  // Anche senza annotations.csv le proposte entrano.
  assert.deepEqual(vista.exportNotes({ voci: [voce("anomalia", "Suggerita")] }, []), { any: true, text: "0 note, 1 anomalia." });
  assert.deepEqual(vista.exportNotes({ voci: [] }, []), { any: false, text: "0 note, 0 anomalie." });
  // Solo rumore: annotations.csv si può includere.
  assert.deepEqual(vista.exportNotes({ voci: [] }, [noise]), { any: true, text: "0 note, 0 anomalie, rumore compreso." });
  const lost = "Una parte dei dati non si può leggere: nel pacchetto possono mancare delle proposte.";
  assert.equal(vista.exportNotes({ voci: [], incompleta: true }, [manual]).text, `0 note, 0 anomalie. ${lost}`);
  assert.equal(vista.exportNotes({ voci: [], scartate_perse: true }, [manual]).text, `0 note, 0 anomalie. ${lost}`);
  // Tabella non letta: ciò che entra e ciò che non si sa.
  assert.deepEqual(vista.exportNotes(null, [manual]), { any: true, text: `annotations.csv. ${lost}` });
});

test("le medie accese: l'HRV solo con l'RMSSD sugli R-R filtrati", () => {
  const on = { hr: 300, rr: null, hrv: 3 };
  assert.deepEqual(vista.exportAverages(on, true), { medie: on, text: "Battito 5 min; HRV 3 finestre, 15 min", left: "" });
  const left = "HRV esclusa: vale solo per RMSSD su R-R filtrati.";
  assert.deepEqual(vista.exportAverages(on, false), { medie: { hr: 300, rr: null, hrv: null }, text: "Battito 5 min", left });
  assert.deepEqual(vista.exportAverages({ hr: null, rr: null, hrv: 3 }, false), { medie: null, text: "", left });
  assert.equal(vista.exportAverages({ hr: null, rr: 90, hrv: null }, false).text, "R-R 1 min 30 s");
  assert.deepEqual(vista.exportAverages({ hr: null, rr: null, hrv: null }, false), { medie: null, text: "", left: "" });
});

test("i riquadri si chiudono all'avvio della registrazione e si riaprono allo stop, solo al passaggio", () => {
  assert.equal(vista.cardsOpen(false, true), false);
  assert.equal(vista.cardsOpen(true, false), true);
  // Nessun passaggio: resta ciò che ha scelto l'utente.
  assert.equal(vista.cardsOpen(true, true), null);
  assert.equal(vista.cardsOpen(false, false), null);
});

const riga = (categoria, ms) => ({ categoria, ms });
const istanti = (voci) => vista.inView(voci, 1000, 2000).map((row) => row.ms);

test("colonna: anomalie e annotazioni dentro l'intervallo, estremi compresi", () =>
  assert.deepEqual(istanti([riga("anomalia", 1000), riga("annotazione", 1500), riga("anomalia", 2000)]), [1000, 1500, 2000]));
test("colonna: niente eventi; le scartate restano, per poterle recuperare", () =>
  assert.deepEqual(istanti([riga("evento", 1100), riga("scartata", 1200), riga("annotazione", 1300)]), [1200, 1300]));
test("colonna: niente voci fuori intervallo", () =>
  assert.deepEqual(istanti([riga("anomalia", 999), riga("annotazione", 2001)]), []));
test("colonna: in ordine di tempo", () =>
  assert.deepEqual(istanti([riga("annotazione", 1800), riga("anomalia", 1200)]), [1200, 1800]));
test("colonna: nessuna voce, lista vuota", () => assert.deepEqual(istanti([]), []));

// Il cerchio è disegnato su `punto.ms`: per l'HRV sta a metà della finestra.
const cerchiata = (ms, punto) => ({ categoria: "anomalia", ms, punto: { ms: punto } });
test("colonna: tiene la voce se nell'intervallo c'è solo il suo cerchio", () =>
  assert.deepEqual(istanti([cerchiata(900, 1000), cerchiata(950, 2000)]), [900, 950]));
test("colonna: tiene la voce se nell'intervallo c'è solo il suo inizio", () =>
  assert.deepEqual(istanti([cerchiata(1900, 2150)]), [1900]));
test("colonna: esclude la voce con inizio e cerchio fuori", () =>
  assert.deepEqual(istanti([cerchiata(500, 999), cerchiata(2001, 2150), cerchiata(900, 2100)]), []));

test("colonna: tiene la voce la cui barretta attraversa l'intervallo", () =>
  assert.deepEqual(istanti([{ categoria: "anomalia", ms: 500, punto: { ms: 900, fine_ms: 2500 } }]), [500]));

const avviso = (titolo) => ({ titolo, testo: `testo di ${titolo}` });
const titoli = (detail) => vista.notices(detail).map((a) => a.titolo);

const titolo = (data, inizio) => vista.sessionTitle({ data, inizio });
test("titolo: dalle 18:00 alle 04:59 è la notte, negli altri orari il giorno", () => {
  assert.equal(titolo("15/01/2026", "17:59:59"), "15 gennaio 2026");
  assert.equal(titolo("15/01/2026", "18:00:00"), "Notte tra il 15 e il 16 gennaio 2026");
  assert.equal(titolo("15/01/2026", "22:46:00"), "Notte tra il 15 e il 16 gennaio 2026");
  assert.equal(titolo("16/01/2026", "01:11:00"), "Notte tra il 15 e il 16 gennaio 2026");
  assert.equal(titolo("16/01/2026", "04:59:59"), "Notte tra il 15 e il 16 gennaio 2026");
  assert.equal(titolo("16/01/2026", "05:00:00"), "16 gennaio 2026");
});
test("titolo: a cavallo di un mese o di un anno", () => {
  assert.equal(titolo("31/01/2026", "23:00:00"), "Notte tra il 31 gennaio e il 1 febbraio 2026");
  assert.equal(titolo("01/03/2026", "02:00:00"), "Notte tra il 28 febbraio e il 1 marzo 2026");
  assert.equal(titolo("31/12/2026", "23:00:00"), "Notte tra il 31 dicembre 2026 e il 1 gennaio 2027");
  assert.equal(titolo("01/01/2027", "00:30:00"), "Notte tra il 31 dicembre 2026 e il 1 gennaio 2027");
});
test("titolo: l'apostrofo per l'8 e l'11", () => {
  assert.equal(titolo("08/01/2026", "23:00:00"), "Notte tra l'8 e il 9 gennaio 2026");
  assert.equal(titolo("07/01/2026", "23:00:00"), "Notte tra il 7 e l'8 gennaio 2026");
  assert.equal(titolo("11/01/2026", "23:00:00"), "Notte tra l'11 e il 12 gennaio 2026");
  assert.equal(titolo("10/01/2026", "23:00:00"), "Notte tra il 10 e l'11 gennaio 2026");
});
test("avvisi: una sessione normale non ne ha", () =>
  assert.deepEqual(titoli({ titolo: "Completata", testo: "", altri: [], interruzioni: 0 }), []));
test("avvisi: lo stato del titolo e gli altri, nell'ordine", () =>
  assert.deepEqual(
    titoli({ titolo: "Sessione interrotta", testo: "x", altri: [avviso("File illeggibile"), avviso("Aperta da archivio ZIP")], interruzioni: 0 }),
    ["Sessione interrotta", "File illeggibile", "Aperta da archivio ZIP"],
  ));
test("avvisi: i buchi contati stanno nel box Interruzioni, non negli avvisi", () => {
  assert.deepEqual(titoli({ titolo: "Buchi nei dati", testo: "x", altri: [avviso("Perché è finita")], interruzioni: 2 }), ["Perché è finita"]);
  // Senza conteggio il box non lo dice: l'avviso resta.
  assert.deepEqual(titoli({ titolo: "Buchi nei dati", testo: "x", altri: [], interruzioni: null }), ["Buchi nei dati"]);
});

// Una barretta: larga `w` da `x`, alta 20 da `y`.
const barretta = (x, w = 4) => ({ x, w, y: 20 });
const barrette = [barretta(100), barretta(120)];
test("barretta: sopra o entro 8 px", () => {
  assert.equal(vista.MARK_HIGH, 20);
  for (const [x, y] of [[102, 30], [92, 30], [102, 12], [102, 48]]) assert.equal(vista.markAt(barrette, x, y), barrette[0]);
});
test("barretta: più lontano di 8 px nessuna", () => {
  for (const [x, y] of [[91, 30], [102, 11], [102, 49]]) assert.equal(vista.markAt(barrette, x, y), null);
  assert.equal(vista.markAt([], 100, 25), null);
  assert.equal(vista.markAt(undefined, 100, 25), null);
});
test("barretta: larga, si prende su tutta la larghezza", () => {
  const larga = barretta(100, 200);
  assert.equal(vista.markAt([larga], 250, 30), larga);
  assert.equal(vista.markAt([larga], 309, 30), null);
});
test("barretta: fra due vicine vale la più vicina", () => {
  assert.equal(vista.markAt(barrette, 111, 30), barrette[0]);
  assert.equal(vista.markAt(barrette, 113, 30), barrette[1]);
  // Sovrapposte: conta il centro.
  const fitte = [barretta(100, 40), barretta(130, 4)];
  assert.equal(vista.markAt(fitte, 131, 30), fitte[1]);
});

// La voce scelta: il cursore va sull'evento, la durata non cambia.
const vista10 = go(s, s.origin + HOUR, 600000);
const dentro = vista10.start + 60000;
test("clic su una voce nella vista: stessa vista, cursore sul suo punto", () => {
  assert.deepEqual(vista.reveal(vista10, { ms: dentro }), { view: vista10, point: dentro });
  assert.deepEqual(vista.reveal(vista10, { ms: dentro, punto: { ms: dentro + 1000, fine_ms: dentro + 2000 } }), { view: vista10, point: dentro + 1000 });
});
test("clic su una voce a cavallo della vista: il cursore resta nel tratto visibile", () => {
  const prima = { ms: vista10.start - 200000, punto: { ms: vista10.start - 50000, fine_ms: vista10.start + 100000 } };
  assert.deepEqual(vista.reveal(vista10, prima), { view: vista10, point: vista10.start });
});
test("clic su una voce fuori vista: si scorre senza cambiare durata", () => {
  const { view, point } = vista.reveal(vista10, { ms: s.origin + 3 * HOUR });
  assert.equal(point, s.origin + 3 * HOUR);
  assert.deepEqual([view.start, view.stop], [point - 300000, point + 300000]);
});

test("frecce nella colonna: voce accanto, ferme agli estremi", () => {
  const voci = ["a", "b", "c"];
  assert.equal(vista.stepRow(voci, "b", 1), "c");
  assert.equal(vista.stepRow(voci, "b", -1), "a");
  assert.equal(vista.stepRow(voci, "c", 1), "c");
  assert.equal(vista.stepRow(voci, "a", -1), "a");
});
test("frecce nella colonna: senza una scelta a video si parte dal capo", () => {
  assert.equal(vista.stepRow(["a", "b"], null, 1), "a");
  assert.equal(vista.stepRow(["a", "b"], "fuori", -1), "b");
  assert.equal(vista.stepRow([], null, 1), null);
});

test("copia già spostata: lo dicono il box Shift e la finestra Esporta", () => {
  assert.equal(vista.shiftSummary("", null), "Nessuno scarto");
  assert.equal(vista.shiftSummary("+2 min", null), "+2 min");
  assert.equal(vista.shiftSummary(null, "-30 s"), "Non disponibile");
  assert.equal(vista.shiftSummary("", "-30 s"), "Già spostata di -30 s");
  assert.equal(vista.shiftSummary("+2 min", "-30 s"), "Già spostata di -30 s, nuovo scarto +2 min");
  assert.equal(vista.exportTimes("", null), "Come registrati: nessuno scarto nella box Shift temporale.");
  assert.equal(vista.exportTimes("+2 min", null), "Shift temporale di +2 min: si applica a tutto il pacchetto.");
  assert.equal(vista.exportTimes("", "-30 s"), "Già spostata di -30 s. Nessun nuovo scarto nella box Shift temporale.");
  assert.equal(vista.exportTimes("+2 min", "-30 s"), "Già spostata di -30 s. Shift temporale di +2 min: si applica a tutto il pacchetto.");
});

test("colonna: il filtro per segnale riguarda solo le anomalie, le voci Tuoi restano", () => {
  const anomalia = (segnale) => ({ famiglia: "rilevati", segnale });
  const voci = [anomalia("hr"), anomalia("rr"), anomalia("rmssd"), { famiglia: "tuoi", segnale: null }];
  assert.deepEqual(vista.ofSignal(voci, "tutte"), voci);
  assert.deepEqual(vista.ofSignal(voci, "rr"), [voci[1], voci[3]]);
  assert.deepEqual(vista.ofSignal(voci, "rmssd"), [voci[2], voci[3]]);
});
