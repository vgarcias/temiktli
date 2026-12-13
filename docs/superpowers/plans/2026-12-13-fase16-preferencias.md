# Fase 16: Preferencias, plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** una ventana Preferencias (secciones a la izquierda) con las opciones de Zahualli que ya
existen en todo o en parte en Temiktli, guardadas en `config.json` y aplicadas al momento.

**Architecture:** las preferencias son un tipo del core, `Prefs`, guardado en `Config.prefs`. Rust
es su único dueño:
- La ventana nueva manda el conjunto entero con `SetPrefs`.
- Rust lo sanea, lo guarda y lo empuja a cada vista:
  - a panel, barra y menú, por `PanelState.prefs`;
  - a la vista de código, con `__code.prefs(json)`;
  - a la ventana, con `__prefs.update(json)`;
  - el tema y el acento, con un JS que Rust genera para cada vista de la aplicación.

La ventana Preferencias es la segunda ventana de tao. La crea el bucle de eventos, porque solo él
tiene el `EventLoopWindowTarget`, cuando `App` lo pide.

**Tech Stack:** Rust 2024 (`temiktli-core`, `temiktli-shell`), wry/tao, HTML+JS sin dependencias en
`assets/`, pruebas JS con `node`, e2e con Playwright (`scripts/e2e/paridad.js`).

**Spec:** `docs/superpowers/specs/2026-12-13-fase16-preferencias-design.md`. Hay que leerla entera
antes de empezar, porque este plan la da por sabida. Boceto aprobado (forma A):
`.superpowers/brainstorm/1135-1797184777/content/preferencias-forma.html`.

## Global Constraints

- Sin crates nuevos.
- **No se cambia ningún comportamiento con los valores por defecto:** con `Prefs::default()`,
  Temiktli hace exactamente lo de hoy. Valores: tabulación 2, letra 13 px y alto de línea 20 px,
  cierre de etiquetas tras `>`, revisión al guardar activada, vista debajo, divisores 0,38 y 0,45,
  y el panel y las 7 secciones visibles.
- El tema y el acento **nunca** tocan la página del usuario en el lienzo. `SetTheme` / `theme`, el
  esquema que ve la página, sigue siendo otra cosa. El tema de la aplicación se llama `ui_theme`.
- **Textos nuevos:**
  - van en los 7 `crates/temiktli-shell/locales/{en,es,fr,pt,de,it,pl}.json`, con
    `python handoff/i18n-tools/add_keys.py crates/temiktli-shell/locales <spec.json>` (la spec, en el
    scratchpad);
  - las claves de la ventana van bajo `prefs.*`, y `prefs` se añade a la lista `blocks` de
    `every_key_used_in_the_code_exists_in_english` y a los prefijos de `webview_keys_exist_in_english`
    (`crates/temiktli-core/src/i18n.rs:439` y `:461-485`);
  - `prefs.html` entra en `SOURCES` (`i18n.rs:402-420`);
  - ningún texto nombra productos de terceros.
- Commits pequeños en español en `main` (`core: …`, `shell: …`, `e2e: …`, `docs: …`), sin push.
- Leer y buscar con Read/Grep. En Bash, `cargo` necesita `export PATH="$HOME/.cargo/bin:$PATH"`.
  Rutas `D:/crafts/Temiktli`.
- Los `.js` de `assets/` se incrustan en un `<script>`, así que no pueden contener el literal de
  apertura de comentario HTML ni una etiqueta de cierre de script (se escriben partidos).
- **Punto de partida (`972f421`):** `cargo test --workspace` da core 264, server_pages 38,
  step_name_text 1 y shell 273.
  - Cada tarea se verifica con `cargo test --workspace`.
  - Al final de la fase, además:
    - `RUSTFLAGS="-D warnings" cargo test --workspace`;
    - clippy sin pasar de core 14, shell bin 6 y bin test 7;
    - `node --test` desde la raíz;
    - `node .superpowers/tools/check_scripts.js crates/temiktli-shell/assets <scratchpad>/chk`.
- **e2e:**
  - comando: `NODE_PATH="$(npm root -g)" E2E_ONLY=<nombres> node scripts/e2e/paridad.js target/debug/temiktli-shell.exe > <scratchpad>/x.log 2>&1`;
  - en la salida, buscar `✘|comprobaciones`;
  - nunca «diálogos», nunca dos escenarios a la vez, y siempre `cargo build` antes.

## Review Focus

1. **Un `config.json` antiguo o con un valor raro** (`"tab_size": "x"`, `"layout": "diagonal"`,
   `"split_below": 3`) no debe hacer perder los recientes, los favoritos ni las demás preferencias.
   Solo vuelve a su valor por defecto el campo malo (Tarea 1: `a_bad_field_falls_back_alone`).
2. **Escribir con letra de 18 px y tabulación 4:** el cursor, el resaltado de la etiqueta pareja,
   los números de línea y el menú de sugerencias deben caer en su sitio, sin la deriva de usar 20 px
   o 2 columnas fijos (Tarea 5: e2e `preferencias`, el punto del cursor tras cambiar la letra).
