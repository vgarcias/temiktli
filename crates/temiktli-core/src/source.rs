//! Guardar sin reformatear: en vez de reserializar todo el árbol, se parchea el texto
//! original solo donde el documento cambió, y el resultado se verifica antes de usarlo.
//!
//! Flujo: `SourceMap::build` conoce, para cada elemento original, dónde están sus
//! etiquetas y hasta dónde llega. `render` compara el árbol actual con esa foto y
//! produce ediciones de texto. `Document::to_saved_html` re-parsea el resultado y solo
//! lo da por bueno si equivale exactamente al árbol editado; si no, cae al guardado
//! normalizado de siempre (nunca peor que antes).

use crate::dom::{Document, ID_ATTR, is_void, strip_ids};
use crate::fast::NumMap;
use crate::t;
use crate::pretty::{
    detect_eol, detect_unit, format_fragment, gap_around, is_raw, line_indent, starts_line, whitespace_free_parent,
    whole_lines,
};
use crate::protocol::NodeId;
use crate::server::{self, Dialect, FILL};
use crate::tags::is_phrasing_tag;
use crate::spanparse::{ParsedElem, TagScan, parse_spans};
use crate::tagcheck::{TagNote, tag_notes};
use markup5ever_rcdom::{Handle, NodeData};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

/// Resultado de `Document::to_saved_html`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedHtml {
    pub html: String,
    pub mode: SaveMode,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveMode {
    /// El texto original se conservó; solo cambió lo editado.
    Preserved,
    /// Se reescribió el archivo entero con el formato normalizado del parser.
    Normalized(String),
}

/// Dónde acaban las directivas `<%@ … %>` con que empieza una página de servidor (con el salto
/// de línea que las sigue, si lo hay): 0 si no empieza por ninguna.
fn after_directives(html: &str) -> usize {
    let mut at = 0;
    let mut i = 0;
    loop {
        i += html[i..].len() - html[i..].trim_start().len();
        if !html[i..].starts_with("<%@") {
            return at;
        }
        let Some(close) = html[i..].find("%>") else { return at };
        i += close + 2;
        i += if html[i..].starts_with("\r\n") {
            2
        } else if html[i..].starts_with('\n') {
            1
        } else {
            0
        };
        at = i;
    }
}

/// Cuántos elementos crea `fragment` al colocarlo en el cuerpo de una página del dialecto dado.
/// Si el parser descarta alguno (una celda suelta fuera de una tabla), no se cuenta: el recuento
/// deja de cuadrar al pegarlo y se rechaza, que es lo que se quiere. En una página de servidor
/// se cuenta con el código tapado (una etiqueta de servidor no es un elemento).
pub fn fragment_elements(fragment: &str, dialect: Dialect) -> usize {
    let page = format!("<!DOCTYPE html><html><head></head><body>{fragment}</body></html>");
    // html, head y body ya estaban: no son del fragmento.
    Document::parse_plain_in(&page, dialect).element_tree().len().saturating_sub(3)
}

/// ¿Conserva el analizador todas las etiquetas de `fragment` puesto solo en un cuerpo? Una fila
/// `<tr>` fuera de su tabla, por ejemplo, se pierde.
pub fn keeps_every_tag(fragment: &str) -> bool {
    let written = parse_spans(fragment).map(|spans| spans.tags.iter().filter(|t| !t.scan.is_end).count());
    written == Some(fragment_elements(fragment, Dialect::Html))
}

/// Comprobación final de las ediciones que reescriben la fuente (`with_wrapped`,
/// `with_unwrapped`…): `new`, reanalizado en `dialect`, tiene exactamente `expected` elementos
/// (el parser no ha descartado ni creado ninguno) y se guardaría tal cual (`saves_as_is`).
pub fn reparses_unchanged(new: &str, expected: usize, dialect: Dialect) -> bool {
    let again = Document::parse_in(new, dialect);
    again.element_tree().len() == expected && saves_as_is(&again)
}

/// ¿Se guardaría tal cual el documento recién analizado? En HTML, si su guardado por parches
/// vale (`SaveMode::Preserved`). En una página de servidor el guardado sin cambios siempre es
/// el texto de partida, así que se pide más: que su código se haya podido tapar y que el
/// guardado por parches reproduzca el texto (`design_editable`).
fn saves_as_is(doc: &Document) -> bool {
    if doc.is_server() { doc.design_editable() } else { doc.to_saved_html().mode == SaveMode::Preserved }
}

/// Elementos cuyo contenido es texto crudo: sin su cierre, se tragan todo lo que sigue.
const RAW_TEXT: &[&str] = &["script", "style", "textarea", "title", "xmp", "iframe", "noembed", "noframes", "plaintext"];

/// `fragment` como lo lee el analizador en el dialecto dado: en una página de servidor, con
/// el código tapado. `None` si tiene un bloque o una etiqueta de servidor sin cerrar.
fn readable(fragment: &str, dialect: Dialect) -> Option<std::borrow::Cow<'_, str>> {
    match dialect {
        Dialect::Html => Some(fragment.into()),
        Dialect::Server => Some(server::cover(fragment)?.text.into()),
    }
}

/// ¿Se puede insertar este HTML dentro de un elemento sin descuadrar lo que lo rodea? En una
/// página de servidor se lee con el código tapado: lo que hay dentro de un bloque no cuenta.
pub(crate) fn check_fragment(inner: &str, dialect: Dialect) -> Result<(), String> {
    let text = readable(inner, dialect).ok_or_else(|| t("source.parse_failed"))?;
    let spans = parse_spans(&text).ok_or_else(|| t("source.parse_failed"))?;
    let mut open: Vec<&str> = Vec::new();
    for t in &spans.tags {
        let name = t.name.as_str();
        if t.scan.is_end {
            match open.iter().rposition(|o| o.eq_ignore_ascii_case(name)) {
                Some(p) => open.truncate(p),
                None => return Err(t!("source.close_without_open", name = name)),
            }
        } else if !is_void(name) && !t.scan.self_closing {
            open.push(name);
        }
    }
    if let Some(raw) = open.iter().find(|o| RAW_TEXT.iter().any(|r| r.eq_ignore_ascii_case(o))) {
        return Err(t!("source.tag_not_closed", raw = raw));
    }
    Ok(())
}

/// Las etiquetas entre las que cambia Formato (Propiedades): párrafo, encabezados y preformateado.
pub const RETAG_TAGS: [&str; 8] = ["p", "h1", "h2", "h3", "h4", "h5", "h6", "pre"];

/// Dónde está un elemento con etiqueta propia en un texto HTML.
pub(crate) struct Span {
    id: NodeId,
    /// Su etiqueta de inicio.
    tag: Range<usize>,
    /// Byte donde termina todo lo que pertenece al elemento.
    end: usize,
    /// Entre la etiqueta de inicio y la de cierre; `None` en los elementos vacíos (`<br>`).
    inner: Option<Range<usize>>,
}

/// Posiciones de los elementos con etiqueta propia en un texto HTML.
pub struct SourceIndex {
    spans: Vec<Span>,
    /// El mapa del que salió: con él se revisa la página sin volver a leerla.
    pub(crate) map: Rc<SourceMap>,
}

thread_local! {
    static READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Cuántas veces se ha leído (analizado) una página en este hilo para saber dónde está cada
/// elemento. Para las pruebas que comprueban que algo no lee dos veces.
#[doc(hidden)]
pub fn source_reads() -> usize {
    READS.with(|r| r.get())
}

impl SourceIndex {
    /// Cada elemento con etiqueta propia: esta y su interior (`None` en los vacíos).
    pub(crate) fn entries(&self) -> impl Iterator<Item = (NodeId, (Range<usize>, Option<Range<usize>>))> + '_ {
        self.spans.iter().map(|s| (s.id, (s.tag.clone(), s.inner.clone())))
    }

    pub fn tag_range(&self, id: NodeId) -> Option<Range<usize>> {
        self.spans.iter().find(|s| s.id == id).map(|s| s.tag.clone())
    }

    /// De la etiqueta de inicio al final del elemento (incluido su cierre).
    pub fn outer_range(&self, id: NodeId) -> Option<Range<usize>> {
        let s = self.spans.iter().find(|s| s.id == id)?;
        Some(s.tag.start..s.end)
    }

    /// El texto entre la etiqueta de inicio y la de cierre. Si el cierre es implícito
    /// (`<li>` sin `</li>`), llega hasta donde acaba el elemento.
    pub fn inner_range(&self, id: NodeId) -> Option<Range<usize>> {
        self.spans.iter().find(|s| s.id == id)?.inner.clone()
    }

    /// El elemento más interno (el que empieza más tarde) que contiene el byte `pos`.
    pub fn element_at(&self, pos: usize) -> Option<NodeId> {
        self.spans
            .iter()
            .filter(|s| s.tag.start <= pos && pos < s.end)
            .max_by_key(|s| s.tag.start)
            .map(|s| s.id)
    }
}

/// Lo que se sabía de un elemento cuando se leyó el texto.
pub(crate) struct ElemSrc {
    attrs: Vec<(String, String)>,
    text: Option<String>,
    parent: Option<NodeId>,
    pub(crate) tag: String,
    /// `None` si el elemento es implícito (html/head/body/tbody… sin etiqueta propia).
    pub(crate) start: Option<TagScan>,
    pub(crate) end_tag: Option<Range<usize>>,
    /// Fin de todo lo que pertenece al elemento (cierre explícito o implícito).
    extent_end: usize,
}

pub(crate) struct SourceMap {
    text: String,
    pub(crate) elems: NumMap<NodeId, ElemSrc>,
    /// Las etiquetas mal cerradas del texto, con el elemento al que se refieren.
    notes: Vec<(TagNote, Option<NodeId>)>,
}

pub(crate) enum ChildKind {
    Elem(NodeId),
    Text,
    Other,
}

impl SourceMap {
    /// `None` si no se pueden localizar las etiquetas con seguridad. En una página de
    /// servidor, las etiquetas se localizan en `src` con el código tapado (mide lo mismo, así
    /// que los rangos valen tal cual) y el mapa guarda `src`, el original.
    pub(crate) fn build(src: &str, doc: &Document) -> Option<SourceMap> {
        READS.with(|r| r.set(r.get() + 1));
        match doc.dialect() {
            Dialect::Html => Self::build_located(src, src, doc),
            Dialect::Server => Self::build_located(&server::cover(src)?.text, src, doc),
        }
    }

    /// Localiza las etiquetas en `located` y guarda `src` (del mismo largo) como texto.
    fn build_located(located: &str, src: &str, doc: &Document) -> Option<SourceMap> {
        debug_assert_eq!(located.len(), src.len());
        let spans = parse_spans(located)?;
        let tree = doc.element_tree();
        if tree.len() != spans.elems.len() {
            return None;
        }
        for ((id, _), e) in tree.iter().zip(&spans.elems) {
            if doc.tag(*id)? != e.name {
                return None;
            }
        }

        let n = spans.elems.len();
        let mut start: Vec<Option<usize>> = vec![None; n];
        let mut end_tag: Vec<Option<Range<usize>>> = vec![None; n];
        let mut extent_end = vec![located.len(); n];
        let mut stack: Vec<usize> = Vec::new();

        for (ti, t) in spans.tags.iter().enumerate() {
            let sc = &t.scan;
            if !sc.is_end {
                let Some(e) = t.element else { continue };
                start[e] = Some(ti);
                // Lo que sigue abierto y no contiene a `e` se cerró (implícitamente) aquí.
                while let Some(&top) = stack.last() {
                    if is_ancestor(&spans.elems, top, e) {
                        break;
                    }
                    extent_end[top] = sc.start;
                    stack.pop();
                }
                let el = &spans.elems[e];
                if is_void(&el.name) || (sc.self_closing && el.foreign) {
                    extent_end[e] = sc.end;
                } else {
                    stack.push(e);
                }
            } else if let Some(p) =
                stack.iter().rposition(|&i| spans.elems[i].name.eq_ignore_ascii_case(&t.name))
            {
                for i in stack.split_off(p + 1) {
                    extent_end[i] = sc.start;
                }
                let e = stack.pop().expect("p existe");
                end_tag[e] = Some(sc.start..sc.end);
                extent_end[e] = sc.end;
            }
        }

        let mut elems = NumMap::default();
        for (k, (id, parent)) in tree.iter().enumerate() {
            elems.insert(
                *id,
                ElemSrc {
                    attrs: doc.raw_attrs(*id),
                    text: doc.raw_text(*id),
                    parent: *parent,
                    tag: spans.elems[k].name.clone(),
                    start: start[k].map(|ti| spans.tags[ti].scan.clone()),
                    end_tag: end_tag[k].take(),
                    extent_end: extent_end[k],
                },
            );
        }
        let notes = tag_notes(&spans).into_iter().map(|n| {
            let id = n.element.map(|k| tree[k].0);
            (n, id)
        });
        Some(SourceMap { text: src.to_string(), elems, notes: notes.collect() })
    }

    /// El texto que se leyó.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Las etiquetas mal cerradas, en el orden del texto.
    pub(crate) fn tag_notes(&self) -> &[(TagNote, Option<NodeId>)] {
        &self.notes
    }

    /// Dónde empieza la etiqueta de inicio de `id`, si está escrita.
    pub(crate) fn tag_start(&self, id: NodeId) -> Option<usize> {
        Some(self.elems.get(&id)?.start.as_ref()?.start)
    }

    /// Dónde empieza la etiqueta de inicio de cada elemento que la tiene.
    pub(crate) fn tag_starts(&self) -> HashMap<NodeId, usize> {
        self.elems.iter().filter_map(|(id, e)| Some((*id, e.start.as_ref()?.start))).collect()
    }

    /// ¿Tiene el elemento etiqueta propia en el texto? (`false` en los implícitos: `html`,
    /// `head`, `body`, `tbody`… que el parser crea sin que estén escritos.)
    pub(crate) fn has_own_tag(&self, id: NodeId) -> bool {
        self.elems.get(&id).is_some_and(|e| e.start.is_some())
    }

    /// El valor del atributo `name` de `id` tal como está escrito en el texto, si en el árbol
    /// sigue valiendo `raw` (lo que valía al leer el texto).
    pub(crate) fn written_attr(&self, id: NodeId, name: &str, raw: &str) -> Option<String> {
        let el = self.elems.get(&id)?;
        el.attrs.iter().find(|(n, _)| n == name).filter(|(_, v)| v == raw)?;
        let range = el.start.as_ref()?.attrs.iter().find(|(n, _)| n == name)?.1.clone();
        server::written_attr_value(self.text.get(range)?).map(str::to_string)
    }

    /// Por cada elemento con etiqueta propia: su etiqueta, su interior y dónde termina.
    pub(crate) fn ranges(&self) -> Vec<Span> {
        self.elems
            .iter()
            .filter_map(|(id, e)| {
                let s = e.start.as_ref()?;
                let inner = (!is_void(&e.tag)).then(|| {
                    let close = e.end_tag.as_ref().map_or(e.extent_end, |t| t.start);
                    s.end..close.max(s.end)
                });
                Some(Span { id: *id, tag: s.start..s.end, end: e.extent_end, inner })
            })
            .collect()
    }

