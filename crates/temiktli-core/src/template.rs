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
                value: attr_value(rest, "value").map(|v| v.replace("&quot;", "\"").replace("&amp;", "&")).unwrap_or_default(),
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
            // En una página, lo que va dentro de una editable es contenido suyo aunque tenga
            // forma de marca: solo cuenta su cierre (y otra apertura, que es un error).
            let in_editable = marks == Marks::Instance && matches!(out.last(), Some((_, Mark::Begin(_))));
            if !in_editable || matches!(m, Mark::Begin(_) | Mark::End) {
                out.push((start..stop, m));
            }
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
                // Dentro de una opcional se perdería al ocultarla, y dentro de una repetible se
                // escribiría una vez por entrada.
                if !stack.is_empty() {
                    return Err(t!("template.param_in_logic", name = name));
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

/// `page` sin ninguna de las marcas de su plantilla, y la ruta de esta: pasa a ser una página
/// corriente. Lo demás no se toca (tampoco las marcas `Template…` de una plantilla hecha desde otra).
/// Vale también si las marcas no cuadran. `None` si no sale de una plantilla.
pub fn detach(page: &str) -> Option<(String, String)> {
    let from = template_of(page)?;
    Some((strip_marks(page), from))
}

/// Los parámetros escritos en `page`: nombre, tipo y valor.
pub(crate) fn page_params(page: &str) -> Vec<(String, String, String)> {
    scan_marks(page, Marks::Instance)
        .into_iter()
        .filter_map(|(_, m)| match m {
            Mark::Param { name, kind, value } => Some((name, kind, value)),
            _ => None,
        })
        .collect()
}

/// `page` sin sus marcas `Instance…`, cuadren o no.
pub(crate) fn strip_marks(page: &str) -> String {
    let mut out = String::with_capacity(page.len());
    let mut rest = page;
    while let Some(start) = rest.find("<!--") {
        let Some(len) = rest[start + 4..].find("-->") else { break };
        let stop = start + 4 + len + 3;
        let word = rest[start + 4..stop - 3].split_whitespace().next().unwrap_or("");
        let mark = matches!(
            word,
            "InstanceBegin"
                | "InstanceEnd"
                | "InstanceBeginEditable"
                | "InstanceEndEditable"
                | "InstanceParam"
                | "InstanceBeginRepeat"
                | "InstanceEndRepeat"
                | "InstanceBeginRepeatEntry"
                | "InstanceEndRepeatEntry"
        );
        out.push_str(&rest[..if mark { start } else { stop }]);
        rest = &rest[stop..];
    }
    out.push_str(rest);
    out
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
    let tree = template_tree(template)?;
    if has_logic(&tree) {
        let values = template_params(&tree).into_iter().map(|(n, k, v)| (n, (k, v))).collect();
        let html = render_page(template, &tree, &values, &|_| None, &|_, _| None)?.0;
        return Ok(wrap_page(html, template_rel));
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
    Ok(wrap_page(out, template_rel))
}

/// `out` con las marcas de página creada desde la plantilla `template_rel`.
fn wrap_page(mut out: String, template_rel: &str) -> String {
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
    out
}

/// Un trozo de una plantilla con sus marcas entendidas.
enum Node {
    Text(Range<usize>),
    Param { name: String, kind: String, value: String },
    Editable { name: String, content: Range<usize> },
    If { cond: String, children: Vec<Node> },
    Repeat { name: String, children: Vec<Node> },
    Unsupported(String),
}

/// La plantilla como árbol (tras validar sus marcas con `regions`).
fn template_tree(tpl: &str) -> Result<Vec<Node>, String> {
    regions(tpl, Marks::Template)?;
    let mut stack: Vec<(Option<Mark>, Vec<Node>)> = vec![(None, Vec::new())];
    let mut last = 0;
    let mut editable: Option<(String, usize)> = None;
    for (range, mark) in scan_marks(tpl, Marks::Template) {
        if let Some((name, start)) = &editable {
            // Dentro de una editable solo cuenta su cierre (lo demás es su contenido).
            if mark == Mark::End {
                let node = Node::Editable { name: name.clone(), content: *start..range.start };
                stack.last_mut().expect("raíz").1.push(node);
                editable = None;
                last = range.end;
            }
            continue;
        }
        let top = &mut stack.last_mut().expect("raíz").1;
        if last < range.start {
            top.push(Node::Text(last..range.start));
        }
        match mark {
            Mark::Begin(name) => editable = Some((name.unwrap_or_default(), range.end)),
            Mark::IfBegin(_) | Mark::RepeatBegin(_) => stack.push((Some(mark), Vec::new())),
            Mark::IfEnd | Mark::RepeatEnd => {
                let (open, children) = stack.pop().expect("validado");
                let node = match open {
                    Some(Mark::IfBegin(cond)) => Node::If { cond, children },
                    Some(Mark::RepeatBegin(name)) => Node::Repeat { name: name.unwrap_or_default(), children },
                    _ => unreachable!("regions valida el anidamiento"),
                };
                stack.last_mut().expect("raíz").1.push(node);
            }
            Mark::Param { name, kind, value } => top.push(Node::Param { name, kind, value }),
            Mark::Unsupported(text) => top.push(Node::Unsupported(text)),
            _ => {}
        }
        last = range.end;
    }
    let top = &mut stack.last_mut().expect("raíz").1;
    if last < tpl.len() {
        top.push(Node::Text(last..tpl.len()));
    }
    Ok(stack.pop().expect("raíz").1)
}

/// ¿Usa la plantilla parámetros, opcionales, repetibles u otra lógica? Si no, se copia como
/// siempre (un `@@(x)@@` literal se queda tal cual).
fn has_logic(nodes: &[Node]) -> bool {
    nodes.iter().any(|n| !matches!(n, Node::Text(_) | Node::Editable { .. }))
}

/// Los parámetros de la plantilla, en orden: (nombre, tipo, valor).
fn template_params(nodes: &[Node]) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for n in nodes {
        match n {
            Node::Param { name, kind, value } => out.push((name.clone(), kind.clone(), value.clone())),
            Node::If { children, .. } | Node::Repeat { children, .. } => out.extend(template_params(children)),
            _ => {}
        }
    }
    out
}

type Values = std::collections::HashMap<String, (String, String)>;
/// La entrada de una repetible en la que se está pintando: su nombre y su índice.
type Entry<'a> = Option<(&'a str, usize)>;

