//! Explica las reparaciones del analizador (`Spans::repairs`): qué etiqueta no se cierra, cuál
//! sobra y cuál está fuera de sitio. Nunca decide si hay un problema (eso lo dice el analizador,
//! que sigue las reglas de los navegadores), solo a qué etiqueta se debe.

use crate::dom::is_void;
use crate::spanparse::{ParsedElem, Spans};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TagFault {
    /// Una etiqueta de inicio a la que le falta su cierre.
    Unclosed,
    /// Un cierre que no corresponde a nada abierto.
    Stray,
    /// Una etiqueta donde HTML no la permite, o cuya causa no se puede atribuir a otra.
    Misplaced,
}

/// Lo que ayuda a entender un aviso.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hint {
    None,
    /// `<div/>`: en HTML la barra no cierra.
    SlashDoesNotClose,
    /// `<p>a<div>b</div></p>`: el `<div>` ya cerró el párrafo.
    ParagraphAlreadyClosed,
    /// `</br>` se lee como `<br>`.
    BrEndTag,
    /// Fuera de sitio, pero el navegador lo acepta tal cual: un `<input type=hidden>` entre las
    /// filas de una tabla, o un `<link>`, `<script>`… entre `</head>` y `<body>` o tras `</body>`.
    Tolerated,
}