3. **Cambiar una preferencia mientras se escribe en la vista de código** no debe reponer el texto ni
   mover el cursor: `__code.prefs` no llama a `set` (Tarea 5: e2e, escribir, cambiar la tabulación
   y comprobar que el texto sigue igual).
4. **Ocultar las 7 secciones, o el panel, y reiniciar:** la aplicación arranca sin panel y se puede
   recuperar desde Vista → Panel lateral (Tarea 6: `boxes_without_panel_give_its_width_away` y e2e).
5. **Un acento ilegible** (`#ffff00` sobre fondo claro) se guarda tal cual y se pinta corregido
   (Tarea 4: `accent_is_corrected_until_it_reads`).

---

### Task 1: core — el tipo `Prefs`, leído con tolerancia

**Files:**
- Create: `crates/temiktli-core/src/prefs.rs`
- Modify: `crates/temiktli-core/src/lib.rs` (`pub mod prefs;`)
- Modify: `crates/temiktli-shell/src/config.rs` (campo `prefs`)
- Test: `#[cfg(test)]` de `prefs.rs` y de `config.rs`

**Interfaces:**
- Produces (`temiktli_core::prefs`):
  ```rust
  pub const SECTIONS: [&str; 7] = ["props", "dom", "styles", "insert", "assets", "files", "history"];
  #[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
  pub struct Prefs {
      pub ui_theme: String,           // "system" | "light" | "dark"           — "system"
      pub accent: Option<String>,     // "#rrggbb"                             — None (el de theme.css)
      pub new_file_eol: Option<String>, // "crlf" | "lf" | "cr"                — None (CRLF en Windows, LF fuera)
      pub review_on_save: Option<bool>, // None = sin migrar (vale true)
      pub code_font_size: u8,         // 9..=24                                — 13
      pub tab_size: u8,               // 1..=8                                 — 2
      pub use_tabs: bool,             //                                       — false
      pub wrap: Option<bool>,         // None = sin migrar (vale false)
      pub line_numbers: bool, pub coloring: bool, pub match_tags: bool,   // true
      pub close_tags: String,         // "never" | "slash" | "open"            — "open"
      pub auto_quotes: bool, pub auto_braces: bool, pub hints: bool, pub abbreviations: bool, // true
      pub css_use_tabs: bool,         // false
      pub css_indent: u8,             // 1..=8                                 — 2
      pub css_blank_line: bool,       // false
      pub layout: String,             // "below" | "side" | "code" | "canvas"  — "below"
      pub split_below: f64,           // 0.15..=0.75                           — 0.38
      pub split_side: f64,            // 0.15..=0.75                           — 0.45
      pub show_panel: bool,           // true
      pub hidden_sections: Vec<String>, // subconjunto de SECTIONS, sin repetir — []
      pub show_snippets: bool,        // true
  }
  impl Default for Prefs { … }        // los valores de arriba
  impl Prefs {
      /// Cada campo válido de `v` se toma; uno ausente, de otro tipo o fuera de rango queda por defecto.
      pub fn from_value(v: &serde_json::Value) -> Prefs;
      /// La sangría de código: "\t" o `tab_size` espacios.
      pub fn indent_unit(&self) -> String;
      /// La sangría del CSS que escribe Temiktli: "\t" o `css_indent` espacios.
      pub fn css_unit(&self) -> String;
      pub fn review_on_save(&self) -> bool;   // unwrap_or(true)
      pub fn wrap(&self) -> bool;             // unwrap_or(false)
  }
  pub fn lenient<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Prefs, D::Error>; // Value → from_value
  ```
- Produces (`config.rs`): `Config.prefs: Prefs` con
  `#[serde(default, deserialize_with = "temiktli_core::prefs::lenient")]`.

- [ ] **Step 1: escribir las pruebas que fallan**
  - `defaults_are_todays_behaviour`: `Prefs::default()` tiene `tab_size == 2`, `code_font_size == 13`,
    `close_tags == "open"`, `review_on_save() == true`, `wrap() == false`, `layout == "below"`,
    `split_below == 0.38`, `split_side == 0.45`, `hidden_sections` vacío, `indent_unit() == "  "` y
    `css_unit() == "  "`.
  - `a_bad_field_falls_back_alone`: `from_value(json!({"tab_size":"x","use_tabs":true,"layout":"diagonal","split_below":3,"css_indent":0,"code_font_size":30,"hidden_sections":["dom","dom","nope"],"accent":"rojo"}))`
    da `tab_size 2`, `use_tabs true`, `layout "below"`, `split_below 0.38`, `css_indent 2`,
    `code_font_size 13`, `hidden_sections ["dom"]` y `accent None`.
  - `use_tabs_gives_a_tab_unit`: con `use_tabs: true`, `indent_unit() == "\t"`; con `css_use_tabs`,
    `css_unit() == "\t"`.
  - En `config.rs`, `prefs_live_with_recent_and_favorites`:
    - un `config.json` con `recent`, `favorites` y un `prefs` con un campo malo conserva `recent` y
      `favorites`, y solo pierde el campo malo;
    - un archivo sin `prefs` da `Prefs::default()`;
    - guardar y volver a leer devuelve lo mismo.
- [ ] **Step 2:** `cargo test -p temiktli-core prefs` y `cargo test -p temiktli-shell config` deben
  FALLAR, porque `prefs` no existe.
