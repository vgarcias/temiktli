// Los campos por tipo de elemento de Propiedades: qué atributos se ofrecen para cada etiqueta,
// con qué control (texto, lista o casilla) y con qué sugerencias de archivos. Lógica pura; el
// dibujo está en panel.html (`buildProps`). Las etiquetas son claves de idioma.
//
// Un campo es { attr, kind: 'text' | 'select' | 'check', label, options?, def?, files? }:
// `options` y `def` (el valor que el navegador usa sin atributo) en las listas; `files`
// ('all' | 'image' | 'media') en los textos que sugieren archivos del sitio.
'use strict';
(function (root) {
  const label = (attr) => 'panel.props.f.' + attr;
  const text = (attr, files) => (files ? { attr, kind: 'text', label: label(attr), files } : { attr, kind: 'text', label: label(attr) });
  const check = (attr) => ({ attr, kind: 'check', label: label(attr) });
  const select = (attr, options, def) => ({ attr, kind: 'select', label: label(attr), options, def });

  const INPUT_TYPES = ['text', 'email', 'password', 'url', 'tel', 'search', 'number', 'range', 'color', 'date', 'time',
    'datetime-local', 'month', 'week', 'checkbox', 'radio', 'file', 'hidden', 'submit', 'reset', 'button', 'image'];
  const size = () => [text('width'), text('height')];

  const BY_TAG = {
    a: () => [text('href', 'all'), select('target', ['', '_blank', '_self', '_parent', '_top'], ''), text('title')],
    img: () => [text('src', 'image'), text('alt'), ...size(), text('title')],
    input: () => [text('name'), select('type', INPUT_TYPES, 'text'), text('value'), text('placeholder'), check('required'), check('disabled')],
    button: () => [text('name'), select('type', ['submit', 'reset', 'button'], 'submit'), text('value'), check('disabled')],
    textarea: () => [text('name'), text('placeholder'), check('required'), check('disabled')],
    select: () => [text('name'), check('required'), check('disabled')],
    form: () => [text('action', 'all'), select('method', ['get', 'post'], 'get')],
    table: () => [text('width'), text('border'), text('cellpadding'), text('cellspacing')],
    tr: () => [],
    td: () => [text('width'), text('colspan'), text('rowspan'), text('bgcolor')],
    th: () => BY_TAG.td(),
    video: () => [text('src', 'media'), check('controls'), check('autoplay'), check('loop'), check('muted'), ...size()],
    audio: () => BY_TAG.video(),
    source: () => [text('src', 'media'), ...size()],
    embed: () => [text('src', 'all'), ...size()],
    iframe: () => [text('src', 'all'), ...size()],
    link: () => [text('href', 'all')],
    script: () => [text('src', 'all')],
    meta: () => [text('name'), text('content')],
    html: () => [],
    head: () => [],
  };

  /** Los campos de `tag`: `id` y `class` (salvo en html, head y body) y los de su tipo. */
  function fieldsFor(tag) {
    const own = Object.hasOwn(BY_TAG, tag) ? BY_TAG[tag]() : [text('title'), text('style')];
    const head = ['html', 'head', 'body'].includes(tag) ? [] : [text('id'), text('class')];
    return [...head, ...own];
  }

  const valueOf = (attrs, name) => {
    const hit = (attrs || []).find(([n]) => n === name);
    return hit ? hit[1] : null;
  };

  /** Qué opción muestra la lista `field` con estos atributos (pares [nombre, valor]). Un valor
   *  que no está entre las opciones (`POST`) se muestra tal cual como opción de más (`extra`);
   *  sin atributo, el valor por defecto. Pintar nunca escribe. */
  function selectState(field, attrs) {
    const v = valueOf(attrs, field.attr);
    if (v == null) return { value: field.def, extra: null };
    return { value: v, extra: field.options.includes(v) ? null : v };
  }

  /** Lo que manda `SetAttr` al elegir `chosen`: el valor tal cual; la opción vacía lo quita. */
  function selectWrite(field, chosen) {
    return chosen === '' ? null : chosen;
  }

  /** `current` con la clase `name` añadida o, si ya estaba, quitada; `null` si no queda ninguna. */
  function toggleClass(current, name) {
    const list = (current || '').split(/\s+/).filter(Boolean);
    const next = list.includes(name) ? list.filter((c) => c !== name) : [...list, name];
    return next.length ? next.join(' ') : null;
  }

  const IMAGE = ['png', 'jpg', 'jpeg', 'gif', 'webp', 'svg', 'avif', 'ico', 'bmp'];
  const MEDIA = ['mp4', 'webm', 'ogg', 'ogv', 'mov', 'm4v', 'mp3', 'wav', 'oga', 'm4a', 'aac', 'flac', 'opus'];
  const MAX_SUGGESTIONS = 2000;

  /** El `href` que enlaza desde el archivo del sitio `from` al archivo del sitio `target`:
   *  relativo, con `../` si hace falta y `%XX` en lo que rompería la URL. Es `relink::href_from`
   *  de Rust; las dos tienen que dar lo mismo. */
  function hrefFrom(from, target) {
    const dirs = from.split('/').slice(0, -1);
    const parts = target.split('/');
    let common = 0;
    while (common < dirs.length && common < parts.length - 1 && dirs[common].toLowerCase() === parts[common].toLowerCase()) common++;
    const rel = [...Array(dirs.length - common).fill('..'), ...parts.slice(common)].join('/');
    return rel.replace(/[ #?%"<>()']/g, (c) => '%' + c.charCodeAt(0).toString(16).toUpperCase().padStart(2, '0'));
  }

  /** Las rutas de los archivos (no carpetas) de `files` que encajan con `kind`, como mucho 2000,
   *  escritas desde la página `docPath` (ruta del sitio) si se da. */
  function suggest(files, kind, docPath) {
    const ext = (p) => (p.includes('.') ? p.slice(p.lastIndexOf('.') + 1).toLowerCase() : '');
    const fits = kind === 'image' ? (p) => IMAGE.includes(ext(p)) : kind === 'media' ? (p) => MEDIA.includes(ext(p)) : () => true;
    return (files || []).filter((f) => !f.is_dir && fits(f.path)).map((f) => (docPath ? hrefFrom(docPath, f.path) : f.path)).slice(0, MAX_SUGGESTIONS);
  }

  /** Formato: las etiquetas entre las que cambia un bloque, con su nombre. */
  const RETAG = ['p', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'pre'].map((tag) => ({ tag, label: 'panel.props.format.' + tag }));
  /** Dónde se ofrece «+ Fila». */
  const ROW_TAGS = ['table', 'tr', 'td', 'th'];

  root.propFields = { fieldsFor, selectState, selectWrite, toggleClass, suggest, hrefFrom, RETAG, ROW_TAGS };
  if (typeof module !== 'undefined') module.exports = root.propFields;
})(typeof window !== 'undefined' ? window : globalThis);
