# Fase 9 — Guardado seguro — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** La copia del original de cada archivo se guarda fuera del sitio, las `.bak` que ya hay dentro se pueden mudar con una orden, y una página con fines de línea de Windows se ve y se edita en la vista de código sin perderlos.

**Architecture:** Dos módulos nuevos sin dependencias de `App`: `backups.rs` (dónde va cada copia, cuándo se hace, mudar las antiguas) y `eol.rs` (el «texto de vista» del documento y la traducción de posiciones entre ese texto y el del documento). `main.rs` solo los conecta: los tres sitios que hoy llaman a `backup_original`, dos órdenes nuevas del menú Archivo, y los cinco puntos donde el texto del documento cruza hacia la vista de código o el menú Buscar. El documento sigue en memoria con sus `\r\n`; el guardado y el núcleo no se tocan.

**Tech Stack:** Rust (`temiktli-shell`), JavaScript sin dependencias (`popup.html`), pruebas con `cargo test`, e2e con Playwright sobre CDP.

**Spec:** `docs/superpowers/specs/2026-12-07-fase9-guardado-seguro-design.md`. Sus supuestos 1 a 14 son parte de este plan.

## Global Constraints

- Solo la rama `fusion`; commits pequeños en español (`shell: …`, `docs: …`); **sin push**. `.agents/` y `skills-lock.json` no se tocan ni se incluyen.
- Sin dependencias nuevas (ni de producción ni de pruebas): las pruebas usan carpetas bajo `std::env::temp_dir()` con el nombre `temiktli-test-<nombre>-<pid>`, como las que ya hay, y las borran al acabar.
- Textos nuevos o cambiados, en los 7 idiomas (`crates/temiktli-shell/locales/{en,es,fr,pt,de,it,pl}.json`). Claves nuevas: `python handoff/i18n-tools/add_keys.py crates/temiktli-shell/locales <spec.json>`; cambiar una existente: `set_keys.py` (misma forma). El spec JSON se escribe con Write en el scratchpad. Sin nombres de productos de terceros. Este plan da el texto en español y en inglés; los otros cinco se traducen con el mismo sentido.
- Punto de partida (`d9a308d` más este plan): `cargo test --workspace` 188 (core) + 158 (shell); `RUSTFLAGS="-D warnings" cargo build` limpio; clippy en la base (core 14, shell 7, 8 en pruebas); cinco pruebas JS; 19 bloques de script; e2e 189/189 sin «diálogos». `cargo` necesita `export PATH="$HOME/.cargo/bin:$PATH"`.
- Las Tareas 1, 3 y 5 añaden funciones que aún nadie llama: hasta la tarea siguiente el compilador avisa de código sin usar, y es lo esperado. La compilación estricta se exige al cerrar las Tareas 2, 4, 6, 7 y 8.
- e2e: `NODE_PATH="$(npm root -g)" E2E_ONLY=<nombres> node scripts/e2e/paridad.js target/debug/temiktli-shell.exe > <archivo del scratchpad> 2>&1`, y buscar `✘|comprobaciones`. Usa la copia portable: las copias de la prueba caen en `WORK/portable/data/backups`. **Nunca** el escenario «diálogos» sin permiso; nunca dos e2e a la vez; tras una compilación estricta, `cargo build` normal antes de la e2e. **La e2e no pulsa «Abrir la carpeta de copias».**
- Los `.js` de `assets/` van incrustados en un bloque de script: sin literal de apertura de comentario HTML ni etiqueta de cierre de script.
- La CI compila y prueba en Windows, macOS y Linux: una prueba con rutas de Windows lleva `#[cfg(windows)]` y una con rutas de Unix, `#[cfg(unix)]`. En macOS la carpeta temporal es un enlace: las rutas esperadas se calculan con `std::fs::canonicalize`.
- Una ruta resuelta de Windows (`\\?\D:\…`) no admite `/` como separador: nunca se le une una ruta relativa con `join("css/main.css")`; se usa `site::resolve_in_root(root, rel)`.

## Afinados al diseño (decididos al escribir el plan)

1. **Si la carpeta de copias no puede recibir una copia** (sin permiso, ruta demasiado larga, un nombre que choca con una carpeta), la copia se hace al lado del archivo, como en el caso de reserva del supuesto 6, y la barra de estado lo dice. Solo si tampoco se puede al lado, no se guarda. Motivo: no poder guardar el trabajo es peor que una `.bak` avisada. El diseño queda corregido en ese punto.
2. **N llega al menú con un mensaje propio** (`window.__popup.backups(n)`) justo antes de abrirlo, no como campo del estado: así el menú se mide ya con su texto definitivo.

