//! Indentar y reducir hojas de estilo (CSS, LESS y SCSS) sin cambiar más que los espacios, los
//! saltos de línea y, al reducir, los comentarios. El texto se trocea en piezas (palabras,
//! cadenas, paréntesis, llaves, `;`, `,`, `:`, combinadores y comentarios) y cada pieza se vuelve
//! a escribir tal cual; solo cambia lo que hay entre ellas. Un texto que no se entiende (una llave
//! sin cerrar, una cadena abierta…) no se formatea: se dice qué falla y en qué línea.

/// El lenguaje de la hoja: LESS y SCSS añaden los comentarios `//`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CssFlavor {
    Css,
    Less,
    Scss,
}

impl CssFlavor {
    /// El de un archivo, por su extensión (`.less`, `.scss`; lo demás, CSS).
    pub fn of(path: &str) -> CssFlavor {
        let lower = path.to_ascii_lowercase();
        if lower.ends_with(".less") {
            CssFlavor::Less
        } else if lower.ends_with(".scss") {
            CssFlavor::Scss
        } else {
            CssFlavor::Css
        }
    }

    fn line_comments(self) -> bool {
        self != CssFlavor::Css
    }
}

/// Por qué no se pudo formatear un texto, y en qué línea (desde 1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormatError {
    pub line: usize,
    pub problem: FormatProblem,
}

/// Lo que impide formatear. Los tres últimos son del JSON.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormatProblem {
    /// Una `{` (o un `[` del JSON) que no se cierra.
    UnclosedBrace,
    /// Una `}` que no cierra nada.
    ExtraBrace,
    UnclosedString,
    UnclosedComment,
    /// Un `(` o un `[` que no se cierra.
    UnclosedParen,
    /// Un carácter que no cabe donde está.
    Unexpected(char),
    TrailingComma,
    Empty,
    /// Más de `MAX_DEPTH` niveles anidados.
    TooDeep,
}

/// Los niveles de llaves y de paréntesis (o de `[` y `{` en JSON) que se formatean. Más hondo desbordaría la pila;
/// ninguna hoja ni JSON real se acerca (`serde_json` para en 128).
pub const MAX_DEPTH: usize = 256;

fn fail<T>(line: usize, problem: FormatProblem) -> Result<T, FormatError> {
    Err(FormatError { line, problem })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Word,
    Str,
    /// `( … )` o `[ … ]`, entero.
    Group,
    Comment,
    LineComment,
    Open,
    Close,
    Semi,
    Comma,
    Colon,
    /// `>`, `+` o `~`.
    Comb,
}

#[derive(Clone, Copy, Debug)]
struct Tok<'a> {
    kind: Kind,
    text: &'a str,
    /// ¿Había espacio (o un salto de línea) justo antes?
    space: bool,
    /// ¿Empieza una línea (o el texto)?
    newline: bool,
    line: usize,
    /// Un grupo con comentarios `//` dentro: se copia tal cual, con sus saltos de línea.
    raw: bool,
}

/// Fin de la cadena que empieza en `i` (tras su comilla), o `None` si no se cierra.
fn string_end(b: &[u8], i: usize) -> Option<usize> {
    let q = b[i];
    let mut j = i + 1;
    while j < b.len() {
        match b[j] {
            // `\` y un salto de línea, también `\r\n`, siguen la cadena en la línea siguiente.
            b'\\' if b.get(j + 1) == Some(&b'\r') && b.get(j + 2) == Some(&b'\n') => j += 3,
            b'\\' => j += 2,
            c if c == q => return Some(j + 1),
            b'\n' => return None,
            _ => j += 1,
        }
    }
    None
}

fn comment_end(src: &str, i: usize) -> Option<usize> {
    src[i + 2..].find("*/").map(|k| i + 2 + k + 2)
}

/// ¿Abre `url(` el paréntesis de `i`? Dentro, `//` es parte de la dirección, no un comentario.
fn opens_url(b: &[u8], i: usize) -> bool {
    i >= 3 && b[i - 3..i].eq_ignore_ascii_case(b"url") && (i == 3 || !(b[i - 4].is_ascii_alphanumeric() || matches!(b[i - 4], b'-' | b'_')))
}

/// Fin del grupo `( … )` o `[ … ]` que empieza en `i`, con cadenas, comentarios y grupos dentro, y
/// si lleva comentarios `//` (en LESS y SCSS).
fn group_end(src: &str, i: usize, line: usize, flavor: CssFlavor) -> Result<(usize, bool), FormatError> {
    let b = src.as_bytes();
    // Cada nivel abierto, y si es un `url(`.
    let mut stack = vec![(b[i], opens_url(b, i))];
    let mut j = i + 1;
    let mut line_comments = false;
    while j < b.len() {
        match b[j] {
            b'"' | b'\'' => j = string_end(b, j).ok_or(FormatError { line, problem: FormatProblem::UnclosedString })?,
            b'/' if b.get(j + 1) == Some(&b'*') => j = comment_end(src, j).ok_or(FormatError { line, problem: FormatProblem::UnclosedComment })?,
            b'/' if flavor.line_comments() && b.get(j + 1) == Some(&b'/') && !stack.last().is_some_and(|l| l.1) => {
                line_comments = true;
                while j < b.len() && b[j] != b'\n' {
                    j += 1;
                }
            }
            b'\\' => j += 2,
            c @ (b'(' | b'[') => {
                if stack.len() == MAX_DEPTH {
                    return fail(line + src[i..j].matches('\n').count(), FormatProblem::TooDeep);
                }
                stack.push((c, c == b'(' && opens_url(b, j)));
                j += 1;
            }
            c @ (b')' | b']') => {
                let want = if c == b')' { b'(' } else { b'[' };
                if stack.pop().map(|l| l.0) != Some(want) {
                    return fail(line, FormatProblem::Unexpected(c as char));
                }
                j += 1;
                if stack.is_empty() {
                    return Ok((j, line_comments));
                }
            }
            _ => j += 1,
        }
    }
    fail(line, FormatProblem::UnclosedParen)
}

