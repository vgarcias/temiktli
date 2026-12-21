//! Plantillas con regiones editables. Una plantilla (`Templates/*.dwt` en la carpeta del sitio)
//! es una página normal con marcas en comentarios que delimitan lo que cada página puede
//! cambiar; las páginas creadas desde ella llevan las mismas zonas con otras marcas, y al
//! cambiar la plantilla se reconstruyen conservando lo que cada una tenía en sus regiones.
//!
//! ```text
//! Plantilla: <!-- TemplateBeginEditable name="body" -->…<!-- TemplateEndEditable -->
//! Página:    <!-- InstanceBegin template="/Templates/base.dwt" codeOutsideHTMLIsLocked="false" -->
//!            … <!-- InstanceBeginEditable name="body" -->…<!-- InstanceEndEditable --> …
//!            <!-- InstanceEnd -->
//! ```
//!
//! Todo trabaja sobre el texto, sin leer ni escribir archivos: el shell decide qué páginas
//! actualizar y cómo guardarlas. Las regiones editables no se anidan; un error de marcas se
//! explica en vez de adivinar.
//!
//! También se entienden, como en Dreamweaver, los parámetros (`TemplateParam` →
//! `InstanceParam`), las regiones opcionales (`TemplateBeginIf cond="p"`, que en la página
//! aparecen sin marcas o no aparecen) y las repetibles (`TemplateBeginRepeat` → en la página,
//! `InstanceBeginRepeat` con una `InstanceBeginRepeatEntry` por entrada, cada una con sus
//! editables). Las expresiones que no sean `p`, `!p`, `@@(p)@@` o `@@(_index)@@` no se
//! interpretan: crear o actualizar con ellas se rechaza.

use crate::t;
use std::ops::Range;

/// Carpeta de las plantillas, relativa a la raíz del sitio. No se traduce: es un nombre de
/// carpeta que comparten todas las páginas.
pub const TEMPLATES_DIR: &str = "Templates";
/// Extensión de los archivos de plantilla.
pub const TEMPLATE_EXT: &str = "dwt";

/// Región editable: su nombre, el texto que encierra y desde la marca de inicio hasta el
/// final de la de cierre. Posiciones en bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    pub name: String,
    pub content: Range<usize>,
    pub outer: Range<usize>,
    /// La región repetible en la que está y el índice de su entrada (en una plantilla, 0).
    pub entry: Option<(String, usize)>,
}

/// Qué marcas se leen: las de una plantilla o las de una página creada desde ella.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marks {
    Template,
    Instance,
}

impl Marks {
    fn prefix(self) -> &'static str {
        match self {
            Marks::Template => "Template",
            Marks::Instance => "Instance",
        }
    }
}

/// Resultado de `update_instance`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Updated {
    pub html: String,
    /// Regiones de la página con contenido que la plantilla ya no tiene: ese contenido se
    /// pierde, y quien llama debería avisar antes de guardar.
    pub dropped: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Mark {
    Begin(Option<String>),
    End,
    /// `InstanceBegin template="…"`, la marca de página creada desde una plantilla.
    PageBegin(Option<String>),
    PageEnd,
    /// `TemplateParam`/`InstanceParam`: nombre, tipo y valor.
    Param { name: String, kind: String, value: String },
    /// `TemplateBeginIf cond="…"` (solo en plantillas).
    IfBegin(String),
    IfEnd,
    RepeatBegin(Option<String>),
    RepeatEnd,
    /// `InstanceBeginRepeatEntry` (solo en páginas).
    EntryBegin,
    EntryEnd,
    /// Una marca de lógica que no se interpreta (`TemplateBeginMultipleIf`, `TemplateExpr`…),
    /// con su texto.
    Unsupported(String),
}

/// Marcas reconocidas en los comentarios del texto, en orden.
fn scan_marks(text: &str, marks: Marks) -> Vec<(Range<usize>, Mark)> {
    let p = marks.prefix();
    let begin = format!("{p}BeginEditable");
    let end = format!("{p}EndEditable");
    let param = format!("{p}Param");
    let repeat_begin = format!("{p}BeginRepeat");
    let repeat_end = format!("{p}EndRepeat");
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(rel) = text[from..].find("<!--") {
        let start = from + rel;
        let Some(len) = text[start + 4..].find("-->") else { break };
        let stop = start + 4 + len + 3;
        let inner = text[start + 4..stop - 3].trim();
        let word_end = inner.find(char::is_whitespace).unwrap_or(inner.len());
        let (word, rest) = inner.split_at(word_end);
        let mark = if word == begin {
            Some(Mark::Begin(attr_value(rest, "name")))
        } else if word == end {
            Some(Mark::End)
        } else if marks == Marks::Instance && word == "InstanceBegin" {
            Some(Mark::PageBegin(attr_value(rest, "template")))
        } else if marks == Marks::Instance && word == "InstanceEnd" {
            Some(Mark::PageEnd)
        } else if word == param {
            Some(Mark::Param {
                name: attr_value(rest, "name").unwrap_or_default(),
                kind: attr_value(rest, "type").unwrap_or_default(),
                value: attr_value(rest, "value").unwrap_or_default(),
            })
        } else if word == repeat_begin {
            Some(Mark::RepeatBegin(attr_value(rest, "name")))
        } else if word == repeat_end {
            Some(Mark::RepeatEnd)
        } else if marks == Marks::Instance && word == "InstanceBeginRepeatEntry" {
            Some(Mark::EntryBegin)
        } else if marks == Marks::Instance && word == "InstanceEndRepeatEntry" {
            Some(Mark::EntryEnd)
        } else if marks == Marks::Template && word == "TemplateBeginIf" {
            Some(Mark::IfBegin(attr_value(rest, "cond").unwrap_or_default()))
        } else if marks == Marks::Template && word == "TemplateEndIf" {
            Some(Mark::IfEnd)
        } else if marks == Marks::Template
            && matches!(word, "TemplateBeginMultipleIf" | "TemplateEndMultipleIf" | "TemplateBeginIfClause" | "TemplateEndIfClause" | "TemplateExpr")
        {
            Some(Mark::Unsupported(text[start..stop].to_string()))
        } else {
            None
        };
        if let Some(m) = mark {
            out.push((start..stop, m));
        }
        from = stop;
    }
    out
}

