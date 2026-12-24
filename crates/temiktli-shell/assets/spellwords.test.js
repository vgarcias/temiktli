'use strict';
const test = require('node:test');
const assert = require('node:assert');
const S = require('./spellwords.js');

const found = (src) => S.scan(src).words.map((w) => w.word);

test('solo el texto de la página y alt y title', () => {
  const src = `<!DOCTYPE html><html lang="es"><head><title>Titulo</title><style>.zzz{}</style></head>
<body class="clase" id="ident"><!-- comentario --><img src="foto.png" alt="Foto" title='Pie'>
<script>var escrito = "<p>nada</p>";</script><p data-x="oculto">Uno <code>codigo</code> <pre>prefijo</pre> <kbd>tecla</kbd>
<span translate="no">marca</span> dos</p><% servidor %><?php echo "php"; ?></body></html>`;
  assert.deepStrictEqual(found(src), ['Titulo', 'Foto', 'Pie', 'Uno', 'dos']);
});

test('ni direcciones, ni correos, ni palabras con cifras o puntos', () => {
  const src = '<p>ve a http://ejemplo.com/ruta o www.sitio.es, escribe a ana@correo.org, abre index.html, H2O abc_def ejemplo.com fin.</p>';
  assert.deepStrictEqual(found(src), ['ve', 'a', 'o', 'escribe', 'a', 'abre', 'fin']);
});

test('las entidades forman la palabra y las posiciones son las del código', () => {
  const src = '<p>el caf&eacute; de&#32;ma&#xF1;ana</p>';
  const w = S.scan(src).words;
  assert.deepStrictEqual(w.map((x) => x.word), ['el', 'café', 'de', 'mañana']);
  assert.strictEqual(src.slice(w[1].start, w[1].end), 'caf&eacute;');
  assert.strictEqual(src.slice(w[3].start, w[3].end), 'ma&#xF1;ana');
  // &nbsp; separa; una entidad que no se conoce anula la palabra.
  assert.deepStrictEqual(found('<p>uno&nbsp;dos tr&zzz;es</p>'), ['uno', 'dos']);
});

test('el idioma de cada elemento; el de la página va aparte', () => {
  const r = S.scan('<html lang="es"><body><p>hola <span lang="en">word <b>bold</b></span></p><ul><li lang="fr">un<li>dos</ul><p lang="">x</p></body></html>');
  assert.strictEqual(r.rootLang, 'es');
  assert.deepStrictEqual(r.words.map((w) => [w.word, w.lang]), [['hola', ''], ['word', 'en'], ['bold', 'en'], ['un', 'fr'], ['dos', ''], ['x', 'und']]);
});

test('corregir conserva las entidades y escapa lo que rompería', () => {
  assert.strictEqual(S.encode('caf&eacute;', 'cafés', null), 'caf&eacute;s');
  assert.strictEqual(S.encode('mal', 'a<b&c', null), 'a&lt;b&amp;c');
  assert.strictEqual(S.encode('dont', "don't", 'alt'), 'don&#39;t');
  assert.strictEqual(S.encode('dont', "don't", null), "don't");
});

test('pedir un trozo da lo mismo que leerlo todo, también tras cambiar el texto', () => {
  let src = '<html lang="es"><body><div lang="en">';
  for (let i = 0; i < 600; i++) src += `<p>parrafo numero <b>mal</b> ${i}</p>\n`;
  src += '</div><p>final</p></body></html>';
  const s = S.session();
  const cut = (text, a, b) => S.scan(text).words.filter((w) => w.end > a && w.start < b);
  s.update(src);
  s.words(0, src.length);
  assert.deepStrictEqual(s.words(9000, 9500).words, cut(src, 9000, 9500));
  const next = src.slice(0, 5000) + '<!--' + src.slice(5000);
  s.update(next);
  assert.deepStrictEqual(s.words(9000, 9500).words, cut(next, 9000, 9500));
  assert.deepStrictEqual(s.words(100, 300).words, cut(next, 100, 300));
});

test('la enésima aparición tras una etiqueta', () => {
  const src = '<p>mal</p><p id="x">mal <code>mal</code> <b>mal</b></p>';
  const at = src.indexOf('<p id');
  assert.deepStrictEqual(S.locate(src, at, 'mal', 1), { start: src.lastIndexOf('mal'), end: src.lastIndexOf('mal') + 3 });
  assert.strictEqual(S.locate(src, at, 'mal', 2), null);
});

test('las marcas se corren con lo escrito y la tocada se quita', () => {
  const marks = [{ start: 0, end: 3 }, { start: 5, end: 8 }, { start: 10, end: 12 }];
  assert.deepStrictEqual(S.shift(marks, 6, 0, 1), [{ start: 0, end: 3 }, { start: 11, end: 13 }]);
});

test('el selector de un emoji no es parte de la palabra', () => {
  assert.deepStrictEqual(S.words('\u2764\uFE0FHola').map((w) => [w.start, w.word]), [[2, 'Hola']]);
  assert.strictEqual(S.words('cafe\u0301').length, 1);
});

test('no se sale del elemento al buscar una aparición', () => {
  const src = '<p>&lpar;teh&rpar; teh</p><p>teh</p>';
  assert.strictEqual(S.locate(src, 0, 'teh', 1, src.indexOf('<p>', 1)), null);
  assert.deepStrictEqual(S.locate(src, 0, 'teh', 0, src.indexOf('<p>', 1)), { start: 19, end: 22 });
});
