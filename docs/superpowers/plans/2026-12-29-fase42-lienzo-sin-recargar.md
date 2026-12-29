# Fase 42 — Cambiar el documento del lienzo sin recargarlo: plan

> **Para quien lo ejecute:** superpowers:executing-plans, tarea a tarea.

**Objetivo:** que ninguna tecla se pierda tras deshacer, rehacer, pegar o escribir en el código.

**Diseño:** `docs/superpowers/specs/2026-12-29-fase42-lienzo-sin-recargar-design.md`

## Restricciones
Ninguna biblioteca ni texto nuevos; commits en español y solo en local; teclas de prueba solo a la ventana de la prueba.

## A qué atender
- Un cambio que llega con el lienzo todavía cargando: se recarga. `CanvasLoaded` lleva la versión de su carga: el aviso de una anterior no cuenta.
- Un parche a la cabecera (`SetAttr`, `Insert`) cambia lo de fuera del cuerpo sin recargar: hay que recordarlo.
- La página cambia de carpeta: las rutas relativas son otras, se recarga.
- Un texto que se está escribiendo en el lienzo no puede mandarse a medias al quitar su cuerpo.
- `shadowrootmode` en el cuerpo: solo lo monta una carga de verdad, se recarga.

### Tarea 1: qué hay fuera y dentro del cuerpo (`temiktli-core/src/dom.rs`)
**Produce:** `Document::canvas_frame() -> Option<String>`, `Document::canvas_body() -> Option<(String, String)>` (etiqueta de apertura e interior).
- [ ] Pruebas: iguales tras cambiar el cuerpo, distintos tras cambiar cabecera, `<html>` o doctype; `None` con `<frameset>`.
### Tarea 2: el cambio (`main.rs`, `protocol.rs`, `editor-inject.js`)
**Produce:** `App::update_canvas()`, `window.__tk.swap(v, open, inner)`, `CanvasLoaded { v }`, `CanvasSwapFailed`.
- [ ] El escenario `sin-recargar` falla con `new41.exe` y pasa con el cambio.
### Tarea 3: comprobar
- [ ] Todo Rust, JavaScript y la aplicación; revisión independiente.
