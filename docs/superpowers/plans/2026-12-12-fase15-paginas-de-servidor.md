# Fase 15 — Páginas de servidor y código C# / VB: plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** abrir `.aspx`, `.ascx` y `.master` como páginas (lienzo y código) editando su HTML sin
alterar una letra del código de servidor, que en el diseño no se ve; y abrir `.cs` y `.vb` en
pestañas de código con color.

**Architecture:** el core gana un «dialecto» de documento. En el dialecto de servidor, antes de dar
el texto a html5ever, cada bloque `<% … %>` y cada etiqueta de servidor se **tapa** con una marca
del mismo largo (un comentario `<!…>` relleno de U+001A; dentro de una etiqueta, solo relleno). El
texto del documento sigue siendo el original: como los largos coinciden, los rangos del análisis
valen sobre él. El DOM conserva el relleno; solo lo traducen las pocas funciones que enseñan algo
al usuario, y el lienzo lo recibe sin él. En el shell, un documento de servidor se edita **siempre
por texto**: las tres órdenes que hoy mueven nodos (insertar, mover, borrar) se hacen con
operaciones de texto y `ReplaceDocument`, como ya hacen las otras veinte; cambiar un texto o un
atributo sigue siendo un parche en el sitio. `run_guarded` rechaza toda orden cuyo resultado no se
guardaría conservando el texto.

**Tech Stack:** Rust 2024 (`temiktli-core`, `temiktli-shell`), html5ever 0.39, wry/tao, HTML+JS sin
dependencias en `assets/`, pruebas JS con `node`, e2e con Playwright (`scripts/e2e/paridad.js`).

**Spec:** `docs/superpowers/specs/2026-12-12-fase15-paginas-de-servidor-design.md` (leerla entera
antes de empezar; este plan la da por sabida).

## Global Constraints

- Sin crates nuevos.
- **Ningún cambio de comportamiento en `.html`, `.htm` y `.dwt`**: todo lo nuevo va detrás de
  `Dialect::Server`. `Document::parse(html)` sigue siendo el dialecto HTML.
- El relleno (U+001A) no sale del core: ni a un archivo, ni a la vista de código, ni a un panel,
  ni al lienzo.
- Un documento de servidor nunca se guarda con `to_clean_html()`.
- Textos nuevos en los 7 `crates/temiktli-shell/locales/{en,es,fr,pt,de,it,pl}.json` con
  `python handoff/i18n-tools/add_keys.py crates/temiktli-shell/locales <spec.json>` (spec en el
  scratchpad). Claves enteras. La interfaz dice «página de servidor» y «código de servidor»:
  ningún texto nombra productos de terceros.
- Commits pequeños en español en `main` (`core: …`, `shell: …`, `e2e: …`, `docs: …`), sin push.
- Leer y buscar con Read/Grep; `cargo` necesita `export PATH="$HOME/.cargo/bin:$PATH"` en Bash.
  Rutas `D:/crafts/Temiktli`.
- Los `.js` de `assets/` se incrustan en un `<script>`: no pueden contener el literal de apertura
  de comentario HTML ni una etiqueta de cierre de script (se escriben partidos).
- Punto de partida (`0aa20d0`): `cargo test --workspace` con 231 pruebas en el core y 242 en el
  shell. Verificación de cada tarea con Rust: `cargo test --workspace`. Al final de la fase,
  además: `RUSTFLAGS="-D warnings" cargo build`; clippy sin pasar de core 14 / shell 7 / pruebas
  8; las pruebas JS (`node crates/temiktli-shell/assets/<nombre>.test.js`, una por una); y
  `node .superpowers/tools/check_scripts.js crates/temiktli-shell/assets <scratchpad>/chk`.
- e2e: `NODE_PATH="$(npm root -g)" E2E_ONLY=<nombres> node scripts/e2e/paridad.js target/debug/temiktli-shell.exe > <scratchpad>/x.log 2>&1`;
  buscar `✘|comprobaciones`. Nunca «diálogos»; nunca dos a la vez; `cargo build` antes.

## Review Focus

1. **HTML heredado mal anidado o sin cerrar en una página de servidor** (`<b><p>x</b></p>`, un
   `<div>` sin cierre): o se guarda conservando el texto o el diseño queda bloqueado; nunca se
   reescribe la página (Tarea 2: `hostile_server_pages_never_normalize`).
2. **Bloques con `>`, comillas, `-->` o saltos de línea dentro** (`<% if (a-->b) { %>`, un bloque
   de varias líneas): se tapan enteros, las líneas no se descuentan y el lienzo no enseña restos
   (Tarea 1: `blocks_are_atomic`; Tarea 2: `canvas_never_shows_code_or_fill`).
3. **Archivo con BOM, CRLF y tildes**: abrir y guardar sin editar deja los mismos bytes; tras
   editar un titular, solo cambia ese titular (Tarea 6: `server_page_keeps_bom_and_eol`).
4. **Deshacer y rehacer mezclando parches en el sitio y órdenes por texto** en una página de
   servidor: tras deshacerlo todo, el texto es el original byte a byte (Tarea 7:
   `undo_returns_the_exact_text` y e2e).
5. **Una `.html` que contiene `<%` o `<asp:…>`** se abre, se ve y se guarda como antes de la fase
   (Tarea 2: `html_dialect_is_untouched`).

---

### Task 1: core — tapar el código de servidor

**Files:**
- Create: `crates/temiktli-core/src/server.rs`
- Modify: `crates/temiktli-core/src/lib.rs` (`pub mod server;` y `pub use server::Dialect;`)
- Test: `#[cfg(test)]` de `server.rs`

**Interfaces:**
- Produces:
  ```rust
  pub const SERVER_PAGE_EXTS: &[&str] = &["aspx", "ascx", "master"];
  #[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
  pub enum Dialect { #[default] Html, Server }
  impl Dialect { pub fn of_path(path: &str) -> Dialect; }      // por extensión, sin distinguir mayúsculas
  pub(crate) const FILL: char = '\u{1a}';
  #[derive(Clone, Debug, PartialEq, Eq)] pub(crate) enum Role { Open, Close, SelfClosed }
  #[derive(Clone, Debug, PartialEq, Eq)]
  pub(crate) enum PieceKind { Block, Inline, Tag { name: String, role: Role } }  // name en minúsculas, con prefijo
  pub(crate) struct Piece { pub range: Range<usize>, pub kind: PieceKind }
  pub(crate) struct Covered { pub text: String, pub pieces: Vec<Piece> }       // pieces en orden
  pub(crate) fn cover(src: &str) -> Option<Covered>;
  pub fn has_code(text: &str) -> bool;                          // contiene "<%"
  pub fn outside_regions(src: &str) -> Option<String>;
  ```
