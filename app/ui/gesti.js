"use strict";

// Mouse e tastiera sui grafici di una notte, secondo "Gesti sui grafici di una notte" del
// design system. Non sa nulla dell'app che lo ospita.
// Comune a Sleep Guardian, PolarPAP ed EMGPAP. L'originale è in Sleep Guardian,
// docs/design/comuni: le copie non si modificano.
//
// `gesti({grafici, ...operazioni})` collega il mouse agli elementi di `grafici` e la
// tastiera al documento; torna `{annulla()}`, da chiamare quando cambia la sessione.
// Tempi in ms. Operazioni dell'app:
// - `disegnato()`: il grafico a video o `null` (senza, i gesti tacciono); torna a
//   `istante` e `perLaNota` com'era quando il tasto del mouse è sceso;
// - `vista()`: `{da, a}` o `null`; `mostra(da, a)`: ingrandisce o sposta;
// - `istante(grafico, evento, disegnato)`, `largo(grafico)`: px della parte coi dati;
// - `perLaNota(da, a, disegnato, grafico, evento)`: vero se la nota aperta si prende il clic o
//   Invio (`a` null), o il tratto; da Invio `evento` manca e `grafico` è quello col
//   focus, o `undefined`;
// - `clic(ms, evento, grafico)`: fissa il punto (da Invio senza `evento` e `grafico`);
//   Invio vale sul punto fissato se si vede, altrimenti al centro della vista;
// - `apriNota(ms)`: doppio clic; con la nota aperta non deve fare altro;
// - `punto()`, `libera()`, `intera()`, `annota()` (tasto A; `false` se non può),
//   `sposta(verso)`, `passo(verso)` (il punto), `fissa(ms)`; `verso` è -1 o 1;
// - facoltative: `selezione([da, a] | null)`, `passa(evento | null, grafico)`,
//   `attivo()` (i tasti valgono solo se vero), `documento`, `sulGrafico` (selettore).
(() => {
  const PARTENZA = 5; // prima di 5 px è un clic, non un trascinamento
  const CAMPI = "input, select, textarea, [contenteditable]";
  const COMANDI = "button, a, summary";

  // Che cosa fa un trascinamento `{da, a, mosso, sposta}` quando si lascia.
  function rilascio(fatto) {
    if (!fatto || fatto.sposta) return null;
    if (!fatto.mosso) return { nome: "clic", da: fatto.da };
    return { nome: "tratto", da: Math.min(fatto.da, fatto.a), a: Math.max(fatto.da, fatto.a) };
  }

  // Che cosa fa un tasto, o `null` se resta al browser.
  function tasto(evento, { campo, dialogo, sulGrafico }) {
    if (campo || dialogo || evento.defaultPrevented || evento.altKey || evento.ctrlKey || evento.metaKey) return null;
    const { key, shiftKey, repeat } = evento;
    if (key === "Escape") return { nome: "esc" };
    if ((key === "a" || key === "A") && !shiftKey) return { nome: "annota" };
    const verso = { ArrowLeft: -1, ArrowRight: 1 }[key];
    if (verso) return { nome: shiftKey ? "passo" : "sposta", verso };
    if (!sulGrafico) return null;
    if (key === "Enter") return { nome: repeat ? "niente" : "invio" };
    const bordo = { Home: -1, End: 1 }[key];
    return bordo ? { nome: "bordo", verso: bordo } : null;
  }

  function gesti(app) {
    const documento = app.documento ?? document;
    let trascino = null;

    for (const grafico of app.grafici) {
      const su = (tipo, fai) => grafico.addEventListener(tipo, fai);
      su("pointerdown", (evento) => {
        const disegnato = app.disegnato();
        const vista = app.vista();
        if (evento.button !== 0 || !disegnato || !vista) return;
        grafico.setPointerCapture(evento.pointerId);
        const da = app.istante(grafico, evento, disegnato);
        trascino = { x: evento.clientX, disegnato, vista, sposta: evento.shiftKey, da, a: da, mosso: false };
      });
      su("pointermove", (evento) => {
        if (!app.disegnato()) return;
        if (trascino && (trascino.mosso || Math.abs(evento.clientX - trascino.x) >= PARTENZA)) {
          trascino.mosso = true;
          if (trascino.sposta) {
            const { da, a } = trascino.vista;
            const inizio = da - ((evento.clientX - trascino.x) / app.largo(grafico)) * (a - da);
            app.mostra(inizio, inizio + (a - da));
          } else {
            trascino.a = app.istante(grafico, evento, trascino.disegnato);
            app.selezione?.([Math.min(trascino.da, trascino.a), Math.max(trascino.da, trascino.a)]);
          }
        }
        app.passa?.(evento, grafico);
      });
      su("pointerup", (evento) => {
        const fatto = trascino;
        trascino = null;
        app.selezione?.(null);
        const esito = rilascio(fatto);
        if (!esito || app.perLaNota(esito.da, esito.a ?? null, fatto.disegnato, grafico, evento)) return;
        if (esito.nome === "clic") app.clic(esito.da, evento, grafico);
        else app.mostra(esito.da, esito.a);
      });
      su("pointercancel", annulla);
      su("pointerleave", () => {
        if (!trascino) app.passa?.(null, grafico);
      });
      su("dblclick", (evento) => {
        const disegnato = app.disegnato();
        if (disegnato && !evento.shiftKey) app.apriNota(app.istante(grafico, evento, disegnato));
      });
    }

    function annulla() {
      trascino = null;
      app.selezione?.(null);
    }

    // Tenendo premuta la A che ha aperto la nota, le ripetizioni finirebbero nel campo. Una
    // pressione nuova (non ripetuta) dice che il tasto si era alzato, anche se non si è visto.
    let apertaDaA = false;
    documento.addEventListener("keydown", (evento) => {
      if (evento.key !== "a" && evento.key !== "A") return;
      if (!evento.repeat) apertaDaA = false;
      else if (apertaDaA) evento.preventDefault();
    }, true);

    documento.addEventListener("keydown", (evento) => {
      const vista = app.vista();
      const disegnato = app.disegnato();
      if (!disegnato || !vista || !(app.attivo?.() ?? true)) return;
      const bersaglio = (selettore) => Boolean(evento.target.closest?.(selettore));
      const azione = tasto(evento, {
        campo: bersaglio(CAMPI),
        dialogo: Boolean(documento.querySelector("dialog[open]")),
        // Su un comando dentro il grafico Invio resta del comando.
        sulGrafico: bersaglio(app.sulGrafico ?? ".chart") && !bersaglio(COMANDI),
      });
      if (!azione) return;
      const { nome, verso } = azione;
      if (nome === "esc") {
        if (app.punto() !== null) app.libera();
        else app.intera();
      } else if (nome === "annota") {
        if (app.annota() === false) return;
        apertaDaA = true;
      } else if (nome === "invio") {
        const punto = app.punto();
        const ms = punto !== null && punto >= vista.da && punto <= vista.a ? punto : Math.round((vista.da + vista.a) / 2);
        const grafico = [...app.grafici].find((g) => g === evento.target || evento.target.contains?.(g));
        if (!app.perLaNota(ms, null, disegnato, grafico)) app.clic(ms);
      } else if (nome === "sposta") {
        app.sposta(verso);
      } else if (nome === "passo") {
        app.passo(verso);
      } else if (nome === "bordo") {
        app.fissa(verso < 0 ? vista.da : vista.a);
      }
      evento.preventDefault();
    });

    return { annulla };
  }

  Object.assign(gesti, { rilascio, tasto });
  if (typeof module === "object") module.exports = gesti;
  else window.gesti = gesti;
})();
