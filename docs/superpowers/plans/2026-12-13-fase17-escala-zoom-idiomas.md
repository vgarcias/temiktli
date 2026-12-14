# Fase 17 — Escala, zoom del lienzo, código primero, idiomas como archivo y barra de título: plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** las cinco opciones de la Fase 17, en Preferencias y donde la spec las pone, con los valores de serie dando lo de hoy.

**Architecture:**
- **Núcleo:**
  - `Prefs` gana `ui_scale`, `canvas_zoom` y `code_first`.
  - `i18n` gana idiomas externos registrados en tiempo de ejecución, que se mezclan con los incrustados.
- **Shell:**
  - La escala multiplica las medidas lógicas de la ventana, reunidas en una estructura `Shape` que reciben `boxes`, `fraction_at` y `popup_px`, y se aplica con `WebView::zoom` a las vistas de la interfaz.
  - El zoom del lienzo es `WebView::zoom` del lienzo y nada más.
  - La barra de título usa `Window::set_theme`.

**Tech Stack:** Rust 2024 (wry 0.57, tao 0.37, serde_json) y HTML/JS sin dependencias. Las pruebas son `cargo test`, `node --test` y los e2e por CDP de `scripts/e2e/paridad.js`.

**Spec:** `docs/superpowers/specs/2026-12-13-fase17-escala-zoom-idiomas-design.md`

## Global Constraints

- Sin crates nuevos. Se usan `WebView::zoom` (wry) y `Window::set_theme` (tao).
- Con los valores de serie (`ui_scale` 100, `canvas_zoom` 100, `code_first` false, sin carpeta `languages`), todo se ve y se comporta como hoy. Las pruebas existentes de `boxes`, `fraction_at` y `popup_px` pasan sin cambiar sus números.
- Escala: 80–160 %, en pasos de 10; de serie, 100. Zoom: 50–150 %, en pasos de 10; de serie, 100. Un valor fuera de rango se lleva al límite y se redondea al múltiplo de 10 más cercano. Un valor que no es número se queda en el de serie.
- La escala se aplica a la barra, el panel, la vista de código, el menú emergente y la ventana Preferencias. El zoom se aplica solo al lienzo.
- El zoom nativo de los webviews sigue apagado.
- El tamaño mínimo de la ventana principal (760 × 480) y el de Preferencias (560 × 400) crecen con la escala.
- Los idiomas de archivo tienen el mismo formato que `crates/temiktli-shell/locales/*.json`. Viven en `<carpeta de datos>/languages/*.json` y se leen al arrancar.
- Textos nuevos en los 7 idiomas, con `handoff/i18n-tools/add_keys.py`. Ningún texto nombra productos de terceros.
- El JS y los `<script>` de los assets no llevan el inicio de comentario HTML ni el cierre de script.
- Todo funciona con el teclado.
- Nunca se ejecuta el e2e «diálogos», ni dos e2e a la vez. Antes de un e2e, `cargo build`.

## Review Focus

1. **Escala al 160 % con la ventana en su tamaño mínimo:** ningún control de la barra, del panel ni de los menús queda cortado ni fuera de su zona, y los menús cuelgan de su botón (Tarea 3: prueba de `boxes` y `popup_px`; Tarea 6: e2e).
2. **Un archivo de idioma con BOM, con una lista donde debería haber texto, o con un código repetido:** Temiktli arranca igual, lo ignora y lo nombra en un único aviso (Tarea 2: pruebas del núcleo).
3. **El idioma guardado era de un archivo que ya no está:** arranca en el idioma del sistema o en inglés, no reescribe la preferencia y lo avisa (Tarea 5: prueba de la resolución al arrancar).
4. **Zoom con Ctrl + `+` desde la vista de código:** acerca el lienzo y no cambia la letra del código (Tarea 4: e2e).
5. **Código primero en «al lado»:** arrastrar el divisor a la derecha agranda la vista que queda a la izquierda, que ahora es el código, y el número guardado sigue siendo la parte del código (Tarea 3: prueba de `fraction_at`).

