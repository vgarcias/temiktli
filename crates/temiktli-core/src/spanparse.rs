//! Análisis del HTML original con la posición exacta (en bytes) de cada etiqueta.
//!
//! html5ever no expone posiciones, así que alimentamos su tokenizador carácter a
//! carácter y anotamos cuántos bytes se habían entregado cuando salió cada token de
//! etiqueta. Ese final es fiable; el inicio se deduce examinando el texto hacia atrás
//! (ver `locate`). Todo rango se valida contra el texto: si algo no cuadra, el
//! análisis completo devuelve `None` y el llamador guarda de forma normalizada.

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{
    BufferQueue, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};
use html5ever::tree_builder::{
    ElementFlags, NodeOrText, QuirksMode, TreeBuilder, TreeBuilderOpts, TreeSink,
};
use html5ever::{Attribute, ExpandedName, QualName, ns};
use markup5ever::TokenizerResult;
use markup5ever_rcdom::{Handle, NodeData, RcDom};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

/// Cuánto retrocedemos de primeras buscando el `<` de una etiqueta. Solo las que llevan una
/// imagen incrustada (`data:`) miden más: para ellas se sigue hasta la etiqueta anterior.
const USUAL_TAG_LEN: usize = 64 * 1024;

/// Etiqueta localizada en el texto, con sus atributos en bruto.
#[derive(Debug, Clone)]
pub(crate) struct TagScan {
    pub start: usize,
    pub end: usize,
    pub is_end: bool,
    /// Nombre de atributo en minúsculas y rango de su texto original (`a="b"`).
    pub attrs: Vec<(String, Range<usize>)>,
    pub self_closing: bool,
    /// Dónde insertar atributos nuevos: el `/` de `/>` o el `>` final.
    pub close_at: usize,
    name: Range<usize>,
}

#[derive(Debug)]
pub(crate) struct TagTok {
    pub name: String,
    pub scan: TagScan,
    /// Índice (en preorden) del elemento que creó esta etiqueta de inicio.
    pub element: Option<usize>,
}

#[derive(Debug)]
pub(crate) struct ParsedElem {
    pub name: String,
    pub parent: Option<usize>,
    /// Dentro de qué elemento se puso al crearlo. Puede no ser `parent`: al reparar la página, el
    /// analizador mueve elementos ya puestos.
    pub placed_in: Option<usize>,
    /// Lo que no puede ir en una tabla: se puso fuera de ella (entonces `placed_in` es la tabla).
    pub fostered: bool,
    /// Fuera del espacio de nombres HTML (SVG, MathML): `<x/>` sí cierra.
    pub foreign: bool,
}

/// Una reparación: una etiqueta con la que el analizador tuvo que arreglar la estructura de la
/// página, como haría el navegador.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Repair {
    /// Índice en `Spans::tags`; `None` si fue al llegar al final del archivo.
    pub tag: Option<usize>,
    /// Solo se ignoró la barra de un `<div/>`: por sí sola no cambia la estructura.
    pub slash: bool,
}

#[derive(Debug)]
pub(crate) struct Spans {
    /// Elementos del árbol en preorden, igual que el orden de asignación de ids.
    pub elems: Vec<ParsedElem>,
    /// Etiquetas de inicio y fin localizadas, en orden de aparición.
    pub tags: Vec<TagTok>,
    /// Dónde reparó la página el analizador, en orden. Sin los errores de caracteres ni los del
    /// doctype, que no son de ninguna etiqueta.
    pub repairs: Vec<Repair>,
}

#[cfg(test)]
thread_local! {
    /// Cuántos trozos se han entregado al tokenizador en este hilo.
    static FEEDS: Cell<usize> = const { Cell::new(0) };
}

pub(crate) fn parse_spans(src: &str) -> Option<Spans> {
    // Una etiqueta solo se emite al llegar su `>`: entregando el texto en trozos que acaban en
    // uno, lo entregado al salir cada etiqueta es exactamente su final.
    parse_fed(src, src.split_inclusive('>'))
}

