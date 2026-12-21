// La regla de las teclas F (`assets/fkeys.js`), con `node crates/temiktli-shell/assets/fkeys.test.js`.
// Devuelve el mensaje para Rust, `false` (tragarse la tecla sin mandar nada) o `null` (no es suya).
'use strict';
const test = require('node:test');
const assert = require('node:assert');
const fs = require('fs');
const path = require('path');

const src = fs.readFileSync(path.join(__dirname, 'fkeys.js'), 'utf8');
const fKey = new Function('return ' + src)();
const press = (key, extra) => fKey(Object.assign({ key, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false }, extra));
const ctrl = { ctrlKey: true };
const shift = { shiftKey: true };

test('las órdenes', () => {
  const rows = [
    ['F1', {}, { type: 'OpenMenuByKey', name: 'help' }],
    ['F4', {}, { type: 'TogglePanel' }],
    ['F5', {}, { type: 'RefreshView' }],
    ['F8', {}, { type: 'ShowSection', section: 'files' }],
    ['F12', {}, { type: 'PreviewInBrowser' }],
    ['F2', ctrl, { type: 'ShowSection', section: 'insert' }],
    ['F3', ctrl, { type: 'ShowSection', section: 'props' }],
    ['F7', ctrl, { type: 'ShowSection', section: 'dom' }],
    ['F2', { metaKey: true }, { type: 'ShowSection', section: 'insert' }],
    ['F7', { metaKey: true }, { type: 'ShowSection', section: 'dom' }],
    ['F11', shift, { type: 'ShowSection', section: 'styles' }],
    ['F9', shift, { type: 'OpenMenuByKey', name: 'snippets' }],
    ['F5', ctrl, { type: 'RefreshView' }],
    ['F5', shift, { type: 'RefreshView' }],
    // F5 con cualquier modificador salvo Alt nunca llega al navegador interno.
    ['F5', { ctrlKey: true, shiftKey: true }, { type: 'RefreshView' }],
  ];
  for (const [key, mods, want] of rows) assert.deepStrictEqual(press(key, mods), want, `${key} ${JSON.stringify(mods)}`);
});

test('F7 sola o con Mayús se traga: WebView2 propondría la navegación con cursor', () => {
  assert.strictEqual(press('F7'), false);
  assert.strictEqual(press('F7', shift), false);
});

test('lo que no es suyo', () => {
  const rows = [
    ['F4', { altKey: true }], ['F5', { altKey: true }], ['F2', {}], ['F3', {}], ['F3', shift], ['F10', shift],
    ['F6', {}], ['a', {}], ['a', ctrl], ['F7', { ctrlKey: true, shiftKey: true }], ['F8', ctrl], ['F11', {}], ['F9', {}],
  ];
  for (const [key, mods] of rows) assert.strictEqual(press(key, mods), null, `${key} ${JSON.stringify(mods)}`);
});
