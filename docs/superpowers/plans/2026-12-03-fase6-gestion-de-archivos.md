# Fase 6: gestión de archivos — plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** archivos recientes con su raíz de sitio, reabrir el último documento al arrancar (o
mostrar una pantalla de inicio), «Nuevo» con cuatro maquetas, «Revertir al disco» y localizar el
documento en el árbol de Archivos.

**Architecture:**
- **Recientes:** se guardan en `config.json`, junto al idioma. Cada entrada lleva la ruta y la raíz del sitio. Un módulo puro, `recent.rs`, ordena la lista, quita duplicados y la limita a 12.
- **Menús:** las órdenes nuevas viajan como mensajes `FromWebview` y se muestran en el menú Archivo de `popup.html`, que ya tiene submenús.
- **Pantalla de inicio:** es un menú más de esa vista (`m-start`). El shell la abre al arrancar si no hay archivo que reabrir.
- **Maquetas:** viven en `starters.rs`, siempre en inglés.
- **Localizar en el árbol:** solo afecta al panel (JS), sin pasar por Rust.

**Tech Stack:** Rust (tao + wry), serde, JS incrustado en `crates/temiktli-shell/assets/`.

**Spec:** decisiones del usuario del 2026-12-03, en la conversación y en la memoria
`fase6-decisiones`, más `docs/fusion-paridad.md` §1. Las decisiones:
- Maquetas: página en blanco, Básica, Dos columnas y Portada.
- Texto de ejemplo y `lang` de las maquetas siempre en inglés.
- Arranque sin archivo: se reabre el último documento; si ya no existe, aparece la pantalla de inicio.
- Recientes (12) en Archivo → Recientes, con «Vaciar lista», y en la pantalla de inicio. Cada uno guarda la raíz del sitio y la restaura si el archivo sigue dentro.
- Revertir: solo el documento; recarga y vacía el historial, sin deshacer.
- Localizar el archivo en el árbol.

## Global Constraints

- Solo en la rama `fusion`. Commits pequeños, en español (`core: …`, `shell: …`, `docs: …`, `scripts: …`). Sin push.
- Todo texto nuevo de interfaz va en los 7 idiomas `crates/temiktli-shell/locales/{en,es,fr,pt,de,it,pl}.json`, con claves enteras (nunca `'x.' + k`). Herramienta: `python handoff/i18n-tools/add_keys.py crates/temiktli-shell/locales <spec.json>`. El JSON de claves se escribe con Write en el scratchpad, no en un heredoc.
- **No se traduce** el contenido de las maquetas (HTML de ejemplo en inglés). Sí se traducen sus nombres en el menú.
- `cargo` necesita `export PATH="$HOME/.cargo/bin:$PATH"`. Base de clippy: core 14 avisos y shell 7 (8 en pruebas). Ningún aviso nuevo.
- La e2e que toca recientes o el arranque se ejecuta **solo con la copia portable** (como `scenarioPortable`), para no escribir en el `config.json` real del usuario. El escenario «diálogos» teclea en ventanas: no se ejecuta sin permiso del usuario.
- Sin nombres de productos de terceros.
- Al terminar: `bash handoff/i18n-tools/check.sh .`, `RUSTFLAGS="-D warnings" cargo build` y la e2e (sin «diálogos»). Después, resumir y **esperar confirmación**.

## Review Focus

