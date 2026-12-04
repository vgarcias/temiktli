# Fase 7 — Comandos de la vista de código — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ocho comandos nuevos en la vista de código (comentar, duplicar línea, mayúsculas, minúsculas, ir a línea, etiqueta padre, etiqueta hija, equilibrar llaves) y el resaltado de la etiqueta pareja, con atajos y en **Edición → Código ▸**.

**Architecture:** La lógica es un módulo de funciones puras, `codeops.js` (texto + selección → cambio + selección nueva), con pruebas de node, incrustado en `code.html` como `find.js`. `code.html` solo cablea teclas, la barra de «Ir a línea» y la capa de marcas; los cambios de texto se aplican con `insert()` para conservar el deshacer nativo. El menú manda un mensaje a Rust, que lo reenvía a la vista de código.

**Tech Stack:** JavaScript sin dependencias (webview), Rust (`temiktli-shell`, `temiktli-core`), pruebas con `node` y `cargo test`, e2e con Playwright sobre CDP.

**Spec:** `docs/superpowers/specs/2026-12-03-fase7-comandos-de-codigo-design.md`. Las «Suposiciones del autor» 1 a 16 de la spec son parte de este plan: cada tarea cita las suyas.

## Global Constraints

- Solo la rama `fusion`; commits pequeños en español (`shell: …`, `core: …`, `docs: …`); **sin push**.
- Todo texto nuevo de la interfaz, en los 7 idiomas (`crates/temiktli-shell/locales/{en,es,fr,pt,de,it,pl}.json`), con claves enteras, vía `python handoff/i18n-tools/add_keys.py crates/temiktli-shell/locales <spec.json>`. Sin nombres de productos de terceros.
- Sin avisos nuevos de clippy (base: core 14, shell 7, 8 en pruebas); `RUSTFLAGS="-D warnings" cargo build` limpio. `cargo` necesita `export PATH="$HOME/.cargo/bin:$PATH"`.
- Cada cambio de texto es **una** llamada a `insert()` sobre un tramo seleccionado: un solo Ctrl+Z lo deshace.
- Ningún atajo con Ctrl actúa si Alt también está pulsado (AltGr escribe caracteres); Alt+flecha no actúa con Ctrl ni con Mayús.
- La e2e usa la copia portable; el escenario «diálogos» no se ejecuta sin permiso del usuario. Nunca dos e2e a la vez.
- Atajos: comentar `Ctrl+/`, duplicar `Ctrl+D`, mayúsculas `Ctrl+Mayús+U`, minúsculas `Ctrl+U`, ir a línea `Ctrl+G`, padre `Alt+↑`, hija `Alt+↓`, llaves `Ctrl+M`. Solo con el foco en `#src`.
- Nombres de comando (teclas, menú y Rust usan los mismos): `comment`, `duplicate`, `upper`, `lower`, `goto`, `parent`, `child`, `balance`.

## Review Focus

1. **AltGr (Ctrl+Alt) al escribir**: no debe disparar ningún atajo. Prueba en la Tarea 5 (e2e: `Control+Alt+d` no cambia el texto).
2. **HTML a medio escribir o mal formado** en el lector de etiquetas: ni excepción ni bucle. Prueba en la Tarea 3 (entradas rotas).
3. **Página de plantilla**: un comando sobre una línea fuera de las regiones editables se rechaza como cualquier edición y el código vuelve a su texto. Prueba en la Tarea 5 (e2e, escenario `bloqueo`).
4. **Sugerencias o Buscar abiertos**: Alt+↑ cierra la lista y selecciona; con coincidencias de Buscar a la vista no se pinta la pareja; «Ir a línea» cierra Buscar. Pruebas en las Tareas 5 y 6 (e2e).
5. **Documento grande**: la pareja no se calcula por encima de `PAIR_LIMIT`. Prueba en la Tarea 3.

Sin prueba automática posible: que el navegador incrustado no se quede con Ctrl+G, Ctrl+U, Ctrl+D o Ctrl+M pulsados en un teclado real (la e2e envía las teclas por depuración). Va como comprobación manual del usuario en el cierre.

