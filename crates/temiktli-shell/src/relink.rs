//! Enlaces entre los archivos del sitio: encontrarlos (`href`/`src` en HTML, `url()` y
//! `@import` en CSS), saber a qué archivo apuntan y reescribirlos cuando ese archivo cambia
//! de nombre. Todo es texto puro: no toca el disco.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Html,
    Css,
}

/// Tipo de archivo que puede contener enlaces, según su extensión.
pub fn kind_of(rel: &str) -> Option<Kind> {
    let ext = rel.rsplit_once('.')?.1.to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" | "dwt" | "lbi" | "aspx" | "ascx" | "master" => Some(Kind::Html),
        "css" => Some(Kind::Css),
        _ => None,
    }
}

/// Un enlace dentro de un texto: rango en bytes de su valor (sin comillas).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkRef {
    pub start: usize,
    pub end: usize,
    pub value: String,
}

/// Todos los enlaces del texto, en orden. En HTML son los atributos `href` y `src` de las
/// etiquetas (no `data-href`, ni texto suelto); en CSS, `url(...)` y `@import "…"`.
pub fn scan(text: &str, kind: Kind) -> Vec<LinkRef> {
    match kind {
        Kind::Html => scan_html(text, false),
        Kind::Css => scan_css(text),
    }
}

fn push_ref(out: &mut Vec<LinkRef>, text: &str, start: usize, end: usize) {
    if start < end {
        out.push(LinkRef { start, end, value: text[start..end].to_string() });
    }
}

/// Si en `i` empieza un bloque de código de servidor (`<% … %>`, también `<%-- … --%>`), el
/// índice justo después de él (el final del texto si no se cierra). Se cierra en el primer `%>`,
/// aunque esté dentro de una cadena del código; si empieza por `<%--`, en el primer `--%>`
/// después de la apertura: la misma regla que el núcleo.
fn block_end(text: &str, i: usize) -> Option<usize> {
    let b = text.as_bytes();
    if b.get(i) != Some(&b'<') || b.get(i + 1) != Some(&b'%') {
        return None;
    }
    let (from, close) = if text[i..].starts_with("<%--") { (i + 4, "--%>") } else { (i + 2, "%>") };
    Some(text[from..].find(close).map_or(b.len(), |e| from + e + close.len()))
}

/// Avanza una posición, saltando entero un bloque de código si empieza ahí: lo de dentro nunca
/// se lee como marcado.
fn step(text: &str, i: usize) -> usize {
    block_end(text, i).unwrap_or(i + 1)
}

/// Los `href` y `src` y, si `all`, lo demás que lleva una ruta: `poster`, `background`, `action`,
/// `data`, cada imagen de `srcset` y los `url()` de `style`.
fn scan_html(text: &str, all: bool) -> Vec<LinkRef> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        if let Some(end) = block_end(text, i) {
            i = end;
            continue;
        }
        if text[i..].starts_with("<!--") {
            // Un `-->` dentro de un bloque de código no cierra el comentario.
            let mut j = i + 4;
            while j < b.len() && !b[j..].starts_with(b"-->") {
                j = step(text, j);
            }
            i = (j + 3).min(b.len());
            continue;
        }
        i += 1;
        // Nombre de la etiqueta (o `!doctype`, `/p`…): no lleva atributos que nos importen.
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' {
            i = step(text, i);
        }
        // Atributos hasta el `>` que cierra la etiqueta (fuera de comillas y de bloques).
        while i < b.len() && b[i] != b'>' {
            while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
                i += 1;
            }
            let name_start = i;
            while i < b.len() && !b[i].is_ascii_whitespace() && !matches!(b[i], b'=' | b'>' | b'/') {
                i = step(text, i);
            }
            let name = text[name_start..i].to_ascii_lowercase();
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= b.len() || b[i] != b'=' {
                continue;
            }
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            let (start, end) = match b.get(i) {
                Some(&q @ (b'"' | b'\'')) => {
                    let start = i + 1;
                    let mut end = start;
                    while end < b.len() && b[end] != q {
                        end = step(text, end);
                    }
                    i = (end + 1).min(b.len());
                    (start, end.min(b.len()))
                }
                _ => {
                    let start = i;
                    while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' {
                        i = step(text, i);
                    }
                    (start, i)
                }
            };
            // Un valor con código de servidor no se sabe a dónde apunta: ni se lee ni se reescribe.
            if text[start..end].contains("<%") {
                continue;
            }
            match name.as_str() {
                "href" | "src" => push_ref(&mut out, text, start, end),
                "poster" | "background" | "action" | "data" if all => push_ref(&mut out, text, start, end),
                "style" if all => {
                    out.extend(scan_css(&text[start..end]).into_iter().map(|r| LinkRef { start: start + r.start, end: start + r.end, ..r }));
                }
                "srcset" if all => {
                    // «ruta tamaño, ruta tamaño»: una coma dentro de una ruta no lleva espacio detrás.
                    let mut at = start;
                    for part in text[start..end].split_inclusive(", ") {
                        let lead = part.len() - part.trim_start().len();
                        let url = part.trim_start().split(|c: char| c.is_ascii_whitespace()).next().unwrap_or("").trim_end_matches(',');
                        push_ref(&mut out, text, at + lead, at + lead + url.len());
                        at += part.len();
                    }
                }
                _ => {}
            }
        }
    }
    out
}

