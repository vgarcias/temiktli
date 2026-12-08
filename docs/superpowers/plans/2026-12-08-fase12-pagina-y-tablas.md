# Fase 12 — Página y tablas: plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Vista previa en el navegador (F12), Propiedades de página, tablas desde y hacia CSV y
Externalizar JavaScript, como en Zahualli.

**Architecture:** La lógica pura va al core (`csv.rs` nuevo, `css.rs`, `source.rs`, `dom.rs`) con
pruebas unitarias; el shell solo cablea mensajes, diálogos y estado. El menú (`popup.html`) añade
cuatro órdenes y un formulario; las vistas capturan F12.

**Tech Stack:** Rust (core + shell con wry/rfd), JS en `assets/*.html`, e2e con Playwright
(`scripts/e2e/paridad.js`).

**Spec:** `docs/superpowers/specs/2026-12-08-fase12-pagina-y-tablas-design.md`

## Global Constraints

- Sin dependencias nuevas de crates.
- Textos nuevos en los siete idiomas con `python handoff/i18n-tools/add_keys.py crates/temiktli-shell/locales <spec.json>`; sin nombres de productos de terceros.
- Lo que pasa por un diálogo nativo no entra en la e2e (el escenario «diálogos» no se ejecuta): su lógica va a funciones puras con pruebas de Rust.
- Commits pequeños en español (`core: …`, `shell: …`, `docs: …`), en `main`, sin subir.
- Verificación de cada tarea: `cargo test --workspace`; antes de la e2e, `cargo build`.

## Review Focus

1. Un CSV exportado por una hoja de cálculo en español: BOM, `;` como separador, un campo entre comillas con `;` y un salto de línea dentro → una sola celda con ese texto (Tarea 1: `a_spanish_spreadsheet_export_keeps_its_cells`).
2. Abrir Propiedades y aplicar sin cambiar nada → ni la hoja ni la página quedan con cambios (Tarea 5: e2e «aplicar sin cambios no toca nada»).
3. Una página que enlaza primero una hoja externa (`https://…/bootstrap.css`) y después `css/main.css` → las reglas van a `css/main.css` (Tarea 5: `page_style_target_skips_external_sheets`).
4. Externalizar un `<script type="module">` con `\r\n` y comillas → el `type` se conserva, el texto llega entero a la pestaña y la página queda con `src` y sin texto (Tarea 6: `externalizing_keeps_the_other_attributes`).
5. Exportar una tabla con `<th>`, comas, comillas y una tabla anidada en una celda → una fila por `<tr>` propio, campos citados, sin las filas de la anidada (Tarea 1: `rows_of_a_table_skip_nested_tables`).

---

### Task 1: CSV y filas de tabla en el core

**Files:**
- Create: `crates/temiktli-core/src/csv.rs`
- Modify: `crates/temiktli-core/src/lib.rs` (exportar), `crates/temiktli-core/src/dom.rs` (texto profundo y antepasado)

**Interfaces:**
- Produces:
  - `pub const MAX_CSV_BYTES: u64 = 1_048_576;`
  - `pub fn decode_csv(bytes: &[u8]) -> Option<String>` — quita el BOM; `None` si no es UTF-8.
  - `pub fn detect_separator(text: &str, tsv_name: bool) -> char` — `'\t'` si `tsv_name` o la primera línea tiene tabuladores; si no, `';'` si la primera línea tiene (fuera de comillas) más `;` que `,`; si no, `','`.
  - `pub fn parse_delimited(text: &str, sep: char) -> Vec<Vec<String>>` — RFC 4180, `\r\n` o `\n`, sin las líneas vacías del final.
  - `pub fn table_html(rows: &[Vec<String>]) -> Option<String>` — `None` sin filas; primera fila en `<thead><tr><th>`, el resto en `<tbody><tr><td>`; filas cortas rellenadas hasta la más larga; texto escapado.
  - `pub fn to_csv(rows: &[Vec<String>]) -> String` — `,`, `\r\n` tras cada fila, comillas si el campo tiene `,` `"` `\r` `\n` o espacios en los bordes; sin BOM (lo pone quien escribe).
  - `Document::text_content(&self, id) -> String` — el texto de todos sus descendientes, con los espacios colapsados y recortado.
  - `Document::closest(&self, id, tag: &str) -> Option<NodeId>` — el propio elemento o su antepasado más cercano con esa etiqueta.
  - `Document::table_rows(&self, table: NodeId) -> Vec<Vec<String>>` — una fila por cada `<tr>` cuya tabla más cercana es `table`, en orden del documento; una columna por `th`/`td` hijo.

