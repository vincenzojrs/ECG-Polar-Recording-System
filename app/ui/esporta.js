"use strict";

// Esporta in Consultazione: il riquadro Shift e la finestra che crea il pacchetto ZIP
// per Sleep Guardian.
(() => {
  const { invoke, Channel } = window.__TAURI__.core;
  const $ = (id) => document.getElementById(id);
  const CANCELLED = "Esportazione annullata.";
  const NOT_COMPLETED = "Lo Shift temporale accetta solo sessioni completate.";
  const SIGNALS = "ECG, battito, R-R e HRV con i valori registrati";
  const FILTER = "Escludi gli R-R che tornano indietro nel tempo";
  const FROM_ZIP = "Da archivio ZIP lo Shift temporale non viene ricordato. Per esportare estrai prima l'archivio; dopo, scrivi di nuovo lo Shift temporale.";

  let detail = null;
  let last = null; // l'ultima sessione mostrata
  let recording = false;
  let asked = 0;
  let opening = false;
  // La finestra: `phase` è "scelta", "corso", "fallita" o "riuscita"; `job` sono la
  // sessione e le scelte confermate, che "Riprova" ripete.
  let phase = "scelta";
  let job = null;

  function text(element, value) {
    if (element.textContent !== value) element.textContent = value;
  }

  function show(id, message) {
    $(id).hidden = !message;
    text($(id), message);
  }

  // Lo scarto scritto, al massimo 24 ore; `null` se non vale.
  function typed() {
    const offset = window.vista.offsetSeconds(...["verso", "ore", "minuti", "secondi"].map((id) => $(`sh-${id}`).value));
    return offset === null || Math.abs(offset) > 86400 ? null : offset;
  }
  const zip = () => Boolean(detail) && window.consultazione.fromZip(detail);
  const blocked = () => (detail ? window.vista.exportBlock(detail.stato, zip(), recording) : "");

  function renderButton() {
    const reason = blocked();
    $("cons-esporta").disabled = !detail || Boolean(reason);
    show("cons-esporta-motivo", reason);
  }

  function value(id, content) {
    $(id).className = content === null ? "ap-nota" : "";
    text($(id), content ?? "non disponibile");
  }

  // Si ricorda solo ciò che si può esportare da una cartella, con un file che si capisce.
  const remembers = () => detail?.stato === "Completata" && !zip() && !detail.scarto?.avviso;

  // Una scrittura per volta, nell'ordine dei valori: vale l'ultima.
  let sent = 0; // l'ultimo valore mandato al motore
  let saving = null; // la scrittura in corso, con quelle in coda
  let failed = false; // l'ultima scrittura finita di questa sessione non è riuscita

  function save() {
    const offset = typed();
    if (offset === null || !remembers()) return;
    sent = offset;
    const own = detail;
    const next = (saving ?? Promise.resolve())
      .then(() => invoke("remember_shift", { chiave: own.chiave, scartoS: offset }))
      .then(() => "", String)
      .then((reason) => {
        if (saving === next) saving = null;
        if (own === detail) {
          failed = Boolean(reason);
          show("sh-salvataggio", reason);
          if (reason) $("cons-shift").open = true;
          renderNote();
        }
        return reason;
      });
    saving = next;
  }

  // Lo stesso numero riscritto non dà "change": riprovano Invio e l'uscita dal campo.
  function retry() {
    if (failed && !saving) save();
  }

  function renderNote() {
    text($("sh-nota"), `Lo shift si applica a tutto ciò che esporti${remembers() && !failed ? " e resta ricordato per questa sessione" : ""}. Gli originali non cambiano.`);
  }

  // Prima di lasciare la sessione il valore scritto arriva nel file. Torna il motivo se non si può.
  function flush() {
    if (typed() !== sent) save();
    return saving ?? Promise.resolve("");
  }

  // Il riquadro: inizio e fine, originali e con lo scarto scritto, o perché non c'è Shift.
  async function renderShift() {
    const order = ++asked;
    $("cons-shift").hidden = !detail;
    if (!detail) return;
    const incomplete = detail.stato !== "Completata";
    show("sh-motivo", incomplete ? NOT_COMPLETED : zip() ? FROM_ZIP : "");
    $("sh-corpo").hidden = incomplete;
    if (incomplete) return text($("sh-sommario"), "Non disponibile");
    renderNote();
    const offset = typed();
    $("sh-errore").hidden = offset !== null;
    const written = offset === null ? null : offset ? signed(offset) : "";
    if (offset === null) {
      for (const id of ["sh-inizio", "sh-fine"]) value(id, "-");
      text($("sh-sommario"), window.vista.shiftSummary(null, null));
      // La somma di prima non vale per uno scarto che non si legge.
      $("sh-somma").hidden = true;
      return;
    }
    const found = await invoke("shift_offset", { scartoS: offset });
    if (order !== asked || !found) return;
    text($("sh-sommario"), window.vista.shiftSummary(written, found.gia_applicato));
    value("sh-inizio-originale", found.inizio);
    value("sh-fine-originale", found.fine);
    value("sh-inizio", found.nuovo_inizio);
    value("sh-fine", found.nuova_fine);
    $("sh-somma").hidden = !found.gia_applicato;
    if (found.gia_applicato) {
      text($("sh-somma-testo"), `Questa sessione è già una copia con shift ${found.gia_applicato}. Un nuovo shift si somma a quello. Sleep Guardian legge lo shift dalla sessione e non lo applica una seconda volta. In totale ${found.in_totale}.`);
    }
  }

  // La voce delle annotazioni, con la tabella già letta o non riuscita.
  function notesChoice(data) {
    if (detail.annotazioni_illeggibili) return { any: false, text: "annotations.csv non si può leggere." };
    return window.vista.exportNotes(data, detail.annotazioni);
  }

  async function open() {
    if (opening || !detail || blocked()) return;
    opening = true;
    try {
      const session = detail;
      // Le rimozioni in attesa finiscono prima: il pacchetto non deve portarle.
      if (!(await window.consultazione.flushRemovals())) return;
      // Senza la tabella non si sa quante anomalie restano fuori.
      const data = await window.registro.settled();
      const offset = typed();
      const found = offset === null ? null : await invoke("shift_offset", { scartoS: offset });
      if (session !== detail || blocked()) return;
      const folder = await invoke("export_folder");
      if (session !== detail || blocked()) return;
      const notes = notesChoice(data);
      const averages = window.vista.exportAverages(window.consultazione.averages(), window.consultazione.showsRmssd());
      job = {
        chiave: session.chiave,
        offset,
        notes,
        averages,
        name: found?.pacchetto ?? null,
        applied: found?.gia_applicato ?? null,
        folder: folder ?? "",
      };
      for (const [id, on, label] of [
        ["zip-note", notes.any, notes.text],
        ["zip-medie", Boolean(averages.medie), [averages.text, averages.left].filter(Boolean).join(". ") || "Nessuna media mobile accesa."],
      ]) {
        $(id).checked = on;
        $(id).disabled = !on;
        text($(`${id}-testo`), label);
      }
      to("scelta");
    } catch (error) {
      window.consultazione.showError(error);
    } finally {
      opening = false;
    }
  }

  const signals = () => `${SIGNALS}${job.offset ? ", agli orari spostati dallo Shift temporale" : ""}.`;

  // Ciò che il pacchetto creato contiene.
  function contents() {
    const { opzioni } = job;
    return [
      `Segnali originali: ${signals()}`,
      job.offset && `Shift temporale: ${signed(job.offset)}`,
      opzioni.filtro && FILTER,
      opzioni.note && `Note e avvenimenti: ${job.notes.text}`,
      opzioni.medie && `Medie mobili: ${job.averages.text}`,
    ].filter(Boolean);
  }

  const TITLES = {
    scelta: ["Esporta per Sleep Guardian", "Sleep Guardian riceve un solo file con tutti i dati. Scegli che cosa aggiungere ai segnali originali: la sessione resta invariata."],
    corso: ["Esportazione in corso...", "Preparo il pacchetto. La sessione di partenza resta invariata."],
    fallita: ["Esportazione non riuscita", ""], // il testo dipende dal motivo
    riuscita: ["Esportazione riuscita", "La sessione di partenza è invariata. Importa questo file in Sleep Guardian. Se esporti e importi di nuovo, la registrazione si aggiorna senza doppioni."],
  };
  const BUTTONS = {
    scelta: ["Annulla", "Esporta"],
    corso: ["Annulla esportazione", ""],
    fallita: ["Chiudi", "Riprova"],
    riuscita: ["Chiudi", "Mostra nella cartella"],
  };

  function progress(percent) {
    $("zip-progresso").setAttribute("aria-valuenow", percent);
    $("zip-progresso").firstElementChild.style.width = `${percent}%`;
    text($("zip-percentuale"), `${percent}%`);
  }

  function to(next, reason = "") {
    phase = next;
    const choosing = next === "scelta";
    text($("zip-titolo"), TITLES[next][0]);
    const failure = next === "fallita" ? window.vista.exportFailure(reason) : null;
    // Il motivo e che cosa resta stanno insieme, nello stesso riquadro.
    const invalid = choosing && job.offset === null;
    // Ciò che il riquadro di errore dice in questa fase: resta anche dopo "Cambia...".
    job.message = invalid
      ? "Shift temporale non valido: correggilo nel riquadro Shift temporale prima di esportare."
      : failure ? [/[.!?]$/.test(reason) ? reason : `${reason}.`, failure.text].filter(Boolean).join(" ") : "";
    show("zip-testo", TITLES[next][1]);
    show("zip-errore", job.message);
    $("zip-scelte").hidden = $("zip-orari-box").hidden = !choosing;
    if (choosing) {
      text($("zip-segnali"), `Sempre inclusi: ${signals()}`);
      $("zip-orari-box").hidden = invalid;
      text($("zip-orari"), window.vista.exportTimes(job.offset ? signed(job.offset) : "", job.applied));
    }
    $("zip-avanzamento").hidden = next !== "corso";
    // La cartella si cambia anche dopo un errore, prima di "Riprova".
    $("zip-destinazione").hidden = next === "corso";
    $("zip-cambia").hidden = $("zip-cartella-box").hidden = next === "riuscita";
    text($("zip-cartella"), job.folder);
    $("zip-pacchetto-box").hidden = !job.name;
    text($("zip-pacchetto-etichetta"), next === "fallita" ? "Pacchetto non creato" : "Pacchetto");
    text($("zip-pacchetto"), job.name ?? "");
    $("zip-contenuto-box").hidden = next !== "riuscita";
    if (next === "riuscita") {
      $("zip-contenuto").replaceChildren(...contents().map((line) => {
        const item = document.createElement("li");
        item.textContent = line;
        return item;
      }));
    }
    const [left, right] = BUTTONS[next];
    text($("zip-chiudi"), left);
    $("zip-chiudi").disabled = false;
    $("zip-conferma").hidden = !right || failure?.retry === false;
    $("zip-conferma").disabled = invalid;
    text($("zip-conferma"), right);
    if (!$("finestra-esporta").open) $("finestra-esporta").showModal();
    $("zip-titolo").focus();
  }

  async function run() {
    const own = job;
    own.cancelled = false;
    progress(0);
    to("corso");
    const channel = new Channel();
    channel.onmessage = (percent) => own === job && progress(percent);
    try {
      own.name = await invoke("export_package", { chiave: own.chiave, opzioni: own.opzioni, avanzamento: channel });
      to("riuscita");
    } catch (error) {
      if (own.cancelled && String(error) === CANCELLED) return close();
      to("fallita", String(error));
    }
  }

  async function changeFolder() {
    const own = job;
    $("zip-cambia").disabled = $("zip-conferma").disabled = true;
    try {
      const folder = await invoke("choose_export_folder");
      if (folder !== null) own.folder = folder;
      show("zip-errore", own.message);
    } catch (error) {
      show("zip-errore", String(error));
    }
    $("zip-cambia").disabled = false;
    if (own !== job) return;
    $("zip-conferma").disabled = phase === "scelta" && own.offset === null;
    text($("zip-cartella"), own.folder);
  }

  function close() {
    phase = "scelta";
    $("finestra-esporta").close();
  }

  async function confirm() {
    if (phase === "scelta") {
      job.opzioni = {
        note: $("zip-note").checked,
        medie: $("zip-medie").checked ? job.averages.medie : null,
        scarto_s: job.offset,
        filtro: $("zip-filtro").checked,
      };
      await run();
    } else if (phase === "fallita") {
      await run();
    } else if (phase === "riuscita") {
      try {
        await invoke("reveal_package", { chiave: job.chiave });
        show("zip-errore", "");
      } catch (error) {
        show("zip-errore", String(error));
      }
    }
  }

  function leave() {
    if (phase !== "corso") return close();
    job.cancelled = true;
    $("zip-chiudi").disabled = true;
    invoke("cancel_export");
  }

  // I due pulsanti cambiano significato sul posto: il secondo clic di un doppio clic
  // non conta.
  $("zip-conferma").addEventListener("click", (e) => e.detail <= 1 && confirm());
  $("zip-chiudi").addEventListener("click", (e) => e.detail <= 1 && leave());
  $("zip-cambia").addEventListener("click", (e) => e.detail <= 1 && changeFolder());
  // Con l'esportazione in corso Esc non chiude: si annulla con il suo pulsante.
  $("finestra-esporta").addEventListener("cancel", (e) => phase === "corso" && e.preventDefault());
  // Anche chiusa con Esc il focus torna al pulsante.
  $("finestra-esporta").addEventListener("close", () =>
    phase === "corso" ? $("finestra-esporta").showModal() : $("cons-esporta").focus());
  $("cons-esporta").addEventListener("click", open);
  for (const id of ["verso", "ore", "minuti", "secondi"]) {
    $(`sh-${id}`).addEventListener("input", renderShift);
    $(`sh-${id}`).addEventListener("change", save);
    $(`sh-${id}`).addEventListener("blur", retry);
    $(`sh-${id}`).addEventListener("keydown", (e) => e.key === "Enter" && retry());
  }

  // Un'altra sessione porta il suo scarto ricordato; la stessa, quando torna dopo
  // un'apertura non riuscita, tiene quello scritto.
  function session(next) {
    if (next === detail) return;
    detail = next;
    if (next && next !== last) reset();
    renderButton();
    renderShift();
  }

  function reset() {
    last = detail;
    const { secondi = 0, avviso = null } = detail.scarto ?? {};
    sent = secondi;
    failed = false;
    // Riassunto e orari di prima non si vedono mentre arriva l'anteprima.
    for (const id of ["sommario", "inizio-originale", "fine-originale", "inizio", "fine"]) text($(`sh-${id}`), "");
    const total = Math.abs(secondi);
    $("sh-verso").value = secondi < 0 ? "-" : "+";
    $("sh-ore").value = String(Math.floor(total / 3600));
    $("sh-minuti").value = String(Math.floor(total / 60) % 60);
    $("sh-secondi").value = String(total % 60);
    show("sh-file", avviso);
    show("sh-salvataggio", "");
    $("zip-filtro").checked = false;
    // Un avviso chiuso nel riquadro non si leggerebbe.
    $("cons-shift").open = Boolean(avviso);
    $("sh-somma").hidden = true;
  }

  function setRecording(active) {
    if (active === recording) return;
    recording = active;
    renderButton();
  }

  renderButton();
  renderShift();
  window.areaEsporta = { session, recording: setRecording, flush };
})();
