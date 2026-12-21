# Fase 26 — Plural `_few` del polaco y portable por nombre: plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** que el polaco use su forma de plural para 2-4 (`_few`) y que el modo portable se active también por el nombre del ejecutable.

**Architecture:** una función de categoría de plural en `i18n.rs` (y su copia en `i18n.js`) decide `one`/`few`/`other`; `few` cae a `other` si la clave falta en el idioma activo. `config::data_dir_in` pasa a recibir la ruta del ejecutable y mira su nombre.

**Tech Stack:** Rust (crates `temiktli-core`, `temiktli-shell`), JS de los webviews probado con node.

**Spec:** `docs/superpowers/specs/2026-12-21-fase26-plural-polaco-y-portable-por-nombre-design.md`

## Global Constraints

- `cargo` no está en el PATH de Bash: `export PATH="/c/Users/v_gar/.cargo/bin:$PATH"`.
- `cargo build` y `cargo test` sin warnings; pruebas JS con `node crates/temiktli-shell/assets/i18n.test.js`.
- Comentarios y mensajes de commit en español, como el resto del repo.
- La regla `few` solo para el código `pl` exacto; los demás idiomas siguen con `one`/`other`.
- `_few` se busca solo en el diccionario activo, nunca en el inglés de respaldo.
- Portable: solo el nombre del archivo del ejecutable (sin extensión), sin distinguir mayúsculas; la carpeta no cuenta.

## Review Focus

- n = 0 en polaco: categoría `other` («0 plików»), no `few`. → prueba en Tarea 1.
- 12, 13, 14, 112 en polaco: `other`; 22, 102, 1002: `few`. → prueba en Tarea 1.
- Polaco con una clave sin `_few` (p. ej. `units.unchecked`): sale `_other`, nunca `[clave_few]` ni el inglés. → prueba en Tarea 1 (Rust y JS).
- Un idioma de archivo que traiga `_few` sin `_other`: la prueba de claves lo rechaza. → Tarea 1.
- Una carpeta llamada `portable` con un ejecutable normal dentro: no es portable. → prueba en Tarea 2.

---

### Task 1: Plural `_few` del polaco

**Files:**
- Modify: `crates/temiktli-core/src/i18n.rs` (`tn`, nueva `plural_category`, pruebas del módulo)
- Modify: `crates/temiktli-shell/assets/i18n.js` (`tn`)
- Modify: `crates/temiktli-shell/assets/i18n.test.js`
- Modify: `crates/temiktli-shell/locales/pl.json`

**Interfaces:**
- Produces: `pub fn plural_category(code: &str, n: usize) -> &'static str` en `i18n.rs`, que devuelve `"one"`, `"few"` u `"other"`.

- [ ] **Step 1: pruebas que fallan en Rust** (módulo de pruebas de `i18n.rs`):
  - `polish_plural_categories`: para `"pl"`, 1 → `one`; 2, 3, 4, 22, 102, 1002 → `few`; 0, 5, 11, 12, 13, 14, 21, 25, 112 → `other`. Para `"es"` y `"en"`, 1 → `one`, 2 → `other`.
  - `tn_uses_few_in_polish_and_falls_back_to_other`: con `set_language("pl")`, `tn("units.file", 3) == "3 pliki"`, `tn("units.file", 5) == "5 plików"`, `tn("units.file", 22) == "22 pliki"`, `tn("units.unchecked", 3) == "Nie udało się sprawdzić 3 plików"` (sin `_few`, cae a `_other`). Restaurar el idioma al final como hacen las pruebas vecinas que llaman a `set_language`.
  - `every_few_key_has_its_other`: como la prueba existente de `_one`/`_other` (`i18n.rs`, la que hace `strip_suffix("_one")`), para `_few` en todos los idiomas.
- [ ] **Step 2:** `cargo test -p temiktli-core i18n` → fallan (`plural_category` no existe).
- [ ] **Step 3: implementar.** `plural_category` con la regla del spec (`few` si `n % 10` en 2..=4 y `n % 100` no en 12..=14). `tn` construye `key_{cat}`; si `cat == "few"` y el diccionario activo no tiene esa clave (`with_active(|d| d.get(..).is_some())`), usa `key_other`. Actualizar el doc-comentario de `tn` y el del módulo (línea 8).
- [ ] **Step 4: claves en `pl.json`**, justo tras cada `_one`:
  - `links_broken_few`: `{n} uszkodzone linki`; `links_orphans_few`: `{n} strony bez linków do nich`; `links_checked_few`: `{n} pliki sprawdzone`; `replaced_few`: `{n} zamiany`.
  - `units`: `page_few` `{n} otwarte strony`, `file_few` `{n} pliki`, `folder_few` `{n} podfoldery`, `link_few` `{n} łącza`, `sheet_few` `{n} otwarte pliki`, `error_few` `{n} błędy`, `warning_few` `{n} ostrzeżenia`, `info_few` `{n} sugestie`.
  - `delete_dirty_few`: `\n\nZamknięte zostaną także {sheets} z niezapisanymi zmianami.`; `replace_dirty_few`: `\n\n⚠ {sheets} z niezapisanymi zmianami zostaną zamknięte, a te zmiany przepadną.`; `backups_moved_few`: `Przeniesiono {n} kopie .bak do folderu kopii`.
  - Sin `_few` (valen para todo número): `links_not_checked`, `unchecked`, `pages_unbound`, `session_missing`, `backups_move_failed`.
  - Antes, comprobar con Grep qué `n` reciben `delete_dirty` y `replace_dirty` en el shell: si no es el número de hojas de `{sheets}`, no añadir su `_few`.
