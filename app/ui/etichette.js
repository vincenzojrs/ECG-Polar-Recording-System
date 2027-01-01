"use strict";

// Lo schema sopra un grafico, con etichette.css: in alto la riga dei soli trattini, sotto
// la riga delle scritte, poi il riquadro del segnale. Le scritte che si toccherebbero
// diventano un gruppo, di cui si scrive il numero.
// Comune a Sleep Guardian, PolarPAP ed EMGPAP. L'originale è in Sleep Guardian,
// docs/design/comuni: le copie non si modificano.
(() => {
  const GAP = 8;
  // Segni più vicini di così stanno nello stesso gruppo, anche se il numero è stretto.
  const NEAR = 24;
  // Misure in px CSS, dall'alto del disegno. La riga dei trattini c'è anche vuota.
  const BAR_TOP = 2;
  const BAR_HIGH = 20;
  const MARKS = 26; // la riga dei trattini
  const NAMES = 22; // la riga delle scritte
  const PLOT_TOP = MARKS + NAMES;
  // La pillola col numero: alta `PILL`, tonda ai lati, `PADDING` in tutto attorno alle cifre.
  const PILL = 16;
  const PADDING = 14;
  const FONT_SIZE = 12;
  const TEXT_Y = MARKS + PILL / 2; // il centro delle scritte

  const textOf = (label) => (typeof label === "string" ? label : label.label);

  // `items` sono `{x, w, label}`: dove comincia il segno e quanto è larga la scritta.
  // `count(n)` è la larghezza del numero `n`. Torna, da sinistra, `{x, left, w, labels}`:
  // con più di un testo si scrive quanti sono.
  function etichette(items, width, count) {
    const inside = (x, w) => Math.max(0, Math.min(x, width - w));
    const out = [];
    let last = -Infinity; // il segno più a destra già preso
    const crowded = (next) => out.length && (out.at(-1).left + out.at(-1).w + GAP > next.left || next.x - last < NEAR);
    for (const item of [...items].sort((a, b) => a.x - b.x)) {
      let next = { x: item.x, left: inside(item.x, item.w), w: item.w, labels: [item.label] };
      // `last` vale solo per il primo confronto: dopo, decide l'ingombro.
      while (crowded(next)) {
        const previous = out.pop();
        const labels = [...previous.labels, ...next.labels];
        const w = count(labels.length);
        next = { x: previous.x, left: inside(previous.x, w), w, labels };
        last = -Infinity;
      }
      out.push(next);
      last = item.x;
    }
    return out;
  }

  // La larghezza della pillola di `n`, con il contesto di disegno `g` già con il font.
  const countWidth = (g) => (n) => g.measureText(String(n)).width + PADDING;

  // Scrive la riga. `g` ha già il font; `ink(group)` è il colore di quel gruppo.
  function draw(g, groups, ink) {
    g.textBaseline = "middle";
    for (const group of groups) {
      const { left, w, labels } = group;
      g.fillStyle = g.strokeStyle = ink(group);
      if (labels.length === 1) {
        g.textAlign = "left";
        g.fillText(textOf(labels[0]), left, TEXT_Y);
        continue;
      }
      g.lineWidth = 1;
      g.beginPath();
      g.roundRect(left + 0.5, MARKS + 0.5, w - 1, PILL - 1, PILL / 2);
      g.stroke();
      g.textAlign = "center";
      g.fillText(String(labels.length), left + w / 2, TEXT_Y + 0.5);
    }
    g.textAlign = "left";
  }

  // Il gruppo col numero sotto il punto `x`, `y` del disegno, o `null`.
  const at = (groups, x, y) =>
    (y >= MARKS && y <= PLOT_TOP
      ? groups?.find((group) => group.labels.length > 1 && x >= group.left && x <= group.left + group.w)
      : null) ?? null;

  // Ciò che si legge passando sul numero: un testo per riga, in `.chip-elenco`.
  const list = (group) => group.labels.map(textOf).join("\n");

  Object.assign(etichette, { BAR_TOP, BAR_HIGH, MARKS, NAMES, PLOT_TOP, PILL, FONT_SIZE, countWidth, draw, at, list });
  if (typeof module === "object") module.exports = etichette;
  else window.etichette = etichette;
})();
