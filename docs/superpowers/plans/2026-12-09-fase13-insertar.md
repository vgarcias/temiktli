# Fase 13 — Insertar: plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** traer a Temiktli el catálogo de inserción de Zahualli (127 piezas en el panel Insertar, con
categorías y favoritos) y sus 64 fragmentos en carpetas (menú Fragmentos, con filtro, vista previa
y editor de fragmentos propios), insertando en el cursor del código o en el árbol del lienzo según
dónde esté el usuario.

**Architecture:** un módulo nuevo `crates/temiktli-shell/src/pieces.rs` describe cada pieza (id fijo,
grupo, tipo, texto fijo o traducido). Un mensaje `InsertPiece { id, today }` la resuelve: en el
código, Rust manda `before`/`after` a `__code.insertPiece` y la vista los coloca alrededor de la
selección con una función pura de `codeops.js`; en el lienzo, `paste_fragment` (bloque),
`Document::with_wrapped` (envolver) o `site::insert_in_head` (piezas de `<head>`). «Dónde estás» lo
dicen el lienzo y el código con un mensaje `Focus`.

**Tech Stack:** Rust 2024 (`temiktli-core`, `temiktli-shell`), wry/tao, HTML+JS sin dependencias
en `assets/`, pruebas JS con `node`, e2e con Playwright (`scripts/e2e/paridad.js`).

**Spec:** `docs/superpowers/specs/2026-12-09-fase13-insertar-design.md` (leerlo entero antes de
empezar). Origen del contenido: `D:\crafts\Zahualli\app\src\data.rs` (`INSERT` líneas 26-189,
`SNIPPETS` 210-275).

## Global Constraints

- Sin crates nuevos (tampoco `regex`, ni de fechas).
- Textos nuevos en los 7 `crates/temiktli-shell/locales/{en,es,fr,pt,de,it,pl}.json` con
  `python handoff/i18n-tools/add_keys.py crates/temiktli-shell/locales <spec.json>` (spec en el
  scratchpad). Las claves que usen `panel.html`/`popup.html` se escriben enteras en el JS
  (prueba `webview_keys_exist_in_english`).
- **Ningún texto** (nombres, descripciones, grupos, avisos) nombra productos de terceros: ni
  Bootstrap, jQuery, Sass, SCSS, LESS, Dreamweaver, Adobe, Macromedia. Las clases y atributos que
  esas bibliotecas esperan (`class="row"`, `data-role="page"`) sí se conservan.
- Grupos del catálogo: **HTML, Formulario, Plantillas, Rejilla, Widgets móviles, Widgets de
  interfaz, PHP** (+ Comunes y Favoritos en el panel). Carpetas de fragmentos: **HTML, CSS, Efectos
  CSS, Animaciones y transiciones, JavaScript, PHP, Preprocesador, Diseño adaptable, Rejilla,
  Temiktli** (+ las del usuario; sin carpeta = la clave existente `menu.snippets.mine`).
- El *lorem ipsum* se queda en latín; el código (CSS, JS, PHP, clases, `id`, `name`) no se
  traduce; el texto visible de las piezas HTML sí, en el bloque `content`.
- URL de ejemplo: `example.com`.
- `snippets.json` de hoy se sigue leyendo igual (campos nuevos con `#[serde(default)]`).
- Commits pequeños en español en `main` (`core: …`, `shell: …`, `docs: …`), sin push.
- Leer y buscar con Read/Grep; `cargo` necesita `export PATH="$HOME/.cargo/bin:$PATH"` en Bash.
- e2e: `NODE_PATH="$(npm root -g)" E2E_ONLY=<nombres> node scripts/e2e/paridad.js target/debug/temiktli-shell.exe > <scratchpad>/x.log 2>&1`; buscar `✘|comprobaciones`. Nunca «diálogos»; nunca dos a la vez; `cargo build` normal antes.

## Review Focus

1. **`|` literal en el código de un fragmento** (`'(^|;)'` en «Get and Set a Cookie», `||` en JS):
   solo las piezas del **catálogo** usan `|` como cursor; los fragmentos lo insertan tal cual
   (Tarea 1: `split_caret` no se llama para `caret: false`; prueba en Tarea 4).
2. **Envolver en el lienzo con un anidado no válido** (un `<p>` alrededor de un `<div>`): aviso y
   documento intacto (Tarea 1, `with_wrapped`).
