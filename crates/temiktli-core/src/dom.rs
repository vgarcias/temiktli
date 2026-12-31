//! Documento HTML editable. El árbol `RcDom` es la fuente de verdad; cada elemento
//! lleva un `NodeId` estable, también visible en el lienzo como `data-tk-id`.

use crate::protocol::{Crumb, NodeId, OutlineItem, SelectionInfo};
use crate::fast::NumMap;
use crate::server::{self, Dialect};
use crate::source::SourceMap;
use std::borrow::Cow;
use html5ever::serialize::{SerializeOpts, TraversalScope};
use html5ever::tendril::{StrTendril, TendrilSink};
use html5ever::{Attribute, LocalName, ParseOpts, QualName, ns, parse_document, serialize};
use markup5ever_rcdom::{Handle, Node, NodeData, RcDom, SerializableHandle};
use std::cell::RefCell;
use std::rc::Rc;

/// Atributo que enlaza cada elemento del lienzo con su nodo en Rust.
/// Nunca debe aparecer en un archivo guardado.
pub const ID_ATTR: &str = "data-tk-id";

const VOID_TAGS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

/// Elementos de línea: su texto sigue pegado al de alrededor (`text_content`).
const INLINE_TAGS: &[&str] = &[
    "a", "abbr", "b", "bdi", "bdo", "cite", "code", "data", "dfn", "em", "font", "i", "kbd", "mark", "q", "s",
    "samp", "small", "span", "strong", "sub", "sup", "time", "u", "var",
];

/// Tamaño máximo del interior que se ofrece para editar en Propiedades (se reenvía con cada
/// cambio); más allá, se edita en la vista de código.
pub const MAX_INNER_HTML: usize = 20_000;

/// Los niveles de elementos anidados (contando `html` y `body`) de una página que se puede editar.
/// Más hondo, recorrerla desbordaría la pila; Chrome deja de anidar a los 512.
pub const MAX_PAGE_DEPTH: usize = 2048;

#[cfg(test)]
thread_local! {
    /// Cuántas veces se ha construido un árbol en este hilo.
    pub(crate) static PARSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// SVG gris de 200x100 para que una imagen nueva sea visible y seleccionable.
const PLACEHOLDER_IMG: &str = "data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' \
width='200' height='100'><rect width='200' height='100' fill='%23ccd'/></svg>";

pub fn is_void(tag: &str) -> bool {
    VOID_TAGS.contains(&tag)
}

/// Nombre de atributo seguro para escribir en el DOM: empieza por letra y solo
/// contiene letras, dígitos y `- _ : .`. Excluye el marcador interno.
pub fn valid_attr_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.'))
        && !name.eq_ignore_ascii_case(ID_ATTR)
}

pub struct Document {
    pub(crate) dom: RcDom,
    pub(crate) nodes: NumMap<NodeId, Handle>,
    next: NodeId,
    /// Texto original con la posición de cada etiqueta, para guardar sin reformatear.
    pub(crate) source: Option<Rc<SourceMap>>,
    dialect: Dialect,
    /// Solo en `Dialect::Server`: el texto del que nació el documento (o el último guardado)
    /// y la huella de su árbol en ese momento. Es lo que se guarda si no se puede parchear.
    pub(crate) baseline: String,
    pub(crate) born: String,
    /// ¿Se puede editar en diseño? (en `Server`, si el guardado por parches reproduce el
    /// texto recibido; en `Html`, siempre).
    editable: bool,
    /// Los niveles de elementos anidados más hondos.
    depth: usize,
    /// ¿Es el árbol el mismo que cuando se construyó `source`? Entonces ese mapa vale para él.
    mapped: bool,
    /// ¿Está tal como salió de analizar `source`? Entonces analizar otra vez ese texto da este
    /// mismo documento, con los mismos ids (`into_text`).
    pristine: bool,
    /// Lo último que dio `to_saved_html`, hasta el próximo cambio: obtenerlo es volver a analizar
    /// la página, y cada orden lo necesita varias veces.
    pub(crate) saved: RefCell<Option<crate::source::SavedHtml>>,
    /// Los elementos en orden, con su padre (`element_tree`), si ya se recorrieron. Los atributos
    /// no lo cambian.
    #[allow(clippy::type_complexity)]
    pub(crate) tree: RefCell<Option<Vec<(NodeId, Option<NodeId>)>>>,
}

impl Document {
    /// Parsea HTML y marca cada elemento con `data-tk-id`.
    pub fn parse(html: &str) -> Self {
        Self::parse_in(html, Dialect::Html)
    }

    /// Como `parse`, en el dialecto dado. En `Server` se analiza el texto con el código de
    /// servidor tapado (`server::cover`), pero el documento conserva siempre el original.
    pub fn parse_in(html: &str, dialect: Dialect) -> Self {
        let mut doc = Self::parse_plain_in(html, dialect);
        // Una página que anida de más no se edita (`too_deep`): localizar sus etiquetas, que
        // recorre el árbol, sobra.
        if doc.too_deep() {
            return doc;
        }
        doc.set_source(html);
        doc.pristine = doc.mapped;
        if dialect == Dialect::Server {
            doc.baseline = html.to_string();
            doc.born = doc.fingerprint();
            // Guardar sin cambios ha de dar el mismo texto. No hace falta volver a analizarlo
            // (`patched_html`): el mismo texto da el mismo árbol.
            doc.editable = doc.source.as_ref().and_then(|s| s.render(&doc)).is_some_and(|(h, _)| h == html && !h.contains(server::FILL));
        }
        doc
    }

    /// Como `parse`, sin localizar etiquetas (más barato; para comparar resultados).
    pub(crate) fn parse_plain(html: &str) -> Self {
        Self::parse_plain_in(html, Dialect::Html)
    }

    /// Como `parse_in`, sin localizar etiquetas. En `Server`, si el código no se puede tapar,
    /// se tapa hasta el final un bloque sin cerrar (solo para mostrar); si tampoco, se analiza
    /// el texto tal cual.
    pub(crate) fn parse_plain_in(html: &str, dialect: Dialect) -> Self {
        let dom = Self::parse_tree(html, dialect);
        let mut doc = Document {
            dom,
            nodes: NumMap::default(),
            next: 0,
            source: None,
            dialect,
            baseline: String::new(),
            born: String::new(),
            editable: true,
            depth: 0,
            mapped: false,
            pristine: false,
            saved: RefCell::new(None),
            tree: RefCell::new(None),
        };
        let root = doc.dom.document.clone();
        doc.annotate(&root);
        doc
    }

