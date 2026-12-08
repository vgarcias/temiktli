# Fase 10 — Copia del original al «actualizar enlaces»: plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** que `fileops::relink_site` guarde el original de cada archivo antes de reescribirlo, y no lo reescriba si no hay copia posible.

**Architecture:** `relink_site` recibe una función que hace la copia (en producción, `backups::keep_original` con la carpeta de copias). Por cada archivo a reescribir: copia → si falla, a `failed` sin escribir; si va bien, escribe y guarda el `Kept` en el informe. `main.rs` añade `beside_note(&report.kept)` a la barra de estado.

**Tech Stack:** Rust (crate `temiktli-shell`), pruebas con `cargo test`.

**Spec:** `docs/superpowers/specs/2026-12-08-fase10-copia-al-actualizar-enlaces-design.md`

## Global Constraints

- Sin dependencias nuevas. Rama `main`. Commits pequeños en español (`shell: …`, `docs: …`). Sin push sin preguntar.
- Pruebas de rutas de Windows con `#[cfg(windows)]`; en macOS la carpeta temporal es un enlace (comparar con `fs::canonicalize`).
- Sin e2e nueva: «actualizar enlaces» pasa por un diálogo nativo y «diálogos» no se ejecuta sin permiso.
- **Decisión de plan (difiere del diseño, se dice al usuario):** el diseño fijaba `store: Option<&Path>` como cuarto parámetro. El plan pasa una función de copia, `keep: &mut dyn FnMut(&Path) -> Result<Option<backups::Kept>, String>`: en Windows no hay forma fiable de provocar en una prueba que `keep_original` falle en los dos sitios (una carpeta con el nombre de la `.bak` cuenta como copia: el menor M3), y así la rama «sin copia, no se escribe» se prueba en las tres plataformas. Una prueba usa el `keep_original` real con una carpeta de copias temporal.

## Review Focus

1. Renombrar una carpeta: el archivo que se movió con ella y se reescribe (`fotos/p.html`) tiene su copia bajo su ruta nueva → prueba en `relink_site_keeps_each_original_before_rewriting_it`.
2. Un archivo que no enlaza a lo renombrado no se reescribe ni recibe copia → misma prueba.
3. Un archivo de solo lectura: la copia se hace, la escritura falla, va a `failed` y el archivo sigue igual → la prueba existente `relink_site_reports_failures_and_continues` lo sigue cubriendo.
4. Raíz con el prefijo `\\?\` y un archivo en subcarpeta: se reescribe → `relink_site_handles_a_verbatim_root` (`#[cfg(windows)]`).
5. Un archivo con BOM: la copia es el original byte a byte (con BOM) → aserción en la prueba de la copia real.

---

### Task 1: copia antes de cada reescritura en `relink_site`, y aviso en la barra de estado

**Files:**
- Modify: `crates/temiktli-shell/src/fileops.rs` (`RelinkReport`, `relink_site` ~221-257, pruebas ~785-839)
- Modify: `crates/temiktli-shell/src/main.rs` (llamada ~2968 y estado ~2996-3006)

**Interfaces:**
- Consumes: `backups::keep_original(store: Option<&Path>, target: &Path) -> Result<Option<Kept>, String>`, `backups::Kept`, `backups::mirror`, `beside_note(&[backups::Kept]) -> String` (main.rs), `backup_store() -> Option<PathBuf>` (main.rs).
- Produces: `pub fn relink_site(root: &Path, plan: &RenamePlan, skip: &[String], keep: &mut dyn FnMut(&Path) -> Result<Option<backups::Kept>, String>) -> RelinkReport`; `RelinkReport { updated, failed, kept: Vec<backups::Kept> }`.

- [ ] **Step 1: pruebas que fallan** (en `fileops.rs`, junto a las de `relink_site`). Las tres existentes pasan `&mut |_| Ok(None)` como cuarto argumento.

