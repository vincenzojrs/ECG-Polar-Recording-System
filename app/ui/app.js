"use strict";

const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);
const SAMPLES = 1300; // 10 secondi a 130 Hz

// Scrive solo ciò che cambia: così i lettori di schermo non ripetono e l'elenco resta aperto.
function text(element, value) {
  if (element.textContent !== value) element.textContent = value;
}

function value(id, content, unit = "") {
  const element = $(id);
  const missing = content === null;
  element.className = missing ? "ap-nota" : "ap-valore";
  text(element, missing ? "non disponibile" : content + unit);
}

let listed = "";
function devices(found) {
  const key = JSON.stringify(found);
  if (key === listed) return;
  listed = key;
  const select = $("fasce");
  const chosen = select.value;
  const options = found.map((d) => new Option(`${d.nome} (${d.dbm ?? "?"} dBm)`, d.id));
  select.replaceChildren(...(options.length ? options : [new Option("Nessuna fascia", "")]));
  if (found.some((d) => d.id === chosen)) select.value = chosen;
}

function draw(samples) {
  const canvas = $("ecg");
  const ratio = window.devicePixelRatio || 1;
  const width = canvas.clientWidth;
  const height = canvas.clientHeight;
  canvas.width = width * ratio;
  canvas.height = height * ratio;
  const g = canvas.getContext("2d");
  g.scale(ratio, ratio);
  const center = height / 2;
  const millivolt = Math.min(height / 4, 60);

  // Griglia: un secondo in orizzontale, 0,5 mV in verticale.
  // I colori vengono dal foglio di stile a ogni disegno, così seguono il tema.
  const css = getComputedStyle(canvas);
  g.strokeStyle = css.borderTopColor;
  g.fillStyle = css.color;
  g.font = `12px ${css.fontFamily}`;
  g.beginPath();
  for (let s = 0; s <= 10; s++) {
    const x = (s / 10) * width;
    g.moveTo(x, 0);
    g.lineTo(x, height);
  }
  for (let mv = -2; mv <= 2; mv += 0.5) {
    const y = center - mv * millivolt;
    g.moveTo(0, y);
    g.lineTo(width, y);
  }
  g.stroke();
  for (const mv of [-1, 0, 1]) g.fillText(`${mv} mV`, 4, center - mv * millivolt - 3);

  // Il campione più recente sta a destra.
  g.strokeStyle = css.color;
  g.lineWidth = 1.2;
  g.beginPath();
  samples.forEach((mv, i) => {
    const x = ((SAMPLES - samples.length + i) / (SAMPLES - 1)) * width;
    const y = center - Math.max(-4, Math.min(4, mv)) * millivolt;
    if (i === 0) g.moveTo(x, y);
    else g.lineTo(x, y);
  });
  g.stroke();

  $("senza-ecg").hidden = samples.length > 0;
  canvas.setAttribute("aria-label", samples.length ? "Tracciato ECG degli ultimi 10 secondi" : "ECG non disponibile");
}

// Durata con le unità: "6 min 12 s", "1 h 12 min 44 s".
function duration(seconds) {
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor(seconds / 60) % 60;
  const parts = [`${seconds % 60} s`];
  if (hours || minutes) parts.unshift(`${minutes} min`);
  if (hours) parts.unshift(`${hours} h`);
  return parts.join(" ");
}

// Lo Shift col segno, senza le parti a zero: "+1 h 2 min".
const signed = (s) => (s ? (s > 0 ? "+" : "-") + duration(Math.abs(s)).replace(/\b0 (h|min|s)\b ?/g, "").trim() : duration(0));
const time = (ms) => new Date(ms).toLocaleTimeString("it-IT");
const capital = (s) => s.charAt(0).toUpperCase() + s.slice(1);

function typedOffset() {
  return window.vista.offsetSeconds(...["verso", "ore", "minuti", "secondi"].map((id) => $(id).value));
}

