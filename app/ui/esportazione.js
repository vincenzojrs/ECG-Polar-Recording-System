"use strict";

// Lo strumento "Esportazione EDF+" di Postprocessing. I file li crea Rust.
(() => {
  const { invoke, Channel } = window.__TAURI__.core;
  const $ = (id) => document.getElementById(id);

  let detail = null;
  // L'ultima esportazione, una alla volta:
  // { sessione, chiave, stato: "in_corso" | "creata" | "fallita", percentuale, file, motivo, vista }
  let job = null;
  let chart = null;
  let failed = false;
  let asked = 0;
  let shown = false;

  function text(element, value) {
    if (element.textContent !== value) element.textContent = value;
  }

  // Le sessioni di uno stesso archivio hanno la stessa chiave.
  const id = (session) => `${session.chiave}/${session.nome}`;
  const mine = () => (job && detail && job.sessione === id(detail) ? job : null);
  const running = () => job?.stato === "in_corso";

  function heading() {
    const own = mine();
    if (own?.stato === "in_corso") return ["Esportazione in corso...", "Scrivo ECG e annotazioni in un file separato."];
    if (own?.stato === "creata") return ["Esportazione riuscita", "La sessione non è cambiata."];
    if (own?.stato === "fallita") return ["Esportazione non riuscita", own.motivo, true];
    return ["Esportazione EDF+", "Esporta ECG e annotazioni in un file separato."];
  }

  function draw() {
    window.consultazione.paint($("exp-grafico"), $("exp-stato-grafico"), "ecg", chart, {
      failed,
      fuso: detail?.fuso,
    });
  }

  function renderNotes() {
    const notes = detail.annotazioni;
    const unreadable = detail.non_annotabile?.startsWith("annotations.csv");
    $("exp-incluse").className = unreadable ? "soft" : "big";
    text($("exp-incluse"), unreadable ? "non disponibile" : String(notes.length));
    $("exp-vuoto").hidden = notes.length > 0 || Boolean(unreadable);
    $("exp-box").hidden = notes.length === 0;
    $("exp-righe").replaceChildren(...notes.map((note) => {
      const tr = document.createElement("tr");
      for (const cell of [note.inizio, note.fine ?? "-", note.tipo, note.nota ?? "-", note.origine]) {
        tr.insertCell().textContent = cell;
      }
      return tr;
    }));
  }

  // `active` dice se lo strumento è quello scelto in Postprocessing.
  function render(active) {
    shown = active;
    const own = active ? mine() : null;
    $("exp-esiti").hidden = !own || own.stato === "fallita";
    $("exp-nota").hidden = !active || !running() || Boolean(own);
    text($("exp-nota"), "Un'esportazione è già in corso.");
    if (!active || !detail) return;

    $("exp-crea").disabled = running();
    text($("exp-crea"), own?.stato === "fallita" ? "Riprova" : "Esporta EDF+");
    $("exp-avanzamento").hidden = own?.stato !== "in_corso";
    if (own?.stato === "in_corso") {
      text($("exp-percentuale"), `${own.percentuale} %`);
      $("exp-progresso").value = own.percentuale;
    }
    const made = own?.stato === "creata";
    $("exp-riuscita").hidden = !made;
    if (made) {
      $("exp-creati").replaceChildren(...own.file.map((name) => {
        const li = document.createElement("li");
        li.textContent = name;
        return li;
      }));
    }
    // Visto solo se l'area è a video: altrimenti l'esito aspetta.
    if (own && !running() && !$("area-postprocessing").hidden) own.vista = true;

    // I nomi veri si sanno solo dopo aver letto l'ECG.
    const stem = detail.nome.replace(/\.zip$/i, "");
    text($("exp-nome"), made ? own.file.join(", ") : `${stem}.edf`);
    text($("exp-piu"), made ? "" : `Con più tratti continui: ${stem}-1.edf, ${stem}-2.edf, ...`);
    renderNotes();
    draw();
  }

  async function create() {
    if (running() || !detail) return;
    const own = { sessione: id(detail), chiave: detail.chiave, stato: "in_corso", percentuale: 0 };
    job = own;
    $("exp-errore").hidden = true;
    const progress = new Channel();
    progress.onmessage = (percent) => {
      own.percentuale = percent;
      window.areaPost.render();
    };
    window.areaPost.render();
    // Il pulsante si è spento: il focus va al titolo.
    $("post-titolo").focus();
    try {
      own.file = await invoke("export_edf", { chiave: own.chiave, avanzamento: progress });
      own.stato = "creata";
    } catch (error) {
      own.stato = "fallita";
      own.motivo = String(error);
    }
    window.areaPost.render();
    const here = [document.body, $("post-titolo")].includes(document.activeElement);
    if (here && shown && mine() === own && !$("area-postprocessing").hidden) {
      $(own.stato === "creata" ? "exp-mostra" : "exp-crea").focus();
    }
  }

  // La panoramica di tutta la notte. Vale l'ultima richiesta.
  async function show() {
    if (chart) return draw();
    const order = ++asked;
    const columns = window.consultazione.columns($("exp-grafico"));
    try {
      const found = await invoke("session_chart", {
        da: null,
        a: null,
        colonne: columns > 0 ? columns : 800,
        valore: "rmssd",
        filtrati: true,
      });
      if (order !== asked) return;
      chart = found;
      failed = false;
    } catch {
      if (order !== asked) return;
      failed = true;
    }
    draw();
  }

  function session(next) {
    detail = next;
    chart = null;
    failed = false;
    ++asked;
    $("exp-errore").hidden = true;
    // Un esito già visto non torna alla riapertura.
    if (job?.vista) job = null;
  }

  $("exp-crea").addEventListener("click", create);
  $("exp-mostra").addEventListener("click", async () => {
    try {
      await invoke("reveal_export", { chiave: detail.chiave });
      $("exp-errore").hidden = true;
    } catch (error) {
      $("exp-errore").hidden = false;
      text($("exp-errore"), String(error));
    }
  });

  new ResizeObserver(() => shown && draw()).observe($("exp-grafico"));
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => shown && draw());

  window.areaEsportazione = { heading, render, show, session };
})();
