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
use crate::template::{Marks, Region, instance_from_template, locked_text, page_params, regions, strip_marks, template_of, update_instance};
use crate::{Document, NodeId, t};
use std::collections::HashSet;
use std::ops::Range;

/// La página con la plantilla aplicada, y lo que se perdería, ya escrito para enseñarlo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    pub html: String,
    pub lost: Vec<String>,
    /// Lo que no se pierde pero cambia y conviene saber antes de aplicar.
    pub warnings: Vec<String>,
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
            let written = [head.iter().map(|i| i.range.end).max(), head_id.and_then(|id| index.tag_range(id)).map(|r| r.end), open, doctype];
            let written = written.into_iter().flatten().max().unwrap_or(0);
            // Sin `</head>`, el final de la cabecera es donde empieza la etiqueta siguiente: el texto que
            // haya antes ya es del cuerpo.
            let whole = |text: &str| text.to_ascii_lowercase().contains("</head") || !has_text(text);
            let start = end(head_id).filter(|&at| at > written && whole(&html[written..at])).unwrap_or(written);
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

/// ¿Hay algo en `text`, además de comentarios y espacios?
fn has_text(text: &str) -> bool {
    let mut rest = text.trim_start();
    while let Some(after) = rest.strip_prefix("<!--") {
        rest = after.find("-->").map_or("", |p| after[p + 3..].trim_start());
    }
    !rest.is_empty()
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
    let out = drop_body_tags(&strip_marks(&out)).0;
    crate::source::check_fragment(&out, crate::Dialect::Html)?;
    Ok(out)
}

/// `text` sin las etiquetas `<body …>`, y las quitadas. Dentro del contenido solo pueden ser un segundo
/// `<body>` escrito por error: el navegador no lo crea, y dejado ahí pondría sus atributos en el de la
/// plantilla.
fn drop_body_tags(text: &str) -> (String, Vec<String>) {
    let (mut out, mut dropped) = (text.to_string(), Vec::new());
    let tags = parse_spans(text).map(|s| s.tags).unwrap_or_default();
    for tag in tags.iter().rev().filter(|t| !t.scan.is_end && t.name.eq_ignore_ascii_case("body")) {
        dropped.insert(0, out[tag.scan.start..tag.scan.end].to_string());
        out.replace_range(tag.scan.start..tag.scan.end, "");
    }
    (out, dropped)
}

/// Lo primero escrito en el `<head>` que no puede ir en él (texto suelto, o una etiqueta de cuerpo): el
/// navegador acaba ahí la cabecera, y repartirla daría un error sin explicación o se lo dejaría fuera.
fn head_intruder(html: &str) -> Option<String> {
    let spans = parse_spans(html)?;
    let tags = &spans.tags;
    let head = |end: bool| tags.iter().position(|t| t.scan.is_end == end && t.name.eq_ignore_ascii_case("head"));
    let close = head(true)?;
    let open = head(false).filter(|&i| i < close).or_else(|| tags[..close].iter().position(|t| t.name.eq_ignore_ascii_case("html")));
    let mut at = open.map(|i| tags[i].scan.end);
    let mut i = open.map_or(0, |i| i + 1);
    while i <= close {
        let tag = &tags[i];
        // Sin `<head>` ni `<html>` no se sabe desde dónde mirar hasta la primera etiqueta.
        let mut gap = at.map_or("", |at| &html[at..tag.scan.start]).trim_start();
        while let Some(rest) = gap.strip_prefix("<!--").or_else(|| gap.strip_prefix("<!")) {
            let close = if gap.starts_with("<!--") { "-->" } else { ">" };
            gap = rest.find(close).map_or("", |p| rest[p + close.len()..].trim_start());
        }
        if !gap.trim_start_matches('\u{feff}').is_empty() {
            return Some(short(gap.split('<').next().filter(|t| !t.is_empty()).unwrap_or(gap)));
        }
        let name = tag.name.to_ascii_lowercase();
        let mut end = i;
        if !tag.scan.is_end {
            match name.as_str() {
                "title" | "style" | "script" | "noscript" | "noframes" | "template" => {
                    let mut depth = 0;
                    end = (i..tags.len()).find(|&j| {
                        if tags[j].name.eq_ignore_ascii_case(&name) {
                            depth += if tags[j].scan.is_end { -1 } else { 1 };
                        }
                        depth == 0
                    })?;
                }
                "head" | "html" | "meta" | "link" | "base" | "basefont" | "bgsound" => {}
                _ => return Some(short(&format!("<{}>", tag.name))),
            }
        }
        at = Some(tags[end].scan.end);
        i = end + 1;
    }
    None
}

