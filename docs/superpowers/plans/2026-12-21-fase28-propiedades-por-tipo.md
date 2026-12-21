# Fase 28 — Propiedades por tipo, Formato y «+ Fila»: plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** campos por tipo de elemento en Propiedades (con sugerencias de archivos y clases), Formato (cambiar la etiqueta de un bloque) y «+ Fila» en tablas.

**Architecture:** dos reescrituras de código fuente nuevas en el núcleo (`with_retagged`, `with_row_added`, junto a `with_wrapped` en `source.rs`) que el shell aplica con `replace_from_tree`, como Envolver. La tabla de campos vive en un JS puro (`assets/propfields.js`) probado con node e inyectado en el panel; `buildProps`/`syncProps` la pintan. Rust añade la lista de clases de la página al estado del panel.

**Tech Stack:** Rust (`temiktli-core`, `temiktli-shell`), JS del panel, node, e2e con Playwright (`scripts/e2e/paridad.js`).

**Spec:** `docs/superpowers/specs/2026-12-21-fase28-propiedades-por-tipo-design.md` (metas 1-10 y «Decisiones de detalle» 1-13: son vinculantes).

## Global Constraints

- `cargo` no está en el PATH de Bash: `export PATH="/c/Users/v_gar/.cargo/bin:$PATH"`. `cargo build` sin warnings. Pruebas JS: `node crates/temiktli-shell/assets/<x>.test.js` (la CI ejecuta todas las de `assets/`).
- Toda clave nueva en los 7 `locales/*.json`, sangría de 2 espacios; toda clave usada en un webview tiene que existir (prueba de claves).
- Nunca reescribir un atributo que el usuario no tocó; pintar nunca escribe (anti-metas del spec).
- Formato: exactamente `p`, `h1`…`h6`, `pre`. «+ Fila»: `table`, `tr`, `td`, `th`. Ni Formato ni «+ Fila» en páginas de servidor.
- Claves de mensaje: `command.cannot_retag`, `command.retag_needs_end_tag`, `command.cannot_add_row`, `command.row_needs_end_tag`; pasos `step.retag` (`{from}`, `{to}`) y `step.add_row`.

## Review Focus

- Formato sobre un `<h2>` dentro de una región editable de una instancia de plantilla: se aplica; sobre uno fuera de las regiones: se rechaza con aviso y no cambia nada. → prueba de Rust en Tarea 3.
- «+ Fila» en una tabla con CRLF y sangría con tabuladores: la fila nueva usa `\r\n` y el tabulador. → prueba del núcleo en Tarea 2.
- Escribir en el campo `alt` de una `img` mientras llega un estado nuevo (p. ej. tras guardar): el texto escrito no se pierde. → e2e en Tarea 5.
- `method="POST"` en un `form`: al seleccionarlo, el atributo sigue `POST` en el código (pintar no escribe). → prueba node (Tarea 4) y e2e.
- Un `<p>` sin `</p>`: Formato se rechaza con `command.retag_needs_end_tag` y el código no cambia. → prueba del núcleo en Tarea 1.

---

### Task 1: Núcleo: `with_retagged`

**Files:**
- Modify: `crates/temiktli-core/src/source.rs` (junto a `with_wrapped_in_div`; pruebas en su módulo)
- Modify: `crates/temiktli-shell/locales/*.json` (`command.cannot_retag`, `command.retag_needs_end_tag`)

**Interfaces:**
- Produces: `pub fn with_retagged(&self, html: &str, target: NodeId, tag: &str) -> Result<String, String>` en `impl Document`; `pub const RETAG_TAGS: [&str; 8] = ["p","h1","h2","h3","h4","h5","h6","pre"]` (en `source.rs`, reexportada si hace falta).