## Review Focus

1. **La carpeta de copias no puede recibir la copia** (su ruta es un archivo, o un nombre choca con una carpeta): la copia va al lado y guardar no se bloquea. Prueba en la Tarea 1.
2. **El mismo archivo por otra ruta** (`css/../index.html`; en Windows, con otras mayúsculas): una sola copia, no dos. Prueba en la Tarea 1.
3. **Al mudar, el destino ya existe**, o el archivo original de la `.bak` ya no existe: se muda con otro nombre (`.2`) sin pisar nada, y se muda igual. Pruebas en la Tarea 3 (Rust) y la Tarea 4 (e2e).
4. **Posiciones con letras acentuadas, emoji, `\r\n`, un `\r` suelto y una posición más allá del final**: el cursor cae en el elemento correcto. Prueba en la Tarea 5.
5. **Deshacer tras editar en el código una página con `\r\n`**: el documento vuelve a sus bytes originales. Prueba en la Tarea 6 (e2e).

Sin prueba automática posible: «Reemplazar en el sitio» sobre el documento (pide un diálogo nativo) y «Abrir la carpeta de copias» (abre el explorador). Sus piezas se prueban en Rust (Tareas 3 y 5) y van como comprobación manual del usuario.

---

## Estructura de archivos

- **Nuevo** `crates/temiktli-shell/src/backups.rs`: copias fuera del sitio. Usa `filekind`, `fileops::walk_all` y `site::resolve_in_root`.
- **Nuevo** `crates/temiktli-shell/src/eol.rs`: fines de línea. Recibe `Eol`, `lf`, `from_disk` y `to_disk`, que hoy están en `main.rs`.
- `crates/temiktli-shell/src/main.rs`: conexiones. `crates/temiktli-shell/src/fileops.rs`: `walk_all` pasa a `pub(crate)`.
- `crates/temiktli-core/src/protocol.rs`: dos mensajes nuevos.
- `crates/temiktli-shell/assets/popup.html`: dos entradas en Archivo.
- `scripts/e2e/paridad.js`: escenarios nuevos `copias` y `fines`; tres comprobaciones de `tipos` cambian.

## Ayudas de la e2e

- `copyOf(file)` (global, junto a `resetData`): dónde está la copia de un archivo **que existe**: `const real = fs.realpathSync.native(file); return path.join(APP_DIR, 'data', 'backups', real[0].toUpperCase(), real.slice(3));`.
- Los escenarios nuevos se registran tras `tipos`: `['copias', () => scenarioBackups(site)], ['fines', () => scenarioEol(site)]`. Reutilizan, copiándolas del escenario `tipos`, las ayudas `status`, `post`, `activeTab`, `openTab`, `write` y `dirtyTab`.
- Reabrir un menú recién cerrado se ignora durante 400 ms: antes de reabrir, `sleep(600)`.

---

### Task 1: `backups.rs` — dónde va la copia y cuándo se hace

**Files:** Create `crates/temiktli-shell/src/backups.rs`; Modify `main.rs` (`mod backups;`).

**Interfaces — Produces:**
- `pub enum Kept { Stored(PathBuf), Beside(PathBuf) }` (`Debug, PartialEq, Eq`): la copia que se acaba de hacer, en la carpeta de copias o al lado.
- `pub fn mirror(store: &Path, abs: &Path) -> Option<PathBuf>`: `store` seguido de los componentes de `abs`. Unidad (`D:`, `\\?\D:`) → su letra en mayúscula; UNC (`\\s\r`, `\\?\UNC\s\r`) → `UNC`, servidor, recurso; la raíz no añade nada. `None` si `abs` no es absoluta, lleva `.` o `..`, o su prefijo es de otra clase.
- `pub fn beside(target: &Path) -> Option<PathBuf>`: `<nombre>.bak` junto a `target`.
- `pub fn keep_original(store: Option<&Path>, target: &Path) -> Result<Option<Kept>, String>`, por este orden:
  1. `target` no es un archivo → `Ok(None)`.
  2. Existe `beside(target)` → `Ok(None)`.
  3. Con `store`: destino = `mirror(store, canonicalize(target))`. Si el destino es ya un archivo → `Ok(None)`. Si no, se crean sus carpetas y se copia → `Ok(Some(Stored(destino)))`. Si no hay destino o algo de esto falla, se borra lo que quedara a medias y se sigue en 4.
  4. Se copia a `beside(target)` → `Ok(Some(Beside(…)))`; si falla, se borra lo que quedara a medias y `Err(motivo)`.

