//! Lo copiado con formato en otro programa, convertido en HTML limpio para la página.
//!
//! No se limpia el HTML del portapapeles: se lee y se escribe otro desde cero, solo con las etiquetas y
//! los atributos de aquí. Lo que no se conoce no pasa, y de ello queda su texto.

use html5ever::tendril::TendrilSink;
use html5ever::{ParseOpts, parse_document};
use markup5ever_rcdom::{Handle, NodeData, RcDom};

/// Lo más largo que se convierte; por encima se pega como texto.
pub const MAX: usize = 5_000_000;

/// Un anidado más hondo se aplana: queda su texto.
const MAX_DEPTH: usize = 150;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Rich {
    /// Un bloque por línea, sin salto al final. Vacío si no hay nada que pegar.
    pub html: String,
    /// Las imágenes que había: no se pegan.
    pub images: usize,
}

/// Convierte el HTML del portapapeles.
pub fn convert(html: &str) -> Rich {
    let dom = parse_document(RcDom::default(), ParseOpts::default()).one(html);
    let mut w = Walker::default();
    w.children(&dom.document, &Fmt::default(), 0);
    let mut out = String::new();
    write_blocks(&mut out, &w.finish(), 0);
    out.truncate(out.trim_end().len());
    Rich { html: out, images: w.images }
}

// ---------- Lo leído ----------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Align {
    Center,
    Right,
    Justify,
}

/// El formato de un trozo de texto.
#[derive(Clone, Default, PartialEq, Eq)]
struct Fmt {
    link: Option<String>,
    strong: bool,
    em: bool,
    underline: bool,
    strike: bool,
    sub: bool,
    sup: bool,
}

enum Inline {
    Text(Fmt, String),
    Break,
}

enum Block {
    /// `tag`: `p` o `h1`…`h6`. `html`: su interior, ya escrito.
    Para { tag: &'static str, align: Option<Align>, html: String },
    /// Un párrafo que es un elemento de lista en Word. Al acabar se juntan en listas (`join_items`).
    Item { level: usize, marker: String, align: Option<Align>, html: String },
    List(List),
    Table(Table),
}

struct List {
    ordered: bool,
    start: usize,
    items: Vec<Vec<Block>>,
}

struct Table {
    head: Vec<Vec<Cell>>,
    body: Vec<Vec<Cell>>,
}

struct Cell {
    th: bool,
    colspan: usize,
    rowspan: usize,
    align: Option<Align>,
    /// El ancho escrito: el número y su unidad.
    width: Option<(f64, String)>,
    /// En tanto por ciento, si se conocen los de toda la fila.
    percent: Option<u32>,
    blocks: Vec<Block>,
}

// ---------- Leer ----------

/// De estos no queda nada, ni su texto.
const DROPPED: &[&str] = &[
    "head", "script", "style", "title", "meta", "link", "template", "noscript", "iframe", "object", "embed", "svg", "math", "xml", "audio",
    "video", "canvas", "colgroup",
];
/// Los que empiezan y acaban línea. Los demás son texto seguido.
const BLOCKS: &[&str] = &[
    "p", "div", "h1", "h2", "h3", "h4", "h5", "h6", "section", "article", "header", "footer", "main", "nav", "aside", "address", "blockquote",
    "center", "pre", "dl", "dt", "dd", "figure", "figcaption", "caption", "li", "fieldset", "legend", "form", "hr", "details", "summary", "body",
];
const HEADINGS: [&str; 6] = ["h1", "h2", "h3", "h4", "h5", "h6"];

struct Walker {
    blocks: Vec<Block>,
    line: Vec<Inline>,
    /// Los del párrafo en curso.
    tag: &'static str,
    align: Option<Align>,
    pre: bool,
    /// El elemento de lista de Word en curso: su nivel y el signo que lleva escrito.
    item: Option<(usize, String)>,
    images: usize,
}

impl Default for Walker {
    fn default() -> Self {
        Walker { blocks: Vec::new(), line: Vec::new(), tag: "p", align: None, pre: false, item: None, images: 0 }
    }
}

fn name_of(node: &Handle) -> Option<&str> {
    match &node.data {
        NodeData::Element { name, .. } => Some(&name.local),
        _ => None,
    }
}

fn attr(node: &Handle, key: &str) -> Option<String> {
    let NodeData::Element { attrs, .. } = &node.data else { return None };
    attrs.borrow().iter().find(|a| &*a.name.local == key).map(|a| a.value.trim().to_string())
}

/// Las declaraciones de `style`, en minúsculas.
fn declarations(node: &Handle) -> Vec<(String, String)> {
    let style = attr(node, "style").unwrap_or_default().to_lowercase();
    style.split(';').filter_map(|d| d.split_once(':')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect()
}

fn value<'a>(decls: &'a [(String, String)], key: &str) -> Option<&'a str> {
    decls.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

/// ¿Se quita entero, con su texto?
fn dropped(node: &Handle, name: &str, decls: &[(String, String)]) -> bool {
    DROPPED.contains(&name)
        || name.starts_with("v:")
        || name.starts_with("w:")
        || name.starts_with("m:")
        || value(decls, "display") == Some("none")
        || value(decls, "mso-hide") == Some("all")
        // La fila oculta con que Word fija los anchos de una tabla.
        || (name == "tr" && attr(node, "height").as_deref() == Some("0"))
}

/// La alineación que pide el elemento; `Some(None)`, a la izquierda.
fn align_of(node: &Handle, name: &str, decls: &[(String, String)]) -> Option<Option<Align>> {
    let written = value(decls, "text-align").map(str::to_string).or_else(|| attr(node, "align").map(|a| a.to_lowercase()));
    match written.as_deref() {
        Some("center" | "middle" | "-webkit-center") => Some(Some(Align::Center)),
        Some("right" | "end" | "-webkit-right") => Some(Some(Align::Right)),
        Some("justify") => Some(Some(Align::Justify)),
        Some("left" | "start") => Some(None),
        _ if name == "center" => Some(Some(Align::Center)),
        _ => None,
    }
}

/// El destino de un enlace, si es de los que se conservan.
fn safe_link(href: &str) -> Option<String> {
    // Un navegador se salta los espacios y los controles de dentro del esquema.
    let clean: String = href.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string();
    let head: String = clean.chars().take_while(|c| !matches!(c, '/' | '?' | '#')).filter(|c| !c.is_whitespace()).collect();
    let allowed = match head.split_once(':') {
        Some((scheme, _)) => matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https" | "mailto" | "tel"),
        // Los marcadores internos de Word no llegan a la página.
        None => !clean.is_empty() && clean != "#" && !clean.starts_with("#_"),
    };
    allowed.then_some(clean)
}

/// El formato de dentro del elemento: el de su etiqueta y, por encima, el de su estilo.
fn format_of(node: &Handle, name: &str, decls: &[(String, String)], outer: &Fmt) -> Fmt {
    let mut f = outer.clone();
    match name {
        "b" | "strong" => f.strong = true,
        "i" | "em" | "cite" | "dfn" | "var" => f.em = true,
        "u" => f.underline = true,
        "s" | "strike" | "del" => f.strike = true,
        "sub" => (f.sub, f.sup) = (true, false),
        "sup" => (f.sub, f.sup) = (false, true),
        "a" => f.link = attr(node, "href").and_then(|h| safe_link(&h)).or(f.link),
        _ => {}
    }
    match value(decls, "font-weight") {
        Some("bold" | "bolder") => f.strong = true,
        Some("normal" | "lighter") => f.strong = false,
        Some(w) => {
            if let Ok(w) = w.parse::<f64>() {
                f.strong = w >= 600.0;
            }
        }
        None => {}
    }
    match value(decls, "font-style") {
        Some("normal") => f.em = false,
        Some(s) if s == "italic" || s.starts_with("oblique") => f.em = true,
        _ => {}
    }
    if let Some(d) = value(decls, "text-decoration-line").or_else(|| value(decls, "text-decoration")) {
        f.underline |= d.contains("underline");
        f.strike |= d.contains("line-through");
    }
    match value(decls, "vertical-align") {
        Some("super") => (f.sub, f.sup) = (false, true),
        Some("sub") => (f.sub, f.sup) = (true, false),
        _ => {}
    }
    // Un enlace ya se subraya solo.
    if f.link.is_some() {
        f.underline = false;
    }
    f
}

/// El nivel de `mso-list:l0 level2 lfo1`.
fn list_level(decls: &[(String, String)]) -> Option<usize> {
    let level = value(decls, "mso-list")?.split_whitespace().find_map(|w| w.strip_prefix("level"))?;
    level.parse::<usize>().ok().map(|n| n.clamp(1, 9))
}

/// Todo el texto de `node`, sin recursión.
fn all_text(node: &Handle) -> String {
    let (mut out, mut stack) = (String::new(), vec![node.clone()]);
    while let Some(n) = stack.pop() {
        if let NodeData::Text { contents } = &n.data {
            out.push_str(&contents.borrow());
        }
        if !name_of(&n).is_some_and(|name| DROPPED.contains(&name)) {
            stack.extend(n.children.borrow().iter().rev().cloned());
        }
    }
    out
}

impl Walker {
    fn children(&mut self, node: &Handle, fmt: &Fmt, depth: usize) {
        for child in node.children.borrow().iter() {
            self.node(child, fmt, depth + 1);
        }
    }

