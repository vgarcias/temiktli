//! Elementos de biblioteca: trozos de HTML compartidos (`Library/*.lbi` en la carpeta del
//! sitio). Cada página lleva una copia entre marcas; al cambiar el original se ponen al día.
//!
//! ```text
//! <!-- #BeginLibraryItem "/Library/pie.lbi" --><footer>…</footer><!-- #EndLibraryItem -->
//! ```
//!
//! Al revés que en una plantilla, aquí lo fijo es lo que hay entre las marcas y el resto de la
//! página es libre. Todo trabaja sobre el texto, sin leer ni escribir archivos. Un elemento no
//! va dentro de otro, y unas marcas sin pareja son comentarios corrientes.

use std::ops::Range;

/// Carpeta del sitio donde se guardan.
pub const LIBRARY_DIR: &str = "Library";
/// Extensión de sus archivos.
pub const LIBRARY_EXT: &str = "lbi";

const BEGIN: &str = "#BeginLibraryItem";
const END: &str = "#EndLibraryItem";

/// Una copia de un elemento en una página.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// La ruta, como está escrita en la marca (`/Library/pie.lbi`).
    pub path: String,
    /// Con sus marcas.
    pub outer: Range<usize>,
    pub content: Range<usize>,
}

enum Mark {
    /// Con su ruta; `None` si no la lleva bien escrita.
    Begin(Option<String>),
    End,
}

/// Las marcas de `text`, en orden, con o sin pareja.
fn marks(text: &str) -> Vec<(Range<usize>, Mark)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(len) = text[from..].find("-->") {
        let stop = from + len + 3;
        // Un `<!--` a medio escribir delante de una marca no la esconde: vale el último.
        if let Some(p) = text[from..stop - 3].rfind("<!--") {
            let start = from + p;
            let inner = text[start + 4..stop - 3].trim();
            if let Some(rest) = inner.strip_prefix(BEGIN) {
                out.push((start..stop, Mark::Begin(quoted(rest))));
            } else if inner == END {
                out.push((start..stop, Mark::End));
            }
        }
        from = stop;
    }
    out
}

/// Los elementos de `text`, en orden. Una apertura sin su cierre (o sin ruta) no es un elemento;
/// si detrás empieza otro, cuenta ese.
pub fn items(text: &str) -> Vec<Item> {
    let mut out = Vec::new();
    let mut open: Option<(String, Range<usize>)> = None;
    for (at, mark) in marks(text) {
        match mark {
            Mark::Begin(path) => open = path.map(|path| (path, at)),
            Mark::End => {
                if let Some((path, begin)) = open.take() {
                    out.push(Item { path, outer: begin.start..at.end, content: begin.end..at.start });
                }
            }
        }
    }
    out
}

/// Lo que va entre comillas (dobles o simples) en `rest`, si no hay nada más ni está vacío.
fn quoted(rest: &str) -> Option<String> {
    let rest = rest.trim();
    let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let path = rest[1..].strip_suffix(quote)?;
    (!path.is_empty() && !path.contains(quote)).then(|| path.to_string())
}

/// Para comparar rutas de marcas: sin la `/` del principio ni distinguir mayúsculas, como
/// Windows.
fn path_key(path: &str) -> String {
    path.replace('\\', "/").trim_start_matches('/').to_lowercase()
}

/// ¿Son `a` y `b` la ruta del mismo elemento?
pub fn same_path(a: &str, b: &str) -> bool {
    path_key(a) == path_key(b)
}

/// La ruta del elemento que `after` cambia respecto a `before`, si cambia alguno: falta el
/// contenido de una copia que había y aparece otro distinto con la misma ruta. Los espacios no
/// cuentan. Quitar una copia entera, moverla, quitarle las marcas o añadir otra no es cambiarla;
/// meterle dentro otras marcas, que la dejan sin pareja, sí.
pub fn changed_item(before: &str, after: &str) -> Option<String> {
    let bare = |text: &str, i: &Item| (path_key(&i.path), text[i.content.clone()].split_whitespace().collect::<String>());
    let had = items(before);
    if had.is_empty() {
        return None;
    }
    let mut now: Vec<_> = items(after).iter().map(|i| bare(after, i)).collect();
    let mut missing = Vec::new();
    for item in &had {
        let key = bare(before, item);
        match now.iter().position(|n| *n == key) {
            Some(p) => drop(now.swap_remove(p)),
            None => missing.push(item),
        }
    }
    // Cuántas aperturas de `path`, y cuántos cierres, hay en `text`.
    let count = |text: &str, path: &str| {
        marks(text).iter().fold((0, 0), |(begins, ends), (_, mark)| match mark {
            Mark::Begin(Some(p)) if same_path(p, path) => (begins + 1, ends),
            Mark::Begin(_) => (begins, ends),
            Mark::End => (begins, ends + 1),
        })
    };
    let broken = |path: &str| {
        let (had, has) = (count(before, path), count(after, path));
        has.0 >= had.0 && has.1 >= had.1
    };
    missing.into_iter().find(|i| now.iter().any(|(path, _)| *path == path_key(&i.path)) || broken(&i.path)).map(|i| i.path.clone())
}