3. **Selección vacía o pestaña no HTML en el código**: una pieza que envuelve sin selección
   inserta `before + after` con el cursor entre medias; una pieza HTML en un `.css` se inserta igual
   (Tarea 5, `codeops.test.js`).
4. **Favorito con un id que ya no existe / config.json antiguo**: se ignora sin error (Tarea 6).
5. **`snippets.json` de hoy** (solo `name` y `html`) se lee con carpeta vacía y sin `after`, y se
   vuelve a escribir sin perder nada (Tarea 7).

---

### Task 1: core — cursor y envolver

**Files:**
- Create: `crates/temiktli-core/src/markers.rs` (+ `pub mod markers;` en `lib.rs`)
- Modify: `crates/temiktli-core/src/source.rs` (junto a `with_pasted`, ~694)
- Test: en los mismos archivos (`#[cfg(test)]`)

**Interfaces:**
- Produces:
  - `pub fn split_caret(text: &str) -> (String, Option<usize>)` — quita el **primer** `|` y
    devuelve su posición en **unidades UTF-16** del texto ya sin él (`None` si no hay).
  - `pub fn fill_date(text: &str, date: &str) -> String` — sustituye cada `{date}`.
  - `impl Document { pub fn with_wrapped(&self, html: &str, target: NodeId, before: &str, after: &str) -> Result<String, String> }`
    — `html` es `to_saved_html().html`; devuelve el documento con `before + <fuente original de target> + after`
    en lugar de `target`. `Err` (texto traducido, clave nueva `command.cannot_wrap`) si `target` es
    `html`/`head`/`body`, si no se localiza en la fuente (`outer_source`), o si el resultado,
    reparseado, no se guarda en `SaveMode::Preserved`.

- [ ] **Step 1: pruebas que fallan**
  - `split_caret("<p>|</p>") == ("<p></p>".into(), Some(3))`; `split_caret("ñ|x") == ("ñx".into(), Some(1))`;
    `split_caret("a|b|c") == ("ab|c".into(), Some(1))`; `split_caret("sin") == ("sin".into(), None)`.
  - `fill_date("© {date} y {date}", "09/12/2026") == "© 09/12/2026 y 09/12/2026"`.
  - `wrapping_an_element_keeps_its_source`: página con `<p id="x">Hola  <b>tú</b></p>`; envolver
    `x` con `<section>\n` / `\n</section>` da una página que contiene
    `<section>\n<p id="x">Hola  <b>tú</b></p>\n</section>` y se guarda `Preserved`.
  - `wrapping_into_invalid_nesting_is_refused`: envolver un `<div>` con `<p>` / `</p>` → `Err`.
  - `wrapping_body_is_refused`.
- [ ] **Step 2:** `cargo test -p temiktli-core markers wrapping` → FALLA (no existen).
- [ ] **Step 3:** implementar. `with_wrapped` reutiliza `outer_source` (el rango de la fuente del
  elemento) y la misma comprobación de modo de guardado que `with_pasted`. Clave
  `command.cannot_wrap` («No se puede envolver «{tag}» ahí: el HTML quedaría mal anidado») en los 7.
- [ ] **Step 4:** `cargo test -p temiktli-core` → todo verde.
- [ ] **Step 5:** commit `core: cursor de las piezas y envolver un elemento`.

### Task 2: shell — modelo de piezas y catálogo (HTML, Formulario, Plantillas)

**Files:**
- Create: `crates/temiktli-shell/src/pieces.rs` (+ `mod pieces;` en `main.rs`)
- Modify: los 7 `locales/*.json`