- [ ] **Step 1: pruebas que fallan** en `csv.rs` (`#[cfg(test)]`):
  - `decode_csv_drops_the_bom`: `decode_csv(b"\xEF\xBB\xBFa,b")` → `Some("a,b")`; `decode_csv(&[0xff, 0xfe])` → `None`.
  - `separator_follows_the_first_line`: `"a;b;c\n1,5;2"` → `';'`; `"a,b\n"` → `','`; `"a\tb"` → `'\t'`; `("a,b", true)` → `'\t'`; `"\"x;y\",b"` → `','` (el `;` entre comillas no cuenta).
  - `a_spanish_spreadsheet_export_keeps_its_cells`: `decode_csv` + `parse_delimited` de `"\u{feff}Nombre;Nota\r\n\"Pérez; Ana\";\"línea1\r\nlínea2\"\r\n\r\n"` con `';'` → `[["Nombre","Nota"],["Pérez; Ana","línea1\r\nlínea2"]]`.
  - `doubled_quotes_are_one_quote`: `"\"di \"\"hola\"\"\",2"` → `[["di \"hola\"","2"]]`.
  - `table_html_has_a_header_and_pads_short_rows`: `[["A","B"],["1"]]` → contiene `<thead><tr><th>A</th><th>B</th></tr></thead>` y `<tbody><tr><td>1</td><td></td></tr></tbody>`; `[["<b>&"]]` → contiene `&lt;b&gt;&amp;`; `[]` → `None`.
  - `to_csv_quotes_only_what_needs_it`: `[["a","b,c"],["di \"x\""," y"]]` → `"a,\"b,c\"\r\n\"di \"\"x\"\"\",\" y\"\r\n"`.
  - En `dom.rs`: `rows_of_a_table_skip_nested_tables`: documento `<table><thead><tr><th>A</th><th>B, C</th></tr></thead><tbody><tr><td>x <b>y</b></td><td><table><tr><td>in</td></tr></table></td></tr></tbody></table>` → `table_rows` = `[["A","B, C"],["x y","in"]]` (la anidada da su texto a la celda, no filas); `closest(<b>, "table")` = la tabla de fuera.
- [ ] **Step 2:** `cargo test -p temiktli-core csv` y `… rows_of_a_table` → FAIL (no existen).
- [ ] **Step 3:** implementar las funciones de Interfaces.
- [ ] **Step 4:** `cargo test --workspace` → todo verde.
- [ ] **Step 5:** commit `core: leer y escribir CSV y sacar las filas de una tabla`.

### Task 2: pegar un fragmento en `(padre, posición)`

**Files:** Modify `crates/temiktli-core/src/source.rs`

**Interfaces:**
- Produces: `pub fn with_inserted(&self, html: &str, parent: NodeId, index: usize, fragment: &str, elements: usize) -> Result<(String, Vec<usize>), String>` — inserta `fragment` antes del primer hijo *elemento* de `parent` en posición `>= index` (o al final de su interior si no hay); comprueba como `with_pasted` (`check_fragment`, el padre sigue en su sitio con su etiqueta, el total de elementos sube exactamente `elements`); devuelve el texto nuevo y la clave estructural (`structural_key`) del primer elemento insertado.

- [ ] **Step 1: pruebas que fallan:**
  - `with_inserted_goes_inside_the_parent_at_its_position`: `<body><div id=a><p>1</p><p>2</p></div></body>`; `parent` = el div, `index` = posición del segundo `<p>` según `parent_and_index` → el texto tiene `<p>1</p><table><tr><td>x</td></tr></table><p>2</p>` (con `<table><tbody>…` según se escriba el fragmento) y la clave devuelta, en `Document::parse` del resultado, apunta a un `table`.
  - `with_inserted_at_the_end_when_index_is_past_the_last_child`: `index = child_count(div)` → la tabla queda tras `<p>2</p>` dentro del div.
  - `with_inserted_rejects_what_the_parser_moves`: fragmento `<tr><td>x</td></tr>` en un `<div>` → `Err`.
- [ ] **Step 2:** `cargo test -p temiktli-core with_inserted` → FAIL.
- [ ] **Step 3:** implementar.
- [ ] **Step 4:** `cargo test --workspace` → verde.
- [ ] **Step 5:** commit `core: pegar un fragmento dentro de un elemento, en una posición`.

### Task 3: Tabla desde CSV y Exportar tabla a CSV

**Files:** Modify `crates/temiktli-core/src/protocol.rs`, `crates/temiktli-shell/src/main.rs`, `crates/temiktli-shell/assets/popup.html`, locales (7), `scripts/e2e/paridad.js`

