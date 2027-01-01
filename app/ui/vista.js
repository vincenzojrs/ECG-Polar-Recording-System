"use strict";

// La vista dei grafici: quale tratto della notte si guarda. Tempi in millisecondi, senza DOM.
(() => {
  const SHORTEST = 10000;

  const night = (origin, end) => ({ origin, end, start: origin, stop: end });

  // La vista di `span` (o "all") da `start`, dentro la notte. Se non cambia nulla è la stessa.
  function go(state, start, span) {
    const total = state.end - state.origin;
    const length = span === "all" ? total : Math.min(total, Math.max(SHORTEST, Math.round(span)));
    const from = Math.max(state.origin, Math.min(state.end - length, Math.round(start)));
    if (from === state.start && from + length === state.stop) return state;
    return { ...state, start: from, stop: from + length };
  }

  // Spostarsi con le frecce: l'80% del tratto.
  function shift(state, direction) {
    const length = state.stop - state.start;
    return go(state, state.start + direction * 0.8 * length, length);
  }

  const whole = (state) => go(state, state.origin, "all");

  // Il punto fissato dopo un passo da tastiera: resta nella vista, così si vede.
  // Da fuori vista si riparte dal centro.
  function step(state, point, direction) {
    const by = Math.max(1000, Math.round((state.stop - state.start) / 100));
    const from = point >= state.start && point <= state.stop ? point : Math.round((state.start + state.stop) / 2);
    return Math.max(state.start, Math.min(state.stop, from + direction * by));
  }

  // Il valore di una curva disegnata `{tratti: [[ms, min, max]]}` all'istante `ms`, lungo
  // la linea: da max di un punto a min del successivo. Fuori dai tratti non c'è.
  function meanAt(curve, ms) {
    for (const part of curve?.tratti ?? []) {
      if (ms < part[0][0] || ms > part.at(-1)[0]) continue;
      const next = part.findIndex((p) => p[0] >= ms);
      const [at, low, high] = part[next];
      if (at === ms) return (low + high) / 2;
      const [before, , from] = part[next - 1];
      return from + ((low - from) * (ms - before)) / (at - before);
    }
    return null;
  }

  // Un clic su una voce: la durata non cambia. Se l'evento (fino a `punto.fine_ms`) si vede,
  // il cursore va sul suo punto, tenuto nel tratto visibile; se no la vista scorre fin lì.
  function reveal(state, { ms, punto }) {
    const peak = punto?.ms ?? ms;
    const from = Math.max(state.start, ms);
    const to = Math.min(state.stop, Math.max(peak, punto?.fine_ms ?? ms));
    if (from <= to) return { view: state, point: Math.max(from, Math.min(to, peak)) };
    const length = state.stop - state.start;
    return { view: go(state, peak - length / 2, length), point: peak };
  }

  // Gli istanti scelti sul grafico per un'annotazione: secondi interi, senza superare
  // `end`, la fine della vista. `to` è nullo per un istante.
  function picked(from, to, end) {
    const last = Math.floor(end / 1000);
    const start = Math.min(last, Math.floor(Math.min(from, to ?? from) / 1000));
    const stop = to === null ? start : Math.min(last, Math.ceil(Math.max(from, to) / 1000));
    return { from: start * 1000, to: stop > start ? stop * 1000 : null };
  }

  // Le righe della tabella sotto un filtro: "all", una famiglia o "eliminati".
  const rowsOf = (rows, filter) =>
    rows.filter((row) => {
      const gone = row.categoria === "scartata";
      if (filter === "eliminati") return gone;
      return !gone && (filter === "all" || row.famiglia === filter);
    });

  // Il filtro della colonna, per tipo di anomalia: "tutte", "hr", "rr" o "rmssd". Ciò che
  // non è un'anomalia resta sempre.
  const ofSignal = (rows, signal) =>
    rows.filter((row) => signal === "tutte" || row.famiglia !== "rilevati" || row.segnale === signal);

  // Le voci della colonna a fianco dei grafici: quelle su cui si agisce, scartate comprese, con l'inizio o il
  // punto (`punto`, che per l'HRV sta a metà finestra) da `start` a `stop`, o con la
  // barretta che attraversa l'intervallo.
  function inView(rows, start, stop) {
    const shown = (ms) => ms >= start && ms <= stop;
    return rows
      .filter((row) => row.categoria !== "evento")
      .filter((row) => shown(row.ms) || shown(row.punto?.ms) || (row.ms < start && row.punto?.fine_ms >= start))
      .sort((a, b) => a.ms - b.ms);
  }

  // Le righe di ogni filtro dalla risposta di `session_log`; `null` dove un file non si
  // legge e quindi il numero non si sa: non è zero. Di una sessione interrotta le eliminate
  // non si cercano: mancano solo loro, non le righe di "Tutto".
  function counts(data, notesLost, interrupted = false) {
    const lost = {
      rilevati: data.da_decidere === null,
      tuoi: notesLost,
      sospetto: data.eventi_persi,
      assente: data.eventi_persi,
      eliminati: data.scartate_perse,
    };
    lost.all = data.eventi_persi || notesLost || (!interrupted && (data.da_decidere === null || data.scartate_perse));
    const names = ["all", "rilevati", "tuoi", "sospetto", "assente", "eliminati"];
    return Object.fromEntries(names.map((name) => [name, lost[name] ? null : rowsOf(data.voci, name).length]));
  }

  // Il sommario sul riquadro chiuso.
  function summary(data, notesLost, interrupted = false) {
    // Il totale manca solo se non si leggono i file che danno le righe.
    const known = !(data.eventi_persi || notesLost || (data.scartate_perse && !interrupted));
    const rows = known ? several(rowsOf(data.voci, "all").length, "voce", "voci") : "Voci: non disponibile";
    return data.da_decidere === null ? `${rows}, anomalie: non disponibile` : rows;
  }

  // L'anomalia non scartata dopo `row`, o la più vicina prima.
  function nextProposal(rows, row) {
    const at = rows.indexOf(row);
    const waiting = (other) => other.categoria === "anomalia" && other.proposta !== null;
    return rows.slice(at + 1).find(waiting) ?? rows.slice(0, Math.max(at, 0)).reverse().find(waiting);
  }

  // Le ampiezze delle medie mobili, come si leggono accanto allo slider.
  const seconds = (s) => [s >= 60 && `${Math.floor(s / 60)} min`, s % 60 && `${s % 60} s`].filter(Boolean).join(" ");
  // Ogni finestra HRV copre 5 minuti.
  const windows = (n) => `${n} finestre, ${n * 5} min`;

  const MONTHS = ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre"];
  // Dalle 18:00 alle 04:59 è la notte a cui appartiene l'inizio, negli altri orari il giorno.
  // `data` è "gg/mm/aaaa", `inizio` "hh:mm:ss".
  function sessionTitle({ data, inizio }) {
    const [day, month, year] = data.split("/").map(Number);
    const hour = Number(inizio.slice(0, 2));
    const at = (shift) => new Date(Date.UTC(year, month - 1, day + shift));
    const name = (date, part) =>
      [date.getUTCDate(), part !== "" && MONTHS[date.getUTCMonth()], part === "anno" && date.getUTCFullYear()].filter(Boolean).join(" ");
    if (hour >= 5 && hour < 18) return name(at(0), "anno");
    const first = at(hour >= 18 ? 0 : -1);
    const second = at(hour >= 18 ? 1 : 0);
    const article = (date) => ([8, 11].includes(date.getUTCDate()) ? "l'" : "il ");
    // Il mese e l'anno del primo giorno si scrivono solo se cambiano.
    const part = first.getUTCFullYear() !== second.getUTCFullYear() ? "anno" : first.getUTCMonth() !== second.getUTCMonth() ? "mese" : "";
    return `Notte tra ${article(first)}${name(first, part)} e ${article(second)}${name(second, "anno")}`;
  }

  // Gli avvisi sopra i box. "Completata" è lo stato senza problemi; i buchi, se contati,
  // si leggono già nel box "Interruzioni".
  const notices = ({ titolo, testo, altri, interruzioni }) =>
    [{ titolo, testo }, ...altri].filter(
      (a) => a.titolo !== "Completata" && !(a.titolo === "Buchi nei dati" && interruzioni !== null),
    );

  // L'altezza delle barrette delle anomalie, come i segnaposti di EMGPAP.
  const MARK_HIGH = 20;

  // La barretta (`x` a sinistra, larga `w`, da `y` in giù) entro 8 px dal puntatore;
  // fra più d'una la più vicina, a parità di bordo quella di centro più vicino.
  function markAt(marks, x, y) {
    const away = (m) => Math.hypot(Math.max(m.x - x, x - m.x - m.w, 0), Math.max(m.y - y, y - m.y - MARK_HIGH, 0));
    const centre = (m) => Math.abs(x - m.x - m.w / 2);
    const near = (marks ?? []).filter((m) => away(m) <= 8);
    return near.sort((a, b) => away(a) - away(b) || centre(a) - centre(b))[0] ?? null;
  }

  // La voce che le frecce scelgono dopo `chosen`, fra quelle a video.
  function stepRow(keys, chosen, direction) {
    const at = keys.indexOf(chosen);
    if (at < 0) return keys.at(direction > 0 ? 0 : -1) ?? null;
    return keys[Math.max(0, Math.min(keys.length - 1, at + direction))];
  }

  const several = (n, one, many) => `${n} ${n === 1 ? one : many}`;

  // Scarto in secondi con il segno; `null` se un campo è vuoto, negativo o con decimali.
  function offsetSeconds(sign, ...parts) {
    const valid = parts.every((part) => /^\d{1,4}$/.test(part)) && parts[1] <= 59 && parts[2] <= 59;
    if (!valid) return null;
    const [hours, minutes, secs] = parts.map(Number);
    return (sign === "-" ? -1 : 1) * (hours * 3600 + minutes * 60 + secs);
  }

  // Il riassunto del box Shift. `typed` è il nuovo scarto scritto con il segno, vuoto se
  // zero e `null` se non si legge; `applied` quello già scritto nella copia.
  function shiftSummary(typed, applied) {
    if (typed === null) return "Non disponibile";
    if (!applied) return typed || "Nessuno scarto";
    return `Già spostata di ${applied}${typed ? `, nuovo scarto ${typed}` : ""}`;
  }

  // La riga "Orari" della finestra Esporta.
  function exportTimes(typed, applied) {
    const none = applied ? "Nessun nuovo scarto nella box Shift temporale." : "Come registrati: nessuno scarto nella box Shift temporale.";
    const now = typed ? `Shift temporale di ${typed}: si applica a tutto il pacchetto.` : none;
    return applied ? `Già spostata di ${applied}. ${now}` : now;
  }

  // Perché la sessione non si esporta; vuoto se si può.
  function exportBlock(state, zip, recording) {
    if (state === "Interrotta") return "Una sessione interrotta non si esporta.";
    if (state === "Chiusa per errore di scrittura") return "Una sessione chiusa per errore di scrittura non si esporta.";
    if (zip) return "Per esportare estrai prima l'archivio.";
    return recording ? "Durante una registrazione non si esporta." : "";
  }

  // La frase sotto "Esportazione non riuscita", sopra il motivo, e se "Riprova" può servire.
  function exportFailure(error) {
    // Con la sessione cambiata va riaperta: la chiave di prima non vale più.
    if (/^La sessione (aperta )?è cambiata/.test(error)) return { text: "", retry: false };
    const kept = "Le tue scelte sono ancora qui.";
    // Il motivo di un file rovinato rassicura già sulla sessione.
    if (error.includes("la sessione non è cambiata")) return { text: kept, retry: true };
    return { text: `La sessione di partenza è invariata e non è rimasto nessun file incompleto. ${kept}`, retry: true };
  }

  // La voce "Note e anomalie", dalla risposta di `session_log` (`null` se non si è
  // letta) e dalle righe di annotations.csv. Le proposte non scartate entrano come confermate.
  function exportNotes(data, annotations) {
    const lost = "Una parte dei dati non si può leggere: nel pacchetto possono mancare delle proposte.";
    if (!data) return { any: annotations.length > 0, text: `annotations.csv. ${lost}` };
    const notes = rowsOf(data.voci, "tuoi").length;
    const anomalies = rowsOf(data.voci, "rilevati").length;
    const noise = annotations.some((note) => note.codice === "noise") ? ", rumore compreso" : "";
    let text = `${several(notes, "nota", "note")}, ${several(anomalies, "anomalia", "anomalie")}${noise}.`;
    if (data.incompleta || data.scartate_perse) text += ` ${lost}`;
    return { any: annotations.length + anomalies > 0, text };
  }

  // Le medie accese che entrano nel pacchetto. Sleep Guardian mostra solo l'RMSSD sugli R-R
  // filtrati: con un altro valore a video (`rmssd` falso) la media HRV resta fuori.
  function exportAverages({ hr, rr, hrv }, rmssd) {
    const kept = rmssd ? hrv : null;
    return {
      medie: hr || rr || kept ? { hr, rr, hrv: kept } : null,
      text: [hr && `Battito ${seconds(hr)}`, rr && `R-R ${seconds(rr)}`, kept && `HRV ${windows(kept)}`].filter(Boolean).join("; "),
      left: hrv && !rmssd ? "HRV esclusa: vale solo per RMSSD su R-R filtrati." : "",
    };
  }

  // I riquadri di preparazione (Fascia, Cartella, Scarto) solo al passaggio: `false` all'avvio,
  // `true` allo stop, `null` se non cambia nulla e vale la scelta dell'utente.
  const cardsOpen = (was, recording) => (was === recording ? null : !recording);

  const vista = { shiftSummary, exportTimes, cardsOpen, sessionTitle, notices, markAt, MARK_HIGH, stepRow, offsetSeconds, exportBlock, exportFailure, exportNotes, exportAverages, night, go, shift, whole, step, reveal, picked, rowsOf, ofSignal, inView, counts, summary, nextProposal, meanAt, seconds, windows };
  if (typeof module === "object") module.exports = vista;
  else window.vista = vista;
})();
