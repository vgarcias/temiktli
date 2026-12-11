# Fase 14 — Paneles (DOM e Historial): plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** dos secciones nuevas del panel: **DOM** (árbol del documento con clic para seleccionar, menú
contextual Seleccionar/Duplicar/Envolver con `<div>`/Quitar etiqueta/Eliminar y arrastrar para mover)
e **Historial** (la pila unificada de deshacer con nombres concretos; clic = volver a ese paso).

**Architecture:** el core da a cada paso un nombre (`StepName`: clave + argumentos) en lugar del
`&str` fijo de `Command::label()`, y un resumen plano del árbol (`Document::outline()` →
`Vec<OutlineItem>`). Duplicar, Envolver y Quitar etiqueta son **operaciones de texto** sobre la
fuente (`with_pasted`, `with_wrapped`, `with_unwrapped` nuevo) aplicadas con `ReplaceDocument`
con nombre: así conservan el guardado fiel y el deshacer igual que pegar o envolver una pieza hoy
(desviación consciente de la spec §2, que hablaba de «comandos en `command.rs`»: el efecto —un paso
reversible con nombre— es el mismo). El shell manda en `PanelState` el árbol (solo con la sección
DOM abierta y cuando cambió) y los nombres del deshacer/rehacer; el panel pinta ambas secciones.
La lógica del árbol que se puede probar sin ventana (filas visibles, abrir/cerrar, teclado) va en
`assets/domtree.js` con su prueba de `node`.

**Tech Stack:** Rust 2024 (`temiktli-core`, `temiktli-shell`), wry/tao, HTML+JS sin dependencias en
`assets/`, pruebas JS con `node`, e2e con Playwright (`scripts/e2e/paridad.js`).

**Spec:** `docs/superpowers/specs/2026-12-11-fase14-paneles-design.md` (leerlo entero antes de
empezar). Referencia: `D:\crafts\Zahualli\app\src\ui_panels.rs:837-987`.

## Global Constraints

- Sin crates nuevos.
- Textos nuevos en los 7 `crates/temiktli-shell/locales/{en,es,fr,pt,de,it,pl}.json` con
  `python handoff/i18n-tools/add_keys.py crates/temiktli-shell/locales <spec.json>` (spec en el
  scratchpad). Las claves que use `panel.html` se escriben enteras en el JS (prueba
  `webview_keys_exist_in_english`).
- Ningún texto nombra productos de terceros.
- No se rompe el guardado fiel: toda operación del árbol deja la página en `SaveMode::Preserved`
  o se rechaza sin tocar nada.
- Commits pequeños en español en `main` (`core: …`, `shell: …`, `docs: …`), sin push.
- Leer y buscar con Read/Grep; `cargo` necesita `export PATH="$HOME/.cargo/bin:$PATH"` en Bash.
  Rutas `D:/crafts/Temiktli`.
- Verificación de cada tarea con código Rust: `cargo test --workspace`; al final de la fase además
  `RUSTFLAGS="-D warnings" cargo build`, clippy sin pasar de core 14 / shell 7 / pruebas 8, las
  pruebas JS (`node crates/temiktli-shell/assets/*.test.js`, una por una) y
  `node .superpowers/tools/check_scripts.js crates/temiktli-shell/assets <scratchpad>/chk`.
- e2e: `NODE_PATH="$(npm root -g)" E2E_ONLY=<nombres> node scripts/e2e/paridad.js target/debug/temiktli-shell.exe > <scratchpad>/x.log 2>&1`;
  buscar `✘|comprobaciones`. Nunca «diálogos»; nunca dos a la vez; `cargo build` antes.

## Review Focus

1. **Saltar en el Historial con un paso de hoja externa que ya no cuadra** (la pestaña se editó a
   mano después): el salto se para ahí, el paso sigue en la pila y la lista lo refleja (Tarea 2:
   prueba de `restore_text` reponiendo el paso; Tarea 7: e2e).
2. **Quitar etiqueta cuyo contenido no puede quedar en el padre** (`<ul><li>` dentro de un `<p>`
   imposible, o un `<li>` cuyos hijos subirían a un `<ul>`): rechazo y documento intacto (Tarea 3).