- [ ] **Step 3:** implementar `prefs.rs`. `from_value` lee campo a campo con `v.get(name)` y comprueba
  el tipo y el rango. El acento vale si cumple `^#[0-9a-fA-F]{6}$`, y se comprueba a mano, sin
  regex. Después añadir el campo a `Config`.
- [ ] **Step 4:** las dos órdenes pasan, y `cargo test --workspace` también.
- [ ] **Step 5: commit** `core: el tipo Prefs, que se lee campo a campo y nunca hace perder la configuración`

### Task 2: shell — `App.prefs`, el mensaje `SetPrefs` y el reparto a las vistas

**Files:**
- Modify: `crates/temiktli-core/src/protocol.rs` (variantes nuevas y `PanelState.prefs`)
- Modify: `crates/temiktli-shell/src/main.rs` (`App`, `handle`, `state()`, arranque ~7380-7577)
- Test: módulo de pruebas de `main.rs` y `crates/temiktli-core/src/lib.rs` (deserialización)

**Interfaces:**
- Consumes: `Prefs`, `Prefs::from_value` (Tarea 1).
- Produces:
  ```rust
  // FromWebview
  SetPrefs { prefs: serde_json::Value },   // el conjunto entero; Rust lo pasa por from_value
  ResetPrefs,
  OpenPreferences,
  ClosePreferences,
  /// Lo que la vista guardaba antes en localStorage; solo se usa si `Prefs` aún no lo tiene.
  LegacyPrefs { #[serde(default)] wrap: Option<bool>, #[serde(default)] auto_review: Option<bool> },
  // PanelState
  pub prefs: Prefs,
  // App
  prefs: Prefs,
  prefs_view: Option<WebView>,       // el webview de la ventana Preferencias, si está abierta
  want_prefs_window: bool,           // lo lee y lo limpia el bucle (Tarea 3)
  fn set_prefs(&mut self, p: Prefs)  // sanea, guarda (load → cambia prefs → save), aplica y empuja
  fn push_prefs(&self)               // __code.prefs(json), __prefs.update(json) y el JS del tema (Tarea 4)
  fn save_prefs(&mut self)           // como set_language: sin config_path, status `status.prefs_no_storage`
  ```
- `set_prefs` también hace:
  - `self.auto_review = p.review_on_save()`;
  - si `p.layout` o los divisores cambian: `set_arrangement(Arrangement::parse(&p.layout))` y
    `self.fractions = Fractions { below: p.split_below, side: p.split_side }`.
- Al arrancar: `App.prefs = cfg.prefs`, y `arrangement`, `fractions` y `auto_review` salen de ellas.
  Eso sustituye `Arrangement::Below` (main.rs:7545 y 7455), `Fractions::default()` (7560) y
  `auto_review: true` (7568).
- `LegacyPrefs`: si `prefs.wrap.is_none()` y llega `wrap`, se guarda; lo mismo con `auto_review` y
  `review_on_save`. Si no llega nada y el campo sigue en `None`, se queda en `None`.

- [ ] **Step 1: pruebas que fallan**
  - En `lib.rs`: deserializan `{"type":"SetPrefs","prefs":{"tab_size":4}}`,
    `{"type":"LegacyPrefs","wrap":true}` y `{"type":"OpenPreferences"}`.
  - En `main.rs`:
    - `set_prefs_sanitizes_saves_and_moves_the_layout`: con un `App` de prueba (como los que ya
      construyen las pruebas de `boxes`/estado) y `config_path` temporal, `SetPrefs` con
      `{"layout":"side","split_side":0.6,"tab_size":0}` deja `arrangement == Side`,
      `fractions.side == 0.6` y `prefs.tab_size == 2`, y el `config.json` escrito lo contiene.
    - `legacy_prefs_only_fill_what_is_missing`: un `wrap: Some(false)` ya guardado no lo pisa un
      `LegacyPrefs { wrap: Some(true) }`.

    Si construir `App` en una prueba no es posible, extraer `fn apply_prefs(prev: &Prefs, next: Prefs)
    -> (Prefs, Option<Arrangement>, Option<Fractions>)` como función pura y probar esa.
- [ ] **Step 2:** comprobar que fallan.
- [ ] **Step 3: implementar**
  - `state()` rellena `prefs`.
  - Al cambiar `arrangement` o `fractions` desde la barra (`SetLayout`) o el divisor
    (`pointer_button` al soltar), se copian a `self.prefs` y se guardan con `save_prefs`.
  - `ResetPrefs` hace `set_prefs(Prefs::default())`, pero conserva `wrap` y `review_on_save` en
    `Some(valor por defecto)` para que no se vuelvan a migrar.
- [ ] **Step 4:** `cargo test --workspace` pasa.
- [ ] **Step 5: commit** `shell: las preferencias viven en Rust, se guardan y recuerdan la disposición`

### Task 3: shell — la ventana Preferencias

**Files:**
- Create: `crates/temiktli-shell/assets/prefs.html`
- Modify: `crates/temiktli-shell/src/main.rs`:
  - `include_str!` y `prefs_page()` = `with_i18n`;
  - creación de la ventana en `run()`;
  - `WindowEvent` con `window_id`.