// Uno scarto non valido ferma l'avvio: non diventa zero né un altro numero.
function offset() {
  const seconds = typedOffset();
  $("errore-scarto").hidden = seconds !== null;
  if (seconds === null) {
    $("riquadro-scarto").open = true;
    text($("errore-scarto"), "Shift temporale non valido: scrivi numeri interi senza segno, con minuti e secondi da 0 a 59.");
    // Il riquadro sta sotto: su una finestra bassa il messaggio resterebbe fuori vista.
    $("errore-scarto").scrollIntoView({ block: "nearest" });
    throw "";
  }
  return seconds;
}

// Durante la registrazione i campi mostrano lo scarto in uso, bloccati.
function shift(r) {
  $("scarto").disabled = r.attiva;
  const typed = r.attiva ? r.scarto : typedOffset();
  if (typed !== null) $("errore-scarto").hidden = true;
  // Sul titolo, così si legge anche a riquadro chiuso; vuoto se il valore scritto non è valido.
  text($("scarto-impostato"), typed === null ? "" : signed(typed));
  if (!r.attiva) return;
  const total = Math.abs(r.scarto);
  $("verso").value = r.scarto < 0 ? "-" : "+";
  $("ore").value = Math.floor(total / 3600);
  $("minuti").value = Math.floor(total / 60) % 60;
  $("secondi").value = total % 60;
}

// Le copie fallite restano a video finché l'app è aperta.
function failures(list) {
  $("copia-fallita").hidden = list.length === 0;
  const lines = list.map((f) => `${f.sessione}: l'originale è completo e intatto. ${f.motivo}`);
  text($("copia-errore"), lines.join("\n"));
}

function outcome(r) {
  $("esito").hidden = !r.originale;
  text($("originale"), r.originale ? `Originale: ${r.originale}` : "");
  const state = r.copia?.esito;
  $("copia").hidden = state !== "in_corso" && state !== "creata";
  $("mostra-copia").hidden = state !== "creata";
  text($("copia"), state === "creata" ? `Copia creata: ${r.copia.dettaglio}` : "Creazione della copia...");
}

const EVENTS = {
  recording_started: "Avvio",
  recording_stopped: "Fine",
  auto_stop: "Stop automatico",
  connected: "Fascia collegata",
  disconnected: "Fascia scollegata",
  invalid_data_start: "Dati non validi",
  invalid_data_end: "Segnale di nuovo valido",
  write_error: "Errore di scrittura",
  annotation: "Nota",
};

let shown = "";
function events(r) {
  const key = JSON.stringify(r.eventi);
  if (key === shown) return;
  shown = key;
  const rows = r.eventi.map((e) => {
    const row = document.createElement("tr");
    // Annotazioni, motivi e testi dei file restano come sono scritti.
    const asWritten = e.titolo || e.nome === "annotation" || e.nome === "disconnected";
    const detail = asWritten ? e.dettaglio : capital(e.dettaglio);
    for (const cell of [time(e.ora_ms), e.titolo ?? EVENTS[e.nome] ?? "Avviso tecnico", detail]) {
      row.insertCell().textContent = cell;
    }
    return row;
  });
  $("eventi").replaceChildren(...rows);
}

// Senza un messaggio nuovo resta quello di un nome non ancora salvato.
function noteError(message, input) {
  if (!message) input ??= [...rows.values()].find((row) => row.input.dataset.error)?.input;
  message ||= input?.dataset.error ?? "";
  $("errore-annotazione").hidden = !message;
  text($("errore-annotazione"), message);
}

// Il nome si salva quando si lascia il campo o con Invio; se non riesce, resta scritto.
// I comandi in coda aspettano `saving`: uno stop non deve superare il salvataggio.
let saving = Promise.resolve();
function saveName(input, id) {
  const name = input.value;
  if (name === input.dataset.saved) {
    if (!input.dataset.error) return;
    delete input.dataset.error;
    return noteError("");
  }
  saving = saving
    // Lo stesso testo può essere già in coda: si scrive una volta sola.
    .then(() => name !== input.dataset.saved && invoke("rename_annotation", { id, name }))
    .then(
      () => {
        input.dataset.saved = name;
        delete input.dataset.error;
        noteError("");
      },
      (error) => noteError((input.dataset.error = String(error)), input),
    );
}