fn ends_word(b: &[u8], j: usize, flavor: CssFlavor) -> bool {
    match b[j] {
        c if c.is_ascii_whitespace() => true,
        b'{' | b'}' | b';' | b',' | b':' | b'(' | b')' | b'[' | b']' | b'"' | b'\'' | b'>' | b'+' | b'~' => true,
        b'/' => b.get(j + 1) == Some(&b'*') || (flavor.line_comments() && b.get(j + 1) == Some(&b'/')),
        _ => false,
    }
}

/// Fin de la palabra que empieza en `i`. Las interpolaciones `#{…}` y `@{…}` son parte de ella.
fn word_end(b: &[u8], i: usize, flavor: CssFlavor, line: usize) -> Result<usize, FormatError> {
    let mut j = i;
    while j < b.len() {
        match b[j] {
            b'\\' => j = (j + 2).min(b.len()),
            b'#' | b'@' if b.get(j + 1) == Some(&b'{') => {
                let mut depth = 0;
                loop {
                    match b.get(j) {
                        None => return fail(line, FormatProblem::UnclosedBrace),
                        Some(b'{') => depth += 1,
                        Some(b'}') => {
                            depth -= 1;
                            if depth == 0 {
                                j += 1;
                                break;
                            }
                        }
                        _ => {}
                    }
                    j += 1;
                }
            }
            _ if j > i && ends_word(b, j, flavor) => break,
            _ => j += 1,
        }
    }
    Ok(j)
}

fn tokenize(src: &str, flavor: CssFlavor) -> Result<Vec<Tok<'_>>, FormatError> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let (mut i, mut line, mut space, mut newline) = (0, 1, false, true);
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() {
            if c == b'\n' {
                line += 1;
                newline = true;
            }
            space = true;
            i += 1;
            continue;
        }
        let start = i;
        let mut raw = false;
        let kind = match c {
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i = comment_end(src, i).ok_or(FormatError { line, problem: FormatProblem::UnclosedComment })?;
                Kind::Comment
            }
            b'/' if flavor.line_comments() && b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
                Kind::LineComment
            }
            b'"' | b'\'' => {
                i = string_end(b, i).ok_or(FormatError { line, problem: FormatProblem::UnclosedString })?;
                Kind::Str
            }
            b'(' | b'[' => {
                (i, raw) = group_end(src, i, line, flavor)?;
                Kind::Group
            }
            b')' | b']' => return fail(line, FormatProblem::Unexpected(c as char)),
            b'{' | b'}' | b';' | b',' | b':' | b'>' | b'+' | b'~' => {
                i += 1;
                match c {
                    b'{' => Kind::Open,
                    b'}' => Kind::Close,
                    b';' => Kind::Semi,
                    b',' => Kind::Comma,
                    b':' => Kind::Colon,
                    _ => Kind::Comb,
                }
            }
            _ => {
                i = word_end(b, i, flavor, line)?;
                Kind::Word
            }
        };
        out.push(Tok { kind, text: &src[start..i], space, newline, line, raw });
        line += src[start..i].matches('\n').count();
        space = false;
        newline = false;
    }
    Ok(out)
}

/// Lo que hay en un bloque: comentarios sueltos, sentencias (`…;`) y reglas (`… { … }`).
enum Item<'a> {
    Comment { tok: Tok<'a>, trailing: bool },
    Stmt(Vec<Tok<'a>>),
    Rule { prelude: Vec<Tok<'a>>, body: Vec<Item<'a>> },
}

/// `depth` es cuántas llaves rodean el bloque.
fn parse_block<'a>(toks: &[Tok<'a>], pos: &mut usize, open: Option<usize>, depth: usize) -> Result<Vec<Item<'a>>, FormatError> {
    let mut items = Vec::new();
    loop {
        let Some(t) = toks.get(*pos) else {
            return match open {
                Some(line) => fail(line, FormatProblem::UnclosedBrace),
                None => Ok(items),
            };
        };
        match t.kind {
            Kind::Close => {
                return match open {
                    Some(_) => {
                        *pos += 1;
                        Ok(items)
                    }
                    None => fail(t.line, FormatProblem::ExtraBrace),
                };
            }
            Kind::Comment | Kind::LineComment => {
                items.push(Item::Comment { tok: *t, trailing: !t.newline && !items.is_empty() });
                *pos += 1;
                continue;
            }
            _ => {}
        }
        let mut cur = Vec::new();
        loop {
            match toks.get(*pos) {
                None => {
                    items.push(Item::Stmt(cur));
                    break;
                }
                Some(t) if t.kind == Kind::Semi => {
                    *pos += 1;
                    items.push(Item::Stmt(cur));
                    break;
                }
                Some(t) if t.kind == Kind::Close => {
                    items.push(Item::Stmt(cur));
                    break;
                }
                Some(t) if t.kind == Kind::Open => {
                    if depth == MAX_DEPTH {
                        return fail(t.line, FormatProblem::TooDeep);
                    }
                    *pos += 1;
                    let body = parse_block(toks, pos, Some(t.line), depth + 1)?;
                    items.push(Item::Rule { prelude: cur, body });
                    break;
                }
                Some(t) => {
                    cur.push(*t);
                    *pos += 1;
                }
            }
        }
    }
}