- Reglas de `cover` (las de «Qué es código de servidor» de la spec, precisadas):
  - `None` si `src` contiene `FILL` o tiene un bloque sin cerrar.
  - `text.len() == src.len()` y cada `\n` y `\r` de `src` sigue en su sitio.
  - **`Block`** (bloque en contenido normal, donde podría empezar una etiqueta) y **`Tag`**
    (etiqueta de servidor entera): se escriben `<!` + relleno + `>`. **`Inline`** (bloque donde
    un comentario no vale: dentro de la etiqueta de un elemento HTML, dentro de un comentario
    HTML o de otro `<!…>`, o en el contenido de un elemento de texto crudo): solo relleno.
  - Un bloque va de `<%` al primer `%>`; el que empieza por `<%--`, al primer `--%>`. Es atómico
    y se tapa **esté donde esté**: se reconoce antes que cualquier etiqueta, comilla o cierre de
    comentario.
  - Etiqueta de servidor: nombre con `:`; o nombre que no es un elemento HTML conocido, no lleva
    guion y aparece con algún control de servidor abierto (pila de etiquetas de servidor abiertas:
    una `Open` apila, su `Close` desapila hasta ella, una `SelfClosed` no apila). Al leer la
    etiqueta se respetan comillas y bloques interiores (`Text='<%# Eval("x") %>'`, un `>` dentro
    de un valor).
  - No se busca ninguna etiqueta de servidor dentro de `<svg>`…`</svg>` ni `<math>`…`</math>`,
    ni dentro de un comentario HTML, ni en el contenido de los elementos de texto crudo:
    `script`, `style`, `title`, `textarea`, `xmp`, `iframe`, `noembed`, `noframes`, `noscript`
    (html5ever lo lee como texto: `ParseOpts::default()` tiene los scripts activados) y
    `plaintext`.
  - «Elemento HTML conocido»: una lista constante con los elementos del estándar vivo más los
    obsoletos `acronym applet basefont bgsound big blink center dir font frame frameset isindex
    keygen listing marquee menuitem multicol nextid nobr noembed noframes plaintext rb rtc spacer
    strike tt xmp`.
- `outside_regions`: `None` si el texto no es una página de contenido (tiene una etiqueta
  `<html` escrita, o ninguna `Tag { name: "asp:content", role: Open }` con la pila vacía). Si lo
  es: el texto de fuera de las regiones (de cada `asp:content` de nivel superior a su cierre),
  concatenado y sin ningún espacio en blanco.

- [ ] **Step 1: pruebas que fallan** en `server.rs` (`cov(s)` = `cover(s).unwrap()`; `shape(s)` =
  el texto tapado con cada `FILL` cambiado por `·`; `mark(n)` = `<!` + `·`×(n−3) + `>`;
  `dots(n)` = `·`×n; `n` es el largo en bytes del trozo tapado):
  - `each_block_kind_is_covered`: para `<%@ Page %>`, `<%= x %>`, `<%: x %>`, `<%# x %>`,
    `<%$ x %>`, `<% x %>`, `<%%>` y `<%-- <div> --%>`, `shape(b)` == `mark(len)` y
    `pieces == [Block 0..len]`.
  - `blocks_are_atomic`: `shape("<p><% if (a-->b) { %>x</p>")` == `<p>` + `mark(18)` + `x</p>`;
    con `"<%\nx\n%>"` el resultado es `"<!\n·\n·>"` (los dos `\n` siguen en las posiciones 2 y 4).
  - `blocks_inside_a_tag_are_plain_fill`: `shape(r#"<a href="<%= U("~/x") %>" <%= A %>>t</a>"#)`
    == `<a href="` + `dots(15)` + `" ` + `dots(8)` + `>t</a>` y los dos `pieces` son `Inline`.
  - `server_tags_are_covered_one_by_one`: en
    `<asp:Repeater ID="r" runat="server"><ItemTemplate><li>x</li></ItemTemplate></asp:Repeater>`
    hay 4 `Tag` (`asp:repeater` Open, `itemtemplate` Open, `itemtemplate` Close, `asp:repeater`
    Close) y `<li>x</li>` queda intacto; `<asp:Label Text='<%# Eval("a>b") %>' />` es un solo
    `Tag { role: SelfClosed }`; `<ASP:LABEL runat="server"/>` también.
  - `plain_html_is_left_alone`: `cover(s).unwrap().text == s` y sin `pieces` para
    `<center><font>x</font></center>`, `<my-widget a="1"></my-widget>`,
    `<form runat="server"><img runat="server" src="~/a.png"></form>`,
    `<ItemTemplate>x</ItemTemplate>` (sin control abierto), `<svg><linearGradient/></svg>`.
  - `blocks_in_raw_text_and_comments_are_plain_fill`:
    `shape(r#"<script src="<%= S %>">var a = "<%= x %>";</script>"#)` ==
    `<script src="` + `dots(8)` + `">var a = "` + `dots(8)` + `";</script>` (dos `Inline`);
    `shape("<title><%: T %></title>")` == `<title>` + `dots(8)` + `</title>`;
    `shape("<style>a{b:url('<%= u %>')}</style>")` == `<style>a{b:url('` + `dots(8)` + `')}</style>`;
    `shape("<!-- <% a-->b %> -->")` == `<!-- ` + `dots(11)` + ` -->` (un `Inline`).
  - `server_tags_are_not_sought_in_raw_text`: `<!-- <asp:Label /> -->`,
    `<script>var s = "<asp:Label />";</script>` y `<noscript><asp:Label /></noscript>` no
    cambian y no dan `pieces`.
  - `refuses_what_it_cannot_cover`: `cover("a\u{1a}b")` y `cover("<p><% x</p>")` son `None`.
  - `same_length_always`: para cada entrada de las pruebas anteriores, `text.len() == src.len()`.
  - `content_pages`: con `P` = `<%@ Page %>\n<asp:Content ID="a" runat="server">\n<h1>x</h1>\n</asp:Content>\n`,
    `outside_regions(P)` == `Some("<%@Page%>")`; con `<p>fuera</p>` añadido al final,
    `Some("<%@Page%><p>fuera</p>")`; `outside_regions("<html><body><asp:Content></asp:Content></body></html>")`
    y `outside_regions("<h1>x</h1>")` son `None`; un `asp:Content` dentro de un `asp:Panel` no
    cuenta como región.
  - `dialect_follows_the_extension`: `Dialect::of_path("a/B.ASPX")`, `x.ascx`, `Site.master` →
    `Server`; `a.html`, `a.aspx.cs`, `README` → `Html`.
- [ ] **Step 2:** `cargo test -p temiktli-core server::` → FALLA (no compila).
- [ ] **Step 3:** implementar `server.rs` y exportarlo.
- [ ] **Step 4:** `cargo test --workspace` → pasa.
- [ ] **Step 5:** commit `core: tapar el código de servidor con marcas del mismo largo`.

### Task 2: core — el documento de servidor

**Files:**
- Modify: `crates/temiktli-core/src/dom.rs`, `source.rs`, `spanparse.rs` (solo si hace falta)
- Create: `crates/temiktli-core/tests/server_pages.rs` y
  `crates/temiktli-core/tests/fixtures/server/` con `completa.aspx`, `contenido.aspx`,
  `maestra.master`, `control_vb.ascx`, `repetidor_en_tabla.aspx`, `bucle_en_tabla.aspx`,
  `rejilla.aspx`, `atributos.aspx` (los ejemplos de la spec; el de VB con `<% If … Then %>`)
- Test: `tests/server_pages.rs` y `#[cfg(test)]` de `dom.rs`

