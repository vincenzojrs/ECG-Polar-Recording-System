"use strict";

// Il navigatore dei grafici, in basso: la notte in piccolo con il riquadro del tratto
// mostrato. Non sa nulla dell'app che lo ospita e va con navigatore.css. Tempi in
// millisecondi; una vista è `{start, stop}`, una notte `{origin, end}`.
// Comune a Sleep Guardian, PolarPAP ed EMGPAP. L'originale è in Sleep Guardian,
// docs/design/comuni: le copie non si modificano.
(() => {
  const SHORTEST = 10000;
  // Altezze della striscia e delle ore sotto, come in navigatore.css.
  const STRIP = 36;
  const HOURS = 16;

  // Il tratto lungo `length` da `start`: almeno 10 secondi e sempre dentro la notte.
  function fit({ origin, end }, start, length) {
    const span = Math.min(end - origin, Math.max(SHORTEST, Math.round(length)));
    const from = Math.max(origin, Math.min(end - span, Math.round(start)));
    return { start: from, stop: from + span };
  }

  const centred = (night, ms, length) => fit(night, ms - Math.min(night.end - night.origin, Math.max(SHORTEST, length)) / 2, length);
  const shown = (view, ms) => ms !== null && ms >= view.start && ms <= view.stop;

  // "+" (0,5) e "-" (2): attorno al punto fissato se si vede, altrimenti al centro.
  function zoom(night, view, factor, point) {
    const at = shown(view, point) ? point : (view.start + view.stop) / 2;
    return centred(night, at, (view.stop - view.start) * factor);
  }

  // Il riquadro spostato di `by`: tutto ("finestra") o un solo bordo ("inizio", "fine").
  function drag(night, view, part, by) {
    const length = view.stop - view.start;
    if (part === "finestra") return fit(night, view.start + by, length);
    if (part === "inizio") {
      const start = Math.max(night.origin, Math.min(view.stop - SHORTEST, Math.round(view.start + by)));
      return fit(night, start, view.stop - start);
    }
    const stop = Math.min(night.end, Math.max(view.start + SHORTEST, Math.round(view.stop + by)));
    return fit(night, view.start, stop - view.start);
  }

  // La voce prima (-1) o dopo (1) il punto fissato; se non si vede, la prima o l'ultima
  // del tratto mostrato, o quella accanto. `null` se non ce n'è.
  function neighbour(marks, view, point, direction) {
    const from = shown(view, point) ? point : direction > 0 ? view.start - 1 : view.stop + 1;
    const found = marks.filter((ms) => (ms - from) * direction > 0);
    if (!found.length) return null;
    return direction > 0 ? Math.min(...found) : Math.max(...found);
  }

  // La vista per andare alla voce in `ms`: la durata resta quella.
  const reveal = (night, view, ms) => (shown(view, ms) ? view : centred(night, ms, view.stop - view.start));

  // Il pannello dentro `root`. `on` sono le richieste all'app: `view(vista)`,
  // `point(ms)`, `jump(ms)` (facoltativa, dopo vista e punto) e `annotate()`.
  function create(root, on) {
    const element = (tag, className, parent, content = "") => {
      const el = document.createElement(tag);
      el.className = className;
      el.textContent = content;
      parent.append(el);
      return el;
    };
    const button = (content, name, parent, onClick, className = "") => {
      const el = element("button", className, parent, content);
      el.type = "button";
      if (name) el.setAttribute("aria-label", name);
      el.addEventListener("click", onClick);
      return el;
    };
    // Il simbolo è disegnato (avvenimenti.css): un carattere non starebbe al centro.
    const symbol = (icon, name, parent, onClick) => {
      const el = button("", name, parent, onClick, "navigatore-simbolo");
      element("span", `avv-icona avv-icona--${icon}`, el).setAttribute("aria-hidden", "true");
      return el;
    };
    const handle = (part, name, parent, className) => {
      const el = element("div", className, parent);
      el.tabIndex = 0;
      el.dataset.parte = part;
      el.setAttribute("role", "slider");
      el.setAttribute("aria-label", name);
      return el;
    };

    let state = null; // l'ultimo `update`
    let dragging = null;
    let seen = true;

    root.classList.add("navigatore", "navigatore-nascosto");
    root.setAttribute("role", "group");
    root.setAttribute("aria-label", "Navigatore dei grafici");
    // Una riga: "Annota", strumenti e miniatura.
    const annotate = button("Annota", "", root, () => on.annotate(), "navigatore-annota");
    annotate.disabled = true;
    const tools = element("div", "navigatore-strumenti", root);
    const whole = button("Notte intera", "", tools, () => change(fit(state.night, state.night.origin, Infinity)));
    const closer = symbol("piu", "Dimezza il tratto mostrato", tools, () => change(zoom(state.night, state.view, 0.5, state.point)));
    const wider = symbol("meno", "Raddoppia il tratto mostrato", tools, () => change(zoom(state.night, state.view, 2, state.point)));
    const previous = symbol("sinistra", "Avvenimento precedente", tools, () => step(-1));
    const next = symbol("destra", "Avvenimento successivo", tools, () => step(1));
    const track = element("div", "navigatore-striscia", root);
    const canvas = element("canvas", "", track);
    canvas.setAttribute("aria-hidden", "true");
    const box = handle("finestra", "Tratto mostrato", track, "navigatore-finestra");
    const left = handle("inizio", "Inizio del tratto mostrato", box, "navigatore-bordo navigatore-inizio");
    const right = handle("fine", "Fine del tratto mostrato", box, "navigatore-bordo navigatore-fine");
    const step = (direction) => {
      const ms = neighbour(state.marks, state.view, state.point, direction);
      if (ms === null) return;
      change(reveal(state.night, state.view, ms));
      on.point(ms);
      on.jump?.(ms);
    };

    function change(view) {
      if (view.start !== state.view.start || view.stop !== state.view.stop) on.view(view);
    }

    function paint() {
      const width = canvas.clientWidth;
      if (!width || !state) return;
      const { night, curve, ticks, marks, point } = state;
      const ratio = window.devicePixelRatio || 1;
      canvas.width = width * ratio;
      canvas.height = (STRIP + HOURS) * ratio;
      const g = canvas.getContext("2d");
      g.scale(ratio, ratio);
      const css = getComputedStyle(root);
      const color = (token) => css.getPropertyValue(token).trim();
      const x = (ms) => ((ms - night.origin) / (night.end - night.origin)) * width;
      g.fillStyle = color("--superficie-quieta");
      g.fillRect(0, 0, width, STRIP);
      if (state.zones?.length) window.avvenimenti.miniatura(g, state.zones, x, STRIP, color);
      if (curve?.tratti.length) {
        const height = curve.alto - curve.basso || 1;
        const y = (v) => STRIP - 3 - ((v - curve.basso) / height) * (STRIP - 6);
        g.strokeStyle = color("--testo-secondario");
        g.lineWidth = 1;
        for (const part of curve.tratti) {
          g.beginPath();
          part.forEach(([ms, min, max], i) => {
            if (i === 0) g.moveTo(x(ms), y(min));
            else g.lineTo(x(ms), y(min));
            g.lineTo(x(ms), y(max));
          });
          g.stroke();
        }
      }
      // Le voci in alto e in basso, il punto fissato su tutta l'altezza.
      g.fillStyle = color("--accento");
      for (const ms of marks) {
        g.fillRect(x(ms) - 1, 0, 2, 7);
        g.fillRect(x(ms) - 1, STRIP - 7, 2, 7);
      }
      if (point !== null) g.fillRect(x(point) - 1, 0, 2, STRIP);
      g.fillStyle = color("--testo-secondario");
      g.font = `12px ${css.fontFamily}`;
      g.textBaseline = "middle";
      let free = 0;
      for (const tick of ticks) {
        const label = tick.testo.slice(0, 5);
        const size = g.measureText(label).width;
        const at = Math.max(0, Math.min(width - size, x(tick.ms) - size / 2));
        if (at < free) continue;
        g.fillText(label, at, STRIP + HOURS / 2 + 1);
        free = at + size + 8;
      }
    }

    function visibility() {
      root.classList.toggle("navigatore-nascosto", !state || !seen);
    }

    // `next`: `{night, curve, ticks, view, point, marks, zones, clock, annotate}`, o `null`
    // finché la notte non c'è. `curve` è `{tratti: [[[ms, min, max]]], basso, alto}`,
    // `ticks` `[{ms, testo}]`, `zones` gli avvenimenti da disegnare in grigio
    // (avvenimenti.js), `clock(ms)` l'ora da scrivere.
    function update(value) {
      state = value;
      visibility();
      if (!state) return;
      const { night, view, point, marks, clock } = state;
      const total = night.end - night.origin || 1;
      const from = clock(view.start);
      const to = clock(view.stop);
      box.style.left = `${((view.start - night.origin) / total) * 100}%`;
      box.style.width = `${((view.stop - view.start) / total) * 100}%`;
      for (const [el, at, text] of [[box, view.start, `dalle ${from} alle ${to}`], [left, view.start, from], [right, view.stop, to]]) {
        el.setAttribute("aria-valuemin", "0");
        el.setAttribute("aria-valuemax", String(Math.round(total / 1000)));
        el.setAttribute("aria-valuenow", String(Math.round((at - night.origin) / 1000)));
        el.setAttribute("aria-valuetext", text);
      }
      annotate.disabled = !state.annotate;
      const all = view.start <= night.origin && view.stop >= night.end;
      const focused = document.activeElement;
      whole.disabled = wider.disabled = all;
      closer.disabled = view.stop - view.start <= SHORTEST;
      previous.disabled = neighbour(marks, view, point, -1) === null;
      next.disabled = neighbour(marks, view, point, 1) === null;
      // Un pulsante che si spegne lascia il focus al riquadro.
      if (root.contains(focused) && focused.disabled) box.focus({ preventScroll: true });
      paint();
    }

    track.addEventListener("pointerdown", (e) => {
      if (e.button !== 0 || !state) return;
      e.preventDefault();
      track.setPointerCapture(e.pointerId);
      const part = e.target.dataset.parte;
      if (!part) {
        // Un clic fuori dal riquadro centra lì la vista.
        const bounds = track.getBoundingClientRect();
        const ms = state.night.origin + ((e.clientX - bounds.left) / bounds.width) * (state.night.end - state.night.origin);
        change(centred(state.night, ms, state.view.stop - state.view.start));
      }
      dragging = { x: e.clientX, view: state.view, part: part ?? "finestra" };
    });
    track.addEventListener("pointermove", (e) => {
      if (!dragging || !state) return;
      const by = ((e.clientX - dragging.x) / track.clientWidth) * (state.night.end - state.night.origin);
      change(drag(state.night, dragging.view, dragging.part, by));
    });
    for (const event of ["pointerup", "pointercancel"]) track.addEventListener(event, () => (dragging = null));
    // Frecce sul riquadro e sui bordi: un decimo del tratto per volta.
    box.addEventListener("keydown", (e) => {
      const direction = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
      if (!direction || !state || e.altKey || e.ctrlKey || e.metaKey) return;
      e.preventDefault();
      const by = Math.max(1000, (state.view.stop - state.view.start) / 10);
      change(drag(state.night, state.view, e.target.dataset.parte, direction * by));
    });
    new ResizeObserver(paint).observe(track);

    return {
      update,
      annotate,
      // Il pannello si vede solo quando almeno uno di `elements` è a schermo.
      watch(elements) {
        const visible = new Set();
        const observer = new IntersectionObserver((entries) => {
          for (const entry of entries) {
            if (entry.isIntersecting) visible.add(entry.target);
            else visible.delete(entry.target);
          }
          seen = visible.size > 0;
          visibility();
        });
        elements.forEach((el) => observer.observe(el));
      },
    };
  }

  const navigatore = Object.assign(create, { fit, zoom, drag, neighbour, reveal });
  if (typeof module === "object") module.exports = navigatore;
  else window.navigatore = navigatore;
})();