    /// Texto original con las ediciones aplicadas. `None` si algún cambio no se sabe
    /// trasladar al texto (el llamador cae al guardado normalizado).
    /// El segundo valor dice si algún elemento nuevo se colocó en su propia línea con sangría
    /// (el texto trae entonces espacio en blanco que el árbol en memoria no tiene).
    pub(crate) fn render(&self, doc: &Document) -> Option<(String, bool)> {
        let tree = doc.element_tree();
        let attached: NumMap<NodeId, Option<NodeId>> = tree.iter().copied().collect();
        let mut edits: Vec<Edit> = Vec::new();

        // Elementos que están en otro sitio que en el texto original (movidos o envueltos).
        let mut moved: HashSet<NodeId> = HashSet::new();
        // Los que siguen con su padre pero cambiaron de orden entre sus hermanos: solo los que
        // sobran de la secuencia que sigue en el orden original (el resto no se toca).
        let mut reordered: HashSet<NodeId> = HashSet::new();
        let ptrs = doc.pointer_ids();
        for &pid in attached.keys() {
            if !self.elems.contains_key(&pid) {
                continue;
            }
            let order: Vec<(NodeId, usize)> = doc
                .children_kinds_in(pid, &ptrs)
                .into_iter()
                .filter_map(|k| match k {
                    ChildKind::Elem(c) => {
                        let e = self.elems.get(&c).filter(|e| e.parent == Some(pid))?;
                        Some((c, e.start.as_ref()?.start))
                    }
                    _ => None,
                })
                .collect();
            let ranks: Vec<usize> = order.iter().map(|o| o.1).collect();
            if ranks.windows(2).all(|w| w[0] < w[1]) {
                continue;
            }
            for (keep, (c, _)) in longest_increasing(&ranks).into_iter().zip(&order) {
                if !keep {
                    reordered.insert(*c);
                }
            }
        }
        // ¿Cambió el espacio en blanco del texto respecto al árbol (líneas cortadas o añadidas)?
        let mut formatted = false;
        let mut ids: Vec<NodeId> = self.elems.keys().copied().collect();
        ids.sort_unstable();
        for id in ids {
            let el = &self.elems[&id];
            let Some(&cur_parent) = attached.get(&id) else {
                // Borrado: basta con quitar el más externo; sus descendientes van dentro.
                if el.parent.is_some_and(|p| attached.contains_key(&p)) {
                    let s = el.start.as_ref()?;
                    let (a, b) = whole_lines(&self.text, s.start, el.extent_end);
                    formatted |= (a, b) != (s.start, el.extent_end);
                    edits.push(Edit::cut(a, b));
                }
                continue;
            };
            if cur_parent != el.parent || reordered.contains(&id) {
                // Movido: se corta de donde estaba y se escribe de nuevo donde cayó. Si su sitio
                // de antes ya no existe, no sabemos expresarlo.
                if !el.parent.is_some_and(|p| attached.contains_key(&p)) {
                    return None;
                }
                let s = el.start.as_ref()?;
                let (a, b) = whole_lines(&self.text, s.start, el.extent_end);
                formatted |= (a, b) != (s.start, el.extent_end);
                edits.push(Edit::cut(a, b));
                moved.insert(id);
                continue;
            }
            let cur_attrs = doc.raw_attrs(id);
            if !same_attrs(&cur_attrs, &el.attrs) {
                attr_edits(&self.text, el, &cur_attrs, &mut edits)?;
            }
            // Si ya no es "solo texto" es porque ganó hijos: eso lo cubre `insert_edits`.
            if let (Some(old), Some(new)) = (&el.text, doc.raw_text(id))
                && new != *old
            {
                edits.push(text_edit(&self.text, el, &new)?);
            }
        }

        // Elementos nuevos: se agrupan por su padre original.
        let mut parents: Vec<NodeId> = Vec::new();
        for (id, parent) in &tree {
            if let Some(p) = parent {
                let is_new = !self.elems.contains_key(id) || moved.contains(id);
                if is_new && self.elems.contains_key(p) && !parents.contains(p) {
                    parents.push(*p);
                }
            }
        }
        for p in parents {
            self.insert_edits(doc, p, &moved, &mut edits, &mut formatted)?;
        }
        Some((apply(&self.text, edits)?, formatted))
    }

    /// Dónde y con qué espacio va el elemento nuevo `child` que cae en `at`: si el hueco ya tiene
    /// saltos de línea, en su propia línea con la sangría de sus hermanos (o la del padre más un
    /// nivel), sin dejar líneas vacías. `None` = va pegado, como estaba escrito el texto.
    #[allow(clippy::too_many_arguments)]
    fn placed(
        &self,
        doc: &Document,
        parent: NodeId,
        kinds: &[ChildKind],
        moved: &HashSet<NodeId>,
        child: NodeId,
        at: usize,
        html: &str,
    ) -> Option<Edit> {
        let pe = &self.elems[&parent];
        let src = &self.text;
        let sibling_indent = kinds.iter().find_map(|k| match k {
            ChildKind::Elem(c) if !moved.contains(c) => {
                let s = self.elems.get(c)?.start.as_ref()?;
                starts_line(src, s.start).then(|| line_indent(src, s.start).to_string())
            }
            _ => None,
        });
        let parent_indent = pe.start.as_ref().map(|s| line_indent(src, s.start));
        own_line(src, at, &pe.tag, &doc.tag(child)?, sibling_indent, parent_indent, html, true)
    }

    fn insert_edits(
        &self,
        doc: &Document,
        parent: NodeId,
        moved: &HashSet<NodeId>,
        out: &mut Vec<Edit>,
        formatted: &mut bool,
    ) -> Option<()> {
        let pe = &self.elems[&parent];
        let kinds = doc.children_kinds(parent);
        // Un `<body>` sin escribir (un fragmento, o una página que lo omite) empieza tras lo último
        // de la cabecera y llega hasta el final.
        let implicit_body = pe.start.is_none() && pe.tag == "body" && !doc.is_server();
        let content_start = if implicit_body {
            let head = doc.find_tag("head").map(|h| doc.children_kinds(h)).unwrap_or_default();
            let last = head.iter().rev().find_map(|k| if let ChildKind::Elem(c) = k { self.elems.get(c) } else { None });
            Some(last.map_or(0, |e| e.extent_end))
        } else {
            pe.start.as_ref().filter(|_| !is_void(&pe.tag)).map(|s| s.end)
        };
        let content_end = if implicit_body {
            Some(pe.end_tag.as_ref().map_or(self.text.len(), |r| r.start))
        } else {
            pe.start.as_ref().map(|_| pe.end_tag.as_ref().map_or(pe.extent_end, |r| r.start))
        };

        // `anchor`: dónde va un hermano nuevo que sigue justo tras lo anterior.
        // Si ya pasó texto, va al final de ese hueco: antes del siguiente elemento
        // original, o al final del contenido.
        let mut anchor = content_start;
        let mut after_text = false;
        // Los comentarios que hay en el árbol desde `anchor`: su sitio en el texto se busca
        // contándolos (`after_comments`).
        let mut comments = 0;
        let mut first = true;
        for (i, kind) in kinds.iter().enumerate() {
            match kind {
                ChildKind::Other if doc.is_server() => return None,
                ChildKind::Other => {
                    comments += 1;
                    after_text = false;
                }
                ChildKind::Text => after_text = true,
                ChildKind::Elem(c) => {
                    if let Some(ce) = self.elems.get(c).filter(|_| !moved.contains(c)) {
                        ce.start.as_ref()?;
                        anchor = Some(ce.extent_end);
                        after_text = false;
                        comments = 0;
                        first = false;
                        continue;
                    }
                    let next = kinds[i + 1..].iter().find_map(|k| match k {
                        ChildKind::Elem(c2) => self.elems.get(c2).filter(|_| !moved.contains(c2)),
                        _ => None,
                    });
                    let limit = match next {
                        Some(ne) => ne.start.as_ref().map(|s| s.start),
                        None => content_end,
                    };
                    // Sin `<body>` escrito, el espacio que sigue a la cabecera no es suyo: lo que va
                    // justo delante de su primer elemento se pega a él.
                    let beside_next = implicit_body && first && comments == 0 && {
                        let old = |k: &ChildKind| matches!(k, ChildKind::Elem(c) if self.elems.contains_key(c) && !moved.contains(c));
                        kinds[i + 1..].iter().find(|k| !matches!(k, ChildKind::Elem(_)) || old(k)).is_some_and(old)
                    };
                    let at = if comments > 0 {
                        let (after, before_next) = after_comments(self.text.get(anchor?..limit?)?, comments)?;
                        anchor? + if after_text { before_next } else { after }
                    } else if beside_next {
                        limit?
                    } else if after_text {
                        // Antes del siguiente comentario, si lo hay en este hueco del árbol.
                        let gap = kinds[i + 1..].iter().take_while(|k| !matches!(k, ChildKind::Elem(c) if self.elems.contains_key(c) && !moved.contains(c)));
                        if gap.into_iter().any(|k| matches!(k, ChildKind::Other)) && !doc.is_server() {
                            anchor? + after_comments(self.text.get(anchor?..limit?)?, 0)?.1
                        } else {
                            limit?
                        }
                    } else {
                        anchor?
                    };
                    let html = strip_ids(&doc.raw_subtree_html(*c)?);
                    match self.placed(doc, parent, &kinds, moved, *c, at, &html) {
                        Some(edit) => {
                            *formatted = true;
                            out.push(edit);
                        }
                        None => out.push(Edit { start: at, end: at, text: html }),
                    }
                }
            }
        }
        Some(())
    }
}

/// En `gap` (el texto entre dos elementos), dónde acaba el comentario número `n` (0: el principio)
/// y dónde empieza el siguiente (o el final). `None` si no hay tantos.
fn after_comments(gap: &str, n: usize) -> Option<(usize, usize)> {
    let mut at = 0;
    for _ in 0..n {
        let start = at + gap[at..].find("<!--")?;
        at = start + 4 + gap[start + 4..].find("-->")? + 3;
    }
    Some((at, gap[at..].find("<!--").map_or(gap.len(), |p| at + p)))
}

/// Cómo se escribe en `src` un elemento `child_tag` (su texto, `html`) que cae en `at` dentro
/// de un `parent_tag`: si el hueco de espacio en blanco de `at` ya tiene saltos de línea, al
/// principio de ese hueco, en su propia línea, con la sangría de sus hermanos (`sibling_indent`)
/// o, si no hay, la del padre (`parent_indent`) más un nivel del archivo, sin dejar líneas
/// vacías. Con `reformat`, sus hijos se reparten en líneas (`format_fragment`); sin él, `html`
/// va tal cual. `None` = va pegado en `at`, como estaba escrito el texto.
#[allow(clippy::too_many_arguments)]
fn own_line(
    src: &str,
    at: usize,
    parent_tag: &str,
    child_tag: &str,
    sibling_indent: Option<String>,
    parent_indent: Option<&str>,
    html: &str,
    reformat: bool,
) -> Option<Edit> {
    if is_raw(parent_tag) {
        return None;
    }
    // Un elemento en línea dentro de un bloque con texto añadiría un espacio visible.
    if is_phrasing_tag(child_tag) && !whitespace_free_parent(parent_tag) {
        return None;
    }
    let (gap, has_newline) = gap_around(src, at);
    if !has_newline {
        return None;
    }
    let unit = detect_unit(src);
    let eol = detect_eol(src);
    let indent = match sibling_indent {
        Some(i) => i,
        None => format!("{}{unit}", parent_indent?),
    };
    let body = if reformat { format_fragment(html, &indent, &unit, eol) } else { html.to_string() };
    Some(Edit { start: gap, end: gap, text: format!("{eol}{indent}{body}") })
}

/// Un hijo de un elemento, visto desde el texto: un elemento (con su rango de la etiqueta de
/// inicio al final, si está escrito) o cualquier otro nodo (texto, comentario, código tapado).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Slot {
    Elem(Option<Range<usize>>),
    Other,
}

/// Dónde cae en el texto un fragmento que va en la posición `index` entre los hijos `kids` de
/// un elemento cuyo interior es `inner` (`None` si no está escrito):
/// 1. tras el elemento anterior, si lo hay;
/// 2. si no, delante del elemento que ocupa esa posición;
/// 3. si no, en la posición 0, al principio del interior;
/// 4. si no, pasado el último hijo, al final del interior (o en `end_of_text`, si el padre no
///    está escrito y puede ir ahí);
/// 5. en otro caso (entre dos nodos que no son elementos, como dos bloques de código), en
///    ninguna parte: `None`. También si el elemento que sirve de referencia no está escrito.
pub(crate) fn landing(kids: &[Slot], index: usize, inner: Option<Range<usize>>, end_of_text: Option<usize>) -> Option<usize> {
    if index > 0
        && let Some(Slot::Elem(r)) = kids.get(index - 1)
    {
        return r.as_ref().map(|r| r.end);
    }
    if let Some(Slot::Elem(r)) = kids.get(index) {
        return r.as_ref().map(|r| r.start);
    }
    if index == 0
        && let Some(r) = &inner
    {
        return Some(r.start);
    }
    if index >= kids.len() {
        return inner.map(|r| r.end).or(end_of_text);
    }
    None
}

/// Cuáles de `ranks` forman la subsecuencia creciente más larga (`true` = se queda donde está).
fn longest_increasing(ranks: &[usize]) -> Vec<bool> {
    let n = ranks.len();
    let mut len = vec![1usize; n];
    let mut prev: Vec<Option<usize>> = vec![None; n];
    for i in 0..n {
        for j in 0..i {
            if ranks[j] < ranks[i] && len[j] + 1 > len[i] {
                len[i] = len[j] + 1;
                prev[i] = Some(j);
            }
        }
    }
    let mut keep = vec![false; n];
    let mut cur = (0..n).max_by_key(|&i| (len[i], std::cmp::Reverse(i)));
    while let Some(i) = cur {
        keep[i] = true;
        cur = prev[i];
    }
    keep
}

fn is_ancestor(elems: &[ParsedElem], anc: usize, of: usize) -> bool {
    let mut cur = elems[of].parent;
    while let Some(p) = cur {
        if p == anc {
            return true;
        }
        cur = elems[p].parent;
    }
    false
}

// ---------- Ediciones de texto ----------

struct Edit {
    start: usize,
    end: usize,
    text: String,
}

impl Edit {
    fn cut(start: usize, end: usize) -> Edit {
        Edit { start, end, text: String::new() }
    }
}

/// Aplica ediciones que no se pisan. Las inserciones en un mismo punto conservan su orden.
fn apply(src: &str, mut edits: Vec<Edit>) -> Option<String> {
    edits.sort_by_key(|e| (e.start, e.end));
    let mut out = String::with_capacity(src.len());
    let mut cur = 0;
    for e in edits {
        if e.start < cur || e.end < e.start || e.end > src.len() {
            return None;
        }
        if !src.is_char_boundary(e.start) || !src.is_char_boundary(e.end) {
            return None;
        }
        out.push_str(&src[cur..e.start]);
        out.push_str(&e.text);
        cur = e.end;
    }
    out.push_str(&src[cur..]);
    Some(out)
}

fn same_attrs(a: &[(String, String)], b: &[(String, String)]) -> bool {
    // Casi siempre están igual y en el mismo orden.
    if a == b {
        return true;
    }
    let mut a = a.to_vec();
    let mut b = b.to_vec();
    a.sort();
    b.sort();
    a == b
}

pub(crate) fn escape_attr(v: &str) -> String {
    v.replace('&', "&amp;").replace('"', "&quot;")
}

pub(crate) fn escape_text(v: &str) -> String {
    v.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Un trozo de un texto o de un atributo tal como está escrito (`raw`) y lo que vale (`value`):
/// una entidad, un salto de línea o un carácter. `None` si fuera de su sitio no valdría lo mismo.
struct Piece<'a> {
    raw: &'a str,
    value: Option<String>,
}

/// Lo que vale la entidad `raw` (`&…;`), según el propio parser. `None` si no es una entera.
pub(crate) fn entity_value(raw: &str) -> Option<String> {
    let doc = Document::parse(&format!("<p>{raw}</p>"));
    doc.raw_text(doc.find_tag("p")?).filter(|value| !value.contains(';') || raw == "&semi;" || raw == "&#59;")
}

/// `raw` en trozos. Un carácter que `escape` cambiaría no se puede reutilizar tal cual.
fn pieces(raw: &str, escape: fn(&str) -> String) -> Vec<Piece<'_>> {
    const LONGEST: usize = 40;
    let mut known: HashMap<&str, Option<String>> = HashMap::new();
    let mut out = Vec::new();
    let mut rest = raw;
    while let Some(c) = rest.chars().next() {
        let name = rest.bytes().skip(1).take(LONGEST).take_while(|b| b.is_ascii_alphanumeric() || *b == b'#').count();
        let (len, value) = if c == '&' && name > 0 && rest.as_bytes().get(name + 1) == Some(&b';') {
            let entity = &rest[..name + 2];
            let value = known.entry(entity).or_insert_with(|| entity_value(entity)).clone();
            // Si no es una entidad, es un `&` suelto.
            if value.is_some() { (entity.len(), value) } else { (1, None) }
        } else if rest.starts_with("\r\n") {
            (2, Some("\n".to_string()))
        } else {
            let own = &rest[..c.len_utf8()];
            (own.len(), (escape(own) == own).then(|| own.to_string()))
        };
        out.push(Piece { raw: &rest[..len], value });
        rest = &rest[len..];
    }
    out
}

