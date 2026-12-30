// La regla común de los atajos (`keymap.js`), con `node --test`.
'use strict';
const test = require('node:test');
const assert = require('node:assert');
const fs = require('fs');
const path = require('path');

const core = path.join(__dirname, '..', '..', 'temiktli-core', 'src');
const table = JSON.parse(fs.readFileSync(path.join(core, 'shortcuts.json'), 'utf8'));
const cases = JSON.parse(fs.readFileSync(path.join(core, 'shortcut-cases.json'), 'utf8'));
const rule = new Function('return ' + fs.readFileSync(path.join(__dirname, 'keymap.js'), 'utf8'))();
const factory = (mac) => Object.fromEntries(table.orders.map((o) => [o.id, mac && o.nomac ? '' : o.key]));
const make = (over = {}, mac = false) => rule(table, mac, Object.assign(factory(mac), over));

// `mods`: letras de c(trl), m(eta), a(lt), s(hift), g (AltGr), r(epetida).
const ev = (key, mods = '', code = '') => ({
  key, code: code || (/^[a-z]$/i.test(key) ? 'Key' + key.toUpperCase() : ''), repeat: mods.includes('r'),
  ctrlKey: /[cg]/.test(mods), metaKey: mods.includes('m'), altKey: /[ag]/.test(mods), shiftKey: mods.includes('s'),
  getModifierState: (n) => n === 'AltGraph' && mods.includes('g'),
});
const id = (r) => (r ? r.id : r);
const press = (key, mods, code, inCode = false, k = make()) => id(k.match(ev(key, mods, code), inCode));

test('las teclas de fábrica, en cualquier vista', () => {
  const rows = [
    ['o', 'c', 'open'], ['s', 'c', 'save'], ['S', 'cs', 'save_as'], ['s', 'ca', 'save_all'], ['F12', '', 'preview'], [',', 'c', 'preferences'],
    ['w', 'c', 'close_tab'], ['Tab', 'c', 'next_tab'], ['Tab', 'cs', 'prev_tab'], ['F1', '', 'help'], ['F4', '', 'panel'], ['F8', '', 'section_files'],
    ['F2', 'c', 'section_insert'], ['F3', 'c', 'section_props'], ['F7', 'c', 'section_dom'], ['F7', 'm', 'section_dom'],
    ['F11', 's', 'section_styles'], ['F9', 's', 'snippets'],
    ['F5', '', 'refresh'], ['F5', 'c', 'refresh'], ['F5', 's', 'refresh'], ['F5', 'cs', 'refresh'],
  ];
  for (const [key, mods, want] of rows) for (const code of [false, true]) assert.strictEqual(press(key, mods, '', code), want, `${mods}+${key}`);
});

test('las de escribir, solo al escribir en un bloque', () => {
  for (const [key, want] of [['b', 'bold'], ['i', 'italic'], ['k', 'link']]) {
    assert.strictEqual(press(key, 'c', '', 'write'), want);
    for (const place of [false, true]) assert.strictEqual(press(key, 'c', '', place), false, `${key} ${place}`);
  }
  assert.strictEqual(press('s', 'c', '', 'write'), 'save');
  assert.strictEqual(press('d', 'c', '', 'write'), false, 'las del código, no');
  assert.ok(make().clash('Delete', 'bold').fixed, 'una tecla fija del lienzo');
  assert.strictEqual(make().clash('Ctrl+B', 'duplicate').order.id, 'bold');
});

test('las del código, solo en el código', () => {
  const rows = [
    ['f', 'c', 'find'], ['h', 'c', 'replace'], ['F3', '', 'next_match'], ['F3', 's', 'prev_match'], [' ', 'c', 'complete'], ['/', 'c', 'comment'],
    ['d', 'c', 'duplicate'], ['U', 'cs', 'upper'], ['u', 'c', 'lower'], ['g', 'c', 'goto'], ['ArrowUp', 'a', 'parent'], ['ArrowDown', 'a', 'child'],
    ['m', 'c', 'balance'], ['ArrowLeft', 'a', 'fold'], ['ArrowRight', 'a', 'unfold'],
  ];
  for (const [key, mods, want] of rows) {
    assert.strictEqual(press(key, mods, '', true), want, `${mods}+${key}`);
    assert.ok(!press(key, mods, '', false), `${mods}+${key} fuera del código`);
  }
});

