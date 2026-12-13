// Pruebas del arranque del lienzo. Ejecutar con: node crates/temiktli-shell/assets/editor-inject.test.js
// El webview corre editor-inject.js al crear el documento, antes de que exista <html>: el
// script entero tiene que llegar al final sin fallar y dejar el resto para cuando haya página.
'use strict';
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const src = fs.readFileSync(path.join(__dirname, 'editor-inject.js'), 'utf8');

const sent = [];
const docListeners = {};
const observed = [];
const root = {
  style: { removeProperty() {}, setProperty(k, v) { this[k] = v; } },
  appendChild() {},
};
const noop = () => {};
const document = {
  documentElement: null, // como al crearse el documento
  body: null,
  readyState: 'loading',
  addEventListener(type, fn) { (docListeners[type] = docListeners[type] || []).push(fn); },
  removeEventListener: noop,
  querySelector: () => null,
  querySelectorAll: () => [],
  createElement: () => ({ style: {}, setAttribute: noop, appendChild: noop, classList: { add: noop, remove: noop } }),
};
class ResizeObserver {
  constructor(fn) { this.fn = fn; }
  observe(el) {
    // Como el navegador: observar algo que no es un elemento es un TypeError.
    if (!el) throw new TypeError("Failed to execute 'observe' on 'ResizeObserver'");
    observed.push(el);
  }
}
const window = {
  ipc: { postMessage: (s) => sent.push(JSON.parse(s)) },
  addEventListener: noop,
  sessionStorage: null,
  scrollX: 0,
  scrollY: 0,
};
const ctx = {
  window, document, ResizeObserver,
  location: { search: '' },
  getComputedStyle: () => ({ backgroundColor: 'rgba(0, 0, 0, 0)' }),
  getSelection: () => ({ toString: () => '' }),
  requestAnimationFrame: noop,
  setTimeout, clearTimeout, console,
};
ctx.window.window = ctx.window;

// 1. Cargar antes de que exista <html> no lanza nada.
assert.doesNotThrow(() => vm.runInNewContext(src, ctx), 'el script falla antes de que exista <html>');

// 2. Al cargar la página: se observa <html> para recolocar el recuadro y el lienzo queda
// con fondo blanco si la página no trae el suyo.
document.documentElement = root;
document.readyState = 'interactive';
for (const fn of docListeners.DOMContentLoaded || []) fn();
assert.deepEqual(observed, [root], 'no se observa <html> al cargar la página');
assert.equal(root.style['background-color'], '#fff', 'el lienzo se queda sin fondo');

// 3. El lienzo no manda `Ready`: su recarga la avisa `CanvasLoaded` desde Rust, y `Ready`
// repone el texto de la vista de código (se perdería lo que se está escribiendo).
assert.ok(!sent.some((m) => m.type === 'Ready'), 'el lienzo manda Ready');

console.log('editor-inject: ok');