    fn text(&mut self, fmt: &Fmt, text: &str) {
        if !self.pre {
            self.line.push(Inline::Text(fmt.clone(), text.to_string()));
            return;
        }
        for (i, part) in text.split('\n').enumerate() {
            if i > 0 {
                self.line.push(Inline::Break);
            }
            self.line.push(Inline::Text(fmt.clone(), part.to_string()));
        }
    }

    fn node(&mut self, node: &Handle, fmt: &Fmt, depth: usize) {
        if let NodeData::Text { contents } = &node.data {
            self.text(fmt, &contents.borrow());
            return;
        }
        let Some(name) = name_of(node) else { return };
        let decls = declarations(node);
        if dropped(node, name, &decls) {
            return;
        }
        if depth > MAX_DEPTH {
            self.text(fmt, &all_text(node));
            return;
        }
        // El signo que Word escribe delante de cada elemento de lista. En un título numerado se queda.
        if value(&decls, "mso-list").is_some_and(|v| v.starts_with("ignore"))
            && let Some((_, marker)) = &mut self.item
        {
            marker.push_str(&all_text(node));
            return;
        }
        match name {
            "img" => self.images += 1,
            "br" => {
                // El de un salto de página no es un salto de línea.
                if value(&decls, "page-break-before").is_none() {
                    self.line.push(Inline::Break);
                }
            }
            "ul" | "ol" => self.list(node, name == "ol", fmt, depth),
            "table" => self.table(node, fmt, depth),
            _ if BLOCKS.contains(&name) => self.block(node, name, &decls, fmt, depth),
            _ => {
                let inner = format_of(node, name, &decls, fmt);
                self.children(node, &inner, depth);
            }
        }
    }

    fn block(&mut self, node: &Handle, name: &str, decls: &[(String, String)], fmt: &Fmt, depth: usize) {
        self.flush();
        let was = (self.tag, self.align, self.pre, self.item.take());
        if let Some(h) = HEADINGS.iter().find(|h| **h == name) {
            self.tag = h;
        } else if name == "p" {
            let title = attr(node, "class").is_some_and(|c| c.split_whitespace().any(|c| c == "MsoTitle"));
            self.tag = if title { "h1" } else { "p" };
            self.item = list_level(decls).map(|level| (level, String::new()));
        }
        if let Some(align) = align_of(node, name, decls) {
            self.align = align;
        }
        self.pre |= name == "pre";
        let inner = format_of(node, name, decls, fmt);
        self.children(node, &inner, depth);
        self.flush();
        (self.tag, self.align, self.pre, self.item) = was;
    }

