// El árbol DOM del panel: qué filas se ven y adónde lleva cada tecla. Lógica pura sobre el
// resumen del documento que manda Rust (`outline`); el dibujo, el menú y el arrastre están en
// panel.html.
//
// Un elemento del resumen es { id, depth, label, text, kids, can_delete, can_unwrap, can_wrap,
// can_duplicate } (lo que falta es falso), más la `key` que le pone `edited`; las líneas de texto
// llevan `text: true`, id 0 y `key` vacía. Lo abierto o
// cerrado a mano (`manual`)
// es un Map de clave estructural ("0/1/2") a bool: sobrevive a una recarga, que cambia los ids.
'use strict';
(function (root) {
  // Los niveles 0, 1 y 2 empiezan abiertos.
  const OPEN_DEPTH = 3;

  const keyOf = (item) => item.key;

  // El resumen tras un envío de Rust, `{ from, tail, shift, items }`: `items` sustituye a todo menos
  // las `from` primeras líneas y las `tail` últimas, cuyos ids se corren `shift`. Pone a cada
  // elemento su clave estructural: la de su padre y su puesto entre sus hermanos elemento.
  function edited(outline, e) {
    const tail = e.tail ? outline.slice(outline.length - e.tail) : [];
    if (e.shift) for (const it of tail) if (!it.text) it.id += e.shift;
    const all = outline.slice(0, e.from).concat(e.items, tail);
    const keys = [], count = [];
    for (const it of all) {
      if (it.text) { it.key = ''; continue; }
      const d = it.depth;
      count.length = Math.min(count.length, d + 1);
      count[d] = count[d] === undefined ? 0 : count[d] + 1;
      it.key = keys[d] = d ? keys[d - 1] + '/' + count[d] : String(count[d]);
    }
    return all;
  }

  // Qué filas pintadas hay que cambiar para pasar de `old` a `now` (listas de { sig }): las de `old`
  // entre `from` y `oldTo` por las de `now` entre `from` y `newTo`.
  function changed(old, now) {
    let from = 0, oldTo = old.length, newTo = now.length;
    while (from < oldTo && from < newTo && old[from].sig === now[from].sig) from++;
    while (oldTo > from && newTo > from && old[oldTo - 1].sig === now[newTo - 1].sig) { oldTo--; newTo--; }
    return { from, oldTo, newTo };
  }

  // Las filas en el orden del resumen, cada una con si está abierta y si se ve. `selKey` es la
  // clave del elemento seleccionado (o null): sus antepasados se abren siempre, para que se vea,
  // y llevan `forced` (no se pueden cerrar mientras contengan la selección).
  function rows(outline, manual, selKey) {
    const out = [];
    const opened = []; // los antepasados elemento de la fila actual: [{ depth, open }]
    for (const item of outline) {
      while (opened.length && opened[opened.length - 1].depth >= item.depth) opened.pop();
      const visible = opened.every((a) => a.open);
      let open = false;
      let forced = false;
      if (!item.text) {
        const key = keyOf(item);
        forced = !!selKey && selKey.startsWith(key + '/');
        open = forced || (manual.has(key) ? manual.get(key) : item.depth < OPEN_DEPTH);
        opened.push({ depth: item.depth, open });
      }
      out.push({ item, open, visible, forced });
    }
    return out;
  }

  // La siguiente (o la anterior, `step` -1) fila visible de elemento a partir de `index`.
  function nextRow(rs, index, step) {
    for (let i = index + step; i >= 0 && i < rs.length; i += step) {
      if (rs[i].visible && !rs[i].item.text) return i;
    }
    return -1;
  }

  // Adónde lleva la tecla `keyName` desde la fila `index`: la fila que queda con el foco, si hay
  // que abrir o cerrar esa fila y si se selecciona. `null` si la tecla no es del árbol.
  function move(rs, index, keyName) {
    const row = rs[index];
    const stay = { index, toggle: null, select: false };
    const go = (i) => ({ index: i < 0 ? index : i, toggle: null, select: false });
    if (keyName === 'ArrowDown') return go(nextRow(rs, index, 1));
    if (keyName === 'ArrowUp') return go(nextRow(rs, index, -1));
    if (keyName === 'Home') return go(nextRow(rs, -1, 1));
    if (keyName === 'End') return go(nextRow(rs, rs.length, -1));
    if (keyName === 'Enter') return { index, toggle: null, select: true };
    if (keyName === 'ArrowRight') {
      if (!row.item.kids) return stay;
      if (!row.open) return { index, toggle: 'open', select: false };
      // El primer hijo elemento, si lo hay (puede tener solo texto).
      const i = nextRow(rs, index, 1);
      return i >= 0 && rs[i].item.depth > row.item.depth ? go(i) : stay;
    }
    if (keyName === 'ArrowLeft') {
      // Lo que contiene la selección no se cierra: se sube al padre, como desde una hoja.
      if (row.item.kids && row.open && !row.forced) return { index, toggle: 'close', select: false };
      for (let i = index - 1; i >= 0; i--) {
        if (!rs[i].item.text && rs[i].item.depth < row.item.depth) return go(i);
      }
      return stay;
    }
    return null;
  }

  root.domTree = { rows, keyOf, move, edited, changed };
  if (typeof module !== 'undefined') module.exports = root.domTree;
})(typeof window !== 'undefined' ? window : globalThis);
