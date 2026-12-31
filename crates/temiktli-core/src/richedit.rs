//! Escribir en el lienzo: el lienzo manda sus bloques como un árbol, con el número de lo que ya
//! existía, y aquí se escriben de nuevo en el texto de la página. Lo que no cambió se copia tal
//! como estaba (entidades, comillas, mayúsculas, comentarios); lo nuevo solo puede ser texto,
//! `strong`, `em`, `a` con dirección, `br` y los bloques en que se partió el original.

use crate::fast::NumMap;
use crate::dom::{Document, is_void};
use crate::pretty::{detect_eol, line_indent, starts_line};
use crate::protocol::NodeId;
use crate::source::{ElemSrc, attr_value, entity_value, escape_attr, escape_text, rewrite};
use crate::tags::is_phrasing_tag;
use crate::{server, t};
use markup5ever_rcdom::{Handle, NodeData};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

/// Los bloques en que se escribe, si dentro solo hay texto y elementos de `INLINE`.
pub const BLOCKS: &[&str] = &[
    "p", "h1", "h2", "h3", "h4", "h5", "h6", "li", "td", "th", "dt", "dd", "caption", "figcaption", "blockquote",
    "address", "div",
];

/// Lo que puede haber dentro de un bloque en que se escribe.
pub const INLINE: &[&str] = &[
    "a", "abbr", "b", "bdi", "bdo", "big", "br", "cite", "code", "data", "del", "dfn", "em", "font", "i", "img", "ins",
    "kbd", "mark", "nobr", "picture", "q", "s", "samp", "small", "source", "span", "strike", "strong", "sub", "sup",
    "time", "tt", "u", "var", "wbr",
];

/// Entre estos se cambia el formato de un bloque.
const FORMATS: &[&str] = &["p", "h1", "h2", "h3", "h4", "h5", "h6"];

/// Los atributos que repite el bloque nuevo al partir uno.
const REPEATED: &[&str] = &["class", "style", "align", "dir", "lang"];

/// Un nodo de lo que manda el lienzo.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Hash)]
#[serde(untagged)]
pub enum RichNode {
    Text(String),
    Comment { comment: String },
    Elem(RichElem),
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Hash)]
pub struct RichElem {
    /// Con qué número lo reconoce el lienzo cuando se le dicen los ids nuevos.
    pub n: u32,
    /// El que ya existía. Puede llegar más de una vez: cortado en dos.
    #[serde(default)]
    pub id: Option<NodeId>,
    pub tag: String,
    /// La dirección de un enlace nuevo, o la nueva de uno que ya existía.
    #[serde(default)]
    pub href: Option<String>,
    #[serde(default)]
    pub kids: Vec<RichNode>,
}

/// El resultado de `with_rich_blocks`.
#[derive(Debug, Clone, PartialEq)]
pub struct RichEdit {
    pub html: String,
    /// El `n` de cada elemento escrito, en el orden de la página.
    pub marks: Vec<u32>,
    /// Dónde queda el primer bloque (`structural_key`).
    pub key: Vec<usize>,
    pub blocks: usize,
}

// ---------- Lo que llega, ya limpio ----------

#[derive(Clone)]
enum Node {
    Text(String),
    /// Posición en los comentarios del original.
    Comment(usize),
    Elem(Elem),
}

#[derive(Clone)]
struct Elem {
    n: u32,
    id: Option<NodeId>,
    tag: String,
    href: Option<String>,
    /// Ya salió antes: esta es otra mitad del mismo.
    again: bool,
    kids: Vec<Node>,
}

#[derive(Clone, Copy, Default)]
struct Inside {
    strong: bool,
    em: bool,
    link: bool,
}

/// La marca que equivale a `tag`: `<b>` vale por `<strong>` e `<i>` por `<em>`.
fn mark_of(tag: &str) -> Option<&'static str> {
    match tag {
        "strong" | "b" => Some("strong"),
        "em" | "i" => Some("em"),
        _ => None,
    }
}

/// ¿Se puede poner esta dirección en un enlace? No si ejecutaría algo o lleva código de servidor.
pub fn valid_href(href: &str) -> bool {
    let plain: String = href.chars().filter(|c| !c.is_whitespace() && !c.is_control()).collect::<String>().to_ascii_lowercase();
    !plain.is_empty()
        && !server::has_code(href)
        && !href.chars().any(char::is_control)
        && !["javascript:", "vbscript:", "data:"].iter().any(|s| plain.starts_with(s))
}

struct Cleaner<'a> {
    doc: &'a Document,
    /// Lo que había dentro de los bloques, sin contarlos.
    known: &'a HashSet<NodeId>,
    comments: Vec<(&'a str, bool)>,
    seen: HashSet<NodeId>,
    keep_zero_width: bool,
}

impl Cleaner<'_> {
    fn nodes(&mut self, nodes: &[RichNode], inside: Inside, out: &mut Vec<Node>) -> Result<(), String> {
        for node in nodes {
            match node {
                RichNode::Text(text) => {
                    let text: String = text.chars().filter(|c| self.keep_zero_width || *c != '\u{200b}').collect();
                    push_text(out, &text);
                }
                RichNode::Comment { comment } => {
                    if let Some(i) = self.comments.iter().position(|(c, used)| !used && c == comment) {
                        self.comments[i].1 = true;
                        out.push(Node::Comment(i));
                    }
                }
                RichNode::Elem(e) => self.elem(e, inside, out)?,
            }
        }
        Ok(())
    }

    fn elem(&mut self, e: &RichElem, mut inside: Inside, out: &mut Vec<Node>) -> Result<(), String> {
        let known = e.id.filter(|id| self.known.contains(id)).and_then(|id| Some((id, self.doc.tag(id)?)));
        let (id, tag) = match known {
            Some((id, tag)) => (Some(id), tag),
            None => match e.tag.as_str() {
                "br" => (None, "br".to_string()),
                "strong" | "b" if !inside.strong => (None, "strong".into()),
                "em" | "i" if !inside.em => (None, "em".into()),
                "a" if !inside.link && e.href.is_some() => (None, "a".into()),
                // Cualquier otra cosa deja su texto.
                _ => return self.nodes(&e.kids, inside, out),
            },
        };
        let mut href = e.href.clone().filter(|_| tag == "a");
        if let Some(id) = id
            && self.doc.attr(id, "href") == href
        {
            href = None;
        }
        if href.as_deref().is_some_and(|h| !valid_href(h)) {
            return Err(t("command.write_bad_link"));
        }
        match mark_of(&tag) {
            Some("strong") => inside.strong = true,
            Some(_) => inside.em = true,
            None => inside.link |= tag == "a",
        }
        let again = id.is_some_and(|id| !self.seen.insert(id));
        let mut kids = Vec::new();
        if !is_void(&tag) {
            self.nodes(&e.kids, inside, &mut kids)?;
        }
        out.push(Node::Elem(Elem { n: e.n, id, tag, href, again, kids }));
        Ok(())
    }

    /// Quita las marcas vacías que dejó la edición y junta las repetidas.
    fn tidy(&self, nodes: Vec<Node>) -> Vec<Node> {
        let mut out: Vec<Node> = Vec::new();
        for node in nodes {
            let mut e = match node {
                Node::Text(text) => {
                    push_text(&mut out, &text);
                    continue;
                }
                Node::Comment(_) => {
                    out.push(node);
                    continue;
                }
                Node::Elem(e) => e,
            };
            e.kids = self.tidy(e.kids);
            let was_empty = !e.again && e.id.is_some_and(|id| self.doc.nodes[&id].children.borrow().is_empty());
            if e.kids.is_empty() && !is_void(&e.tag) && !was_empty {
                continue;
            }
            if let Some(Node::Elem(prev)) = out.last_mut()
                && self.joins(prev, &e)
            {
                let mut kids = std::mem::take(&mut prev.kids);
                kids.append(&mut e.kids);
                if prev.id.is_none() {
                    *prev = e;
                }
                prev.kids = self.tidy(kids);
                continue;
            }
            out.push(Node::Elem(e));
        }
        out
    }

    fn joins(&self, a: &Elem, b: &Elem) -> bool {
        if a.id.is_some() && b.id.is_some() {
            return false;
        }
        let plain = |e: &Elem| e.id.is_none_or(|id| self.doc.raw_attrs(id).is_empty());
        let same_mark = mark_of(&a.tag).is_some() && mark_of(&a.tag) == mark_of(&b.tag) && plain(a) && plain(b);
        same_mark || (a.tag == "a" && b.tag == "a" && a.id.is_none() && b.id.is_none() && a.href == b.href)
    }
}