**Interfaces:**
- Produces:
  ```rust
  pub enum Kind { Html, Head, Code, Region }
  pub enum Text {
      Fixed { before: &'static str, after: &'static str },
      /// `content.pieces.<id>.before` / `.after` (después solo si `wraps`).
      Localized { wraps: bool },
      /// Fragmento de serie de antes: `content.snippets.<key>.html`, con `{placeholder}`.
      Legacy(&'static str),
  }
  pub struct Piece { pub id: &'static str, pub group: &'static str, pub kind: Kind, pub text: Text,
                     pub caret: bool, pub desc: bool }
  pub const CATALOG_GROUPS: &[&str] = &["html", "form", "templates", "grid", "mobile", "widgets", "php"];
  pub const PIECES: &[Piece];          // catálogo y fragmentos de serie
  pub fn find(id: &str) -> Option<&'static Piece>;
  pub fn name(p: &Piece) -> String;    // t("pieces.<id>.name")
  pub fn desc(p: &Piece) -> Option<String>; // t("pieces.<id>.desc") si p.desc
  pub fn group_name(group: &str) -> String; // t("pieces.groups.<group>")
  pub fn texts(p: &Piece) -> (String, String); // before, after, ya traducidos, con {placeholder} lleno
  pub fn is_catalog(p: &Piece) -> bool; // group en CATALOG_GROUPS
  ```
  Ids: `<grupo>.<nombre>` en minúsculas con `_` (`html.div`, `form.email`, `templates.optional`).
  Reglas de `kind` (Tareas 2–4): `Head` = metas, viewport, `<link rel="icon">`, `<meta http-equiv>`;
  `Code` = todo lo que no tiene elementos (entidades, `{date}`, PHP, CSS, JS, preprocesador, y
  `<?php`… aunque esté en un `.html`); `Region` = solo `templates.editable`; lo demás `Html`.
  Las piezas de Zahualli con `{sel}` se parten por él en `before`/`after` (`wraps`); sin `{sel}`,
  `after` vacío. `caret: true` en todas las del catálogo.

- [ ] **Step 1: pruebas que fallan** (en `pieces.rs`):
  - `ids_are_unique_and_well_formed`: sin repetidos; cada id `^[a-z]+\.[a-z0-9_]+$` (a mano, sin
    regex) y su prefijo es su `group`.
  - `catalog_counts_match_the_source`: por ahora `html` 48, `form` 29, `templates` 5.
  - `every_text_exists_in_every_language`: para cada idioma de `i18n::LANGUAGES`, `name` y (si
    `desc`) `desc` y los textos `Localized` existen (no salen como `[clave]`), y cada grupo tiene
    nombre.
  - `no_third_party_names`: en los 7 idiomas, ningún nombre/descripción/grupo contiene
    (sin distinguir mayúsculas) `bootstrap`, `jquery`, `sass`, `scss`, `dreamweaver`, `adobe`,
    `macromedia`, ni `LESS` en mayúsculas.
  - `html_pieces_insert_cleanly`: cada pieza `Html`/`Region` con `before+after` (sin `|`, con
    `{date}` lleno) se pega en la página de prueba de `snippets.rs:174` con `with_pasted` y se
    guarda `Preserved`; cada `Head` se mete con `site::insert_in_head` y se guarda `Preserved`.
  - `kinds_follow_the_rules`: toda pieza `Code` tiene `fragment_elements(before+after) == 0` o
    empieza por `<?php`; toda `Html` tiene `> 0`.
- [ ] **Step 2:** `cargo test -p temiktli-shell pieces` → FALLA.
- [ ] **Step 3:** escribir el modelo y las 82 piezas de `data.rs:27-123` (HTML, Form, Templates)
  con sus nombres, las descripciones que Zahualli trae como `tip` («Va en el `<head>`», etc.) y el
  texto visible traducido (`Localized`) en los 7 idiomas. `templates.editable` es `Region`
  (texto fijo de Zahualli para el código).
- [ ] **Step 4:** `cargo test -p temiktli-shell pieces` → verde.
- [ ] **Step 5:** commit `shell: piezas del catálogo de inserción (HTML, formulario y plantillas)`.

### Task 3: shell — catálogo (Rejilla, Widgets móviles, Widgets de interfaz, PHP)

**Files:** Modify `crates/temiktli-shell/src/pieces.rs`, los 7 `locales/*.json`.

**Interfaces:** Consumes el modelo de la Tarea 2. Grupos `grid` (20), `mobile` (6), `widgets` (8),
`php` (11), de `data.rs:124-188`.

- [ ] **Step 1:** ampliar `catalog_counts_match_the_source` con `grid` 20, `mobile` 6, `widgets` 8,
  `php` 11 (total catálogo 127).
- [ ] **Step 2:** `cargo test -p temiktli-shell pieces` → FALLA por las cuentas.
- [ ] **Step 3:** añadir las 45 piezas y sus textos (nombres genéricos: «Barra de navegación», no
  el nombre de la biblioteca). PHP es todo `Code`.
