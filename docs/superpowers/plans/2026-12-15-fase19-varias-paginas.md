# Fase 19 — Varias páginas en pestañas: plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** varias páginas abiertas a la vez en una sola fila de pestañas junto a los archivos de código del sitio (compartidos), con barra de enlazados, cierre con pregunta, Guardar todo y sesión restaurada.

**Architecture:** lo de una página se agrupa en `struct Page`; la activa vive en `App.page` y las demás en `App.pages: Vec<Page>`; cambiar de página es un `mem::swap` + recarga del único lienzo. Los archivos de código (`TextBuf`) quedan en `App`, identificados por ruta absoluta. El orden de la fila y la sesión son lógica pura en un módulo nuevo `tabs.rs`. La fila de pestañas y la de enlazados se dibujan en `toolbar.html`, entre la fila de menús y la de estado.

**Tech Stack:** Rust (tao/wry, serde), HTML/JS de los webviews, Playwright por CDP para e2e.

**Spec:** `docs/superpowers/specs/2026-12-15-fase19-varias-paginas-design.md`

## Global Constraints

- Una sola fila: páginas y archivos mezclados, en orden de apertura; punto de cambios y botón cerrar en cada pestaña; clic central cierra; botón `+` = el diálogo Nuevo de la Fase 6; sin reordenar.
- El lienzo muestra la página activa; con un archivo de código activo sigue con la última página activa.
- Un único búfer por archivo de código, identificado por **ruta absoluta**; `rel` solo para mostrar.
- Cada página conserva documento, selección, desplazamiento del lienzo y del código, deshacer, bloqueo de plantilla y Revisión.
- Enlazados: `<link rel="stylesheet" href>` y `<script src>` locales (sin `://`, `//` al inicio, `data:` ni vacíos), resueltos contra la carpeta de la página, sin duplicados, en orden; los que no existen, en rojo y sin acción; sin enlazados la barra no ocupa sitio.
- Abrir añade pestaña o activa la ya abierta; Reemplazar en el sitio abre como páginas (inactivas, con cambios) los `.html` no abiertos que toca.
- Cerrar cualquier pestaña con cambios: «Guardar / No guardar / Cancelar». Salir: una pregunta por todo lo pendiente; «Guardar» guarda todo.
- Ctrl+S guarda la pestaña activa. **Guardar todo**: Archivo → Guardar todo, **Ctrl+Alt+S**.
- Páginas sin ruta: «Sin título 1», «Sin título 2»… (numeración por sesión); no entran en la sesión. «Guardar como» sobre un archivo abierto en otra pestaña se rechaza con aviso.
- Sin pestañas: página de relleno (no se dibuja, no cuenta para cambios ni sesión) + pantalla de inicio; editarla la convierte en «Sin título N».
- Al arrancar: se reabren las pestañas de la sesión (omitiendo las que no existen, con aviso si falta alguna) con la misma activa; con argumento, además se añade/activa ese archivo.
- Textos nuevos en los 7 locales con `python handoff/i18n-tools/add_keys.py crates/temiktli-shell/locales <spec.json>`; ningún texto de UI ni `docs/fusion-paridad.md` nombra productos de terceros.
- `RUSTFLAGS="-D warnings" cargo test --workspace` verde (base: 283/5/38/1/312). e2e: `cargo build` antes; nunca dos a la vez; `NODE_PATH="$(npm root -g)" E2E_ONLY=<nombre> node scripts/e2e/paridad.js target/debug/temiktli-shell.exe`.
- Rust en Bash: `export PATH="$HOME/.cargo/bin:$PATH"`. Commits locales `shell:`/`core:`/`docs:`, archivos por nombre, nunca `.agents/`, `skills-lock.json`, `bash.exe.stackdump`. No subir.

## Review Focus