---

## Convenciones de `codeops.js`

- Forma del módulo: como `find.js` (`'use strict'`, función envolvente, `root.codeOps = {…}`, `module.exports` si hay `module`). Sin DOM ni textos de interfaz.
- `Edit = { start, end, text, selStart, selEnd }`: sustituir `[start, end)` del texto viejo por `text` y seleccionar `[selStart, selEnd)` en el texto nuevo.
- `Sel = { selStart, selEnd }`. `null` = no hacer nada.
- En las pruebas: `const apply = (t, e) => t.slice(0, e.start) + e.text + t.slice(e.end);` y `const picked = (t, s) => t.slice(s.selStart, s.selEnd);`.

---

### Task 1: `codeops.js`: líneas, mayúsculas e ir a línea

**Files:**
- Create: `crates/temiktli-shell/assets/codeops.js`, `crates/temiktli-shell/assets/codeops.test.js`
- Modify: `crates/temiktli-shell/assets/code.html` (bloque `<script>` con `/*CODEOPS_JS*/` tras el de `/*FIND_JS*/`), `crates/temiktli-shell/src/main.rs` (`CODEOPS_JS`, `code_page()`, prueba de marcadores)

**Interfaces:**
- Produces: `codeOps.lineRange(text, a, b) -> {start, end}`; `duplicateLines(text, a, b) -> Edit`; `changeCase(text, a, b, upper) -> Edit | null`; `lineCount(text) -> number`; `gotoTarget(text, input) -> number | null`.

- [ ] **Step 1: pruebas que fallan** en `codeops.test.js` (`node crates/temiktli-shell/assets/codeops.test.js`), con `T = 'uno\ndos\ntres'`:
  - `lineRange(T, 5, 5)` = `{start: 4, end: 7}`; `lineRange(T, 0, 8)` = `{start: 0, end: 7}` (suposición 1); `lineRange(T, 12, 12)` = `{start: 8, end: 12}`.
  - `duplicateLines(T, 5, 5)`: `apply` = `'uno\ndos\ndos\ntres'`, selección `[9, 9]`.
  - `duplicateLines(T, 12, 12)`: `'uno\ndos\ntres\ntres'`, selección `[17, 17]`.
  - `duplicateLines(T, 0, 8)`: `'uno\ndos\nuno\ndos\ntres'`, selección `[8, 16]`.
  - `changeCase('hola mundo', 5, 10, true)` → `'hola MUNDO'`, `[5, 10]`; `changeCase('año nuevo', 1, 1, true)` → `'AÑO nuevo'`, `[1, 1]`; `changeCase('hola mundo', 4, 4, true)` → `'HOLA mundo'`; `changeCase('straße', 0, 6, true)` → `'STRASSE'`, `[0, 7]`; `changeCase('<DIV>', 1, 4, false)` → `'<div>'`; `changeCase('a  b', 2, 2, true)` = `null`; `changeCase('HOLA', 0, 4, true)` = `null`.
  - `lineCount('a\nb\n')` = 3; `lineCount('')` = 1.
  - `gotoTarget(T, '2')` = 4; `'2:3'` → 6; `'99'` → 8; `'0'` → 0; `'2:99'` → 7; `' 3 '` → 8; `'2:0'` → 4; `'abc'` y `''` → `null`.
- [ ] **Step 2:** ejecutar → falla (`Cannot find module './codeops.js'`).
- [ ] **Step 3:** implementar las cinco funciones. «Palabra» = `[\p{L}\p{N}_]+` que contiene o toca el cursor (suposición 6). `gotoTarget` acepta `^\s*(\d+)\s*(?::\s*(\d+))?\s*$`, línea y columna desde 1, recortadas al rango (suposición 7).
- [ ] **Step 4:** ejecutar → pasa.
- [ ] **Step 5: incrustar.** Prueba de Rust primero: en `code_page_embeds_the_highlighter_without_breaking_out_of_its_script` añadir `"/*CODEOPS_JS*/"` a los marcadores, `page.contains("root.codeOps")` y subir a 6 el número de `</script`. `cargo test -p temiktli-shell code_page` → falla. Añadir `const CODEOPS_JS`, el `.replacen` y el bloque en `code.html` → pasa.
- [ ] **Step 6:** `cargo test --workspace` verde. Commit `shell: codeops.js con duplicar línea, mayúsculas e ir a línea`.

