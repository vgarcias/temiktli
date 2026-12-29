//! Páginas de servidor (`.aspx`, `.ascx`, `.master`): antes de que html5ever lea el texto,
//! los bloques `<% … %>` y las etiquetas de servidor (`<asp:…>`) se tapan con marcas inertes
//! del mismo largo en bytes. Es un escáner a mano sobre los bytes; todo lo que reconoce
//! empieza y acaba en un carácter ASCII, así que los rangos caen siempre en frontera de
//! carácter y lo tapado sigue siendo UTF-8 válido.

use html5ever::serialize::{AttrRef, Serialize, Serializer, TraversalScope};
use html5ever::QualName;
use markup5ever_rcdom::{Handle, NodeData};
use std::collections::VecDeque;
use std::io;
use std::ops::Range;

/// Extensiones (en minúsculas) de las páginas de servidor.
pub const SERVER_PAGE_EXTS: &[&str] = &["aspx", "ascx", "master"];

/// Cómo se lee un archivo: HTML a secas o página de servidor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Dialect {
    #[default]
    Html,
    Server,
}

impl Dialect {
    /// El dialecto que corresponde a una ruta, por su extensión y sin distinguir mayúsculas.
    pub fn of_path(path: &str) -> Dialect {
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
        match name.rsplit_once('.') {
            Some((_, ext)) if SERVER_PAGE_EXTS.iter().any(|e| e.eq_ignore_ascii_case(ext)) => Dialect::Server,
            _ => Dialect::Html,
        }
    }
}

/// Carácter de relleno de lo tapado (1 byte en UTF-8).
pub(crate) const FILL: char = '\u{1a}';
const FILL_BYTE: u8 = 0x1a;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Open,
    Close,
    SelfClosed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PieceKind {
    /// Bloque en contenido normal: se escribe `<!` + relleno + `>`.
    Block,
    /// Bloque donde un comentario no vale (dentro de una etiqueta, de un comentario o de
    /// un elemento de texto crudo): solo relleno.
    Inline,
    /// Etiqueta de servidor entera (`<!` + relleno + `>`); nombre en minúsculas, con prefijo.
    Tag { name: String, role: Role },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Piece {
    pub range: Range<usize>,
    pub kind: PieceKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Covered {
    pub text: String,
    /// En el orden en que aparecen en el texto.
    pub pieces: Vec<Piece>,
}

/// Los elementos HTML que existen: el estándar vivo y los obsoletos que los navegadores aún
/// reconocen. Cualquier otro nombre, sin guion, dentro de un control de servidor abierto, es
/// otro control de servidor (`<ItemTemplate>`).
const KNOWN_ELEMENTS: &[&str] = &[
    // Estándar vivo.
    "a", "abbr", "address", "area", "article", "aside", "audio", "b", "base", "bdi", "bdo", "blockquote", "body", "br",
    "button", "canvas", "caption", "cite", "code", "col", "colgroup", "data", "datalist", "dd", "del", "details", "dfn",
    "dialog", "div", "dl", "dt", "em", "embed", "fencedframe", "fieldset", "figcaption", "figure", "footer", "form", "h1",
    "h2", "h3", "h4", "h5", "h6", "head", "header", "hgroup", "hr", "html", "i", "iframe", "img", "input", "ins", "kbd",
    "label", "legend", "li", "link", "main", "map", "mark", "math", "menu", "meta", "meter", "nav", "noscript", "object",
    "ol", "optgroup", "option", "output", "p", "param", "picture", "pre", "progress", "q", "rp", "rt", "ruby", "s",
    "samp", "script", "search", "section", "select", "selectedcontent", "slot", "small", "source", "span", "strong",
    "style", "sub", "summary", "sup", "svg", "table", "tbody", "td", "template", "textarea", "tfoot", "th", "thead",
    "time", "title", "tr", "track", "u", "ul", "var", "video", "wbr",
    // Obsoletos.
    "acronym", "applet", "basefont", "bgsound", "big", "blink", "center", "dir", "font", "frame", "frameset", "image",
    "isindex", "keygen", "listing", "marquee", "menuitem", "multicol", "nextid", "nobr", "noembed", "noframes",
    "plaintext", "rb", "rtc", "spacer", "strike", "tt", "xmp",
];

/// Elementos cuyo contenido html5ever lee como texto (los scripts están activados).
const RAW_TEXT_ELEMENTS: &[&str] =
    &["script", "style", "title", "textarea", "xmp", "iframe", "noembed", "noframes", "noscript", "plaintext"];

fn is_known_element(name: &str) -> bool {
    KNOWN_ELEMENTS.contains(&name)
}

fn is_blank(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0c)
}

/// Dónde acaba (sin incluirlo) el bloque que empieza en `i`, donde hay un `<%`: en el primer
/// `%>`, o en el primer `--%>` si empieza por `<%--`. `None` si no se cierra.
fn block_end(b: &[u8], i: usize) -> Option<usize> {
    let (from, close): (usize, &[u8]) =
        if b[i..].starts_with(b"<%--") { (i + 4, b"--%>") } else { (i + 2, b"%>") };
    let at = b[from..].windows(close.len()).position(|w| w == close)?;
    Some(from + at + close.len())
}

/// Resultado del escaneo: lo tapado y lo que `outside_regions` necesita saber.
struct Scan {
    text: String,
    pieces: Vec<Piece>,
    /// Rangos de cada `asp:content` de nivel superior, de su apertura a su cierre.
    regions: Vec<Range<usize>>,
    /// Hay una etiqueta `<html` escrita (en contenido normal).
    html_tag: bool,
}

struct Scanner<'a> {
    b: &'a [u8],
    out: Vec<u8>,
    pieces: Vec<Piece>,
    /// Nombres de las etiquetas de servidor abiertas.
    stack: Vec<String>,
    regions: Vec<Range<usize>>,
    /// Dónde empezó el `asp:content` de nivel superior que sigue abierto.
    region_start: Option<usize>,
    /// Cuántos `<svg>` / `<math>` hay abiertos.
    foreign: usize,
    html_tag: bool,
    /// Un bloque sin cerrar se tapa hasta el final del texto en vez de rechazar todo. Solo
    /// para mostrar: lo tapado así no se localiza ni se edita.
    lenient: bool,
}

