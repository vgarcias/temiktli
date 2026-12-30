# Fase 43 — Escribir y dar formato en el lienzo: plan

> **Para quien lo ejecute:** superpowers:executing-plans, tarea a tarea, en esta misma sesión.

**Objetivo:** escribir y dar formato a un párrafo, título, elemento de lista o celda en la página, y que en el archivo solo cambie eso.

**Cómo:** el lienzo manda los bloques como un árbol JSON con los números de lo que ya existía. Rust lo escribe de nuevo
copiando del original lo que no cambió, y cambia el documento con `ReplaceDocument`. Si se sigue escribiendo (Ctrl+S), el
cuerpo nuevo se pone alrededor de los bloques en edición, que no se tocan, y Rust les dice sus números nuevos.

**Diseño:** `docs/superpowers/specs/2026-12-29-fase43-escribir-con-formato-design.md`

## Restricciones
- Ninguna biblioteca nueva. Textos en los 7 idiomas, sin nombrar productos de terceros. Commits en español, solo en local.
- En las pruebas, nada de teclas globales ni del portapapeles de quien las ejecuta.

## A qué atender
- Teclas que llegan entre mandar un cambio y recibir el cuerpo nuevo: no se pierden, y un segundo Ctrl+S las guarda.
- Un clic fuera acaba la edición y también elige lo pulsado: el cuerpo no se cambia entre pulsar y soltar.
- Un `<p>` o `<li>` sin cierre escrito, etiquetas en mayúsculas y fines de línea de Windows.
- Una celda o un párrafo vacíos: el `<br>` que pone el navegador para que se vean no se escribe.
- Doble clic en otro bloque nada más salir de uno: espera a que llegue el cuerpo nuevo.

### Tarea 1: escribir los bloques en el texto (`temiktli-core/src/richedit.rs`, nuevo)
**Produce:** `RichNode` (texto, comentario o elemento `{ n, id?, tag, href?, kids }`), `RichEdit { html, marks: Vec<u32>, blocks: usize }`,
`Document::with_rich_blocks(&self, html, from: &[NodeId], blocks: &[RichNode]) -> Result<RichEdit, String>`,
`Document::write_refusal(id) -> Option<&'static str>` (clave de su aviso), `Document::write_target(id) -> Option<NodeId>`,
`Document::write_blocked() -> Vec<NodeId>` (página de servidor).
- [ ] Pruebas: negrita en una palabra con entidades, comentarios y mayúsculas alrededor intactos; quitar media negrita con `id` y
  clase; enlace nuevo, cambiado, quitado y rechazado; partir `<p>` con y sin cierre, `<li>` y título; cambiar de título a
  párrafo; `\r\n`; `&nbsp;` del navegador fuera y del original dentro; lo que no se conoce deja su texto; sin cambios da el mismo texto.
- [ ] Prueba al azar (semilla fija, 3000 casos): el resultado reparsea como lo mandado, lo de fuera está igual y solo hay etiquetas permitidas.
### Tarea 2: Rust (`protocol.rs`, `main.rs`, `pages.rs`, `recovery.rs`, `shortcuts.*`)
**Consume:** tarea 1. **Produce:** mensajes `EditRich { from, blocks, keep }`, `EditRichDraft { from, blocks }`, `WriteRefused { why }`;
en el lienzo, `swap(v, open, inner, file, keep)` con `keep = { blocks, ids }`, `kept()` y `setNoWrite(ids)`; ámbito de atajos `write`.
- [ ] Pruebas: un mensaje de otra página va a la suya; uno de una carga vieja de la misma, no; la copia de recuperación lleva el
  formato; los tres atajos no chocan y solo valen al escribir; los textos existen.
### Tarea 3: el lienzo (`assets/richwrite.js`, nuevo; `editor-inject.js`)
**Consume:** mensajes de la tarea 2. **Produce:** `write.start/target/refusal/order/key/leave/adopt/drop`, y la barra.
- [ ] Escenario `escribir` (`.html` y `.aspx`): cada punto de «Listo cuando» del diseño y los de «A qué atender».
- [ ] Los escenarios que contaban con que Intro acabase la edición o con que entrar lo seleccionase todo se ponen al día.
### Tarea 4: cerrar
- [ ] README en los dos idiomas, `docs/fusion-paridad.md` y `scripts/e2e/README.md`.
- [ ] Todo Rust, clippy, JavaScript y la aplicación; revisión independiente y una pasada de correcciones.
