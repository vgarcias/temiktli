# Fase 8 — Otros tipos de archivo en pestañas — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Los archivos `.js`, `.mjs`, `.json`, `.xml`, `.svg`, `.txt`, `.md`, `.php`, `.less` y `.scss` del sitio se abren, editan, crean, buscan y guardan como pestañas de la vista de código, con el color y los comandos de su lenguaje.

**Architecture:** Una tabla única en Rust (`filekind.rs`) dice qué es cada extensión; la lista de pestañas de texto que ya existe se generaliza y Rust le dice a cada vista qué es cada archivo (un campo por fila en Archivos, el lenguaje de la pestaña activa para la vista de código y el menú). El color y los comandos siguen en los módulos JS puros (`highlight.js`, `codeops.js`), que ganan lenguajes. Solo las hojas `.css` llegan al lienzo.

**Tech Stack:** Rust (`temiktli-shell`, `temiktli-core`), JavaScript sin dependencias (webview), pruebas con `cargo test` y `node`, e2e con Playwright sobre CDP.

**Spec:** `docs/superpowers/specs/2026-12-07-fase8-otros-tipos-de-archivo-design.md`. Sus «Suposiciones del autor» 1 a 20 son parte de este plan: cada tarea cita las suyas.

## Global Constraints

- Solo la rama `fusion`; commits pequeños en español (`shell: …`, `core: …`, `docs: …`); **sin push**. `.agents/` y `skills-lock.json` no se tocan ni se incluyen.
- Todo texto nuevo o cambiado de la interfaz, en los 7 idiomas (`crates/temiktli-shell/locales/{en,es,fr,pt,de,it,pl}.json`), con claves enteras. Claves nuevas: `python handoff/i18n-tools/add_keys.py crates/temiktli-shell/locales <spec.json>`; cambiar el valor de una existente: `set_keys.py` (misma forma; exige que el último tramo de la clave sea único en el archivo: si no lo es, se edita a mano en los siete). El spec JSON se escribe con Write en el scratchpad. Sin nombres de productos de terceros.
- Punto de partida (`02637a1`): `cargo test --workspace` 188 (core) + 143 (shell); `RUSTFLAGS="-D warnings" cargo build` limpio; clippy en la base (core 14, shell 7, 8 en pruebas); cinco pruebas JS; e2e 135/135 sin «diálogos». Sin avisos nuevos. `cargo` necesita `export PATH="$HOME/.cargo/bin:$PATH"`.
- e2e: `NODE_PATH="$(npm root -g)" E2E_ONLY=<nombres> node scripts/e2e/paridad.js target/debug/temiktli-shell.exe > <archivo del scratchpad> 2>&1`, y buscar `✘|comprobaciones`. Usa la copia portable. **Nunca** el escenario «diálogos» sin permiso del usuario; nunca dos e2e a la vez; tras una compilación estricta, `cargo build` normal antes de la e2e.
- Los `.js` de `assets/` se incrustan en un `<script>`: no pueden contener el literal de apertura de comentario HTML ni una etiqueta de cierre de script. La prueba `code_page_embeds_the_highlighter_without_breaking_out_of_its_script` debe seguir contando 6 cierres.
- Tipos (spec, tabla): `.js` `.mjs` → JavaScript; `.json` → JSON; `.xml` `.svg` → XML; `.less` `.scss` → CSS; `.php` `.txt` `.md` → texto plano. Límite de tamaño para abrir un tipo nuevo: 1 MB (`1_000_000` bytes).
- Nombres de lenguaje (los mismos en Rust, `code.html`, `codeops.js` y `popup.html`): `html`, `css`, `js`, `json`, `xml`, `text`.
- Los mensajes del protocolo conservan su nombre (`OpenCss`, `css_open`, `CloseFile`, `SetFileText`): `OpenCss` abre cualquier pestaña de la tabla. Se actualiza su comentario en `protocol.rs`.

## Review Focus

1. **Archivo de la tabla que no está en UTF-8** (un `.txt` en Latin-1): no se abre, se avisa y no queda pestaña. Prueba en la Tarea 3 (e2e).
2. **Archivo de un tipo nuevo de más de 1 MB**: no se abre y se avisa; una hoja `.css` grande se sigue abriendo. Pruebas en la Tarea 3 (`tab_refusal` y e2e).
3. **Nombres raros**: `APP.JS`, `datos.min.json`, `.htaccess`, `README` sin extensión, un archivo dentro de una carpeta llamada `v1.js`, y una pestaña renombrada a una extensión de fuera de la tabla. Prueba en la Tarea 2.
4. **Texto que parece HTML dentro de un `.js` o un `.json`** (una cadena con una etiqueta de cierre de script o con `<div>`): el color no altera el texto, y al escribir no hay sugerencias, cierre de etiquetas ni Emmet. Pruebas en las Tareas 4 (node) y 5 (e2e).
5. **Archivo vacío** (un `.json` recién creado): se abre, se pinta y los comandos no fallan. Prueba en la Tarea 7 (e2e).