/// El `href` del primer `<base>` que lo lleva: el que rige los enlaces relativos de la página.
pub fn base_href(html: &str) -> Option<String> {
    // Se pregunta en cada cambio y casi ninguna página lo lleva: sin él escrito no se analiza.
    if !html.as_bytes().windows(5).any(|w| w.eq_ignore_ascii_case(b"<base")) {
        return None;
    }
    let doc = Document::parse_plain(html);
    let found = doc.element_tree().into_iter().filter(|(id, _)| doc.is_tag(*id, "base"));
    found.into_iter().find_map(|(id, _)| doc.attrs(id).into_iter().find(|(n, _)| n == "href").map(|(_, v)| v.trim().to_string()))
}

/// Error si `html` anida más elementos de los que se pueden editar.
fn not_too_deep(html: &str) -> Result<(), String> {
    if Document::parse_plain(html).too_deep() { Err(t!("command.page_too_deep", max = crate::MAX_PAGE_DEPTH)) } else { Ok(()) }
}

/// Las regiones de una página que sale de una plantilla. Sin ninguna (se le quitaron las marcas) es
/// una página corriente.
fn instance_regions(page: &str) -> Option<Vec<Region>> {
    template_of(page).and_then(|_| regions(page, Marks::Instance).ok()).filter(|m| !m.is_empty())
}

/// Dónde acaba lo que es de verdad de una cabecera en `text` (lo de una región del `<head>`): en lo
/// primero que no puede ir en ella empieza el cuerpo.
fn head_end(text: &str) -> Result<usize, String> {
    const OPEN: &str = "<head>";
    let items = layout(&format!("{OPEN}{text}</head><body></body>"))?.head;
    let mut at = 0;
    loop {
        at += text[at..].len() - text[at..].trim_start().len();
        if let Some(item) = items.iter().find(|i| i.range.start == at + OPEN.len()) {
            at = (item.range.end - OPEN.len()).min(text.len());
        } else if let Some(end) = text[at..].starts_with("<!--").then(|| text[at..].find("-->")).flatten() {
            at += end + 3;
        } else {
            return Ok(at);
        }
    }
}

/// Las marcas que `strip_marks` quitaría de dentro de un `<script>` u otro elemento de solo texto: ahí
/// no son comentarios, sino parte de lo escrito.
fn marks_in_text(html: &str) -> Vec<String> {
    let Some(spans) = parse_spans(html) else { return Vec::new() };
    let mut out = Vec::new();
    for (i, tag) in spans.tags.iter().enumerate().filter(|(_, t)| !t.scan.is_end && matches!(t.name.as_str(), "script" | "style" | "textarea" | "title")) {
        let end = spans.tags[i + 1..].iter().find(|t| t.scan.is_end && t.name == tag.name).map_or(html.len(), |t| t.scan.start);
        let text = &html[tag.scan.end..end];
        if strip_marks(text) != text {
            let from = text.find("<!-- Instance").or_else(|| text.find("<!--")).unwrap_or(0);
            out.push(short(&format!("<{}> {}", tag.name, &text[from..])));
        }
    }
    out
}

/// Los elementos que no están en ninguna región, con sus antepasados escritos: lo que no puede cambiar
/// al llenarlas. Lo que el contenido se traga o mete dentro de sí sale distinto.
fn frame(html: &str) -> Option<Vec<(String, Vec<String>)>> {
    let doc = Document::parse(html);
    let index = doc.source_index(html)?;
    let regions = regions(html, Marks::Instance).ok()?;
    let within = |at: usize| regions.iter().any(|r| r.content.contains(&at));
    let tree = doc.element_tree();
    let parent: std::collections::HashMap<_, _> = tree.iter().copied().collect();
    let mut out = Vec::new();
    for (id, _) in &tree {
        if index.outer_range(*id).is_none_or(|r| within(r.start)) {
            continue;
        }
        let mut path = Vec::new();
        let mut up = parent.get(id).copied().flatten();
        while let Some(id) = up {
            let tag = doc.tag(id).unwrap_or_default();
            match index.outer_range(id) {
                Some(r) => path.push(format!("{tag}{}", if within(r.start) { "*" } else { "" })),
                // Los que el HTML pone solo; otro sin escribir es la copia de uno sin cerrar (`<b>`).
                None if matches!(tag.as_str(), "html" | "head" | "body" | "tbody" | "tr" | "colgroup") => {}
                None => path.push(tag + "*"),
            }
            up = parent.get(&id).copied().flatten();
        }
        out.push((doc.tag(*id).unwrap_or_default(), path));
    }
    Some(out)
}