- [ ] **Step 1: pruebas que fallan** (`retag_*`):
  - `<p class="x">Hola <b>a</b></p>` → `h2`: el resultado es exactamente el original con `<h2 class="x">` y `</h2>`; el resto del documento, byte a byte igual.
  - mayúsculas: `<P>t</P>` → `H3`… es decir, `<H3>t</H3>`; `<p>` → `<h3>`.
  - `<p>` sin `</p>` (seguido de otro `<p>`): `Err` con el texto de `command.retag_needs_end_tag`, sin cambios.
  - origen o destino fuera de `RETAG_TAGS` (`div` → `p`, `p` → `div`): `Err` `command.cannot_retag`.
  - `pre` con `<div>` dentro → `p`: `Err` `command.cannot_retag` (no reparsea igual).
  - mismo tag (`p` → `p`): `Ok` con el mismo html.
- [ ] **Step 2:** `cargo test -p temiktli-core retag` → fallan (no existe).
- [ ] **Step 3: implementar.** Con `source_index`: `tag_range` da la etiqueta de inicio (el nombre empieza tras `<`); el cierre está en `inner_range.end..outer_range.end` y tiene que empezar por `</` (si no, `retag_needs_end_tag`). Sustituir los dos nombres respetando mayúsculas (todo mayúsculas en el original → nuevo en mayúsculas). Validar con `reparses_unchanged(&new, self.element_tree().len(), self.dialect())` y que el nodo en `structural_key(target)` del reparseado tenga la etiqueta nueva.
- [ ] **Step 4:** pasan; `cargo test -p temiktli-core`.
- [ ] **Step 5: commit** `núcleo: cambiar la etiqueta de un bloque (with_retagged)`.

### Task 2: Núcleo: `with_row_added`

**Files:**
- Modify: `crates/temiktli-core/src/source.rs`
- Modify: `crates/temiktli-shell/locales/*.json` (`command.cannot_add_row`, `command.row_needs_end_tag`)

**Interfaces:**
- Produces: `pub fn with_row_added(&self, html: &str, target: NodeId) -> Result<(String, Vec<usize>), String>`: el html nuevo y la clave estructural (`structural_key`, la del documento reparseado) de la fila nueva.

- [ ] **Step 1: pruebas que fallan** (`row_added_*`), con el texto exacto esperado:
  - tabla con `<tr>` sangrados con 2 espacios y la celda `<td>` seleccionada en la 1.ª de 2 filas: fila nueva justo tras la 1.ª, con la misma sangría y `\n`; tantas `<td></td>` como columnas (con un `colspan="2"` en la referencia cuentan 2).
  - `<table>` seleccionada: tras la última fila del último `tbody`; con filas sueltas bajo `<table>` (sin `tbody` escrito), tras la última de ellas; la clave devuelta incluye el `tbody` implícito.
  - referencia en `thead` con `th`: la fila nueva, con `td`, al principio del primer `tbody`; sin `tbody` escrito, justo tras `</thead>`. Referencia en `tfoot`: al principio del primer `tbody` o, sin él, justo antes de `<tfoot>`.
  - fila solo de `th` dentro del cuerpo → `td`.
  - CRLF y tabulador en la sangría → la fila nueva usa `\r\n` y el tabulador.
  - tabla en una sola línea → la fila nueva en la misma línea, sin saltos.
  - fila de referencia sin `</tr>` → `Err` `command.row_needs_end_tag`; tabla sin filas → `Err` `command.cannot_add_row`; `target` que no es `table`/`tr`/`td`/`th` → `Err` `command.cannot_add_row`.
- [ ] **Step 2:** fallan.
- [ ] **Step 3: implementar** con `source_index` (rangos de la fila de referencia y de su sección), insertando texto y validando con `reparses_unchanged(&new, len + 1 + celdas, …)`.
- [ ] **Step 4:** pasan; `cargo test -p temiktli-core`.
- [ ] **Step 5: commit** `núcleo: añadir una fila a una tabla (with_row_added)`.

### Task 3: Shell: mensajes `Retag` y `AddRow`, y las clases de la página

