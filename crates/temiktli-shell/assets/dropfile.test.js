// Dónde cae un archivo en el código (`assets/dropfile.js`), con `node crates/temiktli-shell/assets/dropfile.test.js`.
'use strict';
const test = require('node:test');
const assert = require('node:assert');
const { place, context } = require('./dropfile.js');

// `|` es donde se suelta; lo que devuelve, con el `|` donde acaba.
const at = (marked, mode = 'html') => {
  const pos = marked.indexOf('|'), text = marked.slice(0, pos) + marked.slice(pos + 1);
  const r = place(text, pos, mode);
  return r.context + ' ' + text.slice(0, r.at) + '|' + text.slice(r.at);
};

test('en el texto de la página', () => {
  assert.strictEqual(at('<p>ho|la</p>'), 'html <p>ho|la</p>');
  assert.strictEqual(at('|<p>hola</p>'), 'html |<p>hola</p>');
  assert.strictEqual(at('<p>hola</p>|'), 'html <p>hola</p>|');
  assert.strictEqual(at('<!-- a > b --><p>|x</p>'), 'html <!-- a > b --><p>|x</p>');
  assert.strictEqual(at('|'), 'html |');
});

test('en el valor de un atributo, y dentro de una etiqueta', () => {
  assert.strictEqual(at('<a href="|">x</a>'), 'attr <a href="|">x</a>');
  assert.strictEqual(at("<a title='>' href='a|b'>x</a>"), "attr <a title='>' href='a|b'>x</a>");
  assert.strictEqual(at('<a href=|>x</a>'), 'attr <a href=|>x</a>');
  assert.strictEqual(at('<a hr|ef="b">x</a>'), 'html <a href="b">|x</a>');
  assert.strictEqual(at('<p>x</|p><i>'), 'html <p>x</p>|<i>');
});

test('en un estilo y en un script', () => {
  assert.strictEqual(context('<style>a{b:}</style>', 11, 'html'), 'css');
  assert.strictEqual(context('<script>let a = ;</script>', 16, 'html'), 'script');
  assert.strictEqual(at('a { background: | }', 'css'), 'css a { background: | }');
  assert.strictEqual(at('a { background: url(|) }', 'css'), 'script a { background: url(|) }');
  assert.strictEqual(at('a { background: url("|") }', 'css'), 'script a { background: url("|") }');
});

test('lo demás: solo la ruta', () => {
  for (const mode of ['js', 'json', 'xml', 'cs', 'vb', 'text']) assert.strictEqual(context('<a>x</a>', 4, mode), 'script', mode);
  assert.strictEqual(context('<p><% x %></p>', 6, 'html'), 'script');
  assert.strictEqual(context('<p><% x %></p>', 10, 'html'), 'html');
  assert.strictEqual(context('<p><?php x ?></p>', 9, 'php'), 'script');
  assert.strictEqual(context('<p><?php x ?></p>', 13, 'php'), 'html');
});
