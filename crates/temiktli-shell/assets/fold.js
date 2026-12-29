// Plegar bloques en la vista de código. El cuadro de texto enseña solo lo visible; aquí se guarda lo
// oculto, se traducen las posiciones y se lleva el deshacer del texto entero. No toca el DOM.
//
// Un estado es { visible, folds: [{ at, inner }] }, y no se modifica: cada orden devuelve otro. `at` es
// dónde acaba la primera línea del bloque en `visible` (justo antes de su salto) e `inner`, otro
// estado: lo oculto, que empieza por salto y puede tener sus propios pliegues.
(function (root) {
  'use strict';
  const ops = root.codeOps || require('./codeops.js');

  const create = (text) => ({ visible: text, folds: [] });

  function full(st) {
    let out = '', from = 0;
    for (const f of st.folds) {
      out += st.visible.slice(from, f.at) + full(f.inner);
      from = f.at;
    }
    return out + st.visible.slice(from);
  }
  const size = (st) => st.folds.reduce((n, f) => n + size(f.inner), st.visible.length);

  // ---------- Posiciones ----------

  // La posición `pos` de lo visible, en el texto entero.
  function toFull(st, pos) {
    let out = pos;
    for (const f of st.folds) if (f.at < pos) out += size(f.inner);
    return out;
  }

  // El pliegue (su índice) que oculta la posición `pos` del texto entero, y dónde queda si se ve.
  function locate(st, pos) {
    let gone = 0;
    for (let i = 0; i < st.folds.length; i++) {
      const start = st.folds[i].at + gone, len = size(st.folds[i].inner);
      if (pos <= start) break;
      if (pos <= start + len) return { fold: i, pos: null };
      gone += len;
    }
    return { fold: -1, pos: pos - gone };
  }
  // La posición `pos` del texto entero en lo visible; null si está oculta.
  const toVisible = (st, pos) => locate(st, pos).pos;

  // Como `toVisible`, pero una oculta queda al final de la primera línea de su bloque.
  const nearest = (st, pos) => {
    const hit = locate(st, pos);
    return hit.fold < 0 ? hit.pos : st.folds[hit.fold].at;
  };

  // El número real (desde 1) de cada línea visible.
  function lineNumbers(st) {
    const out = [];
    let n = 1, k = 0;
    const text = st.visible;
    for (let i = 0; i >= 0;) {
      out.push(n++);
      const end = text.indexOf('\n', i);
      while (k < st.folds.length && (end < 0 || st.folds[k].at <= end)) n += ops.lineCount(full(st.folds[k++].inner)) - 1;
      i = end < 0 ? -1 : end + 1;
    }
    return out;
  }

  // ---------- Plegar y desplegar ----------

  // Oculta [a, b) de lo visible, con los pliegues que haya dentro (también uno que acabe en `b`).
  function hide(st, a, b) {
    const inside = (f) => a < f.at && f.at <= b;
    const inner = { visible: st.visible.slice(a, b), folds: st.folds.filter(inside).map((f) => ({ at: f.at - a, inner: f.inner })) };
    return {
      visible: st.visible.slice(0, a) + st.visible.slice(b),
      folds: [
        ...st.folds.filter((f) => f.at < a),
        { at: a, inner },
        ...st.folds.filter((f) => f.at > b).map((f) => ({ at: f.at - (b - a), inner: f.inner })),
      ],
    };
  }

  // Dónde empieza la línea `n` (desde 0) de `text`; -1 si no existe.
  function lineStart(text, n) {
    let i = 0;
    for (; n > 0; n--) {
      i = text.indexOf('\n', i) + 1;
      if (i === 0) return -1;
    }
    return i;
  }

  // Pliega las líneas `first`…`last` (desde 0) del texto entero: esas dos quedan a la vista. Sin cambios
  // si no hay nada en medio, si alguna de las dos está oculta o si la primera ya está plegada.
  function fold(st, first, last) {
    if (last - first < 2) return st;
    const text = full(st), start = lineStart(text, last);
    if (start < 0) return st;
    const a = toVisible(st, text.indexOf('\n', lineStart(text, first))), next = toVisible(st, start);
    if (a === null || next === null || next - 1 <= a || st.folds.some((f) => f.at === a)) return st;
    return hide(st, a, next - 1);
  }

  // Vuelve a enseñar lo que oculta el pliegue de `at`, con los de dentro aún plegados.
  function unfoldAt(st, at) {
    const f = st.folds.find((x) => x.at === at);
    if (!f) return st;
    const len = f.inner.visible.length;
    return {
      visible: st.visible.slice(0, at) + f.inner.visible + st.visible.slice(at),
      folds: [
        ...st.folds.filter((x) => x.at < at),
        ...f.inner.folds.map((x) => ({ at: x.at + at, inner: x.inner })),
        ...st.folds.filter((x) => x.at > at).map((x) => ({ at: x.at + len, inner: x.inner })),
      ],
    };
  }
  const unfoldAll = (st) => (st.folds.length ? create(full(st)) : st);

  // Despliega lo que haga falta para que se vean estas posiciones del texto entero.
  function reveal(st, ...positions) {
    for (const pos of positions) {
      for (let hit = locate(st, pos); hit.fold >= 0; hit = locate(st, pos)) st = unfoldAt(st, st.folds[hit.fold].at);
    }
    return st;
  }

  // Los pliegues como tramos [inicio, fin) del texto entero, los de dentro antes que el suyo.
  function ranges(st, base = 0) {
    const out = [];
    let gone = base;
    for (const f of st.folds) {
      const start = f.at + gone, len = size(f.inner);
      out.push(...ranges(f.inner, start), [start, start + len]);
      gone += len;
    }
    return out;
  }
  // Lo contrario: `text` con esos tramos plegados. De una pasada: un archivo puede tener miles. Se olvidan
  // los que no caen entre dos saltos y los que se cruzan con otro.
  function fromRanges(text, list) {
    const good = (r) => Array.isArray(r) && r[0] >= 0 && r[0] < r[1] && text[r[0]] === '\n' && text[r[1]] === '\n';
    const all = (Array.isArray(list) ? list : []).filter(good).sort((p, q) => p[0] - q[0] || q[1] - p[1]);
    let k = 0;
    const build = (from, to, nested) => {
      const folds = [];
      let visible = '', at = from;
      while (k < all.length && all[k][0] < to) {
        const [a, b] = all[k++];
        if (b > to || a < at || (nested && a === from) || (folds.length && a === at)) continue;
        visible += text.slice(at, a);
        folds.push({ at: visible.length, inner: build(a, b, true) });
        at = b;
      }
      return { visible: visible + text.slice(at, to), folds };
    };
    return build(0, text.length, false);
  }

  // ---------- Ediciones ----------

  // El tramo que cambia de `before` a `after`: { from, to, text }. `caret`, si se sabe, es dónde acaba
  // lo escrito: entre caracteres iguales dice cuál es el nuevo. Lo que no cambia se salta por tramos:
  // comparar millones de caracteres uno a uno en cada tecla se nota.
  const SPAN = 4096;
  function diff(before, after, caret) {
    const known = caret !== undefined;
    const most = Math.min(before.length, after.length);
    const b = before.length, a = after.length;
    const head = (max) => {
      let n = 0;
      while (n + SPAN <= max && before.slice(n, n + SPAN) === after.slice(n, n + SPAN)) n += SPAN;
      while (n < max && before[n] === after[n]) n++;
      return n;
    };
    let p = known ? 0 : head(most), s = 0;
    const end = Math.min(most - p, known ? a - caret : most);
    while (s + SPAN <= end && before.slice(b - s - SPAN, b - s) === after.slice(a - s - SPAN, a - s)) s += SPAN;
    while (s < end && before[b - 1 - s] === after[a - 1 - s]) s++;
    if (known) p = head(most - s);
    return { from: p, to: before.length - s, text: after.slice(p, after.length - s) };
  }

  // Los pliegues que estropearía cambiar [from, to) de lo visible por `text`: los que pierden el salto
  // de su primera línea, o a los que se la parte justo por el final.
  function touches(st, from, to, text = '') {
    return st.folds.filter((f) => (from <= f.at && f.at < to) || (f.at === to && text.includes('\n'))).map((f) => f.at);
  }

  // Desde dónde cuenta borrar el carácter [from, to) de lo visible. Si es lo primero de la última línea de
  // un bloque plegado (su `}`), desde el salto de este: `touches` lo ve, y borrar solo lo despliega.
  function withClosing(st, from, to) {
    if (to - from !== 1 || from === 0 || /\s/.test(st.visible[from])) return from;
    const line = st.visible.lastIndexOf('\n', from - 1);
    const first = line >= 0 && !st.visible.slice(line + 1, from).trim();
    return first && st.folds.some((f) => f.at === line) ? line : from;
  }

  // `st` con todo lo que hace falta a la vista para cambiar [from, to) del texto entero por `text`.
  function opened(st, from, to, text = '') {
    st = reveal(st, from, to);
    for (let hit; (hit = touches(st, toVisible(st, from), toVisible(st, to), text)).length;) st = unfoldAt(st, hit[0]);
    return st;
  }

  // El estado tras una edición de lo visible. Si pese a todo desaparece el salto de un pliegue, lo oculto
  // queda detrás de lo escrito y se despliega todo; si se parte su primera línea, se despliega ese.
  // `composing`: a medio componer (IME) no se puede cambiar el cuadro, y desplegar queda para después.
  function edit(st, visible, caret, composing = false) {
    const d = diff(st.visible, visible, caret), end = d.from + d.text.length, shift = end - d.to;
    const cut = (f) => d.from <= f.at && f.at < d.to;
    const split = (f) => f.at === d.to && d.text.includes('\n');
    const place = (f) => (cut(f) ? end : f.at < d.from || (f.at === d.to && d.from > f.at) ? f.at : f.at + shift);
    const next = { visible, folds: st.folds.map((f) => ({ at: place(f), inner: f.inner })) };
    if (composing) return next;
    if (st.folds.some(cut)) return unfoldAll(next);
    return st.folds.some(split) ? unfoldAt(next, end) : next;
  }

  // El texto entero ha cambiado desde fuera: siguen plegados los bloques que el cambio no toca.
  function rebase(st, text) {
    if (!st.folds.length) return create(text);
    const before = full(st);
    if (before === text) return st;
    const d = diff(before, text), shift = d.text.length - (d.to - d.from);
    const list = [];
    for (const [a, b] of ranges(st)) {
      if (b < d.from) list.push([a, b]);
      else if (a >= d.to) list.push([a + shift, b + shift]);
    }
    return fromRanges(text, list);
  }

  // ---------- Qué se puede plegar ----------

  const BRACES = { css: 'css', js: 'js', json: 'js' };
  const TAGGED = new Set(['html', 'xml']);
  const canFold = (mode) => TAGGED.has(mode) || Object.prototype.hasOwnProperty.call(BRACES, mode);

  // Los bloques de tres líneas o más: { first, last, name } (líneas desde 0), por orden. Si dos empiezan
  // en la misma línea, el que acaba más tarde. `name` es la etiqueta, o vacío.
  const blocks = (text, mode) => ops.drain(blockSteps(text, mode));

  // Lo mismo por pasos, como `scanSteps` de codeops.js. Guarda la última lista: no se cambia.
  const STEP = 2000;
  let lastBlocks = null;
  function* blockSteps(text, mode) {
    if (!canFold(mode) || text.length > ops.PAIR_LIMIT) return [];
    // Antes que la lista guardada: quien pide los bloques busca después la pareja, en esta misma lectura.
    const read = TAGGED.has(mode) ? yield* ops.scanSteps(text) : null;
    if (lastBlocks && lastBlocks.mode === mode && lastBlocks.text === text) return lastBlocks.list;
    const found = [];
    let n = 0;
    if (read) {
      for (const el of read.elements) {
        if (++n % STEP === 0) yield;
        if (el.close) found.push([el.start, el.end - 1, el.open.name]);
      }
      for (const c of read.comments) if (c.closed) found.push([c.start, c.end - 1, '']);
    } else {
      const open = [], count = { '{': 0, '[': 0 };
      ops.walkCode(text, 0, text.length, BRACES[mode], (a, b, closed) => { if (closed) found.push([a, b - 1, '']); }, (i, c) => {
        if (c === '{' || c === '[') { open.push([c, i]); count[c]++; return; }
        if (c !== '}' && c !== ']') return;
        const want = c === '}' ? '{' : '[';
        if (!count[want]) return;
        let k = open.length - 1;
        while (open[k][0] !== want) k--;
        for (let j = k; j < open.length; j++) count[open[j][0]]--;
        found.push([open[k][1], i, '']);
        open.length = k;
      });
    }
    const starts = [0];
    for (let i = text.indexOf('\n'); i >= 0; i = text.indexOf('\n', i + 1)) {
      starts.push(i + 1);
      if (++n % STEP === 0) yield;
    }
    const lineOf = (pos) => {
      let lo = 0, hi = starts.length - 1;
      while (lo < hi) {
        const mid = (lo + hi + 1) >> 1;
        if (starts[mid] <= pos) lo = mid; else hi = mid - 1;
      }
      return lo;
    };
    const byLine = new Map();
    for (const [a, b, name] of found) {
      if (++n % STEP === 0) yield;
      const first = lineOf(a), last = lineOf(b), old = byLine.get(first);
      if (last - first >= 2 && (!old || old.last < last)) byLine.set(first, { first, last, name });
    }
    const list = [...byLine.values()].sort((x, y) => x.first - y.first);
    lastBlocks = { text, mode, list };
    return list;
  }

  // El bloque más pequeño que contiene la línea `line`.
  function blockAt(list, line) {
    let best = null;
    for (const b of list) if (b.first <= line && line <= b.last && (!best || b.last - b.first < best.last - best.first)) best = b;
    return best;
  }

  // «Plegar todo»: los bloques de fuera, sin contar la página misma.
  const PAGE = new Set(['html', 'head', 'body']);
  function foldAll(st, mode) {
    const text = full(st), list = ranges(st), taken = new Set(st.folds.map((f) => f.at));
    const starts = [0];
    for (let i = text.indexOf('\n'); i >= 0; i = text.indexOf('\n', i + 1)) starts.push(i + 1);
    let end = -1;
    for (const b of blocks(text, mode)) {
      if (PAGE.has(b.name) || b.first < end) continue;
      end = Math.max(end, b.last);
      const a = starts[b.first + 1] - 1, z = starts[b.last] - 1, at = toVisible(st, a);
      if (at !== null && !taken.has(at) && toVisible(st, z + 1) !== null) list.push([a, z]);
    }
    return list.length ? fromRanges(text, list) : st;
  }

  // ---------- Deshacer ----------
  // Los cambios del texto entero, uno por pulsación: { at, del, ins, before, after, time }, con la
  // selección de antes y de después. Al deshacer, lo tecleado seguido va junto.

  const MAX_STEPS = 5000, MAX_CHARS = 8000000;
  const history = () => ({ done: [], undone: [], chars: 0 });
  const weight = (s) => s.del.length + s.ins.length;

  function clear(h) { h.done = []; h.undone = []; h.chars = 0; }

  // `joined`: es la segunda mitad del cambio anterior (soltar lo que se acaba de arrastrar).
  function record(h, before, after, caret, selBefore, selAfter, now, joined = false) {
    if (before === after) return;
    const d = diff(before, after, caret);
    h.undone = [];
    h.done.push({ at: d.from, del: before.slice(d.from, d.to), ins: d.text, before: selBefore, after: selAfter, time: now, joined });
    h.chars += weight(h.done[h.done.length - 1]);
    while (h.done.length > MAX_STEPS || (h.chars > MAX_CHARS && h.done.length > 1)) h.chars -= weight(h.done.shift());
  }

  // Lo que se teclee desde ahora no va junto con lo de antes.
  function seal(h) {
    if (h.done.length) h.done[h.done.length - 1].sealed = true;
  }

  // ¿Sigue `b` a `a` como parte de lo mismo? Letra tras letra, o borrado tras borrado, sin pausa.
  function together(a, b) {
    if (b.joined) return true;
    if (a.sealed || b.time - a.time > 1000 || a.ins.includes('\n') || b.ins.includes('\n')) return false;
    if (a.ins.length === 1 && b.ins.length === 1 && !a.del && !b.del) return b.at === a.at + 1;
    return !a.ins && !b.ins && a.del.length === 1 && b.del.length === 1 && (b.at === a.at - 1 || b.at === a.at);
  }

  // Un paso atrás (o adelante) sobre `text`. null si no hay, o si el texto no es el que se apuntó:
  // entonces lo apuntado no vale y se olvida.
  function move(h, text, back) {
    const from = back ? h.done : h.undone, to = back ? h.undone : h.done;
    const s = from[from.length - 1];
    if (!s) return null;
    const [now, then] = back ? [s.ins, s.del] : [s.del, s.ins];
    if (text.slice(s.at, s.at + now.length) !== now) { clear(h); return null; }
    from.pop();
    to.push(s);
    return { text: text.slice(0, s.at) + then + text.slice(s.at + now.length), sel: back ? s.before : s.after, at: s.at, step: s };
  }
  function run(h, text, back) {
    let r = move(h, text, back);
    while (r) {
      const from = back ? h.done : h.undone, next = from[from.length - 1];
      if (!next || !(back ? together(next, r.step) : together(r.step, next))) break;
      const more = move(h, r.text, back);
      if (!more) break;
      r = more;
    }
    seal(h);
    return r && { text: r.text, sel: r.sel, at: r.at };
  }
  const undo = (h, text) => run(h, text, true);
  const redo = (h, text) => run(h, text, false);

  // El cuadro ha deshecho o rehecho por su cuenta, de `before` a `after`: se busca el mismo punto entre
  // lo apuntado. Si no está, false, y se apunta como un cambio más. Cada paso copia el texto: en un
  // archivo enorme se miran menos.
  const MAX_FOLLOW = 1500000000;
  function follow(h, before, after) {
    for (const back of [true, false]) {
      const list = back ? h.done : h.undone, most = Math.min(500, MAX_FOLLOW / (before.length || 1));
      let text = before, n = 0;
      for (let i = list.length - 1; i >= 0 && n < most; i--) {
        const s = list[i], [now, then] = back ? [s.ins, s.del] : [s.del, s.ins];
        if (text.slice(s.at, s.at + now.length) !== now) break;
        text = text.slice(0, s.at) + then + text.slice(s.at + now.length);
        n++;
        if (text !== after) continue;
        for (; n > 0; n--) (back ? h.undone : h.done).push(list.pop());
        return true;
      }
    }
    return false;
  }

  root.codeFold = {
    create, full, toFull, toVisible, nearest, opened, lineNumbers, fold, unfoldAt, unfoldAll, reveal, ranges, fromRanges,
    diff, touches, withClosing, edit, rebase, canFold, blocks, blockSteps, blockAt, foldAll, history, record, seal, undo, redo, follow, clear,
  };
  if (typeof module !== 'undefined') module.exports = root.codeFold;
})(typeof window !== 'undefined' ? window : globalThis);
