// La tabla de campos por tipo de Propiedades (`assets/propfields.js`), con
// `node crates/temiktli-shell/assets/propfields.test.js`.
'use strict';
const test = require('node:test');
const assert = require('node:assert');
const P = require('./propfields.js');

const shape = (tag) => P.fieldsFor(tag).map((f) => `${f.attr}:${f.kind}`);

test('los campos de cada tipo de elemento', () => {
  const head = ['id:text', 'class:text'];
  assert.deepStrictEqual(shape('a'), [...head, 'href:text', 'target:select', 'title:text']);
  assert.deepStrictEqual(shape('img'), [...head, 'src:text', 'alt:text', 'width:text', 'height:text', 'title:text']);
  assert.deepStrictEqual(shape('input'), [...head, 'name:text', 'type:select', 'value:text', 'placeholder:text', 'required:check', 'disabled:check']);
  assert.deepStrictEqual(shape('button'), [...head, 'name:text', 'type:select', 'value:text', 'disabled:check']);
  // Sin `value`: el texto de un textarea es su contenido; un select no tiene ni value ni placeholder.
  assert.deepStrictEqual(shape('textarea'), [...head, 'name:text', 'placeholder:text', 'required:check', 'disabled:check']);
  assert.deepStrictEqual(shape('select'), [...head, 'name:text', 'required:check', 'disabled:check']);
  assert.deepStrictEqual(shape('form'), [...head, 'action:text', 'method:select']);
  assert.deepStrictEqual(shape('table'), [...head, 'width:text', 'border:text', 'cellpadding:text', 'cellspacing:text']);
  assert.deepStrictEqual(shape('tr'), head);
  for (const cell of ['td', 'th']) {
    assert.deepStrictEqual(shape(cell), [...head, 'width:text', 'colspan:text', 'rowspan:text', 'bgcolor:text']);
  }
  for (const media of ['video', 'audio']) {
    assert.deepStrictEqual(shape(media), [...head, 'src:text', 'controls:check', 'autoplay:check', 'loop:check', 'muted:check', 'width:text', 'height:text']);
  }
  for (const tag of ['source', 'embed', 'iframe']) {
    assert.deepStrictEqual(shape(tag), [...head, 'src:text', 'width:text', 'height:text']);
  }
  assert.deepStrictEqual(shape('link'), [...head, 'href:text']);
  assert.deepStrictEqual(shape('script'), [...head, 'src:text']);
  assert.deepStrictEqual(shape('meta'), [...head, 'name:text', 'content:text']);
  assert.deepStrictEqual(shape('div'), [...head, 'title:text', 'style:text']);
  // Sin id ni clase en html, head y body; como cualquier otro, título y estilo.
  assert.deepStrictEqual(shape('html'), ['title:text', 'style:text']);
  assert.deepStrictEqual(shape('head'), ['title:text', 'style:text']);
  assert.deepStrictEqual(shape('body'), ['title:text', 'style:text']);
});

test('las listas, las sugerencias de archivos y las etiquetas', () => {
  const field = (tag, attr) => P.fieldsFor(tag).find((f) => f.attr === attr);
  assert.strictEqual(field('input', 'type').options.length, 22);
  assert.deepStrictEqual(field('input', 'type').options.slice(0, 3), ['text', 'email', 'password']);
  assert.deepStrictEqual(field('button', 'type').options, ['submit', 'reset', 'button']);
  assert.deepStrictEqual(field('form', 'method').options, ['get', 'post']);
  assert.deepStrictEqual(field('a', 'target').options, ['', '_blank', '_self', '_parent', '_top']);
  assert.strictEqual(field('a', 'href').files, 'all');
  assert.strictEqual(field('img', 'src').files, 'image');
  assert.strictEqual(field('video', 'src').files, 'media');
  assert.strictEqual(field('source', 'src').files, 'media');
  assert.strictEqual(field('form', 'action').files, 'all');
  assert.strictEqual(field('img', 'alt').files, undefined);
  for (const tag of ['a', 'img', 'input', 'td', 'video', 'meta', 'div']) {
    for (const f of P.fieldsFor(tag)) assert.strictEqual(f.label, 'panel.props.f.' + f.attr);
  }
  assert.deepStrictEqual(P.RETAG.map((r) => r.tag), ['p', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'pre']);
  assert.strictEqual(P.RETAG[0].label, 'panel.props.format.p');
  assert.deepStrictEqual(P.ROW_TAGS, ['table', 'tr', 'td', 'th']);
});