    /// Acaba el párrafo en curso. Si está vacío, no queda nada de él.
    fn flush(&mut self) {
        let html = write_line(std::mem::take(&mut self.line));
        if html.is_empty() {
            return;
        }
        let align = self.align;
        self.blocks.push(match &mut self.item {
            Some((level, marker)) => Block::Item { level: *level, marker: std::mem::take(marker), align, html },
            None => Block::Para { tag: self.tag, align, html },
        });
    }

    fn finish(&mut self) -> Vec<Block> {
        self.flush();
        join_items(std::mem::take(&mut self.blocks))
    }

    /// Lo de dentro de una celda o de un elemento de lista, aparte.
    fn inside(&mut self, nodes: &[Handle], align: Option<Align>, fmt: &Fmt, depth: usize) -> Vec<Block> {
        let mut w = Walker { align, ..Walker::default() };
        for n in nodes {
            w.node(n, fmt, depth + 1);
        }
        let blocks = w.finish();
        self.images += w.images;
        blocks
    }

    fn list(&mut self, node: &Handle, ordered: bool, fmt: &Fmt, depth: usize) {
        self.flush();
        let start = attr(node, "start").and_then(|s| s.parse().ok()).filter(|_| ordered).unwrap_or(1);
        let mut items: Vec<Vec<Block>> = Vec::new();
        for child in node.children.borrow().iter() {
            let name = name_of(child).unwrap_or("");
            let decls = declarations(child);
            if !name.is_empty() && dropped(child, name, &decls) {
                continue;
            }
            let inner = format_of(child, name, &decls, fmt);
            let blocks = if name == "li" {
                self.inside(&child.children.borrow(), align_of(child, name, &decls).unwrap_or(self.align), &inner, depth + 1)
            } else {
                self.inside(std::slice::from_ref(child), self.align, fmt, depth)
            };
            // Una lista suelta entre los elementos (o sola en el suyo) es del elemento anterior.
            let nested = !blocks.is_empty() && blocks.iter().all(|b| matches!(b, Block::List(_)));
            match items.last_mut() {
                Some(last) if nested => last.extend(blocks),
                _ if blocks.is_empty() => {}
                _ => items.push(blocks),
            }
        }
        if !items.is_empty() {
            self.blocks.push(Block::List(List { ordered, start, items }));
        }
    }

    fn table(&mut self, node: &Handle, fmt: &Fmt, depth: usize) {
        self.flush();
        let decls = declarations(node);
        let inner = format_of(node, "table", &decls, fmt);
        // La alineación de la tabla es la de la caja, no la de su texto.
        let mut table = Table { head: Vec::new(), body: Vec::new() };
        let mut widths: Vec<Option<(f64, String)>> = Vec::new();   // de `<col>`
        let mut hidden: Vec<Option<(f64, String)>> = Vec::new();   // de la fila oculta de Word
        let mut groups: Vec<(Handle, bool)> = Vec::new();
        for child in node.children.borrow().iter() {
            match name_of(child) {
                Some("caption") => self.node(child, &inner, depth + 1),
                Some("colgroup") => {
                    for col in child.children.borrow().iter().filter(|c| name_of(c) == Some("col")) {
                        let span = number(col, "span");
                        widths.extend(std::iter::repeat_n(width_of(col), span));
                    }
                }
                Some(name @ ("thead" | "tbody" | "tfoot")) => groups.push((child.clone(), name == "thead")),
                _ => {}
            }
        }
        for (group, head) in groups {
            for row in group.children.borrow().iter().filter(|r| name_of(r) == Some("tr")) {
                let cells: Vec<Handle> = row.children.borrow().iter().filter(|c| matches!(name_of(c), Some("td" | "th"))).cloned().collect();
                let row_decls = declarations(row);
                if dropped(row, "tr", &row_decls) {
                    if attr(row, "height").as_deref() == Some("0") {
                        hidden = cells.iter().map(width_of).collect();
                    }
                    continue;
                }
                let align = align_of(row, "tr", &row_decls).flatten();
                let cells: Vec<Cell> = cells.iter().map(|c| self.cell(c, head, align, &inner, depth + 3)).collect();
                if !cells.is_empty() {
                    if head { table.head.push(cells) } else { table.body.push(cells) }
                }
            }
        }
        if table.body.is_empty() {
            table.body = std::mem::take(&mut table.head);
        }
        if table.body.is_empty() {
            return;
        }
        set_widths(&mut table, &widths, &hidden);
        self.blocks.push(Block::Table(table));
    }

    fn cell(&mut self, node: &Handle, head: bool, align: Option<Align>, fmt: &Fmt, depth: usize) -> Cell {
        let name = name_of(node).unwrap_or("td").to_string();
        let decls = declarations(node);
        let inner = format_of(node, &name, &decls, fmt);
        let align = align_of(node, &name, &decls).unwrap_or(align);
        let mut blocks = self.inside(&node.children.borrow(), align, &inner, depth);
        // Si todo va alineado igual, lo dice la celda.
        let own = |b: &Block| match b {
            Block::Para { align, .. } => Some(*align),
            _ => None,
        };
        let shared = blocks.first().and_then(own).filter(|a| blocks.iter().all(|b| own(b) == Some(*a))).flatten();
        if shared.is_some() {
            for b in &mut blocks {
                if let Block::Para { align, .. } = b {
                    *align = None;
                }
            }
        }
        Cell {
            th: head || name == "th",
            colspan: number(node, "colspan"),
            rowspan: number(node, "rowspan"),
            align: shared,
            width: width_of(node),
            percent: None,
            blocks,
        }
    }
}

/// Un atributo que cuenta columnas o filas.
fn number(node: &Handle, key: &str) -> usize {
    attr(node, key).and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).clamp(1, 1000)
}