/// Lo que un `.lbi` aporta a las páginas: su texto sin el `<meta>` del principio que declara la
/// codificación, que es del archivo.
pub fn body_of(lbi: &str) -> &str {
    let text = lbi.trim_start();
    if !text.get(..5).is_some_and(|t| t.eq_ignore_ascii_case("<meta")) {
        return lbi;
    }
    let Some(end) = text.find('>') else { return lbi };
    let tag = text[..end].to_ascii_lowercase();
    let attrs: Vec<&str> = tag[5..].split_whitespace().collect();
    if attrs.iter().any(|a| a.starts_with("charset=") || a.replace(['"', '\''], "").starts_with("http-equiv=content-type"))
        && !attrs.iter().any(|a| a.starts_with("name="))
    {
        text[end + 1..].trim_start()
    } else {
        lbi
    }
}

/// ¿Es `lbi` un trozo de página, sin nada de lo que solo va una vez en ella (`<!DOCTYPE>`, `<html>`,
/// `<head>`, `<body>`)?
pub fn is_fragment(lbi: &str) -> bool {
    let lower = lbi.to_ascii_lowercase();
    !["<!doctype", "<html", "<head", "<body"].iter().any(|tag| {
        lower.match_indices(tag).any(|(at, _)| lower[at + tag.len()..].starts_with(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/'))
    })
}

/// `page` con `content` en cada copia del elemento `path`; las marcas se quedan como estaban.
/// `None` si no hay ninguna o nada cambia.
pub fn update(page: &str, path: &str, content: &str) -> Option<String> {
    let mut out = String::with_capacity(page.len());
    let mut cur = 0;
    for item in items(page).iter().filter(|i| same_path(&i.path, path)) {
        out.push_str(&page[cur..item.content.start]);
        out.push_str(content);
        cur = item.content.end;
    }
    out.push_str(&page[cur..]);
    (out != page).then_some(out)
}

/// `content` como copia del elemento `path`, con sus marcas.
pub fn wrap(content: &str, path: &str) -> String {
    format!("<!-- {BEGIN} \"{path}\" -->{content}<!-- {END} -->")
}

/// `page` sin las marcas del elemento que empieza en `at` (`Item::outer.start`): su contenido
/// pasa a ser HTML corriente.
pub fn detach(page: &str, at: usize) -> Option<String> {
    let item = items(page).into_iter().find(|i| i.outer.start == at)?;
    Some([&page[..item.outer.start], &page[item.content], &page[item.outer.end..]].concat())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Dialect, Document};

    const FOOT: &str = "<!-- #BeginLibraryItem \"/Library/pie.lbi\" --><footer><p>Hola</p></footer><!-- #EndLibraryItem -->";

    fn page(inner: &str) -> String {
        format!("<!DOCTYPE html>\n<html><head><title>x</title></head><body>\n<h1>Uno</h1>\n{inner}\n</body></html>\n")
    }

    #[test]
    fn items_are_found_with_their_path() {
        for text in [page(FOOT), page(&FOOT.replace('"', "'"))] {
            let found = items(&text);
            assert_eq!(found.len(), 1);
            assert_eq!(found[0].path, "/Library/pie.lbi");
            assert_eq!(&text[found[0].content.clone()], "<footer><p>Hola</p></footer>");
            assert!(text[found[0].outer.clone()].starts_with("<!-- #Begin") && text[found[0].outer.clone()].ends_with("Item -->"));
        }
    }

    #[test]
    fn half_written_marks_are_not_items() {
        let open = "<!-- #BeginLibraryItem \"/Library/a.lbi\" -->";
        assert!(items(&page(open)).is_empty());
        assert!(items(&page("<!-- #EndLibraryItem -->")).is_empty());
        assert!(items(&page("<!-- #BeginLibraryItem --><p>x</p><!-- #EndLibraryItem -->")).is_empty());
        let both = items(&page(&format!("{open}<p>x</p>{FOOT}")));
        assert_eq!(both.len(), 1);
        assert_eq!(both[0].path, "/Library/pie.lbi");
    }

    #[test]
    fn changing_the_content_is_noticed() {
        let before = page(FOOT);
        let same = |after: &str| assert_eq!(changed_item(&before, after), None, "{after}");
        assert_eq!(changed_item(&before, &before.replace("Hola", "Adiós")).as_deref(), Some("/Library/pie.lbi"));
        same(&before.replace("Uno", "Dos"));
        same(&before.replace("<footer>", "\n  <footer>\n"));
        same(&page(""));
        same(&page("<footer><p>Adiós</p></footer>"));
        same(&page(&format!("{FOOT}{}", FOOT.replace("pie", "otro").replace("Hola", "Otro"))));
        // Otra copia, aún distinta, de uno que ya estaba: el que había sigue igual.
        same(&page(&format!("{FOOT}{}", FOOT.replace("Hola", "Otro"))));
    }

    #[test]
    fn one_changed_copy_of_two_is_noticed() {
        let before = page(&format!("{FOOT}<hr>{FOOT}"));
        let after = page(&format!("{FOOT}<hr>{}", FOOT.replace("Hola", "Adiós")));
        assert_eq!(changed_item(&before, &after).as_deref(), Some("/Library/pie.lbi"));
        assert_eq!(changed_item(&before, &page(FOOT)), None);
    }

    #[test]
    fn an_item_put_inside_another_is_noticed() {
        // Las marcas del de fuera se quedan sin pareja: se perdería sin decir nada.
        let inner = FOOT.replace("pie", "otro");
        let after = page(&FOOT.replace("<p>Hola", &format!("{inner}<p>Hola")));
        assert_eq!(changed_item(&page(FOOT), &after).as_deref(), Some("/Library/pie.lbi"));
        let half = page(&FOOT.replace("<p>Hola", "<!-- #BeginLibraryItem \"/Library/otro.lbi\" --><p>Hola"));
        assert_eq!(changed_item(&page(FOOT), &half).as_deref(), Some("/Library/pie.lbi"));
        // Borrar una de las dos marcas es separarlo.
        assert_eq!(changed_item(&page(FOOT), &page(FOOT).replace("<!-- #EndLibraryItem -->", "")), None);
    }

    #[test]
    fn typing_marks_by_hand_is_never_refused() {
        // De otra ruta y de la misma, delante y detrás del que ya está.
        for typed in [FOOT.replace("pie", "menu"), FOOT.replace("Hola", "Nuevo")] {
            for (head, tail) in [("", FOOT), (FOOT, "")] {
                let mut before = page(&format!("{head}{tail}"));
                for (i, c) in typed.char_indices() {
                    let after = page(&format!("{head}{}{tail}", &typed[..i + c.len_utf8()]));
                    assert_eq!(changed_item(&before, &after), None, "{after}");
                    before = after;
                }
            }
        }
    }

    #[test]
    fn every_copy_is_updated() {
        let odd = FOOT.replace("/Library/pie.lbi", "/library/PIE.lbi");
        let text = page(&format!("{FOOT}<hr>{odd}{}", FOOT.replace("pie", "otro")));
        let new = update(&text, "/Library/pie.lbi", "<footer>Nuevo</footer>").expect("cambia");
        assert_eq!(new.matches("<footer>Nuevo</footer>").count(), 2);
        assert_eq!(new.matches("Hola").count(), 1, "el otro elemento no se toca");
        assert!(new.contains("\"/library/PIE.lbi\"") && new.contains("\"/Library/pie.lbi\""));
        assert_eq!(update(&new, "/Library/pie.lbi", "<footer>Nuevo</footer>"), None);
        assert_eq!(update(&text, "/Library/nada.lbi", "x"), None);
    }

    #[test]
    fn the_charset_of_the_file_stays_in_it() {
        assert_eq!(body_of("<meta charset=\"utf-8\">\r\n<p>x</p>"), "<p>x</p>");
        assert_eq!(body_of("<META http-equiv=\"Content-Type\" content=\"text/html; charset=iso-8859-1\" />\n<p>x</p>"), "<p>x</p>");
        assert_eq!(body_of("<meta content='text/html; charset=utf-8' http-equiv=Content-Type><p>x</p>"), "<p>x</p>");
        for whole in ["<p>x</p>", "<meta name=\"a\" content=\"charset=b\"><p>x</p>", "\n<p>x</p>\n", "<meta charset"] {
            assert_eq!(body_of(whole), whole);
        }
    }

    #[test]
    fn a_whole_page_is_not_an_item() {
        assert!(is_fragment("<meta charset=\"utf-8\"><header>x</header><p>body</p>"));
        for page in ["<!DOCTYPE html><p>x</p>", "<html><p>x</p></html>", "<HEAD></HEAD>", "<p>x</p><body\nclass=a>"] {
            assert!(!is_fragment(page), "{page}");
        }
    }

    #[test]
    fn detaching_leaves_the_content() {
        let text = page(&format!("{FOOT}{FOOT}"));
        let at = items(&text)[1].outer.start;
        assert_eq!(detach(&text, at), Some(page(&format!("{FOOT}<footer><p>Hola</p></footer>"))));
        assert_eq!(detach(&text, at + 1), None);
    }

    #[test]
    fn wrapping_makes_an_item() {
        assert_eq!(wrap("<footer><p>Hola</p></footer>", "/Library/pie.lbi"), FOOT);
    }

    #[test]
    fn only_the_elements_inside_are_locked() {
        let html = page(&format!("<div>{FOOT}</div>"));
        let doc = Document::parse(&html);
        let locked = doc.library_locked(&html);
        let mut tags: Vec<_> = locked.iter().map(|(id, path)| (doc.tag(*id).unwrap(), path.as_str())).collect();
        tags.sort();
        assert_eq!(tags, [("footer".to_string(), "/Library/pie.lbi"), ("p".to_string(), "/Library/pie.lbi")]);
        assert!(Document::parse_in(&html, Dialect::Server).library_locked(&html).is_empty());
    }
}