/// ¿Sigue lo de la plantilla en su sitio con las regiones llenas como con ellas vacías?
fn keeps_frame(html: &str) -> bool {
    let Ok(regions) = regions(html, Marks::Instance) else { return false };
    let mut empty = html.to_string();
    for r in regions.iter().rev() {
        empty.replace_range(r.content.clone(), "");
    }
    frame(html).is_some_and(|f| Some(f) == frame(&empty))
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

/// Las regiones de la plantilla que pueden recibir el contenido de `page` (`None`: una sin plantilla),
/// en orden. Si sale de una, sus parámetros deciden qué regiones opcionales quedan. Error (ya traducido)
/// si la plantilla no vale o no tiene ninguna.
pub fn targets(template: &str, page: Option<&str>) -> Result<Vec<String>, String> {
    let page = match page.filter(|p| instance_regions(p).is_some()) {
        Some(page) => update_instance(template, "/x.dwt", page)?.html,
        None => instance_from_template(template, "/x.dwt")?,
    };
    let names: Vec<String> = body_regions(&page)?.into_iter().map(|r| r.name).collect();
    if names.is_empty() { Err(t("template.apply_no_region")) } else { Ok(names) }
}

/// `page` con la plantilla `template` (que está en `template_rel` y ya tiene los enlaces como se
/// escriben desde la página), con su contenido en la región `region`.
pub fn apply(template: &str, template_rel: &str, page: &str, region: &str) -> Result<Applied, String> {
    // Lo que se reparte: cuerpo, cosas del `<head>`, y si el cuerpo sustituye el ejemplo de la región.
    not_too_deep(page)?;
    let mine = instance_regions(page);
    let (mut lost, mut strays) = (Vec::new(), Vec::new());
    let original = page;
    let params = page_params(page);
    // Las regiones que conservan lo de la página: no son el ejemplo de la plantilla.
    let mut filled: Vec<String> = Vec::new();
    let (base, content, head_text, keep) = match mine {
        Some(mine) => {
            // Las regiones (y entradas y parámetros) del mismo nombre las conserva la actualización.
            let (page, mine) = by_side(template, template_rel, page, mine)?;
            let page = page.as_str();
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
                    let end = head_end(text)?;
                    head.push_str(&text[..end]);
                    head.push('\n');
                    if !text[end..].trim().is_empty() {
                        content.push(text[end..].to_string());
                    }
                }
            }
            filled.extend(mine.iter().filter(|m| m.entry.is_none() && has(m)).map(|m| m.name.clone()));
            for text in &mut content {
                let (clean, dropped) = drop_body_tags(text);
                *text = clean;
                strays.extend(dropped);
            }
            for text in &content {
                crate::source::check_fragment(text, crate::Dialect::Html)?;
            }
            let keep = mine.iter().any(|m| m.name == region && m.entry.is_none());
            (base, (!content.is_empty()).then(|| content.join(eol(template))), format!("<head>{head}</head><body></body>"), keep)
        }
        None => {
            let base = instance_from_template(template, template_rel)?;
            lost.extend(marks_in_text(page));
            let page = strip_marks(page);
            if let Some(text) = head_intruder(&page) {
                return Err(t!("template.apply_head_text", text = text));
            }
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

    // Los `<body>` de más que se han quitado: sus atributos se pierden si la plantilla no los tiene.
    if !strays.is_empty() {
        let kept = layout(&base)?.body_attrs;
        for tag in strays {
            let doc = Document::parse_plain(&tag);
            let attrs = doc.find_tag("body").map(|id| doc.attrs(id)).unwrap_or_default();
            if attrs.iter().any(|a| !kept.contains(a)) {
                lost.push(short(&tag));
            }
        }
    }

    let theirs = page_params(&base);
    for (name, kind, value) in &params {
        if !theirs.iter().any(|(n, k, v)| n == name && k.eq_ignore_ascii_case(kind) && v == value) {
            lost.push(short(&format!("InstanceParam {name}=\"{value}\"")));
        }
    }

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
    let sample = |i: &HeadItem| head_regions.iter().any(|r| inside(i, r) && !filled.contains(&r.name));
    let title = to.head.iter().find(|i| i.tag == "title");
    // Ni la del título ni una que esté dentro de un `<style>` o de otro elemento.
    let within = |r: &Region| to.head.iter().any(|i| i.range.start < r.outer.start && r.outer.end < i.range.end);
    let free: Vec<&Region> = head_regions.iter().filter(|r| !title.is_some_and(|i| inside(i, r)) && !within(r)).collect();
    let room = free.iter().find(|r| r.name.eq_ignore_ascii_case("head")).or(free.last()).copied();
    let mut added: Vec<String> = Vec::new();
    for item in &from.head {
        let text = head_text[item.range.clone()].to_string();
        let clash = if item.tag == "title" { title } else { to.head.iter().find(|i| i.same(item) || (i.once().is_some() && i.once() == item.once())) };
        match clash {
            // La codificación es la del archivo: la de la plantilla ya lo dice (quien llama lo comprueba).
            Some(i) if i.same(item) || item.once().as_deref() == Some("charset") => {}
            Some(i) if sample(i) && !edits.iter().any(|(r, _)| *r == i.range) => edits.push((i.range.clone(), text)),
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
    not_too_deep(&html)?;
    let names = |html: &str| regions(html, Marks::Instance).map(|rs| rs.into_iter().map(|r| (r.name, r.entry)).collect::<Vec<_>>());
    let placed = regions(&html, Marks::Instance)
        .is_ok_and(|rs| rs.iter().any(|r| r.name == region && r.entry.is_none() && content.as_ref().is_none_or(|c| html[r.content.clone()].ends_with(c.as_str()))));
    if locked_text(&html) != locked_text(&base) || names(&html)? != names(&base)? || !placed || !keeps_frame(&html) {
        return Err(t("template.apply_unsafe"));
    }
    // Un `<base>` distinto cambia adónde apuntan los enlaces relativos: los de la página y los de la
    // plantilla.
    let now = base_href(&html);
    let shown = |href: &Option<String>| href.clone().unwrap_or_else(|| "—".into());
    let mut warnings = Vec::new();
    for (key, before) in [("template.apply_base_page", base_href(original)), ("template.apply_base_template", base_href(&base))] {
        if before != now {
            warnings.push(t!(key, old = shown(&before), new = shown(&now)));
        }
    }
    Ok(Applied { html, lost, warnings })
}

/// `page` y sus regiones, con otro nombre las que se llaman como una de la plantilla que está en el otro
/// lado (cabecera o cuerpo): no son la misma, y lo suyo se reparte como lo que no tiene región.
fn by_side(template: &str, template_rel: &str, page: &str, mine: Vec<Region>) -> Result<(String, Vec<Region>), String> {
    let base = update_instance(template, template_rel, page)?.html;
    let (here, there) = (layout(page)?.body.start, layout(&base)?.body.start);
    let theirs = regions(&base, Marks::Instance)?;
    let mut out = page.to_string();
    for m in mine.iter().rev() {
        let in_body = m.outer.start >= here;
        if theirs.iter().any(|r| r.name == m.name && r.entry == m.entry && (r.outer.start >= there) != in_body) {
            let mark = page[m.outer.start..m.content.start].replacen(&m.name, &format!("{}\u{1}", m.name), 1);
            out.replace_range(m.outer.start..m.content.start, &mark);
        }
    }
    let mine = regions(&out, Marks::Instance)?;
    Ok((out, mine))
}

/// Lo que se escribió en `page` fuera de sus regiones, y que otra plantilla sustituye: lo que no está
/// en `old`, su plantilla de ahora (con los enlaces como desde la página). Sin ella no se puede saber,
/// y se dice. `None` si no hay nada o si la página se reparte entera.
pub fn outside_text(old: Option<&str>, page: &str) -> Option<String> {
    let from = template_of(page)?;
    let mine = regions(page, Marks::Instance).ok().filter(|m| !m.is_empty())?;
    let Some(fresh) = old.and_then(|old| update_instance(old, &from, page).ok()) else {
        return Some(t!("template.apply_outside_unknown", file = from));
    };
    // El texto de fuera, partido por etiquetas.
    let pieces = |html: &str, regions: &[Region]| -> Vec<String> {
        let mut out = Vec::new();
        let mut at = 0;
        for end in regions.iter().map(|r| r.outer.start).chain([html.len()]) {
            let mut text = &html[at..end];
            while !text.is_empty() {
                let cut = text.char_indices().skip(1).find(|(_, c)| *c == '<').map_or(text.len(), |(p, _)| p);
                out.push(text[..cut].split_whitespace().collect::<Vec<_>>().join(" "));
                text = &text[cut..];
            }
            at = regions.iter().find(|r| r.outer.start == end).map_or(end, |r| r.outer.end);
        }
        out
    };
    let known: HashSet<String> = pieces(&fresh.html, &regions(&fresh.html, Marks::Instance).ok()?).into_iter().collect();
    let new: Vec<String> = pieces(page, &mine).into_iter().filter(|p| !p.is_empty() && !p.starts_with("<!-- Instance") && !known.contains(p)).collect();
    (!new.is_empty()).then(|| t!("template.apply_outside", text = new.iter().map(|p| short(p)).collect::<Vec<_>>().join(" ")))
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
        let script = "<script>var a = \"</body>\";</script><p>b</p>";
        assert_eq!(main(&page("", script)), script);
        assert_eq!(main(&page("", "<!-- InstanceEndEditable --><p>a</p><!-- InstanceBeginEditable name=\"main\" -->")), "<p>a</p>");
        let item = "<!-- #BeginLibraryItem \"/Library/pie.lbi\" --><p>x</p><!-- #EndLibraryItem -->";
        assert_eq!(library::items(&apply(TPL, REL, &page("", item), "main").unwrap().html).len(), 1);
        // Lo que se tragaría o cerraría la plantilla no se aplica.
        for bad in ["<p>a</p><!-- sin cerrar", "<textarea>a", "<p>a</p></div>"] {
            assert!(apply(TPL, REL, &format!("<body>{bad}"), "main").is_err(), "{bad}");
        }
        assert!(apply(TPL, REL, "<html><frameset><frame src=\"a.html\"></frameset></html>", "main").is_err());
    }

    /// Una página que sale de otra plantilla, con esta cabecera y este cuerpo.
    fn from_other(head: &str, body: &str) -> String {
        format!("<html><!-- InstanceBegin template=\"/Templates/v.dwt\" --><head>{head}</head><body>{body}</body><!-- InstanceEnd --></html>")
    }

    fn editable(name: &str, content: &str) -> String {
        format!("<!-- InstanceBeginEditable name=\"{name}\" -->{content}<!-- InstanceEndEditable -->")
    }

    #[test]
    fn an_instance_without_regions_is_an_ordinary_page() {
        let out = apply(TPL, REL, &from_other("<title>T</title>", "<p>Todo lo mío</p>"), "main").unwrap();
        assert_eq!(region(&out.html, "main"), "<p>Todo lo mío</p>");
        assert_eq!(region(&out.html, "doctitle"), "<title>T</title>");
    }

    #[test]
    fn what_was_written_outside_the_regions_is_named() {
        let old = "<html><head><title>v</title></head><body><nav>Viejo</nav><!-- TemplateBeginEditable name=\"main\" -->x<!-- TemplateEndEditable --></body></html>";
        let clean = instance_from_template(old, "/Templates/v.dwt").unwrap().replace("-->x<", "--><p>mío</p><");
        assert_eq!(outside_text(Some(old), &clean), None);
        let mine = clean.replace("</nav>", "</nav>\n<p>Sin marcas</p>").replace("</html>", "</html><script>f()</script>");
        let said = outside_text(Some(old), &mine).unwrap();
        assert!(said.contains("Sin marcas") && said.contains("f()") && !said.contains("Viejo") && !said.contains("mío"), "{said}");
        // Sin la plantilla no se puede saber: se dice.
        assert!(outside_text(None, &clean).unwrap().contains("/Templates/v.dwt"));
        // Una corriente, o sin regiones, va entera.
        assert_eq!(outside_text(None, "<p>x</p>"), None);
        assert_eq!(outside_text(None, &from_other("", "<p>x</p>")), None);
    }

    #[test]
    fn body_content_in_a_head_region_goes_to_the_chosen_one() {
        let mine = from_other(&editable("cab", "<title>Mío</title><div>EN HEAD</div>txt<style>a{}</style>"), &editable("main", "<p>a</p>"));
        let out = apply(TPL, REL, &mine, "main").unwrap();
        assert_eq!(region(&out.html, "main"), "<p>a</p>\n<div>EN HEAD</div>txt<style>a{}</style>");
        assert_eq!(region(&out.html, "doctitle"), "<title>Mío</title>");
        assert!(out.lost.is_empty(), "{:?}", out.lost);
    }

    #[test]
    fn what_the_page_keeps_is_not_replaced() {
        let tpl = TPL.replace("<meta name=\"description\" content=\"Fija\">\n", "");
        let meta = |text: &str| format!("<meta name=\"description\" content=\"{text}\">");
        let mine = from_other(&(editable("head", &meta("BUENA")) + &editable("seo", &meta("OTRA"))), &editable("main", "a"));
        let out = apply(&tpl, REL, &mine, "main").unwrap();
        assert_eq!(region(&out.html, "head"), meta("BUENA"));
        assert_eq!(out.lost, [meta("OTRA")]);
    }

    #[test]
    fn regions_match_by_name_only_on_their_side() {
        let out = apply(TPL, REL, &from_other("", &editable("head", "<p>CUERPO</p>")), "main").unwrap();
        assert_eq!((region(&out.html, "head").as_str(), region(&out.html, "main").as_str()), ("", "<p>CUERPO</p>"));
        let out = apply(TPL, REL, &from_other(&editable("extra", "<title>Mío</title><link href=\"i.css\">"), &editable("main", "a")), "main").unwrap();
        assert_eq!((region(&out.html, "extra").as_str(), region(&out.html, "doctitle").as_str()), ("<p>Más</p>", "<title>Mío</title>"));
        assert!(region(&out.html, "head").contains("i.css") && out.lost.is_empty(), "{:?}", out.lost);
    }

    #[test]
    fn content_that_would_take_in_the_template_is_refused() {
        for bad in ["<div><p>a</p>", "<table><tr><td>a", "<select><option>a", "<noscript><p>a", "<template><p>a", "<b>a"] {
            assert!(apply(TPL, REL, &format!("<body>{bad}"), "main").is_err(), "{bad}");
            assert!(apply(TPL, REL, &from_other("", &editable("main", bad)), "extra").is_err(), "{bad}, conservada");
        }
        for bad in ["<title>T", "<style>a{}"] {
            assert!(apply(TPL, REL, &format!("<html><head>{bad}"), "main").is_err(), "{bad}");
        }
        // Lo que el HTML deja sin cerrar no molesta.
        for good in ["<p>a", "<ul><li>a</ul>", "<table><tr><td>a</table>", "<br>", "<noscript><img src=\"a\"></noscript>"] {
            assert_eq!(apply(TPL, REL, &format!("<body>{good}"), "main").map(|o| region(&o.html, "main")), Ok(good.to_string()));
        }
    }

    #[test]
    fn a_mark_inside_a_script_is_named() {
        let out = apply(TPL, REL, &page("", "<script>var s='<!-- InstanceEndEditable -->';</script>"), "main").unwrap();
        assert!(out.lost.len() == 1 && out.lost[0].contains("<script>") && out.lost[0].contains("InstanceEndEditable"), "{:?}", out.lost);
        assert!(apply(TPL, REL, &page("", "<!-- InstanceEndEditable --><p>a</p>"), "main").unwrap().lost.is_empty());
    }

    #[test]
    fn a_region_inside_a_head_element_takes_nothing() {
        let free = "<!-- TemplateBeginEditable name=\"head\" --><!-- TemplateEndEditable -->";
        let css = TPL.replace(free, "<style><!-- TemplateBeginEditable name=\"css\" -->a{}<!-- TemplateEndEditable --></style>");
        let title = TPL.replace(free, "").replace("<!-- TemplateBeginEditable name=\"doctitle\" --><title>Sitio</title>", "<title><!-- TemplateBeginEditable name=\"doctitle\" -->Sitio").replace("<!-- TemplateEndEditable -->\n<link", "<!-- TemplateEndEditable --></title>\n<link");
        for tpl in [css, title] {
            let out = apply(&tpl, REL, &page("<link href=\"o.css\">", "x"), "main").unwrap();
            assert!(!out.html.contains("o.css") && out.lost == ["<link href=\"o.css\">"], "{:?}", out.lost);
        }
    }

    #[test]
    fn parameters_without_a_place_are_named() {
        let mine = from_other("<!-- InstanceParam name=\"autor\" type=\"text\" value=\"ANA\" -->", &editable("main", "a"));
        let out = apply(TPL, REL, &mine, "main").unwrap();
        assert!(out.lost.len() == 1 && out.lost[0].contains("autor") && out.lost[0].contains("ANA"), "{:?}", out.lost);
        let same = TPL.replace("</head>", "<!-- TemplateParam name=\"autor\" type=\"text\" value=\"x\" --></head>");
        assert!(apply(&same, REL, &mine, "main").unwrap().lost.is_empty());
    }

    #[test]
    fn targets_skip_the_head_and_repeats() {
        assert_eq!(targets(TPL, None).unwrap(), ["main", "extra"]);
        let repeat = TPL.replace("<!-- TemplateBeginEditable name=\"main\" -->", "<!-- TemplateBeginRepeat name=\"r\" --><!-- TemplateBeginEditable name=\"main\" -->").replace("Ejemplo</p><!-- TemplateEndEditable -->", "Ejemplo</p><!-- TemplateEndEditable --><!-- TemplateEndRepeat -->");
        assert_eq!(targets(&repeat, None).unwrap(), ["extra"]);
        let hidden = TPL.replace("<!-- TemplateBeginEditable name=\"extra\" -->", "<!-- TemplateParam name=\"v\" type=\"boolean\" value=\"false\" --><!-- TemplateBeginIf cond=\"v\" --><!-- TemplateBeginEditable name=\"extra\" -->").replace("Más</p><!-- TemplateEndEditable -->", "Más</p><!-- TemplateEndEditable --><!-- TemplateEndIf -->");
        assert_eq!(targets(&hidden, None).unwrap(), ["main"]);
        let head_only = "<html><head><!-- TemplateBeginEditable name=\"t\" --><title>x</title><!-- TemplateEndEditable --></head><body></body></html>";
        assert!(targets(head_only, None).is_err() && targets("<p>x</p>", None).is_err());
    }

    #[test]
    fn a_second_body_tag_does_not_stay_in_the_content() {
        let main = |html: &str| {
            let out = apply(TPL, REL, html, "main").unwrap();
            (region(&out.html, "main"), out.lost)
        };
        let (got, lost) = main(&page("", "<p>a</p><body class=\"x\"><p>b</p>"));
        assert_eq!((got.as_str(), lost), ("<p>a</p><p>b</p>", vec!["<body class=\"x\">".to_string()]));
        // Sin el primero escrito, y escrito dentro de un `<script>`, que no es una etiqueta.
        assert_eq!(main("<p>a</p><BODY><p>b</p>").0, "<p>a</p><p>b</p>");
        assert_eq!(main(&page("", "<script>var s='<body>';</script>")).0, "<script>var s='<body>';</script>");
        // En lo que se mueve de una página de otra plantilla también, y sus atributos se nombran.
        let out = apply(TPL, REL, &from_other("", &editable("otra", "<p>a</p><body id=\"y\">")), "main").unwrap();
        assert_eq!(region(&out.html, "main"), "<p>a</p>");
        assert_eq!(out.lost, ["<body id=\"y\">"]);
    }

    #[test]
    fn a_base_that_moves_links_is_warned() {
        let based = TPL.replace("<meta charset=\"utf-8\">", "<meta charset=\"utf-8\">\n<base href=\"/t/\">");
        let warn = |tpl: &str, html: &str| apply(tpl, REL, html, "main").unwrap().warnings;
        let base = |href: &str| format!("<base href=\"{href}\">");
        assert_eq!(warn(TPL, &page("", "a")), Vec::<String>::new());
        assert_eq!(warn(&based, &page(&base("/t/"), "a")), Vec::<String>::new());
        // El de la plantilla mueve los de la página.
        let got = warn(&based, &page("", "a"));
        assert!(got == [t!("template.apply_base_page", old = "—", new = "/t/")], "{got:?}");
        // El de la página, que pasa a la región del `<head>`, los de la plantilla.
        let got = warn(TPL, &page(&base("/p/"), "a"));
        assert!(got == [t!("template.apply_base_template", old = "—", new = "/p/")], "{got:?}");
        // El de la página no entra: sus enlaces pasan a regirse por el de la plantilla.
        let got = warn(&based, &page(&base("/p/"), "a"));
        assert!(got == [t!("template.apply_base_page", old = "/p/", new = "/t/")], "{got:?}");
        // Sin `href` no mueve nada.
        assert_eq!(warn(TPL, &page("<base target=\"_blank\">", "a")), Vec::<String>::new());
    }

    #[test]
    fn loose_text_in_the_head_says_what_to_fix() {
        for (head, what) in [("<title>T</title>suelto<link href=\"a.css\">", "suelto"), ("suelto", "suelto"), ("<!-- c -->\n<div>x</div>", "<div>"), ("<style>a{}</style> a &amp; b ", "a &amp; b")] {
            let html = format!("<html><head>{head}</head><body><p>a</p></body></html>");
            assert_eq!(apply(TPL, REL, &html, "main"), Err(t!("template.apply_head_text", text = what)), "{head}");
        }
        let good = "<!-- c --><title>a</title><style>b</style><script>c</script><noscript><link href=\"d\"></noscript><template><div>e</div></template><meta name=\"f\"><base href=\"/\">";
        assert!(apply(TPL, REL, &format!("<html><head>{good}</head><body></body></html>"), "main").is_ok());
    }

    #[test]
    fn text_after_an_unclosed_head_is_content() {
        for (html, want) in [
            ("<html><head><title>T</title>suelto<link href=\"a.css\"><body><p>a</p></body></html>", "suelto<link href=\"a.css\"><p>a</p>"),
            ("<html><head>suelto<p>a</p></html>", "suelto<p>a</p>"),
            ("<title>T</title>suelto<p>a</p>", "suelto<p>a</p>"),
            ("<html><head><title>T</title></head>suelto<body><p>a</p></body></html>", "suelto<p>a</p>"),
            ("<html><head><title>T</title><body><p>a</p></body></html>", "<p>a</p>"),
            // Un cierre de más u otra cosa que el navegador se salta, antes de `</head>`: no es contenido.
            ("<html><head><title>T</title></meta></head><p>a</p></html>", "<p>a</p>"),
            ("<html><head><meta charset=\"utf-8\"></meta></HEAD><p>a</p></html>", "<p>a</p>"),
            ("<html><head><title>T</title><! x></head><p>a</p></html>", "<p>a</p>"),
        ] {
            let out = apply(TPL, REL, html, "main").unwrap_or_else(|e| panic!("{html}: {e}"));
            assert_eq!(region(&out.html, "main"), want, "{html}");
        }
    }

    #[test]
    fn offered_regions_follow_the_page_parameters() {
        let tpl = TPL.replace("</head>", "<!-- TemplateParam name=\"v\" type=\"boolean\" value=\"true\" --></head>").replace("<!-- TemplateBeginEditable name=\"extra\" -->", "<!-- TemplateBeginIf cond=\"v\" --><!-- TemplateBeginEditable name=\"extra\" -->").replace("Más</p><!-- TemplateEndEditable -->", "Más</p><!-- TemplateEndEditable --><!-- TemplateEndIf -->");
        let mine = instance_from_template(&tpl, REL).unwrap().replace("value=\"true\"", "value=\"false\"");
        let mine = update_instance(&tpl, REL, &mine).unwrap().html;
        assert_eq!(targets(&tpl, None).unwrap(), ["main", "extra"]);
        assert_eq!(targets(&tpl, Some(&mine)).unwrap(), ["main"]);
        for name in targets(&tpl, Some(&mine)).unwrap() {
            assert!(apply(&tpl, REL, &mine, &name).is_ok(), "{name}");
        }
    }

    #[test]
    fn too_many_nested_levels_are_refused() {
        let nest = |n: usize| "<div>".repeat(n) + &"</div>".repeat(n);
        let too_deep = Err(t!("command.page_too_deep", max = crate::MAX_PAGE_DEPTH));
        assert_eq!(apply(TPL, REL, &page("", &nest(crate::MAX_PAGE_DEPTH)), "main"), too_deep);
        // La página cabe, pero dentro de la plantilla no.
        let wrapped = TPL.replace("<!-- TemplateBeginEditable name=\"main\" -->", &("<div>".repeat(5) + "<!-- TemplateBeginEditable name=\"main\" -->")).replace("Ejemplo</p><!-- TemplateEndEditable -->", &("Ejemplo</p><!-- TemplateEndEditable -->".to_string() + &"</div>".repeat(5)));
        let fits = page("", &nest(crate::MAX_PAGE_DEPTH - 3));
        assert!(!Document::parse(&fits).too_deep());
        assert_eq!(apply(&wrapped, REL, &fits, "main"), too_deep);
    }
}
