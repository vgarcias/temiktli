//! Piezas insertables: el catálogo del panel Insertar (HTML, formulario, plantillas, …) y los
//! fragmentos de serie. Cada pieza es un trozo de código con un `id` estable (`grupo.nombre`),
//! un nombre y, si hace falta, una descripción, ambos traducidos (`pieces.<id>.name`/`.desc`).
//! El texto visible que lleva el código («Leyenda», «Inicio», «Texto:») sigue el idioma del
//! documento y está en el bloque `content` (`content.pieces.<id>.before`/`.after`); el código
//! (clases, ids, `name`) no se traduce.
//!
//! Una pieza que envuelve (`after` no vacío) rodea lo seleccionado: `before` va delante y
//! `after` detrás. `|` marca dónde queda el cursor y `{date}` dónde va la fecha de hoy.

// Todavía nada del programa usa el modelo (lo harán el motor y el panel de las tareas
// siguientes): se permite código sin uso, y solo en este módulo (quitar el permiso entonces).
#![allow(dead_code)]

use temiktli_core::{i18n, t};

/// Qué es la pieza, y por tanto dónde y cómo se inserta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Elementos del cuerpo de la página (o una pieza que envuelve, aunque solo sean comentarios).
    Html,
    /// Va en el `<head>`: metas, viewport, `<link rel="icon">`, `<meta http-equiv>`.
    Head,
    /// Texto sin elementos (entidades, `{date}`, PHP, CSS, JavaScript…): se escribe tal cual.
    Code,
    /// Región editable de una plantilla.
    Region,
}

