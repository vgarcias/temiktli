//! Aplicar una plantilla a una página que ya existe: su contenido se reparte en las regiones de la
//! plantilla y lo que no tiene sitio se dice (`Applied::lost`), para enseñarlo antes de aplicar.
//!
//! - De una página corriente: el `<body>` entero, tal como está escrito, a la región elegida; el
//!   `<title>`, al de su región; lo demás del `<head>`, a la región editable del `<head>`.
//! - De una que ya sale de una plantilla: cada región a la del mismo nombre, y las que no la
//!   tienen, a la elegida (o al `<head>`). Lo que fijaba la plantilla anterior se sustituye.
//!
//! Trabaja sobre el texto, sin leer ni escribir archivos. O devuelve la página entera con todo en su
//! sitio, comprobado, o un error: nunca a medias.

use crate::spanparse::parse_spans;
use crate::template::{Marks, Region, instance_from_template, locked_text, regions, strip_marks, template_of, update_instance};
use crate::{Document, NodeId, t};
use std::ops::Range;

/// La página con la plantilla aplicada, y lo que se perdería, ya escrito para enseñarlo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    pub html: String,
    pub lost: Vec<String>,
}

/// Un elemento del `<head>`.
struct HeadItem {
    tag: String,
    attrs: Vec<(String, String)>,
    /// Lo que encierra (el texto de un `<style>`…).
    inner: String,
    range: Range<usize>,
}

impl HeadItem {
    /// ¿Dicen lo mismo? El orden de los atributos y los espacios no cuentan.
    fn same(&self, other: &HeadItem) -> bool {
        let sorted = |i: &HeadItem| {
            let mut a = i.attrs.clone();
            a.sort();
            a
        };
        let words = |i: &HeadItem| i.inner.split_whitespace().collect::<Vec<_>>().join(" ");
        self.tag == other.tag && sorted(self) == sorted(other) && words(self) == words(other)
    }

    /// Lo que solo puede ir una vez en la página: qué es (`meta name=description`, la codificación…).
    fn once(&self) -> Option<String> {
        let attr = |name: &str| self.attrs.iter().find(|(n, _)| n == name).map(|(_, v)| v.trim().to_ascii_lowercase());
        match self.tag.as_str() {
            "base" => Some("base".into()),
            "meta" if attr("charset").is_some() || attr("http-equiv").as_deref() == Some("content-type") => Some("charset".into()),
            "meta" => attr("name").or_else(|| attr("http-equiv")),
            _ => None,
        }
    }
}

/// Dónde está cada parte de una página.
struct Layout {
    html_attrs: Vec<(String, String)>,
    body_attrs: Vec<(String, String)>,
    head: Vec<HeadItem>,
    /// El contenido del `<body>`; si no está escrito, desde el final de la cabecera.
    body: Range<usize>,
    /// Lo que va delante del `<body>` y no es una etiqueta: comentarios.
    comments: Vec<String>,
}

fn layout(html: &str) -> Result<Layout, String> {
    let unreadable = || t("source.parse_failed");
    let doc = Document::parse(html);
    let index = doc.source_index(html).ok_or_else(unreadable)?;
    let body = doc.find_tag("body").ok_or_else(|| t("template.apply_no_body"))?;
    let root = doc.find_tag("html");
    let head_id = doc.find_tag("head");
    let mut head = Vec::new();
    for (id, _) in doc.element_tree().into_iter().filter(|(_, parent)| parent.is_some() && *parent == head_id) {
        let range = index.outer_range(id).ok_or_else(unreadable)?;
        head.push(HeadItem {
            tag: doc.tag(id).unwrap_or_default(),
            attrs: doc.attrs(id),
            inner: index.inner_range(id).map(|r| html[r].to_string()).unwrap_or_default(),
            range,
        });
    }
    let body_range = match index.inner_range(body) {
        Some(inner) => inner,
        None => {
            // Sin `<body>` escrito: tras lo último de la cabecera, `<html>` o el `<!DOCTYPE>`.
            let end = |id: Option<NodeId>| id.and_then(|id| index.outer_range(id)).map(|r| r.end);
            let doctype = html
                .to_ascii_lowercase()
                .find("<!doctype")
                .filter(|&at| html[..at].trim().trim_start_matches('\u{feff}').is_empty())
                .and_then(|at| html[at..].find('>').map(|p| at + p + 1));
            let open = root.and_then(|id| index.tag_range(id)).map(|r| r.end);
            let start = [head.iter().map(|i| i.range.end).max(), end(head_id), open, doctype].into_iter().flatten().max().unwrap_or(0);
            start..html.len()
        }
    };
    let mut comments = Vec::new();
    let mut from = 0;
    while let Some(at) = html[from..body_range.start].find("<!--").map(|p| from + p) {
        if let Some(item) = head.iter().find(|i| i.range.contains(&at)) {
            from = item.range.end;
            continue;
        }
        let end = html[at..].find("-->").map_or(html.len(), |p| at + p + 3);
        comments.push(html[at..end].to_string());
        from = end.min(body_range.start);
    }
    let attrs = |id: Option<NodeId>| id.map(|id| doc.attrs(id)).unwrap_or_default();
    Ok(Layout { html_attrs: attrs(root), body_attrs: attrs(Some(body)), head, body: body_range, comments })
}

