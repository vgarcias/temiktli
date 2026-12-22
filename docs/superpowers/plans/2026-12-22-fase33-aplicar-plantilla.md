# Fase 33 — Aplicar una plantilla a una página existente: plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Archivo → Aplicar plantilla…, con el contenido de la página en la región elegida y las pérdidas a la vista antes de aplicar.

**Architecture:** `apply.rs`, en el core, trabaja solo sobre el texto: crea la página con `template::instance_from_template` y rellena sus regiones con las partes de la original. El shell lista las plantillas, contesta al formulario del menú y ejecuta el resultado como un `ReplaceDocument` sin vigilancia.

**Tech Stack:** Rust (`temiktli-core`, `temiktli-shell`), JS de `popup.html`, e2e con `scripts/e2e/paridad.js`.

**Spec:** `docs/superpowers/specs/2026-12-22-fase33-aplicar-plantilla-design.md`

## Global Constraints

- `export PATH="/c/Users/v_gar/.cargo/bin:$PATH"`. `cargo clippy --workspace --all-targets` sin avisos. Sin dependencias nuevas.
- Comentarios, textos y commits en español. Claves nuevas en los 7 `locales/*.json`. Ningún texto de la aplicación ni de los README nombra productos de terceros.
- No confirmar `.agents/`, `bash.exe.stackdump` ni `skills-lock.json`. No subir nada sin preguntar.
- Los e2e con diálogos o foco van solos; los demás, en dos tandas a la vez. Nunca pulsaciones globales.

## Review Focus

- Página sin `<body>` o sin `<head>` escritos: su contenido entra entero en la región. → Tarea 1.
- Contenido con texto que parece una marca (`InstanceEndEditable`, `</body>` en un `<script>` o un comentario): ni rompe las regiones ni corta el contenido. → Tarea 1.
- Página en subcarpeta: los enlaces de la plantilla se ajustan, los de la página no, y una hoja común no sale dos veces. → Tareas 1 y 2.
- Aplicar la misma plantilla que ya tiene: el contenido de sus regiones no cambia ni se duplica. → Tarea 1.
- La plantilla cambia o se borra con el formulario abierto: se aplica lo que hay en disco o se avisa; nunca a medias. → Tarea 2.

---

### Task 1: El reparto (`apply.rs`)

**Files:** Create `crates/temiktli-core/src/apply.rs` (con pruebas); Modify `crates/temiktli-core/src/lib.rs`, `template.rs` (`strip_marks`, sacada de `detach`), `locales/*.json`

**Interfaces — Produces:**

```rust
/// Regiones que pueden recibir el contenido, en orden. Err si la plantilla no vale.
pub fn targets(template: &str) -> Result<Vec<String>, String>
pub struct Applied { pub html: String, pub lost: Vec<String> }   // `lost`: ya como texto para enseñar
/// `template`: con los enlaces ya ajustados a la página. `template_rel`: "/Templates/base.dwt".
pub fn apply(template: &str, template_rel: &str, page: &str, region: &str) -> Result<Applied, String>
```

- [ ] **Step 1: pruebas que fallan**
  - `the_body_goes_whole_into_the_chosen_region`: con `<h1>Uno</h1><p>a<br />&copy;</p>`, el contenido de la región es ese texto exacto; `template_of` da la plantilla y `regions` valida.
  - `title_and_head_find_their_place`: el título sustituye al de su región; una hoja propia va a la región `head`; la que ya pone la plantilla no se repite; `lost` vacío.
  - `what_has_no_place_is_named`: `<body class="x">`, `<html lang="en">` frente a `es`, un `<link>` sin región `head`, un `meta description` que la plantilla fija distinto y un comentario del `<head>`: cada uno sale en `lost`; los iguales, no.
  - `a_page_of_another_template_keeps_regions_by_name`: `main` conserva lo suyo; `lateral`, que no existe en la nueva, va al final de la elegida; el pie fijo anterior no aparece.
  - `the_same_template_changes_nothing`: aplicar la plantilla que ya tiene da el mismo texto que `update_instance`.
  - `odd_pages_lose_nothing`: sin `<body>`; sin `<head>`; vacía; `"</body>"` dentro de un `<script>`; marcas `Instance…` sueltas en el contenido; una copia de biblioteca, que conserva sus marcas.
  - `targets_skip_the_head_and_repeats`: solo las del `<body>` fuera de repetibles; sin ninguna, error; una opcional apagada por defecto no cuenta.