1. Guardar los recientes no debe borrar el idioma guardado en `config.json`, ni al revés: siempre se lee, se modifica y se escribe. → Task 1, `recent_and_language_live_together`.
2. La misma ruta escrita con otras mayúsculas o con `\\?\` no debe duplicarse en Windows. → Task 1, `remember_dedupes_case_and_verbatim_prefix`.
3. Un reciente cuyo archivo ya no existe no se abre ni rompe el arranque: se pasa a la pantalla de inicio. Al elegirlo en el menú, se avisa y se quita de la lista. → Task 2, e2e `arranque: el último ya no existe → pantalla de inicio`, y Task 2 paso 3 (`status.recent_missing`).
4. Revertir con el archivo borrado o ilegible deja el documento como estaba y lo explica. → Task 5, `revert_keeps_the_document_when_the_file_is_gone`, sobre la función pura `read_page`.
5. Cerrar la pantalla de inicio con Esc deja la página en blanco usable, sin bloquear nada. → Task 3, e2e `pantalla de inicio: Esc la cierra`.

---

### Task 1: `recent.rs` y su lugar en `config.json`

**Files:**
- Create: `crates/temiktli-shell/src/recent.rs` (y `mod recent;` en `main.rs`).
- Modify: `crates/temiktli-shell/src/config.rs` (campo nuevo y pruebas).

**Interfaces:**
- Produces: `#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)] pub struct Recent { pub path: PathBuf, #[serde(default, skip_serializing_if = "Option::is_none")] pub root: Option<PathBuf> }`.
- Produces: `pub const MAX_RECENT: usize = 12;`.
- Produces: `pub fn remember(list: &[Recent], entry: Recent) -> Vec<Recent>`. Pone la entrada la primera, quita la anterior con la misma ruta (`same_file`) y deja como mucho `MAX_RECENT`.
- Produces: `pub fn same_file(a: &Path, b: &Path) -> bool`. Compara tras quitar el prefijo `\\?\` y, en Windows, sin distinguir mayúsculas. No toca el disco.
- Produces: `pub fn forget(list: &[Recent], path: &Path) -> Vec<Recent>`.
- Produces: `Config.recent: Vec<Recent>` con `#[serde(default, skip_serializing_if = "Vec::is_empty")]`.

- [ ] **Step 1: Write the failing tests** (en `recent.rs` y `config.rs`):
  - `remember_puts_the_newest_first_and_caps_at_12`: tras 13 rutas distintas, `len() == 12` y la primera es la última recordada.
  - `remember_dedupes_case_and_verbatim_prefix` (`#[cfg(windows)]`): recordar `C:\Web\A.html` y después `\\?\c:\web\a.html` deja una sola entrada, la nueva, con su `root`.
  - `forget_removes_only_that_path`.
  - `recent_and_language_live_together` (config.rs): `save` con `language: Some("es")` y dos recientes, y `load` devuelve las dos cosas. Un `config.json` antiguo, solo con `language`, carga con `recent` vacío.
- [ ] **Step 2:** `cargo test -p temiktli-shell recent` debe fallar al compilar.
- [ ] **Step 3:** Implementar.
- [ ] **Step 4:** `cargo test -p temiktli-shell` debe pasar.
- [ ] **Step 5:** Commit `shell: lista de archivos recientes con su raíz, guardada en config.json`.

### Task 2: recordar, reabrir al arrancar y Archivo → Recientes

**Files:**
- Modify: `crates/temiktli-core/src/protocol.rs`:
  - `PanelState.recent: Vec<String>`, con las rutas para mostrar, en el orden de la lista;
  - mensajes `OpenRecent { index: usize }` y `ClearRecent`;
  - prueba de ida y vuelta en `lib.rs`.
- Modify: `crates/temiktli-shell/src/main.rs`:
  - en `App`, el campo `recent: Vec<Recent>` y `fn remember_current(&mut self)`;
  - las llamadas en `install_document` (si hay ruta) y en `save_to` (tras `set_path`);
  - el manejo de los dos mensajes y el arranque (~4178, «Documento inicial»).
- Modify: `crates/temiktli-shell/assets/popup.html`: submenú «Recientes» en `m-file`, igual que los submenús de `m-view` (`showSub`).
- Modify: los 7 archivos de `locales/`.
- Test: `scripts/e2e/paridad.js`, escenario nuevo `recientes`, con la copia portable.

**Interfaces:**
- Consumes: `recent::{Recent, remember, forget}` y `Config.recent` (Task 1).
- Produces:
  - `fn remember_current(&mut self)`. Guarda `Recent { path, root: self.root }` con `config::load` → `remember` → `config::save` sobre `self.config_path`. Si falla, no avisa en la barra de estado (no es una orden del usuario); escribe con `eprintln!`.
  - `fn open_recent(&mut self, index: usize)`. Llama a `confirm_discard`. Si el archivo no existe, aplica `forget`, guarda y pone `status.recent_missing`. Si existe, guarda `self.root` anterior, pone `self.root = entry.root` y llama a `load_file`. Si falla, repone la raíz anterior.
  - Claves (es / en):
    - `menu.file.recent`: «Recientes» / "Recent".
    - `menu.file.recent_empty`: «Sin archivos recientes» / "No recent files".
    - `menu.file.recent_clear`: «Vaciar lista» / "Clear list".
    - `status.recent_missing`: «⚠ «{path}» ya no existe: se quitó de Recientes» / "⚠ “{path}” no longer exists: removed from Recent".
    - `status.recent_cleared`: «Lista de recientes vaciada» / "Recent list cleared".