/// `parse_spans` entregando al tokenizador `src` en los trozos de `runs`, que lo cubren entero.
fn parse_fed<'a>(src: &str, runs: impl Iterator<Item = &'a str>) -> Option<Spans> {
    let st = Rc::new(State::default());
    let sink = SpanDom { dom: RcDom::default(), st: st.clone() };
    let tb = TreeBuilder::new(sink, TreeBuilderOpts::default());
    // El tokenizador quitaría un U+FEFF al principio de cada entrega; solo el del principio del
    // texto es una marca de orden de bytes, y se salta aquí.
    let opts = TokenizerOpts { discard_bom: false, ..Default::default() };
    let tok = Tokenizer::new(SpanSink { inner: tb, st: st.clone() }, opts);
    let queue = BufferQueue::default();
    for run in runs {
        st.pos.set(st.pos.get() + run.len());
        let run = if st.pos.get() == run.len() { run.strip_prefix('\u{feff}').unwrap_or(run) } else { run };
        if run.is_empty() {
            continue;
        }
        queue.push_back(StrTendril::from(run));
        #[cfg(test)]
        FEEDS.with(|n| n.set(n.get() + 1));
        while !matches!(tok.feed(&queue), TokenizerResult::Done) {}
    }
    tok.end();
    let dom = tok.sink.inner.sink.finish();

    let mut elems = Vec::new();
    let mut keys = HashMap::new();
    collect(&dom.document, None, &mut elems, &mut keys);
    let placed = st.placed.take();
    for (k, &i) in &keys {
        let at = placed.get(k);
        // Si aquel sitio ya no está en el árbol, vale el de ahora.
        elems[i].placed_in = at.and_then(|(parent, _)| keys.get(parent).copied()).or(elems[i].parent);
        elems[i].fostered = at.is_some_and(|(_, fostered)| *fostered);
    }

    let raw = st.tags.take();
    let bytes = src.as_bytes();
    let mut tags = Vec::new();
    // A qué etiqueta localizada corresponde cada una de las que avisó el tokenizador.
    let mut located = vec![None; raw.len()];
    let mut prev_end = 0;
    for (i, r) in raw.into_iter().enumerate() {
        let element = r.element.and_then(|k| keys.get(&k).copied());
        match locate(bytes, prev_end, r.end, r.is_end, &r.name) {
            Some(scan) => {
                prev_end = scan.end;
                located[i] = Some(tags.len());
                tags.push(TagTok { name: r.name, scan, element });
            }
            // Una etiqueta sin efecto en el árbol se puede ignorar; cualquier otra no.
            None if element.is_none() && !r.is_end => {}
            None => return None,
        }
    }
    let mut repairs: Vec<Repair> = Vec::new();
    for (at, slash) in st.repairs.take() {
        let repair = match at {
            RepairAt::End => Repair { tag: None, slash },
            RepairAt::Tag(i) if located[i].is_some() => Repair { tag: located[i], slash },
            RepairAt::Tag(_) => continue,
        };
        if !repairs.contains(&repair) {
            repairs.push(repair);
        }
    }
    Some(Spans { elems, tags, repairs })
}

fn collect(
    h: &Handle,
    parent: Option<usize>,
    elems: &mut Vec<ParsedElem>,
    keys: &mut HashMap<usize, usize>,
) {
    let mut me = parent;
    if let NodeData::Element { name, .. } = &h.data {
        let i = elems.len();
        keys.insert(key(h), i);
        elems.push(ParsedElem {
            name: name.local.to_string(),
            parent,
            placed_in: None,
            fostered: false,
            foreign: name.ns != ns!(html),
        });
        me = Some(i);
    }
    for c in h.children.borrow().iter() {
        collect(c, me, elems, keys);
    }
}

// ---------- Localización y validación de una etiqueta ----------

/// Encuentra la etiqueta que termina en `end` (o un byte después: ver abajo) y cuyo
/// nombre coincide. Si varios `<` encajan, gana el más tardío, el más específico.
fn locate(src: &[u8], lower: usize, end: usize, is_end: bool, name: &str) -> Option<TagScan> {
    // El tokenizador puede avisar un byte antes de lo debido cuando retiene un `\r`.
    let end = if end > 0 && src.get(end - 1) == Some(&b'>') {
        end
    } else if src.get(end) == Some(&b'>') {
        end + 1
    } else {
        return None;
    };
    let near = lower.max(end.saturating_sub(USUAL_TAG_LEN));
    let find = |range: Range<usize>| {
        range.rev().filter(|&p| src[p] == b'<').find_map(|p| {
            let s = scan_tag(src, p)?;
            let same_name = src[s.name.clone()].eq_ignore_ascii_case(name.as_bytes());
            (s.end == end && s.is_end == is_end && same_name).then_some(s)
        })
    };
    find(near..end).or_else(|| find(lower..near))
}