**Files:**
- Modify: `crates/temiktli-core/src/protocol.rs` (`FromWebview`, `PanelState`)
- Modify: `crates/temiktli-shell/src/main.rs`
- Modify: `crates/temiktli-shell/locales/*.json` (`step.retag`, `step.add_row`)

**Interfaces:**
- Consumes: `with_retagged`, `with_row_added`, `RETAG_TAGS`.
- Produces: `FromWebview::Retag { id: NodeId, tag: String }`, `FromWebview::AddRow { id: NodeId }`; `PanelState.classes: Option<Vec<String>>` (ordenadas, sin repetir; `None` = sin cambios desde el último envío, como `files`); función pura `fn page_classes(doc_classes: impl Iterator<Item = String>, selectors: impl Iterator<Item = String>) -> Vec<String>` que saca `nombre` de cada `.nombre` de un selector (también con pseudoclases y compuestos: `.a.b:hover` → `a`, `b`).

- [ ] **Step 1: pruebas que fallan:** `page_classes` (atributos `"x  y"`, selectores `.a.b:hover`, `@media`-anidados ya vienen como selectores sueltos, `a.c > .d`, `#id`, repetidas); que `{"type":"Retag","id":1,"tag":"h2"}` y `{"type":"AddRow","id":1}` se leen; y, con una página real en `App` de prueba si las pruebas vecinas lo permiten (si no, sobre `Document` + `ReplaceDocument` como hacen las de `tree_action`), que Retag fuera de una región editable de una instancia se rechaza y dentro se aplica.
- [ ] **Step 2:** fallan.
- [ ] **Step 3: implementar.** Manejo como `tree_action`: elemento conectado, `server_refuses(None)`, `structural_key`, `replace_from_tree(core_result, StepName::new("step.retag").arg("from", &old).arg("to", &tag), key)`; `AddRow` con la clave que devuelve el núcleo y `StepName::new("step.add_row")`. Clases: atributos `class` del documento + selectores de `all_rule_views()` (las hojas de la página); se recalculan solo si cambió `doc_version` o alguna hoja abierta, y viajan solo si la lista cambió (guardar la última enviada).
- [ ] **Step 4:** `cargo test --workspace`, `cargo build` sin warnings.
- [ ] **Step 5: commit** `Propiedades: mensajes Retag y AddRow, y las clases de la página en el estado`.

### Task 4: La tabla de campos (`propfields.js`)

**Files:**
- Create: `crates/temiktli-shell/assets/propfields.js`, `crates/temiktli-shell/assets/propfields.test.js`
- Modify: `crates/temiktli-shell/src/main.rs` (inyección en el panel)

**Interfaces:**
- Produces: `propfields.js` es una expresión que da un objeto con:
  - `fieldsFor(tag) -> [{ attr, kind, label, options?, files? }]`, `kind` ∈ `text | select | check`; `label` es una clave de idioma; `files` ∈ `all | image | media` para los campos con sugerencias. Incluye `id` y `class` (salvo `html`, `head`, `body`) y la tabla del spec (meta 1 + decisión 5).
  - `selectState(field, attrs) -> { value, extra }`: qué opción se ve; `extra` = valor literal que no está en la lista (decisión 3); sin atributo, el valor por defecto (`text`, `get`, `""`).
  - `selectWrite(field, chosen) -> string | null`: lo que manda `SetAttr` (`null` = quitar; solo la opción vacía de `target`).
  - `toggleClass(current, name) -> string | null`.
  - `suggest(files, kind) -> string[]`: rutas de archivos (no carpetas), filtradas por tipo, como mucho 2000.
  - `RETAG`: las 8 etiquetas de Formato con su clave de idioma; `ROW_TAGS`: `table`, `tr`, `td`, `th`.
  - En el panel llega como `window.__propFields` (marcador `/*PROP_FIELDS*/null` en `panel.html`, sustituido por Rust al construir la página del panel, como `inject_js` hace con `/*FKEY*/`).

