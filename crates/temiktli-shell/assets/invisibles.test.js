// Los caracteres invisibles (`assets/invisibles.js`), con `node crates/temiktli-shell/assets/invisibles.test.js`.
'use strict';
const test = require('node:test');
const assert = require('node:assert');
const { html } = require('./invisibles.js');

const plain = (h) => h.replace(/<[^>]*>/g, '').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&amp;/g, '&');

test('espacios, tabulaciones y finales de línea', () => {
  assert.strictEqual(html('a   b'), 'a<i class="s">   </i>b');
  assert.strictEqual(html('\t\tx\n'), '<i class="t">\t</i><i class="t">\t</i>x<i class="n"></i>\n');
  assert.strictEqual(html(''), '');
});

test('los que se cuelan al copiar, destacados', () => {
  assert.strictEqual(html('a\u00a0b'), 'a<i class="x">\u00a0</i>b');
  for (const c of ['\u200b', '\u200c', '\u200d', '\ufeff']) assert.strictEqual(html('a' + c + 'b'), `a<i class="z">${c}</i>b`);
});

test('el que une dos dibujos no se marca', () => {
  for (const s of ['👩\u200d💻', '👩🏽\u200d💻', '❤️\u200d🔥']) assert.strictEqual(html(s), s);
});

test('el texto es el mismo, con sus signos escapados', () => {
  const s = '<p class="a">\n\t1 & 2 &lt; 3\u00a0\u200b\n</p>  \n';
  assert.strictEqual(plain(html(s)), s);
  assert.ok(html(s).includes('&lt;p<i class="s"> </i>class'));
});

test('el final de una línea plegada no lleva marca', () => {
  assert.strictEqual(html('ab\ncd\n', new Set([2])), 'ab\ncd<i class="n"></i>\n');
});
