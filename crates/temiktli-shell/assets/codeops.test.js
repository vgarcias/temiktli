// Pruebas de los comandos de la vista de código. Ejecutar con:
//   node crates/temiktli-shell/assets/codeops.test.js
'use strict';
const assert = require('node:assert/strict');
const C = require('./codeops.js');

// Aplica un cambio (`Edit`) al texto, y lee lo que deja seleccionado una selección (`Sel`).
const apply = (t, e) => t.slice(0, e.start) + e.text + t.slice(e.end);
const picked = (t, s) => t.slice(s.selStart, s.selEnd);
const sel = (e) => [e.selStart, e.selEnd];

// Los pares de llaves que se cierran solos.
assert.equal(C.pairFor('{'), '}');
assert.equal(C.pairFor('['), ']');
assert.equal(C.pairFor('('), ')');
assert.equal(C.pairFor('a'), null);
assert.equal(C.pairFor('}'), null);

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
// C# y VB son enteros de su lenguaje: sin etiquetas, ni un style o script dentro.
assert.equal(C.languageAt('<style>x</style>', 8, 'cs'), 'cs');
assert.equal(C.languageAt('<script>x</script>', 9, 'vb'), 'vb');

// C# y VB: comentar con «//» y con «'» por línea, y equilibrar llaves.
{
  const apply = (t, e) => t.slice(0, e.start) + e.text + t.slice(e.end);
  const cs = 'int a;\nint b;';
  const csOn = apply(cs, C.toggleComment(cs, 0, 13, 'cs'));
  assert.equal(csOn, '// int a;\n// int b;');
  assert.equal(apply(csOn, C.toggleComment(csOn, 0, csOn.length, 'cs')), cs);
  const vb = '  Dim a\n  Dim b';
  const vbOn = apply(vb, C.toggleComment(vb, 0, 15, 'vb'));
  assert.equal(vbOn, "  ' Dim a\n  ' Dim b");
  assert.equal(apply(vbOn, C.toggleComment(vbOn, 0, vbOn.length, 'vb')), vb);
  const src = 'class A { void F() { x(); } }';
  const inner = src.indexOf('x()');
  assert.deepEqual(C.balance(src, inner, inner, 'cs'), { selStart: src.indexOf('{ x') + 1, selEnd: src.indexOf('}', inner) });
  // Una llave en una cadena o en un comentario no cuenta: en C# («@"» sin escapes) y en VB («'»).
  const csq = 'a { b = @"}\\"; }';
  assert.deepEqual(C.balance(csq, 5, 5, 'cs'), { selStart: 3, selEnd: csq.length - 1 });
  const vbq = "( ' )\nx )";
  assert.deepEqual(C.balance(vbq, 1, 1, 'vb'), { selStart: 1, selEnd: 8 });
  assert.deepEqual(C.balance('f(a, "x)")', 3, 3, 'vb'), { selStart: 2, selEnd: 9 });
}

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

  // Con el cursor al final de una línea que tiene código y, detrás, un comentario, no se quita
  // ese comentario (cambiaría la página sin haberlo pedido): se avisa, como al seleccionarla.
  const TR = '  <li>uno</li> <!-- primero -->';
  assert.deepEqual(C.toggleComment(TR, TR.length, TR.length, 'html'), { error: 'nested' });
  assert.deepEqual(C.toggleComment(TR, TR.indexOf('<!--'), TR.indexOf('<!--'), 'html'), { error: 'nested' });
  // Pero si toda la línea del cursor es parte de un comentario, se quita desde cualquier punto
  // de ella: el final de la última línea, la sangría de la primera…
  const ML = '<div>\n  <!-- <p>a</p>\n  <p>b</p> -->\n</div>';
  const whole = '<div>\n  <p>a</p>\n  <p>b</p>\n</div>';
  assert.equal(apply(ML, C.toggleComment(ML, ML.indexOf(' -->') + 4, ML.indexOf(' -->') + 4, 'html')), whole);
  assert.equal(apply(ML, C.toggleComment(ML, ML.indexOf('  <!--'), ML.indexOf('  <!--'), 'html')), whole);
  assert.equal(apply(ML, C.toggleComment(ML, ML.indexOf('  <p>b'), ML.indexOf('  <p>b'), 'html')), whole);

  // Una selección que empieza dentro de un <style> o un <script> y acaba fuera (o al revés)
  // mezcla dos lenguajes: ningún comentario la cubre sin romper el documento.
  const MIX = '<style>\n.a { color: red; }\n</style>\n<p>x</p>';
  assert.deepEqual(C.toggleComment(MIX, MIX.indexOf('.a'), MIX.length, 'html'), { error: 'mixed' });
  assert.deepEqual(C.toggleComment(MIX, 0, MIX.indexOf('red'), 'html'), { error: 'mixed' });
  const MJS = '<p>x</p>\n<script>\nlet a = 1;\n</script>\n<p>y</p>';
  assert.deepEqual(C.toggleComment(MJS, MJS.indexOf('let'), MJS.length, 'html'), { error: 'mixed' });
  assert.equal(apply('.a{}</style>', C.toggleComment('.a{}</style>', 0, 0, 'html')), '<!-- .a{}</style> -->', 'sin <style> abierto no hay bloque');
  assert.deepEqual(C.toggleComment('<style>\n.a{}</style>', 9, 9, 'html'), { error: 'mixed' }, 'la línea acaba fuera del bloque');
  // El elemento entero, con sus etiquetas, sí se puede comentar: es HTML.
  assert.equal(apply(MIX, C.toggleComment(MIX, 0, MIX.indexOf('<p>'), 'html')), '<!-- <style>\n.a { color: red; }\n</style> -->\n<p>x</p>');
  assert.equal(apply('<style>.a{}</style>', C.toggleComment('<style>.a{}</style>', 3, 3, 'html')), '<!-- <style>.a{}</style> -->');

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

