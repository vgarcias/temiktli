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

// --- Lenguaje de un punto ---
const D = '<p>a</p>\n<style>\n.a { color: red; }\n</style>\n<script>\nlet a = 1;\n</script>\n<p>b</p>';
assert.equal(C.languageAt(D, D.indexOf('.a'), 'html'), 'css');
assert.equal(C.languageAt(D, D.indexOf('let'), 'html'), 'js');
assert.equal(C.languageAt(D, D.indexOf('<p>b'), 'html'), 'html');
assert.equal(C.languageAt(D, D.indexOf('<style>'), 'html'), 'html', 'la etiqueta <style> es HTML');
assert.equal(C.languageAt('a { }', 2, 'css'), 'css');

// --- Comentar y descomentar ---
{
  // HTML: sin selección, la línea del cursor; el cursor sigue sobre la misma letra.
  const U = '<ul>\n  <li>uno</li>\n</ul>';
  const at = U.indexOf('uno');
  let e = C.toggleComment(U, at, at, 'html');
  const done = apply(U, e);
  assert.equal(done, '<ul>\n  <!-- <li>uno</li> -->\n</ul>');
  assert.deepEqual(sel(e), [at + 5, at + 5]);
  // Repetido, la deja como estaba.
  e = C.toggleComment(done, at + 5, at + 5, 'html');
  assert.equal(apply(done, e), U);
  assert.deepEqual(sel(e), [at, at]);
  // También con el cursor en la sangría, antes del comentario.
  assert.equal(apply(done, C.toggleComment(done, 5, 5, 'html')), U);

  // Dos líneas (la selección acaba al principio de la tercera): un solo comentario.
  const P = '<p>a</p>\n<p>b</p>\n<p>c</p>';
  e = C.toggleComment(P, 0, 18, 'html');
  assert.equal(apply(P, e), '<!-- <p>a</p>\n<p>b</p> -->\n<p>c</p>');
  assert.deepEqual(sel(e), [0, 26], 'quedan seleccionadas las dos líneas enteras');
  const P2 = apply(P, e);
  e = C.toggleComment(P2, 0, 26, 'html');
  assert.equal(apply(P2, e), P);
  assert.deepEqual(sel(e), [0, 17]);

  // El cursor dentro de un comentario de varias líneas: se descomenta entero.
  const M = '<div>\n<!-- <p>a</p>\n<p>b</p> -->\n</div>';
  const inB = M.indexOf('b</p>');
  e = C.toggleComment(M, inB, inB, 'html');
  assert.equal(apply(M, e), '<div>\n<p>a</p>\n<p>b</p>\n</div>');
  assert.deepEqual(sel(e), [inB - 5, inB - 5]);

  // Un comentario no puede contener otro: no se cambia nada.
  const N = '<p>x</p>\n<!-- nota -->\n<p>y</p>';
  assert.deepEqual(C.toggleComment(N, 0, N.length, 'html'), { error: 'nested' });
  const L = '<p>x</p> <!-- n -->';
  assert.deepEqual(C.toggleComment(L, L.indexOf('x'), L.indexOf('x'), 'html'), { error: 'nested' });
  const inN = L.indexOf(' n ') + 1;
  assert.equal(apply(L, C.toggleComment(L, inN, inN, 'html')), '<p>x</p> n');
  // Unas líneas seleccionadas en medio de un comentario son un trozo de él.
  assert.deepEqual(C.toggleComment(M, M.indexOf('<p>a'), M.indexOf('</p>\n<p>b') + 4, 'html'), { error: 'nested' });
  // Un cierre de comentario suelto cortaría el comentario nuevo antes de tiempo.
  assert.deepEqual(C.toggleComment('a --> b', 0, 0, 'html'), { error: 'nested' });
  // El cursor en una línea en blanco de dentro de un comentario también lo descomenta.
  const B = '<!-- a\n\nb -->';
  assert.equal(apply(B, C.toggleComment(B, 7, 7, 'html')), 'a\n\nb');
  // Un comentario sin cerrar pierde solo su apertura.
  assert.equal(apply('<!-- sin fin', C.toggleComment('<!-- sin fin', 8, 8, 'html')), 'sin fin');

  // Una línea en blanco no hace nada.
  assert.equal(C.toggleComment('a\n\nb', 2, 2, 'html'), null);

  // CSS: en una hoja y dentro de <style>.
  const R = '.a { color: red; }';
  e = C.toggleComment(R, 3, 3, 'css');
  assert.equal(apply(R, e), '/* .a { color: red; } */');
  const R2 = apply(R, e);
  assert.equal(apply(R2, C.toggleComment(R2, 6, 6, 'css')), R);
  const inStyle = D.indexOf('.a');
  assert.equal(apply(D, C.toggleComment(D, inStyle, inStyle, 'html')), D.replace('.a { color: red; }', '/* .a { color: red; } */'));
  // Un «/*» dentro de una cadena no es un comentario.
  const Q = 'a::after { content: "/*"; }';
  assert.equal(apply(Q, C.toggleComment(Q, 0, 0, 'css')), '/* ' + Q + ' */');

  // JS dentro de <script>: `//` en cada línea no vacía, alineado a la sangría menor.
  const S = '<script>\n  let a = 1;\n\n    let b = 2;\n</script>';
  const from = S.indexOf('  let a'), to = S.indexOf('\n</script>');
  e = C.toggleComment(S, from, to, 'html');
  const S2 = apply(S, e);
  assert.equal(S2, '<script>\n  // let a = 1;\n\n  //   let b = 2;\n</script>');
  assert.equal(picked(S2, e), '  // let a = 1;\n\n  //   let b = 2;');
  e = C.toggleComment(S2, e.selStart, e.selEnd, 'html');
  assert.equal(apply(S2, e), S);
  // Si alguna línea no está comentada, se comentan todas.
  const X = '<script>\n  // a();\n  b();\n</script>';
  e = C.toggleComment(X, X.indexOf('  //'), X.indexOf('\n</script>'), 'html');
  assert.equal(apply(X, e), '<script>\n  // // a();\n  // b();\n</script>');
  // Sin selección, el cursor sigue sobre la misma letra.
  const J = '<script>\n  let a = 1;\n</script>';
  const onA = J.indexOf('a =');
  e = C.toggleComment(J, onA, onA, 'html');
  assert.equal(apply(J, e), '<script>\n  // let a = 1;\n</script>');
  assert.deepEqual(sel(e), [onA + 3, onA + 3]);
}

console.log('codeops: ok');
