'use strict';
const test = require('node:test');
const assert = require('node:assert');
const find = require('./find.js');
const f = require('./sitefilter.js');

test('la huella es la misma que calcula Rust', () => {
  assert.strictEqual(f.hash(''), 0x811c9dc5);
  assert.strictEqual(f.hash('a'), 0xe40c292c);
  assert.strictEqual(f.hash('a\rb'), f.hash('a\nb'));
  assert.notStrictEqual(f.hash('ab'), f.hash('ba'));
});

test('solo cuentan las coincidencias enteras dentro de un rango', () => {
  const { re } = find.compile('ab', {});
  const text = 'ab ab ab';
  assert.deepStrictEqual(f.matches(find, text, re, [[0, 2], [4, 8]]).map((m) => m.start), [0, 6]);
  assert.deepStrictEqual(f.matches(find, text, re, []), []);
});

test('fuera de lo encontrado el texto queda idéntico, con grupos como sin filtro', () => {
  const { re } = find.compile('(x)(\\d)', { regex: true });
  const r = f.replace(find, 'x1 x2 x3', re, '$2$1', true, [[3, 5]]);
  assert.deepStrictEqual(r, { text: 'x1 2x x3', changes: [[3, 5, '2x']] });
  // En modo literal un «$1» es «$1».
  assert.strictEqual(f.replace(find, 'aa', find.compile('a', {}).re, '$1', false, [[1, 2]]).text, 'a$1');
});

test('aplica los cambios de las etiquetas, también los que solo insertan', () => {
  assert.strictEqual(f.apply('<p><p a>', [[2, 2, ' x="1"'], [5, 7, '']]), '<p x="1"><p>');
});

test('la vista previa enseña el antes y el después de cada línea o etiqueta', () => {
  assert.deepStrictEqual(f.lineRows('uno\n  dos tres\n', [[10, 14, 'X']], 9), [{ line: 2, before: 'dos tres', after: 'dos X' }]);
  assert.deepStrictEqual(f.tagRows('a\n<p a=1>', [[2, 9]], [[7, 8, '2']], 9), [{ line: 2, before: '<p a=1>', after: '<p a=2>' }]);
  // Una etiqueta sin cambios no sale, y hay un tope de filas.
  assert.deepStrictEqual(f.tagRows('<p><p>', [[0, 3], [3, 6]], [], 9), []);
  assert.strictEqual(f.lineRows('a'.repeat(99), Array.from({ length: 50 }, (_, i) => [i, i + 1, 'b']), 5).length, 5);
});