### Task 2: `codeops.js`: comentar y descomentar

**Files:** Modify `codeops.js`, `codeops.test.js`.

**Interfaces:**
- Consumes: `lineRange`.
- Produces: `languageAt(text, pos, base) -> 'html' | 'css' | 'js'` (`base` = `'html'` o `'css'`, el modo de la pestaña); `toggleComment(text, a, b, base) -> Edit | {error: 'nested'} | null`.

- [ ] **Step 1: pruebas que fallan** (suposiciones 2, 3 y 4):
  - `languageAt`: con `D = '<p>a</p>\n<style>\n.a { color: red; }\n</style>\n<script>\nlet a = 1;\n</script>\n<p>b</p>'`: en `.a` → `'css'`; en `let` → `'js'`; en `<p>b` → `'html'`; en `<style>` → `'html'`; `languageAt('a { }', 2, 'css')` → `'css'`.
  - HTML, línea del cursor: `'<ul>\n  <li>uno</li>\n</ul>'` con el cursor en `uno` → `'<ul>\n  <!-- <li>uno</li> -->\n</ul>'`, y el cursor sigue sobre la misma letra (5 más allá). Repetido sobre el resultado → el original.
  - HTML, dos líneas: `'<p>a</p>\n<p>b</p>\n<p>c</p>'` con `[0, 18)` → `'<!-- <p>a</p>\n<p>b</p> -->\n<p>c</p>'`; la selección queda sobre las dos líneas enteras.
  - Cursor dentro de un comentario de varias líneas: `'<div>\n<!-- <p>a</p>\n<p>b</p> -->\n</div>'` con el cursor en `b` → `'<div>\n<p>a</p>\n<p>b</p>\n</div>'`.
  - Anidado: `'<p>x</p>\n<!-- nota -->\n<p>y</p>'` seleccionado entero → `{error: 'nested'}`; `'<p>x</p> <!-- n -->'` con el cursor en `x` → `{error: 'nested'}`; con el cursor en `n` → `'<p>x</p> n'`.
  - En blanco: `toggleComment('a\n\nb', 2, 2, 'html')` = `null`.
  - CSS: `toggleComment('.a { color: red; }', 3, 3, 'css')` → `'/* .a { color: red; } */'`, y de vuelta.
  - CSS dentro de `<style>`: en `D`, cursor en `.a` → esa línea queda `/* .a { color: red; } */`.
  - JS: `'<script>\n  let a = 1;\n\n    let b = 2;\n</script>'` con las tres líneas de dentro seleccionadas → `'<script>\n  // let a = 1;\n\n  //   let b = 2;\n</script>'`, y de vuelta. Con una línea ya comentada y otra no → se añade `// ` a las dos.
- [ ] **Step 2:** ejecutar → falla. **Step 3:** implementar. **Step 4:** pasa.
- [ ] **Step 5:** commit `shell: codeops.js comenta y descomenta según el lenguaje`.

### Task 3: `codeops.js`: lector de etiquetas, pareja, padre e hija

**Files:** Modify `codeops.js`, `codeops.test.js`.

**Interfaces:**
- Produces: `PAIR_LIMIT = 300000`; `scanTags(text) -> Tag[]` con `Tag = {kind: 'open'|'close'|'void', name, start, end, nameStart, nameEnd}` (`name` en minúsculas; `void` = etiqueta vacía o `<x />`); `matchingTag(text, pos) -> [{start, end}, {start, end}] | null` (tramos de los **nombres**: primero el de la etiqueta del cursor, después su pareja); `selectParent(text, a, b) -> Sel | null`; `selectChild(text, a, b) -> Sel | null`.

