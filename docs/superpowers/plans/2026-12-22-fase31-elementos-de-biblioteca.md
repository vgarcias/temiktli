# Fase 31 — Elementos de biblioteca: plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** abrir, bloquear, actualizar, insertar, separar y crear elementos de biblioteca (`Library/*.lbi`).

**Architecture:** `library.rs`, en el core, trabaja solo sobre el texto: encuentra los elementos, dice si un cambio los toca y los actualiza, inserta, separa o crea. El shell reutiliza la vigilancia de `execute_guarded`, el recorrido de `update_template_pages` y la inserción de piezas.

**Tech Stack:** Rust (`temiktli-core`, `temiktli-shell`), JS de los webviews, e2e con `scripts/e2e/paridad.js`.

**Spec:** `docs/superpowers/specs/2026-12-22-fase31-elementos-de-biblioteca-design.md`

## Global Constraints

- `export PATH="/c/Users/v_gar/.cargo/bin:$PATH"`. `cargo build` y `cargo clippy --workspace --all-targets` sin avisos. Sin dependencias nuevas.
- Comentarios, textos y commits en español. Claves nuevas en los 7 `locales/*.json`. Ningún texto de la aplicación ni de los README nombra productos de terceros.
- Páginas de servidor fuera. Sin elementos anidados.
- No confirmar `.agents/`, `bash.exe.stackdump` ni `skills-lock.json`. No subir nada sin preguntar.
- Los e2e con diálogos o foco (`diálogos`, `disco`, `subcarpeta`, `escala`) van solos; los demás, en dos tandas a la vez.

## Review Focus

- Dos copias del mismo elemento en una página: se actualizan las dos y las dos quedan bloqueadas. → Tarea 1.
- Página en subcarpeta: los enlaces del elemento apuntan a lo mismo, al insertar y al actualizar. → Tareas 3 y 4.
- Página hecha con plantilla y con un elemento en la parte fija: guardar el `.lbi` la actualiza sin que la plantilla lo rechace. → Tarea 3.
- Escribir a mano unas marcas en el código, con el cierre todavía sin poner: no se rechaza ninguna pulsación. → Tarea 1.
- «Reemplazar en el sitio» con texto que está dentro de un elemento: esa página no se toca y se avisa. → Tarea 2.

---

### Task 1: Las marcas (`library.rs`)

**Files:** Create `crates/temiktli-core/src/library.rs` (con pruebas); Modify `crates/temiktli-core/src/lib.rs`, `source.rs`, `locales/*.json`

**Interfaces — Produces:**

```rust
pub const LIBRARY_DIR: &str = "Library";
pub const LIBRARY_EXT: &str = "lbi";
pub struct Item { pub path: String, pub outer: Range<usize>, pub content: Range<usize> }
/// En orden. Unas marcas sin pareja no son un elemento.
pub fn items(text: &str) -> Vec<Item>;
/// La ruta del elemento que `after` cambia respecto a `before`, si cambia alguno.
pub fn changed_item(before: &str, after: &str) -> Option<String>;
/// Lo que un `.lbi` aporta a las páginas: sin su `<meta charset>` inicial.
pub fn body_of(lbi: &str) -> &str;
/// Pone `content` en cada copia de `path`. `None` si no hay ninguna o nada cambia.
pub fn update(page: &str, path: &str, content: &str) -> Option<String>;
pub fn wrap(content: &str, path: &str) -> String;
/// Quita las marcas del elemento que empieza en `at` (`Item::outer.start`).
pub fn detach(page: &str, at: usize) -> Option<String>;
// Document (source.rs): elementos del árbol dentro de un elemento de biblioteca y su ruta.
pub fn library_locked(&self, html: &str) -> Vec<(NodeId, String)>;
```

