// Pintar solo las líneas que se ven de un archivo largo. Con miles de líneas, maquetar los colores del
// archivo entero en cada tecla dejaba el editor parado varios segundos. Lógica pura; quién pinta y
// cuándo está en code.html.
'use strict';
(function (root) {
  const escapeHtml = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

  // El HTML del coloreador, por líneas que se bastan solas: el <span> que sigue abierto al acabar una
  // se cierra y se vuelve a abrir en la siguiente. `open[i]`: lo que venía abierto al empezar la línea i.
  function splitHtml(html) {
    const out = [], open = [''], stack = [];
    const re = /<span\b[^>]*>|<\/span>|\n/g;
    let from = 0, m;
    while ((m = re.exec(html))) {
      if (m[0] === '\n') {
        const i = out.length;
        out.push(open[i] + html.slice(from, m.index) + '</span>'.repeat(stack.length));
        open.push(stack.join(''));
        from = m.index + 1;
      } else if (m[0] === '</span>') stack.pop();
      else stack.push(m[0]);
    }
    out.push(open[out.length] + html.slice(from) + '</span>'.repeat(stack.length));
    return { html: out, open };
  }

  // Lo que cambia entre dos listas de líneas: `a[from, oldTo)` pasa a ser `b[from, newTo)`.
  function changed(a, b) {
    const n = Math.min(a.length, b.length);
    let from = 0, tail = 0;
    while (from < n && a[from] === b[from]) from++;
    while (tail < n - from && a[a.length - 1 - tail] === b[b.length - 1 - tail]) tail++;
    return { from, oldTo: a.length - tail, newTo: b.length - tail };
  }

  // El final de un CSS largo, desde una regla: tras un `}` a principio de línea.
  const TAIL = 20000;
  function cssTail(css) {
    if (css.length <= TAIL) return css;
    const end = css.slice(-TAIL), i = end.search(/\n\}/);
    return i < 0 ? end : end.slice(i + 2);
  }

  // Lo que hay que leer delante de una línea para colorearla como en su sitio, según el texto anterior
  // (sin su último salto): el CSS desde su `<style>`, una etiqueta a medias… Vacío si se basta sola.
  // Es aproximado y barato: lo exacto lo pone la siguiente lectura completa.
  function context(before, mode) {
    if (mode === 'css') return cssTail(before);
    if (mode !== 'html' && mode !== 'xml' && mode !== 'php') return '';
    // De un código largo basta saber que lo es: su estado son comentarios y cadenas, y eso lo sabe `patch`.
    const code = (from, short) => (before.length - from <= TAIL ? before.slice(from) : short);
    const php = mode === 'php' ? before.lastIndexOf('<?') : -1;
    if (php >= 0 && php > before.lastIndexOf('?>')) return code(php, '<?php ');
    const asp = mode === 'html' ? before.lastIndexOf('<%') : -1;
    if (asp >= 0 && asp > before.lastIndexOf('%>')) return code(asp, '');
    const lower = before.toLowerCase();
    for (const tag of ['style', 'script']) {
      const open = lower.lastIndexOf('<' + tag);
      if (open < 0 || lower.indexOf('</' + tag, open) >= 0) continue;
      const body = lower.indexOf('>', open) + 1;
      if (body) return tag === 'style' ? '<style>' + cssTail(before.slice(body)) : code(open, '<script>');
    }
    const tag = before.lastIndexOf('<');
    return tag >= 0 && /^<[a-z]/i.test(before.slice(tag, tag + 2)) && before.indexOf('>', tag) < 0 ? before.slice(tag) : '';
  }

  // Los colores de `next` a partir de los de `prev`: solo se colorean las líneas cambiadas, detrás de su
  // contexto (`context`), si lo tienen, o cada una por su cuenta; dentro de un comentario o una cadena de
  // varias líneas, con su color. Es provisional: abrir o cerrar un comentario cambia también lo que
  // sigue, y eso lo pone la siguiente lectura completa.
  function patch(colored, prev, next, color, before = '') {
    const change = changed(prev, next), { from, oldTo, newTo } = change;
    const more = colored.start ? withChange(colored, change) : null;   // una página: queda por leer
    const lines = next.slice(from, newTo);
    const splice = (list, middle) => list.slice(0, from).concat(middle, list.slice(oldTo));
    const inside = colored.open[Math.min(from, colored.open.length - 1)] || '';
    // Un comentario o una cadena abiertos no están en el contexto de un código largo.
    if (before && lines.length && (!inside || !/^<(script>|\?php )$/.test(before))) {
      const all = splitHtml(color(before + '\n' + lines.join('\n')));
      return { html: splice(colored.html, all.html.slice(-lines.length)), open: splice(colored.open, all.open.slice(-lines.length)), ...more };
    }
    const close = '</span>'.repeat((inside.match(/<span/g) || []).length);
    const html = lines.map((l) => (inside ? inside + escapeHtml(l) + close : color(l)));
    return { html: splice(colored.html, html), open: splice(colored.open, html.map(() => inside)), ...more };
  }

  // ---------- Una página, por partes ----------
  // Sus colores llevan además, por línea, si se puede empezar a leer en ella (`start`: fuera de etiquetas,
  // comentarios y bloques), y los tramos de líneas por leer (`dirty`, [desde, hasta) por orden). Todo lo de
  // antes del primer tramo es exacto, y lo de fuera de ellos vale leyendo desde cualquiera de sus `start`.
  // `sure`: la línea en que se dejó una lectura a medias, donde se puede seguir. Un `html` null: sin leer.

  const fill = (n, v) => new Array(n).fill(v);
  const blank = (n) => ({ html: fill(n, null), open: fill(n, ''), start: fill(n, false), dirty: [[0, n]], sure: -1 });

  // Los tramos por leer tras un cambio de líneas (el de `changed`), que se añade a ellos.
  function withChange(colors, { from, oldTo, newTo }) {
    const n = colors.start.length + newTo - oldTo, by = newTo - oldTo;
    const list = colors.dirty.map(([a, b]) => [a <= from ? a : a < oldTo ? from : a + by, b <= from ? b : b < oldTo ? newTo : b + by]);
    // La línea que sigue a lo quitado también: lo que hay delante de ella ya no es lo mismo.
    list.push([from, Math.max(newTo, from + 1)]);
    const dirty = [];
    for (const [x, y] of list.sort((p, q) => p[0] - q[0])) {
      const a = Math.min(x, n - 1), b = Math.min(Math.max(y, a + 1), n), last = dirty[dirty.length - 1];
      if (last && a <= last[1]) last[1] = Math.max(last[1], b); else dirty.push([a, b]);
    }
    return {
      start: colors.start.slice(0, from).concat(fill(newTo - from, false), colors.start.slice(oldTo)),
      dirty, sure: from <= colors.sure ? -1 : colors.sure,   // también la suya: un cierre la hace empezar fuera
    };
  }

  // Los colores tras un cambio de líneas, con las nuevas sin leer.
  function replace(colors, change) {
    const { from, oldTo, newTo } = change;
    const splice = (list, v) => list.slice(0, from).concat(fill(newTo - from, v), list.slice(oldTo));
    return { html: splice(colors.html, null), open: splice(colors.open, ''), ...withChange(colors, change) };
  }

  // Lee lo pendiente de `text` (`at`: dónde empieza cada línea) hasta acabar o hasta que `late()`; cambia
  // `colors`. En cada tramo empieza en el `start` de antes y acaba en el primero de después que ya lo era:
  // desde ahí todo sigue igual. `read(text, from, stop)` es `highlightPage`. Devuelve las líneas tocadas.
  function recolor(colors, text, at, read, late) {
    const { html, open, start } = colors, count = at.length;
    let lo = count, hi = 0;
    do {
      if (!colors.dirty.length) break;
      const [a, first] = colors.dirty[0];
      let from = a;
      if (a > 0 && colors.sure !== a) { from = a - 1; while (from > 0 && !start[from]) from--; }
      let line = from, to = first, k = 1, met = false;
      const fresh = [];
      const got = read(text, at[from], (i) => {
        while (at[line] < i) line++;
        while (k < colors.dirty.length && colors.dirty[k][0] <= line) to = Math.max(to, colors.dirty[k++][1]);
        if (line >= to && start[line]) return (met = true);
        if (line > a && late()) return true;
        fresh.push(line);
        return false;
      });
      const all = got.end >= text.length, end = all ? count : line, part = splitHtml(got.html);
      for (let i = from; i < end; i++) { html[i] = part.html[i - from]; open[i] = part.open[i - from]; start[i] = false; }
      for (const i of fresh) start[i] = true;
      const rest = colors.dirty.slice(k);
      colors.dirty = all ? [] : met ? rest : [[end, Math.max(to, end + 1)], ...rest];
      colors.sure = all || met ? -1 : end;
      lo = Math.min(lo, from);
      hi = Math.max(hi, end);
    } while (!late());
    return { from: lo, to: hi };
  }

  // Las líneas que se ven con el desplazamiento `top` (`seenFirst`…`seenLast`) y las que se pintan, con
  // `margin` líneas más por cada lado. `tops`: la y de cada línea, si no miden todas lo mismo.
  function range({ top, height, lineH, count, margin, tops }) {
    const at = (y) => {
      if (!tops) return Math.floor(y / lineH);
      let a = 0, b = count - 1;
      while (a < b) { const mid = (a + b + 1) >> 1; if (tops[mid] <= y) a = mid; else b = mid - 1; }
      return a;
    };
    const fit = (i) => Math.max(0, Math.min(count - 1, i));
    const seenFirst = fit(at(top) - 1), seenLast = fit(at(top + height) + 1);
    return { first: fit(seenFirst - margin), last: fit(seenLast + margin), seenFirst, seenLast };
  }

  // Las marcas de [a, b), con posiciones desde `a`, y cuál de ellas es la `cur`.
  function clip(list, a, b, cur) {
    const marks = [];
    let now = -1;
    list.forEach((m, i) => {
      if (m.end <= a || m.start >= b) return;
      if (i === cur) now = marks.length;
      marks.push({ start: Math.max(m.start, a) - a, end: Math.min(m.end, b) - a });
    });
    return { marks, cur: now };
  }

  root.codeWin = { splitHtml, changed, context, patch, blank, replace, recolor, escapeHtml, range, clip };
  if (typeof module !== 'undefined') module.exports = root.codeWin;
})(typeof window !== 'undefined' ? window : globalThis);