- [ ] **Step 4:** `cargo test -p temiktli-shell pieces` → verde (incluidas las de la Tarea 2).
- [ ] **Step 5:** commit `shell: piezas de rejilla, widgets y PHP`.

### Task 4: shell — fragmentos de serie en carpetas

**Files:** Modify `crates/temiktli-shell/src/pieces.rs`, `crates/temiktli-shell/src/snippets.rs`,
los 7 `locales/*.json`.

**Interfaces:**
- Grupos de carpeta: `snip_html`, `snip_css`, `snip_effects`, `snip_anim`, `snip_js`, `snip_php`,
  `snip_pre`, `snip_responsive`, `snip_grid`, `snip_temiktli`; `pub const SNIPPET_FOLDERS: &[&str]`
  en ese orden. Ids `snip_css.fixed_footer`, etc. `caret: false` y `desc: true` en todos.
- Los 5 de hoy pasan a `snip_temiktli.card|header|contact_form|footer|section` con
  `Text::Legacy(<clave>)`; `snippets::builtins()` desaparece (sus usos pasan a `pieces`).

- [ ] **Step 1: pruebas que fallan**:
  - `snippet_folders_hold_the_source`: 64 piezas en las 9 carpetas de Zahualli (14, 9, 9, 4, 11,
    4, 4, 3, 6) y 5 en `snip_temiktli`.
  - `snippets_keep_literal_bars`: `texts(find("snip_js.cookies"))` contiene `(^|;)` tal cual.
  - mover `every_built_in_snippet_inserts_cleanly_and_is_good_html` de `snippets.rs` a
    `pieces.rs`, ahora sobre las 5 de `snip_temiktli` (siguen sin errores ni avisos de revisión).
- [ ] **Step 2:** `cargo test -p temiktli-shell` → FALLA.
- [ ] **Step 3:** añadir las 64 + 5 (`data.rs:210-275`), con nombres y descripciones traducidos;
  los de preprocesador sin nombres de producto («Variables de preprocesador (con $)», «Variables
  de preprocesador (con @)»…).
- [ ] **Step 4:** `cargo test -p temiktli-shell` → verde.
- [ ] **Step 5:** commit `shell: fragmentos de serie en carpetas`.

### Task 5: insertar una pieza según dónde estés

**Files:**
- Modify: `crates/temiktli-core/src/protocol.rs`, `crates/temiktli-core/src/lib.rs` (pruebas de
  mensajes), `crates/temiktli-shell/src/main.rs`, `assets/codeops.js`, `assets/codeops.test.js`,
  `assets/code.html`, `assets/editor-inject.js`, `scripts/e2e/paridad.js`, `scripts/e2e/README.md`.

**Interfaces:**
- Consumes: `split_caret`, `fill_date`, `with_wrapped` (T1); `pieces::{find, texts, Kind}` (T2).
- Produces:
  - `FromWebview::InsertPiece { id: String, today: String }` — `id` de `pieces` o `user:<n>`
    (fragmento propio número `n`, Tarea 7); `today` = `YYYY-MM-DD` local de quien lo manda.
  - `FromWebview::Focus { view: String }` — `"canvas"` o `"code"`, al recibir el foco.
  - `PanelState::insert_where: String` — `"canvas"` o `"code"`: en `CodeOnly` siempre `code`, en
    `CanvasOnly` siempre `canvas`; si no, el último `Focus` (por defecto `canvas`).
  - `fn format_date(today: &str, pattern: &str) -> Option<String>` en `main.rs`: `pattern` sale de
    la clave nueva `content.date_format` (`{d}/{m}/{y}` en es/fr/pt/it, `{d}.{m}.{y}` en de/pl,
    `{y}-{m}-{d}` en en); `None` si `today` no es una fecha válida (entonces no se inserta y se
    avisa con `status.piece_bad_date`).
  - JS: `codeOps.pieceEdit(value, selStart, selEnd, piece)` con
    `piece = { before, after, caret: null | { part: 'before'|'after', at } }` →
    `{ start, end, text, caret }` (el cambio y dónde dejar el cursor). Sin `caret`: al final de lo
    insertado. `__code.insertPiece(piece)` lo aplica con `insert()` (un paso del deshacer) y
    `flush`.
  - `App::insert_piece(&mut self, id: &str, today: &str)`.