- Modify:
  - `assets/popup.html`: Archivo → Preferencias…, con `data-msg="OpenPreferences"` y `<kbd>Ctrl+,</kbd>`;
  - el atajo Ctrl+, en `editor-inject.js:620-631`, `panel.html:1655`, `toolbar.html:224`,
    `popup.html:1386` (antes `close()`) y `code.html:841` (antes `flush()`).
- Modify: `crates/temiktli-core/src/i18n.rs` (`SOURCES`, `blocks` y prefijos, con `prefs`)
- Modify: los 7 locales (claves `prefs.*` y `menu.file.preferences`)
- Test: pruebas de `main.rs` (cadenas en el HTML, como las de `POPUP_HTML_SRC`)

**Interfaces:**
- Consumes: `OpenPreferences`, `ClosePreferences`, `SetPrefs`, `ResetPrefs`, `push_prefs`,
  `want_prefs_window` y `prefs_view` (Tarea 2).
- Produces:
  - `window.__prefs = { update(json) }` en `prefs.html`;
  - en `run()`, un `Option<Window>` local para la ventana Preferencias.
- Ciclo de vida:
  - Tras `app.handle(msg)`, si `app.want_prefs_window`:
    - si la ventana ya existe, `set_focus()`;
    - si no, la crea: `WindowBuilder` con título `t("prefs.title")`, tamaño interior 720×520,
      mínimo 560×400 y `with_parent_window` / `owner` de la principal donde tao lo permita en Windows.
  - Su webview se construye con `webview_builder()`, `with_html(prefs_page())` y el mismo `forward`.
  - Se guarda en `app.prefs_view` y se llama a `app.push_prefs()`.
  - `ClosePreferences`, o `WindowEvent::CloseRequested` de su `window_id`, cierran la ventana:
    `prefs_view = None` y se suelta la `Window`.
  - Cerrar la principal termina el programa, como hoy.
- Las pruebas e2e encuentran la vista por `#prefs-sections`.
- **Forma A:**
  - `<nav id="prefs-sections" role="tablist" aria-orientation="vertical">` con 5 `role="tab"`:
    general, code, css, view y panels;
  - un `role="tabpanel"` por sección;
  - las flechas recorren las pestañas y Esc manda `ClosePreferences`;
  - al pie, `#prefs-reset`, que pide confirmación dentro de la propia página (no un `confirm()` del
    navegador) antes de mandar `ResetPrefs`.
- **Controles:** cada uno tiene `data-pref="<campo de Prefs>"`. Al cambiar, la página compone el
  objeto entero a partir del último estado recibido y manda `SetPrefs`.
- **Idioma:** la sección General lleva un `<select data-lang>` con «Como el sistema» y
  `__i18n.dict['$languages']`, que manda `SetLanguage`. El submenú Vista → Idioma se quita de
  `popup.html` (`data-sub="language"`, `#sub-language`, `buildLanguageMenu` y la entrada de
  `SUBMENUS`), y la prueba `the_language_setting_travels_in_the_state_and_the_menu_sends_it_back`
  (main.rs:5869-5875) pasa a comprobar `prefs.html`.
- **Sin carpeta de datos:** la ventana muestra un aviso `prefs.no_storage` cuando
  `PanelState.status` es `status.prefs_no_storage`. Para que la ventana lo sepa, Rust añade a lo que
  le manda el campo `storage: bool`.

- [ ] **Step 1: pruebas que fallan** (cadenas y comportamiento comprobable sin ventana)
  - `the_preferences_window_has_its_sections_and_controls`: `PREFS_HTML_SRC` contiene los 5
    `data-section`, un `data-pref` por cada campo de `Prefs` salvo `layout` y `hidden_sections`
    (estos van por `data-value` y `data-section-toggle`), `type: 'SetPrefs'`, `type: 'ResetPrefs'`
    y `type: 'ClosePreferences'`.
  - `every_view_opens_preferences_with_ctrl_comma`: `editor-inject.js`, `panel.html`,
    `toolbar.html`, `popup.html` y `code.html` contienen `e.key === ','` junto a
    `type: 'OpenPreferences'`.
  - `the_language_moved_to_preferences`: `POPUP_HTML_SRC` ya no contiene `data-sub="language"`, y
    `PREFS_HTML_SRC` contiene `type: 'SetLanguage'`.
- [ ] **Step 2:** comprobar que fallan.
- [ ] **Step 3: implementar**
  - Para la creación de la ventana, `event_loop.run(move |event, target, flow|`: el `target` es el
    que admite `WindowBuilder::build`.
  - Ampliar `popup_px` si el menú Archivo crece.
  - Claves en los 7 idiomas:
    - `prefs.title`, `prefs.sections.{general,code,css,view,panels}`;
    - una por control, `prefs.<campo>` (más `_title` si hace falta explicación);
    - los valores de los desplegables: `prefs.theme_system|light|dark`, `prefs.eol_crlf|lf|cr`,
      `prefs.close_never|slash|open`, `prefs.layout_below|side`;
    - `prefs.reset`, `prefs.reset_confirm`, `prefs.no_storage` y `prefs.accent_adjusted`;
    - `menu.file.preferences` y `status.prefs_no_storage`;
    - quitar `menu.view.language`, `menu.view.language_title` y `menu.view.language_system`, si
      nada más los usa. `status.language_*` se quedan.