test('el zoom, con sus variantes', () => {
  const rows = [
    ['+', 'cs', 'Equal', 'zoom_in'], ['=', 'c', 'Equal', 'zoom_in'], ['+', 'c', 'NumpadAdd', 'zoom_in'], ['-', 'c', 'Minus', 'zoom_out'],
    ['-', 'c', 'NumpadSubtract', 'zoom_out'], ['0', 'c', 'Digit0', 'zoom_reset'], ['+', 'm', 'Equal', 'zoom_in'],
    // Teclado español: la tecla de `-` en EE. UU. escribe «'», la de `=` escribe «¡» y Mayús+0, «=».
    ["'", 'c', 'Minus', false], ['¡', 'c', 'Equal', false], ['=', 'cs', 'Digit0', false],
    ['Dead', 'c', 'Equal', 'zoom_in'],
    // AZERTY: la tecla del 0 escribe «à» sin Mayús.
    ['à', 'c', 'Digit0', 'zoom_reset'], ['0', 'cs', 'Digit0', 'zoom_reset'],
  ];
  for (const [key, mods, code, want] of rows) assert.strictEqual(press(key, mods, code), want, `${key} ${code}`);
  for (const [key, code] of [['+', 'Equal'], ['-', 'Minus'], ['0', 'Digit0'], ['+', 'NumpadAdd'], ['Dead', 'Equal']]) {
    assert.strictEqual(press(key, '', code), null, `sin Ctrl: ${key}`);
    assert.ok(!press(key, 'ca', code), `con Alt: ${key}`);
  }
  // Con otra tecla, las variantes dejan de valer.
  const k = make({ zoom_in: 'Ctrl+K', refresh: 'F6' });
  assert.strictEqual(press('=', 'c', 'Equal', false, k), false);
  assert.strictEqual(press('F5', '', '', false, k), false);
  assert.strictEqual(press('F5', 'c', '', false, k), false);
});

test('manda el carácter: distribución española, AltGr y otros alfabetos', () => {
  assert.strictEqual(press('/', 'cs', 'Digit7', true), 'comment');
  for (const [key, code] of [['@', 'Digit2'], ['[', 'BracketLeft'], ['{', 'Quote'], ['ś', 'KeyS'], ['s', 'KeyS'], ['€', 'KeyE']]) {
    assert.strictEqual(press(key, 'g', code), null, `AltGr ${key}`);
    if (key !== 's') assert.strictEqual(press(key, 'ca', code), null, `Ctrl+Alt ${key}`);
  }
  assert.strictEqual(press('ы', 'c', 'KeyS'), 'save');
  // Bépo: «é» está donde la W, pero no es la W.
  assert.strictEqual(press('é', 'c', 'KeyW'), false);
  assert.strictEqual(make().combo(ev('ñ', 'c', 'Semicolon')), 'Ctrl+Ñ');
  // En un Mac, Opción cambia lo que escribe la tecla.
  assert.strictEqual(make({}, true).combo(ev('˚', 'a', 'KeyK')), 'Alt+K');
  assert.strictEqual(press('ß', 'ma', 'KeyS', false, make({}, true)), 'save_all');
});

test('mantener la tecla solo repite lo que tiene sentido', () => {
  for (const [key, mods, want] of [['Tab', 'cr', 'next_tab'], ['+', 'cr', 'zoom_in'], ['d', 'cr', 'duplicate'], ['F3', 'r', 'next_match'], ['ArrowUp', 'ar', 'parent']]) {
    assert.strictEqual(press(key, mods, '', true), want, key);
  }
  for (const [key, mods] of [['s', 'cr'], ['w', 'cr'], ['F4', 'r'], ['/', 'cr']]) assert.strictEqual(press(key, mods, '', true), false, key);
});

test('lo que no es de nadie no llega al navegador, y lo fijo no se toca', () => {
  for (const [key, mods] of [['r', 'c'], ['R', 'cs'], ['p', 'c'], ['f', 'c'], ['F7', ''], ['F7', 's'], ['F3', ''], ['j', 'c'], ['F11', '']]) {
    assert.strictEqual(press(key, mods), false, `${mods}+${key}`);
  }
  for (const [key, mods] of [
    ['c', 'c'], ['x', 'c'], ['v', 'c'], ['V', 'cs'], ['z', 'c'], ['Z', 'cs'], ['y', 'c'], ['a', 'c'], ['F2', ''], ['F10', ''], ['F10', 's'], ['F4', 'a'], ['F5', 'a'],
    ['ArrowLeft', 'c'], ['ArrowUp', 'a'], ['ArrowUp', 'as'], ['Delete', ''], ['Backspace', 'c'], ['Enter', 'c'], ['Tab', ''], ['Tab', 's'], ['Escape', ''],
    ['a', ''], ['A', 's'], ['Control', 'c'], ['Insert', 's'], ['Process', 'c'],
  ]) assert.strictEqual(press(key, mods), null, `${mods}+${key}`);
  const mac = make({}, true);
  assert.strictEqual(id(mac.match(ev('q', 'm'))), null);
  assert.strictEqual(id(mac.match(ev('k', 'c'), true)), null, 'Ctrl+K de macOS es de escribir');
  assert.strictEqual(id(mac.match(ev('ArrowLeft', 'a'), true)), null);
});