- [ ] **Step 1: pruebas que fallan** (en `backups.rs`; ayuda `fixture(nombre) -> (base, site, store)` que crea `site/` con `index.html` y `css/`, y no crea `store`):
  - `mirror_repeats_the_whole_path` (`#[cfg(windows)]`), con `S = Path::new(r"C:\datos\backups")`: `D:\sitio\css\main.css` → `S\D\sitio\css\main.css`; `d:\x.html` → `S\D\x.html`; `\\?\D:\sitio\a.html` → `S\D\sitio\a.html`; `\\servidor\recurso\sitio\a.html` y `\\?\UNC\servidor\recurso\sitio\a.html` → `S\UNC\servidor\recurso\sitio\a.html`; `D:\` → `S\D`. `None`: `css\main.css`, `D:sitio\a.html`, `\sitio\a.html`.
  - `mirror_repeats_the_whole_path_on_unix` (`#[cfg(unix)]`), con `S = /datos/backups`: `/home/ana/sitio/a.html` → `S/home/ana/sitio/a.html`. `None`: `sitio/a.html`.
  - `the_first_save_keeps_the_original_in_the_store`: `index.html` con los bytes `<HTML lang=es>\r\n<p>sin cerrar`; `keep_original(Some(&store), &file)` es `Ok(Some(Kept::Stored(d)))` con `d == mirror(&store, &canonicalize(&file))`, sus bytes son los del original y no hay `index.html.bak`. Se reescribe el archivo y se repite: `Ok(None)`, y la copia sigue con los bytes originales.
  - `a_new_file_or_a_folder_has_nothing_to_keep`: un archivo que no existe y la carpeta `site` → `Ok(None)`; `store` no se ha creado.
  - `a_file_with_its_bak_beside_gets_no_second_copy`: con `index.html.bak` escrito → `Ok(None)` y `store` no existe.
  - `without_a_store_the_copy_goes_beside`: `keep_original(None, &file)` → `Ok(Some(Kept::Beside(site/index.html.bak)))` con los bytes del original.
  - `a_store_that_cannot_take_the_copy_falls_back_beside` (Review Focus 1): `store` escrito como **archivo** → `Kept::Beside`, con los bytes del original.
  - `another_spelling_of_the_path_is_the_same_copy` (Review Focus 2): tras la primera copia, `keep_original(Some(&store), &site.join("css").join("..").join("index.html"))` → `Ok(None)`; con `#[cfg(windows)]`, también con la ruta del archivo en mayúsculas.
- [ ] **Step 2:** `cargo test -p temiktli-shell backups` → no compila (faltan las funciones).
- [ ] **Step 3:** implementar. `mirror` recorre `abs.components()` (`std::path::{Component, Prefix}`).
- [ ] **Step 4:** `cargo test -p temiktli-shell backups` → en verde.
- [ ] **Step 5:** commit `shell: la copia del original va a una carpeta de copias (sin conectar)`.

### Task 2: guardar usa la carpeta de copias

**Files:** Modify `main.rs`, los 7 `locales/*.json`, `scripts/e2e/paridad.js`.

**Interfaces:**
- Consumes: `backups::keep_original`, `backups::Kept` (Tarea 1).
- Produces: `fn backup_store() -> Option<PathBuf>` en `main.rs` = `config::data_dir()` + `backups`; `fn save_status(target: &Path, kept: Option<&backups::Kept>, mode: &SaveMode) -> String`.

Textos: `status.saved_backup` cambia (ya sin `{name}`): es « · original en la carpeta de copias», en ` · original in the backups folder`. Clave nueva `status.saved_backup_beside` con el texto que hoy tiene `status.saved_backup` en cada idioma (es « · original en {name}»).