impl<'a> Scanner<'a> {
    /// Dónde acaba el bloque que empieza en `i`; con `lenient`, un bloque sin cerrar llega
    /// hasta el final del texto.
    fn block(&self, i: usize) -> Result<usize, ()> {
        match block_end(self.b, i) {
            Some(end) => Ok(end),
            None if self.lenient => Ok(self.b.len()),
            None => Err(()),
        }
    }

    fn at(&self, i: usize, pat: &[u8]) -> bool {
        self.b[i..].starts_with(pat)
    }

    /// Sustituye por relleno todos los bytes del rango salvo los saltos de línea.
    fn fill(&mut self, r: &Range<usize>) {
        for byte in &mut self.out[r.clone()] {
            if *byte != b'\n' && *byte != b'\r' {
                *byte = FILL_BYTE;
            }
        }
    }

    /// Lo tapa como `<` + `lead` + relleno + `>`; el rango mide al menos 3 bytes y acaba en `>`
    /// (si es más corto, solo relleno: pasa con un bloque sin cerrar al final del texto).
    fn mark_with(&mut self, r: &Range<usize>, lead: u8) {
        self.fill(r);
        if r.len() < 3 {
            return;
        }
        self.out[r.start] = b'<';
        self.out[r.start + 1] = lead;
        self.out[r.end - 1] = b'>';
    }

    fn mark(&mut self, r: &Range<usize>) {
        self.mark_with(r, b'!');
    }

    fn inline(&mut self, r: Range<usize>) {
        self.fill(&r);
        self.pieces.push(Piece { range: r, kind: PieceKind::Inline });
    }

    fn run(&mut self) -> Result<(), ()> {
        let n = self.b.len();
        let mut i = 0;
        while i < n {
            if self.b[i] != b'<' {
                i += 1;
                continue;
            }
            if self.at(i, b"<%") {
                let end = self.block(i)?;
                let r = i..end;
                // Un comentario de servidor se marca `<?…>` (el dato empieza por `?`) para que
                // la Revisión lo distinga de un bloque de código: no escribe nada.
                self.mark_with(&r, if self.at(i, b"<%--") { b'?' } else { b'!' });
                self.pieces.push(Piece { range: r, kind: PieceKind::Block });
                i = end;
            } else if self.at(i, b"<!--") {
                i = self.comment(i + 4)?;
            } else if self.at(i, b"<!") || self.at(i, b"<?") {
                i = self.bogus_comment(i + 2)?;
            } else if self.at(i, b"</") {
                i = if self.letter_at(i + 2) { self.end_tag(i)? } else { self.bogus_comment(i + 2)? };
            } else if self.letter_at(i + 1) {
                i = self.start_tag(i)?;
            } else {
                i += 1;
            }
        }
        if let Some(start) = self.region_start.take() {
            // Un `asp:content` sin cierre llega hasta el final del texto.
            self.regions.push(start..n);
        }
        Ok(())
    }

    fn letter_at(&self, i: usize) -> bool {
        self.b.get(i).is_some_and(u8::is_ascii_alphabetic)
    }

    /// Comentario HTML: `from` es lo que sigue a `<!--`. Devuelve dónde sigue el texto.
    fn comment(&mut self, from: usize) -> Result<usize, ()> {
        if self.at(from, b">") {
            return Ok(from + 1);
        }
        if self.at(from, b"->") {
            return Ok(from + 2);
        }
        let n = self.b.len();
        let mut j = from;
        while j < n {
            if self.at(j, b"<%") {
                let end = self.block(j)?;
                self.inline(j..end);
                j = end;
            } else if self.at(j, b"-->") {
                return Ok(j + 3);
            } else if self.at(j, b"--!>") {
                return Ok(j + 4);
            } else {
                j += 1;
            }
        }
        Ok(n)
    }

    /// `<!doctype …>`, `<?…>` y similares: hasta el primer `>`.
    fn bogus_comment(&mut self, from: usize) -> Result<usize, ()> {
        let n = self.b.len();
        let mut j = from;
        while j < n {
            if self.at(j, b"<%") {
                let end = self.block(j)?;
                self.inline(j..end);
                j = end;
            } else if self.b[j] == b'>' {
                return Ok(j + 1);
            } else {
                j += 1;
            }
        }
        Ok(n)
    }