1. **El mismo archivo por dos caminos** (`web/css/a.css` desde `web/index.html` y desde `web/blog/x.html` con `../css/a.css`; mayúsculas distintas en Windows): debe ser una sola pestaña y un solo búfer → prueba en Tarea 2 (`same_file_by_two_routes_is_one_key`).
2. **Deshacer un cambio de CSS hecho desde otra página**: el paso de la página A ya no coincide con el texto (la página B lo cambió después) → no debe pisar el texto; se descarta el paso con aviso → prueba en Tarea 3 (`a_text_step_that_no_longer_matches_is_dropped`).
3. **Cerrar la pestaña activa**: debe activarse la vecina de la derecha (o la de la izquierda si era la última), y si era una página, el lienzo pasa a la página más reciente → prueba en Tarea 1 (`closing_the_active_tab_activates_the_right_neighbour`).
4. **Sesión con archivos borrados o con el argumento ya en la sesión**: se omiten los que faltan y el argumento no se duplica → pruebas en Tarea 1 (`startup_tabs_*`).
5. **Escribir en el código de una página inactiva**: imposible por construcción (el código muestra la pestaña activa); pero los mensajes en vuelo del webview de código tras cambiar de pestaña (`CodeChanged` tardío) no deben aplicarse a la página nueva → Tarea 3 (los mensajes de código llevan el id de pestaña y se ignoran si no es el activo; prueba `late_code_edit_for_another_tab_is_ignored`).

---

### Task 1: Modelo puro de la fila de pestañas y de la sesión (`tabs.rs`)

**Files:**
- Create: `crates/temiktli-shell/src/tabs.rs` (con sus pruebas)
- Modify: `crates/temiktli-shell/src/main.rs` (solo `mod tabs;`), `crates/temiktli-shell/src/config.rs` (campo `session`)

**Interfaces:**
- Produces:
  - `pub type PageId = u64;`
  - `#[derive(Clone, Debug, PartialEq, Eq)] pub enum TabId { Page(PageId), File(PathBuf) }` con `pub fn encode(&self) -> String` (`"p:<id>"` / `"f:<ruta>"`) y `pub fn decode(s: &str) -> Option<TabId>` — así viaja por los mensajes de los webviews.
  - `#[derive(Default)] pub struct TabRow { order: Vec<TabId>, active: Option<TabId>, last_page: Option<PageId>, next_untitled: u32 }` con:
    - `pub fn open(&mut self, tab: TabId)` — añade al final si no está; la activa.
    - `pub fn activate(&mut self, tab: &TabId) -> bool` — `false` si no está; actualiza `last_page` si es página.
    - `pub fn close(&mut self, tab: &TabId) -> Option<TabId>` — la quita; si era la activa, devuelve la nueva activa (vecina derecha, si no la izquierda, `None` si queda vacía). `last_page` pasa a la página más recientemente activa que siga abierta.
    - `pub fn order(&self) -> &[TabId]`, `pub fn active(&self) -> Option<&TabId>`, `pub fn last_page(&self) -> Option<PageId>`.
    - `pub fn untitled_name(&mut self) -> u32` — 1, 2, 3… por sesión (no se reutilizan).
  - `#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)] pub struct Session { pub tabs: Vec<SessionTab>, pub active: Option<usize> }`, `pub struct SessionTab { pub path: PathBuf, pub root: Option<PathBuf> }` (serde, mismo formato que `Recent`).
  - `pub fn startup_tabs(arg: Option<PathBuf>, session: &Session, exists: impl Fn(&Path) -> bool) -> (Vec<SessionTab>, Option<usize>, usize)` — pestañas a abrir, índice de la activa, cuántas faltaban.
  - `config::Config.session: Session` (`#[serde(default, skip_serializing_if = ...)]`).

- [ ] **Step 1: Pruebas que fallan** en `tabs.rs`:
  - `open_appends_and_activates`: abrir P1, F(a.css), P2 → orden [P1, F, P2], activa P2, `last_page` 2.
  - `opening_an_open_tab_only_activates_it`: abrir P1, P2, P1 → orden [P1, P2], activa P1.
  - `activating_a_file_keeps_the_last_page`: [P1, F, P2], activar P2, activar F → `last_page` == 2.
  - `closing_the_active_tab_activates_the_right_neighbour`: [P1, F, P2] activa F, cerrar F → activa P2; cerrar P2 (última) → activa P1; cerrar P1 → `None`.
  - `closing_the_last_page_moves_last_page_to_the_most_recent_open_page`: activar P1, luego P2, luego F; cerrar P2 → `last_page` == 1.
  - `untitled_numbers_are_not_reused`: 1, 2, (cerrar la 1) 3.
  - `tab_ids_round_trip`: `decode(encode(x)) == Some(x)` para página y archivo con espacios y `:`; `decode("x:1") == None`.
  - `startup_tabs_restore_the_session_and_its_active_tab`: sesión [a, b, c], activa 1 → mismas, activa 1, faltan 0.
  - `startup_tabs_skip_missing_files_and_count_them`: b no existe → [a, c], la activa pasa a la siguiente que exista (c → índice 1), faltan 1.
  - `startup_tabs_add_the_argument_as_active`: argumento d → [a, b, c, d], activa 3; argumento b (ya en la sesión) → no se duplica, activa 1.
  - `startup_tabs_with_no_session_and_no_argument_is_empty`.
  - En `config.rs`: `a_config_without_session_reads_as_empty` y round-trip de una sesión.