fn is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0c)
}

/// Lee una etiqueta que empieza en `p` (un `<`) siguiendo las reglas de comillas del
/// tokenizador HTML, sin decodificar nada. `None` si no es una etiqueta completa.
pub(crate) fn scan_tag(b: &[u8], p: usize) -> Option<TagScan> {
    let n = b.len();
    let mut i = p + 1;
    let is_end = b.get(i) == Some(&b'/');
    if is_end {
        i += 1;
    }
    if !b.get(i)?.is_ascii_alphabetic() {
        return None;
    }
    let name_start = i;
    while i < n && !is_ws(b[i]) && b[i] != b'/' && b[i] != b'>' {
        i += 1;
    }
    let name = name_start..i;
    let mut attrs = Vec::new();
    loop {
        while i < n && is_ws(b[i]) {
            i += 1;
        }
        match *b.get(i)? {
            b'>' => {
                return Some(TagScan {
                    start: p,
                    end: i + 1,
                    is_end,
                    attrs,
                    self_closing: false,
                    close_at: i,
                    name,
                });
            }
            b'/' if b.get(i + 1) == Some(&b'>') => {
                return Some(TagScan {
                    start: p,
                    end: i + 2,
                    is_end,
                    attrs,
                    self_closing: true,
                    close_at: i,
                    name,
                });
            }
            b'/' => i += 1,
            _ => {
                let a_start = i;
                // El primer carácter siempre pertenece al nombre (incluso un `=`).
                i += 1;
                while i < n && !is_ws(b[i]) && !matches!(b[i], b'/' | b'>' | b'=') {
                    i += 1;
                }
                let a_name = String::from_utf8_lossy(&b[a_start..i]).to_ascii_lowercase();
                let after_name = i;
                while i < n && is_ws(b[i]) {
                    i += 1;
                }
                if b.get(i) == Some(&b'=') {
                    i += 1;
                    while i < n && is_ws(b[i]) {
                        i += 1;
                    }
                    match *b.get(i)? {
                        q @ (b'"' | b'\'') => {
                            let close = b[i + 1..].iter().position(|&c| c == q)?;
                            i += close + 2;
                        }
                        _ => {
                            while i < n && !is_ws(b[i]) && b[i] != b'>' {
                                i += 1;
                            }
                        }
                    }
                } else {
                    i = after_name;
                }
                attrs.push((a_name, a_start..i));
            }
        }
    }
}

// ---------- Anotación del tokenizador y del constructor de árbol ----------

struct RawTag {
    is_end: bool,
    name: String,
    end: usize,
    /// Identidad (puntero) del elemento que creó esta etiqueta.
    element: Option<usize>,
}

/// El token con el que se reparó algo.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RepairAt {
    /// Índice en `State::tags`.
    Tag(usize),
    End,
}

#[derive(Default)]
struct State {
    /// Bytes entregados al tokenizador hasta ahora.
    pos: Cell<usize>,
    /// Etiqueta que se está procesando, si el token actual es una etiqueta.
    current: Cell<Option<usize>>,
    tags: RefCell<Vec<RawTag>>,
    /// Dónde se puso cada elemento la primera vez: dentro de cuál, y si lo sacaron de una tabla.
    placed: RefCell<HashMap<usize, (usize, bool)>>,
    /// ¿Se está procesando el final del archivo?
    at_end: Cell<bool>,
    /// Cada reparación y si fue solo la barra de un `<div/>`.
    repairs: RefCell<Vec<(RepairAt, bool)>>,
}

/// Lo que dice html5ever cuando ignora la barra de un `<div/>`.
const SLASH_ERROR: &str = "Unacknowledged self-closing tag";
/// El error de html5ever por texto que no es espacio dentro de una tabla, fuera de las celdas.
const TABLE_TEXT_ERROR: &str = "Non-space table text";

fn key(h: &Handle) -> usize {
    Rc::as_ptr(h) as usize
}

struct SpanSink<S> {
    inner: S,
    st: Rc<State>,
}

impl<S: TokenSink> TokenSink for SpanSink<S> {
    type Handle = S::Handle;

