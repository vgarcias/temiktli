// Pruebas del árbol DOM del panel. Ejecutar con:
//   node crates/temiktli-shell/assets/domtree.test.js
'use strict';
const assert = require('node:assert/strict');
const D = require('./domtree.js');

// Un resumen como el que manda Rust (`outline`): elementos con su clave estructural y líneas de
// texto (id 0, clave vacía) con la profundidad de sus hermanos.
const el = (id, depth, label, key, kids) => ({ id, depth, label, text: false, key: key.join('/'), kids, can_delete: depth > 1, can_unwrap: depth > 1, can_wrap: depth > 1, can_duplicate: depth > 1 });
const txt = (depth, label) => ({ id: 0, depth, label, text: true, key: '', kids: false, can_delete: false, can_unwrap: false, can_wrap: false, can_duplicate: false });
const OUTLINE = [
  el(1, 0, 'html', [0], true),
  el(2, 1, 'body', [0, 0], true),
  txt(2, 'intro'),
  el(3, 2, 'div', [0, 0, 0], true),
  el(4, 3, 'section', [0, 0, 0, 0], true),
  el(5, 4, 'p', [0, 0, 0, 0, 0], true),
  txt(5, 'hola'),
  el(6, 2, 'footer', [0, 0, 1], false),
];
const open = (rs) => rs.map((r) => (r.item.text ? '-' : r.open ? 'o' : 'c')).join('');
const visible = (rs) => rs.map((r) => (r.visible ? 1 : 0)).join('');

// --- Clave estructural ---
assert.equal(D.keyOf(OUTLINE[4]), '0/0/0/0');
assert.equal(D.keyOf(OUTLINE[2]), '');

// --- Lo que manda Rust: el tramo que cambia, y las claves se sacan de las profundidades ---
{
  const bare = OUTLINE.map(({ key, ...rest }) => rest);
  const copy = (list) => list.map((o) => ({ ...o }));
  const whole = D.edited([], { from: 0, tail: 0, shift: 0, items: copy(bare) });
  assert.deepEqual(whole, OUTLINE, 'entero, con las mismas claves');
  // Un `hr` delante de section: los ids de detrás se corren uno y sus claves cambian.
  const hr = { id: 4, depth: 3, label: 'hr' };
  const next = D.edited(whole, { from: 4, tail: 4, shift: 1, items: [hr] });
  assert.deepEqual(next.map((o) => o.id), [1, 2, 0, 3, 4, 5, 6, 0, 7]);
  assert.deepEqual(next.map(D.keyOf), ['0', '0/0', '', '0/0/0', '0/0/0/0', '0/0/0/1', '0/0/0/1/0', '', '0/0/1']);
  const back = D.edited(next, { from: 4, tail: 4, shift: -1, items: [] });
  assert.deepEqual(back, OUTLINE, 'y al quitarlo vuelve a ser el de antes');
}

// --- Solo se repintan las filas que cambian ---
{
  const list = (s) => [...s].map((sig) => ({ sig }));
  assert.deepEqual(D.changed(list('abcd'), list('abXcd')), { from: 2, oldTo: 2, newTo: 3 });
  assert.deepEqual(D.changed(list('abcd'), list('abcd')), { from: 4, oldTo: 4, newTo: 4 });
  assert.deepEqual(D.changed(list('aaa'), list('aa')), { from: 2, oldTo: 3, newTo: 2 });
  assert.deepEqual(D.changed(list(''), list('ab')), { from: 0, oldTo: 0, newTo: 2 });
}

// --- Abiertos por defecto los niveles 0–2 ---
{
  const rs = D.rows(OUTLINE, new Map(), null);
  assert.equal(rs.length, 8);
  assert.equal(rs[4].item, OUTLINE[4], 'cada fila lleva su elemento');
  assert.equal(open(rs), 'oo-occ-o', 'el nivel 3 (section) empieza cerrado');
  assert.equal(visible(rs), '11111001', 'lo que hay dentro de section no se ve');
}