fn scan_css(text: &str) -> Vec<LinkRef> {
    let b = text.as_bytes();
    let lower = text.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let rest = &lower[i..];
        if let Some(body) = rest.strip_prefix("/*") {
            i = body.find("*/").map_or(b.len(), |e| i + 2 + e + 2);
        } else if rest.starts_with("url(") {
            i += 4;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            let (start, end, next) = match b.get(i) {
                Some(&q @ (b'"' | b'\'')) => {
                    let start = i + 1;
                    let end = text[start..].find(q as char).map_or(b.len(), |e| start + e);
                    (start, end, end + 1)
                }
                _ => {
                    let start = i;
                    let end = text[start..].find(')').map_or(b.len(), |e| start + e);
                    (start, start + text[start..end].trim_end().len(), end)
                }
            };
            push_ref(&mut out, text, start, end);
            i = next.min(b.len());
        } else if rest.starts_with("@import") {
            i += "@import".len();
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if let Some(&q @ (b'"' | b'\'')) = b.get(i) {
                let start = i + 1;
                let end = text[start..].find(q as char).map_or(b.len(), |e| start + e);
                push_ref(&mut out, text, start, end);
                i = (end + 1).min(b.len());
            }
        } else {
            i += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
    out
}

/// ¿Es de una `<base>` el atributo cuyo valor empieza en `start`?
fn in_base_tag(text: &str, start: usize) -> bool {
    let tag = &text.as_bytes()[text[..start].rfind('<').map_or(start, |i| i + 1)..start];
    tag.len() > 4 && tag[..4].eq_ignore_ascii_case(b"base") && !tag[4].is_ascii_alphanumeric()
}

/// La carpeta (acabada en `/`; vacía, la raíz) que fija la `<base>` de la página `rel`. `None` si no la
/// fija; `Some(None)` si está fuera del sitio o no se sabe (la escribe el servidor).
fn base_dir(text: &str, rel: &str) -> Option<Option<String>> {
    // Leer la página entera solo si puede haberla.
    if !text.as_bytes().windows(5).any(|w| w.eq_ignore_ascii_case(b"<base")) {
        return None;
    }
    let href = temiktli_core::apply::base_href(text)?;
    if href.contains("<%") {
        return Some(None);
    }
    let path = href.split(['?', '#']).next().unwrap_or("");
    if path.is_empty() {
        return None;
    }
    let dir = resolve_parts(rel, path).map(|mut parts| {
        if !matches!(path.rsplit('/').next(), Some("" | "." | "..")) {
            parts.pop();
        }
        parts.iter().map(|p| format!("{p}/")).collect()
    });
    Some(dir)
}

/// Desde dónde se leen los enlaces relativos de la página `rel`: ella misma o la carpeta de su `<base>`.
/// `None` si es un sitio externo o no se sabe.
pub fn base_of(text: &str, rel: &str) -> Option<String> {
    base_dir(text, rel).unwrap_or_else(|| Some(rel.to_string()))
}

/// Desde dónde se leen y se escriben los enlaces relativos de una página.
#[derive(Clone, Debug)]
pub struct LinkBase {
    page: String,
    /// La de la `<base>` o la propia página; `None` si es un sitio externo o no se sabe.
    base: Option<String>,
}

impl LinkBase {
    pub fn of(text: &str, rel: &str) -> LinkBase {
        LinkBase { page: rel.to_string(), base: base_of(text, rel) }
    }

    /// Para `href_from`. Con una `<base>` de fuera no hay ruta relativa que lleve a un archivo del sitio:
    /// se escribe como si no estuviera.
    pub fn from(&self) -> &str {
        self.base.as_deref().unwrap_or(&self.page)
    }

    /// El `href` que enlaza con el archivo del sitio `target`.
    pub fn href(&self, target: &str) -> String {
        href_from(self.from(), target)
    }

    /// `resolve` de un enlace de la página. `~/` lo resuelve el servidor, no la `<base>`.
    pub fn resolve(&self, value: &str) -> Option<String> {
        if self.base.is_none() && !value.trim_start().starts_with("~/") {
            return None;
        }
        resolve(self.from(), value)
    }
}

/// La ruta del sitio de cada enlace `refs` del archivo `rel`, contando su `<base>` (`resolve_parts`).
fn resolve_all(text: &str, kind: Kind, refs: Vec<LinkRef>, rel: &str) -> Vec<(LinkRef, Option<String>)> {
    let base = if kind == Kind::Html { base_dir(text, rel) } else { None };
    let from = |r: &LinkRef| match &base {
        Some(dir) if !in_base_tag(text, r.start) => match dir {
            Some(dir) => Some(dir.as_str()),
            // `~/` lo resuelve el servidor, no la `<base>`.
            None => r.value.trim_start().starts_with("~/").then_some(rel),
        },
        _ => Some(rel),
    };
    refs.into_iter()
        .map(|r| {
            let to = from(&r).and_then(|at| resolve_parts(at, &r.value)).map(|parts| parts.join("/"));
            (r, to)
        })
        .collect()
}

/// Los enlaces del archivo `rel` que apuntan a algo del sitio, con su ruta en él.
pub fn site_links(text: &str, kind: Kind, rel: &str) -> Vec<(LinkRef, String)> {
    resolve_all(text, kind, scan(text, kind), rel).into_iter().filter_map(|(r, to)| Some((r, to.filter(|t| !t.is_empty())?))).collect()
}

/// Ruta del sitio a la que apunta `value` visto desde el archivo `from_rel`: relativa a su
/// carpeta, o a la raíz si empieza por `/` o `~/`. Sin `?consulta` ni `#ancla`, con `%XX`
/// decodificado. `None` si no es un archivo del sitio: URL con esquema, `//host`, solo un
/// ancla, vacío o una ruta que sube por encima de la raíz.
pub fn resolve(from_rel: &str, value: &str) -> Option<String> {
    resolve_parts(from_rel, value).filter(|parts| !parts.is_empty()).map(|parts| parts.join("/"))
}

/// `resolve` por carpetas; vacío si apunta a la raíz del sitio.
fn resolve_parts(from_rel: &str, value: &str) -> Option<Vec<String>> {
    let v = value.trim().split(['?', '#']).next().unwrap_or("");
    if v.is_empty() || v.starts_with("//") || v.contains('\\') {
        return None;
    }
    if v.split('/').next().is_some_and(|first| first.contains(':')) {
        return None; // https:, mailto:, data:, javascript:, C:…
    }
    let mut decoded = percent_decode(v)?;
    // `~/` es la raíz del sitio (páginas de servidor), como una `/` inicial.
    if v.starts_with("~/") {
        decoded.replace_range(..1, "");
    }
    let mut parts: Vec<&str> = Vec::new();
    if !decoded.starts_with('/') {
        let mut dirs: Vec<&str> = from_rel.split('/').collect();
        dirs.pop();
        parts = dirs;
    }
    for seg in decoded.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    Some(parts.into_iter().map(str::to_string).collect())
}

fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// ¿`resolved` es `target` o, si `is_dir`, algo dentro de él? Se compara por segmentos
/// completos (`img` no es prefijo de `img2/…`) y sin distinguir mayúsculas (Windows).
pub fn points_into(resolved: &str, target: &str, is_dir: bool) -> bool {
    let (r, t) = (resolved.to_lowercase(), target.to_lowercase());
    r == t || (is_dir && r.strip_prefix(&t).is_some_and(|rest| rest.starts_with('/')))
}

/// Reescribe los enlaces de `text` (el archivo `from_old`, que pasará a llamarse/estar en
/// `from_new`) que apuntan a `old` —o dentro, si `is_dir`— para que apunten a `new`.
/// Devuelve el texto nuevo y cuántos enlaces cambió.
pub fn retarget(
    text: &str,
    kind: Kind,
    from_old: &str,
    from_new: &str,
    old: &str,
    new: &str,
    is_dir: bool,
) -> (String, usize) {
    let old_len = old.split('/').count();
    rewrite(text, kind, from_old, from_new, |resolved| {
        if !points_into(resolved, old, is_dir) {
            return None;
        }
        let rest: Vec<&str> = resolved.split('/').skip(old_len).collect();
        Some(if rest.is_empty() { new.to_string() } else { format!("{new}/{}", rest.join("/")) })
    })
}

/// Reescribe los enlaces relativos de `text` (el archivo `from_old`) para que sigan apuntando
/// a lo mismo cuando el texto pase a estar en `from_new` (p. ej. una plantilla de
/// `Templates/base.dwt` copiada como `index.html`). Los que empiezan por `/` no cambian. Con `<base>`
/// solo cambia ella: los demás se leen desde donde dice.
pub fn rebase(text: &str, kind: Kind, from_old: &str, from_new: &str) -> (String, usize) {
    let mut refs = match kind {
        Kind::Html => scan_html(text, true),
        Kind::Css => scan_css(text),
    };
    if kind == Kind::Html && base_dir(text, from_old).is_some() {
        refs.retain(|r| in_base_tag(text, r.start));
    }
    rewrite_refs(text, kind, refs, from_old, from_new, |resolved| Some(resolved.to_string()))
}

/// Reescribe cada enlace que, visto desde `from_old`, apunta a una ruta para la que `target`
/// da un destino nuevo; el valor se escribe visto desde `from_new`, conservando si era
/// relativo o desde la raíz, un `./` inicial y la `?consulta`/`#ancla`.
fn rewrite(
    text: &str,
    kind: Kind,
    from_old: &str,
    from_new: &str,
    target: impl Fn(&str) -> Option<String>,
) -> (String, usize) {
    rewrite_refs(text, kind, scan(text, kind), from_old, from_new, target)
}

/// `rewrite` sobre los enlaces `refs` de `text`, en orden.
fn rewrite_refs(
    text: &str,
    kind: Kind,
    refs: Vec<LinkRef>,
    from_old: &str,
    from_new: &str,
    target: impl Fn(&str) -> Option<String>,
) -> (String, usize) {
    let mut out = text.to_string();
    let mut changed = 0;
    // Con `<base>` se escriben vistos desde su carpeta, que también puede cambiar de nombre.
    let base = if kind == Kind::Html { base_dir(text, from_old).flatten() } else { None };
    let base = base.map(|dir| target(dir.trim_end_matches('/')).map_or(dir, |new| if new.is_empty() { new } else { format!("{new}/") }));
    // De atrás hacia delante: reescribir un valor no mueve los rangos de los anteriores.
    for (r, resolved) in resolve_all(text, kind, refs, from_old).into_iter().rev() {
        // La raíz del sitio (`../` desde una subcarpeta) es la ruta vacía.
        let Some(target) = resolved.and_then(|to| target(&to)) else { continue };
        let suffix = &r.value[r.value.find(['?', '#']).unwrap_or(r.value.len())..];
        let lead = r.value.trim_start();
        let path = if lead.starts_with("~/") {
            format!("~/{}", encode_path(&target))
        } else if lead.starts_with('/') {
            format!("/{}", encode_path(&target))
        } else {
            let from = base.as_deref().filter(|_| !in_base_tag(text, r.start)).unwrap_or(from_new);
            let rel = relative_from(from, &target);
            let dot = if lead.starts_with("./") && !rel.starts_with("..") && !rel.is_empty() { "./" } else { "" };
            format!("{dot}{}", encode_path(&rel))
        };
        // Una carpeta escrita con su barra la conserva; la del propio archivo es `./`.
        let written = lead[..lead.find(['?', '#']).unwrap_or(lead.len())].trim_end();
        let folder = target.is_empty() || written.ends_with('/');
        let path = match path.as_str() {
            "" => "./".to_string(),
            p if folder && !p.ends_with('/') => format!("{p}/"),
            _ => path,
        };
        let value = format!("{path}{suffix}");
        if value != r.value {
            out.replace_range(r.start..r.end, &value);
            changed += 1;
        }
    }
    (out, changed)
}

/// Valor de `href`/`src` para enlazar desde el archivo `from` al archivo del sitio `target`
/// (ambos rutas del sitio): relativo, con `../` si hace falta y los caracteres que romperían la
/// URL escritos como `%XX`.
pub fn href_from(from: &str, target: &str) -> String {
    encode_path(&relative_from(from, target))
}

/// Ruta de `target` escrita desde la carpeta del archivo `from` (con `../` si hace falta).
fn relative_from(from: &str, target: &str) -> String {
    let mut dirs: Vec<&str> = from.split('/').collect();
    dirs.pop();
    // Hacia una carpeta que contiene a `from` (o la suya): solo hay que subir.
    let up: Vec<&str> = target.split('/').filter(|p| !p.is_empty()).collect();
    if up.len() <= dirs.len() && up.iter().zip(&dirs).all(|(a, b)| a.eq_ignore_ascii_case(b)) {
        return vec![".."; dirs.len() - up.len()].join("/");
    }
    let parts: Vec<&str> = target.split('/').collect();
    let common = dirs
        .iter()
        .zip(&parts)
        .take_while(|(d, p)| d.eq_ignore_ascii_case(p) && parts.len() > 1)
        .count()
        .min(parts.len() - 1);
    let mut segs: Vec<&str> = vec![".."; dirs.len() - common];
    segs.extend(&parts[common..]);
    segs.join("/")
}

/// Escribe `%XX` en los caracteres que romperían una URL (el servidor del lienzo los decodifica).
fn encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for ch in path.chars() {
        match ch {
            // `( ) '` también: un `)` cortaría `url(...)` sin comillas y un `'` cerraría `src='…'`.
            ' ' | '#' | '?' | '%' | '"' | '<' | '>' | '(' | ')' | '\'' => {
                out.push_str(&format!("%{:02X}", ch as u32));
            }
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN_HTML: &str = concat!(
        "<!DOCTYPE html><html><head><link href=\"css/a.css?v=1\" rel=stylesheet>",
        "<style>@import 'x.css'; body { background: url(img/bg.png) } p::after { content: \"<b>\" }</style>",
        "<script src='js/app.js'></script><script>var s = \"<a href='no.html'>\"; if (a < b) { x = '>'; }</script>",
        "</head><body><!-- <a href=\"viejo.html\"> -->\n",
        "<a href = 'b.html#x'>b</a> <a data-href=\"no.html\" href=c.html>c</a> <img src=\"img/a b.png\" srcset=\"img/a.png 1x, img/b.png 2x\">",
        "<a href=\"\">v</a><a href>w</a><p title=\"1 > 0\"><img SRC=\"IMG/Z.png\" alt=ñandú></p><br/><a href=\"https://x.example/\">e</a>",
        "<a href=\"unterminated.html"
    );

    /// Un HTML sin `<%` ni `~/` da lo mismo que antes de leer páginas de servidor: el resultado
    /// esperado se tomó del código anterior a ese cambio.
    #[test]
    fn plain_html_gives_the_same_results_as_before_server_pages() {
        let refs = scan(PLAIN_HTML, Kind::Html);
        let found: Vec<(usize, usize, &str)> = refs.iter().map(|r| (r.start, r.end, r.value.as_str())).collect();
        assert_eq!(
            found,
            [
                (39, 52, "css/a.css?v=1"),
                (178, 187, "js/app.js"),
                (224, 231, "no.html"),
                (323, 331, "b.html#x"),
                (367, 373, "c.html"),
                (390, 401, "img/a b.png"),
                (495, 504, "IMG/Z.png"),
                (536, 554, "https://x.example/"),
                (570, 587, "unterminated.html"),
            ]
        );
        let (out, n) = retarget(PLAIN_HTML, Kind::Html, "blog/p.html", "p.html", "blog/img/a b.png", "blog/img/n.png", false);
        assert_eq!(n, 1);
        assert_eq!(out, PLAIN_HTML.replace("src=\"img/a b.png\"", "src=\"blog/img/n.png\""));
        let (out, n) = rebase(PLAIN_HTML, Kind::Html, "blog/p.html", "x/y/p.html");
        assert_eq!(n, 10);
        let expected = concat!(
            "<!DOCTYPE html><html><head><link href=\"../../blog/css/a.css?v=1\" rel=stylesheet>",
            "<style>@import 'x.css'; body { background: url(img/bg.png) } p::after { content: \"<b>\" }</style>",
            "<script src='../../blog/js/app.js'></script><script>var s = \"<a href='../../blog/no.html'>\"; if (a < b) { x = '>'; }</script>",
            "</head><body><!-- <a href=\"viejo.html\"> -->\n",
            "<a href = '../../blog/b.html#x'>b</a> <a data-href=\"no.html\" href=../../blog/c.html>c</a> <img src=\"../../blog/img/a%20b.png\" srcset=\"../../blog/img/a.png 1x, ../../blog/img/b.png 2x\">",
            "<a href=\"\">v</a><a href>w</a><p title=\"1 > 0\"><img SRC=\"../../blog/IMG/Z.png\" alt=ñandú></p><br/><a href=\"https://x.example/\">e</a>",
            "<a href=\"../../blog/unterminated.html"
        );
        assert_eq!(out, expected);
    }

    #[test]
    fn tilde_slash_is_the_site_root() {
        assert_eq!(resolve("blog/p.aspx", "~/img/a.png").as_deref(), Some("img/a.png"));
        assert_eq!(resolve("blog/p.aspx", "~/img/a%20b.png?v=1#x").as_deref(), Some("img/a b.png"));
        assert_eq!(resolve("blog/p.aspx", "  ~/Img/A.PNG").as_deref(), Some("Img/A.PNG"));
        // Sin nada tras la raíz, subiendo por encima de ella o con `\`: no es un archivo del sitio.
        assert_eq!(resolve("blog/p.aspx", "~/"), None);
        assert_eq!(resolve("blog/p.aspx", "~/../fuera"), None);
        assert_eq!(resolve("blog/p.aspx", "~\\a.png"), None);
        // `~` sin barra es un nombre de archivo corriente, relativo como cualquier otro.
        assert_eq!(resolve("blog/p.aspx", "~").as_deref(), Some("blog/~"));
        assert_eq!(resolve("blog/p.aspx", "~a/b.png").as_deref(), Some("blog/~a/b.png"));
    }

    #[test]
    fn scan_skips_server_blocks_and_links_that_carry_code() {
        let text = r#"<a href="<%= U("~/x") %>">a</a><img src="~/img/a.png"><a href='b.aspx'>b</a>"#;
        assert_eq!(values(text, Kind::Html), ["~/img/a.png", "b.aspx"]);
        // El código dentro del valor, en cualquier parte, lo anula entero.
        assert_eq!(values(r#"<a href="pagina.aspx?id=<%= Id %>">a</a><a href=x<%= y %>.html>b</a><img src=ok.png>"#, Kind::Html), ["ok.png"]);
        // Un enlace escrito dentro de un bloque no es un enlace.
        assert_eq!(values(r#"<% Response.Write("<a href='no.html'>"); %><a href="si.html">"#, Kind::Html), ["si.html"]);
        assert_eq!(values(r#"<%-- <a href="no.html"> --%><a href="si.html">"#, Kind::Html), ["si.html"]);
        // Un comentario de servidor se cierra en `--%>`, no en el primer `%>` de dentro.
        let commented = r#"<%-- <% if (x) { %><a href="viejo.html">v</a><% } %> --%><a href="si.html">"#;
        assert_eq!(values(commented, Kind::Html), ["si.html"]);
        assert!(values(r#"<%-- <% x %><a href="no.html">"#, Kind::Html).is_empty());
        assert_eq!(values(r#"<%--%><a href="no.html">--%><a href="si.html">"#, Kind::Html), ["si.html"]);
        // Un `>` o unas comillas dentro de un bloque no descolocan lo que viene después.
        assert_eq!(values(r#"<% var s = "x>"; %><a href="c.html">"#, Kind::Html), ["c.html"]);
        assert_eq!(values(r#"<% var s = '"'; %><a href="c.html">"#, Kind::Html), ["c.html"]);
        // Bloques dentro de una etiqueta, entre atributos y en el nombre.
        assert_eq!(values(r#"<a <% if (x) { %>class="a>b"<% } %> href="d.html">"#, Kind::Html), ["d.html"]);
        assert_eq!(values(r#"<a<%= x %> href="d.html">"#, Kind::Html), ["d.html"]);
        // Dentro de un comentario HTML o de un script, el bloque también es un bloque.
        assert_eq!(values(r#"<!-- <% x = "-->"; %> --><a href="e.html">"#, Kind::Html), ["e.html"]);
        assert_eq!(values(r#"<script>var a = <%= J %>; if (a > 1) {}</script><a href="e.html">"#, Kind::Html), ["e.html"]);
        // Un bloque sin cerrar se come lo que queda y no inventa enlaces.
        assert!(values(r#"<a href="a.html"><% x = 1; <a href="no.html">"#, Kind::Html) == ["a.html"]);
        assert!(values(r#"<a href="a.html<% x"#, Kind::Html).is_empty());
        // Las hojas de estilo no cambian.
        assert_eq!(values("a { background: url(<%= x %>) }", Kind::Css), ["<%= x %>"]);
    }

    #[test]
    fn retarget_keeps_the_tilde_form_and_every_byte_of_the_blocks() {
        let (out, n) = retarget(r#"<img src="~/img/a.png">"#, Kind::Html, "blog/p.aspx", "blog/p.aspx", "img/a.png", "img/b.png", false);
        assert_eq!((out.as_str(), n), (r#"<img src="~/img/b.png">"#, 1));
        // Conserva la consulta y el ancla, y codifica como los demás.
        let (out, _) = retarget("<img src='~/img/a.png?v=1#x'>", Kind::Html, "p.aspx", "p.aspx", "img/a.png", "img/mi foto.png", false);
        assert_eq!(out, "<img src='~/img/mi%20foto.png?v=1#x'>");
        // Una carpeta: lo de dentro sigue desde `~/`.
        let (out, _) = retarget("<img src=~/img/x/a.png>", Kind::Html, "blog/p.aspx", "blog/p.aspx", "img", "pics", true);
        assert_eq!(out, "<img src=~/pics/x/a.png>");
        // Un bloque con comillas antes de un enlace no lo oculta, y el bloque queda intacto.
        let text = r#"<% var s = "x>"; %><a href="c.html"><%= "href='c.html'" %><a href="~/c.html">"#;
        let (out, n) = retarget(text, Kind::Html, "p.aspx", "p.aspx", "c.html", "d.html", false);
        assert_eq!(out, r#"<% var s = "x>"; %><a href="d.html"><%= "href='c.html'" %><a href="~/d.html">"#);
        assert_eq!(n, 2);
        // Un comentario de servidor con bloques dentro queda byte a byte.
        let text = r#"<%-- <% if (x) { %><a href="viejo.html">v</a><% } %> --%><a href="viejo.html">"#;
        let (out, n) = retarget(text, Kind::Html, "p.aspx", "p.aspx", "viejo.html", "nuevo.html", false);
        assert_eq!(out, r#"<%-- <% if (x) { %><a href="viejo.html">v</a><% } %> --%><a href="nuevo.html">"#);
        assert_eq!(n, 1);
        // Mover la página no cambia un `~/`; lo relativo sí.
        let (out, n) = rebase(r#"<img src="~/img/a.png"><img src="b.png"><a href="<%= U %>">"#, Kind::Html, "p.aspx", "blog/p.aspx");
        assert_eq!(out, r#"<img src="~/img/a.png"><img src="../b.png"><a href="<%= U %>">"#);
        assert_eq!(n, 1);
    }

    #[test]
    fn href_from_writes_the_link_from_the_document_folder() {
        assert_eq!(href_from("index.html", "img/a b.png"), "img/a%20b.png");
        assert_eq!(href_from("index.html", "img/mi foto #1.png"), "img/mi%20foto%20%231.png");
        assert_eq!(href_from("index.html", "a%b.png"), "a%25b.png");
        assert_eq!(href_from("Templates/base.dwt", "img/a.png"), "../img/a.png");
        assert_eq!(href_from("Templates/base.dwt", "css/main.css"), "../css/main.css");
        assert_eq!(href_from("blog/p.html", "blog/img/x.png"), "img/x.png");
    }

    #[test]
    fn rebase_keeps_links_pointing_to_the_same_files_from_another_folder() {
        let tpl = r##"<link href="../css/main.css" rel="stylesheet"><a href="../index.html#top">Inicio</a>
<img src="/img/logo.png"><a href="https://x.example/">x</a><a href="#arriba">a</a><img src="../img/mi%20foto.png?v=2">"##;
        let (page, n) = rebase(tpl, Kind::Html, "Templates/base.dwt", "index.html");
        assert_eq!(n, 3);
        assert!(page.contains(r#"href="css/main.css""#));
        assert!(page.contains(r#"href="index.html#top""#));
        assert!(page.contains(r#"src="img/mi%20foto.png?v=2""#));
        // Desde la raíz, externos y anclas no cambian.
        assert!(page.contains(r#"src="/img/logo.png""#) && page.contains("https://x.example/") && page.contains(r##"href="#arriba""##));
        // A una subcarpeta, y de vuelta: queda igual que al principio.
        let (deep, _) = rebase(&page, Kind::Html, "index.html", "blog/2026/post.html");
        assert!(deep.contains(r#"href="../../css/main.css""#));
        assert_eq!(rebase(&deep, Kind::Html, "blog/2026/post.html", "Templates/base.dwt").0, tpl);
    }

    /// Con `<base>`, los enlaces relativos se leen desde ella y no desde el archivo: al llevar el texto a
    /// otra carpeta solo cambia la propia `<base>`, si es relativa.
    #[test]
    fn rebase_reads_relative_links_from_the_base_tag() {
        let to = |base: &str| {
            let page = format!("<head>{base}<link href=\"css/a.css\"></head><img src=\"/img/b.png\"><img src=\"../c.png\">");
            let (out, _) = rebase(&page, Kind::Html, "Templates/base.dwt", "blog/2026/post.html");
            let (head, rest) = out.split_once("<link").unwrap();
            assert_eq!(rest, page.split_once("<link").unwrap().1, "{base}");
            head["<head>".len()..].to_string()
        };
        for same in ["<base href=\"/t/\">", "<base href=\"https://x.example/\">", "<base href=\"//x.example/a/\">", "<BASE HREF='/'>", "<base href=\"<%= Raiz %>\">", "<base target=\"_top\"><base href=\"/t/\">"] {
            assert_eq!(to(same), same);
        }
        assert_eq!(to("<base href=\"../\">"), "<base href=\"../../\">");
        assert_eq!(to("<base href=\"sub/x.html\">"), "<base href=\"../../Templates/sub/x.html\">");
        // Sin `href`, vacía, en un comentario o en un script no cuenta.
        for none in ["<base target=\"_blank\">", "<base href=\"\">", "<!-- <base href=\"/t/\"> -->", "<script>var b = '<base href=\"/t/\">';</script>", "<basefont size=\"3\">"] {
            let (out, _) = rebase(&format!("{none}<img src=\"../c.png\">"), Kind::Html, "Templates/base.dwt", "blog/2026/post.html");
            assert!(out.ends_with("<img src=\"../../c.png\">"), "{out}");
        }
    }

    #[test]
    fn links_are_written_and_read_from_the_base_tag() {
        let of = |base: &str| LinkBase::of(&format!("<head>{base}</head>"), "p/x.html");
        for (base, href) in [("", "../img/a.png"), ("<base href=\"/t/\">", "../img/a.png"), ("<base href=\"/\">", "img/a.png"), ("<base href=\"/img/x.html\">", "a.png"), ("<base href=\"../img/b/\">", "../a.png")] {
            let links = of(base);
            assert_eq!(links.href("img/a.png"), href, "{base}");
            assert_eq!(links.resolve(href).as_deref(), Some("img/a.png"), "{base}");
            assert_eq!(links.resolve("/img/a.png").as_deref(), Some("img/a.png"), "{base}");
        }
        assert_eq!(of("<base href=\"/t/\">").resolve("css/b.css").as_deref(), Some("t/css/b.css"));
        // De fuera: nada relativo es del sitio, y lo nuevo se escribe como sin ella.
        for out in ["<base href=\"https://x.example/\">", "<base href=\"<%= Raiz %>\">"] {
            let links = of(out);
            assert_eq!((links.resolve("css/b.css"), links.resolve("/css/b.css")), (None, None), "{out}");
            assert_eq!(links.resolve("~/css/b.css").as_deref(), Some("css/b.css"));
            assert_eq!(links.href("img/a.png"), "../img/a.png");
        }
    }

    #[test]
    fn retarget_reads_relative_links_from_the_base_tag() {
        let page = "<base href=\"/t/\"><link href=\"css/a.css\"><a href=\"../css/a.css\">a</a>";
        // `css/a.css` es aquí `t/css/a.css`: renombrar el de la raíz solo toca el otro.
        assert_eq!(fix(page, Kind::Html, "css/a.css", "css/b.css", false), (page.replace("../css/a.css", "../css/b.css"), 1));
        assert_eq!(fix(page, Kind::Html, "t/css/a.css", "t/x/b.css", false), (page.replace("\"css/a.css", "\"x/b.css"), 1));
        // Si lo que cambia de nombre es la carpeta de la `<base>`, cambia ella.
        assert_eq!(fix(page, Kind::Html, "t", "u", true).0, page.replace("/t/", "/u/"));
        let out = "<base href=\"https://x.example/\"><link href=\"css/a.css\">";
        assert_eq!(fix(out, Kind::Html, "css/a.css", "css/b.css", false), (out.to_string(), 0));
    }

    fn fix(text: &str, kind: Kind, old: &str, new: &str, is_dir: bool) -> (String, usize) {
        retarget(text, kind, "index.html", "index.html", old, new, is_dir)
    }

    #[test]
    fn retarget_renames_a_file_link_keeping_style_and_suffix() {
        let text = "<p>x</p><link href='css/a.css?v=2#x'><p>y</p>";
        let (out, n) = fix(text, Kind::Html, "css/a.css", "css/b.css", false);
        assert_eq!(out, "<p>x</p><link href='css/b.css?v=2#x'><p>y</p>");
        assert_eq!(n, 1);
        // Sin enlaces afectados, el texto queda idéntico.
        let (same, n) = fix(text, Kind::Html, "otro.css", "nuevo.css", false);
        assert_eq!((same.as_str(), n), (text, 0));
    }

    #[test]
    fn retarget_keeps_root_absolute_and_unquoted() {
        let (out, n) = fix("<link href=/css/a.css>", Kind::Html, "css/a.css", "css/b.css", false);
        assert_eq!((out.as_str(), n), ("<link href=/css/b.css>", 1));
    }

    #[test]
    fn retarget_encodes_spaces() {
        let (out, _) = fix("<img src=\"i/a.png\">", Kind::Html, "i/a.png", "i/mi foto.png", false);
        assert_eq!(out, "<img src=\"i/mi%20foto.png\">");
    }

    #[test]
    fn retarget_directory_rewrites_inner_paths_by_segment() {
        let text = "<img src=\"img/a/b.png\"><img src=\"img2/x.png\"><a href=\"img\">";
        let (out, n) = fix(text, Kind::Html, "img", "fotos", true);
        assert_eq!(out, "<img src=\"fotos/a/b.png\"><img src=\"img2/x.png\"><a href=\"fotos\">");
        assert_eq!(n, 2);
    }

    #[test]
    fn retarget_relative_from_a_subfolder() {
        let (out, n) = retarget(
            "<img src=\"../img/a.png\">", Kind::Html, "blog/p.html", "blog/p.html",
            "img/a.png", "img/b.png", false,
        );
        assert_eq!((out.as_str(), n), ("<img src=\"../img/b.png\">", 1));
    }

    #[test]
    fn retarget_moves_with_its_own_folder() {
        // La carpeta `a` pasa a llamarse `b`: el archivo `a/p.html` pasa a ser `b/p.html`.
        let text = "<img src=\"/a/x.png\"><img src=\"x.png\">";
        let (out, n) = retarget(text, Kind::Html, "a/p.html", "b/p.html", "a", "b", true);
        assert_eq!(out, "<img src=\"/b/x.png\"><img src=\"x.png\">");
        assert_eq!(n, 1, "el enlace relativo sigue siendo válido y no se toca");
    }

    #[test]
    fn retarget_css_url_and_import() {
        let css = "@import 'a.css'; p{background:url(\"img/a.png\")}";
        let (out, n) = fix(css, Kind::Css, "img", "fotos", true);
        assert_eq!(out, "@import 'a.css'; p{background:url(\"fotos/a.png\")}");
        assert_eq!(n, 1);
        let (out, n) = fix(css, Kind::Css, "a.css", "b.css", false);
        assert_eq!(out, "@import 'b.css'; p{background:url(\"img/a.png\")}");
        assert_eq!(n, 1);
    }

    #[test]
    fn retarget_escapes_characters_that_would_end_the_value() {
        // Un `)` rompería `url(...)` sin comillas y un `'` cerraría `src='…'`.
        let (out, _) = fix("p{background:url(img/a.png)}", Kind::Css, "img/a.png", "img/foto (1).png", false);
        assert_eq!(out, "p{background:url(img/foto%20%281%29.png)}");
        let (out, _) = fix("<img src='i/a.png'>", Kind::Html, "i/a.png", "i/l'image.png", false);
        assert_eq!(out, "<img src='i/l%27image.png'>");
        // Y lo escrito se vuelve a leer como el mismo archivo.
        assert_eq!(resolve("index.html", "img/foto%20%281%29.png").as_deref(), Some("img/foto (1).png"));
    }

    #[test]
    fn retarget_ignores_external() {
        let text = "<img src=\"https://x.com/img/a.png\"><a href=\"mailto:img\">";
        let (out, n) = fix(text, Kind::Html, "img", "fotos", true);
        assert_eq!((out.as_str(), n), (text, 0));
    }

    fn values(text: &str, kind: Kind) -> Vec<String> {
        scan(text, kind).into_iter().map(|r| r.value).collect()
    }

    #[test]
    fn kinds_follow_the_extension() {
        assert_eq!(kind_of("a.HTML"), Some(Kind::Html));
        assert_eq!(kind_of("x/b.htm"), Some(Kind::Html));
        assert_eq!(kind_of("Templates/base.DWT"), Some(Kind::Html));
        assert_eq!(kind_of("c.css"), Some(Kind::Css));
        assert_eq!(kind_of("d.png"), None);
        assert_eq!(kind_of("css"), None);
    }

    #[test]
    fn scan_finds_href_and_src_in_all_quote_styles() {
        let text = r#"<a href="a.html"><img src='img/b.png'><link href=c.css>"#;
        let found = scan(text, Kind::Html);
        let vals: Vec<_> = found.iter().map(|r| r.value.as_str()).collect();
        assert_eq!(vals, ["a.html", "img/b.png", "c.css"]);
        for r in &found {
            assert_eq!(&text[r.start..r.end], r.value);
        }
        // `data-href` no es `href`; el texto fuera de etiquetas no cuenta.
        assert!(values(r#"<div data-href="x">href="y"</div>"#, Kind::Html).is_empty());
    }

    #[test]
    fn rebase_moves_every_kind_of_link() {
        let item = "<a href=\"../\">i</a><a href=\"../blog/\">b</a><a href=\"#top\">t</a><video poster=\"../img/p.png\"></video>\
            <table background=\"../img/f.gif\"></table><form action=\"../envia.php?a=1\"></form>\
            <div style=\"color:red;background:url('../img/a.png')\" title=\"url(../img/no.png)\"></div>\
            <img srcset=\"../img/a.png 1x, ../img/b.png 2x\" src=\"https://x.example/a.png\">";
        let to = |from: &str, to: &str, text: &str| rebase(text, Kind::Html, from, to).0;
        let root = to("Library/pie.lbi", "index.html", item);
        assert_eq!(root, item.replace("\"../\"", "\"./\"").replace("../blog", "blog").replace("../img/no", "NO").replace("../img", "img").replace("NO", "../img/no").replace("../envia", "envia"));
        assert_eq!(to("index.html", "Library/pie.lbi", &root), item, "y de vuelta");
        assert_eq!(to("Library/pie.lbi", "blog/x.html", item), item.replace("../blog/", "./"), "misma profundidad");
        assert!(to("Library/pie.lbi", "a/b/x.html", item).contains("url('../../img/a.png')"));
        // Los que se comprueban y los que sigue un renombrado son los de siempre.
        assert_eq!(scan(item, Kind::Html).len(), 4);
    }

    #[test]
    fn scan_css_finds_url_and_import() {
        let css = "@import \"base.css\"; a{background:url( 'img/x.png' )} b{background:url(y.png)}";
        assert_eq!(values(css, Kind::Css), ["base.css", "img/x.png", "y.png"]);
        let css = "@import url(\"otra.css\");";
        assert_eq!(values(css, Kind::Css), ["otra.css"]);
    }

    #[test]
    fn resolve_is_relative_to_the_containing_file() {
        assert_eq!(resolve("blog/post.html", "../css/a.css").as_deref(), Some("css/a.css"));
        assert_eq!(resolve("blog/post.html", "img/a.png").as_deref(), Some("blog/img/a.png"));
        assert_eq!(resolve("blog/post.html", "/css/a.css").as_deref(), Some("css/a.css"));
        assert_eq!(resolve("i.html", "./a.css").as_deref(), Some("a.css"));
    }

    #[test]
    fn resolve_strips_suffix_and_decodes() {
        assert_eq!(resolve("i.html", "mi%20foto.png?v=2#x").as_deref(), Some("mi foto.png"));
    }

    #[test]
    fn resolve_rejects_non_site_links() {
        for bad in [
            "https://x.com/a", "//cdn/a.css", "mailto:a@b", "data:text/css,p{}", "#top", "",
            "../../fuera.css", "javascript:void(0)",
        ] {
            assert_eq!(resolve("i.html", bad), None, "{bad}");
        }
    }

    #[test]
    fn points_into_matches_whole_segments() {
        assert!(points_into("img/a.png", "img", true));
        assert!(!points_into("img2/a.png", "img", true));
        assert!(!points_into("images/a.png", "img", true));
        assert!(points_into("IMG/a.png", "img", true));
        assert!(points_into("css/main.css", "css/main.css", false));
        assert!(points_into("css/MAIN.css", "css/main.css", false));
        assert!(!points_into("img/a.png", "img", false));
        assert!(points_into("img", "img", true));
    }
}
