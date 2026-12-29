# Fase 41 — Pegar en la página con formato y tablas: plan

> **Para quien lo ejecute:** superpowers:executing-plans, tarea a tarea.

**Objetivo:** Ctrl+V en el lienzo pega lo copiado en otro programa como HTML limpio, con listas y tablas.

**Diseño:** `docs/superpowers/specs/2026-12-29-fase41-pegar-con-formato-design.md`

## Restricciones
Ninguna biblioteca nueva; siete idiomas, sin nombrar productos de terceros; commits en español y solo en local; portapapeles siempre fabricado.

## A qué atender
- El segundo nivel de viñetas de Word es una «o» suelta: no es una letra de numeración.
- Una numeración que sigue después de un párrafo (`start`), y dos listas seguidas que empiezan en 1.
- La fila oculta con que Word fija los anchos (`height=0`): da los anchos y no se pega.
- Un `<b style="font-weight:normal">` que envuelve todo lo copiado: no es negrita.
- `<%` escrito en el texto de un documento: en una página de servidor tiene que quedar como texto.
- Solo imágenes copiadas: se dice, y no se pega nada.

### Tarea 1: el convertidor (`crates/temiktli-core/src/richpaste.rs`)
**Produce:** `richpaste::convert(html: &str) -> Rich { html: String, images: usize }`; `html` vacío si no hay nada que pegar. `richpaste::MAX: usize = 5_000_000`.
- [ ] Pruebas con muestras de cada programa, con lo de arriba, y al azar: solo salen etiquetas y atributos permitidos, y las palabras salen todas y en su orden. Implementar. Commit.
### Tarea 2: el lienzo y Rust (`editor-inject.js`, `protocol.rs`, `main.rs`, `locales/*.json`)
**Produce:** `PasteText { text, plain, html: Option<String> }`; avisos `status.rich_pasted`, `status.rich_pasted_no_images_*`, `status.only_images`.
- [ ] Orden: lo copiado en Temiktli, el formato, el texto. Con `plain`, solo el texto. Commit.
### Tarea 3: en la aplicación (`escenarios/pegar.js`) y documentación
- [ ] En `.html` y en `.aspx` dentro de `asp:Content`: pegar, verlo, deshacer y guardar, con el resto igual byte a byte.
- [ ] README en los dos idiomas, paridad y README de las pruebas. Todas las pruebas y revisión independiente.