- [ ] **Step 1: pruebas que fallan**
  - `codeops.test.js`: bloque en el cursor (`'ab'`, 1,1, `{before:'<p></p>', after:'', caret:{part:'before',at:3}}`
    → `{start:1,end:1,text:'<p></p>',caret:4}`); envolviendo `'hola'` 0,4 con `<b>`/`</b>` sin
    caret → texto `<b>hola</b>`, caret 11; envolver sin selección → `<b></b>` con caret entre
    medias si `caret.part==='after'` y `at===0`.
  - `main.rs`: `a_date_is_formatted_per_language` (`format_date("2026-12-09","{d}/{m}/{y}") == Some("09/12/2026")`,
    `format_date("2026-13-01", …) == None`); `where_to_insert_follows_layout_and_focus` (función
    pura `insert_where(arrangement, last_focus) -> &'static str`); `insert_piece_messages_parse`
    en `lib.rs` (`{"type":"InsertPiece","id":"html.div","today":"2026-12-09"}`,
    `{"type":"Focus","view":"code"}`).
  - e2e escenario nuevo **«insertar»** (`insertar.html` + `css/insertar.css`):
    1. código activo en la pestaña `.css`, cursor al final, enviar `InsertPiece` de
       `snip_css.fixed_footer` (por mensaje, como hace el escenario de tablas) → el texto de la
       pestaña acaba con `footer {` y la pestaña tiene ●; Ctrl+Z en el código lo quita;
    2. en el código del documento, seleccionar `Hola` y `html.hyperlink` → `<a href="">Hola</a>` con
       el cursor dentro de `href`;
    3. en el lienzo, seleccionar el `<p>` e insertar `html.section` (envuelve) → el `<p>` queda
       dentro de una `<section>`, un solo Ctrl+Z lo deshace;
    4. en el lienzo, `html.keywords` va al `<head>` aunque la selección esté en el cuerpo;
    5. en el lienzo, `php.echo` no cambia nada y avisa (`status.piece_code_only`).
- [ ] **Step 2:** `node crates/temiktli-shell/assets/codeops.test.js` y `cargo test --workspace` → FALLAN.
- [ ] **Step 3:** implementar:
  - `codeOps.pieceEdit` (puro) y `__code.insertPiece` en `code.html`; el `textarea` manda
    `Focus{view:'code'}` en `focus`; `editor-inject.js` manda `Focus{view:'canvas'}` al recibir el
    foco la ventana del lienzo.
  - `insert_piece`: busca la pieza; `fill_date` con la fecha formateada; si `insert_where` es
    `code`: `split_caret` solo si `p.caret`, abre la vista de código si hace falta, la enfoca y
    `eval(&self.code, "window.__code && window.__code.insertPiece(…)")`. Si es `canvas`: `Code` →
    aviso `status.piece_code_only` («Esta pieza se inserta desde la vista de código»); `Head` →
    `insert_in_head` + `ReplaceDocument`; `Region` → no hace nada aquí (lo lleva el panel, Tarea 6);
    `Html` sin `after` → `paste_fragment(selección o <body>)`; `Html` con `after` y un elemento
    seleccionado → `with_wrapped` + `ReplaceDocument` + seleccionar el elemento envuelto; sin
    selección → `paste_fragment` de `before+after`. El aviso final `status.piece_inserted`
    («Insertado: {name}»).
  - Las claves nuevas (`content.date_format`, `status.piece_*`) en los 7 idiomas.
  - `InsertSnippet { index }` se sustituye por `InsertPiece` en `popup.html` (los de serie por su
    id, los propios por `user:<n>`); `insert_snippet` se borra; la prueba de mensajes de
    `main.rs:4524` se actualiza.
- [ ] **Step 4:** pruebas JS, `cargo test --workspace`, `cargo build` y e2e `insertar` → verdes;
  e2e `página` sigue verde (usa los fragmentos).
- [ ] **Step 5:** commit `shell: insertar una pieza en el código o en el lienzo` (y
  `core: mensajes InsertPiece y Focus` si se separa).

### Task 6: panel Insertar con categorías y favoritos

**Files:** Modify `crates/temiktli-shell/src/config.rs`, `src/main.rs`, `protocol.rs`,
`assets/panel.html`, los 7 `locales/*.json`, `scripts/e2e/paridad.js`.