Sin prueba automática posible (piden diálogos nativos, que solo maneja el escenario «diálogos»): «Reemplazar en el sitio» sobre un `.js` y renombrar con «actualizar enlaces» con pestañas abiertas. Sus piezas se prueban en Rust (Tareas 8 y 9) y van como comprobación manual del usuario en el cierre.

---

## Estructura de archivos

- **Nuevo** `crates/temiktli-shell/src/filekind.rs`: la tabla de tipos. Sin dependencias de `App`.
- `crates/temiktli-shell/src/main.rs`: pestañas (`TextBuf`), `serve`, búsqueda, renombrado.
- `crates/temiktli-shell/src/site.rs`: `list_site` (campo `tab`), `new_file_target`, `new_file_template`.
- `crates/temiktli-core/src/protocol.rs`: `FileEntry.tab`, `PanelState.active_lang`, comentarios.
- `crates/temiktli-shell/assets/`: `highlight.js` (+ `.test.js`), `codeops.js` (+ `.test.js`), `code.html`, `panel.html`, `popup.html`.
- `scripts/e2e/paridad.js`: escenario nuevo `tipos` (`scenarioTypes(root)`), que crece tarea a tarea.

## El escenario e2e `tipos`

Se crea en la Tarea 3 y cada tarea le añade sus comprobaciones **antes** de implementar. Se registra junto a los demás. Antes de `launch` (abre `normal.html`) escribe en el sitio: `js/app.js` = `// app\nconst saludo = "hola-tipos";\n`; `img/logo.svg` = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><g><circle r="4"/></g></svg>\n`; `notas.txt` = `apuntes\n`; `datos.json` = `{"a": [1, "}"]}\n`; `latin.txt` con los bytes `63 61 66 E9` (Latin-1); `grande.js` con 1 100 000 bytes de `a`. Ayudas: `openTab(rel)` (manda `OpenCss` desde el panel y espera a que la pestaña de ese nombre esté activa) y `hl()` (el HTML de la capa de color, `#hl`).

---

### Task 1: renombrado mecánico de las pestañas de texto

**Files:** Modify `crates/temiktli-shell/src/main.rs` (solo).

**Interfaces:**
- Produces (nombres que usan las demás tareas): `struct TextBuf { rel, abs, text, saved }`; campo `App.text_files: Vec<TextBuf>`; métodos `tab_index`, `open_tab`, `close_tab`, `save_tabs`, `commit_text`, `restore_text`; `Step::Text(TextEdit)` con `struct TextEdit { rel, before, after }`.

- [ ] **Step 1:** renombrar, sin tocar nada más: `CssBuf` → `TextBuf`; `css_files` → `text_files`; `css_index` → `tab_index`; `open_css` → `open_tab`; `close_css` → `close_tab`; `save_css_files` → `save_tabs`; `commit_css` → `commit_text`; `restore_css` → `restore_text`; `Step::Css` → `Step::Text`; `CssEdit` → `TextEdit`. Conservan su nombre lo que es de verdad de hojas (`refresh_canvas_css`, `link_css`, `edit_sheet`, `set_file_decl`, `add_css_rule`…), los mensajes del protocolo y las claves de texto. Los comentarios que dicen «hoja» donde ya es «pestaña» se corrigen.
- [ ] **Step 2:** `cargo test --workspace` → 188 + 143, sin cambios; `git diff --stat` solo muestra `main.rs`; `RUSTFLAGS="-D warnings" cargo build` limpio.
- [ ] **Step 3:** commit `shell: las pestañas de texto dejan de llamarse «css» (sin cambio de comportamiento)`.

### Task 2: `filekind.rs`, la tabla de tipos

**Files:** Create `crates/temiktli-shell/src/filekind.rs`; Modify `main.rs` (`mod filekind;`).