- [ ] **Step 1: Pruebas que fallan.**
  - En `lib.rs`: `OpenRecent` y `ClearRecent` se leen desde JSON.
  - En `main.rs`: extraer el arranque a `fn startup_file(arg: Option<PathBuf>, recent: &[Recent]) -> Startup`, con `enum Startup { Arg(PathBuf), Last(Recent), Start }`, y probarla:
    - con argumento → `Arg`;
    - sin argumento, con un primer reciente que existe → `Last`;
    - si el primero no existe pero el segundo sí → `Start` (solo se intenta el último);
    - con la lista vacía → `Start`.
  - En la e2e: lanzar la copia portable con `blog/x.html`, cerrar y lanzar **sin argumento**. El lienzo debe mostrar `blog/x.html` con `../css/main.css` cargada, y Archivo → Recientes debe listarla. `launch` acepta `file = null` para no pasar argumento.
- [ ] **Step 2:** Comprobar que fallan.
- [ ] **Step 3:** Implementar:
  - `App.root` arranca con `site_layout(path, recent_root)`;
  - `Startup::Start` deja la página en blanco y abre la pantalla de inicio (Task 3; hasta entonces, nada);
  - el submenú muestra el nombre del archivo y su carpeta en gris; un clic envía `OpenRecent { index }`.
- [ ] **Step 4:** `check.sh` y la e2e (`E2E_ONLY=recientes,portable`) deben pasar.
- [ ] **Step 5:** Commit `shell: recientes en Archivo y reabrir el último documento al arrancar`.

### Task 3: pantalla de inicio

**Files:**
- Modify: `crates/temiktli-shell/assets/popup.html`. Menú `m-start` (añadirlo a `MENUS`), con tres bloques:
  - recientes (la misma lista; un clic → `OpenRecent`);
  - «Nuevo» con las maquetas (botones `NewDocument`, de la Task 4);
  - «Abrir…» (`Open`).
- Modify: `crates/temiktli-shell/src/main.rs`. `fn show_start(&mut self)` abre el menú `"start"` centrado (`x` = mitad del ancho de la ventana menos la mitad del menú; ver cómo `MenuSize` fija el tamaño). Se llama tras el primer `Ready` si el arranque fue `Startup::Start`.
- Modify: los 7 archivos de `locales/`. Claves `start.title` («Temiktli»), `start.recent` («Recientes» / "Recent"), `start.new` («Nuevo» / "New"), `start.open` («Abrir…» / "Open…") y `start.no_recent` («Aún no hay archivos recientes» / "No recent files yet").

**Interfaces:**
- Consumes: `PanelState.recent` y `OpenRecent` (Task 2). El bloque «Nuevo» se rellena en la Task 4; hasta entonces contiene solo «Página en blanco» (`CloseDocument` no vale, porque pregunta; usar `NewDocument { layout: "blank" }` cuando exista, en la Task 4).
- Produces: el menú `"start"`.

- [ ] **Step 1: Pruebas que fallan, en la e2e (escenario `recientes`, copia portable):**
  - arrancar sin argumento, con un `config.json` cuyo único reciente apunta a un archivo borrado → se ve `#m-start`;
  - `pantalla de inicio: Esc la cierra`: tras Esc, `#m-start` está oculto y el lienzo es la página en blanco;
  - un clic en un reciente válido de la pantalla lo abre.
- [ ] **Step 2:** Comprobar que fallan.
- [ ] **Step 3:** Implementar.
- [ ] **Step 4:** `check.sh` y la e2e deben pasar.
- [ ] **Step 5:** Commit `shell: pantalla de inicio con recientes, nuevo y abrir`.

### Task 4: «Nuevo» con maquetas

