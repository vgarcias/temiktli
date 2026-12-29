// Pruebas de plegar bloques. Ejecutar con: node crates/temiktli-shell/assets/fold.test.js
'use strict';
const assert = require('node:assert/strict');
const F = require('./fold.js');

const lines = (text, mode) => F.blocks(text, mode).map((b) => [b.first, b.last]);

// --- Qué se pliega ---
assert.deepEqual(lines('<div>\n<ul>\n<li>a\n</ul>\n<br>\n</div>', 'html'), [[0, 5], [1, 3]]);
assert.deepEqual(lines('<p>\n</p>', 'html'), []);                       // dos líneas: nada que ocultar
assert.deepEqual(lines('<p>\n<b>\nsin cerrar', 'html'), []);
assert.deepEqual(lines('<!--\n<div>\n-->\n<style>\na {\n}\n</style>', 'html'), [[0, 2], [3, 6]]);
assert.deepEqual(lines('<div><p>\na\n</p>\n</div>', 'html'), [[0, 3]]); // misma línea: el de fuera
assert.deepEqual(lines('<div>\n<% if (x) { %>\n<b>a</b>\n<% } %>\n</div>', 'html'), [[0, 4]]);
assert.deepEqual(lines('<a>\n<b/>\n</a>', 'xml'), [[0, 2]]);
assert.deepEqual(lines('a {\n  color: red;\n}\n@media x {\n  b {\n    c: "}";\n  }\n}', 'css'), [[0, 2], [3, 7], [4, 6]]);
assert.deepEqual(lines('f(() => {\n  // }\n  x = `}`;\n});', 'js'), [[0, 3]]);
assert.deepEqual(lines('{\n "a": [\n  1\n ]\n}', 'json'), [[0, 4], [1, 3]]);
for (const mode of ['cs', 'vb', 'php', 'text']) assert.deepEqual(lines('{\n\n}', mode), [], mode);
assert.deepEqual(lines('<p>\n' + ' '.repeat(3000001) + '\n</p>', 'html'), [[0, 2]]);
assert.deepEqual(lines('<p>\n' + ' '.repeat(20000001) + '\n</p>', 'html'), []);
{
  const list = F.blocks('<div>\n<ul>\n<li>a\n</ul>\n<br>\n</div>', 'html');
  assert.deepEqual([F.blockAt(list, 2).first, F.blockAt(list, 4).first, F.blockAt(list, 9)], [1, 0, null]);
}

// --- Plegar y desplegar ---
const T = 'uno\ndos\ntres\ncuatro\ncinco';
{
  const st = F.fold(F.create(T), 1, 3);
  assert.equal(st.visible, 'uno\ndos\ncuatro\ncinco');
  assert.equal(F.full(st), T);
  assert.deepEqual(F.lineNumbers(st), [1, 2, 4, 5]);
  assert.equal(F.unfoldAt(st, 7).visible, T);
  assert.equal(F.unfoldAt(st, 3), st);
  assert.equal(F.fold(st, 1, 3), st);                    // ya plegada
  assert.equal(F.fold(F.create(T), 1, 2).folds.length, 0);
  assert.equal(F.fold(F.create(T), 3, 9).folds.length, 0);
  // Posiciones: el final de la primera línea y el principio de la última se ven; lo de en medio, no.
  assert.deepEqual([7, 8, 12, 13].map((p) => F.toVisible(st, p)), [7, null, null, 8]);
  assert.deepEqual([7, 8].map((p) => F.toFull(st, p)), [7, 13]);
  assert.deepEqual([7, 10, 13].map((p) => F.nearest(st, p)), [7, 7, 8]);
  // Lo que hay que abrir antes de cambiar un tramo.
  assert.equal(F.opened(st, 0, 7), st);
  assert.equal(F.opened(st, 7, 7, '\n').visible, T);
  assert.equal(F.opened(st, 0, 14).visible, T);
  assert.equal(F.opened(st, 9, 9).visible, T);
}
{
  // Uno dentro de otro: al desplegar el de fuera, el de dentro sigue plegado.
  const text = '<a>\n<b>\n1\n2\n</b>\n3\n</a>\nfin';
  const inner = F.fold(F.create(text), 1, 4), outer = F.fold(inner, 0, 6);
  assert.equal(outer.visible, '<a>\n</a>\nfin');
  assert.equal(F.full(outer), text);
  assert.deepEqual(F.lineNumbers(outer), [1, 7, 8]);
  assert.equal(F.unfoldAt(outer, 3).visible, inner.visible);
  assert.equal(F.reveal(outer, text.indexOf('3')).visible, inner.visible);
  assert.equal(F.reveal(outer, text.indexOf('2')).visible, text);
  assert.equal(F.reveal(outer, text.length), outer);
  assert.deepEqual(F.fromRanges(text, F.ranges(outer)), outer);
  assert.equal(F.unfoldAll(outer).visible, text);
  assert.equal(F.fromRanges(text, [[1, 5], 'x', [3, 900], null]).visible, text);
  // Dos bloques que acaban en la misma línea.
  const same = 'a{\nb{\n1\n}}\nz', both = F.fold(F.fold(F.create(same), 1, 3), 0, 3);
  assert.equal(both.visible, 'a{\n}}\nz');
  assert.equal(F.full(both), same);
}
{
  const page = '<html>\n<body>\n<div>\n1\n</div>\n<ul>\n<li>\n2\n</li>\n</ul>\n</body>\n</html>';
  const st = F.foldAll(F.create(page), 'html');
  assert.equal(st.visible, '<html>\n<body>\n<div>\n</div>\n<ul>\n</ul>\n</body>\n</html>');
  assert.equal(F.full(st), page);
  assert.equal(F.foldAll(st, 'html').visible, st.visible);
}