- [ ] **Step 2:** `RUSTFLAGS="-D warnings" cargo test -p temiktli-shell tabs` → FAIL (no compila: `tabs` no existe).
- [ ] **Step 3:** Implementar `tabs.rs` y el campo `session` según las interfaces.
- [ ] **Step 4:** `RUSTFLAGS="-D warnings" cargo test --workspace` → todo verde (+~13 pruebas).
- [ ] **Step 5:** Commit `shell: modelo de la fila de pestañas y de la sesión (tabs.rs)`.

### Task 2: `struct Page` y búferes por ruta absoluta (refactor sin cambio de conducta)

**Files:**
- Modify: `crates/temiktli-shell/src/main.rs` (`struct App` ~1198, `TextBuf` ~1342, `TextEdit` ~1367, `Shared`/`serve` ~286-330, todos los usos), `crates/temiktli-shell/src/relink.rs` o `site.rs` (normalizar ruta), `crates/temiktli-core/src/protocol.rs` si un mensaje lleva `rel`.

**Interfaces:**
- Consumes: nada de la Tarea 1 todavía (solo compila junto a ella).
- Produces:
  - `struct Page` con los campos por página de `App`: `doc`, `history`, `selection`, `path`, `root`, `dirty`, `doc_version`, `doc_eol`, `doc_bom`, `locks`, `lock_told`, `review`, `code_text`, `code_dirty`, `code_force`, `span_index`, `inner_cache`, `pending_goto`, `outline_sent`, `names_sent`, `probed_rules`, `matched_rules`, `undo_log`, `redo_log`, y nuevos `id: PageId`, `untitled: Option<u32>`, `filler: bool`, `canvas_scroll: f64`, `code_view: Option<String>` (estado de desplazamiento/cursor que devuelve la vista de código, opaco para Rust). Antes de mover cada campo, confirmar en `struct App` que es por página; los dudosos (`viewport`, `styles_all`, `dom_open`, `site_files`) se quedan en `App`.
  - `App.page: Page` (todos los `self.doc` → `self.page.doc`, etc.).
  - `TextBuf.abs` pasa a ser la clave: `fn file_key(p: &Path) -> PathBuf` (en `site.rs`): canónica sin `\\?\` (como `recent::plain`), y en Windows en minúsculas para comparar. `TextEdit.rel` → `TextEdit.file: PathBuf`. `App.active_file: Option<PathBuf>`. `Shared.overrides` indexado por la clave absoluta (y `serve` busca por la ruta absoluta del archivo pedido).
  - `fn find_buf(&self, key: &Path) -> Option<usize>`.
- [ ] **Step 1: Prueba que falla** en `site.rs`: `same_file_by_two_routes_is_one_key` — en una carpeta temporal con `web/css/a.css`, `file_key(web/css/a.css) == file_key(web/blog/../css/a.css)` y, en Windows, `== file_key(WEB/CSS/A.CSS)`.
- [ ] **Step 2:** `cargo test -p temiktli-shell same_file` → FAIL.
- [ ] **Step 3:** Implementar `file_key`; agrupar los campos en `Page` y renombrar los usos; cambiar la clave de `TextBuf`/`TextEdit`/`active_file`/`overrides`. Los mensajes de los webviews siguen usando `rel` hacia fuera (la vista de código, el panel Archivos): convertir en el borde con la raíz de `self.page`.
- [ ] **Step 4:** `RUSTFLAGS="-D warnings" cargo test --workspace` verde; `cargo build`; **todos** los escenarios e2e de `paridad.js` uno a uno en verde, **salvo `diálogos`** (el usuario no quiere que se ejecute nunca). Lista (nombres exactos, con tilde): `página`, `plantilla`, `subcarpeta`, `bloqueo`, `portable`, `recientes`, `revertir`, `código`, `tipos`, `copias`, `fines`, `tablas`, `propiedades`, `externalizar`, `vista`, `insertar`, `arbol-dom`, `arbol-arrastre`, `historial`, `servidor`, `preferencias`, `zoom`, `escala`.
- [ ] **Step 5:** Commit `shell: el estado de la página se agrupa en Page; las pestañas de código se identifican por su ruta`.

### Task 3: Varias páginas: abrir, cambiar, cerrar, página de relleno y deshacer por página

**Files:**
- Modify: `crates/temiktli-shell/src/main.rs` (`install_document` 5286, `load_file` 5138, `open_path` 2435, `open_dialog` 5123, `open_recent` 5241, `new_document` 5194, `close_document` 5274, `step_back`/`step_forward` ~2260-2307, `sync_shared` 5100, `load_canvas` 5115, manejo de `CodeChanged`), `crates/temiktli-shell/assets/canvas` (script del lienzo que informa del desplazamiento), `crates/temiktli-shell/assets/code.html` (estado de vista opaco), `crates/temiktli-core/src/protocol.rs`.

**Interfaces:**
- Consumes: `TabRow`, `TabId`, `PageId` (Tarea 1); `Page`, `file_key`, `find_buf` (Tarea 2).
- Produces:
  - `App.pages: Vec<Page>` (inactivas), `App.tabs: TabRow`, `App.next_page_id: PageId`.
  - `fn open_page(&mut self, path: &Path) -> Result<(), String>` — si ya hay una `Page` con ese `file_key`, la activa; si `self.page.filler`, la sustituye; si no, guarda la activa en `pages` y crea otra. Sustituye a los `confirm_discard` + `load_file` de abrir/recientes/Archivos.
  - `fn new_page(&mut self, html: String)` — página «Sin título N» (`tabs.untitled_name()`).
  - `fn switch_to_page(&mut self, id: PageId)` — guarda `canvas_scroll`/`code_view` de la saliente, `mem::swap`, `sync_shared`, `load_canvas` reponiendo `canvas_scroll`, reenvía código (con `code_view`), panel, pestañas.
  - `fn activate_tab(&mut self, tab: &TabId)` — página → `switch_to_page` si no es ya `self.page`; archivo → como el `activate` actual (sin tocar `self.page`); en disposición «solo lienzo», activar un archivo muestra el código (`show_code`).
  - `fn close_tab(&mut self, tab: &TabId)` — pregunta si sucia (Tarea 6 añade el diálogo; aquí: cerrar solo si limpia, si no, aviso actual). Cerrar la última página deja la página de relleno (`filler: true`, `blank_html`) y abre la pantalla de inicio.
  - Mensajes de la vista de código que cambian texto llevan `tab: String` (`TabId::encode`); si no es la pestaña activa, se ignoran.
  - `step_back`/`step_forward` con `Step::Text`: solo aplican si el texto actual del búfer == el `after` (o `before` al rehacer); si no, el paso se descarta con `status.undo_stale` («El archivo {file} cambió desde otra página; ese paso ya no se puede deshacer»).
  - `install_document` ya no vacía `text_files` ni `active_file`.
- [ ] **Step 1: Pruebas que fallan** (puras o sobre funciones extraídas; donde haga falta `App`, extraer la decisión a una función libre):
  - `a_text_step_that_no_longer_matches_is_dropped`: función `fn text_step_applies(current: &str, expected: &str) -> bool` y la decisión de descartar.
  - `late_code_edit_for_another_tab_is_ignored`: `fn code_edit_target(active: Option<&TabId>, msg_tab: &str) -> bool`.
  - `opening_an_already_open_page_finds_it_by_key`: `fn find_page(pages: &[(PageId, Option<PathBuf>)], key: &Path) -> Option<PageId>` comparando con `file_key`.
- [ ] **Step 2:** `cargo test -p temiktli-shell` → FAIL.
- [ ] **Step 3:** Implementar las interfaces. Abrir ya no pregunta por guardar (nada se pierde). `remember_current` al abrir cada página. Las pestañas siguen dibujándose en `code.html` hasta la Tarea 4: `push_tabs` envía todas (páginas + archivos) con el formato nuevo de la Tarea 4 si es más simple adelantarlo; si no, mantener el actual con la página activa como «main».
- [ ] **Step 4:** Tests verdes; `cargo build`; e2e `página`, `plantilla`, `subcarpeta`, `recientes`, `revertir`, `historial`, `servidor`, `insertar`, `zoom` en verde. Los que asumían que abrir otra página sustituye a la actual (p. ej. `recientes`, `subcarpeta`) se ajustan a la conducta nueva (abrir añade pestaña), explicando cada cambio en el informe.
- [ ] **Step 5:** Commit `shell: varias páginas abiertas; cada una conserva su estado`.

### Task 4: La fila de pestañas en la franja superior

**Files:**
- Modify: `crates/temiktli-shell/assets/toolbar.html` (fila `#tabs` entre `#menus` y `#status`), `crates/temiktli-shell/assets/code.html` (quitar la barra `#tabs` y su JS, 139/207-230/991-1026), `crates/temiktli-shell/src/main.rs` (`push_tabs` 3675, `TOOLBAR_LOGICAL` 8176 → función de alto, zonas ~8406, atajos), `crates/temiktli-core/src/protocol.rs` (mensajes), locales.
- Test: pruebas de fuente en `main.rs` (patrón existente ~7498-7646) y e2e nuevo `pestañas` en `scripts/e2e/paridad.js`.