- [ ] **Step 4:** `cargo test --workspace` pasa (incluidas las pruebas de i18n). Después,
  `cargo build` y probar a mano con la app que Ctrl+, abre la ventana, que una segunda vez la trae
  al frente, que Esc la cierra y que la ✕ la cierra.
- [ ] **Step 5: commit** `shell: ventana Preferencias (Archivo → Preferencias…, Ctrl+,), con el idioma`

### Task 4: shell — tema de la aplicación y color de acento

**Files:**
- Create: `crates/temiktli-shell/src/accent.rs`
- Modify: `crates/temiktli-shell/assets/theme.css`
- Modify: `crates/temiktli-shell/src/main.rs` (`with_i18n` / páginas, `push_prefs`)
- Test: `#[cfg(test)]` de `accent.rs` y de `main.rs`

**Interfaces:**
- Consumes: `Prefs.ui_theme` y `Prefs.accent` (Tarea 1), `push_prefs` (Tarea 2).
- Produces:
  ```rust
  pub struct AccentColors { pub light: String, pub on_light: String, pub dark: String, pub on_dark: String, pub adjusted: bool }
  /// Colores del acento para cada tema: cada uno con contraste ≥ 4,5 contra el `--bg` de su tema
  /// (claro y oscuro, los de theme.css) y su texto encima ≥ 4,5. `adjusted` si hubo que corregir.
  pub fn accent_colors(hex: &str) -> AccentColors;
  /// JS que pone `data-theme` en <html> y, si hay acento, las cuatro variables. `ui_theme` "system" quita el atributo.
  pub fn theme_js(prefs: &Prefs) -> String;
  ```
- `theme.css`:
  - el bloque `@media (prefers-color-scheme: dark)` se aplica también con
    `:root[data-theme="dark"]`, y no se aplica con `:root[data-theme="light"]`. Hay que duplicar
    el bloque de variables oscuras bajo `:root[data-theme="dark"]` y envolver la media query en
    `:root:not([data-theme="light"])`;
  - `color-scheme` sigue a `data-theme`;
  - el acento se pinta con `--accent` y `--on-accent` (theme.css:31-32 y 69-70). Si hay acento, Rust
    escribe en `:root` las variables `--accent-l`, `--on-accent-l`, `--accent-d` y `--on-accent-d`,
    y `theme.css` las usa con `var(--accent-l, #0968c6)`.
- **Sin parpadeo al arrancar:** `with_i18n` añade al principio del HTML el `theme_js` de las
  preferencias leídas al arrancar. Para eso, `with_i18n` pasa a recibir `&Prefs`. `push_prefs` hace
  `eval(theme_js)` en panel, barra, código, menú y la ventana Preferencias.
- **El lienzo no lo recibe.** Si `editor-inject.js` pinta el recuadro de selección con su propio
  color de acento, se le pasa solo el acento, con `window.__tkAccent = '#…'`. Si no, nada.

- [ ] **Step 1: pruebas que fallan**
  - `accent_is_corrected_until_it_reads`:
    - `accent_colors("#ffff00")` da `adjusted == true` y `contrast(light, "#ffffff") >= 4.5`, con
      `contrast` como función de prueba (luminancia relativa WCAG);
    - `accent_colors("#0968c6").adjusted == false`.
  - `theme_js_sets_or_clears_the_attribute`:
    - con `"dark"` contiene `dataset.theme='dark'`;
    - con `"system"` contiene `removeAttribute('data-theme')`;
    - sin acento no contiene `--accent-l`.
  - `the_dark_variables_also_follow_data_theme`: `THEME_CSS` contiene `:root[data-theme="dark"]` y
    `:root:not([data-theme="light"])`.
- [ ] **Step 2:** comprobar que fallan.
- [ ] **Step 3:** implementar. Las fórmulas son las de luminancia relativa y contraste de WCAG 2.x.
  La corrección baja la luminosidad, sin cambiar el tono, en el tema claro, y la sube en el oscuro,
  en pasos del 2 % hasta llegar a 4,5. `on_*` es `#ffffff` o `#000000`, el que más contraste dé.
- [ ] **Step 4:** `cargo test --workspace` pasa. Después, `cargo build`, abrir Preferencias, poner
  Oscuro y comprobar a mano que barra, panel, código, menú y la ventana se oscurecen y la página
  del lienzo no.
- [ ] **Step 5: commit** `shell: tema de la aplicación y color de acento, legible en los dos temas`

### Task 5: shell — la vista de código obedece a las preferencias

**Files:**
- Modify: `crates/temiktli-shell/assets/code.html`
- Modify: `crates/temiktli-shell/assets/complete.js` (cierre al escribir `</`)
- Modify: `crates/temiktli-shell/assets/codeops.js` (pares de llaves)
- Modify: `crates/temiktli-shell/src/main.rs` (`push_prefs` y `ExpandAbbreviation` con la unidad)
- Modify: `scripts/e2e/paridad.js` (escenario nuevo `preferencias`; esta tarea crea su primera mitad)
- Test: `complete.test.js`, `codeops.test.js` y e2e

