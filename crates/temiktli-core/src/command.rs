//! Patrón Command: toda mutación del documento pasa por aquí, lo que da
//! deshacer/rehacer y un único punto de entrada (también para scripting futuro).

use crate::dom::{Document, valid_attr_name};
use crate::i18n::{self, fill};
use crate::protocol::{NodeId, Patch};
use crate::server::Dialect;
use crate::t;
use serde::Serialize;

/// Nombre de un paso del deshacer: la clave de su texto y los datos que lo completan
/// (`step.insert_element` + `tag = p`). Se guarda sin traducir; `text` lo pasa al idioma
/// activo. Los datos que ya son texto de interfaz (nombres de pieza) se guardan traducidos:
/// el idioma solo cambia al reiniciar.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StepName {
    pub key: String,
    pub args: Vec<(String, String)>,
}

impl StepName {
    /// `key` es la clave completa, p. ej. `step.clean_html`.
    pub fn new(key: &str) -> Self {
        Self { key: key.to_string(), args: Vec::new() }
    }

    pub fn arg(mut self, name: &str, value: impl ToString) -> Self {
        self.args.push((name.to_string(), value.to_string()));
        self
    }

    /// El nombre en el idioma activo, con sus datos puestos.
    pub fn text(&self) -> String {
        let args: Vec<(&str, &dyn std::fmt::Display)> = self.args.iter().map(|(n, v)| (n.as_str(), v as &dyn std::fmt::Display)).collect();
        fill(&i18n::t(&self.key), &args)
    }
}

pub trait Command {
    fn name(&self) -> StepName;
    /// Aplica el cambio. Un `Err` significa que no se tocó el documento.
    fn apply(&mut self, doc: &mut Document) -> Result<Vec<Patch>, String>;
    /// Deshace lo aplicado por `apply`.
    fn revert(&mut self, doc: &mut Document) -> Vec<Patch>;
    /// Queda lejos en el historial: que ocupe lo menos posible hasta que haga falta.
    fn pack(&mut self) {}
}

/// Cuántos pasos de cada extremo del historial se guardan listos para usar: deshacer y rehacer el
/// último no espera. Los demás se guardan encogidos (`Command::pack`).
const READY_STEPS: usize = 2;

/// Encoge el paso que acaba de quedar fuera de los `READY_STEPS` últimos de `steps`.
fn pack_older(steps: &mut [Box<dyn Command>]) {
    if let Some(i) = steps.len().checked_sub(READY_STEPS + 1) {
        steps[i].pack();
    }
}

#[derive(Default)]
pub struct History {
    undo: Vec<Box<dyn Command>>,
    redo: Vec<Box<dyn Command>>,
    /// Lo que se podía rehacer antes de la última orden: `discard_last` lo repone.
    redo_before: Vec<Box<dyn Command>>,
}

impl History {
    pub fn execute(&mut self, doc: &mut Document, mut cmd: Box<dyn Command>) -> Result<Vec<Patch>, String> {
        let patches = cmd.apply(doc)?;
        self.undo.push(cmd);
        // Una acción nueva invalida el rehacer (se guarda por si se descarta la acción).
        self.redo_before = std::mem::take(&mut self.redo);
        pack_older(&mut self.undo);
        Ok(patches)
    }

    pub fn undo(&mut self, doc: &mut Document) -> Option<(StepName, Vec<Patch>)> {
        let mut cmd = self.undo.pop()?;
        let patches = cmd.revert(doc);
        let name = cmd.name();
        self.redo.push(cmd);
        pack_older(&mut self.redo);
        Some((name, patches))
    }

    /// Revierte la orden recién ejecutada y la olvida: ni se rehace ni se deshace, y lo que se
    /// podía rehacer antes vuelve a poder rehacerse. Para una orden que se aplicó pero no se
    /// acepta (p. ej. toca lo que fija la plantilla); llamar justo después de `execute`.
    pub fn discard_last(&mut self, doc: &mut Document) -> Option<Vec<Patch>> {
        let mut cmd = self.undo.pop()?;
        self.redo = std::mem::take(&mut self.redo_before);
        Some(cmd.revert(doc))
    }

