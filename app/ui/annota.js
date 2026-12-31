"use strict";

// La finestrella dell'annotazione, accanto al cursore dei grafici. Comune a PolarPAP ed
// EMGPAP: non sa nulla dell'app che la ospita e va con annota.css. Che cosa si salva,
// e quando si può lasciare una bozza, lo decide chi la usa.
(() => {
  const GAP = 12;
  const EDGE = 8;

  // Dove sta una finestra grande `size` accanto ad `anchor` (`left`, `right`: il punto o
  // il tratto scelto; `top`: dove comincia il grafico), dentro `view`: a sinistra, a
  // destra solo se a sinistra non c'è spazio. `current` resta se non copre il punto.
  function position(anchor, size, view, current = null) {
    const inside = (value, length, room) => Math.max(EDGE, Math.min(room - length - EDGE, value));
    const clear = (x) => x + size.width <= anchor.left - GAP || x >= anchor.right + GAP;
    if (current && clear(current.x) && current.x === inside(current.x, size.width, view.width)) {
      return { x: current.x, y: inside(current.y, size.height, view.height) };
    }
    const before = anchor.left - GAP - size.width;
    const after = anchor.right + GAP;
    let x = before;
    if (before < EDGE) {
      // Senza posto da nessuna parte, il lato più largo.
      const fits = after + size.width + EDGE <= view.width;
      x = fits || view.width - anchor.right > anchor.left ? after : before;
    }
    return { x: inside(x, size.width, view.width), y: inside(anchor.top, size.height, view.height) };
  }

  // `word` scritta in `text` al posto di `start`-`end`, staccata dal resto.
  function insert(text, word, start, end) {
    const head = text.slice(0, start);
    const tail = text.slice(end);
    const before = head && !/\s$/.test(head) ? `${head} ` : head;
    const caret = before.length + word.length;
    return { text: before + word + (tail && !/^\s/.test(tail) ? ` ${tail}` : tail), caret };
  }

  // La finestrella, dentro `root`. `options`:
  // - `choices`: le scelte rapide, numerate. `{label, tipo}` sceglie il tipo, che resta
  //   evidenziato; senza `tipo` la parola va nel testo;
  // - `placeholder`: il suggerimento della nota;
  // - `submit(values)`: "Salva" o Invio;
  // - `cancel(byKey)`: "Annulla" (`false`) o Esc (`true`);
  // - `edited(nome)`: un campo riscritto a mano ("inizio", "fine", "nota").
  // `values` è `{inizio, fine, nota, tipo, volta}`; `volta` è 1 o 2 per l'ora che si
  // ripete, `null` se non si è chiesto.
  function create(root, options) {
    const element = (tag, className, parent, content = "") => {
      const el = document.createElement(tag);
      if (className) el.className = className;
      el.textContent = content;
      parent.append(el);
      return el;
    };
    const button = (content, key, parent, type = "button") => {
      const el = element("button", "", parent, content);
      el.type = type;
      if (key) element("kbd", "", el, key).setAttribute("aria-hidden", "true");
      return el;
    };

    const form = element("form", "annota", root);
    form.noValidate = true;
    form.hidden = true;
    form.setAttribute("role", "dialog");
    const title = element("h2", "", form);
    title.id = `annota-titolo-${Math.random().toString(36).slice(2, 8)}`;
    form.setAttribute("aria-labelledby", title.id);
    const hour = element("p", "annota-ora", form);

    const times = element("div", "annota-ore", form);
    const field = (label, parent, tag = "input") => {
      const box = element("label", "", parent, label);
      const el = element(tag, "", box);
      el.autocomplete = "off";
      return el;
    };
    const start = field("Inizio", times);
    const end = field("Fine (facoltativa)", times);
    start.placeholder = end.placeholder = "hh:mm:ss";

    const twice = element("fieldset", "annota-volta", form);
    element("legend", "", twice, "Quest'ora compare due volte");
    const turns = [[1, "La prima volta"], [2, "La seconda volta"]].map(([value, label]) => {
      const box = element("label", "", twice);
      const radio = element("input", "", box);
      Object.assign(radio, { type: "radio", name: `${title.id}-volta`, value });
      box.append(label);
      return radio;
    });

    const note = field("Nota (facoltativa)", form, "textarea");
    note.rows = 3;
    note.placeholder = options.placeholder ?? "Scrivi una nota";

    let tipo = "";
    let pristine = "";
    let locked = false;
    let at = null; // dove sta, `{x, y}`
    const group = element("div", "annota-scelte", form);
    group.setAttribute("role", "group");
    group.setAttribute("aria-label", "Scelte rapide, tasti da 1 in poi");
    const choices = (options.choices ?? []).map((choice, i) => {
      const el = button("", "", group);
      element("kbd", "", el, String(i + 1)).setAttribute("aria-hidden", "true");
      el.append(choice.label);
      // Il cursore di scrittura resta nella nota.
      el.addEventListener("mousedown", (e) => e.preventDefault());
      el.addEventListener("click", () => choose(choice));
      return el;
    });

    const alert = element("div", "annota-errore", form);
    alert.setAttribute("role", "alert");
    alert.hidden = true;
    const failure = element("strong", "", alert, "Annotazione non salvata");
    const message = element("p", "", alert);

    const actions = element("div", "annota-azioni", form);
    const cancel = button("Annulla", "Esc", actions);
    const save = button("", "", actions, "submit");
    save.className = "annota-salva";
    const saveText = element("span", "", save, "Salva");
    element("kbd", "", save, "\u21B5").setAttribute("aria-hidden", "true");

    const values = () => ({
      inizio: start.value,
      fine: end.value,
      nota: note.value,
      tipo,
      volta: twice.hidden ? null : Number(turns.find((radio) => radio.checked)?.value) || null,
    });
    const snapshot = () => JSON.stringify({ ...values(), volta: null });

    function written() {
      hour.textContent = end.value ? `${start.value} - ${end.value}` : start.value;
    }

    function chosen() {
      (options.choices ?? []).forEach((choice, i) => {
        if (choice.tipo === undefined) return;
        choices[i].setAttribute("aria-pressed", String(choice.tipo === tipo));
        choices[i].disabled = locked && choice.tipo !== tipo;
      });
    }

    function choose(choice) {
      if (locked) return;
      if (choice.tipo !== undefined) {
        tipo = choice.tipo;
        return chosen();
      }
      const next = insert(note.value, choice.label, note.selectionStart, note.selectionEnd);
      note.value = next.text;
      note.setSelectionRange(next.caret, next.caret);
      options.edited?.("nota");
    }

    // Un'altezza o una larghezza diverse si rimettono dentro la finestra.
    function place(anchor) {
      if (form.hidden || !anchor) return;
      const view = { width: document.documentElement.clientWidth, height: window.innerHeight };
      at = position(anchor, { width: form.offsetWidth, height: form.offsetHeight }, view, at);
      form.style.left = `${at.x}px`;
      form.style.top = `${at.y}px`;
    }

    form.addEventListener("submit", (e) => {
      e.preventDefault();
      options.submit(values());
    });
    cancel.addEventListener("click", () => options.cancel(false));
    for (const [el, name] of [[start, "inizio"], [end, "fine"], [note, "nota"]]) {
      el.addEventListener("input", () => {
        // Niente a capo nel testo, neanche incollato.
        if (el === note && /[\r\n]/.test(note.value)) note.value = note.value.replace(/[\r\n]+/g, " ");
        if (el !== note) twice.hidden = true;
        written();
        options.edited?.(name);
      });
    }
    note.addEventListener("keydown", (e) => {
      if (e.key !== "Enter" || e.isComposing) return;
      e.preventDefault();
      form.requestSubmit();
    });
    // In cattura: Esc chiude la finestrella prima che l'app faccia altro.
    document.addEventListener("keydown", (e) => {
      if (form.hidden || !form.getClientRects().length || document.querySelector("dialog[open]")) return;
      if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || e.isComposing) return;
      if (e.key === "Escape") {
        e.preventDefault();
        options.cancel(true);
        return;
      }
      const typing = e.target.closest?.("textarea, select, input:not([type='radio'])");
      const choice = typing ? null : options.choices?.[Number(e.key) - 1];
      if (!choice) return;
      e.preventDefault();
      choose(choice);
    }, true);

    return {
      element: form,
      // `{title, inizio, fine, nota, tipo}`: la bozza di partenza, da cui si misura `dirty`.
      open(draft) {
        if (form.hidden) at = null;
        title.textContent = draft.title;
        start.value = draft.inizio ?? "";
        end.value = draft.fine ?? "";
        note.value = draft.nota ?? "";
        tipo = draft.tipo ?? "";
        twice.hidden = true;
        for (const radio of turns) radio.checked = false;
        form.hidden = false;
        this.error("");
        chosen();
        written();
        // Ciò che i campi tengono davvero.
        pristine = snapshot();
      },
      close() {
        form.hidden = true;
      },
      isOpen: () => !form.hidden,
      values,
      // Le ore scelte sui grafici.
      set(times) {
        start.value = times.inizio;
        end.value = times.fine;
        twice.hidden = true;
        written();
      },
      dirty: () => !form.hidden && snapshot() !== pristine,
      // Sola lettura e non spenti: il focus resta dov'è.
      lock(on) {
        locked = on;
        for (const el of [start, end, note]) el.readOnly = on;
        for (const radio of turns) radio.disabled = on;
        chosen();
      },
      // `failed` distingue ciò che si può riprovare da un campo sbagliato.
      error(content, failed = false) {
        alert.hidden = !content;
        failure.hidden = !failed;
        message.textContent = content;
        saveText.textContent = failed ? "Riprova" : "Salva";
      },
      // Chiede quale delle due volte, per l'ora che si ripete.
      twice(on) {
        twice.hidden = !on;
      },
      place,
      focus: () => note.focus({ preventScroll: true }),
    };
  }

  const annota = Object.assign(create, { position, insert });
  if (typeof module === "object") module.exports = annota;
  else window.annota = annota;
})();
