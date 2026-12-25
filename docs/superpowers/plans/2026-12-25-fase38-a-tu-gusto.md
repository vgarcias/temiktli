# Fase 38 — A tu gusto: plan de construcción

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. El usuario pidió escribir el plan y
> construirlo en la misma sesión. Los pasos usan casillas (`- [ ]`).

**Goal:** Atajos y colores del código configurables, caracteres invisibles, archivos del panel al código y pegar texto de otro programa.

**Architecture:** Una tabla de órdenes en JSON (núcleo) de la que salen las teclas efectivas; Rust las calcula y
las reparte, y una sola regla `keymap.js` las reconoce en todas las vistas. Colores e invisibles son preferencias
que llegan por el camino de siempre (`push_prefs`). Soltar un archivo y pegar texto son mensajes nuevos a Rust.

**Tech Stack:** Rust (temiktli-core, temiktli-shell), HTML/JS sin bibliotecas, `node --test`, Playwright (E2E).

**Spec:** `docs/superpowers/specs/2026-12-25-fase38-a-tu-gusto-design.md`

## Global Constraints

- Ninguna biblioteca nueva. Textos nuevos en los siete `locales/*.json`. Ningún texto nombra productos de terceros.
- Con las preferencias de fábrica, teclas y colores iguales a los de la 0.8.1, salvo: bloqueo del navegador
  interno, qué se repite al mantener una tecla y guardar o abrir mientras se escribe.
- Combinaciones guardadas en forma canónica `Ctrl+Alt+Shift+Tecla`; `""` es sin atajo. Cmd se guarda como Ctrl.
- Nada de pulsaciones globales, ni del portapapeles del usuario, en las pruebas. No subir a GitHub.

## Review Focus

1. Distribución española: `Ctrl+/` se escribe Ctrl+Mayús+7 y AltGr es Ctrl+Alt → la barra comenta y `@`, `[`, `{` se escriben. (Tarea 1)
2. Una configuración escrita a mano con órdenes desconocidas, repetidas o teclas fijas → se ignoran esas y valen las demás. (Tarea 1)
3. Pulsar Ctrl+S a mitad de un texto en la página → se guarda con lo escrito. (Tarea 3)
4. Invisibles con emojis compuestos, ajuste de línea y un archivo de miles de líneas → el cursor no se desfasa. (Tarea 6)
5. Texto pegado con `<script>`, `&` o fines de línea de Windows → entra como texto, sin ejecutarse ni dejar párrafos vacíos. (Tarea 8)

---

### Task 1: La tabla de órdenes y sus reglas en el núcleo

**Files:** Create `crates/temiktli-core/src/shortcuts.json`, `crates/temiktli-core/src/shortcuts.rs`,
`crates/temiktli-core/src/shortcut-cases.json`; Modify `lib.rs`, `prefs.rs`.

**Interfaces — Produces:**
- `shortcuts.json`: `{ "orders": [{ id, scope: "general"|"code", key, label, group?, msg?, repeat?, nomac? }], "fixed": [{ scope: "all"|"page"|"files"|"general", keys: [..], label }] }`.
- `shortcuts::TABLE: &str`; `shortcuts::sanitize(&Value) -> BTreeMap<String, String>`;
  `shortcuts::effective(&BTreeMap<String, String>, mac: bool) -> BTreeMap<String, String>` (todas las órdenes; `""` sin tecla); `shortcuts::allowed(&str) -> bool`.
- `Prefs.shortcuts: BTreeMap<String, String>`.

- [ ] **Step 1:** pruebas en `shortcuts.rs`: `defaults_do_not_collide` (en Windows y en Mac), `every_label_exists` (la
  clave está en `es.json`), `bad_entries_are_ignored_alone` (`{"duplicate":"Ctrl+K","nope":"Ctrl+1","save":"S","open":"Ctrl+C","lower":"Ctrl+K"}` → solo `duplicate`),
  `the_users_key_wins_over_a_default` (`{"duplicate":"Ctrl+S"}`: no se ignora, y `save` queda `""`),
  `cases_are_judged_alike` (lee `shortcut-cases.json`: `[combinación, admitida]`).
- [ ] **Step 2:** `cargo test -p temiktli-core shortcuts` → FAIL (no existe el módulo).
- [ ] **Step 3:** implementar. Admitida: lleva Ctrl o Alt, o es F1–F24; no Alt+F4, Alt+Tab, Alt+Espacio, Mayús+F10, Esc,
  Insert ni una tecla de edición (flechas, Inicio, Fin, Supr, Retroceso) con Ctrl y sin Alt; ni una de `fixed` que choque con su ámbito.
