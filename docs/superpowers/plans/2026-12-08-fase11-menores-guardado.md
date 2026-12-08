# Fase 11 — Menores del guardado seguro: plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** cerrar los menores M1 a M10 de la Fase 9 (M5 solo documentado).

**Architecture:** cuatro tareas por zona: la copia en `backups.rs` (M2, M3, M9), el fin de línea recordado (`eol.rs` + `main.rs`, M4), los avisos (M1, M6, M7, M8) y los documentos (M10, M5). Todo dentro de `crates/temiktli-shell`.

**Tech Stack:** Rust, JS (e2e con Playwright en `scripts/e2e/paridad.js`).

**Spec:** `docs/superpowers/specs/2026-12-08-fase11-menores-guardado-design.md` (los menores, con su detalle, en `.superpowers/sdd/2026-12-07-fase9-guardado-seguro/final-review.md` líneas 79-107).

## Global Constraints

- Rama `main`. Sin dependencias nuevas. Commits pequeños en español. Sin push sin preguntar.
- Texto nuevo de interfaz en los siete `locales/*.json` con `python handoff/i18n-tools/add_keys.py crates/temiktli-shell/locales <spec.json>`; cambiar uno que existe, con `set_keys.py`. Las pruebas de Rust corren en inglés; la e2e, en español.
- Pruebas de rutas: Windows con `#[cfg(windows)]`, Unix con `#[cfg(unix)]`.
- e2e: nunca «diálogos»; nunca dos a la vez; tras `RUSTFLAGS="-D warnings" cargo build`, volver a `cargo build` antes de la e2e. Lanzador y escenarios: ver `scripts/e2e/README.md`.

## Review Focus

1. Un temporal de M2 que quedó de un corte anterior no impide la copia siguiente → `copy_whole_replaces_a_stale_temporary` (Tarea 1).
2. El temporal no aparece como «copia de antes» ni se muda (su nombre no acaba en `.bak`) → aserción en `copy_whole_replaces_a_stale_temporary` (`!is_legacy(nombre del temporal)`).
3. Vaciar el documento y pegar sin esperar (un solo envío) también conserva `\r\n` → lo cubre la prueba de `from_view` con `raw` vacío (Tarea 2).
4. Abrir otro documento tras vaciar uno `\r\n`: el nuevo toma su propio fin de línea, no el recordado → `eol_or_takes_the_text_s_own_ending_when_it_has_one` (Tarea 2).
5. Mudar cuando falla una por ruta no traducible (`mirror` = `None`): el aviso no inventa un motivo → `first_error` queda `None` en ese caso; aserción en la prueba de M8 (Tarea 3).

---

### Task 1: la copia (M2, M3, M9)

**Files:** Modify `crates/temiktli-shell/src/backups.rs` (`copy_whole` ~58-65, `keep_original` ~78, pruebas); Modify `scripts/e2e/paridad.js` (`scenarioBackups`).

**Interfaces:** Produces: `copy_whole` con el mismo contrato (privada); el temporal se llama `<nombre del destino>.temiktli-tmp`, junto al destino.

- [ ] **Step 1: pruebas que fallan** (en `backups.rs`):
  - `copy_whole_replaces_a_stale_temporary`: en la carpeta de destino hay `copia.html.temiktli-tmp` con `"basura"`; `copy_whole(origen, destino)` → `Ok`, el destino vale el origen, el temporal ya no existe, y `!is_legacy("copia.html.temiktli-tmp")`.
  - `copy_whole_leaves_nothing_when_the_source_is_missing`: origen inexistente → `Err`; ni destino ni temporal.
  - `a_folder_named_like_the_bak_is_not_a_copy`: carpeta `site/index.html.bak`; `keep_original(Some(&store), index)` → `Ok(Some(Kept::Stored(..)))` con el original.
  - `without_any_place_for_the_copy_keep_original_fails`: `store` es un archivo y `site/index.html.bak` una carpeta → `Err(_)`; `index.html` intacto.
  - `copy_then_remove_undoes_the_copy_when_the_source_stays` (dos variantes): Windows (`#[cfg(windows)]`) con el origen de solo lectura; Unix (`#[cfg(unix)]`) con la carpeta del origen en `0o555` (restaurar permisos al final). → `Err`, destino inexistente, origen intacto. Son de cobertura: pueden pasar ya; anotarlo.