/// Valor de `name="…"` (o con comillas simples) dentro del texto de una marca.
fn attr_value(rest: &str, name: &str) -> Option<String> {
    let mut search = rest;
    while let Some(p) = search.find(name) {
        let before_ok = p == 0 || search[..p].ends_with(char::is_whitespace);
        let after = search[p + name.len()..].trim_start();
        if before_ok && let Some(v) = after.strip_prefix('=') {
            let v = v.trim_start();
            let q = v.chars().next().filter(|c| *c == '"' || *c == '\'')?;
            let end = v[1..].find(q)?;
            return Some(v[1..1 + end].to_string());
        }
        search = &search[p + name.len()..];
    }
    None
}

/// Regiones editables del texto. Error (ya traducido) si las marcas no cuadran: una región
/// sin cerrar, un cierre suelto, regiones anidadas o dos con el mismo nombre.
/// Las regiones repetibles y opcionales pueden contener editables; las opcionales se anidan
/// entre sí y con las repetibles, pero una repetible no va dentro de otra ni una editable
/// contiene ninguna de ellas. El nombre de una editable solo se repite entre entradas de la
/// misma repetible (una vez por entrada). Los parámetros van fuera de las editables y no se
/// repiten.
pub fn regions(text: &str, marks: Marks) -> Result<Vec<Region>, String> {
    enum Open {
        Editable(String, Range<usize>),
        If,
        Repeat(String),
        Entry,
    }
    let mut out: Vec<Region> = Vec::new();
    let mut stack: Vec<Open> = Vec::new();
    let mut repeats: Vec<String> = Vec::new();
    // Entrada abierta de cada repetible (índice) y nombres vistos en la entrada actual.
    let mut entry: Option<(String, usize)> = None;
    let mut entries_seen: usize = 0;
    let mut params: Vec<String> = Vec::new();
    let in_editable = |stack: &[Open]| stack.iter().any(|o| matches!(o, Open::Editable(..)));
    let current_repeat = |stack: &[Open]| {
        stack.iter().rev().find_map(|o| match o {
            Open::Repeat(n) => Some(n.clone()),
            _ => None,
        })
    };
    for (range, mark) in scan_marks(text, marks) {
        match mark {
            Mark::Begin(name) => {
                let name = name.filter(|n| !n.trim().is_empty()).ok_or_else(|| t("template.region_without_name"))?;
                if in_editable(&stack) {
                    return Err(t!("template.nested_region", name = name));
                }
                let here = match marks {
                    Marks::Template => current_repeat(&stack).map(|r| (r, 0)),
                    Marks::Instance => entry.clone(),
                };
                // Mismo nombre: solo en otra entrada de la misma repetible.
                let clash = out.iter().any(|r| {
                    r.name == name
                        && match (&r.entry, &here) {
                            (Some((ra, ia)), Some((rb, ib))) => ra != rb || ia == ib,
                            _ => true,
                        }
                });
                if clash {
                    return Err(t!("template.duplicate_region", name = name));
                }
                stack.push(Open::Editable(name, range));
            }
            Mark::End => match stack.pop() {
                Some(Open::Editable(name, begin)) => {
                    let here = match marks {
                        Marks::Template => current_repeat(&stack).map(|r| (r, 0)),
                        Marks::Instance => entry.clone(),
                    };
                    out.push(Region { name, content: begin.end..range.start, outer: begin.start..range.end, entry: here });
                }
                Some(_) => return Err(t("template.crossed_marks")),
                None => return Err(t("template.end_without_begin")),
            },
            Mark::IfBegin(_) => {
                if in_editable(&stack) {
                    return Err(t("template.crossed_marks"));
                }
                stack.push(Open::If);
            }
            Mark::IfEnd => match stack.pop() {
                Some(Open::If) => {}
                Some(_) => return Err(t("template.crossed_marks")),
                None => return Err(t("template.end_without_begin")),
            },
            Mark::RepeatBegin(name) => {
                let name = name.filter(|n| !n.trim().is_empty()).ok_or_else(|| t("template.region_without_name"))?;
                if in_editable(&stack) {
                    return Err(t("template.crossed_marks"));
                }
                if current_repeat(&stack).is_some() {
                    return Err(t!("template.nested_repeat", name = name));
                }
                if repeats.contains(&name) {
                    return Err(t!("template.duplicate_repeat", name = name));
                }
                repeats.push(name.clone());
                entries_seen = 0;
                stack.push(Open::Repeat(name));
            }
            Mark::RepeatEnd => match stack.pop() {
                Some(Open::Repeat(_)) => {}
                Some(Open::Entry) => {
                    let name = current_repeat(&stack).unwrap_or_default();
                    return Err(t!("template.unclosed_repeat", name = name));
                }
                Some(_) => return Err(t("template.crossed_marks")),
                None => return Err(t("template.end_without_begin")),
            },
            Mark::EntryBegin => match (stack.last(), current_repeat(&stack)) {
                (Some(Open::Repeat(_)), Some(r)) => {
                    entry = Some((r, entries_seen));
                    entries_seen += 1;
                    stack.push(Open::Entry);
                }
                _ => return Err(t("template.entry_outside_repeat")),
            },
            Mark::EntryEnd => match stack.pop() {
                Some(Open::Entry) => entry = None,
                Some(Open::Editable(..)) | Some(Open::If) => return Err(t("template.crossed_marks")),
                _ => return Err(t("template.entry_outside_repeat")),
            },
            Mark::Param { name, .. } => {
                if in_editable(&stack) {
                    return Err(t!("template.param_in_region", name = name));
                }
                if params.contains(&name) {
                    return Err(t!("template.duplicate_param", name = name));
                }
                params.push(name);
            }
            Mark::PageBegin(_) | Mark::PageEnd | Mark::Unsupported(_) => {}
        }
    }
    match stack.pop() {
        Some(Open::Editable(name, _)) => Err(t!("template.unclosed_region", name = name)),
        Some(Open::If) => Err(t("template.unclosed_if")),
        Some(Open::Repeat(name)) => Err(t!("template.unclosed_repeat", name = name)),
        Some(Open::Entry) => Err(t!("template.unclosed_repeat", name = current_repeat(&stack).unwrap_or_default())),
        None => Ok(out),
    }
}

