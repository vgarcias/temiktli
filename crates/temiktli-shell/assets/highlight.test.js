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

// 7. Sin `opts` el resultado es el de siempre: `<%` es texto, y en un valor entre comillas la
// comilla interior lo descoloca. La cadena se fijó con el coloreador anterior a los bloques de servidor.
assert.equal(
  highlight('<p>a <% x %> b</p><a href="<%= U("x") %>" id=y>t</a>'),
  '<span class="c-punct">&lt;</span><span class="c-tag">p</span><span class="c-punct">&gt;</span>a &lt;% x %&gt; b<span class="c-punct">&lt;/</span><span class="c-tag">p</span><span class="c-punct">&gt;&lt;</span><span class="c-tag">a</span> <span class="c-attr">href</span><span class="c-punct">=</span><span class="c-str">"&lt;%= U("</span><span class="c-attr">x")</span> <span class="c-attr">%</span><span class="c-punct">&gt;</span>" id=y&gt;t<span class="c-punct">&lt;/</span><span class="c-tag">a</span><span class="c-punct">&gt;</span>',
);
assert.equal(highlight('<%= a %>', {}), highlight('<%= a %>'));
assert.equal(highlight('<%= a %>', { server: false }), highlight('<%= a %>'));

// 8. C#.
const { highlightCs, highlightVb } = require('./highlight.js');
const cls = (h, c, text) => assert.ok(h.includes('<span class="' + c + '">' + text + '</span>'), c + ' ' + text + ' en ' + h);
let cs = highlightCs('// a\n/* b */ x');
cls(cs, 'c-comment', '// a'); cls(cs, 'c-comment', '/* b */');
cs = highlightCs('s = "x\\"y"; t = @"a""b"; u = $"{n}"; v = \'c\';');
cls(cs, 'c-str', '"x\\"y"'); cls(cs, 'c-str', '@"a""b"'); cls(cs, 'c-str', '$"{n}"'); cls(cs, 'c-str', "'c'");
cs = highlightCs('class A { void F() { var x = 1; return; } }');
for (const k of ['class', 'void', 'return', 'var']) cls(cs, 'c-kw', k);
assert.ok(!/c-kw">A</.test(cs));
cls(highlightCs('#region X\nint a;'), 'c-doctype', '#region X');
cls(highlightCs('  #if DEBUG'), 'c-doctype', '#if DEBUG');
cls(highlightCs('x = 12.5f;'), 'c-num', '12.5f');
// Un literal verbatim se acaba en su comilla, no en la barra; un «//» dentro de una cadena no comenta.
cs = highlightCs('p = @"C:\\"; q = "a//b";');
cls(cs, 'c-str', '@"C:\\"'); cls(cs, 'c-str', '"a//b"');
assert.ok(!cs.includes('c-comment'));

// 9. VB.
let vb = highlightVb("' nota\nREM otra\nx = 1");
cls(vb, 'c-comment', "' nota"); cls(vb, 'c-comment', 'REM otra');
vb = highlightVb('s = "di ""hola"""');
cls(vb, 'c-str', '"di ""hola"""');
vb = highlightVb('Dim a\nEND SUB\nIf x Then');
for (const k of ['Dim', 'END', 'SUB', 'If', 'Then']) cls(vb, 'c-kw', k);
vb = highlightVb('s = "it\'s" \' c');
cls(vb, 'c-str', '"it\'s"'); cls(vb, 'c-comment', "' c");
assert.equal((vb.match(/c-comment/g) || []).length, 1, 'un apóstrofo dentro de una cadena no abre comentario');
cls(highlightVb('#Region "X"'), 'c-doctype', '#Region "X"');
cls(highlightVb('n = 12.5'), 'c-num', '12.5');

// 10. HTML de servidor.
const srv = (s) => highlight(s, { server: true });
let sv = srv('<a href="<%= U("x") %>">t</a>');
assert.equal((sv.match(/c-server/g) || []).length, 1, sv);
cls(sv, 'c-server', '&lt;%= U("x") %&gt;');
assert.ok(sv.endsWith('<span class="c-punct">&gt;</span>t<span class="c-punct">&lt;/</span><span class="c-tag">a</span><span class="c-punct">&gt;</span>'), sv);
cls(srv('<%-- <b> --%>'), 'c-comment', '&lt;%-- &lt;b&gt; --%&gt;');
cls(srv('<p>a <% x %> b</p>'), 'c-server', '&lt;% x %&gt;');
// Entre atributos, y en un valor sin comillas.
sv = srv('<input <%= Extra %> id=<%= Id %> class="a <%= C %> b">');
assert.equal((sv.match(/c-server/g) || []).length, 3, sv);
cls(sv, 'c-str', '"a '); cls(sv, 'c-str', ' b"');
// Dentro de un script o un style.
sv = srv('<script>var a = <%= V %>;</script><style>a { b: <%= W %> }</style>');
cls(sv, 'c-server', '&lt;%= V %&gt;'); cls(sv, 'c-server', '&lt;%= W %&gt;');
// Sin cerrar: el bloque llega hasta el final; un «%>» dentro de una cadena lo cierra (como en ASP.NET).
cls(srv('<p><% x = 1'), 'c-server', '&lt;% x = 1');
cls(srv('<% a("%>") %>'), 'c-server', '&lt;% a("%&gt;');
cls(srv('<%-- sin cerrar'), 'c-comment', '&lt;%-- sin cerrar');
// El texto visible no cambia, ni con basura; y termina siempre.
const serverSamples = ['<%', '<%-', '<%--', '<%%>', '<a <%', '<a b="<%', "<a b='<%= x'>", '<a b=<%', '<script><%', '<style>a{<%',
  '<%= "%>" %>', '<a href="<%= U("x") %>" <%= A %>>t</a>'];
for (const s of serverSamples.concat(samples)) assert.equal(textOf(srv(s)), s, JSON.stringify(s));
const alphabetS = alphabet.concat(['<%', '%>', '<%=', '<%--', '--%>', '%']);
for (let n = 0; n < 500; n++) {
  let s = '';
  for (let k = 0, len = Math.floor(rnd() * 60); k < len; k++) s += alphabetS[Math.floor(rnd() * alphabetS.length)];
  assert.equal(textOf(srv(s)), s, JSON.stringify(s));
}

// 11. Los lectores de C# y de VB conservan el texto y terminan con cualquier entrada.
const codeSamples = ['', '"', "'", '@"', '$"', '$@"{', '/*', '//', '#', '"\\', "'\\", '@', '`', 'REM', 'rem x', '"a""', '12.', '1e', '0x', '.5', '&H', '&HFF'];
const alphabetC = alphabet.concat(['@"', '$"', '""', '\\', '#', 'REM ', 'Dim ', 'class ', '1.5', '\r\n']);
for (const s of codeSamples) {
  assert.equal(textOf(highlightCs(s)), s, JSON.stringify(s));
  assert.equal(textOf(highlightVb(s)), s, JSON.stringify(s));
}
for (let n = 0; n < 500; n++) {
  let s = '';
  for (let k = 0, len = Math.floor(rnd() * 60); k < len; k++) s += alphabetC[Math.floor(rnd() * alphabetC.length)];
  assert.equal(textOf(highlightCs(s)), s, JSON.stringify(s));
  assert.equal(textOf(highlightVb(s)), s, JSON.stringify(s));
}
// Lo que parece HTML en C# o VB no se lee como etiquetas, y se escapa.
assert.ok(!/c-tag|c-attr/.test(highlightCs('var s = "<b>";')));
cls(highlightVb('s = "<b>"'), 'c-str', '"&lt;b&gt;"');

// 12. Una línea enorme con muchos «#» o «REM» no es cuadrática (startsLine mira hacia atrás sin copiar).
for (const [name, fn, unit] of [['cs', highlightCs, '# '], ['vb', highlightVb, 'rem # ']]) {
  const long = 'x = 1; ' + unit.repeat(100000);
  const t0 = Date.now();
  const out = fn(long);
  assert.equal(textOf(out), long);
  assert.ok(Date.now() - t0 < 2000, name + ' tarda ' + (Date.now() - t0) + ' ms en una línea larga');
}
// Con sangría o a principio de línea sigue siendo una directiva.
cls(highlightCs('\t \n  #if X'), 'c-doctype', '#if X');
cls(highlightVb('a = 1\r\n  #Const X = 1'), 'c-doctype', '#Const X = 1');
assert.ok(!highlightCs('a # b').includes('c-doctype'));
assert.ok(!highlightVb('a = 1 REM no').includes('c-comment'));

// 13. VB: un literal de fecha es un valor, no una directiva ni un montón de símbolos.
cls(highlightVb('d = #1/1/2020#'), 'c-num', '#1/1/2020#');
cls(highlightVb('d = #1/1/2020 3:04:05 PM# + x'), 'c-num', '#1/1/2020 3:04:05 PM#');
cls(highlightVb('#1/1/2020#'), 'c-num', '#1/1/2020#');
cls(highlightVb('#Region "X"'), 'c-doctype', '#Region "X"');
assert.ok(!highlightVb('d = #1/1/2020\nx = 2#').includes('c-num">#1/1/2020'), 'el literal no cruza la línea');
// Un «#1» seguido de muchos blancos sin «#» de cierre tampoco es cuadrático.
{
  const long = 'd = #1' + ' '.repeat(40000) + 'x';
  const t0 = Date.now();
  assert.equal(textOf(highlightVb(long)), long);
  assert.ok(Date.now() - t0 < 200, 'vb tarda ' + (Date.now() - t0) + ' ms con un «#1» sin cerrar');
}

// 14. C#: una cadena interpolada no acaba en una comilla de dentro de sus llaves.
cls(highlightCs('s = $"a {f("b")} c"; t = 1;'), 'c-str', '$"a {f("b")} c"');
cls(highlightCs('s = $"{(x ? "a" : "b")}!"; t = 1;'), 'c-str', '$"{(x ? "a" : "b")}!"');
cls(highlightCs('s = $@"{f("a")} ""q"" "; t'), 'c-str', '$@"{f("a")} ""q"" "');
cls(highlightCs('s = $"{{ no }} {n}"; t'), 'c-str', '$"{{ no }} {n}"');
cls(highlightCs('s = $"{f(\'"\')}"; t'), 'c-str', '$"{f(\'"\')}"');
// Límite: sin cerrar, llega al final de la línea (una cadena normal) o del texto (con llaves abiertas).
cls(highlightCs('s = $"abc\nt'), 'c-str', '$"abc');
assert.equal(textOf(highlightCs('s = $"{f("a"')), 's = $"{f("a"');
// Lo que no es interpolado no cambia: «{» no abre nada.
cls(highlightCs('s = "{f(" + x'), 'c-str', '"{f("');

// 15. PHP: HTML alrededor y, dentro de los bloques, PHP.
const { highlightPhp } = require('./highlight.js');
const ecls = (h, c, text) => cls(h, c, text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;'));
let php = highlightPhp('<h1 class="a"><?php echo $x; // fin ?></h1>');
ecls(php, 'c-tag', 'h1');
ecls(php, 'c-attr', '$x');
ecls(php, 'c-kw', 'echo');
ecls(php, 'c-comment', '// fin ');
ecls(php, 'c-server', '?>');
assert.match(php, /<span class="c-punct">&lt;\/<\/span><span class="c-tag">h1<\/span>/, 'tras el bloque vuelve el HTML');
// Entre atributos, como valor entre comillas y sin ellas: lo que sigue conserva su color.
for (const src of ['<body <?php body_class(); ?> id="b">', '<a href="<?= $u ?>" id="c">', '<a href=<?= $u ?> id="d">']) {
  const h = highlightPhp(src);
  assert.match(h, /<span class="c-attr">id<\/span>/, src);
  assert.equal(textOf(h), src);
}
ecls(highlightPhp('<a href="<?= $u ?>" id="c">'), 'c-attr', '$u');
// `?>` dentro de una cadena no cierra el bloque.
php = highlightPhp('<?php $a = "x ?> y"; $b->c; ?><p>');
ecls(php, 'c-str', '"x ?> y"');
assert.match(php, /<span class="c-tag">p<\/span>/);
// Heredoc (con `?>` dentro y cierre con sangría) y nowdoc.
php = highlightPhp('<?php $s = <<<EOT\n a ?> b\n  EOT;\n$t = <<<\'N\'\n$x\nN;\n?><p>');
ecls(php, 'c-str', '<<<EOT\n a ?> b\n  EOT');
ecls(php, 'c-str', "<<<'N'\n$x\nN");
assert.match(php, /<span class="c-tag">p<\/span>/);
// Mayúsculas, atributos de PHP 8, comentarios con «#» y la declaración XML.
ecls(highlightPhp('<?PHP if ($a) { } ?>'), 'c-kw', 'if');
assert.ok(!highlightPhp('<?php #[Attr] function f() {} ?>').includes('c-comment'), '#[ no es un comentario');
ecls(highlightPhp('<?php # nota\n$a; ?>'), 'c-comment', '# nota');
ecls(highlightPhp('<?xml version="1.0"?><a/>'), 'c-doctype', '<?xml version="1.0"?>');
// Dentro de <style> y <script>.
php = highlightPhp('<style>a { color: <?= $c ?>; }</style><script>var v = <?= json_encode($v) ?>;</script>');
ecls(php, 'c-attr', '$c');
ecls(php, 'c-attr', '$v');
ecls(php, 'c-prop', 'color');
// Invariante y textos raros.
{
  const bits = ['<?php', '<?=', '<?', '?>', '$a', '<<<X\n', 'X;', '"', "'", '/*', '*/', '//', '#', '\n', '<p>', '</p>', ' ', 'echo', '<a href="', '">'];
  let seed = 7;
  const rnd = (n) => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed % n; };
  for (let k = 0; k < 2000; k++) {
    let s = '';
    for (let j = 0; j < 30; j++) s += bits[rnd(bits.length)];
    assert.equal(textOf(highlightPhp(s)), s, JSON.stringify(s));
  }
  const big = '<?php '.repeat(170000) + '// a\n'.repeat(20000);
  const t0 = Date.now();
  assert.equal(textOf(highlightPhp(big)), big);
  assert.ok(Date.now() - t0 < 2000, 'php tarda ' + (Date.now() - t0) + ' ms con 1 MB sin cerrar');
}

console.log('highlight: ok');