- [ ] **Step 1: pruebas que fallan** (suposiciones 8, 9, 10 y 12), con `H = '<div class="a">\n  <p>uno <b>dos</b></p>\n  <img src="x>y.png">\n  <p>tres\n</div>'`:
  - `scanTags(H)` da, en orden, `open div, open p, open b, close b, close p, void img, open p, close div`; `<img src="x>y.png">` es una sola etiqueta.
  - `scanTags('<!-- <div> -->\n<script>if (a<b) {}</script>\n<span>x</span>')` → nombres `script, script, span, span`.
  - `matchingTag(H, 1)` → `[{start: 1, end: 4}, <nombre del </div>>]`; en el nombre de `</b>` → su `<b>` de apertura segundo; en `img`, en el segundo `<p>` (sin cierre) y en texto → `null`. `<DIV></div>` empareja.
  - `matchingTag` = `null` si `text.length > PAIR_LIMIT` (un `<p>x</p>` seguido de espacios hasta pasar el límite).
  - `selectParent`: cursor en `dos` → `'<b>dos</b>'`; con eso seleccionado → `'<p>uno <b>dos</b></p>'`; otra vez → el `<div>…</div>` entero; otra vez → `null`. Cursor en el nombre del primer `<p>` → `'<p>uno <b>dos</b></p>'`. Cursor en `tres` → el `<div>` entero (el `<p>` sin cierre ocupa solo su etiqueta).
  - `selectChild`: con el `<div>` entero seleccionado → `'<p>uno <b>dos</b></p>'`; con ese `<p>` → `'<b>dos</b>'`; con el `<b>` → `null`; sin selección y el cursor en `uno` → `'<b>dos</b>'`.
  - `'<ul><li>a<li>b</ul>'`: `matchingTag` en `ul` empareja con `/ul`; en cualquier `li` → `null`.
  - Rotas, sin excepción: para cada una de `'<div'`, `'<div class="a'`, `'<!-- sin fin'`, `'</p>'`, `'<'`, `'<<>>'`, `'<script>sin fin'`: `scanTags` devuelve un array, y `matchingTag(x, 1)`, `selectParent(x, 0, 0)` y `selectChild(x, 0, 0)` devuelven `null`.
- [ ] **Step 2:** ejecutar → falla. **Step 3:** implementar. Emparejar con una pila: un cierre cierra la apertura más cercana con su nombre y deja como «solo su etiqueta» las que quedaban por encima; un cierre sin apertura se ignora. **Step 4:** pasa.
- [ ] **Step 5:** commit `shell: codeops.js lee etiquetas: pareja, padre e hija`.

### Task 4: `codeops.js`: equilibrar llaves

**Files:** Modify `codeops.js`, `codeops.test.js`.

**Interfaces:**
- Consumes: `languageAt`.
- Produces: `balance(text, a, b, base) -> Sel | null`.

- [ ] **Step 1: pruebas que fallan** (suposición 11). Sucesión de tramos desde el par más interior: lo de dentro, el par con sus llaves, lo de dentro del siguiente…; se elige el primero que contiene la selección y no es igual a ella.
  - `C = '.a { color: rgb(1, 2, 3); }\n.b { margin: 0; }'`, modo `'css'`, cursor en `2`: `'1, 2, 3'` → `'(1, 2, 3)'` → `' color: rgb(1, 2, 3); '` → `'{ color: rgb(1, 2, 3); }'` → `null`. Cursor entre las dos reglas → `null`.
  - Cadenas y comentarios no cuentan: `'.a { content: "}"; /* } */ color: red; }'`, cursor en `red` → todo lo que hay entre la primera `{` y la última `}`.
  - JS dentro del HTML: `'<script>\nfunction f(a) { return [a, "]"]; }\n</script>'`, cursor en la `a` del array → `'a, "]"'`.
  - Comentario de línea en JS: `'<script>\nif (x) { // }\n  y();\n}\n</script>'`, cursor en `y` → lo de dentro de las llaves, de varias líneas.
  - Sin cierre: `'a } b { c'` (css), cursor en `c` → `null`. Cierre de otro tipo se ignora: `'f(a] b)'`, cursor en `b` → `'a] b'`.
  - HTML: `'<p>{nombre}</p>'`, cursor en `nombre` → `'nombre'`.
