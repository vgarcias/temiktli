(env) => {
  // Escribir y dar formato en un bloque del lienzo (párrafo, título, elemento de lista, celda…). Rust pone
  // esta función en `editor-inject.js`. Aquí solo se cambia lo que se ve: al salir (o al guardar) se manda
  // el árbol de los bloques, con el número de lo que ya existía, y Rust lo escribe en la página.
  const RULES = /*WRITE_RULES*/null || { blocks: [], inline: [] };
  const BLOCKS = new Set(RULES.blocks), INLINE = new Set(RULES.inline);
  const FORMATS = ['p', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6'];
  const MARKS = { bold: ['strong', 'b'], italic: ['em', 'i'] };
  const PLAIN = ['strong', 'b', 'em', 'i', 'u', 's', 'strike', 'font', 'span'];
  const ATOMS = new Set(['br', 'img', 'wbr', 'picture']);   // cuentan como un carácter
  const ZERO = '\u200b';                                     // sostiene el cursor en una marca aún vacía
  const ID = 'data-tk-id';
  const { t, send, keys } = env;

  let s = null;          // la edición en marcha
  let waiting = null;    // se mandó un cambio y Rust aún no ha contestado: { els, keep }
  let queue = [];        // lo que espera a esa respuesta
  let noWrite = new Set();
  let moving = false;    // se mueven los bloques: perder el foco no es salir
  let mouse = false, leaveOnUp = false;
  let draftTimer = null;

  const isEl = (n, name) => n.nodeType === 1 && (!name || n.localName === name);
  const idOf = (el) => (el.hasAttribute(ID) ? Number(el.getAttribute(ID)) : null);
  const blockAt = (node) => (s && s.blocks.find((b) => b.contains(node))) || null;

  // ---------- Dónde se escribe ----------
  function blockOf(el) {
    let e = el;
    while (e && INLINE.has(e.localName)) e = e.parentElement;
    return e && BLOCKS.has(e.localName) ? e : null;
  }
  const refused = (block) => block.hasAttribute('data-tk-locked') || noWrite.has(idOf(block)) ||
    [...block.querySelectorAll('*')].some((e) => !INLINE.has(e.localName));

  // Solo texto, y en una línea: los saltos del código los cuida Rust al escribir el bloque.
  const onlyWords = (block) => [...block.childNodes].every((n) => n.nodeType === 3) && !block.textContent.includes('\n');

  // ---------- Posiciones: cuántos caracteres hay desde el principio del bloque ----------
  function offsetOf(block, node, off) {
    let n = 0;
    const walk = (x) => {
      if (x.nodeType === 3) { n += x === node ? off : x.length; return x === node; }
      if (x.nodeType !== 1) return x === node;
      if (x !== block && ATOMS.has(x.localName)) { if (x === node || x.contains(node)) return true; n++; return false; }
      const kids = x.childNodes;
      for (let i = 0; i <= kids.length; i++) {
        if (x === node && i === off) return true;
        if (i < kids.length && walk(kids[i])) return true;
      }
      return false;
    };
    walk(block);
    return n;
  }
  function leaves(root) {
    const out = [];
    const walk = (x) => {
      if (x.nodeType === 3 || (isEl(x) && ATOMS.has(x.localName))) out.push(x);
      else if (isEl(x)) x.childNodes.forEach(walk);
    };
    root.childNodes.forEach(walk);
    return out;
  }
  const size = (n) => (n.nodeType === 3 ? n.length : 1);
  const length = (block) => leaves(block).reduce((n, l) => n + size(l), 0);
  // Entre dos nodos vale el de antes; con `forward`, el de después.
  function spotAt(block, n, forward) {
    let last = [block, block.childNodes.length];
    for (const l of leaves(block)) {
      if (l.nodeType === 3) {
        if (n < l.length || (n === l.length && !forward)) return [l, n];
        n -= l.length;
        last = [l, l.length];
      } else {
        const at = [...l.parentNode.childNodes].indexOf(l);
        if (n === 0) return [l.parentNode, at];
        n--;
        last = [l.parentNode, at + 1];
      }
    }
    return last;
  }
  function current() {
    if (!s) return null;
    const sel = getSelection();
    const block = sel.rangeCount && blockAt(sel.anchorNode);
    if (!block || !block.contains(sel.focusNode)) return s.last && s.blocks.includes(s.last.block) ? s.last : null;
    const r = sel.getRangeAt(0);
    return { block, a: offsetOf(block, r.startContainer, r.startOffset), b: offsetOf(block, r.endContainer, r.endOffset) };
  }
  function select(block, a, b = a) {
    if (document.activeElement !== block) {
      const was = moving;
      moving = true;
      block.focus({ preventScroll: true });
      moving = was;
    }
    const [sn, so] = spotAt(block, a, a !== b), [en, eo] = spotAt(block, b, false);
    getSelection().setBaseAndExtent(sn, so, en, eo);
    s.last = { block, a, b };
  }
  function caret(node, off) {
    getSelection().collapse(node, off);
    s.last = current();
  }

  // ---------- Entrar y salir ----------
  function open(block) {
    // No `plaintext-only`: enseñaría los saltos de línea y las sangrías del código. Lo que el navegador
    // haría de más (pegar, formatos, partir) no pasa de `beforeinput`.
    block.contentEditable = 'true';
    if (env.spellOn()) block.setAttribute('spellcheck', 'false');
  }
  function start(block, point) {
    const at = point && spotUnder(point.x, point.y);
    s = {
      blocks: [block], from: [idOf(block)], tag: block.localName, spell: block.getAttribute('spellcheck'),
      plain: onlyWords(block), undo: [], redo: [], last: null, group: null,
      empty: new Set([...block.querySelectorAll('*')].filter((e) => !e.childNodes.length).map(idOf)),
    };
    open(block);
    base();
    fill(block);
    block.focus({ preventScroll: true });
    if (at && block.contains(at[0])) caret(at[0], at[1]);
    else select(block, end(block));
    env.changed();
    showBar();
  }
  function spotUnder(x, y) {
    if (document.caretPositionFromPoint) {
      const p = document.caretPositionFromPoint(x, y);
      return p && [p.offsetNode, p.offset];
    }
    const r = document.caretRangeFromPoint && document.caretRangeFromPoint(x, y);
    return r && [r.startContainer, r.startOffset];
  }
  // El final de lo escrito: sin el `<br>` de relleno ni el salto de línea que queda al final en el código.
  function end(block) {
    let n = length(block);
    for (const l of leaves(block).reverse()) {
      if (l.nodeType === 3) {
        const text = l.data.replace(/[ \t\r]*\n\s*$/, '');
        n -= l.length - text.length;
        if (text) break;
      } else if (isEl(l, 'br') && !l.hasAttribute(ID)) { n--; break; } else break;
    }
    return n;
  }
  // Deja de escribir: los bloques vuelven a ser como los demás.
  function close() {
    const { blocks, spell } = s;
    clearTimeout(draftTimer);
    draftTimer = null;
    leaveOnUp = false;
    s = null;
    moving = true;
    for (const b of blocks) {
      b.removeAttribute('contenteditable');
      if (spell === null) b.removeAttribute('spellcheck'); else b.setAttribute('spellcheck', spell);
    }
    if (blocks.includes(document.activeElement)) document.activeElement.blur();
    moving = false;
    hideBar();
  }

  // ---------- Lo que se manda ----------
  function read(els = []) {
    const node = (x) => {
      els.push(x);
      const n = els.length, kids = [];
      for (const c of x.childNodes) {
        if (c.nodeType === 3) {
          if (typeof kids[kids.length - 1] === 'string') kids[kids.length - 1] += c.data;
          else if (c.data) kids.push(c.data);
        } else if (c.nodeType === 8) kids.push({ comment: c.data });
        else if (c.nodeType === 1) kids.push(node(c));
      }
      return { n, id: idOf(x), tag: x.localName, href: isEl(x, 'a') ? x.getAttribute('href') : null, kids };
    };
    return s.blocks.map(node);
  }
  // Desde aquí cuentan los cambios: ahí vuelve Esc.
  function base() {
    s.undo = [];
    s.redo = [];
    s.group = null;
    s.start = state();
    s.was = JSON.stringify(read());
  }
  // Si solo cambió el texto de un bloque sin nada más dentro, ese texto.
  function onlyText() {
    const b = s.blocks[0];
    if (!s.plain || s.blocks.length > 1 || s.from.length > 1 || b.localName !== s.tag) return null;
    const kids = [...b.childNodes];
    if (kids.length && isEl(kids[kids.length - 1], 'br')) kids.pop();
    return kids.every((n) => n.nodeType === 3) && !/[\u200b\u00a0\n]/.test(b.textContent) ? b.textContent : null;
  }
  // Manda lo escrito, si cambió. `keep`: se sigue escribiendo.
  function deliver(keep) {
    const els = [], blocks = read(els), from = s.from;
    if (JSON.stringify(blocks) === s.was) {
      send({ type: 'EditRichDraft', from, blocks: [] });
      return;
    }
    const text = onlyText();
    if (text !== null) send({ type: 'EditText', id: from[0], text });
    else {
      waiting = { els, keep, blocks: [...s.blocks] };
      send({ type: 'EditRich', from, blocks, keep });
    }
  }
  const later = (fn) => { if (waiting) queue.push(fn); else fn(); };
  // Rust contestó: lo que esperaba sigue, por orden.
  function settled() {
    waiting = null;
    while (queue.length && !waiting) queue.shift()();
  }
  function finish() {
    if (!s) return;
    deliver(false);
    close();
    env.changed();
  }
  const leave = () => { if (s) later(finish); };
  function cancel() {
    if (!s) return;
    later(() => {
      if (!s) return;
      if (JSON.stringify(read()) !== s.was) restore(s.start);
      send({ type: 'EditRichDraft', from: s.from, blocks: [] });
      close();
      env.changed();
    });
  }
  // Guarda sin dejar de escribir.
  function save(msg) {
    later(() => {
      if (s) { deliver(true); base(); }
      send(msg);
    });
  }
  function draft() {
    if (draftTimer) return;
    draftTimer = setTimeout(() => {
      draftTimer = null;
      if (!s) return;
      if (waiting) return draft();
      const blocks = read(), text = onlyText();
      if (JSON.stringify(blocks) === s.was) send({ type: 'EditRichDraft', from: s.from, blocks: [] });
      else if (text !== null) send({ type: 'EditDraft', id: s.from[0], text });
      else send({ type: 'EditRichDraft', from: s.from, blocks });
    }, 1000);
  }

  // El cuerpo nuevo, con lo guardado: en lugar de los bloques que trae van los que se están escribiendo, con
  // sus números nuevos. Devuelve cómo volver a poner el cursor, cuando el cuerpo esté en la página.
  function adopt(body, { marks, ids }) {
    if (!s || !waiting || !waiting.keep) return null;
    const fresh = new Map(marks.map((n, i) => [waiting.els[n - 1], String(ids[i])]));
    const old = new Map();
    for (const [el, id] of fresh) if (el.hasAttribute(ID) && !old.has(el.getAttribute(ID))) old.set(el.getAttribute(ID), id);
    const all = [...fresh.values()];
    const found = (id) => body.querySelector('[' + ID + '="' + id + '"]');
    // Los bloques que se mandaron: desde entonces pueden haber cambiado de etiqueta, unido o quitado.
    const placed = waiting.blocks.map((el) => [el, Number(fresh.get(el))]);
    const spots = placed.map(([, id]) => found(id));
    if (!spots.length || spots.includes(null)) return null;
    // Lo que se deshaga vuelve con los números de ahora. Lo guardado es la misma lista, en el mismo orden.
    const startEls = s.start.blocks.flatMap((b) => [b, ...b.querySelectorAll('*')]);
    const sameList = startEls.length === waiting.els.length;
    const renumber = (el, i) => {
      const id = fresh.get(el) || (sameList && i !== undefined && fresh.get(waiting.els[i])) || old.get(el.getAttribute(ID));
      if (id) el.setAttribute(ID, id); else el.removeAttribute(ID);
    };
    const every = (blocks) => blocks.flatMap((b) => [b, ...b.querySelectorAll('*')]);
    startEls.forEach(renumber);
    [...s.undo, ...s.redo].forEach((st) => every(st.blocks).forEach((el) => renumber(el)));
    const at = current();
    every(s.blocks).forEach((el) => renumber(el));
    // Al cerrar un bloque que no lo estaba, el salto de línea del final queda fuera de él.
    if (!/\n\s*$/.test(spots[spots.length - 1].textContent)) {
      for (const list of [s.blocks, s.start.blocks]) trim(list[list.length - 1], true, /[ \t\r]*\n\s*$/);
    }
    s.was = null;
    moving = true;
    for (const b of s.blocks) spots[0].before(b);
    spots.forEach((x) => x.remove());
    s.from = placed.map(([, id]) => id);
    s.plain = s.start.blocks.length === 1 && onlyWords(s.start.blocks[0]);
    s.tag = s.start.blocks[0].localName;
    s.empty = new Set([...s.empty].map((id) => Number(old.get(String(id)))).filter((id) => all.includes(String(id))));
    const kept = s.blocks;
    s.blocks = s.start.blocks;
    s.was = JSON.stringify(read());
    s.blocks = kept;
    return () => {
      if (at) select(at.block, at.a, at.b);
      moving = false;
      showBar();
    };
  }
  function drop() {
    if (s) close();
  }

  // ---------- Deshacer ----------
  function state() {
    const at = current();
    return { blocks: s.blocks.map((b) => b.cloneNode(true)), at: at && [s.blocks.indexOf(at.block), at.a, at.b] };
  }
  function restore(st) {
    moving = true;
    st.blocks.forEach((b) => s.blocks[0].before(b));
    s.blocks.forEach((b) => b.remove());
    s.blocks = st.blocks;
    moving = false;
    if (st.at) select(s.blocks[st.at[0]], st.at[1], st.at[2]);
    else select(s.blocks[0], end(s.blocks[0]));
  }
  // Antes de cada cambio. Lo que se teclea seguido se deshace junto.
  function note(group) {
    const now = Date.now();
    if (!group || !s.group || s.group.name !== group || now - s.group.at > 800) s.undo.push(state());
    s.group = group ? { name: group, at: now } : null;
    s.redo = [];
  }
  function step(from, to) {
    if (!from.length) return;
    to.push(state());
    s.group = null;
    restore(from.pop());
    changed();
  }
  function changed() {
    draft();
    env.changed();
    showBar();
  }

  // ---------- Formato ----------
  function closest(node, tags) {
    const block = blockAt(node);
    for (let e = node; e && e !== block; e = e.parentNode) if (isEl(e) && tags.includes(e.localName)) return e;
    return null;
  }
  // Los textos entre dos posiciones, cortados justo ahí.
  function texts(block, a, b) {
    const out = [];
    let n = 0;
    for (let l of leaves(block)) {
      const from = n, len = size(l);
      n += len;
      if (l.nodeType !== 3 || from + len <= a || from >= b) continue;
      if (from < a) l = l.splitText(a - from);
      if (from + len > b) l.splitText(l.length - (from + len - b));
      out.push(l);
    }
    return out;
  }
  // Envuelve esos textos: enteros los elementos que quedan dentro del todo, y juntos los seguidos.
  // `apart`: lo que no puede quedar dentro (un enlace en otro).
  function wrap(block, list, make, apart) {
    const all = leaves(block), first = all.indexOf(list[0]), last = all.indexOf(list[list.length - 1]);
    const set = new Set(list), units = [];
    // Un salto o una imagen solo entran si están entre lo elegido.
    const inside = (l) => set.has(l) || (l.nodeType === 3 ? !l.length : all.indexOf(l) > first && all.indexOf(l) < last);
    const whole = (e) => leaves(e).every(inside) && !(apart && (e.matches(apart) || e.querySelector(apart)));
    for (const text of list) {
      let n = text;
      while (n.parentNode !== block && whole(n.parentNode)) n = n.parentNode;
      if (units[units.length - 1] !== n) units.push(n);
    }
    while (units.length) {
      const run = [units.shift()];
      while (units.length) {
        const between = [];
        let n = run[run.length - 1].nextSibling;
        while (n && n !== units[0] && ((isEl(n) && ATOMS.has(n.localName)) || n.nodeType === 8 || (n.nodeType === 3 && !n.length))) { between.push(n); n = n.nextSibling; }
        if (n !== units[0]) break;
        run.push(...between, units.shift());
      }
      const el = make();
      run[0].before(el);
      el.append(...run);
    }
  }
  // Saca `node` de `mark`, que se queda con lo de antes y, en otra mitad, con lo de después.
  function lift(node, mark) {
    const r = document.createRange();
    r.setStartAfter(node);
    r.setEnd(mark, mark.childNodes.length);
    const rest = mark.cloneNode(false);
    rest.removeAttribute('id');
    rest.append(r.extractContents());
    mark.after(rest);
    r.setStartBefore(node);
    r.setEnd(mark, mark.childNodes.length);
    mark.after(r.extractContents());
  }
  const unmark = (list, tags) => list.forEach((n) => { for (let m; (m = closest(n, tags));) lift(n, m); });
  const markOf = (el) => Object.keys(MARKS).find((k) => MARKS[k].includes(el.localName));
  const bare = (el) => el.attributes.length === (el.hasAttribute(ID) ? 1 : 0);
  // Fuera las marcas vacías; juntas, las repetidas que creó la edición.
  function tidy(block) {
    for (const e of [...block.querySelectorAll('*')].reverse()) {
      if (!ATOMS.has(e.localName) && e.localName !== 'source' && ![...e.childNodes].some((n) => n.nodeType !== 3 || n.length) && !s.empty.has(idOf(e))) e.remove();
    }
    block.normalize();
    for (const e of [...block.querySelectorAll('strong,b,em,i,a')]) {
      if (!e.isConnected) continue;
      for (let n; (n = e.nextSibling) && isEl(n);) {
        const mark = markOf(e) && markOf(e) === markOf(n) && bare(e) && bare(n) && !(e.hasAttribute(ID) && n.hasAttribute(ID));
        const link = isEl(e, 'a') && isEl(n, 'a') && !e.hasAttribute(ID) && !n.hasAttribute(ID) && e.getAttribute('href') === n.getAttribute('href');
        if (!mark && !link) break;
        if (n.hasAttribute(ID)) e.setAttribute(ID, n.getAttribute(ID));
        e.append(...n.childNodes);
        n.remove();
      }
    }
    block.normalize();
  }
  // Un bloque vacío necesita un `<br>` para verse; Rust no lo escribe.
  function fill(block) {
    if (!leaves(block).some((l) => l.nodeType !== 3 || l.data.replace(/[\s\u200b]/g, ''))) block.append(document.createElement('br'));
  }
  function command(fn, group = null) {
    const at = current();
    if (!at) return;
    note(group);
    fn(at.block, at.a, at.b);
    changed();
  }
  function toggle(kind) {
    command((block, a, b) => {
      const tags = MARKS[kind];
      if (a !== b) {
        const list = texts(block, a, b), out = list.filter((n) => !closest(n, tags));
        if (out.length) wrap(block, out, () => document.createElement(tags[0])); else unmark(list, tags);
        tidy(block);
        return select(block, a, b);
      }
      // Sin nada elegido: lo que se escriba ahora, dentro o fuera de la marca.
      const [node, off] = spotAt(block, a, false), hold = document.createTextNode(ZERO), r = document.createRange();
      r.setStart(node, off);
      r.insertNode(hold);
      if (closest(hold, tags)) unmark([hold], tags);
      else wrap(block, [hold], () => document.createElement(tags[0]));
      select(block, a);
      caret(hold, 1);
    });
  }
  function clear() {
    const at = current();
    if (!at || at.a === at.b) return;
    command((block, a, b) => {
      unmark(texts(block, a, b), PLAIN);
      tidy(block);
      select(block, a, b);
    });
  }
  function format(tag) {
    command((block, a, b) => {
      if (block.localName === tag || !FORMATS.includes(tag) || !FORMATS.includes(block.localName)) return select(block, a, b);
      const next = document.createElement(tag);
      for (const x of [...block.attributes]) next.setAttribute(x.name, x.value);
      moving = true;
      next.append(...block.childNodes);
      block.replaceWith(next);
      moving = false;
      s.blocks[s.blocks.indexOf(block)] = next;
      const n = length(next);
      select(next, Math.min(a, n), Math.min(b, n));
    }, 'format');
  }
  function linkAt(at) {
    if (!at) return null;
    const near = (forward) => closest(spotAt(at.block, at.a, forward)[0], ['a']);
    return at.a === at.b ? near(false) || near(true) : near(true);
  }
  // Lo mismo que comprueba Rust, para decirlo antes de cerrar el campo.
  const goodHref = (href) => !/[\u0000-\u001f\u007f]|<%/.test(href) && !/^(javascript|vbscript|data):/i.test(href.replace(/\s/g, ''));
  function setLink(at, href) {
    const own = linkAt(at);
    select(at.block, at.a, at.b);
    if (!href && !own) return;
    command((block, a, b) => {
      if (own) {
        if (href) own.setAttribute('href', href); else own.replaceWith(...own.childNodes);
      }
      if (href && a !== b) {
        const list = texts(block, a, b);
        list.forEach((n) => { const l = closest(n, ['a']); if (l) l.setAttribute('href', href); });
        const out = list.filter((n) => !closest(n, ['a']));
        wrap(block, out, () => { const l = document.createElement('a'); l.setAttribute('href', href); return l; }, 'a');
      }
      tidy(block);
      select(block, a, b);
    });
  }

  // ---------- Intro, Retroceso y pegar ----------
  function remove(block, a, b) {
    if (a === b) return;
    const r = document.createRange(), from = spotAt(block, a, true), to = spotAt(block, b, false);
    r.setStart(...from);
    r.setEnd(...to);
    r.deleteContents();
    tidy(block);
  }
  // Quita el espacio del borde de un corte: no se ve y ensuciaría el código.
  function trim(block, atEnd, what = atEnd ? /[ \t\r\n\u00a0]+$/ : /^[ \t\r\n\u00a0]+/) {
    const list = leaves(block);
    for (const l of atEnd ? list.reverse() : list) {
      if (l.nodeType !== 3) { if (atEnd && isEl(l, 'br') && !l.hasAttribute(ID)) continue; break; }
      l.data = l.data.replace(what, '');
      if (l.length) break;
    }
  }
  const splits = (block) => FORMATS.includes(block.localName) || block.localName === 'li';
  function split(block, a, b) {
    remove(block, a, b);
    const atEnd = a >= end(block), r = document.createRange();
    r.setStart(...spotAt(block, a, false));
    r.setEnd(block, block.childNodes.length);
    const rest = r.extractContents();
    let next = block.cloneNode(false);
    if (atEnd && /^h\d$/.test(block.localName)) {
      next = document.createElement('p');
      for (const name of [ID, 'contenteditable', 'spellcheck']) if (block.hasAttribute(name)) next.setAttribute(name, block.getAttribute(name));
    }
    next.removeAttribute('id');
    next.append(rest);
    block.after(next);
    s.blocks.splice(s.blocks.indexOf(block) + 1, 0, next);
    trim(block, true);
    trim(next, false);
    for (const x of [block, next]) { tidy(x); fill(x); }
    select(next, 0);
  }
  function lineBreak(block, a, b) {
    remove(block, a, b);
    const br = document.createElement('br'), r = document.createRange(), last = a >= end(block);
    r.setStart(...spotAt(block, a, false));
    r.insertNode(br);
    if (last) {
      // El último salto no se ve sin otro detrás.
      const [n, o] = [br.parentNode, [...br.parentNode.childNodes].indexOf(br) + 1];
      const filler = leaves(block).slice(leaves(block).indexOf(br) + 1).some((l) => isEl(l, 'br'));
      if (!filler) n.insertBefore(document.createElement('br'), n.childNodes[o] || null);
    }
    select(block, a + 1);
  }
  function join(i) {
    const [block, next] = [s.blocks[i], s.blocks[i + 1]];
    note(null);
    for (const x of [block, next]) for (const l of leaves(x).reverse()) { if (isEl(l, 'br') && !l.hasAttribute(ID)) l.remove(); break; }
    const at = length(block);
    moving = true;
    block.append(...next.childNodes);
    next.remove();
    moving = false;
    s.blocks.splice(i + 1, 1);
    tidy(block);
    fill(block);
    select(block, at);
    changed();
  }
  function insert(block, a, b, text) {
    remove(block, a, b);
    if (!text) return select(block, a);
    const [node, off] = spotAt(block, a, false);
    if (node.nodeType === 3) node.insertData(off, text);
    else node.insertBefore(document.createTextNode(text), node.childNodes[off] || null);
    select(block, a + text.length);
  }
  function paste(text) {
    const lines = text.replace(/\r\n?/g, '\n').replace(/[\u0000-\u0008\u000b-\u001f]/g, '').replace(/^\n+|\n+$/g, '');
    if (!lines) return;
    command((first) => {
      lines.split(splits(first) ? /\n[ \t]*\n\s*/ : /\n(?=\n)|(?!)/).forEach((part, i) => {
        const at = () => { const c = current(); return [c.block, c.a, c.b]; };
        if (i) (splits(first) ? split : lineBreak)(...at());
        part.split('\n').forEach((line, j) => {
          if (j) lineBreak(...at());
          insert(...at(), line.replace(/\t/g, ' '));
        });
      });
    });
  }

  // ---------- Teclas ----------
  // El cursor pasa de un bloque de la edición al de al lado.
  function cross(e, at) {
    const i = s.blocks.indexOf(at.block), up = /^Arrow(Up|Left)$/.test(e.key), to = s.blocks[i + (up ? -1 : 1)];
    if (!to || at.a !== at.b || e.shiftKey || e.ctrlKey || e.metaKey || e.altKey) return false;
    if (/Left|Right/.test(e.key)) {
      if (up ? at.a > 0 : at.a < end(at.block)) return false;
      select(to, up ? end(to) : 0);
      return true;
    }
    const rect = (block, n) => {
      const r = document.createRange(), [node, off] = spotAt(block, n, false);
      r.setStart(node, off);
      return r.getClientRects()[0] || (isEl(node) ? (node.childNodes[off] && isEl(node.childNodes[off]) ? node.childNodes[off] : node) : node.parentNode).getBoundingClientRect();
    };
    const now = rect(at.block, at.a), edge = rect(at.block, up ? 0 : end(at.block));
    if (Math.abs(now.top - edge.top) > now.height / 2) return false;
    const line = rect(to, up ? end(to) : 0), spot = spotUnder(now.left, line.top + line.height / 2);
    if (spot && to.contains(spot[0])) { select(to, 0); caret(spot[0], spot[1]); } else select(to, up ? end(to) : 0);
    return true;
  }
  // Una tecla mientras se escribe, que no es un atajo. `true`: ya está hecha.
  function key(e) {
    if (e.isComposing || e.keyCode === 229) return false;
    const at = current(), mod = e.ctrlKey || e.metaKey, k = e.key.toLowerCase();
    if (mod && (k === 'z' || k === 'y')) {
      if (k === 'y' || e.shiftKey) step(s.redo, s.undo); else step(s.undo, s.redo);
      return true;
    }
    if (e.key === 'Escape') { cancel(); return true; }
    if (e.key === 'Tab' && !mod && !e.altKey) { focusBar(e.shiftKey); return true; }
    if (!at) return false;
    if (e.key === 'Enter') {
      if (mod) leave();
      if (mod || e.altKey) return true;
      command(splits(at.block) && !e.shiftKey ? split : lineBreak);
      return true;
    }
    const i = s.blocks.indexOf(at.block);
    if (e.key === 'Backspace' && at.b === 0 && i > 0) { join(i - 1); return true; }
    if (e.key === 'Delete' && at.a === at.b && at.a >= end(at.block) && s.blocks[i + 1]) { join(i); return true; }
    return /^Arrow/.test(e.key) && cross(e, at);
  }
  // Un atajo de la tabla, mientras se escribe.
  function order(o) {
    if (MARKS[o.id]) return toggle(o.id);
    if (o.id === 'link') return askLink();
    if (/^(Save|SaveAll)$/.test(o.msg.type)) return save(o.msg);
    if (o.msg.type === 'ZoomCanvas') return send(o.msg);
    leave();
    later(() => send(o.msg));
  }

  document.addEventListener('beforeinput', (e) => {
    if (!s || !blockAt(e.target)) return;
    if (/^(insertText|insertCompositionText|insertReplacementText|delete)/.test(e.inputType)) return note(e.inputType.slice(0, 6));
    e.preventDefault();
    if (e.inputType === 'historyUndo') step(s.undo, s.redo);
    else if (e.inputType === 'historyRedo') step(s.redo, s.undo);
    else if (e.inputType === 'insertParagraph' || e.inputType === 'insertLineBreak') {
      const at = current();
      if (at) command(e.inputType === 'insertParagraph' && splits(at.block) ? split : lineBreak);
    }
  }, true);
  document.addEventListener('input', (e) => { if (s && blockAt(e.target)) changed(); }, true);
  document.addEventListener('paste', (e) => {
    if (!s || e.target === host) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    paste((e.clipboardData && e.clipboardData.getData('text/plain')) || '');
  }, true);
  for (const type of ['dragstart', 'drop']) document.addEventListener(type, (e) => { if (s && blockAt(e.target)) e.preventDefault(); }, true);
  document.addEventListener('selectionchange', () => {
    if (!s || moving || !s.blocks.includes(document.activeElement)) return;
    s.last = current();
    showBar();
  });

  // Salir: el foco se va a otro sitio. Con un clic se espera a que acabe: el cuerpo nuevo se lo comería.
  document.addEventListener('mousedown', () => { mouse = true; }, true);
  document.addEventListener('mouseup', () => {
    mouse = false;
    if (leaveOnUp) setTimeout(() => { if (leaveOnUp) leave(); }, 0);
  }, true);
  document.addEventListener('focusout', (e) => {
    if (!s || moving || !(e.target === host || blockAt(e.target))) return;
    const to = e.relatedTarget;
    if (to && (to === host || blockAt(to))) return;
    if (mouse && document.hasFocus()) leaveOnUp = true; else leave();
  }, true);
  document.addEventListener('focusin', (e) => { if (s && (e.target === host || blockAt(e.target))) leaveOnUp = false; }, true);

  // ---------- La barra ----------
  // Cuelga de `<html>`, aislada del estilo de la página.
  let host = null, ui = null, asking = null;
  const CSS_TEXT = `
    :host { all: initial; position: absolute; z-index: 2147483647; }
    .bar { display: flex; flex-wrap: wrap; align-items: center; gap: 2px; padding: 4px; border-radius: 6px; background: #1f2328; color: #fff;
      font: 13px/1 system-ui, sans-serif; box-shadow: 0 2px 10px rgba(0,0,0,.35); }
    button, select, input { font: inherit; color: inherit; background: transparent; border: 1px solid transparent; border-radius: 4px; height: 28px; box-sizing: border-box; }
    button { min-width: 28px; padding: 0 8px; cursor: pointer; }
    select { padding: 0 4px; border-color: #57606a; }
    option { color: #1f2328; background: #fff; }
    input { width: 240px; padding: 0 8px; background: #fff; color: #1f2328; }
    input[aria-invalid="true"] { border-color: #ff8182; box-shadow: 0 0 0 1px #ff8182; }
    button:hover:not([aria-disabled="true"]) { background: #3d444d; }
    button[aria-pressed="true"] { background: #fff; color: #1f2328; }
    button[aria-disabled="true"] { opacity: .45; cursor: default; }
    :focus-visible { outline: 2px solid #79c0ff; outline-offset: 1px; }
    .strong { font-weight: 700; } .em { font-style: italic; font-family: Georgia, serif; }
    .why { flex-basis: 100%; padding: 4px 6px; color: #ffb3b0; } [hidden] { display: none !important; }`;
  function make(tag, props, ...kids) {
    const e = Object.assign(document.createElement(tag), props);
    e.append(...kids);
    return e;
  }
  function build() {
    host = document.createElement('div');
    host.setAttribute('data-tk-overlay', '');
    host.setAttribute('data-tk-writebar', '');
    const root = host.attachShadow({ mode: 'open' });
    try {
      const sheet = new CSSStyleSheet();
      sheet.replaceSync(CSS_TEXT);
      root.adoptedStyleSheets = [sheet];
    } catch (_) { root.append(make('style', { textContent: CSS_TEXT })); }
    const button = (name, id, props, run) => {
      const b = make('button', { type: 'button', ...props });
      b.setAttribute('aria-label', t('canvas.write.' + name));
      b.dataset.name = name;
      b.dataset.order = id || '';
      b.addEventListener('click', run);
      return b;
    };
    ui = {
      format: make('select', {}, ...FORMATS.map((f) => make('option', { value: f, textContent: t('panel.props.format.' + f) }))),
      bold: button('bold', 'bold', { className: 'strong', textContent: t('canvas.write.bold_letter') }, () => toggle('bold')),
      italic: button('italic', 'italic', { className: 'em', textContent: t('canvas.write.italic_letter') }, () => toggle('italic')),
      link: button('link', 'link', { textContent: t('canvas.write.link') }, askLink),
      clear: button('clear', '', { textContent: '⌫' }, clear),
      address: make('input', { type: 'text', spellcheck: false }),
      apply: button('apply', '', { textContent: t('canvas.write.apply') }, () => answer(ui.address.value.trim())),
      unlink: button('unlink', '', { textContent: t('canvas.write.unlink') }, () => answer('')),
      why: make('div', { className: 'why', textContent: t('command.write_bad_link') }),
    };
    ui.format.setAttribute('aria-label', t('panel.props.format_row'));
    // Con el teclado cada flecha ya elige: el foco se queda en la lista para seguir.
    let typed = false;
    ui.format.addEventListener('keydown', () => { typed = true; });
    ui.format.addEventListener('mousedown', () => { typed = false; });
    ui.format.addEventListener('change', () => {
      format(ui.format.value);
      if (typed) ui.format.focus();
    });
    ui.address.setAttribute('aria-label', t('canvas.write.address'));
    ui.address.placeholder = t('canvas.write.address');
    ui.why.setAttribute('role', 'alert');
    ui.main = make('div', { className: 'bar' }, ui.format, ui.bold, ui.italic, ui.link, ui.clear);
    ui.ask = make('div', { className: 'bar' }, ui.address, ui.apply, ui.unlink, ui.why);
    for (const bar of [ui.main, ui.ask]) {
      // El texto elegido sigue elegido, se pulse donde se pulse.
      bar.addEventListener('mousedown', (e) => { if (!e.target.closest('select, input')) e.preventDefault(); });
      bar.setAttribute('role', 'toolbar');
      bar.setAttribute('aria-label', t('canvas.write.toolbar'));
    }
    root.append(ui.main, ui.ask);
    root.addEventListener('keydown', (e) => {
      if (e.isComposing) return;
      if (e.key === 'Escape') { e.preventDefault(); back(); }
      else if (e.key === 'Enter' && root.activeElement === ui.address) { e.preventDefault(); answer(ui.address.value.trim()); }
      else if (e.key === 'Tab') {
        e.preventDefault();
        const all = controls(), i = all.indexOf(root.activeElement);
        all[(i + (e.shiftKey ? all.length - 1 : 1)) % all.length].focus();
      }
    });
  }
  const controls = () => [...(asking ? ui.ask : ui.main).querySelectorAll('button, select, input')].filter((c) => c.getAttribute('aria-disabled') !== 'true' && !c.hidden);
  function focusBar(last) {
    showBar();
    const all = controls();
    if (all.length) all[last ? all.length - 1 : 0].focus();
  }
  // De la barra al texto; con el campo de la dirección abierto, solo lo cierra.
  function back() {
    const at = asking || current();
    asking = null;
    if (at) select(at.block, at.a, at.b);
    mark(null);
    showBar();
  }
  function askLink() {
    const at = current(), own = linkAt(at);
    if (!at || (at.a === at.b && !own)) return;
    asking = at;
    ui.address.value = own ? own.getAttribute('href') || '' : '';
    ui.address.removeAttribute('aria-invalid');
    ui.unlink.hidden = !own;
    ui.why.hidden = true;
    mark(at);
    showBar();
    ui.address.focus();
    ui.address.select();
  }
  function answer(href) {
    if (href && !goodHref(href)) {
      ui.address.setAttribute('aria-invalid', 'true');
      ui.why.hidden = false;
      showBar();
      return ui.address.focus();
    }
    const at = asking;
    back();
    if (at) setLink(at, href);
  }
  // Con el foco en el campo no se ve lo elegido en el texto: se señala aparte.
  let markStyle = null;
  function mark(at) {
    if (!(window.CSS && CSS.highlights && window.Highlight)) return;
    if (!at || at.a === at.b) return void CSS.highlights.delete('tk-write');
    if (!markStyle || !markStyle.isConnected) {
      markStyle = make('style', { textContent: '::highlight(tk-write){background:#0968c6;color:#fff}' });
      markStyle.setAttribute('data-tk-overlay', '');
      document.documentElement.append(markStyle);
    }
    const r = document.createRange();
    r.setStart(...spotAt(at.block, at.a, true));
    r.setEnd(...spotAt(at.block, at.b, false));
    CSS.highlights.set('tk-write', new Highlight(r));
  }
  function hideBar() {
    asking = null;
    mark(null);
    if (host) host.remove();
  }
  function showBar() {
    if (!s) return;
    if (!host) build();
    if (!host.isConnected) document.documentElement.append(host);
    const at = asking || current() || { block: s.blocks[0], a: 0, b: 0 };
    ui.main.hidden = !!asking;
    ui.ask.hidden = !asking;
    if (!asking) {
      const inside = (tags) => !!closest(spotAt(at.block, at.a, at.a !== at.b)[0], tags);
      const live = getSelection().anchorNode;
      ui.format.hidden = !FORMATS.includes(at.block.localName);
      ui.format.value = at.block.localName;
      for (const kind of ['bold', 'italic']) {
        const on = at.a === at.b && live && at.block.contains(live) ? !!closest(live, MARKS[kind]) : inside(MARKS[kind]);
        ui[kind].setAttribute('aria-pressed', String(on));
      }
      ui.link.setAttribute('aria-pressed', String(!!linkAt(at)));
      // `disabled` se comería el clic, y el foco se iría del texto.
      ui.link.setAttribute('aria-disabled', String(at.a === at.b && !linkAt(at)));
      ui.clear.setAttribute('aria-disabled', String(at.a === at.b));
      for (const b of [ui.bold, ui.italic, ui.link, ui.clear]) {
        const k = b.dataset.order && keys().key(b.dataset.order);
        b.title = t('canvas.write.' + b.dataset.name) + (k ? ' (' + keys().text(k, t) + ')' : '');
      }
    }
    // Encima del bloque; si no cabe, debajo; si tampoco, en el borde de la ventana más lejos del cursor.
    const r = at.block.getBoundingClientRect(), { width, height } = host.getBoundingClientRect(), GAP = 6;
    let top = r.top - height - GAP;
    if (top < 0) top = r.bottom + GAP;
    if (top + height > window.innerHeight) {
      const sel = getSelection(), c = sel.rangeCount ? sel.getRangeAt(0).getBoundingClientRect() : r;
      top = c.top > window.innerHeight / 2 ? GAP : window.innerHeight - height - GAP;
    }
    const left = Math.max(GAP, Math.min(r.left, document.documentElement.clientWidth - width - GAP));
    host.style.top = Math.round(top + window.scrollY) + 'px';
    host.style.left = Math.round(left + window.scrollX) + 'px';
  }
  window.addEventListener('scroll', showBar, { passive: true });
  window.addEventListener('resize', showBar);

  return {
    active: () => !!s,
    waiting: () => !!waiting,
    has: (node) => !!blockAt(node),
    isBar: (node) => !!host && node === host,
    blockOf,
    refused,
    // Empieza a escribir en `block`, o dice por qué no.
    enter(block, point) {
      if (s || document.readyState === 'loading') return;
      if (refused(block)) send({ type: 'WriteRefused', id: idOf(block) }); else start(block, point);
    },
    later, order, key, leave, cancel, adopt, drop, settled,
    place: showBar,
    setNoWrite(ids) { noWrite = new Set(ids); },
  };
}