// --- La selección abre a sus antepasados aunque se cerraran a mano ---
{
  const manual = new Map([['0/0', false], ['0/0/0/0', false]]);
  const rs = D.rows(OUTLINE, manual, '0/0/0/0/0');
  assert.equal(open(rs), 'oo-ooc-o', 'body y section se abren por el p seleccionado (nivel 4)');
  assert.equal(visible(rs), '11111101', 'el p se ve; su texto no (el p sigue cerrado)');
  assert.deepEqual(rs.map((r) => (r.forced ? 1 : 0)).join(''), '11011000', 'abiertos por la selección');
  // ArrowLeft sobre un antepasado de la selección no puede cerrarlo: sube a su padre.
  assert.deepEqual(D.move(rs, 4, 'ArrowLeft'), { index: 3, toggle: null, select: false });
  assert.deepEqual(D.move(rs, 1, 'ArrowLeft'), { index: 0, toggle: null, select: false });
  assert.deepEqual(D.move(rs, 0, 'ArrowLeft'), { index: 0, toggle: null, select: false }, 'html forzado: se queda');
}

// --- Lo cerrado a mano oculta a los descendientes ---
{
  const manual = new Map([['0/0', false]]);
  const rs = D.rows(OUTLINE, manual, null);
  assert.equal(open(rs).slice(0, 2), 'oc');
  assert.equal(visible(rs), '11000000', 'cerrado body, solo se ven html y body');
  // Abrir a mano lo que por defecto está cerrado.
  const rs2 = D.rows(OUTLINE, new Map([['0/0/0/0', true]]), null);
  assert.equal(visible(rs2), '11111101');
  // Tras una recarga los ids cambian, pero las claves no: lo manual se conserva.
  const reloaded = OUTLINE.map((o) => ({ ...o, id: o.text ? 0 : o.id + 100 }));
  const rs3 = D.rows(reloaded, manual, null);
  assert.equal(open(rs3), open(rs));
  assert.equal(visible(rs3), visible(rs));
}

// --- Teclado ---
{
  const rs = D.rows(OUTLINE, new Map(), null);
  const at = (index, toggle = null, select = false) => ({ index, toggle, select });
  // Arriba y abajo entre las visibles, saltándose las de texto.
  assert.deepEqual(D.move(rs, 1, 'ArrowDown'), at(3), 'salta la línea «intro»');
  assert.deepEqual(D.move(rs, 3, 'ArrowUp'), at(1));
  assert.deepEqual(D.move(rs, 4, 'ArrowDown'), at(7), 'lo de dentro de section cerrado no se ve');
  assert.deepEqual(D.move(rs, 0, 'ArrowUp'), at(0), 'en el borde se queda');
  assert.deepEqual(D.move(rs, 7, 'ArrowDown'), at(7));
  // Derecha: abre el cerrado; sobre uno abierto baja a su primer hijo.
  assert.deepEqual(D.move(rs, 4, 'ArrowRight'), at(4, 'open'));
  assert.deepEqual(D.move(rs, 3, 'ArrowRight'), at(4));
  assert.deepEqual(D.move(rs, 7, 'ArrowRight'), at(7), 'una hoja no se abre');
  // Izquierda: cierra el abierto; sobre una hoja (o uno cerrado) sube al padre.
  assert.deepEqual(D.move(rs, 3, 'ArrowLeft'), at(3, 'close'));
  assert.deepEqual(D.move(rs, 7, 'ArrowLeft'), at(1), 'footer sube a body');
  assert.deepEqual(D.move(rs, 4, 'ArrowLeft'), at(3), 'section cerrado sube a div');
  assert.deepEqual(D.move(rs, 0, 'ArrowLeft'), at(0, 'close'));
  // Intro selecciona.
  assert.deepEqual(D.move(rs, 3, 'Enter'), at(3, null, true));
  // Inicio y Fin: la primera y la última fila visible de elemento (no una línea de texto ni
  // algo dentro de una carpeta cerrada).
  assert.deepEqual(D.move(rs, 3, 'Home'), at(0));
  assert.deepEqual(D.move(rs, 0, 'Home'), at(0), 'ya en la primera');
  assert.deepEqual(D.move(rs, 1, 'End'), at(7), 'la última visible es footer, no lo de dentro de section');
  assert.deepEqual(D.move(rs, 7, 'End'), at(7));
  {
    const closed = D.rows(OUTLINE, new Map([['0/0', false]]), null);
    assert.deepEqual(D.move(closed, 0, 'End'), at(1), 'con body cerrado, la última visible es body');
  }
  // Otras teclas no son del árbol.
  assert.equal(D.move(rs, 3, 'a'), null);
}

console.log('domtree: ok');