/// El contenido del cuerpo de la página: también lo escrito detrás de `</body>` o de `</html>`, que el
/// navegador pone dentro. Error si, metido en otra página, cerraría etiquetas suyas o se la tragaría.
fn body_text(html: &str, body: &Range<usize>) -> Result<String, String> {
    let spans = parse_spans(html).ok_or_else(|| t("source.parse_failed"))?;
    let mut parts: Vec<&str> = Vec::new();
    let mut from = body.start;
    for tag in &spans.tags {
        if tag.scan.is_end && matches!(tag.name.as_str(), "body" | "html") && tag.scan.start >= from {
            parts.push(&html[from..tag.scan.start]);
            from = tag.scan.end;
        }
    }
    parts.push(&html[from..]);
    // Detrás del cierre casi siempre hay solo un fin de línea, que no es del contenido.
    let mut out = parts.remove(0).to_string();
    parts.into_iter().filter(|p| !p.trim().is_empty()).for_each(|p| out.push_str(p));
    let out = strip_marks(&out);
    crate::source::check_fragment(&out, crate::Dialect::Html)?;
    Ok(out)
}

/// `text` en una línea y no muy largo.
fn short(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= 80 { line } else { line.chars().take(79).collect::<String>() + "…" }
}

/// Las regiones de `html` que están en el `<body>` y no en una repetible.
fn body_regions(html: &str) -> Result<Vec<Region>, String> {
    let body = layout(html)?.body;
    Ok(regions(html, Marks::Instance)?.into_iter().filter(|r| r.entry.is_none() && body.start <= r.outer.start && r.outer.end <= body.end).collect())
}

/// Las regiones de la plantilla que pueden recibir el contenido de una página, en orden. Error (ya
/// traducido) si la plantilla no vale o no tiene ninguna.
pub fn targets(template: &str) -> Result<Vec<String>, String> {
    let page = instance_from_template(template, "/x.dwt")?;
    let names: Vec<String> = body_regions(&page)?.into_iter().map(|r| r.name).collect();
    if names.is_empty() { Err(t("template.apply_no_region")) } else { Ok(names) }
}

