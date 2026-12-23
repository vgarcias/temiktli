//! Filtros de «Buscar en el sitio»: dónde, dentro del texto de una página, puede caer una
//! coincidencia según su etiqueta, y los cambios de un atributo en las etiquetas que cumplen.
//! Nada se reserializa: cada cambio es un trozo del texto y lo demás queda byte a byte.

use crate::dom::{Document, is_void, valid_attr_name};
use crate::server::{self, Dialect, PieceKind};
use crate::spanparse::scan_tag;
use crate::template::{self, Marks};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ops::Range;

/// Lo que el menú Buscar pide además del texto. `id` vuelve con la respuesta: una de unos filtros
/// que ya cambiaron se descarta.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub struct SearchFilter {
    #[serde(default)]
    pub id: u32,
    /// "all", "pages", "styles", "scripts" o "ext".
    #[serde(default)]
    pub types: String,
    /// Con `types = "ext"`, las extensiones escritas («css, .js»).
    #[serde(default)]
    pub exts: String,
    /// Solo en páginas: por etiqueta.
    #[serde(default)]
    pub tag: Option<TagFilter>,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// El texto se busca dentro de las etiquetas que cumplen.
    Inside,
    /// Se busca la etiqueta misma.
    Tag,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Cond {
    Any,
    With,
    Without,
    Value,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct TagFilter {
    pub mode: Mode,
    /// Vacía: cualquiera.
    #[serde(default)]
    pub tag: String,
    pub cond: Cond,
    #[serde(default)]
    pub attr: String,
    #[serde(default)]
    pub value: String,
    /// Con `Mode::Tag`: qué hacerle a la etiqueta.
    #[serde(default)]
    pub op: Option<AttrOp>,
}

/// Poner o cambiar (`remove = false`) o quitar un atributo.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct AttrOp {
    #[serde(default)]
    pub remove: bool,
    pub name: String,
    #[serde(default)]
    pub value: String,
}

/// Cómo se lee un archivo para apartar lo que no se toca.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Html,
    /// `.aspx`, `.ascx`, `.master`.
    Server,
    Php,
    /// Hojas, scripts y demás texto: no hay etiquetas ni zonas que apartar.
    Other,
}

