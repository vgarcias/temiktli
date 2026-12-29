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

// Lo que se escribe toma enseguida los colores de donde está: los mismos que al leer el archivo entero.
{
  const PAGE = '<p>a</p>\n<div\n  class="x"\n  id=y>\n</div>\n<style>\n/* uno\ndos */\n@media print {\n  p {\n    color: red;\n  }\n}\nb { margin: 0 }\n</style>\n<p>b</p>\n<script>\nlet a = 1;\nif (a < 2) return "x";\n/* tres\ncuatro */\n</script>\n<p>c &amp; d</p>';
  const CSS = 'p {\n  color: red;\n}\n@media print {\n  a, b {\n    margin: 0 4px;\n  }\n}\n';
  const PHP = '<p>a</p>\n<?php\n$a = 1;\nif ($a) echo "x"; // no\n?>\n<p>b</p>\n<style>\np {\n  color: red;\n}\n</style>';
  const ASP = '<%@ Page %>\n<%\nint a = 1;\n%>\n<style>\np {\n  color: <%= C %>;\n}\n</style>\n<p>a</p>';
  for (const [mode, src, read] of [['html', PAGE, (t) => H.highlight(t)], ['css', CSS, H.highlightCss], ['php', PHP, H.highlightPhp], ['html', ASP, (t) => H.highlight(t, { server: true })]]) {
    const lines = src.split('\n');
    lines.forEach((l, i) => {
      if (!l) return;
      for (const now of [[l + ' z'], [l, 'let z: 5;']]) {
        const next = lines.slice(0, i).concat(now, lines.slice(i + 1));
        const got = W.patch(W.splitHtml(read(src)), lines, next, read, W.context(next.slice(0, i).join('\n'), mode));
        const want = W.splitHtml(read(next.join('\n')));
        for (let k = i; k < i + now.length; k++) assert.strictEqual(plain(got.html[k]), next[k]);
        // Partir la etiqueta o el bloque cambia también lo de después, que no toca aquí.
        assert.strictEqual(got.html[i], want.html[i], `${mode}, línea ${i}: ${now.join(' | ')}`);
      }
    });
  }
  // Un bloque enorme no se relee entero.
  const big = '<style>\n' + 'p {\n  color: red;\n}\n'.repeat(20000) + 'p {';
  assert.ok(W.context(big, 'html').length < 40000);
  assert.strictEqual(W.patch({ html: ['x', 'y'], open: ['', ''] }, ['x', 'y'], ['x', 'color: red;'], (t) => H.highlight(t), W.context(big, 'html')).html[1],
    W.splitHtml(H.highlight('<style>p {\ncolor: red;')).html[1]);
}