- [ ] **Step 1: prueba Rust que falla** `save_status_says_where_the_original_went` (en `main.rs`): con `Kept::Stored(…)` el aviso acaba en `t("status.saved_backup")`; con `Kept::Beside(…/index.html.bak)` contiene `index.html.bak`; con `None` no contiene ninguno de los dos.
- [ ] **Step 2: e2e que falla.** Añadir `copyOf`; registrar `copias`; escribir `scenarioBackups(root)`. Antes de `launch` (abre `normal.html`) guarda `ORIG = fs.readFileSync(normal.html)` y escribe en el sitio: `about.html.bak` = `copia vieja de about`; `css/main.css.bak` = `.vieja {}\n`; `Templates/base.dwt.bak` = `plantilla vieja`; `datos.sql.bak` = `select 1;`; `img/a.png.bak` = `PNG`; `node_modules/x/a.js.bak` = `x`; `.oculto/b.html.bak` = `x`. Comprobaciones:
  1. «guardar una página deja su original en la carpeta de copias»: en la vista de código se añade `<!-- uno -->\n` al final, Ctrl+S; `copyOf(normal.html)` existe y sus bytes son `ORIG`.
  2. «…y ninguna .bak a su lado»: no existe `normal.html.bak`.
  3. «la barra de estado dice dónde quedó el original»: contiene `original en la carpeta de copias`.
  4. «un segundo guardado no toca la copia»: se añade `<!-- dos -->\n`, Ctrl+S, el archivo lo contiene y la copia sigue siendo `ORIG`.
  5. «una pestaña guarda su original en la carpeta de copias»: `openTab('js/app.js')`, se añade `// fin\n`, Ctrl+S; `copyOf(js/app.js)` es `// app\n` y no existe `js/app.js.bak`.
  6. «un archivo con su .bak al lado no recibe otra copia»: `openTab('css/main.css')`, se añade una regla, Ctrl+S; el archivo cambió, `copyOf(css/main.css)` no existe y `css/main.css.bak` sigue siendo `.vieja {}\n`.

  En `tipos`: «…con su copia .bak de lo que había» y «…y su copia .bak guarda el original tal cual» pasan a mirar `copyOf(jsFile)` y `copyOf(winFile)` (y cambian de nombre: «…con su copia del original en la carpeta de copias»); «guardarlo sin tocarlo…» comprueba que no existe ni `copyOf(winFile)` ni `winFile + '.bak'`.
- [ ] **Step 3:** `cargo test -p temiktli-shell save_status` → no compila; e2e `E2E_ONLY="copias,tipos"` → fallan las comprobaciones 1 a 5 de `copias` y las dos de copia de `tipos`.
- [ ] **Step 4:** implementar. Los tres llamadores (`save_to`, `save_tabs`, la página nueva desde plantilla) llaman a `backups::keep_original(backup_store().as_deref(), …)`. `save_status` añade `t("status.saved_backup")` para `Stored` y `t!("status.saved_backup_beside", name = …)` para `Beside`. Se borran `backup_original` y sus dos pruebas (sus casos están en la Tarea 1). El comentario de `save_tabs` deja de decir «copia `.bak`».
- [ ] **Step 5:** `cargo test --workspace` en verde; `RUSTFLAGS="-D warnings" cargo build` limpio; `cargo build`; e2e `E2E_ONLY="copias,tipos"` → todo en verde.
- [ ] **Step 6:** commit `shell: guardar deja el original en la carpeta de copias, fuera del sitio`.

### Task 3: `backups.rs` — mudar las `.bak` y la carpeta que se abre

**Files:** Modify `backups.rs`; `fileops.rs` (`walk_all` → `pub(crate)`).

**Interfaces — Produces:**
- `pub fn is_legacy(rel: &str) -> bool`: acaba en `.bak` (sin distinguir mayúsculas) y, quitado, `filekind::of` lo reconoce.
- `pub fn legacy_in(root: &Path) -> Vec<PathBuf>`: rutas absolutas de las `.bak` que se mudarían: lo que da `fileops::walk_all` que no es carpeta y cumple `is_legacy`, resuelto con `site::resolve_in_root`.
- `pub fn free_dest(dest: &Path) -> PathBuf`: `dest` si no hay nada ahí; si no, `<dest>.2`, `<dest>.3`… el primero libre.
- `pub fn copy_then_remove(from: &Path, to: &Path) -> std::io::Result<()>`: copia; si la copia falla, borra lo que quedara en `to`; si no se puede borrar `from`, borra `to` y devuelve el error (el origen queda intacto).
- `pub fn move_file(from: &Path, to: &Path) -> std::io::Result<()>`: crea las carpetas de `to`; `rename`, y si falla, `copy_then_remove`.
- `pub struct Moved { pub moved: usize, pub failed: usize }` y `pub fn move_legacy(store: &Path, root: &Path) -> Moved`: para cada una de `legacy_in`: se resuelve (`canonicalize`) la propia `.bak`, se le quita `.bak` al nombre, destino = `free_dest(mirror(store, eso))`, `move_file`. Lo que no tenga destino o falle cuenta en `failed`.
- `pub fn folder_to_open(store: &Path, root: Option<&Path>) -> Option<PathBuf>`: `mirror(store, canonicalize(root))` si es una carpeta que existe; si no, `store` si existe; si no, `None`.
- `pub fn open_folder(dir: &Path) -> std::io::Result<()>`: lanza `explorer` (Windows), `open` (macOS) o `xdg-open` (lo demás) con `dir`, sin esperar. Sin prueba.