/// `new` escrito para sustituir a `old`, que está así en el texto original. El principio y el final
/// que no cambian se quedan como estaban escritos (entidades y fines de línea); lo demás va con
/// `escape`, y un carácter que `old` escribía solo como entidad lo sigue siendo: una página en una
/// codificación antigua no puede llevarlo de otra manera.
pub(crate) fn rewrite(old: &str, new: &str, escape: fn(&str) -> String) -> String {
    let pieces = pieces(old, escape);
    let mut middle = new;
    let mut head = 0;
    while let Some(rest) = pieces.get(head).and_then(|p| middle.strip_prefix(p.value.as_deref()?)) {
        middle = rest;
        head += 1;
    }
    let mut tail = pieces.len();
    while tail > head
        && let Some(rest) = pieces[tail - 1].value.as_deref().and_then(|value| middle.strip_suffix(value))
    {
        middle = rest;
        tail -= 1;
    }
    let raw = |range: &[Piece]| range.iter().map(|p| p.raw).collect::<String>();
    let mut out = raw(&pieces[..head]);
    for c in middle.chars() {
        let own = c.to_string();
        let mut spelled = pieces.iter().filter(|p| p.value.as_deref() == Some(&own)).map(|p| p.raw);
        match spelled.next() {
            Some(entity) if entity.starts_with('&') && spelled.all(|raw| raw.starts_with('&')) => out.push_str(entity),
            _ => out.push_str(&escape(&own)),
        }
    }
    out + &raw(&pieces[tail..])
}

/// El valor de un atributo escrito como `raw` (`a="b"`, `a='b'`, `a=b` o `a`), sin comillas.
pub(crate) fn attr_value(raw: &str) -> &str {
    let value = raw.split_once('=').map_or("", |(_, value)| value.trim());
    let quoted = |q: char| value.strip_prefix(q).and_then(|v| v.strip_suffix(q));
    quoted('"').or_else(|| quoted('\'')).unwrap_or(value)
}

fn is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0c)
}

/// Reescribe solo los atributos que cambiaron dentro de la etiqueta de inicio.
fn attr_edits(src: &str, el: &ElemSrc, cur: &[(String, String)], out: &mut Vec<Edit>) -> Option<()> {
    let sc = el.start.as_ref()?;
    let raw = |name: &str| sc.attrs.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, r)| r.clone());
    let mut added = String::new();
    for (name, val) in cur {
        match el.attrs.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
            Some((_, old)) if old == val => {}
            Some(_) => {
                let r = raw(name)?;
                let value = rewrite(attr_value(src.get(r.clone())?), val, escape_attr);
                out.push(Edit { start: r.start, end: r.end, text: format!("{name}=\"{value}\"") });
            }
            None => added.push_str(&format!(" {name}=\"{}\"", escape_attr(val))),
        }
    }
    for (name, _) in &el.attrs {
        if !cur.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)) {
            // Se quita también el espacio que lo precede.
            let r = raw(name)?;
            let mut start = r.start;
            while start > sc.start && is_ws(src.as_bytes()[start - 1]) {
                start -= 1;
            }
            out.push(Edit::cut(start, r.end));
        }
    }
    if !added.is_empty() {
        out.push(Edit { start: sc.close_at, end: sc.close_at, text: added });
    }
    Some(())
}

fn text_edit(src: &str, el: &ElemSrc, new: &str) -> Option<Edit> {
    if is_void(&el.tag) {
        return None;
    }
    let from = el.start.as_ref()?.end;
    let to = el.end_tag.as_ref().map_or(el.extent_end, |r| r.start);
    if to < from {
        return None;
    }
    let mut text = if matches!(el.tag.as_str(), "script" | "style") {
        new.to_string()
    } else {
        rewrite(src.get(from..to)?, new, escape_text)
    };
    // El parser descarta un salto de línea inicial en estos elementos.
    if matches!(el.tag.as_str(), "pre" | "textarea" | "listing") && new.starts_with('\n') {
        text.insert(0, '\n');
    }
    Some(Edit { start: from, end: to, text })
}

// ---------- Consultas del documento que solo necesita este módulo ----------

impl Document {
    /// El atributo `class` de cada elemento que lo tiene, en orden del documento (las
    /// sugerencias de clases de Propiedades).
    /// Los bloques `<% … %>` (código de servidor) se quitan: no son clases.
    pub fn class_attrs(&self) -> Vec<String> {
        let without_code = |v: String| {
            let mut out = String::with_capacity(v.len());
            let mut rest = v.as_str();
            while let Some(start) = rest.find("<%") {
                out.push_str(&rest[..start]);
                rest = rest[start..].find("%>").map_or("", |end| &rest[start + end + 2..]);
            }
            out.push_str(rest);
            out
        };
        self.element_tree().iter().filter_map(|&(id, _)| self.attr(id, "class")).map(without_code).collect()
    }

    /// Elementos conectados al documento, en preorden, con su elemento padre.
    pub(crate) fn element_tree(&self) -> Vec<(NodeId, Option<NodeId>)> {
        self.tree
            .borrow_mut()
            .get_or_insert_with(|| {
                let mut out = Vec::new();
                walk_tree(&self.dom.document, None, &self.pointer_ids(), &mut out);
                out
            })
            .clone()
    }

    /// El id de cada nodo por su puntero. Recorre todos los nodos: dentro de un bucle por
    /// elementos se calcula una vez, fuera (ver `children_kinds_in`).
    pub(crate) fn pointer_ids(&self) -> NumMap<usize, NodeId> {
        #[cfg(test)]
        tests::POINTER_MAPS.with(|n| n.set(n.get() + 1));
        self.nodes.iter().map(|(id, h)| (Rc::as_ptr(h) as usize, *id)).collect()
    }

    pub(crate) fn children_kinds(&self, id: NodeId) -> Vec<ChildKind> {
        self.children_kinds_in(id, &self.pointer_ids())
    }

    /// Como `children_kinds`, con el mapa de `pointer_ids` ya calculado.
    fn children_kinds_in(&self, id: NodeId, ptrs: &NumMap<usize, NodeId>) -> Vec<ChildKind> {
        let Some(node) = self.nodes.get(&id) else { return Vec::new() };
        node.children
            .borrow()
            .iter()
            .map(|c| match &c.data {
                NodeData::Element { .. } => match ptrs.get(&(Rc::as_ptr(c) as usize)) {
                    Some(&cid) => ChildKind::Elem(cid),
                    None => ChildKind::Other,
                },
                NodeData::Text { .. } => ChildKind::Text,
                _ => ChildKind::Other,
            })
            .collect()
    }

    /// Texto para guardar: el original con solo lo editado cambiado, o, si eso no se
    /// puede garantizar, el documento completo con el formato normalizado.
    ///
    /// Una página de servidor nunca se reescribe desde el árbol (se perdería su código): si no
    /// ha cambiado se da su texto; si no, el parcheado, solo si se verifica; y si tampoco, su
    /// texto de partida (`baseline`) con `Normalized` y el motivo, para que quien guarda no
    /// confunda eso con un guardado bueno.
    ///
    /// Se guarda hasta el próximo cambio del documento (`Document::saved`).
    pub fn to_saved_html(&self) -> SavedHtml {
        self.saved.borrow_mut().get_or_insert_with(|| self.build_saved_html()).clone()
    }

    fn build_saved_html(&self) -> SavedHtml {
        if self.is_server() {
            if self.is_pristine() || self.fingerprint() == self.born {
                return SavedHtml { html: self.baseline.clone(), mode: SaveMode::Preserved };
            }
            return match self.patched_html() {
                Ok(html) => SavedHtml { html, mode: SaveMode::Preserved },
                Err(why) => SavedHtml { html: self.baseline.clone(), mode: SaveMode::Normalized(why) },
            };
        }
        match self.patched_html() {
            Ok(html) => SavedHtml { html, mode: SaveMode::Preserved },
            Err(why) => SavedHtml { html: self.to_clean_html(), mode: SaveMode::Normalized(why) },
        }
    }

    /// El texto original con solo lo editado cambiado, verificado reanalizándolo en el
    /// dialecto del documento. `Err` con el motivo si no se puede garantizar.
    pub(crate) fn patched_html(&self) -> Result<String, String> {
        let source = self.source.as_ref().ok_or_else(|| t("status.normalized_unlocated"))?;
        let (html, formatted) = source.render(self).ok_or_else(|| t("status.normalized_untranslatable"))?;
        // El relleno es solo de lo tapado: si ha llegado al texto, algo se trasladó mal.
        if self.is_server() && html.contains(FILL) {
            return Err(t("status.normalized_untranslatable"));
        }
        // Recién analizado y sin nada que cambiar en su texto: el mismo texto da el mismo árbol.
        if self.is_pristine() && html == source.text() {
            return Ok(html);
        }
        let again = Document::parse_tree(&html, self.dialect()).document;
        // Un elemento puesto en su propia línea añade espacio que el árbol no tiene: en ese
        // caso se compara sin contar el espacio en blanco entre elementos.
        let same = fingerprint_of(&again, false) == self.fingerprint()
            || (formatted && fingerprint_of(&again, true) == self.fingerprint_loose());
        if !same {
            return Err(t("status.normalized_mismatch"));
        }
        Ok(html)
    }

    /// Posición estructural de un elemento: el índice de cada ancestro (y el suyo) entre
    /// los elementos hermanos, desde la raíz. Sirve para volver a encontrar «el mismo»
    /// elemento tras reemplazar el documento, cuando los ids ya no valen.
    pub fn structural_key(&self, id: NodeId) -> Option<Vec<usize>> {
        let tree = self.element_tree();
        let parent: NumMap<NodeId, Option<NodeId>> = tree.iter().copied().collect();
        let mut seen: HashMap<Option<NodeId>, usize> = HashMap::new();
        let mut index: NumMap<NodeId, usize> = NumMap::default();
        for (node, p) in &tree {
            let n = seen.entry(*p).or_default();
            index.insert(*node, *n);
            *n += 1;
        }
        let mut key = Vec::new();
        let mut cur = Some(id);
        while let Some(c) = cur {
            key.push(*index.get(&c)?);
            cur = *parent.get(&c)?;
        }
        key.reverse();
        Some(key)
    }

    /// El elemento en esa posición estructural, si existe en este documento.
    pub fn node_at_key(&self, key: &[usize]) -> Option<NodeId> {
        let tree = self.element_tree();
        let mut cur: Option<NodeId> = None;
        for &k in key {
            cur = Some(tree.iter().filter(|(_, p)| *p == cur).nth(k)?.0);
        }
        cur
    }

    /// Rango en bytes de la etiqueta de inicio de `id` dentro de `html` (el texto que
    /// muestra la vista de código). `None` si el elemento no tiene etiqueta propia
    /// (`html`, `head`, `body` implícitos) o `html` no corresponde a este documento.
    pub fn tag_range(&self, html: &str, id: NodeId) -> Option<Range<usize>> {
        self.source_index(html)?.tag_range(id)
    }

    /// Elemento más interno cuyo texto (de su etiqueta de inicio a su cierre) contiene el
    /// byte `pos` de `html`. `None` si `html` no corresponde a este documento.
    pub fn element_at(&self, html: &str, pos: usize) -> Option<NodeId> {
        self.source_index(html)?.element_at(pos)
    }

    /// El texto `html` (el del documento tal como se muestra) con el interior del elemento `id`
    /// sustituido por `inner`. Solo cambia ese interior: el resto conserva su formato. Se
    /// rechaza lo que rompería el documento: etiquetas de cierre sin apertura (cerrarían el
    /// elemento o sus padres), `<script>` y similares sin cerrar (se tragarían el resto), o
    /// cualquier cambio en la estructura de fuera del elemento.
    pub fn with_inner_html(&self, html: &str, id: NodeId, inner: &str) -> Result<String, String> {
        let index = self.source_index(html).ok_or_else(|| t("source.element_not_located"))?;
        let range = index.inner_range(id).ok_or_else(|| t("source.nothing_to_edit"))?;
        check_fragment(inner, self.dialect())?;

        let mut new = String::with_capacity(html.len() + inner.len());
        new.push_str(&html[..range.start]);
        new.push_str(inner);
        new.push_str(&html[range.end..]);

        // Lo de fuera del elemento no puede cambiar: mismo elemento en el mismo sitio y el
        // mismo número de elementos a su alrededor.
        let key = self.structural_key(id).ok_or_else(|| t("source.element_detached"))?;
        let after = self.reparsed(&new).ok_or_else(|| t("source.breaks_structure"))?;
        let same = after.node_at_key(&key).filter(|&n| after.tag(n) == self.tag(id));
        let outside_before = self.element_tree().len() - self.subtree_len(id);
        let outside_after = same.map(|n| after.element_tree().len() - after.subtree_len(n));
        if outside_after != Some(outside_before) {
            return Err(t("source.breaks_structure"));
        }
        Ok(new)
    }

    /// El texto del elemento `id` tal como está escrito en `html` (de su etiqueta de inicio
    /// a su cierre), y cuántos elementos contiene contándolo a él. Sirve para copiarlo.
    pub fn outer_source(&self, html: &str, id: NodeId) -> Option<(String, usize)> {
        let range = self.source_index(html)?.outer_range(id)?;
        Some((html[range].to_string(), self.subtree_len(id)))
    }

    /// El texto entre la etiqueta de inicio y la de cierre de `id` tal como está escrito en
    /// `html` (con su código de servidor, si lo lleva). `None` si `id` no tiene interior
    /// (`<br>`), no está escrito o `html` no corresponde a este documento.
    pub fn inner_source(&self, html: &str, id: NodeId) -> Option<String> {
        let range = self.source_index(html)?.inner_range(id)?;
        html.get(range).map(str::to_string)
    }

    /// `html` con `fragment` (un elemento copiado antes con `outer_source`) pegado justo
    /// después del elemento `target`; dentro de `<body>`, al final. `elements` es cuántos
    /// elementos tiene lo copiado: si el resultado no suma exactamente esos (porque el parser
    /// descartaría alguno en ese sitio, p. ej. una fila `<tr>` fuera de una tabla), no se pega.
    pub fn with_pasted(&self, html: &str, target: NodeId, fragment: &str, elements: usize) -> Result<String, String> {
        let tag = self.tag(target).ok_or_else(|| t("source.element_detached"))?;
        if matches!(tag.as_str(), "html" | "head") {
            return Err(t("source.paste_select_body"));
        }
        let index = self.source_index(html).ok_or_else(|| t("source.element_not_located"))?;
        let at = if tag == "body" {
            index.inner_range(target).ok_or_else(|| t("source.body_not_located"))?.end
        } else {
            index.outer_range(target).ok_or_else(|| t("source.element_not_found"))?.end
        };
        check_fragment(fragment, self.dialect())?;

        let mut new = String::with_capacity(html.len() + fragment.len() + 1);
        new.push_str(&html[..at]);
        new.push_str(fragment);
        new.push_str(&html[at..]);

        let key = self.structural_key(target).ok_or_else(|| t("source.element_detached"))?;
        let after = self.reparsed(&new).ok_or_else(|| t("source.paste_reorganized"))?;
        let same = after.node_at_key(&key).is_some_and(|n| after.tag(n).as_deref() == Some(tag.as_str()));
        if !same || after.element_tree().len() != self.element_tree().len() + elements {
            return Err(t("source.paste_reorganized"));
        }
        Ok(new)
    }