// --- Lector de etiquetas ---
const H = '<div class="a">\n  <p>uno <b>dos</b></p>\n  <img src="x>y.png">\n  <p>tres\n</div>';
// El tramo de `word` dentro de la primera aparición de `needle`.
const span = (text, needle, word) => {
  const i = text.indexOf(needle) + needle.indexOf(word);
  return { start: i, end: i + word.length };
};
{
  const brief = (text) => C.scanTags(text).map((t) => t.kind + ' ' + t.name);
  assert.deepEqual(brief(H), ['open div', 'open p', 'open b', 'close b', 'close p', 'void img', 'open p', 'close div']);
  // Un «>» dentro de un valor entre comillas no acaba la etiqueta.
  const img = C.scanTags(H)[5];
  assert.equal(H.slice(img.start, img.end), '<img src="x>y.png">');
  assert.equal(H.slice(img.nameStart, img.nameEnd), 'img');
  const shut = C.scanTags(H)[3];
  assert.equal(H.slice(shut.start, shut.end), '</b>');
  assert.equal(H.slice(shut.nameStart, shut.nameEnd), 'b');
  // Ni los comentarios ni lo de dentro de un script son etiquetas.
  assert.deepEqual(brief('<!-- <div> -->\n<script>if (a<b) {}</script>\n<span>x</span>'),
    ['open script', 'close script', 'open span', 'close span']);
  assert.deepEqual(brief('<style>a > b { }</style><i>x</i>'), ['open style', 'close style', 'open i', 'close i']);
  // DOCTYPE, mayúsculas, etiquetas que se cierran solas y un «<» suelto en el texto.
  assert.deepEqual(brief('<!DOCTYPE html>\n<HTML lang="en">1 < 2<br/><path d="M0 0" /></HTML>'),
    ['open html', 'void br', 'void path', 'close html']);
}

