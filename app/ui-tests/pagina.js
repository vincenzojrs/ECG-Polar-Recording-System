"use strict";
// La pagina vera per i test: index.html e i suoi script, con un DOM finto quanto basta, un
// orologio a mano e il motore recitato da `motore` (comando -> funzione). Un comando che il
// motore non recita resta senza risposta.
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const UI = path.join(__dirname, "..", "ui");
const VOID = new Set(["meta", "link", "input", "br", "img"]);

// Solo ciò che usano gli script: tag, #id, .classe, [attributo="valore"], discendenti e virgole.
function corrisponde(el, semplice) {
  const pezzi = semplice.match(/:not\(\[[^\]]+\]\)|\[[^\]]+\]|[#.]?[\w-]+/g) ?? [];
  return pezzi.every((p) => {
    if (p.startsWith(":not(")) return !corrisponde(el, p.slice(5, -1));
    if (p[0] === "#") return el.id === p.slice(1);
    if (p[0] === ".") return el.classList.contains(p.slice(1));
    if (p[0] !== "[") return el.tag === p;
    const [nome, valore] = p.slice(1, -1).split("=");
    const ha = el.getAttribute(nome);
    return ha !== null && (valore === undefined || ha === valore.replace(/"/g, ""));
  });
}
function selezionato(el, selettore) {
  return selettore.split(",").some((alternativa) => {
    const parti = alternativa.trim().split(/\s*>\s*|\s+/);
    if (!corrisponde(el, parti.pop())) return false;
    for (let su = el.parent; parti.length; su = su.parent) {
      if (!su) return false;
      if (corrisponde(su, parti.at(-1))) parti.pop();
    }
    return true;
  });
}

const camel = (s) => s.replace(/-(\w)/g, (_, c) => c.toUpperCase());
const kebab = (s) => s.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`);

function documento() {
  let attivo = null;
  class Nodo {
    constructor(tag) {
      Object.assign(this, { tag, tagName: tag.toUpperCase(), parent: null, nodi: [], attrs: {}, ascolti: {}, className: "" });
      Object.assign(this, { hidden: false, disabled: false, checked: false, open: false, returnValue: "" });
      this.style = { setProperty(k, v) { this[k] = v; } };
      this.dataset = new Proxy({}, {
        get: (_, k) => this.attrs[`data-${kebab(k)}`],
        set: (_, k, v) => ((this.attrs[`data-${kebab(k)}`] = String(v)), true),
        deleteProperty: (_, k) => delete this.attrs[`data-${kebab(k)}`],
      });
      const classi = () => this.className.split(" ").filter(Boolean);
      this.classList = {
        contains: (c) => classi().includes(c),
        add: (c) => this.classList.toggle(c, true),
        remove: (c) => this.classList.toggle(c, false),
        toggle: (c, on = !classi().includes(c)) =>
          (this.className = [...classi().filter((x) => x !== c), ...(on ? [c] : [])].join(" ")),
      };
    }
    get children() { return this.nodi.filter((n) => n instanceof Nodo); }
    get parentElement() { return this.parent; }
    get textContent() { return this.nodi.map((n) => (n instanceof Nodo ? n.textContent : n)).join(""); }
    set textContent(v) { this.replaceChildren(...(v === "" || v === null ? [] : [String(v)])); }
    get value() {
      if (this.valore !== undefined) return this.valore;
      if (this.tag === "select") return this.children[0]?.value ?? "";
      return this.attrs.value ?? (this.tag === "option" ? this.textContent : "");
    }
    set value(v) { this.valore = String(v); }
    get isConnected() { return this === radice || Boolean(this.parent?.isConnected); }
    get visibile() {
      if (this.hidden || (this.tag === "dialog" && !this.open)) return false;
      return this === radice || Boolean(this.parent?.visibile);
    }
    stacca(nodo) {
      if (!(nodo instanceof Nodo)) return nodo;
      if (nodo.contains(attivo)) attivo = null;
      nodo.parent?.nodi.splice(nodo.parent.nodi.indexOf(nodo), 1);
      nodo.parent = null;
      return nodo;
    }
    adotta(nodi) {
      return nodi.map((n) => {
        if (n instanceof Nodo) {
          this.stacca(n);
          n.parent = this;
        }
        return n;
      });
    }
    append(...nodi) { this.nodi.push(...this.adotta(nodi)); }
    prepend(...nodi) { this.nodi.unshift(...this.adotta(nodi)); }
    replaceChildren(...nodi) {
      for (const n of [...this.nodi]) this.stacca(n);
      this.nodi = [];
      this.append(...nodi);
    }
    remove() { this.stacca(this); }
    insertRow() { const tr = new Nodo("tr"); this.append(tr); return tr; }
    insertCell() { const td = new Nodo("td"); this.append(td); return td; }
    vicino(passo) { return this.parent?.children[this.parent.children.indexOf(this) + passo] ?? null; }
    get nextElementSibling() { return this.vicino(1); }
    get previousElementSibling() { return this.vicino(-1); }
    get firstElementChild() { return this.children[0] ?? null; }
    getAttribute(k) {
      if (k === "id") return this.id ?? null;
      if (k === "hidden" || k === "open") return this[k] ? "" : null;
      return this.attrs[k] ?? null;
    }
    setAttribute(k, v) {
      if (k === "id") this.id = String(v);
      else if (k === "class") this.className = String(v);
      else if (["hidden", "disabled", "checked", "open"].includes(k)) this[k] = true;
      else this.attrs[k] = String(v);
    }
    removeAttribute(k) { delete this.attrs[k]; }
    contains(altro) {
      for (let n = altro; n; n = n.parent) if (n === this) return true;
      return false;
    }
    closest(selettore) {
      for (let n = this; n; n = n.parent) if (selezionato(n, selettore)) return n;
      return null;
    }
    tutti() { return this.children.flatMap((n) => [n, ...n.tutti()]); }
    querySelectorAll(selettore) { return this.tutti().filter((n) => selezionato(n, selettore)); }
    querySelector(selettore) { return this.querySelectorAll(selettore)[0] ?? null; }
    addEventListener(tipo, fai, opzioni) { (this.ascolti[tipo] ??= []).push({ fai, una: opzioni?.once }); }
    emetti(tipo, evento = {}) {
      const e = { target: this, currentTarget: this, detail: 1, preventDefault() {}, ...evento };
      for (const ascolto of [...(this.ascolti[tipo] ?? [])]) {
        if (ascolto.una) this.ascolti[tipo].splice(this.ascolti[tipo].indexOf(ascolto), 1);
        ascolto.fai(e);
      }
    }
    click() {
      if (this.disabled) return;
      this.emetti("click");
      const form = this.closest("form");
      if (this.tag === "button" && form?.getAttribute("method") === "dialog") form.closest("dialog").close(this.value);
    }
    focus(opzioni) {
      this.opzioniFocus = opzioni;
      if (!this.isConnected || !this.visibile || this.disabled) return;
      const prima = attivo;
      attivo = this;
      if (prima !== this) prima?.emetti("blur");
    }
    showModal() {
      this.prima = attivo;
      this.open = true;
      (this.querySelector("[autofocus]") ?? this).focus();
    }
    close(valore) {
      if (!this.open) return;
      if (valore !== undefined) this.returnValue = valore;
      this.open = false;
      this.prima?.focus();
      queueMicrotask(() => this.emetti("close"));
    }
    requestSubmit() { this.emetti("submit"); }
    setPointerCapture() {}
    getClientRects() { return this.isConnected && this.visibile ? [{}] : []; }
    getBoundingClientRect() { return { top: 0, bottom: 0, left: 0, right: 0, width: 0, height: 0 }; }
    scrollIntoView() {}
    setSelectionRange() {}
    getContext() { return new Proxy({}, { get: (o, k) => (k in o ? o[k] : () => ({ width: 0 })) }); }
  }

  const radice = new Nodo("html");
  const pila = [radice];
  const html = fs.readFileSync(path.join(UI, "index.html"), "utf8").replace(/<!--[\s\S]*?-->|<!doctype[^>]*>/gi, "");
  for (const [, chiusa, tag, attributi, testo] of html.matchAll(/<(\/?)([\w-]+)((?:[^>"]|"[^"]*")*)>|([^<]+)/g)) {
    if (testo !== undefined) {
      if (testo.trim()) pila.at(-1).append(testo);
    } else if (chiusa) {
      pila.pop();
    } else if (tag !== "html") {
      const nodo = new Nodo(tag);
      for (const [, nome, valore] of attributi.matchAll(/([\w-]+)(?:="([^"]*)")?/g)) nodo.setAttribute(nome, valore ?? "");
      pila.at(-1).append(nodo);
      if (!VOID.has(tag)) pila.push(nodo);
    }
  }

  const body = radice.querySelector("body");
  const ascolti = {};
  return {
    ascolti,
    body,
    documentElement: Object.assign(radice, { clientWidth: 1200 }),
    get activeElement() {
      if (attivo && !(attivo.isConnected && attivo.visibile)) attivo = null;
      return attivo ?? body;
    },
    createElement: (tag) => new Nodo(tag),
    getElementById: (id) => radice.tutti().find((n) => n.id === id) ?? null,
    querySelector: (s) => radice.querySelector(s),
    querySelectorAll: (s) => radice.querySelectorAll(s),
    addEventListener(tipo, fai) { (ascolti[tipo] ??= []).push(fai); },
  };
}

// Lascia finire le promesse in corso.
const respiro = () => new Promise((ok) => setImmediate(ok));

// `largo` risponde a matchMedia: la finestra è da 1000 px in su.
async function pagina(motore, { largo = true } = {}) {
  const document = documento();
  let adesso = 0;
  let numero = 0;
  const timer = new Map();
  const chiamate = [];
  const invoke = async (comando, argomenti) => {
    chiamate.push(comando);
    return motore[comando] ? motore[comando](argomenti) : new Promise(() => {});
  };
  const mondo = {
    document,
    __TAURI__: { core: { invoke, Channel: class {} } },
    setTimeout: (fai, dopo = 0) => (timer.set(++numero, { fai, a: adesso + dopo }), numero),
    clearTimeout: (id) => timer.delete(id),
    queueMicrotask,
    ResizeObserver: class { observe() {} },
    IntersectionObserver: class { observe() {} },
    matchMedia: (query) => ({ matches: largo && query.includes("min-width"), addEventListener() {} }),
    getComputedStyle: () => ({ getPropertyValue: () => "" }),
    Option: function (testo, valore) {
      return Object.assign(document.createElement("option"), { textContent: testo, valore });
    },
    addEventListener() {},
    scrollTo() {},
    innerHeight: 900,
    devicePixelRatio: 1,
  };
  mondo.window = mondo;
  vm.createContext(mondo);
  for (const [, file] of fs.readFileSync(path.join(UI, "index.html"), "utf8").matchAll(/<script src="([^"]+)"/g)) {
    vm.runInContext(fs.readFileSync(path.join(UI, file), "utf8"), mondo, { filename: path.join(UI, file) });
  }

  // Manda avanti l'orologio, un timer alla volta.
  async function avanti(ms) {
    const fine = adesso + ms;
    await respiro();
    for (;;) {
      const [id, primo] = [...timer].sort((a, b) => a[1].a - b[1].a)[0] ?? [];
      if (!primo || primo.a > fine) break;
      timer.delete(id);
      adesso = primo.a;
      primo.fai();
      await respiro();
    }
    adesso = fine;
    await respiro();
  }
  await avanti(0);

  const $ = (id) => document.getElementById(id);
  const premi = async (elemento) => {
    elemento.focus();
    elemento.click();
    await avanti(0);
  };
  // Ciò che si legge davvero: l'elemento non è nascosto, né lo è chi lo contiene.
  const visibile = (id) => ($(id).visibile ? $(id).textContent : "");
  // Un tasto premuto su ciò che ha il focus: sale fino al documento, come nella pagina.
  const tasto = async (key, altro = {}) => {
    let fermo = false;
    const target = document.activeElement;
    const evento = {
      key, target, defaultPrevented: false, repeat: false, ...altro,
      preventDefault() { evento.defaultPrevented = true; },
      stopPropagation() { fermo = true; },
    };
    for (let nodo = target; nodo && !fermo; nodo = nodo.parent) {
      for (const { fai } of nodo.ascolti.keydown ?? []) fai(evento);
    }
    if (!fermo) for (const fai of document.ascolti.keydown ?? []) fai(evento);
    await avanti(0);
    return evento;
  };
  return { window: mondo, document, $, avanti, premi, visibile, chiamate, tasto };
}

// La risposta di `snapshot` con la fascia pronta: `registrazione` cambia ciò che serve.
function istantanea(registrazione = {}) {
  return {
    stato: { livello: "info", titolo: "Fascia collegata", testo: "" },
    errore_ecg: null, errore_battito: null, fasce: [], collegata: true, ricerca: false, collegamento: "collegata",
    ecg: [], battito: null, contatto: null, rr_ms: null, batteria: null,
    registrazione: {
      attiva: false, pronta: true, cartella: "/dati/prova", solo_prossima: false, scritta: null, scarto: 0,
      durata: null, inizio_ms: null, campioni: 0, battiti: 0, eventi: [], errore: null, non_valido_s: null,
      buono_da_s: null, segnale: null, avviso: null, originale: null, copia: null, copie_fallite: [], annotazioni: [],
      ...registrazione,
    },
  };
}

module.exports = { pagina, istantanea };
