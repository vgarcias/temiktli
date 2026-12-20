# Fase 23: anchos, color de PHP y etiquetas mal cerradas — plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** dos anchos de prueba más, color para los `.php` y avisos en Revisión donde el analizador de HTML tuvo que reparar la página.

**Architecture:** `spanparse.rs` anota en qué etiqueta reparó html5ever; un módulo nuevo del core, `tagcheck.rs`, convierte cada reparación en un aviso con su causa; `Document::review` lo une a `lint()` y el shell lo enseña. El color de PHP vive en `highlight.js`; los anchos, en las listas que ya existen.

**Tech Stack:** Rust 2024, html5ever 0.39, JavaScript sin dependencias en `assets/`, Playwright para los e2e.

**Spec:** `docs/superpowers/specs/2026-12-20-fase23-anchos-php-etiquetas-design.md`

## Global Constraints

- Sin dependencias nuevas. Se trabaja en `main`; un commit por tarea; no se sube nada sin permiso.
- Solo hay aviso donde html5ever señaló una reparación. No cuentan los errores del tokenizador ni los del doctype.
- Textos nuevos en los 7 idiomas (`de en es fr it pl pt`), con las mismas claves y marcas en todos.
- Anchos: 375, 414, 768, 1024, 1280. Resumen a partir de 20 avisos de la misma regla y etiqueta.
- Invariante de `highlight.js`: el texto visible es exactamente el de entrada.
- Un `.php` sigue sin lienzo, sin sugerencias, sin Ctrl+/, sin BOM al convertir y con su `<meta charset>` leído.
- Revisar tras guardar 800 KB tarda lo mismo que hoy (margen del 10 %).
- `cargo clippy --workspace --all-targets -- -D warnings` limpio y `cargo test --workspace` en verde al cerrar cada tarea.

## Review Focus

1. Editar en el lienzo y pulsar Revisar sin guardar: los avisos y sus líneas son los del texto actual. (Tarea 4)
2. Página con `\r\n` y tildes antes de la etiqueta: la línea y el salto al código son correctos. (Tarea 3)
3. El mismo fallo repetido cientos de veces (`<font>` sin cerrar en cada celda): la lista se resume y no desplaza a los demás avisos. (Tarea 3)
4. Un `.php` de WordPress con bloques entre atributos y un `?>` dentro de una cadena: el resto del archivo conserva su color. (Tarea 5)
5. Un `.php` en Windows-1252 con su `<meta charset>`: se abre con sus tildes tras cambiar de lenguaje. (Tarea 5)

---

### Task 1: anotar las reparaciones al localizar las etiquetas

**Files:**
- Modify: `crates/temiktli-core/src/spanparse.rs` (`Spans`, `State`, `SpanSink::process_token`, `SpanDom::parse_error`, `parse_spans`)
- Test: el `mod tests` del mismo archivo

**Interfaces:**
- Produces:
  ```rust
  /// Una reparación del analizador: en qué etiqueta (índice en `Spans::tags`; `None`, al final del archivo).
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub(crate) struct Repair { pub tag: Option<usize>, pub slash: bool }
  // Spans gana: pub repairs: Vec<Repair>
  ```
  `slash` es `true` solo para el mensaje `"Unacknowledged self-closing tag"`: la barra de `<div/>`.

- [ ] **Step 1: prueba que falla**

```rust
/// (texto de la etiqueta o "EOF", barra) de cada reparación.
fn repairs_of(src: &str) -> Vec<(String, bool)> {
    let s = parse_spans(src).unwrap();
    s.repairs.iter().map(|r| (r.tag.map_or("EOF".into(), |i| src[s.tags[i].scan.start..s.tags[i].scan.end].to_string()), r.slash)).collect()
}

#[test]
fn notes_where_the_parser_repaired() {
    let page = |body: &str| format!("<!DOCTYPE html><html><head><title>t</title></head><body>{body}</body></html>");
    assert_eq!(repairs_of(&page("<ul><li>a<li>b</ul><p>x<p>y<br>")), []);
    assert_eq!(repairs_of(&page("<div>a</div></div>")), [("</div>".to_string(), false)]);
    assert!(repairs_of(&page("<div class=c/>")).contains(&("<div class=c/>".to_string(), true)));
    assert!(repairs_of("<!DOCTYPE html><div>").contains(&("EOF".to_string(), false)));
    // Ni el doctype que falta ni los errores de caracteres son reparaciones de una etiqueta.
    assert_eq!(repairs_of("<p>a &foo; &#0; b</p>"), []);
}
```

