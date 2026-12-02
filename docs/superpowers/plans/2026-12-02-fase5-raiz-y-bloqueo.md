# Fase 5: raíz del sitio estable y bloqueo de plantillas — plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** que una página de una subcarpeta (`blog/x.html`) abierta desde el sitio se vea con los
recursos de fuera de su carpeta (`../css/main.css`), y que en las páginas creadas desde una
plantilla solo se pueda cambiar lo que está dentro de sus regiones editables.

**Architecture:** (A) La raíz del sitio deja de calcularse solo a partir de la ruta del documento:
`App` guarda la raíz actual y la conserva mientras el documento nuevo esté dentro de ella. El lienzo
se sirve en la carpeta del documento dentro de esa raíz (`/blog/__canvas.html`), y el navegador
resuelve `../css/main.css` como `/css/main.css`. (B) Una función de texto del core compara lo que
queda fuera de las regiones antes y después de cada orden. Si cambió, el shell deshace la orden y lo
explica. El lienzo además marca los elementos bloqueados para no ofrecer su edición.

**Tech Stack:** Rust (tao + wry + html5ever), JS incrustado en `crates/temiktli-shell/assets/`.

**Spec:** decisiones del usuario del 2026-12-02 (respuestas a las preguntas pendientes de
`handoff/HANDOFF.md`) y `docs/fusion-paridad.md` §5.3.

## Global Constraints

- Solo en la rama `fusion`. Commits pequeños, en español, con estilo `core: …` / `shell: …` / `docs: …`. Sin push.
- Todo texto nuevo de interfaz va en los 7 idiomas `crates/temiktli-shell/locales/{en,es,fr,pt,de,it,pl}.json`. Las claves se escriben enteras, nunca montadas por partes.
- Herramienta para claves: `python handoff/i18n-tools/add_keys.py crates/temiktli-shell/locales <spec.json>`.
- `cargo` necesita `export PATH="$HOME/.cargo/bin:$PATH"`.
- Base de clippy: core 14 avisos y shell 8 (9 en pruebas). Ningún aviso nuevo.
- Al terminar: `bash handoff/i18n-tools/check.sh .`, más `RUSTFLAGS="-D warnings" cargo build`. Después, resumir y **esperar confirmación** del usuario.
- Sin nombres de productos de terceros en código, textos ni documentos.

## Review Focus

1. Abrir con el diálogo un archivo de **fuera** de la raíz actual debe cambiar la raíz a la carpeta de ese archivo (la regla de siempre), no dejar la anterior. → Task 1, `layout_leaves_the_root_for_a_file_outside_it`.
2. Guardar como en otra carpeta **dentro** de la raíz mueve el lienzo a esa carpeta: `save_to` debe recargarlo (`moved`). → Task 2, paso de prueba manual con e2e.
3. Indentar el documento (Edición → Indentar) en una página de plantilla no debe bloquearse solo por cambiar espacios fuera de las regiones. → Task 3, `whitespace_outside_regions_is_not_a_change`.
4. Una página con marcas rotas (región sin cerrar) no debe quedar bloqueada del todo ni romper la edición: se trata como página normal. → Task 3, `broken_marks_do_not_lock`.
5. Al escribir en la vista de código fuera de una región, el código debe volver al texto del documento y no quedar desincronizado. → Task 4, `code_view_resyncs_after_a_rejected_edit` (comprobación de `code_force`).

---

### Task 1: `site_layout` con raíz actual

**Files:**
- Modify: `crates/temiktli-shell/src/main.rs:290-307` (`site_layout`) y su prueba `a_template_in_templates_belongs_to_the_site_above` (~2878).

**Interfaces:**
- Produces: `fn site_layout(path: Option<&Path>, current_root: Option<&Path>) -> (Option<PathBuf>, String)`.
  Si `current_root` es `Some(r)` y la carpeta de `path` está dentro de `r` (comparación canonicalizada, como `rel_within`), devuelve `(Some(r), "<carpeta relativa>/")`, con `""` si es la propia `r`. Si no, se aplica la regla actual (carpeta del documento; `.dwt` en `Templates/` → la de arriba).

- [ ] **Step 1: Write the failing tests**. Van en el módulo de pruebas de `main.rs` y usan carpetas reales en un `tempdir` (hace falta canonicalizar).