- [ ] **Step 1: pruebas node que fallan:** cada fila de la tabla del spec (atributos y tipos de control por etiqueta, incluidos `textarea` sin `value` y `select` sin `value`/`placeholder`); `selectState` con `method="POST"` → `{value:'POST', extra:'POST'}` y sin atributo → `get`; `selectWrite` de `target` vacío → `null` y de `get` → `'get'`; `toggleClass('a b','b')` → `'a'`, `toggleClass('a','b')` → `'a b'`, `toggleClass('a','a')` → `null`; `suggest` filtra imágenes y medios y no da carpetas.
- [ ] **Step 2:** fallan. **Step 3:** implementar. **Step 4:** pasan; prueba Rust de que el panel lleva la regla inyectada y sin el marcador.
- [ ] **Step 5: commit** `Propiedades: la tabla de campos por tipo (propfields.js)`.

### Task 5: El panel, textos, e2e y documentación

**Files:**
- Modify: `crates/temiktli-shell/assets/panel.html` (`buildProps`, `syncProps`, `renderProps`, estilos)
- Modify: `crates/temiktli-shell/locales/*.json` (etiquetas de campos, opciones de Formato, «+ Fila», «Clases…», «(ninguno)»)
- Modify: `scripts/e2e/paridad.js` (escenario `propiedades-tipo`), `scripts/e2e/README.md`, `docs/fusion-paridad.md`, `README.md`, `README.es.md`

- [ ] **Step 1: el panel.** Bajo la ruta: Formato (si `RETAG` incluye la etiqueta y no es página de servidor) → `Retag`; los campos de `fieldsFor` (texto con `<datalist>` de `suggest` si `files`; `select` con `selectState`/`selectWrite`; casilla → `SetAttr` con `""` o `null`); junto a `class`, el `<select>` «Clases…» con `s.classes` (marcadas las que tiene) que usa `toggleClass`; «+ Fila» si `ROW_TAGS` incluye la etiqueta y no es página de servidor → `AddRow`. La lista de atributos de debajo omite los que tienen campo. Firma de `renderProps`: etiqueta + nombres de atributos + `server_page`; `syncProps` sincroniza por nombre de atributo (no por posición) y no toca el campo con el foco; las listas de clases y archivos se actualizan sustituyendo sus `<option>`, sin reconstruir.
- [ ] **Step 2: textos** en los 7 idiomas; `cargo test --workspace` (prueba de claves), todas las pruebas node, `cargo build`.
- [ ] **Step 3: e2e `propiedades-tipo`** (añadirlo a la lista de escenarios), sobre `normal.html` más una tabla y un formulario añadidos al sitio de prueba de ese escenario:
  - `a`: `target` → `_blank` escribe `target="_blank"`; «(ninguno)» lo quita; el campo enlace sugiere `about.html`.
  - `img`: `alt` escrito llega al código; escribir en `alt` y guardar (Ctrl+S) mientras tanto no pierde lo escrito.
  - `form` con `method="POST"`: la lista muestra `POST` y el código sigue igual tras seleccionarlo.
  - `input`: casilla «obligatorio» escribe y quita `required`.
  - Clases: elegir `titulo` en «Clases…» la añade y otra vez la quita.
  - Formato: `p` → `h2` cambia la etiqueta en el lienzo y en el código; Ctrl+Z lo deshace.
  - «+ Fila» con una celda seleccionada: una fila más en el código, con su sangría; Ctrl+Z la quita.
- [ ] **Step 4:** `cargo build -p temiktli-shell`; `E2E_ONLY=propiedades-tipo,propiedades,arbol-dom,bloqueo` → todo correcto.
- [ ] **Step 5: documentación.** Paridad: fila «Propiedades / atributos» a ✅ (Fase 28) y fila 28 en la tabla de fases; README (inglés y español): Propiedades con campos por tipo, Formato y «+ Fila»; `scripts/e2e/README.md`: el escenario.
- [ ] **Step 6: commit** `Propiedades: campos por tipo, Formato y + Fila en el panel, con su e2e`.