/// `page` con la plantilla `template` (que está en `template_rel` y ya tiene los enlaces como se
/// escriben desde la página), con su contenido en la región `region`.
pub fn apply(template: &str, template_rel: &str, page: &str, region: &str) -> Result<Applied, String> {
    // Lo que se reparte: cuerpo, cosas del `<head>`, y si el cuerpo sustituye el ejemplo de la región.
    let mine = template_of(page).and_then(|_| regions(page, Marks::Instance).ok());
    let mut lost = Vec::new();
    let (base, content, head_text, keep) = match mine {
        Some(mine) => {
            // Las regiones (y entradas y parámetros) del mismo nombre las conserva la actualización.
            let base = update_instance(template, template_rel, page)?.html;
            let there = regions(&base, Marks::Instance)?;
            let has = |m: &Region| there.iter().any(|r| r.name == m.name && r.entry == m.entry);
            let body = layout(page)?.body;
            let (mut content, mut head) = (Vec::new(), String::new());
            for m in mine.iter().filter(|m| !has(m) && !page[m.content.clone()].trim().is_empty()) {
                let text = &page[m.content.clone()];
                if m.outer.start >= body.start {
                    content.push(text.to_string());
                } else {
                    head.push_str(text);
                    head.push('\n');
                }
            }
            let keep = mine.iter().any(|m| m.name == region && m.entry.is_none());
            (base, (!content.is_empty()).then(|| content.join(eol(template))), format!("<head>{head}</head><body></body>"), keep)
        }
        None => {
            let base = instance_from_template(template, template_rel)?;
            let page = strip_marks(page);
            let at = layout(&page)?;
            let new = layout(&base)?;
            for (tag, mine, theirs) in [("html", &at.html_attrs, &new.html_attrs), ("body", &at.body_attrs, &new.body_attrs)] {
                for (name, value) in mine.iter().filter(|a| !theirs.contains(a)) {
                    lost.push(short(&format!("<{tag} {name}=\"{value}\">")));
                }
            }
            let content = body_text(&page, &at.body)?;
            (base, Some(content), page, false)
        }
    };

    let target = body_regions(&base)?.into_iter().find(|r| r.name == region).ok_or_else(|| t!("template.apply_missing_region", name = region))?;
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    if let Some(content) = &content {
        let old = &base[target.content.clone()];
        if keep && !old.trim().is_empty() {
            edits.push((target.content.end..target.content.end, format!("{}{content}", eol(template))));
        } else {
            edits.push((target.content.clone(), content.clone()));
        }
    }

    // El `<head>`: al título de su región, y lo demás a la región que no es la del título.
    let from = layout(&head_text)?;
    let to = layout(&base)?;
    let head_regions: Vec<Region> = regions(&base, Marks::Instance)?.into_iter().filter(|r| r.entry.is_none() && r.outer.end <= to.body.start).collect();
    let inside = |i: &HeadItem, r: &Region| r.content.start <= i.range.start && i.range.end <= r.content.end;
    let editable = |i: &HeadItem| head_regions.iter().any(|r| inside(i, r));
    let title = to.head.iter().find(|i| i.tag == "title");
    let free: Vec<&Region> = head_regions.iter().filter(|r| !title.is_some_and(|i| inside(i, r))).collect();
    let room = free.iter().find(|r| r.name.eq_ignore_ascii_case("head")).or(free.last()).copied();
    let mut added: Vec<String> = Vec::new();
    for item in &from.head {
        let text = head_text[item.range.clone()].to_string();
        let clash = if item.tag == "title" { title } else { to.head.iter().find(|i| i.same(item) || (i.once().is_some() && i.once() == item.once())) };
        match clash {
            // La codificación es la del archivo: la de la plantilla ya lo dice (quien llama lo comprueba).
            Some(i) if i.same(item) || item.once().as_deref() == Some("charset") => {}
            Some(i) if editable(i) && !edits.iter().any(|(r, _)| *r == i.range) => edits.push((i.range.clone(), text)),
            Some(_) => lost.push(short(&text)),
            None if room.is_some() => added.push(text),
            None => lost.push(short(&text)),
        }
    }
    lost.extend(from.comments.iter().map(|c| short(c)));
    if let Some(room) = room.filter(|_| !added.is_empty()) {
        let sep = if base[room.content.clone()].trim().is_empty() { "" } else { eol(template) };
        edits.push((room.content.end..room.content.end, format!("{sep}{}", added.join(eol(template)))));
    }

    // De atrás hacia delante.
    edits.sort_by_key(|(r, _)| (r.start, r.end));
    let mut html = base.clone();
    for (range, text) in edits.into_iter().rev() {
        html.replace_range(range, &text);
    }

    // Lo que fija la plantilla sigue igual, las regiones son las mismas y el contenido está en la suya.
    let names = |html: &str| regions(html, Marks::Instance).map(|rs| rs.into_iter().map(|r| (r.name, r.entry)).collect::<Vec<_>>());
    let placed = regions(&html, Marks::Instance)
        .is_ok_and(|rs| rs.iter().any(|r| r.name == region && r.entry.is_none() && content.as_ref().is_none_or(|c| html[r.content.clone()].ends_with(c.as_str()))));
    if locked_text(&html) != locked_text(&base) || names(&html)? != names(&base)? || !placed {
        return Err(t("template.apply_unsafe"));
    }
    Ok(Applied { html, lost })
}