- [ ] **Step 2:** falla. **Step 3:** implementar: el bloque es la hoja CSS, el contenido del `<style>`/`<script>` del cursor o el HTML entero; en CSS y JS se saltan cadenas (`'…'`, `"…"`, y `` `…` `` en JS) y comentarios (`/* */`, y `//` en JS); en HTML no se salta nada. **Step 4:** pasa.
- [ ] **Step 5:** commit `shell: codeops.js equilibra llaves`.

### Task 5: teclas en la vista de código, barra «Ir a línea» y aviso

**Files:**
- Modify: `crates/temiktli-shell/assets/code.html`, `crates/temiktli-core/src/protocol.rs`, `crates/temiktli-core/src/lib.rs` (prueba de JSON), `crates/temiktli-shell/src/main.rs`, los 7 locales, `scripts/e2e/paridad.js`

**Interfaces:**
- Consumes: todo `codeOps`.
- Produces: en `code.html`, `runCommand(name)` y `window.__code.command(name)` (enfoca `#src` y ejecuta); barra `#gotobar` con campo `#gq`, contador `#gcount` y botón `#gclose`; mensaje `FromWebview::CodeNotice { notice: String }` (hoy solo `"comment_nested"`); claves `code.goto.label`, `code.goto.placeholder`, `code.goto.close`, `status.comment_nested`.

- [ ] **Step 1: e2e que falla.** Escenario nuevo `código` (`scenarioCode(root)`, abre `normal.html`; registrarlo junto a los demás). Con una ayuda `at(needle, offset)` que pone el cursor en `ta.value.indexOf(needle) + offset` y otra `select(needle)`:
  - Ctrl+D con el cursor en `Cabecera`: la línea `<h1 class="titulo">Cabecera</h1>` aparece dos veces; **un** Ctrl+Z la deja una vez.
  - Ctrl+/ en esa línea → `<!-- <h1 class="titulo">Cabecera</h1> -->`; otra vez → como estaba.
  - Con esa línea comentada, seleccionar desde su principio hasta el final de la siguiente y Ctrl+/ → el texto no cambia y la barra de estado dice «No se puede comentar». Después, Ctrl+/ en la línea para dejarla como estaba.
  - `select('Cabecera')` + Ctrl+Mayús+U → `CABECERA` (sigue seleccionada); Ctrl+U → `cabecera`.
  - `Control+Alt+d` no cambia el texto (Review Focus 1).
  - Ctrl+G: `#gotobar` visible, foco en `#gq`, `#gcount` muestra `1–<líneas>`; escribir `3:2` + Enter → `selectionStart` = `codeOps.gotoTarget(texto, '3:2')`, barra oculta, foco en `#src`. Ctrl+G + Esc → barra oculta, cursor sin mover. Con Buscar abierto, Ctrl+G lo cierra (Review Focus 4).
  - Cursor en `Contenido propio` + Alt+↑ → seleccionado `<p>Contenido propio</p>`; Alt+↑ otra vez → empieza por `<body>` y acaba en `</body>`; Alt+↓ → `<h1 class="titulo">Cabecera</h1>`.
  - Con la lista de sugerencias abierta (escribir `<d` al final de una línea), Alt+↑ la cierra y hay selección (suposición 16).
  - Pestaña CSS (`OpenCss` de `css/main.css`): cursor en `color` + Ctrl+M → seleccionado ` color: #336699; `; otra vez → `{ color: #336699; }`. Ctrl+/ → `/* .titulo { color: #336699; } */`.
  - En el escenario `bloqueo` (página de plantilla): Ctrl+D con el cursor en la cabecera fija → tras el rechazo, el texto del código vuelve a tener esa línea una sola vez (Review Focus 3).