// --- Etiqueta pareja ---
{
  assert.deepEqual(C.matchingTag(H, 1), [{ start: 1, end: 4 }, span(H, '</div>', 'div')]);
  assert.deepEqual(C.matchingTag(H, 4), [{ start: 1, end: 4 }, span(H, '</div>', 'div')], 'al final del nombre');
  // Desde el cierre: primero el del cursor, después su apertura.
  assert.deepEqual(C.matchingTag(H, H.indexOf('</b>') + 2), [span(H, '</b>', 'b'), span(H, '<b>', 'b')]);
  assert.equal(C.matchingTag(H, H.indexOf('img') + 1), null, 'una etiqueta vacía no tiene pareja');
  assert.equal(C.matchingTag(H, H.lastIndexOf('<p>') + 1), null, 'una etiqueta sin cerrar tampoco');
  assert.equal(C.matchingTag(H, H.indexOf('uno') + 1), null, 'en el texto');
  assert.equal(C.matchingTag(H, H.indexOf('class') + 2), null, 'en un atributo');
  assert.deepEqual(C.matchingTag('<DIV></div>', 2), [{ start: 1, end: 4 }, { start: 7, end: 10 }]);
  // Un cierre se lleva la apertura más cercana con su nombre; las de en medio quedan sin pareja.
  const UL = '<ul><li>a<li>b</ul>';
  assert.deepEqual(C.matchingTag(UL, 2), [{ start: 1, end: 3 }, span(UL, '</ul>', 'ul')]);
  assert.equal(C.matchingTag(UL, UL.indexOf('li')), null);
  assert.equal(C.matchingTag(UL, UL.lastIndexOf('li') + 1), null);
  // Una página de más de 3 millones de caracteres también; una de más de 20, no.
  assert.equal(C.PAIR_LIMIT, 20000000);
  assert.notEqual(C.matchingTag('<p>x</p>'.padEnd(3000001), 1), null);
  assert.notEqual(C.matchingTag('<p>x</p>'.padEnd(C.PAIR_LIMIT), 1), null);
  assert.equal(C.matchingTag('<p>x</p>'.padEnd(C.PAIR_LIMIT + 1), 1), null);
  // Muchos cierres sin apertura no obligan a recorrer cada vez todo lo abierto.
  const loose = '<p>x\n</span>\n'.repeat(40000), before = Date.now();
  assert.equal(C.elements(loose).length, 40000);
  assert.ok(Date.now() - before < 800, `${Date.now() - before} ms`);
  // El mismo texto no se vuelve a leer: el plegado y la pareja lo piden uno detrás de otro.
  assert.equal(C.scan(loose), C.scan(loose.slice(0, 9) + loose.slice(9)));
  assert.equal(C.elements(loose), C.elements(loose));
  assert.notEqual(C.elements(loose), C.elements(H));
  // En un archivo grande se espera más a que pare de escribir.
  assert.deepEqual([C.settle(1000000, 150), C.settle(1000001, 150)], [150, 600]);
}

// --- El lector por pasos da lo mismo que el de antes ---
{
  const old = require('./testing/lector-antes.js');
  const { rnd, text } = old.random(20261228);
  const drain = (steps) => { let r, n = 0; do { r = steps.next(); n++; } while (!r.done); return [r.value, n]; };
  let whole = 0;
  for (let i = 0; i < 3000; i++) {
    const a = text(60), b = text(60), want = old.readTags(a);
    const same = (found, why) => assert.deepEqual({ tags: found.tags, comments: found.comments, blocks: found.blocks }, want, `${why}: ${JSON.stringify(a)}`);
    if (want.tags.length > 5) whole++;
    // Con otra lectura a medias, de otro texto, que se deja o se sigue.
    const steps = C.scanSteps(a), other = C.scanSteps(b);
    let r = steps.next();
    other.next();
    if (rnd(2)) C.scan(b);
    while (!r.done) { r = steps.next(); other.next(); }
    same(r.value, 'por pasos');
    assert.deepEqual(r.value.elements, old.pairUp(want.tags));
    same(C.scan(a), 'de una vez');
    assert.deepEqual(C.elements(a), old.pairUp(want.tags));
  }
  assert.ok(whole > 1000, `${whole}`);
  // Una lectura larga para muchas veces, y lo leído queda para quien lo pida después.
  const big = '<ul>\n' + '<li>a <b>b</b></li>\n'.repeat(20000) + '</ul>';
  const [found, stops] = drain(C.scanSteps(big));
  assert.ok(stops > 100, `${stops}`);
  assert.equal(C.scan(big), found);
  assert.equal(C.elements(big), found.elements);
  assert.equal(found.elements.length, 40001);
}