/// Dentro de un grupo, los espacios (fuera de las cadenas) se reducen a uno.
fn collapse_group(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'"' | b'\'' => {
                let end = string_end(b, i).unwrap_or(b.len());
                out.push_str(&text[i..end]);
                i = end;
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                let end = comment_end(text, i).unwrap_or(b.len());
                out.push_str(&text[i..end]);
                i = end;
            }
            // `\ ` es un carácter del nombre, no un espacio que se pueda juntar con el siguiente.
            b'\\' if i + 1 < b.len() => {
                let ch = text[i + 1..].chars().next().unwrap_or(' ');
                out.push('\\');
                out.push(ch);
                i += 1 + ch.len_utf8();
                // Tras `\` y un salto de línea, la sangría de la línea siguiente no es un espacio.
                if ch == '\r' && b.get(i) == Some(&b'\n') {
                    out.push('\n');
                    i += 1;
                }
                if matches!(ch, '\r' | '\n') {
                    while i < b.len() && matches!(b[i], b' ' | b'\t') {
                        i += 1;
                    }
                }
            }
            c if c.is_ascii_whitespace() => {
                while i < b.len() && b[i].is_ascii_whitespace() {
                    i += 1;
                }
                out.push(' ');
            }
            _ => {
                let ch = text[i..].chars().next().unwrap_or(' ');
                out.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    out
}

fn piece(t: &Tok) -> String {
    if t.kind == Kind::Group && !t.raw { collapse_group(t.text) } else { t.text.to_string() }
}

/// La pieza tal como se escribe. Al indentar, un grupo de varias líneas conserva sus saltos de
/// línea (`cont` es la sangría que sigue a la sentencia).
fn piece_in(t: &Tok, mode: Mode, cont: &str) -> String {
    if t.kind == Kind::Group && t.text.contains('\n') {
        match mode {
            Mode::Indent => return reindent_group(t.text, &cont[..cont.len().saturating_sub(1)], "\t", t.raw),
            // Uno con `//` no cabe en una línea: sus líneas quedan sin sangría.
            Mode::Minify if t.raw => return reindent_group(t.text, "", "", true),
            Mode::Minify => {}
        }
    }
    piece(t)
}

/// Un grupo de varias líneas, indentado: cada línea lleva `base` y un `step` por paréntesis
/// abierto (uno menos si empieza cerrando uno). Una línea que empieza dentro de una cadena o de un
/// comentario `/* */` se deja como está. En los grupos sin comentarios `//` (`raw`), los espacios
/// de cada línea además se reducen a uno.
fn reindent_group(text: &str, base: &str, step: &str, raw: bool) -> String {
    let b = text.as_bytes();
    // Dónde empieza cada línea, cuántos niveles hay abiertos ahí y si empieza dentro de algo.
    let mut starts = vec![(0, 0, false)];
    let mut stack: Vec<bool> = Vec::new();
    let (mut in_str, mut in_block, mut in_line) = (None, false, false);
    let mut j = 0;
    while j < b.len() {
        let c = b[j];
        if c == b'\n' {
            in_line = false;
            starts.push((j + 1, stack.len(), in_str.is_some() || in_block));
            j += 1;
            continue;
        }
        // Un `\` seguido de un salto de línea deja que el salto se cuente arriba.
        let escape = if b.get(j + 1) == Some(&b'\n') { 1 } else { 2 };
        if let Some(q) = in_str {
            if c == b'\\' {
                j += escape;
                continue;
            }
            if c == q {
                in_str = None;
            }
        } else if in_block {
            if b[j..].starts_with(b"*/") {
                in_block = false;
                j += 2;
                continue;
            }
        } else if !in_line {
            match c {
                b'"' | b'\'' => in_str = Some(c),
                b'/' if b.get(j + 1) == Some(&b'*') => {
                    in_block = true;
                    j += 2;
                    continue;
                }
                b'/' if raw && b.get(j + 1) == Some(&b'/') && !stack.last().is_some_and(|&url| url) => in_line = true,
                b'\\' => {
                    j += escape;
                    continue;
                }
                b'(' | b'[' => stack.push(c == b'(' && opens_url(b, j)),
                b')' | b']' => {
                    stack.pop();
                }
                _ => {}
            }
        }
        j += 1;
    }
    let tidy = |s: &str| if raw { s.to_string() } else { collapse_group(s) };
    let mut lines = Vec::with_capacity(starts.len());
    for (k, &(start, depth, inside)) in starts.iter().enumerate() {
        let end = starts.get(k + 1).map_or(text.len(), |n| n.0 - 1);
        let line = &text[start..end];
        if k == 0 {
            lines.push(tidy(line.trim_end()));
        } else if inside {
            lines.push(line.to_string());
        } else {
            let line = line.trim();
            if line.is_empty() {
                lines.push(String::new());
            } else {
                let d = depth - usize::from(line.starts_with([')', ']']) && depth > 0);
                lines.push(format!("{base}{}{}", step.repeat(d), tidy(line)));
            }
        }
    }
    lines.join("\n")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Indent,
    Minify,
}

fn keeps(t: &Tok, mode: Mode) -> bool {
    match t.kind {
        Kind::Comment => mode == Mode::Indent || t.text.starts_with("/*!"),
        Kind::LineComment => mode == Mode::Indent,
        _ => true,
    }
}

/// Junta piezas con un espacio donde lo había (un comentario quitado cuenta como espacio).
/// `tight` dice si junto a una pieza sobra el espacio. `cont` es la sangría que sigue a un
/// comentario `//` dentro de la línea.
fn join(toks: &[Tok], mode: Mode, tight: &dyn Fn(&Tok) -> bool, cont: &str) -> String {
    let mut out = String::new();
    let mut pending = false;
    let mut prev: Option<&Tok> = None;
    for t in toks {
        if !keeps(t, mode) {
            pending = true;
            continue;
        }
        if let Some(p) = prev {
            if p.kind == Kind::LineComment {
                out.push('\n');
                out.push_str(cont);
            } else if (t.space || pending) && !tight(p) && !tight(t) {
                out.push(' ');
            }
        }
        out.push_str(&piece_in(t, mode, cont));
        pending = false;
        prev = Some(t);
    }
    // Lo que se escriba después no puede quedar dentro del comentario.
    if prev.is_some_and(|p| p.kind == Kind::LineComment) {
        out.push('\n');
        out.push_str(cont);
    }
    out
}

/// Separa los comentarios `//` del final (que irían delante de un `;` o de una `{`).
fn split_line_comments<'t, 'a>(toks: &'t [Tok<'a>]) -> (&'t [Tok<'a>], &'t [Tok<'a>]) {
    let keep = toks.iter().rposition(|t| t.kind != Kind::LineComment).map_or(0, |p| p + 1);
    toks.split_at(keep)
}

