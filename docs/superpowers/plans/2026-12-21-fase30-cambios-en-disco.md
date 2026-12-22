# Fase 30 — Aviso de cambios en disco: plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** enterarse de que otro programa cambió un archivo abierto y no pisarlo nunca sin preguntar.

**Architecture:** un módulo nuevo, `disk.rs`, guarda la huella de cada archivo (fecha, tamaño y hash del contenido) y dice qué le pasó. `Page` y `TextBuf` llevan esa huella. `App` comprueba al recibir `CheckDisk` (al volver a la ventana), al activar una pestaña y antes de guardar.

**Tech Stack:** Rust (`temiktli-core::protocol`, `temiktli-shell`), `rfd` para las preguntas, e2e con `scripts/e2e/paridad.js`.

**Spec:** `docs/superpowers/specs/2026-12-21-fase30-cambios-en-disco-design.md`

## Global Constraints

- `export PATH="/c/Users/v_gar/.cargo/bin:$PATH"`. `cargo build` y `cargo clippy --workspace --all-targets` sin avisos. Sin dependencias nuevas.
- Comentarios, textos y commits en español. Toda clave nueva va en los 7 `locales/*.json`. Ningún texto nombra productos de terceros.
- Recargar una plantilla no actualiza sus páginas.
- `rfd` no permite botones con texto propio en Windows sin otra característica: los botones son los del sistema y el texto dice qué hace cada uno, como ya hace `rename_buttons`.
- No confirmar `.agents/`, `bash.exe.stackdump` ni `skills-lock.json`. No subir nada sin preguntar.

## Review Focus

- Cancelar «Sobrescribir» devuelve el foco a la ventana: no debe salir enseguida la otra pregunta por la misma versión. → Tarea 1 (`asked`) y e2e.
- Otro programa cambia el archivo sin variar tamaño ni fecha: guardar lo detecta igual. → Tarea 1 (`deep`).
- El archivo desaparece y vuelve con el mismo contenido (cambiar de rama y volver): la pestaña deja de estar «sin guardar», sin preguntas. → Tarea 2.
- El archivo nuevo no se puede abrir (codificación desconocida, anidado de más): no se toca la pestaña y se avisa. → Tarea 2.
- Una hoja que otro programa regenera a menudo: recargarla no borra lo que se podía rehacer en la página. → Tarea 2.

---

### Task 1: La huella de un archivo (`disk.rs`)

**Files:**
- Create: `crates/temiktli-shell/src/disk.rs` (con sus pruebas)
- Modify: `crates/temiktli-shell/src/main.rs` (`mod disk;`)

**Interfaces — Produces:**

```rust
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DiskMark { modified: Option<SystemTime>, len: u64, hash: u64 }
impl DiskMark {
    /// Tras leer o escribir `bytes` en `path`.
    pub(crate) fn of(path: &Path, bytes: &[u8]) -> DiskMark;
    pub(crate) fn same_content(&self, other: &DiskMark) -> bool; // len y hash
}
/// Lo que una pestaña sabe de su archivo.
#[derive(Clone, Debug, Default)]
pub(crate) struct DiskState {
    pub known: Option<DiskMark>,  // lo último leído o escrito; None: no existe
    pub asked: Option<DiskMark>,  // versión de otro programa por la que ya se preguntó
}
pub(crate) enum DiskChange { Same, Changed(DiskMark), Gone, Unreadable(String) }
impl DiskState {
    /// `deep`: compara el contenido aunque fecha y tamaño coincidan (antes de guardar).
    pub(crate) fn check(&mut self, path: &Path, deep: bool) -> DiskChange;
    pub(crate) fn is_asked(&self, mark: &DiskMark) -> bool; // por contenido
    pub(crate) fn settle(&mut self, mark: Option<DiskMark>); // known = mark, asked = None
}
/// Como `encoding::read`, con la huella de los mismos bytes.
pub(crate) fn read(path: &Path) -> std::io::Result<(Option<(String, FileEncoding)>, DiskMark)>;
```