- [ ] **Step 2:** `cargo test -p temiktli-shell backups` → fallan las cuatro primeras (la de origen inexistente puede pasar ya: anotarlo).
- [ ] **Step 3:** `copy_whole`: crear la carpeta; borrar un temporal viejo si lo hay; `fs::copy(from, tmp)`; `fs::rename(tmp, to)`; si algo falla, borrar el temporal y devolver el error. `keep_original`: `bak.is_file()` en vez de `exists`. Actualizar los comentarios.
- [ ] **Step 4: e2e** en `scenarioBackups`, antes del bloque de Archivo → Mudar: un archivo nuevo `datos/clave.php` (`w(...)` antes de `launch`); donde iría su copia (`copyOf(at('datos/clave.php'))`) y en `at('datos/clave.php.bak')` hay carpetas; abrirlo en su pestaña, `write('// x\n')`, Ctrl+S → la comprobación `si no hay sitio para la copia, no se guarda y la barra lo dice`: el archivo en disco no cambia y la barra nombra `clave.php`. Ojo: la carpeta en `copyOf(at('datos'))` que pone la prueba de I1 más abajo no debe chocar (usar otra carpeta o ajustar el orden).
- [ ] **Step 5:** `cargo test --workspace` verde; `cargo build`; `E2E_ONLY=copias` → 18/18.
- [ ] **Step 6: commit** `shell: la copia es atómica y solo un archivo .bak cuenta como copia`.

### Task 2: el fin de línea recordado (M4)

**Files:** Modify `crates/temiktli-shell/src/eol.rs`, `crates/temiktli-shell/src/main.rs` (`push_code` ~2095, `SetSource` ~2306-2318, campos de `App`), `scripts/e2e/paridad.js` (`scenarioEol`).

**Interfaces:** Produces: `pub fn eol_or(raw: &str, last: Eol) -> Eol` (el de `raw` si tiene algún `\n`; si no, `last`); `pub fn from_view(raw: &str, edited: &str, last: Eol) -> Option<String>` (usa `eol_or(raw, last)`). `App::doc_eol: eol::Eol` (inicial `Lf`).

- [ ] **Step 1: pruebas que fallan** (en `eol.rs`): `eol_or_keeps_the_last_ending_while_there_is_none` (`eol_or("", CrLf) == CrLf`, `eol_or("<p>x</p>", CrLf) == CrLf`); `eol_or_takes_the_text_s_own_ending_when_it_has_one` (`eol_or("a\nb", CrLf) == Lf`, `eol_or("a\r\nb", Lf) == CrLf`); `from_view_of_an_emptied_document_keeps_the_last_ending` (`from_view("", "a\nb\n", CrLf) == Some("a\r\nb\r\n")`). Las pruebas existentes de `from_view` pasan `Eol::Lf` como tercer argumento.
- [ ] **Step 2:** verlas fallar (primero no compila; con `eol_or` devolviendo `eol_of(raw)`, fallan por las aserciones).
- [ ] **Step 3:** implementar; en `main.rs`, `SetSource` pasa `self.doc_eol`, y donde se asigna `self.code_text` (en `push_code` y en `SetSource`) se actualiza `self.doc_eol = eol::eol_or(&self.code_text, self.doc_eol)`.
- [ ] **Step 4: e2e** en `scenarioEol`, al final: Ctrl+A y Supr en la vista de código, esperar 900 ms (más que `DELAY_MS`), `insert('<p>uno</p>\n<p>dos</p>\n')`, `save()` → `vaciar la página y pegar conserva \r\n`: el disco tiene `\r\n` y ningún `\n` sin `\r` delante.
- [ ] **Step 5:** `cargo test --workspace` verde; `cargo build`; `E2E_ONLY=fines` → 8/8.
- [ ] **Step 6: commit** `shell: vaciar la página en el código y pegar conserva su fin de línea`.

### Task 3: los avisos (M1, M6, M7, M8)