    /// Nombre de la etiqueta que empieza en `from`: hasta un espacio, `/`, `>` o `<%`.
    fn tag_name(&self, from: usize) -> (String, usize) {
        let mut j = from;
        while j < self.b.len() && !is_blank(self.b[j]) && self.b[j] != b'/' && self.b[j] != b'>' && !self.at(j, b"<%")
        {
            j += 1;
        }
        let name = String::from_utf8_lossy(&self.b[from..j]).to_ascii_lowercase();
        (name, j)
    }

    /// Lee el resto de una etiqueta desde `from` respetando comillas (las de después de `=`)
    /// y bloques. Los bloques que encuentra se anotan en `blocks`. `Ok(None)`: el texto se
    /// acaba antes de su `>`. `Err`: un bloque sin cerrar.
    fn read_tag(&self, from: usize, blocks: &mut Vec<Range<usize>>) -> Result<Option<usize>, ()> {
        let n = self.b.len();
        let mut j = from;
        let mut last = 0u8; // último byte significativo, para saber si una comilla abre un valor
        while j < n {
            if self.at(j, b"<%") {
                let end = self.block(j)?;
                blocks.push(j..end);
                j = end;
                last = b'>';
                continue;
            }
            let c = self.b[j];
            if (c == b'"' || c == b'\'') && last == b'=' {
                j += 1;
                loop {
                    if j >= n {
                        return Ok(None);
                    }
                    if self.at(j, b"<%") {
                        let end = self.block(j)?;
                        blocks.push(j..end);
                        j = end;
                    } else if self.b[j] == c {
                        j += 1;
                        break;
                    } else {
                        j += 1;
                    }
                }
                last = c;
                continue;
            }
            if c == b'>' {
                return Ok(Some(j + 1));
            }
            if !is_blank(c) {
                last = c;
            }
            j += 1;
        }
        Ok(None)
    }

    /// ¿Es el nombre de una etiqueta de servidor, con lo que hay abierto ahora?
    fn is_server(&self, name: &str) -> bool {
        self.foreign == 0
            && (name.contains(':') || (!is_known_element(name) && !name.contains('-') && !self.stack.is_empty()))
    }

    fn start_tag(&mut self, i: usize) -> Result<usize, ()> {
        let (name, name_end) = self.tag_name(i + 1);
        let server = self.is_server(&name);
        let mut blocks = Vec::new();
        let Some(end) = self.read_tag(name_end, &mut blocks)? else {
            // El texto acaba dentro de la etiqueta: una de servidor no se puede tapar.
            return if server { Err(()) } else { self.finish_unclosed(blocks) };
        };
        let self_closed = self.b[end - 2] == b'/';
        if server {
            let r = i..end;
            self.mark(&r);
            let role = if self_closed { Role::SelfClosed } else { Role::Open };
            if role == Role::Open {
                if name == "asp:content" && self.stack.is_empty() {
                    self.region_start = Some(i);
                }
                self.stack.push(name.clone());
            }
            self.pieces.push(Piece { range: r, kind: PieceKind::Tag { name, role } });
            return Ok(end);
        }
        for r in blocks {
            self.inline(r);
        }
        match name.as_str() {
            "html" => self.html_tag = true,
            "svg" | "math" if !self.self_closed_at(end) => self.foreign += 1,
            _ => {}
        }
        if self.foreign == 0 && RAW_TEXT_ELEMENTS.contains(&name.as_str()) {
            return self.raw_text(end, &name);
        }
        Ok(end)
    }

    /// ¿Acaba en `/>` la etiqueta que termina justo antes de `end`?
    fn self_closed_at(&self, end: usize) -> bool {
        end >= 2 && self.b[end - 2] == b'/'
    }

    /// Etiqueta HTML a la que le falta el `>`: lo anotado dentro se tapa y el texto se acaba.
    fn finish_unclosed(&mut self, blocks: Vec<Range<usize>>) -> Result<usize, ()> {
        for r in blocks {
            self.inline(r);
        }
        Ok(self.b.len())
    }

    fn end_tag(&mut self, i: usize) -> Result<usize, ()> {
        let (name, name_end) = self.tag_name(i + 2);
        let server = self.is_server(&name);
        let mut blocks = Vec::new();
        let Some(end) = self.read_tag(name_end, &mut blocks)? else {
            return if server { Err(()) } else { self.finish_unclosed(blocks) };
        };
        if server {
            let r = i..end;
            self.mark(&r);
            // Desapila hasta su apertura; un cierre sin apertura no toca la pila.
            if let Some(at) = self.stack.iter().rposition(|s| *s == name) {
                self.stack.truncate(at);
                if at == 0
                    && let Some(start) = self.region_start.take()
                {
                    self.regions.push(start..end);
                }
            }
            self.pieces.push(Piece { range: r, kind: PieceKind::Tag { name, role: Role::Close } });
            return Ok(end);
        }
        for r in blocks {
            self.inline(r);
        }
        if matches!(name.as_str(), "svg" | "math") {
            self.foreign = self.foreign.saturating_sub(1);
        }
        Ok(end)
    }