---

### Task 1: núcleo — los campos nuevos de `Prefs`

**Files:**
- Modify: `crates/temiktli-core/src/prefs.rs`
- Test: el `#[cfg(test)]` de `prefs.rs`

**Interfaces:**
- Produces:
  - `pub ui_scale: u16` (de serie 100), `pub canvas_zoom: u16` (de serie 100) y `pub code_first: bool` (de serie false).
  - `pub fn ui_factor(&self) -> f64` (`ui_scale / 100`) y `pub fn zoom_factor(&self) -> f64`.
  - `pub fn step_zoom(&mut self, step: i32)`: +1 suma 10, -1 resta 10, 0 vuelve a 100, y respeta los límites.

- [ ] **Step 1: pruebas que fallan**
  - `scale_and_zoom_are_clamped_and_rounded`: con `{"ui_scale": 300, "canvas_zoom": 10}` da 160 y 50; con `{"ui_scale": 124}` da 120; con `{"ui_scale": "x"}` da 100.
  - `step_zoom_moves_by_ten_and_stops_at_the_limits`: 140 → +1 → 150 → +1 → 150; 50 → -1 → 50; 0 → 100.
  - `code_first_defaults_to_false`.
- [ ] **Step 2:** comprobar que fallan: `cargo test -p temiktli-core prefs`.
- [ ] **Step 3:** implementar. Hace falta un lector nuevo, `percent(v, name, range, default) -> u16`, que lleve el valor al límite y redondee a 10, en lugar de descartar como hace `small`.
- [ ] **Step 4:** `cargo test --workspace` pasa. La prueba de la Fase 16 que exige un control por cada campo de `Prefs` fallará hasta la Tarea 5: márcala `#[ignore = "Tarea 5"]` y anótalo en el informe.
- [ ] **Step 5: commit** `core: escala, zoom del lienzo y código primero en las preferencias`

### Task 2: núcleo — idiomas como archivo

**Files:**
- Modify: `crates/temiktli-core/src/i18n.rs`
- Test: el `#[cfg(test)]` de `i18n.rs`

**Interfaces:**
- Produces:
  - `pub struct LoadReport { pub ignored: Vec<String> }`: nombres de archivo ignorados, en orden alfabético.
  - `pub fn load_external(dir: &Path) -> LoadReport`: lee `dir/*.json` en orden alfabético y registra los válidos en un `static EXTERNAL: RwLock<Vec<Dict>>`. Si la carpeta no existe, no registra nada y no hay error.
  - `pub fn register_external(sources: &[(&str, &str)]) -> LoadReport`, con pares (nombre de archivo, contenido). La usan las pruebas, y `load_external` se apoya en ella.
  - Cambios de lo que ya existe:
    - `is_available(code)` también acepta los códigos de archivo.
    - `language_names()` da los 7 incrustados en su orden y después los códigos nuevos de archivo. Un incrustado corregido conserva su sitio y toma el `$meta.name` del archivo, si lo trae.
    - `set_language(code)`, si `code` es incrustado, mezcla encima los textos y las listas del archivo con ese código. Si solo es de archivo, usa el archivo. Lo que falte sale del inglés, como hoy (`lookup`).
    - `all_lists(key)` suma también las listas de los archivos.
  - `pub fn template(code: &str, name: &str) -> String`: JSON anidado con todas las claves del idioma activo (con el inglés debajo, como `flat_json`), sus listas, `$meta.language = code` y `$meta.name = name`, con sangría de 2 espacios.
- Validez de un archivo:
  - JSON válido, aceptado con o sin BOM;
  - `$meta.language` que cumpla `^[A-Za-z0-9-]{1,20}$`;
  - todos los valores son texto o lista de textos (eso ya lo exige `Dict::parse`).
  - Si dos archivos traen el mismo código, gana el primero en orden alfabético y el otro pasa a `ignored`.

