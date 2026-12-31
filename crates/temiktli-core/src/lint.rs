//! Revisión del documento: validación básica de HTML y accesibilidad. Trabaja sobre el
//! DOM (ya corregido por el parser), así que no detecta errores que el parser repara en
//! silencio, como un `<div>` dentro de un `<p>`. Cada aviso explica el porqué, pensado
//! para quien aprende. El contraste de color no está aquí: necesita los estilos reales
//! de la página y lo calcula el lienzo.

use crate::dom::Document;
use crate::source::{SourceIndex, SourceMap};
use crate::tagcheck::{Hint, TagFault, TagNote};
use crate::i18n;
use crate::protocol::NodeId;
use crate::{t, tn};
use markup5ever_rcdom::{Handle, NodeData};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Rompe algo o impide usar la página con ayudas técnicas.
    Error,
    /// Mala práctica o elemento obsoleto.
    Warning,
    /// Sugerencia.
    Info,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Validation,
    Accessibility,
}

/// Qué hay que hacer para arreglar un aviso. Solo hay arreglo cuando es seguro y mecánico:
/// si hace falta una decisión (qué describe una imagen, a dónde lleva un enlace) no lo hay.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "type")]
pub enum FixAction {
    /// Pone (o quita, con `None`) un atributo de un elemento.
    SetAttr { id: NodeId, name: String, value: Option<String> },
    /// Añade HTML al principio del `<head>`.
    InsertInHead { html: String },
    /// Añade `<!DOCTYPE html>` al principio del archivo.
    AddDoctype,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Fix {
    /// Lo que dice el botón.
    pub label: String,
    pub action: FixAction,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Issue {
    /// Elemento al que se refiere; `None` si es del documento entero.
    pub id: Option<NodeId>,
    pub severity: Severity,
    pub category: Category,
    /// Identificador estable de la regla (`img-alt`, `lang`…).
    pub rule: String,
    pub message: String,
    /// Cómo arreglarlo con un clic, si se puede.
    pub fix: Option<Fix>,
    /// Línea (desde 1) de la etiqueta culpable, en los avisos de etiquetas mal cerradas.
    #[serde(default)]
    pub line: Option<usize>,
    /// Dónde empieza su etiqueta en el texto revisado: para ordenar los avisos como el archivo.
    #[serde(default)]
    pub pos: Option<usize>,
}

/// Si se comprobaron las etiquetas mal cerradas y, si no, por qué.
#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TagCheck {
    Done,
    /// Un fragmento de otra página: lo que lo rodea está en otro archivo.
    Fragment,
    /// Código de servidor que puede abrir o cerrar etiquetas según lo que pase al ejecutarlo.
    ServerCode,
    /// No se pudieron localizar las etiquetas en el texto.
    Unlocated,
}

impl TagCheck {
    /// Lo que dice Revisión cuando no se comprobaron.
    pub fn note(self) -> Option<String> {
        match self {
            TagCheck::Done => None,
            TagCheck::Fragment => Some(t("lint.tags_fragment")),
            TagCheck::ServerCode => Some(t("lint.tags_server_code")),
            TagCheck::Unlocated => Some(t("lint.tags_unlocated")),
        }
    }
}

/// Resultado de `Document::review`.
#[derive(Debug, Clone)]
pub struct Review {
    pub issues: Vec<Issue>,
    pub tags: TagCheck,
    /// Dónde empieza la etiqueta de cada elemento en el texto revisado: lo que se añada después
    /// (el contraste) se ordena con estas posiciones.
    pub positions: HashMap<NodeId, usize>,
}

/// Cuántos avisos iguales (misma regla y misma etiqueta) se enseñan antes de resumir el resto.
const SAME_FAULT_SHOWN: usize = 20;

/// Ordena los avisos: los más graves primero y, dentro de cada gravedad, como en el archivo (los
/// que no tienen sitio en él, delante).
pub fn sort_issues(issues: &mut [Issue]) {
    issues.sort_by_key(|i| (i.severity, i.pos.unwrap_or(0), i.id.unwrap_or(0)));
}

/// Cuántos avisos hay de cada gravedad.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReviewCounts {
    pub errors: usize,
    pub warnings: usize,
    pub infos: usize,
}

impl ReviewCounts {
    pub fn of(issues: &[Issue]) -> Self {
        let mut c = Self::default();
        for i in issues {
            match i.severity {
                Severity::Error => c.errors += 1,
                Severity::Warning => c.warnings += 1,
                Severity::Info => c.infos += 1,
            }
        }
        c
    }

    pub fn total(&self) -> usize {
        self.errors + self.warnings + self.infos
    }

    /// «2 errores, 1 aviso», o «sin problemas» si no hay nada. Para la barra de estado.
    pub fn describe(&self) -> String {
        let parts: Vec<String> = [(self.errors, "units.error"), (self.warnings, "units.warning"), (self.infos, "units.info")]
            .into_iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, key)| tn(key, n))
            .collect();
        if parts.is_empty() { t("lint.summary_ok") } else { parts.join(&t("units.list_comma")) }
    }
}

/// Máximo de avisos devueltos: más que eso no se puede leer y solo estorba.
const MAX_ISSUES: usize = 500;

/// Elementos obsoletos; qué usar en su lugar está en `lint.deprecated_elements.<tag>`.
const DEPRECATED_ELEMENTS: &[&str] =
    &["font", "center", "marquee", "blink", "big", "strike", "tt", "acronym", "frame", "frameset", "basefont", "dir", "applet"];

/// (atributo, elementos donde está obsoleto —vacío = en cualquiera—); qué usar está en
/// `lint.deprecated_attrs.<atributo>`.
const DEPRECATED_ATTRS: &[(&str, &[&str])] = &[
    ("align", &[]),
    ("bgcolor", &[]),
    ("valign", &[]),
    ("cellpadding", &[]),
    ("cellspacing", &[]),
    ("background", &["body", "table", "td", "th"]),
    ("border", &["table", "img"]),
    ("hspace", &[]),
    ("vspace", &[]),
];