fn push_text(out: &mut Vec<Node>, text: &str) {
    if let Some(Node::Text(last)) = out.last_mut() {
        last.push_str(text);
    } else if !text.is_empty() {
        out.push(Node::Text(text.to_string()));
    }
}

/// Quita el `<br>` que se pone al final para que se vea la última línea vacía.
fn drop_filler(nodes: &mut Vec<Node>) {
    for i in (0..nodes.len()).rev() {
        match &mut nodes[i] {
            Node::Text(text) if text.trim_matches([' ', '\t', '\n']).is_empty() => {}
            Node::Elem(e) if e.tag == "br" && e.id.is_none() => {
                nodes.remove(i);
                return;
            }
            Node::Elem(e) if !is_void(&e.tag) => {
                drop_filler(&mut e.kids);
                return;
            }
            _ => return,
        }
    }
}

// ---------- El texto original, en trozos ----------

/// Un trozo del texto tal como está escrito y lo que vale.
struct Piece<'a> {
    raw: &'a str,
    value: String,
    /// Fuera de su sitio no valdría lo mismo (un `&` suelto): solo se copia seguido de lo mismo.
    fragile: bool,
    /// Entre qué etiquetas estaba.
    run: usize,
}

fn text_pieces<'a>(raw: &'a str, run: usize, out: &mut Vec<Piece<'a>>) {
    let mut rest = raw;
    while let Some(c) = rest.chars().next() {
        let name = rest.bytes().skip(1).take(40).take_while(|b| b.is_ascii_alphanumeric() || *b == b'#').count();
        let mut piece = (c.len_utf8(), c.to_string(), matches!(c, '&' | '<'));
        if c == '&' && name > 0 {
            let closed = rest.as_bytes().get(name + 1) == Some(&b';');
            let entity = &rest[..name + 1 + usize::from(closed)];
            if closed && let Some(value) = entity_value(entity) {
                piece = (entity.len(), value, false);
            } else if !closed && let Some(value) = open_entity(entity) {
                piece = (entity.len(), value, true);
            }
        } else if c == '\r' {
            piece = (if rest.starts_with("\r\n") { 2 } else { 1 }, "\n".into(), false);
        }
        let (len, value, fragile) = piece;
        out.push(Piece { raw: &rest[..len], value, fragile, run });
        rest = &rest[len..];
    }
}

/// Lo que vale una entidad sin su `;` (`&copy 2027`). `None` si no lo es.
fn open_entity(raw: &str) -> Option<String> {
    let doc = Document::parse_plain(&format!("<p>{raw}</p>"));
    doc.raw_text(doc.find_tag("p")?).filter(|value| value != raw)
}

/// Lo que hay en `range` fuera de las etiquetas `tags`: textos y comentarios, en orden.
fn read_run<'a>(html: &'a str, range: Range<usize>, run: &mut usize, pieces: &mut Vec<Piece<'a>>, comments: &mut Vec<&'a str>) {
    let mut at = range.start;
    let mut text_from = at;
    let src = &html[..range.end];
    while let Some(i) = src[at..].find('<').map(|i| at + i) {
        let rest = &src[i..];
        let next = rest[1..].chars().next();
        let len = if rest.starts_with("<!-->") {
            5
        } else if rest.starts_with("<!--->") {
            6
        } else if rest.starts_with("<!--") {
            let close = |s: &str| rest[4..].find(s).map(|p| p + 4 + s.len());
            close("-->").into_iter().chain(close("--!>")).min().unwrap_or(rest.len())
        } else if matches!(next, Some('!' | '?')) || (next == Some('/') && rest[2..].starts_with(|c: char| c.is_ascii_alphabetic())) {
            rest.find('>').map_or(rest.len(), |p| p + 1)
        } else {
            at = i + 1;
            continue;
        };
        text_pieces(&src[text_from..i], *run, pieces);
        *run += 1;
        if next != Some('/') {
            comments.push(&rest[..len]);
        }
        at = i + len;
        text_from = at;
    }
    text_pieces(&src[text_from..], *run, pieces);
    *run += 1;
}

/// Con qué se compara: el espacio duro que pone el navegador vale por uno normal.
fn alike(c: char) -> char {
    if c == '\u{a0}' { ' ' } else { c }
}

/// A qué carácter de `old` corresponde cada uno de `new`, si no cambió.
fn align(old: &[char], new: &[char]) -> Vec<Option<usize>> {
    // ponytail: si lo que cambia es enorme no se busca nada en medio; se escribe de nuevo.
    const MOST: usize = 4_000_000;
    let mut map = vec![None; new.len()];
    let head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let tail = old[head..].iter().rev().zip(new[head..].iter().rev()).take_while(|(a, b)| a == b).count();
    for (i, m) in map.iter_mut().enumerate().take(head) {
        *m = Some(i);
    }
    for k in 1..=tail {
        map[new.len() - k] = Some(old.len() - k);
    }
    let (a, b) = (&old[head..old.len() - tail], &new[head..new.len() - tail]);
    if a.is_empty() || b.is_empty() || a.len().saturating_mul(b.len()) > MOST {
        return map;
    }
    let w = b.len() + 1;
    let mut best = vec![0u32; (a.len() + 1) * w];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            best[i * w + j] =
                if a[i] == b[j] { best[(i + 1) * w + j + 1] + 1 } else { best[(i + 1) * w + j].max(best[i * w + j + 1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            map[head + j] = Some(head + i);
            i += 1;
            j += 1;
        } else if best[(i + 1) * w + j] >= best[i * w + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    map
}

/// El navegador, al escribir o borrar junto a un salto de línea del código, lo junta con su sangría en
/// un solo espacio. Aquí se repone.
struct Folded<'a> {
    old: &'a [char],
    /// Entre qué etiquetas estaba cada carácter de `old`.
    runs: &'a [usize],
    chars: &'a [char],
    map: &'a [Option<usize>],
    at: usize,
    used: HashSet<usize>,
}

impl Folded<'_> {
    fn unfold(&mut self, nodes: &mut [Node]) {
        for node in nodes {
            match node {
                Node::Text(text) => {
                    let mut out = String::with_capacity(text.len());
                    for c in text.chars() {
                        match self.space_at(self.at) {
                            Some(r) => out.extend(&self.old[r]),
                            None => out.push(c),
                        }
                        self.at += 1;
                    }
                    *text = out;
                }
                Node::Elem(e) => self.unfold(&mut e.kids),
                Node::Comment(_) => {}
            }
        }
    }

    /// El espacio original con salto de línea que ocupaba el sitio del carácter `i`, si es uno solo.
    fn space_at(&mut self, i: usize) -> Option<Range<usize>> {
        let blank = |c: &char| matches!(c, ' ' | '\t' | '\n');
        let empty = |c: Option<&char>| c.is_some_and(|c| blank(c) || *c == '\u{a0}');
        if !matches!(self.chars[i], ' ' | '\u{a0}') || (i > 0 && empty(self.chars.get(i - 1))) || empty(self.chars.get(i + 1)) {
            return None;
        }
        let from = if i == 0 { Some(0) } else { self.map[i - 1].map(|o| o + 1) };
        let to = if i + 1 == self.chars.len() { Some(self.old.len()) } else { self.map[i + 1] };
        let after = from.map(|p| p..p + self.old[p..].iter().take_while(|c| blank(c)).count());
        let before = to.map(|q| q - self.old[..q].iter().rev().take_while(|c| blank(c)).count()..q);
        let found = [after, before].into_iter().flatten().find(|r| {
            self.old[r.clone()].contains(&'\n')
                && self.runs[r.clone()].iter().all(|run| *run == self.runs[r.start])
                && self.map[i].is_none_or(|o| r.contains(&o))
                && !self.used.contains(&r.start)
        })?;
        self.used.insert(found.start);
        Some(found)
    }
}

// ---------- Escribir ----------

struct Writer<'a> {
    doc: &'a Document,
    html: &'a str,
    elems: &'a NumMap<NodeId, ElemSrc>,
    comments: Vec<&'a str>,
    pieces: Vec<Piece<'a>>,
    /// De cada carácter del original, su trozo y su posición en él.
    spots: Vec<(usize, usize)>,
    /// Los caracteres nuevos, todos seguidos, y a cuál del original corresponden.
    chars: Vec<char>,
    map: Vec<Option<usize>>,
    at: usize,
    out: String,
    /// Lo escrito como lo leerá el analizador, para comprobarlo.
    shown: String,
    marks: Vec<u32>,
}

