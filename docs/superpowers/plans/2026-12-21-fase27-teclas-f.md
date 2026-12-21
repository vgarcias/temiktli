# Fase 27 — Teclas F: plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** las teclas F de Dreamweaver/Zahualli para paneles y órdenes, iguales en todas las vistas.

**Architecture:** una regla JS `assets/fkeys.js` (como `zoom-key.js`) convierte el `keydown` en un mensaje `FromWebview`; Rust la inyecta en cada webview y atiende cuatro mensajes nuevos. El panel gana `__panel.showSection(name)` y la barra `__toolbar.openMenuNamed(name)`.

**Tech Stack:** Rust (`temiktli-core::protocol`, `temiktli-shell`), JS de los webviews, node para la regla, e2e con puppeteer (`scripts/e2e/paridad.js`).

**Spec:** `docs/superpowers/specs/2026-12-21-fase27-teclas-f-design.md`

## Global Constraints

- `cargo` no está en el PATH de Bash: `export PATH="/c/Users/v_gar/.cargo/bin:$PATH"`. `cargo build` sin warnings.
- Comentarios, textos y commits en español. Toda clave nueva de idioma va en los 7 `locales/*.json` (la prueba exige las mismas claves que `en.json`) con sangría de 2 espacios.
- La tabla de teclas del spec es exacta: F1 Ayuda, F4 panel, F5 actualizar, F8 Archivos, Ctrl+F2 Insertar, Ctrl+F3 Propiedades, Ctrl+F7 DOM, Mayús+F11 Estilos, Mayús+F9 Fragmentos, F12 vista previa. «Ctrl» es `ctrlKey || metaKey`; con Alt nada es tecla F.
- Una tecla de sección nunca pliega la sección (opción A del usuario).
- `reveal_section` no cambia (no enciende el panel; la prueba de `main.rs` que lo vigila sigue).

## Review Focus

- Pulsar F8 con el foco en un campo de texto del panel (renombrar, filtro): la tecla funciona y el campo no se rompe. → e2e de la Tarea 4.
- Ctrl+F7 con DOM oculto en Preferencias y el panel apagado: el panel se enciende, DOM aparece desplegada y recibe el árbol (`SetDomOpen`). → prueba de Rust (Tarea 2) y e2e.
- F4 dos veces vuelve al estado inicial y lo guarda en `config.json`. → e2e.
- F5 con cambios sin guardar: no se pierde nada (solo recarga el lienzo desde el documento en memoria). → e2e.
- Un nombre de sección o de menú desconocido en el mensaje: se ignora sin pánico. → prueba de Rust.

---

### Task 1: La regla `fkeys.js`

**Files:**
- Create: `crates/temiktli-shell/assets/fkeys.js`
- Create: `scripts/e2e/fkeys.test.js` (junto a `zoom-key.test.js`, mismo estilo: `new Function('return ' + src)()`)

**Interfaces:**
- Produces: `fkeys.js` es una expresión `(e) => msg | false | null`: un objeto mensaje (`{type: …}`) si la tecla es una orden; `false` si hay que tragarse la tecla sin mandar nada; `null` si no es asunto suyo. Mensajes: `{type:'OpenMenuByKey', name:'help'|'snippets'}`, `{type:'TogglePanel'}`, `{type:'RefreshView'}`, `{type:'ShowSection', section:'files'|'insert'|'props'|'dom'|'styles'}`, `{type:'PreviewInBrowser'}`.

- [ ] **Step 1: prueba que falla** `node --test scripts/e2e/fkeys.test.js` con la tabla: sin modificadores F1→help, F4→TogglePanel, F5→RefreshView, F8→files, F12→PreviewInBrowser; Ctrl F2→insert, F3→props, F7→dom (y lo mismo con `metaKey`); Mayús F11→styles, F9→snippets; Ctrl+F5 y Mayús+F5 → RefreshView; F7 y Mayús+F7 → `false`; Alt+F4, F2 sola, F3 sola, Mayús+F3, Mayús+F10, F6, `a` → `null`; Ctrl+Mayús+F7 → `null`.
- [ ] **Step 2:** falla (no existe el archivo).
- [ ] **Step 3:** escribir `fkeys.js` (una expresión, sin `;` final, como `zoom-key.js`).
- [ ] **Step 4:** pasa.
- [ ] **Step 5: commit** `teclas F: la regla común (fkeys.js) con su prueba`.