struct El {
    id: NodeId,
    tag: String,
    parent: Option<NodeId>,
    /// Atributos con valor conocido. En una página de servidor no entran los que llevan código
    /// (están en `coded`): su valor no se sabe, así que ninguna regla lo juzga.
    attrs: Vec<(String, String)>,
    /// Nombres de los atributos cuyo valor lleva código de servidor (siempre vacío en HTML).
    coded: Vec<String>,
    /// Algún atributo lleva código en su NOMBRE (`<img <%= Attrs %> src="a.png">`): no se sabe
    /// qué atributos tiene de verdad, así que ninguna regla que dependa de uno que falte lo juzga.
    opaque: bool,
    /// Texto accesible del contenido (incluye el `alt` de imágenes y los `aria-label`).
    name: String,
}

impl El {
    /// El valor del atributo; `None` si no está o si su valor lleva código (desconocido).
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    /// ¿Puede el valor del atributo venir de código de servidor? Con atributos opacos, cualquiera
    /// puede.
    fn coded(&self, name: &str) -> bool {
        self.opaque || self.coded.iter().any(|k| k == name)
    }

    /// ¿Está el atributo escrito (con valor conocido o con código)? Los opacos no cuentan: no
    /// se sabe cuáles son.
    fn has(&self, name: &str) -> bool {
        self.attr(name).is_some() || self.coded.iter().any(|k| k == name)
    }

    /// ¿Tiene el atributo un valor no vacío? Un valor con código cuenta como no vacío.
    fn non_empty(&self, name: &str) -> bool {
        self.coded(name) || self.attr(name).is_some_and(|v| !v.trim().is_empty())
    }

    /// ¿Tiene nombre accesible (aria-label, aria-labelledby, title o contenido)?
    fn is_named(&self) -> bool {
        self.non_empty("aria-label")
            || self.non_empty("aria-labelledby")
            || self.non_empty("title")
            || !self.name.trim().is_empty()
    }
}

/// Texto que un lector de pantalla leería para este contenido.
/// En una página de servidor (`server`), el código de dentro de un elemento (un comentario
/// con relleno) cuenta como contenido: no se sabe qué escribirá, pero algo escribirá. Un
/// comentario de servidor (`<%-- … --%>`) no escribe nada y no cuenta.
fn content_name(h: &Handle, out: &mut String, server: bool) {
    match &h.data {
        NodeData::Text { contents } => out.push_str(&contents.borrow()),
        NodeData::Comment { contents }
            if server && crate::server::has_fill(contents) && !crate::server::is_server_comment(contents) =>
        {
            out.push(crate::server::FILL);
        }
        NodeData::Element { name, attrs, .. } => {
            let tag = &*name.local;
            if matches!(tag, "script" | "style" | "template") {
                return;
            }
            let get = |n: &str| {
                attrs.borrow().iter().find(|a| &*a.name.local == n).map(|a| a.value.to_string())
            };
            if let Some(l) = get("aria-label").filter(|l| !l.trim().is_empty()) {
                out.push_str(&l);
                return;
            }
            if tag == "img" {
                if let Some(alt) = get("alt") {
                    out.push_str(&alt);
                }
                return;
            }
            for c in h.children.borrow().iter() {
                content_name(c, out, server);
            }
        }
        _ => {}
    }
}