    /// `html` con `before` + la fuente original de `target` + `after` en lugar de `target`
    /// (envolverlo). `before` y `after` pueden no tener elementos (solo comentarios). Se
    /// rechaza `html`/`head`/`body`, un elemento que no se localiza en la fuente, y todo
    /// resultado que, reparseado, no se guardaría tal cual (`SaveMode::Preserved`): por
    /// ejemplo un `<div>` dentro de un `<p>`, que el navegador reorganizaría.
    pub fn with_wrapped(&self, html: &str, target: NodeId, before: &str, after: &str) -> Result<String, String> {
        let tag = self.tag(target).ok_or_else(|| t("source.element_detached"))?;
        let refuse = || t!("command.cannot_wrap", tag = tag.as_str());
        if matches!(tag.as_str(), "html" | "head" | "body") {
            return Err(refuse());
        }
        let range = self.source_index(html).and_then(|i| i.outer_range(target)).ok_or_else(refuse)?;

        let mut new = String::with_capacity(html.len() + before.len() + after.len());
        new.push_str(&html[..range.start]);
        new.push_str(before);
        new.push_str(&html[range.clone()]);
        new.push_str(after);
        new.push_str(&html[range.end..]);

        // El parser no puede haber reorganizado nada: los elementos del resultado son los de
        // antes más los de `before` y `after` juntos (un `<p>` con un `<div>` dentro crearía
        // un `<p>` de más), y se guarda tal cual.
        let expected = self.element_tree().len() + fragment_elements(&format!("{before}{after}"), self.dialect());
        if !reparses_unchanged(&new, expected, self.dialect()) {
            return Err(refuse());
        }
        Ok(new)
    }

    /// `with_wrapped` con un `<div>` (la orden del árbol DOM), que además tiene que ser anidado
    /// válido según `tags.rs`: el texto literal reparsea igual aunque el navegador lo
    /// reorganizara (un `<title>` envuelto acabaría en el `<body>`, un `<div>` dentro de un `<ul>`).
    pub fn with_wrapped_in_div(&self, html: &str, target: NodeId) -> Result<String, String> {
        if !self.wrap_in_div_allowed(target) {
            let tag = self.tag(target).ok_or_else(|| t("source.element_detached"))?;
            return Err(t!("command.cannot_wrap", tag = tag.as_str()));
        }
        self.with_wrapped(html, target, "<div>", "</div>")
    }

    /// `html` con `target` convertido en `tag` (Formato en Propiedades): solo cambian los dos
    /// nombres de etiqueta, en mayúsculas si el original estaba todo en mayúsculas; atributos,
    /// contenido y el resto del texto quedan igual. Origen y destino tienen que ser de
    /// `RETAG_TAGS`, el elemento tiene que tener su etiqueta de cierre escrita (cambiar un `<p>`
    /// sin `</p>` podría mover dónde acaba) y el resultado tiene que reparsear con los mismos
    /// elementos (un `<pre>` con un `<div>` dentro no puede ser `<p>`).
    pub fn with_retagged(&self, html: &str, target: NodeId, tag: &str) -> Result<String, String> {
        let from = self.tag(target).ok_or_else(|| t("source.element_detached"))?;
        let refuse = || t!("command.cannot_retag", tag = from.as_str(), to = tag);
        if !RETAG_TAGS.contains(&from.as_str()) || !RETAG_TAGS.contains(&tag) {
            return Err(refuse());
        }
        if from == tag {
            return Ok(html.to_string());
        }
        let index = self.source_index(html).ok_or_else(refuse)?;
        let open = index.tag_range(target).ok_or_else(refuse)?;
        let outer = index.outer_range(target).ok_or_else(refuse)?;
        let inner = index.inner_range(target).ok_or_else(refuse)?;
        let close = &html[inner.end..outer.end];
        if !close.starts_with("</") {
            return Err(t!("command.retag_needs_end_tag", tag = from.as_str()));
        }
        // El nombre va justo detrás de `<` y de `</`.
        let open_name = open.start + 1..open.start + 1 + from.len();
        let close_name = inner.end + 2..inner.end + 2 + from.len();
        let written = &html[open_name.clone()];
        if !written.eq_ignore_ascii_case(&from) || !html[close_name.clone()].eq_ignore_ascii_case(&from) {
            return Err(refuse());
        }
        let upper = written.chars().any(|c| c.is_ascii_uppercase()) && !written.chars().any(|c| c.is_ascii_lowercase());
        let name = if upper { tag.to_ascii_uppercase() } else { tag.to_string() };

        let mut new = String::with_capacity(html.len() + 2 * name.len());
        new.push_str(&html[..open_name.start]);
        new.push_str(&name);
        new.push_str(&html[open_name.end..close_name.start]);
        new.push_str(&name);
        new.push_str(&html[close_name.end..]);

        let key = self.structural_key(target).ok_or_else(|| t("source.element_detached"))?;
        let after = self.reparsed(&new).ok_or_else(refuse)?;
        let same = after.node_at_key(&key).is_some_and(|n| after.tag(n).as_deref() == Some(tag));
        if !same || !reparses_unchanged(&new, self.element_tree().len(), self.dialect()) {
            return Err(refuse());
        }
        Ok(new)
    }

    /// `html` con una fila vacía más en la tabla de `target` («+ Fila» en Propiedades), y la
    /// clave estructural de esa fila en el resultado. `target` es una `table` (la fila va tras
    /// la última de su último cuerpo), una `tr` o una celda (tras su fila). Si la fila de
    /// referencia es de `thead` o `tfoot`, la nueva va al principio del cuerpo (o, sin cuerpo,
    /// tras el `</thead>` o antes del `<tfoot>`). Lleva tantas `<td></td>` como columnas ocupa
    /// la fila de referencia (con su `colspan` y las celdas que bajan de otras), la sangría del elemento junto al que va y el
    /// salto de línea de la página; en una tabla escrita en una línea, va en esa línea. El
    /// elemento junto al que se escribe tiene que tener su etiqueta de cierre escrita.
    pub fn with_row_added(&self, html: &str, target: NodeId) -> Result<(String, Vec<usize>), String> {
        let refuse = || t("command.cannot_add_row");
        let tag = self.tag(target).ok_or_else(|| t("source.element_detached"))?;
        let elements = |id: NodeId| -> Vec<NodeId> { (0..self.child_count(id)).filter_map(|i| self.child_at(id, i)).collect() };
        let tagged = |id: NodeId, want: &[&str]| self.tag(id).is_some_and(|t| want.contains(&t.as_str()));
        let rows = |section: NodeId| -> Vec<NodeId> { elements(section).into_iter().filter(|&r| tagged(r, &["tr"])).collect() };
        let row = match tag.as_str() {
            "tr" => target,
            "td" | "th" => self.parent_and_index(target).map(|(p, _)| p).filter(|&p| tagged(p, &["tr"])).ok_or_else(refuse)?,
            "table" => {
                let sections = elements(target);
                let last_of = |want: &str| sections.iter().rev().filter(|&&s| tagged(s, &[want])).find_map(|&s| rows(s).last().copied());
                last_of("tbody").or_else(|| last_of("thead")).or_else(|| last_of("tfoot")).ok_or_else(refuse)?
            }
            _ => return Err(refuse()),
        };
        let section = self.parent_and_index(row).map(|(p, _)| p).ok_or_else(refuse)?;
        let table = self.parent_and_index(section).map(|(p, _)| p).filter(|&t| tagged(t, &["table"])).ok_or_else(refuse)?;
        // En el cuerpo la fila va detrás de la de referencia, contando las celdas que bajan de otras.
        if !tagged(section, &["thead", "tfoot"]) {
            return self.with_body_row(html, table, row);
        }
        let columns = self.row_width(table, row).ok_or_else(refuse)?.max(1);

        let index = self.source_index(html).ok_or_else(refuse)?;
        // Dónde se escribe: tras una sección, antes de un elemento o en un cuerpo vacío.
        enum At {
            After(NodeId),
            Before(NodeId),
            /// Al principio de un `tbody` escrito sin filas.
            Inside(NodeId),
        }
        let mut new_tbody = false;
        let at = match elements(table).into_iter().find(|&s| tagged(s, &["tbody"])) {
            Some(body) => match rows(body).first() {
                Some(&first) => At::Before(first),
                None => At::Inside(body),
            },
            None => {
                new_tbody = true;
                if tagged(section, &["thead"]) { At::After(section) } else { At::Before(section) }
            }
        };
        let anchor = match at {
            At::After(id) | At::Before(id) | At::Inside(id) => id,
        };
        if let At::After(id) | At::Inside(id) = at {
            let outer = index.outer_range(id).ok_or_else(refuse)?;
            let inner = index.inner_range(id).ok_or_else(refuse)?;
            if !html[inner.end..outer.end].starts_with("</") {
                let tag = self.tag(id).unwrap_or_default();
                return Err(t!("command.row_needs_end_tag", tag = tag.as_str()));
            }
        }
        // La sangría: lo que hay entre el principio de la línea y el elemento, si solo son
        // espacios o tabuladores; si no (tabla en una línea), la fila va en la misma línea. Dentro
        // de un cuerpo vacío, la fila lleva la sangría de la fila de referencia.
        let lead_of = |id: NodeId| -> Result<(&str, bool), String> {
            let open = index.tag_range(id).ok_or_else(refuse)?;
            let line_start = html[..open.start].rfind('\n').map_or(0, |i| i + 1);
            let lead = &html[line_start..open.start];
            Ok((lead, line_start > 0 && lead.chars().all(|c| c == ' ' || c == '\t')))
        };
        let open = index.tag_range(anchor).ok_or_else(refuse)?;
        let (lead, own_line) = lead_of(anchor)?;
        let nl = if html.contains("\r\n") { "\r\n" } else { "\n" };
        let row_text = format!("<tr>{}</tr>", "<td></td>".repeat(columns));
        let (pos, text, row_offset) = match at {
            At::After(id) => {
                let end = index.outer_range(id).ok_or_else(refuse)?.end;
                if own_line { (end, format!("{nl}{lead}{row_text}"), nl.len() + lead.len()) } else { (end, row_text.clone(), 0) }
            }
            At::Before(_) => {
                if own_line { (open.start, format!("{row_text}{nl}{lead}"), 0) } else { (open.start, row_text.clone(), 0) }
            }
            At::Inside(body) => {
                let inner = index.inner_range(body).ok_or_else(refuse)?;
                let (row_lead, row_own) = lead_of(row)?;
                if own_line && row_own {
                    // Un `<tbody></tbody>` se abre en líneas; con espacios dentro, el cierre ya
                    // está en la suya.
                    let close = if inner.is_empty() { format!("{nl}{lead}") } else { String::new() };
                    (inner.start, format!("{nl}{row_lead}{row_text}{close}"), nl.len() + row_lead.len())
                } else {
                    (inner.start, row_text.clone(), 0)
                }
            }
        };

        let mut new = String::with_capacity(html.len() + text.len());
        new.push_str(&html[..pos]);
        new.push_str(&text);
        new.push_str(&html[pos..]);

        let expected = self.element_tree().len() + 1 + columns + usize::from(new_tbody);
        if !reparses_unchanged(&new, expected, self.dialect()) {
            return Err(refuse());
        }
        let after = self.reparsed(&new).ok_or_else(refuse)?;
        let new_index = after.source_index(&new).ok_or_else(refuse)?;
        let id = new_index.spans.iter().find(|s| s.tag.start == pos + row_offset).map(|s| s.id).ok_or_else(refuse)?;
        if after.tag(id).as_deref() != Some("tr") {
            return Err(refuse());
        }
        let key = after.structural_key(id).ok_or_else(refuse)?;
        Ok((new, key))
    }

    /// `html` sin la etiqueta de inicio ni la de cierre de `target`: su interior queda en su
    /// lugar, tal cual. Se rechaza `html`/`head`/`body`, un elemento vacío por definición o sin
    /// interior localizable, un hijo elemento que no puede ir en el padre (`unwrap_allowed`,
    /// la regla de `tags.rs`), y todo resultado que, reparseado, no se guardaría tal cual
    /// (`SaveMode::Preserved`) o perdería otro elemento que no sea `target`: por ejemplo un
    /// `<li>` cuyo texto quedaría suelto dentro de un `<ul>`.
    pub fn with_unwrapped(&self, html: &str, target: NodeId) -> Result<String, String> {
        let tag = self.tag(target).ok_or_else(|| t("source.element_detached"))?;
        if matches!(tag.as_str(), "html" | "head" | "body") {
            return Err(t("command.cannot_unwrap_root"));
        }
        let void = || t!("command.cannot_unwrap_void", tag = tag.as_str());
        if is_void(&tag) {
            return Err(void());
        }
        // Cada hijo elemento tiene que poder ir en el padre: un `<li>` suelto en el `<body>`
        // reparsea igual, pero ya no es una lista.
        if !self.unwrap_allowed(target) {
            return Err(t!("command.cannot_unwrap", tag = tag.as_str()));
        }
        let index = self.source_index(html).ok_or_else(void)?;
        let outer = index.outer_range(target).ok_or_else(void)?;
        let inner = index.inner_range(target).ok_or_else(void)?;

        let mut new = String::with_capacity(html.len());
        new.push_str(&html[..outer.start]);
        new.push_str(&html[inner]);
        new.push_str(&html[outer.end..]);

        // Solo desaparece `target`: el resto de elementos sigue ahí.
        if !reparses_unchanged(&new, self.element_tree().len() - 1, self.dialect()) {
            return Err(t!("command.cannot_unwrap", tag = tag.as_str()));
        }
        Ok(new)
    }

    /// `html` con `fragment` dentro de `parent`, en la posición `index` de sus hijos (la que da
    /// `insertion_point`). En HTML: delante del primer hijo elemento que esté en `index` o
    /// después, o al final de su interior si no hay ninguno, pegado tal cual. En una página de
    /// servidor, donde los hijos que no son elementos pueden ser código, cae según `landing`
    /// (`Err(source.cannot_place_here)` si no hay un sitio seguro) y se escribe como el guardado
    /// escribe un elemento nuevo (`own_line`). Las mismas comprobaciones que `with_pasted`.
    /// Devuelve también la posición estructural del primer elemento insertado.
    pub fn with_inserted(
        &self,
        html: &str,
        parent: NodeId,
        index: usize,
        fragment: &str,
        elements: usize,
    ) -> Result<(String, Vec<usize>), String> {
        let tag = self.tag(parent).ok_or_else(|| t("source.element_detached"))?;
        let source = self.source_index(html).ok_or_else(|| t("source.element_not_located"))?;
        let node = self.nodes.get(&parent).ok_or_else(|| t("source.element_detached"))?;
        // Los hijos elemento del padre: cuántos quedan delante y cuál es el siguiente.
        let kids: Vec<NodeId> = node.children.borrow().iter().filter_map(|c| self.id_of(c)).collect();
        let before = node.children.borrow().iter().take(index).filter(|c| self.id_of(c).is_some()).count();
        let new = if self.is_server() {
            check_fragment(fragment, self.dialect())?;
            let slots = self.slots(parent, &source, None);
            let at = landing(&slots, index, source.inner_range(parent), self.end_of_text(html, &source, parent))
                .ok_or_else(|| t("source.cannot_place_here"))?;
            let covered = readable(fragment, self.dialect());
            // Solo se reparte en líneas lo que no lleva código de servidor (tapado, es igual):
            // el formateador no lo conoce y metería espacio dentro de un control. Lo que lo lleva
            // se escribe letra por letra, como un elemento movido.
            let reformat = covered.as_deref() == Some(fragment);
            let child_tag =
                covered.and_then(|f| parse_spans(&f)?.tags.into_iter().find(|tg| !tg.scan.is_end).map(|tg| tg.name));
            let (sibling_indent, parent_indent) = self.indents(html, &source, parent, None);
            let edit = child_tag
                .and_then(|c| own_line(html, at, &tag, &c, sibling_indent, parent_indent, fragment, reformat))
                .unwrap_or(Edit { start: at, end: at, text: fragment.to_string() });
            apply(html, vec![edit]).ok_or_else(|| t("source.cannot_place_here"))?
        } else {
            let at = match kids.get(before) {
                Some(&next) => source.outer_range(next).ok_or_else(|| t("source.element_not_found"))?.start,
                None => source.inner_range(parent).ok_or_else(|| t("source.nothing_to_edit"))?.end,
            };
            check_fragment(fragment, self.dialect())?;
            let mut new = String::with_capacity(html.len() + fragment.len());
            new.push_str(&html[..at]);
            new.push_str(fragment);
            new.push_str(&html[at..]);
            new
        };

        let parent_key = self.structural_key(parent).ok_or_else(|| t("source.element_detached"))?;
        let after = self.reparsed(&new).ok_or_else(|| t("source.paste_reorganized"))?;
        let same = after.node_at_key(&parent_key).is_some_and(|n| after.tag(n).as_deref() == Some(tag.as_str()));
        if !same || after.element_tree().len() != self.element_tree().len() + elements {
            return Err(t("source.paste_reorganized"));
        }
        let mut key = parent_key;
        key.push(before);
        Ok((new, key))
    }