// I campi il cui nome la chiusura ha trovato non salvato. Il testo si ricompone ogni volta:
// un salvataggio ancora in corso che poi riesce lo toglie.
const lost = new Set();
const lostNames = () => [...lost]
  .filter((input) => input.value !== input.dataset.saved)
  .map((input) => `Nome non salvato per la nota delle ${input.dataset.at}: "${input.value}".`)
  .join(" ");

function button(label, onClick) {
  const element = document.createElement("button");
  element.type = "button";
  element.className = "ap-btn ap-btn--compatto";
  element.textContent = label;
  element.addEventListener("click", onClick);
  return element;
}

// Una riga per annotazione, creata una volta sola: gli aggiornamenti non
// toccano il campo in cui si scrive.
const rows = new Map();
// Solo quelle della registrazione: le rimozioni di Consultazione non fermano i suoi comandi.
const attese = window.avvenimenti.rimozioni();
let removalFailed = "";
const failedNow = []; // le note non eliminate quando un comando ha fatto partire le attese
const unremoved = new Map(); // id e ora delle note la cui eliminazione è fallita
attese.ascolta(() => rows.forEach(({ paint }) => paint()));
function noteRow({ id, ora_ms }) {
  const row = document.createElement("li");
  const at = time(ora_ms);
  const input = document.createElement("input");
  input.className = "nome-nota";
  input.setAttribute("aria-label", `Nome della nota delle ${at}`);
  input.placeholder = "Nome";
  input.autocomplete = "off";
  input.dataset.saved = "";
  input.dataset.at = at;
  input.addEventListener("blur", () => saveName(input, id));
  input.addEventListener("keydown", (e) => e.key === "Enter" && saveName(input, id));
  // Chi scrive il nome vuole la nota: la sua rimozione in attesa si annulla.
  const key = `reg:${id}`;
  input.addEventListener("input", () => {
    unremoved.delete(id);
    attese.ripristina(key);
  });

  // Senza domande: la riga resta barrata 5 secondi, poi la nota va via.
  const drop = () => {
    const next = row.nextElementSibling ?? row.previousElementSibling;
    const held = row.contains(document.activeElement);
    rows.delete(id);
    row.remove();
    unremoved.delete(id);
    lost.delete(input);
    noteError("");
    // L'avviso fisso resta finché rimane nel file almeno una delle sue note.
    if (keptNotes.delete(id) && !keptNotes.size) $("nota-rimasta").hidden = true;
    if (held) (next?.querySelector("input") ?? $("segna")).focus({ preventScroll: true });
  };
  const remove = button("Elimina", (e) => {
    // Il secondo clic di un doppio clic non conta.
    if (e.detail > 1) return;
    noteError("");
    attese.avvia(key, async () => {
      await saving;
      try {
        await invoke("remove_annotation", { id });
      } catch (error) {
        // Il motore: la registrazione è già chiusa e la nota resta nel file. Non è un'attesa
        // fallita, che fermerebbe il prossimo "Avvia".
        if (!String(error).startsWith("Si annota solo durante la registrazione")) throw error;
        noteKept(CLOSED_FIRST, id);
        // L'elenco può essere già sparito, e con lui l'ora della nota.
        keptNotes.set(id, at);
        return;
      }
      drop();
    }, (error) => {
      failedNow.push(id);
      unremoved.set(id, at);
      noteError((removalFailed = window.registro.notRemoved(error)));
    });
    undo?.focus({ preventScroll: true });
  });
  remove.setAttribute("aria-label", `Elimina la nota delle ${at}`);

  let undo = null;
  const paint = () => {
    const waiting = attese.trascorso(key);
    const held = undo !== null && undo === document.activeElement;
    undo?.remove();
    undo = null;
    remove.hidden = waiting !== null;
    if (waiting !== null) {
      undo = window.avvenimenti.ripristino(waiting, `Ripristina la nota delle ${at}`, () => {
        // La nota si tiene: l'eliminazione fallita prima non si ripete allo stop.
        unremoved.delete(id);
        if (attese.ripristina(key)) remove.focus({ preventScroll: true });
      });
      row.append(undo);
    }
    if (held) (undo ?? remove).focus({ preventScroll: true });
  };

  row.append(at, input, remove);
  rows.set(id, { row, input, paint });
  // La più recente in alto, vicino a "Segna adesso".
  $("elenco-annotazioni").prepend(row);
}