3. **Acciones del árbol sobre `html`/`head`/`body` o elementos vacíos (`img`, `br`)**: desactivadas
   en el menú y rechazadas en Rust si llegan igual (Tareas 3 y 5).
4. **Recarga del documento al escribir en el código**: los ids cambian; lo abierto a mano en el
   árbol se conserva por posición estructural y la selección sigue visible (Tarea 6:
   `domtree.test.js`).
5. **Página de plantilla**: una acción del árbol sobre lo que fija la plantilla se rechaza con el
   aviso de siempre (`run_guarded`) y el árbol no queda desincronizado (Tarea 7: e2e).

---

### Task 1: core — nombres de paso

**Files:**
- Modify: `crates/temiktli-core/src/command.rs` (todo el archivo), `crates/temiktli-core/src/lib.rs`
  (exportar `StepName`), los 7 `locales/*.json` (bloque nuevo `step`)
- Modify (solo para compilar): `crates/temiktli-shell/src/main.rs:1650-1688` (`undo`/`redo`)
- Test: `#[cfg(test)]` de `command.rs`

**Interfaces:**
- Produces:
  ```rust
  #[derive(Clone, Debug, PartialEq, Serialize)]
  pub struct StepName { pub key: String, pub args: Vec<(String, String)> }
  impl StepName {
      pub fn new(key: &str) -> Self;                       // key completa, p. ej. "step.clean_html"
      pub fn arg(self, name: &str, value: impl ToString) -> Self;
      pub fn text(&self) -> String;                        // i18n::fill(&t(key), args)
  }
  pub trait Command { fn name(&self) -> StepName; fn apply(..); fn revert(..); } // sustituye a label()
  impl History {
      pub fn undo(&mut self, doc: &mut Document) -> Option<(StepName, Vec<Patch>)>;
      pub fn redo(&mut self, doc: &mut Document) -> Option<(StepName, Vec<Patch>)>;
      pub fn undo_names(&self) -> Vec<StepName>;   // del más antiguo al último hecho
      pub fn redo_names(&self) -> Vec<StepName>;   // el próximo a rehacer primero
  }
  impl ReplaceDocument { pub fn new(html: &str) -> Self; /* nombre "step.edit_code" */
                         pub fn named(self, name: StepName) -> Self; }
  ```
- Nombres de los comandos existentes: `SetAttr` → `step.set_attr` `{name}`; `SetText` →
  `step.edit_text`; `InsertElement` → `step.insert_element` `{tag}`; `MoveNode` →
  `step.move_element` `{tag}`; `DeleteNode` → `step.delete_element` `{tag}`. La etiqueta se
  guarda en el comando al aplicar (en `DeleteNode`/`MoveNode` antes de descolgar).
- Los argumentos se guardan ya traducidos si lo son (nombres de pieza): el idioma solo cambia al
  reiniciar, así que no hace falta más.

- [ ] **Step 1: pruebas que fallan** en `command.rs`:
  - `step_names_follow_undo_and_redo`: ejecutar `InsertElement` (`p`) y luego `SetAttr`
    (`class`) → `undo_names()` = `[step.insert_element{tag:p}, step.set_attr{name:class}]`;
    tras `undo`, `undo_names().len()==1` y `redo_names()[0].key=="step.set_attr"`; el `undo`
    devuelve ese mismo `StepName`.
  - `replace_document_keeps_its_name`: `ReplaceDocument::new(h).named(StepName::new("step.clean_html"))`
    → `undo_names()[0].key == "step.clean_html"`; sin `named`, `"step.edit_code"`.
  - `step_name_text_fills_args`: con el idioma `es`, `StepName::new("step.insert_element").arg("tag","p").text()`
    == `"Insertar elemento: p"`.
  - `deleting_names_the_tag`: `DeleteNode` sobre un `<section>` → nombre con `tag == "section"`.