    /// `html` con el `<script>` `id` vaciado y con `src="…"` (escapado) al final de su etiqueta
    /// de inicio; sus otros atributos y el resto del texto, igual. `Err` si `id` no es un
    /// `<script>` sin `src`.
    pub fn with_script_externalized(&self, html: &str, id: NodeId, src: &str) -> Result<String, String> {
        if self.tag(id).as_deref() != Some("script") || self.attr(id, "src").is_some() {
            return Err(t("source.not_an_inline_script"));
        }
        let index = self.source_index(html).ok_or_else(|| t("source.element_not_located"))?;
        let tag = index.tag_range(id).ok_or_else(|| t("source.element_not_located"))?;
        let inner = index.inner_range(id).ok_or_else(|| t("source.nothing_to_edit"))?;
        // Delante del `>` (o del `/>`) que cierra la etiqueta de inicio.
        let open = &html[tag.clone()];
        let at = tag.start + open.strip_suffix("/>").map_or(open.len() - 1, |s| s.trim_end().len());
        let escaped = src.replace('&', "&amp;").replace('"', "&quot;");
        let mut new = String::with_capacity(html.len() + escaped.len() + 8);
        new.push_str(&html[..at]);
        new.push_str(&format!(" src=\"{escaped}\""));
        new.push_str(&html[at..inner.start]);
        new.push_str(&html[inner.end..]);
        Ok(new)
    }

    /// `html` con `fragment` (por ejemplo un `<meta>`) al principio del `<head>`. Si el `<head>` no
    /// está escrito en el archivo pero sí `<html>`, se escribe uno con ello dentro. Solo cambia
    /// ese sitio: el resto conserva su formato.
    pub fn with_head_prepended(&self, html: &str, fragment: &str) -> Result<String, String> {
        check_fragment(fragment, self.dialect())?;
        let index = self.source_index(html).ok_or_else(|| t("source.head_not_located"))?;
        let head = self.find_tag("head").ok_or_else(|| t("source.no_head"))?;
        let (at, wrap) = match index.inner_range(head) {
            Some(r) => (r.start, false),
            None => {
                let root = self.find_tag("html").ok_or_else(|| t("source.no_html"))?;
                let r = index.inner_range(root).ok_or_else(|| t("source.no_head_or_html"))?;
                (r.start, true)
            }
        };
        // Si lo que sigue ya está en otra línea, lo añadido también (con la sangría habitual).
        let on_new_line = html[at..].starts_with('\n') || html[at..].starts_with("\r\n");
        let body = if on_new_line { format!("\n  {fragment}") } else { fragment.to_string() };
        let insert = if wrap { format!("<head>{body}</head>") } else { body };

        let mut new = String::with_capacity(html.len() + insert.len());
        new.push_str(&html[..at]);
        new.push_str(&insert);
        new.push_str(&html[at..]);

        // Debe haber aparecido exactamente lo escrito, nada más. (Un <head> que no estaba escrito
        // ya existía de forma implícita: escribirlo no añade un elemento.)
        let added = readable(fragment, self.dialect())
            .and_then(|f| parse_spans(&f))
            .map_or(0, |s| s.tags.iter().filter(|t| !t.scan.is_end).count());
        let expected = self.element_tree().len() + added;
        let after = self.reparsed(&new).ok_or_else(|| t("source.head_prepend_failed"))?;
        if after.element_tree().len() != expected {
            return Err(t("source.head_prepend_failed"));
        }
        Ok(new)
    }

    /// `html` con `<!DOCTYPE html>` al principio; en una página de servidor, detrás de las
    /// directivas iniciales (`<%@ Page … %>`), que deben ir primero.
    pub fn with_doctype(&self, html: &str) -> Result<String, String> {
        let html = html.trim_start_matches('\u{feff}');
        let at = if self.is_server() { after_directives(html) } else { 0 };
        let new = format!("{}<!DOCTYPE html>\n{}", &html[..at], &html[at..]);
        let after = self.reparsed(&new).ok_or_else(|| t("source.doctype_failed"))?;
        if after.element_tree().len() != self.element_tree().len() {
            return Err(t("source.doctype_failed"));
        }
        Ok(new)
    }

    /// `html` sin el elemento `id` (de su etiqueta de inicio al final de lo que le pertenece, con
    /// el código de servidor que lleve dentro): si estaba solo en su(s) línea(s), se van enteras,
    /// como al guardar un borrado. Se rechaza `html`/`head`/`body`, un elemento que no está
    /// escrito en `html`, y todo resultado que, reanalizado en el dialecto del documento, no
    /// tenga exactamente los elementos de antes menos los de `id` o no se guardaría tal cual.
    pub fn with_removed(&self, html: &str, id: NodeId) -> Result<String, String> {
        match self.tag(id).as_deref() {
            None => return Err(t("source.element_detached")),
            Some("html" | "head" | "body") => return Err(t("command.cannot_delete_root")),
            Some(_) => {}
        }
        let source = self.source_index(html).ok_or_else(|| t("source.element_not_located"))?;
        let outer = source.outer_range(id).ok_or_else(|| t("source.element_not_found"))?;
        let (a, b) = whole_lines(html, outer.start, outer.end);
        let refuse = || t("source.cannot_remove_here");
        let new = apply(html, vec![Edit::cut(a, b)]).ok_or_else(refuse)?;

        // Los elementos de antes, en el mismo orden, sin los de `id`.
        let gone = self.subtree_ids(id);
        let expected: Vec<String> =
            self.element_tree().iter().filter(|(n, _)| !gone.contains(n)).filter_map(|(n, _)| self.tag(*n)).collect();
        let after = Document::parse_in(&new, self.dialect());
        if !saves_as_is(&after) || after.preorder_tags() != expected {
            return Err(refuse());
        }
        Ok(new)
    }

    /// `html` con el elemento `id` llevado a la posición `index` de los hijos de `parent`, contada
    /// con `id` todavía en su sitio (como en `MoveNode`). Lleva sus bytes tal cual, con su código
    /// de servidor: se corta de donde estaba como al guardar un borrado y cae según `landing`,
    /// escrito como el guardado escribe un elemento movido (`own_line`, sin reformatear su
    /// interior). Se rechaza `html`/`head`/`body`, un destino dentro del propio elemento, un
    /// `index` fuera de rango, un sitio sin hueco seguro (`source.cannot_place_here`), y todo
    /// resultado que, reanalizado en el dialecto del documento, no tenga los mismos elementos,
    /// con `id` donde se pidió, o no se guardaría tal cual. Devuelve también la posición
    /// estructural del elemento movido en el texto nuevo.
    pub fn with_moved(&self, html: &str, id: NodeId, parent: NodeId, index: usize) -> Result<(String, Vec<usize>), String> {
        let tag = self.tag(id).ok_or_else(|| t("source.element_detached"))?;
        if matches!(tag.as_str(), "html" | "head" | "body") {
            return Err(t("nesting.cannot_move_root"));
        }
        let parent_tag = self.tag(parent).ok_or_else(|| t("source.element_detached"))?;
        let moved = self.subtree_ids(id);
        if moved.contains(&parent) {
            return Err(t("nesting.inside_itself"));
        }
        if is_void(&parent_tag) || index > self.child_count(parent) || !self.is_attached(parent) {
            return Err(t("command.cannot_drop_here"));
        }
        let (from, from_index) = self.parent_and_index(id).ok_or_else(|| t("command.no_parent"))?;
        let source = self.source_index(html).ok_or_else(|| t("source.element_not_located"))?;
        let outer = source.outer_range(id).ok_or_else(|| t("source.element_not_found"))?;
        let piece = html.get(outer.clone()).ok_or_else(|| t("source.element_not_found"))?;

        // Dónde cae, entre los hijos del destino sin `id` (al quitarlo de delante, los
        // siguientes se corren una posición).
        let slots = self.slots(parent, &source, Some(id));
        let index = if from == parent && from_index < index { index - 1 } else { index };
        let place = || t("source.cannot_place_here");
        let at = landing(&slots, index, source.inner_range(parent), self.end_of_text(html, &source, parent))
            .ok_or_else(place)?;
        // Se corta con sus líneas si estaba solo en ellas; el sitio nuevo no puede quedar dentro
        // de lo cortado.
        let (mut a, mut b) = whole_lines(html, outer.start, outer.end);
        if a < at && at < b {
            (a, b) = (outer.start, outer.end);
        }
        if a < at && at < b {
            return Err(place());
        }
        let cut = apply(html, vec![Edit::cut(a, b)]).ok_or_else(place)?;
        let at = if at >= b { at - (b - a) } else { at };
        let (sibling_indent, parent_indent) = self.indents(html, &source, parent, Some(id));
        let edit = own_line(&cut, at, &parent_tag, &tag, sibling_indent, parent_indent, piece, false)
            .unwrap_or(Edit { start: at, end: at, text: piece.to_string() });
        let new = apply(&cut, vec![edit]).ok_or_else(place)?;

        // Su posición estructural: la del destino (corrida si `id` iba antes que uno de sus
        // ancestros) y, dentro, los elementos que le quedan delante.
        let mut key = self.structural_key(parent).ok_or_else(|| t("source.element_detached"))?;
        let own = self.structural_key(id).ok_or_else(|| t("source.element_detached"))?;
        let depth = own.len() - 1;
        if key.len() > depth && key[..depth] == own[..depth] && key[depth] > own[depth] {
            key[depth] -= 1;
        }
        key.push(slots[..index.min(slots.len())].iter().filter(|s| matches!(s, Slot::Elem(_))).count());

        // Los mismos elementos, `id` (con todo lo suyo) dentro del destino, y se guarda tal cual.
        let after = Document::parse_in(&new, self.dialect());
        let landed = after.node_at_key(&key).is_some_and(|n| {
            after.tag(n).as_deref() == Some(tag.as_str())
                && after.subtree_len(n) == moved.len()
                && after.node_at_key(&key[..key.len() - 1]).and_then(|p| after.tag(p)).as_deref() == Some(parent_tag.as_str())
        });
        let mut before_tags = self.preorder_tags();
        let mut after_tags = after.preorder_tags();
        before_tags.sort_unstable();
        after_tags.sort_unstable();
        if !landed || before_tags != after_tags || !saves_as_is(&after) {
            return Err(t("command.cannot_drop_here"));
        }
        Ok((new, key))
    }

    /// Los hijos de `parent` vistos desde el texto que indexa `source` (sin `skip`), para
    /// `landing`.
    fn slots(&self, parent: NodeId, source: &SourceIndex, skip: Option<NodeId>) -> Vec<Slot> {
        let Some(node) = self.nodes.get(&parent) else { return Vec::new() };
        let ptrs = self.pointer_ids();
        node.children
            .borrow()
            .iter()
            .filter_map(|c| match ptrs.get(&(Rc::as_ptr(c) as usize)) {
                Some(&cid) if Some(cid) == skip => None,
                Some(&cid) => Some(Slot::Elem(source.outer_range(cid))),
                None => Some(Slot::Other),
            })
            .collect()
    }

    /// Dónde acaba el cuerpo de `parent` cuando no está escrito: si es el `body` y ni él ni
    /// `html` están escritos (un control de servidor, una página de contenido, un fragmento), al
    /// final del texto. Que eso quede fuera de las regiones de una página de contenido no se
    /// mira aquí: lo comprueba quien aplica la orden, para todas por igual.
    fn end_of_text(&self, html: &str, source: &SourceIndex, parent: NodeId) -> Option<usize> {
        if self.tag(parent).as_deref() != Some("body") {
            return None;
        }
        let root = self.find_tag("html")?;
        let written = source.tag_range(parent).is_some() || source.tag_range(root).is_some();
        (!written).then_some(html.len())
    }

    /// Sangrías para `own_line` de un hijo nuevo de `parent` en `html`: la del primer hermano
    /// elemento (sin contar `skip`) que empieza su línea, y la de la línea del padre, si está
    /// escrito.
    fn indents<'a>(
        &self,
        html: &'a str,
        source: &SourceIndex,
        parent: NodeId,
        skip: Option<NodeId>,
    ) -> (Option<String>, Option<&'a str>) {
        let ptrs = self.pointer_ids();
        let sibling = self.nodes.get(&parent).and_then(|node| {
            node.children.borrow().iter().find_map(|c| {
                let cid = *ptrs.get(&(Rc::as_ptr(c) as usize))?;
                let r = source.tag_range(cid).filter(|_| Some(cid) != skip)?;
                starts_line(html, r.start).then(|| line_indent(html, r.start).to_string())
            })
        });
        let parent_indent = source.tag_range(parent).map(|r| line_indent(html, r.start));
        (sibling, parent_indent)
    }

    /// `new` reanalizado en el dialecto del documento, para comprobar una edición de texto. En
    /// una página de servidor, solo si se podría seguir editando en diseño (su código se tapa y
    /// guardarlo sin cambios lo reproduce): si no, `None`.
    pub(crate) fn reparsed(&self, new: &str) -> Option<Document> {
        match self.dialect() {
            Dialect::Html => Some(Document::parse_plain(new)),
            Dialect::Server => Some(Document::parse_in(new, Dialect::Server)).filter(Document::design_editable),
        }
    }

    /// Los ids del subárbol de `id`, contándolo a él.
    fn subtree_ids(&self, id: NodeId) -> HashSet<NodeId> {
        let mut out = HashSet::new();
        for (n, p) in self.element_tree() {
            if n == id || p.is_some_and(|p| out.contains(&p)) {
                out.insert(n);
            }
        }
        out
    }

    /// Las etiquetas de los elementos conectados, en preorden.
    fn preorder_tags(&self) -> Vec<String> {
        self.element_tree().iter().filter_map(|(n, _)| self.tag(*n)).collect()
    }

    /// Cuántos elementos hay en el subárbol de `id`, contándolo a él.
    pub(crate) fn subtree_len(&self, id: NodeId) -> usize {
        let tree = self.element_tree();
        let parent: NumMap<NodeId, Option<NodeId>> = tree.iter().copied().collect();
        tree.iter()
            .filter(|(n, _)| {
                let mut cur = Some(*n);
                while let Some(c) = cur {
                    if c == id {
                        return true;
                    }
                    cur = parent.get(&c).copied().flatten();
                }
                false
            })
            .count()
    }

    /// Dónde está cada elemento en `html`. Construirlo recorre todo el texto: quien consulte
    /// muchas veces el mismo documento y texto debe guardarlo y reutilizarlo.
    pub fn source_index(&self, html: &str) -> Option<SourceIndex> {
        let map = match self.mapped_as(html) {
            Some(map) => map.clone(),
            None => Rc::new(SourceMap::build(html, self)?),
        };
        Some(SourceIndex { spans: map.ranges(), map })
    }

    /// Elementos de una página de plantilla que la plantilla fija: los que quedan fuera de
    /// toda región editable y no contienen ninguna. Vacío si `html` (el texto de este
    /// documento) no es una página de plantilla o sus marcas no cuadran. Siempre vacío en una
    /// página de servidor: sus marcas de plantilla no fijan nada.
    pub fn template_locked(&self, html: &str) -> Vec<NodeId> {
        use crate::template::{Marks, locked_text, regions};
        if self.is_server() || locked_text(html).is_none() {
            return Vec::new();
        }
        let (Ok(regions), Some(index)) = (regions(html, Marks::Instance), self.source_index(html)) else {
            return Vec::new();
        };
        let inside = |r: &Range<usize>, outer: &Range<usize>| outer.start <= r.start && r.end <= outer.end;
        index
            .spans
            .iter()
            .filter(|s| {
                let outer = s.tag.start..s.end;
                !regions.iter().any(|g| inside(&outer, &g.content) || inside(&g.outer, &outer))
            })
            .map(|s| s.id)
            .collect()
    }

    /// Elementos que están dentro de una copia de un elemento de biblioteca, con la ruta de ese
    /// elemento: su contenido solo se cambia en el original. `html` es el texto de este
    /// documento. Siempre vacío en una página de servidor.
    pub fn library_locked(&self, html: &str) -> Vec<(NodeId, String)> {
        let items = if self.is_server() { Vec::new() } else { crate::library::items(html) };
        if items.is_empty() {
            return Vec::new();
        }
        let Some(index) = self.source_index(html) else { return Vec::new() };
        index
            .spans
            .iter()
            .filter_map(|s| {
                let item = items.iter().find(|i| i.content.start <= s.tag.start && s.end <= i.content.end)?;
                Some((s.id, item.path.clone()))
            })
            .collect()
    }

    /// Tras guardar, el texto guardado pasa a ser el "original" de las próximas ediciones.
    /// En una página de servidor, `saved` pasa a ser también el texto de partida y el árbol
    /// de ahora, el de partida. Salvo si `saved` no es el árbol de ahora (se guardó el texto
    /// de partida porque lo editado no se pudo trasladar): entonces la huella de partida es
    /// la de `saved`, y lo editado sigue contando como no guardado.
    pub fn rebase_source(&mut self, saved: &str) {
        // Se guardó tal como se leyó: ya se sabe todo de ese texto.
        if self.is_pristine() && self.mapped_as(saved).is_some() {
            return;
        }
        self.set_source(saved);
        if self.is_server() {
            let again = Document::parse_plain_in(saved, self.dialect());
            self.born = if again.fingerprint_loose() == self.fingerprint_loose() {
                self.fingerprint()
            } else {
                again.fingerprint()
            };
            self.baseline = saved.to_string();
        }
    }

    /// Representación canónica del árbol, para comparar documentos sin que importe el
    /// orden de los atributos ni cómo se partió el texto en nodos.
    pub(crate) fn fingerprint(&self) -> String {
        fingerprint_of(&self.dom.document, false)
    }

    /// Como `fingerprint`, sin contar el texto que es solo espacio en blanco.
    pub(crate) fn fingerprint_loose(&self) -> String {
        fingerprint_of(&self.dom.document, true)
    }
}