/// ¿Tiene la página marcas que `make_template` no puede deshacer (parámetros o repetibles)?
fn has_instance_logic(page: &str) -> bool {
    scan_marks(page, Marks::Instance)
        .iter()
        .any(|(_, m)| matches!(m, Mark::Param { .. } | Mark::RepeatBegin(_) | Mark::EntryBegin))
}

/// Ruta de la plantilla de la que sale la página (`/Templates/base.dwt`), si es una.
pub fn template_of(page: &str) -> Option<String> {
    scan_marks(page, Marks::Instance).into_iter().find_map(|(_, m)| match m {
        Mark::PageBegin(path) => path,
        _ => None,
    })
}

/// Lo que la plantilla fija en una página creada desde ella: el texto sin el contenido de sus
/// regiones (las marcas se quedan) y sin espacios en blanco, para que reindentar o partir
/// líneas no cuente como cambio (añadir o quitar solo espacios fuera de las regiones tampoco). `None` si no es una página de plantilla o si sus marcas
/// no cuadran: entonces no hay nada bloqueado.
pub fn locked_text(page: &str) -> Option<String> {
    template_of(page)?;
    let regions = regions(page, Marks::Instance).ok()?;
    let mut fixed = String::with_capacity(page.len());
    let mut cur = 0;
    for r in &regions {
        fixed.push_str(&page[cur..r.content.start]);
        cur = r.content.end;
    }
    fixed.push_str(&page[cur..]);
    Some(fixed.split_whitespace().collect())
}

/// ¿Cambia `after` algo de lo que la plantilla fija en `before`? Romper las marcas, o
/// quitarlas, también cuenta.
pub fn changes_locked_text(before: &str, after: &str) -> bool {
    locked_text(before).is_some_and(|b| locked_text(after).as_deref() != Some(b.as_str()))
}

fn begin_mark(marks: Marks, name: &str) -> String {
    format!("<!-- {}BeginEditable name=\"{name}\" -->", marks.prefix())
}

fn end_mark(marks: Marks) -> String {
    format!("<!-- {}EndEditable -->", marks.prefix())
}

/// Busca `<tag` (sin distinguir mayúsculas) seguido de espacio, `>` o `/`, desde el final si
/// `last`. Devuelve dónde empieza.
fn find_tag(text: &str, tag: &str, last: bool) -> Option<usize> {
    let lower = text.to_ascii_lowercase();
    let pat = format!("<{tag}");
    let ok = |p: usize| matches!(lower.as_bytes().get(p + pat.len()), Some(b'>' | b'/' | b' ' | b'\t' | b'\r' | b'\n'));
    if last {
        lower.rmatch_indices(&pat).map(|(p, _)| p).find(|&p| ok(p))
    } else {
        lower.match_indices(&pat).map(|(p, _)| p).find(|&p| ok(p))
    }
}

