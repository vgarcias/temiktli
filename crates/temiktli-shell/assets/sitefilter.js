// Filtros de «Buscar en el sitio»: lo que el menú hace con los rangos que manda Rust. Lógica
// pura; los controles están en popup.html.
'use strict';
(function (root) {
  // FNV-1a de 32 bits sobre las unidades UTF-16, con «\r» como «\n» (`tagsearch::text_hash`).
  function hash(text) {
    let h = 0x811c9dc5;
    for (let i = 0; i < text.length; i++) {
      const u = text.charCodeAt(i);
      h = Math.imul(h ^ (u === 13 ? 10 : u), 0x01000193);
    }
    return h >>> 0;
  }

  // ¿Cabe [start, end) entero en uno de los rangos (en orden y sin solaparse)?
  function inside(ranges, start, end) {
    let lo = 0, hi = ranges.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (ranges[mid][0] <= start) lo = mid + 1; else hi = mid;
    }
    return lo > 0 && end <= ranges[lo - 1][1];
  }

  const matches = (find, text, re, ranges) =>
    find.findAll(text, re, Infinity).matches.filter((m) => inside(ranges, m.start, m.end));

  // `edits`: [inicio, fin, texto nuevo], en orden y sin solaparse.
  function apply(text, edits) {
    const out = [];
    let last = 0;
    for (const [start, end, repl] of edits) {
      out.push(text.slice(last, start), repl);
      last = end;
    }
    out.push(text.slice(last));
    return out.join('');
  }

  // Reemplaza solo las coincidencias de dentro de `ranges`. Devuelve { text, changes }.
  function replace(find, text, re, replacement, regexMode, ranges) {
    const changes = matches(find, text, re, ranges)
      .map((m) => [m.start, m.end, find.replacementAt(text, m.start, re, replacement, regexMode)]);
    return { text: apply(text, changes), changes };
  }

  const AROUND = 60, LONGEST = 200;
  const short = (s) => (s.length > LONGEST ? s.slice(0, LONGEST) + '…' : s);

  // El número de línea (desde 1) de posiciones que se piden en orden.
  function lineCounter(text) {
    let line = 1, at = 0;
    return (pos) => {
      for (let i = text.indexOf('\n', at); i >= 0 && i < pos; i = text.indexOf('\n', i + 1)) line++;
      at = pos;
      return line;
    };
  }

  // Filas de la vista previa de un reemplazo de texto: como mucho `max`.
  function lineRows(text, changes, max) {
    const lineOf = lineCounter(text);
    return changes.slice(0, max).map(([start, end, repl]) => {
      const lineStart = start === 0 ? 0 : text.lastIndexOf('\n', start - 1) + 1;
      let lineEnd = text.indexOf('\n', end);
      if (lineEnd < 0) lineEnd = text.length;
      const head = text.slice(Math.max(lineStart, start - AROUND), start).replace(/^\s+/, '');
      const tail = text.slice(end, Math.min(lineEnd, end + AROUND));
      return { line: lineOf(start), before: short(head + text.slice(start, end) + tail), after: short(head + repl + tail) };
    });
  }

  // Filas de la vista previa de un cambio de atributos: la etiqueta antes y después.
  function tagRows(text, hits, edits, max) {
    const lineOf = lineCounter(text);
    const rows = [];
    let next = 0;
    for (const [start, end] of hits) {
      if (rows.length >= max) break;
      while (next < edits.length && edits[next][0] < start) next++;
      const own = [];
      while (next < edits.length && edits[next][1] <= end && edits[next][0] < end) own.push(edits[next++]);
      if (!own.length) continue;
      const tag = text.slice(start, end);
      const after = apply(tag, own.map(([a, b, w]) => [a - start, b - start, w]));
      // En una etiqueta larga, lo que rodea al primer cambio.
      const from = Math.max(0, own[0][0] - start - AROUND);
      const cut = (s) => short((from ? '…' : '') + s.slice(from));
      rows.push({ line: lineOf(start), before: cut(tag), after: cut(after) });
    }
    return rows;
  }

  root.siteFilter = { hash, inside, matches, apply, replace, lineRows, tagRows };
  if (typeof module !== 'undefined') module.exports = root.siteFilter;
})(typeof window !== 'undefined' ? window : globalThis);
