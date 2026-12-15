// La regla de teclas del zoom (`assets/zoom-key.js`), con `node --test scripts/e2e/zoom-key.test.js`.
// Manda la tecla que se escribe (`key`); `code` solo cuando la tecla no da un carácter.
'use strict';
const test = require('node:test');
const assert = require('node:assert');
const fs = require('fs');
const path = require('path');

const src = fs.readFileSync(path.join(__dirname, '..', '..', 'crates', 'temiktli-shell', 'assets', 'zoom-key.js'), 'utf8');
const zoomKey = new Function('return ' + src)();
const press = (key, code, extra) => zoomKey(Object.assign({ key, code, ctrlKey: true, metaKey: false, altKey: false, shiftKey: false }, extra));

test('la tabla de teclas', () => {
  const rows = [
    ['+', 'Equal', { shiftKey: true }, 1],
    ['=', 'Equal', {}, 1],
    ['+', 'NumpadAdd', {}, 1],
    ['-', 'Minus', {}, -1],
    ['0', 'Digit0', {}, 0],
    // Teclado español: la tecla de `-` en EE. UU. escribe «'», la de `=` escribe «¡» y Mayús+0, «=».
    ["'", 'Minus', {}, null],
    ['¡', 'Equal', {}, null],
    ['=', 'Digit0', { shiftKey: true }, null],
    // Una tecla muerta no da carácter: cuenta dónde está.
    ['Dead', 'Equal', {}, 1],
    // AZERTY: la tecla del 0 escribe «à» sin Mayús; sigue restableciendo (y con Mayús escribe «0»).
    ['à', 'Digit0', {}, 0],
    ['0', 'Digit0', { shiftKey: true }, 0],
  ];
  for (const [key, code, extra, want] of rows) {
    assert.strictEqual(press(key, code, extra), want, `${key} / ${code} / ${JSON.stringify(extra)}`);
  }
});

test('sin Ctrl o con Alt no es zoom', () => {
  for (const [key, code] of [['+', 'Equal'], ['=', 'Equal'], ['-', 'Minus'], ['0', 'Digit0'], ['+', 'NumpadAdd'], ['Dead', 'Equal']]) {
    assert.strictEqual(press(key, code, { ctrlKey: false }), null, `sin Ctrl: ${key}`);
    assert.strictEqual(press(key, code, { altKey: true }), null, `con Alt: ${key}`);
  }
  // Cmd en macOS vale como Ctrl.
  assert.strictEqual(press('+', 'Equal', { ctrlKey: false, metaKey: true }), 1);
});
