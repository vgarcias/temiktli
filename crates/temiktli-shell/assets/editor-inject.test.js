// Pruebas del arranque del lienzo. Ejecutar con: node crates/temiktli-shell/assets/editor-inject.test.js
// El webview corre editor-inject.js al crear el documento, antes de que exista <html>: el
// script entero tiene que llegar al final sin fallar y dejar el resto para cuando haya página.
'use strict';
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const read = (name) => fs.readFileSync(path.join(__dirname, name), 'utf8');
const src = read('editor-inject.js').replace('/*RICHWRITE*/null', () => read('richwrite.js').trimEnd());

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
  innerHeight: 600,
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

// 4. En una celda o una fila, la pestaña azul se pone fuera de la tabla: encima de la celda taparía
// la de arriba, que en una fila baja ya no se podría pulsar.
const made = [];
document.createElement = (tag) => {
  const el = { tag, style: {}, setAttribute: noop, appendChild: noop, addEventListener: noop, isConnected: true };
  made.push(el);
  return el;
};
const box = (top, height) => ({ top, bottom: top + height, left: 0, width: 40, height });
const tableBox = box(100, 60);
const element = (tagName, rect) => ({
  tagName, id: '', parentElement: null, getAttribute: () => null,
  getBoundingClientRect: () => rect, closest: (s) => (s === 'table' ? { getBoundingClientRect: () => tableBox } : null),
});
let picked = element('TD', box(130, 20));
document.querySelector = () => picked;
const show = () => { window.__tk.apply({ type: 'Highlight', id: 1 }); return made.find((e) => e.tag === 'span').style; };
assert.equal(show().bottom, 'calc(100% + 30px)', 'la pestaña de una celda no sube hasta encima de la tabla');
picked = element('TR', box(130, 20));
assert.equal(show().bottom, 'calc(100% + 30px)', 'la pestaña de una fila tapa la de encima');
// Sin sitio encima de la tabla (está en lo alto de la página): debajo de ella.
Object.assign(tableBox, box(8, 60));
picked = element('TD', box(30, 20));
assert.equal(show().top, 'calc(100% + 20px)', 'la pestaña no baja hasta debajo de la tabla');
assert.equal(show().bottom, 'auto');
// Con la tabla empezada más arriba de lo que se ve, se queda junto a la celda: si no, no se vería.
window.scrollY = 500;
Object.assign(tableBox, box(-300, 600));
picked = element('TD', box(130, 20));
assert.equal(show().bottom, '100%');
// Tampoco debajo si el final de la tabla no se ve: en la primera fila va dentro, y en otra, encima.
window.scrollY = 0;
Object.assign(tableBox, box(8, 4000));
picked = element('TD', box(8, 20));
assert.equal(show().top, '0', 'la pestaña queda fuera de la vista en una tabla alta');
picked = element('TD', box(130, 20));
assert.equal(show().bottom, '100%');
// Lo que no es celda ni fila, como siempre.
window.scrollY = 0;
Object.assign(tableBox, box(100, 60));
picked = element('P', box(130, 20));
assert.equal(show().bottom, '100%');

console.log('editor-inject: ok');
