// node crates/temiktli-shell/assets/codewin.test.js
const assert = require('assert');
const W = require('./codewin.js');
const H = require('./highlight.js');
const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
const plain = (html) => html.replace(/<\/?span[^>]*>/g, '').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, '&');

// Cada línea se basta sola: lo que sigue abierto al acabar una se cierra y se reabre en la siguiente.
assert.deepStrictEqual(W.splitHtml('a<span class="c-x">b\nc</span>d\n'),
  { html: ['a<span class="c-x">b</span>', '<span class="c-x">c</span>d', ''], open: ['', '<span class="c-x">', ''] });
assert.deepStrictEqual(W.splitHtml('<span class="a">1<span class="b">2\n3</span>\n4</span>').html,
  ['<span class="a">1<span class="b">2</span></span>', '<span class="a"><span class="b">3</span></span>', '<span class="a">4</span>']);
{
  const src = '<%@ Page %>\n<!-- uno\ndos -->\n<p class="a\nb">x &amp; y</p>\n<style>\np { color: red; }\n</style>\n<% if (a < b) {\n } %>\n';
  const r = W.splitHtml(H.highlight(src, { server: true }));
  assert.deepStrictEqual(r.html.map(plain), src.split('\n'));
}

// Qué líneas cambian entre dos versiones.
assert.deepStrictEqual(W.changed(['a', 'b', 'c'], ['a', 'x', 'c']), { from: 1, oldTo: 2, newTo: 2 });
assert.deepStrictEqual(W.changed(['a', 'b'], ['a', 'b', 'b']), { from: 2, oldTo: 2, newTo: 3 });
assert.deepStrictEqual(W.changed(['a', 'a', 'a'], ['a']), { from: 1, oldTo: 3, newTo: 1 });
assert.deepStrictEqual(W.changed(['a'], ['a']), { from: 1, oldTo: 1, newTo: 1 });

// Al escribir se aprovecha lo ya coloreado; el texto que se enseña es siempre el nuevo.
{
  const old = W.splitHtml('a\n<span class="c-comment">b\nc</span>\nd');
  const next = W.patch(old, ['a', 'b', 'c', 'd'], ['a', 'b', '<c', 'd'], (l) => '[' + esc(l) + ']');
  assert.deepStrictEqual(next.html, ['a', '<span class="c-comment">b</span>', '<span class="c-comment">&lt;c</span>', 'd']);
  assert.deepStrictEqual(W.patch(old, ['a', 'b', 'c', 'd'], ['a', 'b', 'c', 'e<'], (l) => '[' + esc(l) + ']').html[3], '[e&lt;]');
}
{
  let seed = 7; const rnd = (n) => (seed = (seed * 1103515245 + 12345) % 2147483648) % n;
  let lines = Array.from({ length: 60 }, (_, i) => '<p>' + i + '</p>');
  let colored = W.splitHtml(lines.map(esc).join('\n'));
  for (let k = 0; k < 5000; k++) {
    const next = lines.slice();
    next.splice(rnd(next.length + 1), rnd(4), ...Array.from({ length: rnd(4) }, () => ['', '<b>', 'a&b', 'x' + k][rnd(4)]));
    if (!next.length) next.push('');
    colored = W.patch(colored, lines, next, esc);
    lines = next;
    assert.strictEqual(colored.html.length, lines.length);
    assert.strictEqual(colored.open.length, lines.length);
    if (k % 50 === 0) assert.deepStrictEqual(colored.html.map(plain), lines);
  }
}

// Qué líneas se pintan: las que se ven y un margen, sin salirse.
assert.deepStrictEqual(W.range({ top: 0, height: 400, lineH: 20, count: 5000, margin: 50 }), { first: 0, last: 71, seenFirst: 0, seenLast: 21 });
{
  const r = W.range({ top: 40000, height: 400, lineH: 20, count: 5000, margin: 50 });
  assert.ok(r.first === r.seenFirst - 50 && r.last === r.seenLast + 50 && r.seenFirst <= 2000 && r.seenLast >= 2020);
}
assert.strictEqual(W.range({ top: 1e9, height: 400, lineH: 20, count: 5000, margin: 50 }).last, 4999);
assert.strictEqual(W.range({ top: 0, height: 400, lineH: 20, count: 3, margin: 50 }).last, 2);
{ // con ajuste de línea manda la altura de cada una
  const tops = []; for (let i = 0; i < 2000; i++) tops.push(i * 60);
  const r = W.range({ top: 60000, height: 400, lineH: 20, count: 2000, margin: 10, tops });
  assert.ok(r.seenFirst <= 1000 && r.seenFirst >= 998 && r.seenLast >= 1006 && r.seenLast <= 1009, JSON.stringify(r));
}

// Las marcas que caen en el trozo pintado, recortadas a él.
assert.deepStrictEqual(W.clip([{ start: 0, end: 5 }, { start: 8, end: 12 }, { start: 14, end: 30 }, { start: 40, end: 41 }], 10, 20, 2),
  { marks: [{ start: 0, end: 2 }, { start: 4, end: 10 }], cur: 1 });
assert.deepStrictEqual(W.clip([{ start: 0, end: 5 }], 10, 20, 0), { marks: [], cur: -1 });
console.log('codewin: ok');