**Interfaces:**
- Consumes: `pieces` (T2–T3), `InsertPiece`, `insert_where` (T5).
- Produces:
  - `Config { …, #[serde(default)] favorites: Vec<String>, #[serde(default)] insert_category: Option<String> }`.
  - `FromWebview::SetFavorite { id: String, on: bool }`, `FromWebview::SetInsertCategory { category: String }`
    (`"common"`, un grupo del catálogo o `"favorites"`).
  - `fn catalog_json(favorites: &[String], category: Option<&str>) -> serde_json::Value` en
    `main.rs` (o `pieces.rs`): `{ groups: [{id, name}], pieces: [{id, group, name, desc, kind}],
    favorites: [...solo ids que existen...], category }`; ids de favoritos válidos: los de
    `pieces::find` y `tag.<t>` con `tags::is_insertable(t)`. Se manda con
    `window.__panel.catalog(…)` al recibir `Ready` del panel y tras cada `SetFavorite`.
- [ ] **Step 1: pruebas que fallan**
  - `config.rs`: un `config.json` antiguo (sin los campos) carga con favoritos vacíos y categoría
    `None`; guardar y cargar conserva ambos.
  - `catalog_json_drops_unknown_favorites`: favoritos `["html.div","tag.p","no.existe","tag.zzz"]`
    → `["html.div","tag.p"]`; la categoría desconocida vuelve a `"common"`.
  - e2e en «insertar»: elegir la categoría Formulario muestra «Correo» (o su nombre en español);
    con el foco en el lienzo, `php.echo` está desactivado en la categoría PHP; marcar la estrella
    de `form.email` y de la etiqueta `p` de Comunes; cerrar y relanzar la app → la categoría
    Favoritos muestra las dos y la categoría elegida se recuerda; pulsar `form.email` desde
    Favoritos con el foco en el código inserta el control.
  - e2e: en una `.dwt`, Plantillas → Región editable con un elemento seleccionado pide el nombre
    en el panel y crea la región (como Edición → Región editable).
- [ ] **Step 2:** `cargo test --workspace` → FALLA; e2e en rojo.
- [ ] **Step 3:** implementar el selector (desplegable accesible) encima de la rejilla de hoy, que
  pasa a ser la categoría Comunes; cada pieza un botón con su nombre, `title` = descripción, y un
  botón estrella (`aria-pressed`) que manda `SetFavorite`. Las piezas `Code` se desactivan cuando
  `state.insert_where === 'canvas'` (título `panel.insert.code_only_title`); `Region` se activa
  con las mismas condiciones que `i-region` de `popup.html:400` y abre el formulario de nombre en
  el panel (claves `menu.edit.region_placeholder`/`region_button`), que manda `MakeRegion`. Cada
  clic de pieza manda `InsertPiece` con `today` = fecha local `YYYY-MM-DD`. Favoritos vacío:
  `panel.insert.favorites_empty`.
- [ ] **Step 4:** `cargo test --workspace`, `cargo build`, e2e `insertar` y `página` → verdes.
- [ ] **Step 5:** commit `shell: panel Insertar con categorías y favoritos`.

### Task 7: fragmentos propios completos y menú Fragmentos con carpetas

**Files:** Modify `crates/temiktli-shell/src/snippets.rs`, `src/main.rs`, `protocol.rs`,
`crates/temiktli-core/src/lib.rs`, `assets/popup.html`, los 7 `locales/*.json`,
`scripts/e2e/paridad.js`.

**Interfaces:**
- Produces:
  - `Snippet { name, html /* = before */, #[serde(default)] description: String, #[serde(default)] folder: String, #[serde(default)] after: String }`.
  - Límites nuevos: `MAX_DESC_CHARS = 200`, `MAX_FOLDER_CHARS = 60`; `pub fn clean_snippet(name, description, folder, before, after) -> Result<Snippet, String>`
    (nombre con `clean_name`, carpeta con los mismos espacios juntos, `before` no vacío, `before+after ≤ MAX_HTML_BYTES`).
  - `FromWebview::SaveUserSnippet { index: Option<usize>, name: String, description: String, folder: String, before: String, after: String }`
    (`index` = el propio que se edita; `None` = nuevo). `SaveSnippet { name }` y
    `DeleteSnippet { index }` siguen.
  - `FromWebview::SnippetDraft` — «Nuevo fragmento» pide la selección: Rust responde
    `__popup.snippetDraft({ before })` con el texto seleccionado del código (si `insert_where` es
    `code`, pedido a la vista con `__code.selectedText()` → mensaje `DraftText { text }`) o el HTML
    exterior del elemento del lienzo (`outer_source`).
  - `__popup.snippets({ folders: [{id, name}], items: [{key, name, desc, folder, kind, preview, builtin}] })`
    — `key` = id de pieza o `user:<n>`; `folder` = grupo `snip_*` o la carpeta del usuario
    (`""` = «Mis snippets»); `preview` = `before + after` recortado a 400 caracteres; `kind` de un
    propio: `Html` si `fragment_elements(before+after) > 0`, si no `Code`.