- [ ] **Step 1: pruebas que fallan:**
  - `only_baks_of_editable_files_are_legacy`: cierto para `index.html.bak`, `css/main.css.bak`, `js/app.js.bak`, `config.php.bak`, `Templates/base.dwt.bak`, `INDEX.HTML.BAK`; falso para `datos.sql.bak`, `foto.png.bak`, `algo.bak`, `html.bak`, `.bak`, `index.html`, `index.html.bak2`.
  - `legacy_in_skips_what_the_site_hides`: con `a.html.bak`, `css/b.css.bak`, `datos.sql.bak`, `node_modules/x/c.js.bak` y `.oculto/d.html.bak` en el sitio, devuelve justo las dos primeras.
  - `free_dest_never_points_at_something_that_exists`: nada → `dest`; con `dest` → `dest.2`; con `dest` y `dest.2` → `dest.3`.
  - `copy_then_remove_moves_the_bytes`: el destino tiene los bytes y el origen ya no existe; con un origen que no existe, error y ningún destino.
  - `move_legacy_moves_each_bak_to_the_copy_of_its_file` (Review Focus 3): con `index.html` + `index.html.bak` (`viejo`), `css/huerfana.css.bak` sin su `.css`, y `datos.sql.bak`: `Moved { moved: 2, failed: 0 }`; las dos están en `mirror(store, …/index.html)` y `mirror(store, …/css/huerfana.css)` con sus bytes; ya no están en el sitio; `datos.sql.bak` sigue.
  - `a_taken_destination_is_never_overwritten` (Review Focus 3): con una copia ya en `mirror(store, …/index.html)` (`original`), mudar `index.html.bak` (`otra`) deja `original` en su sitio y `otra` en `….html.2`.
  - `the_folder_to_open_is_the_sites_when_it_has_copies`: sin `store` → `None`; con `store` vacío → `store`; tras una copia de un archivo del sitio → la carpeta del sitio dentro de `store`; con `root = None` → `store`.
- [ ] **Step 2:** `cargo test -p temiktli-shell backups` → no compila.
- [ ] **Step 3:** implementar.
- [ ] **Step 4:** `cargo test -p temiktli-shell backups` → en verde.
- [ ] **Step 5:** commit `shell: mudar las .bak del sitio a la carpeta de copias (sin conectar)`.

### Task 4: Archivo → «Abrir la carpeta de copias» y «Mudar las copias .bak del sitio (N)»

**Files:** Modify `protocol.rs`, `main.rs`, `popup.html`, los 7 `locales/*.json`, `scripts/e2e/paridad.js`.

**Interfaces:**
- Consumes: `backups::{legacy_in, move_legacy, folder_to_open, open_folder}`, `backup_store()`.
- Produces: `FromWebview::OpenBackups` y `FromWebview::MoveBackups` (sin campos, con su comentario); en `popup.html`, `window.__popup.backups(n)` y los botones `#i-bak-open` (`data-msg="OpenBackups"`) y `#i-bak-move` (`data-msg="MoveBackups"`).

Textos nuevos (es / en):

| Clave | es | en |
|---|---|---|
| `menu.file.backups_open` | Abrir la carpeta de copias | Open the backups folder |
| `menu.file.backups_open_title` | Abre la carpeta donde Temiktli guarda el original de cada archivo antes de sobrescribirlo por primera vez | Opens the folder where Temiktli keeps the original of each file before overwriting it for the first time |
| `menu.file.backups_move` | Mudar las copias .bak del sitio | Move the site's .bak copies |
| `menu.file.backups_move_title` | Lleva a la carpeta de copias las .bak que quedaron junto a los archivos del sitio | Moves the .bak files left next to the site's files into the backups folder |
| `status.backups_none` | Todavía no hay copias | There are no backups yet |
| `status.backups_no_store` | ⚠ No hay carpeta de datos donde guardar las copias | ⚠ There is no data folder to keep the backups in |
| `status.backups_open_failed` | ⚠ No se pudo abrir la carpeta de copias: {error} | ⚠ Could not open the backups folder: {error} |
| `status.backups_moved_one` / `_other` | {n} copia .bak mudada a la carpeta de copias / {n} copias .bak mudadas a la carpeta de copias | {n} .bak copy moved to the backups folder / {n} .bak copies moved to the backups folder |
| `status.backups_move_failed_one` / `_other` | ⚠ {n} no se pudo mudar / ⚠ {n} no se pudieron mudar (con un espacio delante) | ⚠ {n} could not be moved (ambas, con un espacio delante) |

