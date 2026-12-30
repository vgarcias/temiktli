// Se inyecta en cada carga del lienzo. Rust es la fuente de verdad: este script
// solo (1) traduce la interacción en mensajes y (2) aplica los Patches que llegan.
(function () {
  // Textos de la interfaz: Rust sustituye el marcador por el diccionario plano del idioma activo
  // (clave con puntos → texto). Si falta una clave se ve entre corchetes, nunca en silencio.
  const I18N = /*I18N_JSON*/{};
  const t = (key, args) => {
    const text = I18N[key];
    if (typeof text !== 'string') return '[' + key + ']';
    return args ? text.replace(/\{(\w+)\}/g, (m, name) => (name in args ? String(args[name]) : m)) : text;
  };

  const VOID = new Set(['area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input',
                        'link', 'meta', 'source', 'track', 'wbr']);
  let overlay = null;
  let label = null;
  let selected = null;
  let editing = null; // { el, original }

  // Todo mensaje va con la versión de esta carga (`v` de la URL, o la del último `swap`): Rust no aplica
  // a otra página lo que mande un lienzo ya sustituido.
  let loadVersion = Number((/[?&]v=(\d+)/.exec(location.search) || [])[1] || 0);
  const send = (msg) => window.ipc.postMessage(JSON.stringify({ ...msg, v: loadVersion }));
  const byId = (id) => document.querySelector('[data-tk-id="' + id + '"]');
  const idOf = (el) => Number(el.getAttribute('data-tk-id'));

  // El acento de la selección: el de Preferencias (Rust pone `window.__tkAccent`) o el cobalto de
  // serie. Es lo único de la interfaz que llega al lienzo; el tema de la aplicación, no.
  const accent = () => window.__tkAccent || '#0968c6';
  const accentSoft = () => {
    const m = /^#(..)(..)(..)$/.exec(accent());
    return m ? 'rgba(' + m.slice(1).map((h) => parseInt(h, 16)).join(',') + ',.12)' : 'rgba(9,104,198,.12)';
  };

  // ---------- Fondo ----------
  // Un navegador pinta el lienzo de blanco si ni <html> ni <body> definen fondo. El
  // webview es transparente y dejaría ver el fondo de la ventana (oscuro en Windows
  // con tema oscuro). Solo se aplica si la página no tiene fondo propio, para no
  // romper la propagación del fondo de <body> al lienzo.
  function ensureCanvasBackground() {
    const clear = (c) => !c || c === 'transparent' || c === 'rgba(0, 0, 0, 0)';
    const root = document.documentElement;
    root.style.removeProperty('background-color');
    const html = getComputedStyle(root).backgroundColor;
    const body = document.body ? getComputedStyle(document.body).backgroundColor : '';
    if (clear(html) && clear(body)) root.style.setProperty('background-color', '#fff');
  }

  // ---------- Scroll entre recargas ----------
  // Editar el código recarga el lienzo entero; el scroll se guarda al salir y se repone
  // al volver a cargar. Si la URL trae `fresh=1` (otro documento) no se repone; si además trae
  // `at=<y>` (volver a una página abierta), se va a esa altura, la que tenía.
  const SCROLL_KEY = 'tk-scroll';
  const fresh = /[?&]fresh=1\b/.test(location.search);
  const atMatch = /[?&]at=(\d+(?:\.\d+)?)\b/.exec(location.search);
  const at = atMatch ? Number(atMatch[1]) : null;
  const storage = () => { try { return window.sessionStorage; } catch (_) { return null; } };
  window.addEventListener('pagehide', () => {
    const s = storage();
    if (s) s.setItem(SCROLL_KEY, JSON.stringify([window.scrollX, window.scrollY]));
  });
  function restoreScroll() {
    const s = storage();
    if (fresh) {
      if (s) s.removeItem(SCROLL_KEY);
      if (at !== null) window.scrollTo(0, at);
      return;
    }
    let pos = null;
    try { pos = JSON.parse((s && s.getItem(SCROLL_KEY)) || 'null'); } catch (_) { /* dato roto */ }
    if (Array.isArray(pos)) window.scrollTo(pos[0] || 0, pos[1] || 0);
  }
  document.addEventListener('DOMContentLoaded', restoreScroll);
  window.addEventListener('load', () => { restoreScroll(); const s = storage(); if (s) s.removeItem(SCROLL_KEY); });
  // Rust guarda en la página la altura a la que está (para reponerla al volver a ella). Lo que
  // mande un lienzo ya sustituido no cuenta.
  let scrollTimer = null;
  window.addEventListener('scroll', () => {
    clearTimeout(scrollTimer);
    // Al parar, la pestaña se recoloca: en una tabla depende de lo que se ve de ella.
    scrollTimer = setTimeout(() => { send({ type: 'CanvasScroll', y: window.scrollY }); highlight(); }, 150);
  }, { passive: true });

  // ---------- Selección visual ----------
  function ensureOverlay() {
    if (overlay && overlay.isConnected) return overlay;
    overlay = document.createElement('div');
    overlay.setAttribute('data-tk-overlay', '');
    overlay.style.cssText =
      'position:absolute;pointer-events:none;z-index:2147483647;display:none;' +
      'outline:2px solid ' + accent() + ';background:' + accentSoft() + ';';
    label = document.createElement('span');
    // La pestaña azul es el asa para arrastrar el elemento (el recuadro sigue sin recibir clics).
    label.style.cssText =
      'position:absolute;left:-2px;bottom:100%;margin-bottom:2px;padding:1px 6px;' +
      'font:11px/16px system-ui,sans-serif;color:#fff;background:' + accent() + ';white-space:nowrap;' +
      'pointer-events:auto;cursor:grab;user-select:none;-webkit-user-select:none;';
    label.title = t('canvas.drag_handle_title');
    label.addEventListener('mousedown', startDrag, true);
    overlay.appendChild(label);
    document.documentElement.appendChild(overlay);
    return overlay;
  }

  function describe(el) {
    let s = el.tagName.toLowerCase();
    if (el.id) s += '#' + el.id;
    const c = (el.getAttribute('class') || '').trim().split(/\s+/)[0];
    if (c) s += '.' + c;
    return s;
  }

  // El elemento que se dibuja: el seleccionado, o, si no tiene caja (`<script>`, `<style>`,
  // `display:none`…), su ancestro más cercano que sí la tenga.
  function visibleBox(el) {
    for (let e = el; e && e !== document.documentElement; e = e.parentElement) {
      const r = e.getBoundingClientRect();
      if (r.width > 0 && r.height > 0) return { el: e, rect: r };
    }
    return null;
  }

  // ---------- Cursor de inserción ----------
  // Un cursor parpadeante que marca dónde caerá el próximo elemento. Rust calcula el sitio
  // (padre + índice entre sus hijos, igual que `Insert`); aquí solo se coloca en pantalla.
  let mark = { parent: null, index: 0 };
  let markEl = null;

  function ensureMark() {
    if (markEl && markEl.isConnected) return markEl;
    markEl = document.createElement('div');
    markEl.setAttribute('data-tk-overlay', '');
    markEl.setAttribute('data-tk-insertmark', '');
    // Barra vertical como el cursor de un procesador de textos. Blanca con `difference`:
    // se ve negra sobre fondo claro y blanca sobre fondo oscuro.
    markEl.style.cssText =
      'position:absolute;pointer-events:none;z-index:2147483646;display:none;width:2px;' +
      'background:#fff;mix-blend-mode:difference;';
    try {
      markEl.animate(
        [{ opacity: 1 }, { opacity: 1, offset: 0.5 }, { opacity: 0, offset: 0.5 }, { opacity: 0 }],
        { duration: 1100, iterations: Infinity });
    } catch (_) { /* sin animaciones: queda fijo */ }
    document.documentElement.appendChild(markEl);
    return markEl;
  }

  // Primer elemento con caja yendo desde `from` en la dirección `step` entre los hijos de `parent`.
  function boxedSibling(parent, from, step) {
    for (let i = from; i >= 0 && i < parent.childNodes.length; i += step) {
      const n = parent.childNodes[i];
      if (n.nodeType !== 1 || n.hasAttribute('data-tk-overlay')) continue;
      const r = n.getBoundingClientRect();
      if (r.width > 0 && r.height > 0) return r;
    }
    return null;
  }

  function placeMark() {
    const m = ensureMark();
    const parent = mark.parent == null ? null : byId(mark.parent);
    // Mientras se escribe dentro de un elemento no se va a insertar otro: el cursor de inserción
    // se oculta hasta que acabe la edición (al acabar se vuelve a colocar).
    if (editing || write.active() || !parent) { m.style.display = 'none'; return; }
    const sx = window.scrollX, sy = window.scrollY;
    // El cursor va donde empezaría la línea nueva: al borde izquierdo, bajo el hermano
    // anterior (o sobre el siguiente, o al inicio del contenido del padre si está vacío).
    let left, top;
    const prev = boxedSibling(parent, mark.index - 1, -1);
    const next = prev ? null : boxedSibling(parent, mark.index, 1);
    if (prev) { left = prev.left; top = prev.bottom; }
    else if (next) { left = next.left; top = next.top; }
    else {
      const r = parent.getBoundingClientRect();
      const cs = getComputedStyle(parent);
      left = r.left + (parseFloat(cs.borderLeftWidth) || 0) + (parseFloat(cs.paddingLeft) || 0);
      top = r.top + (parseFloat(cs.borderTopWidth) || 0) + (parseFloat(cs.paddingTop) || 0);
    }
    // Altura de una línea de texto del padre.
    const cs = getComputedStyle(parent);
    const size = parseFloat(cs.fontSize) || 16;
    const line = parseFloat(cs.lineHeight) || size * 1.25; // «normal» no es un número
    // Fino (1 px) y de la altura de las letras, no de toda la línea, centrado en ella. Las
    // posiciones se redondean: una barra de 1 px en media posición se vería borrosa y gris.
    const lineBox = Math.max(Math.min(line, size * 2), 12);
    const height = Math.max(Math.round(size * 1.05), 10);
    m.style.display = 'block';
    m.style.left = Math.round(left + sx) + 'px';
    m.style.top = Math.round(top + sy + (lineBox - height) / 2) + 'px';
    m.style.height = height + 'px';
  }

  function highlight() {
    placeMark();
    const o = ensureOverlay();
    const el = selected == null ? null : byId(selected);
    const box = el && visibleBox(el);
    if (!box) { o.style.display = 'none'; return; }
    const r = box.rect;
    o.style.display = 'block';
    o.style.left = r.left + window.scrollX + 'px';
    o.style.top = r.top + window.scrollY + 'px';
    o.style.width = r.width + 'px';
    o.style.height = r.height + 'px';
    // La pestaña va encima del recuadro; si el elemento empieza en lo alto de la página no hay
    // sitio (quedaría fuera, sin poder verla ni arrastrar): entonces va dentro, en su esquina.
    const inside = r.top + window.scrollY < 22;
    label.style.bottom = inside ? 'auto' : '100%';
    label.style.top = inside ? '0' : 'auto';
    label.style.left = inside ? '0' : '-2px';
    label.style.marginBottom = inside ? '0' : '2px';
    // Encima de una celda o una fila taparía la de arriba (en una fila baja, entera): va encima de la
    // tabla y, si ahí no hay página, debajo. En tablas anidadas, primero la de fuera, que si no taparía
    // las celdas de esta. Si ningún sitio se ve, se queda donde siempre.
    const tables = [];
    const inTable = /^(TD|TH|TR)$/.test(box.el.tagName) ? box.el : box.el.tagName === 'TABLE' && box.el.parentElement;
    for (let e = inTable && inTable.closest('table'); e; e = e.parentElement && e.parentElement.closest('table')) tables.unshift(e);
    for (const table of tables) {
      const outer = table.getBoundingClientRect();
      const above = outer.top >= 22;
      if (!above && !(outer.top + window.scrollY < 22 && outer.bottom + 22 <= window.innerHeight)) continue;
      label.style.bottom = above ? 'calc(100% + ' + (r.top - outer.top) + 'px)' : 'auto';
      label.style.top = above ? 'auto' : 'calc(100% + ' + (outer.bottom - r.bottom + 2) + 'px)';
      label.style.left = '-2px';
      label.style.marginBottom = above ? '2px' : '0';
      break;
    }
    // Mientras se escribe no se arrastra, y ahí va la barra.
    label.style.display = write.active() ? 'none' : '';
    label.textContent = box.el === el ? describe(el) : t('canvas.no_box', { element: describe(el), container: describe(box.el) });
  }

  // ---------- Aplicar Patches de Rust ----------
  const patches = {
    Highlight(p) { selected = p.id; },
    InsertMark(p) { mark = { parent: p.parent, index: p.index }; },
    DropState(p) { dropOk = p.ok; dropWhy = p.why || ''; setDragCursor(); },
    SetAttr(p) {
      const el = byId(p.id);
      if (!el) return;
      // Como al cargarla (`server::Still`): la página no se va sola a otra.
      if (el.localName === 'meta' && p.name === 'http-equiv') return;
      if (p.value === null) el.removeAttribute(p.name); else el.setAttribute(p.name, p.value);
    },
    SetText(p) {
      const el = byId(p.id);
      // Sin tocarlo si ya es ese: al guardar mientras se escribe se perdería el cursor.
      const same = el && el.textContent.replace(/\u200b/g, '').replace(/\u00a0/g, ' ') === p.text.replace(/\u00a0/g, ' ');
      if (el && !(write.has(el) ? same : el.textContent === p.text)) el.textContent = p.text;
    },
    Insert(p) {
      const parent = byId(p.parent);
      if (!parent) return;
      const tpl = document.createElement('template');
      tpl.innerHTML = p.html;
      const node = tpl.content.firstChild;
      if (node) parent.insertBefore(node, parent.childNodes[p.index] || null);
    },
    Remove(p) {
      const el = byId(p.id);
      if (el) el.remove();
    },
  };

  // ---------- Contraste de color (WCAG) ----------
  function parseColor(s) {
    const m = /^rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)(?:\s*[,/]\s*([\d.]+%?))?\s*\)$/.exec(s || '');
    if (!m) return null; // formatos modernos (oklch, color-mix…): no se pueden medir aquí
    const a = m[4] === undefined ? 1 : m[4].endsWith('%') ? parseFloat(m[4]) / 100 : parseFloat(m[4]);
    return [Number(m[1]), Number(m[2]), Number(m[3]), a];
  }
  const channel = (c) => { c /= 255; return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4); };
  const luminance = (c) => 0.2126 * channel(c[0]) + 0.7152 * channel(c[1]) + 0.0722 * channel(c[2]);
  const over = (top, under) => {
    const a = top[3];
    return [top[0] * a + under[0] * (1 - a), top[1] * a + under[1] * (1 - a), top[2] * a + under[2] * (1 - a), 1];
  };
  const hex = (c) => '#' + c.slice(0, 3).map((v) => Math.round(v).toString(16).padStart(2, '0')).join('');

  // Color de fondo bajo un elemento: las capas semitransparentes se componen hasta la
  // primera opaca (o el blanco del lienzo). `null` si hay imagen o degradado: no se sabe.
  function backdrop(el) {
    const layers = [];
    for (let e = el; e; e = e.parentElement) {
      const cs = getComputedStyle(e);
      if (cs.backgroundImage && cs.backgroundImage !== 'none') return null;
      const c = parseColor(cs.backgroundColor);
      if (!c) return null;
      if (c[3] > 0) layers.push(c);
      if (c[3] >= 1) break;
    }
    let base = [255, 255, 255, 1];
    for (let i = layers.length - 1; i >= 0; i--) base = over(layers[i], base);
    return base;
  }

  const hasOwnText = (el) =>
    Array.from(el.childNodes).some((n) => n.nodeType === Node.TEXT_NODE && n.textContent.trim() !== '');

  function measureContrast() {
    const items = [];
    let checked = 0, skipped = 0;
    for (const el of document.querySelectorAll('[data-tk-id]')) {
      if (!hasOwnText(el)) continue;
      const cs = getComputedStyle(el);
      if (cs.display === 'none' || cs.visibility === 'hidden') continue;
      const r = el.getBoundingClientRect();
      if (r.width <= 0 || r.height <= 0) continue; // <script>, <style>, ocultos
      const fg = parseColor(cs.color), bg = backdrop(el);
      if (!fg || !bg) { skipped++; continue; }
      const shown = fg[3] < 1 ? over(fg, bg) : fg;
      const hi = Math.max(luminance(shown), luminance(bg)), lo = Math.min(luminance(shown), luminance(bg));
      const ratio = (hi + 0.05) / (lo + 0.05);
      const px = parseFloat(cs.fontSize), bold = parseInt(cs.fontWeight, 10) >= 700;
      const large = px >= 24 || (bold && px >= 18.66);
      checked++;
      if (ratio < (large ? 3 : 4.5) && items.length < 200) {
        items.push({ id: idOf(el), ratio: Math.round(ratio * 100) / 100, fg: hex(shown), bg: hex(bg), large });
      }
    }
    send({ type: 'Contrast', items, checked, skipped });
  }

  // ---------- Corrector ortográfico ----------
  // Se marca con CSS Custom Highlight API: son trozos de texto señalados aparte, sin tocar el DOM.
  // Sin ella (WebKit antiguo) el lienzo no marca nada. Las palabras mal escritas las dice Rust; la
  // página no pregunta nada, y con el botón derecho solo pide que se abran las sugerencias.
  const SPELL_SKIP = 'script,style,code,pre,kbd,xmp,noscript,template,textarea,[translate="no" i],[data-tk-overlay]';
  const canHighlight = () => !!(window.CSS && CSS.highlights && window.Highlight);
  let spellOn = false;
  let spellBad = new Set();
  let spellHits = [];       // { range, node, at, word, lang }
  let spellStyle = null;
  let spellTimer = null;

  const spellLang = (el) => {
    const own = el.closest('[lang]');
    if (!own || own === document.documentElement) return '';
    return own.getAttribute('lang').trim() || 'und';
  };
  const spellKey = (lang, word) => lang + '\u0000' + word;
  // Los textos a la vista, con medio alto de ventana de margen por cada lado. Un bloque entero fuera
  // de ella se salta con lo que lleva dentro: en una página larga es casi todo.
  // ponytail: un hijo colocado fuera de la caja de su padre (absolute) queda sin marcar.
  function visibleTexts() {
    if (!spellOn || !canHighlight() || !document.body) return [];
    const h = window.innerHeight, out = [];
    const walker = document.createTreeWalker(document.body, 5 /* SHOW_ELEMENT | SHOW_TEXT */, {
      acceptNode(n) {
        if (n.nodeType === 3) return 1; // FILTER_ACCEPT
        if (n.matches(SPELL_SKIP)) return 2; // FILTER_REJECT: con todo lo de dentro
        const r = n.getBoundingClientRect();
        return r.height > 0 && (r.bottom < -h / 2 || r.top > h * 1.5) ? 2 : 3; // FILTER_SKIP
      },
    });
    if (document.body.matches(SPELL_SKIP)) return out;
    for (let n = walker.nextNode(); n; n = walker.nextNode()) out.push(n);
    return out;
  }

  function paintSpell() {
    clearTimeout(spellTimer);
    spellHits = [];
    if (!canHighlight()) return;
    if (spellBad.size) {
      for (const node of visibleTexts()) {
        if ((editing && editing.el.contains(node)) || write.has(node)) continue;
        const lang = spellLang(node.parentElement);
        for (const w of window.spellWords.words(node.data)) {
          if (!spellBad.has(spellKey(lang, w.word))) continue;
          const range = document.createRange();
          range.setStart(node, w.start);
          range.setEnd(node, w.end);
          spellHits.push({ range, node, at: w.start, word: w.word, lang });
        }
      }
    }
    if (!spellHits.length) { CSS.highlights.delete('tk-spell'); return; }
    if (!spellStyle || !spellStyle.isConnected) {
      spellStyle = document.createElement('style');
      spellStyle.setAttribute('data-tk-overlay', '');
      spellStyle.textContent = '::highlight(tk-spell){text-decoration:underline wavy #d4351c;text-underline-offset:2px}';
      document.documentElement.appendChild(spellStyle);
    }
    CSS.highlights.set('tk-spell', new Highlight(...spellHits.map((h) => h.range)));
  }
  const spellSoon = () => {
    if (!spellOn) return;
    clearTimeout(spellTimer);
    spellTimer = setTimeout(paintSpell, 200);
  };
  window.addEventListener('scroll', spellSoon, { passive: true });
  window.addEventListener('resize', spellSoon);

  document.addEventListener('contextmenu', (e) => {
    if (!spellOn || editing || write.active()) return;
    const inside = (r) => e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom;
    const hit = spellHits.find((h) => h.node.isConnected && [...h.range.getClientRects()].some(inside));
    const owner = hit && hit.node.parentElement.closest('[data-tk-id]');
    if (!owner) return;
    e.preventDefault();
    e.stopPropagation();
    // La enésima igual dentro del elemento: así la encuentra Rust en el código.
    let nth = 0;
    const walker = document.createTreeWalker(owner, 4 /* SHOW_TEXT */);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      if (node.parentElement.closest(SPELL_SKIP)) continue;
      for (const w of window.spellWords.words(node.data)) {
        if (node === hit.node && w.start >= hit.at) break;
        if (w.word === hit.word) nth++;
      }
      if (node === hit.node) break;
    }
    send({ type: 'SpellPick', id: idOf(owner), word: hit.word, lang: hit.lang, nth, x: e.clientX, y: e.clientY });
  }, true);

  window.__tk = {
    spellSet(on) {
      spellOn = !!on;
      if (spellOn) return;
      clearTimeout(spellTimer);
      spellBad = new Set();
      spellHits = [];
      if (canHighlight()) CSS.highlights.delete('tk-spell');
    },
    // Las palabras a la vista, para que Rust diga cuáles están mal.
    spellWords() {
      const found = new Map();
      for (const node of visibleTexts()) {
        const lang = spellLang(node.parentElement);
        for (const w of window.spellWords.words(node.data)) found.set(spellKey(lang, w.word), [lang, w.word]);
      }
      return { root: (document.documentElement.getAttribute('lang') || '').trim(), words: [...found.values()] };
    },
    spellMarks(bad) {
      if (!spellOn) return;
      spellBad = new Set(bad.map(([lang, word]) => spellKey(lang, word)));
      paintSpell();
    },
    // El acento cambió en Preferencias: lo ya dibujado lo toma sin recargar la página.
    // Las teclas de Preferencias → Atajos (una recarga del lienzo vuelve a las del arranque).
    setKeys(keys) { keymap.set(keys); },
    setAccent(color) {
      window.__tkAccent = color || null;
      if (overlay) {
        overlay.style.outline = '2px solid ' + accent();
        overlay.style.background = accentSoft();
        if (label) label.style.background = accent();
      }
      if (guides) guides.textContent = guideCss();
    },
    // Marca los elementos que fija la plantilla de la página (solo en el lienzo: lo guardado sale
    // del documento de Rust). Lista vacía: nada bloqueado.
    setLocked(ids) {
      document.querySelectorAll('[data-tk-locked]').forEach((el) => el.removeAttribute('data-tk-locked'));
      for (const id of ids) {
        const el = byId(id);
        if (el) el.setAttribute('data-tk-locked', '');
      }
      let st = document.getElementById('tk-locked-style');
      if (!st) {
        st = document.createElement('style');
        st.id = 'tk-locked-style';
        st.textContent = '[data-tk-locked]{cursor:not-allowed}';
        document.documentElement.appendChild(st);
      }
    },
    // Los bloques en que no se escribe por llevar código de servidor, que aquí no se ve.
    setNoWrite(ids) { write.setNoWrite(ids); },
    // Lo escrito no cambiaba nada en la página: se puede seguir.
    kept() { write.settled(); },
    // Pone otro documento cambiando solo el `<body>`: una recarga deja un hueco en que se pierden las
    // teclas. `open` es su etiqueta y `inner` su interior; lo de fuera es igual, lo comprueba Rust. `file`
    // es el nombre con que se sirve el lienzo. `keep`: se guardó mientras se escribía, y se sigue en ello.
    swap(v, open, inner, file, keep) {
      try {
        // La página pudo irse sola a otra (`meta refresh`): esta no es la que se edita.
        if (!location.pathname.endsWith('/' + file)) throw new Error(file);
        // Leído en esta página: `<noscript>` y el modo de compatibilidad cuentan como al cargarla.
        const body = document.createElement('body');
        body.innerHTML = inner;
        for (const a of [...new DOMParser().parseFromString(open, 'text/html').body.attributes]) body.setAttributeNode(a.cloneNode());
        const x = window.scrollX, y = window.scrollY;
        if (drag) finishDrag(false);
        const resume = keep && write.adopt(body, keep);
        dropEdit();
        if (!resume) write.drop();
        document.body.replaceWith(body);
        loadVersion = v;
        // Si la página se recarga sola, vuelve con esta versión: con una vieja, lo escrito en ella se perdería.
        const url = new URL(location.href);
        url.search = '?v=' + v;
        history.replaceState(history.state, '', url.href);
        selected = null;
        mark = { parent: null, index: 0 };
        window.scrollTo(x, y);
        if (resume) resume();
        ensureCanvasBackground();
        highlight();
        spellSoon();
        write.settled();
      } catch (_) {
        send({ type: 'CanvasSwapFailed' });
      }
    },
    // Mide el contraste de cada texto con su fondo y responde con `Contrast`.
    contrast: measureContrast,
    apply(p) {
      if (patches[p.type]) patches[p.type](p);
      ensureCanvasBackground(); // los cambios de estilo pueden añadir o quitar fondos
      highlight();
      spellSoon();
    },
    // Trae el elemento a la vista si no se ve (la selección vino del código, no de un clic).
    reveal(id) {
      const el = byId(id);
      const box = el && visibleBox(el);
      if (box) box.el.scrollIntoView({ block: 'nearest', inline: 'nearest' });
      highlight(); // el desplazamiento mueve el elemento: se recoloca el recuadro
    },
    // Vuelve a pedir las hojas de estilo externas (el host sirve la versión en edición)
    // sin recargar la página: se conserva el scroll y la selección.
    refreshCss() {
      const v = String(Date.now());
      document.querySelectorAll('link[rel~="stylesheet"]').forEach((link) => {
        try {
          const u = new URL(link.href);
          u.searchParams.set('tkv', v);
          link.href = u.toString();
        } catch (_) { /* href no válido: se deja como está */ }
      });
    },
    // ¿Qué reglas CSS afectan a este elemento? Lo decide el navegador: así cuentan
    // combinadores, pseudoclases y las condiciones de @media tal como las ve la página.
    matchRules(id, rules) {
      const el = byId(id);
      const out = rules.map((r) => {
        if (!el) return false;
        try {
          if (r.context && /^@media/i.test(r.context) &&
              !matchMedia(r.context.replace(/^@media\s*/i, '')).matches) return false;
          return el.matches(r.selector);
        } catch (_) {
          return false; // selector que el navegador no entiende (p. ej. un pseudo-elemento)
        }
      });
      send({ type: 'Matches', id, rules: out });
    },
  };

  // ---------- Arrastrar elementos ----------
  // El arrastre solo dibuja (fantasma, cursor) y pregunta a Rust; el documento no cambia hasta
  // soltar en un sitio válido. Si no lo es, no hay nada que deshacer: sigue donde estaba.
  let drag = null; // { id, x, y, active, target, place, ghost }
  let dropOk = false;
  let dropWhy = '';
  let suppressClick = false;

  function dragTarget(x, y) {
    for (const el of document.elementsFromPoint(x, y)) {
      if (el.closest('[data-tk-overlay]')) continue;
      const t = el.closest('[data-tk-id]');
      if (t) return t;
    }
    return null;
  }

  const hasBox = (el) => {
    if (el.hasAttribute('data-tk-overlay')) return false;
    const r = el.getBoundingClientRect();
    return r.width > 0 && r.height > 0;
  };
  const isEmpty = (el) =>
    !Array.from(el.childNodes).some((n) => n.nodeType === 1 || (n.nodeType === 3 && n.textContent.trim() !== ''));

  // Respecto a qué elemento y de qué lado se suelta en (x, y). Mitades: la superior es «antes» y la
  // inferior «después». «Dentro» solo en elementos vacíos (su zona central). Si se apunta a un
  // contenedor con hijos (su relleno, o el hueco entre dos bloques), vale el hijo más cercano en
  // vertical: antes o después según de qué lado de su mitad se esté.
  function dropAt(t, y) {
    if (t.tagName.toLowerCase() === 'html' && document.body) t = document.body;
    const kids = Array.from(t.children).filter((k) => k.hasAttribute('data-tk-id') && hasBox(k));
    if (kids.length) {
      const dist = (k) => {
        const r = k.getBoundingClientRect();
        return y < r.top ? r.top - y : y > r.bottom ? y - r.bottom : 0;
      };
      const c = kids.reduce((a, b) => (dist(b) < dist(a) ? b : a));
      const r = c.getBoundingClientRect();
      return { el: c, place: y < r.top + r.height / 2 ? 'before' : 'after' };
    }
    const tag = t.tagName.toLowerCase();
    if (tag === 'body') return { el: t, place: 'inside' };
    const r = t.getBoundingClientRect();
    const f = r.height > 0 ? (y - r.top) / r.height : 0.5;
    if (isEmpty(t) && f >= 0.25 && f <= 0.75) return { el: t, place: 'inside' };
    return { el: t, place: f < 0.5 ? 'before' : 'after' };
  }

  // Mientras se arrastra se enciende solo el borde de los elementos que enmarcan el hueco donde
  // caería: el anterior y el siguiente (o el propio contenedor, si se suelta dentro de uno vacío).
  const guideCss = () =>
    '[data-tk-hover]{outline:1px dashed ' + accent() + '!important;outline-offset:-1px!important}';
  let guides = null;
  let lit = [];

  function setGuides(on) {
    if (on && !guides) {
      guides = document.createElement('style');
      guides.setAttribute('data-tk-overlay', '');
      guides.textContent = guideCss();
      document.documentElement.appendChild(guides);
    } else if (!on && guides) {
      guides.remove();
      guides = null;
    }
    if (!on) setLit([]);
  }

  function setLit(list) {
    lit.forEach((el) => { if (!list.includes(el)) el.removeAttribute('data-tk-hover'); });
    list.forEach((el) => el.setAttribute('data-tk-hover', ''));
    lit = list;
  }

  // Los elementos que enmarcan el hueco: el hermano anterior y el posterior (sin contar el que
  // se arrastra ni los que no tienen caja).
  function neighbours(t, place, dragged) {
    if (place === 'inside') return [t];
    const skip = (e) => e === dragged || !e.hasAttribute('data-tk-id') || !hasBox(e);
    const prevOf = (e) => { let n = e.previousElementSibling; while (n && skip(n)) n = n.previousElementSibling; return n; };
    const nextOf = (e) => { let n = e.nextElementSibling; while (n && skip(n)) n = n.nextElementSibling; return n; };
    const list = t === dragged ? [prevOf(t), nextOf(t)]
      : place === 'before' ? [prevOf(t), t] : [t, nextOf(t)];
    return list.filter((e) => e && !(dragged && dragged.contains(e)));
  }

  function setDragCursor() {
    const on = drag && drag.active;
    document.documentElement.style.cursor = !on ? '' : dropOk ? 'grabbing' : 'not-allowed';
    if (drag && drag.ghost) {
      drag.ghost.style.background = dropOk ? accent() : '#dc2626';
      drag.ghost.textContent = drag.name + (dropOk || !dropWhy ? '' : ' — ' + dropWhy);
    }
  }

  function startDrag(e) {
    if (e.button !== 0 || selected == null || editing || write.active()) return;
    const el = byId(selected);
    const tag = el && el.tagName.toLowerCase();
    if (!el || tag === 'html' || tag === 'body' || tag === 'head') return;
    e.preventDefault();
    e.stopPropagation();
    drag = { id: selected, x: e.clientX, y: e.clientY, active: false, target: null, place: null, ghost: null, name: describe(el) };
    dropOk = false;
    dropWhy = '';
  }

  function finishDrag(send_) {
    const d = drag;
    drag = null;
    dropOk = false;
    dropWhy = '';
    document.documentElement.style.cursor = '';
    setGuides(false);
    if (d && d.ghost) d.ghost.remove();
    if (d && d.active) {
      suppressClick = true; // el clic que sigue al soltar no debe cambiar la selección
      setTimeout(() => { suppressClick = false; }, 80);
      if (send_ && d.target) {
        send({ type: 'MoveElement', id: d.id, target: idOf(d.target), place: d.place });
      } else {
        send({ type: 'DragEnd' });
      }
    }
  }

  document.addEventListener('mousemove', (e) => {
    if (!drag) return;
    if (!drag.active) {
      if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < 4) return;
      drag.active = true;
      const g = document.createElement('div');
      g.setAttribute('data-tk-overlay', '');
      g.style.cssText =
        'position:fixed;pointer-events:none;z-index:2147483647;padding:1px 8px;border-radius:3px;' +
        'font:11px/16px system-ui,sans-serif;color:#fff;background:' + accent() + ';white-space:nowrap;' +
        'box-shadow:0 2px 8px rgba(0,0,0,.35);opacity:.92;';
      document.documentElement.appendChild(g);
      drag.ghost = g;
      setGuides(true);
      setDragCursor();
    }
    e.preventDefault();
    drag.ghost.style.left = e.clientX + 14 + 'px';
    drag.ghost.style.top = e.clientY + 14 + 'px';
    const hit = dragTarget(e.clientX, e.clientY);
    if (!hit) {
      drag.target = null;
      drag.place = null;
      dropOk = false;
      dropWhy = '';
      setLit([]);
      setDragCursor();
      return;
    }
    const { el: t, place } = dropAt(hit, e.clientY);
    if (t !== drag.target || place !== drag.place) {
      drag.target = t;
      drag.place = place;
      setLit(neighbours(t, place, byId(drag.id)));
      send({ type: 'DragOver', id: drag.id, target: idOf(t), place });
    }
  }, true);

  document.addEventListener('mouseup', (e) => {
    if (!drag) return;
    if (drag.active) { e.preventDefault(); e.stopPropagation(); }
    finishDrag(true);
  }, true);

  // ---------- Escribir en un bloque ----------
  // Lo hace `richwrite.js`, puesto por Rust en el marcador.
  const makeWriter = /*RICHWRITE*/null;
  const write = makeWriter({ t, send, keys: () => keymap, spellOn: () => spellOn, changed: () => { highlight(); spellSoon(); } });

  // Empieza a escribir en `el`: en su bloque (en el punto pulsado o, sin él, al final) o, si no lo tiene
  // y solo lleva texto, en él. Si no se puede, Rust dice por qué.
  function begin(el, point) {
    if (editing || write.active()) return;
    const block = write.blockOf(el);
    // Un enlace en un elemento con otra lista dentro: el bloque no se puede, su texto sí.
    const alone = !block || (block !== el && write.refused(block));
    if (block && !(alone && isTextOnly(el))) write.enter(block, point);
    else if (isTextOnly(el) && !el.hasAttribute('data-tk-locked')) startEdit(el);
    else send({ type: 'WriteRefused', id: idOf(el) });
  }

  // ---------- Edición de texto en línea ----------
  // Lo que no es un bloque y solo tiene texto: un botón, un enlace suelto, `pre`.
  function isTextOnly(el) {
    return !VOID.has(el.tagName.toLowerCase()) &&
      Array.from(el.childNodes).every((n) => n.nodeType === Node.TEXT_NODE);
  }

  function startEdit(el) {
    // Lo que fija la plantilla no se edita aquí (Rust lo rechazaría igualmente).
    if (editing || !isTextOnly(el) || el.hasAttribute('data-tk-locked')) return;
    editing = { el, original: el.textContent, spell: el.getAttribute('spellcheck') };
    // Con el corrector encendido no hay dos: el del navegador se apaga mientras se escribe.
    if (spellOn) { el.setAttribute('spellcheck', 'false'); paintSpell(); }
    placeMark(); // oculta el cursor de inserción durante la edición
    el.contentEditable = 'plaintext-only';
    if (el.contentEditable !== 'plaintext-only') el.contentEditable = 'true';
    el.focus();
    const range = document.createRange();
    range.selectNodeContents(el);
    const sel = getSelection();
    sel.removeAllRanges();
    sel.addRange(range);
    el.addEventListener('blur', commitEdit, { once: true });
    el.addEventListener('input', noteDraft);
  }

  // Lo escrito aún no es un cambio, pero se copia por si la aplicación se cierra: como mucho una
  // vez por segundo.
  let draftTimer = null;
  function noteDraft() {
    if (draftTimer) return;
    draftTimer = setTimeout(() => {
      draftTimer = null;
      if (editing) send({ type: 'EditDraft', id: idOf(editing.el), text: editing.el.textContent });
    }, 1000);
  }

  function endEdit() {
    // Quitar `contenteditable` lanza `blur`, que vuelve a entrar aquí: `editing` ya no estará.
    const { el, spell } = editing;
    el.removeEventListener('input', noteDraft);
    el.removeAttribute('contenteditable');
    if (spell === null) el.removeAttribute('spellcheck'); else el.setAttribute('spellcheck', spell);
    editing = null;
    spellSoon();
  }

  function commitEdit() {
    if (!editing) return;
    const { el, original } = editing;
    const text = el.textContent;
    endEdit();
    if (text !== original) send({ type: 'EditText', id: idOf(el), text });
    // Devuelto a mano a como estaba: lo que se copió a medias ya no vale.
    else send({ type: 'EditDraft', id: idOf(el), text: original });
    highlight();
  }

  // Manda lo escrito hasta ahora sin dejar de editar. Esc vuelve desde aquí.
  function sendEdit() {
    const { el, original } = editing, text = el.textContent;
    if (text === original) return;
    editing.original = text;
    send({ type: 'EditText', id: idOf(el), text });
  }

  // El documento se va a sustituir: lo que se estaba escribiendo en él ya no tiene dónde ir.
  function dropEdit() {
    if (!editing) return;
    editing.el.removeEventListener('blur', commitEdit);
    endEdit();
  }

  function cancelEdit() {
    if (!editing) return;
    const { el, original } = editing;
    el.removeEventListener('blur', commitEdit);
    el.textContent = original;
    endEdit();
    send({ type: 'EditDraft', id: idOf(el), text: original });
    highlight();
  }

  // Elige `el`. Con su etiqueta y su posición (el índice entre los hermanos que conoce Rust, desde
  // la raíz), por si la página se recarga antes de que llegue y los ids pasan a ser otros.
  function pick(el) {
    const path = [];
    for (let n = el; n; n = n.parentElement) {
      path.unshift(n.parentElement ? [...n.parentElement.children].filter((c) => c.hasAttribute('data-tk-id')).indexOf(n) : 0);
    }
    send({ type: 'Select', id: idOf(el), at: path.includes(-1) ? null : [el.localName, path] });
  }

  // ---------- Entrada ----------
  // Fase de captura: gana a los handlers del propio sitio (enlaces, botones).
  document.addEventListener('click', (e) => {
    if (suppressClick) { e.preventDefault(); e.stopPropagation(); return; } // fin de un arrastre
    if ((editing && editing.el.contains(e.target)) || write.has(e.target) || write.isBar(e.target)) return; // posicionar el cursor
    e.preventDefault();
    e.stopPropagation();
    // Con un cambio en camino, los números de aquí ya no son los de Rust: se elige en el cuerpo nuevo.
    if (write.waiting()) return write.later(() => { const el = dragTarget(e.clientX, e.clientY); if (el) pick(el); });
    const el = e.target.closest && e.target.closest('[data-tk-id]');
    if (el) pick(el);
  }, true);

  document.addEventListener('dblclick', (e) => {
    if (write.has(e.target) || write.isBar(e.target)) return;
    const el = e.target.closest && e.target.closest('[data-tk-id]');
    if (!el || el === document.body || el === document.documentElement) return;
    e.preventDefault();
    const point = { x: e.clientX, y: e.clientY };
    write.leave();
    if (!write.waiting()) return begin(el, point);
    write.later(() => { const now = dragTarget(point.x, point.y); if (now) begin(now, point); });
  }, true);

  document.addEventListener('submit', (e) => e.preventDefault(), true);

  // Rust inserta las piezas en la última vista que tuvo el foco: el lienzo lo dice al recibirlo
  // (y al pulsar en él, que es recibirlo aunque la ventana ya lo tuviera).
  window.addEventListener('focus', () => send({ type: 'Focus', view: 'canvas' }));
  document.addEventListener('mousedown', () => send({ type: 'Focus', view: 'canvas' }), true);

  // Los atajos de teclado: la regla de todas las vistas (`keymap.js`), puesta por Rust en el marcador.
  const keymap = /*KEYMAP*/null;

  // Ctrl + rueda: el zoom, solo sobre el lienzo. Un paso cada 80 ms: una rueda de alta resolución
  // o un gesto de pellizco mandan decenas de eventos por segundo.
  let lastWheelZoom = 0;
  document.addEventListener('wheel', (e) => {
    if (!(e.ctrlKey || e.metaKey)) return;
    e.preventDefault();
    const now = Date.now();
    if (!e.deltaY || now - lastWheelZoom < 80) return;
    lastWheelZoom = now;
    send({ type: 'ZoomCanvas', step: e.deltaY < 0 ? 1 : -1 });
  }, { passive: false, capture: true });

  // Ctrl+V sobre un elemento: lo que hay en el sistema solo se puede leer en el `paste` que viene detrás de la
  // tecla, y se manda con ella para que Rust elija. Si no llega (no hay nada que leer), va sin texto.
  const RICH_MAX = 5000000;   // más largo, se pega como texto (`richpaste::MAX`)
  let pasting = null;
  function paste(text, html) {
    if (!pasting) return;
    const { plain, timer } = pasting;
    pasting = null;
    clearTimeout(timer);
    send({ type: 'PasteText', text, plain, html: !plain && html && html.length <= RICH_MAX ? html : null });
  }
  document.addEventListener('paste', (e) => {
    if (!pasting) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    const read = (type) => (e.clipboardData && e.clipboardData.getData(type)) || '';
    paste(read('text/plain'), read('text/html'));
  }, true);

  document.addEventListener('keydown', (e) => {
    if (drag && e.key === 'Escape') { e.preventDefault(); finishDrag(false); return; } // cancelar
    // Los atajos valen también mientras se edita un texto: antes llega lo escrito (Ctrl+S lo guarda y F5
    // recarga el lienzo). Ni guardar ni el zoom lo dan por terminado: se sigue escribiendo.
    const order = keymap.match(e, write.active() && 'write');
    if (order !== null) {
      e.preventDefault();
      if (order && write.active()) return write.order(order);
      if (order && editing) {
        if (/^(Save|SaveAll)$/.test(order.msg.type)) sendEdit();
        else if (order.msg.type !== 'ZoomCanvas') commitEdit();
      }
      // Con un cambio en camino, la orden va detrás.
      if (order) write.later(() => send(order.msg));
      return;
    }
    if (write.active()) {
      if (!write.isBar(e.target) && write.key(e)) e.preventDefault();
      return;
    }
    if (editing) {
      if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); editing.el.blur(); }
      else if (e.key === 'Escape') { e.preventDefault(); cancelEdit(); }
      return; // el resto, incluido Ctrl+Z, es del campo de texto
    }
    // Un campo de la propia página con el foco se queda con sus teclas: Supr o Ctrl+V dentro de un
    // <input> del documento no deben borrar ni pegar elementos.
    const field = e.target && e.target.closest && e.target.closest('input, textarea, select, [contenteditable=""], [contenteditable="true"]');
    if (field && !e.target.hasAttribute('data-tk-overlay')) return;
    // Alt + flechas mueven la selección por el árbol del documento: arriba al padre, abajo al
    // primer hijo, izquierda y derecha al hermano anterior y siguiente (solo elementos con caja).
    if (e.altKey && !e.ctrlKey && !e.metaKey && e.key.startsWith('Arrow')) {
      const cur = selected === null ? null : byId(selected);
      const ok = (n) => n && n.hasAttribute && n.hasAttribute('data-tk-id') && hasBox(n);
      const walk = (n, next) => { while (n && !ok(n)) n = next(n); return n; };
      // Con Mayús se mueve el elemento, no la selección: arriba y abajo lo cambian de sitio entre
      // sus hermanos, izquierda lo saca detrás de su padre y derecha lo mete en el hermano anterior.
      // Rust valida el destino igual que al arrastrar y avisa si no se puede.
      if (e.shiftKey) {
        e.preventDefault();
        if (!cur) return;
        const prev = walk(cur.previousElementSibling, (n) => n.previousElementSibling);
        const next = walk(cur.nextElementSibling, (n) => n.nextElementSibling);
        const parent = walk(cur.parentElement, (n) => n.parentElement);
        const move = e.key === 'ArrowUp' ? [prev, 'before'] : e.key === 'ArrowDown' ? [next, 'after']
          : e.key === 'ArrowLeft' ? [parent, 'after'] : [prev, 'inside'];
        if (move[0]) send({ type: 'MoveElement', id: idOf(cur), target: idOf(move[0]), place: move[1] });
        return;
      }
      let to = null;
      if (!cur) to = walk(document.body, (n) => n.firstElementChild);
      else if (e.key === 'ArrowUp') to = walk(cur.parentElement, (n) => n.parentElement);
      else if (e.key === 'ArrowDown') to = walk(cur.firstElementChild, (n) => n.nextElementSibling);
      else if (e.key === 'ArrowLeft') to = walk(cur.previousElementSibling, (n) => n.previousElementSibling);
      else to = walk(cur.nextElementSibling, (n) => n.nextElementSibling);
      e.preventDefault();
      if (to) { pick(to); to.scrollIntoView({ block: 'nearest', inline: 'nearest' }); }
      return;
    }
    if (e.key === 'Enter' && !e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey) {
      const el = selected === null ? null : byId(selected);
      if (!el) return;
      e.preventDefault();
      if (!e.repeat) begin(el, null);
      return;
    }
    const mod = e.ctrlKey || e.metaKey;
    const k = e.key.toLowerCase();
    let msg = null;
    if (mod && k === 'z') msg = e.shiftKey ? 'Redo' : 'Undo';
    else if (mod && k === 'y') msg = 'Redo';
    // Copiar y pegar elementos; si hay texto seleccionado en la página, Ctrl+C sigue siendo el nativo.
    else if (mod && k === 'c' && getSelection().toString() === '') msg = 'Copy';
    else if (mod && k === 'v') {
      if (!e.repeat && !pasting) pasting = { plain: e.shiftKey, timer: setTimeout(() => paste(''), 200) };
      return;
    }
    else if (e.key === 'Delete' || e.key === 'Backspace') msg = 'Delete';
    if (msg) { e.preventDefault(); send({ type: msg }); }
  }, true);

  window.addEventListener('resize', highlight);

  // El script corre al crearse el documento, antes de que exista <html>: lo que necesita la
  // página espera a que esté. No se manda `Ready`: Rust ya sabe de cada recarga por
  // `CanvasLoaded`, y `Ready` repondría el texto de la vista de código mientras se escribe.
  function ready() {
    ensureCanvasBackground();
    // Cualquier cambio de maquetación (imágenes que cargan, redimensionar) recoloca el recuadro.
    new ResizeObserver(highlight).observe(document.documentElement);
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', ready);
  else ready();
})();
