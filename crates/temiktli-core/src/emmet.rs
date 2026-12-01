//! Abreviaturas al estilo Emmet para la vista de código: escribir `ul>li.item*3` y pulsar
//! Tab produce la lista completa.
//!
//! Sintaxis: `etiqueta#id.clase[attr=valor otro="con espacios"]{texto}*n`, encadenadas con
//! `>` (hijo), `+` (hermano) y `^` (subir un nivel; `^^` sube dos). Un `$` en el id, las
//! clases, los atributos o el texto se cambia por el número de la repetición (`$$` → `01`).
//! Sin etiqueta pero con `#` o `.`, el elemento es un `div`.
//!
//! Solo trabaja sobre texto y no toca el documento: devuelve qué sustituir y dónde dejar el
//! cursor, y quien llama decide si lo aplica. Para no estropear la prosa (`p.ej.` + Tab), cada
//! etiqueta tiene que ser una que el editor conozca o un elemento personalizado (con guion).

use crate::dom::{is_void, valid_attr_name};
use crate::tags::is_insertable;

/// Máximo de repeticiones de un elemento (`*n`).
const MAX_COUNT: usize = 100;
/// Máximo de elementos generados en total (`ul*100>li*100` no cabe).
const MAX_ELEMENTS: usize = 1000;

/// Resultado de expandir: sustituir `start..cursor` del texto por `text` y dejar el cursor en
/// `start + caret`. Todo en bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expansion {
    pub start: usize,
    pub text: String,
    pub caret: usize,
}

#[derive(Debug, Default, Clone)]
struct Elem {
    tag: String,
    id: Option<String>,
    classes: Vec<String>,
    attrs: Vec<(String, String)>,
    text: Option<String>,
    count: usize,
    children: Vec<Elem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    First,
    Child,
    Sibling,
    /// Subir n niveles.
    Climb(usize),
}

/// Expande la abreviatura que termina en `cursor` (posición en bytes de `text`). `unit` es la
/// sangría de un nivel (`"\t"`, `"  "`…). `None` si ahí no hay una abreviatura válida.
pub fn expand_abbreviation(text: &str, cursor: usize, unit: &str) -> Option<Expansion> {
    if cursor > text.len() || !text.is_char_boundary(cursor) {
        return None;
    }
    let before = &text[..cursor];
    if !in_markup_text(before) {
        return None;
    }
    let start = abbreviation_start(before)?;
    let abbr = &before[start..];
    if abbr.is_empty() {
        return None;
    }
    let roots = build(&split(abbr)?)?;
    let mut out = String::new();
    let mut caret = None;
    let mut budget = MAX_ELEMENTS;
    for r in &roots {
        render(r, "", unit, &mut out, &mut caret, &mut budget)?;
    }
    // Las líneas siguientes llevan la sangría de la línea donde está la abreviatura.
    let line_start = before[..start].rfind('\n').map_or(0, |p| p + 1);
    let base: String = before[line_start..start].chars().take_while(|c| *c == ' ' || *c == '\t').collect();
    let caret = caret.unwrap_or(out.len());
    let caret = caret + out[..caret].matches('\n').count() * base.len();
    let mut text = out.replace('\n', &format!("\n{base}"));
    // Quita el último salto (y la sangría que se le añadió).
    text.truncate(text.len() - base.len() - 1);
    let caret = caret.min(text.len());
    Some(Expansion { start, text, caret })
}

/// ¿Está el cursor en texto de marcado, fuera de etiquetas, comentarios, `<style>` y `<script>`?
fn in_markup_text(before: &str) -> bool {
    let lower = before.to_ascii_lowercase();
    let after = |open: &str, close: &str| match lower.rfind(open) {
        Some(o) => lower.rfind(close).is_none_or(|c| c < o),
        None => false,
    };
    !(after("<!--", "-->") || after("<style", "</style") || after("<script", "</script"))
}