impl Document {
    /// Revisa el documento y devuelve los avisos, los más graves primero y, dentro de cada
    /// gravedad, en el orden del documento.
    pub fn lint(&self) -> Vec<Issue> {
        let server = self.is_server();
        let els: Vec<El> = self
            .element_tree()
            .into_iter()
            .filter_map(|(id, parent)| {
                let node = self.nodes.get(&id)?;
                let mut name = String::new();
                content_name(node, &mut name, server);
                // Único punto por el que las reglas leen atributos: en una página de servidor, los
                // que llevan código (en el valor) salen de `attrs` y van a `coded`; los que lo
                // llevan en el nombre no se ven.
                let (mut attrs, mut coded, mut opaque) = (Vec::new(), Vec::new(), false);
                for (k, v) in self.raw_attrs(id) {
                    if !server {
                        attrs.push((k, v));
                    } else if crate::server::has_fill(&k) {
                        opaque = true;
                    } else if crate::server::has_fill(&v) {
                        coded.push(k);
                    } else {
                        attrs.push((k, v));
                    }
                }
                Some(El { id, tag: self.tag(id)?, parent, attrs, coded, opaque, name })
            })
            .collect();
        let index: HashMap<NodeId, usize> = els.iter().enumerate().map(|(i, e)| (e.id, i)).collect();
        let parent_el = |e: &El| e.parent.and_then(|p| index.get(&p)).map(|&i| &els[i]);

        let mut out = Vec::new();
        let mut push = |id: Option<NodeId>, severity, category, rule: &str, message: String| {
            out.push(Issue { id, severity, category, rule: rule.to_string(), message, fix: None, line: None, pos: None });
        };
        use Category::{Accessibility as A, Validation as V};
        use Severity::{Error as E, Info as I, Warning as W};

        let by_tag = |t: &str| els.iter().find(|e| e.tag == t);
        let body_has_content = by_tag("body").is_some_and(|b| !b.name.trim().is_empty());

        // Un fragmento de servidor (un control `.ascx`, una página de contenido) no escribe
        // `<html>`: lo del documento entero (doctype, idioma, título, `<head>`, encabezado
        // principal, `<main>`) lo pone otro archivo y aquí no se juzga. Tampoco se ofrecen sus
        // arreglos, que escribirían en un `<head>` que no está en el archivo.
        let whole_page = !server
            || by_tag("html").is_some_and(|h| self.source.as_ref().is_some_and(|s| s.has_own_tag(h.id)));

        // ----- Documento -----
        let has_doctype = self
            .dom
            .document
            .children
            .borrow()
            .iter()
            .any(|c| matches!(c.data, NodeData::Doctype { .. }));
        if whole_page && !has_doctype {
            push(
                by_tag("html").map(|e| e.id),
                W,
                V,
                "doctype",
                t("lint.doctype"),
            );
        }
        if whole_page
            && let Some(html) = by_tag("html")
            && !html.non_empty("lang")
        {
            push(
                Some(html.id),
                E,
                A,
                "lang",
                t("lint.lang"),
            );
        }
        let head = by_tag("head").map(|e| e.id);
        match els.iter().find(|e| e.tag == "title" && parent_el(e).is_some_and(|p| p.tag == "head")) {
            None if whole_page => push(head, W, V, "title", t("lint.title_missing")),
            Some(title) if whole_page && title.name.trim().is_empty() => {
                push(Some(title.id), W, V, "title", t("lint.title_empty"));
            }
            _ => {}
        }
        // Un `<meta>` cuyo nombre o `http-equiv` lleva código podría ser el que se busca.
        let has_charset = els.iter().any(|e| {
            e.tag == "meta"
                && (e.has("charset")
                    || e.coded("http-equiv")
                    || e.attr("http-equiv").is_some_and(|v| v.eq_ignore_ascii_case("content-type")))
        });
        if whole_page && !has_charset {
            push(head, W, V, "charset", t("lint.charset"));
        }
        let has_viewport = els.iter().any(|e| {
            e.tag == "meta" && (e.coded("name") || e.attr("name").is_some_and(|n| n.eq_ignore_ascii_case("viewport")))
        });
        if whole_page && !has_viewport {
            push(head, I, V, "viewport", t("lint.viewport"));
        }

        // ----- Identificadores repetidos -----
        let mut seen: HashMap<&str, NodeId> = HashMap::new();
        for e in &els {
            if let Some(v) = e.attr("id").filter(|v| !v.is_empty())
                && seen.insert(v, e.id).is_some()
            {
                push(Some(e.id), E, V, "duplicate-id", t!("lint.duplicate_id", id = v));
            }
        }

        // ----- Encabezados -----
        let headings: Vec<(&El, u8)> = els
            .iter()
            .filter_map(|e| {
                let b = e.tag.as_bytes();
                (b.len() == 2 && b[0] == b'h' && (b'1'..=b'6').contains(&b[1])).then(|| (e, b[1] - b'0'))
            })
            .collect();
        let h1s: Vec<&El> = headings.iter().filter(|(_, l)| *l == 1).map(|(e, _)| *e).collect();
        if whole_page && h1s.is_empty() && body_has_content {
            push(by_tag("body").map(|e| e.id), I, A, "h1-missing", t("lint.h1_missing"));
        }
        for e in h1s.iter().skip(1) {
            push(Some(e.id), W, A, "h1-multiple", t!("lint.h1_multiple", n = h1s.len()));
        }
        let mut prev = 0u8;
        for (e, level) in &headings {
            if prev != 0 && *level > prev + 1 {
                push(Some(e.id), W, A, "heading-skip", t!("lint.heading_skip", prev = prev, level = level));
            }
            if e.name.trim().is_empty() {
                push(Some(e.id), E, A, "heading-empty", t!("lint.heading_empty", level = level));
            }
            prev = *level;
        }
        if whole_page && by_tag("main").is_none() && body_has_content {
            push(by_tag("body").map(|e| e.id), I, A, "main-missing", t("lint.main_missing"));
        }

        // ----- Etiquetas de formulario -----
        let labelled_ids: HashSet<&str> =
            els.iter().filter(|e| e.tag == "label").filter_map(|e| e.attr("for")).collect();
        // Un `for` con código puede apuntar a cualquier campo: no se juzga ninguno por esto.
        let label_for_unknown = els.iter().any(|e| e.tag == "label" && e.coded("for"));
        let has_ancestor = |e: &El, tag: &str| {
            let mut cur = parent_el(e);
            while let Some(p) = cur {
                if p.tag == tag {
                    return true;
                }
                cur = parent_el(p);
            }
            false
        };
        let tables_with_th: HashSet<NodeId> = els
            .iter()
            .filter(|e| e.tag == "th")
            .flat_map(|th| {
                let mut tables = Vec::new();
                let mut cur = parent_el(th);
                while let Some(p) = cur {
                    if p.tag == "table" {
                        tables.push(p.id);
                    }
                    cur = parent_el(p);
                }
                tables
            })
            .collect();

        // ----- Elemento por elemento -----
        // Las palabras que delatan un alt o un enlace vagos se miran en todos los idiomas: el
        // contenido de la página no tiene por qué estar en el de la interfaz.
        let poor_alt = i18n::all_lists("lint.poor_alt_words");
        let vague_link = i18n::all_lists("lint.vague_link_words");
        for e in &els {
            let tag = e.tag.as_str();
            if DEPRECATED_ELEMENTS.contains(&tag) {
                let hint = t(&format!("lint.deprecated_elements.{tag}"));
                push(Some(e.id), W, V, "deprecated-element", t!("lint.deprecated_element", tag = tag, hint = hint));
            }
            for (attr, only) in DEPRECATED_ATTRS {
                if e.has(attr) && (only.is_empty() || only.contains(&tag)) {
                    let hint = t(&format!("lint.deprecated_attrs.{attr}"));
                    push(Some(e.id), W, V, "deprecated-attr", t!("lint.deprecated_attr", attr = attr, tag = tag, hint = hint));
                }
            }
            for (k, _) in &e.attrs {
                if k.len() > 2 && k.starts_with("on") && k.bytes().all(|b| b.is_ascii_lowercase()) {
                    push(Some(e.id), I, V, "inline-handler", t!("lint.inline_handler", attr = k));
                }
            }
            if let Some(v) = e.attr("tabindex").and_then(|v| v.trim().parse::<i32>().ok())
                && v > 0
            {
                push(Some(e.id), W, A, "tabindex-positive", t!("lint.tabindex_positive", value = v));
            }

            match tag {
                "img" => match e.attr("alt") {
                    None if e.coded("alt") => {}
                    None => push(Some(e.id), E, A, "img-alt", t("lint.img_alt")),
                    Some(alt) => {
                        let low = alt.trim().to_lowercase();
                        let looks_like_file = [".png", ".jpg", ".jpeg", ".gif", ".svg", ".webp"]
                            .iter()
                            .any(|x| low.ends_with(x));
                        if looks_like_file || poor_alt.contains(&low) {
                            push(Some(e.id), W, A, "img-alt-poor", t!("lint.img_alt_poor", alt = alt));
                        }
                    }
                },
                "input" if e.attr("type").is_some_and(|ty| ty.eq_ignore_ascii_case("image")) && !e.non_empty("alt") => {
                    push(Some(e.id), E, A, "img-alt", t("lint.img_alt_button"));
                }
                "a" if e.has("href") => {
                    if !e.is_named() {
                        push(Some(e.id), E, A, "link-name", t("lint.link_name"));
                    } else {
                        let text = e.name.trim().trim_matches(|c: char| c.is_ascii_punctuation()).to_lowercase();
                        if vague_link.contains(&text) {
                            push(Some(e.id), W, A, "link-vague", t!("lint.link_vague", text = e.name.trim()));
                        }
                    }
                    // Con el `rel` en código no se sabe si ya trae noopener: no se avisa.
                    if e.attr("target") == Some("_blank")
                        && !e.coded("rel")
                        && !e.attr("rel").is_some_and(|r| r.contains("noopener") || r.contains("noreferrer"))
                    {
                        push(Some(e.id), I, V, "target-blank", t("lint.target_blank"));
                    }
                    if e.attr("href").is_some_and(|h| h.trim() == "#" || h.trim().is_empty()) {
                        push(Some(e.id), I, V, "link-placeholder", t("lint.link_placeholder"));
                    }
                }
                "button" if !e.is_named() => {
                    push(Some(e.id), E, A, "button-name", t("lint.button_name"));
                }
                "input" | "select" | "textarea" => {
                    let ty = e.attr("type").unwrap_or("text").to_ascii_lowercase();
                    // Con el `type` en código podría ser un campo oculto o un botón.
                    let needs_label = !e.coded("type")
                        && (tag != "input" || !matches!(ty.as_str(), "hidden" | "submit" | "button" | "reset" | "image"));
                    let labelled = label_for_unknown
                        || e.coded("id")
                        || e.non_empty("aria-label")
                        || e.non_empty("aria-labelledby")
                        || e.non_empty("title")
                        || e.attr("id").is_some_and(|i| labelled_ids.contains(i))
                        || has_ancestor(e, "label");
                    if needs_label && !labelled {
                        push(Some(e.id), E, A, "form-label", t!("lint.form_label", tag = tag));
                    }
                }
                "iframe" if !e.non_empty("title") => {
                    push(Some(e.id), W, A, "iframe-title", t("lint.iframe_title"));
                }
                "table" if !tables_with_th.contains(&e.id) => {
                    push(Some(e.id), I, A, "table-headers", t("lint.table_headers"));
                }
                _ => {}
            }
        }

        for issue in &mut out {
            issue.fix = self.fix_for(issue);
            // Los textos de la página que cita un aviso no llevan el relleno de lo tapado.
            if self.is_server() {
                issue.message = crate::server::strip_fill(&issue.message);
            }
        }
        out.sort_by_key(|i| (i.severity, i.id.unwrap_or(0)));
        out.truncate(MAX_ISSUES);
        out
    }

