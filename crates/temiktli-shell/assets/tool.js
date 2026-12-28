// Lo común de las ventanas de herramienta (comparar, publicar, conexiones, Git). Cada página pone
// `<body data-tool="nombre">` y define `window.__tool = { update(datos) }`; Rust le manda ahí su
// estado y le llega lo que se envía con `toolSend(datos)` (ver `tools.rs`).
(function () {
  'use strict';
  const tool = document.body.dataset.tool;
  const send = (m) => window.ipc.postMessage(JSON.stringify(m));
  window.toolSend = (msg) => send({ type: 'Tool', tool, msg });
  window.toolClose = () => send({ type: 'CloseTool', tool });
  window.__i18n.apply();
  addEventListener('keydown', (e) => {
    // De los atajos (`keymap.js`), aquí solo vale el zoom: los demás actúan sobre la página. Ninguno
    // llega al navegador interno, que recargaría la herramienta a medias.
    const order = window.__keys.match(e);
    if (order !== null) { e.preventDefault(); if (order && order.msg.type === 'ZoomCanvas') send(order.msg); return; }
    if (e.key === 'Escape' && !e.defaultPrevented && !e.isComposing) { e.preventDefault(); window.toolClose(); }
  });
})();