impl Kind {
    pub fn of_path(path: &str) -> Kind {
        if Dialect::of_path(path) == Dialect::Server {
            return Kind::Server;
        }
        let ext = path.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        match ext.as_str() {
            "html" | "htm" | "dwt" | "lbi" => Kind::Html,
            "php" => Kind::Php,
            _ => Kind::Other,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub range: Range<usize>,
    pub with: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct TagSearch {
    /// `Mode::Inside`: dónde puede caer una coincidencia.
    pub scopes: Vec<Range<usize>>,
    /// `Mode::Tag`: las etiquetas de inicio que cumplen.
    pub hits: Vec<Range<usize>>,
    /// Sus cambios, en orden y sin solaparse.
    pub edits: Vec<Edit>,
    /// Etiquetas que cumplen y no se tocan: por código de servidor o por estar en zona bloqueada.
    pub server: usize,
    pub locked: usize,
}

/// Dónde acaba el bloque `<?…?>` o `<%…%>` que empieza en `at`. En PHP, un `?>` dentro de una
/// cadena o de un comentario `/* */` no lo cierra. `None`: no es un bloque.
fn block_end(src: &str, at: usize) -> Option<usize> {
    let b = src.as_bytes();
    if b[at..].starts_with(b"<%") {
        let close = if b[at..].starts_with(b"<%--") { "--%>" } else { "%>" };
        return src[at + 2..].find(close).map(|i| at + 2 + i + close.len());
    }
    if !b[at..].starts_with(b"<?") {
        return None;
    }
    // `<?php` y `<?=` sin cerrar llegan hasta el final; otro `<?` suelto es texto.
    let php = b[at + 2..].starts_with(b"=") || b.get(at + 2..at + 5).is_some_and(|w| w.eq_ignore_ascii_case(b"php"));
    let mut i = at + 2;
    while i < b.len() {
        match b[i] {
            b'?' if b.get(i + 1) == Some(&b'>') => return Some(i + 2),
            q @ (b'"' | b'\'') if php => {
                i += 1;
                while i < b.len() && b[i] != q {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'/' if php && b.get(i + 1) == Some(&b'*') => {
                i = src.get(i + 2..).and_then(|r| r.find("*/")).map_or(b.len(), |n| i + 2 + n + 1);
            }
            // Un comentario de línea acaba en el salto o en `?>`.
            b'#' | b'/' if php && (b[i] == b'#' || b.get(i + 1) == Some(&b'/')) => {
                while i < b.len() && b[i] != b'\n' && !b[i..].starts_with(b"?>") {
                    i += 1;
                }
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    php.then_some(b.len())
}

/// Los bloques de servidor de una página, en orden.
fn server_blocks(src: &str, kind: Kind) -> Vec<Range<usize>> {
    match kind {
        Kind::Other => Vec::new(),
        Kind::Server => match server::cover(src) {
            Some(c) => {
                let scripts = server_scripts(&c.text);
                let pieces = c.pieces.into_iter().filter(|p| !matches!(p.kind, PieceKind::Tag { .. }));
                pieces.map(|p| p.range).chain(scripts).collect()
            }
            // No se entiende: entera.
            None => std::iter::once(0..src.len()).collect(),
        },
        Kind::Html | Kind::Php => {
            let mut out = Vec::new();
            let mut at = 0;
            while let Some(i) = src[at..].find('<') {
                at += i;
                match block_end(src, at) {
                    Some(end) => {
                        out.push(at..end);
                        at = end;
                    }
                    None => at += 1,
                }
            }
            out
        }
    }
}

/// Los `<script runat="server">` de una página de servidor, enteros: también son código.
fn server_scripts(src: &str) -> Vec<Range<usize>> {
    let lower = src.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = lower[at..].find("<script") {
        let start = at + i;
        let Some(tag) = scan_tag(src.as_bytes(), start) else {
            at = start + 1;
            continue;
        };
        at = tag.end;
        let server = tag.attrs.iter().any(|(n, r)| n == "runat" && lower[r.clone()].contains("server"));
        if server && !tag.self_closing {
            at = lower[tag.end..].find("</script").map_or(src.len(), |n| tag.end + n);
            out.push(start..at);
        }
    }
    out
}

/// El texto con los bloques tapados, del mismo largo: en espacios, o en `x` si es el valor sin
/// comillas de un atributo (que no se trague lo que sigue).
fn masked(src: &str, blocks: &[Range<usize>]) -> String {
    let mut out = String::with_capacity(src.len());
    let mut at = 0;
    for r in blocks {
        out.push_str(&src[at..r.start]);
        let value = src[..r.start].trim_end().ends_with('=');
        out.extend(src[r.clone()].bytes().map(|c| match c {
            _ if value => 'x',
            b'\n' => '\n',
            b'\r' => '\r',
            _ => ' ',
        }));
        at = r.end;
    }
    out.push_str(&src[at..]);
    out
}

/// El analizador aparta el contenido de `<template>` del árbol: con otro nombre del mismo largo,
/// sus etiquetas se encuentran como las demás.
const TEMPLATE_AS: &str = "x-templa";

fn open_templates(text: &mut String) {
    let lower = text.to_ascii_lowercase();
    for open in ["<template", "</template"] {
        for (i, _) in lower.match_indices(open) {
            let at = i + open.len();
            if !lower.as_bytes().get(at).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'-') {
                text.replace_range(at - TEMPLATE_AS.len()..at, TEMPLATE_AS);
            }
        }
    }
}

/// Lo que fija la plantilla de la página y el contenido de sus elementos de biblioteca.
fn locked_zones(src: &str, kind: Kind) -> Vec<Range<usize>> {
    if kind != Kind::Html {
        return Vec::new();
    }
    let mut out: Vec<Range<usize>> = crate::library::items(src).into_iter().map(|i| i.content).collect();
    if template::locked_text(src).is_some()
        && let Ok(regions) = template::regions(src, Marks::Instance)
    {
        let mut free: Vec<Range<usize>> = regions.into_iter().map(|r| r.content).collect();
        free.sort_by_key(|r| r.start);
        out.extend(complement(&free, src.len()));
    }
    out
}

/// Ordenados y sin solaparse.
fn merge(mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    ranges.sort_by_key(|r| r.start);
    let mut out: Vec<Range<usize>> = Vec::with_capacity(ranges.len());
    for r in ranges {
        match out.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => out.push(r),
        }
    }
    out
}

/// Lo que queda de `0..len` quitando `ranges` (ordenados).
fn complement(ranges: &[Range<usize>], len: usize) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut at = 0;
    for r in ranges {
        if r.start > at {
            out.push(at..r.start);
        }
        at = at.max(r.end);
    }
    if at < len {
        out.push(at..len);
    }
    out
}

/// ¿Toca `r` alguno de `ranges` (ordenados y sin solaparse)?
fn touches(ranges: &[Range<usize>], r: &Range<usize>) -> bool {
    let i = ranges.partition_point(|x| x.end <= r.start);
    ranges.get(i).is_some_and(|x| x.start < r.end)
}

/// Dónde puede caer una coincidencia de texto: fuera de los bloques de servidor y de las zonas
/// bloqueadas.
pub fn allowed(src: &str, kind: Kind) -> Vec<Range<usize>> {
    let mut out = server_blocks(src, kind);
    out.extend(locked_zones(src, kind));
    complement(&merge(out), src.len())
}

/// El valor escrito en `a="v"`, `a='v'` o `a=v`: su rango dentro de `raw` y su comilla.
fn value_span(raw: &str) -> Option<(Range<usize>, Option<u8>)> {
    let b = raw.as_bytes();
    // El primer carácter es siempre del nombre, aunque sea `=`.
    let eq = b.iter().skip(1).position(|&c| c == b'=')? + 1;
    let start = eq + 1 + raw[eq + 1..].len() - raw[eq + 1..].trim_start().len();
    Some(match b.get(start) {
        Some(&q @ (b'"' | b'\'')) => (start + 1..raw.len() - 1, Some(q)),
        _ => (start..raw.len(), None),
    })
}

fn escaped(v: &str, quote: u8) -> String {
    let v = v.replace('&', "&amp;").replace('<', "&lt;");
    if quote == b'\'' { v.replace('\'', "&#39;") } else { v.replace('"', "&quot;") }
}

/// Un valor nuevo donde no había comillas.
fn quoted(v: &str) -> String {
    format!("\"{}\"", escaped(v, b'"'))
}

/// Los cambios de `op` en la etiqueta de inicio `tag` de `src`. `None` si lleva código de
/// servidor donde estorba: suelto en la etiqueta (puede escribir cualquier atributo) o en el
/// atributo que se cambiaría.
fn attr_edits(src: &str, tag: &Range<usize>, attrs: &[(String, Range<usize>)], blocks: &[Range<usize>], op: &AttrOp) -> Option<Vec<Edit>> {
    let from = blocks.partition_point(|x| x.end <= tag.start);
    for block in blocks[from..].iter().take_while(|x| x.start < tag.end) {
        if !attrs.iter().any(|(_, a)| a.start < block.start && block.end <= a.end) {
            return None;
        }
    }
    let name = op.name.to_ascii_lowercase();
    let same: Vec<&Range<usize>> = attrs.iter().filter(|(n, _)| *n == name).map(|(_, r)| r).collect();
    if op.remove {
        if same.iter().any(|r| touches(blocks, r)) {
            return None;
        }
        return Some(same.into_iter().map(|a| Edit { range: cut(src, a), with: String::new() }).collect());
    }
    // Manda la primera copia.
    let Some(a) = same.first() else {
        let name_end = tag.start + 1 + src[tag.start + 1..].find(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>')?;
        let at = attrs.last().map_or(name_end, |(_, r)| r.end);
        return Some(vec![Edit { range: at..at, with: format!(" {}={}", op.name, quoted(&op.value)) }]);
    };
    if touches(blocks, a) {
        return None;
    }
    let raw = &src[(*a).clone()];
    let edit = match value_span(raw) {
        None => Edit { range: (*a).clone(), with: format!("{raw}={}", quoted(&op.value)) },
        Some((v, quote)) => {
            let range = a.start + v.start..a.start + v.end;
            let with = match quote {
                Some(q) => escaped(&op.value, q),
                None if op.value.is_empty() || v.is_empty() || op.value.contains(|c: char| c.is_whitespace() || "\"'=<>`".contains(c)) => {
                    quoted(&op.value)
                }
                None => escaped(&op.value, 0),
            };
            Edit { range, with }
        }
    };
    Some(if src[edit.range.clone()] == edit.with { Vec::new() } else { vec![edit] })
}

/// Qué quitar para borrar el atributo `a` sin pegar lo que queda.
fn cut(src: &str, a: &Range<usize>) -> Range<usize> {
    let before = src[..a.start].trim_end().len();
    match src.as_bytes().get(a.end) {
        Some(c) if c.is_ascii_whitespace() || *c == b'>' => before..a.end,
        // Delante de `/>` o de otro atributo pegado, el espacio se queda.
        _ => a.clone(),
    }
}

/// Busca en la página `src` las etiquetas que cumplen `filter`. `None` si no se pueden localizar
/// con seguridad.
pub fn tag_search(src: &str, kind: Kind, filter: &TagFilter) -> Option<TagSearch> {
    if let Some(op) = &filter.op
        && !valid_attr_name(&op.name)
    {
        return None;
    }
    let blocks = server_blocks(src, kind);
    let mut text = if kind == Kind::Server { src.to_string() } else { masked(src, &blocks) };
    open_templates(&mut text);
    let dialect = if kind == Kind::Server { Dialect::Server } else { Dialect::Html };
    let doc = Document::parse_in(&text, dialect);
    let index = doc.source_index(&text)?;
    let mut ranges: HashMap<_, _> = index.entries().collect();
    let locked = merge(locked_zones(src, kind));
    let blocks = merge(blocks);
    let free = allowed(src, kind);

    let wanted = filter.tag.trim().trim_start_matches('<').trim_end_matches('>');
    let attr = filter.attr.trim().to_ascii_lowercase();
    let mut out = TagSearch::default();
    let mut scopes = Vec::new();
    for (id, _) in doc.element_tree() {
        let Some((tag, inner)) = ranges.remove(&id) else { continue };
        let Some(mut name) = doc.tag(id) else { continue };
        if name == TEMPLATE_AS {
            name = "template".into();
        }
        if !wanted.is_empty() && !name.eq_ignore_ascii_case(wanted) {
            continue;
        }
        let Some(scan) = scan_tag(text.as_bytes(), tag.start) else { continue };
        let first = scan.attrs.iter().find(|(n, _)| *n == attr);
        let meets = match filter.cond {
            Cond::Any => true,
            Cond::With => first.is_some(),
            Cond::Without => first.is_none(),
            // Con código de servidor, lo que valdrá no se sabe.
            Cond::Value => first.is_some_and(|(_, r)| {
                !touches(&blocks, r)
                    && doc.raw_attrs(id).iter().any(|(n, v)| n.eq_ignore_ascii_case(&attr) && *v == filter.value)
            }),
        };
        if !meets {
            continue;
        }
        if filter.mode == Mode::Inside {
            if let Some(inner) = inner.filter(|_| !is_void(&name)) {
                scopes.push(inner);
            }
            continue;
        }
        if touches(&locked, &tag) {
            out.locked += 1;
            continue;
        }
        out.hits.push(tag.clone());
        if let Some(op) = &filter.op {
            match attr_edits(src, &tag, &scan.attrs, &blocks, op) {
                Some(edits) => out.edits.extend(edits),
                None => out.server += 1,
            }
        }
    }
    out.hits.sort_by_key(|r| r.start);
    out.edits.sort_by_key(|e| e.range.start);
    // Lo de dentro de las etiquetas, sin lo que no se toca.
    let mut free = free.into_iter().peekable();
    for s in merge(scopes) {
        while free.peek().is_some_and(|f| f.end <= s.start) {
            free.next();
        }
        while let Some(f) = free.peek().cloned() {
            let (start, end) = (f.start.max(s.start), f.end.min(s.end));
            if start < end {
                out.scopes.push(start..end);
            }
            if f.end > s.end {
                break;
            }
            free.next();
        }
    }
    Some(out)
}

/// Los rangos de bytes, en orden y sin solaparse, en unidades UTF-16 como las de JavaScript.
pub fn utf16_ranges(src: &str, ranges: &[Range<usize>]) -> Vec<[usize; 2]> {
    let (mut byte, mut units) = (0, 0);
    let mut to = |at: usize| {
        units += src[byte..at].encode_utf16().count();
        byte = at;
        units
    };
    ranges.iter().map(|r| [to(r.start), to(r.end)]).collect()
}

/// Huella (FNV-1a de 32 bits sobre las unidades UTF-16, con `\r` como `\n`) del texto sobre el
/// que se calculó un reemplazo. El menú la calcula igual (`sitefilter.js`).
pub fn text_hash(text: &str) -> u32 {
    text.encode_utf16().fold(0x811c_9dc5, |h, u| {
        let u = if u == 13 { 10 } else { u };
        (h ^ u32::from(u)).wrapping_mul(0x0100_0193)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filter(tag: &str, cond: Cond, attr: &str, value: &str) -> TagFilter {
        TagFilter { mode: Mode::Tag, tag: tag.into(), cond, attr: attr.into(), value: value.into(), op: None }
    }

    fn set(name: &str, value: &str) -> Option<AttrOp> {
        Some(AttrOp { remove: false, name: name.into(), value: value.into() })
    }

    fn remove(name: &str) -> Option<AttrOp> {
        Some(AttrOp { remove: true, name: name.into(), value: String::new() })
    }

    /// El texto con los cambios de `f` aplicados.
    fn edited(src: &str, f: &TagFilter) -> String {
        let out = tag_search(src, Kind::Html, f).unwrap();
        let mut text = src.to_string();
        for e in out.edits.iter().rev() {
            text.replace_range(e.range.clone(), &e.with);
        }
        text
    }

    fn op(tag: &str, op: Option<AttrOp>) -> TagFilter {
        TagFilter { op, ..filter(tag, Cond::Any, "", "") }
    }

    #[test]
    fn a_value_keeps_the_quoting_of_the_attribute() {
        let f = op("a", set("href", "n.html"));
        assert_eq!(edited("<a href=\"v.html\">x</a>", &f), "<a href=\"n.html\">x</a>");
        assert_eq!(edited("<a href='v.html'>x</a>", &f), "<a href='n.html'>x</a>");
        assert_eq!(edited("<a href=v.html>x</a>", &f), "<a href=n.html>x</a>");
        assert_eq!(edited("<A HREF = v.html >x</A>", &f), "<A HREF = n.html >x</A>");
    }

    #[test]
    fn a_value_with_quotes_amp_or_lt_is_escaped() {
        let f = op("p", set("title", "a \"b\" 'c' & <d"));
        assert_eq!(edited("<p title=\"x\">", &f), "<p title=\"a &quot;b&quot; 'c' &amp; &lt;d\">");
        assert_eq!(edited("<p title='x'>", &f), "<p title='a \"b\" &#39;c&#39; &amp; &lt;d'>");
        // Sin comillas no cabe: se le ponen.
        assert_eq!(edited("<p title=x>", &f), "<p title=\"a &quot;b&quot; 'c' &amp; &lt;d\">");
        assert_eq!(edited("<p title=x>", &op("p", set("title", ""))), "<p title=\"\">");
        // Lo que se escribe nunca abre un bloque de servidor.
        assert_eq!(edited("<p>", &op("p", set("title", "<?php x ?>"))), "<p title=\"&lt;?php x ?>\">");
    }

    #[test]
    fn an_attribute_without_value_and_a_missing_one() {
        assert_eq!(edited("<input disabled>", &op("input", set("disabled", "no"))), "<input disabled=\"no\">");
        assert_eq!(edited("<img src=a.png />", &op("img", set("alt", "Foto"))), "<img src=a.png alt=\"Foto\" />");
        assert_eq!(edited("<br/>", &op("br", set("id", "a"))), "<br id=\"a\"/>");
        assert_eq!(edited("<p>uno<p >dos", &op("p", set("lang", "es"))), "<p lang=\"es\">uno<p lang=\"es\" >dos");
    }

    #[test]
    fn removing_takes_every_copy_and_never_glues_what_is_left() {
        let f = op("p", remove("class"));
        assert_eq!(edited("<p class=a id=b CLASS='c'>x</p>", &f), "<p id=b>x</p>");
        assert_eq!(edited("<p class=\"a\"id=\"b\">", &f), "<p id=\"b\">");
        assert_eq!(edited("<p data-x=1 class=\"c\"/>", &f), "<p data-x=1 />");
        assert_eq!(edited("<p\n  class=\"a\"\n>", &f), "<p\n>");
        assert_eq!(edited("<p>", &f), "<p>");
    }

    #[test]
    fn a_repeated_attribute_changes_the_first_which_is_the_one_that_counts() {
        assert_eq!(edited("<p id=a id=b>", &op("p", set("id", "z"))), "<p id=z id=b>");
        let f = TagFilter { op: set("lang", "es"), ..filter("p", Cond::Value, "id", "a") };
        assert_eq!(edited("<p id=a id=b><p id=b id=a>", &f), "<p id=a id=b lang=\"es\"><p id=b id=a>");
    }

    #[test]
    fn conditions_read_names_in_any_case_and_decoded_values() {
        let src = "<p Data-X=\"a&amp;b\">1</p><p data-x=c>2</p><p>3</p>";
        let hits = |cond, value: &str| {
            tag_search(src, Kind::Html, &filter("P", cond, "DATA-X", value)).unwrap().hits.iter().map(|h| &src[h.clone()]).collect::<Vec<_>>()
        };
        assert_eq!(hits(Cond::Any, "").len(), 3);
        assert_eq!(hits(Cond::With, "").len(), 2);
        assert_eq!(hits(Cond::Without, ""), ["<p>"]);
        assert_eq!(hits(Cond::Value, "a&b"), ["<p Data-X=\"a&amp;b\">"]);
    }

    #[test]
    fn what_looks_like_a_tag_in_comments_scripts_styles_or_php_does_not_count() {
        let src = "<!-- <a x> --><script>var s = \"<a x>\";</script><style>a::after{content:\"<a x>\"}</style>\
<?php echo \"?> <a x>\"; /* ?> <a x> */ ?><% var a = \"<a x>\"; %><a x>si</a>";
        let out = tag_search(src, Kind::Php, &op("a", set("x", "1"))).unwrap();
        assert_eq!(out.hits.len(), 1, "{:?}", out.hits);
        assert_eq!(edited_as(src, Kind::Php, &op("a", set("x", "1"))), src.replace("<a x>si", "<a x=\"1\">si"));
    }

    fn edited_as(src: &str, kind: Kind, f: &TagFilter) -> String {
        let mut text = src.to_string();
        for e in tag_search(src, kind, f).unwrap().edits.iter().rev() {
            text.replace_range(e.range.clone(), &e.with);
        }
        text
    }

    #[test]
    fn server_code_inside_a_tag_is_never_touched() {
        // En el valor: no se toca ese atributo; los demás sí.
        let src = "<a href=\"<?php echo $u ?>\" id=a>x</a>";
        let out = tag_search(src, Kind::Php, &op("a", set("href", "n"))).unwrap();
        assert!(out.edits.is_empty() && out.server == 1, "{out:?}");
        assert_eq!(edited_as(src, Kind::Php, &op("a", set("id", "b"))), "<a href=\"<?php echo $u ?>\" id=b>x</a>");
        assert!(tag_search(src, Kind::Php, &op("a", remove("href"))).unwrap().edits.is_empty());
        assert!(tag_search(src, Kind::Php, &filter("a", Cond::Value, "href", "")).unwrap().hits.is_empty());
        // Suelto en la etiqueta: puede escribir cualquier atributo, así que la etiqueta no se toca.
        let loose = "<div <?= $attrs ?> class=a>x</div>";
        for o in [set("class", "b"), set("id", "b"), remove("class")] {
            let out = tag_search(loose, Kind::Php, &op("div", o)).unwrap();
            assert!(out.edits.is_empty() && out.server == 1, "{out:?}");
        }
        // Página de servidor.
        let aspx = "<%@ Page %>\n<p title='<%= T %>' id=a>x</p>";
        assert!(tag_search(aspx, Kind::Server, &op("p", set("title", "n"))).unwrap().edits.is_empty());
        assert_eq!(edited_as(aspx, Kind::Server, &op("p", set("id", "b"))), aspx.replace("id=a", "id=b"));
    }

    const PAGE: &str = "<html><!-- InstanceBegin template=\"/Templates/a.dwt\" -->\n<body><p>fijo</p>\n\
<!-- InstanceBeginEditable name=\"m\" --><p>libre</p><!-- #BeginLibraryItem \"/Library/p.lbi\" --><p>pieza</p><!-- #EndLibraryItem --><!-- InstanceEndEditable -->\n</body>\n<!-- InstanceEnd --></html>\n";

    #[test]
    fn locked_zones_are_left_alone() {
        let out = tag_search(PAGE, Kind::Html, &op("p", set("id", "z"))).unwrap();
        assert_eq!((out.edits.len(), out.locked), (1, 2), "{out:?}");
        assert!(edited_as(PAGE, Kind::Html, &op("p", set("id", "z"))).contains("<p id=\"z\">libre</p>"));
        let free: String = allowed(PAGE, Kind::Html).into_iter().map(|r| &PAGE[r]).collect();
        assert!(free.contains("libre") && !free.contains("fijo") && !free.contains("pieza"), "{free}");
    }

    #[test]
    fn server_blocks_are_outside_what_can_be_searched() {
        let src = "uno <?php dos(\"?>\"); ?> tres <% cuatro %> cinco <?php seis";
        let free: String = allowed(src, Kind::Php).into_iter().map(|r| &src[r]).collect();
        assert_eq!(free, "uno  tres  cinco ");
        // En una hoja o un script no hay bloques que apartar.
        assert_eq!(allowed(src, Kind::Other), std::iter::once(0..src.len()).collect::<Vec<_>>());
    }

    fn inside(src: &str, tag: &str, cond: Cond, attr: &str) -> Vec<String> {
        let f = TagFilter { mode: Mode::Inside, ..filter(tag, cond, attr, "") };
        tag_search(src, Kind::Html, &f).unwrap().scopes.into_iter().map(|r| src[r].to_string()).collect()
    }

    #[test]
    fn inside_a_tag_with_nesting_and_omitted_ends() {
        assert_eq!(inside("<div>a<div>b</div>c</div>d", "div", Cond::Any, ""), ["a<div>b</div>c"]);
        assert_eq!(inside("<ul><li>uno<li class=x>dos</ul>tres", "li", Cond::With, "class"), ["dos"]);
        assert_eq!(inside("<ul><li>uno<li>dos</ul>tres", "li", Cond::Any, ""), ["uno", "dos"]);
        assert_eq!(inside("<p>a<div>b</div>", "p", Cond::Any, ""), ["a"]);
        assert_eq!(inside("<div class=a><p>x</p></div><div><p>y</p></div>", "", Cond::With, "class"), ["<p>x</p>"]);
        assert_eq!(inside("<br><!-- <em>no</em> --><em>sí</em>", "em", Cond::Any, ""), ["sí"]);
    }

    #[test]
    fn utf16_offsets_and_the_hash_the_menu_computes() {
        assert_eq!(utf16_ranges("añ😀<p>", &[0..1, 1..3, 3..7]), [[0, 1], [1, 2], [2, 4]]);
        // Los mismos valores que `siteFilter.hash` (sitefilter.test.js).
        assert_eq!(text_hash(""), 0x811c_9dc5);
        assert_eq!(text_hash("a"), 0xe40c_292c);
        assert_eq!(text_hash("añ😀"), text_hash("añ😀"));
        assert_eq!(text_hash("a\rb"), text_hash("a\nb"));
        assert_ne!(text_hash("ab"), text_hash("ba"));
    }

    #[test]
    fn templates_tables_and_reopened_bodies() {
        let src = "<body class=a><template><p>x</p></template><table><p>fuera</p><tr><td>c</table><svg viewBox=a><g/></svg><body id=z>";
        let f = |tag: &str| op(tag, set("lang", "es"));
        for (tag, n) in [("p", 2), ("td", 1), ("g", 1), ("svg", 1)] {
            assert_eq!(tag_search(src, Kind::Html, &f(tag)).unwrap().hits.len(), n, "{tag}");
        }
        assert_eq!(edited(src, &op("svg", set("viewbox", "b"))), src.replace("viewBox=a", "viewBox=b"));
    }

    #[test]
    fn server_scripts_are_server_blocks() {
        let aspx = "<p>a</p><script runat=\"server\">var p = \"a\";</script><script>a</script>";
        let free: String = allowed(aspx, Kind::Server).into_iter().map(|r| &aspx[r]).collect();
        assert!(!free.contains("var p") && free.contains("<script>a</script>"), "{free}");
    }

    #[test]
    fn thousands_of_tags_are_quick() {
        let src = "<p class=a>x</p>\n".repeat(20_000);
        let start = std::time::Instant::now();
        let out = tag_search(&src, Kind::Html, &op("p", set("class", "b"))).unwrap();
        assert_eq!(out.edits.len(), 20_000);
        assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
    }
}