    fn process_token(&self, token: Token, line: u64) -> TokenSinkResult<Self::Handle> {
        match &token {
            Token::TagToken(t) => {
                let mut tags = self.st.tags.borrow_mut();
                tags.push(RawTag {
                    is_end: t.kind == TagKind::EndTag,
                    name: t.name.to_string(),
                    end: self.st.pos.get(),
                    element: None,
                });
                self.st.current.set(Some(tags.len() - 1));
            }
            _ => self.st.current.set(None),
        }
        self.st.at_end.set(matches!(token, Token::EOFToken));
        let r = self.inner.process_token(token, line);
        self.st.current.set(None);
        r
    }

    fn end(&self) {
        self.inner.end()
    }

    fn adjusted_current_node_present_but_not_in_html_namespace(&self) -> bool {
        self.inner.adjusted_current_node_present_but_not_in_html_namespace()
    }
}

/// `RcDom` que además enlaza cada elemento con la etiqueta de inicio que lo creó.
struct SpanDom {
    dom: RcDom,
    st: Rc<State>,
}

impl SpanDom {
    fn note_place(&self, parent: &Handle, child: &NodeOrText<Handle>, fostered: bool) {
        if let NodeOrText::AppendNode(node) = child {
            self.st.placed.borrow_mut().entry(key(node)).or_insert((key(parent), fostered));
        }
    }
}

impl TreeSink for SpanDom {
    type Handle = Handle;
    type Output = RcDom;
    type ElemName<'a> = ExpandedName<'a>;