- [ ] **Step 1: pruebas que fallan**
  - `snippets.rs`: `an_old_file_still_loads` (JSON solo con `name`/`html` → carpeta y `after`
    vacíos; guardar y cargar da lo mismo); `clean_snippet` rechaza nombre vacío, descripción de 201
    caracteres, carpeta de 61, `before` vacío; acepta `after` con `before`.
  - `lib.rs`: `SaveUserSnippet` con `index: null` y con `index: 3` se leen.
  - e2e en «insertar»: el menú Fragmentos muestra la carpeta «Efectos CSS» como submenú; escribir
    `sombra` en el filtro deja «Sombra paralela» (nombre traducido de *Box Shadow*) y al pasar por
    él la vista previa muestra `box-shadow`; Nuevo fragmento con nombre «Aviso», carpeta
    «Propios», tipo Envolver, antes `<strong>` y después `</strong>` → aparece en la carpeta
    «Propios»; insertarlo con `Hola` seleccionado en el código da `<strong>Hola</strong>`;
    editarlo a carpeta «Otra» lo mueve; borrarlo (dos pulsaciones) lo quita; `snippets.json`
    refleja cada paso.
- [ ] **Step 2:** `cargo test --workspace` → FALLA; e2e en rojo.
- [ ] **Step 3:** implementar en `popup.html`: filtro arriba (aplana a coincidencias de nombre o
  descripción con la carpeta al lado), carpetas como submenús (`wireSubmenus`), recuadro de vista
  previa (código en monoespaciada + descripción) al pasar o enfocar, las piezas `Code`
  desactivadas cuando `insert_where === 'canvas'`, «Nuevo fragmento…» y el formulario de edición
  dentro del menú (nombre, descripción, carpeta con `datalist` de las existentes, radio
  Insertar/Envolver, código o antes/después), «Editar» y «×» en los propios. El formulario reusa
  el estilo `.snipform`. Claves nuevas `menu.snippets.*` en los 7 idiomas.
- [ ] **Step 4:** `cargo test --workspace`, pruebas JS, `cargo build`, e2e `insertar` y `página` →
  verdes.
- [ ] **Step 5:** commit `shell: fragmentos propios con carpeta, descripción y envoltura`.

### Task 8: documentación y verificación completa

**Files:** Modify `README.md`, `README.es.md`, `docs/fusion-paridad.md` (filas «Insertar» y
«Fragmentos» de §1 pasan a ✅ Fase 13; §3.4 y §3.7 dicen que Insertar está hecho; §3.6: el fallo
de `¦` evitado), `scripts/e2e/README.md` (escenario «insertar»).

- [ ] **Step 1:** actualizar los cuatro documentos.
- [ ] **Step 2:** verificación completa, anotando los totales reales: `cargo test --workspace` ·
  `RUSTFLAGS="-D warnings" cargo build` · `cargo clippy --workspace --all-targets` (base: core 14,
  shell 7, 8 en pruebas; no subir) · las 5 pruebas JS · `node .superpowers/tools/check_scripts.js crates/temiktli-shell/assets <salida>` → `scripts: ok` ·
  `cargo build` · e2e completa sin «diálogos» con
  `E2E_ONLY="página,plantilla,subcarpeta,bloqueo,portable,recientes,revertir,código,tipos,copias,fines,tablas,propiedades,externalizar,vista,insertar"`
  (base 233 + las nuevas, todas correctas).
- [ ] **Step 3:** commit `docs: la Fase 13 (Insertar) en los README y la paridad`.
