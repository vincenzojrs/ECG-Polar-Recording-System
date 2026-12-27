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
  element.className = missing ? "soft" : "big";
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
  g.font = `14px ${css.fontFamily}`;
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

function duration(seconds) {
  const two = (n) => String(n).padStart(2, "0");
  return `${two(Math.floor(seconds / 3600))}:${two(Math.floor(seconds / 60) % 60)}:${two(seconds % 60)}`;
}

// Errore restituito dall'ultimo comando, finché non se ne preme un altro.
let failed = "";
function recording(r) {
  text($("cartella"), r.cartella ?? "Nessuna cartella scelta");
  $("scegli").disabled = r.attiva;
  $("registra").hidden = r.attiva;
  $("registra").disabled = !r.pronta;
  $("stop").hidden = !r.attiva;
  const counts = `${r.campioni} campioni ECG, ${r.battiti} battiti`;
  text($("conteggi"), r.attiva ? `Durata ${duration(r.durata)}: ${counts}` : counts);
  const error = r.errore ?? failed;
  $("errore-file").hidden = !error;
  text($("errore-file"), error);
  $("segnale").hidden = !r.segnale;
  text($("segnale"), r.segnale ? `Dati non validi: ${r.segnale}. Dopo 15 minuti la registrazione si chiude da sola.` : "");
  $("avviso").hidden = !r.avviso;
  text($("avviso"), r.avviso ?? "");
}

function render(view) {
  const focused = document.activeElement;
  $("stato").className = `msg ${view.stato.livello}`;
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
  recording(view.registrazione);

  // Se il comando con il focus sparisce da solo, il focus passa a quello accanto.
  if (focused.tagName === "BUTTON" && (focused.hidden || focused.disabled)) {
    const r = view.registrazione;
    $(r.attiva ? "stop" : view.ricerca ? "ferma" : view.collegata ? "scollega" : "cerca").focus();
  }

  value("battito", view.battito, " bpm");
  value("contatto", view.contatto === null ? null : view.contatto ? "Buono" : "Controlla la fascia");
  value("batteria", view.batteria, "%");
  draw(view.ecg);
}

const refresh = async () => render(await invoke("snapshot"));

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
        await invoke(name, args?.());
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
command("scegli", "choose_folder", null, "registra");
command("registra", "start_recording", null, "stop");
command("stop", "stop_recording", null, "registra");

async function loop() {
  try {
    await refresh();
  } finally {
    setTimeout(loop, 200);
  }
}
loop();