- [ ] **Step 4:** la prueba pasa. **Step 5:** commit.

### Task 2: `keymap.js`, la regla común

**Files:** Create `crates/temiktli-shell/assets/keymap.js`, `keymap.test.js`; Delete `fkeys.js`, `fkeys.test.js`,
`zoom-key.js`, `scripts/e2e/zoom-key.test.js` (sus casos pasan a `keymap.test.js`); Modify `main.rs` (inyección).

**Interfaces — Produces:** la expresión `(table, mac, keys) => K`, puesta por Rust en `window.__keys` y en el lienzo (`/*KEYMAP*/null`):
`K.combo(e) → string|null`; `K.match(e, code) → orden | false | null` (`false`: tragar la tecla); `K.set(keys)`;
`K.onchange`; `K.key(id)`; `K.text(combo, t) → string`; `K.allowed(combo) → bool`; `K.clash(combo, id) → { order } | { fixed } | null`; `K.table`.

- [ ] **Step 1:** pruebas: los casos de las dos reglas viejas; `Ctrl+Shift+7` que escribe `/` es `Ctrl+/`; AltGr → null;
  cirílico cae en `code`; `e.repeat` traga lo que no repite; F5/Ctrl+P/Ctrl+R sin orden → `false`; F2, F10 y Ctrl+C → `null`;
  en Mac, Cmd+Q y Cmd+H → `null`; variantes del zoom solo con su tecla de fábrica; `shortcut-cases.json` igual que en Rust.
- [ ] **Step 2:** `node --test crates/temiktli-shell/assets/keymap.test.js` → FAIL. **Step 3:** implementar. **Step 4:** pasa. **Step 5:** commit con la tarea 3.

### Task 3: Las vistas usan la regla

**Files:** Modify `toolbar.html`, `panel.html`, `popup.html`, `code.html`, `prefs.html`, `tool.js`, `editor-inject.js`, `main.rs`, `locales/*.json`.

**Interfaces — Consumes:** `K` de la tarea 2. **Produces:** `FromWebview::ChangePref { name, value: Option<Value> }`
(solo `ui_theme`, `code_first`, `show_invisibles`; sin valor, lo contrario del que hay); `is_key_menu` admite `review` y
`search`; el lienzo tiene `__tk.setKeys(keys)`.

- [ ] **Step 1:** pruebas en `main.rs`: `every_view_uses_the_key_table` (sustituye a las dos de las reglas viejas),
  `no_key_is_written_outside_the_table` (ni `<kbd>Ctrl`, ni `e.key === 'F…'`, ni `'Ctrl+…'` en `popup.html`; las teclas fijas salen de `fixed`),
  `every_order_message_is_understood` (cada `msg` de la tabla se lee como `FromWebview`; cada orden de código está en `CODE_COMMANDS`).
- [ ] **Step 2:** FAIL. **Step 3:** implementar. Cada vista: `match`, `preventDefault`, mandar lo escrito, `send(msg)`. En el
  lienzo se confirma el texto antes también con Guardar y Abrir. En los menús, cada orden lleva `data-order="id"` y su `<kbd>` se rellena
  al nacer y en `onchange`; la Ayuda se construye de la tabla. `with_browser_accelerator_keys(false)` en Windows.
- [ ] **Step 4:** Rust, JS y E2E `código,teclas,zoom,preferencias,página,pestañas` pasan. **Step 5:** commit.

### Task 4: Preferencias → Atajos

**Files:** Modify `prefs.html`, `locales/*.json`, `main.rs` (prueba de secciones); Create `scripts/e2e/escenarios/atajos.js`.

- [ ] **Step 1:** escenario `atajos`: buscar por nombre y por tecla; cambiar `duplicate` a Ctrl+K y que duplique en el código con
  Ctrl+K y no con Ctrl+D; que el menú y la Ayuda digan Ctrl+K; ocupar Ctrl+S avisa y «Usarla aquí» deja Guardar sin tecla;
  Retroceso la quita; `↺` y «Restablecer todos»; Ctrl+C se rechaza por fija; Esc cancela sin cerrar la ventana; persiste en `config.json`;
  Ctrl+S mientras se edita un texto en la página guarda lo escrito.
- [ ] **Step 2:** FAIL. **Step 3:** implementar. **Step 4:** pasa. **Step 5:** commit.

### Task 5: Colores del código

**Files:** Create `crates/temiktli-shell/assets/code-themes.json`, `src/codecolors.rs`, `scripts/e2e/escenarios/colores.js`; Modify `prefs.rs`, `theme.css`, `accent.rs`, `prefs.html`, locales.