- [ ] **Step 2: ejecutarla.** `cargo test -p temiktli-core --lib notes_where` → no compila: falta `repairs`.
- [ ] **Step 3: implementar.** `State` guarda las reparaciones en bruto y si el token actual es el final del archivo (`Token::EOFToken`). `SpanDom::parse_error` anota solo si el token actual es una etiqueta o el final, y sigue llamando a `self.dom.parse_error`. En `parse_spans`, los índices se traducen a `tags`: una etiqueta que `locate` descarta se lleva sus reparaciones. Varias iguales en la misma etiqueta cuentan una vez.
- [ ] **Step 4: ejecutar** `cargo test -p temiktli-core` → todo pasa.
- [ ] **Step 5: commit** `core: localizar las etiquetas anota dónde reparó la página el analizador`.

---

### Task 2: de reparación a aviso (`tagcheck.rs`)

**Files:**
- Create: `crates/temiktli-core/src/tagcheck.rs` (y `mod tagcheck;` en `lib.rs`)
- Test: su `mod tests`

**Interfaces:**
- Consumes: `Spans { elems, tags, repairs }`, `Repair { tag, slash }`.
- Produces:
  ```rust
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub(crate) enum TagFault { Unclosed, Stray, Misplaced }
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub(crate) enum Hint { None, SlashDoesNotClose, ParagraphAlreadyClosed, BrEndTag }
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub(crate) struct TagNote {
      pub fault: TagFault,
      pub hint: Hint,
      pub tag: String,            // nombre en minúsculas
      pub at: usize,              // byte donde empieza la etiqueta culpable
      pub element: Option<usize>, // índice en `Spans::elems`
      pub cause: Option<usize>,   // etiqueta donde reparó el analizador; None = final del archivo
  }
  pub(crate) fn tag_notes(spans: &Spans) -> Vec<TagNote>  // por orden de `at`
  ```

**Algoritmo** (la firma y las pruebas no lo determinan):

1. Se recorren las etiquetas con una pila de elementos abiertos, como `SourceMap::build_located`: al llegar una de inicio salen de la pila los que no contienen a su elemento. No se apilan los vacíos ni los de SVG o MathML con `/>`.
2. Lo que hay entre `<template>` y su cierre se salta entero, con sus reparaciones.
3. Un cierre busca su apertura desde arriba de la pila y se detiene en `td`, `th`, `caption` o `table`, salvo que sea la que busca.
4. En una etiqueta **con** reparación (sin contar la de la barra, que solo se recuerda para la pista):
   - cierre sin apertura → `Stray`; pista `ParagraphAlreadyClosed` si es `</p>` y `BrEndTag` si es `</br>`;
   - cierre con apertura, o inicio que saca elementos de la pila → `Unclosed` por cada elemento sacado que no sea de cierre omitible; si no queda ninguno, `Misplaced` en la propia etiqueta;
   - cualquier otro inicio → `Misplaced`.
5. Con reparación al final del archivo → `Unclosed` por cada elemento que siga en la pila y no sea de cierre omitible.
6. Un `Unclosed` cuyo elemento contiene (en `elems`) otro creado por una etiqueta posterior a la causa pasa a `Misplaced` en la etiqueta de la causa.
7. `SlashDoesNotClose` si la etiqueta del elemento sin cerrar llevaba la barra. Un elemento da un aviso como mucho.
8. De cierre omitible, solo para elegir culpable: `p li dt dd tr td th thead tbody tfoot colgroup caption option optgroup rb rt rtc rp html head body`.

- [ ] **Step 1: pruebas que fallan.** Todas con la página completa de la tarea 1 alrededor (`page`):

```rust
// Cada aviso como «Fallo etiqueta pista».
for (body, want) in [
    ("<div><span>x</div>", &["Unclosed span None"][..]),
    ("<div>x", &["Unclosed div None"]),
    ("<section><div class=clear/>x</section>", &["Unclosed div SlashDoesNotClose"]),
    ("<b><i>x</b>y</i>", &["Unclosed i None"]),
    ("<p>a<div>b</div></p>", &["Stray p ParagraphAlreadyClosed"]),
    ("a</br>b", &["Stray br BrEndTag"]),
    ("<table><tr><td>x</div></td></tr></table>", &["Stray div None"]),
    ("<table><tr><td>a</td></tr><div>x</div></table>", &["Misplaced div None"]),
    ("<div><b><i>x</div>", &["Unclosed b None", "Unclosed i None"]),
] { assert_eq!(notes_of(&page(body)), want, "{body}"); }
```

