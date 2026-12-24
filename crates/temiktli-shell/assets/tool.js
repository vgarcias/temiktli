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
    // Recargar la página de la herramienta la dejaría a medias.
    if (e.key === 'F5' || ((e.ctrlKey || e.metaKey) && e.code === 'KeyR')) e.preventDefault();
    const zoom = window.__zoomKey(e);
    if (zoom !== null && zoom !== undefined) { e.preventDefault(); send({ type: 'ZoomCanvas', step: zoom }); return; }
    if (e.key === 'Escape' && !e.defaultPrevented && !e.isComposing) { e.preventDefault(); window.toolClose(); }
  });
})();
