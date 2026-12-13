// El árbol DOM del panel: qué filas se ven y adónde lleva cada tecla. Lógica pura sobre el
// resumen del documento que manda Rust (`outline`); el dibujo, el menú y el arrastre están en
// panel.html.
//
// Un elemento del resumen es { id, depth, label, text, key, kids, can_delete, can_unwrap, can_wrap,
// can_duplicate }; las líneas de texto llevan `text: true`, id 0 y `key` vacía. Lo abierto o
// cerrado a mano (`manual`)
// es un Map de clave estructural ("0/1/2") a bool: sobrevive a una recarga, que cambia los ids.
'use strict';
(function (root) {
  // Los niveles 0, 1 y 2 empiezan abiertos.
  const OPEN_DEPTH = 3;

  const keyOf = (item) => item.key.join('/');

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

  root.domTree = { rows, keyOf, move };
  if (typeof module !== 'undefined') module.exports = root.domTree;
})(typeof window !== 'undefined' ? window : globalThis);