/// Valor de la condición `cond` (`p` o `!p`, con `p` un parámetro booleano).
fn condition(cond: &str, values: &Values) -> Result<bool, String> {
    let c = cond.trim();
    let (negate, name) = match c.strip_prefix('!') {
        Some(rest) => (true, rest.trim()),
        None => (false, c),
    };
    if name.is_empty() || !name.chars().all(|ch| ch.is_alphanumeric() || ch == '_') {
        return Err(t!("template.unsupported_expr", expr = c));
    }
    let unsupported = || t!("template.unsupported_expr", expr = name);
    let (kind, value) = values.get(name).ok_or_else(unsupported)?;
    if !kind.eq_ignore_ascii_case("boolean") {
        return Err(unsupported());
    }
    let on = match value.to_ascii_lowercase().as_str() {
        "true" => true,
        "false" => false,
        _ => return Err(unsupported()),
    };
    Ok(on != negate)
}

/// `text` con cada `@@(p)@@` sustituido por el valor de `p` (y `@@(_index)@@` por el índice de
/// la entrada). Un `@@(` sin `)@@` se deja tal cual.
fn substitute(text: &str, values: &Values, entry: Entry) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("@@(") {
        let Some(len) = rest[start + 3..].find(")@@") else { break };
        let whole = &rest[start..start + 3 + len + 3];
        let inner = rest[start + 3..start + 3 + len].trim();
        out.push_str(&rest[..start]);
        match (inner, entry) {
            ("_index", Some((_, i))) => out.push_str(&i.to_string()),
            _ => match values.get(inner) {
                Some((_, v)) => out.push_str(v),
                None => return Err(t!("template.unsupported_expr", expr = whole)),
            },
        }
        rest = &rest[start + whole.len()..];
    }
    out.push_str(rest);
    Ok(out)
}