**Interfaces:**
- Consumes: `__code.prefs(json)` empujado por `push_prefs` (Tarea 2), con los campos de `Prefs`.
- Produces:
  ```js
  // complete.js
  htmlComplete.closingAfterSlash(textBefore) // → el nombre a completar tras "</" (p. ej. "div>") o null
  // codeops.js
  codeOps.pairFor(ch)                        // '{'→'}', '['→']', '('→')', otro → null
  // code.html
  window.__code.prefs(p)                     // aplica sin tocar el texto ni la selección
  ```
- **Lo que aplica `__code.prefs(p)`:**
  - **Letra y alto de línea:**
    - `LINE_H = Math.round(p.code_font_size * 20 / 13)` (13 → 20);
    - `font-size` y `line-height` del selector `.mono, #hl, #src, #gn, #mk` (code.html:44-49) se
      fijan con una variable CSS `--code-font` / `--code-line` en `body`;
    - `LINE_H` (code.html:216) pasa de `const` a `let`;
    - el ancho de carácter de `probe` se vuelve a medir;
    - después, `lineNumbers()`, `measure()` y `paint()`.
  - **Tabulación:**
    - `tab-size` sale de `p.tab_size`;
    - `UNIT = p.use_tabs ? '\t' : ' '.repeat(p.tab_size)` sustituye los `'  '` de code.html:450,
      455, 478, 502 y 505;
    - el patrón de quitar sangría pasa a ser
      `new RegExp('^( {1,' + p.tab_size + '}|\\t)')`;
    - el avance visual de `\t` en `caretXY` (code.html:384) usa `p.tab_size`.
  - **Ajuste de línea:** `setWrap(p.wrap)` sin guardar en `localStorage`. La casilla `#wrap` manda
    `SetPrefs` con `wrap` cambiado. Al arrancar ya no se lee `tk-wrap-code` (code.html:1010-1012):
    en su lugar, después de `Ready`, la vista manda
    `LegacyPrefs { wrap: localStorage 'tk-wrap-code' === '1' ? true : (=== '0' ? false : null) }`.
  - **Números de línea:** `body.no-gutter` oculta `.gutter`, y la posición de `#src` no deja hueco.
  - **Coloreado:** sin él, `paint()` pone el texto escapado sin clases y el texto se ve con el color
    normal. Las marcas (`#mk`) siguen funcionando.
  - **Resaltar la etiqueta pareja:** sin ella, `updatePair()` termina sin marcar y llama a
    `dropPair()`.
  - **Cerrar etiquetas:**
    - `"open"`: lo de hoy;
    - `"never"`: `autoClose()` no actúa;
    - `"slash"`: al escribir `/` justo tras `<`, se inserta lo que diga `closingAfterSlash`, como un
      solo paso de deshacer (el mismo método que usa hoy `autoClose`).
  - **Comillas:** sin `auto_quotes`, `pairQuote` no se llama.
  - **Llaves:**
    - con `auto_braces`, al teclear `{`, `[` o `(` sin modificadores se inserta el par con el
      cursor en medio, de la misma forma que `pairQuote`: un solo deshacer, y nada si
      `e.isComposing`;
    - si el siguiente carácter es el cierre que se teclea, se salta en lugar de duplicarlo;
    - la expansión de `{|}` con Intro sigue igual.
  - **Sugerencias:** sin `hints`, `updatePopup` no abre `#ac`. Ctrl+Espacio tampoco.
  - **Abreviaturas:** sin `abbreviations`, Tab no llama a `askExpansion`.
- **Rust:** `ExpandAbbreviation` sigue recibiendo `unit` de la vista, que ahora es `UNIT`. No hay
  nada que cambiar en `expansion_reply`, salvo comprobar que admite `"\t"`.
- `__code.prefs` se empuja en el `Ready` de la vista de código, después de `set`, y en cada
  `set_prefs`.

- [ ] **Step 1: pruebas que fallan**
  - `complete.test.js`:
    - `closingAfterSlash('<div><p>a<')` da `'p>'`;
    - con `'<div>a<'` da `'div>'`;
    - con `'a<'` da `null`;
    - con `'<br><'` da `null`, porque `br` es una etiqueta vacía.
  - `codeops.test.js`: `pairFor('{') === '}'`, `pairFor('(') === ')'` y `pairFor('a') === null`.
  - e2e `preferencias`, primera mitad, en `scripts/e2e/paridad.js` y registrado en la lista de
    paridad.js:2400:
    1. abrir Preferencias con Ctrl+, desde la vista de código; aparece la vista con
       `#prefs-sections`;
    2. poner la tabulación en 4: Tab en la vista de código inserta 4 espacios;
    3. con «usar tabuladores», Tab inserta `\t`;
    4. letra 18: tras escribir `<p>` al final de una línea, el `#ac` o la caja de la etiqueta pareja
       queda a menos de 4 px de donde dice `caretXY`;
    5. escribir `abc` en la vista de código y cambiar la tabulación: el texto sigue siendo el mismo
       y la selección no se movió;
    6. desmarcar Números de línea: `.gutter` no es visible;
    7. cerrar etiquetas «Al escribir `</`»: escribir `<div>x</` deja `<div>x</div>`;
    8. llaves: `{` deja `{}` con el cursor dentro, y Ctrl+Z lo quita todo.