**Interfaces:**
- Produces:
  - `pub enum Lang { Html, Css, Js, Json, Xml, Text }` (`Clone, Copy, Debug, PartialEq, Eq`) con `pub fn code(self) -> &'static str` (`"html"`, `"css"`, `"js"`, `"json"`, `"xml"`, `"text"`).
  - `pub enum Class { Page, Sheet, Text }`; `pub struct FileKind { pub lang: Lang, pub class: Class }`.
  - `pub fn of(rel: &str) -> Option<FileKind>`: por la extensión del **nombre** del archivo, sin distinguir mayúsculas; `None` si no hay extensión, si el nombre empieza por punto o si no está en la tabla.
  - `pub fn tab_lang(rel: &str) -> Lang`: el de `of`, o `Lang::Text` si no está en la tabla (suposición 17).
  - `pub fn is_sheet(rel) -> bool` (`Class::Sheet`); `pub fn opens_in_tab(rel) -> bool` (`Sheet` o `Text`); `pub fn searchable(rel) -> bool` (está en la tabla); `pub fn creatable(rel) -> bool` (está en la tabla y no es `dwt`); `pub fn size_capped(rel) -> bool` (`Class::Text`).
  - `pub const MAX_TAB_BYTES: u64 = 1_000_000;`
  - `pub fn creatable_list() -> String`: las extensiones creables en el orden de la tabla, `".html, .htm, .css, .less, .scss, .js, .mjs, .json, .xml, .svg, .php, .txt, .md"`.
- La tabla, en este orden: `html htm dwt` → `Html`/`Page`; `css` → `Css`/`Sheet`; `less scss` → `Css`/`Text`; `js mjs` → `Js`/`Text`; `json` → `Json`/`Text`; `xml svg` → `Xml`/`Text`; `php txt md` → `Text`/`Text`.

- [ ] **Step 1: pruebas que fallan** (en `filekind.rs`):
  - `the_table_names_each_type`: cada extensión de arriba da su `Lang` y su `Class`; `of("img/logo.svg")` es `Xml`/`Text`; `of("Templates/base.dwt")` es `Html`/`Page`.
  - `odd_names` (Review Focus 3): `of("APP.JS")` y `of("datos.min.json")` existen; `of(".htaccess")`, `of("README")`, `of("v1.js/README")`, `of("")` y `of("foto.png")` son `None`; `of("v1.js/app.mjs")` es `Js`.
  - `the_lists_never_drift`: para cada extensión de la tabla, `searchable` es cierto, `creatable` es `ext != "dwt"`, `opens_in_tab` es `class != Page`, `is_sheet` es `ext == "css"`, `size_capped` es `class == Text`, y `site::is_page("x." + ext) == (class == Page)`.
  - `a_tab_outside_the_table_is_plain_text`: `tab_lang("datos.bin") == Lang::Text`; `tab_lang("a.scss") == Lang::Css`.
  - `creatable_list()` es exactamente la cadena de arriba.
- [ ] **Step 2:** `cargo test -p temiktli-shell filekind` → no compila. **Step 3:** implementar con una sola tabla `const` de la que salen todas las funciones. **Step 4:** pasa.
- [ ] **Step 5:** commit `shell: tabla de tipos de archivo (filekind)`.

### Task 3: las pestañas aceptan los tipos de la tabla y solo las hojas llegan al lienzo

**Files:** Modify `main.rs`, `crates/temiktli-core/src/protocol.rs` (comentarios de `OpenCss`, `CloseFile`, `SetFileText`, `NewFile`), los 7 locales, `scripts/e2e/paridad.js`.

**Interfaces:**
- Consumes: `filekind::{of, tab_lang, is_sheet, opens_in_tab, size_capped, MAX_TAB_BYTES}`, `TextBuf`.
- Produces: en `main.rs`, `fn tab_refusal(rel: &str, size: u64) -> Option<&'static str>` (la clave del aviso: `"status.tab_unsupported"` si `of(rel)` es `None`; `"status.tab_too_big"` si `size_capped(rel)` y `size > MAX_TAB_BYTES`; si no, `None`) y `fn sheet_overrides(tabs: &[TextBuf]) -> HashMap<String, String>` (solo las pestañas `is_sheet`, con clave `site::rel_key`). Claves `status.tab_unsupported` (sustituye a `status.css_only`, que se borra de los siete) y `status.tab_too_big`, ambas con `{path}`.

- [ ] **Step 1: pruebas de Rust que fallan** (`main.rs`):
  - `a_tab_is_refused_by_type_or_size`: `tab_refusal("media/intro.mp4", 10)` = `Some("status.tab_unsupported")`; `tab_refusal("grande.js", 1_000_001)` = `Some("status.tab_too_big")`; `tab_refusal("grande.js", 1_000_000)`, `tab_refusal("css/enorme.css", 5_000_000)` y `tab_refusal("otra.html", 5_000_000)` = `None`.
  - `only_sheets_reach_the_canvas`: con pestañas `css/main.css`, `img/logo.svg`, `js/app.js` y `otra.html`, `sheet_overrides` tiene una sola entrada, la de `css/main.css`.
  - `an_open_svg_tab_is_served_from_disk_as_an_image`: sitio temporal con `img/logo.svg` en disco; `Shared` con esa raíz y `overrides = sheet_overrides(…)` de una pestaña `img/logo.svg` con otro texto y una `index.css` con `p{}`; `serve` de `/img/logo.svg` devuelve los bytes del disco y un tipo que empieza por `image/svg`; `serve` de `/index.css` devuelve `p{}`.