**Interfaces:**
- Consumes: `TabRow`, `activate_tab`, `close_tab`, `new_document` (pantalla Nuevo).
- Produces:
  - `const TABS_ROW_LOGICAL: f64 = 30.0;` y `fn toolbar_logical(linked_row: bool) -> f64` = `MENU_ROW_LOGICAL + TABS_ROW_LOGICAL + (if linked_row { LINKED_ROW_LOGICAL } else { 0.0 }) + STATUS_ROW_LOGICAL`, con `const LINKED_ROW_LOGICAL: f64 = 24.0;` (la Tarea 5 la usa). Todo lo que usaba `TOOLBAR_LOGICAL` (zonas, ventana mínima, `popup_room_css`) pasa por esta función.
  - Mensajes `FromWebview::ActivateTab { tab: String }`, `CloseTab { tab: String }`, `NewTab` (sustituyen a `ActivateFile`/`CloseFile`).
  - `window.__toolbar.tabs({ tabs: [{ id, name, title, dirty, page }], active })` — `name` = nombre de archivo o «Sin título N»; `title` (tooltip) = ruta completa o `tabs.not_saved`.
  - Atajos: Ctrl+Tab / Ctrl+Mayús+Tab (siguiente/anterior en la fila, circular), Ctrl+W (cerrar la activa). Clic central cierra. Botón `+` = diálogo Nuevo.
  - La fila desborda con desplazamiento horizontal (la activa se lleva a la vista), sin tope.
  - Claves nuevas: `tabs.new` («Nueva página»), `tabs.close` («Cerrar»), `tabs.not_saved` («Sin guardar todavía»), `tabs.untitled` («Sin título {n}»), `status.undo_stale`.