// L'avviso fisso di una nota rimasta nel file, visibile anche a registrazione chiusa.
const CLOSED_FIRST = "La nota non è stata eliminata: la registrazione si è chiusa prima";
const keptNotes = new Map(); // id e ora di quelle di cui parla l'avviso
function noteKept(message, ...ids) {
  for (const id of ids) keptNotes.set(id, rows.get(id)?.input.dataset.at ?? unremoved.get(id));
  text($("nota-rimasta"), message);
  $("nota-rimasta").hidden = false;
}

// Consultazione ha eliminato la nota delle `at` dalla sessione `nome`: se è quella appena
// registrata e a quell'ora non ne resta un'altra, l'avviso non la riguarda più.
let recorded = "";
const justRecorded = (nome) => recorded.split(/[\\/]/).pop() === nome;
const forgetLost = (at) => {
  for (const input of lost) if (input.dataset.at === at) lost.delete(input);
};
// Lo stesso quando la nota delle `at` riceve un nome in Consultazione, e a quell'ora non
// ne resta una senza.
window.notaNominata = (nome, at, notes) => {
  if (justRecorded(nome) && !notes.some((n) => n.inizio === at && !n.nota)) forgetLost(at);
};
window.notaEliminata = (nome, at, notes) => {
  if (!justRecorded(nome) || notes.some((n) => n.inizio === at)) return;
  forgetLost(at);
  for (const [id, kept] of keptNotes) if (kept === at) keptNotes.delete(id);
  if (!keptNotes.size) $("nota-rimasta").hidden = true;
};

let recordedBefore = false;
function annotations(r) {
  recorded = r.originale ?? "";
  // L'avviso di una nota rimasta vale fino alla registrazione successiva.
  if (r.attiva && !recordedBefore) {
    $("nota-rimasta").hidden = true;
    keptNotes.clear();
    unremoved.clear();
    lost.clear();
  }
  recordedBefore = r.attiva;
  // A registrazione chiusa nessuna rimozione può più riuscire: le attese si chiudono qui.
  if (!r.attiva) {
    // Prima che le righe spariscano: il testo non salvato si deve poter rileggere.
    for (const { input } of rows.values()) if (input.value !== input.dataset.saved) lost.add(input);
    for (const id of rows.keys()) if (attese.ripristina(`reg:${id}`)) noteKept(CLOSED_FIRST, id);
    // Fallita prima della chiusura: l'elenco sparisce, l'avviso resta nel posto fisso.
    if (unremoved.size) {
      noteKept(removalFailed, ...unremoved.keys());
      unremoved.clear();
      if ($("errore-annotazione").textContent === removalFailed) noteError("");
    }
  }
  $("annotazione").classList.toggle("spento", !r.attiva);
  $("annotazione-spenta").hidden = r.attiva;
  $("annotazione-attiva").hidden = !r.attiva;
  const ids = new Set(r.annotazioni.map((a) => a.id));
  for (const [id, { row }] of rows) {
    if (ids.has(id)) continue;
    rows.delete(id);
    row.remove();
  }
  for (const note of r.annotazioni) {
    if (!rows.has(note.id)) noteRow(note);
    const { input } = rows.get(note.id);
    // Si aggiorna solo un campo fermo e senza modifiche da salvare.
    if (input !== document.activeElement && input.value === input.dataset.saved) {
      input.value = input.dataset.saved = note.nome;
    }
  }
  $("elenco-annotazioni").hidden = rows.size === 0;
  if (!r.attiva) noteError("");
}