// --- Seleccionar etiqueta padre e hija ---
{
  const P1 = '<p>uno <b>dos</b></p>';
  const inDos = H.indexOf('dos') + 1;
  let s = C.selectParent(H, inDos, inDos);
  assert.equal(picked(H, s), '<b>dos</b>');
  s = C.selectParent(H, s.selStart, s.selEnd);
  assert.equal(picked(H, s), P1);
  s = C.selectParent(H, s.selStart, s.selEnd);
  assert.deepEqual(s, { selStart: 0, selEnd: H.length });
  assert.equal(C.selectParent(H, 0, H.length), null, 'no hay nada por encima');
  // El cursor dentro de una etiqueta de apertura o de cierre: su elemento.
  assert.equal(picked(H, C.selectParent(H, H.indexOf('<p>') + 1, H.indexOf('<p>') + 1)), P1);
  assert.equal(picked(H, C.selectParent(H, H.indexOf('</p>') + 2, H.indexOf('</p>') + 2)), P1);
  // El cursor entre dos etiquetas es del elemento que las contiene.
  assert.equal(picked(H, C.selectParent(H, H.indexOf('<b>'), H.indexOf('<b>'))), P1);
  assert.equal(picked(H, C.selectParent(H, H.indexOf('</p>'), H.indexOf('</p>'))), P1);
  // Unas letras seleccionadas: el elemento que las contiene.
  assert.equal(picked(H, C.selectParent(H, inDos, inDos + 1)), '<b>dos</b>');
  // Un <p> sin cerrar ocupa solo su etiqueta: su texto es del <div>.
  const inTres = H.indexOf('tres') + 1;
  assert.deepEqual(C.selectParent(H, inTres, inTres), { selStart: 0, selEnd: H.length });

  s = C.selectChild(H, 0, H.length);
  assert.equal(picked(H, s), P1);
  s = C.selectChild(H, s.selStart, s.selEnd);
  assert.equal(picked(H, s), '<b>dos</b>');
  assert.equal(C.selectChild(H, s.selStart, s.selEnd), null, 'no hay nada dentro');
  // Sin selección: la primera hija del elemento que rodea al cursor.
  const inUno = H.indexOf('uno') + 1;
  assert.equal(picked(H, C.selectChild(H, inUno, inUno)), '<b>dos</b>');
  assert.equal(picked(H, C.selectChild(H, inTres, inTres)), P1);
  assert.equal(C.selectChild('x <b>y</b>', 0, 0), null, 'el cursor no está en ningún elemento');
  // Con texto suelto seleccionado: el primer elemento que cabe entero.
  assert.equal(picked('x <b>y</b> z', C.selectChild('x <b>y</b> z', 0, 12)), '<b>y</b>');
}

// --- HTML a medio escribir: ni excepciones ni resultados raros ---
for (const x of ['<div', '<div class="a', '<!-- sin fin', '</p>', '<', '<<>>', '<script>sin fin', '<p', '</', '<p>a</']) {
  assert.ok(Array.isArray(C.scanTags(x)), x);
  assert.equal(C.matchingTag(x, 1), null, x);
  assert.equal(C.selectParent(x, 0, 0), null, x);
  assert.equal(C.selectChild(x, 0, 0), null, x);
  for (let p = 0; p <= x.length; p++) {
    C.matchingTag(x, p); C.selectParent(x, p, p); C.selectChild(x, p, p);
    C.languageAt(x, p, 'html'); C.toggleComment(x, p, p, 'html');
  }
}