### Task 2: Mensajes en Rust

**Files:**
- Modify: `crates/temiktli-core/src/protocol.rs` (`FromWebview`)
- Modify: `crates/temiktli-shell/src/main.rs` (manejo, inyección, pruebas)
- Modify: `crates/temiktli-shell/locales/*.json` (`status.refreshed`)

**Interfaces:**
- Consumes: los mensajes de la Tarea 1.
- Produces: variantes `ShowSection { section: String }`, `TogglePanel`, `RefreshView`, `OpenMenuByKey { name: String }`. Inyección: `with_i18n` añade `window.__fKey = {FKEYS_JS};` tras `__zoomKey`; `inject_js()` sustituye `/*FKEY*/null` (Tarea 3 pone el marcador en `editor-inject.js`). Constante `FKEYS_JS = include_str!("../assets/fkeys.js")`. Llamadas JS que Rust hace: `window.__panel.showSection(name)` y `window.__toolbar.openMenuNamed(name)` (las crea la Tarea 3).

- [ ] **Step 1: pruebas que fallan** (junto a las de `unhide_section`/`panel_logical`), sobre una función pura `fn show_section_prefs(prefs: &mut Prefs, section: &str) -> bool` que enciende `show_panel`, quita la sección de las ocultas y devuelve si cambió algo; `false` y sin cambios para una sección que no está en `temiktli_core::prefs::SECTIONS`. Casos: panel apagado + `dom` oculta → ambos cambian, `true`; todo visible → `false`; `"nope"` → `false`. Y que el JSON `{"type":"ShowSection","section":"dom"}`, `{"type":"TogglePanel"}`, `{"type":"RefreshView"}`, `{"type":"OpenMenuByKey","name":"help"}` se leen como `FromWebview`. Y que `with_i18n` y `inject_js()` llevan la regla (como la prueba de `__zoomKey`, cerca de `main.rs` «Una sola regla de teclas»).
- [ ] **Step 2:** `cargo test -p temiktli-shell` → fallan.
- [ ] **Step 3: implementar el manejo** en el `match msg`:
  - `ShowSection`: si la sección no es de `SECTIONS`, nada. Si no, `close_menu()`; si `show_section_prefs` cambió algo, `set_prefs(prefs)` (relayout y guarda); luego `self.panel.focus()` y `eval(&self.panel, "window.__panel && window.__panel.showSection(<json>)")`.
  - `TogglePanel`: `set_prefs` con `show_panel` invertido.
  - `RefreshView`: `refresh_files()`, `reload_canvas()`, `status = t("status.refreshed")` (añadir a `reports`).
  - `OpenMenuByKey`: solo `help` y `snippets`; `eval(&self.toolbar, "window.__toolbar && window.__toolbar.openMenuNamed(<json>)")`.
  - `status.refreshed`: «Actualizado: archivos del sitio y lienzo» / «Refreshed: site files and canvas», y su traducción en de, fr, it, pt, pl.
- [ ] **Step 4:** `cargo test --workspace` y `cargo build` sin warnings.
- [ ] **Step 5: commit** `teclas F: mensajes para secciones, panel, actualizar y menús`.

### Task 3: Las vistas usan la regla

**Files:**
- Modify: `crates/temiktli-shell/assets/{toolbar,popup,panel,code}.html`, `crates/temiktli-shell/assets/editor-inject.js`
- Modify: `crates/temiktli-shell/locales/*.json` (Ayuda)

**Interfaces:**
- Consumes: `window.__fKey` (Tarea 2) y en el lienzo `/*FKEY*/null`.
- Produces: `window.__panel.showSection(name)`, `window.__toolbar.openMenuNamed(name)`.