- [ ] **Paso 1: pruebas que fallan**, en `disk.rs`:
  - `our_own_write_is_not_a_change`: escribir, `settle(Some(DiskMark::of(..)))` → `check(p, false)` y `check(p, true)` dan `Same`.
  - `a_new_date_with_the_same_bytes_is_not_a_change`: mover la fecha con `File::set_modified` → `Same`, y `known` queda con la fecha nueva.
  - `other_content_is_a_change`: `b"uno"` → `b"otro"` → `Changed`.
  - `same_size_and_date_is_only_seen_in_depth`: `b"uno"` → `b"dos"` reponiendo la fecha → `check(p, false)` es `Same`; `check(p, true)`, `Changed`.
  - `a_missing_file_is_gone_once`: borrado → `Gone`; tras `settle(None)` → `Same`; si reaparece → `Changed`.
  - `a_version_already_asked_about_is_remembered`: con `asked = Some(m)`, `is_asked(&m)`; con otro contenido, no.
- [ ] **Paso 2:** `cargo test -p temiktli-shell disk::` → no compila.
- [ ] **Paso 3: implementar.** `hash` con `std::hash::DefaultHasher`. La fecha se toma antes de leer los bytes: si cambia entre medias, la próxima comprobación lo ve. `NotFound` es `Gone`; cualquier otro error, `Unreadable`.
- [ ] **Paso 4:** la misma orden → PASS.
- [ ] **Paso 5: commit** `disco: huella de los archivos abiertos` (con el diseño y este plan).

### Task 2: Recargar una pestaña y llevar la huella al día

**Files:**
- Modify: `crates/temiktli-shell/src/main.rs` (`TextBuf`, `new_text_buf`, `read_page`, `load_buffer_in`, `load_new_buffer`, `revert`), `pages.rs` (`Page`, `opened_page_text`, `load_page`), `saving.rs` (`write_buf`, `write_saved`)
- Modify: `locales/*.json` (`step.reload_disk`: «recargar del disco»)

**Interfaces:**
- Consumes: Tarea 1.
- Produces: `Page::disk: DiskState`, `TextBuf::disk: DiskState`, `TextBuf::detached: bool` (el disco ya no tiene `saved`: cuenta en `dirty()`), y

```rust
// disk.rs. Error: el motivo, y la pestaña no se tocó.
pub(crate) fn reload_page(page: &mut Page) -> Result<Vec<Patch>, String>;
pub(crate) fn reload_buf(buf: &mut TextBuf) -> Result<TextEdit, String>;
```

- [ ] **Paso 1: pruebas que fallan** (en `disk.rs`, con `layout_fixture`):
  - `a_reloaded_page_is_clean_and_undoable`: abrir `<h1>uno</h1>\r\n`, escribir fuera `<h1>dos</h1>\r\n`, `reload_page` → `to_saved_html().html` es lo del disco, `!dirty`, un `Step::Doc` en `undo_log`; tras `history.undo`, el texto es el de `uno`.
  - `a_reloaded_page_takes_the_new_encoding`: de UTF-8 a windows-1252 (`b"<h1>A\xf1o</h1>"`) → `encoding.name() == "windows-1252"` y guardar da los mismos bytes.
  - `a_reloaded_template_instance_is_not_refused`: con `INSTANCE`, un cambio externo en lo fijado por la plantilla se carga.
  - `an_unreadable_version_leaves_the_tab_alone`: `b"\x89PNG\0"` → `Err`, y texto, `dirty` y `disk.known` iguales.
  - `a_reloaded_file_is_clean_and_keeps_its_eol`: hoja con `\r\n` → `!dirty()`, `tab_on_disk` da los bytes del disco, y el `TextEdit` lleva `before` y `after`.
  - `a_detached_file_is_dirty_until_saved`: `detached = true` → `dirty()`; tras `write_buf`, no, y `disk.known` es lo escrito.
- [ ] **Paso 2:** `cargo test -p temiktli-shell disk::` → falla.
- [ ] **Paso 3: implementar.**
  - `reload_page`: `disk::read` → `page_doc` (rechaza lo demasiado anidado) → `execute_guarded` con `ReplaceDocument` llamado `step.reload_disk` y `Guard::Unlocked` → `doc.rebase_source(text)`, `encoding`, `doc_eol`, `dirty = false`, `code_force = true`, `disk.settle`.
  - `reload_buf`: rehace `text`, `saved`, `raw`, `eol` y las dos codificaciones; quita `detached`.
  - `read_page` devuelve también el `DiskMark`. Todo sitio que lee o escribe el archivo de una pestaña llama a `settle`; una página que nace de un búfer con cambios hereda su `DiskState`. `write_saved` toma la huella de los bytes que escribió.
