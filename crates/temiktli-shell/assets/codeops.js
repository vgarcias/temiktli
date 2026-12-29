// Comandos de la vista de código: comentar, duplicar línea, mayúsculas, ir a línea, etiquetas y
// llaves. Lógica pura sobre (texto, selección); las teclas, la barra de «Ir a línea» y las
// marcas están en code.html.
//
// Un cambio (`Edit`) es { start, end, text, selStart, selEnd }: sustituir [start, end) del texto
// viejo por `text` y seleccionar [selStart, selEnd) en el nuevo. Una selección (`Sel`) es
// { selStart, selEnd }. `null` quiere decir que no hay nada que hacer.
'use strict';
(function (root) {
  // ---------- Líneas ----------

  // Las líneas que toca la selección [a, b): del principio de la primera al final de la última
  // (sin su salto). Si la selección acaba justo al principio de una línea, esa no cuenta.
  function lineRange(text, a, b) {
    const start = a === 0 ? 0 : text.lastIndexOf('\n', a - 1) + 1;
    let end = text.indexOf('\n', b > a && text[b - 1] === '\n' ? b - 1 : b);
    if (end < 0) end = text.length;
    return { start, end };
  }

  // Copia las líneas de la selección justo debajo; el cursor (o la selección) pasa a la copia.
  function duplicateLines(text, a, b) {
    const r = lineRange(text, a, b);
    const block = text.slice(r.start, r.end);
    const shift = block.length + 1;
    return { start: r.end, end: r.end, text: '\n' + block, selStart: a + shift, selEnd: b + shift };
  }

  // ---------- Mayúsculas y minúsculas ----------

  const WORD = /[\p{L}\p{N}_]/u;

  // Cambia lo seleccionado o, sin selección, la palabra que toca el cursor.
  function changeCase(text, a, b, upper) {
    let s = a, e = b;
    if (a === b) {
      while (s > 0 && WORD.test(text[s - 1])) s--;
      while (e < text.length && WORD.test(text[e])) e++;
    }
    const old = text.slice(s, e);
    const next = upper ? old.toUpperCase() : old.toLowerCase();
    if (next === old) return null;
    // El texto puede cambiar de largo («ß» pasa a «SS»): la selección lo sigue.
    const end = s + next.length;
    return a === b
      ? { start: s, end: e, text: next, selStart: Math.min(a, end), selEnd: Math.min(a, end) }
      : { start: s, end: e, text: next, selStart: s, selEnd: end };
  }

  // ---------- Ir a línea ----------

  function lineCount(text) {
    let n = 1;
    for (let i = text.indexOf('\n'); i >= 0; i = text.indexOf('\n', i + 1)) n++;
    return n;
  }

  // La posición de «línea» o «línea:columna» (las dos desde 1), sin salirse del texto: una línea
  // de más va a la última y una columna de más, al final de su línea. `null` si no es un número.
  function gotoTarget(text, input) {
    const m = /^\s*(\d+)\s*(?::\s*(\d+))?\s*$/.exec(input);
    if (!m) return null;
    const line = Math.min(Math.max(Number(m[1]), 1), lineCount(text));
    let start = 0;
    for (let i = 1; i < line; i++) start = text.indexOf('\n', start) + 1;
    let end = text.indexOf('\n', start);
    if (end < 0) end = text.length;
    const col = m[2] === undefined ? 1 : Math.max(Number(m[2]), 1);
    return Math.min(start + col - 1, end);
  }

  // ---------- Lenguaje de un punto ----------

  // Los signos del comentario HTML van partidos: este archivo se incrusta en una página, y
  // enteros cambiarían cómo lee el navegador el resto del bloque.
  const H_OPEN = '<!' + '--', H_CLOSE = '--' + '>';
  // Las etiquetas vacías, como en complete.js.
  const VOID = new Set('area base br col embed hr img input link meta source track wbr'.split(' '));
  const NAME = /[A-Za-z][\w:.-]*/y;

  // El final (justo tras «>») de la etiqueta que empieza en `i`, sin contar los «>» de dentro de
  // un valor entre comillas; -1 si no se cierra.
  const TAG_STOP = /["'>]/g;
  function tagEnd(text, i) {
    for (let k = i + 1; ;) {
      TAG_STOP.lastIndex = k;
      const m = TAG_STOP.exec(text);
      if (!m) return -1;
      if (m[0] === '>') return m.index + 1;
      k = text.indexOf(m[0], m.index + 1) + 1;
      if (!k) return -1;
    }
  }

  // Lee un HTML de una pasada: sus etiquetas, sus comentarios y sus tramos de CSS y de JS (lo de
  // dentro de cada elemento style y script, que no es HTML). Una etiqueta es { kind, name, start,
  // end, nameStart, nameEnd }, con `kind` 'open', 'close' o 'void' (vacía, o cerrada con «/>») y
  // el nombre en minúsculas. Un comentario o un tramo sin cerrar llega hasta el final, y en una
  // etiqueta a medio escribir se deja de leer.
  // Para la vista de código, que pide lo mismo varias veces, guarda la última lectura: no se cambia.
  let lastScan = null;
  const scan = (text) => drain(scanSteps(text));

  // Lo mismo por pasos: un generador que se para cada `STEP` etiquetas, para no parar el teclado en un
  // archivo enorme, y que devuelve la lectura con sus elementos ya emparejados. Se puede dejar a medias.
  const STEP = 500;
  function* scanSteps(text) {
    if (lastScan && lastScan.text === text) return lastScan.found;
    const found = yield* readTags(text);
    found.elements = yield* pairUp(found.tags);
    if (text.length <= PAIR_LIMIT) lastScan = { text, found };
    return found;
  }

  // De una vez: todos los pasos seguidos.
  function drain(steps) {
    let r = steps.next();
    while (!r.done) r = steps.next();
    return r.value;
  }

  function* readTags(text) {
    const tags = [], comments = [], blocks = [];
    let i = text.indexOf('<'), n = 0;
    while (i >= 0) {
      if (++n % STEP === 0) yield;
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

  const scanTags = (text) => scan(text).tags;

  // Los lenguajes de una pestaña (`base`): 'html' y 'xml' tienen etiquetas y, dentro de ellas,
  // tramos de CSS y de JS; 'css', 'js' y 'json' son enteros de su lenguaje, y 'text' no es de
  // ninguno. Uno que no se conoce se trata como texto, nunca como HTML.
  // 'cs' y 'vb' (C# y Visual Basic) son código entero, sin etiquetas.
  const TAGGED = new Set(['html', 'xml']);
  const KNOWN = new Set(['html', 'xml', 'css', 'js', 'json', 'cs', 'vb', 'text']);
  const baseOf = (base) => (KNOWN.has(base) ? base : 'text');

  // El lenguaje del carácter que está en `pos`: el de la pestaña o, donde hay etiquetas, 'css' o
  // 'js' dentro de un style o de un script.
  function languageAt(text, pos, base) {
    base = baseOf(base);
    if (!TAGGED.has(base)) return base;
    const block = scan(text).blocks.find((b) => b.start <= pos && pos < b.end);
    return block ? block.lang : base;
  }

  // ---------- Etiquetas: pareja, padre e hija ----------

  // Por encima de este tamaño no se busca la pareja de una etiqueta ni se pliega (fold.js): es lo más
  // grande que se ha medido, y leerlo ocupa unos 155 MB.
  const PAIR_LIMIT = 20000000;

  // Cuánto se espera a que pare de escribir antes de leerlo: en un archivo grande, más.
  const settle = (length, ms) => (length > 1000000 ? ms * 4 : ms);

  // Los elementos de un HTML, en el orden en que empiezan: { start, end, open, close }. Un cierre
  // se lleva la apertura más cercana con su nombre; las que quedan sin cierre, como las vacías,
  // ocupan solo su etiqueta. Un cierre sin apertura no cuenta.
  const elements = (text) => scan(text).elements;

  function* pairUp(tags) {
    const out = [], stack = [];
    let n = 0;
    const open = new Map(); // cuántas hay abiertas de cada nombre
    const count = (name, by) => open.set(name, (open.get(name) || 0) + by);
    for (const tag of tags) {
      if (++n % STEP === 0) yield;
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

  // Los nombres de la etiqueta que toca el cursor y de su pareja, como tramos { start, end }:
  // primero el del cursor. `null` si el cursor no está en un nombre o la etiqueta no tiene pareja.
  function matchingTag(text, pos) {
    if (text.length > PAIR_LIMIT) return null;
    const on = (tag) => tag.nameStart <= pos && pos <= tag.nameEnd;
    const name = (tag) => ({ start: tag.nameStart, end: tag.nameEnd });
    for (const el of elements(text)) {
      if (!el.close) continue;
      if (on(el.open)) return [name(el.open), name(el.close)];
      if (on(el.close)) return [name(el.close), name(el.open)];
    }
    return null;
  }

  // ¿Está [a, b) dentro de `el` sin ser `el` entero? Un cursor tiene que estar dentro del todo: en
  // el borde entre dos elementos es del que los contiene.
  const holds = (el, a, b) => (a === b ? el.start < a && a < el.end : el.start <= a && b <= el.end && el.end - el.start > b - a);

  // El elemento más pequeño que contiene la selección.
  function around(list, a, b) {
    let best = null;
    for (const el of list) {
      if (holds(el, a, b) && (!best || el.end - el.start < best.end - best.start)) best = el;
    }
    return best;
  }

  const asSel = (el) => (el ? { selStart: el.start, selEnd: el.end } : null);

  // El elemento más pequeño que contiene la selección y no es ella misma.
  function selectParent(text, a, b) {
    return asSel(around(elements(text), a, b));
  }

  // El primer elemento de dentro de la selección; sin selección, del elemento que rodea al cursor.
  function selectChild(text, a, b) {
    const list = elements(text);
    let from = a, to = b;
    if (a === b) {
      const outer = around(list, a, b);
      if (!outer) return null;
      from = outer.start;
      to = outer.end;
    }
    return asSel(list.find((el) => el.start >= from && el.end <= to && el.end - el.start < to - from));
  }

  // ---------- Comentar y descomentar ----------

  // Recorre el CSS o el JS de [from, to) sin entrar en las cadenas ni en los comentarios: avisa de
  // cada comentario «/* */» con onComment(start, end, closed) y de cada carácter de código con
  // onChar(i, c). `kind` es 'css', 'js', 'cs' o 'vb'. En JS también son cadenas las plantillas y
  // comentarios los de «//» (y en C#, los de «//»). En VB no hay «/* */»: un «'» comenta la línea
  // y la barra invertida no protege nada; en un «@"…"» de C# tampoco.
  function walkCode(text, from, to, kind, onComment, onChar) {
    const js = kind === 'js', slashes = js || kind === 'cs';
    let i = from;
    while (i < to) {
      const c = text[i];
      if (kind === 'vb' && c === "'") {
        const k = text.indexOf('\n', i);
        i = k < 0 || k > to ? to : k;
      } else if (c === '"' || c === "'" || (js && c === '`')) {
        const raw = kind === 'vb' || (kind === 'cs' && c === '"' && text[i - 1] === '@');
        for (i++; i < to && text[i] !== c && (c === '`' || text[i] !== '\n'); i++) if (!raw && text[i] === '\\') i++;
        i++;
      } else if (kind !== 'vb' && c === '/' && text[i + 1] === '*') {
        const k = text.indexOf('*/', i + 2);
        const closed = k >= 0 && k + 2 <= to;
        const end = closed ? k + 2 : to;
        onComment(i, end, closed);
        i = end;
      } else if (slashes && c === '/' && text[i + 1] === '/') {
        const k = text.indexOf('\n', i);
        i = k < 0 || k > to ? to : k;
      } else {
        onChar(i, c);
        i++;
      }
    }
  }

  // Los comentarios «/* */» del CSS de [from, to).
  function cssComments(text, from, to) {
    const out = [];
    walkCode(text, from, to, 'css', (start, end, closed) => out.push({ start, end, closed }), () => {});
    return out;
  }

  // JS y C# («//»), VB («'»): la marca en cada línea no vacía, alineada a la sangría menor; si
  // todas la llevan ya, se quita.
  function toggleLines(text, a, b, lr, mark) {
    const lines = text.slice(lr.start, lr.end).split('\n');
    const indent = (l) => l.length - l.trimStart().length;
    const full = lines.filter((l) => l.trim() !== '');
    const col = a - lr.start;
    const len = mark.length;
    let next, caret;
    if (full.every((l) => l.startsWith(mark, indent(l)))) {
      // El cursor solo importa sin selección, y entonces hay una sola línea.
      const cut = (l) => (l[indent(l) + len] === ' ' ? len + 1 : len);
      next = lines.map((l) => (l.trim() === '' ? l : l.slice(0, indent(l)) + l.slice(indent(l) + cut(l))));
      const at = indent(lines[0]), n = cut(lines[0]);
      caret = col <= at ? col : Math.max(at, col - n);
    } else {
      const min = Math.min(...full.map(indent));
      next = lines.map((l) => (l.trim() === '' ? l : l.slice(0, min) + mark + ' ' + l.slice(min)));
      caret = col >= min ? col + len + 1 : col;
    }
    const out = next.join('\n');
    return a === b
      ? { start: lr.start, end: lr.end, text: out, selStart: lr.start + caret, selEnd: lr.start + caret }
      : { start: lr.start, end: lr.end, text: out, selStart: lr.start, selEnd: lr.start + out.length };
  }

  // Comenta las líneas de la selección o, si ya son un comentario, lo quita. En HTML y en CSS es
  // un solo comentario, del primer carácter de la primera línea al último de la última; en JS,
  // «//» por línea (también en C#; en VB, «'»). Sin selección y con el cursor en un comentario, quita ese comentario entero.
  // Un comentario no puede llevar otro dentro: en ese caso devuelve { error: 'nested' }. Y si las
  // líneas mezclan HTML con parte de un bloque de CSS o de JS, { error: 'mixed' }. En un lenguaje
  // sin comentarios (JSON, texto plano) no se toca nada: { error: 'unsupported' }.
  function toggleComment(text, a, b, base) {
    base = baseOf(base);
    if (base === 'json' || base === 'text') return { error: 'unsupported' };
    const lr = lineRange(text, a, b);
    let s = lr.start, e = lr.end;
    while (s < e && /\s/.test(text[s])) s++;
    while (e > s && /\s/.test(text[e - 1])) e--;
    const blank = s === e;
    if (blank && a !== b) return null;
    const probe = blank ? a : s;
    if (base === 'js' || base === 'cs') return blank ? null : toggleLines(text, a, b, lr, '//');
    if (base === 'vb') return blank ? null : toggleLines(text, a, b, lr, "'");

    let lang = base, spans, open = '/*', close = '*/';
    if (base === 'css') spans = cssComments(text, 0, text.length);
    else {
      const parts = scan(text);
      // Las líneas tienen que estar enteras dentro de un bloque de CSS o de JS, o enteras fuera
      // (aunque lo contengan con sus etiquetas): a medias mezclan dos lenguajes.
      const clean = (x) => (x.start <= s && e <= x.end) || (s < x.start && e > x.end) || e <= x.start || s >= x.end;
      if (!blank && !parts.blocks.every(clean)) return { error: 'mixed' };
      const block = parts.blocks.find((x) => x.start <= probe && probe < x.end);
      lang = block ? block.lang : 'html';
      if (lang === 'js') return blank ? null : toggleLines(text, a, b, lr, '//');
      if (lang === 'css') spans = cssComments(text, block.start, block.end);
      else { spans = parts.comments; open = H_OPEN; close = H_CLOSE; }
    }

    const exact = blank ? undefined : spans.find((c) => c.start === s && c.end === e);
    // Sin selección: el comentario en el que está metido el cursor, o el que cubre toda su línea.
    // Pegado por fuera a un comentario que comparte línea con código no cuenta.
    const inside = (c) => (c.start < a && a < c.end) || (!blank && c.start <= s && e <= c.end);
    const hit = exact || (a === b ? spans.find(inside) : undefined);
    if (hit) {
      // Quitar: los signos y, si lo hay, un espacio a cada lado de lo comentado.
      let from = hit.start + open.length, to = hit.closed ? hit.end - close.length : hit.end;
      if (from < to && text[from] === ' ') from++;
      if (to > from && text[to - 1] === ' ') to--;
      const lead = from - hit.start, gone = lead + (hit.end - to);
      const move = (p) => (p <= hit.start ? p : p < from ? hit.start : p <= to ? p - lead : to - lead + Math.max(0, p - hit.end));
      return {
        start: hit.start, end: hit.end, text: text.slice(from, to),
        selStart: a === b ? move(a) : lr.start, selEnd: a === b ? move(a) : lr.end - gone,
      };
    }
    if (blank) return null;
    if (spans.some((c) => c.start < e && c.end > s) || text.slice(s, e).includes(close)) return { error: 'nested' };
    // Poner: el cursor sigue sobre su letra o, si estaba al final de la línea, al final.
    const lead = open.length + 1, added = lead + close.length + 1;
    const move = (p) => (p < s ? p : p < e ? p + lead : p + added);
    return {
      start: s, end: e, text: open + ' ' + text.slice(s, e) + ' ' + close,
      selStart: a === b ? move(a) : lr.start, selEnd: a === b ? move(a) : lr.end + added,
    };
  }

  // ---------- Equilibrar llaves ----------

  const OPENERS = '([{', CLOSERS = ')]}';

  // Crece la selección hasta el par de (), [] o {} que la rodea: primero lo de dentro del par,
  // después el par con sus signos, después el par siguiente hacia fuera. Solo busca en el bloque
  // del cursor: donde hay etiquetas, lo de dentro del style o del script en que está, o todo lo
  // demás; en los otros lenguajes, el archivo entero. Un cursor está en un par si queda entre sus
  // dos signos.
  function balance(text, a, b, base) {
    base = baseOf(base);
    let from = 0, to = text.length, lang = base;
    if (TAGGED.has(base)) {
      const block = scan(text).blocks.find((x) => x.start <= a && b <= x.end);
      if (block) { from = block.start; to = block.end; lang = block.lang; }
    }
    // Un cierre se lleva la apertura más cercana de su tipo; si no la hay, se pasa por alto.
    const pairs = [], stack = [];
    const onChar = (i, c) => {
      const kind = OPENERS.indexOf(c);
      if (kind >= 0) { stack.push({ i, kind }); return; }
      const shut = CLOSERS.indexOf(c);
      if (shut < 0) return;
      let k = stack.length - 1;
      while (k >= 0 && stack[k].kind !== shut) k--;
      if (k < 0) return;
      pairs.push([stack[k].i, i]);
      stack.length = k;
    };
    // En CSS, JS y JSON los signos de dentro de una cadena o de un comentario no cuentan (JSON se
    // lee como JS). Entre etiquetas y en el texto plano no hay nada que saltar: cuentan todos.
    if (lang === 'css') walkCode(text, from, to, 'css', () => {}, onChar);
    else if (lang === 'js' || lang === 'json') walkCode(text, from, to, 'js', () => {}, onChar);
    else if (lang === 'cs' || lang === 'vb') walkCode(text, from, to, lang, () => {}, onChar);
    else for (let i = from; i < to; i++) onChar(i, text[i]);

    pairs.sort((p, q) => (p[1] - p[0]) - (q[1] - q[0]));
    const size = b - a;
    for (const [o, c] of pairs) {
      if (a === b ? !(o < a && a <= c) : !(o <= a && b <= c + 1)) continue;
      if (o + 1 <= a && b <= c && c - o - 1 > size) return { selStart: o + 1, selEnd: c };
      if (c + 1 - o > size) return { selStart: o, selEnd: c + 1 };
    }
    return null;
  }

  // Insertar una pieza en el cursor: `piece = { before, after, caret }`, con `caret` null o
  // `{ part: 'before' | 'after', at }` (dónde queda el cursor dentro de esa parte). Si la pieza
  // envuelve (`after` no vacío), rodea lo seleccionado; si no, lo sustituye, como al escribir.
  // Devuelve el cambio y dónde dejar el cursor (al final de lo insertado si no hay marca).
  function pieceEdit(text, a, b, piece) {
    const wraps = piece.after !== '';
    const inner = wraps ? text.slice(a, b) : '';
    const out = piece.before + inner + piece.after;
    let caret = a + out.length;
    if (piece.caret && piece.caret.part === 'before') caret = a + piece.caret.at;
    else if (piece.caret) caret = a + piece.before.length + inner.length + piece.caret.at;
    return { start: a, end: b, text: out, caret };
  }

  // El cierre de una llave que se escribe: '{'→'}', '['→']', '('→')'; otro carácter, null.
  const PAIRS = { '{': '}', '[': ']', '(': ')' };
  const pairFor = (ch) => (Object.prototype.hasOwnProperty.call(PAIRS, ch) ? PAIRS[ch] : null);

  root.codeOps = {
    pairFor, lineRange, duplicateLines, changeCase, lineCount, gotoTarget, languageAt, toggleComment,
    PAIR_LIMIT, settle, scan, scanSteps, drain, elements, walkCode, scanTags, matchingTag, selectParent, selectChild, balance, pieceEdit,
  };
  if (typeof module !== 'undefined') module.exports = root.codeOps;
})(typeof window !== 'undefined' ? window : globalThis);