**Interfaces:**
- Consumes: Task 1 (`decode_csv`, `detect_separator`, `parse_delimited`, `table_html`, `to_csv`, `closest`, `table_rows`, `MAX_CSV_BYTES`), Task 2 (`with_inserted`).
- Produces:
  - `FromWebview::InsertCsvTable`, `FromWebview::ExportTableCsv`.
  - `PanelState::can_export_table: bool` (la selección es una tabla o está dentro de una).
  - `fn csv_table_fragment(bytes: &[u8], tsv_name: bool) -> Result<(String, usize), String>` en `main.rs` (pura): tamaño, UTF-8, filas → fragmento y nº de elementos (`fragment_elements`). Errores con claves `status.csv_too_big`, `status.csv_not_utf8`, `status.csv_empty`.

- [ ] **Step 1: prueba que falla** en `main.rs`: `a_csv_becomes_a_table_fragment` — `csv_table_fragment(b"a;b\n1;2", false)` → `Ok` con `<th>a</th>` y `<td>2</td>`; `csv_table_fragment(&[0xff], false)` → `Err` con el texto de `status.csv_not_utf8`; `b""` → `Err` de `status.csv_empty`; más de `MAX_CSV_BYTES` → `Err` de `status.csv_too_big`.
- [ ] **Step 2:** `cargo test -p temiktli-shell a_csv_becomes` → FAIL.
- [ ] **Step 3:** implementar `csv_table_fragment`; `insert_csv_table` (diálogo `pick_file` con filtro `csv`,`tsv`,`txt`; `insertion_point("table", selection)`; `with_inserted`; `ReplaceDocument`; seleccionar la tabla por la clave; aviso `status.csv_inserted` con filas y columnas); `export_table_csv` (`closest(sel,"table")`, diálogo `save_file` con filtro `csv`, nombre `<página>-tabla.csv` y la carpeta de la página; `keep_original` y, si va bien, escribir `"\u{feff}" + to_csv(rows)`; avisos `status.csv_exported`, `status.save_backup_failed`, `status.csv_export_failed`). En el menú: «Tabla desde CSV…» al final del menú de etiquetas (tras una raya) y «Exportar tabla a CSV…» en Edición, desactivada con `!state.can_export_table`. Claves nuevas en los siete idiomas.
- [ ] **Step 4:** `cargo test --workspace` → verde.
- [ ] **Step 5: e2e** — en el escenario `página` (o uno nuevo `tablas`): sin selección, «Exportar tabla a CSV…» está desactivada; seleccionando una celda de una tabla del documento, activada. (No se pulsa: abre un diálogo.)
- [ ] **Step 6:** `cargo build` y e2e de ese escenario → verde. Commit `shell: insertar una tabla desde un CSV y exportar una tabla a CSV`.

### Task 4: estilos de página en el core

**Files:** Modify `crates/temiktli-core/src/css.rs`, `crates/temiktli-core/src/lib.rs`

**Interfaces:**
- Produces:
  - `#[derive(Serialize, Deserialize, Default, Debug, Clone, PartialEq)] pub struct PageStyle { pub font: Option<String>, pub background: Option<String>, pub text: Option<String>, pub link: Option<String> }` — en `PageStyle` de una lectura, `None` = no hay declaración; en un cambio, `None` = no tocar y `Some("")` = quitar.
  - `pub fn page_style(css: &str) -> PageStyle` — de la primera regla `body` y la primera `a` fuera de todo `@…` (selector recortado, sin distinguir mayúsculas): `font-family`, `background-color`, `color` y el `color` de `a`.
  - `pub fn with_page_style(css: &str, change: &PageStyle) -> Option<String>` — aplica solo los `Some`: crea la regla `body`/`a` al final si hace falta (no para quitar), `set_decl` con el valor o `None` si es `""`. `None` si un valor no es válido.

- [ ] **Step 1: pruebas que fallan:**
  - `page_style_reads_only_top_level_body_and_a`: `"@media print{body{color:red}} body.home{color:blue} BODY { color: #333; font-family: Georgia, serif } a{color:#06c}"` → `text = "#333"`, `font = "Georgia, serif"`, `link = "#06c"`, `background = None`.
  - `with_page_style_changes_only_what_is_given`: sobre `"body {\n  color: #333;\n}\n"` con `background = Some("#fff")` → contiene `background-color: #fff` y sigue `color: #333`; con `PageStyle::default()` → igual a la entrada.
  - `with_page_style_adds_missing_rules_and_removes_empty_values`: sobre `""` con `link = Some("#c00")` → hay una regla `a` con `color: #c00`; sobre `"body{color:#333}"` con `text = Some("")` → `body` sin `color`; quitar en una hoja sin `body` no la crea.