- [ ] **Step 2:** `cargo test -p temiktli-core step_` → FALLA (no compila).
- [ ] **Step 3:** implementar. Claves en los 7 idiomas (es; el resto traducido):
  `step.edit_code` «Editar código», `step.set_attr` «Cambiar atributo: {name}», `step.edit_text`
  «Editar texto», `step.insert_element` «Insertar elemento: {tag}», `step.move_element` «Mover
  elemento: {tag}», `step.delete_element` «Eliminar elemento: {tag}». Las claves `command.*` que
  dejen de usarse se borran. En `main.rs`, `undo`/`redo` usan `name.text()` en `status.undo` /
  `status.redo` (que hoy hacen `t(&label)`).
- [ ] **Step 4:** `cargo test --workspace` → verde.
- [ ] **Step 5:** commit `core: cada paso del deshacer tiene un nombre con sus datos`.

### Task 2: shell — nombres concretos en cada paso y pasos de hoja que no se pierden

**Files:**
- Modify: `crates/temiktli-shell/src/main.rs` — `Step`/`TextEdit` (~1020), `commit_text` (1546),
  `load_new_buffer` (2435), cada `ReplaceDocument::new(` (líneas 1417, 1440, 1521, 1592, 1728, 1815,
  1876, 1982, 2205, 2370, 2482, 2527, 2543, 2642, 2677, 2694, 2753, 3141, 3859), `paste_fragment`
  (2187), `undo`/`redo` (1650-1688), `restore_text` (1623); 7 `locales/*.json`

**Interfaces:**
- Consumes: `StepName`, `ReplaceDocument::named`, `History::undo_names` (Tarea 1).
- Produces:
  - `struct TextEdit { rel: String, before: String, after: String, name: StepName }`
  - `fn commit_text(&mut self, i: usize, new: String, name: StepName)`
  - `fn paste_fragment(&mut self, target: NodeId, fragment: &str, elements: usize, done: &str, name: StepName)`
  - `fn history_names(undo_log: &[Step], doc_undo: &[StepName]) -> Vec<StepName>` (función libre,
    pura): recorre `undo_log` y pone, por cada `Step::Doc`, el siguiente de `doc_undo` en orden, y
    por cada `Step::Text`, su `name`. La misma función sirve para el rehacer con
    `redo_log` invertido y `History::redo_names()`.
- Nombres (clave `step.*`, es): vista de código del documento «Escribir en el código»
  (`type_code`, 3141); hoja/pestaña escrita a mano no pasa por aquí (deshacer nativo); Limpiar
  «Limpiar HTML» (`clean_html`), Sangrar/Minimizar (`indent_html`, `minify_html`, en
  `reformat_html` según `format`), «Corregir: {issue}» (`fix_issue`, 2753, `issue` = título del
  problema), «Propiedades de la página» (`page_props`, 1417 y 1440), «Añadir bloque de estilo»
  (`add_style_block`), «Reemplazar en el sitio» (`replace_in_site`, 1592 y `commit_text` en 1603),
  «Vincular hoja: {file}» (`link_css`), «Añadir script: {file}» (`add_script`), «Guardar como
  plantilla» (`make_template`, 1876), «Región editable: {name}» (`make_region`), «Pegar» (`paste`),
  «Insertar fragmento: {name}» / «Insertar pieza: {name}» (`insert_snippet` / `insert_piece`,
  2527, 2543 y los `paste_fragment` de piezas y fragmentos), «Insertar tabla CSV»
  (`insert_csv_table`), «Externalizar script» (`externalize_script`, 2482 y su `commit_text` vía
  `load_new_buffer`), «Cambiar el HTML interior» (`set_inner_html`, 2642), «Actualizar enlaces»
  (`relink`, 3859), «Actualizar desde la plantilla: {file}» (`update_from_template`, 2013).
  Pasos de hoja (`commit_text` desde `edit_sheet`/`set_file_decl`): «Cambiar {prop} en {file}»
  (`set_decl`), «Añadir regla en {file}» (`add_rule`), «Quitar regla en {file}» (`remove_rule`),
  «Cambiar selector en {file}» (`set_selector`); `load_new_buffer` para una pestaña nueva:
  «Crear {file}» (`create_file`). Si algún uso no encaja, se le da una clave propia con el mismo
  patrón y se dice en el informe.