- [ ] **Step 2: e2e que falla.** Escenario `tipos` (ver arriba), con:
  - `openTab('js/app.js')`: hay una pestaña `app.js` activa y el código empieza por `// app`.
  - `OpenCss` de `media/intro.mp4`: no aparece pestaña y la barra de estado dice «tipo de archivo no compatible».
  - `OpenCss` de `latin.txt`: sin pestaña, estado «no está en UTF-8» (Review Focus 1). `OpenCss` de `grande.js`: sin pestaña, estado «más de 1 MB» (Review Focus 2).
  - Lienzo: `InsertImage` de `img/logo.svg`; `openTab('img/logo.svg')`; escribir `<!-- x -->` al final; en el lienzo, `fetch('img/logo.svg')` da un `content-type` que empieza por `image/svg` y un texto sin `<!-- x -->`.
  - Hojas, sin regresión: `openTab('css/main.css')`, sustituir el texto por `.titulo { color: rgb(1, 2, 3); }` → el `h1` del lienzo pasa a `rgb(1, 2, 3)` sin guardar.
  - Guardar: en `app.js`, escribir una línea y guardar → `js/app.js` tiene la línea y existe `js/app.js.bak` con el contenido de antes.
- [ ] **Step 3:** `cargo test` y `E2E_ONLY=tipos` → fallan.
- [ ] **Step 4: implementar.** `load_buffer`: mide el archivo y usa `tab_refusal` (`t!(clave, path = rel)`) en vez de mirar `.css`. `sync_overrides` usa `sheet_overrides`. `push_code`: el lenguaje es `filekind::tab_lang(&buf.rel).code()` (el documento, `"html"`). `set_file_text`, `commit_text` y `restore_text` llaman a `refresh_canvas_css` solo si `filekind::is_sheet(rel)` (suposición 16). `go_to`: su primer camino pasa de «acaba en `.css`» a `filekind::opens_in_tab(rel)`.
- [ ] **Step 5: textos** en los 7 idiomas (es: «⚠ Temiktli no abre «{path}» en una pestaña: tipo de archivo no compatible», «⚠ «{path}» pesa más de 1 MB y no se abre en una pestaña»; en: “⚠ Temiktli can't open “{path}” in a tab: unsupported file type”, “⚠ “{path}” is larger than 1 MB and can't be opened in a tab”).
- [ ] **Step 6:** `cargo test --workspace`, compilación estricta, `cargo build`, `E2E_ONLY=tipos,página,código` → verde.
- [ ] **Step 7:** commit `shell: las pestañas aceptan los tipos de la tabla y solo las hojas llegan al lienzo`.

### Task 4: color por lenguaje

**Files:** Modify `assets/highlight.js`, `assets/highlight.test.js`, `assets/code.html`, `scripts/e2e/paridad.js`.

**Interfaces:**
- Consumes: el lenguaje que llega en `window.__code.set(text, force, kind)`.
- Produces: `highlightJs(src) -> html` y `highlightPlain(src) -> html` (el texto escapado, sin ninguna etiqueta), en `window` y en `module.exports` junto a los actuales.

- [ ] **Step 1: pruebas que fallan** (`highlight.test.js`), con el `textOf` que ya existe:
  - Invariante: `textOf(highlightJs(s)) === s` y `textOf(highlightPlain(s)) === s` para cada muestra de la lista `samples` y además para una cadena con una etiqueta de cierre de script, `'const a = "<div>"; // <b>'`, `'{"a": [1, "}"]}'` y `'`sin cerrar'` (Review Focus 4). La cadena con el cierre de script se escribe partida en la prueba.
  - JS: `highlightJs('const a = "x"; // nota')` contiene `class="c-kw">const`, `class="c-str">"x"` y `class="c-comment">// nota`.
  - JSON: `highlightJs('{"a": true, "n": 1.5}')` contiene `class="c-str">"a"`, `class="c-kw">true` y `class="c-num">1.5`.
  - Texto plano: `highlightPlain('<b> & "x"')` === `'&lt;b&gt; &amp; "x"'`.
  - e2e (`tipos`): en `app.js`, `hl()` contiene `c-comment` y `c-kw`; en `datos.json`, `c-str` y `c-num`; en `notas.txt`, ningún `class="c-`; en `logo.svg`, `c-tag`.