/// El ancho de una celda o de una columna: el de su estilo o el de su atributo.
fn width_of(node: &Handle) -> Option<(f64, String)> {
    let decls = declarations(node);
    let read = |v: &str| {
        let at = v.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(v.len());
        let n: f64 = v[..at].parse().ok()?;
        let unit = v[at..].trim();
        (n > 0.0 && n.is_finite()).then(|| (n, if unit.is_empty() { "px".to_string() } else { unit.to_string() }))
    };
    value(&decls, "width").and_then(read).or_else(|| attr(node, "width").and_then(|w| read(&w)))
}

/// Los anchos, en tanto por ciento, en la primera fila sin celdas combinadas; solo si se conocen todos.
fn set_widths(table: &mut Table, cols: &[Option<(f64, String)>], hidden: &[Option<(f64, String)>]) {
    let rows = || table.head.iter().chain(&table.body);
    let count = rows().map(|r| r.iter().map(|c| c.colspan).sum::<usize>()).max().unwrap_or(0);
    let plain = |r: &[Cell]| r.len() == count && r.iter().all(|c| c.colspan == 1 && c.rowspan == 1);
    if count < 2 {
        return;
    }
    let percents = |list: &[Option<(f64, String)>]| -> Option<Vec<u32>> {
        let list: Vec<&(f64, String)> = list.iter().map(Option::as_ref).collect::<Option<_>>()?;
        if list.len() != count || list.iter().any(|w| w.1 != list[0].1) {
            return None;
        }
        let total: f64 = list.iter().map(|w| w.0).sum();
        // Se redondea lo acumulado: así suman siempre cien.
        let (mut sum, mut last) = (0.0, 0);
        let out: Vec<u32> = list
            .iter()
            .map(|w| {
                sum += w.0;
                let now = (sum / total * 100.0).round() as u32;
                let p = now - last;
                last = now;
                p
            })
            .collect();
        out.iter().all(|p| *p > 0).then_some(out)
    };
    let written: Vec<Option<(f64, String)>> = rows().find(|r| plain(r)).map(|r| r.iter().map(|c| c.width.clone()).collect()).unwrap_or_default();
    let Some(found) = percents(cols).or_else(|| percents(hidden)).or_else(|| percents(&written)) else { return };
    if let Some(row) = table.head.iter_mut().chain(&mut table.body).find(|r| plain(r)) {
        for (cell, p) in row.iter_mut().zip(found) {
            cell.percent = Some(p);
        }
    }
}

// ---------- Listas de Word ----------

/// Qué dice el signo de un elemento de lista: `None`, una viñeta; si no, su número, si se sabe.
/// Una letra solo numera con su punto o su paréntesis: la «o» suelta es una viñeta.
fn ordinal(marker: &str, previous: &str) -> Option<Option<usize>> {
    let core = |m: &str| m.trim_matches(|c: char| c.is_whitespace() || matches!(c, '.' | ')' | '(')).to_lowercase();
    let m = core(marker);
    let last = m.rsplit('.').next().unwrap_or("");
    if let Ok(n) = last.parse::<usize>() {
        return Some(Some(n));
    }
    let closed = marker.trim().ends_with(['.', ')']);
    if !closed || m.is_empty() || !m.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    // La «i» es el uno romano, salvo que siga a la «h».
    Some((m == "a" || (m == "i" && core(previous) != "h")).then_some(1))
}

fn join_items(blocks: Vec<Block>) -> Vec<Block> {
    let mut out = Vec::new();
    let mut run: Vec<(usize, String, Block)> = Vec::new();
    let close = |run: &mut Vec<(usize, String, Block)>, out: &mut Vec<Block>| {
        let mut items = std::mem::take(run).into_iter().peekable();
        while let Some((level, ..)) = items.peek() {
            let level = *level;
            out.push(Block::List(build_list(&mut items, level)));
        }
    };
    for b in blocks {
        match b {
            Block::Item { level, marker, align, html } => run.push((level, marker, Block::Para { tag: "p", align, html })),
            other => {
                close(&mut run, &mut out);
                out.push(other);
            }
        }
    }
    close(&mut run, &mut out);
    out
}

/// La lista del nivel `level` que empieza en el primero de `items`, con las de dentro.
fn build_list(items: &mut std::iter::Peekable<std::vec::IntoIter<(usize, String, Block)>>, level: usize) -> List {
    let mut list = List { ordered: false, start: 1, items: Vec::new() };
    let mut previous = String::new();
    while let Some((at, marker, _)) = items.peek() {
        let at = *at;
        if at < level {
            break;
        }
        if at > level && !list.items.is_empty() {
            let inner = build_list(items, at);
            list.items.last_mut().expect("no está vacía").push(Block::List(inner));
            continue;
        }
        let number = ordinal(marker, &previous);
        if list.items.is_empty() {
            list.ordered = number.is_some();
            list.start = number.flatten().unwrap_or(1);
        } else if number.is_some() != list.ordered || number == Some(Some(1)) {
            break;   // otra lista: cambia de clase o vuelve a empezar
        }
        let (_, marker, block) = items.next().expect("se acaba de mirar");
        previous = marker;
        list.items.push(vec![block]);
    }
    list
}

// ---------- Escribir ----------

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\u{a0}', "&nbsp;")
}