- [ ] **Step 5:** `cargo test -p temiktli-core` → pasa (incluidas las pruebas de claves y la de sangría de los idiomas).
- [ ] **Step 6: JS.** Prueba que falla en `i18n.test.js`: con `createI18n({'$meta.language': 'pl', 'units.file_one': '{n} plik', 'units.file_few': '{n} pliki', 'units.file_other': '{n} plików', 'units.x_one': 'a', 'units.x_other': 'b'})`: `tn('units.file', 3) === '3 pliki'`, `tn('units.file', 12) === '12 plików'`, `tn('units.file', 1) === '1 plik'`, `tn('units.x', 3) === 'b'`; y un diccionario `es` con `_few` sigue dando `_other` para 3. En `i18n.js`, una `pluralCategory(lang, n)` con la misma regla, y `tn` cae a `_other` si `dict[key + '_few']` no es cadena. `node crates/temiktli-shell/assets/i18n.test.js` → falla y luego pasa.
- [ ] **Step 7:** `cargo test --workspace` y `cargo build` sin warnings.
- [ ] **Step 8: commit** `idiomas: plural _few del polaco (2-4, salvo 12-14) en Rust y en los webviews`.

### Task 2: Modo portable por el nombre del ejecutable

**Files:**
- Modify: `crates/temiktli-shell/src/config.rs` (`data_dir`, `data_dir_in`, pruebas)
- Modify: `README.md`, `README.es.md` (sección del modo portable), `docs/fusion-paridad.md`

**Interfaces:**
- Produces: `fn data_dir_in(exe: Option<&Path>, config_dir: Option<PathBuf>) -> Option<PathBuf>`; ahora recibe la ruta del ejecutable, no su carpeta. `data_dir()` le pasa `current_exe()`.

- [ ] **Step 1: pruebas que fallan.** Adaptar las dos pruebas existentes a la nueva firma (pasar `exe_dir.join("temiktli.exe")`; `Path::new("no-existe")` pasa a `Path::new("no-existe").join("temiktli.exe")`). Nueva `a_program_named_portable_keeps_the_data_beside_it`: con una carpeta temporal sin `portable.txt`, `temiktli-portable.exe`, `Temiktli_PORTABLE.exe` y `portable` (sin extensión) → `Some(dir.join("data"))`; `temiktli.exe` → la carpeta del sistema; un `temiktli.exe` dentro de una carpeta `portable` → la carpeta del sistema; y `temiktli-portable.exe` sin carpeta del sistema (`None`) → `Some(dir.join("data"))`.
- [ ] **Step 2:** `cargo test -p temiktli-shell config` → fallan.
- [ ] **Step 3: implementar.** En `data_dir_in`, portable si `exe.parent()` tiene `PORTABLE_MARKER` como archivo, o si `exe.file_stem()` en minúsculas contiene `"portable"`. Actualizar el doc-comentario de `data_dir`.
- [ ] **Step 4:** `cargo test -p temiktli-shell config` → pasa; `cargo test --workspace`, `cargo build` sin warnings.
- [ ] **Step 5: documentación.**
  - README (inglés y español): añadir que también basta con que el nombre del ejecutable contenga «portable» (p. ej. `Temiktli-portable.exe`).
  - `docs/fusion-paridad.md`: la fila «Carpeta de datos» (§2) y la conclusión de la Fase 2; §3.3 pasa a «Resuelto en la Fase 26»; la línea de «Modo portable: solo con `portable.txt`» y la tabla del e2e de «Portable» donde diga «solo»; la lista de opcionales pendientes pierde «modo portable por el nombre» y «plural `_few`»; fila 26 nueva en la tabla de fases: «Plural `_few` del polaco y modo portable por el nombre del ejecutable | Hecho (pruebas en `i18n.rs`, `i18n.test.js` y `config.rs`)».
- [ ] **Step 6: commit** `portable: también si el nombre del ejecutable contiene «portable»`.

### Task 3: Comprobación final

- [ ] `cargo build -p temiktli-shell`, luego el e2e `E2E_ONLY=portable,preferencias E2E_PORT=9351 NODE_PATH="$(npm root -g)" node scripts/e2e/paridad.js target/debug/temiktli-shell.exe <carpeta nueva en el scratchpad>` → «N/N comprobaciones correctas».