fn upper(written: &str) -> bool {
    written.chars().any(|c| c.is_ascii_uppercase()) && !written.chars().any(|c| c.is_ascii_lowercase())
}

impl Writer<'_> {
    /// `tag` en mayúsculas si el original de `id` está así.
    fn cased(&self, id: NodeId, tag: &str) -> String {
        let written = self.elems.get(&id).and_then(|e| {
            let start = e.start.as_ref()?.start + 1;
            self.html.get(start..start + e.tag.len())
        });
        if written.is_some_and(upper) { tag.to_ascii_uppercase() } else { tag.to_string() }
    }

    fn text(&mut self, len: usize) {
        let end = self.at + len;
        while self.at < end {
            let j = self.at;
            if let Some(o) = self.map[j]
                && let (p, 0) = self.spots[o]
            {
                let piece = &self.pieces[p];
                let n = piece.value.chars().count();
                let whole = j + n <= end && (0..n).all(|k| self.map[j + k] == Some(o + k));
                let followed = || {
                    j + n == end
                        || (self.map[j + n] == Some(o + n) && self.spots.get(o + n).is_some_and(|s| self.pieces[s.0].run == piece.run))
                };
                if whole && (!piece.fragile || followed()) {
                    self.out.push_str(piece.raw);
                    self.shown.push_str(&piece.value);
                    self.at += n;
                    continue;
                }
            }
            // Un espacio duro nuevo lo puso el navegador; un salto de línea no es de un texto.
            let c = self.chars[j];
            let c = if c == '\u{a0}' || c.is_control() { ' ' } else { c };
            let own = c.to_string();
            let mut spelled = self.pieces.iter().filter(|p| p.value == own && !p.fragile).map(|p| p.raw);
            match spelled.next() {
                // Escrito siempre como entidad: una página en una codificación antigua no puede
                // llevarlo de otra manera.
                Some(entity) if entity.starts_with('&') && spelled.all(|raw| raw.starts_with('&')) => self.out.push_str(entity),
                _ => self.out.push_str(&escape_text(&own)),
            }
            self.shown.push(c);
            self.at += 1;
        }
    }

    fn nodes(&mut self, nodes: &[Node]) -> Option<()> {
        for node in nodes {
            match node {
                Node::Text(text) => self.text(text.chars().count()),
                Node::Comment(i) => {
                    let raw = self.comments[*i];
                    self.out.push_str(raw);
                    self.shown.push_str("<!>");
                }
                Node::Elem(e) => {
                    self.marks.push(e.n);
                    self.shown.push_str(&format!("<{}>", e.tag));
                    self.open(e)?;
                    self.nodes(&e.kids)?;
                    if !is_void(&e.tag) {
                        let close = e.id.filter(|_| !e.again).and_then(|id| self.elems[&id].end_tag.clone());
                        match close {
                            Some(r) => self.out.push_str(&self.html[r]),
                            None => {
                                let tag = e.id.map_or(e.tag.clone(), |id| self.cased(id, &e.tag));
                                self.out.push_str(&format!("</{tag}>"));
                            }
                        }
                    }
                    self.shown.push_str("</>");
                }
            }
        }
        Some(())
    }

    /// La etiqueta de inicio de un elemento de línea.
    fn open(&mut self, e: &Elem) -> Option<()> {
        let Some(id) = e.id else {
            let href = e.href.as_ref().map_or(String::new(), |h| format!(" href=\"{}\"", escape_attr(h)));
            self.out.push_str(&format!("<{}{href}>", e.tag));
            return Some(());
        };
        let src = self.elems.get(&id)?;
        let Some(sc) = &src.start else {
            // Lo repitió el analizador al reparar etiquetas mal cruzadas: no está escrito.
            let attrs = self.doc.raw_attrs(id);
            let kept = attrs.iter().filter(|(k, _)| k != "id" && !(k == "href" && e.href.is_some()));
            let mut tag = format!("<{}", e.tag);
            kept.for_each(|(k, v)| tag.push_str(&format!(" {k}=\"{}\"", escape_attr(v))));
            if let Some(h) = &e.href {
                tag.push_str(&format!(" href=\"{}\"", escape_attr(h)));
            }
            self.out.push_str(&(tag + ">"));
            return Some(());
        };
        let find = |name: &str| sc.attrs.iter().find(|(n, _)| n == name).map(|(_, r)| r.clone());
        let mut edits: Vec<(Range<usize>, String)> = Vec::new();
        if e.again && let Some(r) = find("id") {
            let before = self.html[..r.start].trim_end().len();
            edits.push((before..r.end, String::new()));
        }
        if let Some(h) = &e.href {
            edits.push(match find("href") {
                Some(r) => {
                    let raw = &self.html[r.clone()];
                    let name = &raw[..4];
                    (r.clone(), format!("{name}=\"{}\"", rewrite(attr_value(raw), h, escape_attr)))
                }
                None => (sc.close_at..sc.close_at, format!(" href=\"{}\"", escape_attr(h))),
            });
        }
        edits.sort_by_key(|(r, _)| r.start);
        let mut at = sc.start;
        for (r, text) in edits {
            self.out.push_str(self.html.get(at..r.start)?);
            self.out.push_str(&text);
            at = r.end;
        }
        self.out.push_str(self.html.get(at..sc.end)?);
        Some(())
    }

    /// Un bloque. `source` es el bloque del original del que sale; `explicit`, si hay que cerrarlo
    /// aunque el original no lo estuviera.
    fn block(&mut self, b: &Elem, source: NodeId, explicit: bool, tail: &str) -> Option<()> {
        let src = self.elems.get(&source)?;
        let sc = src.start.as_ref()?;
        let name = self.cased(source, &b.tag);
        self.marks.push(b.n);
        self.shown.push_str(&format!("<{}>", b.tag));
        let own = b.id == Some(source) && !b.again;
        if own {
            self.out.push('<');
            self.out.push_str(&if b.tag == src.tag { self.html[sc.start + 1..sc.start + 1 + src.tag.len()].to_string() } else { name.clone() });
            self.out.push_str(&self.html[sc.start + 1 + src.tag.len()..sc.end]);
        } else {
            self.out.push_str(&format!("<{name}"));
            // Tras un título, el párrafo no hereda su aspecto.
            for (_, r) in sc.attrs.iter().filter(|(n, _)| b.tag == src.tag && REPEATED.contains(&n.as_str())) {
                self.out.push(' ');
                self.out.push_str(&self.html[r.clone()]);
            }
            self.out.push('>');
        }
        self.nodes(&b.kids)?;
        match &src.end_tag {
            Some(r) if own && b.tag == src.tag => self.out.push_str(&self.html[r.clone()]),
            None if !explicit => {
                // El lienzo quita el salto de línea del final al partir, y al volver a unir ya no está.
                if !tail.is_empty() && !self.out.ends_with(['\n', '\r']) {
                    self.out.push_str(tail);
                    self.shown.push_str(&tail.replace("\r\n", "\n").replace('\r', "\n"));
                }
            }
            closed => {
                if closed.is_none() {
                    // El salto de línea que quedaba dentro por no estar cerrado va fuera.
                    for s in [&mut self.out, &mut self.shown] {
                        s.truncate(s.trim_end_matches([' ', '\t', '\n', '\r']).len());
                    }
                }
                self.out.push_str(&format!("</{name}>{tail}"));
            }
        }
        self.shown.push_str("</>");
        Some(())
    }
}