**Interfaces — Produces:** `Prefs.code_theme: String` (`default|contrast|soft`), `Prefs.code_colors: CodeColors { light, dark: BTreeMap<String, String> }`;
`codecolors::css_js(&Prefs) -> String` (pone o quita `--cl-<tipo>` y `--cd-<tipo>`).

- [ ] **Step 1:** pruebas: `themes_read_on_their_background` (contraste ≥ 7 en Contraste alto, ≥ 4,5 en Suave y Temiktli, contra `--field`),
  `the_default_theme_is_theme_css`, `own_colors_go_over_the_theme`, `bad_colors_are_ignored_alone`. Escenario `colores`: cambiar un color se ve en el código; el tema oscuro usa el suyo; aviso; `↺`; restablecer; desactivados sin colorear.
- [ ] **Step 2:** FAIL. **Step 3:** implementar. **Step 4:** pasa. **Step 5:** commit.

### Task 6: Caracteres invisibles

**Files:** Create `assets/invisibles.js`, `invisibles.test.js`, `scripts/e2e/escenarios/invisibles.js`; Modify `code.html`, `popup.html`, `prefs.html`, `prefs.rs`, `main.rs`, locales.

**Interfaces — Produces:** `window.invisibles.html(text, skip: Set<number>) → string`; `Prefs.show_invisibles: bool`.

- [ ] **Step 1:** pruebas: tramo de espacios en un solo elemento, tabulación, fin de línea, U+00A0 y ancho cero destacados, ZWJ entre emojis sin marcar,
  `<` escapado, el texto sin etiquetas es el de entrada, fin de línea plegado sin marca. Escenario: la capa mide como el cuadro con y sin ajuste, en un archivo largo y con pliegues.
- [ ] **Step 2:** FAIL. **Step 3:** implementar (capa `#iv` como `#sp`). **Step 4:** pasa. **Step 5:** commit.

### Task 7: Un archivo del panel, al código

**Files:** Create `assets/dropfile.js`, `dropfile.test.js`, `src/dropfile.rs`, `scripts/e2e/escenarios/soltar.js`; Modify `panel.html`, `code.html`, `main.rs`, locales.

**Interfaces — Produces:** `window.dropFile.context(text, pos, mode) → 'html'|'attr'|'css'|'script'` y `.place(text, pos, mode)` (fuera de una etiqueta);
mensajes `DragFile { path: Option<String> }`, `InsertFileAtCursor { path }`, `FilePiece { path, context, at }`;
`dropfile::piece(rel, href, context) -> String`; `__code.fileDrag(path)`, `__code.fileAtCursor(path)`, `__code.insertFile({ text, at })`.

- [ ] **Step 1:** pruebas de cada celda de la tabla del diseño, `"` escapado en la ruta, contexto en `<style>`, `<script>`, valor de atributo, dentro de una etiqueta y tras un comentario.
  Escenario: `dragstart` en el panel y `dragover`/`drop` en el código con los eventos de cada vista, la marca, el menú contextual, hoja CSS con ruta desde su carpeta, `<base>`, zona bloqueada, un paso de deshacer.
- [ ] **Step 2:** FAIL. **Step 3:** implementar. **Step 4:** pasa. **Step 5:** commit.

### Task 8: Pegar texto en la página

**Files:** Modify `editor-inject.js`, `main.rs`, locales; Create `crates/temiktli-core/src/plaintext.rs`, `scripts/e2e/escenarios/pegar.js`.

**Interfaces — Produces:** `plaintext::paragraphs(&str) -> (String, usize)`; `usize` es el número de elementos (los `<br>` cuentan). Mensaje `PasteText { text, plain: bool }`.

- [ ] **Step 1:** pruebas: `"a\r\nb\r\n\r\nc"` → `<p>a<br>b</p>\n<p>c</p>`, 3; sin línea en blanco, `"a\nb"` → dos `<p>`; escapes; espacios y líneas vacías de los extremos fuera; solo blancos → `("", 0)`.
  Escenario con un `ClipboardEvent` fabricado: sin nada copiado pega texto; con un elemento copiado, Ctrl+V el elemento y Ctrl+Mayús+V el texto; un paso de deshacer; en un `<li>` y en un `<tr>` avisa y no cambia.
- [ ] **Step 2:** FAIL. **Step 3:** implementar. **Step 4:** pasa. **Step 5:** commit.

### Task 9: Cierre

- [ ] README en los dos idiomas, `scripts/e2e/README.md` y `docs/fusion-paridad.md`.
- [ ] Rust, clippy, JS y batería real completa. Revisión independiente desde `4acd36c`, una pasada de correcciones con su prueba, y preguntar antes de subir.