// Il conteggio verso lo stop automatico, come lo tiene il motore.
function countdown(r) {
  if (r.non_valido_s === null) return "";
  const counted = duration(r.non_valido_s);
  if (r.buono_da_s !== null) return `Buono da ${duration(r.buono_da_s)}. Conteggio a ${counted} su 15 min.`;
  if (!r.segnale) return `Conteggio a ${counted} su 15 min.`;
  return `Dati non validi da ${counted}. La registrazione si chiude da sola a 15 min. Nessun suono, solo questo avviso.`;
}

let onlyNext = false;
function folder(r) {
  onlyNext = r.solo_prossima;
  const chosen = r.cartella !== null;
  text($("cartella"), r.cartella ?? "Nessuna cartella scelta");
  const once = `Vale solo per ${r.attiva ? "questa" : "la prossima"} registrazione.`;
  const kind = r.solo_prossima ? once : "Cartella predefinita.";
  const first = "Qui verranno salvate le tue registrazioni. Scegli la cartella predefinita: potrai cambiarla quando vuoi.";
  text($("cartella-nota"), chosen ? `${kind} Qui viene salvata la sessione.` : first);
  $("scegli").hidden = chosen;
  $("cambia").hidden = $("mostra-cartella").hidden = !chosen;
  $("scegli").disabled = $("cambia").disabled = r.attiva;
  $("scritta").hidden = r.attiva || !r.scritta;
  text($("scritta-percorso"), r.scritta ?? "");
}

let recordingBefore = false;
function foldCards(active) {
  const open = window.vista.cardsOpen(recordingBefore, active);
  recordingBefore = active;
  if (open === null) return;
  for (const id of ["fascia", "riquadro-cartella", "riquadro-scarto"]) $(id).open = open;
}

// Errore restituito dall'ultimo comando, finché non se ne preme un altro.
let failed = "";
function recording(r, link) {
  foldCards(r.attiva);
  folder(r);
  $("in-corso").hidden = !r.attiva;
  $("attesa").hidden = r.attiva || (r.pronta && r.cartella !== null);
  const missing = link === "chiusa" ? "Per una nuova registrazione cerca e collega la fascia." : "Avvia si attiva quando la fascia è pronta.";
  text($("attesa"), r.pronta ? "Avvia si attiva quando la cartella è scelta." : missing);
  value("durata", r.durata === null ? null : duration(r.durata));
  value("inizio", r.inizio_ms === null ? null : time(r.inizio_ms));
  $("inizio").className = "";
  events(r);
  $("registra").hidden = r.attiva;
  $("registra").disabled = !r.pronta || !r.cartella;
  $("stop").hidden = !r.attiva;
  const counts = `${r.campioni} campioni ECG, ${r.battiti} battiti`;
  text($("conteggi"), counts);
  $("conteggi").hidden = r.inizio_ms === null;
  const count = countdown(r);
  $("segnale").hidden = !count;
  text($("segnale"), count);
  $("avviso").hidden = !r.avviso;
  text($("avviso"), r.avviso ?? "");
  shift(r);
  outcome(r);
  failures(r.copie_fallite);
  annotations(r);
  // Dopo le righe, che alla chiusura dicono quali nomi si sono persi.
  // Un testo già contenuto nell'altro non si ripete.
  const stopped = r.errore ?? "";
  const both = stopped.includes(failed) ? stopped : failed.includes(stopped) ? failed : `${stopped} ${failed}`;
  const error = [both, lostNames()].filter(Boolean).join(" ");
  $("errore-file").hidden = !error;
  text($("errore-file"), error);
}