- [ ] **Step 1: Pruebas que fallan:** `the_toolbar_grows_by_the_tabs_row` (`toolbar_logical(false) == 38+30+24`, `toolbar_logical(true) == 38+30+24+24`); prueba de fuente: `toolbar.html` contiene `__toolbar.tabs` y `ActivateTab`, `code.html` ya no contiene `CloseFile`; las pruebas existentes de ventana mínima a 160 % siguen pasando con el alto nuevo (ajustar sus expectativas si derivan de `TOOLBAR_LOGICAL`).
- [ ] **Step 2:** FAIL.
- [ ] **Step 3:** Implementar. Teclado de la fila: flechas izquierda/derecha entre pestañas, Supr cierra (el de `code.html` 207-230 se traslada).
- [ ] **Step 4:** Los escenarios que usan la barra de pestañas de `code.html` (`código`, `tipos`, `historial`, `externalizar`… buscar `CloseFile`, `ActivateFile`, `#tabs` en `paridad.js`) pasan a la fila nueva de `toolbar.html`. e2e nuevo `pestañas` (añadido a la lista de 3095; mínimo): abrir `index.html`, abrir `contacto.html` desde Archivos → 2 pestañas de página; seleccionar un elemento en `index.html`, cambiar a `contacto.html` y volver → la selección y el desplazamiento del lienzo se conservan; abrir `css/main.css`, cambiar un color desde el panel Estilos estando en `contacto.html` → el lienzo de `index.html` lo muestra al volver; Ctrl+Tab recorre; clic central cierra. Más `escala`, `zoom`, `preferencias`, `vista` en verde (cambia el alto de la franja).
- [ ] **Step 5:** Commit `shell: una fila de pestañas para páginas y archivos en la franja superior`.