- [ ] **Step 1: e2e que falla** (se añade a `copias`, tras la comprobación 6):
  7. «Archivo ofrece mudar las .bak del sitio y dice cuántas»: `openMenu(s, 'file')`; el texto de `#i-bak-move` acaba en `(3)`, no está desactivado, y existe `#i-bak-open`.
  8. «la orden las muda»: clic en `#i-bak-move`; la barra de estado dice `3 copias .bak mudadas`; `copyOf(about.html)` es `copia vieja de about`, `copyOf(css/main.css)` es `.vieja {}\n`, `copyOf(Templates/base.dwt)` es `plantilla vieja`, y las tres `.bak` ya no están en el sitio.
  9. «…y deja las que no son de archivos que Temiktli edita»: siguen `datos.sql.bak`, `img/a.png.bak`, `node_modules/x/a.js.bak` y `.oculto/b.html.bak`.
  10. «sin .bak que mudar, la orden queda desactivada y sin número»: `sleep(600)`, `openMenu(s, 'file')`; `#i-bak-move` está desactivado y su texto no tiene `(`. Se cierra con Escape.
  11. (Review Focus 3) «una .bak cuyo destino ya existe se muda con otro nombre, sin pisar la copia»: se escribe `normal.html.bak` = `otra copia`; `sleep(600)`, `openMenu(s, 'file')`, el texto acaba en `(1)`; clic; `copyOf(normal.html) + '.2'` es `otra copia` y `copyOf(normal.html)` sigue siendo `ORIG`.
- [ ] **Step 2:** e2e `E2E_ONLY=copias` → fallan 7 a 11.
- [ ] **Step 3:** implementar.
  - `popup.html`: tras «Revertir al disco», una regla y los dos botones (el de mudar, con un `<span class="grow">` vacío). `backups(n)` guarda el número; `refreshCommands` pone en `#i-bak-move` el texto `t('menu.file.backups_move')` más ` (n)` si `n > 0`, y lo desactiva si `n` es 0.
  - `main.rs`, `open_menu`: cuando el menú que de verdad se abre es `file`, antes de `__popup.open` se manda `window.__popup.backups(n)`, con `n = backups::legacy_in(raíz).len()` (0 sin sitio).
  - `main.rs`, `handle`: ambas órdenes cierran el menú. `OpenBackups`: sin `backup_store()` → `status.backups_no_store`; `folder_to_open` da `None` → `status.backups_none`; si `open_folder` falla → `status.backups_open_failed`. `MoveBackups`: sin `backup_store()` → `status.backups_no_store`; sin sitio, nada; si no, `move_legacy` y el aviso `tn("status.backups_moved", moved)` más `tn("status.backups_move_failed", failed)` si `failed > 0`. `MoveBackups` entra en `reports`.
- [ ] **Step 4:** `cargo test --workspace` en verde; `RUSTFLAGS="-D warnings" cargo build` limpio; `node <scratchpad>/check_scripts.js crates/temiktli-shell/assets <dir>` → `scripts: ok`; `cargo build`; e2e `E2E_ONLY=copias` → 11/11.
- [ ] **Step 5:** commit `shell: Archivo abre la carpeta de copias y muda las .bak del sitio`.

### Task 5: `eol.rs` — el texto de vista y sus posiciones

**Files:** Create `crates/temiktli-shell/src/eol.rs`; Modify `main.rs` (`mod eol;`, se van `Eol`, `lf`, `from_disk`, `to_disk` y la prueba `a_tab_keeps_the_line_endings_of_its_file`, que pasan tal cual al módulo nuevo como `pub`).

**Interfaces — Produces** (además de lo movido):
- `pub fn eol_of(raw: &str) -> Eol`: `CrLf` si hay más `\r\n` que `\n` sueltos; si no, `Lf`. `from_disk` pasa a usarla.
- `pub fn view_text(raw: &str) -> Cow<'_, str>`: `raw` con `\n` en cada línea; prestado, sin copiar, si no tiene ningún `\r`.
- `pub fn from_view(raw: &str, edited: &str) -> Option<String>`: `None` si `edited` es el texto de vista de `raw`; si no, `edited` con el fin de línea de `raw` (`to_disk(edited, eol_of(raw))`).
- `pub fn replacement(raw: &str, from_len: usize, new_text: &str) -> Option<String>`: `None` si el texto de vista de `raw` no mide `from_len` unidades UTF-16; si no, `new_text` con el fin de línea de `raw`.
- `pub fn view_offset_to_byte(raw: &str, offset: usize) -> usize`: el byte de `raw` que corresponde a la posición `offset` (UTF-16) del texto de vista. Un `\r` seguido de `\n` no cuenta; la posición de un salto de línea cae en el primer byte del salto; más allá del final, `raw.len()`.
- `pub fn view_line_col(raw: &str, byte: usize) -> (usize, usize)`: línea y columna (desde 0, UTF-16) que tiene en el texto de vista el byte `byte` de `raw`. Cuentan como salto `\r\n`, `\n` y un `\r` suelto.
- `pub fn view_len(part: &str) -> usize`: unidades UTF-16 de `part` en el texto de vista.