    /// El árbol de `parse_plain_in`, sin numerar los elementos: basta para compararlo.
    pub(crate) fn parse_tree(html: &str, dialect: Dialect) -> RcDom {
        #[cfg(test)]
        PARSES.with(|n| n.set(n.get() + 1));
        let covered = match dialect {
            Dialect::Server => server::cover(html).map(|c| c.text).or_else(|| server::cover_for_display(html)),
            Dialect::Html => None,
        };
        let text = covered.as_deref().unwrap_or(html);
        parse_document(RcDom::default(), ParseOpts::default())
            .from_utf8()
            .one(text.as_bytes())
    }

    /// `text` pasa a ser el texto del árbol de ahora.
    pub(crate) fn set_source(&mut self, text: &str) {
        self.touched();
        self.source = SourceMap::build(text, self).map(Rc::new);
        self.mapped = self.source.is_some();
    }

    /// El árbol va a cambiar: lo que se sabía de él deja de valer. Lo llama todo lo que lo cambia.
    fn touched(&mut self) {
        self.tree.take();
        self.attrs_touched();
    }

    /// Como `touched`, si los elementos siguen siendo los mismos y en el mismo sitio.
    fn attrs_touched(&mut self) {
        self.saved.take();
        self.mapped = false;
        self.pristine = false;
    }

    /// El mapa de `text`, sin volver a leerlo, si es el texto del árbol de ahora.
    pub(crate) fn mapped_as(&self, text: &str) -> Option<&Rc<SourceMap>> {
        self.source.as_ref().filter(|s| self.mapped && s.text() == text)
    }

    pub(crate) fn is_pristine(&self) -> bool {
        self.pristine
    }

    /// El texto del que `parse_in` vuelve a sacar este mismo documento, si nunca cambió; si no, el
    /// documento.
    pub(crate) fn into_text(self) -> Result<(String, Dialect), Box<Document>> {
        match &self.source {
            Some(source) if self.pristine => Ok((source.text().to_string(), self.dialect)),
            _ => Err(Box::new(self)),
        }
    }

    /// ¿Anida más de `MAX_PAGE_DEPTH` elementos? Una página así no se abre.
    pub fn too_deep(&self) -> bool {
        self.depth > MAX_PAGE_DEPTH
    }

    pub fn dialect(&self) -> Dialect {
        self.dialect
    }

    pub fn is_server(&self) -> bool {
        self.dialect == Dialect::Server
    }

    /// ¿Se puede editar en diseño sin arriesgar el texto? Siempre en HTML; en una página de
    /// servidor, solo si se localizaron sus etiquetas y guardarla sin cambios da el mismo
    /// texto. Se calcula al analizar.
    pub fn design_editable(&self) -> bool {
        self.editable
    }

    /// ¿Hay código de servidor en el elemento o dentro de él (textos, comentarios o
    /// atributos)? Siempre `false` en HTML.
    pub fn has_server_code(&self, id: NodeId) -> bool {
        self.is_server() && self.nodes.get(&id).is_some_and(server::subtree_has_fill)
    }

    /// ¿Hay código de servidor en el valor del atributo `name`? Siempre `false` en HTML.
    pub fn attr_has_server_code(&self, id: NodeId, name: &str) -> bool {
        self.is_server() && self.raw_attrs(id).iter().any(|(k, v)| k == name && server::has_fill(v))
    }

