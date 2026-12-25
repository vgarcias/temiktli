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
    const { from, oldTo, newTo } = changed(prev, next);
    const lines = next.slice(from, newTo);
    const splice = (list, middle) => list.slice(0, from).concat(middle, list.slice(oldTo));
    const inside = colored.open[Math.min(from, colored.open.length - 1)] || '';
    // Un comentario o una cadena abiertos no están en el contexto de un código largo.
    if (before && lines.length && (!inside || !/^<(script>|\?php )$/.test(before))) {
      const all = splitHtml(color(before + '\n' + lines.join('\n')));
      return { html: splice(colored.html, all.html.slice(-lines.length)), open: splice(colored.open, all.open.slice(-lines.length)) };
    }
    const close = '</span>'.repeat((inside.match(/<span/g) || []).length);
    const html = lines.map((l) => (inside ? inside + escapeHtml(l) + close : color(l)));
    return { html: splice(colored.html, html), open: splice(colored.open, html.map(() => inside)) };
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

  root.codeWin = { splitHtml, changed, context, patch, range, clip };
  if (typeof module !== 'undefined') module.exports = root.codeWin;
})(typeof window !== 'undefined' ? window : globalThis);