- [ ] **Step 2:** `cargo test -p temiktli-core page_style` → FAIL.
- [ ] **Step 3:** implementar.
- [ ] **Step 4:** `cargo test --workspace` → verde.
- [ ] **Step 5:** commit `core: leer y cambiar los estilos de la página (body y a)`.

### Task 5: Propiedades de página

**Files:** Modify `protocol.rs`, `main.rs`, `popup.html`, locales (7), `scripts/e2e/paridad.js`

**Interfaces:**
- Consumes: Task 4 (`PageStyle`, `page_style`, `with_page_style`).
- Produces:
  - `FromWebview::PagePropsRequest`; `FromWebview::SetPageProps { title: Option<String>, style: PageStyle }` (`title: None` = no tocar).
  - Respuesta: `window.__popup.pageProps({ title, style, target })`, `target` = la ruta de la hoja (`css/main.css`) o `"<style>"`.
  - `fn page_style_target(sources: &[StyleSource]) -> Option<&StyleSource>` en `main.rs` (pura): la primera hoja con `file` (las externas ya no tienen `file`: `style_sources` las descarta); si no hay, el primer `<style>`; `None` si no hay ninguna.

- [ ] **Step 1: pruebas que fallan:** `page_style_target_skips_external_sheets` — fuentes `[Inline{style:7}, file "css/main.css"]` → la de `css/main.css`; solo `[Inline{7}, Inline{9}]` → la de 7; `[]` → `None`. Y `style_sources_drop_external_links` si hace falta comprobar que `https://…` no llega como `file` (a través de `relink::resolve`).
- [ ] **Step 2:** `cargo test -p temiktli-shell page_style_target` → FAIL.
- [ ] **Step 3:** implementar: «Propiedades de página…» en Archivo (tras Revertir) abre un formulario en el menú (como `regionForm`): título (texto), fuente (`<input list>` con pilas comunes), fondo/texto/enlaces (selector de color + campo de texto con el valor tal cual, y botón «ninguno»), y «Aplicar». Al abrir manda `PagePropsRequest`; Rust contesta con `pageProps`. «Aplicar» manda solo los campos cambiados. En Rust: título → `SetText` sobre `find_tag("title")` o, si no hay, `site::insert_in_head(html, "<title>…</title>")` + `ReplaceDocument` (texto escapado); estilos → `edit_sheet(target, …, |css| with_page_style(css, &style))` o, sin hoja ni `<style>`, `insert_in_head` de `<style>\n{with_page_style("", &style)}</style>`. Si la hoja no se puede cargar, `load_buffer` deja su aviso y no se escribe nada. Aviso final `status.page_props_applied`. Claves nuevas en los siete idiomas.
- [ ] **Step 4:** `cargo test --workspace` → verde.
- [ ] **Step 5: e2e** (escenario nuevo `propiedades`, sitio con `index.html` que enlaza `https://ejemplo.invalid/x.css` y `css/main.css` con `body { color: #333; }`): el formulario se abre con el título y `#333`; **aplicar sin cambios no toca nada** (ni pestaña sucia ni documento sucio); cambiar título y fondo y aplicar → el `<title>` del código cambia, `css/main.css` queda como pestaña sin guardar con `background-color` y conserva `color: #333`; Ctrl+S escribe los dos.
- [ ] **Step 6:** `cargo build` y e2e `propiedades` → verde. Commit `shell: Propiedades de página (título, fuente y colores)`.

### Task 6: Externalizar JavaScript

**Files:** Modify `crates/temiktli-core/src/source.rs`, `protocol.rs`, `main.rs`, `popup.html`, locales (7), `scripts/e2e/paridad.js`

**Interfaces:**
- Produces:
  - `pub fn with_script_externalized(&self, html: &str, script: NodeId, src: &str) -> Result<String, String>` (core, `source.rs`): vacía el interior del `<script>` y añade `src="…"` (escapado) al final de su etiqueta de inicio; el resto del texto, igual. `Err` si no es un `<script>` sin `src`.
  - `FromWebview::ExternalizeScript`; `PanelState::can_externalize: bool` (la selección es un `<script>` sin `src` y con texto no vacío, mirado en el nodo).
  - `fn load_new_buffer(&mut self, rel: &str, abs: PathBuf, text: String) -> usize` en `main.rs`: abre (o reutiliza) la pestaña `rel` con `text`; si el archivo no existe, `saved = ""` (sucia desde el principio); si existe, `saved` = su contenido y `text` el nuevo.

Nota frente al diseño: el diálogo nativo solo deja elegir carpetas que existen, así que no hace
falta que guardar cree carpetas; la carpeta `js` se propone si existe (el propio diálogo permite
crearla).