- [ ] **Paso 4:** `cargo test --workspace` → PASS.
- [ ] **Paso 5: commit** `disco: recargar una pestaña como un paso que se deshace`.

### Task 3: Comprobar al volver a la ventana y al activar una pestaña

**Files:**
- Modify: `crates/temiktli-core/src/protocol.rs` (`FromWebview::CheckDisk`) y su prueba en `lib.rs`
- Modify: `crates/temiktli-shell/src/disk.rs` (`impl App`), `main.rs` (`handle`, bucle de eventos), `locales/*.json`

**Interfaces — Produces:** `App::check_disk(&mut self, only: Option<&tabs::TabId>)` y

```rust
pub(crate) enum OnChange { Reload, Ask, Adopt, Nothing }
/// `same_text`: el disco tiene justo lo que la pestaña. `asked`: ya se preguntó por esa versión.
pub(crate) fn on_change(dirty: bool, same_text: bool, asked: bool) -> OnChange;
```

- [ ] **Paso 1: comprobar el foco en la aplicación real.** Con un `eprintln!` provisional en `WindowEvent::Focused(true)`, abrir la aplicación, pasar a otra ventana y volver, con el foco antes en el lienzo, en el código y en el panel. Si llega siempre, se usa. Si no, mandan `CheckDisk` las vistas en su `window` `focus`. Quitar el `eprintln!` y anotar aquí el resultado.
- [ ] **Paso 2: pruebas que fallan:** `CheckDisk` se lee de `{"type":"CheckDisk"}`; `on_change`: `(_, true, _)` → `Adopt`, `(false, false, _)` → `Reload`, `(true, false, false)` → `Ask`, `(true, false, true)` → `Nothing`.
- [ ] **Paso 3: textos** (español; traducir a los otros seis):
  - `dialog.disk_changed_title`: «Cambiado en el disco»
  - `dialog.disk_changed_text`: «Otro programa cambió estos archivos, que tienen cambios sin guardar aquí:\n\n{list}\n\nSí: recargarlos del disco (se puede deshacer).\nNo: conservar lo mío.»
  - `status.disk_reloaded`: «Recargado del disco: {list}»
  - `status.disk_kept`: «Se conserva lo tuyo: {list}»
  - `status.disk_gone`: «⚠ Ya no está en el disco; guardar lo vuelve a crear: {list}»
  - `status.disk_reload_failed`: «⚠ Cambió en el disco y no se pudo recargar: {list}»
- [ ] **Paso 4: implementar `check_disk`.** Recorre las pestañas con archivo (sin la de relleno) o solo `only`, con `check(path, false)`:
  - `Reload`: recarga. `Adopt`: `settle`, y la pestaña queda sin cambios. `Ask`: se junta para una sola pregunta (`YesNo`). «Sí» recarga todas; «No» hace `settle` con la versión nueva, y en un búfer pone `detached = true`.
  - `Gone`: `settle(None)`; la página queda `dirty` y el búfer, `detached`. `Unreadable`: nada.
  - La página del lienzo proyecta sus parches como `run_guarded` y conserva la selección por posición (`selection_key`, `restore_selection`). Un búfer recargado añade su `Step::Text` a `page.undo_log` sin vaciar `redo_log`, y llama a `tab_text_changed`. Si es el activo, `code_dirty` y `code_force`.
  - Los avisos de la barra se juntan; sin novedades, la barra no se toca.
- [ ] **Paso 5: conectar.** `Focused(true)` de la ventana principal manda `CheckDisk` por un `EventLoopProxy` (no abre diálogos dentro del evento). `handle` llama a `check_disk(None)` con `CheckDisk`, y a `check_disk(Some(&activa))` tras `ActivateTab` y `CycleTab`.
- [ ] **Paso 6:** `cargo test --workspace` → PASS.
- [ ] **Paso 7: commit** `disco: recargar o preguntar al volver a la ventana y al cambiar de pestaña`.