- [ ] **Step 2:** fallan. **Step 3:** implementar. En `code.html`, `paint()` elige por `mode`: `html` y `xml` → `highlightHtml`; `css` → `highlightCss`; `js` y `json` → `highlightJs`; cualquier otro → `highlightPlain`. El comentario de `mode` lista los seis valores. **Step 4:** pasan (`node …/highlight.test.js`, `cargo test -p temiktli-shell code_page`, `E2E_ONLY=tipos`).
- [ ] **Step 5:** commit `shell: color de JavaScript, JSON y texto plano en la vista de código`.

### Task 5: comandos y menú por lenguaje

**Files:** Modify `assets/codeops.js`, `assets/codeops.test.js`, `assets/code.html`, `assets/popup.html`, `main.rs`, `crates/temiktli-core/src/protocol.rs`, los 7 locales, `scripts/e2e/paridad.js`.

**Interfaces:**
- Consumes: `mode` (seis valores).
- Produces: `toggleComment` y `balance` aceptan `base` ∈ `html | xml | css | js | json | text`; `toggleComment` puede devolver `{ error: 'unsupported' }`; aviso `comment_unsupported` → clave `status.comment_unsupported`; `PanelState.active_lang: String` (el lenguaje de la pestaña activa; `"html"` para el documento).

- [ ] **Step 1: pruebas de node que fallan** (`codeops.test.js`; suposiciones 4 a 8):
  - JS: `toggleComment('let a = 1;\nlet b = 2;', 0, 21, 'js')` → `'// let a = 1;\n// let b = 2;'`, y de vuelta al original. Con el cursor en una línea en blanco → `null`.
  - Sin comentarios: `toggleComment('{"a": 1}', 2, 2, 'json')`, `toggleComment('hola', 1, 1, 'text')` y `toggleComment('<?php echo 1; ?>', 3, 3, 'text')` → `{ error: 'unsupported' }` (un PHP nunca recibe un comentario de HTML).
  - XML: en `'<svg>\n  <path d="M0 0"/>\n</svg>'`, cursor en `path`, base `'xml'` → la línea queda `  <!-- <path d="M0 0"/> -->`. En `'<svg>\n<style>\n.a { fill: red; }\n</style>\n</svg>'`, cursor en `.a` → `/* .a { fill: red; } */`.
  - `balance` en `'js'`: `'function f(a) { return [a, "]"]; } // }'`, cursor en la `a` del array → `'a, "]"'`. En `'json'`: `'{"a": [1, "}"], "b": 2}'`, cursor en `1` → `'1, "}"'` → `'[1, "}"]'` → lo de dentro de las llaves.
  - `balance` en `'text'`: `'(a "b) c" d)'`, cursor en `a` → `'a "b'` (las comillas no esconden nada); `'<script>f(a)</script> (b)'`, cursor en `b` → `'b'`.
  - `languageAt('{}', 1, 'json')` = `'json'`; `languageAt('x', 0, 'text')` = `'text'`; `languageAt('a', 0, 'js')` = `'js'`.
  - Etiquetas en XML: en `'<svg><g><path d="M0 0"/></g></svg>'`, `selectParent` con el cursor en `path` → `'<path d="M0 0"/>'`, y otra vez → `'<g><path d="M0 0"/></g>'`; `matchingTag` en `g` empareja. Límite aceptado (suposición 4): `matchingTag('<link>x</link>', 1)` = `null`.
- [ ] **Step 2: pruebas de Rust y e2e que fallan.** `main.rs`: en `a_notice_from_the_code_view_names_its_status_text`, `code_notice_key("comment_unsupported")` = `Some("status.comment_unsupported")` y `"unsupported"` entra en la lista de errores que `CODEOPS_JS` debe contener; prueba nueva `the_code_menu_knows_the_language_of_the_active_tab`: `POPUP_HTML_SRC` contiene `state.active_lang` y ya no contiene `/\.css$/i.test(state.active_file`. e2e (`tipos`):
  - `app.js`: Ctrl+/ en la primera línea de código la deja con `// ` delante; Ctrl+Z la devuelve. Escribir `<p>` al final no añade `</p>`, y escribir `<d` deja `#ac` oculto (Review Focus 4).
  - `datos.json`: Ctrl+/ no cambia el texto y el estado dice «no tiene comentarios»; cursor en `1` + Ctrl+M selecciona `1, "}"`.
  - `notas.txt`: Ctrl+/ no cambia el texto, mismo aviso.
  - `logo.svg`: cursor en `circle` + Alt+↑ selecciona `<circle r="4"/>`; con el cursor en la `g` de `<g>`, `#mkc mark.pair` son dos; escribir `<a>` no añade `</a>`.
  - Menú Edición → Código: con `app.js` activa, `#c-parent` y `#c-child` desactivados y `#c-comment` activo; con `logo.svg` activa, activados.