```rust
#[test]
fn layout_keeps_the_root_for_a_page_inside_it() {
    // raíz/ con blog/x.html y Templates/base.dwt
    assert_eq!(site_layout(Some(&root.join("blog/x.html")), Some(&root)), (Some(root.clone()), "blog/".into()));
    assert_eq!(site_layout(Some(&root.join("index.html")), Some(&root)), (Some(root.clone()), String::new()));
    assert_eq!(site_layout(Some(&root.join("Templates/base.dwt")), Some(&root)), (Some(root.clone()), "Templates/".into()));
}
#[test]
fn layout_leaves_the_root_for_a_file_outside_it() {
    // otro/p.html fuera de raíz/ → raíz = otro/
    assert_eq!(site_layout(Some(&other.join("p.html")), Some(&root)).0, Some(other.clone()));
}
```
Las aserciones de la prueba actual pasan a llamarse con `None` como segundo argumento y no cambian.
El valor devuelto en `Some(r)` debe ser exactamente el `current_root` recibido, no su forma canonicalizada.

- [ ] **Step 2:** `cargo test -p temiktli-shell layout_` debe fallar al compilar (aridad).
- [ ] **Step 3:** Implementar. Los demás usos de `site_layout` pasan temporalmente `None` para que compile.
- [ ] **Step 4:** `cargo test -p temiktli-shell` debe pasar entero.
- [ ] **Step 5:** Commit `shell: site_layout conserva la raíz actual si el documento está dentro`.

### Task 2: `App` guarda la raíz y la usa en todo

**Files:**
- Modify: `crates/temiktli-shell/src/main.rs`: struct `App` (campo nuevo), `site_root`, `doc_rel`, `sync_shared` (~2680), `load_canvas` (~2694), `save_to` (~2788), `install_document` (~2740), renombrado (~2583-2587), `new_page_from_template`/`save_as_template` (~1164) y arranque (~4048-4077).

**Interfaces:**
- Consumes: `site_layout(path, current_root)` de Task 1.
- Produces: el campo `App::root: Option<PathBuf>` y los métodos `fn layout(&self) -> (Option<PathBuf>, String)` (= `site_layout(self.path.as_deref(), self.root.as_deref())`) y `fn set_path(&mut self, path: Option<PathBuf>)`. `set_path` asigna `self.path` y recalcula `self.root = self.layout().0`. Con `path = None`, `root` queda en `None`, como hasta ahora (`has_folder` falso).

- [ ] **Step 1:** Sustituir cada `self.path = …` por `self.set_path(…)`, y cada `site_layout(self.path.as_deref())` por `self.layout()`. En `save_to`, `moved` compara `self.layout()` con `site_layout(Some(&target), self.root.as_deref())`. En `save_as_template`, la comprobación `same_dir(&new_root, &root)` sigue valiendo con la llamada de dos argumentos. Al arrancar, se usa `site_layout(path, None)`.
- [ ] **Step 2:** `cargo test --workspace` y `cargo clippy --workspace --all-targets` deben quedar como la base.
- [ ] **Step 3: Prueba e2e.** Añadir un caso a `scripts/e2e/paridad.js` con un sitio de prueba que tenga `css/main.css` (`p{color:rgb(1,2,3)}`), `index.html` y `blog/x.html` (con `<link href="../css/main.css">` y `<p>x</p>`). Abrir `index.html`, abrir `blog/x.html` desde el panel y comprobar en el lienzo que el color calculado de `p` es `rgb(1, 2, 3)` y que el panel sigue mostrando `css/`. Ejecutar según `scripts/e2e/README.md`: deben pasar todos los casos.
- [ ] **Step 4:** Actualizar `docs/fusion-paridad.md` §5.3: el hallazgo de las subcarpetas queda «Corregido en la Fase 5», con una línea sobre el límite. Ese límite es que abrir directamente con el diálogo `blog/x.html` sin pasar antes por el sitio sigue tomando `blog/` como raíz.
- [ ] **Step 5:** Commit `shell: la raíz del sitio se conserva al abrir páginas de sus subcarpetas` (código, e2e y docs juntos, o e2e y docs en un segundo commit `docs: …`).

### Task 3: core — ¿cambió algo fuera de las regiones?

**Files:**
- Modify: `crates/temiktli-core/src/template.rs` (función nueva y sus pruebas en el mismo archivo).

**Interfaces:**
- Produces: `pub fn locked_text(page: &str) -> Option<String>`. Si `template_of(page)` es `Some` y `regions(page, Marks::Instance)` es `Ok`, devuelve el texto de la página sin el **contenido** de cada región (las marcas sí se quedan), con cada tanda de espacios en blanco reducida a un espacio. Si no, devuelve `None` (no es página de plantilla o sus marcas están rotas, así que no hay bloqueo).
- Produces: `pub fn changes_locked_text(before: &str, after: &str) -> bool`, que es `locked_text(before).is_some_and(|b| locked_text(after).as_deref() != Some(b.as_str()))`. Si `after` rompe las marcas, cuenta como cambio.