- [ ] **Step 2:** `E2E_ONLY=código,bloqueo` → fallan las comprobaciones nuevas.
- [ ] **Step 3: `code.html`.** `applyEdit(edit)` = `suppress = true; ta.setSelectionRange(edit.start, edit.end); insert(edit.text); suppress = false; ta.setSelectionRange(edit.selStart, edit.selEnd)`. `runCommand(name)` reparte a `codeOps` con `mode` como `base`; `parent` y `child` solo en modo `'html'`; `{error: 'nested'}` → `send({type: 'CodeNotice', notice: 'comment_nested'})`. Una selección nueva se trae a la vista como hace `reveal`. Teclas en el `keydown` de `#src`: Alt+↑/↓ (sin Ctrl ni Mayús) **antes** del bloque de sugerencias, cerrando la lista; las de Ctrl, con `!e.altKey`: `/` (o `NumpadDivide`), `d`, `u` (con Mayús → `upper`), `g`, `m`.
- [ ] **Step 4: barra.** `#gotobar` con la clase y el sitio de `#findbar`. Abrirla cierra Buscar y `openFind` la cierra. Enter salta (`gotoTarget`; `null` no hace nada), Esc cierra; en ambos casos el foco vuelve a `#src`. `#gcount` = `'1–' + lineCount`.
- [ ] **Step 5: Rust.** Prueba primero en `lib.rs` (`the_code_view_messages_are_read_from_json`: `{"type":"CodeNotice","notice":"comment_nested"}`), que falla; añadir la variante con su comentario. En `handle()`: `"comment_nested"` → `self.status = t("status.comment_nested")`; otra cosa se ignora; `CodeNotice` entra en `reports`.
- [ ] **Step 6: textos** en los 7 idiomas (es: «Ir a línea», «línea o línea:columna», «Cerrar», «No se puede comentar: lo seleccionado ya contiene un comentario.»).
- [ ] **Step 7:** `cargo test --workspace`, compilación estricta, `E2E_ONLY=código,bloqueo` → todo verde.
- [ ] **Step 8:** commit `shell: atajos de código (comentar, duplicar, mayúsculas, ir a línea, padre, hija y llaves)`.

### Task 6: resaltar la etiqueta pareja

**Files:** Modify `crates/temiktli-shell/assets/find.js`, `find.test.js`, `code.html`, `scripts/e2e/paridad.js`.

**Interfaces:**
- Consumes: `codeOps.matchingTag`.
- Produces: `htmlFind.marksHtml(text, matches, cur, cls)`: `cls` (opcional, por defecto `'m'`) es la clase de las marcas que no son la actual.

- [ ] **Step 1: pruebas que fallan.** `find.test.js`: `marksHtml('a<b>', [{start: 1, end: 4}], -1, 'pair')` = `'a<mark class="pair">&lt;b&gt;</mark>'`, y sin el cuarto argumento sigue dando `class="m"`. e2e (escenario `código`): con el cursor en el `h1` de `<h1 class="titulo">`, `#mkc mark.pair` son dos y ambos dicen `h1`; con el cursor en `Cabecera`, ninguno; con Buscar abierto y coincidencias, ninguno (Review Focus 4).
- [ ] **Step 2:** fallan. **Step 3:** implementar: `updatePair()` con el mismo retardo que `reportCursor` (120 ms), al mover el cursor, al hacer clic y al escribir; solo en modo `'html'`, sin selección. `renderMarks` pinta, por este orden de prioridad: coincidencias de Buscar, marca del lienzo (`extMark`), pareja (ordenada por posición). Estilo `#mkc mark.pair` con `var(--accent-soft)`. **Step 4:** pasan.
- [ ] **Step 5:** commit `shell: la vista de código resalta la etiqueta pareja`.

### Task 7: Edición → Código ▸