- [ ] **Step 3:** fallan.
- [ ] **Step 4: `codeops.js`.** Lenguajes con etiquetas: `html` y `xml` (el camino de hoy, con `scan`). `toggleComment`: `css` como hoy; `js` → `toggleSlashes` (en blanco, `null`); cualquier otro que no tenga etiquetas → `{ error: 'unsupported' }`. `balance`: `css` como hoy; `js` y `json` → `walkCode` sobre todo el texto en modo JS; con etiquetas, como hoy; cualquier otro → todos los caracteres cuentan y no se llama a `scan`. `languageAt` devuelve `base` cuando no tiene etiquetas. Un `base` desconocido se trata como `text`, nunca como HTML.
- [ ] **Step 5: `code.html`.** Una función `tagged()` (`mode === 'html' || mode === 'xml'`) sustituye a `mode === 'html'` en `runCommand` (`parent`, `child`) y en `updatePair`. `updatePopup` empieza cerrando la lista y saliendo si `mode` no es `html` ni `css`. `autoClose`, `canExpand` y `pairQuote` siguen exigiendo `html` (suposición 10): no se tocan.
- [ ] **Step 6: Rust y menú.** `code_notice_key` gana `"comment_unsupported"`. `PanelState.active_lang` (con su comentario) lo rellena `state()`: `"html"` sin pestaña activa; si no, `filekind::tab_lang(rel).code()`. `popup.html`: `#c-parent` y `#c-child` se desactivan si `state.active_lang` no es `html` ni `xml`.
- [ ] **Step 7: texto** `status.comment_unsupported` en los 7 idiomas (es: «⚠ Este tipo de archivo no tiene comentarios»; en: “⚠ This kind of file has no comments”).
- [ ] **Step 8:** `node …/codeops.test.js`, `cargo test --workspace`, compilación estricta, `cargo build`, `E2E_ONLY=tipos,código` → verde.
- [ ] **Step 9:** commit `shell: los comandos de código y su menú siguen el lenguaje de la pestaña`.

### Task 6: el panel Archivos abre los tipos de la tabla

**Files:** Modify `crates/temiktli-core/src/protocol.rs`, `crates/temiktli-shell/src/site.rs`, `assets/panel.html`, `main.rs` (prueba), los 7 locales, `scripts/e2e/paridad.js`.

**Interfaces:**
- Consumes: `filekind::opens_in_tab`.
- Produces: `FileEntry.tab: bool` (`#[serde(default)]`; «se abre como pestaña de la vista de código»), que rellena `site::list_site`; en `panel.html`, `#ctx-open`; claves `panel.files.open_code` y `panel.files.open_code_title`.

- [ ] **Step 1: pruebas que fallan.** `site.rs`, `the_listing_says_which_files_open_in_a_tab`: en un sitio con `index.html`, `css/main.css`, `js/app.js`, `img/a.png`, `img/logo.svg` y `media/v.mp4`, `tab` es cierto solo en `css/main.css`, `js/app.js` e `img/logo.svg`, y falso en las carpetas. `main.rs`: `PANEL_HTML_SRC` contiene `id="ctx-open"` y `f.tab`. e2e (`tipos`):
  - La fila de `js/app.js` no está desactivada y su `title` es su ruta; un clic en ella activa la pestaña `app.js`. La de `media/intro.mp4` sigue desactivada.
  - Un clic en la fila de `img/logo.svg` sigue insertando la imagen (el documento gana `src="img/logo.svg"`) y no abre pestaña.
  - Menú contextual de `img/logo.svg`: `#ctx-open` visible; al pulsarlo, pestaña `logo.svg` activa. En el menú de `img/a.png`, `#ctx-open` oculto.
- [ ] **Step 2:** fallan. **Step 3:** implementar. En la fila: activa si es página, imagen o `f.tab`; el clic manda, por este orden, `OpenPath` (página), `InsertImage` (imagen) u `OpenCss` (`f.tab`); el `title` de «no compatible» solo si no es ninguna de las tres. `#ctx-open` va primero en el menú, visible cuando `f.tab`, y manda `OpenCss` (suposición 3; se ofrece en toda fila que se abre en pestaña, no solo en `.svg`). El botón «Vincular» sigue solo en `.css`.
- [ ] **Step 4: textos** (es: «Abrir en el código», «Abre el archivo como texto en una pestaña de la vista de código»; en: “Open in code”, “Opens the file as text in a tab of the code view”).
- [ ] **Step 5:** `cargo test --workspace`, `cargo build`, `E2E_ONLY=tipos,página` → verde.
- [ ] **Step 6:** commit `shell: Archivos abre en pestaña los tipos de la tabla`.