    fn finish(self) -> RcDom {
        self.dom.finish()
    }
    fn parse_error(&self, msg: Cow<'static, str>) {
        // El texto suelto en una tabla se avisa al llegar la etiqueta siguiente, que no tiene la
        // culpa: no se le atribuye.
        let at = match self.st.current.get() {
            _ if msg == TABLE_TEXT_ERROR => None,
            Some(i) => Some(RepairAt::Tag(i)),
            None => self.st.at_end.get().then_some(RepairAt::End),
        };
        if let Some(at) = at {
            self.st.repairs.borrow_mut().push((at, msg == SLASH_ERROR));
        }
        self.dom.parse_error(msg)
    }
    fn get_document(&self) -> Handle {
        self.dom.get_document()
    }
    fn elem_name<'a>(&'a self, target: &'a Handle) -> ExpandedName<'a> {
        self.dom.elem_name(target)
    }
    fn create_element(&self, name: QualName, attrs: Vec<Attribute>, flags: ElementFlags) -> Handle {
        let local = name.local.to_string();
        let h = self.dom.create_element(name, attrs, flags);
        if let Some(i) = self.st.current.get() {
            let mut tags = self.st.tags.borrow_mut();
            let t = &mut tags[i];
            // Solo la primera creación de una etiqueta de inicio es la suya; las demás
            // (reconstrucción de formato, elementos implícitos) no tienen texto propio.
            if !t.is_end && t.element.is_none() && t.name.eq_ignore_ascii_case(&local) {
                t.element = Some(key(&h));
            }
        }
        h
    }
    fn create_comment(&self, text: StrTendril) -> Handle {
        self.dom.create_comment(text)
    }
    fn create_pi(&self, target: StrTendril, data: StrTendril) -> Handle {
        self.dom.create_pi(target, data)
    }
    fn append(&self, parent: &Handle, child: NodeOrText<Handle>) {
        self.note_place(parent, &child, false);
        self.dom.append(parent, child)
    }
    fn append_based_on_parent_node(
        &self,
        element: &Handle,
        prev_element: &Handle,
        child: NodeOrText<Handle>,
    ) {
        self.note_place(element, &child, true);
        self.dom.append_based_on_parent_node(element, prev_element, child)
    }
    fn append_doctype_to_document(
        &self,
        name: StrTendril,
        public_id: StrTendril,
        system_id: StrTendril,
    ) {
        self.dom.append_doctype_to_document(name, public_id, system_id)
    }
    fn mark_script_already_started(&self, node: &Handle) {
        self.dom.mark_script_already_started(node)
    }
    fn pop(&self, node: &Handle) {
        self.dom.pop(node)
    }
    fn get_template_contents(&self, target: &Handle) -> Handle {
        self.dom.get_template_contents(target)
    }
    fn same_node(&self, x: &Handle, y: &Handle) -> bool {
        self.dom.same_node(x, y)
    }
    fn set_quirks_mode(&self, mode: QuirksMode) {
        // Sin doctype, html5ever se queja en la primera etiqueta (o al final) y pasa al modo de
        // compatibilidad: ese error no es de la etiqueta.
        if self.st.current.get().is_some() || self.st.at_end.get() {
            self.st.repairs.borrow_mut().pop();
        }
        self.dom.set_quirks_mode(mode)
    }
    fn append_before_sibling(&self, sibling: &Handle, new_node: NodeOrText<Handle>) {
        self.dom.append_before_sibling(sibling, new_node)
    }
    fn add_attrs_if_missing(&self, target: &Handle, attrs: Vec<Attribute>) {
        self.dom.add_attrs_if_missing(target, attrs)
    }
    fn associate_with_form(&self, target: &Handle, form: &Handle, nodes: (&Handle, Option<&Handle>)) {
        self.dom.associate_with_form(target, form, nodes)
    }
    fn remove_from_parent(&self, target: &Handle) {
        self.dom.remove_from_parent(target)
    }
    fn reparent_children(&self, node: &Handle, new_parent: &Handle) {
        self.dom.reparent_children(node, new_parent)
    }
    fn is_mathml_annotation_xml_integration_point(&self, h: &Handle) -> bool {
        self.dom.is_mathml_annotation_xml_integration_point(h)
    }
    fn set_current_line(&self, n: u64) {
        self.dom.set_current_line(n)
    }
    fn allow_declarative_shadow_roots(&self, p: &Handle) -> bool {
        self.dom.allow_declarative_shadow_roots(p)
    }
    fn attach_declarative_shadow(&self, l: &Handle, t: &Handle, a: &[Attribute]) -> bool {
        self.dom.attach_declarative_shadow(l, t, a)
    }
    fn maybe_clone_an_option_into_selectedcontent(&self, o: &Handle) {
        self.dom.maybe_clone_an_option_into_selectedcontent(o)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags_of(src: &str) -> Vec<String> {
        let s = parse_spans(src).expect("debe localizar todas las etiquetas");
        s.tags.iter().map(|t| src[t.scan.start..t.scan.end].to_string()).collect()
    }

    /// (texto de la etiqueta o "EOF", barra) de cada reparación.
    fn repairs_of(src: &str) -> Vec<(String, bool)> {
        let s = parse_spans(src).unwrap();
        let text = |i: usize| src[s.tags[i].scan.start..s.tags[i].scan.end].to_string();
        s.repairs.iter().map(|r| (r.tag.map_or("EOF".into(), text), r.slash)).collect()
    }

    #[test]
    fn notes_where_the_parser_repaired() {
        let page = |body: &str| format!("<!DOCTYPE html><html><head><title>t</title></head><body>{body}</body></html>");
        assert_eq!(repairs_of(&page("<ul><li>a<li>b</ul><p>x<p>y<br>")), []);
        assert_eq!(repairs_of(&page("<div>a</div></div>")), [("</div>".to_string(), false)]);
        assert!(repairs_of(&page("<div id=\"c\"/>")).contains(&("<div id=\"c\"/>".to_string(), true)));
        assert!(repairs_of("<!DOCTYPE html><div>").contains(&("EOF".to_string(), false)));
        // Ni el doctype que falta ni los errores de caracteres son reparaciones de una etiqueta.
        assert_eq!(repairs_of("<p>a &foo; &#0; b</p>"), []);
        // …pero la primera etiqueta de una página sin doctype sí puede tener la suya.
        assert_eq!(repairs_of("</div><p>a</p>"), [("</div>".to_string(), false)]);
        // Un doctype anticuado tampoco es de ninguna etiqueta.
        assert_eq!(repairs_of("<!DOCTYPE HTML PUBLIC \"-//W3C//DTD HTML 4.01 Transitional//EN\"><p>a"), []);
    }

    #[test]
    fn locates_tags_with_quirky_syntax() {
        let src = "<HTML lang=es><body class='a'><a title=\"a>b<c\" href=x>e</a><br/></BODY></HTML>";
        assert_eq!(
            tags_of(src),
            [
                "<HTML lang=es>",
                "<body class='a'>",
                "<a title=\"a>b<c\" href=x>",
                "</a>",
                "<br/>",
                "</BODY>",
                "</HTML>"
            ]
        );
    }

    #[test]
    fn handles_crlf_script_and_entities() {
        let src = "<body>\r\n<script>if (a<b) { x = '</div>'; }</script>\r\n<p>&x<b>neg</b></p></body>";
        let t = tags_of(src);
        assert!(t.contains(&"<script>".to_string()));
        assert!(t.contains(&"</script>".to_string()));
        assert!(t.contains(&"<b>".to_string()));
        assert!(!t.contains(&"</div>".to_string()));
    }

    #[test]
    fn utf8_offsets_are_bytes() {
        let src = "<p>Ñandú ©</p><div>ok</div>";
        let s = parse_spans(src).unwrap();
        let div = s.tags.iter().find(|t| t.name == "div").unwrap();
        assert_eq!(&src[div.scan.start..div.scan.end], "<div>");
    }

    #[test]
    fn links_elements_in_preorder() {
        let src = "<p>a</p><p>b</p>";
        let s = parse_spans(src).unwrap();
        let names: Vec<_> = s.elems.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["html", "head", "body", "p", "p"]);
        // html, head y body son implícitos: ninguna etiqueta los creó.
        let linked: Vec<_> = s.tags.iter().filter_map(|t| t.element).collect();
        assert_eq!(linked, [3, 4]);
    }

