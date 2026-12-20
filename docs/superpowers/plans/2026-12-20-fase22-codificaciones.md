# Fase 22 — Archivos que no son UTF-8 — plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** abrir, editar y guardar archivos que no son UTF-8 conservando su codificación.

**Architecture:** un módulo nuevo, `encoding.rs`, es el único que pasa de bytes a texto y al revés.
`Page` y `TextBuf` cambian su `bom: bool` por un `FileEncoding`. Todo lo que hoy hace
`String::from_utf8` sobre un archivo del sitio pasa por ese módulo.

**Tech Stack:** Rust 2024, `encoding_rs` 0.8, HTML/JS de los webviews, Playwright (e2e).

**Spec:** `docs/superpowers/specs/2026-12-20-fase22-codificaciones-design.md`

## Global Constraints

- Única dependencia nueva: `encoding_rs = "0.8"`, en `temiktli-shell`.
- Textos nuevos en los siete idiomas (`de en es fr it pl pt`); nada visible escrito en el código.
- Comentarios en español; pruebas con nombre en inglés, como las demás.
- Cada tarea acaba con `cargo test --workspace` y `cargo clippy --workspace --all-targets -- -D warnings` limpios, y un commit local. No se sube nada.

## Review Focus

1. Cambiar a mano el `<meta>` a utf-8 en un archivo Windows-1252: se guarda en la del archivo y avisa (tarea 2).
2. UTF-8 válido que declara `iso-8859-1`: sigue siendo UTF-8 (tarea 1).
3. Renombrar a un nombre que no cabe en la codificación de quien lo enlaza: ese archivo queda intacto y sale como fallido (tarea 3).
4. Una hoja Windows-1252 con `content: "»"`: el lienzo la pinta bien (tarea 3).
5. Guardar todo con un archivo que no se puede codificar: los demás se guardan y ese queda en la lista (tarea 2).

---

### Task 1: `encoding.rs`

**Files:** Create `crates/temiktli-shell/src/encoding.rs`; Modify `crates/temiktli-shell/Cargo.toml`, `src/main.rs` (`mod encoding;`).

**Interfaces — Produces:**
- `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct FileEncoding` con `pub const UTF8: FileEncoding` (sin BOM)
- `pub fn decode(name: &str, bytes: &[u8]) -> Option<(String, FileEncoding)>`: texto sin BOM; `name` da el tipo
- `pub fn encode(self, text: &str) -> Result<Vec<u8>, Unencodable>`: con su BOM
- `pub struct Unencodable { pub ch: char, pub line: usize }` (línea desde 1)
- `pub fn label(self) -> Option<&'static str>`: `None` si es UTF-8; si no, `windows-1252`, `UTF-16LE`…
- `pub fn declared_mismatch(self, name: &str, text: &str) -> Option<String>`: la declarada, si no es la del archivo
- `pub fn to_utf8(name: &str, text: &str) -> (String, FileEncoding)`: texto con la declaración cambiada

- [ ] **Step 1: pruebas que fallan**, en el propio módulo:
  - `windows_1252_round_trips_every_byte`: los bytes 1..=255 en `a.txt` dan `windows-1252` y `encode` devuelve los mismos.
  - `a_declared_encoding_is_used`: `<meta charset="windows-1251">` + `0xCF` → «П»; `@charset "iso-8859-2";` en `a.css`; `<?xml encoding="…"?>` en `a.svg`.
  - `valid_utf8_wins_over_the_declaration`: `<meta charset="iso-8859-1">ñ` en UTF-8 → `FileEncoding::UTF8`.
  - `ascii_follows_its_declaration_except_in_server_pages`: con `iso-8859-1`, `a.html` → `windows-1252`; `a.aspx` → `UTF8`.
  - `utf16_and_boms_round_trip`: UTF-8 con BOM, UTF-16 LE y BE con «ñ😀».
  - `binary_and_broken_files_are_refused`: `[0xff,0xfe,0x41]`, `b"a\0\xe9"` → `None`.
  - `what_does_not_fit_is_named`: `"a\nb😀"` en windows-1252 → `Err { ch: '😀', line: 2 }`.
  - `converting_rewrites_the_declaration`: los tres tipos de declaración pasan a `utf-8`, sin tocar nada más; `.aspx` y `.cs` salen con BOM, `.html` no.
- [ ] **Step 2:** `cargo test -p temiktli-shell encoding` → FAIL.
- [ ] **Step 3:** implementar. Se decodifica con `decode_without_bom_handling_and_without_replacement`. UTF-16 se codifica a mano (`encode_utf16`): `encoding_rs` no lo escribe. Para lo demás, `Encoder::encode_from_utf8_without_replacement`. Una declaración `utf-16*`, `replacement` o `x-user-defined` sin BOM no cuenta.
- [ ] **Step 4:** las pruebas pasan. **Step 5:** commit.

### Task 2: abrir y guardar

**Files:** Modify `src/main.rs` (`read_page`, `TextBuf`, `new_text_buf`, `load_buffer_in`, `new_page_from_template`, `load_new_buffer`, `revert`), `src/pages.rs` (`Page`, `Page::new`, `opened_page_text`, `load_page`), `src/saving.rs` (`write_page`, `tab_on_disk`, `write_buf`, `write_saved`, `save_file`), `src/eol.rs`, `locales/*.json`.