**Interfaces:**
- Consumes: `server::{Dialect, cover, FILL, has_code}` (Tarea 1).
- Produces:
  ```rust
  impl Document {
      pub fn parse_in(html: &str, dialect: Dialect) -> Self;   // parse(html) == parse_in(html, Dialect::Html)
      pub(crate) fn parse_plain_in(html: &str, dialect: Dialect) -> Self;
      pub fn dialect(&self) -> Dialect;
      pub fn is_server(&self) -> bool;
      pub fn design_editable(&self) -> bool;
      pub fn has_server_code(&self, id: NodeId) -> bool;
      pub fn attr_has_server_code(&self, id: NodeId, name: &str) -> bool;
  }
  ```
- Comportamiento en `Dialect::Server` (en `Html` nada cambia):
  - Se analiza `cover(html)?.text`; si `cover` da `None`, se analiza `html` tal cual y el
    documento queda sin mapa de la fuente.
  - `SourceMap::build` localiza etiquetas en el texto tapado y guarda como `text` el **original**.
    Toda verificación por reanálisis (`to_saved_html`, y en la Tarea 3 las órdenes de texto) usa
    `parse_plain_in(_, self.dialect)`.
  - El documento guarda el texto del que nació (`baseline`) y su huella al nacer.
  - `to_saved_html()`, por este orden:
    1. si la huella del árbol es la de nacer → `SavedHtml { html: baseline, mode: Preserved }`;
    2. si hay mapa, el guardado por parches de hoy; vale (`Preserved`) solo si se verifica
       reanalizando con el dialecto **y** el texto resultante no contiene `FILL`;
    3. en cualquier otro caso → `SavedHtml { html: baseline, mode: Normalized(motivo) }`.
    Nunca llama a `to_clean_html()`.
  - `design_editable()`: hay mapa y, recién analizado, el guardado por parches (el paso 2, sin
    el atajo del paso 1) da `Preserved` y exactamente el texto recibido. Se calcula una vez al
    analizar. En `Html` es siempre `true`.
  - `rebase_source(saved)` (tras guardar): el mapa se reconstruye sobre `saved` tapado, y
    `baseline` y la huella de nacer pasan a ser `saved` y la huella actual.
  - `to_canvas_html()` no contiene `FILL`: se omite todo atributo cuyo nombre lo lleve y los
    atributos de dirección (`src`, `href`, `srcset`, `poster`, `data`, `action`, `formaction`,
    `background`) cuyo valor lo lleve; en lo demás (otros valores, textos, comentarios) se quitan
    los caracteres de relleno.
  - `has_server_code(id)`: en el subárbol de `id` hay `FILL` en algún texto, comentario o
    atributo (nombre o valor). `attr_has_server_code(id, name)`: lo hay en el valor de ese
    atributo.
  - **Nada público lleva relleno.** El código interno (guardado, huella, comandos) lee los
    valores crudos; las funciones públicas que devuelven texto del árbol, no:
    - `attrs`, `attr` y `selection_info().attrs`: un valor con relleno se da con el texto
      original de ese valor (el de su atributo en el mapa, sin nombre ni comillas); sin mapa,
      sin los caracteres de relleno. Un atributo cuyo **nombre** es relleno no se da.
    - `text(id)` y `style_css(id)`: `None` si el texto lleva relleno (así `SetText` falla y
      Estilos no ofrece editar ese `<style>`).
    - `text_content`, `table_rows`, `inner_html`, `subtree_html`, `to_clean_html`, `outline`,
      `crumbs` y los avisos de `lint`: sin los caracteres de relleno; las etiquetas de `crumbs`
      y `outline` omiten las clases y el `id` que lo llevaran.

- [ ] **Step 1: pruebas que fallan.** En `tests/server_pages.rs` (API pública; `load(name)` =
  `include_str!` del ejemplo; `S` = `Dialect::Server`):
  - `every_fixture_round_trips`: para cada ejemplo, `d = Document::parse_in(src, S)`;
    `d.design_editable()`; `d.to_saved_html() == SavedHtml { html: src, mode: Preserved }`.
  - `editing_a_text_changes_only_that_text`: en cada ejemplo con `<h1>`, `SetText` del primer
    `h1` a `Titular nuevo` → `Preserved`, y el resultado es `src` con el interior de ese `h1`
    sustituido (se compara con `src.replacen(…)`).
  - `editing_an_attribute_keeps_the_code_next_to_it`: en `atributos.aspx`
    (`<a class="x" href="<%= ResolveUrl("~/About.aspx") %>">`), `SetAttr class=y` → solo cambia
    `class="x"` por `class="y"`.
  - `saving_twice_keeps_patching`: en `completa.aspx`, `SetText` del `h1`,
    `s1 = to_saved_html().html`, `rebase_source(&s1)`; sin más cambios, `to_saved_html()` ==
    `s1` con `Preserved`; tras un `SetAttr class=y` sobre un párrafo, el guardado es `Preserved`
    y es `s1` con solo ese atributo cambiado.
  - `full_page_keeps_head_and_doctype`: en `completa.aspx`, `find_tag("title")` cuelga de `head`
    (`path` empieza por `html > head`) y `to_canvas_html()` empieza por un comentario seguido de
    `<!DOCTYPE html>`.
  - `table_rows_stay_in_the_table`: en `repetidor_en_tabla.aspx` y `bucle_en_tabla.aspx`, la
    ruta del primer `tr` contiene `table`.
  - `canvas_never_shows_code_or_fill`: para cada ejemplo, `to_canvas_html()` no contiene `<%`,
    `&lt;%`, `asp:` ni `\u{1a}`.
  - `text_with_a_block_is_not_plain_text`: con `<p>Hoy es <%= Now %>.</p>` y con
    `<title><%: T %> - Sitio</title>`, `text(id)` es `None`, `SetText` devuelve `Err` y el
    guardado sigue idéntico.
  - `nothing_public_carries_the_fill`: para cada ejemplo y cada elemento del documento, ni
    `attrs`, `text`, `text_content`, `inner_html`, `subtree_html`, `style_css`, ni
    `selection_info` y `outline()` pasados a JSON, ni los avisos de `lint()`, ni
    `to_canvas_html()`, `to_clean_html()` y `to_saved_html().html` contienen `\u{1a}`.
  - `canvas_drops_addresses_with_code`: con `<img class="a <%= C %>" src="img/<%= N %>.png" alt="x">`,
    `to_canvas_html()` contiene `class="a "` y `alt="x"`, y no contiene `src=`.
  - `hostile_server_pages_never_normalize`: para `""`, `"<"`, `"<<<>>>"`,
    `"<b><p>x</b></p><% a %>"`, `"<div><% x %>"`, `"<table><tr><td>x<tr><td>y</table><%= z %>"`,
    `"a\u{1a}b<p>x</p>"`, `"<p><% sin cerrar</p>"`: `d = parse_in(src, S)` y
    `d.to_saved_html()` == `src` con `Preserved`. Si `d.design_editable()`, tras un
    `SetAttr data-x=1` sobre el primer elemento con etiqueta propia (si lo hay) el guardado es
    `Preserved`, contiene `data-x` y no contiene `\u{1a}` ni `&lt;%`. Si no lo es, tras ese
    mismo cambio el guardado es `src` con `Normalized`.
  - `an_unanalyzable_page_saves_its_own_text`: `d = parse_in("a\u{1a}b<p>x</p>", S)` →
    `!d.design_editable()` y `to_saved_html()` == el mismo texto con `Preserved`.
  - `html_dialect_is_untouched`: con `src = "<p>Hoy <%= x %></p><asp:Label runat=\"server\" />"`,
    `Document::parse(src)`: `to_canvas_html()` contiene `&lt;%= x %&gt;` y `<asp:label`, y
    `!is_server()`.
  En `dom.rs`:
  - `shown_attrs_carry_the_original_code`: en
    `<a id="<%= Id %>" class="b <%= C %>" href="x" <%= Extra %>>t</a>`, `attrs(a)` y
    `selection_info(a).attrs` == `[("id", "<%= Id %>"), ("class", "b <%= C %>"), ("href", "x")]`
    y `crumbs(a)` es igual al de `<a class="b" href="x">t</a>` analizado como HTML.
  - `server_code_is_found_in_the_subtree`: en
    `<div><p>a</p><p>b <%= x %></p><img src="<%= u %>"><title><%: T %></title></div>`,
    `has_server_code` es `true` para el `div`, el segundo `p`, el `img` y el `title`, y `false`
    para el primer `p`; `attr_has_server_code(img, "src")` es `true`.