fn eol(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library;
    use crate::template::update_instance;

    const REL: &str = "/Templates/base.dwt";
    const TPL: &str = "<!DOCTYPE html>\n<html lang=\"es\">\n<head>\n<meta charset=\"utf-8\">\n\
        <!-- TemplateBeginEditable name=\"doctitle\" --><title>Sitio</title><!-- TemplateEndEditable -->\n\
        <link rel=\"stylesheet\" href=\"css/main.css\">\n<meta name=\"description\" content=\"Fija\">\n\
        <!-- TemplateBeginEditable name=\"head\" --><!-- TemplateEndEditable -->\n</head>\n<body>\n<h1>Cabecera</h1>\n\
        <!-- TemplateBeginEditable name=\"main\" --><p>Ejemplo</p><!-- TemplateEndEditable -->\n\
        <!-- TemplateBeginEditable name=\"extra\" --><p>Más</p><!-- TemplateEndEditable -->\n<footer>Pie</footer>\n</body>\n</html>\n";

    fn page(head: &str, body: &str) -> String {
        format!("<!DOCTYPE html>\n<html lang=\"es\">\n<head>\n<meta charset=\"UTF-8\">\n{head}\n</head>\n<body>{body}</body>\n</html>\n")
    }

    fn region(html: &str, name: &str) -> String {
        let r = regions(html, Marks::Instance).unwrap().into_iter().find(|r| r.name == name).unwrap();
        html[r.content].to_string()
    }

    #[test]
    fn the_body_goes_whole_into_the_chosen_region() {
        let body = "\n<h1 class=a>Uno</h1><p>a<br />&copy;</p>\n";
        let out = apply(TPL, REL, &page("<title>T</title>", body), "main").unwrap();
        assert_eq!(region(&out.html, "main"), body);
        assert_eq!(region(&out.html, "extra"), "<p>Más</p>");
        assert_eq!(template_of(&out.html).as_deref(), Some(REL));
        assert_eq!(locked_text(&out.html), locked_text(&instance_from_template(TPL, REL).unwrap()));
        assert_eq!(out.lost, Vec::<String>::new());
        assert!(apply(TPL, REL, &page("", body), "no").is_err());
    }

    #[test]
    fn title_and_head_find_their_place() {
        let head = "<title>Mi página</title>\n<link href=\"css/main.css\" rel=\"stylesheet\">\n<link rel=\"stylesheet\" href=\"css/otra.css\">\n<style>p > a { color: red }</style>\n<script src=\"js/a.js\"></script>";
        let out = apply(TPL, REL, &page(head, "x"), "main").unwrap();
        assert_eq!(region(&out.html, "doctitle"), "<title>Mi página</title>");
        assert_eq!(region(&out.html, "head"), "<link rel=\"stylesheet\" href=\"css/otra.css\">\n<style>p > a { color: red }</style>\n<script src=\"js/a.js\"></script>");
        assert_eq!(out.html.matches("main.css").count(), 1);
        assert_eq!(out.lost, Vec::<String>::new());
    }

    #[test]
    fn what_has_no_place_is_named() {
        let html = "<!DOCTYPE html>\n<html lang=\"en\"><head><!-- nota --><title>T</title><link rel=\"icon\" href=\"i.png\"><meta name=\"Description\" content=\"Mía\"></head><body class=\"x\" lang=\"es\"><p>a</p></body></html>";
        let bare = TPL.replace("<!-- TemplateBeginEditable name=\"head\" --><!-- TemplateEndEditable -->", "");
        let out = apply(&bare, REL, html, "main").unwrap();
        let has = |what: &str| out.lost.iter().filter(|l| l.contains(what)).count() == 1;
        assert!(has("lang=\"en\"") && has("class=\"x\"") && has("lang=\"es\"") && has("i.png") && has("Mía") && has("nota"), "{:?}", out.lost);
        assert_eq!(out.lost.len(), 6, "{:?}", out.lost);
        // Con región en el `<head>` solo cambia el icono: el metadato choca con el que fija la plantilla.
        let out = apply(TPL, REL, html, "main").unwrap();
        assert!(region(&out.html, "head").contains("i.png") && !out.html.contains("Mía") && out.lost.len() == 5, "{:?}", out.lost);
        // Un título fijo.
        let fixed = bare.replace("<!-- TemplateBeginEditable name=\"doctitle\" --><title>Sitio</title><!-- TemplateEndEditable -->", "<title>Sitio</title>");
        assert!(apply(&fixed, REL, &page("<title>Mío</title>", "x"), "main").unwrap().lost.iter().any(|l| l.contains("Mío")));
        assert!(apply(&fixed, REL, &page("<title>Sitio</title>", "x"), "main").unwrap().lost.is_empty());
    }

    #[test]
    fn a_sample_in_the_head_region_gives_way() {
        let tpl = TPL.replace("<meta name=\"description\" content=\"Fija\">\n", "").replace("name=\"head\" -->", "name=\"head\" --><meta name=\"description\" content=\"Ejemplo\">");
        let out = apply(&tpl, REL, &page("<meta name=\"description\" content=\"Mía\">", "x"), "main").unwrap();
        assert_eq!(region(&out.html, "head"), "<meta name=\"description\" content=\"Mía\">");
        // Dos para el mismo sitio: la segunda se nombra.
        let out = apply(&tpl, REL, &page("<title>Uno</title><title>Dos</title>", "x"), "main").unwrap();
        assert!(out.html.contains("<title>Uno</title>") && out.lost == ["<title>Dos</title>"], "{:?}", out.lost);
    }

    #[test]
    fn a_page_of_another_template_keeps_regions_by_name() {
        let old = "<!DOCTYPE html>\n<html lang=\"es\"><head>\n<!-- TemplateBeginEditable name=\"titulo\" --><title>x</title><!-- TemplateEndEditable -->\n<link rel=\"stylesheet\" href=\"viejo.css\"></head><body class=\"vieja\"><nav>Menú viejo</nav>\
            <!-- TemplateBeginEditable name=\"lateral\" --><!-- TemplateEndEditable --><!-- TemplateBeginEditable name=\"main\" --><!-- TemplateEndEditable --></body></html>";
        let mine = instance_from_template(old, "/Templates/vieja.dwt")
            .unwrap()
            .replace("<title>x</title>", "<title>Mío</title>")
            .replace("name=\"lateral\" -->", "name=\"lateral\" --><p>Lateral</p>")
            .replace("name=\"main\" -->", "name=\"main\" --><p>Principal</p>");
        let out = apply(TPL, REL, &mine, "main").unwrap();
        assert_eq!(region(&out.html, "main"), "<p>Principal</p>\n<p>Lateral</p>");
        assert_eq!(region(&out.html, "doctitle"), "<title>Mío</title>");
        assert!(!out.html.contains("Menú viejo") && !out.html.contains("viejo.css") && out.lost.is_empty(), "{:?} {}", out.lost, out.html);
        // Lo que no está en la nueva sustituye el ejemplo de otra región.
        assert_eq!(region(&apply(TPL, REL, &mine, "extra").unwrap().html, "extra"), "<p>Lateral</p>");
        // Con las marcas rotas es una página corriente: su cuerpo va entero.
        let broken = mine.replacen("<!-- InstanceEndEditable -->", "", 1);
        let out = apply(TPL, REL, &broken, "main").unwrap();
        assert!(region(&out.html, "main").contains("Menú viejo") && !region(&out.html, "main").contains("Instance"));
    }

    #[test]
    fn the_same_template_changes_nothing() {
        let mine = instance_from_template(TPL, REL).unwrap().replace("<p>Ejemplo</p>", "<p>Mío</p>");
        let out = apply(TPL, REL, &mine, "extra").unwrap();
        assert_eq!((out.html.as_str(), out.lost.len()), (mine.as_str(), 0));
        let logic = TPL.replace("<footer>", "<!-- TemplateParam name=\"p\" type=\"text\" value=\"a\" --><!-- TemplateBeginRepeat name=\"r\" --><!-- TemplateBeginEditable name=\"fila\" -->f<!-- TemplateEndEditable --><!-- TemplateEndRepeat --><footer>");
        let one = "<!-- InstanceBeginRepeatEntry --><!-- InstanceBeginEditable name=\"fila\" -->f<!-- InstanceEndEditable --><!-- InstanceEndRepeatEntry -->";
        let mine = instance_from_template(&logic, REL).unwrap().replace(one, &one.repeat(2)).replace("value=\"a\"", "value=\"b\"");
        assert_eq!(apply(&logic, REL, &mine, "main").unwrap().html, mine);
        assert_eq!(update_instance(&logic, REL, &mine).unwrap().html, mine);
        // A una sin repetibles, sus entradas van a la elegida.
        assert_eq!(region(&apply(TPL, REL, &mine, "main").unwrap().html, "main"), "<p>Ejemplo</p>\nf\nf");
    }

    #[test]
    fn odd_pages_lose_nothing() {
        let main = |html: &str| {
            let out = apply(TPL, REL, html, "main").unwrap_or_else(|e| panic!("{html}: {e}"));
            assert_eq!(regions(&out.html, Marks::Instance).unwrap().len(), 4);
            region(&out.html, "main")
        };
        assert_eq!(main("<h1>a</h1><p>b</p>").trim(), "<h1>a</h1><p>b</p>");
        assert_eq!(main("<!DOCTYPE html>\n<title>T</title>\n<h1>a</h1>").trim(), "<h1>a</h1>");
        assert_eq!(main("<!DOCTYPE html><html><head><title>T</title></head><!-- c --><p>a</p></html>").trim(), "<!-- c --><p>a</p>");
        assert_eq!(main("hola").trim(), "hola");
        assert_eq!(main("").trim(), "");
        // Lo que va detrás de `</body>` también es de la página.
        assert_eq!(main("<body><p>a</p></body><script>f()</script></html>\n<!-- fin -->").replace('\n', ""), "<p>a</p><script>f()</script><!-- fin -->");
        let script = "<script>var a = \"</body><!-- InstanceEndEditable -->\";</script><p>b</p>";
        assert!(main(&page("", script)).ends_with("<p>b</p>"));
        assert_eq!(main(&page("", "<!-- InstanceEndEditable --><p>a</p><!-- InstanceBeginEditable name=\"main\" -->")), "<p>a</p>");
        let item = "<!-- #BeginLibraryItem \"/Library/pie.lbi\" --><p>x</p><!-- #EndLibraryItem -->";
        assert_eq!(library::items(&apply(TPL, REL, &page("", item), "main").unwrap().html).len(), 1);
        // Lo que se tragaría o cerraría la plantilla no se aplica.
        for bad in ["<p>a</p><!-- sin cerrar", "<textarea>a", "<p>a</p></div>"] {
            assert!(apply(TPL, REL, &format!("<body>{bad}"), "main").is_err(), "{bad}");
        }
        assert!(apply(TPL, REL, "<html><frameset><frame src=\"a.html\"></frameset></html>", "main").is_err());
    }

    #[test]
    fn targets_skip_the_head_and_repeats() {
        assert_eq!(targets(TPL).unwrap(), ["main", "extra"]);
        let repeat = TPL.replace("<!-- TemplateBeginEditable name=\"main\" -->", "<!-- TemplateBeginRepeat name=\"r\" --><!-- TemplateBeginEditable name=\"main\" -->").replace("Ejemplo</p><!-- TemplateEndEditable -->", "Ejemplo</p><!-- TemplateEndEditable --><!-- TemplateEndRepeat -->");
        assert_eq!(targets(&repeat).unwrap(), ["extra"]);
        let hidden = TPL.replace("<!-- TemplateBeginEditable name=\"extra\" -->", "<!-- TemplateParam name=\"v\" type=\"boolean\" value=\"false\" --><!-- TemplateBeginIf cond=\"v\" --><!-- TemplateBeginEditable name=\"extra\" -->").replace("Más</p><!-- TemplateEndEditable -->", "Más</p><!-- TemplateEndEditable --><!-- TemplateEndIf -->");
        assert_eq!(targets(&hidden).unwrap(), ["main"]);
        let head_only = "<html><head><!-- TemplateBeginEditable name=\"t\" --><title>x</title><!-- TemplateEndEditable --></head><body></body></html>";
        assert!(targets(head_only).is_err() && targets("<p>x</p>").is_err());
    }
}