**Files:**
- Create: `crates/temiktli-shell/src/starters.rs` (y `mod starters;`).
- Modify: `protocol.rs` (`NewDocument { layout: String }`), `main.rs` (manejo), `popup.html` (submenú «Nuevo» en `m-file`, el primero de la lista, y el bloque de `m-start`) y `locales/`.

**Interfaces:**
- Produces: `pub const STARTERS: [(&str, &str); 4] = [("blank", "menu.file.new_blank"), ("basic", "menu.file.new_basic"), ("sidebar", "menu.file.new_sidebar"), ("landing", "menu.file.new_landing")];`.
  - Las claves de i18n se escriben enteras, para que la prueba de «claves usadas» las encuentre.
  - El JS no las monta por partes: Rust envía `PanelState.starters: Vec<(String, String)>` (clave de maqueta y texto ya traducido). Otra opción es escribirlas enteras en `popup.html`.
- Produces: `pub fn starter_html(kind: &str) -> Option<String>`.
  - `"blank"` devuelve `None`: quien llama usa `blank_html()`, que ya existe y conserva su `lang` del idioma activo.
  - Las otras tres devuelven HTML completo en inglés, con `lang="en"`, `<meta charset>`, `<meta name="viewport">` y `<title>Untitled</title>`.
  - Contenido, que se puede portar de Zahualli `data.rs:314-340`, sin enlaces a CDN:
    - `basic`: `header > h1`, `main > h2 + p` y `footer > p`, con un `<style>` sencillo;
    - `sidebar`: `.container` flex con `aside > h3 + ul` y `main > h1 + p`;
    - `landing`: una portada propia (hero con `h1`, tres `section` de presentación y pie). Basta con unas 40 líneas.
- Produces: `fn new_document(&mut self, layout: &str)`. Llama a `confirm_discard` e `install_document(Document::parse(&html), None)`, y pone `status.new_document` («Documento nuevo: {name}» / "New document: {name}"). Si la clave es desconocida, pone el aviso `status.unknown_layout`.
- Claves (es / en):
  - `menu.file.new`: «Nuevo» / "New".
  - `menu.file.new_blank`: «Página en blanco» / "Blank page".
  - `menu.file.new_basic`: «Básica: cabecera, contenido y pie» / "Basic: header, content, footer".
  - `menu.file.new_sidebar`: «Dos columnas con barra lateral» / "Two columns with sidebar".
  - `menu.file.new_landing`: «Portada» / "Landing page".

- [ ] **Step 1: Pruebas que fallan** (`starters.rs`):
  - `every_starter_parses_and_has_a_title`: para cada clave salvo `blank`, `Document::parse` del HTML y `find_tag("title")` existe;
  - `starters_are_english_and_self_contained`: `lang="en"` y sin `http`;
  - `unknown_layout_is_none`.
  - En la e2e: Archivo → Nuevo → Básica, y el lienzo tiene `header h1`.
- [ ] **Step 2:** Comprobar que fallan.
- [ ] **Step 3:** Implementar y completar el bloque «Nuevo» de `m-start`.
- [ ] **Step 4:** `check.sh` y la e2e deben pasar.
- [ ] **Step 5:** Commit `shell: Archivo → Nuevo con maquetas (en blanco, básica, dos columnas y portada)`.

### Task 5: Revertir al disco

**Files:**
- Modify: `protocol.rs` (`Revert`), `main.rs` (`fn revert(&mut self)`), `popup.html` (en `m-file`, tras «Guardar como») y `locales/`.

**Interfaces:**
- Produces: `fn read_page(path: &Path) -> Result<String, String>`. Es la lectura que ya hace `load_file` (UTF-8 y sin BOM), extraída como función pura para probarla. `load_file` pasa a usarla.
- Produces: `fn revert(&mut self)`.
  - Sin ruta → `status.revert_no_file`.
  - Si `self.dirty`, pide confirmación con `confirm(...)` (decisión del plan: el usuario pidió «sin deshacer», y entonces descartar sin preguntar perdería trabajo; ver Review Focus).
  - Si `read_page` falla, el documento no se toca y el aviso lleva el error.
  - Si va bien:
    - `self.doc = Document::parse(..)` y `doc_version += 1`;
    - `self.history = History::default()`;
    - `undo_log` y `redo_log` se quedan solo con sus `Step::Css`; las pestañas CSS y la raíz se conservan;
    - `selection = None`, `dirty = false`;
    - `sync_shared()`, `reload_canvas_fresh()`, `code_dirty = code_force = true`;
    - aviso `status.reverted`.