### Task 7: crear archivos de los tipos de la tabla

**Files:** Modify `site.rs`, `main.rs` (`new_file`), los 7 locales, `scripts/e2e/paridad.js`.

**Interfaces:**
- Consumes: `filekind::{creatable, creatable_list, opens_in_tab}`.
- Produces: clave `site.new_file_types` con `{list}` (sustituye a `site.only_css_html`, que se borra); `NEW_FILE_EXTS` desaparece.

- [ ] **Step 1: pruebas que fallan** (`site.rs`; suposición 11):
  - `new_file_target` acepta `js/nuevo.js`, `a.mjs`, `a.json`, `a.xml`, `a.svg`, `a.txt`, `a.md`, `a.php`, `a.less`, `a.scss` (y sigue aceptando `.css`, `.html`, `.htm`); rechaza `a.zip`, `a.dwt` y `a.png` con un error que contiene `.json` y `.scss` (la lista).
  - `new_file_template`: `"a.js"`, `"a.json"`, `"notas.txt"`, `"a.md"`, `"a.php"`, `"a.xml"`, `"a.less"` y `"a.scss"` → `""`; `"img/logo.svg"` → `"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 100 100\">\n</svg>\n"`; `"css/tema.css"` y `"pagina.html"`, como hoy.
  - e2e (`tipos`): `NewFile` de `config.json` → el archivo existe con 0 bytes, la pestaña `config.json` está activa y el código está vacío; con el foco en él, Ctrl+M, Ctrl+D y Ctrl+/ no dejan errores en la consola de la vista de código (Review Focus 5). `NewFile` de `img/nuevo.svg` → pestaña activa con el elemento raíz. `NewFile` de `a.zip` → estado con la lista de tipos y ningún archivo.
- [ ] **Step 2:** fallan. **Step 3:** implementar: `new_file_target` usa `creatable` y `t!("site.new_file_types", list = filekind::creatable_list())`; `new_file_template` da el esqueleto de página solo a las páginas; `new_file` abre con `open_tab` si `opens_in_tab(rel)` y con `open_path` si no.
- [ ] **Step 4: textos.** `site.new_file_types` (es: «Solo se pueden crear archivos de estos tipos: {list}»; en: “Only files of these types can be created: {list}”). `panel.files.new_title` cambia con `set_keys.py` (es: «Ruta relativa a la carpeta del documento. Una carpeta: «img/» o «assets/fuentes» (sin extensión). Un archivo: con su extensión (.html, .css, .js, .json, .svg…)»).
- [ ] **Step 5:** `cargo test --workspace`, `cargo build`, `E2E_ONLY=tipos` → verde.
- [ ] **Step 6:** commit `shell: Archivos crea los tipos de la tabla`.

### Task 8: Buscar y Reemplazar en el sitio

**Files:** Modify `main.rs`, los 7 locales, `scripts/e2e/paridad.js`.

**Interfaces:**
- Consumes: `filekind::{searchable, of, Class}`, `FileEntry`.
- Produces: `fn search_order<'a>(files: &'a [FileEntry], doc_rel: &str) -> Vec<&'a FileEntry>`: los archivos (no carpetas) `searchable` que no son el documento (`site::rel_key`), primero las páginas y las hojas en el orden del árbol y después los demás, también en su orden.

