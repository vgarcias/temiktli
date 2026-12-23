// Pruebas de la ventana «Comparar». Ejecutar con: node crates/temiktli-shell/assets/diffview.test.js
'use strict';
const assert = require('node:assert/strict');
const V = require('./diffview.js');

// Solo se pintan las filas a la vista, con un margen.
assert.deepEqual(V.visible(0, 180, 18, 1000, 5), [0, 15]);
assert.deepEqual(V.visible(9000, 180, 18, 1000, 5), [495, 515]);
assert.deepEqual(V.visible(17999, 180, 18, 1000, 5), [994, 1000]);
assert.deepEqual(V.visible(0, 180, 18, 0, 5), [0, 0]);
assert.deepEqual(V.visible(99999, 180, 18, 3, 5), [3, 3]);   // el texto encogió bajo el desplazamiento

// Anterior y siguiente, dando la vuelta.
assert.equal(V.step(3, -1, 1), 0);
assert.equal(V.step(3, -1, -1), 2);
assert.equal(V.step(3, 2, 1), 0);
assert.equal(V.step(3, 0, -1), 2);
assert.equal(V.step(0, -1, 1), -1);

// Columnas (con tabuladores de 4) hasta el primer cambio y hasta el final de la línea.
const segs = [[0, '\tab'], [1, 'cd'], [0, 'e']];
assert.equal(V.markColumn(segs), 6);
assert.equal(V.markColumn([[0, 'abc']]), -1);
assert.equal(V.columns(segs), 9);
assert.equal(V.columns([[2, ''], [0, 'ab']]), 5);
assert.equal(V.widest([[0, [1, [[0, 'ab']], ''], [1, [[0, 'abcdef']], '']], [2, [2, [[0, 'a']], ''], [0, [], '']]]), 6);

// Cuánto desplazar en horizontal para que se vea el primer cambio.
assert.equal(V.scrollFor([0, [1, [[0, 'x'.repeat(10)], [1, 'y']], ''], [0, [], '']], 80, 8), 0);
assert.equal(V.scrollFor([0, [1, [[0, 'x'.repeat(500)], [1, 'y']], ''], [0, [], '']], 80, 8), (500 - 20) * 8);
assert.equal(V.scrollFor([0, [0, [], ''], [1, [[0, 'abc']], '']], 80, 8), 0);

// Los grupos de los desplegables, en orden y sin los vacíos.
assert.deepEqual(V.groups([['s:a', 'site', 'a'], ['t:1', 'tabs', 'b'], ['s:c', 'site', 'c']]),
  [['tabs', [['t:1', 'b']]], ['site', [['s:a', 'a'], ['s:c', 'c']]]]);

console.log('diffview.test.js: correcto');
