//! Lo que se escribe al llevar un archivo del panel a la vista de código, según dónde cae (`dropfile.js`).

use crate::site::{alt_from, escape_attr};
use temiktli_core::assets::{self, AssetKind};

/// La etiqueta de un archivo de audio o de vídeo.
pub fn media_tag(rel: &str) -> &'static str {
    let ext = rel.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    if matches!(ext.as_str(), "mp3" | "wav" | "m4a" | "oga" | "flac") { "audio" } else { "video" }
}

/// El texto que lleva a `rel` (su enlace ya hecho es `href`) en un sitio `context`: `html`, `attr` (el
/// valor de un atributo), `css` o cualquier otro, donde va la ruta sola.
pub fn piece(rel: &str, href: &str, context: &str) -> String {
    let kind = assets::kind_of(rel);
    let safe = escape_attr(href);
    match (context, kind) {
        ("html", AssetKind::Image) => format!("<img src=\"{safe}\" alt=\"{}\">", escape_attr(&alt_from(rel))),
        ("html", AssetKind::Media) => {
            let tag = media_tag(rel);
            format!("<{tag} src=\"{safe}\" controls></{tag}>")
        }
        ("html", AssetKind::Style) => format!("<link rel=\"stylesheet\" href=\"{safe}\">"),
        ("html", AssetKind::Script) => format!("<script src=\"{safe}\"></script>"),
        ("html", _) => {
            let name = rel.rsplit('/').next().unwrap_or(rel);
            let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
            let label = if stem.is_empty() { name } else { stem };
            format!("<a href=\"{safe}\">{}</a>", label.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;"))
        }
        ("attr", _) => safe,
        ("css", AssetKind::Image | AssetKind::Font) => format!("url(\"{href}\")"),
        ("css", AssetKind::Style) => format!("@import url(\"{href}\");"),
        _ => href.to_string(),
    }
}

/// La posición `at` de JavaScript (unidades UTF-16) como posición de `text`. `None` si no es de un carácter.
pub fn byte_at(text: &str, at: usize) -> Option<usize> {
    let mut units = 0;
    for (i, c) in text.char_indices() {
        if units >= at {
            return (units == at).then_some(i);
        }
        units += c.len_utf16();
    }
    (units == at).then_some(text.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_file_has_its_piece_in_each_place() {
        let files = ["img/mi-foto.png", "v/a.mp4", "v/a.mp3", "c/a.css", "j/a.js", "p/Mi página.html", "f/a.woff2", "d/a.pdf"];
        let row = |context: &str| files.map(|f| piece(f, "x", context));
        assert_eq!(row("html"), [
            "<img src=\"x\" alt=\"mi foto\">", "<video src=\"x\" controls></video>", "<audio src=\"x\" controls></audio>",
            "<link rel=\"stylesheet\" href=\"x\">", "<script src=\"x\"></script>", "<a href=\"x\">Mi página</a>",
            "<a href=\"x\">a</a>", "<a href=\"x\">a</a>",
        ]);
        assert_eq!(row("css"), ["url(\"x\")", "x", "x", "@import url(\"x\");", "x", "x", "url(\"x\")", "x"]);
        for only_the_path in ["attr", "script", "otro"] {
            assert_eq!(row(only_the_path), ["x"; 8], "{only_the_path}");
        }
    }

    #[test]
    fn names_cannot_break_the_markup() {
        assert_eq!(piece("a&b.png", "a&b.png", "html"), "<img src=\"a&amp;b.png\" alt=\"a&amp;b\">");
        assert_eq!(piece("a&b.png", "a&b.png", "attr"), "a&amp;b.png");
        assert_eq!(piece("a&b.png", "a&b.png", "css"), "url(\"a&b.png\")");
        assert_eq!(piece("a<b.pdf", "a%3Cb.pdf", "html"), "<a href=\"a%3Cb.pdf\">a&lt;b</a>");
    }

    #[test]
    fn a_javascript_position_becomes_a_byte() {
        assert_eq!(byte_at("añ👍b", 0), Some(0));
        assert_eq!(byte_at("añ👍b", 2), Some(3));
        assert_eq!(byte_at("añ👍b", 3), None, "en medio de un carácter");
        assert_eq!(byte_at("añ👍b", 4), Some(7));
        assert_eq!(byte_at("añ👍b", 5), Some(8));
        assert_eq!(byte_at("añ👍b", 6), None);
    }
}