- [ ] **Paso 1: pruebas que fallan:**
  - `items_are_found_with_their_path`: el ejemplo del diseño → una, `path == "/Library/pie.lbi"`, contenido `<footer>…</footer>`; también con comillas simples.
  - `half_written_marks_are_not_items`: apertura sin cierre → vacío; apertura suelta seguida de un elemento completo → solo el completo.
  - `changing_the_content_is_noticed`: `changed_item` da la ruta si cambia el texto de dentro; `None` si cambia fuera, si solo cambian espacios, si se borra el elemento entero, si se quitan sus marcas o si aparece uno de otra ruta.
  - `one_changed_copy_of_two_is_noticed`: dos copias, una cambiada → `Some`.
  - `typing_marks_by_hand_is_never_refused`: escribir el ejemplo carácter a carácter en una página que ya tiene otro elemento → `None` en cada paso.
  - `every_copy_is_updated`: dos copias, una con `/library/PIE.lbi` → las dos cambian y cada marca conserva su ruta; sin cambios → `None`.
  - `the_charset_of_the_file_stays_in_it`: `<meta charset="utf-8">\r\n<p>x</p>` y su forma `http-equiv` → `<p>x</p>`; otro `<meta>` se queda.
  - `detaching_leaves_the_content`: `detach` deja solo el contenido; `at` que no es un elemento → `None`.
  - `only_the_elements_inside_are_locked`: en `library_locked`, `<footer>` y su `<p>` sí; `<body>` y un `<h1>` de fuera no; en `.aspx`, vacío.
- [ ] **Paso 2:** `cargo test -p temiktli-core library` → falla.
- [ ] **Paso 3: implementar.** `changed_item`: por cada ruta que ya estaba en `before`, todo contenido de `after` con esa ruta (sin espacios) tiene que ser uno de los que había.
- [ ] **Paso 4:** PASS. **Paso 5: commit** `biblioteca: encontrar, vigilar y actualizar los elementos`.

### Task 2: Bloqueo y `.lbi` como página

**Files:** Modify `pages.rs` (`execute_guarded`), `main.rs` (`PAGE_FILTER`, tipo MIME, `site_layout`, `push_locks`, `is_locked`, `locked_notice`, `replace_in_canvas_page`), `filekind.rs`, `site.rs` (`is_page`), `relink.rs` (`kind_of`), `fileops.rs` (`check_links`), `saving.rs` (revisión tras guardar), `locales/*.json`

**Interfaces — Produces:** `is_library_item(path: &Path) -> bool`; `Page::locks` guarda también la ruta del elemento, si el bloqueo es suyo.

- [ ] **Paso 1: pruebas que fallan:**
  - `a_library_item_is_guarded`: `execute_guarded` con `SetText` dentro → `Refused` con `status.library_locked` y la ruta; fuera → `Done`; con `Guard::Unlocked` → `Done`; borrar el `<div>` que contiene el elemento entero → `Done`.
  - `replacing_inside_an_item_is_locked`: `replace_page_text` → `SiteReplace::Locked`.
  - `an_item_opens_and_saves_untouched`: `round_trip` de `pie.lbi` con `<meta charset>` y `\r\n` → los mismos bytes; editado, solo cambia ese texto.
  - `an_item_belongs_to_the_site_above`: `Library/pie.lbi` → la raíz es la carpeta de arriba.
  - `filekind`: `lbi` es `Page`, `Lang::Html` y no se crea desde Archivos. Un `.lbi` no sale como página huérfana.
- [ ] **Paso 2:** falla. **Paso 3: textos:** `status.library_locked`: «⚠ Esto es del elemento de biblioteca {file}: edita el original o sepáralo (Edición)».
- [ ] **Paso 4: implementar.** La vigilancia de plantilla se comprueba primero. Un `.lbi` no se revisa solo al guardar: le faltan a propósito `<title>` y `lang`.
- [ ] **Paso 5:** `cargo test --workspace` → PASS. **Paso 6: commit** `biblioteca: bloquear las copias y abrir los .lbi`.

### Task 3: Actualizar las páginas al guardar

**Files:** Modify `fileops.rs`, `main.rs` (junto a `update_template_pages`), `saving.rs` (`write_saved`, `next_to_save`), `locales/*.json`

**Interfaces — Produces:** `fileops::library_pages(root: &Path, item_rel: &str, open: &[(String, String)]) -> Vec<(String, String)>`; `App::update_library_pages(&mut self)`; `App::apply_to_page(&mut self, root: &Path, rel: &str, html: String, name: StepName) -> bool`, sacado de `update_template_pages` y usado por las dos.

