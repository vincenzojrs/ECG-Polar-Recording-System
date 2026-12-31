"use strict";

// Il disegno dei grafici e i gesti su zoom e cursore. La vista e il punto fissato
// sono di chi chiama; la logica dell'intervallo sta in vista.js.
(() => {
  const METRIC_LABELS = {
    rmssd: "HRV - RMSSD (ms)",
    sdrr: "HRV - SDRR (ms)",
    mean_rr: "HRV - R-R medio (ms)",
    pnn50: "HRV - pNN50 (%)",
  };
  // Margini del disegno, uguali nei quattro grafici: così la scala dei tempi coincide.
  const LEFT = 48;
  const RIGHT = 30;
  const PLOT = 130;
  const AXIS = 22;
  const LINE = 16;
  // La corsia delle barrette, sopra il tracciato; l'ECG non ne ha.
  const HIGH = window.vista.MARK_HIGH;
  const LANE = HIGH + 6;

  function text(el, value) {
    if (el.textContent !== value) el.textContent = value;
  }

  function formatSessionTime(ms, fuso) {
    const utcMatch = /^UTC([+-])(\d{2}):(\d{2})$/.exec(fuso || "");
    if (utcMatch) {
      const sign = utcMatch[1] === "-" ? -1 : 1;
      const offsetMs = sign * (Number(utcMatch[2]) * 3600 + Number(utcMatch[3]) * 60) * 1000;
      const d = new Date(ms + offsetMs);
      const hh = String(d.getUTCHours()).padStart(2, "0");
      const mm = String(d.getUTCMinutes()).padStart(2, "0");
      const ss = String(d.getUTCSeconds()).padStart(2, "0");
      return `${hh}:${mm}:${ss}`;
    }
    try {
      const out = new Intl.DateTimeFormat("en-GB", {
        timeZone: fuso,
        hour: "2-digit",
        minute: "2-digit",
        second: "2-digit",
        hourCycle: "h23",
      }).format(new Date(ms));
      return out.startsWith("24:") ? `00:${out.slice(3)}` : out;
    } catch {
      return new Date(ms).toLocaleTimeString("it-IT", { hour12: false });
    }
  }

  function placeholder(canvas, status, message) {
    status.hidden = false;
    text(status, message);
    canvas.style.height = "";
    // La linea del cursore si vede anche su un grafico senza dati.
    canvas.plotTop = 6;
    canvas.marks = [];
    canvas.labels = [];
    canvas.setAttribute("aria-label", message);
  }

  // Il grafico `name` di `chart`; con una media, l'originale resta sottile sotto di lei.
  // `points` sono le anomalie non scartate: barrette sopra il tracciato.
  function paint(canvas, status, name, chart, options) {
    const { failed, fuso, note = "", points = [] } = options;
    if (!chart) return placeholder(canvas, status, failed ? "Non disponibile" : "Caricamento...");
    const curve = chart[name];
    // Una media spenta arriva senza tratti.
    const mean = chart.media?.[name]?.tratti.length ? chart.media[name] : null;
    const marks = chart.segni.filter((m) => m.grafico === null || m.grafico === name);
    if (curve.tratti.length === 0) {
      const lost = marks.filter((m) => m.tipo === "non_disponibile").map((m) => m.testo);
      return placeholder(canvas, status, ["Nessun dato", ...lost].join(". "));
    }
    status.hidden = true;
    const width = canvas.clientWidth;
    // Nascosto: si ridisegna quando torna visibile.
    if (!width) return;

    // Sotto una media l'originale è grigio.
    canvas.classList.toggle("con-media", Boolean(mean));
    // I colori vengono dal foglio di stile a ogni disegno, così seguono il tema.
    const css = getComputedStyle(canvas);
    const color = (token) => css.getPropertyValue(token).trim();
    const g = canvas.getContext("2d");
    const font = `12px ${css.fontFamily}`;
    g.font = font;
    const plotWidth = width - LEFT - RIGHT;
    const x = (ms) => LEFT + ((ms - chart.da_ms) / (chart.a_ms - chart.da_ms)) * plotWidth;
    const inside = (ms) => Math.max(LEFT, Math.min(LEFT + plotWidth, x(ms)));

    // Le scritte stanno su una riga sola: quelle vicine diventano un numero.
    const count = (n) => g.measureText(String(n)).width + 14;
    const labels = window.etichette(
      marks.map((mark) => {
        // Una nota lunghissima si taglia prima di misurarla.
        let label = mark.testo.slice(0, 200);
        if (g.measureText(label).width > width - 4) {
          while (label && g.measureText(`${label}...`).width > width - 4) label = label.slice(0, -1);
          label += "...";
        }
        return { x: inside(mark.da_ms), w: g.measureText(label).width + 2, label: { label, type: mark.tipo } };
      }),
      width,
      count,
    );
    canvas.labels = labels;
    // La riga c'è sempre: il grafico non cambia altezza con le scritte.
    const lane = LINE + 6;
    const top = lane + (name === "ecg" ? 0 : LANE);
    canvas.plotTop = top;
    const height = top + PLOT + AXIS;
    const ratio = window.devicePixelRatio || 1;
    canvas.style.height = `${height}px`;
    canvas.width = width * ratio;
    canvas.height = height * ratio;
    g.scale(ratio, ratio);
    g.clearRect(0, 0, width, height);
    g.font = font;

    // Con un solo valore la curva sta a metà.
    const flat = curve.alto - curve.basso < (name === "ecg" ? 0.1 : 1);
    // Solo l'ECG scende sotto zero.
    const low = !flat ? curve.basso : name === "ecg" ? curve.basso - 1 : Math.max(curve.basso - 1, 0);
    const high = flat ? curve.alto + 1 : curve.alto;
    const y = (v) => top + PLOT - 6 - ((v - low) / (high - low)) * (PLOT - 12);

    g.fillStyle = color("--superficie-quieta");
    g.fillRect(LEFT, top, plotWidth, PLOT);
    g.strokeStyle = color("--bordo-comando");
    g.fillStyle = color("--testo-secondario");
    g.lineWidth = 1;
    const line = (x1, y1, x2, y2) => {
      g.beginPath();
      g.moveTo(x1, y1);
      g.lineTo(x2, y2);
      g.stroke();
    };
    // Su una scala stretta senza decimali due tacche avrebbero lo stesso numero.
    const digits = { ecg: 2, hrv: 1 }[name] ?? (high - low < 3 ? 1 : 0);
    g.textAlign = "right";
    g.textBaseline = "middle";
    for (const v of [high, (high + low) / 2, low]) {
      line(LEFT, y(v), LEFT + plotWidth, y(v));
      g.fillText(v.toLocaleString("it-IT", { maximumFractionDigits: digits, useGrouping: false }), LEFT - 6, y(v));
    }
    g.textAlign = "center";
    let free = 0;
    for (const tick of chart.tacche) {
      const at = x(tick.ms);
      line(at, top, at, top + PLOT);
      const half = g.measureText(tick.testo).width / 2;
      if (at - half < free) continue;
      g.fillText(tick.testo, at, top + PLOT + AXIS / 2);
      free = at + half + 6;
    }

    // Fondi dei segni, sotto la curva.
    for (const mark of marks) {
      const from = inside(mark.da_ms);
      const span = Math.max(mark.a_ms === null ? 0 : inside(mark.a_ms) - from, 0);
      if (mark.tipo === "interruzione") {
        g.fillStyle = color("--superficie");
        g.fillRect(from, top, span, PLOT);
      } else if (mark.tipo === "annotazione" && mark.a_ms !== null) {
        g.fillStyle = color("--accento-tenue");
        g.fillRect(from, top, Math.max(span, 2), PLOT);
        g.fillStyle = color("--accento");
        g.fillRect(from, top, Math.max(span, 2), 4);
      } else if (mark.tipo === "non_disponibile") {
        g.fillStyle = color("--avviso-fondo");
        g.fillRect(from, top, span, PLOT);
        g.strokeStyle = color("--avviso-bordo");
        g.setLineDash([2, 3]);
        g.strokeRect(from, top + 0.5, span, PLOT - 1);
        g.setLineDash([]);
      } else if (mark.tipo === "non_valido") {
        const wide = Math.max(span, 4);
        g.save();
        g.beginPath();
        g.rect(from, top, wide, PLOT);
        g.clip();
        g.strokeStyle = color("--bordo-campo");
        for (let at = from - PLOT; at < from + wide; at += 8) line(at, top + PLOT, at + PLOT, top);
        g.restore();
      }
    }

    // La curva: di ogni colonna il minimo e il massimo; i tratti restano separati.
    const trace = ({ tratti }, stroke, thickness) => {
      g.strokeStyle = g.fillStyle = stroke;
      g.lineWidth = thickness;
      g.lineJoin = "round";
      for (const part of tratti) {
        g.beginPath();
        part.forEach(([ms, min, max], i) => {
          if (i === 0) g.moveTo(x(ms), y(min));
          else g.lineTo(x(ms), y(min));
          if (max !== min) g.lineTo(x(ms), y(max));
        });
        g.stroke();
        // Un punto isolato non ha una linea: si disegna un quadratino.
        const side = thickness * 2.5;
        if (part.length === 1) {
          for (const v of [part[0][1], part[0][2]]) g.fillRect(x(part[0][0]) - side / 2, y(v) - side / 2, side, side);
        }
      }
    };
    trace(curve, css.color, mean ? 1 : 1.2);
    if (mean) trace(mean, color("--accento"), 2.5);

    // Larghe quanto l'anomalia, almeno 4 px.
    canvas.marks = points.map((point) => {
      const left = Math.min(inside(point.da_ms), LEFT + plotWidth - 4);
      return { ...point, x: left, w: Math.max(4, inside(point.a_ms) - left), y: lane + 2 };
    });
    g.lineWidth = 1;
    g.fillStyle = g.strokeStyle = color("--accento-pieno");
    for (const { x: left, y: at, w } of canvas.marks) g.fillRect(left, at, w, HIGH);
    // La voce scelta è contornata, sopra le barrette vicine.
    g.lineWidth = 2;
    g.strokeStyle = color("--testo");
    for (const mark of canvas.marks) {
      if (mark.selected) g.strokeRect(mark.x - 1, mark.y - 1, mark.w + 2, HIGH + 2);
    }

    // Bordi di interruzioni e annotazioni di un istante, sopra la curva.
    for (const mark of marks) {
      if (mark.tipo === "interruzione") {
        g.strokeStyle = color("--testo-secondario");
        g.lineWidth = 1;
        g.setLineDash([4, 3]);
        for (const at of [mark.da_ms, mark.a_ms]) {
          if (at !== null && at >= chart.da_ms && at <= chart.a_ms) line(x(at), top, x(at), top + PLOT);
        }
        g.setLineDash([]);
      } else if (mark.tipo === "annotazione" && mark.a_ms === null) {
        g.strokeStyle = color("--accento");
        g.lineWidth = 2;
        line(x(mark.da_ms), top, x(mark.da_ms), top + PLOT);
      }
    }

    g.textAlign = "left";
    for (const { left, w, labels: inner } of labels) {
      const noted = inner.some(({ type }) => type === "annotazione");
      g.fillStyle = color(noted ? "--accento-forte" : "--testo-secondario");
      if (inner.length === 1) {
        g.fillText(inner[0].label, left, LINE / 2);
        continue;
      }
      g.strokeStyle = g.fillStyle;
      g.lineWidth = 1;
      g.beginPath();
      g.roundRect(left + 0.5, 0.5, w - 1, LINE, LINE / 2);
      g.stroke();
      g.textAlign = "center";
      g.fillText(String(inner.length), left + w / 2, LINE / 2 + 1);
      g.textAlign = "left";
    }

    const title = name === "hrv" ? METRIC_LABELS[chart.metric] : { battito: "Battito, bpm", rr: "R-R, ms", ecg: "ECG, mV" }[name];
    const written = marks.length ? `. Segni: ${[...new Set(marks.map((m) => m.testo))].join(", ")}` : "";
    const source = note ? `. ${note}` : "";
    const averaged = mean ? ", originale e media mobile" : "";
    const signed = points.length ? `. Anomalie: ${points.length}` : "";
    const range = `da ${formatSessionTime(chart.da_ms, fuso)} a ${formatSessionTime(chart.a_ms, fuso)}`;
    canvas.setAttribute("aria-label", `Grafico ${title}${averaged}, ${range}${written}${signed}${source}`);
  }

  function timeAt(canvas, chart, event) {
    const box = canvas.getBoundingClientRect();
    const share = (event.clientX - box.left - LEFT) / (box.width - LEFT - RIGHT);
    return chart.da_ms + Math.max(0, Math.min(1, share)) * (chart.a_ms - chart.da_ms);
  }

  const plotWidth = (canvas) => canvas.clientWidth - LEFT - RIGHT;

  const NAMES = { battito: "Battito", rr: "R-R", hrv: "HRV", ecg: "ECG" };
  const HRV_NAMES = { rmssd: "RMSSD", sdrr: "SDRR", mean_rr: "R-R medio", pnn50: "pNN50" };
  const UNITS = { battito: [" bpm", 0], rr: [" ms", 0], ecg: [" mV", 2] };

  // Cursore, punto fissato, trascinamento per ingrandire e con Maiusc per spostarsi,
  // sui grafici di `names`. Cursore e selezione sono elementi sopra il canvas.
  // `chart` è il grafico disegnato, `view` la vista chiesta (vista.js); `query` dice
  // di che cosa sono i valori, `values` li legge. Con un'annotazione aperta `pick` si
  // prende clic e trascinamenti e `draft` è il tratto scelto; `open` è il doppio clic.
  function interactive(options) {
    const { names, canvas, chart, view, setView, point, setPoint, query, values, announce, pick, draft, open } = options;
    let hover = null;
    let drag = null;
    let got = null; // l'ultima risposta di `values`, con la domanda
    let asking = false;
    let over = null; // la barretta sotto il puntatore: `{name, ms}`
    let grouped = null; // il numero sotto il puntatore: `{name, x}`
    let touched = null; // l'ultimo grafico cliccato

    const markUnder = (element, event) => {
      const box = element.getBoundingClientRect();
      return window.vista.markAt(element.marks, event.clientX - box.left, event.clientY - box.top);
    };

    const overlays = names.map((name) => {
      const add = (tag, className) => {
        const el = document.createElement(tag);
        el.className = className;
        el.hidden = true;
        el.setAttribute("aria-hidden", "true");
        canvas(name).parentElement.append(el);
        return el;
      };
      return {
        name,
        sketch: add("div", "bozza"),
        zoom: add("div", "ingrandisci"),
        line: add("div", "cursore"),
        value: add("span", "chip"),
        hour: add("span", "chip chip-ora"),
        tip: add("span", "chip chip-segno"),
      };
    });

    const groupAt = (element, x, y) =>
      y <= LINE + 2 ? element.labels?.find((group) => group.labels.length > 1 && x >= group.left && x <= group.left + group.w) : null;

    // Il punto fissato vale più del mouse.
    const instant = () => point() ?? hover;
    const inside = (drawn, ms) => ms !== null && ms >= drawn.da_ms && ms <= drawn.a_ms;

    function wanted() {
      const drawn = chart();
      const at = instant();
      if (!drawn || !inside(drawn, at)) return null;
      // I campioni ECG si leggono solo nelle viste di 30 secondi o meno.
      return { ...query(), ms: Math.round(at), ecg: drawn.a_ms - drawn.da_ms <= 30000 };
    }

    const same = (a, b) => ["session", "ms", "ecg", "valore", "filtrati"].every((key) => a[key] === b[key]);

    // Una sola richiesta in corso; poi si chiede l'ultimo istante.
    async function ask() {
      const next = wanted();
      if (asking || !next || (got && same(got.asked, next))) return;
      asking = true;
      let found = null;
      try {
        const { session, ...args } = next;
        found = await values(args);
      } catch {
        // Senza risposta non si scrive nessun valore.
      }
      asking = false;
      got = { asked: next, found };
      place();
      ask();
    }

    // Il valore scritto sul grafico `name`, o null finché non è arrivato.
    function written(name, next) {
      if (name === "ecg" && !next.ecg) return chart().ecg.tratti.length ? "Panoramica ridotta" : "non disponibile";
      // Solo la risposta di questo istante: un valore di prima sembrerebbe un dato.
      const last = got && same(got.asked, next) ? got.found : null;
      if (!last) return null;
      const found = last[name === "ecg" ? "ecg_mv" : name];
      if (found === null) return "non disponibile";
      const [unit, digits] = UNITS[name] ?? (next.valore === "pnn50" ? [" %", 1] : [" ms", 1]);
      return `${found.toLocaleString("it-IT", { maximumFractionDigits: digits, useGrouping: false })}${unit}`;
    }

    // ", media 64,7": dalla curva disegnata, solo accanto a un valore di questo istante e
    // se curva e valore sono della stessa HRV.
    function averaged(name, next) {
      const drawn = chart();
      const found = got && same(got.asked, next) ? got.found?.[name] : null;
      if (found === null || found === undefined) return "";
      if (name === "hrv" && (drawn.metric !== next.valore || drawn.filtrati !== next.filtrati)) return "";
      const mean = window.vista.meanAt(drawn.media?.[name], next.ms);
      return mean === null ? "" : `, media ${mean.toLocaleString("it-IT", { maximumFractionDigits: 1, useGrouping: false })}`;
    }

    // Ciò che si legge senza vedere il cursore: solo per il punto fissato.
    function tell(next) {
      const at = point();
      if (at === null) return announce("");
      const hour = formatSessionTime(at, query().fuso);
      if (!next) return announce(`Punto fissato alle ${hour}, fuori dalla vista`);
      if (!got || !same(got.asked, next) || !got.found) return;
      const read = names.map((name) => `${NAMES[name]} ${written(name, next)}${averaged(name, next)}`);
      announce(`Punto alle ${hour}: ${read.join(", ")}`);
    }

    function place() {
      const drawn = chart();
      const next = wanted();
      const at = instant();
      const noted = draft();
      for (const { name, sketch, zoom, line, value, hour, tip } of overlays) {
        const element = canvas(name);
        const top = element.plotTop;
        const ready = Boolean(drawn) && typeof top === "number";
        const x = (ms) =>
          LEFT + ((Math.max(drawn.da_ms, Math.min(drawn.a_ms, ms)) - drawn.da_ms) / (drawn.a_ms - drawn.da_ms)) * plotWidth(element);

        const end = noted ? noted.to ?? noted.from : null;
        sketch.hidden = !ready || !noted || end < drawn.da_ms || noted.from > drawn.a_ms;
        if (!sketch.hidden) {
          Object.assign(sketch.style, { left: `${x(noted.from)}px`, width: `${x(end) - x(noted.from)}px`, top: `${top}px`, height: `${PLOT}px` });
        }

        zoom.hidden = !ready || !drag?.moved || drag.pan;
        if (!zoom.hidden) {
          const [from, to] = [x(drag.from), x(drag.to)].sort((a, b) => a - b);
          Object.assign(zoom.style, { left: `${from}px`, width: `${to - from}px`, top: `${top}px`, height: `${PLOT}px` });
        }

        // L'etichetta sta subito sotto la barretta; il valore del cursore scende sotto di lei.
        const mark = ready && over?.name === name ? element.marks.find((m) => m.ms === over.ms) : null;
        const group = ready && !mark && grouped?.name === name ? groupAt(element, grouped.x, 0) : null;
        tip.hidden = !mark && !group;
        tip.classList.toggle("chip-elenco", Boolean(group));
        if (!tip.hidden) {
          text(tip, mark ? mark.label : group.labels.map(({ label }) => label).join("\n"));
          tip.style.top = mark ? `${mark.y + HIGH + 2}px` : `${LINE + 4}px`;
          const centre = mark ? mark.x + mark.w / 2 : group.left + group.w / 2;
          tip.style.left = `${Math.max(0, Math.min(element.clientWidth - tip.offsetWidth, centre - tip.offsetWidth / 2))}px`;
        }
        line.hidden = hour.hidden = !ready || !next;
        value.hidden = line.hidden;
        if (line.hidden) continue;
        const left = x(at);
        Object.assign(line.style, { left: `${left}px`, top: `${top}px`, height: `${PLOT}px` });
        const label = written(name, next);
        value.hidden = label === null;
        const prefix = name === "ecg" ? "" : `${name === "hrv" ? HRV_NAMES[next.valore] : NAMES[name]} `;
        text(value, label === null ? "" : `${prefix}${label}${averaged(name, next)}`);
        text(hour, formatSessionTime(at, query().fuso));
        // Centrate sulla linea, ma dentro il grafico: il valore in alto, l'ora in basso.
        const under = mark ? tip.offsetTop + tip.offsetHeight + 2 : top + 2;
        for (const [chip, chipTop] of [[value, under], [hour, top + PLOT + 1]]) {
          chip.style.top = `${chipTop}px`;
          const width = chip.offsetWidth;
          chip.style.left = `${Math.max(0, Math.min(element.clientWidth - width, left - width / 2))}px`;
        }
      }
      tell(next);
    }

    function refresh() {
      place();
      ask();
    }

    for (const name of names) {
      const element = canvas(name);
      element.addEventListener("pointerdown", (e) => {
        const drawn = chart();
        if (e.button !== 0 || !drawn || !view()) return;
        element.setPointerCapture(e.pointerId);
        const from = timeAt(element, drawn, e);
        touched = element;
        drag = { x: e.clientX, drawn, start: view(), pan: e.shiftKey, from, to: from, moved: false };
      });
      element.addEventListener("pointermove", (e) => {
        const drawn = chart();
        if (!drawn) return;
        const share = e.clientX - element.getBoundingClientRect().left - LEFT;
        hover = share >= 0 && share <= plotWidth(element) ? timeAt(element, drawn, e) : null;
        const mark = markUnder(element, e);
        over = mark && { name, ms: mark.ms };
        const box = element.getBoundingClientRect();
        const at = e.clientX - box.left;
        grouped = groupAt(element, at, e.clientY - box.top) ? { name, x: at } : null;
        element.style.cursor = mark ? "pointer" : "";
        // Il trascinamento parte dopo 5 px di spostamento: prima vale come clic.
        if (drag && (drag.moved || Math.abs(e.clientX - drag.x) >= 5)) {
          drag.moved = true;
          if (drag.pan) {
            const length = drag.start.stop - drag.start.start;
            const start = drag.start.start - ((e.clientX - drag.x) / plotWidth(element)) * length;
            setView(window.vista.go(view(), start, length));
          } else {
            drag.to = timeAt(element, drag.drawn, e);
          }
        }
        refresh();
      });
      element.addEventListener("pointerup", (e) => {
        const done = drag;
        drag = null;
        if (!done || done.pan) return;
        if (pick(done.from, done.moved ? done.to : null, done.drawn.a_ms)) refresh();
        else if (!done.moved) {
          // Su una barretta il punto va al suo istante e la sua riga è la scelta.
          const mark = markUnder(element, e);
          setPoint(mark ? mark.ms : done.from);
          mark?.choose();
        }
        else setView(window.vista.go(view(), Math.min(done.from, done.to), Math.abs(done.to - done.from)));
        refresh();
      });
      element.addEventListener("dblclick", (e) => {
        const drawn = chart();
        if (drawn && !e.shiftKey) open(timeAt(element, drawn, e));
      });
      element.addEventListener("pointercancel", () => {
        drag = null;
        refresh();
      });
      element.addEventListener("pointerleave", () => {
        if (drag) return;
        hover = over = grouped = null;
        refresh();
      });
    }

    // Dove stanno a schermo gli istanti `from` e `to`, sul grafico cliccato se si vede,
    // altrimenti sul primo a schermo: `{left, right, top}`.
    function locate(from, to) {
      const drawn = chart();
      if (!drawn) return null;
      const seen = (element) => {
        const box = element.getBoundingClientRect();
        return box.width > 0 && box.bottom > 0 && box.top < window.innerHeight;
      };
      const element = [touched, ...names.map(canvas)].find((other) => other && seen(other)) ?? canvas(names[0]);
      const box = element.getBoundingClientRect();
      const x = (ms) =>
        box.left + LEFT + Math.max(0, Math.min(1, (ms - drawn.da_ms) / (drawn.a_ms - drawn.da_ms))) * plotWidth(element);
      return { left: x(from), right: x(to ?? from), top: box.top + (element.plotTop ?? 0) };
    }

    return {
      refresh,
      locate,
      // Un'altra sessione, o nessuna.
      reset() {
        hover = drag = got = over = grouped = null;
        refresh();
      },
    };
  }

  window.grafici = {
    METRIC_LABELS,
    paint,
    interactive,
    clock: formatSessionTime,
    columns: (canvas) => Math.round(plotWidth(canvas)),
  };
})();