/// Un elemento como lo apunta `Writer::shown`.
fn shown(node: &Handle, out: &mut String) {
    match &node.data {
        NodeData::Text { contents } => out.push_str(&contents.borrow()),
        NodeData::Comment { .. } => out.push_str("<!>"),
        NodeData::Element { name, .. } => {
            out.push_str(&format!("<{}>", name.local));
            node.children.borrow().iter().for_each(|c| shown(c, out));
            out.push_str("</>");
        }
        _ => {}
    }
}

impl RichEdit {
    /// Dónde queda lo que estaba en `key` (`structural_key`) antes de escribir en `from` bloques: detrás,
    /// se corre lo que se añadió o se quitó; dentro, su bloque.
    pub fn moved(&self, mut key: Vec<usize>, from: usize) -> Vec<usize> {
        let at = self.key.len() - 1;
        if key.len() <= at || key[..at] != self.key[..at] || key[at] < self.key[at] {
            return key;
        }
        let first = self.key[at];
        if key[at] >= first + from {
            key[at] = key[at] + self.blocks - from;
        } else {
            key.truncate(at + 1);
            key[at] = key[at].min(first + self.blocks - 1);
        }
        key
    }
}

impl Document {
    fn below(&self, id: NodeId) -> Vec<NodeId> {
        fn walk(node: &Handle, ptrs: &NumMap<usize, NodeId>, out: &mut Vec<NodeId>) {
            for c in node.children.borrow().iter() {
                out.extend(ptrs.get(&(Rc::as_ptr(c) as usize)));
                walk(c, ptrs, out);
            }
        }
        let mut out = Vec::new();
        if let Some(node) = self.nodes.get(&id) {
            walk(node, &self.pointer_ids(), &mut out);
        }
        out
    }

    /// El bloque en que se escribiría al entrar en `id`: él mismo o, desde una negrita o un enlace, el
    /// que lo contiene.
    pub fn write_target(&self, id: NodeId) -> Option<NodeId> {
        let mut cur = id;
        loop {
            let tag = self.tag(cur)?;
            if BLOCKS.contains(&tag.as_str()) {
                return Some(cur);
            }
            if !INLINE.contains(&tag.as_str()) {
                return None;
            }
            cur = self.parent_and_index(cur)?.0;
        }
    }