/// El interior de un párrafo: los blancos seguidos son uno, y los de los extremos, con sus saltos, se quitan.
fn write_line(line: Vec<Inline>) -> String {
    let mut parts: Vec<Inline> = Vec::new();
    // Un espacio pendiente se escribe con lo que lo sigue: así no quedan al final ni antes de un salto.
    let mut gap: Option<(Fmt, bool)> = None;
    for piece in line {
        let (fmt, text) = match piece {
            Inline::Break => {
                gap = None;
                if !parts.is_empty() {
                    parts.push(Inline::Break);
                }
                continue;
            }
            Inline::Text(fmt, text) => (fmt, text),
        };
        let mut run = String::new();
        for c in text.chars() {
            if c.is_ascii_whitespace() || c == '\u{a0}' {
                // Uno duro y solo sigue siendo duro; con otros al lado, es un espacio.
                gap = Some(match gap.take() {
                    None => (fmt.clone(), c == '\u{a0}'),
                    Some((f, _)) => (f, false),
                });
                continue;
            }
            if c.is_control() {
                continue;
            }
            if let Some((f, hard)) = gap.take()
                && matches!(parts.last(), Some(Inline::Text(..)))  | !run.is_empty()
            {
                let space = if hard { '\u{a0}' } else { ' ' };
                if f == fmt || !run.is_empty() {
                    run.push(space);
                } else {
                    parts.push(Inline::Text(f, space.to_string()));
                }
            }
            run.push(c);
        }
        if !run.is_empty() {
            parts.push(Inline::Text(fmt, run));
        }
    }
    while matches!(parts.last(), Some(Inline::Break)) {
        parts.pop();
    }

    let mut out = String::new();
    let mut open: Vec<(&str, String)> = Vec::new();
    for part in parts {
        let Inline::Text(fmt, text) = part else {
            out.push_str("<br>");
            continue;
        };
        let mut want: Vec<(&str, String)> = Vec::new();
        if let Some(href) = &fmt.link {
            want.push(("a", format!("<a href=\"{}\">", escape(href))));
        }
        for (on, tag) in [(fmt.strong, "strong"), (fmt.em, "em"), (fmt.underline, "u"), (fmt.strike, "s"), (fmt.sub, "sub"), (fmt.sup, "sup")] {
            if on {
                want.push((tag, format!("<{tag}>")));
            }
        }
        let same = open.iter().zip(&want).take_while(|(a, b)| a == b).count();
        for (tag, _) in open.drain(same..).rev() {
            out.push_str(&format!("</{tag}>"));
        }
        for (tag, raw) in want.drain(same..) {
            out.push_str(&raw);
            open.push((tag, raw));
        }
        out.push_str(&escape(&text));
    }
    for (tag, _) in open.iter().rev() {
        out.push_str(&format!("</{tag}>"));
    }
    out
}

/// El atributo `style` de una alineación y un ancho, con su espacio delante.
fn style(align: Option<Align>, percent: Option<u32>) -> String {
    let mut parts = Vec::new();
    if let Some(a) = align {
        parts.push(format!("text-align:{}", match a {
            Align::Center => "center",
            Align::Right => "right",
            Align::Justify => "justify",
        }));
    }
    if let Some(p) = percent {
        parts.push(format!("width:{p}%"));
    }
    if parts.is_empty() { String::new() } else { format!(" style=\"{}\"", parts.join(";")) }
}

fn write_blocks(out: &mut String, blocks: &[Block], indent: usize) {
    let pad = "  ".repeat(indent);
    for b in blocks {
        match b {
            Block::Para { tag, align, html } => out.push_str(&format!("{pad}<{tag}{}>{html}</{tag}>\n", style(*align, None))),
            Block::Item { html, .. } => out.push_str(&format!("{pad}<p>{html}</p>\n")),
            Block::List(l) => write_list(out, l, indent),
            Block::Table(t) => {
                out.push_str(&format!("{pad}<table>\n"));
                for (tag, rows) in [("thead", &t.head), ("tbody", &t.body)] {
                    if rows.is_empty() {
                        continue;
                    }
                    out.push_str(&format!("{pad}  <{tag}>\n"));
                    for row in rows {
                        write_row(out, row, indent + 2);
                    }
                    out.push_str(&format!("{pad}  </{tag}>\n"));
                }
                out.push_str(&format!("{pad}</table>\n"));
            }
        }
    }
}

fn write_list(out: &mut String, list: &List, indent: usize) {
    let pad = "  ".repeat(indent);
    let tag = if list.ordered { "ol" } else { "ul" };
    let start = if list.ordered && list.start != 1 { format!(" start=\"{}\"", list.start) } else { String::new() };
    out.push_str(&format!("{pad}<{tag}{start}>\n"));
    for item in &list.items {
        // El texto, sin párrafo si es uno solo, y detrás las listas de dentro.
        let (first, rest) = match item.split_first() {
            Some((Block::Para { tag: "p", align, html }, rest)) if rest.iter().all(|b| matches!(b, Block::List(_))) => {
                (format!("<li{}>{html}", style(*align, None)), rest)
            }
            _ => ("<li>".to_string(), &item[..]),
        };
        out.push_str(&format!("{pad}  {first}"));
        if !rest.is_empty() {
            out.push('\n');
            write_blocks(out, rest, indent + 2);
            out.push_str(&format!("{pad}  "));
        }
        out.push_str("</li>\n");
    }
    out.push_str(&format!("{pad}</{tag}>\n"));
}