`correct_pages_get_no_notes`, que espera `[]` en: `<template><div><tr><td>x</template>`; una página `<frameset>`; `<svg><g><path/></g></svg>`; `<math><mi>x</mi></math>`; `<ul><li>a<li>b</ul>`; `<table><tr><td>1<td>2<tr><td>3</table>`; `<select><option>a<option>b</select>`; un comentario condicional `<!--[if IE]><div><![endif]-->`; `<basefont size=3>`; y una página sin `<html>`, `<head>` ni `<body>` escritos.

`every_note_comes_from_a_repair_and_every_repair_gets_a_note`: 3000 páginas de unas 20 etiquetas (bloques, tablas, listas, formatos y formularios, con cierres omitidos válidos), generadas con una semilla fija y sin dependencias, cada una con un error inyectado: quitar, repetir o cruzar una etiqueta, añadir un cierre o poner `/>`. Comprueba:
  - toda `cause` está en `repairs`;
  - si hay alguna reparación con `slash == false` fuera de `<template>`, hay al menos un aviso;
  - sin el error inyectado, la página no da ninguno.

- [ ] **Step 2: ejecutarlas.** `cargo test -p temiktli-core --lib tagcheck` → no compila: falta `tag_notes`.
- [ ] **Step 3: implementar `tag_notes`** con el algoritmo de arriba.
- [ ] **Step 4: ejecutar** lo mismo → pasa, en menos de 5 s. Si el generador encuentra una reparación sin aviso, el caso se añade a la tabla con su resultado y se corrige el algoritmo; no se relaja la prueba.
- [ ] **Step 5: commit** `core: cada reparación del analizador se explica con su etiqueta y su causa`.

---

### Task 3: `Document::review`

**Files:**
- Modify: `crates/temiktli-core/src/source.rs` (`SourceMap` guarda los avisos), `lint.rs`, `server.rs`, `lib.rs` (exportar `Review`, `TagCheck`)
- Modify: `crates/temiktli-shell/locales/*.json`, `crates/temiktli-shell/src/main.rs` (los campos nuevos en `finish_review`)
- Test: `lint.rs`, `server.rs`, `crates/temiktli-shell/src/starters.rs`