- [ ] **Step 1: Write the failing tests**

```rust
const PAGE: &str = "<!-- InstanceBegin template=\"/Templates/b.dwt\" --><html><body><nav>Menú</nav>\
<!-- InstanceBeginEditable name=\"body\" --><p>Hola</p><!-- InstanceEndEditable --></body></html><!-- InstanceEnd -->";

#[test] fn editing_inside_a_region_is_allowed() {
    assert!(!changes_locked_text(PAGE, &PAGE.replace("<p>Hola</p>", "<p>Adiós</p><p>2</p>")));
}
#[test] fn editing_outside_a_region_is_a_change() {
    assert!(changes_locked_text(PAGE, &PAGE.replace("Menú", "Otro")));
    assert!(changes_locked_text(PAGE, &PAGE.replace("<nav>", "<nav class=\"x\">")));
}
#[test] fn breaking_the_marks_is_a_change() {
    assert!(changes_locked_text(PAGE, &PAGE.replace("<!-- InstanceEndEditable -->", "")));
}
#[test] fn whitespace_outside_regions_is_not_a_change() {
    assert!(!changes_locked_text(PAGE, &PAGE.replace("<body><nav>", "<body>\n  <nav>")));
}
#[test] fn broken_marks_do_not_lock() {
    let broken = PAGE.replace("<!-- InstanceEndEditable -->", "");
    assert_eq!(locked_text(&broken), None);
    assert!(!changes_locked_text(&broken, &broken.replace("Menú", "Otro")));
}
#[test] fn pages_without_template_are_not_locked() {
    assert!(!changes_locked_text("<p>a</p>", "<p>b</p>"));
}
```

- [ ] **Step 2:** `cargo test -p temiktli-core template::` debe fallar (las funciones no existen).
- [ ] **Step 3:** Implementar en `template.rs` con `regions` y `template_of`, que ya existen.
- [ ] **Step 4:** `cargo test -p temiktli-core` debe pasar.
- [ ] **Step 5:** Commit `core: detectar cambios fuera de las regiones editables de una página de plantilla`.

### Task 4: shell — rechazar las órdenes que tocan lo bloqueado

**Files:**
- Modify: `crates/temiktli-shell/src/main.rs`: `run` (~1948) y el manejo de `FromWebview::Select`.
- Modify: los 7 `crates/temiktli-shell/locales/*.json` (claves nuevas en `status`).

**Interfaces:**
- Consumes: `template::changes_locked_text` de Task 3.
- Produces: claves `status.template_locked` y `status.template_locked_select`.

- [ ] **Step 1: Write the failing test** en el módulo de pruebas de `main.rs`. Sigue el patrón de las pruebas que ya construyen un `App` o la lógica de `run`. Si `App` no se puede crear en pruebas, extraer la decisión a `fn guard_locked(before: &str, after: &str) -> Result<(), String>` y probar esa función: con `PAGE` de Task 3, cambiar `Menú` da `Err(t("status.template_locked"))` y cambiar `Hola` da `Ok(())`.
  Si `App` sí se puede crear, `code_view_resyncs_after_a_rejected_edit` envía `SetSource` con `Menú` cambiado y comprueba que el documento no cambia y que `code_force` queda en `true`.
- [ ] **Step 2:** Comprobar que falla.
- [ ] **Step 3:** Implementar. En `run`, **solo si** `self.locked` (un `bool` que se calcula en `set_path`/`install_document`/tras `SetSource` como `template::locked_text(&saved).is_some()`, para no serializar dos veces en documentos normales):
  - guardar `before = self.doc.to_saved_html().html`;
  - ejecutar la orden;
  - si `changes_locked_text(&before, &after)`, llamar a `self.history.undo(&mut self.doc)`, proyectar sus parches, poner `self.status = t("status.template_locked")`, `self.code_dirty = self.code_force = true` y devolver `None`.

  Deshacer y rehacer no pasan por esta comprobación. En `Select`, si el elemento está fuera de toda región, poner `status.template_locked_select`. Para saber si lo está, usar `source_index(&saved).outer_range(id)`: el elemento está bloqueado si su rango no queda dentro del `content` de ninguna región.
  Textos (es / en; los otros 5 traducidos igual):
  - `template_locked`: «🔒 Este cambio toca una parte que fija la plantilla: solo se editan sus regiones editables» / "🔒 This change touches a part fixed by the template: only its editable regions can be edited".
  - `template_locked_select`: «🔒 Fijado por la plantilla: no se puede editar aquí» / "🔒 Fixed by the template: it can't be edited here".