**Files:** Modify `crates/temiktli-shell/src/backups.rs` (`Moved`, `move_legacy`, `open_folder`), `crates/temiktli-shell/src/main.rs` (`open_backups`, `move_backups`, pruebas), `crates/temiktli-shell/locales/*.json`.

**Interfaces:** Produces: `Moved { moved, failed, first_error: Option<String> }`; `fn opened_status(result: std::io::Result<()>) -> String` (main.rs); `#[cfg(windows)] fn explorer_program() -> PathBuf` y `fn quoted(dir: &Path) -> OsString` (backups.rs). Claves: `status.backups_opened` (es: «Carpeta de copias abierta»), `status.backups_move_reason` (es: « ({error})»); `status.saved_backup_beside` cambia a « · ⚠ original en {name}» (y en los otros seis idiomas, con su `⚠`).

- [ ] **Step 1: pruebas que fallan:**
  - main.rs `the_beside_note_stands_out`: `t!("status.saved_backup_beside", name = "x").contains('⚠')`.
  - main.rs `opening_the_backups_folder_says_so`: `opened_status(Ok(()))` == `t("status.backups_opened")` y no empieza por `[`; `opened_status(Err(io::Error::other("no")))` contiene `"no"`.
  - backups.rs `a_bak_that_cannot_be_moved_stays_and_is_counted` (existente): además `first_error.is_some()`; las demás comparaciones de `Moved` llevan `first_error: None`.
  - backups.rs `#[cfg(windows)] explorer_comes_from_the_system_folder`: con `SystemRoot` presente, `explorer_program()` es absoluta y acaba en `explorer.exe`; `quoted(Path::new(r"C:\a,b"))` == `"\"C:\\a,b\""`.
- [ ] **Step 2:** verlas fallar (con esbozos que compilan).
- [ ] **Step 3:** implementar: claves con `add_keys.py`/`set_keys.py` (spec en el scratchpad); `open_backups` usa `opened_status`; `move_backups` añade `t!("status.backups_move_reason", error = …)` tras el aviso de fallos si hay `first_error`; `move_legacy` guarda el primer error de E/S (no uno inventado cuando `mirror` da `None`); `open_folder` usa `explorer_program()` y `raw_arg(quoted(dir))`.
- [ ] **Step 4:** `cargo test --workspace` verde; `RUSTFLAGS="-D warnings" cargo build` limpio; `cargo build`; `E2E_ONLY=copias` → 18/18 (el aviso con `⚠` debe seguir casando con `/original en config\.php\.bak/`).
- [ ] **Step 5: commit** `shell: avisos de las copias: ⚠ en la reserva, carpeta abierta, motivo al mudar y explorer del sistema`.

### Task 4: documentos y verificación (M10, M5)

**Files:** `README.md`, `README.es.md`, `docs/fusion-paridad.md`, `crates/temiktli-shell/src/main.rs` (líneas en blanco dobles).

- [ ] **Step 1:** README (los dos): en «Copias de los originales», que una `.bak` mudada cuyo destino ya está ocupado queda como `nombre.2` (y `.3`…); en la línea de los fines de línea, que un documento con fines mezclados toma el de la mayoría al editarlo en el código o al reemplazar en él. Paridad: los párrafos de las Fases 9 y 10 pasan detrás de «Hace falta decidir cuáles entran (¿una fase 3b?) y cuáles se descartan.», y uno corto de la Fase 11. `main.rs`: quitar las líneas en blanco dobles (buscar dos líneas vacías seguidas con Grep multilínea).
- [ ] **Step 2: verificación completa:** `cargo test --workspace` (totales reales) · `RUSTFLAGS="-D warnings" cargo build` · `cargo clippy --workspace --all-targets` (base: core 14, shell 7, 8 en pruebas) · cinco pruebas JS · `node .superpowers/tools/check_scripts.js crates/temiktli-shell/assets <salida>` → `scripts: ok` · `cargo build` · e2e completa sin «diálogos» → **215/215** (213 + 1 de `copias` + 1 de `fines`).
- [ ] **Step 3: commit** `docs: la Fase 11 (menores del guardado seguro) en los README y la paridad`.