**Interfaces:**
- Consumes: `tag_notes(&Spans)`.
- Produces:
  ```rust
  // Issue gana, con #[serde(default)]:
  pub line: Option<usize>,  // desde 1; solo en las tres reglas nuevas
  pub pos: Option<usize>,   // byte de su etiqueta en el texto revisado; para ordenar

  #[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
  #[serde(rename_all = "snake_case")]
  pub enum TagCheck { Done, Fragment, ServerCode, Unlocated }
  pub struct Review { pub issues: Vec<Issue>, pub tags: TagCheck }

  impl Document {
      /// `lint()` más las etiquetas mal cerradas. `current`: el texto actual, si no es el que se
      /// leyó al abrir o al guardar (cambios sin guardar).
      pub fn review(&self, current: Option<&str>) -> Review;
      /// Dónde empieza la etiqueta de `id` en el último texto leído.
      pub fn written_at(&self, id: NodeId) -> Option<usize>;
  }
  // server.rs
  /// ¿Hay algún bloque `<% … %>` con instrucciones? No lo son `<%=`, `<%:`, `<%#`, `<%$`, `<%@`, `<%--` ni `<%%`.
  pub(crate) fn has_statements(src: &str) -> bool;
  ```
  Reglas: `unclosed-tag`, `stray-end-tag`, `misplaced-tag`; gravedad `Warning`, categoría `Validation`, sin `fix`. `id` es el del elemento, si lo hay. `lint()` no cambia de firma.

- Claves nuevas en `lint`, con el texto en español:
  - `unclosed_tag`: «`<{tag}>` de la línea {line} no se cierra.»
  - `unclosed_slash`: «`<{tag}/>` de la línea {line} no se cierra: en HTML, la barra final no cierra un `<{tag}>`.»
  - `stray_end_tag`: «`</{tag}>` de la línea {line} sobra: no hay ningún `<{tag}>` abierto.»
  - `stray_p`: «`</p>` de la línea {line} sobra: un bloque, como un `<div>` o una lista, ya había cerrado el párrafo. El navegador añade otro vacío.»
  - `stray_br`: «`</br>` de la línea {line} no existe: el navegador lo lee como `<br>`.»
  - `misplaced_tag`: «`<{tag}>` de la línea {line} está donde HTML no lo permite: el navegador lo recoloca o lo ignora.» (con `</{tag}>` si la etiqueta es un cierre)
  - `repeated`: « (y {n} más como este)»
  - `tags_fragment`: «Etiquetas sin comprobar: es un fragmento de otra página.»
  - `tags_server_code`: «Etiquetas sin comprobar: la página tiene código de servidor que puede abrirlas o cerrarlas.»
  - `tags_unlocated`: «Etiquetas sin comprobar: no se pudieron localizar en el texto.»

- [ ] **Step 1: pruebas que fallan**
  - `a_review_says_the_line_and_the_element`: `"<!DOCTYPE html>\r\n<html>\r\n<body>\r\n<p>ñandú</p><div>\r\n</body></html>"` → un `unclosed-tag` con `line == Some(4)`, `id` del `<div>` y `&src[pos..]` que empieza por `<div>`.
  - `a_stray_end_tag_has_a_line_and_no_element`: `id == None`, `line` correcta y `fix == None`.
  - `repeated_faults_are_summed_up`: 100 `<td><font>x</td>` → 20 avisos `unclosed-tag` de `font`, el último termina en « (y 80 más como este)» y siguen estando los demás avisos de la página.
  - `issues_follow_the_order_of_the_file`: una imagen sin `alt`, un `</div>` de más y otra imagen sin `alt`: dentro de cada gravedad, `pos` no decrece.
  - `unsaved_edits_are_reviewed_in_the_current_text`: abrir una página correcta y llamar a `review(Some(texto con un </div> de más en la línea 2))` → `stray-end-tag` con `line == Some(2)`.
  - `fragments_and_server_code_are_not_judged`: `<div>` suelto en HTML → `Fragment`; `.aspx` completa con `<% if (x) { %><div><% } %>` → `ServerCode`; con `<%: x %>`, `<%= x %>`, `<%# x %>`, `<%$ x %>`, `<%@ Page %>` y `<%-- if --%>` → `Done`; página de contenido → `Fragment`. En los tres primeros casos sin comprobar, ningún aviso de las reglas nuevas.
  - En `starters_pass_the_review`, además, `review(None)` da `TagCheck::Done` y ninguna de las tres reglas.
- [ ] **Step 2: ejecutarlas** → no compilan: falta `review`.
- [ ] **Step 3: implementar.**
  - `SourceMap` guarda `Vec<TagNote>` con `element` traducido a `NodeId`.
  - `review(None)` usa `self.source`; `review(Some(t))` construye `SourceMap::build(t, self)`. Sin mapa → `Unlocated`.
  - HTML es fragmento si no tiene doctype ni `<html>` escrito; una página de servidor, con el `whole_page` de hoy.
  - `pos` se rellena en todos los avisos con elemento escrito. Orden: gravedad y después `pos` (sin él, primero). El resumen se hace antes del tope `MAX_ISSUES`.
- [ ] **Step 4: ejecutar** `cargo test --workspace` (incluye la prueba que compara las claves de los 7 idiomas) → pasa.
- [ ] **Step 5: commit** `core: la revisión dice qué etiquetas no se cierran, sobran o están fuera de sitio`.

---

### Task 4: enseñarlo en Revisión

**Files:**
- Modify: `crates/temiktli-core/src/protocol.rs` (`GoToLine`), `crates/temiktli-shell/src/main.rs` (`start_review`, `finish_review`, `send_review`, `fix_issue`, `review_counts`), `crates/temiktli-shell/src/pages.rs` (`Page.review`), `crates/temiktli-shell/assets/popup.html` (`renderReview`), `locales/*.json` (`menu.review.go_to_line`: «Ir a la línea»)
- Test: `lib.rs` del core (mensaje), `main.rs`