### Task 4: Preguntar antes de guardar encima

**Files:**
- Modify: `crates/temiktli-shell/src/saving.rs` (`save_page`, `save_file`, `save_tabs`), `disk.rs`, `locales/*.json`

**Interfaces — Produces:**

```rust
pub(crate) enum BeforeSave { Write, Reload, Ask(DiskMark), Refuse(String) }
/// `dirty`: la pestaña tiene cambios propios.
pub(crate) fn before_save(state: &mut DiskState, path: &Path, dirty: bool) -> BeforeSave;
```

- [ ] **Paso 1: pruebas que fallan** de `before_save`: sin cambios fuera → `Write`; borrado → `Write` (lo vuelve a crear); cambiado y `dirty` → `Ask`; cambiado y sin cambios propios → `Reload`; mismo tamaño y fecha con otro contenido → `Ask`; tras «Conservar lo mío» (`settle` con esa versión) → `Write`; con `asked` por esa versión → sigue siendo `Ask`; ilegible (una carpeta en su lugar) → `Refuse`.
- [ ] **Paso 2:** `cargo test -p temiktli-shell disk::` → falla.
- [ ] **Paso 3: textos:** `dialog.overwrite_title`: «Sobrescribir»; `dialog.overwrite_text`: «Otro programa cambió «{file}» después de abrirlo aquí.\n\nAceptar: guardar lo tuyo encima; lo del otro programa se pierde.\nCancelar: no guardar.»; `status.save_conflict`: «⚠ No se guardó: el archivo cambió en el disco».
- [ ] **Paso 4: implementar.** Se llama en `save_page` cuando se guarda en la ruta que ya tiene (no con «Guardar como»), en `save_file` y, por cada búfer con cambios, en `save_tabs`. `Ask` usa `confirm`; al cancelar, `asked = Some(mark)`, `status.save_conflict` y `false`, de modo que «Guardar todo» lo lista. `Reload` recarga en vez de escribir y devuelve `true`. `Refuse` avisa con `status.save_failed`.
- [ ] **Paso 5:** `cargo test --workspace` → PASS.
- [ ] **Paso 6: commit** `disco: preguntar antes de guardar sobre un archivo cambiado`.

### Task 5: E2E y documentación

**Files:**
- Modify: `scripts/e2e/paridad.js` (escenario `disco`), `docs/fusion-paridad.md` (§6, fila de la línea 663, y una nota de la Fase 30), `README.md`, `README.es.md`

- [ ] **Paso 1: escenario `disco`**, con `CheckDisk` por `window.ipc.postMessage` y `answerDialog` (6 = Sí, 7 = No, 1 = Aceptar, 2 = Cancelar). Comprueba:
  1. Página sin cambios modificada fuera: lienzo y código muestran lo nuevo, la barra dice «Recargado del disco» y deshacer vuelve a lo anterior.
  2. Página con cambios, «No»: se conserva lo propio y guardar no pregunta.
  3. Página con cambios, «Sí»: se recarga y deshacer recupera lo propio.
  4. Página y hoja con cambios, las dos modificadas fuera: un solo diálogo.
  5. Guardar sin haber comprobado, «Cancelar»: el disco conserva lo del otro programa, la pestaña sigue con cambios y un `CheckDisk` posterior no pregunta. «Aceptar»: se escribe lo propio.
  6. Archivo borrado: pestaña con cambios y aviso; guardar lo vuelve a crear.
- [ ] **Paso 2:** `E2E_ONLY=disco,revertir,pestañas,plantilla,historial E2E_PORT=9364 NODE_PATH="$(npm root -g)" node scripts/e2e/paridad.js target/debug/temiktli-shell.exe <carpeta nueva>` → todo ✓.
- [ ] **Paso 3: documentar**, sin nombrar productos de terceros en los README.
- [ ] **Paso 4: verificación completa:** `cargo test --workspace`, clippy, las pruebas JS y el e2e entero.
- [ ] **Paso 5: commit** `disco: e2e y documentación`. Preguntar antes de subir.