    pub fn redo(&mut self, doc: &mut Document) -> Option<(StepName, Vec<Patch>)> {
        let mut cmd = self.redo.pop()?;
        // Un comando que ya se aplicó una vez no debería fallar al repetirse.
        let patches = cmd.apply(doc).unwrap_or_default();
        let name = cmd.name();
        self.undo.push(cmd);
        pack_older(&mut self.undo);
        Some((name, patches))
    }

    /// Los pasos que se pueden deshacer, del más antiguo al último hecho.
    pub fn undo_names(&self) -> Vec<StepName> {
        self.undo.iter().map(|c| c.name()).collect()
    }

    /// Los pasos que se pueden rehacer, el próximo primero.
    pub fn redo_names(&self) -> Vec<StepName> {
        self.redo.iter().rev().map(|c| c.name()).collect()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

// ---------- ReplaceDocument ----------

/// Sustituye todo el documento por el resultado de parsear `html` (edición desde la vista
/// de código). Aplicar y deshacer intercambian los dos documentos tal cual, así que los
/// ids de cada uno siguen siendo válidos para los comandos anteriores y posteriores, y el
/// texto escrito se conserva literalmente al guardar.
pub struct ReplaceDocument {
    other: Other,
    name: StepName,
}

/// El documento que `ReplaceDocument` pone o repone.
enum Other {
    Whole(Box<Document>),
    /// Solo su texto: ocupa unas 40 veces menos. Volver a analizarlo da el mismo documento con los
    /// mismos ids (`Document::into_text`), así que los demás pasos siguen valiendo.
    Text(String, Dialect),
}

impl Other {
    fn whole(&mut self) -> &mut Document {
        if let Other::Text(html, dialect) = self {
            *self = Other::Whole(Box::new(Document::parse_in(html, *dialect)));
        }
        match self {
            Other::Whole(doc) => doc,
            Other::Text(..) => unreachable!("se acaba de analizar"),
        }
    }
}

impl ReplaceDocument {
    /// Con el nombre de «editar código»; `named` le pone el de la operación que lo crea.
    /// `html` se analiza en `dialect` (el del documento al que sustituye): una página de
    /// servidor sigue siéndolo.
    pub fn new(html: &str, dialect: Dialect) -> Self {
        Self { other: Other::Whole(Box::new(Document::parse_in(html, dialect))), name: StepName::new("step.edit_code") }
    }

    pub fn named(mut self, name: StepName) -> Self {
        self.name = name;
        self
    }
}

impl Command for ReplaceDocument {
    fn name(&self) -> StepName {
        self.name.clone()
    }

    fn apply(&mut self, doc: &mut Document) -> Result<Vec<Patch>, String> {
        // Recorrer un árbol tan hondo desbordaría la pila (`Document::too_deep`).
        let other = self.other.whole();
        if other.too_deep() {
            return Err(t!("command.page_too_deep", max = crate::MAX_PAGE_DEPTH));
        }
        std::mem::swap(doc, other);
        Ok(vec![Patch::Reload])
    }

    fn revert(&mut self, doc: &mut Document) -> Vec<Patch> {
        std::mem::swap(doc, self.other.whole());
        vec![Patch::Reload]
    }

    fn pack(&mut self) {
        let Other::Whole(doc) = &mut self.other else { return };
        if !doc.is_pristine() {
            return;
        }
        let doc = std::mem::replace(&mut **doc, Document::parse_plain(""));
        self.other = match doc.into_text() {
            Ok((html, dialect)) => Other::Text(html, dialect),
            Err(doc) => Other::Whole(doc),
        };
    }
}

// ---------- SetAttr ----------

pub struct SetAttr {
    id: NodeId,
    name: String,
    new: Option<String>,
    old: Option<Option<String>>, // None = aún no aplicado
}

impl SetAttr {
    pub fn new(id: NodeId, name: String, new: Option<String>) -> Self {
        Self { id, name: name.to_ascii_lowercase(), new, old: None }
    }

    fn patch(&self, value: Option<String>) -> Vec<Patch> {
        vec![Patch::SetAttr { id: self.id, name: self.name.clone(), value }]
    }
}

impl Command for SetAttr {
    fn name(&self) -> StepName {
        StepName::new("step.set_attr").arg("name", &self.name)
    }

    fn apply(&mut self, doc: &mut Document) -> Result<Vec<Patch>, String> {
        if !valid_attr_name(&self.name) {
            return Err(t!("command.invalid_attr_name", name = self.name));
        }
        if !doc.contains(self.id) {
            return Err(t("command.element_gone"));
        }
        let prev = doc.set_attr(self.id, &self.name, self.new.clone());
        self.old.get_or_insert(prev);
        Ok(self.patch(self.new.clone()))
    }

    fn revert(&mut self, doc: &mut Document) -> Vec<Patch> {
        let old = self.old.clone().flatten();
        doc.set_attr(self.id, &self.name, old.clone());
        // Un valor con código de servidor tapado no va al lienzo: se vuelve a pintar entero.
        if doc.is_server() && old.as_deref().is_some_and(crate::server::has_fill) {
            return vec![Patch::Reload];
        }
        self.patch(old)
    }
}

// ---------- SetText ----------

pub struct SetText {
    id: NodeId,
    new: String,
    old: Option<String>,
}

impl SetText {
    pub fn new(id: NodeId, new: String) -> Self {
        Self { id, new, old: None }
    }
}

impl Command for SetText {
    fn name(&self) -> StepName {
        StepName::new("step.edit_text")
    }

    fn apply(&mut self, doc: &mut Document) -> Result<Vec<Patch>, String> {
        let prev = doc
            .set_text(self.id, &self.new)
            .ok_or_else(|| t("command.text_only_elements"))?;
        self.old.get_or_insert(prev);
        Ok(vec![Patch::SetText { id: self.id, text: self.new.clone() }])
    }

    fn revert(&mut self, doc: &mut Document) -> Vec<Patch> {
        let old = self.old.clone().unwrap_or_default();
        doc.set_text(self.id, &old);
        vec![Patch::SetText { id: self.id, text: old }]
    }
}

// ---------- InsertElement ----------

pub struct InsertElement {
    parent: NodeId,
    index: usize,
    tag: String,
    /// Atributos que sustituyen a los de fábrica del elemento nuevo (p. ej. el `src` real
    /// de una imagen); solo se aplican al crearlo, no al rehacer.
    attrs: Vec<(String, String)>,
    created: Option<NodeId>,
}

impl InsertElement {
    pub fn new(parent: NodeId, index: usize, tag: String) -> Self {
        Self { parent, index, tag, attrs: Vec::new(), created: None }
    }

    /// Como `new`, con atributos propios en el mismo paso de deshacer.
    pub fn with_attrs(parent: NodeId, index: usize, tag: String, attrs: Vec<(String, String)>) -> Self {
        Self { parent, index, tag, attrs, created: None }
    }

    /// Id del elemento creado, una vez aplicado.
    pub fn created(&self) -> Option<NodeId> {
        self.created
    }
}

impl Command for InsertElement {
    fn name(&self) -> StepName {
        StepName::new("step.insert_element").arg("tag", &self.tag)
    }

    fn apply(&mut self, doc: &mut Document) -> Result<Vec<Patch>, String> {
        if let Some((name, _)) = self.attrs.iter().find(|(n, _)| !valid_attr_name(n)) {
            return Err(t!("command.invalid_attr_name", name = name));
        }
        let id = match self.created {
            Some(id) => id, // rehacer: el mismo nodo, con el mismo id
            None => {
                let id = doc
                    .create_element(&self.tag)
                    .ok_or_else(|| t!("command.cannot_insert_tag", tag = self.tag))?;
                for (name, value) in &self.attrs {
                    doc.set_attr(id, name, Some(value.clone()));
                }
                id
            }
        };
        let index = doc
            .insert(self.parent, self.index, id)
            .ok_or_else(|| t("command.cannot_insert_inside"))?;
        self.created = Some(id);
        self.index = index;
        let html = doc.subtree_html(id).ok_or_else(|| t("command.serialize_failed"))?;
        Ok(vec![Patch::Insert { parent: self.parent, index, html }])
    }

    fn revert(&mut self, doc: &mut Document) -> Vec<Patch> {
        match self.created {
            Some(id) => {
                doc.detach(id);
                vec![Patch::Remove { id }]
            }
            None => Vec::new(),
        }
    }
}

// ---------- MoveNode ----------

/// Mueve un elemento a otro sitio del documento. El destino ya viene validado
/// (`Document::resolve_drop`); `index` se cuenta con el elemento todavía en su sitio.
pub struct MoveNode {
    id: NodeId,
    parent: NodeId,
    index: usize,
    /// Dónde estaba antes de aplicar.
    from: Option<(NodeId, usize)>,
    /// Su etiqueta, tomada al aplicar (para el nombre del paso).
    tag: String,
}

impl MoveNode {
    pub fn new(id: NodeId, parent: NodeId, index: usize) -> Self {
        Self { id, parent, index, from: None, tag: String::new() }
    }

    fn moved_patches(&self, doc: &Document, at: (NodeId, usize)) -> Vec<Patch> {
        match doc.subtree_html(self.id) {
            Some(html) => vec![Patch::Remove { id: self.id }, Patch::Insert { parent: at.0, index: at.1, html }],
            None => vec![Patch::Reload],
        }
    }
}

impl Command for MoveNode {
    fn name(&self) -> StepName {
        StepName::new("step.move_element").arg("tag", &self.tag)
    }

    fn apply(&mut self, doc: &mut Document) -> Result<Vec<Patch>, String> {
        self.tag = doc.tag(self.id).ok_or_else(|| t("command.element_gone"))?;
        let (old_parent, old_index) = doc.detach(self.id).ok_or_else(|| t("command.no_parent"))?;
        // Al quitarlo de delante, los hermanos siguientes se corren una posición.
        let index = if old_parent == self.parent && old_index < self.index { self.index - 1 } else { self.index };
        match doc.insert(self.parent, index, self.id) {
            Some(real) => {
                self.from = Some((old_parent, old_index));
                Ok(self.moved_patches(doc, (self.parent, real)))
            }
            None => {
                doc.insert(old_parent, old_index, self.id); // vuelve a su sitio: nada cambió
                Err(t("command.cannot_drop_here"))
            }
        }
    }

    fn revert(&mut self, doc: &mut Document) -> Vec<Patch> {
        let Some(from) = self.from else { return Vec::new() };
        doc.detach(self.id);
        doc.insert(from.0, from.1, self.id);
        self.moved_patches(doc, from)
    }
}

// ---------- DeleteNode ----------

pub struct DeleteNode {
    id: NodeId,
    saved: Option<(NodeId, usize)>,
    /// Su etiqueta, tomada al aplicar (para el nombre del paso).
    tag: String,
}

impl DeleteNode {
    pub fn new(id: NodeId) -> Self {
        Self { id, saved: None, tag: String::new() }
    }
}

impl Command for DeleteNode {
    fn name(&self) -> StepName {
        StepName::new("step.delete_element").arg("tag", &self.tag)
    }

    fn apply(&mut self, doc: &mut Document) -> Result<Vec<Patch>, String> {
        match doc.tag(self.id).as_deref() {
            None => return Err(t("command.element_gone")),
            Some("html" | "head" | "body") => return Err(t("command.cannot_delete_root")),
            Some(tag) => self.tag = tag.to_string(),
        }
        self.saved = Some(doc.detach(self.id).ok_or_else(|| t("command.no_parent"))?);
        Ok(vec![Patch::Remove { id: self.id }])
    }

    fn revert(&mut self, doc: &mut Document) -> Vec<Patch> {
        let Some((parent, index)) = self.saved else { return Vec::new() };
        doc.insert(parent, index, self.id);
        match doc.subtree_html(self.id) {
            Some(html) => vec![Patch::Insert { parent, index, html }],
            None => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "<!DOCTYPE html><html><body><div class=\"a\"><section><p>x</p></section></div></body></html>";

    fn id_of_tag(doc: &Document, tag: &str) -> NodeId {
        (1..100).find(|&i| doc.tag(i).as_deref() == Some(tag)).unwrap()
    }

    #[test]
    fn step_names_follow_undo_and_redo() {
        let mut d = Document::parse(PAGE);
        let mut h = History::default();
        let div = id_of_tag(&d, "div");
        h.execute(&mut d, Box::new(InsertElement::new(div, 0, "p".into()))).unwrap();
        h.execute(&mut d, Box::new(SetAttr::new(div, "class".into(), Some("b".into())))).unwrap();
        assert_eq!(
            h.undo_names(),
            vec![StepName::new("step.insert_element").arg("tag", "p"), StepName::new("step.set_attr").arg("name", "class")]
        );
        let (undone, _) = h.undo(&mut d).unwrap();
        assert_eq!(undone, StepName::new("step.set_attr").arg("name", "class"));
        assert_eq!(h.undo_names().len(), 1);
        assert_eq!(h.redo_names()[0].key, "step.set_attr");
        let (redone, _) = h.redo(&mut d).unwrap();
        assert_eq!(redone, undone);
        assert!(h.redo_names().is_empty());
    }

    #[test]
    fn replace_document_keeps_its_name() {
        let mut d = Document::parse(PAGE);
        let mut h = History::default();
        h.execute(&mut d, Box::new(ReplaceDocument::new("<p>a</p>", Dialect::Html).named(StepName::new("step.clean_html")))).unwrap();
        assert_eq!(h.undo_names()[0].key, "step.clean_html");
        let mut h = History::default();
        h.execute(&mut d, Box::new(ReplaceDocument::new("<p>b</p>", Dialect::Html))).unwrap();
        assert_eq!(h.undo_names()[0].key, "step.edit_code");
    }

    #[test]
    fn a_document_too_deep_is_not_applied() {
        let mut d = Document::parse(PAGE);
        let before = d.to_saved_html().html;
        let deep = format!("{}x{}", "<div>".repeat(crate::MAX_PAGE_DEPTH + 10), "</div>".repeat(crate::MAX_PAGE_DEPTH + 10));
        let mut h = History::default();
        let err = h.execute(&mut d, Box::new(ReplaceDocument::new(&deep, Dialect::Html))).unwrap_err();
        assert_eq!(err, t!("command.page_too_deep", max = crate::MAX_PAGE_DEPTH));
        assert!(!err.starts_with('['), "falta el texto: {err}");
        assert_eq!(d.to_saved_html().html, before);
    }

    #[test]
    fn deleting_and_moving_name_the_tag() {
        let mut d = Document::parse(PAGE);
        let mut h = History::default();
        let (section, div) = (id_of_tag(&d, "section"), id_of_tag(&d, "div"));
        h.execute(&mut d, Box::new(MoveNode::new(section, div, 0))).unwrap();
        h.execute(&mut d, Box::new(DeleteNode::new(section))).unwrap();
        let names = h.undo_names();
        assert_eq!(names[0], StepName::new("step.move_element").arg("tag", "section"));
        assert_eq!(names[1].key, "step.delete_element");
        assert_eq!(names[1].args, vec![("tag".to_string(), "section".to_string())]);
        // Tras deshacer y rehacer el nombre sigue siendo el mismo.
        h.undo(&mut d).unwrap();
        assert_eq!(h.redo_names()[0].args, vec![("tag".to_string(), "section".to_string())]);
    }
}