**Interfaces:**
- Consumes: `Document::review(Option<&str>) -> Review`, `Document::written_at`, `Issue.{line,pos}`, `TagCheck`.
- Produces: `FromWebview::GoToLine { line: usize }`; el JSON de `window.__popup.review` gana `"note": string | null`, el texto de `TagCheck` ya traducido.

- [ ] **Step 1: pruebas que fallan**
  - Core: `{"type":"GoToLine","line":7}` se lee como `GoToLine { line: 7 }`.
  - Shell, `the_review_uses_the_current_text_only_with_unsaved_changes`: una función libre `review_page(page: &Page) -> Review` que pasa `None` si `!page.dirty` y el texto de `to_saved_html()` si hay cambios. Abrir `<!DOCTYPE html><html>…<h1>a</h1>\n</div>…`, cambiar el `<h1>` con `SetText` por un texto de dos líneas y comprobar que la línea del `</div>` sube en uno.
  - Shell, `contrast_issues_keep_the_order_of_the_file`: los avisos de contraste entran con `pos = written_at(id)` y la lista queda ordenada por gravedad y `pos`.
  - Popup: el código fuente contiene `GoToLine` y `data.note`.
- [ ] **Step 2: ejecutarlas** → fallan.
- [ ] **Step 3: implementar.** El botón de un aviso se activa con `id` (como hoy) o con `line`; sin `id` manda `GoToLine`, que muestra el código, activa la página y deja `pending_goto` en esa línea, con la misma convención de columnas que `go_to`. La nota va en `#rsummary`, en su propia línea. Un aviso con elemento sigue eligiéndolo.
- [ ] **Step 4: ejecutar** `cargo test --workspace` y `for f in crates/temiktli-shell/assets/*.test.js; do node "$f" || exit 1; done` → pasa.
- [ ] **Step 5: commit** `shell: Revisión lleva a la línea de los cierres de más y dice cuándo no mira las etiquetas`.

---

### Task 5: color para PHP

**Files:**
- Modify: `crates/temiktli-shell/assets/highlight.js`, `highlight.test.js`, `code.html` (`colorize`), `codeops.test.js`
- Modify: `crates/temiktli-shell/src/filekind.rs`, `encoding.rs` (`needs_bom`, `declarations`), `main.rs` (prueba de `active_lang`)

**Interfaces:**
- Produces: `highlightPhp(src) -> string` (en `window` y en `module.exports`); `Lang::Php`, con `code() == "php"`. `codeops.js` no cambia: `php` no está en `KNOWN` y se trata como `text`.
- Colores: etiquetas `<?php`, `<?=`, `<?` y `?>` en `c-server`; variables en `c-attr`; lo demás en `c-comment`, `c-str`, `c-num` y `c-kw`.

- [ ] **Step 1: pruebas que fallan** en `highlight.test.js`. `cls(h, texto)` es la clase del tramo con ese texto:
  - `<h1 class="a"><?php echo $x; // fin ?></h1>`: `h1` es `c-tag`; `$x`, `c-attr`; `echo`, `c-kw`; `// fin ` es `c-comment` y no incluye `?>`; el segundo `h1` es `c-tag`.
  - `<body <?php body_class(); ?> id="b">`, `<a href="<?= $u ?>" id="c">` y `<a href=<?= $u ?> id="d">`: `$u` es `c-attr` e `id` sigue siendo `c-attr` fuera del bloque.
  - `<?php $a = "x ?> y"; $b->c; ?><p>`: la cadena entera es `c-str` y `p` es `c-tag`.
  - Heredoc con `?>` dentro y cierre con sangría, y nowdoc: todo `c-str`.
  - `<?PHP`, `#[Attr]` (no es comentario), `# nota` (sí lo es), `<?xml version="1.0"?>` (`c-doctype`), y bloques dentro de `<style>` y `<script>`.
  - Invariante con todas las muestras, con 2000 textos aleatorios que incluyan `<?php`, `<?`, `?>`, `$a`, `<<<X`, comillas y `/*`, y con 1 MB de `<?php ` sin cerrar, en menos de 2 s.
  - `codeops.test.js`: comentar con lenguaje `php` da `unsupported`.