// --- Ediciones ---
{
  const st = F.fold(F.create(T), 1, 3), at = 7;
  const put = (from, to, text) => F.edit(st, st.visible.slice(0, from) + text + st.visible.slice(to), from + text.length);
  assert.equal(F.full(put(0, 0, 'X')), 'X' + T);
  assert.equal(F.full(put(at, at, 'X')), T.replace('dos', 'dosX'));      // al final de la primera línea
  assert.equal(put(at, at, 'X').visible, 'uno\ndosX\ncuatro\ncinco');
  assert.equal(F.full(put(at + 1, at + 1, 'X')), T.replace('cuatro', 'Xcuatro'));
  assert.equal(F.full(put(4, at, '')), T.replace('dos', ''));
  // El cursor dice cuál de dos saltos iguales es el nuevo.
  assert.equal(F.full(put(at + 1, at + 1, '\n')), T.replace('cuatro', '\ncuatro'));
  assert.deepEqual(F.touches(st, 0, 3), []);
  assert.deepEqual(F.touches(st, at, at, 'a'), []);
  assert.deepEqual([F.touches(st, at, at, '\n'), F.touches(st, at, at + 1), F.touches(st, 0, 12)], [[7], [7], [7]]);
  assert.deepEqual(F.touches(st, at + 1, at + 3), []);
  // Red de seguridad: si se borra igualmente, lo oculto no se pierde.
  const cut = put(0, 12, '');
  assert.equal(cut.folds.length, 0);
  assert.ok(F.full(cut).includes('\ntres') && F.full(cut).endsWith('ro\ncinco'), F.full(cut));
}
{
  // Cambios desde fuera: sigue plegado lo que no tocan.
  const st = F.fold(F.create(T), 1, 3);
  assert.equal(F.rebase(st, 'antes\n' + T).visible, 'antes\nuno\ndos\ncuatro\ncinco');
  assert.equal(F.rebase(st, T + '!').visible, st.visible + '!');
  assert.equal(F.rebase(st, T.replace('tres', 'TRES')).visible, T.replace('tres', 'TRES'));
  assert.equal(F.rebase(st, T), st);
  assert.equal(F.rebase(st, '').visible, '');
}