/// Dónde empieza la abreviatura: retrocede hasta un espacio (fuera de `{}`, `[]` y comillas)
/// o hasta el final de la última etiqueta. `None` si el cursor está dentro de una etiqueta.
fn abbreviation_start(before: &str) -> Option<usize> {
    // Final de la última etiqueta escrita: el primer `>` tras el último `<`.
    let tag_end = match before.rfind('<') {
        Some(lt) => lt + before[lt..].find('>')? + 1,
        None => 0,
    };
    let mut start = before.len();
    let (mut brace, mut bracket) = (0usize, 0usize);
    let mut quote: Option<char> = None;
    for (i, c) in before[tag_end..].char_indices().rev() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') if bracket > 0 => quote = Some(c),
            (None, '}') => brace += 1,
            (None, '{') => brace = brace.checked_sub(1)?,
            (None, ']') if brace == 0 => bracket += 1,
            (None, '[') if brace == 0 => bracket = bracket.checked_sub(1)?,
            (None, c) if c.is_whitespace() && brace == 0 && bracket == 0 => break,
            _ => {}
        }
        start = tag_end + i;
    }
    (brace == 0 && bracket == 0 && quote.is_none()).then_some(start)
}

/// Parte la abreviatura en (operador, elemento), respetando `{}`, `[]` y comillas.
fn split(abbr: &str) -> Option<Vec<(Op, String)>> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut op = Op::First;
    let (mut in_brace, mut in_bracket) = (false, false);
    let mut quote: Option<char> = None;
    for c in abbr.chars() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            cur.push(c);
            continue;
        }
        match c {
            '{' if !in_bracket => in_brace = true,
            '}' if !in_bracket => in_brace = false,
            '[' if !in_brace => in_bracket = true,
            ']' if !in_brace => in_bracket = false,
            '"' | '\'' if in_bracket => quote = Some(c),
            '>' | '+' | '^' if !in_brace && !in_bracket => {
                // `^^`: varios saltos seguidos, sin elemento entre medias.
                if let (true, '^', Op::Climb(n)) = (cur.is_empty(), c, op) {
                    op = Op::Climb(n + 1);
                    continue;
                }
                out.push((op, std::mem::take(&mut cur)));
                op = match c {
                    '>' => Op::Child,
                    '+' => Op::Sibling,
                    _ => Op::Climb(1),
                };
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    out.push((op, cur));
    Some(out)
}

/// Un elemento como `li.item#a[href=x]{Texto}*3`.
fn parse_elem(s: &str) -> Option<Elem> {
    let b: Vec<char> = s.chars().collect();
    let mut e = Elem { count: 1, ..Default::default() };
    let mut i = 0;
    while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == '-' || b[i] == ':') {
        e.tag.push(b[i]);
        i += 1;
    }
    let name_char = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '$');
    while i < b.len() {
        match b[i] {
            '#' | '.' => {
                let kind = b[i];
                i += 1;
                let from = i;
                while i < b.len() && name_char(b[i]) {
                    i += 1;
                }
                let name: String = b[from..i].iter().collect();
                if name.is_empty() {
                    return None;
                }
                if kind == '#' {
                    e.id = Some(name);
                } else {
                    e.classes.push(name);
                }
            }
            '[' => i = parse_attrs(&b, i + 1, &mut e.attrs)?,
            '{' => {
                let end = b[i..].iter().position(|c| *c == '}')? + i;
                e.text = Some(b[i + 1..end].iter().collect());
                i = end + 1;
            }
            '*' => {
                i += 1;
                let from = i;
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
                let n: String = b[from..i].iter().collect();
                e.count = n.parse().ok().filter(|n| (1..=MAX_COUNT).contains(n))?;
            }
            _ => return None,
        }
    }
    if e.tag.is_empty() {
        if e.id.is_none() && e.classes.is_empty() {
            return None;
        }
        e.tag = "div".into();
    }
    e.tag.make_ascii_lowercase();
    // Solo etiquetas conocidas o elementos personalizados: así `hola.mundo` no se expande.
    if !is_insertable(&e.tag) && !e.tag.contains('-') {
        return None;
    }
    Some(e)
}