fn is_at(toks: &[Tok]) -> bool {
    toks.iter().find(|t| keeps(t, Mode::Minify) && t.kind != Kind::Comment).is_some_and(|t| t.text.starts_with('@'))
}

/// La posición del `:` que separa propiedad y valor, si la sentencia es una declaración: delante
/// solo hay un nombre (no `&:extend(…)` ni `@extend a:hover`).
fn colon_of(toks: &[Tok]) -> Option<usize> {
    let k = toks.iter().position(|t| t.kind == Kind::Colon)?;
    let mut names = toks[..k].iter().filter(|t| !matches!(t.kind, Kind::Comment | Kind::LineComment));
    let name = names.next()?;
    (names.next().is_none() && name.kind == Kind::Word && name.text != "&").then_some(k)
}

fn stmt_text(toks: &[Tok], mode: Mode, cont: &str) -> String {
    let comma = |t: &Tok| mode == Mode::Minify && t.kind == Kind::Comma;
    let none = |_: &Tok| false;
    match colon_of(toks) {
        Some(k) => {
            let prop = join(&toks[..k], mode, &none, cont);
            let value = join(&toks[k + 1..], mode, &comma, cont);
            // `--e:` vacío lo rechazan algunos motores antiguos: `--e: ` vale en todos.
            let empty_custom = value.is_empty() && prop.starts_with("--");
            if mode == Mode::Indent || empty_custom { format!("{prop}: {value}") } else { format!("{prop}:{value}") }
        }
        None => join(toks, mode, &comma, cont),
    }
}

fn prelude_text(toks: &[Tok], mode: Mode, indent: &str, cont: &str) -> String {
    let at = is_at(toks);
    match mode {
        Mode::Minify => {
            let tight = |t: &Tok| t.kind == Kind::Comma || (!at && t.kind == Kind::Comb);
            join(toks, mode, &tight, cont)
        }
        Mode::Indent if at => join(toks, mode, &|_| false, cont),
        Mode::Indent => {
            let parts: Vec<String> = toks
                .split(|t| t.kind == Kind::Comma)
                .map(|part| join(part, mode, &|_| false, cont))
                .collect();
            parts.join(&format!(",\n{indent}"))
        }
    }
}

fn render_indent(items: &[Item], level: usize, top: bool, out: &mut Vec<String>) {
    let indent = "\t".repeat(level);
    let cont = "\t".repeat(level + 1);
    let mut prev_rule = false;
    let mut first = true;
    for item in items {
        match item {
            Item::Comment { tok, trailing: true } if !first => {
                if let Some(last) = out.last_mut() {
                    last.push(' ');
                    last.push_str(tok.text);
                }
                continue;
            }
            _ => {}
        }
        let is_rule = matches!(item, Item::Rule { .. });
        if top && !first && (prev_rule || (is_rule && !matches!(item, Item::Comment { .. }) && !last_was_comment(out))) {
            out.push(String::new());
        }
        match item {
            Item::Comment { tok, .. } => out.push(format!("{indent}{}", tok.text)),
            Item::Stmt(toks) => {
                // Un `//` al final va tras el `;`, no delante.
                let (toks, notes) = split_line_comments(toks);
                let mut line = format!("{indent}{};", stmt_text(toks, Mode::Indent, &cont));
                for (n, note) in notes.iter().enumerate() {
                    if n == 0 {
                        line.push(' ');
                        line.push_str(note.text);
                    } else {
                        out.push(std::mem::take(&mut line));
                        line = format!("{indent}{}", note.text);
                    }
                }
                out.push(line);
            }
            Item::Rule { prelude, body } => {
                // Un `//` antes de la llave va en su línea, encima.
                let (prelude, notes) = split_line_comments(prelude);
                out.extend(notes.iter().map(|n| format!("{indent}{}", n.text)));
                let head = prelude_text(prelude, Mode::Indent, &indent, &cont);
                out.push(if head.is_empty() { format!("{indent}{{") } else { format!("{indent}{head} {{") });
                render_indent(body, level + 1, false, out);
                out.push(format!("{indent}}}"));
            }
        }
        prev_rule = is_rule;
        first = false;
    }
}

/// ¿La última línea escrita es un comentario suelto (que va pegado a la regla que lo sigue)?
fn last_was_comment(out: &[String]) -> bool {
    out.last().is_some_and(|l| {
        let l = l.trim_start();
        // Una línea de comentarios (que pueden acabar en un `//`): una regla o una sentencia
        // nunca empiezan por uno.
        l.starts_with("/*") || l.starts_with("//")
    })
}