{
  // Soltar varias líneas al final de la primera de un bloque: el texto llega entero y el bloque se abre.
  const st = F.fold(F.create(T), 1, 3), at = 7;
  const drop = F.edit(st, st.visible.slice(0, at) + '\nX' + st.visible.slice(at), at + 2);
  assert.equal(drop.visible, T.replace('dos', 'dos\nX'));
  // Mientras se compone (IME), el cuadro no se toca: lo oculto espera tras lo escrito.
  let ime = F.edit(st, 'uno\nK\ncinco', 5, true);
  assert.equal(ime.visible, 'uno\nK\ncinco');
  ime = F.edit(ime, 'uno\nKA\ncinco', 6, true);
  assert.equal(ime.visible, 'uno\nKA\ncinco');
  assert.equal(F.full(ime), 'uno\nKA\ntres\ncinco');
}
{
  // Un archivo grande no congela la vista.
  const text = 'a {\n  b: c;\n  d: e;\n}\n'.repeat(4000), start = Date.now();
  const all = F.foldAll(F.create(text), 'css');
  assert.equal(all.folds.length, 4000);
  assert.equal(F.full(all), text);
  assert.equal(F.foldAll(all, 'css').folds.length, 4000);
  assert.equal(F.rebase(all, 'z\n' + text).folds.length, 4000);
  assert.ok(Date.now() - start < 1500, `${Date.now() - start} ms`);
}

// --- Deshacer ---
{
  const h = F.history();
  let text = 'ab', now = 0;
  const type = (at, del, ins, gap = 100) => {
    const after = text.slice(0, at) + ins + text.slice(at + del);
    now += gap;
    F.record(h, text, after, at + ins.length, [at, at + del], [at + ins.length, at + ins.length], now);
    text = after;
  };
  type(2, 0, 'c'); type(3, 0, 'd'); type(4, 0, 'e', 5000); type(0, 2, 'XY');
  const back = () => { const r = F.undo(h, text); if (r) text = r.text; return r; };
  const on = () => { const r = F.redo(h, text); if (r) text = r.text; return r; };
  assert.deepEqual(back().sel, [0, 2]);
  assert.equal(text, 'abcde');
  back(); assert.equal(text, 'abcd');       // hubo una pausa
  back(); assert.equal(text, 'ab');         // lo tecleado seguido va junto
  assert.equal(back(), null);
  on(); assert.equal(text, 'abcd');
  on(); on(); assert.equal(text, 'XYcde');
  assert.equal(on(), null);
  {
    // Deshacer y rehacer, o plegar, cierran el paso: lo que se teclea después va aparte.
    const g = F.history();
    F.record(g, '', 'a', 1, [0, 0], [1, 1], 0);
    F.undo(g, 'a'); F.redo(g, '');
    F.record(g, 'a', 'ab', 2, [1, 1], [2, 2], 10);
    F.seal(g);
    F.record(g, 'ab', 'abc', 3, [2, 2], [3, 3], 20);
    assert.equal(F.undo(g, 'abc').text, 'ab');
    assert.equal(F.undo(g, 'ab').text, 'a');
  }
  {
    // Arrastrar es quitar y poner: se deshace junto.
    const g = F.history();
    F.record(g, 'ab\ncd', 'cd', 0, [0, 3], [0, 0], 0);
    F.seal(g);
    F.record(g, 'cd', 'cdab\n', 5, [2, 2], [2, 5], 1, true);
    assert.equal(F.undo(g, 'cdab\n').text, 'ab\ncd');
    assert.equal(F.redo(g, 'ab\ncd').text, 'cdab\n');
  }
  // El cuadro deshace por su cuenta: se le sigue.
  assert.equal(F.follow(h, 'XYcde', 'abcd'), true);
  text = 'abcd';
  on(); assert.equal(text, 'abcde');
  assert.equal(F.follow(h, text, 'otra cosa'), false);
  // Otro texto del que se apuntó: no se aplica nada.
  assert.equal(F.undo(h, 'zzzzzzz'), null);
  assert.equal(h.done.length, 0);
}