function render(view) {
  const focused = document.activeElement;
  // Da leggere prima: allo stop le righe delle annotazioni vengono tolte.
  const annotating = $("annotazione-attiva").contains(focused);
  $("stato").className = `ap-scheda stato-pannello ${view.stato.livello}`;
  text($("livello"), { info: "Informazione", warn: "Attenzione", alert: "Allarme" }[view.stato.livello]);
  text($("titolo"), view.stato.titolo);
  text($("testo"), view.stato.testo);
  const errors = [view.errore_ecg, view.errore_battito].filter(Boolean).join(". ");
  $("errore").hidden = !errors;
  text($("errore"), errors);

  devices(view.fasce);
  const choosing = !view.collegata && view.fasce.length > 0;
  $("fasce").disabled = !choosing;
  $("cerca").hidden = view.ricerca;
  $("cerca").disabled = view.collegata;
  $("ferma").hidden = !view.ricerca;
  $("collega").hidden = !choosing;
  $("scollega").hidden = !view.collegata;
  $("scollega").disabled = view.registrazione.attiva;
  recording(view.registrazione, view.collegamento);

  const r = view.registrazione;
  const device = view.fasce.find((d) => d.id === $("fasce").value);
  $("scelta-fascia").hidden = view.collegata;
  $("dato-nome").hidden = $("dato-dbm").hidden = !view.collegata;
  // `collegata` resta vero anche mentre si ritenta.
  const linking = ["preparazione", "riconnessione"].includes(view.collegamento);
  text($("etichetta-nome"), linking ? "Fascia" : "Fascia collegata");
  value("fascia-nome", device?.nome ?? null);
  value("fascia-dbm", device?.dbm ?? null, " dBm");

  // Contatto e segnale servono dall'avvio. Il segnale si giudica solo in
  // registrazione e, senza ECG, non si può dire "Valido".
  $("riquadro-contatto").hidden = $("riquadro-segnale").hidden = r.inizio_ms === null;
  const judged = r.attiva && (r.segnale !== null || view.ecg.length > 0);
  value("segnale-stato", judged ? (r.segnale ? "Non valido" : "Valido") : null);
  text($("segnale-motivo"), r.attiva && r.segnale ? capital(r.segnale) : "");

  // Se il comando con il focus sparisce da solo, il focus passa a quello accanto.
  const mine = $("area-registrazione").contains(focused);
  const gone = mine && focused.tagName === "BUTTON" && (focused.hidden || focused.disabled);
  // Lo stop spegne il riquadro Annotazione. Chi stava scrivendo va sul titolo:
  // su un pulsante, Invio o Spazio lo azionerebbero.
  if (!r.attiva && annotating) {
    $("titolo").focus();
  } else if (gone) {
    $(r.attiva ? "stop" : view.ricerca ? "ferma" : view.collegata ? "scollega" : "cerca").focus();
  }

  value("battito", view.battito, " bpm");
  value("contatto", view.contatto === null ? null : view.contatto ? "Buono" : "Controlla la fascia");
  value("rr", view.rr_ms, " ms");
  value("batteria", view.batteria, " %");
  draw(view.ecg);
  // Consultazione mostra anche gli errori scritti solo in questa pagina.
  const noted = $("errore-annotazione").textContent;
  // La nota rimasta nel file si legge anche lì.
  const kept = $("nota-rimasta").hidden ? "" : $("nota-rimasta").textContent;
  const onPage = [kept, failed.includes(noted) || noted === kept ? "" : noted, failed, lostNames()];
  window.consultazione.tick(view, onPage.filter(Boolean).join(" "));
}

// Una risposta superata da una richiesta successiva si scarta: toglierebbe la riga
// appena segnata, con il focus.
let asked = 0;
let rendered = 0;
async function refresh() {
  const n = ++asked;
  const view = await invoke("snapshot");
  if (n < rendered) return;
  rendered = n;
  render(view);
}