- [ ] **Step 1: pruebas que fallan** (suposiciones 14 y 15). `main.rs`, `the_site_search_reads_pages_and_sheets_first`: con las entradas, en este orden, `a.js`, `css` (carpeta), `css/main.css`, `datos.json`, `index.html`, `logo.png`, `normal.html` y el documento `index.html`, `search_order` da `css/main.css`, `normal.html`, `a.js`, `datos.json`; con el documento escrito `INDEX.HTML`, lo mismo. e2e (`tipos`): Buscar en el sitio `hola-tipos` → un resultado, en `js/app.js`; al pulsarlo, la pestaña `app.js` queda activa con `hola-tipos` seleccionado. El campo de búsqueda ya no dice `.html y .css`.
- [ ] **Step 2:** fallan. **Step 3:** implementar: `search_site` recorre `search_order` con los mismos límites (1 MB por archivo del disco, 8 MB en total); `replace_in_site` filtra con `filekind::searchable` en vez de `.css` o página.
- [ ] **Step 4: texto** `menu.search.placeholder` (es: «Texto a buscar en los archivos del sitio»; en: “Text to find in the site's files”). `placeholder` no es único en los locales: se cambia a mano en los siete, en el grupo `menu.search`.
- [ ] **Step 5:** `cargo test --workspace`, `cargo build`, `E2E_ONLY=tipos,página` → verde.
- [ ] **Step 6:** commit `shell: Buscar y Reemplazar en el sitio incluyen los tipos de la tabla`.

### Task 9: renombrar reajusta cada pestaña según lo que es

**Files:** Modify `main.rs`, los 7 locales.

**Interfaces:**
- Consumes: `relink::{kind_of, retarget}`, `TextBuf`.
- Produces: `fn retarget_tab(text: &str, old_rel: &str, new_rel: &str, from: &str, to: &str, is_dir: bool) -> Option<(String, usize)>`: `None` si `relink::kind_of(new_rel)` no reconoce el archivo o si no cambió ningún enlace; si no, el texto nuevo y cuántos enlaces cambió.

- [ ] **Step 1: pruebas que fallan** (suposición 18; `main.rs`), renombrando `img/a.png` a `img/b.png`:
  - `a_renamed_file_is_followed_by_sheets_and_pages_only`: una pestaña `css/main.css` con `a { background: url(../img/a.png) }` → `url(../img/b.png)`, 1 enlace; una pestaña `otra.html` con `<img src="img/a.png">` → `src="img/b.png"`, 1 enlace (hoy no cambiaba); una pestaña `js/app.js` con `const u = "url(img/a.png)";` → `None`; una pestaña `img/logo.svg` con `<image href="a.png"/>` → `None`; una hoja sin enlaces al archivo → `None`.
  - Los textos de «hojas abiertas» pasan a «archivos abiertos»: en `replace_text_warns_about_unsaved_sheets`, `"2 open files"` y `"1 open file with"`; en `delete_summary_warns_about_unchecked_files_and_unsaved_sheets`, `"1 open file"`.
- [ ] **Step 2:** fallan. **Step 3:** implementar: el bucle de `rename_path` que reajusta `text_files` usa `retarget_tab`. `units.sheet_one` y `units.sheet_other` cambian con `set_keys.py` (es: «{n} archivo abierto», «{n} archivos abiertos»; en: “{n} open file”, “{n} open files”); comprobar en los siete que la frase de `dialog.delete_dirty_*` y `dialog.replace_dirty_*` sigue concordando. **Step 4:** pasan; `cargo test --workspace` verde.
- [ ] **Step 5:** commit `shell: renombrar reajusta cada pestaña según su tipo`.

---

## Cierre de la fase

- [ ] Comprobar leyendo que `check_links`, `list_assets` y `update_template_pages` siguen filtrando bien con los tipos nuevos en `text_files` (la spec lo pide); si alguno no, prueba y arreglo.
- [ ] `docs/fusion-paridad.md`: §1.1 «Editar otros tipos» pasa a «✅ Hecho en la Fase 8» con una línea de cómo quedó (tipos, color aproximado, límite de 1 MB, solo del sitio); §1.2 «Nuevo archivo / carpeta», §1.5 «Resaltado de sintaxis» y §1.6 «Buscar en los archivos del sitio» reflejan los tipos nuevos; §3.4 lo recoge. `README.md`: los tipos que se abren en pestañas. `scripts/e2e/README.md`: escenario `tipos`. Commit `docs: …`.
- [ ] `RUSTFLAGS="-D warnings" cargo build`, `cargo test --workspace`, clippy contra la base, las cinco pruebas JS, sintaxis de los scripts incrustados (cada bloque de script de los `.html` ya compuestos por `node --check`), `cargo build` y e2e completa sin «diálogos».
- [ ] Revisión final de la rama de la fase (`732e061..HEAD`) con un revisor independiente, solo lectura, sin lanzar la aplicación, la e2e, `cargo` ni pruebas pesadas mientras corre una e2e; una pasada de arreglos, cada uno de rojo a verde.
- [ ] Resumir al usuario: qué entrega la fase, verificación, decisiones tomadas con su coste, menores aplazados y la comprobación manual que se le pide: abrir y editar un `.js` y un `.svg` de un sitio suyo; «Reemplazar en el sitio» con un `.js`; y renombrar un archivo enlazado con una pestaña `.css` y otra `.js` abiertas, eligiendo «actualizar enlaces». **Esperar confirmación** antes de la fase siguiente.