- [ ] **Step 1: pruebas que fallan** (core):
  - `externalizing_keeps_the_other_attributes`: `<head><script type="module" defer>\r\nconst a = "x";\r\n</script></head>` → `<script type="module" defer src="js/p.js"></script>`; el resto del texto igual.
  - `externalizing_refuses_a_script_with_src`: `<script src="a.js"></script>` → `Err`.
- [ ] **Step 2:** `cargo test -p temiktli-core externalizing` → FAIL.
- [ ] **Step 3:** implementar: «Externalizar JavaScript…» en Edición, activa con `state.can_externalize`. En Rust: sin carpeta de sitio, aviso `status.externalize_needs_save`; diálogo `save_file` con filtro `js`, carpeta `js/` del sitio si existe (si no, la de la página), nombre `<página>.js`; el destino debe quedar dentro del sitio (`rel_for_new`), si no `status.externalize_outside`; `load_new_buffer` con el texto del script (antes de tocar la página); `src = relink::href_from(&doc_rel, &rel)`; `with_script_externalized` + `ReplaceDocument` (un paso); aviso `status.script_externalized`. Claves en los siete idiomas.
- [ ] **Step 4:** `cargo test --workspace` → verde.
- [ ] **Step 5: e2e** (escenario `propiedades` o uno nuevo): la orden está desactivada sin selección y con un `<script src>` seleccionado; activada con un `<script>` en línea seleccionado (desde el panel o el código). (No se pulsa: abre un diálogo.)
- [ ] **Step 6:** `cargo build` y e2e → verde. Commit `shell: externalizar un script de la página a un .js`.

### Task 7: Vista previa en el navegador

**Files:** Modify `protocol.rs`, `main.rs`, `backups.rs`, `popup.html`, `panel.html`, `code.html`, `toolbar.html`, `editor-inject.js`, locales (7)

**Interfaces:**
- Produces:
  - `FromWebview::PreviewInBrowser`.
  - `pub fn open_in_system(path: &Path) -> std::io::Result<()>` en `backups.rs` (lo que hoy hace `open_folder`, que pasa a llamarla).
  - `fn preview_note(result: std::io::Result<()>) -> String` en `main.rs` (pura): `t("status.preview_opened")` (« · abierta en el navegador») o `t!("status.preview_failed", error = e)` (« · ⚠ no se pudo abrir el navegador ({error})»).

- [ ] **Step 1: prueba que falla:** `the_preview_note_follows_the_save_notice` — `preview_note(Ok(()))` empieza por `" · "`; `preview_note(Err(io::Error::other("x")))` contiene `⚠` y `x`.
- [ ] **Step 2:** `cargo test -p temiktli-shell the_preview_note` → FAIL.
- [ ] **Step 3:** implementar: «Vista previa en el navegador» en Archivo con `<kbd>F12</kbd>`, desactivada en plantillas (`.dwt`). En Rust: `close_menu`; en una plantilla, aviso `status.preview_template`; si `save(false)` devuelve `true`, `self.status.push_str(&preview_note(backups::open_in_system(&path)))`. F12 en las cinco vistas: `keydown` con `preventDefault()` y `send({type:'PreviewInBrowser'})`. Claves en los siete idiomas.
- [ ] **Step 4:** `cargo test --workspace` → verde.
- [ ] **Step 5: e2e** — la orden está en Archivo y desactivada con una plantilla abierta (no se pulsa: abriría el navegador).
- [ ] **Step 6:** `cargo build` y e2e → verde. Commit `shell: vista previa en el navegador (F12)`.

### Task 8: documentos y verificación

**Files:** `README.md`, `README.es.md`, `docs/fusion-paridad.md`

- [ ] **Step 1:** README (inglés y español): las cuatro órdenes. Paridad: en §1 las filas «Importar CSV/TSV…», «Propiedades de página», «Externalizar JavaScript» y «Vista previa en navegador externo» pasan a hechas en la Fase 12; en §3.4, el orden acordado de los grupos y lo que queda.
- [ ] **Step 2:** verificación completa: `cargo test --workspace` · `RUSTFLAGS="-D warnings" cargo build` · `cargo clippy --workspace --all-targets` (base: core 14, shell 7, 8 en pruebas) · cinco pruebas JS · `node .superpowers/tools/check_scripts.js crates/temiktli-shell/assets <salida>` → `scripts: ok` · `cargo build` · e2e completa sin «diálogos» (217 + las nuevas).
- [ ] **Step 3:** commit `docs: la Fase 12 (página y tablas) en los README y la paridad`.