- [ ] **Step 4:** `bash handoff/i18n-tools/check.sh .` en verde (incluidas las pruebas de claves en los 7 idiomas).
- [ ] **Step 5:** Commit `shell: las páginas de plantilla rechazan los cambios fuera de sus regiones`.

### Task 5: lienzo — no ofrecer la edición de lo bloqueado

**Files:**
- Modify: `crates/temiktli-shell/assets/editor-inject.js` (`window.__tk.setLocked`, `startEdit` ~498, arrastre).
- Modify: `crates/temiktli-shell/src/main.rs` (enviar la lista tras `Ready` del lienzo y tras cada `run`).
- Test: `crates/temiktli-shell/assets/locks.test.js` (nuevo, del mismo estilo que `highlight.test.js`), si la lógica se puede separar en una función pura. Si no, el caso e2e del paso 4.

**Interfaces:**
- Consumes: el cálculo de «fuera de toda región» de Task 4, extraído como `fn locked_ids(&self) -> Vec<NodeId>`. Devuelve los elementos cuyo `outer_range` no está dentro de ninguna región **y** que no contienen ninguna. Los contenedores de una región (por ejemplo `body`) no se marcan, para que se pueda llegar a sus hijos.
- Produces: `window.__tk.setLocked(ids: number[])`. Marca esos elementos con `data-tk-locked` (atributo del editor, que no se guarda: comprobar que `to_clean_html` lo quita como los demás `data-tk-*`, o ponerlo solo en el DOM del lienzo). `startEdit` no edita un elemento con `closest('[data-tk-locked]')`, y el arrastre desde o hacia uno responde como destino no válido. Estilo: `cursor: not-allowed` sobre `[data-tk-locked]`.

- [ ] **Step 1:** Prueba que falla, en `locks.test.js` o en `paridad.js`. Con una página de plantilla, doble clic en el `<nav>` no lo vuelve editable (`isContentEditable === false`) y doble clic en el `<p>` de la región sí.
- [ ] **Step 2:** Comprobar que falla.
- [ ] **Step 3:** Implementar. El shell llama a `eval(&self.canvas, "window.__tk && window.__tk.setLocked([...])")` cuando el lienzo avisa con `Ready` y después de cada `run` que cambie el documento (solo si `self.locked`; si no, `setLocked([])` una vez al cambiar de documento).
- [ ] **Step 4:** `bash handoff/i18n-tools/check.sh .` y la prueba e2e completa deben salir en verde.
- [ ] **Step 5:** Actualizar `docs/fusion-paridad.md`: en §1 la fila de plantillas pasa a decir que el bloqueo está hecho, y en §5.3 lo pendiente queda solo en las regiones opcionales y repetibles. Commit `shell: el lienzo no ofrece editar lo que fija la plantilla`.

### Cierre de la fase

- [ ] `RUSTFLAGS="-D warnings" cargo build && cargo test --workspace`, clippy contra la base, las pruebas JS y la e2e.
- [ ] Resumir al usuario y **esperar confirmación** antes de la Fase 6.

---

## Hoja de ruta de las tandas siguientes (un plan propio cada una)

Cada tanda se planifica en detalle al empezarla, después de confirmar la anterior. Antes de cada plan
hay que preguntar lo que esté abierto (regla 7 del traspaso).

| Fase | Tanda | Funciones (§1 de `fusion-paridad.md`) | Preguntas antes de planificar |
|------|-------|----------------------------------------|-------------------------------|
| 6 | Gestión de archivos | Archivos recientes (12), pantalla de inicio con recientes, revertir al disco, maquetas en Nuevo (5), localizar el archivo en el árbol. Los recientes guardan además la raíz del sitio, así se cierra el límite de la Task 2. | Qué maquetas; si la pantalla de inicio sustituye a la página en blanco. |
| 7 | Editor de código | Comentar y descomentar, duplicar línea, mayúsculas y minúsculas, ir a línea, resaltar la etiqueta pareja, seleccionar padre o hijo y equilibrar en el código, editar otros tipos (JS, JSON, SVG, TXT, LESS/SCSS, PHP, XML), barra de archivos relacionados. | **Varios documentos en pestañas** cambia el modelo de `App` (un documento): ¿entra o se queda fuera? |
| 8 | Paneles | Árbol DOM con menú contextual, historial de deshacer navegable, propiedades de página (título, fuente, colores). | Dónde va cada panel (pestañas de `panel.html`). |
| 9 | Preferencias y extras | Preferencias (tema oscuro, acento, fuente de código, tabulación, fin de línea, ajuste…), CSV/TSV ↔ tabla, externalizar JS, vista previa en el navegador externo, paquetes de idioma del usuario. | Qué opciones de las ~25 de Zahualli; dónde vive la configuración (`config.rs`, modo portable). |