    #[test]
    fn scan_records_attribute_ranges_and_close_point() {
        let src = b"<img src=a ALT='x y' data-k disabled />";
        let s = scan_tag(src, 0).unwrap();
        let names: Vec<_> = s.attrs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["src", "alt", "data-k", "disabled"]);
        assert_eq!(&src[s.attrs[1].1.clone()], b"ALT='x y'");
        assert!(s.self_closing);
        assert_eq!(src[s.close_at], b'/');
    }

    #[test]
    fn incomplete_or_foreign_text_is_not_a_tag() {
        assert!(scan_tag(b"<a href=\"x", 0).is_none());
        assert!(scan_tag(b"< p>", 0).is_none());
        assert!(scan_tag(b"<3 >", 0).is_none());
    }

    /// Una imagen incrustada (`data:`) pasa con facilidad de 64 KiB: su etiqueta se localiza
    /// igual, y con ella las de toda la página.
    #[test]
    fn locates_a_tag_with_a_large_embedded_image() {
        let img = format!("<img alt=\"a<b\" src=\"data:image/png;base64,{}\">", "A".repeat(200_000));
        let src = format!("<h1>Hola</h1><div>{img}</div><p>fin</p>");
        assert_eq!(tags_of(&src), ["<h1>", "</h1>", "<div>", &img, "</div>", "<p>", "</p>"]);
    }

    /// Alimentar el tokenizador carácter a carácter costaba más que el resto del análisis en una
    /// página grande: basta con parar donde puede acabar una etiqueta, en cada `>`.
    #[test]
    fn the_text_is_fed_in_runs_that_end_where_a_tag_can_end() {
        let src = format!("<div>{}</div>", "<p class=\"a>b\">un texto bastante largo</p>\r\n".repeat(20));
        let before = FEEDS.with(Cell::get);
        let s = parse_spans(&src).unwrap();
        assert!(FEEDS.with(Cell::get) - before <= src.matches('>').count() + 1);
        for t in &s.tags {
            assert_eq!(src.as_bytes()[t.scan.end - 1], b'>');
        }
        assert_eq!(s.tags.len(), 42);
    }

    /// Lo que sale no depende de cómo se trocee: igual que carácter a carácter, también con
    /// etiquetas rotas, comillas sin cerrar, `\r`, texto crudo y reparaciones.
    #[test]
    fn feeding_in_runs_gives_the_same_as_one_char_at_a_time() {
        let parts = [
            "<", ">", "/", "!", "-", "=", "\"", "'", " ", "\r", "\n", "&", "amp", ";", "a", "p", "div", "table", "tr", "td", "script", "style",
            "title", "textarea", "plaintext", "svg", "math", "template", "select", "option", "<!--", "-->", "<![CDATA[", "]]>", "<!DOCTYPE html>",
            "<p>", "</p>", "<b>", "</div>", "<br/>", "ñ", "\u{feff}", "\0", "<?", "%",
        ];
        let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
        let mut next = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        for _ in 0..20_000 {
            let src: String = (0..next(40)).map(|_| parts[next(parts.len())]).collect();
            let by_char = src.char_indices().map(|(i, c)| &src[i..i + c.len_utf8()]);
            assert_eq!(format!("{:?}", parse_spans(&src)), format!("{:?}", parse_fed(&src, by_char)), "{src:?}");
        }
    }

    #[test]
    fn never_panics_on_garbage() {
        for src in ["", "<", "<<<>>>", "<a", "<a b='", "</", "<!--", "\u{feff}<p>", "<p\r\n>x</p\r\n>"] {
            let _ = parse_spans(src);
        }
    }
}