/// Posición justo después del `>` de la etiqueta que empieza en `at`.
fn after_open_tag(text: &str, at: usize) -> Option<usize> {
    text[at..].find('>').map(|p| at + p + 1)
}

fn eol_of(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// Convierte una página en plantilla:
/// - si ya tiene regiones de plantilla, la deja igual;
/// - si es una página creada desde otra plantilla, cambia sus marcas a las de plantilla;
/// - si no, hace editable todo el `<body>`, el `<title>` y un hueco al final del `<head>`
///   para que cada página pueda añadir sus propias etiquetas allí.
pub fn make_template(page: &str) -> Result<String, String> {
    if has_instance_logic(page) {
        return Err(t("template.instance_has_logic"));
    }
    if !regions(page, Marks::Template)?.is_empty() {
        return Ok(page.to_string());
    }
    let instance = scan_marks(page, Marks::Instance);
    if !instance.is_empty() {
        regions(page, Marks::Instance)?;
        let mut out = String::with_capacity(page.len());
        let mut last = 0;
        for (range, mark) in instance {
            out.push_str(&page[last..range.start]);
            match mark {
                Mark::Begin(name) => out.push_str(&begin_mark(Marks::Template, &name.unwrap_or_default())),
                Mark::End => out.push_str(&end_mark(Marks::Template)),
                // `has_instance_logic` ya rechazó las demás.
                _ => {}
            }
            last = range.end;
        }
        out.push_str(&page[last..]);
        return Ok(out);
    }

    let body = find_tag(page, "body", false).ok_or_else(|| t("template.no_body"))?;
    let body_in = after_open_tag(page, body).ok_or_else(|| t("template.no_body"))?;
    let body_close = find_tag(page, "/body", true).filter(|&c| c >= body_in).ok_or_else(|| t("template.no_body"))?;
    // Inserciones (posición, texto), aplicadas de atrás hacia delante.
    let mut edits: Vec<(usize, String)> = vec![
        (body_in, begin_mark(Marks::Template, "body")),
        (body_close, end_mark(Marks::Template)),
    ];
    let head_close = find_tag(page, "/head", false).filter(|&h| h < body);
    if let Some(title) = find_tag(page, "title", false).filter(|&p| head_close.is_some_and(|h| p < h))
        && let Some(close) = find_tag(&page[title..], "/title", false).map(|c| title + c)
        && let Some(title_end) = after_open_tag(page, close)
    {
        edits.push((title, begin_mark(Marks::Template, "doctitle")));
        edits.push((title_end, end_mark(Marks::Template)));
    }
    if let Some(h) = head_close {
        let region = format!("{}{}", begin_mark(Marks::Template, "head"), end_mark(Marks::Template));
        // Si `</head>` empieza su línea, la región va en una línea propia con la misma sangría.
        let line_start = page[..h].rfind('\n').map_or(0, |p| p + 1);
        let indent = &page[line_start..h];
        if indent.trim().is_empty() {
            edits.push((line_start, format!("{indent}{region}{}", eol_of(page))));
        } else {
            edits.push((h, region));
        }
    }
    edits.sort_by_key(|(at, _)| *at);
    let mut out = page.to_string();
    for (at, text) in edits.into_iter().rev() {
        out.insert_str(at, &text);
    }
    regions(&out, Marks::Template)?;
    Ok(out)
}

/// Convierte el trozo `range` de una plantilla en la región editable `name`. Error (traducido)
/// si el nombre no vale (vacío, con comillas, `<`, `>` o `--`) o si la región quedaría dentro
/// de otra, cortaría una o repetiría un nombre.
pub fn wrap_in_region(template: &str, range: Range<usize>, name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || name.contains(['"', '<', '>']) || name.contains("--") {
        return Err(t("template.bad_name"));
    }
    if range.start > range.end || !template.is_char_boundary(range.start) || !template.is_char_boundary(range.end) {
        return Err(t("template.bad_name"));
    }
    let mut out = String::with_capacity(template.len() + 80);
    out.push_str(&template[..range.start]);
    out.push_str(&begin_mark(Marks::Template, name));
    out.push_str(&template[range.clone()]);
    out.push_str(&end_mark(Marks::Template));
    out.push_str(&template[range.end..]);
    regions(&out, Marks::Template)?;
    Ok(out)
}

/// Texto de una página nueva hecha desde la plantilla `template`, que está en `template_rel`
/// (ruta desde la raíz del sitio, p. ej. `/Templates/base.dwt`).
///
/// Los enlaces relativos se copian tal cual: si la página no está en la misma carpeta que la
/// plantilla, quien llama debe reescribirlos.
pub fn instance_from_template(template: &str, template_rel: &str) -> Result<String, String> {
    if template_rel.trim().is_empty() || template_rel.contains(['"', '<', '>']) || template_rel.contains("--") {
        return Err(t!("template.bad_path", path = template_rel));
    }
    let found = regions(template, Marks::Template)?;
    if found.is_empty() {
        return Err(t("template.no_regions"));
    }
    let mut out = String::with_capacity(template.len() + 160);
    let mut last = 0;
    for r in &found {
        out.push_str(&template[last..r.outer.start]);
        out.push_str(&begin_mark(Marks::Instance, &r.name));
        out.push_str(&template[r.content.clone()]);
        out.push_str(&end_mark(Marks::Instance));
        last = r.outer.end;
    }
    out.push_str(&template[last..]);

    let begin = format!("<!-- InstanceBegin template=\"{template_rel}\" codeOutsideHTMLIsLocked=\"false\" -->");
    let end = "<!-- InstanceEnd -->";
    match find_tag(&out, "/html", true) {
        Some(p) => out.insert_str(p, end),
        None => out.push_str(end),
    }
    match find_tag(&out, "html", false).and_then(|p| after_open_tag(&out, p)) {
        Some(p) => out.insert_str(p, &begin),
        None => out.insert_str(0, &begin),
    }
    Ok(out)
}

/// Reconstruye `page` desde la versión actual de su plantilla, conservando lo que la página
/// tenía en cada región que sigue existiendo. Las regiones nuevas toman el contenido de la
/// plantilla.
pub fn update_instance(template: &str, template_rel: &str, page: &str) -> Result<Updated, String> {
    if template_of(page).is_none() {
        return Err(t("template.not_instance"));
    }
    let mine = regions(page, Marks::Instance)?;
    let mut html = instance_from_template(template, template_rel)?;
    let fresh = regions(&html, Marks::Instance)?;
    for r in fresh.iter().rev() {
        if let Some(m) = mine.iter().find(|m| m.name == r.name) {
            html.replace_range(r.content.clone(), &page[m.content.clone()]);
        }
    }
    let dropped = mine
        .iter()
        .filter(|m| !fresh.iter().any(|r| r.name == m.name) && !page[m.content.clone()].trim().is_empty())
        .map(|m| m.name.clone())
        .collect();
    Ok(Updated { html, dropped })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TPL: &str = "<!DOCTYPE html>\n<html lang=\"es\">\n<head>\n\
        <!-- TemplateBeginEditable name=\"doctitle\" --><title>Sitio</title><!-- TemplateEndEditable -->\n\
        </head>\n<body>\n<h1>Cabecera</h1>\n\
        <!-- TemplateBeginEditable name=\"main\" --><p>Texto</p><!-- TemplateEndEditable -->\n\
        <footer>Pie</footer>\n</body>\n</html>\n";
    const REL: &str = "/Templates/base.dwt";

    fn names(rs: &[Region]) -> Vec<&str> {
        rs.iter().map(|r| r.name.as_str()).collect()
    }

    #[test]
    fn finds_regions_with_their_content() {
        let rs = regions(TPL, Marks::Template).unwrap();
        assert_eq!(names(&rs), ["doctitle", "main"]);
        assert_eq!(&TPL[rs[1].content.clone()], "<p>Texto</p>");
        assert!(TPL[rs[1].outer.clone()].starts_with("<!-- TemplateBeginEditable"));
        assert!(TPL[rs[1].outer.clone()].ends_with("<!-- TemplateEndEditable -->"));
        // Las marcas de página no son de plantilla.
        assert!(regions(TPL, Marks::Instance).unwrap().is_empty());
    }

    #[test]
    fn tolerates_spacing_and_single_quotes_in_marks() {
        let text = "<!--TemplateBeginEditable   name='a'-->x<!--   TemplateEndEditable-->";
        let rs = regions(text, Marks::Template).unwrap();
        assert_eq!(names(&rs), ["a"]);
        assert_eq!(&text[rs[0].content.clone()], "x");
        // Otros comentarios no cuentan.
        assert!(regions("<!-- nota --><!-- TemplateBeginEditableX -->", Marks::Template).unwrap().is_empty());
    }

    #[test]
    fn explains_broken_marks() {
        let open = "<!-- TemplateBeginEditable name=\"a\" -->x";
        assert!(regions(open, Marks::Template).unwrap_err().contains('a'));
        assert!(regions("x<!-- TemplateEndEditable -->", Marks::Template).is_err());
        let nested = "<!-- TemplateBeginEditable name=\"a\" --><!-- TemplateBeginEditable name=\"b\" -->\
                      <!-- TemplateEndEditable --><!-- TemplateEndEditable -->";
        assert!(regions(nested, Marks::Template).unwrap_err().contains('b'));
        let twice = "<!-- TemplateBeginEditable name=\"a\" --><!-- TemplateEndEditable -->\
                     <!-- TemplateBeginEditable name=\"a\" --><!-- TemplateEndEditable -->";
        assert!(regions(twice, Marks::Template).is_err());
        assert!(regions("<!-- TemplateBeginEditable --><!-- TemplateEndEditable -->", Marks::Template).is_err());
        // Los mensajes vienen traducidos, nunca como `[clave]`.
        assert!(!regions(open, Marks::Template).unwrap_err().starts_with('['));
    }

    #[test]
    fn a_page_made_from_a_template_points_back_to_it() {
        let page = instance_from_template(TPL, REL).unwrap();
        assert_eq!(template_of(&page).as_deref(), Some(REL));
        assert_eq!(names(&regions(&page, Marks::Instance).unwrap()), ["doctitle", "main"]);
        assert!(regions(&page, Marks::Template).unwrap().is_empty());
        // La marca de página va dentro de <html> y su cierre antes de </html>.
        assert!(page.contains("<html lang=\"es\"><!-- InstanceBegin template=\"/Templates/base.dwt\""));
        assert!(page.contains("<!-- InstanceEnd --></html>"));
        // Lo de fuera de las regiones no cambia.
        assert!(page.contains("<h1>Cabecera</h1>") && page.contains("<footer>Pie</footer>"));
        assert_eq!(template_of(TPL), None);
    }

    #[test]
    fn refuses_templates_without_regions_and_odd_paths() {
        assert!(instance_from_template("<html><body>x</body></html>", REL).is_err());
        assert!(instance_from_template(TPL, "").is_err());
        assert!(instance_from_template(TPL, "/a\" onload=\"x").is_err());
        assert!(instance_from_template(TPL, "/a--b.dwt").is_err());
        // Sin <html>, las marcas van al principio y al final.
        let bare = "<!-- TemplateBeginEditable name=\"a\" -->x<!-- TemplateEndEditable -->";
        let page = instance_from_template(bare, REL).unwrap();
        assert!(page.starts_with("<!-- InstanceBegin") && page.ends_with("<!-- InstanceEnd -->"));
    }

    #[test]
    fn updating_keeps_the_page_content_and_takes_the_new_layout() {
        let page = instance_from_template(TPL, REL)
            .unwrap()
            .replace("<p>Texto</p>", "<p>Mi contenido con $1 y \\n</p>")
            .replace("<title>Sitio</title>", "<title>Contacto</title>");
        let new_tpl = TPL.replace("<h1>Cabecera</h1>", "<h1>Cabecera nueva</h1>");
        let up = update_instance(&new_tpl, REL, &page).unwrap();
        assert!(up.html.contains("Cabecera nueva"));
        assert!(up.html.contains("<p>Mi contenido con $1 y \\n</p>"));
        assert!(up.html.contains("<title>Contacto</title>"));
        assert!(up.dropped.is_empty());
        // Actualizar dos veces da lo mismo.
        assert_eq!(update_instance(&new_tpl, REL, &up.html).unwrap().html, up.html);
    }

    #[test]
    fn updating_reports_content_of_regions_the_template_no_longer_has() {
        let page = instance_from_template(TPL, REL).unwrap();
        let renamed = TPL.replace("name=\"main\"", "name=\"contenido\"");
        let up = update_instance(&renamed, REL, &page).unwrap();
        assert_eq!(up.dropped, ["main"]);
        // La región nueva trae el contenido de la plantilla.
        let rs = regions(&up.html, Marks::Instance).unwrap();
        assert_eq!(&up.html[rs[1].content.clone()], "<p>Texto</p>");
        // Una página que no viene de una plantilla no se actualiza.
        assert!(update_instance(TPL, REL, "<html><body></body></html>").is_err());
    }

    #[test]
    fn makes_a_template_from_a_plain_page() {
        let page = "<!DOCTYPE html>\r\n<html>\r\n<HEAD>\r\n  <title>Inicio</title>\r\n  </head>\r\n\
                    <body class=\"x\">\r\n<p>Hola</p>\r\n</BODY>\r\n</html>\r\n";
        let tpl = make_template(page).unwrap();
        let rs = regions(&tpl, Marks::Template).unwrap();
        assert_eq!(names(&rs), ["doctitle", "head", "body"]);
        assert_eq!(&tpl[rs[0].content.clone()], "<title>Inicio</title>");
        assert_eq!(&tpl[rs[2].content.clone()], "\r\n<p>Hola</p>\r\n");
        // La región del head va en su propia línea, con la sangría de </head> y el mismo fin de línea.
        assert!(tpl.contains("\r\n  <!-- TemplateBeginEditable name=\"head\" --><!-- TemplateEndEditable -->\r\n  </head>"));
        // Lo que ya es plantilla no cambia, y una página sin body no puede serlo.
        assert_eq!(make_template(&tpl).unwrap(), tpl);
        assert!(make_template("<p>suelto</p>").is_err());
        // Con <bodyx> no se confunde.
        assert!(make_template("<bodyx>a</bodyx>").is_err());
    }

    #[test]
    fn wraps_a_piece_of_a_template_in_a_new_region() {
        let at = TPL.find("<footer>").unwrap();
        let end = TPL.find("</footer>").unwrap() + "</footer>".len();
        let out = wrap_in_region(TPL, at..end, " pie ").unwrap();
        let rs = regions(&out, Marks::Template).unwrap();
        assert_eq!(names(&rs), ["doctitle", "main", "pie"]);
        assert_eq!(&out[rs[2].content.clone()], "<footer>Pie</footer>");
        // Nombres que romperían el comentario, repetidos o regiones dentro de otra: no.
        assert!(wrap_in_region(TPL, at..end, "").is_err());
        assert!(wrap_in_region(TPL, at..end, "a\"b").is_err());
        assert!(wrap_in_region(TPL, at..end, "a--b").is_err());
        assert!(wrap_in_region(TPL, at..end, "main").is_err());
        let inside = TPL.find("<p>Texto</p>").unwrap();
        assert!(wrap_in_region(TPL, inside..inside + 3, "otra").is_err());
        assert!(wrap_in_region(TPL, end..at, "x").is_err());
    }

    #[test]
    fn a_page_from_a_template_becomes_a_template_again() {
        let page = instance_from_template(TPL, REL).unwrap();
        let back = make_template(&page).unwrap();
        assert_eq!(back, TPL);
    }

    const PAGE: &str = "<!-- InstanceBegin template=\"/Templates/b.dwt\" --><html><body><nav>Menú</nav>\
        <!-- InstanceBeginEditable name=\"body\" --><p>Hola</p><!-- InstanceEndEditable --></body></html><!-- InstanceEnd -->";

    #[test]
    fn editing_inside_a_region_is_allowed() {
        assert!(!changes_locked_text(PAGE, &PAGE.replace("<p>Hola</p>", "<p>Adiós</p><p>2</p>")));
    }

    #[test]
    fn editing_outside_a_region_is_a_change() {
        assert!(changes_locked_text(PAGE, &PAGE.replace("Menú", "Otro")));
        assert!(changes_locked_text(PAGE, &PAGE.replace("<nav>", "<nav class=\"x\">")));
        // Quitar la marca de página también cuenta.
        assert!(changes_locked_text(PAGE, &PAGE.replace("<!-- InstanceEnd -->", "")));
    }

    #[test]
    fn breaking_the_marks_is_a_change() {
        assert!(changes_locked_text(PAGE, &PAGE.replace("<!-- InstanceEndEditable -->", "")));
    }

    #[test]
    fn whitespace_outside_regions_is_not_a_change() {
        assert!(!changes_locked_text(PAGE, &PAGE.replace("<body><nav>", "<body>\n  <nav>")));
    }

    #[test]
    fn broken_marks_do_not_lock() {
        let broken = PAGE.replace("<!-- InstanceEndEditable -->", "");
        assert_eq!(locked_text(&broken), None);
        assert!(!changes_locked_text(&broken, &broken.replace("Menú", "Otro")));
    }

    #[test]
    fn pages_without_template_are_not_locked() {
        assert_eq!(locked_text("<p>a</p>"), None);
        assert!(!changes_locked_text("<p>a</p>", "<p>b</p>"));
        // Una plantilla tampoco: se edita entera.
        assert!(!changes_locked_text(TPL, &TPL.replace("Cabecera", "Otra")));
    }

    // ---------- Regiones opcionales, repetibles y parámetros (Fase 29) ----------

    /// Una página como las que hace Dreamweaver: un parámetro y una repetible con dos entradas
    /// que repiten el nombre de su editable.
    const DW_PAGE: &str = "<!DOCTYPE html>\n<html><!-- InstanceBegin template=\"/Templates/l.dwt\" codeOutsideHTMLIsLocked=\"false\" -->\n\
        <head>\n<!-- InstanceParam name=\"lateral\" type=\"boolean\" value=\"false\" -->\n</head>\n<body>\n<table>\n\
        <!-- InstanceBeginRepeat name=\"filas\" --><!-- InstanceBeginRepeatEntry -->\n\
        <tr><td><!-- InstanceBeginEditable name=\"celda\" -->uno<!-- InstanceEndEditable --></td></tr>\n\
        <!-- InstanceEndRepeatEntry --><!-- InstanceBeginRepeatEntry -->\n\
        <tr><td><!-- InstanceBeginEditable name=\"celda\" -->dos<!-- InstanceEndEditable --></td></tr>\n\
        <!-- InstanceEndRepeatEntry --><!-- InstanceEndRepeat -->\n</table>\n\
        <!-- InstanceBeginEditable name=\"main\" --><p>Hola</p><!-- InstanceEndEditable -->\n</body>\n<!-- InstanceEnd --></html>\n";

    fn err(text: &str, marks: Marks) -> String {
        regions(text, marks).unwrap_err()
    }

    #[test]
    fn a_repeat_repeats_its_region_names_once_per_entry() {
        let rs = regions(DW_PAGE, Marks::Instance).unwrap();
        assert_eq!(names(&rs), ["celda", "celda", "main"]);
        assert_eq!(rs.iter().map(|r| r.entry.clone()).collect::<Vec<_>>(),
            [Some(("filas".to_string(), 0)), Some(("filas".to_string(), 1)), None]);
        assert_eq!(&DW_PAGE[rs[1].content.clone()], "dos");
        // Bloqueada: editar dentro de una entrada vale; duplicar una entrada o cambiar el
        // parámetro a mano, no.
        assert!(locked_text(DW_PAGE).is_some());
        assert!(!changes_locked_text(DW_PAGE, &DW_PAGE.replace(">dos<", ">tres<")));
        let entry = "<!-- InstanceBeginRepeatEntry -->\n<tr><td><!-- InstanceBeginEditable name=\"celda\" -->dos<!-- InstanceEndEditable --></td></tr>\n<!-- InstanceEndRepeatEntry -->";
        assert!(changes_locked_text(DW_PAGE, &DW_PAGE.replacen(entry, &format!("{entry}{entry}"), 1)));
        assert!(changes_locked_text(DW_PAGE, &DW_PAGE.replace("value=\"false\"", "value=\"true\"")));
    }

    #[test]
    fn the_new_marks_must_be_well_formed() {
        let e = |name: &str| format!("<!-- InstanceBeginEditable name=\"{name}\" -->x<!-- InstanceEndEditable -->");
        let entry = |body: &str| format!("<!-- InstanceBeginRepeatEntry -->{body}<!-- InstanceEndRepeatEntry -->");
        let repeat = |name: &str, body: &str| format!("<!-- InstanceBeginRepeat name=\"{name}\" -->{body}<!-- InstanceEndRepeat -->");
        assert_eq!(err(&entry(&e("a")), Marks::Instance), t("template.entry_outside_repeat"));
        assert_eq!(err(&format!("<!-- InstanceBeginRepeat name=\"r\" -->{}", entry(&e("a"))), Marks::Instance), t!("template.unclosed_repeat", name = "r"));
        assert_eq!(err(&repeat("r", &entry(&repeat("s", ""))), Marks::Instance), t!("template.nested_repeat", name = "s"));
        assert_eq!(err(&format!("{}{}", repeat("r", ""), repeat("r", "")), Marks::Instance), t!("template.duplicate_repeat", name = "r"));
        // El mismo nombre en dos repetibles, o en una y fuera, no.
        assert_eq!(err(&format!("{}{}", repeat("r", &entry(&e("a"))), repeat("s", &entry(&e("a")))), Marks::Instance), t!("template.duplicate_region", name = "a"));
        assert_eq!(err(&format!("{}{}", repeat("r", &entry(&e("a"))), e("a")), Marks::Instance), t!("template.duplicate_region", name = "a"));
        // Dos veces en la misma entrada, tampoco.
        assert_eq!(err(&repeat("r", &entry(&format!("{}{}", e("a"), e("a")))), Marks::Instance), t!("template.duplicate_region", name = "a"));

        // En plantillas: If sin cerrar, una editable con un If dentro, marcas cruzadas.
        let te = |body: &str| format!("<!-- TemplateBeginEditable name=\"a\" -->{body}<!-- TemplateEndEditable -->");
        assert_eq!(err("<!-- TemplateBeginIf cond=\"p\" -->x", Marks::Template), t("template.unclosed_if"));
        assert_eq!(err(&te("<!-- TemplateBeginIf cond=\"p\" -->x<!-- TemplateEndIf -->"), Marks::Template), t("template.crossed_marks"));
        assert_eq!(err("<!-- TemplateBeginIf cond=\"p\" --><!-- TemplateBeginEditable name=\"a\" --><!-- TemplateEndIf --><!-- TemplateEndEditable -->", Marks::Template), t("template.crossed_marks"));
        // Anidar If y Repeat sí vale.
        let ok = format!("<!-- TemplateBeginIf cond=\"p\" --><!-- TemplateBeginRepeat name=\"r\" --><!-- TemplateBeginIf cond=\"!p\" -->{}<!-- TemplateEndIf --><!-- TemplateEndRepeat --><!-- TemplateEndIf -->", te("x"));
        assert_eq!(regions(&ok, Marks::Template).unwrap()[0].entry, Some(("r".to_string(), 0)));
        // Parámetros: dentro de una editable o repetidos, no.
        let param = "<!-- TemplateParam name=\"p\" type=\"boolean\" value=\"true\" -->";
        assert_eq!(err(&te(param), Marks::Template), t!("template.param_in_region", name = "p"));
        assert_eq!(err(&format!("{param}{param}"), Marks::Template), t!("template.duplicate_param", name = "p"));
    }

    #[test]
    fn wrapping_across_a_conditional_is_refused() {
        let tpl = "<body><!-- TemplateBeginIf cond=\"p\" --><p>a</p><!-- TemplateEndIf --><p>b</p></body>";
        let start = tpl.find("<p>a").unwrap();
        let end = tpl.find("</p></body>").unwrap() + 4;
        assert_eq!(wrap_in_region(tpl, start..end, "x"), Err(t("template.crossed_marks")));
    }

    #[test]
    fn a_page_with_repeats_or_parameters_is_not_made_a_template() {
        assert_eq!(make_template(DW_PAGE), Err(t("template.instance_has_logic")));
        let only_param = "<html><head><!-- InstanceParam name=\"p\" type=\"boolean\" value=\"true\" --></head><body></body></html>";
        assert_eq!(make_template(only_param), Err(t("template.instance_has_logic")));
    }

    #[test]
    fn the_canvas_locks_a_page_with_repeats_like_any_other() {
        // Como en toda página de plantilla: lo que no contiene una región ni está en una se
        // bloquea (el head); las filas de las entradas contienen su región y se pueden recorrer.
        let doc = crate::dom::Document::parse(DW_PAGE);
        let locked = doc.template_locked(&doc.to_saved_html().html);
        let tags: Vec<String> = locked.iter().filter_map(|&id| doc.tag(id)).collect();
        assert!(tags.contains(&"head".to_string()), "{tags:?}");
        assert!(!tags.iter().any(|t| t == "tr" || t == "td" || t == "p"), "{tags:?}");
    }
}