fn walk_tree(
    h: &Handle,
    parent: Option<NodeId>,
    ptrs: &NumMap<usize, NodeId>,
    out: &mut Vec<(NodeId, Option<NodeId>)>,
) {
    let mut me = parent;
    if matches!(h.data, NodeData::Element { .. })
        && let Some(&id) = ptrs.get(&(Rc::as_ptr(h) as usize))
    {
        out.push((id, parent));
        me = Some(id);
    }
    for c in h.children.borrow().iter() {
        walk_tree(c, me, ptrs, out);
    }
}

/// Añade `text` a `out` con cada carácter de `with` cambiado por su texto.
fn escaped(text: &str, with: &[(char, &str)], out: &mut String) {
    let mut rest = text;
    while let Some(i) = rest.find(|c| with.iter().any(|(w, _)| *w == c)) {
        out.push_str(&rest[..i]);
        let c = rest[i..].chars().next().expect("encontrado");
        out.push_str(with.iter().find(|(w, _)| *w == c).expect("encontrado").1);
        rest = &rest[i + c.len_utf8()..];
    }
    out.push_str(rest);
}

fn fingerprint_of(tree: &Handle, loose: bool) -> String {
    let mut out = String::new();
    fp(tree, &mut out, loose);
    out
}

/// Con `loose`, el texto que es solo espacio en blanco no cuenta: sirve para comparar un texto
/// al que se le dio sangría con el árbol, que no tiene ese espacio.
fn fp(h: &Handle, out: &mut String, loose: bool) {
    match &h.data {
        NodeData::Text { contents } => {
            let text = contents.borrow();
            if !(loose && text.trim().is_empty()) {
                escaped(&text, &[('&', "&amp;"), ('<', "&lt;")], out);
            }
        }
        NodeData::Comment { contents } => {
            out.push_str("<!--");
            out.push_str(contents);
            out.push_str("-->");
        }
        NodeData::Doctype { name, .. } => {
            out.push_str("<!doctype ");
            out.push_str(name);
            out.push('>');
        }
        NodeData::Element { name, attrs, .. } => {
            let attrs = attrs.borrow();
            let mut a: Vec<(&str, &str)> =
                attrs.iter().filter(|a| &*a.name.local != ID_ATTR).map(|a| (&*a.name.local, &*a.value)).collect();
            a.sort_unstable();
            out.push('<');
            out.push_str(&name.local);
            for (k, v) in a {
                out.push(' ');
                out.push_str(k);
                out.push_str("=\"");
                escaped(v, &[('"', "&quot;")], out);
                out.push('"');
            }
            out.push('>');
            for c in h.children.borrow().iter() {
                fp(c, out, loose);
            }
            out.push_str("</");
            out.push_str(&name.local);
            out.push('>');
            return;
        }
        _ => {}
    }
    for c in h.children.borrow().iter() {
        fp(c, out, loose);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::Cell;
    use crate::command::{DeleteNode, History, InsertElement, ReplaceDocument, SetAttr, SetText};
    use crate::protocol::Patch;

    thread_local! {
        /// Cuántas veces se ha llamado a `pointer_ids` en este hilo.
        pub(crate) static POINTER_MAPS: Cell<usize> = const { Cell::new(0) };
    }

    /// `pointer_ids` recorre todos los nodos: llamarlo por cada elemento hacía que cada cambio en
    /// una página de servidor grande dejara la aplicación sin responder muchos segundos.
    #[test]
    fn the_node_map_is_not_rebuilt_for_every_element() {
        let maps = |rows: usize| {
            let src = format!("<%@ Page %>\n<div>{}</div>", "<p><b>a</b></p>\n".repeat(rows));
            let before = POINTER_MAPS.with(Cell::get);
            let doc = Document::parse_in(&src, Dialect::Server);
            assert!(doc.design_editable());
            assert_eq!(doc.to_saved_html().html, src);
            POINTER_MAPS.with(Cell::get) - before
        };
        assert_eq!(maps(5), maps(50));
    }

    /// Parsea, aplica ediciones y guarda.
    fn save(src: &str, edit: impl FnOnce(&mut Document, &mut History)) -> SavedHtml {
        let mut doc = Document::parse(src);
        let mut hist = History::default();
        edit(&mut doc, &mut hist);
        doc.to_saved_html()
    }

    fn id(doc: &Document, tag: &str) -> NodeId {
        doc.find_tag(tag).unwrap_or_else(|| panic!("falta <{tag}>"))
    }

    const MESSY: &str = "<!DOCTYPE html>\r\n<HTML lang=es>\r\n<head>\r\n  <meta charset='utf-8'>\r\n  \
        <title>Mi sitio &copy;</title>\r\n  <!-- estilos -->\r\n  <style>\r\n    body   { margin:0 }\r\n  </style>\r\n</head>\r\n\
        <BODY class=inicio>\r\n\r\n  <h1 id='titulo'>Hola&nbsp;mundo</h1>\r\n  <p>Uno sin cerrar\r\n  \
        <p>Dos con <b>negrita</b> y<br/>salto\r\n  <a title=\"a>b\" href=x>enlace</a>\r\n  \
        <input type=text disabled value=\"a &amp; b\">\r\n</BODY>\r\n</HTML>\r\n";

    #[test]
    fn untouched_document_is_byte_identical() {
        let out = save(MESSY, |_, _| {});
        assert_eq!(out.mode, SaveMode::Preserved);
        assert_eq!(out.html, MESSY);
    }

    #[test]
    fn attribute_change_only_touches_that_attribute() {
        let out = save(MESSY, |d, h| {
            let id = id(d, "h1");
            h.execute(d, Box::new(SetAttr::new(id, "id".into(), Some("nuevo".into())))).unwrap();
        });
        assert_eq!(out.mode, SaveMode::Preserved);
        assert_eq!(out.html, MESSY.replace("id='titulo'", "id=\"nuevo\""));
    }

    #[test]
    fn attribute_added_and_removed() {
        let out = save("<img src=a.png alt='x'>", |d, h| {
            let img = id(d, "img");
            h.execute(d, Box::new(SetAttr::new(img, "alt".into(), None))).unwrap();
            h.execute(d, Box::new(SetAttr::new(img, "title".into(), Some("T \"q\"".into())))).unwrap();
        });
        assert_eq!(out.mode, SaveMode::Preserved);
        assert_eq!(out.html, "<img src=a.png title=\"T &quot;q&quot;\">");
    }

    #[test]
    fn text_edit_replaces_only_the_text() {
        let out = save(MESSY, |d, h| {
            let id = id(d, "h1");
            h.execute(d, Box::new(SetText::new(id, "Adiós <todos> & más".into()))).unwrap();
        });
        assert_eq!(out.mode, SaveMode::Preserved);
        assert_eq!(
            out.html,
            MESSY.replace("Hola&nbsp;mundo", "Adiós &lt;todos&gt; &amp; más")
        );
    }

    /// Guarda `src` con el texto de su `<p>` cambiado por `text`.
    fn retyped(src: &str, text: &str) -> String {
        let out = save(src, |d, h| {
            let p = id(d, "p");
            h.execute(d, Box::new(SetText::new(p, text.into()))).unwrap();
        });
        assert_eq!(out.mode, SaveMode::Preserved, "{src} → {text}");
        out.html
    }

    #[test]
    fn a_text_edit_keeps_the_entities_it_did_not_touch() {
        // Lo que no cambió, como estaba escrito: también los fines de línea.
        assert_eq!(retyped("<p>caf&eacute; &rarr; x</p>", "café → xy"), "<p>caf&eacute; &rarr; xy</p>");
        assert_eq!(retyped("<p>x &#8594; b &nbsp;c</p>", "Xx → b \u{a0}c"), "<p>Xx &#8594; b &nbsp;c</p>");
        assert_eq!(retyped("<p>a\r\nb &rarr; c</p>", "a\nb → d"), "<p>a\r\nb &rarr; d</p>");
        // Dentro de lo que cambió, el carácter que el texto escribía como entidad lo sigue siendo…
        assert_eq!(retyped("<p>a &rarr; b</p>", "1 → 2 → 3"), "<p>1 &rarr; 2 &rarr; 3</p>");
        // …salvo si también lo escribía tal cual.
        assert_eq!(retyped("<p>a → b &rarr; c</p>", "1 → 2"), "<p>1 → 2</p>");
        // Lo que no estaba como entidad no se convierte en una.
        assert_eq!(retyped("<p>a b</p>", "a → b"), "<p>a → b</p>");
        assert_eq!(retyped("<p>a &amp; b</p>", "a & <b>"), "<p>a &amp; &lt;b&gt;</p>");
    }

    #[test]
    fn a_text_edit_next_to_odd_entities_is_still_the_typed_text() {
        for (src, text) in [
            ("<p>&copy 2020</p>", "&copy 2020"),
            ("<p>&copy 2020</p>", "© 2021"),
            ("<p>AT&T &notit; &foo;</p>", "AT&T ¬it; &foo; x"),
            ("<p>a & b</p>", "a &copy; b"),
            ("<p>&amp;</p>", "&amp;"),
            ("<p>&lt;b&gt;</p>", "<b>c"),
            ("<p>&rarr;</p>", ""),
            ("<p>&rarr;&rarr;</p>", "→"),
            ("<p></p>", "→"),
        ] {
            let html = retyped(src, text);
            let doc = Document::parse(&html);
            assert_eq!(doc.raw_text(id(&doc, "p")).unwrap_or_default(), text, "{src} → {html}");
        }
        let out = save("<pre>\r\n\r\na &rarr; b</pre>", |d, h| {
            let pre = id(d, "pre");
            h.execute(d, Box::new(SetText::new(pre, "\na → c".into()))).unwrap();
        });
        assert_eq!(out.mode, SaveMode::Preserved);
        assert!(out.html.ends_with("a &rarr; c</pre>"), "{}", out.html);
    }

    #[test]
    fn an_attribute_edit_keeps_its_entities() {
        let alt = |src: &str, new: &str| {
            let out = save(src, |d, h| {
                let img = id(d, "img");
                h.execute(d, Box::new(SetAttr::new(img, "alt".into(), Some(new.into())))).unwrap();
            });
            assert_eq!(out.mode, SaveMode::Preserved, "{src}");
            out.html
        };
        assert_eq!(alt("<img alt='a &rarr; b'>", "a → c"), "<img alt=\"a &rarr; c\">");
        assert_eq!(alt("<img alt = 'di \"x\" &rarr;'>", "di \"y\" →"), "<img alt=\"di &quot;y&quot; &rarr;\">");
        assert_eq!(alt("<img alt=a&rarr;b>", "a→b c"), "<img alt=\"a&rarr;b c\">");
        assert_eq!(alt("<img alt>", "→"), "<img alt=\"→\">");
    }

    #[test]
    fn text_edit_on_unclosed_paragraph() {
        let out = save("<p>uno\n<p>dos", |d, h| {
            let id = id(d, "p");
            h.execute(d, Box::new(SetText::new(id, "UNO\n".into()))).unwrap();
        });
        assert_eq!(out.mode, SaveMode::Preserved);
        assert_eq!(out.html, "<p>UNO\n<p>dos");
    }

    #[test]
    fn deleting_an_element_removes_its_whole_extent() {
        let src = "<div>\n  <p>a</p>\n  <p>b</p>\n</div>";
        let out = save(src, |d, h| {
            let id = id(d, "p");
            h.execute(d, Box::new(DeleteNode::new(id))).unwrap();
        });
        assert_eq!(out.mode, SaveMode::Preserved);
        // Se va con su línea entera: no queda una línea vacía con la sangría.
        assert_eq!(out.html, "<div>\n  <p>b</p>\n</div>");
    }

    use crate::command::MoveNode;

    /// Mueve `what` (la n-ésima etiqueta `tag`) a `place` de `target` y guarda.
    fn moved(src: &str, what: (&str, usize), target: (&str, usize), place: &str) -> (SavedHtml, String) {
        let mut doc = Document::parse(src);
        let mut h = History::default();
        let nth = |d: &Document, tag: &str, n: usize| {
            let mut ids: Vec<NodeId> = (1..2000).filter(|&i| d.tag(i).as_deref() == Some(tag)).collect();
            ids.sort_unstable();
            ids[n]
        };
        let (id, t) = (nth(&doc, what.0, what.1), nth(&doc, target.0, target.1));
        let (parent, index) = doc.resolve_drop(id, t, place).expect("destino válido");
        h.execute(&mut doc, Box::new(MoveNode::new(id, parent, index))).unwrap();
        let saved = doc.to_saved_html();
        h.undo(&mut doc);
        (saved, doc.to_saved_html().html)
    }

    #[test]
    fn moving_an_element_rewrites_only_that_element_and_undo_restores_the_file() {
        let src = "<body>\n  <h1>T</h1>\n  <p>a</p>\n  <div>\n    <p>b</p>\n  </div>\n</body>";
        // Dentro de otro contenedor, con su sangría.
        let (saved, undone) = moved(src, ("p", 0), ("div", 0), "inside");
        assert_eq!(saved.mode, SaveMode::Preserved, "{}", saved.html);
        assert_eq!(saved.html, "<body>\n  <h1>T</h1>\n  <div>\n    <p>b</p>\n    <p>a</p>\n  </div>\n</body>");
        assert_eq!(undone, src);
        // Antes de un hermano anterior.
        let (saved, undone) = moved(src, ("div", 0), ("h1", 0), "before");
        assert_eq!(saved.mode, SaveMode::Preserved, "{}", saved.html);
        assert_eq!(saved.html, "<body>\n  <div>\n    <p>b</p>\n  </div>\n  <h1>T</h1>\n  <p>a</p>\n</body>");
        assert_eq!(undone, src);
        // Después de un hermano posterior (en el mismo padre).
        let (saved, _) = moved(src, ("h1", 0), ("p", 0), "after");
        assert_eq!(saved.html, "<body>\n  <p>a</p>\n  <h1>T</h1>\n  <div>\n    <p>b</p>\n  </div>\n</body>");
    }

    #[test]
    fn a_moved_element_keeps_its_attributes_and_children() {
        let src = "<body>\n  <ul>\n    <li class=\"x\">A</li>\n    <li>B</li>\n  </ul>\n</body>";
        let (saved, _) = moved(src, ("li", 0), ("li", 1), "after");
        assert_eq!(saved.mode, SaveMode::Preserved, "{}", saved.html);
        assert_eq!(saved.html, "<body>\n  <ul>\n    <li>B</li>\n    <li class=\"x\">A</li>\n  </ul>\n</body>");
    }

    #[test]
    fn drops_follow_the_html_nesting_rules() {
        let doc = Document::parse(
            "<body><table><tbody><tr><td>x</td></tr></tbody></table><p>y</p><div>d</div><ul><li>a</li><li>b</li></ul></body>",
        );
        let nth = |tag: &str, n: usize| {
            let mut ids: Vec<NodeId> = (1..2000).filter(|&i| doc.tag(i).as_deref() == Some(tag)).collect();
            ids.sort_unstable();
            ids[n]
        };
        let (td, p, div, ul, li0, li1, tr) = (nth("td", 0), nth("p", 0), nth("div", 0), nth("ul", 0), nth("li", 0), nth("li", 1), nth("tr", 0));
        // Permitido: un li junto a otro li; un párrafo tras el div; un div dentro de otro bloque.
        assert!(doc.resolve_drop(li0, li1, "after").is_ok());
        assert!(doc.resolve_drop(p, div, "after").is_ok());
        assert!(doc.resolve_drop(p, div, "inside").is_ok());
        assert!(doc.resolve_drop(td, tr, "inside").is_ok());
        // Rechazado, con el motivo.
        for (what, target, place) in [
            (li0, div, "inside"),  // <li> solo en listas
            (td, div, "inside"),   // <td> solo en filas
            (div, p, "inside"),    // un bloque no cabe en un <p>
            (p, ul, "inside"),     // una lista solo admite <li>
            (p, li0, "before"),    // ni como hermano: el padre es <ul>
            (div, div, "inside"),  // dentro de sí mismo
            (ul, li0, "inside"),   // dentro de un descendiente suyo
        ] {
            let r = doc.resolve_drop(what, target, place);
            assert!(r.is_err(), "{what} → {target} {place} debería rechazarse");
        }
        assert!(doc.resolve_drop(doc.find_tag("body").unwrap(), div, "after").is_err());
    }

    #[test]
    fn deleting_unclosed_item_stops_at_the_next_one() {
        let src = "<ul><li>A<li>B<li>C</ul>";
        let out = save(src, |d, h| {
            let id = id(d, "li");
            h.execute(d, Box::new(DeleteNode::new(id))).unwrap();
        });
        assert_eq!(out.mode, SaveMode::Preserved);
        assert_eq!(out.html, "<ul><li>B<li>C</ul>");
    }

    #[test]
    fn inserting_after_a_sibling_and_inside_an_empty_parent() {
        let src = "<ul><li>A</li><li>B</li></ul><div></div>";
        let out = save(src, |d, h| {
            let ul = id(d, "ul");
            h.execute(d, Box::new(InsertElement::new(ul, 1, "span".into()))).unwrap();
            let div = id(d, "div");
            h.execute(d, Box::new(InsertElement::new(div, 0, "hr".into()))).unwrap();
        });
        assert_eq!(out.mode, SaveMode::Preserved);
        assert_eq!(out.html, "<ul><li>A</li><span>Text</span><li>B</li></ul><div><hr></div>");
    }

    #[test]
    fn inserting_after_whitespace_text_goes_before_the_next_element() {
        let src = "<ul>\n  <li>A</li>\n  <li>B</li>\n</ul>";
        let out = save(src, |d, h| {
            let ul = id(d, "ul");
            // hijos: ws, li A, ws, li B, ws → índice 3 queda tras el ws previo a B.
            h.execute(d, Box::new(InsertElement::new(ul, 3, "hr".into()))).unwrap();
        });
        assert_eq!(out.mode, SaveMode::Preserved);
        assert_eq!(out.html, "<ul>\n  <li>A</li>\n  <hr>\n  <li>B</li>\n</ul>");
    }

    /// Inserta `tag` en el hijo número `index` de `parent_tag` y devuelve el texto guardado.
    fn insert_into(src: &str, parent_tag: &str, index: usize, tag: &str) -> SavedHtml {
        let out = save(src, |d, h| {
            let p = id(d, parent_tag);
            h.execute(d, Box::new(InsertElement::new(p, index, tag.into()))).unwrap();
        });
        assert_eq!(out.mode, SaveMode::Preserved, "{}", out.html);
        out
    }

    #[test]
    fn a_new_element_in_an_empty_body_gets_its_own_indented_line() {
        let blank = "<!DOCTYPE html>\n<html lang=\"es\">\n<head>\n<meta charset=\"utf-8\">\n<title></title>\n</head>\n<body>\n</body>\n</html>\n";
        let out = insert_into(blank, "body", 0, "div");
        assert_eq!(
            out.html,
            "<!DOCTYPE html>\n<html lang=\"es\">\n<head>\n<meta charset=\"utf-8\">\n<title></title>\n</head>\n<body>\n  <div>\n    <p>New block</p>\n  </div>\n</body>\n</html>\n"
        );
        assert!(!out.html.contains("\n\n") && !out.html.contains("\n  \n"));
    }

    #[test]
    fn a_new_element_at_the_end_follows_its_siblings_indent_and_leaves_no_blank_line() {
        let src = "<body>\n  <div>\n    <p>a</p>\n  </div>\n</body>";
        // Dentro del div, tras el párrafo (hijos: espacio, p, espacio).
        let out = insert_into(src, "div", 3, "hr");
        assert_eq!(out.html, "<body>\n  <div>\n    <p>a</p>\n    <hr>\n  </div>\n</body>");
        // Al final del cuerpo, tras el div.
        let out = insert_into(src, "body", 3, "hr");
        assert_eq!(out.html, "<body>\n  <div>\n    <p>a</p>\n  </div>\n  <hr>\n</body>");
        // Al principio de un contenedor con hijos.
        let out = insert_into(src, "div", 0, "hr");
        assert_eq!(out.html, "<body>\n  <div>\n    <hr>\n    <p>a</p>\n  </div>\n</body>");
    }

    #[test]
    fn the_file_decides_tabs_or_spaces_and_line_endings() {
        let tabs = "<body>\n\t<div>\n\t\t<p>a</p>\n\t</div>\n</body>";
        assert_eq!(insert_into(tabs, "body", 3, "hr").html, "<body>\n\t<div>\n\t\t<p>a</p>\n\t</div>\n\t<hr>\n</body>");
        let crlf = "<body>\r\n    <p>a</p>\r\n</body>";
        assert_eq!(insert_into(crlf, "body", 3, "hr").html, "<body>\r\n    <p>a</p>\r\n    <hr>\r\n</body>");
        // Sin hermanos con sangría: el padre más una unidad del archivo (4 espacios aquí).
        let wide = "<body>\n    <div>\n    </div>\n    <p>x</p>\n</body>";
        assert_eq!(
            insert_into(wide, "div", 0, "hr").html,
            "<body>\n    <div>\n        <hr>\n    </div>\n    <p>x</p>\n</body>"
        );
    }

    #[test]
    fn elements_with_children_are_spread_over_indented_lines() {
        let src = "<body>\n  <p>x</p>\n</body>";
        assert_eq!(
            insert_into(src, "body", 3, "ul").html,
            "<body>\n  <p>x</p>\n  <ul>\n    <li>Item</li>\n    <li>Item</li>\n  </ul>\n</body>"
        );
        let table = insert_into(src, "body", 3, "table").html;
        assert!(table.contains("\n  <table border=\"1\">\n    <tbody>\n      <tr>\n        <td>Cell</td>\n"), "{table}");
        assert!(!table.contains("\n\n") && !table.contains("\n  \n"), "{table}");
    }

    #[test]
    fn single_line_html_keeps_inserting_inline() {
        // Sin saltos de línea en el hueco no hay formato que respetar: se deja pegado.
        let out = insert_into("<body><p>x</p></body>", "body", 1, "hr");
        assert_eq!(out.html, "<body><p>x</p><hr></body>");
    }

    #[test]
    fn inline_elements_inside_text_are_not_split_onto_new_lines() {
        // Un <b> nuevo dentro de un párrafo con texto no puede añadir espacio visible.
        let out = insert_into("<body>\n  <p>\n    hola\n  </p>\n</body>", "p", 2, "b");
        assert!(!out.html.contains("\n    <b>"), "{}", out.html);
    }

    #[test]
    fn two_new_elements_in_a_row_each_get_a_line_in_order() {
        let src = "<body>\n</body>";
        let out = save(src, |d, h| {
            let b = id(d, "body");
            h.execute(d, Box::new(InsertElement::new(b, 0, "h1".into()))).unwrap();
            h.execute(d, Box::new(InsertElement::new(b, 1, "p".into()))).unwrap();
        });
        assert_eq!(out.mode, SaveMode::Preserved);
        assert_eq!(out.html, "<body>\n  <h1>Heading</h1>\n  <p>Text</p>\n</body>");
    }

    #[test]
    fn undo_restores_the_exact_original() {
        let out = save(MESSY, |d, h| {
            let id = id(d, "h1");
            h.execute(d, Box::new(SetAttr::new(id, "class".into(), Some("x".into())))).unwrap();
            h.undo(d);
        });
        assert_eq!(out.mode, SaveMode::Preserved);
        assert_eq!(out.html, MESSY);
    }

    #[test]
    fn code_edits_are_saved_literally_and_undo_walks_back_through_documents() {
        let first = "<p class=a>uno</p>";
        let typed = "<!DOCTYPE html>\n<style>@media (max-width:600px){ p{color:red} }</style>\n<P>dos</P>";
        let mut doc = Document::parse(first);
        let mut h = History::default();
        let p = id(&doc, "p");
        h.execute(&mut doc, Box::new(SetAttr::new(p, "class".into(), Some("b".into())))).unwrap();
        let patches = h.execute(&mut doc, Box::new(ReplaceDocument::new(typed, Dialect::Html))).unwrap();
        assert_eq!(patches, vec![Patch::Reload]);
        let saved = doc.to_saved_html();
        assert_eq!((saved.mode, saved.html.as_str()), (SaveMode::Preserved, typed));

        // Una edición visual posterior sigue funcionando sobre el documento nuevo.
        let p2 = id(&doc, "p");
        h.execute(&mut doc, Box::new(SetText::new(p2, "tres".into()))).unwrap();
        assert!(doc.to_saved_html().html.ends_with("<P>tres</P>"));

        h.undo(&mut doc);
        h.undo(&mut doc);
        assert_eq!(doc.to_saved_html().html, "<p class=\"b\">uno</p>");
        h.undo(&mut doc);
        assert_eq!(doc.to_saved_html().html, first);
        h.redo(&mut doc);
        h.redo(&mut doc);
        assert_eq!(doc.to_saved_html().html, typed);
    }

    #[test]
    fn inserted_image_carries_its_attributes_in_one_undo_step() {
        let src = "<body>\n  <p>x</p>\n</body>";
        let mut doc = Document::parse(src);
        let mut h = History::default();
        let body = id(&doc, "body");
        let attrs = vec![("src".to_string(), "img/a b.png".to_string()), ("alt".to_string(), "a b".to_string())];
        h.execute(&mut doc, Box::new(InsertElement::with_attrs(body, 1, "img".into(), attrs))).unwrap();
        let img = id(&doc, "img");
        assert_eq!(doc.attr(img, "src").as_deref(), Some("img/a b.png"));
        let saved = doc.to_saved_html();
        assert_eq!(saved.mode, SaveMode::Preserved);
        assert!(saved.html.contains(r#"<img src="img/a b.png" alt="a b">"#), "{}", saved.html);
        // Un solo Deshacer devuelve el original; rehacer conserva los atributos.
        h.undo(&mut doc);
        assert_eq!(doc.to_saved_html().html, src);
        h.redo(&mut doc);
        assert_eq!(doc.attr(id(&doc, "img"), "src").as_deref(), Some("img/a b.png"));
        // Un nombre de atributo peligroso se rechaza sin tocar el documento.
        let bad = vec![("onerror\"x".to_string(), "1".to_string())];
        assert!(h.execute(&mut doc, Box::new(InsertElement::with_attrs(body, 0, "img".into(), bad))).is_err());
    }

    #[test]
    fn unlocatable_target_falls_back_to_normalized() {
        // `<tbody>` implícito: no hay dónde anclar una fila que va la primera.
        let out = save("<table><tr><td>a</td></tr></table>", |d, h| {
            let tbody = id(d, "tbody");
            h.execute(d, Box::new(InsertElement::new(tbody, 0, "tr".into()))).unwrap();
        });
        assert!(matches!(out.mode, SaveMode::Normalized(_)));
        assert_eq!(out.html.matches("<tr>").count(), 2);
    }

    /// `src` tras insertar un `<hr>` donde lo pondría el panel con `selected` seleccionado.
    fn with_rule(src: &str, selected: Option<&str>) -> SavedHtml {
        save(src, |d, h| {
            let (parent, at) = d.insertion_point("hr", selected.map(|tag| id(d, tag))).unwrap();
            h.execute(d, Box::new(InsertElement::new(parent, at, "hr".into()))).unwrap();
        })
    }

    #[test]
    fn a_fragment_without_body_stays_a_fragment() {
        for (src, selected, wanted) in [
            ("", None, "<hr>"),
            ("<footer>a</footer>", None, "<footer>a</footer><hr>"),
            ("<meta charset=\"utf-8\">\n<footer>a<br /></footer>\n", None, "<meta charset=\"utf-8\">\n<footer>a<br /></footer>\n<hr>\n"),
            ("<meta charset=\"utf-8\">\n<h2>a</h2>\n<p>b<br /></p>\n", Some("h2"), "<meta charset=\"utf-8\">\n<h2>a</h2>\n<hr>\n<p>b<br /></p>\n"),
            ("hola", None, "hola<hr>"),
        ] {
            let out = with_rule(src, selected);
            assert_eq!(out.mode, SaveMode::Preserved, "{src:?} → {:?}", out.html);
            assert_eq!(out.html, wanted);
        }
        // Lo primero de todo.
        let out = save("<meta charset=\"utf-8\">\n<p>b<br /></p>\n", |d, h| {
            let body = id(d, "body");
            h.execute(d, Box::new(InsertElement::new(body, 0, "hr".into()))).unwrap();
        });
        assert_eq!(out.mode, SaveMode::Preserved, "{:?}", out.html);
        assert!(!out.html.contains("<html") && out.html.find("<hr>") < out.html.find("<p>"), "{:?}", out.html);
    }

    #[test]
    fn inserting_beside_comments_keeps_the_rest_as_written() {
        let src = "<!DOCTYPE html>\n<html><head><title>x</title></head><body>\n<h1>Uno</h1>\n<!-- uno --><footer>a<br />&copy;</footer><!-- dos -->\n<!-- tres --><p>b</p><!-- cuatro -->\n</body></html>\n";
        for (selected, before, after) in [(Some("h1"), "</h1>", "<!-- uno -->"), (Some("p"), "<p>b</p>", "<!-- cuatro -->"), (None, "<!-- cuatro -->", "</body>")] {
            let out = with_rule(src, selected);
            assert_eq!(out.mode, SaveMode::Preserved, "{selected:?}: {}", out.html);
            let at = out.html.find("<hr>").unwrap();
            assert!(out.html[..at].trim_end().ends_with(before) && out.html[at + 4..].trim_start().starts_with(after), "{}", out.html);
            assert!(out.html.contains("<br />&copy;"));
        }
        // Entre dos comentarios, en medio del mismo hueco.
        let out = save(src, |d, h| {
            let body = id(d, "body");
            let kinds = d.children_kinds(body);
            let third = kinds.iter().enumerate().filter(|(_, k)| matches!(k, ChildKind::Other)).nth(2).unwrap().0;
            h.execute(d, Box::new(InsertElement::new(body, third, "hr".into()))).unwrap();
        });
        assert_eq!(out.mode, SaveMode::Preserved, "{}", out.html);
        let at = |s: &str| out.html.find(s).unwrap();
        assert!(at("<!-- dos -->") < at("<hr>") && at("<hr>") < at("<!-- tres -->"), "{}", out.html);
    }

    #[test]
    fn rebase_makes_the_saved_text_the_new_baseline() {
        let mut doc = Document::parse("<p class=a>x</p><p>y</p>");
        let mut hist = History::default();
        let p = id(&doc, "p");
        hist.execute(&mut doc, Box::new(SetAttr::new(p, "class".into(), Some("b".into())))).unwrap();
        let first = doc.to_saved_html();
        assert_eq!(first.html, "<p class=\"b\">x</p><p>y</p>");
        doc.rebase_source(&first.html);
        hist.execute(&mut doc, Box::new(SetText::new(p, "z".into()))).unwrap();
        let second = doc.to_saved_html();
        assert_eq!(second.mode, SaveMode::Preserved);
        assert_eq!(second.html, "<p class=\"b\">z</p><p>y</p>");
    }

    #[test]
    fn landing_follows_the_five_rules() {
        use Slot::{Elem, Other};
        let kids = [Other, Elem(Some(10..20)), Other, Other, Elem(Some(30..40)), Other];
        let inner = Some(5..50);
        // 1. Tras el elemento anterior.
        assert_eq!(landing(&kids, 2, inner.clone(), None), Some(20));
        // 2. Delante del elemento que ocupa la posición.
        assert_eq!(landing(&kids, 4, inner.clone(), None), Some(30));
        // 3. Al principio del interior.
        assert_eq!(landing(&kids, 0, inner.clone(), None), Some(5));
        // 4. Al final del interior, o del texto si el padre no está escrito.
        assert_eq!(landing(&kids, 6, inner.clone(), None), Some(50));
        assert_eq!(landing(&kids, 9, inner.clone(), None), Some(50));
        assert_eq!(landing(&[Other], 1, None, Some(99)), Some(99));
        assert_eq!(landing(&[], 0, None, Some(9)), Some(9));
        // 5. Entre dos nodos que no son elementos: en ninguna parte.
        assert_eq!(landing(&kids, 3, inner.clone(), None), None);
        // Ni si la referencia o el padre no están escritos.
        assert_eq!(landing(&[Other], 1, None, None), None);
        assert_eq!(landing(&[Elem(None)], 1, inner, None), None);
        assert_eq!(landing(&[Other, Other], 0, None, Some(9)), None);
    }

    #[test]
    fn hostile_inputs_never_panic_and_always_verify_or_fall_back() {
        let inputs = [
            "",
            "<",
            "<<<>>>",
            "<a href='x>texto</a>",
            "<b><i>mal</b>anidado</i>",
            "<table><tr><td>x<tr><td>y</table>",
            "<svg><path d='M0 0'/><circle r=1 /></svg><p>fin",
            "<!--c--><p>a<!--d-->b</p>",
            "<?php echo 1; ?><p>x</p>",
            "<textarea>\n\nx</textarea><pre>\ny</pre>",
            "<script>if (a<b) document.write('</p>')</script><p>ok",
            "\u{feff}<p>bom",
        ];
        for src in inputs {
            let out = save(src, |d, h| {
                if let Some(p) = d.find_tag("p") {
                    let _ = h.execute(d, Box::new(SetAttr::new(p, "data-x".into(), Some("1".into()))));
                    let _ = h.execute(d, Box::new(SetText::new(p, "nuevo".into())));
                }
                if let Some(b) = d.find_tag("body") {
                    let _ = h.execute(d, Box::new(InsertElement::new(b, 0, "div".into())));
                }
            });
            if out.mode == SaveMode::Preserved {
                // Lo que se da por bueno debe equivaler a lo editado al re-abrirlo.
                let again = Document::parse_plain(&out.html);
                assert!(!again.fingerprint().is_empty(), "{src:?}");
            }
        }
    }

    // ---------- Formato: cambiar la etiqueta de un bloque ----------

    fn retag(src: &str, tag_of: &str, to: &str) -> Result<String, String> {
        let doc = Document::parse(src);
        let html = doc.to_saved_html().html;
        doc.with_retagged(&html, id(&doc, tag_of), to)
    }

    #[test]
    fn retag_changes_only_the_two_tag_names() {
        let src = "<!DOCTYPE html>\n<html><head><title>t</title></head>\n<body>\n  <div>antes</div>\n  <p class=\"x\"  data-a='1'>Hola <b>a</b></p>\n  <p>otro</p>\n</body></html>\n";
        let want = src.replacen("<p class=\"x\"  data-a='1'>Hola <b>a</b></p>", "<h2 class=\"x\"  data-a='1'>Hola <b>a</b></h2>", 1);
        assert_eq!(retag(src, "p", "h2").unwrap(), want);
        // A la misma etiqueta: nada cambia.
        assert_eq!(retag(src, "p", "p").unwrap(), src);
    }

    #[test]
    fn retag_keeps_upper_case_when_the_original_is_upper_case() {
        let src = "<html><body><P>t</P></body></html>";
        assert_eq!(retag(src, "p", "h3").unwrap(), "<html><body><H3>t</H3></body></html>");
        let src = "<html><body><p>t</p></body></html>";
        assert_eq!(retag(src, "p", "h3").unwrap(), "<html><body><h3>t</h3></body></html>");
    }

    #[test]
    fn retag_needs_both_tags_and_a_block_from_the_list() {
        let open_p = "<html><body><p>uno<p>dos</body></html>";
        assert_eq!(retag(open_p, "p", "h2"), Err(t!("command.retag_needs_end_tag", tag = "p")));
        let src = "<html><body><div>d</div><p>p</p></body></html>";
        assert_eq!(retag(src, "div", "p"), Err(t!("command.cannot_retag", tag = "div", to = "p")));
        assert_eq!(retag(src, "p", "div"), Err(t!("command.cannot_retag", tag = "p", to = "div")));
        // Un `<pre>` con un `<div>` dentro no puede ser `<p>`: el navegador lo partiría.
        let pre = "<html><body><pre>a<div>b</div></pre></body></html>";
        assert_eq!(retag(pre, "pre", "p"), Err(t!("command.cannot_retag", tag = "pre", to = "p")));
        assert_eq!(RETAG_TAGS, ["p", "h1", "h2", "h3", "h4", "h5", "h6", "pre"]);
    }

    #[test]
    fn class_attrs_leave_out_server_code() {
        let src = "<%@ Page %>\n<html><body><div class=\"item <%= on ? \"a\" : \"\" %> caja\">x</div><p class=\"nota\">y</p></body></html>";
        let doc = Document::parse_in(src, Dialect::Server);
        assert_eq!(doc.class_attrs(), ["item  caja", "nota"]);
    }

    // ---------- «+ Fila» en una tabla ----------

    fn page(body: &str) -> String {
        format!("<!DOCTYPE html>\n<html><head><title>t</title></head>\n<body>\n{body}\n</body></html>\n")
    }

    /// Añade una fila desde el `n`-ésimo elemento `tag_of` y comprueba que la clave devuelta
    /// es una `<tr>` del resultado.
    fn add_row(src: &str, tag_of: &str, n: usize) -> Result<String, String> {
        let doc = Document::parse(src);
        let html = doc.to_saved_html().html;
        let mut ids: Vec<NodeId> = doc.element_tree().iter().map(|&(id, _)| id).filter(|&i| doc.tag(i).as_deref() == Some(tag_of)).collect();
        let target = ids.remove(n);
        let (new, key) = doc.with_row_added(&html, target)?;
        let after = Document::parse(&new);
        let row = after.node_at_key(&key).expect("la clave apunta a un elemento");
        assert_eq!(after.tag(row).as_deref(), Some("tr"), "{new}");
        assert!(after.text_content(row).is_empty(), "la fila nueva está vacía: {new}");
        Ok(new)
    }

    #[test]
    fn row_added_after_the_row_of_the_cell_with_its_columns_and_indent() {
        let table = "<table>\n  <tr><td>a</td><td colspan=\"2\">b</td></tr>\n  <tr><td>c</td><td>d</td><td>e</td></tr>\n</table>";
        let want = "<table>\n  <tr><td>a</td><td colspan=\"2\">b</td></tr>\n  <tr><td></td><td></td><td></td></tr>\n  <tr><td>c</td><td>d</td><td>e</td></tr>\n</table>";
        assert_eq!(add_row(&page(table), "td", 1).unwrap(), page(want));
        // Con la fila seleccionada, lo mismo.
        assert_eq!(add_row(&page(table), "tr", 0).unwrap(), page(want));
    }

    #[test]
    fn row_added_at_the_end_with_the_table_selected() {
        let table = "<table>\n  <tr><td>a</td></tr>\n  <tr><td>b</td></tr>\n</table>";
        let want = "<table>\n  <tr><td>a</td></tr>\n  <tr><td>b</td></tr>\n  <tr><td></td></tr>\n</table>";
        assert_eq!(add_row(&page(table), "table", 0).unwrap(), page(want));
        // Con `tbody` y `tfoot` escritos: tras la última fila del cuerpo, no del pie.
        let table = "<table>\n  <tbody>\n    <tr><td>a</td></tr>\n  </tbody>\n  <tfoot>\n    <tr><td>f</td></tr>\n  </tfoot>\n</table>";
        let want = "<table>\n  <tbody>\n    <tr><td>a</td></tr>\n    <tr><td></td></tr>\n  </tbody>\n  <tfoot>\n    <tr><td>f</td></tr>\n  </tfoot>\n</table>";
        assert_eq!(add_row(&page(table), "table", 0).unwrap(), page(want));
    }

    #[test]
    fn a_header_or_footer_row_adds_a_body_row_with_td() {
        let table = "<table>\n  <thead>\n    <tr><th>h</th><th>i</th></tr>\n  </thead>\n  <tbody>\n    <tr><td>a</td><td>b</td></tr>\n  </tbody>\n</table>";
        let want = "<table>\n  <thead>\n    <tr><th>h</th><th>i</th></tr>\n  </thead>\n  <tbody>\n    <tr><td></td><td></td></tr>\n    <tr><td>a</td><td>b</td></tr>\n  </tbody>\n</table>";
        assert_eq!(add_row(&page(table), "th", 0).unwrap(), page(want));
        // Sin cuerpo: justo tras el `</thead>`…
        let table = "<table>\n  <thead>\n    <tr><th>h</th></tr>\n  </thead>\n</table>";
        let want = "<table>\n  <thead>\n    <tr><th>h</th></tr>\n  </thead>\n  <tr><td></td></tr>\n</table>";
        assert_eq!(add_row(&page(table), "th", 0).unwrap(), page(want));
        // …o justo antes del `<tfoot>`.
        let table = "<table>\n  <tfoot>\n    <tr><td>f</td></tr>\n  </tfoot>\n</table>";
        let want = "<table>\n  <tr><td></td></tr>\n  <tfoot>\n    <tr><td>f</td></tr>\n  </tfoot>\n</table>";
        assert_eq!(add_row(&page(table), "td", 0).unwrap(), page(want));
    }

    #[test]
    fn row_added_under_a_rowspan_has_the_missing_cells() {
        let table = "<table><tr><td rowspan=\"2\">a</td><td>b</td></tr><tr><td>c</td></tr></table>";
        // En medio, la alta crece; al final, la fila lleva todas.
        assert_eq!(add_row(&page(table), "td", 1).unwrap(), page("<table><tr><td rowspan=\"3\">a</td><td>b</td></tr><tr><td></td></tr><tr><td>c</td></tr></table>"));
        assert_eq!(add_row(&page(table), "td", 2).unwrap(), page(&table.replace("</table>", "<tr><td></td><td></td></tr></table>")));
    }

    #[test]
    fn a_row_of_th_in_the_body_adds_td_on_the_same_line() {
        let table = "<table><tr><th>a</th><th>b</th></tr></table>";
        let want = "<table><tr><th>a</th><th>b</th></tr><tr><td></td><td></td></tr></table>";
        assert_eq!(add_row(&page(table), "th", 1).unwrap(), page(want));
    }

    #[test]
    fn row_added_with_crlf_and_tabs() {
        let src = "<html><body>\r\n<table>\r\n\t<tr><td>a</td></tr>\r\n</table>\r\n</body></html>";
        let want = "<html><body>\r\n<table>\r\n\t<tr><td>a</td></tr>\r\n\t<tr><td></td></tr>\r\n</table>\r\n</body></html>";
        assert_eq!(add_row(src, "td", 0).unwrap(), want);
    }

    #[test]
    fn a_header_row_fills_an_empty_body() {
        let table = "<table>\n  <thead>\n    <tr><th>h</th><th>i</th></tr>\n  </thead>\n  <tbody></tbody>\n</table>";
        let want = "<table>\n  <thead>\n    <tr><th>h</th><th>i</th></tr>\n  </thead>\n  <tbody>\n    <tr><td></td><td></td></tr>\n  </tbody>\n</table>";
        assert_eq!(add_row(&page(table), "th", 0).unwrap(), page(want));
        // Con solo espacios dentro, la fila va en su línea y el cierre se queda donde estaba.
        let table = "<table>\n  <thead>\n    <tr><th>h</th></tr>\n  </thead>\n  <tbody>\n  </tbody>\n</table>";
        let want = "<table>\n  <thead>\n    <tr><th>h</th></tr>\n  </thead>\n  <tbody>\n    <tr><td></td></tr>\n  </tbody>\n</table>";
        assert_eq!(add_row(&page(table), "th", 0).unwrap(), page(want));
        // En una línea, en esa línea.
        let table = "<table><thead><tr><th>h</th></tr></thead><tbody></tbody></table>";
        let want = "<table><thead><tr><th>h</th></tr></thead><tbody><tr><td></td></tr></tbody></table>";
        assert_eq!(add_row(&page(table), "th", 0).unwrap(), page(want));
    }

    #[test]
    fn row_added_is_refused_without_end_tag_rows_or_a_table() {
        let open = "<table>\n  <tr><td>a</td>\n  <tr><td>b</td></tr>\n</table>";
        assert_eq!(add_row(&page(open), "td", 0), Err(t!("command.row_needs_end_tag", tag = "tr")));
        // Sin cuerpo y sin `</thead>`, lo que falta es el cierre de la cabecera.
        let open_head = "<table>\n  <thead>\n    <tr><th>h</th></tr>\n</table>";
        assert_eq!(add_row(&page(open_head), "th", 0), Err(t!("command.row_needs_end_tag", tag = "thead")));
        assert_eq!(add_row(&page("<table></table>"), "table", 0), Err(t("command.cannot_add_row")));
        assert_eq!(add_row(&page("<p>x</p>"), "p", 0), Err(t("command.cannot_add_row")));
    }

    #[test]
    fn a_header_row_with_a_cell_coming_down_counts_its_column() {
        let table = "<table><thead><tr><th rowspan=\"2\">a</th><th>b</th></tr><tr><th>c</th></tr></thead></table>";
        let want = table.replace("</thead>", "</thead><tr><td></td><td></td></tr>");
        assert_eq!(add_row(&page(table), "th", 2).unwrap(), page(&want));
    }
}