/// Lee `nombre=valor nombre2="con espacios" booleano]` desde `i`. Devuelve dónde sigue.
fn parse_attrs(b: &[char], mut i: usize, out: &mut Vec<(String, String)>) -> Option<usize> {
    loop {
        while i < b.len() && b[i].is_whitespace() {
            i += 1;
        }
        match b.get(i)? {
            ']' => return Some(i + 1),
            _ => {
                let from = i;
                while i < b.len() && !b[i].is_whitespace() && b[i] != '=' && b[i] != ']' {
                    i += 1;
                }
                let name: String = b[from..i].iter().collect();
                if !valid_attr_name(&name) {
                    return None;
                }
                let mut value = String::new();
                if b.get(i) == Some(&'=') {
                    i += 1;
                    match b.get(i)? {
                        q @ ('"' | '\'') => {
                            let end = b[i + 1..].iter().position(|c| c == q)? + i + 1;
                            value = b[i + 1..end].iter().collect();
                            i = end + 1;
                        }
                        _ => {
                            let from = i;
                            while i < b.len() && !b[i].is_whitespace() && b[i] != ']' {
                                i += 1;
                            }
                            value = b[from..i].iter().collect();
                        }
                    }
                }
                out.push((name, value));
            }
        }
    }
}

/// Monta el árbol de elementos siguiendo los operadores.
fn build(parts: &[(Op, String)]) -> Option<Vec<Elem>> {
    fn list_at<'a>(roots: &'a mut Vec<Elem>, path: &[usize]) -> &'a mut Vec<Elem> {
        let mut l = roots;
        for &i in path {
            l = &mut l[i].children;
        }
        l
    }
    let mut roots: Vec<Elem> = Vec::new();
    // Índices desde la raíz hasta el último elemento añadido.
    let mut path: Vec<usize> = Vec::new();
    for (op, tok) in parts {
        let e = parse_elem(tok)?;
        match op {
            Op::First | Op::Child => {}
            Op::Sibling => {
                path.pop();
            }
            Op::Climb(n) => {
                for _ in 0..=*n {
                    path.pop();
                }
            }
        }
        let l = list_at(&mut roots, &path);
        l.push(e);
        path.push(l.len() - 1);
    }
    // Un elemento vacío (`br`, `img`…) no puede tener hijos.
    fn ok(e: &Elem) -> bool {
        (e.children.is_empty() || !is_void(&e.tag)) && e.children.iter().all(ok)
    }
    roots.iter().all(ok).then_some(roots)
}

/// `$` → número de la repetición; `$$` → con ceros a la izquierda hasta dos cifras, etc.
fn numbered(s: &str, k: usize) -> String {
    let mut out = String::with_capacity(s.len());
    let mut run = 0;
    for c in s.chars() {
        if c == '$' {
            run += 1;
            continue;
        }
        if run > 0 {
            out.push_str(&format!("{k:0run$}"));
            run = 0;
        }
        out.push(c);
    }
    if run > 0 {
        out.push_str(&format!("{k:0run$}"));
    }
    out
}