    /// Contenido de un elemento de texto crudo que empieza en `from`: solo se ven los bloques.
    /// Devuelve dónde empieza su cierre (o el final del texto).
    fn raw_text(&mut self, from: usize, name: &str) -> Result<usize, ()> {
        let n = self.b.len();
        let mut j = from;
        while j < n {
            if self.at(j, b"<%") {
                let end = self.block(j)?;
                self.inline(j..end);
                j = end;
            } else if self.b[j] == b'<' && name != "plaintext" && self.closes(j + 1, name) {
                return Ok(j);
            } else {
                j += 1;
            }
        }
        Ok(n)
    }

    /// ¿Hay en `at` un `/nombre` que cierra el elemento (seguido de espacio, `/`, `>` o el final)?
    fn closes(&self, at: usize, name: &str) -> bool {
        let nb = name.as_bytes();
        self.b.get(at) == Some(&b'/')
            && self.b.get(at + 1..at + 1 + nb.len()).is_some_and(|s| s.eq_ignore_ascii_case(nb))
            && self.b.get(at + 1 + nb.len()).is_none_or(|&c| is_blank(c) || c == b'/' || c == b'>')
    }
}

fn scan(src: &str) -> Option<Scan> {
    scan_in(src, false)
}

fn scan_in(src: &str, lenient: bool) -> Option<Scan> {
    if src.contains(FILL) {
        return None;
    }
    let mut s = Scanner {
        b: src.as_bytes(),
        out: src.as_bytes().to_vec(),
        pieces: Vec::new(),
        stack: Vec::new(),
        regions: Vec::new(),
        region_start: None,
        foreign: 0,
        html_tag: false,
        lenient,
    };
    s.run().ok()?;
    Some(Scan { text: String::from_utf8(s.out).ok()?, pieces: s.pieces, regions: s.regions, html_tag: s.html_tag })
}

/// Tapa los bloques y las etiquetas de servidor con marcas del mismo largo en bytes (los
/// `\n` y `\r` se quedan donde estaban). `None` si el texto ya contiene el relleno o tiene
/// un bloque o una etiqueta de servidor sin cerrar.
pub(crate) fn cover(src: &str) -> Option<Covered> {
    let s = scan(src)?;
    Some(Covered { text: s.text, pieces: s.pieces })
}

/// Como `cover`, pero un bloque `<%` sin cerrar se tapa hasta el final del texto. Es para
/// mostrar una página que no se puede editar: sin esto, el código sin cerrar saldría como
/// texto en el lienzo. `None` si el texto ya contiene el relleno o tiene una etiqueta de
/// servidor sin cerrar.
pub(crate) fn cover_for_display(src: &str) -> Option<String> {
    scan_in(src, true).map(|s| s.text)
}

/// ¿Hay algún bloque `<% … %>` con instrucciones, que pueda abrir o cerrar etiquetas según lo que
/// pase al ejecutarlo? No lo son las expresiones (`<%=`, `<%:`, `<%#`, `<%$`), las directivas
/// (`<%@`), los comentarios (`<%--`) ni `<%%>`. Si el código no se puede tapar, se da por que sí.
pub(crate) fn has_statements(src: &str) -> bool {
    let Some(covered) = cover(src) else { return true };
    covered.pieces.iter().filter(|p| !matches!(p.kind, PieceKind::Tag { .. })).any(|p| {
        let code = &src[p.range.clone()];
        code.starts_with("<%") && !matches!(code.as_bytes().get(2), Some(b'=' | b':' | b'#' | b'$' | b'@' | b'-' | b'%'))
    })
}

/// ¿Es el dato de un comentario HTML el de un comentario de servidor (`<%-- … --%>`)?
pub(crate) fn is_server_comment(data: &str) -> bool {
    data.strip_prefix('?').is_some_and(|r| r.chars().all(|c| matches!(c, FILL | '\n' | '\r')))
}

/// ¿Lleva el texto algún bloque de servidor (`<%`)?
pub fn has_code(text: &str) -> bool {
    text.contains("<%")
}

/// De una página de contenido (la que rellena una maestra con `asp:Content` de nivel
/// superior y no tiene `<html`): el texto de fuera de las regiones, sin espacios en blanco.
/// `None` si no es una página de contenido o no se puede tapar.
pub fn outside_regions(src: &str) -> Option<String> {
    let s = scan(src)?;
    if s.html_tag || s.regions.is_empty() {
        return None;
    }
    let mut out = String::new();
    let mut prev = 0;
    for r in &s.regions {
        out.push_str(&src[prev..r.start]);
        prev = r.end;
    }
    out.push_str(&src[prev..]);
    out.retain(|c| !c.is_whitespace());
    Some(out)
}

// ---------- Lo que sale del núcleo, sin relleno ----------

/// Atributos cuyo valor es una dirección: con código dentro, el lienzo no la puede resolver.
const ADDRESS_ATTRS: &[&str] = &["src", "href", "srcset", "poster", "data", "action", "formaction", "background"];

pub(crate) fn has_fill(s: &str) -> bool {
    s.contains(FILL)
}

/// El texto sin los caracteres de relleno.
pub(crate) fn strip_fill(s: &str) -> String {
    s.replace(FILL, "")
}