- [ ] **Step 2:** comprobar que fallan: `node crates/temiktli-shell/assets/complete.test.js`,
  `codeops.test.js` y el e2e.
- [ ] **Step 3:** implementar.
- [ ] **Step 4:**
  - `node --test` y `cargo test --workspace` pasan;
  - `cargo build`;
  - e2e `preferencias` en verde, y después, uno por uno, `código`, `insertar` y `página` siguen
    verdes, con los valores por defecto sin cambios.
- [ ] **Step 5: commit** `shell: la vista de código sigue las preferencias (letra, tabulación, ajuste, números, color, cierres, sugerencias)`

### Task 6: shell — vista, paneles y revisar al guardar

**Files:**
- Modify: `crates/temiktli-shell/src/main.rs` (`boxes`, `layout`, `relayout`, `PANEL_WIDTH_LOGICAL`)
- Modify: `crates/temiktli-shell/assets/panel.html` (secciones ocultas)
- Modify: `crates/temiktli-shell/assets/toolbar.html` (botón Snippets)
- Modify: `crates/temiktli-shell/assets/popup.html`:
  - casilla Vista → Panel lateral;
  - `autorev` lee y escribe la preferencia (popup.html:1133-1141);
  - `LegacyPrefs` con `tk-auto-review`.
- Modify: los 7 locales (`menu.view.panel`, `status.section_shown`)
- Modify: `scripts/e2e/paridad.js` (segunda mitad de `preferencias`)
- Test: pruebas de `boxes` en `main.rs` y e2e

**Interfaces:**
- Consumes: `PanelState.prefs` (Tarea 2) y `SECTIONS` (Tarea 1).
- Produces:
  - `fn boxes(size, scale, viewport, arrangement, frac, panel_logical: f64) -> Zones`: con
    `panel_logical == 0.0`, la zona del panel tiene ancho 0 y el lienzo y el código se reparten
    todo. Hoy se pasa `PANEL_WIDTH_LOGICAL` siempre; ahora se pasa `0.0` si
    `!prefs.show_panel || prefs.hidden_sections.len() == 7`. Las mismas reglas valen para
    `fraction_at`, `layout` y `popup_px`.
  - `relayout` oculta el webview del panel (`set_visible(false)`) cuando no hay panel.
  - `panel.html`:
    - en `update(s)`, cada `section[data-sec]` lleva `hidden` si está en
      `s.prefs.hidden_sections`;
    - si el foco estaba dentro de una sección que se oculta, pasa al `.sec-toggle` de la siguiente
      sección visible.
  - Lo que hoy lleva a una sección (`SelectInTree`, revelar el paso del Historial, Insertar
    desde el menú) muestra la sección si está oculta. Para eso, Rust la quita de
    `hidden_sections`, guarda, y pone `status.section_shown` con el nombre traducido de la sección
    (`panel.<sec>`, las claves que ya usa el título de cada sección).
  - `toolbar.html`: `[data-menu="snippets"]` lleva `hidden` si `!s.prefs.show_snippets`.
  - `popup.html`:
    - en `#m-view`, una casilla `#panel-toggle` con `data-i18n="menu.view.panel"` que manda
      `SetPrefs` con `show_panel` cambiado;
    - `autorev` refleja `s.prefs.review_on_save` (con `null` vale `true`) y al cambiar manda
      `SetPrefs`;
    - el reenvío de `SetAutoReview` al arrancar (popup.html:1404) se sustituye por
      `LegacyPrefs { auto_review }`, leído de `tk-auto-review`;
    - `SetAutoReview` sigue existiendo y actualiza `prefs.review_on_save`.

- [ ] **Step 1: pruebas que fallan**
  - `boxes_without_panel_give_its_width_away`:
    - con `panel_logical = 0.0`, la zona del panel tiene ancho 0 y lienzo + código + divisor ocupan
      el ancho entero, en las 4 disposiciones;
    - con `PANEL_WIDTH_LOGICAL`, el resultado es idéntico al de hoy: las pruebas existentes de
      main.rs:5977-6104 pasan sin cambios, salvo añadir el argumento.
  - e2e `preferencias`, segunda mitad:
    1. ocultar DOM: `section[data-sec="dom"]` está oculta;
    2. ocultar las 7: el panel no es visible (su ancho en `boxes` es 0) y Vista → Panel lateral
       sigue marcada;
    3. tema Oscuro: en la barra, `getComputedStyle(document.documentElement).colorScheme` contiene
       `dark`, y en el lienzo `matchMedia('(prefers-color-scheme: dark)')` no cambia;
    4. vista Al lado y divisor al 60 %: tras cerrar y relanzar la app, la vista sigue al lado y
       `config.json` lleva `split_side 0.6`;
    5. restablecer: las secciones y el panel vuelven, la tabulación vuelve a 2 y el tema a «Como el
       sistema»;
    6. sin preferencias, con un `tk-auto-review = '0'` puesto en el `localStorage` del menú antes
       del primer arranque: después, el `config.json` tiene `review_on_save: false`.