- [ ] **Step 2:** `cargo test -p temiktli-core` → FALLA (no compila).
- [ ] **Step 3:** implementar.
- [ ] **Step 4:** `cargo test --workspace` → pasa (las 231 + 242 de antes, intactas).
- [ ] **Step 5:** commit `core: documento de servidor, se analiza tapado y se guarda el original`.

### Task 3: core — órdenes de texto con dialecto, borrar y mover por texto

**Files:**
- Modify: `crates/temiktli-core/src/source.rs`, `command.rs`, `dom.rs`, `lib.rs`
- Modify (solo para compilar): cada `ReplaceDocument::new(` de
  `crates/temiktli-shell/src/main.rs` (unas 20) pasa `self.doc.dialect()`
- Modify: los 7 `locales/*.json` (clave `source.cannot_place_here`)
- Test: `crates/temiktli-core/tests/server_pages.rs`

**Interfaces:**
- Consumes: Tarea 2.
- Produces:
  ```rust
  impl ReplaceDocument { pub fn new(html: &str, dialect: Dialect) -> Self; }   // analiza con parse_in
  pub fn reparses_unchanged(new: &str, expected: usize, dialect: Dialect) -> bool;
  pub fn fragment_elements(fragment: &str, dialect: Dialect) -> usize;         // en servidor, tapa antes de contar
  impl Document {
      pub fn with_removed(&self, html: &str, id: NodeId) -> Result<String, String>;
      pub fn with_moved(&self, html: &str, id: NodeId, parent: NodeId, index: usize)
          -> Result<(String, Vec<usize>), String>;   // texto nuevo y posición estructural del movido
      pub fn fragment_for(tag: &str, attrs: &[(String, String)]) -> Option<String>;
      pub fn inner_source(&self, html: &str, id: NodeId) -> Option<String>;
  }
  ```
- Todas las `with_*` existentes, `outer_source`, `source_index`, `reparses_unchanged` y
  `check_fragment` reanalizan con el dialecto del documento (en servidor, `check_fragment` tapa
  el fragmento antes de leerlo). Los que llaman a `reparses_unchanged` y `fragment_elements`
  desde el shell pasan `self.doc.dialect()`. `template_locked` da siempre una lista vacía en un
  documento de servidor.
- `with_removed`: quita el elemento (líneas enteras si estaba solo en ellas, como hace hoy el
  guardado al borrar); `html`, `head` y `body` se rechazan como en `DeleteNode`; el resultado
  debe tener exactamente los elementos de antes menos el subárbol y guardarse `Preserved`.
- `with_moved`: `index` significa lo mismo que en `MoveNode::new` (posición entre los hijos de
  `parent` **antes** de descolgar `id`). Lleva los bytes originales del elemento. Se coloca como
  coloca hoy el guardado un elemento movido (en su propia línea con la sangría de sus hermanos
  si el hueco ya tiene saltos de línea). Mismos elementos antes y después, y `Preserved`.
- `fragment_for`: el HTML del elemento nuevo que crearía `create_element(tag)` con `attrs`
  encima, sin `data-tk-id`. `None` donde `create_element` da `None`.
- `inner_source`: el texto entre la apertura y el cierre de `id` en `html`.
- **Dónde cae un fragmento en un documento de servidor** (`with_inserted`, y `with_moved` en
  cualquier dialecto; en `Html`, `with_inserted` conserva su regla de hoy). Con `kids` = todos
  los nodos hijos de `parent`:
  1. `index > 0` y `kids[index-1]` es un elemento → justo tras su final.
  2. si no, `kids[index]` es un elemento → justo antes de su apertura.
  3. si no, `index == 0` → al principio del interior de `parent`.
  4. si no, `index >= kids.len()` → al final del interior de `parent`; si `parent` es `body` y
     ni `body` ni `html` están escritos en el texto, al final del texto.
  5. en otro caso → `Err(t("source.cannot_place_here"))` («No se puede colocar ahí desde el
     diseño: hazlo en la vista de código.»).

- [ ] **Step 1: pruebas que fallan** en `tests/server_pages.rs`:
  - `inserting_lands_on_the_right_side_of_the_marks`: con `contenido.aspx` (dos regiones; la
    primera acaba en `<h1>Uno</h1>`), `with_inserted(src, body, índice tras ese h1, "<p>n</p>", 1)`
    deja `<p>n</p>` entre `<h1>Uno</h1>` y el `</asp:Content>` de la primera región.
  - `appending_to_a_control_goes_to_the_end`: con `control_vb.ascx`,
    `with_inserted(src, body, child_count(body), "<p>n</p>", 1)` termina en `<p>n</p>` (más el
    espacio final que hubiera) y conserva la directiva.
  - `removing_takes_the_code_inside_and_nothing_else`: con
    `"<ul>\n  <li>a</li>\n  <li>b <%= x %></li>\n  <li>c</li>\n</ul>\n"`, `with_removed` del
    segundo `li` == `"<ul>\n  <li>a</li>\n  <li>c</li>\n</ul>\n"`.
  - `moving_carries_the_original_bytes`: con el mismo texto, `with_moved(src, li2, ul, 0)` da
    `"<ul>\n  <li>b <%= x %></li>\n  <li>a</li>\n  <li>c</li>\n</ul>\n"` y la posición
    estructural devuelta señala un `li` cuyo `has_server_code` es `true`.
  - `moving_a_data_bound_element_keeps_its_quotes`: mover
    `<img runat="server" src='<%# Eval("Url") %>' />` conserva esas comillas simples.
  - `between_two_marks_is_refused`: con `<div><% a %><% b %></div>`, `with_inserted(src, div, 1, …)`
    es `Err`.
  - `pasting_code_is_checked_tapado`: `with_inner_html(src, p, r#"Ver <a href="<%= U("x") %>">y</a>"#)`
    es `Ok` y el resultado contiene ese texto tal cual.
  - `replace_document_keeps_the_dialect`: `ReplaceDocument::new("<% a %><p>x</p>", S)` ejecutado
    deja un documento con `is_server()`; deshecho, vuelve el documento anterior con su dialecto.
  - `copied_source_carries_the_code`: `outer_source(src, li2)` del ejemplo de la lista da
    `("<li>b <%= x %></li>", 1)`; `fragment_elements("<asp:Label runat=\"server\" /><p>x</p>", S)`
    es 1, y con `Dialect::Html`, 2.
  - `duplicating_repeats_the_code`: `with_pasted(src, li2, "<li>b <%= x %></li>", 1)` da un texto
    donde `<%= x %>` aparece dos veces, y se guarda `Preserved`.
  - `template_marks_do_nothing_in_a_server_page`: con una página de servidor que lleva las marcas
    de instancia de una plantilla, `template_locked(src)` está vacío.
  - `fragment_for_matches_a_new_element`: `fragment_for("p", &[])` es lo que hoy guarda una
    página HTML tras `InsertElement` de un `p` (mismo texto del elemento).