/// ¿Hay relleno en algún texto, comentario o atributo (nombre o valor) del subárbol de `h`?
pub(crate) fn subtree_has_fill(h: &Handle) -> bool {
    let here = match &h.data {
        NodeData::Text { contents } => has_fill(&contents.borrow()),
        NodeData::Comment { contents } => has_fill(contents),
        NodeData::Element { attrs, .. } => {
            attrs.borrow().iter().any(|a| has_fill(&a.name.local) || has_fill(&a.value))
        }
        _ => false,
    };
    here || h.children.borrow().iter().any(subtree_has_fill)
}

/// El valor tal como está escrito en el texto de un atributo (`name="valor"`, `name=valor`
/// o `name`): sin el nombre ni las comillas. `None` si el texto no tiene esa forma.
pub(crate) fn written_attr_value(raw: &str) -> Option<&str> {
    let b = raw.as_bytes();
    let mut i = 1.min(b.len()); // el primer carácter siempre es del nombre
    while i < b.len() && !is_blank(b[i]) && !matches!(b[i], b'/' | b'>' | b'=') {
        i += 1;
    }
    while i < b.len() && is_blank(b[i]) {
        i += 1;
    }
    if i >= b.len() {
        return Some("");
    }
    if b[i] != b'=' {
        return None;
    }
    i += 1;
    while i < b.len() && is_blank(b[i]) {
        i += 1;
    }
    let rest = raw.get(i..)?;
    match rest.as_bytes().first() {
        Some(&q @ (b'"' | b'\'')) if rest.len() >= 2 && rest.as_bytes()[rest.len() - 1] == q => rest.get(1..rest.len() - 1),
        _ => Some(rest),
    }
}

/// Un subárbol que se serializa sin relleno: se omiten los atributos cuyo nombre lo lleva y,
/// con `canvas`, los de dirección cuyo valor lo lleva; en lo demás se quitan sus caracteres.
pub(crate) struct Shown {
    pub handle: Handle,
    pub canvas: bool,
}

enum Op {
    Open(Handle),
    Close(QualName),
}

impl Shown {
    fn attrs(&self, attrs: &[html5ever::Attribute]) -> Vec<(QualName, String)> {
        attrs
            .iter()
            .filter(|a| !has_fill(&a.name.local))
            .filter(|a| !(self.canvas && has_fill(&a.value) && ADDRESS_ATTRS.contains(&&*a.name.local)))
            .map(|a| (a.name.clone(), strip_fill(&a.value)))
            .collect()
    }
}

impl Serialize for Shown {
    // El mismo recorrido que el de `markup5ever_rcdom`, sin recursión.
    fn serialize<S: Serializer>(&self, serializer: &mut S, scope: TraversalScope) -> io::Result<()> {
        let mut ops = VecDeque::new();
        match scope {
            TraversalScope::IncludeNode => ops.push_back(Op::Open(self.handle.clone())),
            TraversalScope::ChildrenOnly(_) => {
                ops.extend(self.handle.children.borrow().iter().map(|h| Op::Open(h.clone())))
            }
        }
        while let Some(op) = ops.pop_front() {
            match op {
                Op::Open(h) => match &h.data {
                    NodeData::Element { name, attrs, .. } => {
                        let shown = self.attrs(&attrs.borrow());
                        serializer.start_elem(name.clone(), shown.iter().map(|(n, v)| (n, v.as_str())))?;
                        ops.push_front(Op::Close(name.clone()));
                        for child in h.children.borrow().iter().rev() {
                            ops.push_front(Op::Open(child.clone()));
                        }
                    }
                    NodeData::Doctype { name, .. } => serializer.write_doctype(&strip_fill(name))?,
                    NodeData::Text { contents } => serializer.write_text(&strip_fill(&contents.borrow()))?,
                    NodeData::Comment { contents } => serializer.write_comment(&strip_fill(contents))?,
                    NodeData::ProcessingInstruction { target, contents } => {
                        serializer.write_processing_instruction(&strip_fill(target), &strip_fill(contents))?
                    }
                    NodeData::Document => {}
                },
                Op::Close(name) => serializer.end_elem(name)?,
            }
        }
        Ok(())
    }
}

/// Lo que se serializa para el lienzo: un `<meta http-equiv="refresh">` se queda sin efecto (sin ese
/// atributo), para que la página que se edita no se recargue ni se vaya sola a otra.
pub(crate) struct Still<T>(pub T);

struct StillSerializer<'a, S>(&'a mut S);

impl<T: Serialize> Serialize for Still<T> {
    fn serialize<S: Serializer>(&self, serializer: &mut S, scope: TraversalScope) -> io::Result<()> {
        self.0.serialize(&mut StillSerializer(serializer), scope)
    }
}