- [ ] **Step 1: pruebas que fallan** (en `eol.rs`):
  - `the_view_text_has_only_newlines`: `view_text("a\r\nb\rc\nd") == "a\nb\nc\nd"`; con `"a\nb"` devuelve `Cow::Borrowed`.
  - `the_majority_decides_the_line_ending`: `eol_of("a\r\nb\r\nc\n") == CrLf`; `eol_of("a\r\nb\nc\n") == Lf`; `eol_of("") == Lf`.
  - `what_the_view_shows_is_not_a_change`: `from_view("a\r\nb\r\n", "a\nb\n") == None`; `from_view("a\nb\n", "a\nb\n") == None`.
  - `an_edit_takes_the_line_ending_of_the_document`: `from_view("a\r\nb\r\n", "a\nX\nb\n") == Some("a\r\nX\r\nb\r\n")`; `from_view("a\nb\n", "a\nX\n") == Some("a\nX\n")`; mezclado con mayoría `\r\n`: `from_view("a\r\nb\r\nc\n", "a\nb\nc\nd\n") == Some("a\r\nb\r\nc\r\nd\r\n")`.
  - `a_page_without_cr_is_untouched`: para `"<p>á</p>\n<p>😀</p>\n"`, `view_text` lo presta, y `view_offset_to_byte`, `view_line_col` y `view_len` dan lo mismo que `utf16_to_byte`, `line_col_utf16` y `encode_utf16().count()`.
  - `a_replacement_is_measured_on_the_view_text`: `replacement("a\r\nb", 3, "a\nc") == Some("a\r\nc")`; `replacement("a\r\nb", 4, "a\nc") == None`.
  - `positions_cross_line_endings_and_wide_letters` (Review Focus 4): en `"a\r\nb"`: `view_offset_to_byte` de 0, 1, 2, 3 y 9 → 0, 1, 3, 4 y 4. En `"😀\r\nb"`: de 3 → 6. En `"a\rb"`: de 2 → 2. `view_line_col("á\r\nbc", 5) == (1, 1)`; `view_line_col("a\rbc", 3) == (1, 1)`; `view_line_col("á😀x", 6) == (0, 3)`. `view_len("<p\r\n  class=\"x\">") == 15`.
- [ ] **Step 2:** `cargo test -p temiktli-shell eol` → no compila.
- [ ] **Step 3:** implementar.
- [ ] **Step 4:** `cargo test --workspace` → en verde (las pestañas siguen igual).
- [ ] **Step 5:** commit `shell: los fines de línea, a su módulo, con el texto de vista del documento (sin conectar)`.

### Task 6: la vista de código y un documento con `\r\n`

**Files:** Modify `main.rs`, `scripts/e2e/paridad.js`.

**Interfaces — Consumes:** `eol::{view_text, from_view, view_offset_to_byte, view_line_col, view_len}`. `App.code_text` sigue siendo el texto del documento tal cual (con sus `\r\n`), el que usa `source_index`.

- [ ] **Step 1: e2e que falla.** Registrar `fines`; escribir `scenarioEol(root)`. Antes de `launch` escribe `win.html` y lo abre:

  ```js
  const WINP = ['<!DOCTYPE html>', '<html lang="es">', '<head>', '<meta charset="utf-8">', '<title>Ventanas 😀</title>', '</head>', '<body>',
    '<h1 class="titulo">Cabecera</h1>', '<p', '  class="nota">Contenido — año</p>', '<footer class="pie">Pie</footer>', '</body>', '</html>', ''].join('\r\n');
  ```
  1. «la vista de código muestra la página»: `codeText` es `WINP` con `\n`.
  2. «Ctrl+S en el código sin tocarla no cambia el archivo»: foco en `#src`, Ctrl+S, la barra de estado dice `Guardado`; los bytes de `win.html` son `WINP` y la pestaña principal no lleva `●`.
  3. «el cursor del código selecciona el elemento en el lienzo»: el panel no contiene `footer.pie`; `codeCaret(s, '<footer', 3)` y una pulsación de `ArrowRight`; el panel contiene `footer.pie`.
  4. «el elemento elegido en el lienzo se marca en el código sin un carácter de más»: clic en `p.nota` en el lienzo; `codePicked` es `<p\n  class="nota">`.
  5. «editar en el código y guardar conserva \r\n en todas las líneas»: `codeCaret(s, '<footer')`, se inserta `<p>nuevo</p>\n` (como `write`, en el cursor), Ctrl+S; `win.html` es `WINP` con `<p>nuevo</p>\r\n` delante de `<footer`.
  6. (Review Focus 5) «deshacer esa edición y guardar deja el archivo como estaba»: `post({ type: 'Undo' })`, se espera a que `codeText` ya no tenga `nuevo`, Ctrl+S; `win.html` es `WINP`.