    /// Por qué no se puede escribir en el bloque `id` (la clave de su aviso); `None` si se puede.
    pub fn write_refusal(&self, id: NodeId) -> Option<&'static str> {
        if !self.tag(id).is_some_and(|tag| BLOCKS.contains(&tag.as_str())) {
            return Some("command.write_not_here");
        }
        let below = self.below(id);
        if self.has_server_code(id) || below.iter().chain([&id]).any(|&n| self.is_server() && self.attr(n, "runat").is_some()) {
            return Some("command.write_server");
        }
        let other = below.iter().filter_map(|&n| self.tag(n)).find(|tag| !INLINE.contains(&tag.as_str()))?;
        let content = is_phrasing_tag(&other) || other.contains('-') || matches!(other.as_str(), "style" | "svg" | "math" | "link" | "meta");
        Some(if content { "command.write_content" } else { "command.write_blocks" })
    }

    /// En una página de servidor, los bloques que llevan código o controles dentro: el lienzo no los
    /// distingue. Vacío en las demás.
    pub fn write_blocked(&self) -> Vec<NodeId> {
        if !self.is_server() {
            return Vec::new();
        }
        let tree = self.element_tree();
        let parent: HashMap<NodeId, Option<NodeId>> = tree.iter().copied().collect();
        let mut marked: HashSet<NodeId> = HashSet::new();
        for (id, _) in &tree {
            let own = self.raw_attrs(*id).iter().any(|(k, v)| k == "runat" || server::has_fill(k) || server::has_fill(v));
            let inside = || {
                self.nodes[id].children.borrow().iter().any(|c| match &c.data {
                    NodeData::Text { contents } => server::has_fill(&contents.borrow()),
                    NodeData::Comment { contents } => server::has_fill(contents),
                    _ => false,
                })
            };
            if own || inside() {
                let mut cur = Some(*id);
                while let Some(c) = cur.filter(|c| marked.insert(*c)) {
                    cur = parent[&c];
                }
            }
        }
        let block = |id: &NodeId| self.tag(*id).is_some_and(|tag| BLOCKS.contains(&tag.as_str()));
        tree.iter().map(|(id, _)| *id).filter(|id| marked.contains(id) && block(id)).collect()
    }

    /// Los ids de lo que escribió `edit`, en el orden de sus `marks`: `self` es la página ya cambiada.
    pub fn rich_ids(&self, edit: &RichEdit) -> Vec<NodeId> {
        self.run_of_blocks(&edit.key, edit.blocks).unwrap_or_default().into_iter().flat_map(|b| [vec![b], self.below(b)].concat()).collect()
    }

    fn run_of_blocks(&self, key: &[usize], count: usize) -> Option<Vec<NodeId>> {
        let (last, parent) = key.split_last()?;
        (0..count).map(|i| self.node_at_key(&[parent, &[last + i]].concat())).collect()
    }

    /// `html` (el texto de este documento) con los bloques seguidos `from` escritos como `blocks`.
    pub fn with_rich_blocks(&self, html: &str, from: &[NodeId], blocks: &[RichNode]) -> Result<RichEdit, String> {
        let fail = || t("command.write_failed");
        if let Some(why) = from.iter().find_map(|&id| self.write_refusal(id)) {
            return Err(t(why));
        }
        let first = *from.first().ok_or_else(fail)?;
        let key = self.structural_key(first).ok_or_else(fail)?;
        if self.run_of_blocks(&key, from.len()).as_deref() != Some(from) {
            return Err(fail());
        }
        let index = self.source_index(html).ok_or_else(|| t("source.element_not_located"))?;
        let elems = &index.map.elems;

        // Lo que había: sus textos y comentarios, tal como están escritos.
        let known: HashSet<NodeId> = from.iter().flat_map(|&id| self.below(id)).collect();
        let (mut pieces, mut comments, mut run) = (Vec::new(), Vec::new(), 0);
        let mut old_text = String::new();
        let mut old_comments: Vec<String> = Vec::new();
        for &id in from {
            let inner = index.inner_range(id).ok_or_else(|| t("source.element_not_located"))?;
            let mut tags: Vec<Range<usize>> = Vec::new();
            for n in self.below(id) {
                let e = elems.get(&n).ok_or_else(fail)?;
                tags.extend(e.start.as_ref().map(|s| s.start..s.end));
                tags.extend(e.end_tag.clone());
            }
            tags.sort_by_key(|r| r.start);
            let mut at = inner.start;
            for r in tags.into_iter().filter(|r| inner.start <= r.start && r.end <= inner.end) {
                read_run(html, at..r.start.max(at), &mut run, &mut pieces, &mut comments);
                at = r.end;
            }
            read_run(html, at..inner.end.max(at), &mut run, &mut pieces, &mut comments);
            gather(&self.nodes[&id], &mut old_text, &mut old_comments);
        }
        // Si lo leído no es lo que ve el analizador, no se copia nada suelto.
        if pieces.iter().map(|p| p.value.as_str()).collect::<String>() != old_text {
            pieces.clear();
            old_text.clear();
        }
        if comments.len() != old_comments.len() {
            return Err(fail());
        }

        // Lo que llega, limpio.
        let mut cleaner = Cleaner {
            doc: self,
            known: &known,
            comments: old_comments.iter().map(|c| (c.as_str(), false)).collect(),
            seen: HashSet::new(),
            keep_zero_width: old_text.contains('\u{200b}'),
        };
        let mut new: Vec<Elem> = Vec::new();
        for block in blocks {
            let RichNode::Elem(b) = block else { return Err(fail()) };
            let id = b.id.filter(|id| from.contains(id));
            let source = id.or_else(|| new.last().and_then(|p| p.id)).unwrap_or(first);
            let own = self.tag(source).ok_or_else(fail)?;
            if b.tag != own && !(FORMATS.contains(&own.as_str()) && FORMATS.contains(&b.tag.as_str())) {
                return Err(fail());
            }
            let mut kids = Vec::new();
            cleaner.nodes(&b.kids, Inside::default(), &mut kids)?;
            drop_filler(&mut kids);
            let again = !cleaner.seen.insert(source);
            new.push(Elem { n: b.n, id: Some(source), tag: b.tag.clone(), href: None, again, kids: cleaner.tidy(kids) });
        }
        if new.is_empty() {
            return Err(fail());
        }

        let (mut was, mut is) = (String::new(), String::new());
        let ptrs = self.pointer_ids();
        from.iter().for_each(|id| canon_old(&self.nodes[id], &ptrs, &mut was));
        new.iter().for_each(|b| canon_new(b, &old_comments, &mut is));
        if was == is {
            let mut marks = Vec::new();
            new.iter().for_each(|b| gather_marks(b, &mut marks));
            return Ok(RichEdit { html: html.to_string(), marks, key, blocks: new.len() });
        }

        let mut chars = Vec::new();
        new.iter().for_each(|b| gather_chars(&b.kids, &mut chars));
        let spots: Vec<(usize, usize)> =
            pieces.iter().enumerate().flat_map(|(p, piece)| (0..piece.value.chars().count()).map(move |k| (p, k))).collect();
        let written: Vec<char> = pieces.iter().flat_map(|p| p.value.chars()).collect();
        let old: Vec<char> = written.iter().copied().map(alike).collect();
        let aligned = |chars: &[char]| align(&old, &chars.iter().copied().map(alike).collect::<Vec<_>>());
        let mut map = aligned(&chars);
        let runs: Vec<usize> = spots.iter().map(|s| pieces[s.0].run).collect();
        let mut folded = Folded { old: &written, runs: &runs, chars: &chars, map: &map, at: 0, used: HashSet::new() };
        new.iter_mut().for_each(|b| folded.unfold(&mut b.kids));
        if !folded.used.is_empty() {
            chars = Vec::new();
            new.iter().for_each(|b| gather_chars(&b.kids, &mut chars));
            map = aligned(&chars);
        }
        let mut w = Writer {
            doc: self, html, elems, comments, pieces, spots, chars, map,
            at: 0, out: String::new(), shown: String::new(), marks: Vec::new(),
        };

        let outer = |id: NodeId| index.outer_range(id).ok_or_else(fail);
        let (start, last) = (outer(first)?.start, *from.last().expect("hay un bloque"));
        let end = outer(last)?.end;
        let gap = if starts_line(html, start) { format!("{}{}", detect_eol(html), line_indent(html, start)) } else { String::new() };
        // El último sin cerrar llega hasta el siguiente: el espacio de en medio sigue fuera al cerrarlo.
        let ending = &html[index.inner_range(last).ok_or_else(fail)?];
        let tail = if elems[&last].end_tag.is_none() { &ending[ending.trim_end_matches([' ', '\t', '\n', '\r']).len()..] } else { "" };
        let place = |b: &Elem| from.iter().position(|id| Some(*id) == b.id && !b.again);
        for (i, b) in new.iter().enumerate() {
            if i > 0 {
                let between = match (place(&new[i - 1]), place(b)) {
                    (Some(p), Some(q)) if q == p + 1 => Some(outer(from[p])?.end..outer(from[q])?.start),
                    _ => None,
                };
                w.out.push_str(between.and_then(|r| html.get(r)).unwrap_or(&gap));
            }
            let source = b.id.ok_or_else(fail)?;
            let explicit = new.len() > 1 || b.again || Some(&b.tag) != self.tag(source).as_ref();
            w.block(b, source, explicit, if i + 1 == new.len() { tail } else { "" }).ok_or_else(fail)?;
        }
        let (text, expected, marks) = (w.out, w.shown, w.marks);
        let new_html = [&html[..start], &text, &html[end..]].concat();

        // Comprobado al releerlo: dentro, lo escrito; fuera, los mismos elementos.
        let after = self.reparsed(&new_html).ok_or_else(fail)?;
        let found = after.run_of_blocks(&key, new.len()).ok_or_else(fail)?;
        let mut read = String::new();
        found.iter().for_each(|id| shown(&after.nodes[id], &mut read));
        let outside = |doc: &Document, inside: &[NodeId]| -> Vec<String> {
            let skip: HashSet<NodeId> = inside.iter().flat_map(|&id| [vec![id], doc.below(id)].concat()).collect();
            doc.element_tree().iter().filter(|(id, _)| !skip.contains(id)).filter_map(|(id, _)| doc.tag(*id)).collect()
        };
        if read != expected || outside(self, from) != outside(&after, &found) {
            return Err(fail());
        }
        Ok(RichEdit { html: new_html, marks, key, blocks: new.len() })
    }
}

fn gather(node: &Handle, text: &mut String, comments: &mut Vec<String>) {
    for c in node.children.borrow().iter() {
        match &c.data {
            NodeData::Text { contents } => text.push_str(&contents.borrow()),
            NodeData::Comment { contents } => comments.push(contents.to_string()),
            _ => gather(c, text, comments),
        }
    }
}

fn gather_chars(nodes: &[Node], out: &mut Vec<char>) {
    for n in nodes {
        match n {
            Node::Text(text) => out.extend(text.chars()),
            Node::Elem(e) => gather_chars(&e.kids, out),
            Node::Comment(_) => {}
        }
    }
}