- Claves (es / en):
  - `menu.file.revert`: «Revertir al disco» / "Revert to saved".
  - `menu.file.revert_title`: «Descarta los cambios sin guardar del documento y vuelve a leerlo del disco (no se puede deshacer)» / "Discards the document's unsaved changes and reads it again from disk (cannot be undone)".
  - `status.revert_no_file`: «⚠ El documento aún no se ha guardado: no hay nada a lo que volver» / "⚠ The document hasn't been saved yet: there is nothing to revert to".
  - `status.reverted`: «Documento vuelto a leer del disco: {path}» / "Document reread from disk: {path}".
  - `dialog.revert_title`: «Revertir al disco» / "Revert to saved".
  - `dialog.revert_text`: «Se perderán los cambios sin guardar de {name}. ¿Continuar?» / "Unsaved changes to {name} will be lost. Continue?".

- [ ] **Step 1: Pruebas que fallan:**
  - `revert_keeps_the_document_when_the_file_is_gone`: `read_page` de una ruta inexistente da `Err` y de un archivo no UTF-8 da `Err(t("status.file_not_utf8"))`;
  - `read_page_strips_the_bom`;
  - en la e2e, sin cambios pendientes (no hay diálogo): reescribir en disco `normal.html` con otro `<h1>`, Archivo → Revertir, y el lienzo muestra el nuevo `<h1>`.
- [ ] **Step 2:** Comprobar que fallan.
- [ ] **Step 3:** Implementar.
- [ ] **Step 4:** `check.sh` y la e2e deben pasar.
- [ ] **Step 5:** Commit `shell: Archivo → Revertir al disco`.

### Task 6: localizar el documento en el árbol

**Files:**
- Modify: `crates/temiktli-shell/assets/panel.html`:
  - botón `#locate` en la cabecera de la sección Archivos, con icono y `title`;
  - lógica junto al árbol (las carpetas plegadas se recuerdan en ~248).
- Modify: los 7 archivos de `locales/`. Claves `panel.files.locate` («Localizar el documento en el árbol» / "Show the document in the tree").

**Interfaces:**
- Produces: `function locate()` en `panel.html`.
  1. Despliega las carpetas antepasadas de `state.doc_path`.
  2. Redibuja el árbol.
  3. Hace `scrollIntoView({ block: 'nearest' })` sobre `.name.cur` y le aplica la clase `flash` un segundo (con la regla CSS de `prefers-reduced-motion`, como `#status.fresh`).
  4. Si el documento no está en el árbol (sin guardar o fuera del sitio), el botón está desactivado.

- [ ] **Step 1: Prueba que falla, en la e2e (escenario `subcarpeta`).** Plegar `blog/` en el árbol, abrir `blog/x.html` con `OpenPath`, pulsar `#locate`, y `.name.cur` es visible (`offsetParent !== null`) con el texto `x.html`.
- [ ] **Step 2:** Comprobar que falla.
- [ ] **Step 3:** Implementar.
- [ ] **Step 4:** `check.sh` y la e2e deben pasar.
- [ ] **Step 5:** Commit `shell: localizar el documento en el árbol de Archivos`.

### Cierre de la fase

- [ ] `docs/fusion-paridad.md` §1: pasan a ✅ (Fase 6) las filas de archivos recientes, pantalla de inicio, revertir al disco, maquetas en Nuevo y localizar en el árbol. En §5.3, el límite de la raíz de la Fase 5 queda resuelto con los recientes. Actualizar también el `README.md` (Recientes, Nuevo, Revertir) y `scripts/e2e/README.md` (escenario `recientes`, que usa la copia portable). Commit `docs: …`.
- [ ] `RUSTFLAGS="-D warnings" cargo build && cargo test --workspace`, clippy contra la base, las pruebas JS y la e2e sin «diálogos».
- [ ] Revisión final de la rama de la fase. Resumir al usuario y **esperar confirmación** antes de la Fase 7.