- [ ] **Step 1: pruebas que fallan** (en `mod tests` de `main.rs`):
  - `history_names_interleave_document_and_sheet_steps`: `undo_log = [Doc, Text(a.css, set_decl), Doc]`
    con `doc_undo = [clean_html, type_code]` → claves `[clean_html, set_decl, type_code]`.
  - `history_names_tolerate_a_short_document_list`: si `doc_undo` tiene menos nombres que
    `Step::Doc`, los que faltan salen como `step.edit_code` (nunca pánico).
- [ ] **Step 2:** `cargo test -p temiktli-shell history_names` → FALLA.
- [ ] **Step 3:** implementar `history_names`, el campo `name` y todos los nombres de arriba.
  `undo`/`redo` con `Step::Text`: el estado dice el nombre del paso (`status.undo` / `status.redo`
  con `name.text()`) en lugar de `status.undo_css` / `redo_css` (que se borran si quedan sin uso).
  **Arreglo de `restore_text`:** si devuelve `false`, el paso vuelve a la pila de la que salió
  (`undo_log` en `undo`, `redo_log` en `redo`) y el aviso `status.css_changed_since` se queda.
- [ ] **Step 4:** `cargo test --workspace` → verde; `cargo build`; e2e de los escenarios que ya
  deshacen (`E2E_ONLY` con los que contengan «deshacer»/«undo» en `paridad.js`) → sin `✘`.
- [ ] **Step 5:** commit `shell: cada paso del deshacer dice qué hizo, y un paso de hoja que no se puede aplicar no se pierde`.

### Task 3: core — quitar etiqueta

**Files:**
- Modify: `crates/temiktli-core/src/source.rs` (junto a `with_wrapped`, ~726); 7 `locales/*.json`
- Test: `#[cfg(test)]` de `source.rs`

**Interfaces:**
- Produces: `impl Document { pub fn with_unwrapped(&self, html: &str, target: NodeId) -> Result<String, String> }`
  — `html` es `to_saved_html().html`; devuelve el texto con la fuente de `target` (`outer_range`)
  sustituida por su interior (`inner_range`) tal cual. `Err` traducido si `target` es
  `html`/`head`/`body` (`command.cannot_unwrap_root`), si es un elemento vacío por definición o no
  tiene interior localizable (`command.cannot_unwrap_void`), o si el resultado, reparseado, no se
  guarda `Preserved` (`command.cannot_unwrap` «No se puede quitar «{tag}»: su contenido quedaría
  mal anidado»). Misma comprobación final que `with_wrapped` (reutilizarla, no copiarla).
- `pub fn is_void(tag: &str) -> bool` si no existe ya algo equivalente en el core (buscarlo antes en
  `dom.rs`/`tags.rs`).

- [ ] **Step 1: pruebas que fallan:**
  - `unwrapping_keeps_the_content_source`: `<div id="x">Hola  <b>tú</b>\n<i>y</i></div>` →
    el texto queda `Hola  <b>tú</b>\n<i>y</i>` en su sitio, resto idéntico, `Preserved`.
  - `unwrapping_an_empty_element_removes_it`: `<span id="x"></span>` desaparece.
  - `unwrapping_into_invalid_nesting_is_refused`: `<ul><li id="x">uno</li></ul>` → `Err`
    (el texto suelto dentro de `ul` se reorganizaría) — si el parser lo acepta `Preserved`, usar en
    su lugar `<table><tbody id="x"><tr><td>1</td></tr></tbody></table>` y documentar el caso.
  - `unwrapping_body_or_void_is_refused`: `body` y `<img id="x">` → `Err`.
- [ ] **Step 2:** `cargo test -p temiktli-core unwrapping` → FALLA.
- [ ] **Step 3:** implementar; claves `command.cannot_unwrap`, `command.cannot_unwrap_root`
  («No se puede quitar la etiqueta de html, head ni body»), `command.cannot_unwrap_void`
  (««{tag}» no tiene contenido que conservar») en los 7.
- [ ] **Step 4:** `cargo test -p temiktli-core` → verde.
- [ ] **Step 5:** commit `core: quitar la etiqueta de un elemento conservando su contenido`.

### Task 4: core — resumen del árbol