- [ ] **Step 2:** `cargo test -p temiktli-core` → FALLA.
- [ ] **Step 3:** implementar; pasar `self.doc.dialect()` en los `ReplaceDocument::new` del shell
  y `Dialect::Html` en las pruebas que lo construyen.
- [ ] **Step 4:** `cargo test --workspace` → pasa.
- [ ] **Step 5:** commit `core: las órdenes de texto siguen el dialecto; borrar y mover por texto`.

### Task 4: core — la Revisión en páginas de servidor

**Files:**
- Modify: `crates/temiktli-core/src/lint.rs`
- Test: `#[cfg(test)]` de `lint.rs`

**Interfaces:**
- Consumes: `Document::is_server`, `has_server_code` (Tarea 2).
- Sin API nueva: cambia lo que devuelve `Document::lint()` en un documento de servidor.

- [ ] **Step 1: pruebas que fallan:**
  - `server_fragments_get_no_document_issues`: `parse_in("<%@ Control %><h2>x</h2><img src=a.png>", S).lint()`
    no trae ningún aviso con código `doctype`, `lang`, `title`, `charset`, `viewport`,
    `h1-missing` ni `main-missing`, y sí `img-alt`.
  - `a_full_server_page_is_reviewed_like_html`: una página de servidor con `<html>` escrito y
    sin `<title>` sí trae `title`.
  - `code_counts_as_content`: `<h1><%: T %></h1>`, `<a href="x"><%= N %></a>` y
    `<button><%= B %></button>` no dan `heading-empty`, `link-name` ni `button-name`; y un
    `<title><%: T %></title>` no da `title` (vacío).
  - `html_review_is_unchanged`: `Document::parse("<h2>x</h2>").lint()` sigue trayendo `doctype`.
- [ ] **Step 2:** `cargo test -p temiktli-core lint::` → FALLA.
- [ ] **Step 3:** implementar. «Sin `<html>` propio» = el elemento `html` no tiene etiqueta en el
  texto (`tag_range` es `None`).
- [ ] **Step 4:** `cargo test --workspace` → pasa.
- [ ] **Step 5:** commit `core: la Revisión entiende las páginas de servidor`.

### Task 5: vista de código — C#, VB y bloques de servidor

**Files:**
- Modify: `crates/temiktli-shell/assets/highlight.js`, `codeops.js`, `code.html`, `popup.html`,
  `theme.css` (clase `c-server`)
- Test: `crates/temiktli-shell/assets/highlight.test.js`, `codeops.test.js`

**Interfaces:**
- Produces (JS; los nombres de lenguaje son los que enviará Rust en la Tarea 6):
  - `highlight(src, opts)`: con `opts.server === true`, cada bloque `<% … %>` sale entero en un
    `<span class="c-server">` (también dentro de un valor entre comillas y entre atributos) y
    `<%-- … --%>` en `c-comment`. Sin `opts`, igual que hoy.
  - `highlightCs(src)` y `highlightVb(src)`, en `window` y en `module.exports`.
  - Lenguajes nuevos de la vista: `'cs'` y `'vb'`. `toggleComment(text, a, b, 'cs')` comenta con
    `//` como `'js'`; con `'vb'`, con `'` al principio de cada línea (tras la sangría).
    `languageAt` y `balance` tratan `'cs'` y `'vb'` como código sin etiquetas.
  - `code.html` acepta `'cs'` y `'vb'` (sin sugerencias, sin cierre de etiquetas, sin Emmet) y
    un indicador de «HTML de servidor» junto al lenguaje `'html'`, para el búfer activo (el
    documento o una pestaña): con él pinta con `{ server: true }` y todo lo demás es HTML.
    Repasar una por una las condiciones que comparan el lenguaje con `'html'`, `'js'` o
    `'text'` en `code.html`, `codeops.js` y `popup.html`. `popup.html`: «Etiqueta padre» e
    «hija» desactivadas en `'cs'` y `'vb'`.