- [ ] **Step 1: pruebas que fallan** (cada una limpia `EXTERNAL` al empezar)
  - `a_new_language_from_a_file_is_listed_and_falls_back_to_english`: un archivo `{"$meta":{"language":"eo","name":"Esperanto"},"menu":{"file":{"open":"Malfermi"}}}` aparece en `language_names()` después de los 7. Con `set_language("eo")`, `t("menu.file.open") == "Malfermi"`, y una clave que no trae da el texto inglés.
  - `a_file_corrects_a_builtin_language_and_the_rest_stays_builtin`: un archivo `es` con un solo texto cambiado. Con `set_language("es")` ese texto es el del archivo y otra clave sigue en el español incluido. El idioma sale una sola vez en `language_names()`.
  - `broken_files_are_ignored_and_named`: tres archivos inválidos (no es JSON; sin `$meta.language`; un valor numérico) y un código repetido. `ignored` trae los cuatro nombres en orden alfabético, y `is_available` no cambia para ellos.
  - `a_bom_is_accepted`.
  - `file_lists_join_the_union`: una lista `lint.vague_link_words` de archivo con una palabra nueva aparece en `all_lists`.
  - `the_template_has_every_key`: `Dict::parse(&template("eo","Esperanto"))` es válido, su código es `eo` y tiene las mismas claves que el idioma activo (inglés incluido).
- [ ] **Step 2:** comprobar que fallan.
- [ ] **Step 3:** implementar. `flat_json` sigue llevando `$languages` desde `language_names()`.
- [ ] **Step 4:** `cargo test --workspace` pasa. La prueba que exige las mismas claves en los 7 locales no cambia.
- [ ] **Step 5: commit** `core: idiomas desde archivos JSON (nuevos o correcciones de los incluidos)`

### Task 3: shell — la forma de la ventana con escala y código primero; zoom y barra de título

**Files:**
- Modify: `crates/temiktli-shell/src/main.rs`:
  - `boxes` ~7702, `fraction_at` ~7772, `popup_px` ~7535 y `layout` ~7500;
  - `relayout`, y `push_prefs` ~1497;
  - la construcción de las ventanas (~7897 Preferencias, ~8022 principal).
- Test: pruebas de `main.rs`

**Interfaces:**
- Consumes: `Prefs::ui_factor`, `zoom_factor` y `code_first` (Tarea 1).
- Produces:
  ```rust
  /// Lo que decide el reparto de la ventana, además de su tamaño y el factor del sistema.
  #[derive(Clone, Copy, PartialEq, Debug)]
  struct Shape { viewport: Option<u32>, arrangement: Arrangement, frac: Fractions, panel_logical: f64, ui: f64, code_first: bool }
  fn boxes(size: (u32, u32), scale: f64, shape: &Shape) -> Zones
  fn fraction_at(size: (u32, u32), scale: f64, shape: &Shape, point: (f64, f64)) -> Option<f64>
  fn popup_px(size: (u32, u32), scale: f64, ui: f64, name: &str, x_css: f64, measured: Option<(f64, f64)>) -> Px
  fn window_theme(prefs: &Prefs) -> Option<tao::window::Theme>
  ```
  - Dentro de `boxes`, `popup_px` y `fraction_at`, toda medida lógica de la interfaz (barra, divisor, panel, menús) se multiplica por `scale * ui`. El `viewport` del lienzo se multiplica solo por `scale`: es un ancho de página, y el zoom no lo cambia.
  - Con `code_first`:
    - en «abajo» el código va arriba y el lienzo debajo;
    - en «al lado» el código va a la izquierda;
    - la fracción sigue siendo la parte del código;
    - `fraction_at` invierte el cálculo en consecuencia.
  - `App::apply_zoom(&self)` llama a `zoom(ui)` en barra, panel, código, menú emergente y Preferencias (si está abierta), y a `zoom(canvas)` en el lienzo. La llama `push_prefs`, y también se llama al crear cada vista.
  - El tamaño mínimo de cada ventana es su base × `ui`, con `set_min_inner_size`. Se fija al crearla y en cada `push_prefs`.
  - `window_theme` da `None` con «system», `Some(Light)` y `Some(Dark)` con los otros. `set_theme` se llama en las dos ventanas al crearlas y en cada `push_prefs`.