**Files:**
- Modify: `crates/temiktli-core/src/protocol.rs` (junto a `Crumb`, ~272), `crates/temiktli-core/src/dom.rs`
  (junto a `crumbs`, ~123)
- Test: `#[cfg(test)]` de `dom.rs` o `lib.rs` (donde estén las pruebas de `crumbs`, `lib.rs:577`)

**Interfaces:**
- Produces:
  ```rust
  #[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
  pub struct OutlineItem {
      pub id: NodeId,          // 0 en las líneas de texto
      pub depth: usize,        // html = 0
      pub label: String,       // "div#main.hero", "p"; en texto: el texto recortado, sin comillas
      pub text: bool,          // línea de texto (no seleccionable)
      pub key: Vec<usize>,     // structural_key del elemento; vacío en las líneas de texto
      pub kids: bool,          // tiene hijos que se muestran
      pub can_delete: bool,    // no es html/head/body
      pub can_unwrap: bool,    // can_delete y no es elemento vacío por definición
  }
  impl Document { pub fn outline(&self) -> Vec<OutlineItem> } // preorden, desde html
  ```
  En las líneas de texto `key` va vacío (no se abren ni se seleccionan).
- Reglas: etiqueta `tag` + `#id` si tiene `id` + `.primera-clase` si tiene `class`; texto: nodos de
  texto con algo que no sea espacio, recortados a 40 caracteres (`char`, no bytes) con `…` si se
  cortan, espacios en blanco seguidos reducidos a uno; `script`, `style` y `title` sin hijos
  (`kids: false`, y no se emiten sus hijos). Los comentarios y el doctype no salen.

- [ ] **Step 1: pruebas que fallan:**
  - `outline_lists_elements_and_text_in_order`: `<html><head><title>T</title></head><body><div id="m" class="a b"><p>Hola   mundo</p></div></body></html>`
    → etiquetas `["html","head","title","body","div#m.a","p","Hola mundo"]`, profundidades
    `[0,1,2,1,2,3,4]`, `title.kids == false`, la última `text == true` y `id == 0`.
  - `outline_cuts_long_text_by_chars`: 60 «ñ» → 40 «ñ» + `…`.
  - `outline_marks_what_can_be_deleted_or_unwrapped`: `body` → ambos `false`; `img` →
    `can_delete` sí, `can_unwrap` no; `div` → ambos sí.
  - `outline_keys_find_the_same_node`: para cada elemento, `node_at_key(&item.key) == Some(item.id)`.
- [ ] **Step 2:** `cargo test -p temiktli-core outline` → FALLA.
- [ ] **Step 3:** implementar sobre el mismo recorrido que `crumbs`/`structural_key`.
- [ ] **Step 4:** `cargo test -p temiktli-core` → verde.
- [ ] **Step 5:** commit `core: resumen del árbol del documento para el panel DOM`.

### Task 5: shell — acciones del árbol, árbol e historial en el estado

**Files:**
- Modify: `crates/temiktli-core/src/protocol.rs` (`FromWebview`, `PanelState`),
  `crates/temiktli-shell/src/main.rs` (`state()` 1173, `handle`, `drag_over` 2963, `undo`/`redo`,
  `revert` 3960, `install_document` 4082), 7 `locales/*.json`

**Interfaces:**
- Consumes: Tareas 1–4.
- Produces (protocolo):
  ```rust
  // FromWebview
  SetDomOpen { open: bool },
  TreeAction { id: NodeId, action: String },          // "duplicate" | "wrap" | "unwrap" | "delete"
  TreeDragOver { id: NodeId, target: NodeId, place: String }, // responde al panel, no al lienzo
  HistoryGoTo { done: usize },                       // nº de pasos hechos que deben quedar
  // PanelState (campos nuevos)
  pub outline: Option<Vec<OutlineItem>>,  // Some solo con DOM abierto y si cambió desde el último envío
  pub undo_names: Vec<String>,            // traducidos, del más antiguo al último
  pub redo_names: Vec<String>,            // el próximo a rehacer primero
  ```
  Soltar en el árbol usa el `MoveElement` de siempre; al acabar el arrastre el panel manda
  `DragEnd` como el lienzo.
