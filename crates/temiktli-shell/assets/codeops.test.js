// Pruebas de los comandos de la vista de código. Ejecutar con:
//   node crates/temiktli-shell/assets/codeops.test.js
'use strict';
const assert = require('node:assert/strict');
const C = require('./codeops.js');

// Aplica un cambio (`Edit`) al texto, y lee lo que deja seleccionado una selección (`Sel`).
const apply = (t, e) => t.slice(0, e.start) + e.text + t.slice(e.end);
const picked = (t, s) => t.slice(s.selStart, s.selEnd);
const sel = (e) => [e.selStart, e.selEnd];

const T = 'uno\ndos\ntres';

// --- Líneas que toca una selección ---
assert.deepEqual(C.lineRange(T, 5, 5), { start: 4, end: 7 });
// Si la selección acaba justo al principio de una línea, esa línea no cuenta.
assert.deepEqual(C.lineRange(T, 0, 8), { start: 0, end: 7 });
assert.deepEqual(C.lineRange(T, 12, 12), { start: 8, end: 12 });

// --- Duplicar línea ---
{
  let e = C.duplicateLines(T, 5, 5);
  assert.equal(apply(T, e), 'uno\ndos\ndos\ntres');
  assert.deepEqual(sel(e), [9, 9], 'el cursor queda en la copia, en la misma columna');
  // La última línea, que no acaba en salto.
  e = C.duplicateLines(T, 12, 12);
  assert.equal(apply(T, e), 'uno\ndos\ntres\ntres');
  assert.deepEqual(sel(e), [17, 17]);
  // Dos líneas seleccionadas: la copia queda seleccionada igual.
  e = C.duplicateLines(T, 0, 8);
  assert.equal(apply(T, e), 'uno\ndos\nuno\ndos\ntres');
  assert.deepEqual(sel(e), [8, 16]);
}

// --- Mayúsculas y minúsculas ---
{
  let e = C.changeCase('hola mundo', 5, 10, true);
  assert.equal(apply('hola mundo', e), 'hola MUNDO');
  assert.deepEqual(sel(e), [5, 10]);
  // Sin selección: la palabra bajo el cursor (con letras de cualquier idioma).
  e = C.changeCase('año nuevo', 1, 1, true);
  assert.equal(apply('año nuevo', e), 'AÑO nuevo');
  assert.deepEqual(sel(e), [1, 1]);
  // El cursor justo al final de la palabra también la toca.
  assert.equal(apply('hola mundo', C.changeCase('hola mundo', 4, 4, true)), 'HOLA mundo');
  // El texto puede cambiar de largo: la selección lo sigue.
  e = C.changeCase('straße', 0, 6, true);
  assert.equal(apply('straße', e), 'STRASSE');
  assert.deepEqual(sel(e), [0, 7]);
  assert.equal(apply('<DIV>', C.changeCase('<DIV>', 1, 4, false)), '<div>');
  assert.equal(C.changeCase('a  b', 2, 2, true), null, 'sin palabra bajo el cursor');
  assert.equal(C.changeCase('HOLA', 0, 4, true), null, 'nada que cambiar');
}

// --- Ir a línea ---
assert.equal(C.lineCount('a\nb\n'), 3);
assert.equal(C.lineCount(''), 1);
assert.equal(C.gotoTarget(T, '2'), 4);
assert.equal(C.gotoTarget(T, '2:3'), 6);
assert.equal(C.gotoTarget(T, '99'), 8, 'más allá del final: la última línea');
assert.equal(C.gotoTarget(T, '0'), 0, 'antes del principio: la primera');
assert.equal(C.gotoTarget(T, '2:99'), 7, 'columna de más: el final de la línea');
assert.equal(C.gotoTarget(T, ' 3 '), 8);
assert.equal(C.gotoTarget(T, '2:0'), 4);
assert.equal(C.gotoTarget(T, 'abc'), null);
assert.equal(C.gotoTarget(T, ''), null);

console.log('codeops: ok');