// --- Al azar: el texto entero es siempre el que se lleva aparte ---
{
  let seed = 20261223;
  const rnd = (n) => { seed = (Math.imul(seed, 1103515245) + 12345) >>> 0; return Math.floor((seed / 4294967296) * n); };
  const word = () => Array.from({ length: rnd(5) }, () => 'a\n{}\n b'[rnd(7)]).join('');
  let folded = 0, undone = 0;
  for (let round = 0; round < 40; round++) {
    let model = 'a {\nb\n{\nc\n}\n\n\n}\nd\n{\ne\nf\n}\n'.repeat(3), st = F.create(model);
    const h = F.history(), past = [model];
    for (let i = 0; i < 500; i++) {
      const k = rnd(12);
      if (k < 3) {
        const list = F.blocks(model, 'css'), b = list[rnd(list.length)], n = F.lineNumbers(st).length;
        st = b && rnd(3) ? F.fold(st, b.first, b.last) : F.fold(st, rnd(n), rnd(n) + 2);
      } else if (k === 3 && st.folds.length) st = F.unfoldAt(st, st.folds[rnd(st.folds.length)].at);
      else if (k === 4) st = F.reveal(st, rnd(model.length + 1));
      else if (k === 5) {
        const a = rnd(model.length + 1), b = Math.min(model.length, a + rnd(4));
        model = model.slice(0, a) + word() + model.slice(b);
        st = F.rebase(st, model);
        F.clear(h); past.length = 0; past.push(model);
      } else if (k === 6 && h.done.length) {
        const r = F.undo(h, model);
        while (past[past.length - 1] !== r.text) { past.pop(); assert.ok(past.length, 'deshacer lleva a un texto que existió'); }
        model = r.text; st = F.rebase(st, model); h.undone = [];
        undone++;
      } else {
        const v = st.visible, a = rnd(v.length + 1), b = Math.min(v.length, a + rnd(4)), w = word();
        if (F.touches(st, a, b, w).length) continue;
        const fa = F.toFull(st, a), fb = F.toFull(st, b), before = model;
        model = model.slice(0, fa) + w + model.slice(a === b ? fa : fb);
        st = F.edit(st, v.slice(0, a) + w + v.slice(b), a + w.length);
        F.record(h, before, model, fa + w.length, [fa, fb], [fa, fa], i * 400);
        past.push(model);
      }
      assert.equal(F.full(st), model, `vuelta ${round}, paso ${i}, orden ${k}`);
      if (st.folds.length) folded++;
      const p = rnd(st.visible.length + 1);
      assert.equal(F.toVisible(st, F.toFull(st, p)), p);
      assert.equal(F.lineNumbers(st).length, st.visible.split('\n').length);
      assert.deepEqual(F.fromRanges(model, F.ranges(st)), st);
    }
  }
  assert.ok(folded > 8000 && undone > 500, `${folded} ${undone}`);
}

// Borrar lo primero de la última línea de un bloque plegado cuenta desde su salto: solo despliega.
{
  const text = 'a {\n  x\n}\nb {\n  y\n  };\n';
  let st = F.fold(F.fold(F.create(text), 3, 5), 0, 2);
  assert.equal(st.visible, 'a {\n}\nb {\n  };\n');
  assert.equal(F.withClosing(st, 4, 5), 3);
  assert.equal(F.withClosing(st, 12, 13), 9);
  assert.deepEqual(F.touches(st, F.withClosing(st, 4, 5), 5), [3]);
  // Lo que va detrás, la sangría, el salto y las demás líneas, no.
  for (const [a, b] of [[13, 14], [10, 11], [5, 6], [6, 7], [0, 1], [0, 0], [4, 6]]) assert.equal(F.withClosing(st, a, b), a, `${a}`);
  assert.equal(F.withClosing(F.unfoldAll(st), 8, 9), 8);
}

// --- Una página de servidor de 1 MB se pliega, y una de 3 también ---
{
  const page = (n) => '<asp:Panel runat="server">\n' + '<tr>\n<td>a</td>\n</tr>\n'.repeat(n) + '</asp:Panel>';
  const big = page(46000);
  assert.ok(big.length > 1000000);
  const list = F.blocks(big, 'html');
  assert.equal(list.length, 46001);
  assert.deepEqual(list[0], { first: 0, last: 138001, name: 'asp:panel' });
  assert.equal(F.blocks(page(140000), 'html').length, 140001);
}

// --- Muchas llaves que no abre nadie no obligan a recorrer cada vez todo lo abierto ---
{
  const before = Date.now();
  assert.deepEqual(F.blocks('[\n}\n'.repeat(60000) + '{\n\n}', 'js').length, 1);
  assert.ok(Date.now() - before < 800, `${Date.now() - before} ms`);
}