- Respuesta a `TreeDragOver`: `eval(panel, "window.__panel && window.__panel.dropState({ok, why})")`
  con la misma regla que `drag_over` (bloqueo de plantilla incluido), sin tocar el lienzo.
- Shell:
  - `dom_open: bool` y `outline_sent: Option<u64>` (el `doc_version` enviado). `state()` manda el
    árbol si `dom_open` y `outline_sent != Some(doc_version)`; `SetDomOpen{open:true}` borra
    `outline_sent` para que llegue en ese mismo ciclo.
  - `fn tree_action(&mut self, id: NodeId, action: &str)`:
    `duplicate` → `paste_fragment(id, <outer_source>, n, status.duplicated, step.duplicate{tag})`
    (rechaza `html/head/body`); `wrap` → `with_wrapped(.., "<div>", "</div>")`, nombre
    `step.wrap{tag}`, selección = `structural_key(id)` (el `div` ocupa su sitio); `unwrap` →
    `with_unwrapped`, nombre `step.unwrap{tag}`, selección = la clave de `id` si tenía hijos
    elemento, si no la del padre; `delete` → `DeleteNode::new(id)` y selección vacía. Errores →
    `⚠ …` en el estado. Acción desconocida → se ignora.
  - `fn history_go_to(&mut self, done: usize)`: deshace o rehace `|undo_log.len() - done|` pasos con
    el mismo código que `undo`/`redo` pero sin proyectar cada uno: acumula y, al final, si hubo
    más de un paso, proyecta `Patch::Reload` una vez (si hubo uno, sus parches); restaura la
    selección por la clave de antes; el estado dice `status.history_jump {name}` («Historial: {name}»)
    con el nombre del paso que queda como actual (o `status.history_start` «Historial: documento
    abierto» si `done == 0`). Si un paso falla (Tarea 2), para ahí con el aviso de ese paso.
  - Para no duplicar: extraer de `undo`/`redo` un `fn step_back(&mut self) -> Option<Vec<Patch>>` y
    `fn step_forward(..)` que no proyectan; `undo`/`redo` = un paso + `after_history`.
- Nombres nuevos: `step.duplicate` «Duplicar: {tag}», `step.wrap` «Envolver con div: {tag}»,
  `step.unwrap` «Quitar etiqueta: {tag}»; `status.duplicated` «Duplicado: {tag}».

- [ ] **Step 1: pruebas que fallan** (`mod tests` de `main.rs` y `protocol.rs`):
  - `the_tree_messages_round_trip`: `SetDomOpen`, `TreeAction`, `TreeDragOver`, `HistoryGoTo` se
    deserializan del JSON que mandará el panel (`{"type":"TreeAction","id":4,"action":"wrap"}`…).
  - `the_panel_speaks_the_tree_and_history_messages`: `PANEL_HTML_SRC` contiene
    `'SetDomOpen'`, `'TreeAction'`, `'TreeDragOver'`, `'HistoryGoTo'`, `'MoveElement'`,
    `'DragEnd'` y `window.__panel.dropState` existe (patrón de `the_insert_panel_speaks_the_catalog_messages`, 5211).
    *(Esta prueba queda roja hasta las Tareas 6 y 7: marcarla `#[ignore]` aquí y quitar el
    `ignore` en la Tarea 7.)*
  - `history_moves_count_steps_to_undo_or_redo`: función pura
    `fn history_moves(done_now: usize, done: usize, can_redo: usize) -> Option<(bool, usize)>`
    (`(true, n)` = deshacer n; `(false, n)` = rehacer n; `None` si `done` es el actual o rehacer
    pasaría de lo que hay): `(5,2,0)→(true,3)`, `(2,4,3)→(false,2)`, `(2,6,3)→None`, `(3,3,0)→None`.
- [ ] **Step 2:** `cargo test --workspace tree_messages history_moves` → FALLA.
- [ ] **Step 3:** implementar lo de arriba.
- [ ] **Step 4:** `cargo test --workspace` → verde (salvo la ignorada).
- [ ] **Step 5:** commit `shell: acciones del árbol DOM y saltos en el historial`.

### Task 6: panel — sección DOM