// Volver a colorear solo lo que cambia da los colores de leerlo todo, también dejándolo a medias y con
// varios cambios pendientes.
{
  const { rnd } = require('./testing/lector-antes.js').random(40);
  const PARTS = ['<div>', '</div>', '<p class="a>b">', '\n', '\n', '\n', '\n', '  ', '<br>', "<i t='", "'>", '"', ' x &amp; ', '&', '<!--', '-->', '<style>',
    'a{b:c}', '</style>', '<SCRIPT>', '</script>', '<%', '%>', '<%--', '--%>', '<?php $a = 1; ', '?>', '<?xml ?>', '<', '>', 'ñ',
    '\n</script>', '\n</style>', '\nvar b = 1;'];
  const make = (n) => Array.from({ length: rnd(n) }, () => PARTS[rnd(PARTS.length)]).join('');
  const full = { html: (t) => H.highlight(t), asp: (t) => H.highlight(t, { server: true }), php: H.highlightPhp };
  // Dos tramos seguidos del mismo color pueden ir en una marca o en dos, y las vacías no se ven.
  const norm = (l) => { let p; do { p = l; l = l.replace(/<span class="[^"]*"><\/span>/g, '').replace(/<span class="([^"]*)">([^<]*)<\/span><span class="\1">/g, '<span class="$1">$2'); } while (p !== l); return l; };
  const starts = (lines) => { const at = []; let p = 0; for (const l of lines) { at.push(p); p += l.length + 1; } return at; };
  let halves = 0, skipped = 0;
  for (const kind of ['html', 'asp', 'php']) {
    const read = (t, from, stop) => H.highlightPage(t, kind, from, stop);
    for (let round = 0; round < 500; round++) {
      let text = make(120), lines = text.split('\n'), colors = W.blank(lines.length);
      for (let step = 0; step < 12; step++) {
        if (step) {
          const p = rnd(text.length + 1), q = rnd(12) ? Math.min(text.length, p + rnd(5)) : text.length;
          const next = text.slice(0, p) + make(rnd(4) ? 3 : 30) + text.slice(q), now = next.split('\n');
          colors = rnd(2) ? W.patch(colors, lines, now, full[kind]) : W.replace(colors, W.changed(lines, now));
          text = next; lines = now;
        }
        const at = starts(lines);
        assert.deepStrictEqual([colors.html.length, colors.open.length, colors.start.length], [lines.length, lines.length, lines.length]);
        // Unas veces se deja a medias y llega otro cambio; otras se acaba.
        for (let turns = rnd(3) ? 1000 : rnd(4); turns && colors.dirty.length; turns--) {
          const was = colors.html.slice(), r = W.recolor(colors, text, at, read, () => rnd(4) === 0);
          for (let i = 0; i < was.length; i++) if (i < r.from || i >= r.to) assert.strictEqual(colors.html[i], was[i], 'no dice qué ha tocado');
          if (step && r.from > 0 && r.to < lines.length) skipped++;
        }
        if (colors.dirty.length) { halves++; continue; }
        assert.deepStrictEqual(colors.html.map(norm), W.splitHtml(full[kind](text)).html.map(norm), `${kind} ${JSON.stringify(text)}`);
      }
    }
  }
  assert.ok(halves > 500 && skipped > 1000, `${halves} ${skipped}`);
}
// Una lectura que se dejó en la línea de un cierre no sigue ahí si esa línea cambia: ya puede ser de dentro.
for (const [tag, line] of [['script', 'var b = 1;'], ['style', 'p { color: red; }']]) {
  const src = `<${tag}>\na\n</${tag}>\n<p>`, lines = src.split('\n'), next = lines.slice(0, 2).concat(line, lines.slice(2));
  const read = (t, from, stop) => H.highlightPage(t, 'html', from, stop);
  const starts = (ls) => ls.map((l, i) => ls.slice(0, i).join('\n').length + (i ? 1 : 0));
  let colors = W.blank(lines.length);
  W.recolor(colors, src, starts(lines), read, () => true);
  assert.deepStrictEqual([colors.sure, colors.dirty], [2, [[2, 4]]]);
  colors = W.patch(colors, lines, next, (t) => H.highlight(t));
  W.recolor(colors, next.join('\n'), starts(next), read, () => false);
  assert.deepStrictEqual(colors.html, W.splitHtml(H.highlight(next.join('\n'))).html);
}
// En una página enorme, cambiar una línea no lee las demás.
{
  const lines = Array.from({ length: 50000 }, (_, i) => `<p>${i}</p>`), at = lines.map((l, i) => 0);
  const read = (t, from, stop) => H.highlightPage(t, 'html', from, stop);
  const starts = (ls) => { let p = 0; ls.forEach((l, i) => { at[i] = p; p += l.length + 1; }); return at; };
  let colors = W.blank(50000);
  W.recolor(colors, lines.join('\n'), starts(lines), read, () => false);
  assert.strictEqual(colors.dirty.length, 0);
  const next = lines.slice(); next[25000] = '<p>z</p>';
  colors = W.patch(colors, lines, next, (t) => H.highlight(t));
  assert.deepStrictEqual(W.recolor(colors, next.join('\n'), starts(next), read, () => false), { from: 24999, to: 25001 });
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