`relink_site_keeps_each_original_before_rewriting_it`: sitio de `site(..)` con `index.html` = `"\u{feff}<link href=\"css/main.css\">"`, `img/p.html` = `"<img src=\"/img/a.png\">"`, `otra.html` = `"<p>nada</p>"`; `store` = `base.join("store")`. `plan_rename(&root, "img", "fotos")` y `apply_rename` (con `FakeTrash`, como las pruebas vecinas); después `relink_site(&root, &plan, &[], &mut |p| backups::keep_original(Some(&store), p))`.
  - `report.updated == ["fotos/p.html", "index.html"]`, `report.failed` vacío, `report.kept.len() == 2` y todos `Kept::Stored`.
  - la copia de `index.html` (`mirror(&store, &fs::canonicalize(root.join("index.html")))`) es exactamente los bytes de antes, con el BOM;
  - la de `fotos/p.html` está bajo su ruta nueva y vale `"<img src=\"/img/a.png\">"`;
  - no hay copia de `otra.html`.

`relink_site_writes_nothing_without_a_copy`: `index.html` y `blog/p.html` enlazan a `css/main.css`; `keep` devuelve `Err("sin copia".into())` para la ruta que acaba en `index.html` y `Ok(None)` para las demás.
  - `report.updated == ["blog/p.html"]`; `report.failed == [("index.html".to_string(), "sin copia".to_string())]`;
  - `index.html` sigue con `css/main.css`.

`relink_site_reports_copies_left_beside`: `keep` devuelve `Ok(Some(Kept::Beside(p.with_extension("html.bak"))))`; un archivo reescrito → `report.kept` tiene ese `Beside`.

`relink_site_handles_a_verbatim_root` (`#[cfg(windows)]`): como `relink_site_updates_other_files_on_disk` pero con `root = fs::canonicalize(&root)` (empieza por `\\?\`) en `plan_rename` y `relink_site`; `blog/p.html` queda actualizado.

- [ ] **Step 2: verlas fallar.** Run: `cargo test -p temiktli-shell relink_site` → no compila (falta el cuarto parámetro y `kept`). Poner el parámetro sin usarlo y `kept` vacío, y comprobar que fallan por las aserciones (la de la raíz `\\?\` puede pasar ya: anotarlo en el libro si es así).

- [ ] **Step 3: implementar.** En `relink_site`: la ruta de cada archivo por partes (`rel.split('/').fold(root.to_path_buf(), |p, s| p.join(s))`); tras calcular `n > 0` y antes de `fs::write`, `match keep(&abs)`: `Err(e)` → `failed.push((rel, e))` y `continue`; `Ok(k)` → escribir y, si se escribió, `kept.extend(k)`. Actualizar el comentario de la función (copia antes de escribir; sin copia no se escribe). En `main.rs`: `let store = backup_store();` y pasar `&mut |p| backups::keep_original(store.as_deref(), p)`; tras el aviso de enlaces actualizados, `self.status.push_str(&beside_note(&report.kept))`.

- [ ] **Step 4: verde.** Run: `cargo test --workspace` → todo ok (anotar totales reales: 188 + 182 + las nuevas). `RUSTFLAGS="-D warnings" cargo build` limpio.

- [ ] **Step 5: commit.** `git add crates/temiktli-shell/src/fileops.rs crates/temiktli-shell/src/main.rs` · `shell: actualizar enlaces guarda el original de cada archivo antes de reescribirlo`

### Task 2: documentos y verificación final

**Files:**
- Modify: `README.md` (inglés) y `README.es.md`: en «Copies of the originals» / «Copias de los originales», que renombrar con «actualizar enlaces» también guarda el original de cada archivo que reescribe, y si no puede no lo reescribe.
- Modify: `docs/fusion-paridad.md`: un párrafo de la Fase 10 tras el de la Fase 9.

- [ ] **Step 1:** escribir los tres cambios.
- [ ] **Step 2: verificación completa.** `cargo test --workspace` · `RUSTFLAGS="-D warnings" cargo build` · `cargo clippy --workspace --all-targets` (en la base: core 14, shell 7, 8 en pruebas) · las cinco pruebas JS · `cargo build` · e2e sin «diálogos» (`E2E_ONLY="página,plantilla,subcarpeta,bloqueo,portable,recientes,revertir,código,tipos,copias,fines"`) → 213/213 (nada de la e2e cambia).
- [ ] **Step 3: commit.** `docs: la Fase 10 (copia al actualizar enlaces) en los README y la paridad`
