"use strict";

// Gli avvenimenti della notte sui grafici, nella miniatura e in legenda. Va con
// avvenimenti.css e non sa nulla dell'app che lo ospita.
// Comune a Sleep Guardian, PolarPAP ed EMGPAP. L'originale è in Sleep Guardian,
// docs/design/comuni: le copie non si modificano.
// Un avvenimento è
// `{famiglia, da_ms, a_ms, testo}`, con `a_ms` nullo per un istante. La geometria di un
// grafico è `{da, a, sinistra, larghezza, alto, altezza}`: il tratto di tempo e il riquadro
// del segnale in px. `color(token)` legge un token di tokens.css.
(() => {
  const FAMIGLIE = [["rilevati", "Rilevati"], ["tuoi", "Tuoi"], ["sospetto", "Sospetto"], ["assente", "Assente"]];
  // Una barretta o una zona più stretta non si vede.
  const MINIMA = 4;

  const fineDi = (v) => Math.max(v.a_ms ?? v.da_ms, v.da_ms + 1);
  const nelTratto = (voci, da, a) => voci.filter((v) => v.da_ms < a && fineDi(v) > da);

  function conta(voci, da, a) {
    const totali = Object.fromEntries(FAMIGLIE.map(([famiglia]) => [famiglia, 0]));
    for (const v of nelTratto(voci, da, a)) totali[v.famiglia]++;
    return totali;
  }

  const xDi = (geo) => (ms) =>
    geo.sinistra + Math.max(0, Math.min(1, (ms - geo.da) / (geo.a - geo.da))) * geo.larghezza;

  // Le voci di una famiglia nel tratto, con i pixel che occupano.
  function zone(voci, geo, famiglia) {
    const x = xDi(geo);
    return nelTratto(voci, geo.da, geo.a)
      .filter((v) => v.famiglia === famiglia)
      .map((voce) => {
        const w = Math.max(MINIMA, x(fineDi(voce)) - x(voce.da_ms));
        return { voce, x: Math.min(x(voce.da_ms), geo.sinistra + geo.larghezza - MINIMA), w };
      });
  }

  // Sotto griglia e curva: il rigato del sospetto e la fascia chiara dei tuoi.
  function sfondo(g, voci, geo, color) {
    const { alto, altezza } = geo;
    g.fillStyle = color("--accento-tenue");
    for (const { voce, x, w } of zone(voci, geo, "tuoi")) {
      if (voce.a_ms !== null) g.fillRect(x, alto, w, altezza);
    }
    g.strokeStyle = color("--bordo-campo");
    g.lineWidth = 1;
    for (const { x, w } of zone(voci, geo, "sospetto")) {
      g.save();
      g.beginPath();
      g.rect(x, alto, w, altezza);
      g.clip();
      g.beginPath();
      for (let at = x - altezza; at < x + w; at += 8) {
        g.moveTo(at, alto + altezza);
        g.lineTo(at + altezza, alto);
      }
      g.stroke();
      g.restore();
    }
  }

  // Sopra la curva: il grigio pieno di ciò che manca, i triangoli e le scritte dei tuoi, le
  // barrette dei rilevati. Torna `{barrette, scritte}`: ogni barretta è la sua voce con
  // `x`, `w`, `y`; le scritte sono i gruppi di etichette.js.
  function sopra(g, voci, geo, color) {
    const etichette = window.etichette;
    const { alto, altezza } = geo;
    const destra = geo.sinistra + geo.larghezza;
    const x = xDi(geo);
    g.fillStyle = color("--dato-passato");
    const assenti = zone(voci, geo, "assente");
    for (const zona of assenti) g.fillRect(zona.x, alto, zona.w, altezza);
    // Un bordo dice che lì il tratto comincia o finisce: il solo grigio è troppo chiaro. Dove
    // continua oltre il margine della vista non c'è.
    g.fillStyle = color("--bordo-campo");
    for (const { voce, x: sinistra, w } of assenti) {
      if (voce.da_ms >= geo.da) g.fillRect(sinistra, alto, 1, altezza);
      if (fineDi(voce) <= geo.a) g.fillRect(sinistra + w - 1, alto, 1, altezza);
    }

    const tuoi = nelTratto(voci, geo.da, geo.a).filter((v) => v.famiglia === "tuoi");
    g.fillStyle = g.strokeStyle = color("--accento");
    g.lineWidth = 2;
    for (const v of tuoi) {
      const at = x(v.da_ms);
      if (v.a_ms === null) {
        g.beginPath();
        g.moveTo(at, alto);
        g.lineTo(at, alto + altezza);
        g.stroke();
      }
      g.beginPath();
      g.moveTo(at - 5, alto);
      g.lineTo(at + 5, alto);
      g.lineTo(at, alto + 8);
      g.fill();
    }

    const barrette = zone(voci, geo, "rilevati").map(({ voce, x: sinistra, w }) => ({ ...voce, x: sinistra, w, y: etichette.BAR_TOP }));
    g.fillStyle = color("--accento-pieno");
    for (const b of barrette) g.fillRect(b.x, b.y, b.w, etichette.BAR_HIGH);
    // La voce scelta è contornata, sopra le barrette vicine.
    g.strokeStyle = color("--testo");
    for (const b of barrette) {
      if (b.selected) g.strokeRect(b.x - 1, b.y - 1, b.w + 2, etichette.BAR_HIGH + 2);
    }

    const scritte = etichette(
      tuoi.map((v) => {
        // Una nota lunghissima si taglia prima di misurarla.
        let label = v.testo.slice(0, 200);
        if (g.measureText(label).width > destra - 4) {
          while (label && g.measureText(`${label}...`).width > destra - 4) label = label.slice(0, -1);
          label += "...";
        }
        return { x: x(v.da_ms), w: g.measureText(label).width + 2, label: { label } };
      }),
      destra,
      etichette.countWidth(g),
    );
    etichette.draw(g, scritte, () => color("--accento-forte"));
    return { barrette, scritte };
  }

  // Il motivo delle zone di sospetto e assente sotto il puntatore, una per riga, o `null`.
  function motivo(voci, geo, x, y) {
    if (y < geo.alto || y > geo.alto + geo.altezza) return null;
    const qui = [...zone(voci, geo, "sospetto"), ...zone(voci, geo, "assente")]
      .filter((z) => x >= z.x && x <= z.x + z.w)
      .map((z) => z.voce.testo);
    return qui.length ? [...new Set(qui)].join("\n") : null;
  }

  // Le zone grigie della notte in piccolo: `x(ms)` è quello della miniatura.
  function miniatura(g, voci, x, alto, color) {
    g.fillStyle = color("--dato-passato");
    for (const v of voci) {
      if (v.famiglia !== "sospetto" && v.famiglia !== "assente") continue;
      g.fillRect(x(v.da_ms), 0, Math.max(1, x(v.a_ms ?? v.da_ms) - x(v.da_ms)), alto);
    }
  }

  // La legenda dentro `root`, con i conteggi del tratto visibile; dove non si sanno, "-".
  function legenda(root, conteggi) {
    root.classList.add("avv-legenda");
    root.replaceChildren(...FAMIGLIE.map(([famiglia, nome]) => {
      const span = (className, content = "") => {
        const el = document.createElement("span");
        el.className = className;
        el.textContent = content;
        return el;
      };
      const segno = span(`avv-segno avv-segno--${famiglia}`);
      segno.setAttribute("aria-hidden", "true");
      const voce = span("avv-voce");
      voce.append(segno, span("avv-nome", nome), span("avv-conta", String(conteggi?.[famiglia] ?? "-")));
      return voce;
    }));
  }

  function el(tag, className, content) {
    const nodo = document.createElement(tag);
    if (className) nodo.className = className;
    if (content) nodo.textContent = content;
    return nodo;
  }

  function bottone(className) {
    const nodo = el("button", className);
    nodo.type = "button";
    return nodo;
  }

  // Le icone le disegna avvenimenti.css: un glifo di testo non sta mai al centro.
  function icona(quale) {
    const nodo = el("span", `avv-icona avv-icona--${quale}`);
    nodo.setAttribute("aria-hidden", "true");
    return nodo;
  }

  // Il menu di destra dentro `root`. `filtri` sono coppie [valore, nome]; `scegli(valore)`
  // riceve il filtro cliccato. Gli id sono gli stessi nelle due app.
  function menu(root, { filtri, classeErrore = "", scegli }) {
    root.classList.add("avv-menu");
    const conId = (id, nodo) => Object.assign(nodo, { id });
    const nascosto = (nodo) => Object.assign(nodo, { hidden: true });

    const riepilogo = el("div", "avv-riepilogo");
    const intestazione = el("p", "avv-intestazione");
    intestazione.append(icona("elenco"), el("span", "", "Riepilogo avvenimenti"));
    riepilogo.append(intestazione, conId("avv-legenda", el("div")));

    const testa = el("div", "avv-testa");
    const titolo = conId("colonna-titolo", el("h2", "avv-titolo", "Nel tratto visibile"));
    titolo.setAttribute("tabindex", "-1");
    const quante = conId("colonna-conta", el("span", "avv-quante"));
    testa.append(titolo, quante);

    const gruppo = el("div", "avv-filtri");
    gruppo.setAttribute("role", "group");
    gruppo.setAttribute("aria-label", "Avvenimenti in colonna");
    const tasti = filtri.map(([valore, nome]) => {
      const nodo = bottone("");
      nodo.textContent = nome;
      nodo.dataset.colonna = valore;
      nodo.addEventListener("click", () => scegli(valore));
      return nodo;
    });
    gruppo.append(...tasti);

    const altre = conId("colonna-altre", nascosto(el("p", "avv-nota")));
    const errore = conId("colonna-errore", nascosto(el("div", classeErrore)));
    errore.setAttribute("role", "alert");
    const vuota = conId("colonna-vuota", nascosto(el("p", "avv-nota")));
    const righe = conId("colonna-righe", el("ul", "avv-righe"));
    righe.setAttribute("aria-labelledby", "colonna-titolo");
    root.replaceChildren(riepilogo, testa, gruppo, altre, errore, vuota, righe);

    return {
      filtro(valore) {
        for (const nodo of tasti) nodo.setAttribute("aria-pressed", String(nodo.dataset.colonna === valore));
      },
      // Quanti avvenimenti sono in elenco e, a parte, quanti eliminati; `null` se non si sa.
      conta(n, eliminati = 0) {
        const via = eliminati ? `, ${eliminati} ${eliminati === 1 ? "eliminato" : "eliminati"}` : "";
        quante.textContent = n === null ? "" : `${n} in elenco${via}`;
      },
      // `n` voci del tratto che il filtro nasconde; `femminile` per le anomalie.
      altre(n, femminile = false) {
        altre.hidden = !n;
        const chi = n === 1
          ? `${femminile ? "Un'altra" : "Un altro"} fuori dal filtro andrà`
          : `${femminile ? "Altre" : "Altri"} ${n} fuori dal filtro andranno`;
        altre.textContent = n ? `${chi} in export.` : "";
      },
    };
  }

  // Tenendo premuto Invio il focus passa a un altro tasto: lì le ripetizioni non contano.
  const senzaRipetizioni = (nodo) => nodo.addEventListener("keydown", (evento) => {
    if (evento.repeat && evento.key === "Enter") evento.preventDefault();
  });

  // Un pulsante tondo: `quale` è l'icona ("elimina", "modifica", "recupera").
  function tasto(quale, azione, etichetta, fai) {
    const nodo = bottone("avv-tasto");
    nodo.dataset.azione = azione;
    nodo.setAttribute("aria-label", etichetta);
    nodo.title = etichetta;
    nodo.append(icona(quale));
    // Il secondo clic di un doppio clic cade sul tasto che ha preso il posto del primo: non conta.
    nodo.addEventListener("click", (evento) => evento.detail > 1 || fai(evento));
    senzaRipetizioni(nodo);
    return nodo;
  }

  // Il focus va sul pulsante della riga, così le frecce valgono subito (in Safari un clic non lo dà).
  // `scegli` può rifare le righe: chi le rifà lo tiene sulla riga nuova.
  const conFuoco = (voce, scegli) => () => {
    voce.focus({ preventScroll: true });
    scegli();
  };

  // Una riga dell'elenco: ora, testo (o tipo, se manca) e i suoi comandi.
  function riga({ chiave, ora, tipo, testo, scelta, sbarrata, comandi, scegli }) {
    const li = el("li", sbarrata ? "avv-riga avv-riga--eliminata" : "avv-riga");
    li.dataset.chiave = chiave;
    const voce = bottone("voce-riga");
    const detto = el("span", "avv-testo", testo || tipo);
    if (testo) detto.title = testo;
    voce.append(el("span", "", ora), detto);
    if (sbarrata) voce.append(el("span", "solo-lettori", "eliminato"));
    if (scelta) voce.setAttribute("aria-current", "true");
    voce.addEventListener("click", conFuoco(voce, scegli));
    const box = el("span", "avv-comandi");
    box.append(...comandi);
    li.append(voce, box);
    return li;
  }

  // Una riga della tabella degli avvenimenti: Inizio, Fine, Avvenimento, Dettaglio, comandi.
  // L'ora è il pulsante della riga (`voce-riga`: `giro` e `frecce` valgono anche sul `tbody`).
  function rigaTabella({ chiave, ora, fine, nome, dettaglio, sbarrata, comandi, scegli }) {
    const tr = el("tr", sbarrata ? "avv-tr avv-tr--eliminata" : "avv-tr");
    tr.dataset.chiave = chiave;
    const cella = (testo) => (testo ? el("td", "", testo) : el("td", "avv-vuota", "-"));
    const inizio = el("td");
    const voce = bottone("voce-riga");
    voce.textContent = ora;
    voce.setAttribute("aria-label", [ora, nome, dettaglio, sbarrata && "eliminato"].filter(Boolean).join(", "));
    const scelta = conFuoco(voce, scegli);
    voce.addEventListener("click", scelta);
    inizio.append(voce);
    const ultima = el("td");
    if (comandi.length) {
      const box = el("span", "avv-comandi");
      box.append(...comandi);
      ultima.append(box);
    }
    tr.append(inizio, cella(fine), cella(nome), cella(dettaglio), ultima);
    // Un clic ovunque nella riga la sceglie; i pulsanti fanno da sé.
    tr.addEventListener("click", (evento) => evento.target.closest("button") || scelta());
    return tr;
  }

  // Quante righe mostra la tabella: oltre, si restringe con i filtri.
  const RIGHE = 500;
  function taglia(lista) {
    const oltre = lista.length - RIGHE;
    const altre = oltre > 0 ? `${oltre === 1 ? "Un altro" : `Altri ${oltre}`}: restringi con i filtri` : "";
    return { viste: lista.slice(0, RIGHE), altre };
  }

  // Nel giro del Tab resta una riga sola: quella di `chiave`, che è la scelta, o la prima.
  function giro(ul, chiave) {
    const righe = [...ul.children];
    const scelta = righe.find((li) => li.dataset.chiave === String(chiave ?? ""));
    const nelGiro = scelta ?? righe[0];
    for (const li of righe) {
      for (const nodo of li.querySelectorAll("button")) nodo.tabIndex = li === nelGiro ? 0 : -1;
      const voce = li.querySelector(".voce-riga");
      if (li === scelta) voce.setAttribute("aria-current", "true");
      else voce.removeAttribute("aria-current");
    }
  }

  // Su e giù nell'elenco: focus e scelta passano alla riga accanto. `scegli(chiave)` può
  // ricreare le righe.
  function frecce(ul, scegli) {
    ul.addEventListener("keydown", (evento) => {
      const verso = { ArrowUp: -1, ArrowDown: 1 }[evento.key];
      if (!verso || evento.altKey || evento.ctrlKey || evento.metaKey || evento.shiftKey) return;
      const righe = [...ul.children];
      const qui = righe.indexOf(evento.target.closest("li") ?? evento.target.closest("tr"));
      if (qui < 0) return;
      evento.preventDefault();
      evento.stopPropagation();
      const chiave = righe[qui + verso]?.dataset.chiave;
      if (chiave === undefined) return;
      scegli(chiave);
      giro(ul, chiave);
      [...ul.children].find((li) => li.dataset.chiave === chiave)?.querySelector(".voce-riga").focus();
    });
  }

  const ATTESA = 5000;

  // Le rimozioni in attesa: 5 secondi per ripensarci, poi il comando vero. I comandi
  // partono uno alla volta. `tempo` è l'orologio (`setTimeout`, `clearTimeout`, `now`).
  function rimozioni({ tempo } = {}) {
    const orologio = tempo ?? {
      setTimeout: (fai, dopo) => setTimeout(fai, dopo),
      clearTimeout: (id) => clearTimeout(id),
      now: () => Date.now(),
    };
    const attese = new Map(); // chiave -> `{esegui, fallita, inizio, timer, partita}`
    const ascoltatori = [];
    const cambiato = () => ascoltatori.forEach((fai) => fai());
    let coda = Promise.resolve();

    function parti(chiave) {
      const voce = attese.get(chiave);
      if (voce.partita) return voce.partita;
      orologio.clearTimeout(voce.timer);
      const fine = (ok, errore) => {
        attese.delete(chiave);
        if (!ok) voce.fallita(errore);
        cambiato();
        return ok;
      };
      voce.partita = coda = coda.then(voce.esegui).then(() => fine(true), (errore) => fine(false, errore));
      return voce.partita;
    }

    return {
      ascolta: (fai) => ascoltatori.push(fai),
      // `esegui()` torna una promessa; se è rifiutata la voce resta e `fallita` lo dice.
      avvia(chiave, esegui, fallita) {
        if (attese.has(chiave)) return;
        const voce = { esegui, fallita, inizio: orologio.now() };
        attese.set(chiave, voce);
        voce.timer = orologio.setTimeout(() => parti(chiave), ATTESA);
        cambiato();
      },
      // Falso se è tardi: il comando è già partito.
      ripristina(chiave) {
        const voce = attese.get(chiave);
        if (!voce || voce.partita) return false;
        orologio.clearTimeout(voce.timer);
        attese.delete(chiave);
        cambiato();
        return true;
      },
      // Da quanti ms è in attesa, o `null`.
      trascorso: (chiave) => (attese.has(chiave) ? orologio.now() - attese.get(chiave).inizio : null),
      // Prima di cambiare sessione o di esportare: parte tutto. Vero se è riuscito tutto.
      async subito() {
        let riuscito = true;
        while (attese.size) {
          const esiti = await Promise.all([...attese.keys()].map(parti));
          riuscito = riuscito && esiti.every(Boolean);
        }
        return riuscito;
      },
    };
  }

  // Il pulsante della riga in attesa; la barra che scorre la disegna avvenimenti.css.
  function ripristino(trascorso, etichetta, fai) {
    const nodo = bottone("avv-ripristina");
    nodo.textContent = "Ripristina";
    nodo.dataset.azione = "ripristina";
    nodo.setAttribute("aria-label", etichetta);
    nodo.style.setProperty("--trascorso", `-${Math.round(trascorso)}ms`);
    // Il secondo clic di un doppio clic sulla X cade qui: non conta.
    nodo.addEventListener("click", (evento) => evento.detail > 1 || fai());
    senzaRipetizioni(nodo);
    return nodo;
  }

  const avvenimenti = { FAMIGLIE, nelTratto, conta, sfondo, sopra, motivo, miniatura, legenda, menu, tasto, riga, rigaTabella, taglia, giro, frecce, icona, rimozioni, ripristino, attese: rimozioni() };
  if (typeof module === "object") module.exports = avvenimenti;
  else window.avvenimenti = avvenimenti;
})();