**Files:** Modify `crates/temiktli-shell/assets/popup.html`, `crates/temiktli-core/src/protocol.rs`, `crates/temiktli-core/src/lib.rs`, `crates/temiktli-shell/src/main.rs`, los 7 locales, `scripts/e2e/paridad.js`.

**Interfaces:**
- Consumes: `window.__code.command(name)`.
- Produces: `FromWebview::CodeCommand { name: String }`; en `main.rs`, `fn code_command_js(name: &str) -> Option<String>` (el JS que se evalúa en la vista de código, solo para los ocho nombres); en `popup.html`, `#i-code` (opción con `data-sub="code"`), `#sub-code` y una opción por comando con `data-code="<nombre>"` e `id="c-<nombre>"`; claves `menu.edit.code`, `menu.code.{comment,duplicate,upper,lower,goto,parent,child,balance}`, `keys.to_upper`.

- [ ] **Step 1: pruebas que fallan.** `lib.rs`: `{"type":"CodeCommand","name":"duplicate"}` se lee. `main.rs`: `code_command_js("duplicate")` contiene `__code.command("duplicate")`; `code_command_js("x\");alert(1)//")` y `code_command_js("")` = `None`. e2e (escenario `código`): Edición → Código → Duplicar línea duplica la línea del cursor y el foco queda en `#src`; los ocho `kbd` del submenú no están vacíos; con la pestaña CSS activa, `#c-parent` y `#c-child` están desactivados; con la disposición «solo lienzo» (`SetLayout` `canvas`), `#i-code` está desactivado.
- [ ] **Step 2:** fallan.
- [ ] **Step 3: implementar.** `handle()`: `CodeCommand` → `close_menu()` y, si la vista de código está visible y el nombre vale, enfocar la vista de código y evaluar el JS. `popup.html`: la opción «Código» y una regla van tras la regla de Rehacer; clic en un `[data-code]` → `close(); send({type: 'CodeCommand', name})`; `wireSubmenus('m-edit')`; una opción de submenú desactivada no lo abre; `refreshCommands()` desactiva `#i-code` sin `state.code_open` y `#c-parent`/`#c-child` con `state.active_file`. La ayuda de atajos (`buildHelp`, grupo `menu.help.code`) gana las ocho filas con las mismas claves `menu.code.*`.
- [ ] **Step 4: textos** en los 7 idiomas (es: «Código», «Comentar / descomentar», «Duplicar línea», «A mayúsculas», «A minúsculas», «Ir a línea…», «Seleccionar etiqueta padre», «Seleccionar etiqueta hija», «Equilibrar llaves», `Ctrl+Mayús+U`).
- [ ] **Step 5:** `cargo test --workspace`, clippy contra la base, compilación estricta, pruebas JS, `E2E_ONLY=código` → verde.
- [ ] **Step 6:** commit `shell: Edición → Código con los comandos de la vista de código`.

---

## Cierre de la fase

- [ ] `docs/fusion-paridad.md` §1.5: las filas «Comentar / descomentar», «Seleccionar padre / hijo, equilibrar llaves», «Duplicar línea, cambiar mayúsculas, ir a línea» y «Resaltar etiqueta pareja» pasan a «✅ Hecho en la Fase 7» con una línea de cómo quedó; §3.4 lo refleja. `README.md`: los comandos en la vista de código. `scripts/e2e/README.md`: escenario `código`. Commit `docs: …`.
- [ ] `RUSTFLAGS="-D warnings" cargo build`, `cargo test --workspace`, clippy contra la base, las cinco pruebas JS (`*.test.js`), sintaxis de los scripts incrustados y e2e completa sin «diálogos».
- [ ] Revisión final de la rama de la fase con un revisor independiente; una pasada de arreglos.
- [ ] Resumir al usuario, con las decisiones tomadas y los menores aplazados, y pedirle la comprobación manual con teclado real: Ctrl+/ (en su teclado), Ctrl+D, Ctrl+U, Ctrl+Mayús+U, Ctrl+G, Ctrl+M y Alt+↑/↓ en la vista de código. **Esperar confirmación** antes de la fase siguiente.