fn render_minify(items: &[Item], top: bool, out: &mut String) {
    let kept: Vec<&Item> = items
        .iter()
        .filter(|i| !matches!(i, Item::Comment { tok, .. } if !keeps(tok, Mode::Minify)))
        .collect();
    for (n, item) in kept.iter().enumerate() {
        match item {
            Item::Comment { tok, .. } => out.push_str(tok.text),
            Item::Stmt(toks) => {
                out.push_str(&stmt_text(toks, Mode::Minify, ""));
                let last = !kept[n + 1..].iter().any(|i| !matches!(i, Item::Comment { .. }));
                if top || !last {
                    out.push(';');
                }
            }
            Item::Rule { prelude, body } => {
                out.push_str(&prelude_text(prelude, Mode::Minify, "", ""));
                out.push('{');
                render_minify(body, false, out);
                out.push('}');
            }
        }
    }
}

fn parse(src: &str, flavor: CssFlavor) -> Result<Vec<Item<'_>>, FormatError> {
    let toks = tokenize(src, flavor)?;
    let mut pos = 0;
    parse_block(&toks, &mut pos, None, 0)
}

/// Los `\r\n` que quedan dentro de comentarios, cadenas y grupos, como `\n`: todo el resultado
/// usa `\n`.
fn lf_only(text: String) -> String {
    if text.contains('\r') { text.replace("\r\n", "\n") } else { text }
}

/// Indenta la hoja con tabulaciones a partir del nivel `level`: cada declaración en su línea,
/// cada selector de una lista en la suya, las reglas anidadas un nivel más y una línea en blanco
/// entre las reglas de primer nivel. El resultado usa `\n` y acaba en salto de línea (vacío si no
/// hay nada).
pub fn indent_css(src: &str, flavor: CssFlavor, level: usize) -> Result<String, FormatError> {
    let items = parse(src, flavor)?;
    let mut lines = Vec::new();
    render_indent(&items, level, true, &mut lines);
    if lines.is_empty() {
        return Ok(String::new());
    }
    let mut out = lines.join("\n");
    out.push('\n');
    Ok(lf_only(out))
}