/// Lo que el navegador acepta entre `</head>` y `<body>` o tras `</body>`, y pone en su sitio.
const OUTSIDE_OK: [&str; 7] = ["link", "meta", "script", "style", "base", "noscript", "template"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TagNote {
    pub fault: TagFault,
    pub hint: Hint,
    /// Nombre de la etiqueta, en minúsculas.
    pub tag: String,
    /// ¿Es la culpable una etiqueta de cierre?
    pub is_end: bool,
    /// Byte donde empieza la etiqueta culpable.
    pub at: usize,
    /// Índice en `Spans::elems` del elemento que creó.
    pub element: Option<usize>,
    /// Etiqueta donde reparó el analizador; `None`, al final del archivo.
    pub cause: Option<usize>,
}

/// Su cierre se puede omitir: si falta, la culpa es de otra etiqueta.
const OPTIONAL_END: &[&str] = &[
    "p", "li", "dt", "dd", "tr", "td", "th", "thead", "tbody", "tfoot", "colgroup", "caption", "option", "optgroup", "rb",
    "rt", "rtc", "rp", "html", "head", "body",
];

/// Etiquetas de formato: si quedan abiertas, el navegador las vuelve a abrir en el bloque siguiente.
const FORMATTING: &[&str] = &["a", "b", "big", "code", "em", "font", "i", "nobr", "s", "small", "strike", "strong", "tt", "u"];

/// Los elementos «especiales» del estándar: el cierre de una etiqueta que no lo es no los cruza.
const SPECIAL: &[&str] = &[
    "address", "applet", "article", "aside", "blockquote", "body", "button", "caption", "center", "colgroup", "dd",
    "details", "dir", "div", "dl", "dt", "fieldset", "figcaption", "figure", "footer", "form", "frameset", "h1", "h2", "h3",
    "h4", "h5", "h6", "head", "header", "hgroup", "html", "iframe", "li", "listing", "main", "marquee", "menu", "nav",
    "noembed", "noframes", "noscript", "object", "ol", "p", "plaintext", "pre", "script", "search", "section", "select",
    "style", "summary", "table", "tbody", "td", "template", "textarea", "tfoot", "th", "thead", "title", "tr", "ul", "xmp",
];

/// Vacíos que el analizador cierra al leerlos y que `is_void` no cuenta, por obsoletos.
const OLD_VOID: &[&str] = &["frame", "basefont", "bgsound", "keygen"];

const CELLS: &[&str] = &["td", "th", "caption"];
const TABLE_PARTS: &[&str] = &["td", "th", "caption", "tr", "thead", "tbody", "tfoot", "colgroup"];

/// Los cierres de `<body>` y `<html>`: si el navegador los repara, es por algo que sigue abierto.
fn is_root(name: &str) -> bool {
    name.eq_ignore_ascii_case("body") || name.eq_ignore_ascii_case("html")
}

fn is_heading(name: &str) -> bool {
    matches!(name, "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
}

/// ¿Para el cierre `name` de buscar su apertura al llegar a un `open` que no es la suya?
fn stops_at(name: &str, open: &str) -> bool {
    if is_root(name) {
        return false;
    }
    match open {
        "table" => true,
        "td" | "th" | "caption" => !TABLE_PARTS.contains(&name) && name != "table",
        "ul" | "ol" | "menu" => name == "li",
        _ => false,
    }
}

struct Walk<'a> {
    spans: &'a Spans,
    /// Elementos abiertos.
    stack: Vec<usize>,
    /// Etiqueta de inicio de cada elemento.
    start: Vec<Option<usize>>,
    /// Última etiqueta que creó algo dentro de cada elemento.
    last_inside: Vec<usize>,
    /// Etiquetas de formato sin cerrar que el navegador reabre, y en cuántas celdas anidadas.
    reopened: Vec<(&'a str, usize)>,
    /// Inicios que el analizador ignoró o cerró en el acto: su cierre sobra por lo mismo.
    ignored: Vec<&'a str>,
    notes: Vec<TagNote>,
    /// Etiquetas que ya tienen su aviso (el byte donde empiezan).
    noted: HashSet<usize>,
    /// Elementos cuyo cierre llegó fuera de sitio: ya tienen su aviso y no se dicen sin cerrar.
    excused: HashSet<usize>,
}

/// Un aviso por cada fallo, en el orden del texto.
pub(crate) fn tag_notes(spans: &Spans) -> Vec<TagNote> {
    if spans.repairs.iter().all(|r| r.slash) {
        return Vec::new();
    }
    let n = spans.elems.len();
    let mut walk = Walk {
        spans,
        stack: Vec::new(),
        start: vec![None; n],
        last_inside: vec![0; n],
        reopened: Vec::new(),
        ignored: Vec::new(),
        notes: Vec::new(),
        noted: HashSet::new(),
        excused: HashSet::new(),
    };
    for (i, t) in spans.tags.iter().enumerate() {
        let Some(e) = t.element else { continue };
        walk.start[e] = Some(i);
        let mut up = spans.elems[e].placed_in;
        while let Some(p) = up {
            walk.last_inside[p] = i;
            up = spans.elems[p].placed_in;
        }
    }
    let mut repaired = vec![false; spans.tags.len()];
    let mut repaired_at_end = false;
    for r in spans.repairs.iter().filter(|r| !r.slash) {
        match r.tag {
            Some(i) => repaired[i] = true,
            None => repaired_at_end = true,
        }
    }

    // Lo de dentro de un `<template>` no está en el árbol: se salta.
    let mut templates = 0usize;
    for (i, t) in spans.tags.iter().enumerate() {
        let is_template = t.name == "template";
        if templates > 0 {
            match (is_template, t.scan.is_end) {
                (true, false) => templates += 1,
                (true, true) => templates -= 1,
                _ => {}
            }
            if templates == 0 {
                walk.stack.pop();
            }
        } else if t.scan.is_end {
            walk.end_tag(i, repaired[i]);
        } else {
            walk.start_tag(i, repaired[i]);
            templates = usize::from(is_template && t.element.is_some());
        }
    }
    if repaired_at_end {
        let open = std::mem::take(&mut walk.stack);
        walk.unclosed(&open, None);
    }
    let mut notes = walk.notes;
    notes.sort_by_key(|n| n.at);
    notes
}

impl<'a> Walk<'a> {
    fn elem(&self, e: usize) -> &'a ParsedElem {
        &self.spans.elems[e]
    }

    fn is_inside(&self, e: usize, outer: usize) -> bool {
        let mut up = self.elem(e).placed_in;
        while let Some(p) = up {
            if p == outer {
                return true;
            }
            up = self.elem(p).placed_in;
        }
        false
    }

    fn cells(&self) -> usize {
        self.stack.iter().filter(|&&e| CELLS.contains(&self.elem(e).name.as_str())).count()
    }

    fn start_tag(&mut self, i: usize, repaired: bool) {
        let t = &self.spans.tags[i];
        let Some(e) = t.element else {
            if repaired {
                self.ignored.push(&t.name);
                self.misplaced(i);
            }
            return;
        };
        let keep = self.stack.iter().rposition(|&open| self.is_inside(e, open)).map_or(0, |p| p + 1);
        let closed = self.stack.split_off(keep);
        let el = self.elem(e);
        if repaired {
            let blamed = self.unclosed(&closed, Some(i));
            // Un `<form>` entre filas se cierra en el acto: su cierre sobrará.
            let between_rows = |&p: &usize| {
                let open = self.elem(p).name.as_str();
                open == "table" || (TABLE_PARTS.contains(&open) && !CELLS.contains(&open))
            };
            let loose_form = el.name == "form" && self.stack.last().is_some_and(between_rows);
            if loose_form {
                self.ignored.push("form");
            }
            if el.fostered || loose_form || (!blamed && self.reopened.is_empty()) {
                self.misplaced(i);
            }
            if loose_form {
                return;
            }
        }
        let empty = is_void(&el.name) || OLD_VOID.contains(&el.name.as_str()) || (t.scan.self_closing && el.foreign);
        if !empty {
            self.stack.push(e);
        }
    }

    fn end_tag(&mut self, i: usize, repaired: bool) {
        let name = self.spans.tags[i].name.as_str();
        let mut found = None;
        let mut at_table = false;
        for (p, &e) in self.stack.iter().enumerate().rev() {
            let open = self.elem(e).name.as_str();
            if open.eq_ignore_ascii_case(name) || (is_heading(name) && is_heading(open)) {
                found = Some(p);
                break;
            }
            if stops_at(name, open) {
                at_table = matches!(open, "table" | "td" | "th" | "caption");
                break;
            }
        }
        let reopened = self.reopened.iter().rposition(|(tag, _)| *tag == name);
        let Some(p) = found else {
            // Hay uno abierto, pero fuera de la tabla o de la celda: el cierre está fuera de sitio
            // y no se vuelve a culpar a ese elemento de no cerrarse.
            let beyond = self.stack.iter().rposition(|&e| self.elem(e).name.eq_ignore_ascii_case(name)).filter(|_| at_table);
            if let Some(r) = reopened {
                self.reopened.remove(r);
            } else if let Some(b) = beyond.filter(|_| repaired) {
                self.excused.insert(self.stack[b]);
                self.misplaced(i);
            } else if repaired {
                self.stray(i);
            }
            return;
        };
        let special = |e: &usize| SPECIAL.contains(&self.elem(*e).name.as_str());
        let crosses_block = !SPECIAL.contains(&name) && self.stack[p + 1..].iter().any(special);
        if crosses_block || (name == "form" && p + 1 < self.stack.len() && repaired) {
            // El bloque de dentro sigue abierto: solo se cierra el formato (o el formulario).
            if FORMATTING.contains(&name) || name == "form" {
                self.stack.remove(p);
            }
            if repaired {
                self.misplaced(i);
            }
            return;
        }
        let closed = self.stack.split_off(p);
        if repaired && is_root(name) {
            self.unclosed(&closed[1..], Some(i));
        } else if repaired {
            // Un `<h1>` que cierra un `</h2>` es él mismo el que no se cierra.
            let known = self.elem(closed[0]).fostered;
            let own = usize::from(self.elem(closed[0]).name.eq_ignore_ascii_case(name));
            if !self.unclosed(&closed[own..], Some(i)) && self.reopened.is_empty() && !known {
                self.misplaced(i);
            }
        }
        let cells = self.cells();
        self.reopened.retain(|(_, depth)| *depth <= cells);
    }

    /// Avisa de los elementos de `closed` que necesitaban su cierre. `false` si no hay ninguno.
    fn unclosed(&mut self, closed: &[usize], cause: Option<usize>) -> bool {
        let mut any = false;
        let crosses_cell = closed.iter().any(|&e| CELLS.contains(&self.elem(e).name.as_str()));
        for &e in closed {
            let el = self.elem(e);
            let Some(s) = self.start[e].filter(|_| !OPTIONAL_END.contains(&el.name.as_str())) else { continue };
            if self.excused.contains(&e) {
                continue;
            }
            any = true;
            // Siguió recibiendo contenido: no es aquí donde se cerró.
            if let Some(i) = cause.filter(|&i| self.last_inside[e] > i) {
                self.misplaced(i);
                continue;
            }
            if !el.foreign && FORMATTING.contains(&el.name.as_str()) && !crosses_cell {
                self.reopened.push((&el.name, self.cells()));
            }
            let scan = &self.spans.tags[s].scan;
            if !self.noted.insert(scan.start) {
                continue;
            }
            self.notes.push(TagNote {
                fault: TagFault::Unclosed,
                hint: if scan.self_closing && !el.foreign { Hint::SlashDoesNotClose } else { Hint::None },
                tag: el.name.to_ascii_lowercase(),
                is_end: false,
                at: scan.start,
                element: Some(e),
                cause,
            });
        }
        any
    }

    fn stray(&mut self, i: usize) {
        let t = &self.spans.tags[i];
        if let Some(p) = self.ignored.iter().rposition(|tag| *tag == t.name) {
            self.ignored.remove(p);
            return;
        }
        let hint = match t.name.as_str() {
            "p" => Hint::ParagraphAlreadyClosed,
            "br" => Hint::BrEndTag,
            _ => Hint::None,
        };
        self.at_tag(i, TagFault::Stray, hint);
    }

    fn misplaced(&mut self, i: usize) {
        let hint = if self.tolerated(i) { Hint::Tolerated } else { Hint::None };
        self.at_tag(i, TagFault::Misplaced, hint);
    }

    /// ¿Es la etiqueta `i` de las que el navegador acepta donde están? (Se mira antes de abrir su
    /// elemento: lo último abierto es dónde apareció.)
    fn tolerated(&self, i: usize) -> bool {
        let t = &self.spans.tags[i];
        let Some(e) = t.element.filter(|_| !t.scan.is_end) else { return false };
        let el = self.elem(e);
        let top = self.stack.last().map(|&p| self.elem(p).name.as_str());
        // Un `<input>` en una tabla se saca de ella, salvo el oculto, que se queda.
        let hidden_input = el.name == "input" && !el.fostered && top.is_some_and(|n| n == "table" || TABLE_PARTS.contains(&n) && !CELLS.contains(&n));
        hidden_input || (OUTSIDE_OK.contains(&el.name.as_str()) && top.is_none_or(|n| n == "html"))
    }

    /// Un aviso sobre la propia etiqueta en la que se reparó, una sola vez.
    fn at_tag(&mut self, i: usize, fault: TagFault, hint: Hint) {
        let t = &self.spans.tags[i];
        if !self.noted.insert(t.scan.start) {
            return;
        }
        self.notes.push(TagNote {
            fault,
            hint,
            tag: t.name.to_ascii_lowercase(),
            is_end: t.scan.is_end,
            at: t.scan.start,
            element: t.element,
            cause: Some(i),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spanparse::{Repair, parse_spans};

    fn page(body: &str) -> String {
        format!("<!DOCTYPE html><html><head><title>t</title></head><body>{body}</body></html>")
    }

    /// Cada aviso como «Fallo etiqueta pista».
    fn notes_of(src: &str) -> Vec<String> {
        tag_notes(&parse_spans(src).unwrap()).iter().map(|n| format!("{:?} {} {:?}", n.fault, n.tag, n.hint)).collect()
    }

    #[test]
    fn each_repair_is_blamed_on_its_tag() {
        for (body, want) in [
            ("<div><span>x</div>", &["Unclosed span None"][..]),
            ("<div>x", &["Unclosed div None"]),
            ("<section><div class=\"clear\"/>x</section>", &["Unclosed div SlashDoesNotClose"]),
            ("<b><i>x</b>y</i>", &["Unclosed i None"]),
            ("<p>a<div>b</div></p>", &["Stray p ParagraphAlreadyClosed"]),
            ("a</br>b", &["Stray br BrEndTag"]),
            ("<table><tr><td>x</div></td></tr></table>", &["Stray div None"]),
            ("<div><table><tr><td>x</div></td></tr></table></div>", &["Misplaced div None"]),
            ("<table><tr><td>a</td></tr><div>x</div></table>", &["Misplaced div None"]),
            ("<table><tr><td>a</td></tr><div>x</div><tr><td>b</td></tr></table>", &["Misplaced div None"]),
            ("<div><b><i>x</div>", &["Unclosed b None", "Unclosed i None"]),
            // El cierre de una etiqueta de formato no cierra los bloques de dentro.
            ("<b><p>x</b>y</p>", &["Misplaced b None"]),
            ("<b><div>x</b>y</div>", &["Misplaced b None"]),
            ("<span><div>x</span>y</div></span>", &["Misplaced span None"]),
            // El navegador reabre la etiqueta de formato en cada párrafo: es un solo fallo.
            ("<p><font>a<p>b<p>c<p>d", &["Unclosed font None"]),
            ("<p><b>a<p>b</b>", &["Unclosed b None"]),
            ("<table><tr><td><font>a</td><td>b</td></tr></table></div>", &["Unclosed font None", "Stray div None"]),
            ("<h1>a</h2>", &["Unclosed h1 None"]),
            ("<a href=x>a<a href=y>b</a>", &["Unclosed a None"]),
            ("<ul><li>a<ul><li>b</li></li></ul>", &["Unclosed ul None", "Stray li None"]),
            // Con su cierre después, la barra de más no cambia nada.
            ("<div class=\"a\"/>x</div>", &[]),
            // El formulario alrededor de las filas, típico de los sitios antiguos.
            ("<table><form action=x><tr><td>a</td></tr></form></table>", &["Misplaced form None"]),
            ("<form><div>x</form>y</div>", &["Misplaced form None"]),
            // Falta `</table>`: los cierres de `<body>` y `<html>` no tienen la culpa.
            ("<table><tr><td>a\n<p>b</p>", &["Unclosed table None"]),
            ("<select><option>a", &["Unclosed select None"]),
            // Un `</div>` dentro de la tabla que no se cerró: hay un `<div>` abierto, fuera de ella.
            // (El `<p>` de después también queda en la tabla, y el navegador lo saca.)
            ("<div class=wrap>\n<table><tr><td>a</td></tr>\n</div>\n<p>x</p>", &["Unclosed table None", "Misplaced div None", "Misplaced p None"]),
            // El texto suelto en una tabla no es culpa de la etiqueta que lo sigue.
            ("<table>&nbsp;<tr><td>1</td></tr></table>", &[]),
            ("<table><tr><td>1</td></tr>\n.\n</table>", &[]),
        ] {
            let mut got = notes_of(&page(body));
            let mut want: Vec<String> = want.iter().map(|w| w.to_string()).collect();
            got.sort();
            want.sort();
            assert_eq!(got, want, "{body}");
        }
    }

    #[test]
    fn tolerated_tags_say_the_browser_accepts_them() {
        let head = "<!DOCTYPE html><html><head><title>t</title>";
        for (src, want) in [
            (page("<table><input type=hidden name=a><tr><td>x</td></tr></table>"), "Misplaced input Tolerated"),
            (page("<table><input type=text><tr><td>x</td></tr></table>"), "Misplaced input None"),
            (format!("{head}</head><link rel=stylesheet href=a.css><body><p>x</p></body></html>"), "Misplaced link Tolerated"),
            (format!("{head}</head>\n<script>var a;</script>\n<body><p>x</p></body></html>"), "Misplaced script Tolerated"),
            (format!("{head}</head><body><p>x</p></body><script>var a;</script></html>"), "Misplaced script Tolerated"),
            (format!("{head}</head><body><p>x</p></body><div>y</div></html>"), "Misplaced div None"),
        ] {
            assert_eq!(notes_of(&src), [want], "{src}");
        }
    }

    #[test]
    fn correct_pages_get_no_notes() {
        for src in [
            page("<template><div><tr><td>x</template><p>y</p>"),
            "<!DOCTYPE html><html><head><title>t</title></head><frameset cols=\"1,2\"><frame src=a><frame src=b></frameset></html>".into(),
            page("<svg><g><path/></g></svg><math><mi>x</mi></math>"),
            page("<ul><li>a<li>b</ul><dl><dt>a<dd>b<dt>c</dl><p>x<p>y"),
            page("<table><tr><td>1<td>2<tr><td>3</table>"),
            page("<table><thead><tr><th>1<tbody><tr><td>2<tfoot><tr><td>3</table>"),
            page("<select><option>a<option>b</select>"),
            page("<!--[if IE]><div><![endif]--><p>a</p>"),
            page("<basefont size=3><bgsound src=a><p>a</p>"),
            "<!DOCTYPE html><title>t</title><p>hola<div>b</div>".into(),
            "<title>t</title><p>sin doctype".into(),
        ] {
            assert_eq!(notes_of(&src), Vec::<String>::new(), "{src}");
        }
    }

    /// Generador con semilla fija: la prueba da siempre lo mismo.
    struct Random(u64);
    impl Random {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n as u64) as usize
        }
    }

    /// Contenido correcto, con cierres omitidos donde HTML lo permite, en trozos de una etiqueta.
    fn blocks(r: &mut Random, depth: usize, out: &mut Vec<String>) {
        for _ in 0..1 + r.below(3) {
            let optional = |r: &mut Random, close: &str| if r.below(2) == 0 { close.to_string() } else { String::new() };
            match if depth == 0 { 0 } else { r.below(6) } {
                0 => {
                    out.push("<p>".into());
                    let tag = ["b", "i", "font", "span", "a", "em"][r.below(6)];
                    out.extend([format!("<{tag}>"), "x".into(), format!("</{tag}>"), "<br>".into()]);
                    out.push(optional(r, "</p>"));
                }
                1 | 2 => {
                    let tag = ["div", "section", "center", "blockquote"][r.below(4)];
                    out.push(format!("<{tag}>"));
                    blocks(r, depth - 1, out);
                    out.push(format!("</{tag}>"));
                }
                3 => {
                    out.push("<ul>".into());
                    for _ in 0..1 + r.below(3) {
                        out.push("<li>".into());
                        blocks(r, depth - 1, out);
                        out.push(optional(r, "</li>"));
                    }
                    out.push("</ul>".into());
                }
                4 => {
                    out.push("<table>".into());
                    for _ in 0..1 + r.below(2) {
                        out.push("<tr>".into());
                        for _ in 0..1 + r.below(2) {
                            out.push("<td>".into());
                            blocks(r, depth - 1, out);
                            out.push(optional(r, "</td>"));
                        }
                        out.push(optional(r, "</tr>"));
                    }
                    out.push("</table>".into());
                }
                _ => out.extend(["<h2>".into(), "x".into(), "</h2>".into(), "<hr>".into()]),
            }
        }
    }

    #[test]
    fn every_note_comes_from_a_repair_and_every_repair_gets_a_note() {
        let mut r = Random(0x2026_1220);
        let mut faulty = 0;
        for _ in 0..3000 {
            let mut parts = Vec::new();
            blocks(&mut r, 3, &mut parts);
            parts.retain(|p| !p.is_empty());
            let good = page(&parts.concat());
            assert_eq!(notes_of(&good), Vec::<String>::new(), "{good}");

            let tags: Vec<usize> = (0..parts.len()).filter(|&i| parts[i].starts_with('<')).collect();
            let i = tags[r.below(tags.len())];
            match r.below(5) {
                0 => drop(parts.remove(i)),
                1 => parts.insert(i, parts[i].clone()),
                2 => parts.swap(i, tags[r.below(tags.len())]),
                3 => parts.insert(i, ["</div>", "</p>", "</b>", "</td>", "</table>", "</span>"][r.below(6)].into()),
                _ => parts[i] = parts[i].replace('>', "/>"),
            }
            let bad = page(&parts.concat());
            let spans = parse_spans(&bad).unwrap();
            let notes = tag_notes(&spans);
            for n in &notes {
                assert!(spans.repairs.contains(&Repair { tag: n.cause, slash: false }), "{n:?} sin reparación: {bad}");
            }
            if spans.repairs.iter().any(|r| !r.slash) {
                faulty += 1;
                assert!(!notes.is_empty(), "sin aviso: {bad}");
            }
            let mut elements: Vec<usize> = notes.iter().filter_map(|n| n.element).collect();
            elements.sort();
            elements.dedup();
            assert_eq!(elements.len(), notes.iter().filter(|n| n.element.is_some()).count(), "repetidos: {bad}");
        }
        assert!(faulty > 1500, "{faulty}");
    }
}