// --- Equilibrar llaves ---
{
  // Cada pulsación crece un paso: lo de dentro, el par con sus signos, el par siguiente…
  const CSS = '.a { color: rgb(1, 2, 3); }\n.b { margin: 0; }';
  const on2 = CSS.indexOf('2');
  let s = C.balance(CSS, on2, on2, 'css');
  assert.equal(picked(CSS, s), '1, 2, 3');
  s = C.balance(CSS, s.selStart, s.selEnd, 'css');
  assert.equal(picked(CSS, s), '(1, 2, 3)');
  s = C.balance(CSS, s.selStart, s.selEnd, 'css');
  assert.equal(picked(CSS, s), ' color: rgb(1, 2, 3); ');
  s = C.balance(CSS, s.selStart, s.selEnd, 'css');
  assert.equal(picked(CSS, s), '{ color: rgb(1, 2, 3); }');
  assert.equal(C.balance(CSS, s.selStart, s.selEnd, 'css'), null, 'no hay nada por fuera');
  // Entre dos reglas no hay par que rodee al cursor, tampoco justo detrás de una llave.
  assert.equal(C.balance(CSS, CSS.indexOf('.b'), CSS.indexOf('.b'), 'css'), null);
  assert.equal(C.balance(CSS, CSS.indexOf('\n'), CSS.indexOf('\n'), 'css'), null);
  // Pegado por dentro a cualquiera de los dos signos, sí.
  assert.equal(picked(CSS, C.balance(CSS, CSS.indexOf('(') + 1, CSS.indexOf('(') + 1, 'css')), '1, 2, 3');
  assert.equal(picked(CSS, C.balance(CSS, CSS.indexOf(')'), CSS.indexOf(')'), 'css')), '1, 2, 3');
  // Unas letras seleccionadas: lo de dentro del par que las contiene.
  assert.equal(picked(CSS, C.balance(CSS, on2, on2 + 1, 'css')), '1, 2, 3');
  // Un par vacío: se selecciona con sus signos.
  assert.equal(picked('f() g', C.balance('f() g', 2, 2, 'css')), '()');

  // Los signos de dentro de una cadena o de un comentario no cuentan.
  const Q = '.a { content: "}"; /* } */ color: red; }';
  const inRed = Q.indexOf('red') + 1;
  assert.deepEqual(C.balance(Q, inRed, inRed, 'css'), { selStart: Q.indexOf('{') + 1, selEnd: Q.lastIndexOf('}') });
  // En CSS «//» no es un comentario.
  const U = 'a { background: url(//x/y.png); color: red; }';
  assert.equal(picked(U, C.balance(U, U.indexOf('red'), U.indexOf('red'), 'css')), ' background: url(//x/y.png); color: red; ');

  // JS dentro del HTML: cadenas, plantillas y comentarios de línea.
  const J = '<script>\nfunction f(a) { return [a, "]"]; }\n</script>';
  const inArr = J.indexOf('[a') + 1;
  assert.equal(picked(J, C.balance(J, inArr, inArr, 'html')), 'a, "]"');
  const K = '<script>\nif (x) { // }\n  y();\n}\n</script>';
  assert.equal(picked(K, C.balance(K, K.indexOf('y('), K.indexOf('y('), 'html')), ' // }\n  y();\n');
  const TPL = '<script>\nf(`)${a}`, b);\n</script>';
  assert.equal(picked(TPL, C.balance(TPL, TPL.indexOf(', b') + 2, TPL.indexOf(', b') + 2, 'html')), '`)${a}`, b');

  // Solo se busca en el bloque del cursor: una llave del HTML no cierra la del CSS.
  const OUT = '<style>\n.a { color: red;\n</style>\n<p>}</p>';
  assert.equal(C.balance(OUT, OUT.indexOf('red'), OUT.indexOf('red'), 'html'), null);
  const IN = '<style>\n.a { color: red; }\n</style>';
  assert.equal(picked(IN, C.balance(IN, IN.indexOf('red'), IN.indexOf('red'), 'html')), ' color: red; ');

  // Sin cierre no hay par; un cierre de otro tipo se pasa por alto.
  assert.equal(C.balance('a } b { c', 8, 8, 'css'), null);
  assert.equal(picked('f(a] b)', C.balance('f(a] b)', 5, 5, 'css')), 'a] b');

  // En el HTML no hay cadenas ni comentarios que saltar: un apóstrofo es una letra más.
  const T = '<p>{nombre}</p>';
  assert.equal(picked(T, C.balance(T, T.indexOf('nombre') + 2, T.indexOf('nombre') + 2, 'html')), 'nombre');
  const A = "<p>don't (ver http://x) y'a</p>";
  assert.equal(picked(A, C.balance(A, A.indexOf('ver'), A.indexOf('ver'), 'html')), 'ver http://x');
}