fn gather_marks(e: &Elem, out: &mut Vec<u32>) {
    out.push(e.n);
    for k in &e.kids {
        if let Node::Elem(k) = k {
            gather_marks(k, out);
        }
    }
}

// Para saber si cambió algo: lo de antes y lo que llega, escritos de la misma manera.
fn canon_old(node: &Handle, ptrs: &NumMap<usize, NodeId>, out: &mut String) {
    match &node.data {
        NodeData::Text { contents } => out.extend(contents.borrow().chars().map(alike)),
        NodeData::Comment { contents } => out.push_str(&format!("\u{1}!{contents}\u{2}")),
        NodeData::Element { name, .. } => {
            let id = ptrs.get(&(Rc::as_ptr(node) as usize)).copied().unwrap_or(0);
            out.push_str(&format!("\u{1}{id} {}\u{2}", name.local));
            node.children.borrow().iter().for_each(|c| canon_old(c, ptrs, out));
            out.push('\u{3}');
        }
        _ => {}
    }
}

fn canon_new(e: &Elem, comments: &[String], out: &mut String) {
    let id = e.id.filter(|_| !e.again && e.href.is_none()).unwrap_or(0);
    out.push_str(&format!("\u{1}{id} {}\u{2}", e.tag));
    for k in &e.kids {
        match k {
            Node::Text(text) => out.extend(text.chars().map(alike)),
            Node::Comment(i) => out.push_str(&format!("\u{1}!{}\u{2}", comments[*i])),
            Node::Elem(k) => canon_new(k, comments, out),
        }
    }
    out.push('\u{3}');
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::Dialect;

    fn text(s: &str) -> RichNode {
        RichNode::Text(s.into())
    }

    fn new(tag: &str, kids: Vec<RichNode>) -> RichNode {
        RichNode::Elem(RichElem { n: 0, id: None, tag: tag.into(), href: None, kids })
    }

    fn link(href: &str, kids: Vec<RichNode>) -> RichNode {
        RichNode::Elem(RichElem { n: 0, id: None, tag: "a".into(), href: Some(href.into()), kids })
    }

    fn old(doc: &Document, id: NodeId, kids: Vec<RichNode>) -> RichNode {
        RichNode::Elem(RichElem { n: id as u32, id: Some(id), tag: doc.tag(id).unwrap(), href: None, kids })
    }

    fn retag(node: RichNode, tag: &str) -> RichNode {
        let RichNode::Elem(e) = node else { panic!() };
        RichNode::Elem(RichElem { tag: tag.into(), ..e })
    }

    /// El elemento `id` como lo manda el lienzo sin tocarlo.
    fn same(doc: &Document, id: NodeId) -> RichNode {
        fn walk(doc: &Document, node: &Handle) -> Vec<RichNode> {
            let ptrs = doc.pointer_ids();
            let kids = node.children.borrow();
            kids.iter()
                .map(|c| match &c.data {
                    NodeData::Text { contents } => RichNode::Text(contents.borrow().to_string()),
                    NodeData::Comment { contents } => RichNode::Comment { comment: contents.to_string() },
                    _ => {
                        let id = ptrs[&(Rc::as_ptr(c) as usize)];
                        old(doc, id, walk(doc, c))
                    }
                })
                .collect()
        }
        old(doc, id, walk(doc, &doc.nodes[&id]))
    }

    fn page(inner: &str) -> (String, Document) {
        let html = format!("<!DOCTYPE html>\n<BODY  class='x'>\n{inner}\n<p>fin &copy;\n</BODY>\n");
        let doc = Document::parse(&html);
        (html, doc)
    }

    /// Escribe `blocks` en el primer `tag` y da lo que queda entre lo de antes y lo de después.
    fn write(inner: &str, tag: &str, blocks: impl Fn(&Document, NodeId) -> Vec<RichNode>) -> Result<String, String> {
        let (html, doc) = page(inner);
        let id = doc.find_tag(tag).unwrap();
        let out = doc.with_rich_blocks(&html, &[id], &blocks(&doc, id))?.html;
        let (head, tail) = ("<!DOCTYPE html>\n<BODY  class='x'>\n", "\n<p>fin &copy;\n</BODY>\n");
        Ok(out.strip_prefix(head).unwrap().strip_suffix(tail).unwrap().to_string())
    }

    #[test]
    fn a_new_mark_leaves_the_rest_as_written() {
        let got = write("<P CLASS=a>AT&T &amp; caf&eacute; <!-- n --> &nbsp;hoy</P>", "p", |d, id| {
            vec![old(d, id, vec![text("AT&T & "), new("strong", vec![text("café")]), text(" "), RichNode::Comment { comment: " n ".into() }, text(" \u{a0}hoy")])]
        });
        assert_eq!(got.unwrap(), "<P CLASS=a>AT&T &amp; <strong>caf&eacute;</strong> <!-- n --> &nbsp;hoy</P>");
    }

    #[test]
    fn nothing_changed_is_the_same_text() {
        for src in ["<p>a  <b ID=q>b</b>&nbsp;<br/>c &copy 2<!--x--></p>", "<p>sin cerrar <i>x</i>", "<p><b>a<i>b</b>c</i></p>", "<p><br></p>", "<p><a name=x></a>t</p>"] {
            assert_eq!(write(src, "p", |d, id| vec![same(d, id)]).unwrap(), src);
            // Lo que deja el navegador para que se vea, y sus espacios duros, no cuentan.
            let filled = write(src, "p", |d, id| {
                let RichNode::Elem(mut e) = same(d, id) else { panic!() };
                e.kids.push(text("\u{200b}"));
                e.kids.push(new("strong", vec![]));
                e.kids.push(new("br", vec![]));
                vec![RichNode::Elem(e)]
            });
            assert_eq!(filled.unwrap(), src);
        }
    }

    #[test]
    fn half_a_mark_can_be_removed() {
        let got = write("<p>a <B id=q class='k'>uno dos</B></p>", "p", |d, id| {
            let b = d.find_tag("b").unwrap();
            vec![old(d, id, vec![text("a "), old(d, b, vec![text("uno")]), text(" "), old(d, b, vec![text("dos")])])]
        });
        assert_eq!(got.unwrap(), "<p>a <B id=q class='k'>uno</B> <B class='k'>dos</B></p>");
    }

    #[test]
    fn links_are_added_changed_and_checked() {
        let with = |href: &'static str| write("<p>ir &lt;ya&gt;</p>", "p", move |d, id| vec![old(d, id, vec![link(href, vec![text("ir")]), text(" <ya>")])]);
        assert_eq!(with("a.html?b=1&c=\"2\"").unwrap(), "<p><a href=\"a.html?b=1&amp;c=&quot;2&quot;\">ir</a> &lt;ya&gt;</p>");
        for bad in ["javascript:alert(1)", " Java\tScript:x", "data:text/html,x", "<%= x %>", "", "  "] {
            assert!(with(bad).is_err(), "{bad}");
        }
        let got = write("<p><a class=k HREF='a.html' id=z>ir</a></p>", "p", |d, id| {
            let RichNode::Elem(mut a) = same(d, d.find_tag("a").unwrap()) else { panic!() };
            a.href = Some("b.html".into());
            vec![old(d, id, vec![RichNode::Elem(a)])]
        });
        assert_eq!(got.unwrap(), "<p><a class=k HREF=\"b.html\" id=z>ir</a></p>");
    }

    #[test]
    fn a_block_is_split() {
        let halves = |d: &Document, id| vec![old(d, id, vec![text("uno")]), old(d, id, vec![text("dos")])];
        assert_eq!(write("  <p id=a class=k>uno dos</p>", "p", halves).unwrap(), "  <p id=a class=k>uno</p>\n  <p class=k>dos</p>");
        assert_eq!(write("<ul><LI value=3>uno dos</LI></ul>", "li", halves).unwrap(), "<ul><LI value=3>uno</LI><LI>dos</LI></ul>");
        // Sin cerrar: se cierran, y el salto de línea se queda fuera.
        assert_eq!(write("<ul>\n <li>uno dos\n <li>tres\n</ul>", "li", halves).unwrap(), "<ul>\n <li>uno</li>\n <li>dos</li>\n <li>tres\n</ul>");
        let title = |d: &Document, id| vec![old(d, id, vec![text("uno")]), retag(old(d, id, vec![new("br", vec![])]), "p")];
        assert_eq!(write("<H2 class=t>uno</H2>", "h2", title).unwrap(), "<H2 class=t>uno</H2>\n<P></P>");
    }

    #[test]
    fn windows_line_ends_stay() {
        let html = "<body>\r\n\t<p>uno\r\ndos tres</p>\r\n</body>\r\n";
        let doc = Document::parse(html);
        let id = doc.find_tag("p").unwrap();
        let blocks = [old(&doc, id, vec![text("uno\ndos")]), old(&doc, id, vec![text("tres")])];
        let got = doc.with_rich_blocks(html, &[id], &blocks).unwrap();
        assert_eq!(got.html, "<body>\r\n\t<p>uno\r\ndos</p>\r\n\t<p>tres</p>\r\n</body>\r\n");
        assert_eq!(got.blocks, 2);
        // Los números de lo escrito, y volver a escribir en los dos a la vez.
        let after = Document::parse(&got.html);
        let ids = after.rich_ids(&got);
        assert_eq!(ids.iter().map(|&i| after.text(i).unwrap()).collect::<Vec<_>>(), ["uno\ndos", "tres"]);
        let blocks = [same(&after, ids[0]), old(&after, ids[1], vec![text("tres"), new("em", vec![text("!")])])];
        let again = after.with_rich_blocks(&got.html, &ids, &blocks).unwrap();
        assert_eq!(again.html, "<body>\r\n\t<p>uno\r\ndos</p>\r\n\t<p>tres<em>!</em></p>\r\n</body>\r\n");
        // Unidos otra vez: el segundo desaparece.
        let joined = after.with_rich_blocks(&got.html, &ids, &[old(&after, ids[0], vec![text("uno\ndos tres")])]).unwrap();
        assert_eq!(joined.html, "<body>\r\n\t<p>uno\r\ndos tres</p>\r\n</body>\r\n");
    }

    #[test]
    fn line_breaks_the_browser_folds_come_back() {
        let html = "<body><p>\r\n    El acto es el\r\n    lunes a las <b>nueve</b>\r\n    en punto&nbsp;\r\n</p></body>";
        let doc = Document::parse(html);
        let (p, b) = (doc.find_tag("p").unwrap(), doc.find_tag("b").unwrap());
        let write = |first: &str, last: &str| {
            let blocks: Vec<RichNode> = serde_json::from_value(serde_json::json!([
                { "n": 1, "id": p, "tag": "p", "kids": [first, { "n": 2, "id": b, "tag": "b", "kids": ["nueve"] }, last] }
            ]))
            .unwrap();
            doc.with_rich_blocks(html, &[p], &blocks).unwrap().html
        };
        let (first, last) = ("\n    El acto es el\n    lunes a las ", "\n    en punto\u{a0}\n");
        // Se escribe a un lado, al otro, al principio y tras una etiqueta; y sin que quede nada escrito.
        assert_eq!(write("\n    El acto es el Qlunes a las ", last), html.replace("lunes", "Qlunes"));
        assert_eq!(write("\n    El acto es elQ\u{a0}lunes a las ", last), html.replace("es el", "es elQ"));
        assert_eq!(write(" QEl acto es el\n    lunes a las ", last), html.replace("El", "QEl"));
        assert_eq!(write(first, " Qen punto\u{a0}\n"), html.replace("en punto", "Qen punto"));
        assert_eq!(write("\n    El acto es el lunes a las ", last), html);
    }

    #[test]
    fn the_selection_follows_what_was_after() {
        let edit = RichEdit { html: String::new(), marks: vec![], key: vec![0, 1, 2], blocks: 3 };
        let moved = |key: &[usize]| edit.moved(key.to_vec(), 1);
        assert_eq!(moved(&[0, 1, 3, 4]), [0, 1, 5, 4]);
        assert_eq!(moved(&[0, 1, 2, 0]), [0, 1, 2]);
        for key in [&[0, 1][..], &[0, 1, 1, 7], &[0, 2, 9]] {
            assert_eq!(moved(key), key);
        }
        let joined = RichEdit { blocks: 1, ..edit.clone() };
        assert_eq!((joined.moved(vec![0, 1, 4], 2), joined.moved(vec![0, 1, 3], 2)), (vec![0, 1, 3], vec![0, 1, 2]));
    }

    #[test]
    fn the_format_changes_only_the_tag() {
        let to = |tag: &'static str| move |d: &Document, id| vec![retag(same(d, id), tag)];
        assert_eq!(write("<P class=k>a &eacute;</P>", "p", to("h2")).unwrap(), "<H2 class=k>a &eacute;</H2>");
        assert_eq!(write("<p>a\n<p>b</p>", "p", to("h3")).unwrap(), "<h3>a</h3>\n<p>b</p>");
        assert!(write("<div>a</div>", "div", to("p")).is_err());
        assert!(write("<p>a</p>", "p", to("script")).is_err());
    }

    #[test]
    fn only_what_is_allowed_gets_written() {
        let got = write("<p>a</p>", "p", |d, id| {
            let wild = RichNode::Elem(RichElem { n: 0, id: Some(1), tag: "script".into(), href: None, kids: vec![text("x<b>")] });
            let nested = new("strong", vec![new("b", vec![text("1")]), new("span", vec![text("2")])]);
            vec![old(d, id, vec![text("a\u{a0}\u{1a}"), wild, nested, new("b", vec![text("3")]), new("i", vec![text("4\n5")]), new("a", vec![text("6")])])]
        });
        assert_eq!(got.unwrap(), "<p>a  x&lt;b&gt;<strong>123</strong><em>4 5</em>6</p>");
    }

    #[test]
    fn a_new_mark_joins_the_one_beside_it() {
        let got = write("<p><b>uno</b> dos</p>", "p", |d, id| vec![old(d, id, vec![same(d, d.find_tag("b").unwrap()), new("strong", vec![text(" dos")])])]);
        assert_eq!(got.unwrap(), "<p><b>uno dos</b></p>");
    }

    #[test]
    fn a_loose_ampersand_does_not_become_an_entity() {
        let got = write("<p>a &<b>amp;</b> b &lt b</p>", "p", |d, id| vec![old(d, id, vec![text("a &amp; b < b")])]).unwrap();
        assert_eq!(got, "<p>a &amp;amp; b &lt b</p>");
    }

    #[test]
    fn crossed_tags_and_a_letter_always_spelled_as_an_entity() {
        let got = write("<p><b>a<i>b</b>c</i> &ntilde;</p>", "p", |d, id| {
            let RichNode::Elem(mut e) = same(d, id) else { panic!() };
            e.kids.push(text("ñ"));
            vec![RichNode::Elem(e)]
        });
        assert_eq!(got.unwrap(), "<p><b>a<i>b</i></b><i>c</i> &ntilde;&ntilde;</p>");
    }

    #[test]
    fn where_writing_is_refused() {
        let why = |inner: &str, tag: &str, dialect| {
            let doc = Document::parse_in(&format!("<html><body>{inner}</body></html>"), dialect);
            doc.write_refusal(doc.find_tag(tag).unwrap())
        };
        assert_eq!(why("<li>a <img src=x><br></li>", "li", Dialect::Html), None);
        assert_eq!(why("<li>a<ul><li>b</ul></li>", "li", Dialect::Html), Some("command.write_blocks"));
        for inner in ["<button>x</button>", "<input>", "<svg><a>x</a></svg>", "<video></video>", "<x-y>a</x-y>", "<script>1</script>", "<style>a{}</style>"] {
            assert_eq!(why(&format!("<div>a{inner}</div>"), "div", Dialect::Html), Some("command.write_content"), "{inner}");
        }
        assert_eq!(why("<section>a</section>", "section", Dialect::Html), Some("command.write_not_here"));
        for inner in ["<p>a <%= x %></p>", "<p class='<%= x %>'>a</p>", "<p runat=\"server\">a</p>", "<p>a <b runat='server'>b</b></p>", "<p>a <asp:Label ID=\"L\" runat=\"server\" /></p>"] {
            assert_eq!(why(inner, "p", Dialect::Server), Some("command.write_server"), "{inner}");
            let doc = Document::parse_in(&format!("<html><body>{inner}<div>b</div></body></html>"), Dialect::Server);
            assert_eq!(doc.write_blocked(), [doc.find_tag("p").unwrap()], "{inner}");
        }
        let doc = Document::parse("<p>a <a href=x><b>c</b></a></p><button>d</button>");
        let id = |tag| doc.find_tag(tag).unwrap();
        assert_eq!(doc.write_target(id("b")), Some(id("p")));
        assert_eq!(doc.write_target(id("button")), None);
    }

    #[test]
    fn a_server_page_keeps_its_code() {
        let html = "<%@ Page %>\r\n<html><body>\r\n<p>uno</p><%= x %>\r\n<asp:Label ID=\"L\" runat=\"server\" />\r\n</body></html>\r\n";
        let doc = Document::parse_in(html, Dialect::Server);
        let id = doc.find_tag("p").unwrap();
        let got = doc.with_rich_blocks(html, &[id], &[old(&doc, id, vec![new("strong", vec![text("uno")]), text(" <%= y %>")])]).unwrap();
        assert_eq!(got.html, html.replace("<p>uno</p>", "<p><strong>uno</strong> &lt;%= y %&gt;</p>"));
    }

    struct Random(u64);
    impl Random {
        fn below(&mut self, n: usize) -> usize {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((self.0 >> 33) as usize) % n
        }
    }

    fn plain(nodes: &[RichNode]) -> String {
        nodes.iter().map(|n| match n {
            RichNode::Text(s) => s.clone(),
            RichNode::Elem(e) => plain(&e.kids),
            _ => String::new(),
        }).collect()
    }

    /// Un cambio cualquiera en algún sitio del árbol.
    fn shake(r: &mut Random, nodes: &mut Vec<RichNode>) {
        if nodes.is_empty() {
            nodes.push(text("z"));
            return;
        }
        let i = r.below(nodes.len());
        if let RichNode::Elem(e) = &mut nodes[i]
            && !is_void(&e.tag)
        {
            match r.below(4) {
                0 => {
                    let kids = std::mem::take(&mut e.kids);
                    nodes.splice(i..=i, kids);
                }
                1 => {
                    let cut = r.below(e.kids.len() + 1);
                    let mut other = e.clone();
                    other.kids = e.kids.split_off(cut);
                    nodes.insert(i + 1, RichNode::Elem(other));
                }
                _ => shake(r, &mut e.kids),
            }
            return;
        }
        let RichNode::Text(s) = &nodes[i] else {
            nodes.remove(i);
            return;
        };
        let chars: Vec<char> = s.chars().collect();
        let a = r.below(chars.len() + 1);
        let b = a + r.below(chars.len() - a + 1);
        let part = |x: &[char]| text(&x.iter().collect::<String>());
        let mid = match r.below(6) {
            0 => new("strong", vec![part(&chars[a..b])]),
            1 => new("em", vec![part(&chars[a..b])]),
            2 => link("x.html", vec![part(&chars[a..b])]),
            3 => new("br", vec![]),
            4 => text(["<", "&", "&amp;", "ñ", "a b", "<%"][r.below(6)]),
            _ => text(""),
        };
        nodes.splice(i..=i, [part(&chars[..a]), mid, part(&chars[b..])]);
    }

    #[test]
    fn whatever_is_done_reads_back_as_it_was_sent() {
        let bits = ["uno ", "AT&T ", "&eacute;", "&nbsp;", "&copy 2", "<b>dos</b>", "<I class=k id=j>tres</I>", "<a href='x'>cu<em>at</em>ro</a>", "<br>", "<img src=a.png>", "<!-- c -->", "a < b", "\r\n  ", "<span>s</span>", "&"];
        let mut r = Random(43);
        for case in 0..3000 {
            let inner: String = (0..r.below(7)).map(|_| bits[r.below(bits.len())]).collect();
            let (tag, open, close) = [("p", "<p id=i class=c>", "</p>"), ("p", "<p>", ""), ("li", "<ul>\r\n<LI>", "</ul>"), ("h2", "<H2>", "</H2>"), ("td", "<table><tr><td>", "</table>")][r.below(5)];
            let (head, tail) = ("<!doctype html><body><div>antes &amp; </div>\r\n", "\r\n<p>fin</p></body>");
            let html = format!("{head}{open}{inner}{close}{tail}");
            let doc = Document::parse(&html);
            let id = doc.find_tag(tag).unwrap();
            let RichNode::Elem(mut e) = same(&doc, id) else { panic!() };
            for _ in 0..r.below(6) {
                shake(&mut r, &mut e.kids);
            }
            let mut blocks = vec![e.clone()];
            if tag != "td" && r.below(3) == 0 {
                let mut other = e.clone();
                let cut = r.below(e.kids.len() + 1);
                blocks[0].kids.truncate(cut);
                other.kids = e.kids.split_off(cut);
                blocks.push(other);
            }
            let sent: Vec<RichNode> = blocks.into_iter().map(RichNode::Elem).collect();
            let got = doc.with_rich_blocks(&html, &[id], &sent).unwrap_or_else(|e| panic!("{case}: {e}\n{html}\n{sent:?}"));
            assert!(got.html.starts_with(head) && got.html.ends_with(tail.trim_start()), "{case}: {}", got.html);
            let after = Document::parse(&got.html);
            let ids = after.rich_ids(&got);
            assert_eq!(ids.len(), got.marks.len(), "{case}");
            // Un espacio donde había un salto con su sangría vuelve a ser el salto: se ven igual.
            let loose = |s: &str| format!("{}{}", if s.starts_with(char::is_whitespace) { " " } else { "" }, s.split_whitespace().collect::<Vec<_>>().join(" ")).trim_end().to_string();
            let read: Vec<String> = after.run_of_blocks(&got.key, got.blocks).unwrap().iter().map(|b| {
                let (mut s, mut c) = (String::new(), Vec::new());
                gather(&after.nodes[b], &mut s, &mut c);
                loose(&s)
            }).collect();
            let want: Vec<String> = sent.iter().map(|b| loose(&plain(std::slice::from_ref(b)))).collect();
            assert_eq!(read, want, "{case}: {html}\n{}", got.html);
            for i in ids {
                let tag = after.tag(i).unwrap();
                assert!(BLOCKS.contains(&tag.as_str()) || INLINE.contains(&tag.as_str()), "{case}: {tag}");
            }
        }
    }
}
