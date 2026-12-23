// Las cuentas de la ventana «Comparar» (sin DOM): qué filas se pintan, a cuál se salta y cuánto
// se desplaza. Una fila es `[tipo, izquierda, derecha]`, y cada lado `[línea, trozos, fin]`, con
// trozos `[0 igual | 1 cambiado | 2 recortado, texto]` (ver `compare.rs`).
(function () {
  'use strict';
  const TAB = 4;
  const CUT = 3;   // « ⋯ »

  const width = (column, seg) => {
    if (seg[0] === 2) return column + CUT;
    for (const c of seg[1]) column += c === '\t' ? TAB - (column % TAB) : 1;
    return column;
  };
  const columns = (segs) => segs.reduce(width, 0);

  // Columna en la que empieza el primer cambio, o -1.
  const markColumn = (segs) => {
    let column = 0;
    for (const seg of segs) {
      if (seg[0] === 1) return column;
      column = width(column, seg);
    }
    return -1;
  };

  const api = {
    columns,
    markColumn,
    visible(top, height, row, count, over) {
      const first = Math.min(count, Math.max(0, Math.floor(top / row) - over));
      return [first, Math.min(count, Math.ceil((top + height) / row) + over)];
    },
    step(total, current, dir) {
      if (!total) return -1;
      if (current < 0) return dir > 0 ? 0 : total - 1;
      return (current + dir + total) % total;
    },
    widest: (rows) => rows.reduce((max, r) => Math.max(max, columns(r[1][1]), columns(r[2][1])), 0),
    // Desplazamiento horizontal para ver el primer cambio de la fila en una columna de `cols`
    // caracteres de `ch` píxeles: nada si ya se ve desde el principio.
    scrollFor(row, cols, ch) {
      const marks = [row[1], row[2]].map((side) => markColumn(side[1])).filter((c) => c >= 0);
      const at = marks.length ? Math.min(...marks) : 0;
      return at < cols * 0.75 ? 0 : (at - Math.floor(cols / 4)) * ch;
    },
    groups(choices) {
      return ['given', 'tabs', 'disk', 'site']
        .map((g) => [g, choices.filter((c) => c[1] === g).map((c) => [c[0], c[2]])])
        .filter((g) => g[1].length);
    },
  };

  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  if (typeof window !== 'undefined') window.__diffview = api;
})();
