// Qué palabras de una página revisa el corrector (Fase 37): las del texto y las de los atributos
// `alt` y `title`. Nunca etiquetas, script, style, comentarios, bloques de servidor, URL, correos,
// palabras con cifras, ni lo de `translate="no"`, code, pre o kbd. Las posiciones son del texto tal
// cual está escrito, en unidades de JS; las entidades se leen y se conservan al corregir.
// Lo usan la vista de código (sobre el código) y el lienzo (sobre el texto de sus nodos).
'use strict';
(function (root) {
  // Las entidades con nombre que puede llevar una palabra (las de Latin-1 y las tipográficas).
  const NAMES = ('nbsp iexcl cent pound curren yen brvbar sect uml copy ordf laquo not shy reg macr deg plusmn sup2 sup3 ' +
    'acute micro para middot cedil sup1 ordm raquo frac14 frac12 frac34 iquest Agrave Aacute Acirc Atilde Auml Aring ' +
    'AElig Ccedil Egrave Eacute Ecirc Euml Igrave Iacute Icirc Iuml ETH Ntilde Ograve Oacute Ocirc Otilde Ouml times ' +
    'Oslash Ugrave Uacute Ucirc Uuml Yacute THORN szlig agrave aacute acirc atilde auml aring aelig ccedil egrave ' +
    'eacute ecirc euml igrave iacute icirc iuml eth ntilde ograve oacute ocirc otilde ouml divide oslash ugrave ' +
    'uacute ucirc uuml yacute thorn yuml').split(' ');
  const ENTITIES = {
    amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", OElig: 'Œ', oelig: 'œ', Scaron: 'Š', scaron: 'š', Yuml: 'Ÿ',
    ndash: '–', mdash: '—', lsquo: '‘', rsquo: '’', ldquo: '“', rdquo: '”', sbquo: '‚', bdquo: '„', hellip: '…',
    euro: '€', trade: '™', larr: '←', rarr: '→', bull: '•', ensp: ' ', emsp: ' ', thinsp: ' ',
  };
  NAMES.forEach((name, i) => { ENTITIES[name] = String.fromCharCode(160 + i); });

  const ENTITY = /&(#[xX][0-9a-fA-F]{1,6}|#[0-9]{1,7}|[A-Za-z][A-Za-z0-9]{1,30});/y;
  // Una entidad desconocida puede ser una letra: se pone esto en su sitio y la palabra no se revisa.
  const UNKNOWN = '_';

  function entity(text, at) {
    ENTITY.lastIndex = at;
    const m = ENTITY.exec(text);
    if (!m) return null;
    const body = m[1];
    let ch;
    if (body[0] === '#') {
      const n = body[1] === 'x' || body[1] === 'X' ? parseInt(body.slice(2), 16) : parseInt(body.slice(1), 10);
      ch = n > 0 && n <= 0x10ffff ? String.fromCodePoint(n) : UNKNOWN;
    } else ch = Object.prototype.hasOwnProperty.call(ENTITIES, body) ? ENTITIES[body] : UNKNOWN;
    return { ch, len: m[0].length };
  }

  // `text` con las entidades leídas y, por cada unidad del resultado, dónde empieza y acaba en `text`.
  function decode(text) {
    if (text.indexOf('&') < 0) return { out: text, from: null, to: null };
    let out = '';
    const from = [], to = [];
    for (let i = 0; i < text.length;) {
      const e = text[i] === '&' ? entity(text, i) : null;
      const ch = e ? e.ch : text[i], len = e ? e.len : 1;
      for (let k = 0; k < ch.length; k++) { from.push(i); to.push(i + len); }
      out += ch;
      i += len;
    }
    return { out, from, to };
  }

  // Direcciones, correos y dominios sueltos: se tapan antes de partir en palabras.
  const ADDRESS = /(?:\b(?:https?|ftp|file):\/\/|\bmailto:|\bwww\.)[^\s"'<>]+|[^\s"'<>()@]+@[^\s"'<>()@]+\.[^\s"'<>()@]+|(?<![\p{L}\p{N}])[\p{L}\p{N}-]+(?:\.[\p{L}\p{N}-]+)*\.(?:com|org|net|edu|gov|info|io|es|mx|de|fr|it|pl|pt|uk)(?![\p{L}\p{N}])(?:\/[^\s"'<>]*)?/giu;
  // No empieza por una marca suelta: el selector de un emoji (❤️) no es parte de la palabra.
  const WORD = /[\p{L}\p{N}_][\p{L}\p{M}\p{N}_­]*(?:['’.·-][\p{L}\p{M}\p{N}_­]+)*/gu;

  // Las palabras de un texto ya leído (sin etiquetas): [{ start, end, word }], sobre `text`.
  function words(text) {
    const d = decode(text);
    const clean = d.out.replace(ADDRESS, (m) => ' '.repeat(m.length));
    const found = [];
    WORD.lastIndex = 0;
    let m;
    while ((m = WORD.exec(clean))) {
      // Con cifras o `_` es un identificador; con punto, un archivo o una sigla.
      if (/[\p{N}_.]/u.test(m[0]) || !/\p{L}/u.test(m[0])) continue;
      const word = m[0].replace(/­/g, '');
      if (!word || word.length > 100) continue;
      const a = m.index, b = a + m[0].length;
      found.push({ start: d.from ? d.from[a] : a, end: d.to ? d.to[b - 1] : b, word });
    }
    return found;
  }

  const VOID = new Set(['area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta', 'source', 'track', 'wbr', 'param', 'keygen']);
  const RAW = new Set(['script', 'style', 'xmp']);
  const SKIP = new Set(['script', 'style', 'xmp', 'code', 'pre', 'kbd', 'template', 'noscript', 'textarea']);
  // Los que se cierran solos al abrirse otro como ellos.
  const IMPLIED = { li: ['li'], p: ['p'], tr: ['tr', 'td', 'th'], td: ['td', 'th'], th: ['td', 'th'], option: ['option'], dt: ['dt', 'dd'], dd: ['dt', 'dd'] };
  const BLOCK = new Set(['address', 'article', 'aside', 'blockquote', 'div', 'dl', 'fieldset', 'footer', 'form', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'header', 'hr', 'menu', 'nav', 'ol', 'pre', 'section', 'table', 'ul']);
  const STEP = 4096;

  function after(src, mark, from) {
    const i = src.indexOf(mark, from);
    return i < 0 ? src.length : i + mark.length;
  }

  // Los atributos de la etiqueta cuyo nombre acaba en `i`: { attrs: [[nombre, valor, dónde]], end }.
  const ATTR = /[^\s"'<>/=]+/y;
  const SPACE = /[\s/]*/y;
  function attributes(src, i) {
    const attrs = [];
    while (i < src.length) {
      SPACE.lastIndex = i;
      SPACE.exec(src);
      i = SPACE.lastIndex;
      if (src[i] === '>') return { attrs, end: i + 1 };
      if (src.startsWith('<%', i)) { i = after(src, '%>', i + 2); continue; }
      if (src.startsWith('<?', i)) { i = after(src, '?>', i + 2); continue; }
      if (src[i] === '<') return { attrs, end: i };   // etiqueta sin cerrar
      ATTR.lastIndex = i;
      const m = ATTR.exec(src);
      if (!m) { i++; continue; }
      const name = m[0].toLowerCase();
      i = ATTR.lastIndex;
      while (/\s/.test(src[i] || '')) i++;
      if (src[i] !== '=') { attrs.push([name, '', i]); continue; }
      i++;
      while (/\s/.test(src[i] || '')) i++;
      const quote = src[i] === '"' || src[i] === "'" ? src[i] : '';
      let at = i, end;
      if (quote) {
        at = ++i;
        end = i;
        // Un bloque de servidor dentro del valor puede llevar la misma comilla.
        while (end < src.length && src[end] !== quote) {
          if (src.startsWith('<%', end)) end = after(src, '%>', end + 2);
          else if (src.startsWith('<?', end)) end = after(src, '?>', end + 2);
          else end++;
        }
        i = end + 1;
      } else {
        end = i;
        while (end < src.length && !/[\s>]/.test(src[end])) end++;
        i = end;
      }
      attrs.push([name, src.slice(at, end), at]);
    }
    return { attrs, end: src.length };
  }

  // Los bloques de servidor, tapados sin mover las posiciones.
  const hideServer = (s) => (s.indexOf('<') < 0 ? s : s.replace(/<([%?])[\s\S]*?(?:\1>|$)/g, (m) => ' '.repeat(m.length)));

  // Un paso del recorrido desde `st.pos`: un texto, una etiqueta, un comentario o un bloque.
  function step(src, st, emit) {
    const i = st.pos, top = st.stack[st.stack.length - 1];
    const skip = top ? top.skip : false, lang = top ? top.lang : '';
    const text = (from, to, l, attr) => {
      for (const w of words(hideServer(src.slice(from, to)))) emit({ start: from + w.start, end: from + w.end, word: w.word, lang: l, attr });
    };
    if (src[i] === '<') {
      const c = src[i + 1] || '';
      if (src.startsWith('<!--', i)) { st.pos = after(src, '-->', i + 4); return; }
      if (c === '%') { st.pos = after(src, '%>', i + 2); return; }
      if (c === '?') { st.pos = after(src, '?>', i + 2); return; }
      if (c === '!') { st.pos = after(src, '>', i + 2); return; }
      if (c === '/') {
        const m = /^<\/([^\s/>]*)/.exec(src.slice(i, i + 80));
        const name = m ? m[1].toLowerCase() : '';
        for (let k = st.stack.length - 1; k >= 0; k--) if (st.stack[k].name === name) { st.stack = st.stack.slice(0, k); break; }
        st.pos = after(src, '>', i + 2);
        return;
      }
      if (/[A-Za-z]/.test(c)) {
        const m = /^<([^\s/>]+)/.exec(src.slice(i, i + 80));
        const name = m[1].toLowerCase();
        const tag = attributes(src, i + m[0].length);
        while (st.stack.length) {
          const open = st.stack[st.stack.length - 1].name;
          if ((IMPLIED[name] && IMPLIED[name].includes(open)) || (open === 'p' && BLOCK.has(name))) st.stack = st.stack.slice(0, -1);
          else break;
        }
        const parent = st.stack[st.stack.length - 1];
        let own = parent ? parent.lang : '';
        let off = (parent && parent.skip) || SKIP.has(name);
        for (const [attr, value] of tag.attrs) {
          if (attr === 'translate' && value.toLowerCase() === 'no') off = true;
          if (attr === 'lang') {
            if (name === 'html') { st.rootLang = value.trim(); own = ''; }
            else own = value.trim() || 'und';   // vacío: «no se sabe», y no se marca
          }
        }
        if (!off) for (const [attr, value, at] of tag.attrs) if ((attr === 'alt' || attr === 'title') && value) text(at, at + value.length, own, attr);
        st.pos = tag.end;
        if (RAW.has(name)) {
          const close = new RegExp('</' + name + '(?=[\\s/>])', 'ig');
          close.lastIndex = st.pos;
          const found = close.exec(src);
          st.pos = found ? found.index : src.length;
        }
        if (!VOID.has(name)) st.stack = st.stack.concat({ name, lang: own, skip: off });
        return;
      }
    }
    // Texto: hasta la siguiente etiqueta (un `<` suelto es texto).
    let end = src.indexOf('<', i + 1);
    while (end >= 0 && !/[A-Za-z/!?%]/.test(src[end + 1] || '')) end = src.indexOf('<', end + 1);
    if (end < 0) end = src.length;
    st.pos = end;
    if (!skip) text(i, end, lang, null);
  }

  // Un recorrido con puntos de partida guardados: pedir un trozo no vuelve a leer todo lo anterior,
  // y al cambiar el texto solo se olvidan los de después del cambio.
  function session() {
    let src = '';
    const start = () => ({ pos: 0, stack: [], rootLang: '' });
    let marks = [start()];
    return {
      update(next) {
        if (next === src) return;
        // ponytail: compara por tramos; el primer tramo distinto basta para saber desde dónde releer.
        let same = 0;
        const n = Math.min(src.length, next.length);
        while (same + STEP <= n && src.slice(same, same + STEP) === next.slice(same, same + STEP)) same += STEP;
        src = next;
        marks = marks.filter((m) => m.pos === 0 || m.pos < same);
      },
      // Las palabras que tocan [from, to), y el idioma de la página (`<html lang>`).
      words(from, to) {
        let k = marks.length - 1;
        while (k > 0 && marks[k].pos > from) k--;
        const st = { ...marks[k] }, out = [];
        const emit = (w) => { if (w.end > from && w.start < to) out.push(w); };
        while (st.pos < src.length && st.pos < to) {
          if (st.pos >= marks[marks.length - 1].pos + STEP) marks.push({ ...st });
          step(src, st, emit);
        }
        return { words: out, rootLang: st.rootLang };
      },
    };
  }

  const scan = (src, from = 0, to = src.length) => { const s = session(); s.update(src); return s.words(from, to); };

  // La aparición número `nth` (desde 0) de `word` en el texto del elemento que va de `from` a `to`.
  function locate(src, from, word, nth, to = src.length) {
    let seen = 0;
    const st = { pos: 0, stack: [], rootLang: '' };
    let found = null;
    const emit = (w) => { if (!found && !w.attr && w.start >= from && w.end <= to && w.word === word && seen++ === nth) found = w; };
    while (!found && st.pos < Math.min(to, src.length)) step(src, st, emit);
    return found && { start: found.start, end: found.end };
  }

  // Cómo escribir `word` donde estaba `original` (su texto tal cual): lo que allí iba como entidad,
  // sigue como entidad; lo que rompería el HTML, se escribe como tal.
  function encode(original, word, attr) {
    const written = new Map();
    for (let i = original.indexOf('&'); i >= 0; i = original.indexOf('&', i + 1)) {
      const e = entity(original, i);
      if (e && e.ch !== UNKNOWN) written.set(e.ch, original.slice(i, i + e.len));
    }
    const escapes = { '&': '&amp;', '<': '&lt;', '>': '&gt;' };
    if (attr) { escapes['"'] = '&quot;'; escapes["'"] = '&#39;'; }
    return Array.from(word, (ch) => written.get(ch) || escapes[ch] || ch).join('');
  }

  // Las marcas tras un cambio en `at`: las de antes se quedan, las de después se corren `delta` y las
  // que lo tocan se quitan. Evita volver a leer en cada tecla.
  function shift(marks, at, removed, delta) {
    const out = [];
    for (const m of marks) {
      if (m.end < at) out.push(m);
      else if (m.start > at + removed) out.push({ ...m, start: m.start + delta, end: m.end + delta });
    }
    return out;
  }

  root.spellWords = { decode, words, session, scan, locate, encode, shift };
  if (typeof module !== 'undefined') module.exports = root.spellWords;
  return root.spellWords;
})(typeof window !== 'undefined' ? window : globalThis);