**Files:**
- Create: `crates/temiktli-shell/assets/domtree.js`, `crates/temiktli-shell/assets/domtree.test.js`
- Modify: `crates/temiktli-shell/assets/panel.html` (sección nueva detrás de `props`, ~187; JS),
  `crates/temiktli-shell/src/main.rs` (`panel_page()` 105: incrustar `/*DOMTREE_JS*/` como hace
  `code_page()`), 7 `locales/*.json`

**Interfaces:**
- Consumes: `outline`, `selection.crumbs`, mensajes de la Tarea 5, `Select { id }`.
- Produces (`domtree.js`, puro, exportable a `node` como `codeops.js`):
  ```js
  // open: Set de claves ("0/1/2") abiertas o cerradas a mano → Map clave→bool
  rows(outline, manual, selKey) -> [{ item, open, visible }]
  //  abierto por defecto si depth < 3; siempre abierto si es antepasado de selKey;
  //  lo manual manda salvo para los antepasados de la selección; visible si todos sus
  //  antepasados elemento están abiertos.
  keyOf(item) -> string           // item.key.join('/')
  move(rows, index, keyName) -> { index, toggle: null | 'open' | 'close', select: bool }
  //  ArrowUp/ArrowDown entre visibles (las de texto se saltan), ArrowRight abre o baja al primer
  //  hijo, ArrowLeft cierra o sube al padre, Enter → select:true
  ```
- Panel:
  - sección `data-sec="dom"`, título `panel.dom.title` «DOM», cuerpo con `role="tree"`; filas con
    `role="treeitem"`, `aria-level`, `aria-expanded` (si `kids`), `aria-selected` en la
    seleccionada; un solo `tabindex="0"` (roving). Sangría `depth * 12px`; triángulo `#chev` como
    las secciones. Texto: línea atenuada entre comillas, sin `treeitem` seleccionable.
  - Al abrir/plegar la sección y al cargar: `send({type:'SetDomOpen', open})`.
  - Clic / Intro → `Select { id }`. La seleccionada se desplaza a la vista (`scrollIntoView({block:'nearest'})`).
  - Menú contextual (clic derecho, tecla `ContextMenu`, Mayús+F10) reutilizando `#ctx` y su código
    de menú de Archivos: `panel.dom.select`, `panel.dom.duplicate`, `panel.dom.wrap` («Envolver con
    <div>»), `panel.dom.unwrap` («Quitar etiqueta (conservar el contenido)»), `panel.dom.delete`;
    desactivadas según `can_delete`/`can_unwrap` (Duplicar y Envolver también con `!can_delete`).
  - Arrastre (`draggable` en elementos con `can_delete`): `dragover` calcula `place` como el lienzo
    (tercio superior `before`, inferior `after`, centro `inside`), manda `TreeDragOver` cuando
    cambia, pinta una línea o un recuadro según `place`; `dropState({ok, why})` pone el cursor
    prohibido y `why` en el `title`; `drop` con `ok` → `MoveElement`; `dragend` → `DragEnd`.
  - Sin documento HTML: `panel.dom.empty` «Abre una página HTML para ver su estructura».
  - El árbol se repinta solo si llega `outline` o cambia la selección (no en cada `update`).
- `domtree.test.js` (estilo de `codeops.test.js`), con un `outline` de 8 filas:
  - `rows` abre los niveles 0–2 y cierra el 3 por defecto; un nodo de nivel 4 seleccionado deja
    abiertos todos sus antepasados aunque `manual` los cierre.
  - lo cerrado a mano en el nivel 1 oculta a sus descendientes; reconstruir `outline` con otros
    `id` pero las mismas `key` conserva lo manual (recarga).
  - `move`: ArrowDown salta las filas de texto; ArrowRight sobre cerrado → `toggle:'open'`; sobre
    abierto → baja al primer hijo; ArrowLeft sobre hoja → sube al padre; Enter → `select:true`.

- [ ] **Step 1:** escribir `domtree.test.js` → `node crates/temiktli-shell/assets/domtree.test.js` FALLA.
- [ ] **Step 2:** implementar `domtree.js` → la prueba pasa.
- [ ] **Step 3:** sección DOM en `panel.html`, incrustación en `panel_page()`, claves `panel.dom.*`
  en los 7 idiomas.
