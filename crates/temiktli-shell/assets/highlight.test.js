// Pruebas del coloreador. Ejecutar con: node crates/temiktli-shell/assets/highlight.test.js
'use strict';
const assert = require('node:assert/strict');
const { highlight } = require('./highlight.js');

const textOf = (h) =>
  h.replace(/<[^>]*>/g, '').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&amp;/g, '&');

// 1. Invariante: colorear nunca cambia el texto, ni siquiera con basura.
const samples = [
  '',
  '<',
  '<<<>>>',
  '<a href="x>texto</a>',
  '<a title="a>b<c" href=x>e</a>',
  "<!DOCTYPE html>\n<!-- c --><html lang=es><body class='a'>&copy; &x &#169; &amp</body></html>",
  '<style>\n a { color: #fff; margin: 0 auto !important }\n@media (max-width: 600px) { .x { width: 50% } }\n/* c */</style>',
  '<script>const a = "x</div>"; // nota\nif (a<b) { f(1.5e3); }</script>',
  '<style>a{',
  '<script>`sin cerrar',
  '<p\n  id = "x"\n  hidden\n>\r\n\ttexto</p>',
  '<img src=a.png alt="">',
  'a < b && c > d',
  '<svg><path d="M0 0"/><circle r=1 /></svg>',
];
for (const s of samples) assert.equal(textOf(highlight(s)), s, JSON.stringify(s));

// 2. Texto aleatorio con muchos caracteres especiales.
const alphabet = ['<', '>', '/', '"', "'", '=', '&', ';', '!', '-', '{', '}', ':', '@', '#', ' ', '\n', 'a', 'b', 'style', 'script', '</'];
let seed = 42;
const rnd = () => (seed = (seed * 1664525 + 1013904223) >>> 0) / 2 ** 32;
for (let n = 0; n < 500; n++) {
  let s = '';
  for (let k = 0, len = Math.floor(rnd() * 60); k < len; k++) s += alphabet[Math.floor(rnd() * alphabet.length)];
  assert.equal(textOf(highlight(s)), s, JSON.stringify(s));
}

// 3. Colores: cada pieza recibe su clase.
const h = highlight('<a href="x" hidden>Hola &amp; adiós</a><!-- n -->');
assert.match(h, /<span class="c-tag">a<\/span>/);
assert.match(h, /<span class="c-attr">href<\/span>/);
assert.match(h, /<span class="c-str">"x"<\/span>/);
assert.match(h, /<span class="c-ent">&amp;amp;<\/span>/);
assert.match(h, /<span class="c-comment">&lt;!-- n --&gt;<\/span>/);

const c = highlight('<style>p, .x { color: #fff; margin: 0 8px !important }\n@media (max-width: 600px) { h1 { top: 1px } }</style>');
assert.match(c, /<span class="c-sel">p, \.x <\/span>/);
assert.match(c, /<span class="c-prop">color<\/span>/);
assert.match(c, /<span class="c-num">#fff<\/span>/);
assert.match(c, /<span class="c-num">8px<\/span>/);
assert.match(c, /<span class="c-at">@media<\/span>/);
assert.match(c, /<span class="c-sel"> h1 <\/span>/); // dentro de @media también hay selectores

const j = highlight('<script>const a = "s"; // n\n</script>');
assert.match(j, /<span class="c-kw">const<\/span>/);
assert.match(j, /<span class="c-comment">\/\/ n<\/span>/);

// 4. El contenido de <script> no se interpreta como HTML.
assert.ok(!/c-tag">div/.test(highlight('<script>x = "</div>";</script>')));

// 5. Hoja de estilo suelta (.css): mismos colores, sin pasar por HTML.
const { highlightCss } = require('./highlight.js');
const sheet = '/* base */\n@media (max-width: 600px) {\n  .a, #b > c { color: #fff; margin: 0 8px !important }\n}\n';
assert.equal(textOf(highlightCss(sheet)), sheet);
assert.match(highlightCss(sheet), /<span class="c-prop">color<\/span>/);
assert.match(highlightCss(sheet), /<span class="c-at">@media<\/span>/);
assert.match(highlightCss('a < b { c: "x<y" }'), /<span class="c-str">"x&lt;y"<\/span>/);
for (let n = 0; n < 200; n++) {
  let s = '';
  for (let k = 0, len = Math.floor(rnd() * 50); k < len; k++) s += alphabet[Math.floor(rnd() * alphabet.length)];
  assert.equal(textOf(highlightCss(s)), s, JSON.stringify(s));
}

// 6. Otros lenguajes (pestañas .js, .json, .txt…): sus colores, sin pasar por HTML.
const { highlightJs, highlightPlain } = require('./highlight.js');
const loose = samples.concat([
  'x = "<' + '/script>"; y = 1',   // un cierre de script dentro de un .js es texto como otro cualquiera
  'const a = "<div>"; // <b>',
  '{"a": [1, "}"]}',
  '`sin cerrar',
  '/* sin cerrar',
  '"sin cerrar\\',
]);
for (const s of loose) {
  assert.equal(textOf(highlightJs(s)), s, JSON.stringify(s));
  assert.equal(textOf(highlightPlain(s)), s, JSON.stringify(s));
}
for (let n = 0; n < 200; n++) {
  let s = '';
  for (let k = 0, len = Math.floor(rnd() * 50); k < len; k++) s += alphabet[Math.floor(rnd() * alphabet.length)];
  assert.equal(textOf(highlightJs(s)), s, JSON.stringify(s));
  assert.equal(textOf(highlightPlain(s)), s, JSON.stringify(s));
}

const script = highlightJs('const a = "x"; // nota');
assert.match(script, /<span class="c-kw">const<\/span>/);
assert.match(script, /<span class="c-str">"x"<\/span>/);
assert.match(script, /<span class="c-comment">\/\/ nota<\/span>/);
// Lo que parece HTML dentro de un .js no se lee como etiquetas.
const tricky = highlightJs('const a = "<div>"; // <b>');
assert.ok(!/c-tag|c-attr/.test(tricky), tricky);
assert.match(tricky, /<span class="c-str">"&lt;div&gt;"<\/span>/);

const json = highlightJs('{"a": true, "n": 1.5}');
assert.match(json, /<span class="c-str">"a"<\/span>/);
assert.match(json, /<span class="c-kw">true<\/span>/);
assert.match(json, /<span class="c-num">1\.5<\/span>/);
// Una llave dentro de una cadena sigue siendo cadena.
assert.match(highlightJs('{"a": [1, "}"]}'), /<span class="c-str">"}"<\/span>/);

// Texto plano: el texto escapado y nada más.
assert.equal(highlightPlain('<b> & "x"'), '&lt;b&gt; &amp; "x"');
assert.equal(highlightPlain(''), '');

console.log('highlight: ok');