/// Comprueba toda la plantilla (también lo que no se va a pintar): así una expresión no
/// admitida se rechaza siempre, sea cual sea el valor de los parámetros.
fn check(tpl: &str, nodes: &[Node], values: &Values, entry: Entry) -> Result<(), String> {
    for n in nodes {
        match n {
            Node::Text(r) | Node::Editable { content: r, .. } => {
                substitute(&tpl[r.clone()], values, entry)?;
            }
            Node::If { cond, children } => {
                condition(cond, values)?;
                check(tpl, children, values, entry)?;
            }
            Node::Repeat { name, children } => check(tpl, children, values, Some((name, 0)))?,
            Node::Unsupported(text) => return Err(t!("template.unsupported_expr", expr = text.as_str())),
            Node::Param { .. } => {}
        }
    }
    Ok(())
}

/// Pinta la página de la plantilla `tpl` (sin las marcas `InstanceBegin`/`InstanceEnd`):
/// parámetros con `values`, `entries(nombre)` entradas por repetible (`None` = 1) y el
/// contenido de cada editable de `fill(entrada, nombre)` (`None` = el de la plantilla).
/// Devuelve también qué editables se llenaron con `fill`.
#[allow(clippy::type_complexity)]
fn render_page(
    tpl: &str,
    nodes: &[Node],
    values: &Values,
    entries: &dyn Fn(&str) -> Option<usize>,
    fill: &dyn Fn(Entry, &str) -> Option<String>,
) -> Result<(String, Vec<(Option<(String, usize)>, String)>), String> {
    check(tpl, nodes, values, None)?;
    let mut out = String::with_capacity(tpl.len() + 200);
    let mut used = Vec::new();
    render(tpl, nodes, values, entries, fill, None, &mut out, &mut used)?;
    Ok((out, used))
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn render(
    tpl: &str,
    nodes: &[Node],
    values: &Values,
    entries: &dyn Fn(&str) -> Option<usize>,
    fill: &dyn Fn(Entry, &str) -> Option<String>,
    entry: Entry,
    out: &mut String,
    used: &mut Vec<(Option<(String, usize)>, String)>,
) -> Result<(), String> {
    for n in nodes {
        match n {
            Node::Text(r) => out.push_str(&substitute(&tpl[r.clone()], values, entry)?),
            Node::Param { name, kind, value } => {
                let v = values.get(name).map_or(value.as_str(), |(_, v)| v.as_str()).replace('&', "&amp;").replace('"', "&quot;");
                out.push_str(&format!("<!-- InstanceParam name=\"{name}\" type=\"{kind}\" value=\"{v}\" -->"));
            }
            Node::Editable { name, content } => {
                out.push_str(&begin_mark(Marks::Instance, name));
                match fill(entry, name) {
                    Some(mine) => {
                        used.push((entry.map(|(r, i)| (r.to_string(), i)), name.clone()));
                        out.push_str(&mine);
                    }
                    None => out.push_str(&substitute(&tpl[content.clone()], values, entry)?),
                }
                out.push_str(&end_mark(Marks::Instance));
            }
            Node::If { cond, children } => {
                if condition(cond, values)? {
                    render(tpl, children, values, entries, fill, entry, out, used)?;
                }
            }
            Node::Repeat { name, children } => {
                out.push_str(&format!("<!-- InstanceBeginRepeat name=\"{name}\" -->"));
                for i in 0..entries(name).unwrap_or(1) {
                    out.push_str("<!-- InstanceBeginRepeatEntry -->");
                    render(tpl, children, values, entries, fill, Some((name, i)), out, used)?;
                    out.push_str("<!-- InstanceEndRepeatEntry -->");
                }
                out.push_str("<!-- InstanceEndRepeat -->");
            }
            Node::Unsupported(text) => return Err(t!("template.unsupported_expr", expr = text.as_str())),
        }
    }
    Ok(())
}

/// Cuántas entradas tiene cada repetible de la página.
fn page_entries(page: &str) -> std::collections::HashMap<String, usize> {
    let mut out = std::collections::HashMap::new();
    let mut current: Option<String> = None;
    for (_, mark) in scan_marks(page, Marks::Instance) {
        match mark {
            Mark::RepeatBegin(name) => {
                let name = name.unwrap_or_default();
                out.insert(name.clone(), 0);
                current = Some(name);
            }
            Mark::RepeatEnd => current = None,
            Mark::EntryBegin => {
                if let Some(n) = current.as_ref().and_then(|c| out.get_mut(c)) {
                    *n += 1;
                }
            }
            _ => {}
        }
    }
    out
}

/// Reconstruye `page` desde la versión actual de su plantilla, conservando lo que la página
/// tenía en cada región que sigue existiendo. Las regiones nuevas toman el contenido de la
/// plantilla.
pub fn update_instance(template: &str, template_rel: &str, page: &str) -> Result<Updated, String> {
    if template_of(page).is_none() {
        return Err(t("template.not_instance"));
    }
    let mine = regions(page, Marks::Instance)?;
    let tree = template_tree(template)?;
    if has_logic(&tree) {
        return update_with_logic(template, template_rel, page, &tree, &mine);
    }
    let mut html = instance_from_template(template, template_rel)?;
    let fresh = regions(&html, Marks::Instance)?;
    // Sin repetibles en la plantilla, lo de una entrada de la página no tiene dónde ir: se avisa
    // con el nombre de su repetible (una vez).
    let kept = |m: &&Region| m.entry.is_none();
    for r in fresh.iter().rev() {
        if let Some(m) = mine.iter().filter(kept).find(|m| m.name == r.name) {
            html.replace_range(r.content.clone(), &page[m.content.clone()]);
        }
    }
    let mut dropped: Vec<String> = Vec::new();
    for m in &mine {
        if page[m.content.clone()].trim().is_empty() || (m.entry.is_none() && fresh.iter().any(|r| r.name == m.name)) {
            continue;
        }
        let what = m.entry.as_ref().map_or(m.name.clone(), |(r, _)| r.clone());
        if !dropped.contains(&what) {
            dropped.push(what);
        }
    }
    Ok(Updated { html, dropped })
}

/// `update_instance` para una plantilla con parámetros, opcionales o repetibles: la página
/// conserva el valor de sus parámetros (si siguen con el mismo tipo), el número de entradas de
/// cada repetible y el contenido de cada editable de cada entrada.
fn update_with_logic(template: &str, template_rel: &str, page: &str, tree: &[Node], mine: &[Region]) -> Result<Updated, String> {
    let page_params = page_params(page);
    let values: Values = template_params(tree)
        .into_iter()
        .map(|(name, kind, value)| {
            let value = page_params
                .iter()
                .find(|(n, k, _)| *n == name && k.eq_ignore_ascii_case(&kind))
                .map_or(value, |(_, _, v)| v.clone());
            (name, (kind, value))
        })
        .collect();
    let counts = page_entries(page);
    let entries = |name: &str| counts.get(name).copied();
    let fill = |entry: Entry, name: &str| {
        mine.iter()
            .find(|m| m.name == name && m.entry.as_ref().map(|(r, i)| (r.as_str(), *i)) == entry)
            .map(|m| page[m.content.clone()].to_string())
    };
    let (html, used) = render_page(template, tree, &values, &entries, &fill)?;
    let mut dropped: Vec<String> = Vec::new();
    for m in mine {
        if page[m.content.clone()].trim().is_empty() || used.iter().any(|(e, n)| *n == m.name && *e == m.entry) {
            continue;
        }
        let what = m.entry.as_ref().map_or(m.name.clone(), |(r, _)| r.clone());
        if !dropped.contains(&what) {
            dropped.push(what);
        }
    }
    Ok(Updated { html: wrap_page(html, template_rel), dropped })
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
    fn detaching_removes_only_the_marks_of_the_template() {
        let item = "<!-- #BeginLibraryItem \"/Library/pie.lbi\" --><p>Pie<br /></p><!-- #EndLibraryItem --><!-- nota -->";
        let plain = TPL.replace("<footer>Pie</footer>", item);
        let page = instance_from_template(&plain, REL).unwrap();
        let (html, from) = detach(&page).unwrap();
        assert_eq!(from, REL);
        let bare = plain.replace("<!-- TemplateEndEditable -->", "").replace("<!-- TemplateBeginEditable name=\"doctitle\" -->", "").replace("<!-- TemplateBeginEditable name=\"main\" -->", "");
        assert_eq!(html, bare);
        assert_eq!((template_of(&html), locked_text(&html), detach(&html)), (None, None, None));

        // Parámetros y repetibles, también lo que queda dentro de una editable.
        let page = "<!-- InstanceBegin template=\"/T/a.dwt\" --><!-- InstanceParam name=\"p\" type=\"text\" value=\"x\" -->\
            <!-- InstanceBeginRepeat name=\"r\" --><!-- InstanceBeginRepeatEntry --><!-- InstanceBeginEditable name=\"e\" -->a\
            <!-- InstanceEndEditable --><!-- InstanceEndRepeatEntry --><!-- InstanceEndRepeat --><!-- InstanceEnd -->";
        assert_eq!(detach(page), Some(("a".to_string(), "/T/a.dwt".to_string())));
        // Marcas que no cuadran: una región sin cerrar.
        let broken = "<!-- InstanceBegin template=\"/T/a.dwt\" --><!-- InstanceBeginEditable name=\"e\" --><p>a</p><!-- InstanceEnd -->";
        assert_eq!(detach(broken).unwrap().0, "<p>a</p>");
        // Una plantilla hecha desde otra sigue siendo plantilla.
        let nested = "<!-- InstanceBegin template=\"/T/a.dwt\" --><!-- InstanceBeginEditable name=\"e\" --><!-- TemplateBeginEditable name=\"z\" -->a<!-- TemplateEndEditable --><!-- InstanceEndEditable --><!-- InstanceEnd -->";
        assert_eq!(detach(nested).unwrap().0, "<!-- TemplateBeginEditable name=\"z\" -->a<!-- TemplateEndEditable -->");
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

    const LTPL: &str = "<!DOCTYPE html>\n<html>\n<head>\n\
        <!-- TemplateParam name=\"lateral\" type=\"boolean\" value=\"true\" -->\n\
        <!-- TemplateParam name=\"titulo\" type=\"text\" value=\"Inicio\" -->\n<title>@@(titulo)@@</title>\n</head>\n<body>\n\
        <!-- TemplateBeginIf cond=\"lateral\" --><aside><!-- TemplateBeginEditable name=\"side\" -->Lado<!-- TemplateEndEditable --></aside><!-- TemplateEndIf -->\n\
        <!-- TemplateBeginIf cond=\" ! lateral\" --><p>Sin lado</p><!-- TemplateEndIf -->\n\
        <table>\n<!-- TemplateBeginRepeat name=\"filas\" --><tr><td>@@(_index)@@</td><td><!-- TemplateBeginEditable name=\"celda\" -->x<!-- TemplateEndEditable --></td></tr><!-- TemplateEndRepeat -->\n</table>\n\
        <!-- TemplateBeginEditable name=\"main\" --><p>Hola</p><!-- TemplateEndEditable -->\n</body>\n</html>\n";
    const LREL: &str = "/Templates/l.dwt";

    fn entry_of(i: usize, cell: &str) -> String {
        format!("<!-- InstanceBeginRepeatEntry --><tr><td>{i}</td><td><!-- InstanceBeginEditable name=\"celda\" -->{cell}<!-- InstanceEndEditable --></td></tr><!-- InstanceEndRepeatEntry -->")
    }

    #[test]
    fn a_page_takes_the_parameters_conditions_and_one_entry() {
        let page = instance_from_template(LTPL, LREL).unwrap();
        let want = format!("<!DOCTYPE html>\n<html><!-- InstanceBegin template=\"/Templates/l.dwt\" codeOutsideHTMLIsLocked=\"false\" -->\n<head>\n\
            <!-- InstanceParam name=\"lateral\" type=\"boolean\" value=\"true\" -->\n\
            <!-- InstanceParam name=\"titulo\" type=\"text\" value=\"Inicio\" -->\n<title>Inicio</title>\n</head>\n<body>\n\
            <aside><!-- InstanceBeginEditable name=\"side\" -->Lado<!-- InstanceEndEditable --></aside>\n\n\
            <table>\n<!-- InstanceBeginRepeat name=\"filas\" -->{}<!-- InstanceEndRepeat -->\n</table>\n\
            <!-- InstanceBeginEditable name=\"main\" --><p>Hola</p><!-- InstanceEndEditable -->\n</body>\n<!-- InstanceEnd --></html>\n", entry_of(0, "x"));
        assert_eq!(page, want);
        // Y se lee y se bloquea como una página de Dreamweaver.
        assert!(locked_text(&page).is_some());
    }

    #[test]
    fn a_template_without_logic_is_copied_as_today() {
        let tpl = TPL.replace("Cabecera", "@@(x)@@");
        let page = instance_from_template(&tpl, REL).unwrap();
        assert!(page.contains("<h1>@@(x)@@</h1>"), "{page}");
        assert_eq!(page, instance_from_template(TPL, REL).unwrap().replace("Cabecera", "@@(x)@@"));
    }

    /// Una página de `LTPL` sin lateral, con su título y dos entradas.
    fn my_page() -> String {
        let page = instance_from_template(LTPL, LREL).unwrap();
        page.replace("name=\"lateral\" type=\"boolean\" value=\"true\"", "name=\"lateral\" type=\"boolean\" value=\"false\"")
            .replace("value=\"Inicio\"", "value=\"Mía\"")
            .replace("<title>Inicio</title>", "<title>Mía</title>")
            .replace("<aside><!-- InstanceBeginEditable name=\"side\" -->Lado<!-- InstanceEndEditable --></aside>\n\n", "\n<p>Sin lado</p>\n")
            .replace(&entry_of(0, "x"), &format!("{}{}", entry_of(0, "x"), entry_of(1, "y")))
            .replace("<p>Hola</p>", "<p>Mío</p>")
    }

    #[test]
    fn updating_keeps_the_values_the_entries_and_their_content() {
        let page = my_page();
        assert!(regions(&page, Marks::Instance).is_ok() && locked_text(&page).is_some());
        let up = update_instance(&LTPL.replace("<table>", "<table class=\"t\">"), LREL, &page).unwrap();
        let want = page.replace("<table>", "<table class=\"t\">");
        assert_eq!(up.html, want);
        assert!(up.dropped.is_empty());
    }

    #[test]
    fn marks_written_inside_an_editable_are_its_content() {
        // Comentarios con forma de marca dentro de una editable de la página: son texto suyo,
        // no marcas (solo su cierre cuenta).
        let inside = "<p>Mío</p><!-- InstanceParam name=\"lateral\" type=\"boolean\" value=\"true\" -->\
            <!-- InstanceBeginRepeatEntry --><!-- InstanceEndRepeat --><!-- InstanceEnd -->";
        let page = my_page().replace("<p>Mío</p>", inside);
        let main = regions(&page, Marks::Instance).unwrap().into_iter().find(|r| r.name == "main").unwrap();
        assert_eq!(&page[main.content], inside);
        assert!(locked_text(&page).is_some());
        let up = update_instance(LTPL, LREL, &page).unwrap();
        assert_eq!(up.html, page);
        assert!(up.dropped.is_empty());
    }

    #[test]
    fn new_and_retyped_parameters_take_the_template_value() {
        let tpl = LTPL.replace("<!-- TemplateParam name=\"titulo\" type=\"text\" value=\"Inicio\" -->",
            "<!-- TemplateParam name=\"titulo\" type=\"number\" value=\"5\" -->\n<!-- TemplateParam name=\"nuevo\" type=\"text\" value=\"N\" -->")
            .replace("</body>", "@@(nuevo)@@</body>");
        let up = update_instance(&tpl, LREL, &my_page()).unwrap();
        assert!(up.html.contains("<!-- InstanceParam name=\"titulo\" type=\"number\" value=\"5\" -->\n<!-- InstanceParam name=\"nuevo\" type=\"text\" value=\"N\" -->"), "{}", up.html);
        assert!(up.html.contains("<title>5</title>") && up.html.contains("N</body>"), "{}", up.html);
        // El booleano de la página se conserva.
        assert!(up.html.contains("name=\"lateral\" type=\"boolean\" value=\"false\"") && up.html.contains("<p>Sin lado</p>"));
    }

    #[test]
    fn updating_reports_what_the_new_template_would_lose() {
        let page = my_page();
        // La repetible desaparece: un aviso con su nombre.
        let start = LTPL.find("<!-- TemplateBeginRepeat").unwrap();
        let end = LTPL.find("<!-- TemplateEndRepeat -->").unwrap() + "<!-- TemplateEndRepeat -->".len();
        let no_repeat = format!("{}{}", &LTPL[..start], &LTPL[end..]);
        assert_eq!(update_instance(&no_repeat, LREL, &page).unwrap().dropped, ["filas"]);
        // Una editable de la repetible cambia de nombre: también.
        assert_eq!(update_instance(&LTPL.replace("name=\"celda\"", "name=\"cel\""), LREL, &page).unwrap().dropped, ["filas"]);
        // Una opcional visible con contenido que pasa a ocultarse: su editable.
        let with_side = instance_from_template(LTPL, LREL).unwrap().replace(">Lado<", ">Mi lado<");
        let swapped = LTPL.replace("cond=\"lateral\"", "cond=\"!lateral\"");
        assert_eq!(update_instance(&swapped, LREL, &with_side).unwrap().dropped, ["side"]);
        // Una editable que entra en una repetible no se conserva.
        let moved = LTPL.replace("<!-- TemplateBeginEditable name=\"main\" --><p>Hola</p><!-- TemplateEndEditable -->", "")
            .replace("name=\"celda\" -->x", "name=\"celda\" -->x<!-- TemplateEndEditable --><!-- TemplateBeginEditable name=\"main\" -->m");
        assert_eq!(update_instance(&moved, LREL, &page).unwrap().dropped, ["main"]);
    }

    #[test]
    fn expressions_it_does_not_understand_are_refused() {
        let bad = |tpl: String, expr: &str| {
            assert_eq!(instance_from_template(&tpl, LREL), Err(t!("template.unsupported_expr", expr = expr)), "{tpl}");
            assert_eq!(update_instance(&tpl, LREL, &my_page()).map(|u| u.html), Err(t!("template.unsupported_expr", expr = expr)));
        };
        bad(LTPL.replace("cond=\"lateral\"", "cond=\"lateral == true\""), "lateral == true");
        bad(LTPL.replace("<title>@@(titulo)@@", "<title>@@(_document['x'])@@"), "@@(_document['x'])@@");
        bad(LTPL.replace("<title>@@(titulo)@@", "<title>@@(_index)@@"), "@@(_index)@@");
        bad(LTPL.replace("<title>@@(titulo)@@", "<title>@@(otro)@@"), "@@(otro)@@");
        let multi = "<!-- TemplateBeginMultipleIf --><!-- TemplateEndMultipleIf -->";
        bad(LTPL.replace("</body>", &format!("{multi}</body>")), "<!-- TemplateBeginMultipleIf -->");
        // Un booleano que no es true ni false, usado en una condición.
        let one = LTPL.replace("type=\"boolean\" value=\"true\"", "type=\"boolean\" value=\"1\"");
        assert_eq!(instance_from_template(&one, LREL), Err(t!("template.unsupported_expr", expr = "lateral")));
    }

    #[test]
    fn a_template_without_logic_does_not_keep_entry_content_silently() {
        // La editable sale de la repetible: no se conserva y se avisa con el nombre de la repetible.
        let tpl = "<body><!-- TemplateBeginEditable name=\"celda\" -->x<!-- TemplateEndEditable -->\
            <!-- TemplateBeginEditable name=\"main\" -->m<!-- TemplateEndEditable --></body>";
        let up = update_instance(tpl, "/Templates/l.dwt", DW_PAGE).unwrap();
        assert_eq!(up.dropped, ["filas"]);
        assert!(!up.html.contains("uno") && up.html.contains("<p>Hola</p>"), "{}", up.html);
    }

    #[test]
    fn parameters_go_outside_conditions_and_repeats() {
        let p = "<!-- TemplateParam name=\"q\" type=\"text\" value=\"v\" -->";
        let in_repeat = LTPL.replace("<tr><td>@@(_index)", &format!("{p}<tr><td>@@(_index)"));
        assert_eq!(regions(&in_repeat, Marks::Template), Err(t!("template.param_in_logic", name = "q")));
        let in_if = LTPL.replace("<p>Sin lado</p>", &format!("{p}<p>Sin lado</p>"));
        assert_eq!(regions(&in_if, Marks::Template), Err(t!("template.param_in_logic", name = "q")));
    }

    #[test]
    fn a_value_with_quotes_survives_updates() {
        let tpl = LTPL.replace("value=\"Inicio\"", "value='a \"b\" c'");
        let page = instance_from_template(&tpl, LREL).unwrap();
        assert!(page.contains("<title>a \"b\" c</title>"), "{page}");
        let up = update_instance(&tpl, LREL, &page).unwrap();
        assert_eq!(up.html, page);
        assert!(regions(&page, Marks::Instance).is_ok());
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