test('pintar una lista nunca escribe y elegir escribe tal cual', () => {
  const method = P.fieldsFor('form').find((f) => f.attr === 'method');
  const type = P.fieldsFor('input').find((f) => f.attr === 'type');
  const target = P.fieldsFor('a').find((f) => f.attr === 'target');
  // Un valor que no está en la lista se muestra tal cual, como opción de más.
  assert.deepStrictEqual(P.selectState(method, [['method', 'POST']]), { value: 'POST', extra: 'POST' });
  assert.deepStrictEqual(P.selectState(method, [['method', 'post']]), { value: 'post', extra: null });
  // Sin atributo, el valor por defecto del navegador.
  assert.deepStrictEqual(P.selectState(method, []), { value: 'get', extra: null });
  assert.deepStrictEqual(P.selectState(type, [['class', 'x']]), { value: 'text', extra: null });
  assert.deepStrictEqual(P.selectState(target, []), { value: '', extra: null });
  assert.strictEqual(P.selectWrite(method, 'get'), 'get');
  assert.strictEqual(P.selectWrite(target, '_blank'), '_blank');
  assert.strictEqual(P.selectWrite(target, ''), null);
});

test('las clases se añaden o se quitan de una en una', () => {
  assert.strictEqual(P.toggleClass('a b', 'b'), 'a');
  assert.strictEqual(P.toggleClass('a', 'b'), 'a b');
  assert.strictEqual(P.toggleClass('  a  ', 'a'), null);
  assert.strictEqual(P.toggleClass('', 'c'), 'c');
  assert.strictEqual(P.toggleClass(undefined, 'c'), 'c');
});

test('las sugerencias de archivos', () => {
  const files = [
    { path: 'img', is_dir: true },
    { path: 'img/logo.PNG', is_dir: false },
    { path: 'about.html', is_dir: false },
    { path: 'media/clip.mp4', is_dir: false },
    { path: 'media/song.mp3', is_dir: false },
  ];
  assert.deepStrictEqual(P.suggest(files, 'all'), ['img/logo.PNG', 'about.html', 'media/clip.mp4', 'media/song.mp3']);
  assert.deepStrictEqual(P.suggest(files, 'image'), ['img/logo.PNG']);
  assert.deepStrictEqual(P.suggest(files, 'media'), ['media/clip.mp4', 'media/song.mp3']);
  assert.deepStrictEqual(P.suggest(null, 'all'), []);
  const many = Array.from({ length: 2500 }, (_, i) => ({ path: `p${i}.html`, is_dir: false }));
  assert.strictEqual(P.suggest(many, 'all').length, 2000);
});

test('las sugerencias van relativas a la página, como href_from', () => {
  assert.strictEqual(P.hrefFrom('index.html', 'img/a.png'), 'img/a.png');
  assert.strictEqual(P.hrefFrom('blog/post.html', 'img/logo.png'), '../img/logo.png');
  assert.strictEqual(P.hrefFrom('blog/post.html', 'blog/otra.html'), 'otra.html');
  assert.strictEqual(P.hrefFrom('Templates/base.dwt', 'css/a b.css'), '../css/a%20b.css');
  assert.strictEqual(P.hrefFrom('a/b/c.html', 'a/x(1)#.png'), '../x%281%29%23.png');
  const files = [{ path: 'img/logo.png', is_dir: false }, { path: 'blog/otra.html', is_dir: false }];
  assert.deepStrictEqual(P.suggest(files, 'all', 'blog/post.html'), ['../img/logo.png', 'otra.html']);
  // Desde la carpeta que diga la `<base>`; vacía es la raíz del sitio.
  assert.deepStrictEqual(P.suggest(files, 'all', 'blog/'), ['../img/logo.png', 'otra.html']);
  assert.deepStrictEqual(P.suggest([{ path: 'a b.png' }], 'all', ''), ['a%20b.png']);
});

test('una etiqueta con nombre de propiedad de objeto no rompe nada', () => {
  for (const tag of ['constructor', 'toString', '__proto__', 'hasOwnProperty']) {
    assert.deepStrictEqual(shape(tag), ['id:text', 'class:text', 'title:text', 'style:text'], tag);
  }
});
