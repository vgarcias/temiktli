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

  root.codeOps = { lineRange, duplicateLines, changeCase, lineCount, gotoTarget };
  if (typeof module !== 'undefined') module.exports = root.codeOps;
})(typeof window !== 'undefined' ? window : globalThis);