// Dopo un comando il focus va al comando che ha preso il suo posto.
// I clic vengono ignorati per mezzo secondo: il secondo di un doppio clic
// cadrebbe sul comando opposto, comparso nello stesso punto.
let busy = false;
function command(button, name, args, next) {
  $(button).addEventListener("click", async () => {
    if (busy) return;
    busy = true;
    try {
      failed = "";
      try {
        await saving;
        // Le note in attesa di essere rimosse vanno via ora: dopo, la sessione può essere
        // finita o un'altra. Se una non riesce il comando non parte, tranne "Ferma": non poter
        // fermare è il danno peggiore. Si ferma, e la nota resta nel file con il suo avviso.
        failedNow.length = 0;
        if (!(await attese.subito())) {
          if (name !== "stop_recording") throw `Il comando "${$(button).textContent}" non è partito. ${removalFailed}`;
          noteError("");
          noteKept(removalFailed, ...failedNow);
        }
        if (typeof name === "function") await name();
        else await invoke(name, args?.());
      } catch (error) {
        failed = String(error);
      }
      await refresh();
      const target = $(next);
      if (!target.hidden && !target.disabled) target.focus();
    } finally {
      setTimeout(() => (busy = false), 500);
    }
  });
}
command("cerca", "scan", null, "ferma");
command("ferma", "stop_scan", null, "cerca");
command("collega", "connect", () => ({ id: $("fasce").value }), "scollega");
command("scollega", "disconnect", null, "cerca");
// La prima scelta, o quella che sostituisce una cartella sparita, diventa la predefinita.
async function chooseDefault() {
  if (await invoke("choose_folder")) await invoke("change_folder", { predefinita: true });
}
command("scegli", chooseDefault, null, "registra");

// La finestra nativa di <dialog> tiene il focus dentro, chiude con Esc e lo rende a "Cambia cartella".
$("cambia").addEventListener("click", () => {
  // Con un comando in corso (per esempio "Avvia") la finestra non si apre.
  if (busy) return;
  text($("etichetta-attuale"), onlyNext ? "Cartella attuale (solo per la prossima)" : "Cartella attuale (predefinita)");
  text($("cartella-attuale"), $("cartella").textContent);
  text($("cartella-nuova"), "Non ancora scelta");
  $("predefinita").checked = false;
  $("conferma-cartella").disabled = true;
  $("finestra-cartella").showModal();
});
let browsing = false;
$("sfoglia").addEventListener("click", async () => {
  if (browsing) return;
  browsing = true;
  try {
    const path = await invoke("choose_folder");
    if (path) {
      text($("cartella-nuova"), path);
      $("conferma-cartella").disabled = false;
    }
  } finally {
    browsing = false;
  }
});
$("annulla-cartella").addEventListener("click", () => $("finestra-cartella").close());
async function changeFolder() {
  $("finestra-cartella").close();
  await invoke("change_folder", { predefinita: $("predefinita").checked });
}
command("conferma-cartella", changeFolder, null, "cambia");
for (const [id, che] of [["mostra-cartella", "cartella"], ["mostra-originale", "originale"], ["mostra-copia", "copia"], ["mostra-scritta", "originale"]]) {
  command(id, "reveal", () => ({ che }), id);
}
command("registra", "start_recording", () => ({ scartoS: offset() }), "stop");
// Prima si ritenta di salvare i nomi: questo ascolto precede quello del comando.
$("stop").addEventListener("click", () => rows.forEach(({ input }, id) => saveName(input, id)));
command("stop", "stop_recording", null, "registra");

// Blocco a parte: "Ferma" premuto subito dopo non va perso.
let noting = false;
$("segna").addEventListener("click", async () => {
  if (noting) return;
  noting = true;
  try {
    const id = await invoke("annotate");
    noteError("");
    await refresh();
    rows.get(id)?.input.focus();
  } catch (error) {
    noteError(String(error));
  } finally {
    setTimeout(() => (noting = false), 500);
  }
});

async function loop() {
  try {
    await refresh();
  } finally {
    setTimeout(loop, 200);
  }
}
loop();