- [ ] **Paso 1: pruebas que fallan:**
  - `library_pages_finds_pages_and_templates`: encuentra `index.html`, `blog/p.html` y `Templates/base.dwt`; no una `.aspx` ni el propio `.lbi`; de lo abierto usa su texto.
  - `an_item_inside_the_fixed_part_is_updated`: `INSTANCE` con un elemento en el pie → `replace_page_unlocked` con `library::update` se aplica, y las regiones quedan igual.
  - `save_all_saves_items_before_templates`: orden `.lbi`, plantilla, página, archivo.
- [ ] **Paso 2:** falla. **Paso 3: textos:** `step.update_from_library`: «Actualizar {file}»; `status.library_pages_updated`: « · {n} páginas puestas al día (sin guardar)»; `status.library_nested`: «⚠ Un elemento de biblioteca no puede contener otro: las páginas no se actualizaron».
- [ ] **Paso 4: implementar.** El contenido es `body_of` del texto guardado, con `relink::rebase` del `.lbi` a cada página. Los fallos se listan con `status.template_pages_failed`.
- [ ] **Paso 5:** PASS. **Paso 6: commit** `biblioteca: poner al día las páginas al guardar un elemento`.

### Task 4: Insertar, abrir, separar y crear

**Files:** Modify `protocol.rs`, `lib.rs`, `main.rs`, `fileops.rs` (`SiteAssets::library`), `panel.html` (Recursos), `popup.html` (Edición), `locales/*.json`

**Interfaces — Produces:** mensajes `InsertLibraryItem { path }`, `OpenLibraryItem`, `DetachLibraryItem`, `CreateLibraryItem { name }`; en el estado, `library_item: Option<String>` (la ruta del elemento seleccionado) y `can_make_library: bool`; `library_file_name(name: &str) -> Result<String, String>`.

- [ ] **Paso 1: pruebas que fallan:** los cuatro mensajes se leen; `site_assets` lista `Library/pie.lbi`; `library_file_name("Pie")` → `Pie.lbi`, `"pie.lbi"` → `pie.lbi`, y error con vacío, `/`, `\`, `..`, `"`, `--` o un nombre reservado de Windows; una función pura `make_item(html, range, path)` rodea el trozo y rechaza si contiene un elemento, está dentro de uno o corta una región; insertar desde `Library/` en `blog/p.html` deja `../img/a.png` apuntando a la misma imagen.
- [ ] **Paso 2:** falla.
- [ ] **Paso 3: textos.** Recursos: «Biblioteca», «Clic: insertar en la página». Edición: «Crear elemento de biblioteca…», «Abrir elemento de biblioteca», «Separar del elemento de biblioteca». Avisos: insertado, separado, creado, ya existe, «guarda antes la página en el sitio», y nada seleccionado que sirva.
- [ ] **Paso 4: implementar.** Insertar usa el camino de `insert_piece` (lienzo o cursor del código) con `library::wrap`; hay que comprobar que los comentarios de las marcas sobreviven al pegado, y si no, insertar por texto con `ReplaceDocument`. En un `.lbi` se rechaza. Separar usa `Guard::Unlocked`. Crear escribe con `create_new` **antes** de tocar la página; si la página rechaza el cambio, el archivo se queda y se dice. El formulario del nombre es como el de la región.
- [ ] **Paso 5:** `cargo test --workspace` y las pruebas JS → PASS. **Paso 6: commit** `biblioteca: insertar, abrir, separar y crear`.

### Task 5: E2E y documentación

**Files:** Modify `scripts/e2e/paridad.js` (escenario `biblioteca`), `scripts/e2e/README.md`, `docs/fusion-paridad.md` (§6 y nota de la Fase 31), `README.md`, `README.es.md`

- [ ] **Paso 1: escenario `biblioteca`:** crear un elemento desde la selección en `index.html`; escribir dentro en el lienzo se rechaza y nombra el archivo; insertarlo en `blog/x.html`, con sus enlaces bien; abrir el original desde Edición, cambiarlo y guardar → las dos páginas cambian y quedan con cambios; «Guardar todo» las escribe; separar en `index.html` y ya se puede editar; deshacer vuelve a bloquearlo.
- [ ] **Paso 2:** `E2E_ONLY=biblioteca` → todo ✓. **Paso 3: documentar.**
- [ ] **Paso 4: verificación completa:** pruebas de Rust y JS, clippy y el e2e entero.
- [ ] **Paso 5: commit** `biblioteca: e2e y documentación`. Preguntar antes de subir.