// --- Otros lenguajes: la pestaña dice el suyo ('js', 'json', 'xml', 'text') ---
{
  // JS: «//» en cada línea, y de vuelta.
  const J = 'let a = 1;\nlet b = 2;';
  let e = C.toggleComment(J, 0, 21, 'js');
  const done = apply(J, e);
  assert.equal(done, '// let a = 1;\n// let b = 2;');
  assert.equal(apply(done, C.toggleComment(done, 0, done.length, 'js')), J);
  // Sin selección, la línea del cursor.
  assert.equal(apply(J, C.toggleComment(J, 14, 14, 'js')), 'let a = 1;\n// let b = 2;');
  assert.equal(C.toggleComment('a;\n\nb;', 3, 3, 'js'), null, 'en una línea en blanco no hay nada que comentar');
  // Lo que en un HTML serían etiquetas, en un .js es JavaScript: ni bloques ni comentarios de otro lenguaje.
  const JH = 'const a = "<style>";\nlet b;\nconst c = "</style>";';
  const inB = JH.indexOf('let b');
  assert.equal(apply(JH, C.toggleComment(JH, inB, inB, 'js')), 'const a = "<style>";\n// let b;\nconst c = "</style>";');
  assert.equal(apply(JH, C.toggleComment(JH, 0, JH.length, 'js')), '// const a = "<style>";\n// let b;\n// const c = "</style>";');

  // Sin comentarios: se avisa y no se toca (un PHP nunca recibe un comentario de HTML).
  assert.deepEqual(C.toggleComment('{"a": 1}', 2, 2, 'json'), { error: 'unsupported' });
  assert.deepEqual(C.toggleComment('hola', 1, 1, 'text'), { error: 'unsupported' });
  assert.deepEqual(C.toggleComment('<?php echo 1; ?>', 3, 3, 'text'), { error: 'unsupported' });
  assert.deepEqual(C.toggleComment('<?php echo 1; ?>', 3, 3, 'php'), { error: 'unsupported' });
  assert.deepEqual(C.toggleComment('<p>a</p>\n<p>b</p>', 0, 17, 'text'), { error: 'unsupported' });
  assert.deepEqual(C.toggleComment('a\n\nb', 2, 2, 'json'), { error: 'unsupported' }, 'también en una línea en blanco');
  // Un lenguaje que no se conoce es texto plano, nunca HTML.
  assert.deepEqual(C.toggleComment('<p>a</p>', 1, 1, 'otro'), { error: 'unsupported' });
  assert.deepEqual(C.toggleComment('<p>a</p>', 1, 1, undefined), { error: 'unsupported' });

  // XML (y SVG): como el HTML, con su CSS dentro de style.
  const X = '<svg>\n  <path d="M0 0"/>\n</svg>';
  const inPath = X.indexOf('path');
  assert.equal(apply(X, C.toggleComment(X, inPath, inPath, 'xml')), '<svg>\n  <!-- <path d="M0 0"/> -->\n</svg>');
  const XS = '<svg>\n<style>\n.a { fill: red; }\n</style>\n</svg>';
  const inA = XS.indexOf('.a');
  assert.equal(apply(XS, C.toggleComment(XS, inA, inA, 'xml')), '<svg>\n<style>\n/* .a { fill: red; } */\n</style>\n</svg>');

  // El lenguaje de un punto: sin etiquetas es el de la pestaña.
  assert.equal(C.languageAt('{}', 1, 'json'), 'json');
  assert.equal(C.languageAt('x', 0, 'text'), 'text');
  assert.equal(C.languageAt('a', 0, 'js'), 'js');
  assert.equal(C.languageAt('<style>a{}</style>', 8, 'js'), 'js', 'en un .js no hay bloques de CSS');
  assert.equal(C.languageAt('<style>a{}</style>', 8, 'text'), 'text');
  assert.equal(C.languageAt('x', 0, 'otro'), 'text', 'un lenguaje que no se conoce es texto');
  assert.equal(C.languageAt(XS, inA, 'xml'), 'css');
  assert.equal(C.languageAt(X, inPath, 'xml'), 'xml');

  // Equilibrar en JS: las cadenas y los comentarios no cuentan.
  const F = 'function f(a) { return [a, "]"]; } // }';
  const inArr = F.indexOf('[a') + 1;
  assert.equal(picked(F, C.balance(F, inArr, inArr, 'js')), 'a, "]"');
  const inRet = F.indexOf('return');
  assert.equal(picked(F, C.balance(F, inRet, inRet, 'js')), ' return [a, "]"]; ');
  // …y lo que parece una etiqueta no parte el archivo en bloques.
  const FS = 'f("<script>", [1, "</script>"]);';
  assert.equal(picked(FS, C.balance(FS, FS.indexOf('1'), FS.indexOf('1'), 'js')), '1, "</script>"');
  // En JSON: hacia fuera, par a par.
  const N = '{"a": [1, "}"], "b": 2}';
  let s = C.balance(N, N.indexOf('1'), N.indexOf('1'), 'json');
  assert.equal(picked(N, s), '1, "}"');
  s = C.balance(N, s.selStart, s.selEnd, 'json');
  assert.equal(picked(N, s), '[1, "}"]');
  s = C.balance(N, s.selStart, s.selEnd, 'json');
  assert.equal(picked(N, s), '"a": [1, "}"], "b": 2');
  // En texto plano todos los signos cuentan: ni las comillas ni un script esconden nada.
  const P = '(a "b) c" d)';
  assert.equal(picked(P, C.balance(P, 1, 1, 'text')), 'a "b');
  const S = '<script>f(a)</script> (b)';
  assert.equal(picked(S, C.balance(S, S.indexOf('(b)') + 1, S.indexOf('(b)') + 1, 'text')), 'b');
  const SC = '<script>f("a)") </script>';
  assert.equal(picked(SC, C.balance(SC, 10, 10, 'text')), '"a');
  assert.equal(picked(SC, C.balance(SC, 10, 10, 'otro')), '"a');

  // Etiquetas en XML: padre, hija y pareja valen igual.
  const G = '<svg><g><path d="M0 0"/></g></svg>';
  const onPath = G.indexOf('path') + 1;
  let p = C.selectParent(G, onPath, onPath);
  assert.equal(picked(G, p), '<path d="M0 0"/>');
  p = C.selectParent(G, p.selStart, p.selEnd);
  assert.equal(picked(G, p), '<g><path d="M0 0"/></g>');
  assert.deepEqual(C.matchingTag(G, G.indexOf('<g>') + 1), [span(G, '<g>', 'g'), span(G, '</g>', 'g')]);
  // Límite aceptado: un nombre que en HTML es de etiqueta vacía tampoco tiene pareja en un XML.
  assert.equal(C.matchingTag('<link>x</link>', 1), null);
}