- C#: comentarios `//` y `/* */`; cadenas `"…"` con `\`, `@"…"` con `""`, `$"…"` entera como
  cadena; caracteres `'a'`; números; líneas que empiezan por `#` en `c-doctype`; palabras clave
  (las reservadas de C# y `var async await get set value nameof when partial yield`).
- VB: comentarios desde `'` (fuera de una cadena) y `REM`; cadenas `"…"` con `""`; números;
  líneas que empiezan por `#` en `c-doctype`; palabras clave sin distinguir mayúsculas.

- [ ] **Step 1: pruebas que fallan** (en el estilo de las existentes):
  - `highlight.test.js`: en C#, `// a` y `/* b */` → `c-comment`; `"x\"y"`, `@"a""b"`, `$"{n}"`
    y `'c'` → `c-str`; `class`, `void`, `return`, `var` → `c-kw`; `#region X` → `c-doctype`;
    `12.5f` → `c-num`. En VB, `' nota` y `REM nota` → `c-comment`; `"di ""hola"""` → `c-str`
    entera; `Dim`, `END SUB`, `If` → `c-kw`; un `'` dentro de una cadena no abre comentario.
    En HTML de servidor, `highlight('<a href="<%= U("x") %>">t</a>', { server: true })` tiene un
    único `c-server` con el bloque entero y `t` fuera; `<%-- <b> --%>` → `c-comment`; y sin
    `opts` el resultado es idéntico al de antes de la tarea (se compara con una cadena fijada).
  - `codeops.test.js`: `toggleComment('int a;\nint b;', 0, 13, 'cs')` → `// int a;\n// int b;` y
    de vuelta; `toggleComment('  Dim a\n  Dim b', 0, 15, 'vb')` → `  ' Dim a\n  ' Dim b` y de
    vuelta; `balance` con `'cs'` encuentra la pareja de `{`.
- [ ] **Step 2:** `node crates/temiktli-shell/assets/highlight.test.js` y `codeops.test.js` → FALLAN.
- [ ] **Step 3:** implementar.
- [ ] **Step 4:** las 6 pruebas JS, una por una, y `check_scripts.js` → pasan; `cargo test --workspace`
  (la prueba que cuenta los cierres de script de `code.html`) → pasa.
- [ ] **Step 5:** commit `shell: color de C#, de VB y de los bloques de servidor en el código`.

### Task 6: shell — los cinco tipos: tabla, abrir, guardar y BOM

**Files:**
- Modify: `crates/temiktli-shell/src/filekind.rs`, `site.rs`, `relink.rs` (solo `kind_of`),
  `fileops.rs` (páginas de una plantilla), `eol.rs`, `main.rs`,
  `crates/temiktli-core/src/protocol.rs` (`PanelState`, `FileEntry`),
  `crates/temiktli-shell/assets/panel.html` (línea ~612), los 7 `locales/*.json`
- Test: `#[cfg(test)]` de `filekind.rs`, `site.rs`, `eol.rs`, `fileops.rs`, `main.rs`

**Interfaces:**
- Consumes: `Dialect::of_path`, `SERVER_PAGE_EXTS`, `Document::parse_in`, `ReplaceDocument::new`.
- Produces:
  ```rust
  // filekind.rs
  pub enum Lang { Html, Css, Js, Json, Xml, Cs, Vb, Text }     // code(): "cs", "vb"
  // TABLE: (&["html","htm",TEMPLATE_EXT], Html, Page), (&["aspx","ascx","master"], Html, Page),
  //        …, (&["cs"], Cs, Text), (&["vb"], Vb, Text)   — las dos últimas antes de php/txt/md
  pub fn creatable(rel: &str) -> bool;   // lo de la tabla menos dwt, aspx, ascx, master, cs y vb
  pub fn keeps_bom(rel: &str) -> bool;   // aspx, ascx, master, cs, vb
  // site.rs
  pub fn is_page(rel: &str) -> bool;          // ahora también las de servidor
  pub fn is_server_page(rel: &str) -> bool;
  // eol.rs
  pub fn from_disk_keeping_bom(raw: &str) -> (String, Eol, bool);   // (texto con \n, fin de línea, tenía BOM)
  // protocol.rs
  pub struct PanelState { …, pub server_page: bool }   // el documento es una página de servidor
  pub struct FileEntry { …, #[serde(default)] pub page: bool }   // se abre como documento
  ```
- `panel.html` decide hoy qué fila es una página mirando la extensión (`html`, `htm`, `dwt`):
  pasa a usar `f.page`, que rellena `site::list_site` con `site::is_page`. Así una fila `.aspx`
  se activa y manda `OpenPath`.
- `read_page` devuelve también si había BOM; `App` lo guarda para el documento (`doc_bom`) y
  `TextBuf` para cada pestaña (`bom`). Al escribir, se antepone `\u{feff}` solo si lo había y
  `filekind::keeps_bom(rel)`.
- `load_file`, Revertir, Recientes y `open_path` analizan con `Dialect::of_path(ruta)`. Guardar
  como: si el dialecto de la ruta nueva difiere del del documento, tras escribir se reinstala el
  documento desde el texto guardado con el dialecto nuevo y se vacía su historial (como Revertir).
- Filtros de los diálogos Abrir y Guardar como: añaden `aspx`, `ascx`, `master`. `relink::kind_of`
  da `Html` para las tres. `go_to` y `search_site` las tratan como páginas. `mime_for` no cambia.
- `fileops`: lo que busca las páginas hechas con una plantilla excluye las de servidor.
- La vista de código recibe el indicador de la Tarea 5 cuando el búfer activo es una página de
  servidor: el documento, o una pestaña de texto con esa extensión (la que deja «Reemplazar en
  el sitio»). El estado lleva `server_page` (lo es el documento).
- Texto reescrito (7 idiomas): `status.html_only` → «Solo se abren como documento las páginas
  (.html, .htm, .dwt, .aspx, .ascx, .master).»

- [ ] **Step 1: pruebas que fallan:**
  - `filekind.rs`: `EXPECTED` gana `("aspx", Html, Page)`, `("ascx", Html, Page)`,
    `("master", Html, Page)`, `("cs", Cs, Text)`, `("vb", Vb, Text)`; `the_lists_never_drift`
    comprueba `creatable` contra la lista nueva; `creatable_list()` sigue siendo
    `".html, .htm, .css, .less, .scss, .js, .mjs, .json, .xml, .svg, .php, .txt, .md"`;
    `keeps_bom("a/B.ASPX")` y `keeps_bom("x.cs")` sí, `keeps_bom("a.html")` y `"a.css"` no;
    `size_capped("x.cs")` y `size_capped("x.vb")` sí, `size_capped("a.aspx")` no; los cinco
    tipos son `searchable`.
  - `site.rs`: `is_page("Default.aspx")`, `is_server_page("m/Site.Master")`,
    `!is_server_page("a.html")`, `!is_page("Default.aspx.cs")`; `list_site` de una carpeta con
    `Default.aspx`, `a.html`, `Util.cs` y `x.png` da `page == true` solo en las dos primeras y
    `tab == true` solo en `Util.cs`.
  - `eol.rs`: `from_disk_keeping_bom("\u{feff}a\r\nb")` == `("a\nb", CrLf, true)`; sin BOM, `false`.
  - `fileops.rs`: una `x.aspx` con marca de instancia de `/Templates/base.dwt` no sale en las
    páginas de esa plantilla.
  - `main.rs`, `server_page_keeps_bom_and_eol`: con un `.aspx` temporal de contenido
    `"\u{feff}<%@ Page %>\r\n<h1>Año</h1>\r\n"`, leerlo con la función de lectura y escribirlo
    con la de escritura sin editar deja los mismos bytes; con el `h1` cambiado a `Mañana` por
    `SetText` entre leer y escribir, el archivo es el original con solo ese texto cambiado
    (mismo BOM, mismos `\r\n`); lo mismo sin BOM; y un `.html` con BOM se escribe sin él, como hoy.
- [ ] **Step 2:** `cargo test -p temiktli-shell` → FALLA.
- [ ] **Step 3:** implementar.
- [ ] **Step 4:** `cargo test --workspace` → pasa. `cargo build` y la e2e `E2E_ONLY=página`:
  una página `.html` se abre y se guarda como antes. Comprobar leyendo `replace_in_site` que una
  página de servidor no abierta queda como pestaña sin guardar, igual que un `.html`.
- [ ] **Step 5:** commit `shell: abrir y guardar .aspx, .ascx, .master, .cs y .vb, con su BOM`.

### Task 7: shell — editar una página de servidor sin tocar su código

**Files:**
- Modify: `crates/temiktli-shell/src/main.rs`, los 7 `locales/*.json`
- Test: `#[cfg(test)]` de `main.rs`

**Interfaces:**
- Consumes: Tareas 1 a 3 y 6.
- Produces (funciones puras, probadas sin ventana, al estilo de `guard_locked`):
  ```rust
  /// Por qué no vale el resultado de una orden del diseño sobre un documento de servidor.
  /// `editable` es el `design_editable()` del documento tras la orden.
  fn server_refusal(before: &str, after: &SavedHtml, editable: bool) -> Option<String>;
  ```
  `Some(t("status.server_edit_refused"))` si `!editable` o `after.mode != Preserved` (un
  documento recién sustituido siempre guarda `Preserved`: por eso se mira también `editable`);
  `Some(t("status.server_outside_region"))` si `outside_regions(before) != outside_regions(&after.html)`;
  si no, `None`.
- **`run_guarded`**: su segundo parámetro pasa de `bool` a
  `enum Guard { Design, Typed, Unlocked }` (`run` = `Design`; `run_unlocked` = `Unlocked`; el
  texto escrito en la vista de código (`step.type_code`) y «Reemplazar en el sitio»
  (`step.replace_in_site`) = `Typed`, que guarda la plantilla como `Design`). En un documento de
  servidor con `Design`:
  - si `!self.doc.design_editable()`, no se ejecuta: `status.server_locked_design`;
  - tras ejecutar, si `server_refusal` da un motivo, se revierte por el mismo camino que el
    bloqueo de plantilla (`discard_last`, proyectar, `code_force`) con ese motivo.
  - el bloqueo de plantilla no se aplica: en un documento de servidor las marcas de plantilla
    son comentarios corrientes (`locked` es `false` y `push_locks` no pide `template_locked`).
- **Diseño bloqueado**: `push_locks` envía todos los elementos cuando el documento es de
  servidor y no `design_editable()`; `is_locked` responde en consecuencia. El aviso
  `status.server_locked_design` se da al instalar el documento y cuando el texto escrito en el
  código lo deja así.
- **Las tres órdenes que mueven nodos, por texto** cuando `self.doc.is_server()` (en `Html`,
  igual que hoy). Son los tres únicos sitios del shell que construyen `DeleteNode`, `MoveNode`
  e `InsertElement` (`main.rs` 3208, 3237 y 4156). Con `saved = self.doc.to_saved_html().html`:
  - `delete_node`: `with_removed(&saved, id)` → `ReplaceDocument` con el nombre
    `step.delete_element {tag}`.
  - `move_element`: `with_moved(&saved, id, parent, index)` → `step.move_element {tag}`; la
    selección queda en la posición estructural devuelta.
  - `insert_with`: `Document::fragment_for(&tag, &attrs)` y
    `with_inserted(&saved, parent, index, &frag, fragment_elements(&frag, self.doc.dialect()))` →
    `step.insert_element {tag}`; se selecciona lo insertado (la posición estructural que devuelve).
  Las tres usan `replace_from_tree`/`restore_selection`, como las órdenes del árbol DOM.
- **Avisos y negativas** (antes de ejecutar; solo en documentos de servidor). Las negativas
  salen de una sola función pura, que es la que se prueba:
  ```rust
  enum ServerCheck<'a> {
      Unavailable,                               // Limpiar, Indentar, Reducir, plantilla, región, vista previa
      NeedsHead,                                 // escribe en el <head>
      NeedsBody,                                 // Añadir script
      Text(NodeId),                              // cambia el texto de ese elemento
      Attr(NodeId, &'a str, Option<&'a str>),    // cambia (o quita) ese atributo
  }
  /// El aviso que impide la orden, o `None`. En un documento que no es de servidor, siempre `None`.
  fn server_precheck(doc: &Document, saved: &str, check: ServerCheck) -> Option<String>;
  ```
  Los arreglos de un clic de la Revisión (`fix_issue`) pasan por las mismas comprobaciones y por
  `run`.
  - `EditText`, el título de Propiedades de página, un `<style>` desde Estilos y Externalizar
    JavaScript sobre un elemento con `has_server_code` → `status.server_text_has_code`, antes de
    crear o cambiar nada. `doc.text(id)` da `None` en esos elementos: revisar cada lector de
    `doc.text(` de `main.rs` (hoy en las líneas 1120, 1436, 2637, 3518 y 3522) para que un
    `None` nunca acabe escrito como texto vacío. En concreto: Externalizar JavaScript (2637)
    comprueba `has_server_code` antes de abrir la pestaña nueva; y Propiedades de página (1436)
    enseña el título con `inner_source` y, al aceptar, no toca el `<title>` si lleva código.
  - `SetAttr` sobre un atributo con `attr_has_server_code` → `status.server_attr_has_code`
    (`{name}`); con un valor nuevo que contiene `<%` → `status.server_code_in_value`.
  - Limpiar HTML, Indentar HTML, Reducir HTML, Guardar como plantilla, Marcar región y Vista
    previa en el navegador → `status.server_not_available`.
  - Propiedades de página, vincular una hoja, añadir un `<style>` y Añadir script, si el
    documento no tiene `<head>` (o `<body>`, para el script) escrito → `status.server_no_head`.
  - Tras borrar o cortar un elemento con `has_server_code` → `status.server_deleted_with_code`;
    tras duplicarlo o pegarlo → `status.server_copied_with_code`. Son avisos (`warning`), la
    orden se hace.
- **Propiedades**: en un documento de servidor, `inner_html` de la selección sale de
  `inner_source(&saved, id)` (con el mismo límite de tamaño de hoy).
- Claves nuevas (español; los otros 6 idiomas traducidos):
  - `status.server_locked_design`: «El diseño de esta página está bloqueado porque su HTML no se
    puede analizar con seguridad. Edítala en la vista de código.»
  - `status.server_edit_refused`: «Este cambio no se puede hacer desde el diseño sin alterar el
    resto de la página. Hazlo en la vista de código.»
  - `status.server_outside_region`: «En esta página todo el contenido va dentro de una región.
    Selecciona antes un elemento del contenido.»
  - `status.server_text_has_code`: «Este texto lleva código de servidor: edítalo en la vista de
    código.»
  - `status.server_attr_has_code`: «El atributo {name} lleva código de servidor: edítalo en la
    vista de código.»
  - `status.server_code_in_value`: «El código de servidor se escribe en la vista de código.»
  - `status.server_not_available`: «Esta orden no está disponible en una página de servidor.»
  - `status.server_no_head`: «Esta página no tiene <head> ni <body> propios: eso se hace en la
    página que los tiene.»
  - `status.server_deleted_with_code`: «Eliminado. Llevaba código de servidor, que no se ve en
    el diseño; se puede deshacer.»
  - `status.server_copied_with_code`: «La copia lleva código de servidor que no se ve en el
    diseño y puede repetir identificadores: revísala en la vista de código.»

- [ ] **Step 1: pruebas que fallan** en `main.rs`:
  - `server_refusal_reasons` (con `editable = true` salvo donde se dice): con `before` = página
    de contenido válida: un `after` `Preserved` con un `<p>` añadido dentro de la región →
    `None`; con el `<p>` añadido tras el último `</asp:Content>` →
    `status.server_outside_region`; un `after` `Normalized` → `status.server_edit_refused`; un
    `after` `Preserved` con `editable = false` → `status.server_edit_refused`; con `before` que
    ya tenía `<p>fuera</p>` y un `after` que cambia solo dentro de la región → `None`; y con una
    página completa (con `<html>`), cualquier `after` `Preserved` → `None`.
  - `server_precheck_reasons`, sobre una página completa de servidor y un control sin `<head>`:
    `Unavailable` → `status.server_not_available`; `NeedsHead` y `NeedsBody` → `None` en la
    página completa y `status.server_no_head` en el control; `Text(script)` con
    `<script>var u = "<%= Url %>";</script>` y `Text(title)` con `<title><%: T %></title>` →
    `status.server_text_has_code`, y `None` con `<script>var u = 1;</script>`;
    `Attr(a, "href", Some("x"))` sobre `href="<%= U %>"` → `status.server_attr_has_code`;
    `Attr(a, "title", Some("<%= x %>"))` → `status.server_code_in_value`;
    `Attr(a, "class", Some("y"))` → `None`; y con un documento `Dialect::Html`, todo `None`.
  - `undo_returns_the_exact_text`: sobre `Document::parse_in(completa, Server)` y un `History`,
    encadenar `SetText` de un `h1`, un `ReplaceDocument` con `with_removed` de un párrafo con
    código, y `SetAttr` sobre otro elemento; deshacer los tres → `to_saved_html().html` es el
    texto original byte a byte; rehacer los tres → el texto final de antes.
  - Las pruebas de claves de `i18n.rs` siguen pasando con las claves nuevas.
- [ ] **Step 2:** `cargo test -p temiktli-shell` → FALLA.
- [ ] **Step 3:** implementar.
- [ ] **Step 4:** `cargo test --workspace` → pasa.
- [ ] **Step 5:** commit `shell: una página de servidor se edita por texto y nunca se reescribe`.

### Task 8: shell — `~/`, enlaces y huérfanas

**Files:**
- Modify: `crates/temiktli-shell/src/relink.rs`, `fileops.rs`, `main.rs` (`serve`)
- Test: `#[cfg(test)]` de `relink.rs`, `fileops.rs`, `main.rs`

**Interfaces:**
- Consumes: `site::is_server_page`, `server::has_code` (Tareas 1 y 6).
- Cambios de comportamiento (sin firmas nuevas):
  - `relink::resolve(from_rel, value)`: un valor que empieza por `~/` se resuelve como el que
    empieza por `/` (desde la raíz del sitio).
  - Al reescribir (`retarget`, `rebase`), un valor que empezaba por `~/` sale como `~/` + la ruta
    del destino desde la raíz.
  - `scan_html` salta los bloques `<% … %>` estén donde estén, y no devuelve un `href`/`src`
    cuyo valor contiene `<%`.
  - `check_links`: una página de servidor nunca entra en `orphans`.
  - `serve`: si la ruta pedida contiene `/~/`, se sirve desde la raíz del sitio lo que sigue a
    la última aparición. Sin raíz, 404 como hoy.

- [ ] **Step 1: pruebas que fallan:**
  - `relink.rs`: `resolve("blog/p.aspx", "~/img/a.png")` == `Some("img/a.png")`;
    `scan(r#"<a href="<%= U("~/x") %>">a</a><img src="~/img/a.png"><a href='b.aspx'>b</a>"#, Html)`
    devuelve solo `~/img/a.png` y `b.aspx`;
    `retarget(r#"<img src="~/img/a.png">"#, Html, "blog/p.aspx", "blog/p.aspx", "img/a.png", "img/b.png", false)`
    == `(r#"<img src="~/img/b.png">"#, 1)`; un bloque con comillas antes de un enlace no lo oculta
    (`<% var s = "x>"; %><a href="c.html">`).
  - `fileops.rs`: en un sitio con `index.html` → `Default.aspx` (enlazada) y `Suelta.aspx` (sin
    enlaces), `orphans` no contiene ninguna de las dos; `Default.aspx` con
    `<img src="~/img/no.png">` da un enlace roto con valor `~/img/no.png`; renombrar
    `img/a.png` actualiza `<img src="~/img/a.png">` dentro de una `.aspx`.
  - `main.rs`: la función que lee un archivo del sitio para `serve` devuelve `img/a.png` para
    `/blog/~/img/a.png`, y `None` para `/~/../fuera.txt`.
- [ ] **Step 2:** `cargo test -p temiktli-shell` → FALLA.
- [ ] **Step 3:** implementar.
- [ ] **Step 4:** `cargo test --workspace` → pasa.
- [ ] **Step 5:** commit `shell: ~/ es la raíz del sitio; las páginas de servidor no son huérfanas`.

### Task 9: e2e, documentación y cierre

**Files:**
- Modify: `scripts/e2e/paridad.js` (escenario `servidor`), `scripts/e2e/README.md`,
  `docs/fusion-paridad.md`, `README.md`, `README.es.md`

- [ ] **Step 1:** escenario `servidor` en `paridad.js`, con el patrón de `arbol-dom`. Su sitio de
  prueba lleva `Default.aspx` (página completa con directiva, un `<h1>`, un párrafo con
  `<%= … %>`, un `<asp:Label … />` y un `<img src="~/img/a.png">`), `Noticias.aspx` (página de
  contenido con dos regiones), `App_Code/Util.cs` e `img/a.png`. Comprueba:
  1. `Default.aspx` sale activa en Archivos y se abre como documento; el texto del lienzo no
     contiene `<%`, `Page Language` ni `asp:`; la imagen `~/img/a.png` carga
     (`naturalWidth > 0`).
  2. Editar el `<h1>` en el lienzo y guardar: el archivo en disco es el original con solo ese
     texto cambiado (comparación de cadenas completa).
  3. El párrafo con `<%= … %>` no entra en edición al hacer doble clic.
  4. Borrar el párrafo con código deja el aviso `status.server_deleted_with_code`; deshacer lo
     repone y el texto del código vuelve a ser el de antes.
  5. En `Noticias.aspx`, insertar un `<p>` sin nada seleccionado deja el aviso
     `status.server_outside_region` y el documento sin cambios; con el `<h1>` de la región
     seleccionado, se inserta y queda dentro de esa región.
  6. `Util.cs` se abre en pestaña: hay un `c-kw` y un `c-comment`; Ctrl+/ antepone `//`.
  7. «Buscar en el sitio» encuentra un texto de `Noticias.aspx`.
  8. Limpiar HTML sobre `Default.aspx` deja el aviso `status.server_not_available`.
- [ ] **Step 2:** `cargo build` y `E2E_ONLY=servidor` → todo en verde. Después, los escenarios
  `página`, `arbol-dom`, `arbol-arrastre` e `historial` (de uno en uno) → en verde: nada de HTML
  cambió.
- [ ] **Step 3:** verificación final completa de «Global Constraints» (pruebas, `-D warnings`,
  clippy, las 6 pruebas JS, `check_scripts.js`).
- [ ] **Step 4:** documentación:
  - `docs/fusion-paridad.md`: en §1.1, fila nueva «Páginas de servidor (.aspx, .ascx, .master)»
    y los tipos `.cs`/`.vb` en la de «Editar otros tipos»; en §1.5, C#, VB y los bloques en
    «Resaltado de sintaxis»; y una nota en el orden de fases: la Fase 15 nace de una petición
    externa y Preferencias sigue pendiente.
  - `README.md` (inglés) y `README.es.md`: qué se puede hacer con una página de servidor y sus
    límites (los «No objetivos» de la spec que nota un usuario: controles no dibujados, página
    de contenido sin su maestra, solo UTF-8).
  - `scripts/e2e/README.md`: el escenario `servidor`.
- [ ] **Step 5:** commits `e2e: páginas de servidor` y `docs: Fase 15 hecha, páginas de servidor`.
- [ ] **Step 6:** redactar para el usuario (en el informe final, no en GitHub) un borrador de
  respuesta a la incidencia n.º 1: qué hace la fase y sus límites. No se publica sin su permiso.