- [ ] **Step 2: pruebas de Rust que fallan.** `("php", Lang::Php, Class::Text)` en `EXPECTED`; `"php"` en la lista de códigos; `active_lang(Some("index.php")) == "php"`. Ya existen, y son las que protegen la codificación: `("a.php", b"<?php ?><meta charset=iso-8859-2>\xb3", …)` y que convertir un `.php` no pone BOM.
- [ ] **Step 3: ejecutarlas** → fallan.
- [ ] **Step 4: implementar.** `html(src, sink, server)` ya sabe saltar bloques: se generaliza para que el bloque lo reconozca y lo pinte un lector (`<% %>` o PHP), y `withServer` y `serverQuoted` lo reciben. En la tabla de `filekind.rs`, `php` pasa a su propia fila delante de `txt` y `md`, para que `creatable_list` no cambie.
- [ ] **Step 5: ejecutar** las pruebas JS y `cargo test -p temiktli-shell` → pasa.
- [ ] **Step 6: commit** `shell: color para PHP en la vista de código`.

---

### Task 6: anchos 414 y 1280

**Files:**
- Modify: `crates/temiktli-shell/src/main.rs` (`VIEWPORT_PRESETS`, prueba de los `data-value`), `assets/popup.html` (`#sub-viewport`), `assets/toolbar.html` (`#viewport`, `showViewport`), `locales/*.json`

**Interfaces:**
- Claves nuevas en `menu.view`: `viewport_mobile_large` («Móvil grande») y `viewport_desktop_wide` («Escritorio ancho»).

- [ ] **Step 1: pruebas que fallan.** `414` y `1280` en la lista de `data-value`; `VIEWPORT_PRESETS == [375, 414, 768, 1024, 1280]`; cada valor de `VIEWPORT_PRESETS` está en el menú; la barra sigue teniendo cuatro `data-width`.
- [ ] **Step 2: ejecutarlas** → fallan.
- [ ] **Step 3: implementar.** En la barra, el botón de móvil lleva `data-also="414"` y el de escritorio `data-also="1280"`, con la clave de su nombre. `showViewport` marca el botón cuyo `data-width` o `data-also` coincide, y pone su ayuda y su `aria-label` con el nombre y el ancho reales, en el formato de hoy («Móvil grande · 414 px»); al volver, los de siempre. El clic manda siempre `data-width`.
- [ ] **Step 4: ejecutar** `cargo test --workspace` → pasa.
- [ ] **Step 5: commit** `shell: anchos de prueba de 414 y 1280`.

---

### Task 7: la aplicación real, los tiempos y los documentos

**Files:**
- Modify: `scripts/e2e/paridad.js`, `scripts/e2e/README.md`, `README.md`, `README.es.md`, `docs/fusion-paridad.md`

- [ ] **Step 1: e2e.** Escenario nuevo `etiquetas` y ampliaciones de `zoom` y `tipos`:
  - página con `<div class="clear"/>` y un `</div>` de más: Revisión muestra los dos avisos; pulsar el primero elige el elemento y pulsar el segundo deja el cursor del código en su línea;
  - editar un texto en el lienzo y revisar sin guardar: la línea sigue siendo la buena;
  - un `.html` sin doctype ni `<html>`: sale la nota de fragmento;
  - Vista → Ancho de prueba → 414: el lienzo mide 414, el botón de móvil queda marcado y su ayuda dice 414;
  - 1280 en una ventana donde no cabe: sale el aviso de recorte;
  - un `.php` en Windows-1252 se abre con sus tildes y con `$variable` en `c-attr`.
- [ ] **Step 2: ejecutarlo** con la aplicación compilada en depuración. Primero `etiquetas,zoom,tipos`; después, todos los escenarios menos `diálogos`, en tres tandas simultáneas con puertos distintos. Se espera: todo correcto.
- [ ] **Step 3: medir** con un programa desechable fuera del repositorio, en compilación de publicación, `lint()` frente a `review(None)` y `review(Some(texto))` con 50, 200 y 800 KB. Se espera `review(None)` ≤ 1,10 × `lint()`, y `Document::parse` ≤ 1,10 × el de antes de esta fase. Los números van al documento de paridad.
- [ ] **Step 4: documentos.** Filas de anchos, color y revisión, y seguimiento de la Fase 23 en `docs/fusion-paridad.md`; funciones nuevas en los dos README; el escenario en `scripts/e2e/README.md`.
- [ ] **Step 5: commit** `e2e y docs: anchos, color de PHP y etiquetas mal cerradas`.