test('las combinaciones valen lo mismo que en Rust', () => {
  const k = make();
  for (const [combo, want] of cases) assert.strictEqual(k.allowed(combo), want, combo);
  assert.strictEqual(k.allowed('Ctrl+Q'), true);
  assert.strictEqual(make({}, true).allowed('Ctrl+Q'), false);
});

test('de quién es una combinación', () => {
  const k = make({ duplicate: 'Ctrl+J' });
  assert.strictEqual(k.clash('Ctrl+S', 'lower').order.id, 'save');
  assert.strictEqual(k.clash('Ctrl+J', 'duplicate'), null);
  assert.strictEqual(k.clash('Ctrl+D', 'lower'), null);
  assert.strictEqual(k.clash('Ctrl+C', 'lower').fixed.label, 'menu.edit.copy');
  assert.strictEqual(k.clash('F2', 'save').fixed.label, 'panel.files.rename');
  assert.strictEqual(k.clash('F2', 'lower'), null, 'una de código y una fija de Archivos no chocan');
});

test('cambiar las teclas en marcha avisa', () => {
  const k = make();
  let told = 0;
  k.listen(() => { told += 1; });
  k.set(Object.assign(factory(false), { duplicate: 'Ctrl+J' }));
  assert.strictEqual(told, 1);
  assert.strictEqual(k.key('duplicate'), 'Ctrl+J');
  assert.strictEqual(id(k.match(ev('j', 'c'), true)), 'duplicate');
  assert.strictEqual(id(k.match(ev('d', 'c'), true)), false);
});

test('cómo se escribe', () => {
  const words = { 'keys.ctrl': 'Ctrl', 'keys.shift': 'Mayús', 'keys.space': 'Espacio', 'keys.delete': 'Supr', 'keys.esc': 'Esc', 'keys.page_up': 'RePág' };
  const t = (k) => words[k] || k;
  const say = (combo, mac) => make({}, mac).text(combo, t);
  for (const [combo, pc, mac] of [
    ['Ctrl+Shift+S', 'Ctrl+Mayús+S', '⌘⇧S'], ['Ctrl+Alt+S', 'Ctrl+Alt+S', '⌘⌥S'], ['Ctrl++', 'Ctrl++', '⌘+'], ['Alt+Up', 'Alt+↑', '⌥↑'],
    ['Ctrl+Space', 'Ctrl+Espacio', '⌘Espacio'], ['F5', 'F5', 'F5'], ['Delete', 'Supr', 'Supr'], ['Alt+PageUp', 'Alt+RePág', '⌥RePág'], ['', '', ''],
  ]) {
    assert.strictEqual(say(combo, false), pc);
    assert.strictEqual(say(combo, true), mac);
  }
});

test('varias teclas y nombres de las órdenes', () => {
  const words = { 'keys.ctrl': 'Ctrl', 'keys.shift': 'Mayús', 'a.in': 'Panel', 'a.b': 'Publicar…' };
  const t = (k) => words[k] || k;
  const k = make();
  assert.strictEqual(k.texts(['Alt+Left', 'Alt+Right'], t), 'Alt+← →');
  assert.strictEqual(k.texts(['Alt+Shift+Left', 'Alt+Shift+Up'], t), 'Alt+Mayús+← ↑');
  assert.strictEqual(k.texts(['Ctrl+Y', 'Ctrl+Shift+Z'], t), 'Ctrl+Y · Ctrl+Mayús+Z');
  assert.strictEqual(k.texts(['Ctrl+C'], t), 'Ctrl+C');
  assert.strictEqual(k.label({ label: 'a.b' }, t), 'Publicar');
  assert.strictEqual(k.label({ label: 'a.b', in: 'a.in' }, t), 'Panel: Publicar');
  assert.strictEqual(k.label({ label: 'a.b', in: 'a.in', group: 'panels' }, t), 'Publicar');
  assert.strictEqual(k.label({ label: 'a.b', in: 'a.in', group: 'panels' }, t, true), 'Panel: Publicar');
});