    /// `lint()` más las etiquetas mal cerradas, todo en el orden del archivo. `current` es el texto
    /// actual si no es el que se leyó al abrir o al guardar (hay cambios sin guardar); se analiza
    /// entonces, una vez.
    pub fn review(&self, current: Option<&str>) -> Review {
        match current {
            Some(text) => match self.mapped_as(text) {
                Some(map) => self.review_with(Some(map)),
                None => self.review_with(SourceMap::build(text, self).as_ref()),
            },
            None => self.review_with(self.source.as_deref()),
        }
    }

    /// Como `review(Some(texto))`, con el mapa de ese texto que ya se tenía (el de la vista de
    /// código): no lo vuelve a leer.
    pub fn review_indexed(&self, ix: &SourceIndex) -> Review {
        self.review_with(Some(&ix.map))
    }

    fn review_with(&self, map: Option<&SourceMap>) -> Review {
        let mut issues = self.lint();
        for issue in &mut issues {
            issue.pos = issue.id.and_then(|id| map?.tag_start(id));
        }
        let tags = match map {
            None => TagCheck::Unlocated,
            Some(map) => {
                let html = self.find_tag("html");
                let own_html = html.is_some_and(|h| map.has_own_tag(h));
                let has_doctype = self.dom.document.children.borrow().iter().any(|c| matches!(c.data, NodeData::Doctype { .. }));
                if !own_html && (self.is_server() || !has_doctype) {
                    TagCheck::Fragment
                } else if self.is_server() && crate::server::has_statements(map.text()) {
                    TagCheck::ServerCode
                } else {
                    issues.extend(tag_issues(map));
                    TagCheck::Done
                }
            }
        };
        sort_issues(&mut issues);
        issues.truncate(MAX_ISSUES);
        let positions = map.map(SourceMap::tag_starts).unwrap_or_default();
        Review { issues, tags, positions }
    }

    /// Dónde empieza la etiqueta de `id` en el último texto leído (al abrir o al guardar).
    pub fn written_at(&self, id: NodeId) -> Option<usize> {
        self.source.as_ref()?.tag_start(id)
    }

    /// El arreglo de un clic para este aviso, si lo hay.
    fn fix_for(&self, issue: &Issue) -> Option<Fix> {
        let set = |id: NodeId, name: &str, value: &str, label: String| Fix {
            label,
            action: FixAction::SetAttr { id, name: name.into(), value: Some(value.into()) },
        };
        let head = |label: String, html: String| Fix { label, action: FixAction::InsertInHead { html } };
        let id = issue.id?;
        let tag = self.tag(id).unwrap_or_default();
        Some(match issue.rule.as_str() {
            // El idioma que se propone es el de las páginas que crea el editor (bloque `content`).
            "lang" => {
                let lang = t("content.document_lang");
                set(id, "lang", &lang, t!("lint.fix.lang", lang = lang))
            }
            // Solo en <img>: un botón de imagen necesita un texto de verdad, no uno vacío.
            "img-alt" if tag == "img" => set(id, "alt", "", t("lint.fix.img_alt_decorative")),
            "charset" => head(t("lint.fix.charset"), "<meta charset=\"utf-8\">".into()),
            "viewport" => head(
                t("lint.fix.viewport"),
                "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">".into(),
            ),
            // Con el <title> vacío el aviso apunta al <title>: ahí no hay nada que añadir.
            "title" if tag == "head" => head(t("lint.fix.title"), format!("<title>{}</title>", t("content.title_placeholder"))),
            "doctype" => Fix { label: t("lint.fix.doctype"), action: FixAction::AddDoctype },
            "target-blank" => {
                let rel = self.attr(id, "rel").unwrap_or_default();
                let value = if rel.trim().is_empty() { "noopener".to_string() } else { format!("{} noopener", rel.trim()) };
                set(id, "rel", &value, t("lint.fix.noopener"))
            }
            "tabindex-positive" => set(id, "tabindex", "0", t("lint.fix.tabindex")),
            "iframe-title" => set(id, "title", &t("content.iframe_title"), t("lint.fix.iframe_title")),
            _ => return None,
        })
    }
}

