"use strict";

// Le etichette sopra un grafico, su una riga sola: quelle che si coprirebbero diventano
// un gruppo, di cui si scrive il numero. Comune a PolarPAP ed EMGPAP.
(() => {
  const GAP = 8;
  // Segni più vicini di così stanno nello stesso gruppo, anche se il numero è stretto.
  const NEAR = 24;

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

  if (typeof module === "object") module.exports = etichette;
  else window.etichette = etichette;
})();