- [ ] **Step 1: pruebas que fallan**
  - Las pruebas existentes de `boxes`, `fraction_at` y `popup_px` pasan a la firma nueva con `Shape { ui: 1.0, code_first: false, .. }` y `popup_px(.., 1.0, ..)`, sin cambiar sus números esperados.
  - `ui_scale_grows_the_bar_the_panel_and_the_divider`: con `ui = 1.6`, la barra mide `round(62 * 1.6)`, el panel `340 * 1.6`, el divisor `6 * 1.6`, y lienzo + código + panel + divisor ocupan el ancho entero.
  - `the_smallest_window_fits_at_160`: con el tamaño mínimo × 1.6 y `ui = 1.6`, en las 4 disposiciones, ninguna zona tiene ancho ni alto negativo o cero, salvo las que no se ven.
  - `popup_px_scales_with_ui`: el menú «file» con `ui = 1.5` mide 1.5 veces lo de `ui = 1.0` y cuelga en `x_css * scale * ui`.
  - `code_first_swaps_canvas_and_code`: en «abajo», `code.y < canvas.y`; en «al lado», `code.x < canvas.x`; los tamaños son los mismos que sin `code_first`, intercambiados de lugar.
  - `dragging_the_divider_with_code_first_keeps_the_code_share`: en «al lado», con `code_first`, el punto a un 30 % del ancho da la fracción 0.3 (sin `code_first` daría 0.7).
  - `window_theme_follows_ui_theme`.
- [ ] **Step 2:** comprobar que fallan.
- [ ] **Step 3:** implementar y pasar `Shape::of(&self)` a los llamadores (`relayout`, `pointer_moved` y el arrastre del divisor).
- [ ] **Step 4:**
  - `cargo test --workspace`;
  - `cargo build`;
  - los e2e `vista`, `preferencias` y `página`, uno por uno.
  - Por CDP, en un script temporal: poner `ui_scale = 140` con `SetPrefs` y comprobar que `window.devicePixelRatio` de la barra crece en esa proporción y que el del lienzo no cambia.
- [ ] **Step 5: commit** `shell: la escala agranda la interfaz, el código puede ir primero y la barra de título sigue al tema`

### Task 4: shell — manejar el zoom del lienzo y el orden desde la interfaz

**Files:**
- Modify:
  - `crates/temiktli-core/src/protocol.rs`: `ZoomCanvas { step: i32 }` y `SetCodeFirst { on: bool }`.
  - `crates/temiktli-shell/src/main.rs`: el manejo de los dos mensajes.
  - `crates/temiktli-shell/assets/editor-inject.js`: Ctrl + rueda y las teclas.
  - `code.html`, `panel.html`, `toolbar.html`, `popup.html` y `prefs.html`: las teclas, igual que Ctrl + ,.
  - `popup.html`, en `#m-view`:
    - el submenú «Zoom» con Acercar (Ctrl++), Alejar (Ctrl+-) y Tamaño real (Ctrl+0);
    - la casilla «Código primero».
  - `toolbar.html`: el porcentaje en la franja de avisos.
  - Los 7 locales.
- Test: pruebas de `main.rs` y e2e `zoom` (nuevo)

