// Coloreado de sintaxis para la vista de código: HTML (con CSS dentro de <style> y JavaScript
// dentro de <script>, y con bloques de servidor <% … %> si se pide, o de PHP), y hojas de estilo,
// JavaScript, JSON, C# o Visual Basic sueltos. Convierte texto en HTML
// escapado con <span class="c-…">.
// Invariante: el texto visible del resultado es exactamente el texto de entrada.
'use strict';
(function (root) {
  const esc = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

  // Acumula tramos contiguos de la misma clase para no generar un <span> por carácter.
  function makeSink() {
    let out = '', cls = null, buf = '';
    const flush = () => {
      if (!buf) return;
      out += cls ? '<span class="' + cls + '">' + esc(buf) + '</span>' : esc(buf);
      buf = '';
    };
    return {
      put(c, text) {
        if (!text) return;
        if (c !== cls) { flush(); cls = c; }
        buf += text;
      },
      done() { flush(); return out; },
    };
  }

  // Búsqueda "pegajosa": coincidencia de `re` exactamente en la posición `i`.
  function at(re, src, i) {
    re.lastIndex = i;
    return re.exec(src);
  }

  const RE = {
    ws: /\s+/y,
    tagName: /[^\s\/>]+/y,
    attrName: /[^\s\/>=]+/y,
    unquoted: /[^\s>]+/y,
    entity: /&(#x[0-9a-f]+|#\d+|\w+);/iy,
    ident: /[-\w]+/y,
    num: /-?(\d+\.?\d*|\.\d+)(%|[a-z]+)?/iy,
    hex: /#[0-9a-f]{3,8}\b/iy,
    fn: /[-\w]+(?=\()/y,
    at: /@[-\w]+/y,
    jsNum: /0x[0-9a-f_]+|\d[\d_.]*(e[+-]?\d+)?n?/iy,
    jsWord: /[A-Za-z_$][\w$]*/y,
    phpVar: /\$+[A-Za-z_\x80-\uffff][\w\x80-\uffff]*/y,
    phpWord: /[A-Za-z_\x80-\uffff][\w\x80-\uffff]*/y,
    heredoc: /<<<[ \t]*(["']?)([A-Za-z_]\w*)\1\r?\n/y,
  };

  function quoted(src, i) {
    const q = src[i];
    let j = i + 1;
    while (j < src.length && src[j] !== q) j += src[j] === '\\' ? 2 : 1;
    return Math.min(j + 1, src.length);
  }

  // ---------- CSS ----------
  const CSS_NESTING = /^@(media|supports|layer|container)\b/i;

  function css(src, sink) {
    const n = src.length;
    const stack = []; // 'rules' (selectores) o 'decls' (propiedades)
    let prelude = 0, inValue = false, i = 0;
    const mode = () => stack[stack.length - 1] || 'rules';
    while (i < n) {
      const c = src[i];
      if (c === '/' && src[i + 1] === '*') {
        const e = src.indexOf('*/', i + 2);
        const end = e < 0 ? n : e + 2;
        sink.put('c-comment', src.slice(i, end)); i = end; continue;
      }
      if (c === '"' || c === "'") {
        const end = quoted(src, i);
        sink.put('c-str', src.slice(i, end)); i = end; continue;
      }
      if (c === '{') {
        const head = src.slice(prelude, i).trim();
        stack.push(CSS_NESTING.test(head) ? 'rules' : 'decls');
        sink.put('c-punct', c); i++; prelude = i; inValue = false; continue;
      }
      if (c === '}') {
        stack.pop(); inValue = false;
        sink.put('c-punct', c); i++; prelude = i; continue;
      }
      if (c === ';') {
        inValue = false; sink.put('c-punct', c); i++;
        if (mode() === 'rules') prelude = i;
        continue;
      }
      let m;
      if (mode() === 'decls') {
        if (!inValue) {
          if (c === ':') { inValue = true; sink.put('c-punct', c); i++; continue; }
          if ((m = at(RE.ident, src, i))) { sink.put('c-prop', m[0]); i += m[0].length; continue; }
        } else {
          if ((m = at(RE.hex, src, i)) || (m = at(RE.num, src, i))) { sink.put('c-num', m[0]); i += m[0].length; continue; }
          if (c === '!') { sink.put('c-at', '!'); i++; continue; }
          if ((m = at(RE.fn, src, i))) { sink.put('c-fn', m[0]); i += m[0].length; continue; }
          if ((m = at(RE.ident, src, i))) { sink.put('', m[0]); i += m[0].length; continue; }
        }
        sink.put('', c); i++; continue;
      }
      // Selectores y cabeceras de at-rules
      if ((m = at(RE.at, src, i))) { sink.put('c-at', m[0]); i += m[0].length; continue; }
      const isAtPrelude = src.slice(prelude, i).trimStart().startsWith('@');
      let j = i + 1;
      while (j < n && !'{};"\'/@'.includes(src[j])) j++;
      sink.put(isAtPrelude ? '' : 'c-sel', src.slice(i, j)); i = j;
    }
  }

  // ---------- JavaScript (sencillo: comentarios, cadenas, números y palabras clave) ----------
  const JS_KEYWORDS = new Set(('const let var function return if else for while do switch case break ' +
    'continue new this class extends import export from default try catch finally throw async await ' +
    'typeof instanceof in of null true false undefined void delete yield static super').split(' '));

  function js(src, sink) {
    const n = src.length;
    let i = 0, m;
    while (i < n) {
      const c = src[i];
      if (c === '/' && src[i + 1] === '/') {
        let e = src.indexOf('\n', i); if (e < 0) e = n;
        sink.put('c-comment', src.slice(i, e)); i = e; continue;
      }
      if (c === '/' && src[i + 1] === '*') {
        const e = src.indexOf('*/', i + 2); const end = e < 0 ? n : e + 2;
        sink.put('c-comment', src.slice(i, end)); i = end; continue;
      }
      if (c === '"' || c === "'" || c === '`') {
        const end = quoted(src, i);
        sink.put('c-str', src.slice(i, end)); i = end; continue;
      }
      if ((m = at(RE.jsNum, src, i))) { sink.put('c-num', m[0]); i += m[0].length; continue; }
      if ((m = at(RE.jsWord, src, i))) {
        sink.put(JS_KEYWORDS.has(m[0]) ? 'c-kw' : '', m[0]); i += m[0].length; continue;
      }
      sink.put('', c); i++;
    }
  }

  // ---------- C# ----------
  const CS_KEYWORDS = new Set(('abstract as base bool break byte case catch char checked class const continue ' +
    'decimal default delegate do double else enum event explicit extern false finally fixed float for foreach ' +
    'goto if implicit in int interface internal is lock long namespace new null object operator out override ' +
    'params private protected public readonly ref return sbyte sealed short sizeof stackalloc static string ' +
    'struct switch this throw true try typeof uint ulong unchecked unsafe ushort using virtual void volatile ' +
    'while var async await get set value nameof when partial yield').split(' '));
  const CS_NUM = /0x[0-9a-f_]+[ul]*|0b[01_]+[ul]*|(\d[\d_]*(\.\d[\d_]*)?|\.\d[\d_]*)(e[+-]?\d+)?[fdmul]*/iy;
  const CS_PREFIX = /[$@]{1,2}(?=")/y;
  const WORD = /[\p{L}_][\p{L}\p{N}_]*/uy;

  // ¿Está `i` en la primera columna con contenido de su línea (solo espacios antes)?
  // Recorre hacia atrás solo los espacios y tabuladores que hay justo antes, sin copiar nada:
  // en una línea enorme con muchos «#» no es cuadrático.
  function startsLine(src, i) {
    let j = i - 1;
    while (j >= 0 && (src[j] === ' ' || src[j] === '\t')) j--;
    return j < 0 || src[j] === '\n';
  }

  // Fin (exclusivo) de la línea que contiene a `i`, sin su salto.
  function lineEnd(src, i) {
    const e = src.indexOf('\n', i);
    return e < 0 ? src.length : e;
  }

  // Fin de una cadena que abre `src[i]` (= `q`). Con `doubled`, la comilla doble `""` sigue dentro
  // de la cadena; con `escapes`, la barra invertida protege el carácter siguiente. Si no es
  // verbatim (`multiline` falso), una cadena sin cerrar acaba en el salto de línea.
  function stringEnd(src, i, q, escapes, doubled, multiline) {
    const n = src.length;
    let j = i + 1;
    while (j < n) {
      const d = src[j];
      if (d === q) {
        if (doubled && src[j + 1] === q) { j += 2; continue; }
        return j + 1;
      }
      if (d === '\n' && !multiline) return j;
      j += escapes && d === '\\' ? 2 : 1;
    }
    return n;
  }

  // Fin de una cadena interpolada que abre `src[i]` (la comilla, tras el `$`): las comillas de
  // dentro de las llaves (`$"{f("a")}"`) no la cierran, y «{{» es una llave literal. Sin cerrar,
  // llega al final del texto con llaves abiertas, o de la línea sin ellas (salvo verbatim).
  function interpolatedEnd(src, i, verbatim) {
    const n = src.length;
    let j = i + 1;
    while (j < n) {
      const d = src[j];
      if (d === '"') {
        if (verbatim && src[j + 1] === '"') { j += 2; continue; }
        return j + 1;
      }
      if (d === '\n' && !verbatim) return j;
      if (d === '{') {
        if (src[j + 1] === '{') { j += 2; continue; }
        j = holeEnd(src, j + 1);
        continue;
      }
      j += !verbatim && d === '\\' ? 2 : 1;
    }
    return n;
  }

  // Fin (exclusivo, tras la «}») del hueco de una interpolación cuyo contenido empieza en `j`.
  function holeEnd(src, j) {
    const n = src.length;
    let depth = 1;
    while (j < n) {
      const d = src[j];
      if (d === '"' || d === "'") { j = stringEnd(src, j, d, true, false, false); continue; }
      if (d === '{') depth++;
      else if (d === '}' && --depth === 0) return j + 1;
      j++;
    }
    return n;
  }

  function cs(src, sink) {
    const n = src.length;
    let i = 0, m;
    while (i < n) {
      const c = src[i];
      if (c === '/' && src[i + 1] === '/') {
        const e = lineEnd(src, i);
        sink.put('c-comment', src.slice(i, e)); i = e; continue;
      }
      if (c === '/' && src[i + 1] === '*') {
        const e = src.indexOf('*/', i + 2); const end = e < 0 ? n : e + 2;
        sink.put('c-comment', src.slice(i, end)); i = end; continue;
      }
      if (c === '#' && startsLine(src, i)) {
        const e = lineEnd(src, i);
        sink.put('c-doctype', src.slice(i, e)); i = e; continue;
      }
      // Cadenas: «@"…"» (verbatim, con «""»), «$"…"» (interpolada, entera) y «$@"…"».
      if ((c === '$' || c === '@') && (m = at(CS_PREFIX, src, i))) {
        const verbatim = m[0].includes('@');
        const q = i + m[0].length;
        const end = m[0].includes('$') ? interpolatedEnd(src, q, verbatim) : stringEnd(src, q, '"', !verbatim, verbatim, verbatim);
        sink.put('c-str', src.slice(i, end)); i = end; continue;
      }
      if (c === '"' || c === "'") {
        const end = stringEnd(src, i, c, true, false, false);
        sink.put('c-str', src.slice(i, end)); i = end; continue;
      }
      if ((m = at(CS_NUM, src, i))) { sink.put('c-num', m[0]); i += m[0].length; continue; }
      if ((m = at(WORD, src, i))) {
        sink.put(CS_KEYWORDS.has(m[0]) ? 'c-kw' : '', m[0]); i += m[0].length; continue;
      }
      sink.put('', c); i++;
    }
  }

  // ---------- Visual Basic ----------
  const VB_KEYWORDS = new Set(('addhandler addressof alias and andalso as async await boolean byref byte byval call ' +
    'case catch cbool cbyte cchar cdate cdbl cdec char cint class clng cobj const continue csbyte cshort csng ' +
    'cstr ctype cuint culong cushort date decimal declare default delegate dim directcast do double each else ' +
    'elseif end endif enum erase error event exit false finally for friend function get gettype global gosub ' +
    'goto handles if implements imports in inherits integer interface is isnot let lib like long loop me mod ' +
    'module mustinherit mustoverride mybase myclass namespace narrowing new next not nothing notinheritable ' +
    'notoverridable object of on operator option optional or orelse overloads overridable overrides paramarray ' +
    'partial private property protected public raiseevent readonly redim removehandler resume return sbyte ' +
    'select set shadows shared short single static step stop string structure sub synclock then throw to true ' +
    'try trycast typeof uinteger ulong ushort using variant wend when while widening with withevents ' +
    'writeonly xor yield').split(' '));
  const VB_NUM = /(&h[0-9a-f_]+|&o[0-7_]+|(\d[\d_]*(\.\d[\d_]*)?|\.\d[\d_]*)(e[+-]?\d+)?)(us|ui|ul|[silfdr%&@!#])?/iy;

  // Literal de fecha: «#1/1/2020#», «#1/1/2020 3:04:05 PM#» (en una sola línea). Los tramos van
  // acotados: un «#1» seguido de miles de blancos sin cierre no hace retroceder sin fin.
  const VB_DATE = /#[ \t]{0,8}\d[\d\/:.\- \t]{0,40}(?:[ap]m)?[ \t]{0,8}#/iy;

  function vb(src, sink) {
    const n = src.length;
    let i = 0, m;
    while (i < n) {
      const c = src[i];
      if (c === "'") {
        const e = lineEnd(src, i);
        sink.put('c-comment', src.slice(i, e)); i = e; continue;
      }
      if (c === '#' && (m = at(VB_DATE, src, i))) { sink.put('c-num', m[0]); i += m[0].length; continue; }
      if (c === '#' && startsLine(src, i)) {
        const e = lineEnd(src, i);
        sink.put('c-doctype', src.slice(i, e)); i = e; continue;
      }
      if (c === '"') {
        const end = stringEnd(src, i, '"', false, true, false);
        sink.put('c-str', src.slice(i, end)); i = end; continue;
      }
      if ((m = at(VB_NUM, src, i))) { sink.put('c-num', m[0]); i += m[0].length; continue; }
      if ((m = at(WORD, src, i))) {
        const word = m[0].toLowerCase();
        // «REM» comenta la línea cuando es lo primero que hay en ella.
        if (word === 'rem' && startsLine(src, i)) {
          const e = lineEnd(src, i);
          sink.put('c-comment', src.slice(i, e)); i = e; continue;
        }
        sink.put(VB_KEYWORDS.has(word) ? 'c-kw' : '', m[0]); i += m[0].length; continue;
      }
      sink.put('', c); i++;
    }
  }

  // ---------- Bloques de servidor (<% … %>) ----------
  // Un bloque llega hasta el primer «%>» (aunque esté dentro de una cadena, como lo lee ASP.NET) o,
  // si no se cierra, hasta el final. `<%-- … --%>` es un comentario de servidor.
  const isServerAt = (src, i) => src.charCodeAt(i) === 60 && src.charCodeAt(i + 1) === 37; // «<%»
  function serverEnd(src, i) {
    const comment = src.startsWith('<%--', i);
    const e = src.indexOf(comment ? '--%>' : '%>', i + 2);
    return e < 0 ? src.length : e + (comment ? 4 : 2);
  }
  function putServer(src, i, sink) {
    const end = serverEnd(src, i);
    sink.put(src.startsWith('<%--', i) ? 'c-comment' : 'c-server', src.slice(i, end));
    return end;
  }

  const ASP = { at: isServerAt, put: putServer, find: (src, i) => src.indexOf('<%', i) };

  // ---------- Bloques de PHP (<?php … ?>, <?= … ?> y <? … ?>) ----------
  const PHP_KEYWORDS = new Set(('abstract and array as break callable case catch class clone const continue declare default ' +
    'do echo else elseif empty enddeclare endfor endforeach endif endswitch endwhile enum extends false final finally fn ' +
    'for foreach function global goto if implements include include_once instanceof insteadof interface isset list match ' +
    'namespace new null or print private protected public readonly require require_once return static switch throw ' +
    'trait true try unset use var while xor yield self parent').split(' '));
  const PHP_OPEN = /<\?(php\b|=)?/iy;
  const isXmlAt = (src, i) => /^<\?xml[\s?]/i.test(src.slice(i, i + 6));
  const isPhpAt = (src, i) => src.charCodeAt(i) === 60 && src.charCodeAt(i + 1) === 63 && !isXmlAt(src, i); // «<?»
  function findPhp(src, i) {
    let k = src.indexOf('<?', i);
    while (k >= 0 && isXmlAt(src, k)) k = src.indexOf('<?', k + 2);
    return k;
  }
  // Pinta el bloque que empieza en `i` y devuelve dónde acaba: tras su «?>» o, sin él, al final.
  // «?>» lo cierra también dentro de un comentario de línea, pero no en una cadena ni en «/* */».
  function putPhp(src, i, sink) {
    const n = src.length;
    let m = at(PHP_OPEN, src, i);
    sink.put('c-server', m[0]);
    i += m[0].length;
    while (i < n) {
      const c = src[i];
      if (c === '?' && src[i + 1] === '>') { sink.put('c-server', '?>'); return i + 2; }
      if ((c === '/' && src[i + 1] === '/') || (c === '#' && src[i + 1] !== '[')) {
        let e = i;
        while (e < n && src[e] !== '\n' && !(src[e] === '?' && src[e + 1] === '>')) e++;
        sink.put('c-comment', src.slice(i, e)); i = e; continue;
      }
      if (c === '/' && src[i + 1] === '*') {
        const e = src.indexOf('*/', i + 2); const end = e < 0 ? n : e + 2;
        sink.put('c-comment', src.slice(i, end)); i = end; continue;
      }
      if (c === '"' || c === "'" || c === '`') {
        const end = quoted(src, i);
        sink.put('c-str', src.slice(i, end)); i = end; continue;
      }
      if (c === '<' && (m = at(RE.heredoc, src, i))) {
        // Su cierre es el nombre al principio de una línea, con o sin sangría.
        const close = new RegExp('\\n[ \\t]*' + m[2] + '\\b', 'g');
        close.lastIndex = i + m[0].length - 1;
        const e = close.exec(src);
        const end = e ? e.index + e[0].length : n;
        sink.put('c-str', src.slice(i, end)); i = end; continue;
      }
      if (c === '$' && (m = at(RE.phpVar, src, i))) { sink.put('c-attr', m[0]); i += m[0].length; continue; }
      if ((m = at(RE.jsNum, src, i))) { sink.put('c-num', m[0]); i += m[0].length; continue; }
      if ((m = at(RE.phpWord, src, i))) {
        sink.put(PHP_KEYWORDS.has(m[0].toLowerCase()) ? 'c-kw' : '', m[0]); i += m[0].length; continue;
      }
      sink.put('', c); i++;
    }
    return n;
  }
  const PHP = { at: isPhpAt, put: putPhp, find: findPhp };

  // El contenido de un style o un script con bloques de código (`code`): cada tramo, con su lenguaje.
  function withCode(body, sink, read, code) {
    let from = 0, i = code.find(body, 0);
    while (i >= 0) {
      read(body.slice(from, i), sink);
      from = code.put(body, i, sink);
      i = code.find(body, from);
    }
    read(body.slice(from), sink);
  }

  // Un valor entre comillas que puede llevar bloques de código dentro (con sus propias comillas).
  function codeQuoted(src, i, sink, code) {
    const n = src.length, q = src[i];
    let j = i + 1, from = i;
    while (j < n && src[j] !== q) {
      if (code.at(src, j)) {
        sink.put('c-str', src.slice(from, j));
        j = from = code.put(src, j, sink);
      } else {
        j += src[j] === '\\' ? 2 : 1;
      }
    }
    j = Math.min(j + 1, n);
    if (from < j) sink.put('c-str', src.slice(from, j));
    return j;
  }

  // ---------- HTML ----------
  // `code`: los bloques de código de servidor que puede haber (`ASP`, `PHP`) o `null`. Entre vuelta y
  // vuelta del bucle no se recuerda nada: se puede empezar en cualquier `i` en que esté una de ellas, y sale
  // lo mismo. `stop(i)` se llama en las que caen a principio de línea, y con `true` se deja ahí. Devuelve
  // dónde acaba.
  function html(src, sink, code, i = 0, stop = null) {
    const n = src.length;
    let m;
    while (i < n) {
      if (stop && (i === 0 || src[i - 1] === '\n') && stop(i)) return i;
      const c = src[i];
      if (code && code.at(src, i)) { i = code.put(src, i, sink); continue; }
      if (src.startsWith('<!--', i)) {
        const e = src.indexOf('-->', i + 4); const end = e < 0 ? n : e + 3;
        sink.put('c-comment', src.slice(i, end)); i = end; continue;
      }
      if (c === '<' && (src[i + 1] === '!' || src[i + 1] === '?')) {
        const e = src.indexOf('>', i); const end = e < 0 ? n : e + 1;
        sink.put('c-doctype', src.slice(i, end)); i = end; continue;
      }
      if (c === '<' && /[A-Za-z\/]/.test(src[i + 1] || '')) {
        let j = i + 1;
        const closing = src[j] === '/';
        if (closing) j++;
        if (!(m = at(RE.tagName, src, j))) { sink.put('', c); i++; continue; }
        sink.put('c-punct', closing ? '</' : '<');
        sink.put('c-tag', m[0]);
        j += m[0].length;
        const tag = m[0].toLowerCase();
        let selfClosed = false;
        while (j < n) {
          if (code && code.at(src, j)) { j = code.put(src, j, sink); continue; }
          if ((m = at(RE.ws, src, j))) { sink.put('', m[0]); j += m[0].length; continue; }
          const ch = src[j];
          if (ch === '>') { sink.put('c-punct', '>'); j++; break; }
          if (ch === '/') {
            if (src[j + 1] === '>') { sink.put('c-punct', '/>'); j += 2; selfClosed = true; break; }
            sink.put('c-punct', '/'); j++; continue;
          }
          if (ch === '=') { sink.put('c-punct', '='); j++; continue; }
          if (!(m = at(RE.attrName, src, j))) { sink.put('', ch); j++; continue; }
          sink.put('c-attr', m[0]); j += m[0].length;
          let k = j;
          while (k < n && /\s/.test(src[k])) k++;
          if (src[k] !== '=') continue;
          sink.put('', src.slice(j, k)); sink.put('c-punct', '='); k++;
          const ws0 = k;
          while (k < n && /\s/.test(src[k])) k++;
          sink.put('', src.slice(ws0, k));
          if (src[k] === '"' || src[k] === "'") {
            if (code) { j = codeQuoted(src, k, sink, code); continue; }
            const end = quoted(src, k);
            sink.put('c-str', src.slice(k, end)); j = end;
          } else if (code && code.at(src, k)) {
            j = k;   // un valor que es todo un bloque: lo pinta la vuelta siguiente
          } else if ((m = at(RE.unquoted, src, k))) {
            sink.put('c-str', m[0]); j = k + m[0].length;
          } else {
            j = k;
          }
        }
        i = j;
        if (!closing && !selfClosed && (tag === 'style' || tag === 'script')) {
          const shut = new RegExp('</' + tag, 'gi');
          shut.lastIndex = i;
          const hit = shut.exec(src), end = hit ? hit.index : n;
          const body = src.slice(i, end);
          const read = tag === 'style' ? css : js;
          if (code) withCode(body, sink, read, code); else read(body, sink);
          i = end;
        }
        continue;
      }
      if (c === '&') {
        if ((m = at(RE.entity, src, i))) { sink.put('c-ent', m[0]); i += m[0].length; continue; }
        sink.put('', c); i++; continue;
      }
      // El texto se corta en cada salto: la línea que sigue es un sitio donde empezar.
      let j = i + 1;
      if (c !== '\n') while (j < n && src[j] !== '<' && src[j] !== '&' && src[j] !== '\n') j++;
      sink.put('', src.slice(i, j)); i = j;
    }
    return n;
  }

  // Un trozo de una página, desde `from`: el principio de una línea en que `stop` fue llamada (o 0). `kind`:
  // 'html', 'asp' (con bloques de servidor) o 'php'. `end`: dónde se ha parado.
  function highlightPage(src, kind, from, stop) {
    const sink = makeSink();
    const end = html(src, sink, kind === 'asp' ? ASP : kind === 'php' ? PHP : null, from, stop);
    return { html: sink.done(), end };
  }

  // `opts.server`: una página de servidor (.aspx…), con bloques «<% … %>» que se pintan enteros
  // en `c-server` (y «<%-- … --%>» como comentario), también dentro de un valor entre comillas.
  function highlight(src, opts) {
    const sink = makeSink();
    html(src, sink, opts && opts.server ? ASP : null);
    return sink.done();
  }

  // Un archivo .php: HTML con bloques de PHP.
  function highlightPhp(src) {
    const sink = makeSink();
    html(src, sink, PHP);
    return sink.done();
  }

  // C# suelto (un archivo .cs).
  function highlightCs(src) {
    const sink = makeSink();
    cs(src, sink);
    return sink.done();
  }

  // Visual Basic suelto (un archivo .vb).
  function highlightVb(src) {
    const sink = makeSink();
    vb(src, sink);
    return sink.done();
  }

  // Hoja de estilo suelta (un archivo .css).
  function highlightCss(src) {
    const sink = makeSink();
    css(src, sink);
    return sink.done();
  }

  // JavaScript suelto (un archivo .js). También vale para JSON: cadenas, números y
  // true/false/null son los mismos.
  function highlightJs(src) {
    const sink = makeSink();
    js(src, sink);
    return sink.done();
  }

  // Texto sin lenguaje (.txt, .md, .php…): escapado y nada más.
  function highlightPlain(src) {
    return esc(src);
  }

  root.highlightHtml = highlight;
  root.highlightPage = highlightPage;
  root.highlightCss = highlightCss;
  root.highlightJs = highlightJs;
  root.highlightPlain = highlightPlain;
  root.highlightCs = highlightCs;
  root.highlightVb = highlightVb;
  root.highlightPhp = highlightPhp;
  if (typeof module !== 'undefined') module.exports = { highlight, highlightPage, highlightCss, highlightJs, highlightPlain, highlightCs, highlightVb, highlightPhp };
})(typeof window !== 'undefined' ? window : globalThis);