### Task 5: Barra de enlazados

**Files:**
- Modify: `crates/temiktli-shell/src/site.rs` (función pura), `main.rs` (envío y apertura), `toolbar.html` (fila `#linked`), locales.

**Interfaces:**
- Consumes: `toolbar_logical(linked_row)` (Tarea 4), `open_tab` de archivos por clave (Tarea 2).
- Produces:
  - `pub fn linked_files(html: &str) -> Vec<String>` en `site.rs`: hrefs de `<link rel="stylesheet" href>` (rel puede tener varias palabras, sin distinguir mayúsculas) y `src` de `<script src>`, en orden de aparición, sin duplicados, descartando vacíos, los que empiezan por `//` o `data:`, y los que contienen `://`. Usar el parser del documento (`Document`) en vez de buscar texto, si ya da acceso a los atributos.
  - `fn linked_view(&self) -> Vec<(String, PathBuf, bool)>` — (texto, ruta absoluta resuelta contra la carpeta de la página con `relink::resolve`, existe).
  - `FromWebview::OpenLinked { path: String }` → abre o activa el archivo.
  - `window.__toolbar.linked({ label, files: [{ name, path, missing }] })`; vacío → fila oculta y la franja vuelve a `toolbar_logical(false)`.
  - Clave `tabs.linked` («Enlazados»).
- [ ] **Step 1: Pruebas que fallan** en `site.rs`: `linked_files_lists_local_sheets_and_scripts_in_order` (`<link rel="stylesheet" href="css/a.css"><script src="js/b.js"></script><link rel="icon" href="f.ico">` → `["css/a.css", "js/b.js"]`); `linked_files_skip_remote_protocol_relative_data_and_empty` (`https://x/a.css`, `//cdn/a.js`, `data:text/css,…`, `src=""`); `linked_files_are_not_repeated`; `rel_with_several_words_counts` (`rel="preload stylesheet"`… solo si contiene la palabra `stylesheet`).
- [ ] **Step 2:** FAIL.
- [ ] **Step 3:** Implementar; se recalcula cuando cambia `doc_version` o la página activa (no en cada envío).
- [ ] **Step 4:** Ampliar e2e `pestañas`: la fila lista `css/main.css` y un `js/falta.js` en rojo; clic en el CSS abre/activa su pestaña; clic en el rojo no hace nada. `escala` verde.
- [ ] **Step 5:** Commit `shell: barra de enlazados de la página activa`.

### Task 6: Guardar, Guardar todo, cerrar y salir con varias pestañas; Reemplazar en el sitio

**Files:**
- Modify: `main.rs` (`save` 5335, `write_saved`, `confirm_discard` 5509, `any_dirty` 1536, `close_tab`, `replace_in_site` 2178, menú Archivo y atajos), `toolbar.html` (entrada de menú), locales.

