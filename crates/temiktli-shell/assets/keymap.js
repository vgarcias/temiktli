(table, mac, keys) => {
  // La regla de los atajos, una sola para todas las vistas: Rust la pone en `window.__keys` (en el
  // lienzo, en su `const keymap`) con la tabla de órdenes (`shortcuts.json`) y la tecla de cada una
  // (`keys`: id → combinación). Una combinación se escribe `Ctrl+Alt+Shift+Tecla`; Cmd vale como Ctrl.
  const NAMED = {
    ArrowUp: 'Up', ArrowDown: 'Down', ArrowLeft: 'Left', ArrowRight: 'Right', ' ': 'Space', Escape: 'Esc', Tab: 'Tab', Enter: 'Enter',
    Delete: 'Delete', Backspace: 'Backspace', Insert: 'Insert', Home: 'Home', End: 'End', PageUp: 'PageUp', PageDown: 'PageDown',
  };
  // Teclas que no dan un carácter (muertas, sin nombre): cuenta dónde están.
  const BY_PLACE = { Equal: '+', NumpadAdd: '+', Minus: '-', NumpadSubtract: '-', Digit0: '0', Numpad0: '0' };
  const LETTER = /^\p{L}$/u;
  const byId = new Map(table.orders.map((o) => [o.id, o]));
  const listeners = [];
  let byKey;
  function read() { byKey = new Map(table.orders.filter((o) => keys[o.id]).map((o) => [keys[o.id], o])); }
  read();

  // La combinación de una tecla pulsada, o null si no lo es (un modificador solo, AltGr…).
  function combo(e) {
    if (e.isComposing || (e.getModifierState && e.getModifierState('AltGraph'))) return null;
    const ctrl = e.ctrlKey || e.metaKey, alt = e.altKey;
    let shift = e.shiftKey, key = NAMED[e.key] || (/^F\d+$/.test(e.key) ? e.key : null);
    if (!key && e.code === 'Space') key = 'Space';
    if (!key) {
      const one = [...(e.key || '')].length === 1 ? e.key : '';
      const place = /^(?:Key([A-Z])|Digit(\d))$/.exec(e.code || '');
      if (!one) key = e.key === 'Dead' || e.key === 'Unidentified' ? BY_PLACE[e.code] : null;
      // En un Mac, Opción cambia lo que escribe la tecla; y un alfabeto no latino no tiene S ni W.
      else if (place && ((mac && alt) || (place[1] && LETTER.test(one) && !/\p{Script=Latin}/u.test(one)))) key = place[1] || place[2];
      // La tecla del 0 sin Mayús es el 0 aunque escriba otra cosa (en AZERTY, «à»).
      else if (e.code === 'Digit0' && !shift) key = '0';
      // Ctrl+Alt es también AltGr: si escribe un signo, no es un atajo.
      else if (ctrl && alt && !mac && !/^[a-z0-9]$/i.test(one)) return null;
      else key = one.toUpperCase().length === 1 ? one.toUpperCase() : one;
      if (!key) return null;
      // Un signo cuenta por lo que escribe: el Mayús que haga falta para escribirlo no se mira.
      if (!LETTER.test(key)) shift = false;
    }
    return (ctrl ? 'Ctrl+' : '') + (alt ? 'Alt+' : '') + (shift ? 'Shift+' : '') + key;
  }

  function split(text) {
    const m = /^(Ctrl\+)?(Alt\+)?(Shift\+)?(.*)$/s.exec(text);
    return { ctrl: !!m[1], alt: !!m[2], shift: !!m[3], key: m[4] };
  }

  // ¿Vale como atajo? Lo mismo que `shortcuts::allowed` (los casos de prueba son comunes).
  function allowed(text) {
    const { ctrl, alt, shift, key } = split(text);
    const f = /^F([1-9]\d?)$/.exec(key);
    if (f) return +f[1] <= 24 && +f[1] !== 10 && !(alt && +f[1] === 4);
    if (!ctrl && !alt) return false;
    if (key === 'Tab') return ctrl && !alt;
    if (key === 'Space') return ctrl;
    if (/^(Up|Down|Left|Right|Home|End|PageUp|PageDown)$/.test(key)) return alt;
    if ([...key].length !== 1 || /[\s\p{Cc}]/u.test(key) || key.toUpperCase() !== key) return false;
    return !(shift && !LETTER.test(key)) && !(mac && ctrl && !alt && key === 'Q');
  }

  const factory = (id) => { const o = byId.get(id); return mac && o.nomac ? '' : o.key; };
  const isFactory = (id) => keys[id] === factory(id);
  // Las variantes de una tecla de fábrica: valen mientras la orden la conserve.
  function variant(text, e) {
    if (text === 'Ctrl+=' && !e.shiftKey && isFactory('zoom_in')) return byId.get('zoom_in');
    if (/^(Ctrl\+)?(Shift\+)?F5$/.test(text) && isFactory('refresh')) return byId.get('refresh');
    return null;
  }

  // La tecla fija `text` donde vale una orden de ámbito `scope`.
  const FIXED = { code: ['all', 'code'], write: ['all', 'page'] };
  const fixedIn = (text, scope) => table.fixed.find((f) => f.keys.includes(text) && (!FIXED[scope] || FIXED[scope].includes(f.scope))) || null;

  // Cómo se lee una combinación en este sistema y en el idioma de `t`.
  function text(combination, t) {
    const { ctrl, alt, shift, key } = split(combination);
    const names = {
      Up: '↑', Down: '↓', Left: '←', Right: '→', Space: t('keys.space'), Delete: t('keys.delete'), Esc: t('keys.esc'), Enter: t('keys.enter'),
      Home: t('keys.home'), End: t('keys.end'), PageUp: t('keys.page_up'), PageDown: t('keys.page_down'),
    };
    const name = names[key] || key;
    if (mac) return (ctrl ? '⌘' : '') + (alt ? '⌥' : '') + (shift ? '⇧' : '') + name;
    return (ctrl ? t('keys.ctrl') + '+' : '') + (alt ? 'Alt+' : '') + (shift ? t('keys.shift') + '+' : '') + name;
  }

  return {
    table,
    combo,
    allowed,
    // Qué hacer con una tecla: la orden; `false`, tragársela (si no, el navegador interno recargaría,
    // imprimiría o buscaría por su cuenta), o `null`, no es asunto de los atajos. `place`: dónde está el
    // foco, si allí hay órdenes propias: 'code' (o true), la vista de código; 'write', un bloque en que se escribe.
    match(e, place) {
      const text = combo(e);
      if (!text) return null;
      const order = byKey.get(text) || variant(text, e);
      if (order && (order.scope === 'general' || order.scope === (place === true ? 'code' : place))) return e.repeat && !order.repeat ? false : order;
      if (fixedIn(text)) return null;
      // En un Mac, Ctrl con letras mueve el cursor y Cmd+Q sale.
      if (mac && ((e.ctrlKey && !e.metaKey) || text === 'Ctrl+Q')) return null;
      return allowed(text) && (/^Ctrl\+/.test(text) || /^(Shift\+)?F\d+$/.test(text)) ? false : null;
    },
    // De quién es ya `text`, para dárselo a la orden `id`: `{ order }`, `{ fixed }` o null.
    clash(text, id) {
      const order = byKey.get(text);
      if (order && order.id !== id) return { order };
      const fixed = fixedIn(text, byId.get(id).scope);
      return fixed && { fixed };
    },
    key: (id) => keys[id] || '',
    factory,
    text,
    // Varias teclas seguidas; si llevan los mismos modificadores, se dicen una vez: «Alt+← →».
    texts(list, t) {
      const mods = (c) => c.slice(0, c.length - split(c).key.length);
      const same = list.length > 1 && mods(list[0]) && list.every((c) => mods(c) === mods(list[0]));
      return same ? [text(list[0], t), ...list.slice(1).map((c) => text(split(c).key, t))].join(' ') : list.map((c) => text(c, t)).join(' · ');
    },
    // El nombre de una orden, sin los puntos suspensivos; con el menú donde está, si sola no se entiende.
    label(order, t, full) {
      const name = t(order.label).replace(/…$/, '');
      return order.in && (full || order.group !== 'panels') ? t(order.in) + ': ' + name : name;
    },
    // Las teclas cambiaron en Preferencias.
    set(next) {
      if (JSON.stringify(next) === JSON.stringify(keys)) return;
      keys = next;
      read();
      listeners.forEach((fn) => fn());
    },
    listen(fn) { listeners.push(fn); },
  };
}