- [ ] **Step 2:** `cargo test -p temiktli-core apply::` → fallan.
- [ ] **Step 3: implementar.** Las partes de la página se localizan con `Document::parse` + `source_index` (no buscando etiquetas en el texto). `<body>` sin escribir: desde el final del último elemento del `<head>` hasta el final. Antes de repartir, `template::strip_marks` quita las marcas de cada parte. Las regiones se rellenan de atrás hacia delante. Al acabar se comprueba que `regions` valida, que las regiones son las mismas y que cada una contiene lo que se puso; si no, `Err`.
- [ ] **Step 4:** `cargo test --workspace` y clippy → en verde.
- [ ] **Step 5: commit** `plantillas: repartir una página en las regiones de otra plantilla`

### Task 2: La orden

**Files:** Modify `protocol.rs`, `crates/temiktli-shell/src/main.rs`, `fileops.rs`, `locales/*.json`

**Interfaces — Consumes:** `apply::{targets, apply}`, `active_html_tab`, `relink::rebase`, `run_unlocked`, `commit_text`. **Produces:**

```rust
FromWebview::ApplyTemplateRequest
FromWebview::ApplyTemplateCheck { path: String, region: String }
FromWebview::ApplyTemplate { path: String, region: String }
PanelState.can_apply_template: bool
// Respuestas: __popup.applyTemplate([{path, regions, error}]) y __popup.applyLost({path, region, lost, error})
fn apply_template_text(root: &Path, rel: &str, page: &str, page_rel: &str, page_encoding: FileEncoding, region: &str) -> Result<apply::Applied, String>
```

- [ ] **Step 1: pruebas que fallan**
  - `a_template_is_applied_with_its_links`: página en `blog/`, plantilla con `../css/main.css` y la página con `../css/main.css`: una sola hoja, y los enlaces de la página intactos.
  - `another_encoding_is_refused`: página en windows-1252 y plantilla en UTF-8: el aviso propone convertirla y no cambia nada.
  - `applying_is_one_step`: con `execute_guarded` sin vigilancia sobre `INSTANCE`; un `undo` devuelve el texto exacto.
  - `only_a_saved_page_of_the_site_can_take_a_template`: sin ruta, `.dwt`, `.lbi` y `.aspx` → `can_apply_template` falso.
  - `templates_are_listed_with_their_regions`: una buena, una sin regiones (con su error) y nada que no sea `.dwt`.
- [ ] **Step 2:** verlas fallar. **Step 3: implementar.** Comprobar y aplicar pasan por `apply_template_text`, que lee la plantilla del disco cada vez. Con una pestaña HTML activa se aplica a esa pestaña. La ruta se resuelve con `site::resolve_in_root` y tiene que ser una plantilla de la lista.
- [ ] **Step 4:** suite y clippy en verde. **Step 5: commit** `plantillas: aplicar una plantilla a la página abierta`

### Task 3: El formulario

**Files:** Modify `crates/temiktli-shell/assets/popup.html`, `locales/*.json`, `scripts/e2e/paridad.js`

- [ ] **Step 1: escenario `aplicar`, que falla.** Sobre `normal.html`: abrir el formulario, ver la pérdida, aplicar; el lienzo enseña cabecera, contenido y pie; el pie está bloqueado y el contenido no; deshacer; aplicar otra vez y guardar; guardar la plantilla pone la página al día. Sobre `index.html`: pasar a una segunda plantilla. En `blog/x.html`: la hoja carga.
- [ ] **Step 2: implementar** `applyForm(data)` como `propsForm`: dos `<select>`, la línea de pérdidas (`role="status"`) y Aplicar, desactivado mientras no haya respuesta para lo elegido (una respuesta de otra elección se ignora) o si hay error. Funciona con teclado; Esc cierra el menú.
- [ ] **Step 3:** escenario en verde. **Step 4: commit** `plantillas: formulario para aplicar una plantilla`

### Task 4: Documentación y comprobación completa

**Files:** Modify `README.md`, `README.es.md`, `docs/fusion-paridad.md`, `scripts/e2e/README.md`

- [ ] **Step 1:** documentar la orden y sus límites. **Step 2:** `cargo test --workspace`, clippy, JS y la batería e2e completa. **Step 3: commit** `plantillas: documentación de aplicar una plantilla`
- [ ] **Step 4:** revisión independiente de todo el cambio, una pasada de correcciones con su prueba, y preguntar antes de subir.