**Interfaces:**
- Consumes: `pages`, `tabs`, `open_page`, `close_tab` (Tareas 3-4).
- Produces:
  - `fn save_tab(&mut self, tab: &TabId, as_new: bool) -> bool` — página: lo que hoy hace `save` pero **solo la página** (hoy `write_saved` guarda también las pestañas sucias: quitarlo); archivo: guarda ese búfer. Ctrl+S = `save_tab(activa, false)`.
  - `fn save_all(&mut self) -> bool` — todas las páginas sucias (activa e inactivas: para una inactiva, intercambiarla temporalmente o factorizar `write_saved` para que reciba `&mut Page`) y todos los búferes sucios; `false` si alguna falló o se canceló.
  - Comando de menú `save_all` (Archivo, tras Guardar como) y Ctrl+Alt+S.
  - `fn confirm_close_tab(&mut self, tab: &TabId) -> bool` — Sí/No/Cancelar con `dialog.close_unsaved_text` («{file} tiene cambios sin guardar. ¿Guardarlos antes de cerrar?»); sustituye al aviso `status.css_close_dirty`.
  - `confirm_discard` (salir) cuenta todo lo pendiente: `dialog.unsaved_many_text` («Hay {count} pestañas con cambios sin guardar. ¿Guardarlas?»), con 1 usa el texto actual con su nombre; «Sí» = `save_all`.
  - «Guardar como» con un destino cuyo `file_key` es el de otra pestaña abierta: no escribe; `status.save_as_open_elsewhere` («{file} ya está abierto en otra pestaña»).
  - `replace_in_site`: los `.html` del sitio no abiertos que cambia se abren como páginas inactivas (`open_page` sin activar, luego aplicar el texto como un paso deshacible de esa página, sucia); `text_files` deja de recibir páginas.
- [ ] **Step 1: Pruebas que fallan:** `fn unsaved_prompt(dirty: &[String]) -> Option<String>` (0 → None, 1 → texto con nombre, 3 → texto con «3»); `fn save_as_target_is_free(target: &Path, open: &[PathBuf]) -> bool` con `file_key`; prueba de fuente: el menú Archivo de `toolbar.html` tiene `save_all` y el atajo Ctrl+Alt+S.
- [ ] **Step 2:** FAIL.
- [ ] **Step 3:** Implementar.
- [ ] **Step 4:** Ampliar e2e `pestañas` sin diálogos nativos: Ctrl+S con un CSS activo guarda solo el CSS (la página sigue sucia); Guardar todo deja todo limpio; Reemplazar en el sitio sobre un `.html` no abierto añade su pestaña con el punto de cambios. Ejecutar `pagina`, `plantilla`, `servidor` en verde.
- [ ] **Step 5:** Commit `shell: Guardar la pestaña activa, Guardar todo y preguntar al cerrar cualquier pestaña con cambios`.

### Task 7: Sesión al arrancar y al salir; documentación

**Files:**
- Modify: `main.rs` (`startup_file` 8598 y su uso al arrancar, guardar la sesión), `docs/fusion-paridad.md` (filas de §1 a ✅, §4 seguimiento Fase 19, §3.4), `README.md` y `README.es.md` si describen «un documento abierto», `scripts/e2e/README.md` (escenario nuevo), locales.

**Interfaces:**
- Consumes: `Session`, `startup_tabs` (Tarea 1); `open_page` (Tarea 3).
- Produces:
  - `fn save_session(&mut self)` — escribe `config.session` (páginas con ruta en el orden de la fila, más archivos de código; activa por índice) con el mismo patrón que `update_recent` (relee `config.json` antes de escribir). Se llama al abrir, cerrar y activar pestañas (cambios de la fila), no en cada tecla.
  - Arranque: `startup_tabs(arg, &cfg.session, Path::is_file)` sustituye a `startup_file` (que se borra con su prueba, sustituida por las de la Tarea 1). Cada `SessionTab` se abre con su `root` (como `open_recent`). Si `faltan > 0`, `status.session_missing` («No se encontraron {count} archivos de la última sesión»). Sin nada que abrir: página de relleno + pantalla de inicio, como hoy.
- [ ] **Step 1: Prueba que falla:** `fn session_of(tabs: &[(Option<PathBuf>, Option<PathBuf>)], active: Option<usize>) -> Session` omite las páginas sin ruta y ajusta el índice de la activa (activa una «Sin título» → `active` apunta a la última página con ruta anterior, o `None`).
- [ ] **Step 2:** FAIL.
- [ ] **Step 3:** Implementar.
- [ ] **Step 4:** e2e `pestañas`: cerrar Temiktli con 2 páginas y un CSS abiertos (activa la segunda), arrancar de nuevo → mismas pestañas y misma activa; arrancar con un archivo como argumento → se añade como activa. `RUSTFLAGS="-D warnings" cargo test --workspace` verde y todos los e2e (salvo diálogos nativos) en verde.
- [ ] **Step 5:** Commits `shell: se reabren las pestañas de la última sesión` y `docs: paridad y README de la Fase 19`.