- [ ] **Step 4:** `cargo test --workspace`, `cargo build`, `check_scripts.js` → verdes; abrir la
  aplicación con `assets/sample.html` y mirar el árbol (captura en el informe).
- [ ] **Step 5:** commit `shell: panel DOM con el árbol del documento`.

### Task 7: panel — sección Historial

**Files:**
- Modify: `crates/temiktli-shell/assets/panel.html` (sección `data-sec="history"` al final, detrás de
  `files`), `crates/temiktli-shell/src/main.rs` (quitar el `#[ignore]` de la Tarea 5), 7 `locales/*.json`

**Interfaces:**
- Consumes: `undo_names`, `redo_names`, `HistoryGoTo { done }`.
- Panel: título `panel.history.title` «Historial»; pista `panel.history.hint` «Haz clic en un paso
  para volver a él»; lista `role="listbox"` (o botones) con «● Documento abierto»
  (`panel.history.start`, `done = 0`), cada paso hecho `i` (`done = i + 1`; el último con
  `aria-current="step"` y marcado) y los de rehacer atenuados (`done = undo_names.length + j + 1`).
  Clic o Intro → `HistoryGoTo`. La lista se repinta solo si cambian los nombres. Con muchos pasos,
  el actual se desplaza a la vista.

- [ ] **Step 1:** quitar `#[ignore]` → `cargo test -p temiktli-shell the_panel_speaks_the_tree` FALLA
  si falta algo; completar `panel.html` → pasa.
- [ ] **Step 2:** claves en los 7 idiomas; `cargo test --workspace`, `cargo build`,
  `check_scripts.js` → verdes.
- [ ] **Step 3:** commit `shell: panel Historial para volver a cualquier paso`.

### Task 8: e2e

**Files:**
- Modify: `scripts/e2e/paridad.js` (escenarios nuevos al final, con nombres propios: `arbol-dom`,
  `arbol-arrastre`, `historial`)

- [ ] **Step 1:** escenarios:
  - `arbol-dom`: abrir una página de prueba; la sección DOM muestra `html`, `body`…; clic en un `p`
    del árbol → Propiedades muestra `p`; Duplicar → dos `p` en el lienzo y el estado «Duplicado»;
    Envolver con `<div>` → el código contiene `<div><p`; Quitar etiqueta sobre ese `div` → vuelve el
    texto anterior; Eliminar; `body` tiene Eliminar desactivado; en una página de plantilla, una
    acción sobre lo fijado → aviso de plantilla y árbol igual que antes.
  - `arbol-arrastre`: arrastrar un `li` dentro de otro `ul` del árbol → el código lo refleja;
    arrastrar un `li` dentro de un `p` → cursor prohibido y nada cambia.
  - `historial`: tres cambios (Limpiar HTML, cambiar una declaración de un `.css` externo, escribir
    en el código) → la lista muestra sus tres nombres concretos; clic en «Documento abierto» →
    código y hoja como al abrir; clic en el último → todo vuelve; editar a mano la hoja y saltar
    atrás → el salto se para con el aviso `css_changed_since`. Con una página de ~2000 elementos y la
    sección DOM abierta, escribir 20 caracteres en el código y comprobar que cada envío tarda
    menos de 1 s (anotar la medida).
- [ ] **Step 2:** `cargo build` y `E2E_ONLY=arbol-dom,arbol-arrastre,historial` → sin `✘`.
- [ ] **Step 3:** commit `e2e: panel DOM e Historial`.

### Task 9: documentación

**Files:**
- Modify: `docs/fusion-paridad.md` (§1.7 filas Árbol DOM e Historial → ✅ Hecho en la Fase 14 con
  un resumen; §3.4 y §4 seguimiento), `README.md` y `README.es.md` (lista de funciones del panel)

- [ ] **Step 1:** actualizar los tres documentos (en inglés en `README.md`).
- [ ] **Step 2:** verificación completa de Global Constraints (pruebas, `-D warnings`, clippy, JS,
  `check_scripts.js`).
- [ ] **Step 3:** commit `docs: Fase 14 hecha, paneles DOM e Historial`.