- [ ] **Step 1:** en cada `keydown` global de las 5 vistas, antes de lo demás: `const f = window.__fKey(e); if (f !== null) { e.preventDefault(); if (f) send(f); return; }` (en el lienzo, la variable local que recibe `/*FKEY*/null`, como `zoomKey`). Quitar los `F12` sueltos. En `code.html` el F3 local sigue; mirar que la barra de búsqueda de la vista de código no se trague antes las teclas F de la regla.
- [ ] **Step 2: `__panel.showSection(name)`:** busca `section[data-sec=name]`; la muestra (`sec.hidden = false`, sin esperar al estado de Rust); si su cuerpo está plegado, `btn.click()` (así se guardan `tk-panel-closed` y se disparan `SetDomOpen`, recursos e historial); `scrollIntoView({block:'nearest'})` y `btn.focus()`.
- [ ] **Step 3: `__toolbar.openMenuNamed(name)`:** busca el botón `[data-menu=name]` visible y llama a `openMenu(b)`.
- [ ] **Step 4: Ayuda** (`popup.html`, `buildHelp`): grupo `menu.help.panels` con F1 (`toolbar.help`), F4 (`menu.view.panel`), F5 (`menu.help.refresh`), F8, Ctrl+F2, Ctrl+F3, Ctrl+F7, Mayús+F11 (los `panel.<s>.title`), Mayús+F9 (`toolbar.snippets`). En Vista → Panel lateral, `<kbd>F4</kbd>` como el F12 de la vista previa. Claves nuevas en los 7 idiomas: `menu.help.panels` («Paneles»), `menu.help.refresh` («Actualizar»).
- [ ] **Step 5:** `cargo test --workspace` (incluye las pruebas de claves usadas en los webviews), `node --test scripts/e2e/fkeys.test.js`, las pruebas node de `assets/` que existan para estas vistas, `cargo build`.
- [ ] **Step 6: commit** `teclas F: todas las vistas, Ayuda y Vista → Panel lateral`.

### Task 4: e2e `teclas`, WebView2 y documentación

**Files:**
- Modify: `scripts/e2e/paridad.js` (escenario `teclas`), `scripts/e2e/README.md`
- Modify: `docs/fusion-paridad.md`; README si lista atajos

- [ ] **Step 1: escenario `teclas`** (añadirlo a la lista final de escenarios), con el teclado de puppeteer:
  - con DOM oculta en Preferencias y el panel apagado (F4), Ctrl+F7 desde el lienzo → panel visible, sección DOM visible, desplegada y con el árbol, foco en su botón; `config.json` lo guarda;
  - F8 con el foco en el filtro de Insertar → Archivos con el foco;
  - plegar Estilos, Mayús+F11 desde la vista de código → desplegada; otra Mayús+F11 → sigue desplegada (opción A);
  - F4, F4 → como al empezar;
  - F1 → menú Ayuda abierto; Esc; Mayús+F9 → menú Fragmentos abierto;
  - con un cambio sin guardar, F5 → el lienzo se recarga, el cambio sigue, el estado dice `status.refreshed`; un archivo nuevo creado en disco aparece en Archivos;
  - F7 en el lienzo → no aparece ningún diálogo (la ventana sigue respondiendo a la siguiente orden).
- [ ] **Step 2:** si F5 o F7 siguen llegando a WebView2 pese al `preventDefault`, desactivar las teclas del navegador en Windows con la opción de wry y comprobar que Ctrl+C/V/Z, Ctrl+F de la vista de código y el zoom siguen. Ledger con lo que se hizo.
- [ ] **Step 3:** `cargo build -p temiktli-shell`; `E2E_ONLY=teclas,zoom,preferencias,código` → todo correcto.
- [ ] **Step 4: documentación.** `docs/fusion-paridad.md`: fila «Atajos de teclado» (§1) a ✅ con las teclas F; fila 27 en la tabla de fases; e2e `teclas` en la lista de escenarios. `scripts/e2e/README.md`: el escenario nuevo. README (inglés y español) solo si ya listan atajos.
- [ ] **Step 5: commit** `teclas F: escenario e2e y documentación`.