/// Los avisos de las etiquetas mal cerradas que encontró el mapa, con los repetidos resumidos.
fn tag_issues(map: &SourceMap) -> Vec<Issue> {
    let text = map.text();
    let line_starts: Vec<usize> = std::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1)).collect();
    let line_of = |at: usize| line_starts.partition_point(|&s| s <= at);
    let rule_and_key = |note: &TagNote| match (note.fault, note.hint) {
        (TagFault::Unclosed, Hint::SlashDoesNotClose) => ("unclosed-tag", "lint.unclosed_slash"),
        (TagFault::Unclosed, _) => ("unclosed-tag", "lint.unclosed_tag"),
        (TagFault::Stray, Hint::ParagraphAlreadyClosed) => ("stray-end-tag", "lint.stray_p"),
        (TagFault::Stray, Hint::BrEndTag) => ("stray-end-tag", "lint.stray_br"),
        (TagFault::Stray, _) => ("stray-end-tag", "lint.stray_end_tag"),
        (TagFault::Misplaced, Hint::Tolerated) => ("misplaced-tag", "lint.misplaced_tolerated"),
        (TagFault::Misplaced, _) if note.is_end => ("misplaced-tag", "lint.misplaced_end_tag"),
        (TagFault::Misplaced, _) => ("misplaced-tag", "lint.misplaced_tag"),
    };
    let mut total: HashMap<(&str, &str), usize> = HashMap::new();
    for (note, _) in map.tag_notes() {
        *total.entry((rule_and_key(note).0, note.tag.as_str())).or_insert(0) += 1;
    }
    let mut shown: HashMap<(&str, &str), usize> = HashMap::new();
    let mut out = Vec::new();
    for (note, id) in map.tag_notes() {
        let (rule, key) = rule_and_key(note);
        let group = (rule, note.tag.as_str());
        let count = shown.entry(group).or_insert(0);
        *count += 1;
        if *count > SAME_FAULT_SHOWN {
            continue;
        }
        let line = line_of(note.at);
        let mut message = t!(key, tag = note.tag, line = line);
        // El último que se enseña de su grupo dice cuántos más hay.
        if *count == SAME_FAULT_SHOWN && total[&group] > SAME_FAULT_SHOWN {
            message.push_str(&t!("lint.repeated", n = total[&group] - SAME_FAULT_SHOWN));
        }
        out.push(Issue {
            id: *id,
            severity: Severity::Warning,
            category: Category::Validation,
            rule: rule.into(),
            message,
            fix: None,
            line: Some(line),
            pos: Some(note.at),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::Dialect;

    fn rules(html: &str) -> Vec<String> {
        Document::parse(html).lint().into_iter().map(|i| i.rule).collect()
    }

    const GOOD: &str = r#"<!DOCTYPE html><html lang="es"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width"><title>Hola</title></head>
<body><main><h1>Título</h1><h2>Sección</h2><p>Texto con <a href="/x">un enlace claro</a>.</p>
<img src="a.png" alt="Un gato dormido"><label for="n">Nombre</label><input id="n"></main></body></html>"#;

    #[test]
    fn a_well_formed_page_has_no_issues() {
        let issues = Document::parse(GOOD).lint();
        assert!(issues.is_empty(), "{issues:#?}");
    }

    #[test]
    fn reports_document_level_problems_on_a_bare_page() {
        let r = rules("<p>hola</p>");
        for rule in ["doctype", "lang", "title", "charset", "viewport", "h1-missing", "main-missing"] {
            assert!(r.contains(&rule.to_string()), "falta {rule}: {r:?}");
        }
        // Un título vacío cuenta como ausente.
        assert!(rules("<!DOCTYPE html><html lang=es><head><title> </title></head><body></body></html>").contains(&"title".to_string()));
    }

    #[test]
    fn accessibility_errors_come_first_and_point_at_the_element() {
        let d = Document::parse(&GOOD.replace("alt=\"Un gato dormido\"", "").replace("<label for=\"n\">Nombre</label>", ""));
        let issues = d.lint();
        assert_eq!(issues[0].severity, Severity::Error);
        let img = issues.iter().find(|i| i.rule == "img-alt").unwrap();
        assert_eq!(d.tag(img.id.unwrap()).as_deref(), Some("img"));
        let field = issues.iter().find(|i| i.rule == "form-label").unwrap();
        assert_eq!(d.tag(field.id.unwrap()).as_deref(), Some("input"));
        // Orden: ninguna advertencia antes de un error.
        let first_non_error = issues.iter().position(|i| i.severity != Severity::Error).unwrap_or(issues.len());
        assert!(issues[first_non_error..].iter().all(|i| i.severity != Severity::Error));
    }

    #[test]
    fn decorative_images_and_wrapped_labels_are_accepted() {
        let html = GOOD.replace("alt=\"Un gato dormido\"", "alt=\"\"").replace(
            "<label for=\"n\">Nombre</label><input id=\"n\">",
            "<label>Nombre <input></label>",
        );
        assert!(Document::parse(&html).lint().is_empty());
    }

    #[test]
    fn link_and_button_names_are_taken_from_their_content() {
        let r = rules(&GOOD.replace("<p>", "<p><a href=\"/y\"></a><a href=\"/z\"><img src=\"i.png\" alt=\"Inicio\"></a><button></button><button>Enviar</button><a href=\"/q\">aquí</a>"));
        assert_eq!(r.iter().filter(|x| *x == "link-name").count(), 1);
        assert_eq!(r.iter().filter(|x| *x == "button-name").count(), 1);
        assert_eq!(r.iter().filter(|x| *x == "link-vague").count(), 1);
    }

    #[test]
    fn finds_duplicate_ids_heading_jumps_and_extra_h1() {
        let r = rules(&GOOD.replace("<h2>Sección</h2>", "<h3>Salto</h3><h1>Otro</h1><div id=\"a\"></div><div id=\"a\"></div>"));
        assert_eq!(r.iter().filter(|x| *x == "duplicate-id").count(), 1);
        assert!(r.contains(&"heading-skip".to_string()));
        assert!(r.contains(&"h1-multiple".to_string()));
    }

    #[test]
    fn flags_deprecated_markup_and_inline_handlers() {
        let r = rules(&GOOD.replace("<p>", "<center onclick=\"x()\" bgcolor=\"red\">hola</center><p>"));
        for rule in ["deprecated-element", "deprecated-attr", "inline-handler"] {
            assert!(r.contains(&rule.to_string()), "falta {rule}: {r:?}");
        }
    }

    #[test]
    fn small_checks_cover_iframes_tabindex_tables_and_blank_targets() {
        let r = rules(&GOOD.replace("<p>", "<iframe src=\"x\"></iframe><div tabindex=\"3\"></div><table><tr><td>1</td></tr></table><a href=\"/w\" target=\"_blank\">Fuera</a><p>"));
        for rule in ["iframe-title", "tabindex-positive", "table-headers", "target-blank"] {
            assert!(r.contains(&rule.to_string()), "falta {rule}: {r:?}");
        }
        // Una tabla con encabezados no avisa.
        assert!(!rules(&GOOD.replace("<p>", "<table><tr><th>A</th></tr></table><p>")).contains(&"table-headers".to_string()));
    }

    /// Aplica un arreglo como lo hace la aplicación y devuelve el documento resultante.
    fn apply(d: &Document, fix: &Fix) -> Document {
        let saved = d.to_saved_html().html;
        match &fix.action {
            FixAction::SetAttr { id, name, value } => {
                let mut d2 = Document::parse(&saved);
                d2.set_attr(*id, name, value.clone());
                d2
            }
            FixAction::InsertInHead { html } => Document::parse(&d.with_head_prepended(&saved, html).unwrap()),
            FixAction::AddDoctype => Document::parse(&d.with_doctype(&saved).unwrap()),
        }
    }

    #[test]
    fn every_one_click_fix_removes_its_issue_and_what_is_left_has_no_fix() {
        let bad = r##"<html><head></head><body><img src="a.png"><a href="/x" target="_blank" rel="nofollow">Ir</a>
<div tabindex="2">x</div><iframe src="y"></iframe></body></html>"##;
        let mut doc = Document::parse(bad);
        let mut applied = Vec::new();
        for _ in 0..30 {
            let issues = doc.lint();
            let Some(issue) = issues.iter().find(|i| i.fix.is_some()) else { break };
            let fix = issue.fix.clone().unwrap();
            let before = issues.iter().filter(|i| i.rule == issue.rule).count();
            doc = apply(&doc, &fix);
            let after = doc.lint().iter().filter(|i| i.rule == issue.rule).count();
            assert!(after < before, "«{}» no quitó el aviso {}", fix.label, issue.rule);
            applied.push(issue.rule.clone());
        }
        applied.sort();
        for rule in ["charset", "doctype", "iframe-title", "img-alt", "lang", "tabindex-positive", "target-blank", "title", "viewport"] {
            assert!(applied.contains(&rule.to_string()), "nadie arregló {rule}: {applied:?}");
        }
        // Lo que queda son avisos que piden una decisión tuya, no un arreglo mecánico.
        assert!(doc.lint().iter().all(|i| i.fix.is_none()), "{:#?}", doc.lint());
        // El rel que ya había se conserva al añadir noopener.
        let saved = doc.to_saved_html().html;
        assert!(saved.contains("rel=\"nofollow noopener\""), "{saved}");
    }

    #[test]
    fn some_issues_get_no_fix_because_they_need_a_decision() {
        let d = Document::parse(&GOOD.replace("alt=\"Un gato dormido\"", "alt=\"foto.png\"").replace("<h2>Sección</h2>", "<h4>Salto</h4>"));
        for issue in d.lint() {
            assert!(issue.fix.is_none(), "{} no debería tener arreglo", issue.rule);
        }
        // Un botón de imagen sin alt necesita un texto de verdad: no se arregla con un alt vacío.
        let d = Document::parse(&GOOD.replace("<main>", "<main><input type=\"image\" src=\"b.png\">"));
        let issue = d.lint().into_iter().find(|i| i.rule == "img-alt").unwrap();
        assert!(issue.fix.is_none());
    }

    #[test]
    fn adding_to_the_head_keeps_the_original_layout() {
        let html = "<!DOCTYPE html>\n<html lang=\"es\">\n<head>\n  <title>T</title>\n</head>\n<body>\n<p>x</p>\n</body>\n</html>";
        let d = Document::parse(html);
        let new = d.with_head_prepended(html, "<meta charset=\"utf-8\">").unwrap();
        assert_eq!(
            new,
            "<!DOCTYPE html>\n<html lang=\"es\">\n<head>\n  <meta charset=\"utf-8\">\n  <title>T</title>\n</head>\n<body>\n<p>x</p>\n</body>\n</html>"
        );
        // En una línea, se queda en esa línea.
        let compact = "<!DOCTYPE html><html><head><title>T</title></head><body></body></html>";
        let d = Document::parse(compact);
        let new = d.with_head_prepended(compact, "<meta charset=\"utf-8\">").unwrap();
        assert_eq!(new, "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>T</title></head><body></body></html>");
        // Sin <head> escrito pero con <html>: se crea el <head>.
        let no_head = "<!DOCTYPE html><html lang=es><body><p>x</p></body></html>";
        let d = Document::parse(no_head);
        let new = d.with_head_prepended(no_head, "<title>Hola</title>").unwrap();
        assert!(new.contains("<html lang=es><head><title>Hola</title></head><body>"), "{new}");
        // Sin <html> ni <head> escritos, no se adivina.
        let bare = "<p>x</p>";
        assert!(Document::parse(bare).with_head_prepended(bare, "<title>Hola</title>").is_err());
        // Lo que rompería el documento se rechaza.
        let d = Document::parse(html);
        assert!(d.with_head_prepended(html, "</head><p>x").is_err());
    }

    #[test]
    fn the_doctype_goes_first_and_the_rest_is_untouched() {
        let html = "<html lang=\"es\"><head></head><body><p>x</p></body></html>";
        let d = Document::parse(html);
        let new = d.with_doctype(html).unwrap();
        assert_eq!(new, format!("<!DOCTYPE html>\n{html}"));
        assert!(!Document::parse(&new).lint().iter().any(|i| i.rule == "doctype"));
    }

    #[test]
    fn counts_are_per_severity_and_described_in_plain_spanish() {
        assert_eq!(ReviewCounts::of(&Document::parse(GOOD).lint()).describe(), "no problems");
        let bad = Document::parse("<p>hola</p><img src=a.png>").lint();
        let c = ReviewCounts::of(&bad);
        assert_eq!(c.total(), bad.len());
        assert!(c.errors >= 2 && c.warnings >= 1 && c.infos >= 1, "{c:?}");
        assert_eq!(c.errors + c.warnings + c.infos, c.total());
        // Singular y plural, y los ceros no salen.
        assert_eq!(ReviewCounts { errors: 1, warnings: 0, infos: 3 }.describe(), "1 error, 3 suggestions");
        assert_eq!(ReviewCounts { errors: 2, warnings: 1, infos: 0 }.describe(), "2 errors, 1 warning");
        assert_eq!(ReviewCounts::default().describe(), "no problems");
    }

    const S: Dialect = Dialect::Server;

    fn tag_issues(review: &Review) -> Vec<&Issue> {
        review.issues.iter().filter(|i| i.rule.ends_with("-tag")).collect()
    }

    #[test]
    fn a_review_says_the_line_and_the_element() {
        let src = "<!DOCTYPE html>\r\n<html lang=\"es\">\r\n<body>\r\n<p>ñandú</p><div>\r\n</body></html>";
        let doc = Document::parse(src);
        let review = doc.review(None);
        assert_eq!(review.tags, TagCheck::Done);
        let found = tag_issues(&review);
        assert_eq!(found.len(), 1, "{found:?}");
        let i = found[0];
        assert_eq!((i.rule.as_str(), i.line, i.severity), ("unclosed-tag", Some(4), Severity::Warning));
        assert_eq!(i.id, doc.find_tag("div"));
        assert!(src[i.pos.unwrap()..].starts_with("<div>"));
        assert!(i.fix.is_none());
    }

    #[test]
    fn a_stray_end_tag_has_a_line_and_no_element() {
        let src = "<!DOCTYPE html><html lang=\"es\"><body>\n<p>a</p>\n</div>\n</body></html>";
        let review = Document::parse(src).review(None);
        let found = tag_issues(&review);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].rule.as_str(), found[0].id, found[0].line), ("stray-end-tag", None, Some(3)));
        assert!(found[0].message.contains("</div>"), "{}", found[0].message);
    }

    #[test]
    fn repeated_faults_are_summed_up() {
        let cells = "<td><font>x</td>".repeat(100);
        let src = format!("<!DOCTYPE html><html><body><img src=a.png><table><tr>{cells}</tr></table></body></html>");
        let review = Document::parse(&src).review(None);
        let fonts: Vec<&Issue> = review.issues.iter().filter(|i| i.rule == "unclosed-tag").collect();
        assert_eq!(fonts.len(), 20);
        assert!(fonts[19].message.ends_with(&t!("lint.repeated", n = 80)), "{}", fonts[19].message);
        assert!(review.issues.iter().any(|i| i.rule == "img-alt"));
    }

    #[test]
    fn issues_follow_the_order_of_the_file() {
        let src = "<!DOCTYPE html><html lang=es><head><title>t</title></head><body><img src=a.png>\n</div>\n<img src=b.png></body></html>";
        let review = Document::parse(src).review(None);
        let warnings: Vec<usize> = review.issues.iter().filter(|i| i.severity == Severity::Warning).filter_map(|i| i.pos).collect();
        assert!(warnings.windows(2).all(|w| w[0] <= w[1]), "{:?}", review.issues);
        assert!(review.issues.iter().any(|i| i.rule == "stray-end-tag"));
    }

    #[test]
    fn unsaved_edits_are_reviewed_in_the_current_text() {
        let doc = Document::parse("<!DOCTYPE html><html><body><p>a</p></body></html>");
        assert!(tag_issues(&doc.review(None)).is_empty());
        let review = doc.review(Some("<!DOCTYPE html><html><body>\n</div><p>a</p></body></html>"));
        let found = tag_issues(&review);
        assert_eq!(found.iter().map(|i| (i.rule.as_str(), i.line)).collect::<Vec<_>>(), [("stray-end-tag", Some(2))]);
    }

    #[test]
    fn fragments_and_server_code_are_not_judged() {
        let check = |src: &str, d: Dialect| {
            let review = Document::parse_in(src, d).review(None);
            (review.tags, tag_issues(&review).len())
        };
        assert_eq!(check("<div><span>x</div>", Dialect::Html), (TagCheck::Fragment, 0));
        let page = |code: &str| format!("<%@ Page Language=\"C#\" %><!DOCTYPE html><html><body>{code}<div><span>x</div></body></html>");
        assert_eq!(check(&page("<% if (x) { %><p><% } %>"), S), (TagCheck::ServerCode, 0));
        for code in ["<%: x %>", "<%= x %>", "<%# x %>", "<%$ x %>", "<%-- if --%>", ""] {
            assert_eq!(check(&page(code), S), (TagCheck::Done, 1), "{code}");
        }
        let content = "<%@ Page MasterPageFile=\"a.master\" %><asp:Content runat=\"server\" ContentPlaceHolderID=\"m\"><div><span>x</div></asp:Content>";
        assert_eq!(check(content, S), (TagCheck::Fragment, 0));
    }

    fn server_rules(html: &str) -> Vec<String> {
        Document::parse_in(html, S).lint().into_iter().map(|i| i.rule).collect()
    }

    #[test]
    fn server_fragments_get_no_document_issues() {
        let r = server_rules("<%@ Control %><h2>x</h2><img src=a.png>");
        for rule in ["doctype", "lang", "title", "charset", "viewport", "h1-missing", "main-missing"] {
            assert!(!r.contains(&rule.to_string()), "sobra {rule}: {r:?}");
        }
        assert!(r.contains(&"img-alt".to_string()), "{r:?}");
    }

    #[test]
    fn a_full_server_page_is_reviewed_like_html() {
        let r = server_rules("<%@ Page Language=\"C#\" %><!DOCTYPE html><html lang=\"es\"><head></head><body><p>x</p></body></html>");
        assert!(r.contains(&"title".to_string()), "{r:?}");
        assert!(r.contains(&"charset".to_string()), "{r:?}");
        assert!(!r.contains(&"lang".to_string()), "{r:?}");
    }

    #[test]
    fn code_counts_as_content() {
        for html in ["<h1><%: T %></h1>", "<a href=\"x\"><%= N %></a>", "<button><%= B %></button>", "<h1><% Show(); %></h1>"] {
            let r = server_rules(html);
            for rule in ["heading-empty", "link-name", "button-name"] {
                assert!(!r.contains(&rule.to_string()), "{html}: sobra {rule}: {r:?}");
            }
        }
        let r = server_rules("<!DOCTYPE html><html lang=\"es\"><head><title><%: T %></title></head><body></body></html>");
        assert!(!r.contains(&"title".to_string()), "{r:?}");
        // Sin código, un enlace vacío sigue avisando.
        assert!(server_rules("<a href=\"x\"></a>").contains(&"link-name".to_string()));
    }

    #[test]
    fn html_review_is_unchanged() {
        assert!(Document::parse("<h2>x</h2>").lint().iter().any(|i| i.rule == "doctype"));
    }

    #[test]
    fn attributes_with_code_are_not_judged() {
        let a = "<a href=\"x\" target=\"_blank\" rel=\"<%= R %>\">t</a>";
        let img = "<img src=\"a.png\" alt=\"<%= Alt %>\">";
        let page = "<!DOCTYPE html><html lang=\"<%= L %>\"><head></head><body><p>x</p></body></html>";
        let r = server_rules(a);
        assert!(!r.contains(&"target-blank".to_string()), "{r:?}");
        let issues = Document::parse_in(a, S).lint();
        assert!(issues.iter().all(|i| i.fix.is_none() || i.rule != "target-blank"));
        let r = server_rules(img);
        assert!(!r.contains(&"img-alt".to_string()) && !r.contains(&"img-alt-poor".to_string()), "{r:?}");
        let r = server_rules(page);
        assert!(!r.contains(&"lang".to_string()), "{r:?}");
        // En HTML, lo mismo que antes: el valor se lee tal cual.
        assert!(rules(a).contains(&"target-blank".to_string()));
        assert!(!rules(img).contains(&"img-alt".to_string()));
        assert!(!rules(page).contains(&"lang".to_string()));
        // Y sin código en el atributo, en servidor sí avisa.
        assert!(server_rules("<a href=\"x\" target=\"_blank\">t</a>").contains(&"target-blank".to_string()));
    }

    #[test]
    fn an_element_with_code_in_an_attribute_name_is_not_judged_by_what_it_lacks() {
        // Los atributos opacos podrían ser `alt`, `title`, `charset`, `name="viewport"`…
        let r = server_rules("<img <%= Attrs %> src=\"a.png\">");
        assert!(!r.contains(&"img-alt".to_string()), "{r:?}");
        let page = "<!DOCTYPE html><html lang=\"es\"><head><meta <%= M %>><title>T</title></head><body><iframe <%= A %> src=\"x\"></iframe><p>x</p></body></html>";
        let r = server_rules(page);
        for rule in ["charset", "viewport", "iframe-title"] {
            assert!(!r.contains(&rule.to_string()), "sobra {rule}: {r:?}");
        }
        // Ni se ofrece el arreglo que escribiría un `alt` vacío.
        let issues = Document::parse_in("<img <%= Attrs %> src=\"a.png\">", S).lint();
        assert!(issues.iter().all(|i| i.fix.is_none()), "{issues:?}");
        // Lo que no depende de lo que falta sigue avisando, y sin código la regla sigue igual.
        assert!(server_rules("<img <%= A %> alt=\"foto.png\">").contains(&"img-alt-poor".to_string()));
        assert!(server_rules("<img src=\"a.png\">").contains(&"img-alt".to_string()));
        assert!(!server_rules("<a <%= A %>></a>").contains(&"link-name".to_string()));
    }

    #[test]
    fn a_server_comment_is_not_content() {
        let r = server_rules("<a href=\"x\"><%-- nada --%></a>");
        assert!(r.contains(&"link-name".to_string()), "{r:?}");
        let r = server_rules("<h1><%-- nada --%></h1>");
        assert!(r.contains(&"heading-empty".to_string()), "{r:?}");
        // Un bloque de código sí cuenta, también junto a un comentario.
        let r = server_rules("<a href=\"x\"><%-- nada --%><%= N %></a>");
        assert!(!r.contains(&"link-name".to_string()), "{r:?}");
    }

    #[test]
    fn the_doctype_goes_after_the_directives_of_a_server_page() {
        for (src, expected) in [
            ("<%@ Page Language=\"C#\" %>\n<html><body></body></html>", "<%@ Page Language=\"C#\" %>\n<!DOCTYPE html>\n<html><body></body></html>"),
            ("<%@ Page %><%@ Import Namespace=\"X\" %>\r\n<html></html>", "<%@ Page %><%@ Import Namespace=\"X\" %>\r\n<!DOCTYPE html>\n<html></html>"),
            ("<%@ Page %><html></html>", "<%@ Page %><!DOCTYPE html>\n<html></html>"),
            ("<html></html>", "<!DOCTYPE html>\n<html></html>"),
        ] {
            let d = Document::parse_in(src, S);
            let new = d.with_doctype(src).unwrap();
            assert_eq!(new, expected);
            assert!(!Document::parse_in(&new, S).lint().iter().any(|i| i.rule == "doctype"), "{new}");
        }
    }

    #[test]
    fn fixes_offered_in_server_pages_can_be_applied() {
        let frag = "<%@ Control %><img src=\"a.png\"><div tabindex=\"2\">x</div>";
        let page = "<%@ Page %><html><body><p>x</p></body></html>";
        for src in [frag, page] {
            let d = Document::parse_in(src, S);
            for issue in d.lint() {
                match issue.fix.map(|f| f.action) {
                    Some(FixAction::InsertInHead { html }) => {
                        assert!(d.with_head_prepended(src, &html).is_ok(), "{src}: {}", issue.rule);
                    }
                    Some(FixAction::AddDoctype) => assert!(d.with_doctype(src).is_ok(), "{src}"),
                    _ => {}
                }
            }
        }
        // En un fragmento no se ofrece nada que escriba en el `<head>` ni en el doctype.
        let fixes: Vec<_> = Document::parse_in(frag, S).lint().into_iter().filter_map(|i| i.fix).collect();
        assert!(fixes.iter().all(|f| matches!(f.action, FixAction::SetAttr { .. })), "{fixes:?}");
    }

    #[test]
    fn is_robust_on_odd_documents() {
        for html in ["", "<", "<html>", "<svg><title>x</title></svg>", "<a href><b></a>", "<input type=hidden>"] {
            let _ = Document::parse(html).lint();
        }
    }
}