**Interfaces:**
- Consumes: `Prefs::step_zoom` (Tarea 1), `apply_zoom` y `Shape` (Tarea 3).
- Produces:
  - `ZoomCanvas` → `prefs.step_zoom(step)`, que guarda y reparte.
  - `SetCodeFirst` → `prefs.code_first = on`, que guarda y reparte, y luego `relayout`. Las dos acciones pasan por `note_pref`, con dos variantes nuevas de `PrefChange`, para guardar y repartir.
  - Teclas: Ctrl + `+`, `=` o `-` y Ctrl + `0`, sin Alt. Se comprueba `e.key`, y además `e.code` (`Equal`, `Minus`, `Digit0`, `NumpadAdd`, `NumpadSubtract`, `Numpad0`) para las distribuciones de teclado donde `+` necesita Mayús. En el lienzo funcionan también mientras se edita texto, como Ctrl + ,.
  - Ctrl + rueda solo en el lienzo: `deltaY < 0` → +1. Se hace `preventDefault` y se agrupa a un paso cada 80 ms.
  - La franja de avisos de la barra muestra `«Zoom: 150 %»` (clave nueva `status.zoom`) solo cuando `canvas_zoom != 100`, al lado del aviso, sin sustituirlo.

- [ ] **Step 1: pruebas que fallan**
  - Rust: `zoom_and_code_first_are_noted_and_saved` (vía `note_pref`) y `every_view_zooms_the_canvas_with_ctrl_plus`. Esta última es una prueba por texto, como `every_view_opens_preferences_with_ctrl_comma`.
  - e2e `zoom`:
    1. Ctrl + `+` con el foco en el lienzo deja `canvas_zoom` en 110, y `config.json` lo guarda;
    2. con el foco en la vista de código, Ctrl + `+` da 120 y la letra del código no cambia;
    3. con el zoom al 150 %, un clic en el centro de un `<p>` lo selecciona (`Select` con su id);
    4. la franja muestra «150 %»;
    5. Ctrl + `0` vuelve a 100 y la franja ya no lo muestra;
    6. Vista → Código primero en «abajo» deja el código arriba (por la posición del webview, vía `boxes`), y al reiniciar sigue arriba.
- [ ] **Step 2:** comprobar que fallan.
- [ ] **Step 3:** implementar.
- [ ] **Step 4:**
  - `cargo test --workspace`, `node --test` y check_scripts;
  - `cargo build`;
  - los e2e `zoom`, `vista`, `código` y `página`, uno por uno.
- [ ] **Step 5: commit** `shell: zoom del lienzo con teclado, rueda y Vista → Zoom; Vista → Código primero`

### Task 5: shell — Preferencias y los idiomas de archivo

**Files:**
- Modify:
  - `crates/temiktli-shell/src/main.rs`: el arranque (~7951), `set_language`, `prefs_window_json` y los mensajes nuevos.
  - `crates/temiktli-core/src/protocol.rs`: `CreateLanguageTemplate { code: String, name: String }` y `OpenLanguagesFolder`.
  - `crates/temiktli-shell/assets/prefs.html`:
    - General: la escala, un `<select>` de 80 a 160 en pasos de 10;
    - Vista: el zoom, un `<select>` de 50 a 150, y la casilla Código primero;
    - General: los dos botones y el diálogo de la plantilla.
  - Los 7 locales.
- Test: pruebas de `main.rs` y ampliación del e2e `preferencias`

**Interfaces:**
- Consumes: `i18n::load_external`, `LoadReport` y `template` (Tarea 2); `backups::open_in_system`.
- Produces:
  - `fn languages_dir() -> Option<PathBuf>`: `config::data_dir()` más `languages`.
  - Arranque. Antes de `resolve_language` se llama a `load_external`. Si `cfg.language` no está disponible (`!i18n::is_available`), se resuelve como si fuera `None` y no se reescribe `config.json`. El aviso de arranque, una sola línea con la clave `status.languages_ignored`, nombra los archivos ignorados y, si hace falta, el idioma que falta (`status.language_missing`).
  - `prefs_window_json` añade `languages_dir: bool`, que indica si hay carpeta de datos. Sin carpeta, los dos botones están desactivados y aparece el texto `prefs.languages_no_storage`.
  - `CreateLanguageTemplate`:
    - valida el código con la misma regla que la Tarea 2;
    - si `languages/<code>.json` ya existe, no escribe nada;
    - si no, crea la carpeta y escribe `i18n::template(code, name)`.
    - Responde en la ventana con `window.__prefs.notice(text, ok)`, usando las claves `prefs.template_written`, `prefs.template_exists` y `prefs.template_bad_code` (con `{path}` o `{code}`).
  - `OpenLanguagesFolder`: crea la carpeta si falta y llama a `open_in_system`.
  - Diálogo de la plantilla:
    - está dentro de la página, como la confirmación de Restablecer, con dos campos con rótulo (nombre y código);
    - el foco queda atrapado en el diálogo; Esc lo cierra y devuelve el foco al botón.
    - Tras «escrito», ofrece «Abrir carpeta».