impl<S: Serializer> Serializer for StillSerializer<'_, S> {
    fn start_elem<'a, I: Iterator<Item = AttrRef<'a>>>(&mut self, name: QualName, attrs: I) -> io::Result<()> {
        let meta = &*name.local == "meta";
        let moves = |(n, v): &AttrRef<'a>| meta && &*n.local == "http-equiv" && v.trim().eq_ignore_ascii_case("refresh");
        self.0.start_elem(name, attrs.filter(|a| !moves(a)))
    }
    fn end_elem(&mut self, name: QualName) -> io::Result<()> {
        self.0.end_elem(name)
    }
    fn write_text(&mut self, text: &str) -> io::Result<()> {
        self.0.write_text(text)
    }
    fn write_comment(&mut self, text: &str) -> io::Result<()> {
        self.0.write_comment(text)
    }
    fn write_doctype(&mut self, name: &str) -> io::Result<()> {
        self.0.write_doctype(name)
    }
    fn write_processing_instruction(&mut self, target: &str, data: &str) -> io::Result<()> {
        self.0.write_processing_instruction(target, data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn written_values_lose_their_name_and_quotes() {
        assert_eq!(written_attr_value(r#"href="<%= U("x") %>""#), Some(r#"<%= U("x") %>"#));
        assert_eq!(written_attr_value("src='a'"), Some("a"));
        assert_eq!(written_attr_value("a = b"), Some("b"));
        assert_eq!(written_attr_value("hidden"), Some(""));
        assert_eq!(written_attr_value(r#"a=""#), Some("\""));
        assert_eq!(written_attr_value(""), Some(""));
        assert_eq!(written_attr_value("a b"), None);
    }

    fn cov(s: &str) -> Covered {
        cover(s).unwrap()
    }

    fn shape(s: &str) -> String {
        cov(s).text.replace(FILL, "·")
    }

    fn dots(n: usize) -> String {
        "·".repeat(n)
    }

    fn mark(n: usize) -> String {
        format!("<!{}>", dots(n - 3))
    }

    fn tag(name: &str, role: Role) -> PieceKind {
        PieceKind::Tag { name: name.into(), role }
    }

    #[test]
    fn each_block_kind_is_covered() {
        for b in ["<%@ Page %>", "<%= x %>", "<%: x %>", "<%# x %>", "<%$ x %>", "<% x %>", "<%%>", "<%-- <div> --%>"] {
            // Un comentario de servidor se marca `<?…>`; lo demás, `<!…>`.
            let expected = if b.starts_with("<%--") { mark(b.len()).replacen("<!", "<?", 1) } else { mark(b.len()) };
            assert_eq!(shape(b), expected, "{b}");
            assert_eq!(cov(b).pieces, [Piece { range: 0..b.len(), kind: PieceKind::Block }], "{b}");
        }
    }

    #[test]
    fn blocks_are_atomic() {
        assert_eq!(shape("<p><% if (a-->b) { %>x</p>"), format!("<p>{}x</p>", mark(18)));
        let c = cov("<%\nx\n%>");
        assert_eq!(c.text.replace(FILL, "·"), "<!\n·\n·>");
        let nl: Vec<usize> = c.text.match_indices('\n').map(|(i, _)| i).collect();
        assert_eq!(nl, [2, 4]);
        // Con retornos de carro también.
        assert_eq!(shape("<%\r\nx %>"), "<!\r\n···>");
    }

    #[test]
    fn blocks_inside_a_tag_are_plain_fill() {
        let src = r#"<a href="<%= U("~/x") %>" <%= A %>>t</a>"#;
        assert_eq!(shape(src), format!(r#"<a href="{}" {}>t</a>"#, dots(15), dots(8)));
        let pieces = cov(src).pieces;
        assert_eq!(pieces.len(), 2);
        assert!(pieces.iter().all(|p| p.kind == PieceKind::Inline));
    }

    #[test]
    fn server_tags_are_covered_one_by_one() {
        let src = r#"<asp:Repeater ID="r" runat="server"><ItemTemplate><li>x</li></ItemTemplate></asp:Repeater>"#;
        let c = cov(src);
        let kinds: Vec<PieceKind> = c.pieces.iter().map(|p| p.kind.clone()).collect();
        assert_eq!(
            kinds,
            [
                tag("asp:repeater", Role::Open),
                tag("itemtemplate", Role::Open),
                tag("itemtemplate", Role::Close),
                tag("asp:repeater", Role::Close),
            ]
        );
        assert!(c.text.contains("<li>x</li>"));
        for p in &c.pieces {
            assert_eq!(c.text[p.range.clone()].replace(FILL, "·"), mark(p.range.len()));
        }

        let c = cov(r#"<asp:Label Text='<%# Eval("a>b") %>' />"#);
        assert_eq!(c.pieces.len(), 1);
        assert_eq!(c.pieces[0].kind, tag("asp:label", Role::SelfClosed));
        assert_eq!(c.pieces[0].range, 0..c.text.len());

        let c = cov(r#"<ASP:LABEL runat="server"/>"#);
        assert_eq!(c.pieces.len(), 1);
        assert_eq!(c.pieces[0].kind, tag("asp:label", Role::SelfClosed));
    }

    #[test]
    fn plain_html_is_left_alone() {
        for s in [
            "<center><font>x</font></center>",
            r#"<my-widget a="1"></my-widget>"#,
            r#"<form runat="server"><img runat="server" src="~/a.png"></form>"#,
            "<ItemTemplate>x</ItemTemplate>",
            "<svg><linearGradient/></svg>",
            "",
            "texto con tildes: añejo < 3 y a<b",
        ] {
            let c = cov(s);
            assert_eq!(c.text, s);
            assert!(c.pieces.is_empty(), "{s}");
        }
    }

    #[test]
    fn blocks_in_raw_text_and_comments_are_plain_fill() {
        let src = r#"<script src="<%= S %>">var a = "<%= x %>";</script>"#;
        assert_eq!(shape(src), format!(r#"<script src="{}">var a = "{}";</script>"#, dots(8), dots(8)));
        let pieces = cov(src).pieces;
        assert_eq!(pieces.len(), 2);
        assert!(pieces.iter().all(|p| p.kind == PieceKind::Inline));

        assert_eq!(shape("<title><%: T %></title>"), format!("<title>{}</title>", dots(8)));
        assert_eq!(shape("<style>a{b:url('<%= u %>')}</style>"), format!("<style>a{{b:url('{}')}}</style>", dots(8)));

        let c = cov("<!-- <% a-->b %> -->");
        assert_eq!(c.text.replace(FILL, "·"), format!("<!-- {} -->", dots(11)));
        assert_eq!(c.pieces, [Piece { range: 5..16, kind: PieceKind::Inline }]);
    }

    #[test]
    fn server_tags_are_not_sought_in_raw_text() {
        for s in [
            "<!-- <asp:Label /> -->",
            r#"<script>var s = "<asp:Label />";</script>"#,
            "<noscript><asp:Label /></noscript>",
            "<svg><asp:Label /></svg>",
            "<textarea><asp:Label /></textarea>",
        ] {
            let c = cov(s);
            assert_eq!(c.text, s);
            assert!(c.pieces.is_empty(), "{s}");
        }
        // Tras cerrar el elemento de texto crudo vuelven a buscarse.
        assert_eq!(cov("<script>x</script><asp:Label />").pieces.len(), 1);
        assert_eq!(cov("<svg></svg><asp:Label />").pieces.len(), 1);
    }

    #[test]
    fn refuses_what_it_cannot_cover() {
        assert!(cover("a\u{1a}b").is_none());
        assert!(cover("<p><% x</p>").is_none());
        assert!(cover("<%").is_none());
        assert!(cover("<%-- a %> b").is_none());
        assert!(cover("<asp:Label Text=\"x\"").is_none());
        assert!(cover("<!-- <% x -->").is_none());
        assert!(cover(r#"<a href="<% x"#).is_none());
    }

    #[test]
    fn unclosed_html_constructs_do_not_panic() {
        for s in ["<", "<a", "<a href=\"x", "<!--", "<!-- x", "</", "</a", "<script>x", "<plaintext><%= a %>", "<!", "<?"] {
            let c = cov(s);
            assert_eq!(c.text.len(), s.len(), "{s}");
        }
    }

    #[test]
    fn same_length_always() {
        for s in [
            "<%@ Page %>",
            "<%-- <div> --%>",
            "<p><% if (a-->b) { %>x</p>",
            "<%\nx\n%>",
            r#"<a href="<%= U("~/x") %>" <%= A %>>t</a>"#,
            r#"<asp:Repeater ID="r" runat="server"><ItemTemplate><li>x</li></ItemTemplate></asp:Repeater>"#,
            r#"<asp:Label Text='<%# Eval("a>b") %>' />"#,
            r#"<script src="<%= S %>">var a = "<%= x %>";</script>"#,
            "<!-- <% a-->b %> -->",
            "<p>ñandú <%= \"é€\" %> 😀</p>\r\n<asp:Label Text=\"ñ\" />",
        ] {
            let c = cov(s);
            assert_eq!(c.text.len(), s.len(), "{s}");
            for (a, b) in s.bytes().zip(c.text.bytes()) {
                if a == b'\n' || a == b'\r' {
                    assert_eq!(a, b);
                }
            }
        }
    }

    #[test]
    fn multibyte_text_in_covered_pieces_becomes_one_fill_per_byte() {
        let src = "<p>ñ</p><%= \"é\" %>";
        let c = cov(src);
        assert_eq!(c.pieces.len(), 1);
        let r = c.pieces[0].range.clone();
        assert_eq!(&src[r.clone()], "<%= \"é\" %>");
        assert_eq!(c.text.replace(FILL, "·"), format!("<p>ñ</p>{}", mark(r.len())));
        assert!(c.text.starts_with("<p>ñ</p>"));
    }

    #[test]
    fn a_server_tag_without_its_closing_does_not_break_the_stack() {
        // `<asp:Label>` sin cierre sigue abierto: lo desapila el cierre del que lo contiene.
        let c = cov("<asp:Panel><asp:Label><Inner/></asp:Panel><Inner>x</Inner>");
        let kinds: Vec<PieceKind> = c.pieces.iter().map(|p| p.kind.clone()).collect();
        assert_eq!(
            kinds,
            [
                tag("asp:panel", Role::Open),
                tag("asp:label", Role::Open),
                tag("inner", Role::SelfClosed),
                tag("asp:panel", Role::Close),
            ]
        );
        // Un cierre sin apertura se tapa igual y no desapila nada.
        assert_eq!(cov("</asp:Panel>").pieces.len(), 1);
    }

    #[test]
    fn content_pages() {
        const P: &str = "<%@ Page %>\n<asp:Content ID=\"a\" runat=\"server\">\n<h1>x</h1>\n</asp:Content>\n";
        assert_eq!(outside_regions(P).as_deref(), Some("<%@Page%>"));
        assert_eq!(outside_regions(&format!("{P}<p>fuera</p>")).as_deref(), Some("<%@Page%><p>fuera</p>"));
        assert_eq!(outside_regions("<html><body><asp:Content></asp:Content></body></html>"), None);
        assert_eq!(outside_regions("<h1>x</h1>"), None);
        // Un `asp:Content` dentro de otro control no cuenta como región.
        assert_eq!(outside_regions("<asp:Panel><asp:Content>a</asp:Content></asp:Panel>"), None);
        assert_eq!(
            outside_regions("<asp:Content>a</asp:Content><asp:Panel><asp:Content>b</asp:Content></asp:Panel>").as_deref(),
            Some("<asp:Panel><asp:Content>b</asp:Content></asp:Panel>")
        );
        // Dos regiones; un `<html` dentro de un comentario no es una etiqueta.
        assert_eq!(
            outside_regions("<!-- <html> --><asp:Content>a</asp:Content> - <asp:Content>b</asp:Content>").as_deref(),
            Some("<!--<html>-->-")
        );
        // Sin cierre: la región llega hasta el final.
        assert_eq!(outside_regions("<%@ Page %><asp:Content>a").as_deref(), Some("<%@Page%>"));
        // Lo que no se puede tapar no es una página de contenido.
        assert_eq!(outside_regions("<asp:Content>a</asp:Content><% x"), None);
    }

    #[test]
    fn only_server_comments_are_told_apart_from_code() {
        assert!(is_server_comment("?\u{1a}\u{1a}"));
        assert!(is_server_comment("?\u{1a}\n\u{1a}"));
        assert!(!is_server_comment("\u{1a}\u{1a}"));
        assert!(!is_server_comment("? x \u{1a}"));
        assert!(!is_server_comment(""));
    }

    #[test]
    fn display_cover_closes_an_unclosed_block_at_the_end() {
        let src = "<p>a</p><% x</p><p>b</p>";
        let t = cover_for_display(src).unwrap();
        assert_eq!(t.len(), src.len());
        assert_eq!(t.replace(FILL, "·"), format!("<p>a</p>{}", mark(src.len() - 8)));
        // Un `<%` al final del todo es demasiado corto para una marca: solo relleno.
        assert_eq!(cover_for_display("a<%").unwrap().replace(FILL, "·"), "a··");
        // Lo que ya se tapa bien sale igual que con `cover`; una etiqueta de servidor sin cerrar, no.
        assert_eq!(cover_for_display("<p><%= a %></p>").unwrap(), cover("<p><%= a %></p>").unwrap().text);
        assert!(cover_for_display("<asp:Label Text=\"x\"").is_none());
        assert!(cover_for_display("a\u{1a}b").is_none());
    }

    #[test]
    fn an_unclosed_quote_with_a_closed_block_is_handled() {
        // La comilla no se cierra: el texto se acaba dentro de la etiqueta HTML. Se tapa el
        // bloque que hay dentro y nada más; en una etiqueta de servidor no se puede tapar.
        let src = r#"<a title="<%= x %>"#;
        let c = cov(src);
        assert_eq!(c.pieces, [Piece { range: 10..18, kind: PieceKind::Inline }]);
        assert_eq!(c.text.len(), src.len());
        assert!(cover(r#"<asp:Label Text="<%= x %>"#).is_none());
    }

    #[test]
    fn a_self_closed_content_region_is_not_a_region() {
        let c = cov("<asp:Content ID=\"c\" />");
        assert_eq!(c.pieces.len(), 1);
        assert_eq!(c.pieces[0].kind, tag("asp:content", Role::SelfClosed));
        // No abre región ni apila nada: lo que sigue sigue siendo de nivel superior.
        assert_eq!(outside_regions("<asp:Content ID=\"c\" /><p>a</p>"), None);
        assert_eq!(
            outside_regions("<asp:Content ID=\"c\" /><asp:Content>b</asp:Content><p>a</p>").as_deref(),
            Some("<asp:ContentID=\"c\"/><p>a</p>")
        );
    }

    #[test]
    fn an_open_control_that_never_closes_still_covers_unknown_tags_after_it() {
        // `<asp:Panel>` sigue abierto hasta el final: lo que no es HTML conocido es otro control.
        let c = cov("<asp:Panel><Inner>x</Inner><p>y</p><Late />");
        let kinds: Vec<PieceKind> = c.pieces.iter().map(|p| p.kind.clone()).collect();
        assert_eq!(
            kinds,
            [
                tag("asp:panel", Role::Open),
                tag("inner", Role::Open),
                tag("inner", Role::Close),
                tag("late", Role::SelfClosed),
            ]
        );
        assert!(c.text.contains("x<!") && c.text.contains("<p>y</p>"), "{:?}", c.text);
    }

    #[test]
    fn has_code_looks_for_the_block_opening() {
        assert!(has_code("a <% b"));
        assert!(!has_code("<p>%</p>"));
    }

    #[test]
    fn dialect_follows_the_extension() {
        for p in ["a/B.ASPX", "x.ascx", "Site.master", r"C:\web\Site.Master"] {
            assert_eq!(Dialect::of_path(p), Dialect::Server, "{p}");
        }
        for p in ["a.html", "a.aspx.cs", "README", "dir.aspx/index", ""] {
            assert_eq!(Dialect::of_path(p), Dialect::Html, "{p}");
        }
        assert_eq!(Dialect::default(), Dialect::Html);
    }
}