- [ ] **Step 2:** e2e `E2E_ONLY=fines` → fallan 2, 3, 4, 5 y 6.
- [ ] **Step 3:** implementar en `main.rs`:
  - `push_code`, rama del documento: a la vista va `eol::view_text(&self.code_text)`.
  - `SetSource`: `if let Some(text) = eol::from_view(&self.code_text, &html)` → `ReplaceDocument::new(&text)`, y al aceptarse, `self.code_text = text`.
  - `select_from_cursor`: `eol::view_offset_to_byte(&self.code_text, offset)`.
  - `show_in_code`: `eol::view_line_col(&self.code_text, r.start)` y `eol::view_len(&self.code_text[r])`.
  - `line_col_utf16` y `utf16_to_byte`: si quedan sin más uso que las pruebas, pasan a `eol.rs` como ayudas de prueba.
- [ ] **Step 4:** `cargo test --workspace` en verde; `RUSTFLAGS="-D warnings" cargo build` limpio; `cargo build`; e2e `E2E_ONLY="fines,código,página"` → todo en verde (`código` y `página` usan páginas con `\n`: no cambian).
- [ ] **Step 5:** commit `shell: la vista de código conserva los fines de línea del documento`.

### Task 7: Buscar y Reemplazar en el sitio con un documento con `\r\n`

**Files:** Modify `main.rs`, `scripts/e2e/paridad.js`.

**Interfaces — Consumes:** `eol::{view_text, replacement}`.

- [ ] **Step 1: e2e que falla** (se añade a `fines`):
  7. «un resultado de varias líneas en una página con \r\n selecciona justo su texto»: `openMenu(s, 'search')`, clic en `#sregex`, se busca `Cabecera</h1>\s+<p`; hay un resultado, en `win.html`; clic en él; `codePicked` es `Cabecera</h1>\n<p`.
- [ ] **Step 2:** e2e `E2E_ONLY=fines` → falla la 7 (selecciona un carácter de más).
- [ ] **Step 3:** implementar. `search_site`: el documento va como `eol::view_text(…)`. `replace_in_site`, rama del documento: `match eol::replacement(&html_del_documento, f.from_len, &f.text)` → `None` cuenta como desfasado; `Some(text)` → `ReplaceDocument::new(&text)`.
- [ ] **Step 4:** `cargo test --workspace` en verde; `RUSTFLAGS="-D warnings" cargo build` limpio; `cargo build`; e2e `E2E_ONLY="fines,tipos"` → todo en verde.
- [ ] **Step 5:** commit `shell: Buscar en el sitio ve el documento como la vista de código`.

### Task 8: documentos y verificación final

**Files:** Modify `README.md`, `docs/fusion-paridad.md`, `scripts/e2e/README.md`.

- [ ] **Step 1:** `README.md`: dónde quedan las copias (carpeta de datos, `backups`, con la ruta del archivo; en modo portable, junto al programa), que la carpeta puede contener archivos delicados y no forma parte de ningún sitio, las dos órdenes de Archivo, y que una página con fines de línea de Windows los conserva también desde la vista de código. Se retira el aviso de la `.bak` junto a los `.php`.
- [ ] **Step 2:** `docs/fusion-paridad.md`: la fila «Copia `.bak` antes de la primera sobrescritura» y §3.4 (lo aplazado de la Fase 8 que esta fase cierra); `scripts/e2e/README.md`: los escenarios `copias` y `fines` y la lista completa de `E2E_ONLY`.
- [ ] **Step 3: verificación completa.** `cargo test --workspace` (anotar los totales); `RUSTFLAGS="-D warnings" cargo build`; `cargo clippy --workspace --all-targets` en la base (core 14, shell 7, 8 en pruebas); las cinco pruebas JS con `node`; `check_scripts.js` → `scripts: ok`; `cargo build`; e2e completa sin «diálogos»: `E2E_ONLY="página,plantilla,subcarpeta,bloqueo,portable,recientes,revertir,código,tipos,copias,fines"` → todas correctas.
- [ ] **Step 4:** commit `docs: la Fase 9 (guardado seguro) en el README, la paridad y la e2e`.