/// Reduce la hoja a una línea: sin comentarios (salvo los `/*! … */`) ni espacios que no hagan
/// falta, y sin el último `;` de cada bloque.
pub fn minify_css(src: &str, flavor: CssFlavor) -> Result<String, FormatError> {
    let items = parse(src, flavor)?;
    let mut out = String::new();
    render_minify(&items, true, &mut out);
    Ok(lf_only(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: CssFlavor = CssFlavor::Css;

    fn ind(s: &str) -> String {
        indent_css(s, C, 0).unwrap()
    }
    fn min(s: &str) -> String {
        minify_css(s, C).unwrap()
    }

    #[test]
    fn indents_one_declaration_per_line() {
        assert_eq!(ind("a{color:red;margin:0}"), "a {\n\tcolor: red;\n\tmargin: 0;\n}\n");
        assert_eq!(indent_css("a{b:c}", C, 2).unwrap(), "\t\ta {\n\t\t\tb: c;\n\t\t}\n");
        assert_eq!(ind("a{}b{c:d}"), "a {\n}\n\nb {\n\tc: d;\n}\n");
        assert_eq!(ind("  \n "), "");
    }

    #[test]
    fn selector_lists_one_per_line_but_not_inside_parens() {
        assert_eq!(ind("a,b:not(c, d){x:y}"), "a,\nb:not(c, d) {\n\tx: y;\n}\n");
        assert_eq!(ind("@media screen , print{a{b:c}}"), "@media screen , print {\n\ta {\n\t\tb: c;\n\t}\n}\n");
    }

    #[test]
    fn nested_rules_go_one_level_deeper() {
        assert_eq!(ind("@media (min-width:100px){a{b:c}}"), "@media (min-width:100px) {\n\ta {\n\t\tb: c;\n\t}\n}\n");
        assert_eq!(min("@media (min-width:100px){a{b:c}}"), "@media (min-width:100px){a{b:c}}");
        assert_eq!(min("@import url(a.css);\n@charset \"x\""), "@import url(a.css);@charset \"x\";");
    }

    #[test]
    fn comments_keep_their_place() {
        assert_eq!(ind("/* cabecera */\n.h{a:b; /* nota */\nc:d}"), "/* cabecera */\n.h {\n\ta: b; /* nota */\n\tc: d;\n}\n");
        assert_eq!(ind("a{b:c}\n/* pie */"), "a {\n\tb: c;\n}\n\n/* pie */\n");
        assert_eq!(ind("a{/* x */b:c}"), "a {\n\t/* x */\n\tb: c;\n}\n");
        assert_eq!(min("/* x */a{b:c /* y */ d}/*! lic */"), "a{b:c d}/*! lic */");
        // Un comentario quitado separa como un espacio.
        assert_eq!(min("a{b:1px/**/solid}"), "a{b:1px solid}");
    }

    const OLD: &str = ".x{*zoom:1;_height:1px;filter:progid:DXImageTransform.Microsoft.Alpha(opacity=50);color:red\\9;background:url(a.png) no-repeat 0 0}\na :hover , a:hover>b{x:y}";

    #[test]
    fn old_browser_hacks_survive() {
        assert_eq!(
            ind(OLD),
            ".x {\n\t*zoom: 1;\n\t_height: 1px;\n\tfilter: progid:DXImageTransform.Microsoft.Alpha(opacity=50);\n\tcolor: red\\9;\n\tbackground: url(a.png) no-repeat 0 0;\n}\n\na :hover,\na:hover>b {\n\tx: y;\n}\n"
        );
        assert_eq!(
            min(OLD),
            ".x{*zoom:1;_height:1px;filter:progid:DXImageTransform.Microsoft.Alpha(opacity=50);color:red\\9;background:url(a.png) no-repeat 0 0}a :hover,a:hover>b{x:y}"
        );
    }

    #[test]
    fn minify_keeps_needed_spaces() {
        assert_eq!(min("a :hover { b : calc(1px  +  2px) ; c: 1px  solid ; }"), "a :hover{b:calc(1px + 2px);c:1px solid}");
        assert_eq!(min("a > b ~ c + d , e [a=\"b  c\"] { x : y , z }"), "a>b~c+d,e [a=\"b  c\"]{x:y,z}");
        assert_eq!(min("a{b:c !important}"), "a{b:c !important}");
        assert_eq!(min("@font-face{font-family:\"A  B\";src:url( 'x.woff' )}"), "@font-face{font-family:\"A  B\";src:url( 'x.woff' )}");
        assert_eq!(min("@media screen and (max-width : 600px){a{b:c}}"), "@media screen and (max-width : 600px){a{b:c}}");
        assert_eq!(min("a{unicode-range:U+0025-00FF}"), "a{unicode-range:U+0025-00FF}");
    }

    #[test]
    fn less_and_scss() {
        let less = ".a{ // nota\n  color:@c; .m(); &:hover{x:y} b{ c: @{v}d } background:url(//cdn.x/a.png) }";
        assert_eq!(
            indent_css(less, CssFlavor::Less, 0).unwrap(),
            ".a {\n\t// nota\n\tcolor: @c;\n\t.m();\n\t&:hover {\n\t\tx: y;\n\t}\n\tb {\n\t\tc: @{v}d;\n\t}\n\tbackground: url(//cdn.x/a.png);\n}\n"
        );
        assert_eq!(minify_css(less, CssFlavor::Less).unwrap(), ".a{color:@c;.m();&:hover{x:y}b{c:@{v}d}background:url(//cdn.x/a.png)}");
        let scss = "$x : 1px;\n.a{ #{$p}-top: $x; // fin\n }";
        assert_eq!(indent_css(scss, CssFlavor::Scss, 0).unwrap(), "$x: 1px;\n\n.a {\n\t#{$p}-top: $x; // fin\n}\n");
        assert_eq!(minify_css(scss, CssFlavor::Scss).unwrap(), "$x:1px;.a{#{$p}-top:$x}");
        // En CSS, `//` no es un comentario.
        assert_eq!(min("a{b:c//d}"), "a{b:c//d}");
        assert_eq!(CssFlavor::of("x/Y.SCSS"), CssFlavor::Scss);
        assert_eq!(CssFlavor::of("a.less"), CssFlavor::Less);
        assert_eq!(CssFlavor::of("a.css"), CssFlavor::Css);
    }

    #[test]
    fn broken_css_is_refused_with_its_line() {
        let err = |s: &str| indent_css(s, C, 0).unwrap_err();
        assert_eq!(err("a{b:c;\nd{e:f}"), FormatError { line: 1, problem: FormatProblem::UnclosedBrace });
        assert_eq!(err("a{b:c}\n}"), FormatError { line: 2, problem: FormatProblem::ExtraBrace });
        assert_eq!(err("a{b:\"c}"), FormatError { line: 1, problem: FormatProblem::UnclosedString });
        assert_eq!(err("a{}\n\n/* x"), FormatError { line: 3, problem: FormatProblem::UnclosedComment });
        assert_eq!(err("a{b:url(c}"), FormatError { line: 1, problem: FormatProblem::UnclosedParen });
        assert_eq!(minify_css("a{b:c", C).unwrap_err().problem, FormatProblem::UnclosedBrace);
    }

    struct Random(u64);
    impl Random {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn pick<'a>(&mut self, xs: &[&'a str]) -> &'a str {
            xs[(self.next() % xs.len() as u64) as usize]
        }
    }

    fn sheet(r: &mut Random, depth: usize) -> String {
        sheet_in(r, depth, false)
    }

    /// Con `scss`, también comentarios `//` al final de las líneas, mapas de varias líneas con
    /// comentarios dentro y `url(//…)`.
    fn sheet_in(r: &mut Random, depth: usize, scss: bool) -> String {
        const SEL: &[&str] = &["a", ".b", "#c", "a:hover", "a :hover", "ul>li", "a + b", "x ~ y", "[d=\"e f\"]", "p::before", "*", "div.x:not(.y, .z)"];
        const PROP: &[&str] = &["color", "*zoom", "_height", "margin", "background", "font-family", "filter"];
        const VAL: &[&str] = &["red", "0", "1px  solid #000", "url(a.png)", "calc(1px + 2px)", "\"A  B\", serif", "progid:DX.A(opacity=50)", "red\\9", "rgba( 0 , 0 , 0 , .5 )", "1e+3", "U+0-7F"];
        const WS_CSS: &[&str] = &["", " ", "\n", "  \n\t", ""];
        const WS_SCSS: &[&str] = &["", " ", "\n", " // n\n", "  // a ) b\n\t"];
        const VAL_SCSS: &[&str] = &["(\n  s: 1px, // uno\n  m: 2px\n)", "url(//cdn.x/a.png)", "fn($a, // x\n $b)"];
        let ws = if scss { WS_SCSS } else { WS_CSS };
        let mut s = String::new();
        for _ in 0..(r.next() % 4 + 1) {
            s.push_str(r.pick(ws));
            match r.next() % 6 {
                0 => s.push_str("/* c */"),
                1 if depth < 2 => {
                    s.push_str("@media (max-width:");
                    s.push_str(r.pick(&["600px", " 10em "]));
                    s.push_str("){");
                    s.push_str(&sheet_in(r, depth + 1, scss));
                    s.push('}');
                }
                _ => {
                    s.push_str(r.pick(SEL));
                    if r.next().is_multiple_of(3) {
                        s.push_str(r.pick(&[",", " , ", ",\n"]));
                        s.push_str(r.pick(SEL));
                    }
                    s.push_str(r.pick(ws));
                    s.push('{');
                    for k in 0..(r.next() % 4) {
                        if k > 0 {
                            s.push(';');
                        }
                        s.push_str(r.pick(ws));
                        s.push_str(r.pick(PROP));
                        s.push_str(r.pick(&[":", " : ", ":\n"]));
                        s.push_str(if scss && r.next().is_multiple_of(3) { r.pick(VAL_SCSS) } else { r.pick(VAL) });
                        if r.next().is_multiple_of(5) {
                            s.push_str(" /* v */");
                        }
                    }
                    if r.next().is_multiple_of(2) {
                        s.push(';');
                    }
                    s.push_str(r.pick(ws));
                    s.push('}');
                }
            }
        }
        s
    }

    /// Las piezas sin espacios ni comentarios, y sin los `;` que cierran un bloque o el texto.
    fn pieces(s: &str) -> Vec<String> {
        pieces_in(s, C)
    }

    fn pieces_in(s: &str, flavor: CssFlavor) -> Vec<String> {
        let toks: Vec<Tok> = tokenize(s, flavor).unwrap().into_iter().filter(|t| !matches!(t.kind, Kind::Comment | Kind::LineComment)).collect();
        toks.iter()
            .enumerate()
            .filter(|(n, t)| !(t.kind == Kind::Semi && toks.get(n + 1).is_none_or(|u| u.kind == Kind::Close)))
            // La sangría de las líneas de un grupo con `//` es espacio, no pieza.
            .map(|(_, t)| if t.raw { t.text.lines().map(str::trim_start).collect::<Vec<_>>().join("\n") } else { piece(t) })
            .collect()
    }

    #[test]
    fn formatting_changes_only_spaces() {
        let mut r = Random(0x2026_1224);
        for _ in 0..2000 {
            let s = sheet(&mut r, 0);
            let (i, m) = (ind(&s), min(&s));
            assert_eq!(pieces(&i), pieces(&s), "indentar cambió piezas de {s:?}:\n{i}");
            assert_eq!(pieces(&m), pieces(&s), "reducir cambió piezas de {s:?}:\n{m}");
            assert_eq!(ind(&i), i, "indentar dos veces cambia {s:?}");
            assert_eq!(min(&i), m, "reducir lo indentado no da lo mismo: {s:?}");
            assert_eq!(min(&m), m, "reducir dos veces cambia {s:?}");
        }
    }

    #[test]
    fn scss_line_comments_change_only_spaces() {
        let f = CssFlavor::Scss;
        let mut r = Random(0x2026_1225);
        for _ in 0..2000 {
            let s = sheet_in(&mut r, 0, true);
            let (i, m) = (indent_css(&s, f, 0).unwrap(), minify_css(&s, f).unwrap());
            assert_eq!(pieces_in(&i, f), pieces_in(&s, f), "indentar cambió piezas de {s:?}:\n{i}");
            assert_eq!(pieces_in(&m, f), pieces_in(&s, f), "reducir cambió piezas de {s:?}:\n{m}");
            assert_eq!(indent_css(&i, f, 0).unwrap(), i, "indentar dos veces cambia {s:?}");
            assert_eq!(minify_css(&i, f).unwrap(), m, "reducir lo indentado no da lo mismo: {s:?}");
            assert_eq!(minify_css(&m, f).unwrap(), m, "reducir dos veces cambia {s:?}");
        }
    }

    #[test]
    fn line_comments_never_swallow_code() {
        let f = CssFlavor::Scss;
        let map = "$bp: (\n  small: 576px, // phones :)\n  medium: 768px\n);\na{b:c}";
        let m = minify_css(map, f).unwrap();
        assert!(m.contains("// phones :)\n") && m.ends_with(");a{b:c}"), "{m}");
        let i = indent_css(map, f, 0).unwrap();
        assert!(i.contains("// phones :)\n") && i.contains("medium: 768px\n)") && i.ends_with("a {\n\tb: c;\n}\n"), "{i}");
        // Antes de la llave de una regla, y al final de la última declaración.
        assert_eq!(indent_css(".a // c\n{x:y}", f, 0).unwrap(), "// c\n.a {\n\tx: y;\n}\n");
        let last = indent_css(".a{b:c // n\n}", f, 0).unwrap();
        assert_eq!(last, ".a {\n\tb: c; // n\n}\n");
        assert_eq!(indent_css(&last, f, 0).unwrap(), last);
    }

    #[test]
    fn extend_is_not_a_declaration() {
        assert_eq!(indent_css(".a{&:extend(.b all);}", CssFlavor::Less, 0).unwrap(), ".a {\n\t&:extend(.b all);\n}\n");
        assert_eq!(indent_css(".a{@extend .b:hover;}", CssFlavor::Scss, 0).unwrap(), ".a {\n\t@extend .b:hover;\n}\n");
        assert_eq!(indent_css(".a{#{$p}-x :1}", CssFlavor::Scss, 0).unwrap(), ".a {\n\t#{$p}-x: 1;\n}\n");
    }

    #[test]
    fn escaped_space_in_a_group_keeps_the_next_space() {
        // `\ ` es un espacio del nombre; el espacio siguiente separa dos selectores.
        assert_eq!(min(":not(.a\\  .b){x:y}"), ":not(.a\\  .b){x:y}");
        assert_eq!(ind(":not(.a\\   .b){x:y}"), ":not(.a\\  .b) {\n\tx: y;\n}\n");
    }

    #[test]
    fn multi_line_groups_keep_their_lines() {
        let f = CssFlavor::Scss;
        let map = "$m: (\n  a: 1,\n      b: (\n c: 2\n )\n);";
        let i = indent_css(map, f, 0).unwrap();
        assert_eq!(i, "$m: (\n\ta: 1,\n\tb: (\n\t\tc: 2\n\t)\n);\n");
        assert_eq!(indent_css(&i, f, 0).unwrap(), i);
        assert_eq!(indent_css(map, f, 2).unwrap(), "\t\t$m: (\n\t\t\ta: 1,\n\t\t\tb: (\n\t\t\t\tc: 2\n\t\t\t)\n\t\t);\n");
        assert_eq!(minify_css(map, f).unwrap(), "$m:( a: 1, b: ( c: 2 ) );");
        // Con comentarios `//` dentro, también; un `(` del comentario no cuenta.
        let noted = ".a{\n$m: (\n  s: 1, // uno (\n        m: 2\n    );\n}";
        assert_eq!(indent_css(noted, f, 0).unwrap(), ".a {\n\t$m: (\n\t\ts: 1, // uno (\n\t\tm: 2\n\t);\n}\n");
        // Una línea que empieza dentro de un comentario o de una cadena no se toca.
        let inside = "a{b: f(1, /* x\n     y */ 2, \"p\\\n   q\")}";
        assert_eq!(ind(inside), "a {\n\tb: f(1, /* x\n     y */ 2, \"p\\\n   q\");\n}\n");
    }

    #[test]
    fn accents_in_a_multi_line_group_do_not_break_it() {
        let s = "a{b:f(1, /* café */\n2, \"ñ\",\n/* año\n más */ 3)}";
        let i = ind(s);
        assert_eq!(i, "a {\n\tb: f(1, /* café */\n\t\t2, \"ñ\",\n\t\t/* año\n más */ 3);\n}\n");
        assert_eq!(ind(&i), i);
    }

    #[test]
    fn escaped_line_break_in_a_group_minifies_the_same_after_indenting() {
        let s = "a{b:f(1\\\n2)}";
        assert_eq!(min(&ind(s)), min(s));
        assert_eq!(min("a{b:f(1\\\r\n   2)}"), "a{b:f(1\\\n2)}");
    }

    #[test]
    fn escaped_crlf_in_a_string_is_not_an_open_string() {
        assert_eq!(min("a{b:\"p\\\r\nq\"}"), "a{b:\"p\\\nq\"}");
        assert_eq!(min("a{b:f(\"p\\\r\nq\")}"), "a{b:f(\"p\\\nq\")}");
    }

    #[test]
    fn indented_text_uses_only_lf() {
        let s = "a{\r\nb: f(1, /* x\r\n y */ 2,\r\n 3);\r\n/* c\r\n d */\r\n}";
        let i = ind(s);
        assert!(!i.contains('\r'), "{i:?}");
        assert_eq!(ind(&i), i);
    }

    #[test]
    fn deep_parentheses_are_too_deep() {
        on_small_stack(|| {
            let nest = |n: usize| format!("a{{b:{}1{}}}", "(\n".repeat(n), ")".repeat(n));
            assert!(ind(&nest(MAX_DEPTH)).len() < 200_000);
            let want = FormatError { line: MAX_DEPTH + 1, problem: FormatProblem::TooDeep };
            assert_eq!(indent_css(&nest(MAX_DEPTH + 1), C, 0), Err(want.clone()));
            assert_eq!(minify_css(&nest(MAX_DEPTH + 1), C), Err(want));
            assert_eq!(minify_css(&nest(100_000), C).unwrap_err().problem, FormatProblem::TooDeep);
        });
    }

    #[test]
    fn empty_custom_property_keeps_a_space() {
        assert_eq!(min("a{--e: ;b:c}"), "a{--e: ;b:c}");
        assert_eq!(min("a{b:c;--e:}"), "a{b:c;--e: }");
        assert_eq!(ind("a{--e: ;}"), "a {\n\t--e: ;\n}\n");
    }

    /// Corre `f` en un hilo con 1 MB de pila, la de la ventana principal en Windows.
    fn on_small_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        std::thread::Builder::new().stack_size(1 << 20).spawn(f).unwrap().join().unwrap()
    }

    #[test]
    fn too_deep_is_an_error_not_a_crash() {
        on_small_stack(|| {
            let nest = |n: usize| format!("{}x:y;{}", "a{\n".repeat(n), "}".repeat(n));
            let ok = nest(MAX_DEPTH);
            assert!(indent_css(&ok, C, 0).is_ok() && minify_css(&ok, C).is_ok());
            let deep = nest(MAX_DEPTH + 1);
            let want = FormatError { line: MAX_DEPTH + 1, problem: FormatProblem::TooDeep };
            assert_eq!(indent_css(&deep, C, 0), Err(want.clone()));
            assert_eq!(minify_css(&deep, C), Err(want));
            assert_eq!(minify_css(&nest(100_000), C).unwrap_err().problem, FormatProblem::TooDeep);
        });
    }

    #[test]
    #[ignore = "medida: cargo test --release -p temiktli-core --lib a_large_sheet -- --ignored --nocapture"]
    fn a_large_sheet_is_formatted_quickly() {
        let mut r = Random(7);
        let mut s = String::new();
        while s.len() < 1 << 20 {
            s.push_str(&sheet(&mut r, 0));
        }
        let t = std::time::Instant::now();
        let i = ind(&s);
        let mid = t.elapsed();
        min(&i);
        println!("1 MB: indentar {:?}, reducir {:?}", mid, t.elapsed() - mid);
        assert!(t.elapsed().as_secs_f64() < 1.0);
    }
}