fn render(e: &Elem, indent: &str, unit: &str, out: &mut String, caret: &mut Option<usize>, budget: &mut usize) -> Option<()> {
    for k in 1..=e.count {
        *budget = budget.checked_sub(1)?;
        out.push_str(indent);
        out.push('<');
        out.push_str(&e.tag);
        let mut attrs: Vec<(String, String)> = Vec::new();
        if let Some(id) = &e.id {
            attrs.push(("id".into(), id.clone()));
        }
        if !e.classes.is_empty() {
            attrs.push(("class".into(), e.classes.join(" ")));
        }
        attrs.extend(e.attrs.iter().cloned());
        let has = |attrs: &[(String, String)], n: &str| attrs.iter().any(|(k, _)| k.eq_ignore_ascii_case(n));
        // Atributos que la etiqueta casi siempre necesita.
        match e.tag.as_str() {
            "a" if !has(&attrs, "href") => attrs.push(("href".into(), String::new())),
            "img" => {
                if !has(&attrs, "src") {
                    attrs.push(("src".into(), String::new()));
                }
                if !has(&attrs, "alt") {
                    attrs.push(("alt".into(), String::new()));
                }
            }
            "link" if !has(&attrs, "href") => {
                if !has(&attrs, "rel") {
                    attrs.push(("rel".into(), "stylesheet".into()));
                }
                attrs.push(("href".into(), String::new()));
            }
            "input" if !has(&attrs, "type") => attrs.push(("type".into(), "text".into())),
            _ => {}
        }
        for (name, value) in &attrs {
            out.push(' ');
            out.push_str(name);
            out.push_str("=\"");
            if value.is_empty() && caret.is_none() {
                *caret = Some(out.len());
            }
            out.push_str(&numbered(value, k).replace('"', "&quot;"));
            out.push('"');
        }
        out.push('>');
        if is_void(&e.tag) {
            out.push('\n');
            continue;
        }
        if e.children.is_empty() {
            match &e.text {
                Some(t) => out.push_str(&numbered(t, k)),
                None if caret.is_none() => *caret = Some(out.len()),
                None => {}
            }
        } else {
            if let Some(t) = &e.text {
                out.push_str(&numbered(t, k));
            }
            out.push('\n');
            let inner = format!("{indent}{unit}");
            for c in &e.children {
                render(c, &inner, unit, out, caret, budget)?;
            }
            out.push_str(indent);
        }
        out.push_str("</");
        out.push_str(&e.tag);
        out.push_str(">\n");
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Expande con el cursor al final del texto.
    fn at_end(text: &str, unit: &str) -> Option<Expansion> {
        expand_abbreviation(text, text.len(), unit)
    }

    #[test]
    fn expands_a_list_with_repeated_items() {
        let e = at_end("ul>li.item*2", "  ").unwrap();
        assert_eq!(e.start, 0);
        assert_eq!(e.text, "<ul>\n  <li class=\"item\"></li>\n  <li class=\"item\"></li>\n</ul>");
        // El cursor queda dentro del primer elemento vacío.
        assert_eq!(&e.text[..e.caret], "<ul>\n  <li class=\"item\">");
    }

    #[test]
    fn a_class_alone_is_a_div_and_text_goes_inside() {
        let e = at_end("  .box{Hola mundo}", "  ").unwrap();
        assert_eq!(e.start, 2);
        assert_eq!(e.text, "<div class=\"box\">Hola mundo</div>");
        assert_eq!(e.caret, e.text.len());
    }

    #[test]
    fn plain_words_and_prose_are_left_alone() {
        assert_eq!(at_end("hola", "  "), None);
        assert_eq!(at_end("Ver ej.", "  "), None);
        assert_eq!(at_end("hola.mundo", "  "), None);
        assert_eq!(at_end("", "  "), None);
        // Una etiqueta conocida sola sí.
        assert_eq!(at_end("p", "  ").unwrap().text, "<p></p>");
    }

    #[test]
    fn siblings_and_climbing_up() {
        let e = at_end("div>p+p^footer", "\t").unwrap();
        assert_eq!(e.text, "<div>\n\t<p></p>\n\t<p></p>\n</div>\n<footer></footer>");
        let e = at_end("div>section>p^^footer", "\t").unwrap();
        assert_eq!(e.text, "<div>\n\t<section>\n\t\t<p></p>\n\t</section>\n</div>\n<footer></footer>");
    }

    #[test]
    fn numbers_repetitions() {
        let e = at_end("li#item$.n$${Elemento $}*2", "").unwrap();
        assert_eq!(
            e.text,
            "<li id=\"item1\" class=\"n01\">Elemento 1</li>\n<li id=\"item2\" class=\"n02\">Elemento 2</li>"
        );
    }

    #[test]
    fn attributes_with_quotes_spaces_and_defaults() {
        let e = at_end("a[title=\"Ir al inicio\" target=_blank]{Inicio}", "").unwrap();
        assert_eq!(e.text, "<a title=\"Ir al inicio\" target=\"_blank\" href=\"\">Inicio</a>");
        // El cursor va al primer atributo vacío: el href.
        assert!(e.text[..e.caret].ends_with("href=\""));
        let e = at_end("img", "").unwrap();
        assert_eq!(e.text, "<img src=\"\" alt=\"\">");
        let e = at_end("input[type=email required]", "").unwrap();
        assert_eq!(e.text, "<input type=\"email\" required=\"\">");
        // Las comillas de un valor no rompen el atributo.
        let e = at_end("p[title='dijo \"hola\"']", "").unwrap();
        assert_eq!(e.text, "<p title=\"dijo &quot;hola&quot;\"></p>");
    }

    #[test]
    fn rejects_bad_attribute_names_and_children_of_void_elements() {
        assert_eq!(at_end("p[data-tk-id=3]", ""), None);
        assert_eq!(at_end("p[on\"x=1]", ""), None);
        assert_eq!(at_end("img>p", ""), None);
        assert_eq!(at_end("br>span", ""), None);
    }

    #[test]
    fn works_right_after_a_tag_and_keeps_the_line_indentation() {
        let text = "<body>\n    <main>ul>li*2";
        let e = at_end(text, "  ").unwrap();
        assert_eq!(&text[e.start..], "ul>li*2");
        assert_eq!(e.text, "<ul>\n      <li></li>\n      <li></li>\n    </ul>");
        assert!(e.text[..e.caret].ends_with("      <li>"));
        // Tras una etiqueta con atributos.
        let text = "<p class=\"a b\">em";
        assert_eq!(at_end(text, "").unwrap().start, text.len() - 2);
    }

    #[test]
    fn not_inside_tags_comments_styles_or_scripts() {
        assert_eq!(at_end("<a href=\"x", ""), None);
        assert_eq!(at_end("<p class=\"x\" ", ""), None);
        assert_eq!(at_end("<!-- ul>li", ""), None);
        assert_eq!(at_end("<style>\n.box", ""), None);
        assert_eq!(at_end("<script>\nul>li", ""), None);
        // Fuera de ellos, sí.
        assert!(at_end("<!-- x -->\n<style>a{}</style>\nul>li", "").is_some());
    }

    #[test]
    fn custom_elements_are_allowed() {
        assert_eq!(at_end("mi-tarjeta.destacada", "").unwrap().text, "<mi-tarjeta class=\"destacada\"></mi-tarjeta>");
    }

    #[test]
    fn limits_repetitions_and_total_size() {
        assert_eq!(at_end("li*0", ""), None);
        assert_eq!(at_end("li*101", ""), None);
        assert!(at_end("li*100", "").is_some());
        assert_eq!(at_end("ul*100>li*100", ""), None);
    }

    #[test]
    fn cursor_in_the_middle_and_multibyte_text() {
        let text = "ñandú p.año{Señal} después";
        let cursor = text.find(" después").unwrap();
        let e = expand_abbreviation(text, cursor, "").unwrap();
        assert_eq!(&text[e.start..cursor], "p.año{Señal}");
        assert_eq!(e.text, "<p class=\"año\">Señal</p>");
        // Una posición que parte un carácter no es válida.
        assert_eq!(expand_abbreviation("ñ", 1, ""), None);
        assert_eq!(expand_abbreviation("p", 5, ""), None);
    }

    #[test]
    fn unbalanced_brackets_do_not_expand() {
        assert_eq!(at_end("p{abierto", ""), None);
        assert_eq!(at_end("p[title=x", ""), None);
        assert_eq!(at_end("pp}", ""), None);
    }
}
