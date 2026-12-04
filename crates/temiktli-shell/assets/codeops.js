// Comandos de la vista de código: comentar, duplicar línea, mayúsculas, ir a línea, etiquetas y
// llaves. Lógica pura sobre (texto, selección); las teclas, la barra de «Ir a línea» y las
// marcas están en code.html.
//
// Un cambio (`Edit`) es { start, end, text, selStart, selEnd }: sustituir [start, end) del texto
// viejo por `text` y seleccionar [selStart, selEnd) en el nuevo. Una selección (`Sel`) es
// { selStart, selEnd }. `null` quiere decir que no hay nada que hacer.
'use strict';
(function (root) {
  // ---------- Líneas ----------

  // Las líneas que toca la selección [a, b): del principio de la primera al final de la última
  // (sin su salto). Si la selección acaba justo al principio de una línea, esa no cuenta.
  function lineRange(text, a, b) {
    const start = a === 0 ? 0 : text.lastIndexOf('\n', a - 1) + 1;
    let end = text.indexOf('\n', b > a && text[b - 1] === '\n' ? b - 1 : b);
    if (end < 0) end = text.length;
    return { start, end };
  }

  // Copia las líneas de la selección justo debajo; el cursor (o la selección) pasa a la copia.
  function duplicateLines(text, a, b) {
    const r = lineRange(text, a, b);
    const block = text.slice(r.start, r.end);
    const shift = block.length + 1;
    return { start: r.end, end: r.end, text: '\n' + block, selStart: a + shift, selEnd: b + shift };
  }

  // ---------- Mayúsculas y minúsculas ----------

  const WORD = /[\p{L}\p{N}_]/u;

  // Cambia lo seleccionado o, sin selección, la palabra que toca el cursor.
  function changeCase(text, a, b, upper) {
    let s = a, e = b;
    if (a === b) {
      while (s > 0 && WORD.test(text[s - 1])) s--;
      while (e < text.length && WORD.test(text[e])) e++;
    }
    const old = text.slice(s, e);
    const next = upper ? old.toUpperCase() : old.toLowerCase();
    if (next === old) return null;
    // El texto puede cambiar de largo («ß» pasa a «SS»): la selección lo sigue.
    const end = s + next.length;
    return a === b
      ? { start: s, end: e, text: next, selStart: Math.min(a, end), selEnd: Math.min(a, end) }
      : { start: s, end: e, text: next, selStart: s, selEnd: end };
  }

  // ---------- Ir a línea ----------

  function lineCount(text) {
    let n = 1;
    for (let i = text.indexOf('\n'); i >= 0; i = text.indexOf('\n', i + 1)) n++;
    return n;
  }

  // La posición de «línea» o «línea:columna» (las dos desde 1), sin salirse del texto: una línea
  // de más va a la última y una columna de más, al final de su línea. `null` si no es un número.
  function gotoTarget(text, input) {
    const m = /^\s*(\d+)\s*(?::\s*(\d+))?\s*$/.exec(input);
    if (!m) return null;
    const line = Math.min(Math.max(Number(m[1]), 1), lineCount(text));
    let start = 0;
    for (let i = 1; i < line; i++) start = text.indexOf('\n', start) + 1;
    let end = text.indexOf('\n', start);
    if (end < 0) end = text.length;
    const col = m[2] === undefined ? 1 : Math.max(Number(m[2]), 1);
    return Math.min(start + col - 1, end);
  }

  // ---------- Lenguaje de un punto ----------

  // Los signos del comentario HTML van partidos: este archivo se incrusta en una página, y
  // enteros cambiarían cómo lee el navegador el resto del bloque.
  const H_OPEN = '<!' + '--', H_CLOSE = '--' + '>';
  const PARTS = H_OPEN + '|<(style|script)(?=[\\s>/])';

  // El final (justo tras «>») de la etiqueta que empieza en `i`, sin contar los «>» de dentro de
  // un valor entre comillas; -1 si no se cierra.
  function tagEnd(text, i) {
    let quote = '';
    for (let k = i + 1; k < text.length; k++) {
      const c = text[k];
      if (quote) { if (c === quote) quote = ''; }
      else if (c === '"' || c === "'") quote = c;
      else if (c === '>') return k + 1;
    }
    return -1;
  }

  // Los comentarios de un HTML y sus tramos de CSS y de JS (lo de dentro de cada elemento style
  // y script). Un comentario o un tramo sin cerrar llega hasta el final.
  function htmlParts(text) {
    const comments = [], blocks = [];
    const re = new RegExp(PARTS, 'gi');
    for (let m = re.exec(text); m; m = re.exec(text)) {
      if (!m[1]) {
        const k = text.indexOf(H_CLOSE, m.index + H_OPEN.length);
        const end = k < 0 ? text.length : k + H_CLOSE.length;
        comments.push({ start: m.index, end, closed: k >= 0 });
        re.lastIndex = end;
        continue;
      }
      const start = tagEnd(text, m.index);
      if (start < 0) break;
      const name = m[1].toLowerCase();
      const shut = new RegExp('</' + name + '(?=[\\s>/])', 'gi');
      shut.lastIndex = start;
      const c = shut.exec(text);
      const end = c ? c.index : text.length;
      blocks.push({ lang: name === 'style' ? 'css' : 'js', start, end });
      re.lastIndex = end;
    }
    return { comments, blocks };
  }

  // El lenguaje del carácter que está en `pos`. `base` es el de la pestaña: 'html' o 'css'.
  function languageAt(text, pos, base) {
    if (base === 'css') return 'css';
    const block = htmlParts(text).blocks.find((b) => b.start <= pos && pos < b.end);
    return block ? block.lang : 'html';
  }

  // ---------- Comentar y descomentar ----------

  // Los comentarios «/* */» del CSS de [from, to), sin contar los signos de dentro de una cadena.
  function cssComments(text, from, to) {
    const out = [];
    let i = from;
    while (i < to) {
      const c = text[i];
      if (c === '"' || c === "'") {
        for (i++; i < to && text[i] !== c && text[i] !== '\n'; i++) if (text[i] === '\\') i++;
        i++;
      } else if (c === '/' && text[i + 1] === '*') {
        const k = text.indexOf('*/', i + 2);
        const closed = k >= 0 && k + 2 <= to;
        const end = closed ? k + 2 : to;
        out.push({ start: i, end, closed });
        i = end;
      } else i++;
    }
    return out;
  }

  // JS: «//» en cada línea no vacía, alineado a la sangría menor; si todas lo llevan ya, se quita.
  function toggleSlashes(text, a, b, lr) {
    const lines = text.slice(lr.start, lr.end).split('\n');
    const indent = (l) => l.length - l.trimStart().length;
    const full = lines.filter((l) => l.trim() !== '');
    const col = a - lr.start;
    let next, caret;
    if (full.every((l) => l.startsWith('//', indent(l)))) {
      // El cursor solo importa sin selección, y entonces hay una sola línea.
      const cut = (l) => (l[indent(l) + 2] === ' ' ? 3 : 2);
      next = lines.map((l) => (l.trim() === '' ? l : l.slice(0, indent(l)) + l.slice(indent(l) + cut(l))));
      const at = indent(lines[0]), n = cut(lines[0]);
      caret = col <= at ? col : Math.max(at, col - n);
    } else {
      const min = Math.min(...full.map(indent));
      next = lines.map((l) => (l.trim() === '' ? l : l.slice(0, min) + '// ' + l.slice(min)));
      caret = col >= min ? col + 3 : col;
    }
    const out = next.join('\n');
    return a === b
      ? { start: lr.start, end: lr.end, text: out, selStart: lr.start + caret, selEnd: lr.start + caret }
      : { start: lr.start, end: lr.end, text: out, selStart: lr.start, selEnd: lr.start + out.length };
  }

  // Comenta las líneas de la selección o, si ya son un comentario, lo quita. En HTML y en CSS es
  // un solo comentario, del primer carácter de la primera línea al último de la última; en JS,
  // «//» por línea. Sin selección y con el cursor en un comentario, quita ese comentario entero.
  // Un comentario no puede llevar otro dentro: en ese caso devuelve { error: 'nested' }.
  function toggleComment(text, a, b, base) {
    const lr = lineRange(text, a, b);
    let s = lr.start, e = lr.end;
    while (s < e && /\s/.test(text[s])) s++;
    while (e > s && /\s/.test(text[e - 1])) e--;
    const blank = s === e;
    if (blank && a !== b) return null;
    const probe = blank ? a : s;

    let lang = base, spans, open = '/*', close = '*/';
    if (base === 'css') spans = cssComments(text, 0, text.length);
    else {
      const parts = htmlParts(text);
      const block = parts.blocks.find((x) => x.start <= probe && probe < x.end);
      lang = block ? block.lang : 'html';
      if (lang === 'js') return blank ? null : toggleSlashes(text, a, b, lr);
      if (lang === 'css') spans = cssComments(text, block.start, block.end);
      else { spans = parts.comments; open = H_OPEN; close = H_CLOSE; }
    }

    const exact = blank ? undefined : spans.find((c) => c.start === s && c.end === e);
    const hit = exact || (a === b ? spans.find((c) => c.start <= a && a <= c.end) : undefined);
    if (hit) {
      // Quitar: los signos y, si lo hay, un espacio a cada lado de lo comentado.
      let from = hit.start + open.length, to = hit.closed ? hit.end - close.length : hit.end;
      if (from < to && text[from] === ' ') from++;
      if (to > from && text[to - 1] === ' ') to--;
      const lead = from - hit.start, gone = lead + (hit.end - to);
      const move = (p) => (p <= hit.start ? p : p < from ? hit.start : p <= to ? p - lead : to - lead + Math.max(0, p - hit.end));
      return {
        start: hit.start, end: hit.end, text: text.slice(from, to),
        selStart: a === b ? move(a) : lr.start, selEnd: a === b ? move(a) : lr.end - gone,
      };
    }
    if (blank) return null;
    if (spans.some((c) => c.start < e && c.end > s) || text.slice(s, e).includes(close)) return { error: 'nested' };
    // Poner: el cursor sigue sobre su letra o, si estaba al final de la línea, al final.
    const lead = open.length + 1, added = lead + close.length + 1;
    const move = (p) => (p < s ? p : p < e ? p + lead : p + added);
    return {
      start: s, end: e, text: open + ' ' + text.slice(s, e) + ' ' + close,
      selStart: a === b ? move(a) : lr.start, selEnd: a === b ? move(a) : lr.end + added,
    };
  }

  root.codeOps = { lineRange, duplicateLines, changeCase, lineCount, gotoTarget, languageAt, toggleComment };
  if (typeof module !== 'undefined') module.exports = root.codeOps;
})(typeof window !== 'undefined' ? window : globalThis);