- [ ] **Step 1: pruebas que fallan**
  - Rust:
    - `a_missing_saved_language_is_resolved_as_none`: es una función pura, `startup_language(saved: Option<&str>, available: impl Fn(&str) -> bool) -> (Option<String>, bool)`. Devuelve lo que se pasa a `resolve_language` y si falta.
    - `the_template_is_not_written_over_an_existing_file`: con una carpeta temporal.
    - La prueba de la Fase 16 que exige un control por cada campo de `Prefs` se quita de `#[ignore]` y pasa.
  - e2e `preferencias`, ampliado:
    1. escala 140 en Preferencias: la barra crece (el alto del webview, vía `boxes`) y `config.json` lleva 140;
    2. «Crear plantilla de idioma…» con «Esperanto» y `eo` escribe `languages/eo.json`; repetirlo dice que ya existe;
    3. al poner `"menu.file.open": "Malfermi"` en ese archivo y reiniciar, «Esperanto» sale en el selector; al elegirlo y reiniciar, la barra dice «Malfermi»;
    4. con un `languages/roto.json` inválido, el aviso de arranque lo nombra;
    5. Restablecer devuelve la escala, el zoom y Código primero a los valores de serie.
- [ ] **Step 2:** comprobar que fallan.
- [ ] **Step 3:** implementar.
- [ ] **Step 4:**
  - `cargo test --workspace`, `node --test`, check_scripts y clippy (no debe subir de 14/6/7);
  - `cargo build`;
  - los e2e `preferencias`, `zoom` y `vista`, uno por uno.
- [ ] **Step 5: commit** `shell: Preferencias con escala, zoom, código primero e idiomas de archivo`

### Task 6: e2e de la escala al 160 % y documentación

**Files:**
- Modify:
  - `scripts/e2e/paridad.js`: escenario `escala`;
  - `scripts/e2e/README.md`;
  - `docs/fusion-paridad.md`: las filas de escala, zoom, orden, idiomas externos y barra de título, §3.4 y una sección «Fase 17»;
  - `README.md` y `README.es.md`: una línea sobre los idiomas de archivo.

- [ ] **Step 1:** escenario `escala`:
  - escala 160 con la ventana en su tamaño mínimo;
  - en la barra y en cada menú abierto, ningún botón tiene `getBoundingClientRect()` fuera del `innerWidth`/`innerHeight` de su vista;
  - el panel no tiene desbordamiento horizontal (`scrollWidth <= clientWidth` en su contenedor).
- [ ] **Step 2:** ejecutarlo: `cargo build`, y después `E2E_ONLY=escala`. Si algo se sale, arreglarlo en esta tarea (CSS o medidas de `popup_px`) y volver a ejecutar.
- [ ] **Step 3:** docs. Ningún nombre de producto de terceros. Hay que anotar:
  - la comprobación a mano en Linux (zoom y escala con el AppImage);
  - los pendientes menores que aparezcan en las revisiones de las tareas.
- [ ] **Step 4:** `Grep "Fase 17" docs/fusion-paridad.md`: ninguna fila queda «🔁 Fase 17» sin hacer, salvo lo que se anote como pendiente.
- [ ] **Step 5: commit** `docs: Fase 17 en la paridad y los README; e2e de la escala al 160 %`