fn write_row(out: &mut String, row: &[Cell], indent: usize) {
    let pad = "  ".repeat(indent);
    // Una celda es sencilla si está vacía o es un solo párrafo; con todas así, la fila va en una línea.
    let simple = |c: &Cell| match c.blocks.as_slice() {
        [] => Some(String::new()),
        [Block::Para { tag: "p", align: None, html }] => Some(html.clone()),
        _ => None,
    };
    let one_line = row.iter().all(|c| simple(c).is_some());
    out.push_str(&format!("{pad}<tr>"));
    for c in row {
        let tag = if c.th { "th" } else { "td" };
        if !one_line {
            out.push_str(&format!("\n{pad}  "));
        }
        out.push_str(&format!("<{tag}"));
        for (key, n) in [("colspan", c.colspan), ("rowspan", c.rowspan)] {
            if n > 1 {
                out.push_str(&format!(" {key}=\"{n}\""));
            }
        }
        out.push_str(&format!("{}>", style(c.align, c.percent)));
        match simple(c) {
            Some(html) => out.push_str(&html),
            None => {
                out.push('\n');
                write_blocks(out, &c.blocks, indent + 2);
                out.push_str(&format!("{pad}  "));
            }
        }
        out.push_str(&format!("</{tag}>"));
    }
    if !one_line {
        out.push_str(&format!("\n{pad}"));
    }
    out.push_str("</tr>\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn html(src: &str) -> String {
        convert(src).html
    }

    const WORD: &str = r#"<html xmlns:o="urn:schemas-microsoft-com:office:office"><head><meta name=Generator content="x"><style>p.MsoNormal{mso-style-parent:"";margin:0}</style></head><body lang=EN-IN><!--StartFragment-->
<p class=MsoTitle>Annual report<o:p></o:p></p>
<h2 style='mso-line-height-rule:exactly'><span lang=EN-US style='font-size:16.0pt'>Sports
Day<o:p></o:p></span></h2>
<p class=MsoNormal align=center style='text-align:center'><b><span style='color:red'>CLASS A</span></b><o:p></o:p></p>
<p class=MsoNormal><span style='mso-spacerun:yes'>&nbsp; </span>Held on <i>Monday</i> &amp; <u>Tuesday</u>. <a href="https://example.com/?a=1&amp;b=2"><span class=MsoHyperlink style='text-decoration:underline'>More</span></a><o:p></o:p></p>
<p class=MsoNormal><o:p>&nbsp;</o:p></p>
<p class=MsoListParagraphCxSpFirst style='text-indent:-18.0pt;mso-list:l0 level1 lfo1'><![if !supportLists]><span style='font-family:Symbol'><span style='mso-list:Ignore'>·<span style='font:7.0pt "Times New Roman"'>&nbsp;&nbsp; </span></span></span><![endif]>One<o:p></o:p></p>
<p class=MsoListParagraphCxSpMiddle style='mso-list:l0 level2 lfo1'><![if !supportLists]><span style='mso-list:Ignore'>o<span>&nbsp;&nbsp; </span></span><![endif]>Inner <b>bold</b><o:p></o:p></p>
<p class=MsoListParagraphCxSpLast style='mso-list:l0 level1 lfo1'><![if !supportLists]><span style='mso-list:Ignore'>·<span>&nbsp;&nbsp; </span></span><![endif]>Two<o:p></o:p></p>
<table class=MsoTableGrid border=1 cellspacing=0 cellpadding=0 style='border-collapse:collapse;border:none'>
 <tr style='mso-yfti-irow:0'><td width=601 colspan=2 valign=top style='width:450.0pt;border:solid windowtext 1.0pt'><p class=MsoNormal align=center style='text-align:center'><b>RESULT<o:p></o:p></b></p></td></tr>
 <tr><td width=120 valign=top style='width:90.0pt'><p class=MsoNormal>FIRST<o:p></o:p></p></td><td width=480 valign=top style='width:360.0pt'><p class=MsoNormal align=center style='text-align:center'>Name &lt;x&gt;<o:p></o:p></p></td></tr>
</table>
<!--[if gte vml 1]><v:shape id="x"><v:imagedata src="file:///C:/clip.png"/></v:shape><![endif]--><![if !vml]><img width=100 src="file:///C:/clip2.png" v:shapes="x"><![endif]>
<!--EndFragment--></body></html>"#;

    #[test]
    fn a_word_processor_document_becomes_clean_html() {
        let r = convert(WORD);
        assert_eq!(
            r.html,
            r#"<h1>Annual report</h1>
<h2>Sports Day</h2>
<p style="text-align:center"><strong>CLASS A</strong></p>
<p>Held on <em>Monday</em> &amp; <u>Tuesday</u>. <a href="https://example.com/?a=1&amp;b=2">More</a></p>
<ul>
  <li>One
    <ul>
      <li>Inner <strong>bold</strong></li>
    </ul>
  </li>
  <li>Two</li>
</ul>
<table>
  <tbody>
    <tr><td colspan="2" style="text-align:center"><strong>RESULT</strong></td></tr>
    <tr><td style="width:20%">FIRST</td><td style="text-align:center;width:80%">Name &lt;x&gt;</td></tr>
  </tbody>
</table>"#
        );
        assert_eq!(r.images, 1);
    }

    /// Elementos de lista de Word: nivel, signo y texto.
    fn items(list: &[(usize, &str, &str)]) -> String {
        list.iter()
            .map(|(level, mark, text)| {
                if *level == 0 {
                    return format!("<p class=MsoNormal>{text}</p>");
                }
                format!("<p class=MsoListParagraph style='mso-list:l1 level{level} lfo3'><![if !supportLists]><span style='mso-list:Ignore'>{mark}<span>&nbsp; </span></span><![endif]>{text}</p>\n")
            })
            .collect()
    }
    /// Sin saltos ni sangrías, para comparar de un vistazo.
    fn flat(src: &str) -> String {
        html(src).lines().map(str::trim).collect()
    }

    #[test]
    fn numbered_lists_keep_their_levels_and_their_start() {
        assert_eq!(flat(&items(&[(1, "1.", "a"), (2, "a.", "b"), (2, "b.", "c"), (3, "i.", "d"), (1, "2.", "e")])),
            "<ol><li>a<ol><li>b</li><li>c<ol><li>d</li></ol></li></ol></li><li>e</li></ol>");
        assert_eq!(flat(&items(&[(1, "1)", "a"), (0, "", "medio"), (1, "2)", "b")])), "<ol><li>a</li></ol><p>medio</p><ol start=\"2\"><li>b</li></ol>");
        // Dos listas seguidas: la segunda vuelve a empezar, o cambia de clase.
        assert_eq!(flat(&items(&[(1, "1.", "a"), (1, "2.", "b"), (1, "1.", "c"), (1, "·", "d")])),
            "<ol><li>a</li><li>b</li></ol><ol><li>c</li></ol><ul><li>d</li></ul>");
        // La «i» que sigue a la «h» no vuelve a empezar, y una «o» suelta es una viñeta.
        assert_eq!(flat(&items(&[(1, "h.", "a"), (1, "i.", "b")])), "<ol><li>a</li><li>b</li></ol>");
        assert_eq!(flat(&items(&[(1, "o", "a"), (1, "§", "b")])), "<ul><li>a</li><li>b</li></ul>");
        assert_eq!(flat(&items(&[(1, "1.1.", "a"), (1, "1.2.", "b")])), "<ol><li>a</li><li>b</li></ol>");
        // Empieza hondo y sale: no se pierde nada.
        assert_eq!(flat(&items(&[(3, "·", "a"), (1, "·", "b")])), "<ul><li>a</li></ul><ul><li>b</li></ul>");
        // Un título numerado sigue siendo título, con su número.
        assert_eq!(html("<h1 style='mso-list:l0 level1 lfo1'><span style='mso-list:Ignore'>1.<span>&nbsp; </span></span>Uno</h1>"), "<h1>1. Uno</h1>");
    }

    #[test]
    fn html_lists_nest_wherever_the_inner_one_is() {
        let want = "<ul><li>a<ol start=\"3\"><li>b</li></ol></li><li>c</li></ul>";
        assert_eq!(flat("<ul><li><p>a</p><ol start=3><li><p>b</p></li></ol></li><li>c</li></ul>"), want);
        assert_eq!(flat("<ul><li>a</li><ol start=3><li>b</li></ol><li>c</li><li> </li></ul>"), want);
        assert_eq!(flat("<ul><li>a</li><li style='list-style:none'><ol start=3><li>b</li></ol></li><li>c</li></ul>"), want);
        assert_eq!(flat("<ul><li><p>a</p><p>b</p></li></ul>"), "<ul><li><p>a</p><p>b</p></li></ul>");
    }

    #[test]
    fn online_documents_and_web_pages_keep_only_their_structure() {
        assert_eq!(
            html(r#"<meta charset="utf-8"><b style="font-weight:normal;" id="docs-internal-guid-1"><h1 dir="ltr"><span style="font-weight:400;white-space:pre-wrap;">Uno</span></h1><p dir="ltr"><span style="font-weight:700;font-style:italic;">dos</span><span style="font-weight:400;"> tres</span></p><br><p><span style="text-decoration:line-through">x</span><span style="vertical-align:super">2</span></p></b><br class="Apple-interchange-newline">"#),
            "<h1>Uno</h1>\n<p><strong><em>dos</em></strong> tres</p>\n<p><s>x</s><sup>2</sup></p>"
        );
        assert_eq!(
            html(r#"<div class="card" id="x" onclick="y()"><div>uno<br>dos<br><br></div><blockquote>tres</blockquote><button>cuatro</button> cinco<pre>a
  b</pre></div>"#),
            "<p>uno<br>dos</p>\n<p>tres</p>\n<p>cuatro cinco</p>\n<p>a<br>b</p>"
        );
        assert_eq!(html("parte de <b>una</b> frase"), "<p>parte de <strong>una</strong> frase</p>");
        assert_eq!(html("<b>a</b><b>b</b> <b>c</b>&nbsp;d"), "<p><strong>ab</strong> <strong>c</strong>&nbsp;d</p>");
    }

    #[test]
    fn tables_keep_headers_spans_and_widths() {
        // Las columnas de una hoja de cálculo o de un documento en línea.
        assert_eq!(
            flat(r#"<table><colgroup><col width="100"><col width="200"><col width="100"></colgroup><thead><tr><td>A</td><td>B</td><td>C</td></tr></thead><tbody><tr><td rowspan=2>1</td><td>2</td><td align=right>3</td></tr><tr><td colspan=2></td></tr></tbody></table>"#),
            r#"<table><thead><tr><th style="width:25%">A</th><th style="width:50%">B</th><th style="width:25%">C</th></tr></thead><tbody><tr><td rowspan="2">1</td><td>2</td><td style="text-align:right">3</td></tr><tr><td colspan="2"></td></tr></tbody></table>"#
        );
        // La fila oculta de Word da los anchos y no se ve.
        assert_eq!(
            flat("<table><tr><td>a</td><td>b</td></tr><![if !supportMisalignedColumns]><tr height=0><td width=30></td><td width=10></td></tr><![endif]></table>"),
            r#"<table><tbody><tr><td style="width:75%">a</td><td style="width:25%">b</td></tr></tbody></table>"#
        );
        // Falta uno, o las unidades no son las mismas: sin anchos.
        assert!(!html("<table><tr><td width=10>a</td><td>b</td></tr></table>").contains("width"));
        assert!(!html("<table><tr><td width=10>a</td><td width='5%'>b</td></tr></table>").contains("width"));
        assert_eq!(flat("<table><caption>T</caption><tr><th>a</th><td><p>b</p><p>c</p></td></tr></table>"),
            "<p>T</p><table><tbody><tr><th>a</th><td><p>b</p><p>c</p></td></tr></tbody></table>");
        assert_eq!(flat("<table><tr><td>a<table><tr><td>b</td></tr></table></td></tr></table>"),
            "<table><tbody><tr><td><p>a</p><table><tbody><tr><td>b</td></tr></tbody></table></td></tr></tbody></table>");
        // Una tabla que es toda cabecera, y una sin filas.
        assert_eq!(flat("<table><thead><tr><th>a</th></tr></thead></table>"), "<table><tbody><tr><th>a</th></tr></tbody></table>");
        assert_eq!(html("<table></table>"), "");
    }

    #[test]
    fn dangerous_links_and_code_do_not_pass() {
        for bad in ["javascript:alert(1)", " java\nscript:x", "JAVASCRIPT:x", "data:text/html,x", "file:///C:/a", "vbscript:x", "#_Toc1", "#", "", "java script:x"] {
            assert_eq!(html(&format!("<a href=\"{bad}\">x</a>")), "<p>x</p>", "{bad:?}");
        }
        for good in ["https://a.b/c:d", "mailto:a@b.c", "tel:+34", "pagina.html#x", "/a", "//a.b/", "#parte"] {
            assert_eq!(html(&format!("<a href=\"{good}\">x</a>")), format!("<p><a href=\"{good}\">x</a></p>"));
        }
        assert_eq!(html("<a href='a\"onclick=\"x'>y</a>"), "<p><a href=\"a&quot;onclick=&quot;x\">y</a></p>");
        assert_eq!(html("<script>x()</script><style>p{}</style><svg><text>n</text></svg><p onclick=x>&lt;% y %&gt; \u{1a}</p>"), "<p>&lt;% y %&gt;</p>");
        assert_eq!(convert("<img src=a><picture><img src=b></picture>"), Rich { html: String::new(), images: 2 });
        assert_eq!(convert("  \n<p>&nbsp;</p><br>"), Rich::default());
    }

    #[test]
    fn a_very_deep_document_is_flattened() {
        for tag in ["div", "b", "ul><li", "table><tr><td"] {
            let r = html(&format!("{}fondo", format!("<{tag}>").repeat(3000)));
            assert!(r.contains("fondo"), "{tag}");
        }
    }

    #[test]
    fn at_random_only_known_markup_comes_out_and_no_word_is_lost() {
        const PARTS: &[&str] = &[
            "<p>", "</p>", "<div align=center>", "</div>", "<b>", "</b>", "<span style='font-weight:bold;font-style:italic'>", "</span>", "<ul>", "</ul>",
            "<ol start=4>", "</ol>", "<li>", "</li>", "<table>", "</table>", "<tr>", "<td colspan=2 width=30>", "<th rowspan=3>", "</td>", "<thead>", "<caption>", "<br>",
            "<a href='javascript:x'>", "<a href='b.html' onclick=x>", "</a>", "<img src=x onerror=y>", "<h3 style='text-align:right' id=q>", "</h3>", "< ", "\"", "&",
            "<pre>", "</pre>", "<font color=red>", "<custom-tag x=y>", "<o:p>", "<!-- c -->", "<![if x]>", "<select><option>", "<textarea>", "</textarea>",
            "<p style='mso-list:l0 level2 lfo1'>", "\u{a0}", " ", "\n", "<form action=x>", "<input value=v>", "<center>", "<hr>", "<sub>", "<u>",
        ];
        const ALLOWED: &[&str] = &[
            "p", "br", "h1", "h2", "h3", "h4", "h5", "h6", "strong", "em", "u", "s", "sub", "sup", "a", "ul", "ol", "li", "table", "thead", "tbody", "tr", "td", "th",
        ];
        let mut seed: u32 = 41;
        let mut rnd = |n: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            ((seed >> 8) as usize) % n
        };
        for _ in 0..4000 {
            let (mut src, mut words) = (String::new(), 0);
            for _ in 0..rnd(40) {
                if rnd(3) == 0 {
                    src.push_str(&format!("w{words}w"));
                    words += 1;
                } else {
                    src.push_str(PARTS[rnd(PARTS.len())]);
                }
            }
            let out = html(&src);
            // Leído otra vez, es lo mismo: el lector no tiene que recolocar nada.
            let dom = parse_document(RcDom::default(), ParseOpts::default()).one(format!("<!DOCTYPE html><body>{out}"));
            let (mut stack, mut seen, mut count) = (vec![dom.document.clone()], String::new(), 0);
            while let Some(n) = stack.pop() {
                match &n.data {
                    NodeData::Text { contents } => seen.push_str(&contents.borrow()),
                    NodeData::Element { name, attrs, .. } if !matches!(&*name.local, "html" | "head" | "body") => {
                        count += 1;
                        assert!(ALLOWED.contains(&&*name.local), "{} en {out}\n{src}", name.local);
                        for a in attrs.borrow().iter() {
                            let ok = match &*a.name.local {
                                "href" => &*name.local == "a" && &*a.value == "b.html",
                                "style" => a.value.split(';').all(|d| d.starts_with("text-align:") || d.starts_with("width:")),
                                "colspan" | "rowspan" | "start" => a.value.parse::<usize>().is_ok(),
                                _ => false,
                            };
                            assert!(ok, "{}={} en {out}", a.name.local, a.value);
                        }
                    }
                    _ => {}
                }
                stack.extend(n.children.borrow().iter().rev().cloned());
            }
            let opened = out.match_indices('<').filter(|(i, _)| !out[i + 1..].starts_with('/')).count();
            assert_eq!(count, opened, "el lector recoloca: {out}\n{src}");
            let found: Vec<&str> = seen.split('w').filter(|w| !w.is_empty() && w.chars().all(|c| c.is_ascii_digit())).collect();
            let mut sorted: Vec<usize> = found.iter().map(|w| w.parse().unwrap()).collect();
            sorted.sort_unstable();
            assert_eq!(sorted, (0..words).collect::<Vec<_>>(), "{src}\n{out}");
        }
    }
}