// --- Leer los bloques por pasos da lo mismo que de una vez, con el lector de antes ---
{
  const old = require('./testing/lector-antes.js');
  const { text } = old.random(39);
  const oldBlocks = (src) => {
    const read = old.readTags(src), byLine = new Map();
    const lineOf = (pos) => src.slice(0, pos).split('\n').length - 1;
    const found = old.pairUp(read.tags).filter((e) => e.close).map((e) => [e.start, e.end - 1, e.open.name])
      .concat(read.comments.filter((c) => c.closed).map((c) => [c.start, c.end - 1, '']));
    for (const [a, b, name] of found) {
      const first = lineOf(a), last = lineOf(b), was = byLine.get(first);
      if (last - first >= 2 && (!was || was.last < last)) byLine.set(first, { first, last, name });
    }
    return [...byLine.values()].sort((x, y) => x.first - y.first);
  };
  let some = 0;
  for (let i = 0; i < 2000; i++) {
    const src = text(70), want = oldBlocks(src), steps = F.blockSteps(src, 'html');
    let r = steps.next();
    if (i % 2) F.blocks(text(20), 'html');   // otra lectura entre medias
    while (!r.done) r = steps.next();
    assert.deepEqual(r.value, want, JSON.stringify(src));
    assert.deepEqual(F.blocks(src, 'html'), want);
    if (want.length) some++;
  }
  assert.ok(some > 300, `${some}`);
  // Con la lista guardada, las etiquetas también quedan leídas: la pareja se busca justo después.
  {
    const ops = require('./codeops.js'), one = '<a>\n1\n</a>', two = '<b>\n2\n</b>';
    F.blocks(one, 'html');
    ops.scan(two);
    const reads = [], exec = RegExp.prototype.exec;
    F.blocks(one, 'html');
    RegExp.prototype.exec = function (s) { reads.push(s); return exec.call(this, s); };
    try { ops.matchingTag(one, 1); } finally { RegExp.prototype.exec = exec; }
    assert.deepEqual(reads, [], 'no se vuelve a leer');
  }
  // El mismo texto en otro lenguaje se vuelve a leer.
  const both = '<a>\n{\n1\n}\n</a>';
  assert.deepEqual([lines(both, 'html'), lines(both, 'js'), lines(both, 'html')], [[[0, 4]], [[1, 3]], [[0, 4]]]);
}

// --- Comparar por tramos da lo mismo que carácter a carácter ---
function oldDiff(before, after, caret) {
  const known = caret !== undefined;
  const most = Math.min(before.length, after.length);
  let p = 0, s = 0;
  if (!known) while (p < most && before[p] === after[p]) p++;
  const end = Math.min(most - p, known ? after.length - caret : most);
  while (s < end && before[before.length - 1 - s] === after[after.length - 1 - s]) s++;
  if (known) while (p < most - s && before[p] === after[p]) p++;
  return { from: p, to: before.length - s, text: after.slice(p, after.length - s) };
}
{
  const { rnd } = require('./testing/lector-antes.js').random(4096);
  for (let i = 0; i < 4000; i++) {
    // Con pocas letras hay muchas repetidas, y el cambio cae cerca de donde acaba un tramo.
    const size = [0, 5, 4095, 4096, 4097, 8192, 8200, 12300][rnd(8)] + rnd(4);
    const run = 'ab\n'[rnd(3)].repeat(size), text = rnd(2) ? run : run.slice(0, size >> 1) + 'c' + run.slice(size >> 1);
    const near = [0, 4096, 8192, text.length, text.length - 4096][rnd(5)] + rnd(5) - 2;
    const a = Math.max(0, Math.min(text.length, near)), b = Math.min(text.length, a + [0, 1, 3, 4096][rnd(4)]);
    const put = ['', 'a', 'b', 'aab', 'a'.repeat(4097)][rnd(5)], after = text.slice(0, a) + put + text.slice(b);
    for (const caret of [undefined, a + put.length, a]) assert.deepEqual(F.diff(text, after, caret), oldDiff(text, after, caret), `${size} ${a} ${b} ${put.length} ${caret}`);
  }
}

console.log('fold: ok');