// --- Insertar una pieza en el cursor ---
{
  // Un bloque en el cursor, con el cursor donde marca la pieza.
  assert.deepEqual(C.pieceEdit('ab', 1, 1, { before: '<p></p>', after: '', caret: { part: 'before', at: 3 } }),
    { start: 1, end: 1, text: '<p></p>', caret: 4 });
  // Una pieza que envuelve rodea lo seleccionado; sin marca, el cursor queda al final.
  let e = C.pieceEdit('hola', 0, 4, { before: '<b>', after: '</b>', caret: null });
  assert.equal(apply('hola', e), '<b>hola</b>');
  assert.deepEqual([e.start, e.end, e.caret], [0, 4, 11]);
  // Envolver sin selección: la pareja vacía, con el cursor entre medias si la marca está al
  // principio de lo de después.
  e = C.pieceEdit('xy', 1, 1, { before: '<b>', after: '</b>', caret: { part: 'after', at: 0 } });
  assert.equal(apply('xy', e), 'x<b></b>y');
  assert.equal(e.caret, 4);
  // Con la marca después de lo seleccionado, cuenta lo envuelto.
  e = C.pieceEdit('hola', 0, 4, { before: '<p>', after: '</p>', caret: { part: 'after', at: 0 } });
  assert.equal(e.caret, 7);
  // Una pieza que no envuelve sustituye lo seleccionado, como al escribir.
  e = C.pieceEdit('a-b', 1, 2, { before: '<hr>', after: '', caret: null });
  assert.equal(apply('a-b', e), 'a<hr>b');
  assert.equal(e.caret, 5);
}

console.log('codeops: ok');