**Interfaces — Produces:** `Page.encoding` y `TextBuf.encoding: FileEncoding` (sustituyen a `doc_bom` y `bom`); `read_page(&Path) -> Result<(String, FileEncoding), String>`; `tab_on_disk(&TextBuf) -> Result<Vec<u8>, Unencodable>`.

- [ ] **Step 1: pruebas que fallan:**
  - `a_windows_1252_page_is_saved_byte_for_byte`: `round_trip` (pasa a trabajar con bytes) de `.html` y `.aspx` con `\r\n` y `0xE9`; sin editar, idéntico; editado, solo cambia el `<h1>`, con «Mañana» en `0xF1`.
  - `a_windows_1252_tab_is_saved_byte_for_byte`: lo mismo con `.css` y `.cs`.
  - `an_unencodable_save_writes_nothing`: `write_buf` con «😀» da error; el archivo queda intacto, no hay copia y la pestaña sigue con cambios.
  - `a_declaration_that_contradicts_the_file_is_told`: el aviso de guardado nombra las dos codificaciones.
- [ ] **Step 2:** fallan. **Step 3:** implementar; se codifica **antes** de `backups::keep_original`. Una página desde plantilla se escribe con la codificación de la plantilla.
  Textos (es): `status.unencodable` = «⚠ No se guardó: «{char}» (línea {line}) no existe en {encoding}. Quítalo o usa Archivo → Convertir a UTF-8»; `status.declared_mismatch` = « · ⚠ declara {declared}, pero el archivo está en {encoding}»; `file_not_utf8` y `not_utf8` pasan a decir que no se reconoce la codificación.
- [ ] **Step 4:** pasan. **Step 5:** commit.

### Task 3: las funciones del sitio

**Files:** Modify `src/fileops.rs` (los cinco `String::from_utf8`), `src/main.rs` (`sheet_text`, `search_site`, `read_site_file`), `locales/*.json` (avisos «no está en UTF-8» de borrar y renombrar).

- [ ] **Step 1: pruebas que fallan:**
  - `relinking_keeps_each_files_encoding`: un `.html` Windows-1252 que enlaza `css/main.css` queda con el enlace nuevo y los demás bytes iguales; `not_checked` es 0.
  - `a_new_name_that_does_not_fit_leaves_the_file_alone`: al renombrar a `日本.css`, ese archivo sale en `failed`, intacto y sin copia.
  - `links_assets_and_templates_read_other_encodings`: `check_site_links`, Recursos y `template_pages` ven una página Windows-1252.
  - `the_canvas_gets_site_text_as_utf8`: `serve` de una hoja con `0xBB` da «»» en UTF-8; un `.png` sale sin tocar.
- [ ] **Step 2:** fallan. **Step 3:** implementar; en `read_site_file` solo se convierte lo que se sirve con `charset=utf-8`, y si no se puede decodificar va tal cual. **Step 4:** pasan. **Step 5:** commit.

### Task 4: indicador y Convertir a UTF-8

**Files:** Modify `crates/temiktli-core/src/protocol.rs` (`FromWebview::ConvertToUtf8`, `PanelState.encoding: Option<String>`), `src/main.rs`, `assets/toolbar.html`, `assets/popup.html`, `locales/*.json`.

- [ ] **Step 1: pruebas que fallan:**
  - `converting_a_page_marks_it_dirty_and_drops_its_history` y la misma para una pestaña de texto, sobre funciones libres `convert_page(&mut Page)` y `convert_buf(&mut TextBuf)`.
  - El menú tiene `data-msg="ConvertToUtf8"` junto a Revertir y se desactiva sin `state.encoding`.
- [ ] **Step 2:** fallan. **Step 3:** implementar. `encoding` es la de la pestaña activa; la barra la enseña junto al estado solo si llega. Textos (es): `menu.file.to_utf8` = «Convertir a UTF-8»; `menu.file.to_utf8_title` = «Cambia la codificación del archivo y la que declara; se escribe al guardar (no se puede deshacer)»; `status.converted` = «Convertido a UTF-8: guarda para escribirlo». **Step 4:** pasan. **Step 5:** commit.

### Task 5: extremo a extremo y documentación

**Files:** Modify `scripts/e2e/paridad.js` (escenario `codificación`; en `tipos`, `latin.txt` ahora se abre), `scripts/e2e/README.md`, `README.md`, `README.es.md`, `docs/fusion-paridad.md`.

- [ ] **Step 1:** escenario `codificación`, comparando bytes en disco: abrir `.aspx`, `.html` y `.css` en Windows-1252 y un `.html` UTF-16; texto bien en código y lienzo; indicador visible; editar y guardar; un emoji no se guarda y avisa; convertir y guardar deja UTF-8 con la declaración nueva; buscar en el sitio encuentra «ñ» en un archivo Windows-1252.
- [ ] **Step 2:** todos los e2e menos `diálogos`, en grupos paralelos con puertos distintos: todo correcto.
- [ ] **Step 3:** README (los dos idiomas) y paridad: quitar «solo UTF-8» y explicar las cinco reglas en breve. **Step 4:** commit.
