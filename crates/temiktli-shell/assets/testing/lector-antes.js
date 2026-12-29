// El lector de antes de leer por pasos, tal cual, para comparar.
'use strict';
const H_OPEN = '<!' + '--', H_CLOSE = '--' + '>';
const VOID = new Set('area base br col embed hr img input link meta source track wbr'.split(' '));
const NAME = /[A-Za-z][\w:.-]*/y;

function tagEnd(text, i) {
  let quote = '';
  for (let k = i + 1; k < text.length; k++) {
    const c = text[k];
    if (quote) { if (c === quote) quote = ''; }
    else if (c === '"' || c === "'") quote = c;
    else if (c === '>') return k + 1;
  }
  return -1;
}

function readTags(text) {
  const tags = [], comments = [], blocks = [];
  let i = text.indexOf('<');
  while (i >= 0) {
    let next = i + 1;
    if (text.startsWith(H_OPEN, i)) {
      const k = text.indexOf(H_CLOSE, i + H_OPEN.length);
      next = k < 0 ? text.length : k + H_CLOSE.length;
      comments.push({ start: i, end: next, closed: k >= 0 });
    } else if (text[i + 1] === '!' || text[i + 1] === '?') {
      const k = text.indexOf('>', i);
      if (k < 0) break;
      next = k + 1;
    } else {
      const closing = text[i + 1] === '/';
      NAME.lastIndex = i + (closing ? 2 : 1);
      const m = NAME.exec(text);
      if (m) {
        const end = tagEnd(text, i);
        if (end < 0) break;
        const name = m[0].toLowerCase();
        const kind = closing ? 'close' : VOID.has(name) || text[end - 2] === '/' ? 'void' : 'open';
        tags.push({ kind, name, start: i, end, nameStart: m.index, nameEnd: m.index + m[0].length });
        next = end;
        if (kind === 'open' && (name === 'style' || name === 'script')) {
          const shut = new RegExp('</' + name + '(?=[\\s>/])', 'gi');
          shut.lastIndex = end;
          const c = shut.exec(text);
          next = c ? c.index : text.length;
          blocks.push({ lang: name === 'style' ? 'css' : 'js', start: end, end: next });
        }
      }
    }
    i = text.indexOf('<', next);
  }
  return { tags, comments, blocks };
}

function pairUp(tags) {
  const out = [], stack = [];
  const open = new Map(); // cuántas hay abiertas de cada nombre
  const count = (name, by) => open.set(name, (open.get(name) || 0) + by);
  for (const tag of tags) {
    if (tag.kind === 'close') {
      if (!open.get(tag.name)) continue;
      let k = stack.length - 1;
      while (stack[k].open.name !== tag.name) k--;
      for (let i = k; i < stack.length; i++) count(stack[i].open.name, -1);
      stack[k].close = tag;
      stack[k].end = tag.end;
      stack.length = k;
    } else {
      const el = { start: tag.start, end: tag.end, open: tag, close: null };
      out.push(el);
      if (tag.kind === 'open') { stack.push(el); count(tag.name, 1); }
    }
  }
  return out;
}

// Textos al azar, siempre los mismos, con lo que tuerce a un lector de etiquetas.
function random(start) {
  let seed = start;
  const rnd = (n) => { seed = (Math.imul(seed, 1103515245) + 12345) >>> 0; return Math.floor((seed / 4294967296) * n); };
  const PARTS = ['<div>', '</div>', '<p class="a>b">', '</p>', '<br>', '<b/>', "<i t='", "'>", '"', '\n', '\n', '\n', ' x ', '<!--', '-->', '<style>', '</style>',
    '<SCRIPT>', '</script >', '<', '>', '<% if (a < b) { %>', '<!DOCTYPE html>', '<?xml', '<asp:Label ID="a" />', '</', '<a\n', 'ñ👩‍💻'];
  const text = (n) => Array.from({ length: rnd(n) }, () => PARTS[rnd(PARTS.length)]).join('');
  return { rnd, text };
}

module.exports = { readTags, pairUp, random };