#[derive(Debug, Clone, Copy)]
pub enum Text {
    Fixed { before: &'static str, after: &'static str },
    /// `content.pieces.<id>.before` / `.after` (después solo si `wraps`).
    Localized { wraps: bool },
    /// Fragmento de serie de antes: `content.snippets.<key>.html`, con `{placeholder}`.
    Legacy(&'static str),
}

#[derive(Debug, Clone, Copy)]
pub struct Piece {
    pub id: &'static str,
    pub group: &'static str,
    pub kind: Kind,
    pub text: Text,
    pub caret: bool,
    pub desc: bool,
}

/// Grupos del catálogo del panel, en su orden.
pub const CATALOG_GROUPS: &[&str] = &["html", "form", "templates", "grid", "mobile", "widgets", "php"];

/// El catálogo (HTML, formulario, plantillas) y, más adelante, el resto de grupos y los
/// fragmentos de serie. Cada línea es una pieza.
pub const PIECES: &[Piece] = &[
    Piece { id: "html.div", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<div id=\"|\">", after: "</div>" }, caret: true, desc: true },
    Piece { id: "html.image", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<img src=\"|\" alt=\"\">", after: "" }, caret: true, desc: false },
    Piece { id: "html.paragraph", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<p>", after: "|</p>" }, caret: true, desc: false },
    Piece { id: "html.h1", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<h1>", after: "|</h1>" }, caret: true, desc: false },
    Piece { id: "html.h2", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<h2>", after: "|</h2>" }, caret: true, desc: false },
    Piece { id: "html.h3", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<h3>", after: "|</h3>" }, caret: true, desc: false },
    Piece { id: "html.h4", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<h4>", after: "|</h4>" }, caret: true, desc: false },
    Piece { id: "html.h5", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<h5>", after: "|</h5>" }, caret: true, desc: false },
    Piece { id: "html.h6", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<h6>", after: "|</h6>" }, caret: true, desc: false },
    Piece { id: "html.table", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<table width=\"100%\" border=\"1\">\n  <tbody>\n    <tr>\n      <td>|</td>\n      <td>&nbsp;</td>\n      <td>&nbsp;</td>\n    </tr>\n    <tr>\n      <td>&nbsp;</td>\n      <td>&nbsp;</td>\n      <td>&nbsp;</td>\n    </tr>\n  </tbody>\n</table>", after: "" }, caret: true, desc: false },
    Piece { id: "html.figure", group: "html", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "html.ul", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<ul>\n  <li>|</li>\n</ul>", after: "" }, caret: true, desc: false },
    Piece { id: "html.ol", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<ol>\n  <li>|</li>\n</ol>", after: "" }, caret: true, desc: false },
    Piece { id: "html.list_item", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<li>", after: "|</li>" }, caret: true, desc: false },
    Piece { id: "html.hyperlink", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<a href=\"|\">", after: "</a>" }, caret: true, desc: false },
    Piece { id: "html.header", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<header>", after: "|</header>" }, caret: true, desc: false },
    Piece { id: "html.nav", group: "html", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "html.main", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<main>", after: "|</main>" }, caret: true, desc: false },
    Piece { id: "html.aside", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<aside>", after: "|</aside>" }, caret: true, desc: false },
    Piece { id: "html.article", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<article>", after: "|</article>" }, caret: true, desc: false },
    Piece { id: "html.section", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<section>", after: "|</section>" }, caret: true, desc: false },
    Piece { id: "html.footer", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<footer>", after: "|</footer>" }, caret: true, desc: false },
    Piece { id: "html.meta", group: "html", kind: Kind::Head, text: Text::Fixed { before: "<meta name=\"|\" content=\"\">", after: "" }, caret: true, desc: true },
    Piece { id: "html.keywords", group: "html", kind: Kind::Head, text: Text::Fixed { before: "<meta name=\"keywords\" content=\"|\">", after: "" }, caret: true, desc: true },
    Piece { id: "html.description", group: "html", kind: Kind::Head, text: Text::Fixed { before: "<meta name=\"description\" content=\"|\">", after: "" }, caret: true, desc: true },
    Piece { id: "html.viewport", group: "html", kind: Kind::Head, text: Text::Fixed { before: "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">", after: "" }, caret: true, desc: true },
    Piece { id: "html.script", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<script>\n  |\n</script>", after: "" }, caret: true, desc: false },
    Piece { id: "html.email_link", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<a href=\"mailto:|\">", after: "</a>" }, caret: true, desc: false },
    Piece { id: "html.video", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<video width=\"640\" height=\"360\" controls>\n  <source src=\"|\" type=\"video/mp4\">\n</video>", after: "" }, caret: true, desc: false },
    Piece { id: "html.canvas", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<canvas id=\"|canvas\" width=\"300\" height=\"150\"></canvas>", after: "" }, caret: true, desc: false },
    Piece { id: "html.audio", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<audio controls>\n  <source src=\"|\" type=\"audio/mpeg\">\n</audio>", after: "" }, caret: true, desc: false },
    Piece { id: "html.embed", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<embed src=\"|\">", after: "" }, caret: true, desc: false },
    Piece { id: "html.rollover", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<a href=\"#\"><img src=\"|\" alt=\"\" onmouseover=\"this.dataset.o=this.src;this.src='over.png'\" onmouseout=\"this.src=this.dataset.o\"></a>", after: "" }, caret: true, desc: false },
    Piece { id: "html.iframe", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<iframe src=\"|\" width=\"600\" height=\"400\"></iframe>", after: "" }, caret: true, desc: false },
    Piece { id: "html.hr", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<hr>", after: "" }, caret: true, desc: false },
    Piece { id: "html.date", group: "html", kind: Kind::Code, text: Text::Fixed { before: "{date}", after: "" }, caret: true, desc: false },
    Piece { id: "html.nbsp", group: "html", kind: Kind::Code, text: Text::Fixed { before: "&nbsp;", after: "" }, caret: true, desc: false },
    Piece { id: "html.br", group: "html", kind: Kind::Html, text: Text::Fixed { before: "<br>", after: "" }, caret: true, desc: false },
    Piece { id: "html.ldquo", group: "html", kind: Kind::Code, text: Text::Fixed { before: "&ldquo;", after: "" }, caret: true, desc: false },
    Piece { id: "html.rdquo", group: "html", kind: Kind::Code, text: Text::Fixed { before: "&rdquo;", after: "" }, caret: true, desc: false },
    Piece { id: "html.mdash", group: "html", kind: Kind::Code, text: Text::Fixed { before: "&mdash;", after: "" }, caret: true, desc: false },
    Piece { id: "html.ndash", group: "html", kind: Kind::Code, text: Text::Fixed { before: "&ndash;", after: "" }, caret: true, desc: false },
    Piece { id: "html.pound", group: "html", kind: Kind::Code, text: Text::Fixed { before: "&pound;", after: "" }, caret: true, desc: false },
    Piece { id: "html.euro", group: "html", kind: Kind::Code, text: Text::Fixed { before: "&euro;", after: "" }, caret: true, desc: false },
    Piece { id: "html.yen", group: "html", kind: Kind::Code, text: Text::Fixed { before: "&yen;", after: "" }, caret: true, desc: false },
    Piece { id: "html.copy", group: "html", kind: Kind::Code, text: Text::Fixed { before: "&copy;", after: "" }, caret: true, desc: false },
    Piece { id: "html.reg", group: "html", kind: Kind::Code, text: Text::Fixed { before: "&reg;", after: "" }, caret: true, desc: false },
    Piece { id: "html.trade", group: "html", kind: Kind::Code, text: Text::Fixed { before: "&trade;", after: "" }, caret: true, desc: false },
    Piece { id: "form.form", group: "form", kind: Kind::Html, text: Text::Fixed { before: "<form action=\"|\" method=\"post\">\n", after: "\n</form>" }, caret: true, desc: false },
    Piece { id: "form.text", group: "form", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "form.email", group: "form", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "form.password", group: "form", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "form.url", group: "form", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "form.tel", group: "form", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "form.search", group: "form", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "form.number", group: "form", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "form.range", group: "form", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "form.color", group: "form", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "form.month", group: "form", kind: Kind::Html, text: Text::Fixed { before: "<input type=\"month\" name=\"month\" id=\"month\">|", after: "" }, caret: true, desc: false },
    Piece { id: "form.week", group: "form", kind: Kind::Html, text: Text::Fixed { before: "<input type=\"week\" name=\"week\" id=\"week\">|", after: "" }, caret: true, desc: false },
    Piece { id: "form.date", group: "form", kind: Kind::Html, text: Text::Fixed { before: "<input type=\"date\" name=\"date\" id=\"date\">|", after: "" }, caret: true, desc: false },
    Piece { id: "form.time", group: "form", kind: Kind::Html, text: Text::Fixed { before: "<input type=\"time\" name=\"time\" id=\"time\">|", after: "" }, caret: true, desc: false },
    Piece { id: "form.datetime", group: "form", kind: Kind::Html, text: Text::Fixed { before: "<input type=\"datetime-local\" name=\"datetime\" id=\"datetime\">|", after: "" }, caret: true, desc: false },
    Piece { id: "form.textarea", group: "form", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "form.button", group: "form", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "form.submit", group: "form", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "form.reset", group: "form", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "form.file", group: "form", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "form.image_button", group: "form", kind: Kind::Html, text: Text::Fixed { before: "<input type=\"image\" name=\"imageField\" id=\"imageField\" src=\"|\" alt=\"\">", after: "" }, caret: true, desc: false },
    Piece { id: "form.hidden", group: "form", kind: Kind::Html, text: Text::Fixed { before: "<input type=\"hidden\" name=\"hiddenField\" id=\"hiddenField\" value=\"|\">", after: "" }, caret: true, desc: false },
    Piece { id: "form.select", group: "form", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "form.radio", group: "form", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "form.radio_group", group: "form", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "form.checkbox", group: "form", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "form.checkbox_group", group: "form", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "form.fieldset", group: "form", kind: Kind::Html, text: Text::Localized { wraps: true }, caret: true, desc: false },
    Piece { id: "form.label", group: "form", kind: Kind::Html, text: Text::Fixed { before: "<label>", after: "|</label>" }, caret: true, desc: false },
    Piece { id: "templates.editable", group: "templates", kind: Kind::Region, text: Text::Fixed { before: "<!-- TemplateBeginEditable name=\"|EditRegion\" -->", after: "<!-- TemplateEndEditable -->" }, caret: true, desc: true },
    Piece { id: "templates.optional", group: "templates", kind: Kind::Html, text: Text::Fixed { before: "<!-- TemplateBeginIf cond=\"|OptionalRegion\" -->", after: "<!-- TemplateEndIf -->" }, caret: true, desc: false },
    Piece { id: "templates.repeat", group: "templates", kind: Kind::Html, text: Text::Fixed { before: "<!-- TemplateBeginRepeat name=\"|RepeatRegion\" -->", after: "<!-- TemplateEndRepeat -->" }, caret: true, desc: false },
    Piece { id: "templates.editable_optional", group: "templates", kind: Kind::Html, text: Text::Fixed { before: "<!-- TemplateBeginIf cond=\"OptionalRegion\" --><!-- TemplateBeginEditable name=\"|EditRegion\" -->", after: "<!-- TemplateEndEditable --><!-- TemplateEndIf -->" }, caret: true, desc: false },
    Piece { id: "templates.repeating_table", group: "templates", kind: Kind::Html, text: Text::Fixed { before: "<table width=\"100%\" border=\"1\">\n  <!-- TemplateBeginRepeat name=\"|RepeatRegion\" -->\n  <tr>\n    <td><!-- TemplateBeginEditable name=\"EditRegion\" -->&nbsp;<!-- TemplateEndEditable --></td>\n  </tr>\n  <!-- TemplateEndRepeat -->\n</table>", after: "" }, caret: true, desc: false },
    Piece { id: "grid.container", group: "grid", kind: Kind::Html, text: Text::Fixed { before: "<div class=\"container\">", after: "|</div>" }, caret: true, desc: false },
    Piece { id: "grid.container_fluid", group: "grid", kind: Kind::Html, text: Text::Fixed { before: "<div class=\"container-fluid\">", after: "|</div>" }, caret: true, desc: false },
    Piece { id: "grid.row", group: "grid", kind: Kind::Html, text: Text::Fixed { before: "<div class=\"row\">\n  <div class=\"col-md-6\">|</div>\n  <div class=\"col-md-6\"></div>\n</div>", after: "" }, caret: true, desc: false },
    Piece { id: "grid.navbar", group: "grid", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "grid.hero", group: "grid", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "grid.button_primary", group: "grid", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "grid.button_secondary", group: "grid", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "grid.button_group", group: "grid", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "grid.card", group: "grid", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "grid.alert", group: "grid", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "grid.badge", group: "grid", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "grid.breadcrumbs", group: "grid", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "grid.pagination", group: "grid", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "grid.list_group", group: "grid", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "grid.form", group: "grid", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "grid.responsive_image", group: "grid", kind: Kind::Html, text: Text::Fixed { before: "<img src=\"|\" class=\"img-fluid\" alt=\"\">", after: "" }, caret: true, desc: false },
    Piece { id: "grid.spinner", group: "grid", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "grid.accordion", group: "grid", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "grid.tabs", group: "grid", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "grid.carousel", group: "grid", kind: Kind::Html, text: Text::Fixed { before: "<div id=\"carousel1\" class=\"carousel slide\">\n  <div class=\"carousel-inner\">\n    <div class=\"carousel-item active\"><img src=\"|\" class=\"d-block w-100\" alt=\"\"></div>\n  </div>\n</div>", after: "" }, caret: true, desc: false },
    Piece { id: "mobile.page", group: "mobile", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "mobile.listview", group: "mobile", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "mobile.collapsible", group: "mobile", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "mobile.flipswitch", group: "mobile", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "mobile.slider", group: "mobile", kind: Kind::Html, text: Text::Fixed { before: "<input type=\"range\" name=\"slider\" value=\"0\" min=\"0\" max=\"100\" data-highlight=\"true\">|", after: "" }, caret: true, desc: false },
    Piece { id: "mobile.button", group: "mobile", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "widgets.accordion", group: "widgets", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "widgets.tabs", group: "widgets", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "widgets.datepicker", group: "widgets", kind: Kind::Html, text: Text::Fixed { before: "<input type=\"text\" id=\"Datepicker1\">|", after: "" }, caret: true, desc: false },
    Piece { id: "widgets.progressbar", group: "widgets", kind: Kind::Html, text: Text::Fixed { before: "<div id=\"Progressbar1\"></div>|", after: "" }, caret: true, desc: false },
    Piece { id: "widgets.dialog", group: "widgets", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "widgets.autocomplete", group: "widgets", kind: Kind::Html, text: Text::Fixed { before: "<input type=\"text\" id=\"Autocomplete1\">|", after: "" }, caret: true, desc: false },
    Piece { id: "widgets.slider", group: "widgets", kind: Kind::Html, text: Text::Fixed { before: "<div id=\"Slider1\"></div>|", after: "" }, caret: true, desc: false },
    Piece { id: "widgets.button", group: "widgets", kind: Kind::Html, text: Text::Localized { wraps: false }, caret: true, desc: false },
    Piece { id: "php.post", group: "php", kind: Kind::Code, text: Text::Fixed { before: "<?php $_POST['|']; ?>", after: "" }, caret: true, desc: false },
    Piece { id: "php.get", group: "php", kind: Kind::Code, text: Text::Fixed { before: "<?php $_GET['|']; ?>", after: "" }, caret: true, desc: false },
    Piece { id: "php.session", group: "php", kind: Kind::Code, text: Text::Fixed { before: "<?php $_SESSION['|']; ?>", after: "" }, caret: true, desc: false },
    Piece { id: "php.cookie", group: "php", kind: Kind::Code, text: Text::Fixed { before: "<?php $_COOKIE['|']; ?>", after: "" }, caret: true, desc: false },
    Piece { id: "php.include", group: "php", kind: Kind::Code, text: Text::Fixed { before: "<?php include('|'); ?>", after: "" }, caret: true, desc: false },
    Piece { id: "php.require", group: "php", kind: Kind::Code, text: Text::Fixed { before: "<?php require('|'); ?>", after: "" }, caret: true, desc: false },
    Piece { id: "php.block", group: "php", kind: Kind::Code, text: Text::Fixed { before: "<?php |?>", after: "" }, caret: true, desc: false },
    Piece { id: "php.echo", group: "php", kind: Kind::Code, text: Text::Fixed { before: "<?php echo |; ?>", after: "" }, caret: true, desc: false },
    Piece { id: "php.comment", group: "php", kind: Kind::Code, text: Text::Fixed { before: "/* | */", after: "" }, caret: true, desc: false },
    Piece { id: "php.if", group: "php", kind: Kind::Code, text: Text::Fixed { before: "<?php if (|) { ?>", after: "" }, caret: true, desc: false },
    Piece { id: "php.else", group: "php", kind: Kind::Code, text: Text::Fixed { before: "<?php } else { ?>", after: "" }, caret: true, desc: false },
];

pub fn find(id: &str) -> Option<&'static Piece> {
    PIECES.iter().find(|p| p.id == id)
}

pub fn name(p: &Piece) -> String {
    t(&format!("pieces.{}.name", p.id))
}

pub fn desc(p: &Piece) -> Option<String> {
    p.desc.then(|| t(&format!("pieces.{}.desc", p.id)))
}

pub fn group_name(group: &str) -> String {
    t(&format!("pieces.groups.{group}"))
}

/// El texto de la pieza (antes y después) en el idioma activo, con `{placeholder}` lleno.
pub fn texts(p: &Piece) -> (String, String) {
    match p.text {
        Text::Fixed { before, after } => (before.to_string(), after.to_string()),
        Text::Localized { wraps } => {
            let before = t(&format!("content.pieces.{}.before", p.id));
            let after = if wraps { t(&format!("content.pieces.{}.after", p.id)) } else { String::new() };
            (before, after)
        }
        Text::Legacy(key) => {
            let html = i18n::fill(
                &t(&format!("content.snippets.{key}.html")),
                &[("placeholder", &crate::snippets::PLACEHOLDER)],
            );
            (html, String::new())
        }
    }
}

pub fn is_catalog(p: &Piece) -> bool {
    CATALOG_GROUPS.contains(&p.group)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::site;
    use temiktli_core::i18n::Dict;
    use temiktli_core::markers::{fill_date, split_caret};
    use temiktli_core::{fragment_elements, Document, SaveMode};

    /// `<grupo>.<nombre>`: grupo `[a-z_]+`, nombre `[a-z0-9_]+` (sin regex).
    fn well_formed(id: &str) -> bool {
        let Some((group, name)) = id.split_once('.') else { return false };
        !group.is_empty()
            && group.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
            && !name.is_empty()
            && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    }

    fn dicts() -> Vec<Dict> {
        i18n::LANGUAGES.iter().map(|(_, json)| Dict::parse(json).unwrap()).collect()
    }

    #[test]
    fn ids_are_unique_and_well_formed() {
        let mut seen = std::collections::HashSet::new();
        for p in PIECES {
            assert!(seen.insert(p.id), "id repetido: {}", p.id);
            assert!(well_formed(p.id), "id mal formado: {}", p.id);
            assert_eq!(p.id.split_once('.').unwrap().0, p.group, "{}", p.id);
        }
        assert!(find("html.div").is_some() && find("no.existe").is_none());
    }

    #[test]
    fn catalog_counts_match_the_source() {
        let count = |g: &str| PIECES.iter().filter(|p| p.group == g).count();
        assert_eq!((count("html"), count("form"), count("templates")), (48, 29, 5));
        assert_eq!((count("grid"), count("mobile"), count("widgets"), count("php")), (20, 6, 8, 11));
        assert_eq!(PIECES.iter().filter(|p| is_catalog(p)).count(), 127);
        assert!(PIECES.iter().filter(|p| p.group == "php").all(|p| p.kind == Kind::Code));
        assert!(PIECES.iter().filter(|p| is_catalog(p)).all(|p| p.caret));
    }

    #[test]
    fn every_text_exists_in_every_language() {
        for d in dicts() {
            let lang = d.code().to_string();
            for p in PIECES {
                let has = |key: String| assert!(d.get(&key).is_some(), "{lang}: falta {key}");
                has(format!("pieces.{}.name", p.id));
                if p.desc {
                    has(format!("pieces.{}.desc", p.id));
                }
                if let Text::Localized { wraps } = p.text {
                    has(format!("content.pieces.{}.before", p.id));
                    if wraps {
                        has(format!("content.pieces.{}.after", p.id));
                    }
                }
                if let Text::Legacy(key) = p.text {
                    has(format!("content.snippets.{key}.html"));
                }
            }
            for g in CATALOG_GROUPS {
                assert!(d.get(&format!("pieces.groups.{g}")).is_some(), "{lang}: falta el grupo {g}");
            }
        }
    }

    #[test]
    fn no_third_party_names() {
        for d in dicts() {
            let lang = d.code().to_string();
            for p in PIECES {
                let mut shown = vec![d.get(&format!("pieces.{}.name", p.id)).unwrap_or("").to_string()];
                if p.desc {
                    shown.push(d.get(&format!("pieces.{}.desc", p.id)).unwrap_or("").to_string());
                }
                for s in shown {
                    check_no_brand(&lang, &s);
                }
            }
            for g in CATALOG_GROUPS {
                check_no_brand(&lang, d.get(&format!("pieces.groups.{g}")).unwrap_or(""));
            }
        }
    }

    fn check_no_brand(lang: &str, s: &str) {
        let low = s.to_lowercase();
        for bad in ["bootstrap", "jquery", "sass", "scss", "dreamweaver", "adobe", "macromedia"] {
            assert!(!low.contains(bad), "{lang}: «{s}» nombra a un tercero ({bad})");
        }
        assert!(!s.contains("LESS"), "{lang}: «{s}» nombra a un tercero (LESS)");
    }

    const PAGE: &str = "<!DOCTYPE html><html lang=\"es\"><head><meta charset=\"utf-8\">\
                        <meta name=\"viewport\" content=\"width=device-width\"><title>T</title></head>\
                        <body><main><h2>Hola</h2><p id=\"p\">Texto</p></main></body></html>";

    /// Como `texts`, pero con el diccionario dado (sin tocar el idioma global).
    fn texts_in(d: &Dict, p: &Piece) -> (String, String) {
        let get = |key: String| d.get(&key).unwrap_or_else(|| panic!("{}: falta {key}", d.code())).to_string();
        match p.text {
            Text::Fixed { before, after } => (before.to_string(), after.to_string()),
            Text::Localized { wraps } => {
                let before = get(format!("content.pieces.{}.before", p.id));
                let after = if wraps { get(format!("content.pieces.{}.after", p.id)) } else { String::new() };
                (before, after)
            }
            Text::Legacy(key) => {
                let html = i18n::fill(
                    &get(format!("content.snippets.{key}.html")),
                    &[("placeholder", &crate::snippets::PLACEHOLDER)],
                );
                (html, String::new())
            }
        }
    }

    #[test]
    fn html_pieces_insert_cleanly() {
        for dict in dicts() {
            let lang = dict.code().to_string();
            for p in PIECES.iter().filter(|p| matches!(p.kind, Kind::Html | Kind::Head)) {
                let (before, after) = texts_in(&dict, p);
                let (before, _) = split_caret(&fill_date(&before, "9 de diciembre"));
                let (after, _) = split_caret(&fill_date(&after, "9 de diciembre"));
                let d = Document::parse(PAGE);
                let saved = d.to_saved_html().html;
                let new = if p.kind == Kind::Head {
                    site::insert_in_head(&saved, &format!("{before}{after}"))
                        .unwrap_or_else(|| panic!("{lang} {}: sin head", p.id))
                } else {
                    let sel = (1..200).find(|&n| d.attr(n, "id").as_deref() == Some("p")).unwrap();
                    let whole = format!("{before}{after}");
                    let n = fragment_elements(&whole);
                    if n == 0 {
                        // Solo comentarios (regiones de plantilla): envuelven un elemento, no se pegan.
                        assert!(!after.is_empty(), "{lang} {}: sin elementos y sin envolver", p.id);
                        d.with_wrapped(&saved, sel, &before, &after).unwrap_or_else(|e| panic!("{lang} {}: {e}", p.id))
                    } else {
                        d.with_pasted(&saved, sel, &whole, n).unwrap_or_else(|e| panic!("{lang} {}: {e}", p.id))
                    }
                };
                let reparsed = Document::parse(&new);
                assert!(
                    matches!(reparsed.to_saved_html().mode, SaveMode::Preserved),
                    "{lang} {} se reformatea",
                    p.id
                );
            }
        }
    }

    #[test]
    fn kinds_follow_the_rules() {
        for p in PIECES {
            let (before, after) = texts(p);
            let n = fragment_elements(&format!("{before}{after}"));
            match p.kind {
                Kind::Code => {
                    assert!(n == 0 || before.starts_with("<?php"), "{}: Code con elementos", p.id);
                    assert!(after.is_empty(), "{}: Code que envuelve", p.id);
                }
                Kind::Head => assert!(n > 0, "{}: Head sin elementos", p.id),
                Kind::Html if after.is_empty() => assert!(n > 0, "{}: Html sin elementos", p.id),
                _ => {}
            }
        }
    }
}