- [ ] **Step 2:** comprobar que fallan.
- [ ] **Step 3:** implementar.
- [ ] **Step 4:**
  - `cargo test --workspace` pasa;
  - `cargo build`;
  - e2e `preferencias` completo, y después `vista`, `página`, `arbol-dom`, `historial` e `insertar`,
    uno por uno.
- [ ] **Step 5: commit** `shell: Preferencias decide la vista dividida, los paneles visibles y la revisión al guardar`

### Task 7: core y shell — la sangría del CSS que se escribe y el fin de línea de los archivos nuevos

**Files:**
- Modify: `crates/temiktli-core/src/css.rs` (`add_rule` 324-361 y `add_decl` 236-266)
- Modify: `crates/temiktli-shell/src/main.rs`:
  - llamadas del diseñador CSS (`add_css_rule` 1795, `set_decl`, `edit_sheet`);
  - Externalizar (2865-2935);
  - la creación de archivos nuevos que hoy usa el fin de línea por defecto.
- Test: `#[cfg(test)]` de `css.rs`, y pruebas de `main.rs`/`eol.rs`

**Interfaces:**
- Consumes: `Prefs::css_unit`, `css_blank_line` y `new_file_eol` (Tarea 1).
- Produces:
  ```rust
  // css.rs
  #[derive(Clone, Debug, PartialEq)]
  pub struct CssStyle { pub unit: String, pub blank_line: bool }
  impl Default for CssStyle { fn default() -> Self { CssStyle { unit: "  ".into(), blank_line: false } } }
  ```
  - `add_rule` y `add_decl` reciben `style: &CssStyle` como último argumento.
  - Solo usan la unidad **cuando hoy escriben `"  "` fijo**: css.rs:243, 339 (el `unwrap_or`) y 352.
    Cuando heredan la sangría del archivo, siguen heredándola.
  - `blank_line`: una regla nueva de nivel superior se separa de la anterior con una línea en blanco
    (`{eol}{eol}`), si la anterior no la tiene ya.
  - `App` construye `CssStyle` desde `self.prefs` al llamar.
- **Fin de línea de los archivos nuevos:**
  - `fn default_eol(prefs: &Prefs) -> Eol` en `eol.rs`: `new_file_eol` "crlf"/"lf"/"cr", o el de
    la plataforma si es `None`;
  - sustituye al fin de línea por defecto que hoy usan:
    - las pestañas nuevas sin archivo (`new_text_buf(..., eol)`, main.rs:1262);
    - los documentos nuevos (Nuevo, Nuevo desde plantilla);
    - el `.js` de Externalizar.

- [ ] **Step 1: pruebas que fallan**
  - `css.rs`, `a_new_rule_uses_the_chosen_unit`: en una hoja vacía, `add_rule` con
    `CssStyle { unit: "\t".into(), .. }` escribe la declaración sangrada con `\t`.
  - `css.rs`, `a_file_with_its_own_indent_keeps_it`: en una hoja sangrada con 4 espacios,
    `add_decl` con unidad `"\t"` sigue sangrando con 4.
  - `css.rs`, `blank_line_separates_top_level_rules`: con `blank_line: true`, entre la última regla y
    la nueva queda exactamente una línea vacía.
  - `css.rs`, `default_style_is_todays_output`: los resultados de las pruebas existentes de `add_rule`
    y `add_decl` no cambian con `CssStyle::default()`.
  - `eol.rs`, `new_files_take_the_preferred_eol`: `default_eol` con "lf" da `Eol::Lf`, y con `None`
    da el de la plataforma.
- [ ] **Step 2:** comprobar que fallan.
- [ ] **Step 3:** implementar y actualizar todos los llamadores (`cargo build` los lista).
- [ ] **Step 4:** `cargo test --workspace` pasa. Después, `cargo build` y los e2e `página`,
  `externalizar`, `propiedades` y `fines`, uno por uno.
- [ ] **Step 5: commit** `core: el CSS nuevo usa la sangría elegida; los archivos nuevos, el fin de línea elegido`

### Task 8: docs — paridad, README de e2e y README

**Files:**
- Modify: `docs/fusion-paridad.md`:
  - fila 145 (Preferencias): pasa a «✅ Fase 16 (General, Código, CSS, Vista, Paneles); escala,
    zoom, orden de la vista dividida e idiomas externos: Fase 17»;
  - fila 146 (Tema / acento): ✅ Fase 16;
  - fila 88 (Disposición): «se guarda» ✅;
  - §3.4: el grupo Preferencias queda hecho en parte y la Fase 17 queda pendiente;
  - una sección «Fase 16» al estilo de las anteriores.
- Modify: `scripts/e2e/README.md` (escenario `preferencias`, en la lista)
- Modify: `README.md` y `README.es.md` (una línea: «Preferences (Ctrl+,)» y «Preferencias (Ctrl+,)»,
  en la lista de funciones, si existe)

- [ ] **Step 1:** hacer los cambios. Ningún texto nombra productos de terceros.
- [ ] **Step 2:** comprobar que la paridad no deja ninguna fila con «Sin fase» que esta fase cierra:
  `Grep "Sin fase" docs/fusion-paridad.md`.
- [ ] **Step 3: commit** `docs: Fase 16 (Preferencias) en la paridad y los README`