    /// En una página de servidor, `s` sin los caracteres de relleno; en HTML, tal cual.
    fn shown<'a>(&self, s: &'a str) -> Cow<'a, str> {
        if self.is_server() && server::has_fill(s) { Cow::Owned(server::strip_fill(s)) } else { Cow::Borrowed(s) }
    }

    /// Marca los elementos de `node` hacia abajo, en orden de documento, y anota la profundidad.
    /// Sin recursión: una página puede anidar miles de elementos.
    fn annotate(&mut self, node: &Handle) {
        let mut stack = vec![(node.clone(), 0)];
        while let Some((node, depth)) = stack.pop() {
            let depth = if matches!(node.data, NodeData::Element { .. }) {
                self.register(&node);
                depth + 1
            } else {
                depth
            };
            self.depth = self.depth.max(depth);
            // Al revés, para que el primer hijo salga antes de la pila.
            stack.extend(node.children.borrow().iter().rev().map(|c| (c.clone(), depth)));
        }
    }

    /// Asigna un id nuevo al elemento y lo escribe como atributo.
    fn register(&mut self, node: &Handle) -> NodeId {
        self.touched();
        self.next += 1;
        let id = self.next;
        if let NodeData::Element { attrs, .. } = &node.data {
            attrs.borrow_mut().push(Attribute {
                name: QualName::new(None, ns!(), LocalName::from(ID_ATTR)),
                value: id.to_string().into(),
            });
        }
        self.nodes.insert(id, node.clone());
        id
    }

    // ---------- Consulta ----------

    pub fn contains(&self, id: NodeId) -> bool {
        self.nodes.contains_key(&id)
    }

    pub fn tag(&self, id: NodeId) -> Option<String> {
        match &self.nodes.get(&id)?.data {
            NodeData::Element { name, .. } => Some(name.local.to_string()),
            _ => None,
        }
    }

    /// ¿Es un elemento `tag`? Como mirar `tag(id)`, sin copiar el nombre.
    pub(crate) fn is_tag(&self, id: NodeId, tag: &str) -> bool {
        matches!(self.nodes.get(&id).map(|n| &n.data), Some(NodeData::Element { name, .. }) if &*name.local == tag)
    }

    /// Ruta `html > body > div.hero > h1`, calculada al vuelo (siempre al día).
    pub fn path(&self, id: NodeId) -> Option<String> {
        let labels: Vec<String> = self.crumbs(id)?.into_iter().map(|c| c.label).collect();
        Some(labels.join(" > "))
    }

    /// La ruta de `html` hasta `id`, un tramo por elemento (`div.hero`) con su id: cada uno se
    /// puede seleccionar.
    pub fn crumbs(&self, id: NodeId) -> Option<Vec<Crumb>> {
        let mut segs = Vec::new();
        let mut cur = self.nodes.get(&id)?.clone();
        loop {
            if let NodeData::Element { name, attrs, .. } = &cur.data {
                let class = attrs
                    .borrow()
                    .iter()
                    .find(|a| &*a.name.local == "class")
                    .and_then(|a| first_class(&a.value, self.is_server()));
                let label = match class {
                    Some(c) => format!("{}.{c}", name.local),
                    None => name.local.to_string(),
                };
                if let Some(cid) = self.id_of(&cur) {
                    segs.push(Crumb { id: cid, label });
                }
            }
            match parent_of(&cur) {
                Some(p) => cur = p,
                None => break,
            }
        }
        segs.reverse();
        Some(segs)
    }

    /// Resumen plano del árbol en preorden, de `html` abajo: un elemento por línea, con sus
    /// textos. Las claves se construyen durante el recorrido (coinciden con `structural_key`).
    pub fn outline(&self) -> Vec<OutlineItem> {
        let ptrs = self.pointer_ids();
        let mut out = Vec::new();
        let mut siblings = 0;
        for child in self.dom.document.children.borrow().iter() {
            if let Some(&id) = ptrs.get(&(Rc::as_ptr(child) as usize)) {
                outline_element(child, id, None, 0, vec![siblings], &ptrs, self.is_server(), &mut out);
                siblings += 1;
            }
        }
        out
    }

    /// Los atributos del elemento. En una página de servidor, un valor con código se da tal
    /// como está escrito en el texto (o, si no se sabe, sin el relleno), y el atributo cuyo
    /// nombre es código no se da.
    pub fn attrs(&self, id: NodeId) -> Vec<(String, String)> {
        let raw = self.raw_attrs(id);
        if !self.is_server() {
            return raw;
        }
        raw.into_iter()
            .filter(|(k, _)| !server::has_fill(k))
            .map(|(k, v)| {
                let shown = self.shown_attr(id, &k, v);
                (k, shown)
            })
            .collect()
    }

    /// El valor `v` de un atributo tal como se enseña (ver `attrs`).
    fn shown_attr(&self, id: NodeId, name: &str, v: String) -> String {
        if !self.is_server() || !server::has_fill(&v) {
            return v;
        }
        let written = self.source.as_ref().and_then(|s| s.written_attr(id, name, &v));
        server::strip_fill(&written.unwrap_or(v))
    }

    pub fn attr(&self, id: NodeId, name: &str) -> Option<String> {
        // Se pregunta por cada elemento de la página: sin copiar los demás atributos.
        if name == ID_ATTR || (self.is_server() && server::has_fill(name)) {
            return None;
        }
        let NodeData::Element { attrs, .. } = &self.nodes.get(&id)?.data else { return None };
        let v = attrs.borrow().iter().find(|a| &*a.name.local == name)?.value.to_string();
        Some(self.shown_attr(id, name, v))
    }

    /// Los atributos tal como están en el árbol (con el relleno de lo tapado).
    pub(crate) fn raw_attrs(&self, id: NodeId) -> Vec<(String, String)> {
        match self.nodes.get(&id).map(|n| &n.data) {
            Some(NodeData::Element { attrs, .. }) => attrs
                .borrow()
                .iter()
                .filter(|a| &*a.name.local != ID_ATTR)
                .map(|a| (a.name.local.to_string(), a.value.to_string()))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Texto del elemento si todos sus hijos son texto; `None` si tiene elementos
    /// hijos, comentarios, o es un elemento vacío por definición (`<img>`). En una página de
    /// servidor, también `None` si el texto lleva código.
    pub fn text(&self, id: NodeId) -> Option<String> {
        self.raw_text(id).filter(|t| !(self.is_server() && server::has_fill(t)))
    }

    /// Como `text`, con el relleno de lo tapado.
    pub(crate) fn raw_text(&self, id: NodeId) -> Option<String> {
        let node = self.nodes.get(&id)?;
        let NodeData::Element { name, .. } = &node.data else { return None };
        if is_void(&name.local) {
            return None;
        }
        let mut out = String::new();
        for child in node.children.borrow().iter() {
            match &child.data {
                NodeData::Text { contents } => out.push_str(&contents.borrow()),
                _ => return None,
            }
        }
        Some(out)
    }

    /// Todo el texto del elemento y sus descendientes, con los espacios juntos en uno solo.
    pub fn text_content(&self, id: NodeId) -> String {
        fn gather(node: &Handle, out: &mut String) {
            for child in node.children.borrow().iter() {
                match &child.data {
                    NodeData::Text { contents } => out.push_str(&contents.borrow()),
                    NodeData::Element { name, .. } => {
                        // Entre elementos de bloque no siempre hay espacio escrito; uno de línea
                        // (`pal<b>abra</b>`) no parte la palabra.
                        let block = !INLINE_TAGS.contains(&&*name.local);
                        if block {
                            out.push(' ');
                        }
                        gather(child, out);
                        if block {
                            out.push(' ');
                        }
                    }
                    _ => {}
                }
            }
        }
        let mut out = String::new();
        if let Some(node) = self.nodes.get(&id) {
            gather(node, &mut out);
        }
        self.shown(&out).split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// El propio elemento o su antepasado más cercano con la etiqueta `tag`.
    pub fn closest(&self, id: NodeId, tag: &str) -> Option<NodeId> {
        let mut cur = self.nodes.get(&id)?.clone();
        loop {
            if matches!(&cur.data, NodeData::Element { name, .. } if &*name.local == tag) {
                return self.id_of(&cur);
            }
            cur = parent_of(&cur)?;
        }
    }

    /// Las filas de la tabla `table`: una por cada `<tr>` suyo (no de tablas anidadas), en orden,
    /// con el texto de cada celda (`<th>` o `<td>`).
    pub fn table_rows(&self, table: NodeId) -> Vec<Vec<String>> {
        // Un solo recorrido y mapas: buscar cada id con `id_of` costaría celdas × elementos.
        let tree = self.element_tree();
        let parent: std::collections::HashMap<NodeId, Option<NodeId>> = tree.iter().copied().collect();
        let ptrs = self.pointer_ids();
        let closest_table = |mut cur: Option<NodeId>| {
            while let Some(id) = cur {
                if self.tag(id).as_deref() == Some("table") {
                    return Some(id);
                }
                cur = parent.get(&id).copied().flatten();
            }
            None
        };
        tree.iter()
            .filter(|&&(id, p)| self.tag(id).as_deref() == Some("tr") && closest_table(p) == Some(table))
            .map(|&(tr, _)| {
                self.nodes[&tr]
                    .children
                    .borrow()
                    .iter()
                    .filter_map(|c| ptrs.get(&(Rc::as_ptr(c) as usize)).copied())
                    .filter(|&c| matches!(self.tag(c).as_deref(), Some("th" | "td")))
                    .map(|c| self.text_content(c))
                    .collect()
            })
            .collect()
    }

    pub fn parent_and_index(&self, id: NodeId) -> Option<(NodeId, usize)> {
        let node = self.nodes.get(&id)?;
        let parent = parent_of(node)?;
        let index = parent.children.borrow().iter().position(|c| Rc::ptr_eq(c, node))?;
        let pid = self.id_of(&parent)?;
        Some((pid, index))
    }

    pub fn child_count(&self, id: NodeId) -> usize {
        self.nodes.get(&id).map_or(0, |n| n.children.borrow().len())
    }

    /// Id del hijo en `index`, si ese hijo es un elemento.
    pub fn child_at(&self, parent: NodeId, index: usize) -> Option<NodeId> {
        let child = self.nodes.get(&parent)?.children.borrow().get(index)?.clone();
        self.id_of(&child)
    }

    /// Primer elemento con esa etiqueta, en orden de creación de ids.
    pub fn find_tag(&self, tag: &str) -> Option<NodeId> {
        self.nodes.keys().copied().filter(|&id| self.is_tag(id, tag)).min()
    }

    /// ¿Sigue colgado del documento? Falso para nodos borrados o aún sin insertar.
    pub fn is_attached(&self, id: NodeId) -> bool {
        let Some(node) = self.nodes.get(&id) else { return false };
        let mut cur = node.clone();
        while let Some(p) = parent_of(&cur) {
            cur = p;
        }
        Rc::ptr_eq(&cur, &self.dom.document)
    }

    pub(crate) fn id_of(&self, handle: &Handle) -> Option<NodeId> {
        // Lo lleva escrito (`register`), salvo que un cambio se lo haya quitado.
        let NodeData::Element { attrs, .. } = &handle.data else { return None };
        let written = attrs.borrow().iter().find(|a| &*a.name.local == ID_ATTR).and_then(|a| a.value.parse::<NodeId>().ok());
        if let Some(id) = written.filter(|id| self.nodes.get(id).is_some_and(|h| Rc::ptr_eq(h, handle))) {
            return Some(id);
        }
        self.nodes.iter().find(|(_, h)| Rc::ptr_eq(h, handle)).map(|(id, _)| *id)
    }

    /// HTML del interior del elemento, sin rastros del editor. `None` en los elementos vacíos
    /// por definición (`<br>`, `<img>`).
    pub fn inner_html(&self, id: NodeId) -> Option<String> {
        let node = self.nodes.get(&id)?;
        if is_void(&self.tag(id)?) {
            return None;
        }
        let html = self.serialize_node(node, TraversalScope::ChildrenOnly(None), self.is_server().then_some(false))?;
        Some(strip_ids(&html))
    }

    /// Serializa `node`: tal cual con `shown = None`, o sin relleno (`server::Shown`, con
    /// `Some(canvas)`).
    fn serialize_node(&self, node: &Handle, scope: TraversalScope, shown: Option<bool>) -> Option<String> {
        let mut out = Vec::new();
        let opts = SerializeOpts { traversal_scope: scope, ..Default::default() };
        match shown {
            None => {
                let handle: SerializableHandle = node.clone().into();
                serialize(&mut out, &handle, opts).ok()?;
            }
            Some(canvas) => serialize(&mut out, &server::Shown { handle: node.clone(), canvas }, opts).ok()?,
        }
        String::from_utf8(out).ok()
    }

    /// Serializa `node` para el lienzo (`server::Still`), sin relleno si es una página de servidor.
    fn canvas_node(&self, node: &Handle, scope: TraversalScope) -> Option<String> {
        let mut out = Vec::new();
        let opts = SerializeOpts { traversal_scope: scope, ..Default::default() };
        if self.is_server() {
            serialize(&mut out, &server::Still(server::Shown { handle: node.clone(), canvas: true }), opts).ok()?;
        } else {
            serialize(&mut out, &server::Still(SerializableHandle::from(node.clone())), opts).ok()?;
        }
        String::from_utf8(out).ok()
    }

    pub fn selection_info(&self, id: NodeId) -> Option<SelectionInfo> {
        let tag = self.tag(id)?;
        let can_delete = !matches!(tag.as_str(), "html" | "head" | "body");
        let text = self.text(id);
        // El interior en HTML solo se ofrece si el cuadro de texto simple no sirve (hay
        // elementos dentro), y si no es tan grande que enviarlo en cada cambio estorbe.
        let (inner_html, inner_large) = match (&text, can_delete) {
            (None, true) => match self.inner_html(id) {
                Some(h) if h.len() > MAX_INNER_HTML => (None, true),
                other => (other, false),
            },
            _ => (None, false),
        };
        Some(SelectionInfo {
            id,
            path: self.path(id)?,
            crumbs: self.crumbs(id)?,
            attrs: self.attrs(id),
            text,
            inner_html,
            inner_large,
            can_delete,
            tag,
        })
    }

    // ---------- Mutación (la usan los comandos) ----------

    /// Cambia o quita un atributo. Devuelve el valor anterior.
    pub fn set_attr(&mut self, id: NodeId, name: &str, value: Option<String>) -> Option<String> {
        self.attrs_touched();
        let node = self.nodes.get(&id)?;
        let NodeData::Element { attrs, .. } = &node.data else { return None };
        let name = name.to_ascii_lowercase();
        let mut attrs = attrs.borrow_mut();
        let pos = attrs.iter().position(|a| *a.name.local == *name);
        let prev = pos.map(|i| attrs[i].value.to_string());
        match (pos, value) {
            (Some(i), Some(v)) => attrs[i].value = v.into(),
            (Some(i), None) => {
                attrs.remove(i);
            }
            (None, Some(v)) => attrs.push(Attribute {
                name: QualName::new(None, ns!(), LocalName::from(name.as_str())),
                value: v.into(),
            }),
            (None, None) => {}
        }
        prev
    }

    /// Reemplaza el contenido por un único nodo de texto. Devuelve el texto anterior.
    pub fn set_text(&mut self, id: NodeId, text: &str) -> Option<String> {
        let prev = self.text(id)?;
        self.touched();
        let node = self.nodes.get(&id)?.clone();
        let mut children = node.children.borrow_mut();
        children.clear();
        if !text.is_empty() {
            let t = Node::new(NodeData::Text { contents: RefCell::new(StrTendril::from(text)) });
            t.parent.set(Some(Rc::downgrade(&node)));
            children.push(t);
        }
        Some(prev)
    }

    /// Crea un elemento (y sus hijos por defecto) sin colocarlo en el árbol.
    pub fn create_element(&mut self, tag: &str) -> Option<NodeId> {
        // El documento ya tiene html, head y body, y solo puede haber uno de cada.
        if !crate::tags::is_insertable(tag) || matches!(tag, "html" | "head" | "body") {
            return None;
        }
        // Un elemento nuevo con su contenido por defecto: lo justo para que se vea, se pueda
        // seleccionar y sea HTML que el navegador no reorganice al abrirlo de nuevo (por eso
        // una tabla lleva su <tbody>, y un <select>, sus <option>). Los textos salen del
        // bloque `content` del idioma activo.
        let d = |k: &str| crate::i18n::t(&format!("content.defaults.{k}"));
        let c = |k: &str| crate::i18n::t(&format!("content.{k}"));
        let (item, term, desc, cell, header) = (d("list_item"), d("term"), d("description"), d("cell"), d("header_cell"));
        let (option, opt1, opt2, group, group_fields) = (d("option"), d("option_1"), d("option_2"), d("group"), d("group_fields"));
        let (summary, details, dialog, legend, heading) = (d("summary"), d("details_body"), d("dialog"), d("caption_figure"), d("heading"));
        let (subheading, form_fields, link_text, button, text) = (d("subheading"), d("form_fields"), d("link"), d("button"), d("text"));
        let (abbr_title, abbr, data, time, pre) = (d("abbr_title"), d("abbr"), d("data"), d("time"), d("preformatted"));
        let (caption, label, slot, style, script) = (d("table_caption"), d("label"), d("slot"), d("style"), d("script"));
        let (noscript, object, placeholder, block) = (d("noscript"), d("object"), d("input_placeholder"), d("new_block"));
        let (page_title, iframe_title, stylesheet, srclang, track_label, map_name, list_id) = (
            c("title_placeholder"), c("iframe_title"), c("stylesheet_href"), c("track_srclang"), c("track_label"),
            c("map_name"), c("datalist_id"),
        );
        let handle = match tag {
            "ul" | "ol" | "menu" => self.with_children(tag, &[], &[("li", &[], Some(item.as_str())), ("li", &[], Some(item.as_str()))]),
            "dl" => self.with_children(tag, &[], &[("dt", &[], Some(term.as_str())), ("dd", &[], Some(desc.as_str()))]),
            "table" => {
                let row = self.with_children("tr", &[], &[("td", &[], Some(cell.as_str())), ("td", &[], Some(cell.as_str()))]);
                let body = self.new_el("tbody", &[], None);
                link(&body, usize::MAX, &row);
                let row = self.with_children("tr", &[], &[("td", &[], Some(cell.as_str())), ("td", &[], Some(cell.as_str()))]);
                link(&body, usize::MAX, &row);
                let table = self.new_el("table", &[("border", "1")], None);
                link(&table, usize::MAX, &body);
                table
            }
            "thead" => {
                let row = self.with_children("tr", &[], &[("th", &[], Some(header.as_str())), ("th", &[], Some(header.as_str()))]);
                let head = self.new_el("thead", &[], None);
                link(&head, usize::MAX, &row);
                head
            }
            "tbody" | "tfoot" => {
                let row = self.with_children("tr", &[], &[("td", &[], Some(cell.as_str())), ("td", &[], Some(cell.as_str()))]);
                let part = self.new_el(tag, &[], None);
                link(&part, usize::MAX, &row);
                part
            }
            "tr" => self.with_children(tag, &[], &[("td", &[], Some(cell.as_str())), ("td", &[], Some(cell.as_str()))]),
            "colgroup" => self.with_children(tag, &[], &[("col", &[], None), ("col", &[], None)]),
            "select" => self.with_children(tag, &[("name", "")], &[("option", &[], Some(opt1.as_str())), ("option", &[], Some(opt2.as_str()))]),
            "optgroup" => self.with_children(tag, &[("label", group.as_str())], &[("option", &[], Some(opt1.as_str())), ("option", &[], Some(opt2.as_str()))]),
            "datalist" => self.with_children(tag, &[("id", list_id.as_str())], &[("option", &[("value", opt1.as_str())], None), ("option", &[("value", opt2.as_str())], None)]),
            "fieldset" => self.with_children(tag, &[], &[("legend", &[], Some(group.as_str())), ("p", &[], Some(group_fields.as_str()))]),
            "details" => self.with_children(tag, &[], &[("summary", &[], Some(summary.as_str())), ("p", &[], Some(details.as_str()))]),
            "dialog" => self.with_children(tag, &[("open", "")], &[("p", &[], Some(dialog.as_str()))]),
            "figure" => self.with_children(tag, &[], &[("img", &[("src", PLACEHOLDER_IMG), ("alt", "")], None), ("figcaption", &[], Some(legend.as_str()))]),
            "picture" => self.with_children(tag, &[], &[("img", &[("src", PLACEHOLDER_IMG), ("alt", "")], None)]),
            "map" => self.with_children(tag, &[("name", map_name.as_str())], &[("area", &[("shape", "rect"), ("coords", "0,0,50,50"), ("href", "#"), ("alt", "")], None)]),
            "hgroup" => self.with_children(tag, &[], &[("h2", &[], Some(heading.as_str())), ("p", &[], Some(subheading.as_str()))]),
            "form" => self.with_children(tag, &[("action", "#")], &[("p", &[], Some(form_fields.as_str()))]),
            "a" => self.new_el("a", &[("href", "#")], Some(link_text.as_str())),
            "img" => self.new_el("img", &[("src", PLACEHOLDER_IMG), ("alt", "")], None),
            "button" => self.new_el("button", &[], Some(button.as_str())),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => self.new_el(tag, &[], Some(heading.as_str())),
            "p" | "span" | "b" | "bdi" | "cite" | "code" | "dfn" | "em" | "i" | "kbd" | "mark" | "s" | "samp"
            | "small" | "strong" | "sub" | "sup" | "u" | "var" | "del" | "ins" => self.new_el(tag, &[], Some(text.as_str())),
            "abbr" => self.new_el(tag, &[("title", abbr_title.as_str())], Some(abbr.as_str())),
            "bdo" => self.new_el(tag, &[("dir", "ltr")], Some(text.as_str())),
            "data" => self.new_el(tag, &[("value", "")], Some(data.as_str())),
            "time" => self.new_el(tag, &[("datetime", "")], Some(time.as_str())),
            "pre" => self.new_el(tag, &[], Some(pre.as_str())),
            "li" => self.new_el(tag, &[], Some(item.as_str())),
            "dt" => self.new_el(tag, &[], Some(term.as_str())),
            "dd" => self.new_el(tag, &[], Some(desc.as_str())),
            "th" => self.new_el(tag, &[], Some(header.as_str())),
            "td" => self.new_el(tag, &[], Some(cell.as_str())),
            "caption" => self.new_el(tag, &[], Some(caption.as_str())),
            "figcaption" | "legend" => self.new_el(tag, &[], Some(if tag == "legend" { group.as_str() } else { legend.as_str() })),
            "summary" => self.new_el(tag, &[], Some(summary.as_str())),
            "option" => self.new_el(tag, &[], Some(option.as_str())),
            "label" => self.new_el(tag, &[], Some(label.as_str())),
            "output" => self.new_el(tag, &[], Some("0")),
            "slot" => self.new_el(tag, &[], Some(slot.as_str())),
            "title" => self.new_el(tag, &[], Some(page_title.as_str())),
            "style" => self.new_el(tag, &[], Some(style.as_str())),
            "script" => self.new_el(tag, &[], Some(script.as_str())),
            // Con JavaScript activado el contenido de <noscript> es texto, no elementos.
            "noscript" => self.new_el(tag, &[], Some(noscript.as_str())),
            "object" => self.new_el(tag, &[("data", "")], Some(object.as_str())),
            "iframe" => self.new_el(tag, &[("src", "about:blank"), ("title", iframe_title.as_str())], None),
            "audio" | "video" => self.new_el(tag, &[("controls", "")], None),
            "canvas" => self.new_el(tag, &[("width", "300"), ("height", "150")], None),
            "progress" => self.new_el(tag, &[("value", "50"), ("max", "100")], None),
            "meter" => self.new_el(tag, &[("value", "50"), ("min", "0"), ("max", "100")], None),
            "input" => self.new_el(tag, &[("type", "text"), ("name", ""), ("placeholder", placeholder.as_str())], None),
            "textarea" => self.new_el(tag, &[("rows", "3"), ("name", "")], None),
            "meta" => self.new_el(tag, &[("name", "description"), ("content", "")], None),
            "link" => self.new_el(tag, &[("rel", "stylesheet"), ("href", stylesheet.as_str())], None),
            "track" => self.new_el(tag, &[("kind", "subtitles"), ("srclang", srclang.as_str()), ("label", track_label.as_str())], None),
            "param" => self.new_el(tag, &[("name", ""), ("value", "")], None),
            "embed" => self.new_el(tag, &[("src", "")], None),
            "hr" | "br" | "wbr" | "col" | "source" | "base" | "area" | "template" => self.new_el(tag, &[], None),
            // Contenedores: un párrafo dentro, para que sean visibles y seleccionables.
            _ => {
                let c = self.new_el(tag, &[], None);
                let p = self.new_el("p", &[], Some(block.as_str()));
                link(&c, usize::MAX, &p);
                c
            }
        };
        self.id_of(&handle)
    }

    /// El HTML del elemento nuevo que crearía `create_element(tag)` con `attrs` puestos encima
    /// (como `InsertElement::with_attrs`), sin `data-tk-id`: lo que se escribe en el texto para
    /// insertarlo sin pasar por el árbol. `None` donde `create_element` da `None` o si algún
    /// nombre de atributo no es válido.
    pub fn fragment_for(tag: &str, attrs: &[(String, String)]) -> Option<String> {
        if attrs.iter().any(|(n, _)| !valid_attr_name(n)) {
            return None;
        }
        let mut scratch = Document::parse("");
        let id = scratch.create_element(tag)?;
        for (name, value) in attrs {
            scratch.set_attr(id, name, Some(value.clone()));
        }
        Some(strip_ids(&scratch.raw_subtree_html(id)?))
    }

    /// Un elemento con sus hijos directos: `(etiqueta, atributos, texto)` cada uno.
    fn with_children(
        &mut self,
        tag: &str,
        attrs: &[(&str, &str)],
        children: &[ChildSpec],
    ) -> Handle {
        let parent = self.new_el(tag, attrs, None);
        for (t, a, text) in children {
            let child = self.new_el(t, a, *text);
            link(&parent, usize::MAX, &child);
        }
        parent
    }

    fn new_el(&mut self, tag: &str, attrs: &[(&str, &str)], text: Option<&str>) -> Handle {
        let node = Node::new(NodeData::Element {
            name: QualName::new(None, ns!(html), LocalName::from(tag)),
            attrs: RefCell::new(
                attrs
                    .iter()
                    .map(|(k, v)| Attribute {
                        name: QualName::new(None, ns!(), LocalName::from(*k)),
                        value: (*v).into(),
                    })
                    .collect(),
            ),
            template_contents: RefCell::new(None),
            mathml_annotation_xml_integration_point: false,
        });
        self.register(&node);
        if let Some(t) = text {
            let id = self.id_of(&node).expect("recién registrado");
            self.set_text(id, t);
        }
        node
    }

    /// Cuelga `id` bajo `parent` en `index` (se recorta al máximo). Devuelve el índice real.
    pub fn insert(&mut self, parent: NodeId, index: usize, id: NodeId) -> Option<usize> {
        let p = self.nodes.get(&parent)?.clone();
        let c = self.nodes.get(&id)?.clone();
        if is_void(&self.tag(parent)?) || is_ancestor_or_self(&c, &p) {
            return None;
        }
        self.touched();
        Some(link(&p, index, &c))
    }

    /// Descuelga `id` de su padre. Devuelve dónde estaba, para poder restaurarlo.
    pub fn detach(&mut self, id: NodeId) -> Option<(NodeId, usize)> {
        let (parent, index) = self.parent_and_index(id)?;
        let node = self.nodes.get(&id)?.clone();
        let p = self.nodes.get(&parent)?.clone();
        self.touched();
        p.children.borrow_mut().remove(index);
        node.parent.set(None);
        Some((parent, index))
    }

    // ---------- Salida ----------

    /// HTML de un subárbol, con `data-tk-id` (para parchear el lienzo). En una página de
    /// servidor, como el lienzo: sin relleno ni direcciones con código.
    pub fn subtree_html(&self, id: NodeId) -> Option<String> {
        self.canvas_node(self.nodes.get(&id)?, TraversalScope::IncludeNode)
    }

    /// `subtree_html` con el relleno de lo tapado (para los parches del guardado).
    pub(crate) fn raw_subtree_html(&self, id: NodeId) -> Option<String> {
        self.serialize_node(self.nodes.get(&id)?, TraversalScope::IncludeNode, None)
    }

    /// HTML para el lienzo (con `data-tk-id`). En una página de servidor, sin relleno: se
    /// omiten los atributos que lo llevan en el nombre y los de dirección que lo llevan en
    /// el valor.
    pub fn to_canvas_html(&self) -> String {
        self.canvas_node(&self.dom.document, TraversalScope::ChildrenOnly(None)).expect("serialize")
    }

    /// El `<body>` y el `<html>` que lo lleva. `None` si no lo hay (un `<frameset>`).
    fn body_node(&self) -> Option<(Handle, Handle)> {
        let named = |n: &Handle, tag: &str| matches!(&n.data, NodeData::Element { name, .. } if &*name.local == tag);
        let html = self.dom.document.children.borrow().iter().find(|n| named(n, "html"))?.clone();
        let body = html.children.borrow().iter().find(|n| named(n, "body"))?.clone();
        Some((html, body))
    }

    /// Todo lo que el lienzo tiene fuera del `<body>`, para comparar: si dos documentos coinciden, el
    /// lienzo pasa de uno a otro cambiando solo el cuerpo. `None` si no hay `<body>`.
    pub fn canvas_frame(&self) -> Option<String> {
        let (html, body) = self.body_node()?;
        let mut out = String::new();
        for n in self.dom.document.children.borrow().iter() {
            if !Rc::ptr_eq(n, &html) {
                out.push_str(&self.canvas_node(n, TraversalScope::IncludeNode)?);
                continue;
            }
            if let NodeData::Element { attrs, .. } = &n.data {
                for a in attrs.borrow().iter() {
                    out.push_str(&format!("{:?}={:?} ", &*a.name.local, &*a.value));
                }
            }
            for child in html.children.borrow().iter() {
                if Rc::ptr_eq(child, &body) {
                    out.push('\0');
                } else {
                    out.push_str(&self.canvas_node(child, TraversalScope::IncludeNode)?);
                }
            }
        }
        Some(out)
    }

    /// El `<body>` como lo tiene el lienzo: su etiqueta de apertura y su interior.
    pub fn canvas_body(&self) -> Option<(String, String)> {
        let (_, body) = self.body_node()?;
        let whole = self.canvas_node(&body, TraversalScope::IncludeNode)?;
        // El serializador siempre pone los valores entre comillas dobles y las de dentro escapadas.
        let mut quoted = false;
        let end = 1 + whole.bytes().position(|b| {
            quoted ^= b == b'"';
            b == b'>' && !quoted
        })?;
        let inner = whole[end..].strip_suffix("</body>")?.to_string();
        let mut open = whole;
        open.truncate(end);
        Some((open, inner))
    }

    /// HTML limpio (sin rastros del editor). En una página de servidor, sin relleno; pero un
    /// documento de servidor nunca se guarda con esto (`to_saved_html`).
    pub fn to_clean_html(&self) -> String {
        let shown = self.is_server().then_some(false);
        strip_ids(&self.serialize_node(&self.dom.document, TraversalScope::ChildrenOnly(None), shown).expect("serialize"))
    }
}

/// Un hijo para `with_children`: `(etiqueta, atributos, texto)`.
type ChildSpec<'a> = (&'a str, &'a [(&'a str, &'a str)], Option<&'a str>);

/// Elementos cuyo contenido es texto crudo: no se resumen sus hijos ni se pueden desenvolver.
const RAW_TEXT_TAGS: &[&str] = &["script", "style", "title", "textarea"];

/// Longitud máxima, en caracteres, del texto de una línea del resumen.
const OUTLINE_TEXT_CHARS: usize = 40;

#[allow(clippy::too_many_arguments)]
fn outline_element(
    node: &Handle,
    id: NodeId,
    parent: Option<&str>,
    depth: usize,
    key: Vec<usize>,
    ptrs: &NumMap<usize, NodeId>,
    server: bool,
    out: &mut Vec<OutlineItem>,
) {
    let NodeData::Element { name, attrs, .. } = &node.data else { return };
    let tag = name.local.to_string();
    let attr = |wanted: &str| {
        attrs.borrow().iter().find(|a| &*a.name.local == wanted).map(|a| a.value.to_string())
    };
    let mut label = tag.clone();
    if let Some(elem_id) = attr("id").filter(|v| !v.is_empty() && !(server && server::has_fill(v))) {
        label.push('#');
        label.push_str(&elem_id);
    }
    if let Some(class) = attr("class").and_then(|v| first_class(&v, server)) {
        label.push('.');
        label.push_str(&class);
    }
    let can_delete = !matches!(tag.as_str(), "html" | "head" | "body");
    let raw = RAW_TEXT_TAGS.contains(&tag.as_str());
    let at = out.len();
    out.push(OutlineItem {
        id,
        depth,
        label,
        text: false,
        key: key.clone(),
        kids: false,
        can_delete,
        can_unwrap: can_delete && !is_void(&tag) && !raw,
        can_wrap: parent.is_some_and(|p| crate::tags::can_wrap_in_div(p, &tag)),
        can_duplicate: crate::tags::can_duplicate(&tag, attr("charset").is_some()),
    });
    if raw {
        return;
    }
    let mut siblings = 0;
    for child in node.children.borrow().iter() {
        match &child.data {
            NodeData::Element { .. } => {
                if let Some(&cid) = ptrs.get(&(Rc::as_ptr(child) as usize)) {
                    let mut child_key = key.clone();
                    child_key.push(siblings);
                    siblings += 1;
                    outline_element(child, cid, Some(tag.as_str()), depth + 1, child_key, ptrs, server, out);
                }
            }
            NodeData::Text { contents } => {
                let contents = contents.borrow();
                let shown = if server { Cow::Owned(server::strip_fill(&contents)) } else { Cow::Borrowed(&**contents) };
                let text = shown.split_whitespace().collect::<Vec<_>>().join(" ");
                if text.is_empty() {
                    continue;
                }
                let label = match text.char_indices().nth(OUTLINE_TEXT_CHARS) {
                    Some((end, _)) => format!("{}…", &text[..end]),
                    None => text,
                };
                out.push(OutlineItem {
                    id: 0,
                    depth: depth + 1,
                    label,
                    text: true,
                    key: Vec::new(),
                    kids: false,
                    can_delete: false,
                    can_unwrap: false,
                    can_wrap: false,
                    can_duplicate: false,
                });
            }
            _ => {}
        }
    }
    out[at].kids = out.len() > at + 1;
}

/// La primera clase de un valor de `class`; en una página de servidor, la primera sin código.
fn first_class(value: &str, server: bool) -> Option<String> {
    value.split_whitespace().find(|c| !(server && server::has_fill(c))).map(str::to_string)
}

pub(crate) fn parent_of(node: &Handle) -> Option<Handle> {
    let weak = node.parent.take();
    let parent = weak.as_ref().and_then(|w| w.upgrade());
    node.parent.set(weak);
    parent
}

fn is_ancestor_or_self(candidate: &Handle, of: &Handle) -> bool {
    let mut cur = Some(of.clone());
    while let Some(n) = cur {
        if Rc::ptr_eq(&n, candidate) {
            return true;
        }
        cur = parent_of(&n);
    }
    false
}

fn link(parent: &Handle, index: usize, child: &Handle) -> usize {
    let mut children = parent.children.borrow_mut();
    let index = index.min(children.len());
    children.insert(index, child.clone());
    child.parent.set(Some(Rc::downgrade(parent)));
    index
}

/// Quita ` data-tk-id="N"` del texto serializado. Segura porque el serializador
/// siempre emite el atributo con comillas dobles y el valor es numérico.
pub(crate) fn strip_ids(s: &str) -> String {
    let needle = format!(" {ID_ATTR}=\"");
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find(&needle) {
        out.push_str(&rest[..i]);
        let after = &rest[i + needle.len()..];
        match after.find('"') {
            Some(j) => rest = &after[j + 1..],
            None => {
                rest = after;
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::Dialect;

    fn nth(d: &Document, tag: &str, n: usize) -> NodeId {
        let mut ids: Vec<NodeId> = d.nodes.keys().copied().filter(|&i| d.tag(i).as_deref() == Some(tag)).collect();
        ids.sort_unstable();
        ids[n]
    }

    #[test]
    fn shown_attrs_carry_the_original_code() {
        let d = Document::parse_in(r#"<a id="<%= Id %>" class="b <%= C %>" href="x" <%= Extra %>>t</a>"#, Dialect::Server);
        let a = nth(&d, "a", 0);
        let expected: Vec<(String, String)> =
            [("id", "<%= Id %>"), ("class", "b <%= C %>"), ("href", "x")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        assert_eq!(d.attrs(a), expected);
        assert_eq!(d.selection_info(a).unwrap().attrs, expected);
        let plain = Document::parse(r#"<a class="b" href="x">t</a>"#);
        assert_eq!(d.crumbs(a), plain.crumbs(nth(&plain, "a", 0)));
    }

    #[test]
    fn server_code_is_found_in_the_subtree() {
        let d = Document::parse_in(
            r#"<div><p>a</p><p>b <%= x %></p><img src="<%= u %>"><title><%: T %></title></div>"#,
            Dialect::Server,
        );
        let div = nth(&d, "div", 0);
        for id in [div, nth(&d, "p", 1), nth(&d, "img", 0), nth(&d, "title", 0)] {
            assert!(d.has_server_code(id), "{:?}", d.tag(id));
        }
        assert!(!d.has_server_code(nth(&d, "p", 0)));
        assert!(d.attr_has_server_code(nth(&d, "img", 0), "src"));
        assert!(!d.attr_has_server_code(nth(&d, "img", 0), "alt"));
        // En HTML no hay código de servidor.
        let html = Document::parse(r#"<p>b <%= x %></p>"#);
        assert!(!html.has_server_code(nth(&html, "p", 0)));
    }

    #[test]
    fn the_canvas_frame_is_what_is_outside_the_body() {
        let page = |head: &str, body: &str| Document::parse(&format!("<!DOCTYPE html><html lang=\"es\"><head>{head}</head>{body}</html><!-- fin -->"));
        let a = page("<title>T</title>", "<body class=\"a>b\"><p>uno</p></body>");
        let b = page("<title>T</title>", "<body><h1>dos</h1><script>'</body>'</script></body>");
        assert!(a.canvas_frame().is_some());
        assert_eq!(a.canvas_frame(), b.canvas_frame());
        assert_ne!(a.canvas_frame(), page("<title>U</title>", "<body></body>").canvas_frame());
        assert_ne!(a.canvas_frame(), Document::parse("<html lang=\"es\"><head><title>T</title></head><body></body></html><!-- fin -->").canvas_frame(), "sin doctype");
        assert_ne!(a.canvas_frame(), page("<title>T</title>", "<body></body><!-- x -->").canvas_frame());
        assert_eq!(Document::parse("<frameset><frame src=a></frameset>").canvas_frame(), None);
        for d in [&a, &b, &Document::parse_in("<%@ Page %><html><body id=\"<%= x %>\"><p>a</p></body></html>", Dialect::Server)] {
            let (open, inner) = d.canvas_body().unwrap();
            assert!(open.starts_with("<body") && open.ends_with('>'), "{open}");
            assert!(d.to_canvas_html().contains(&format!("{open}{inner}</body>")));
        }
    }
}
