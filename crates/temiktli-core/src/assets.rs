//! Recursos del sitio, para el panel de recursos: qué tipo de archivo es cada uno y qué
//! colores y direcciones externas usan las hojas de estilo y las páginas.
//!
//! No lee el disco (el shell recorre el sitio y pasa los textos). Los colores salen del
//! tokenizador de CSS y solo de valores de declaraciones (tras `:`), así que un selector
//! `#add` o un `href="#bad"` no cuentan como color. Los colores con nombre (`red`) no se
//! recogen: confundirían palabras clave con colores.

use cssparser::{ParseError, Parser, Token};
use std::collections::HashSet;

/// Tipo de recurso, según la extensión.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AssetKind {
    Image,
    Media,
    Font,
    Script,
    Style,
    Page,
    Other,
}

const KINDS: &[(AssetKind, &[&str])] = &[
    (AssetKind::Image, &["png", "jpg", "jpeg", "gif", "webp", "svg", "avif", "ico", "bmp"]),
    (AssetKind::Media, &["mp4", "webm", "ogg", "ogv", "oga", "mp3", "wav", "m4a", "mov", "flac"]),
    (AssetKind::Font, &["woff", "woff2", "ttf", "otf", "eot"]),
    (AssetKind::Script, &["js", "mjs"]),
    (AssetKind::Style, &["css"]),
    (AssetKind::Page, &["html", "htm"]),
];

/// Tipo de un archivo por su extensión (sin distinguir mayúsculas). Acepta rutas con `/`.
pub fn kind_of(path: &str) -> AssetKind {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let Some((stem, ext)) = name.rsplit_once('.') else { return AssetKind::Other };
    if stem.is_empty() {
        return AssetKind::Other; // `.gitignore`, `.png`: archivos ocultos, no recursos
    }
    let ext = ext.to_ascii_lowercase();
    KINDS.iter().find(|(_, exts)| exts.contains(&ext.as_str())).map_or(AssetKind::Other, |(k, _)| *k)
}

/// Funciones de color de CSS.
const COLOR_FUNCTIONS: &[&str] =
    &["rgb", "rgba", "hsl", "hsla", "hwb", "lab", "lch", "oklab", "oklch", "color"];

fn is_hex_color(v: &str) -> bool {
    matches!(v.len(), 3 | 4 | 6 | 8) && v.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Colores que aparecen en un CSS (una hoja entera o el contenido de un atributo `style`),
/// sin repetir y en el orden en que aparecen. Los hexadecimales van en minúsculas; las
/// funciones (`rgb(…)`, `hsl(…)`…) tal como están escritas, con los espacios simplificados.
pub fn css_colors(css: &str) -> Vec<String> {
    let mut parser = Parser::new(css);
    let mut found = Vec::new();
    statements(&mut parser, &mut found);
    let mut seen = HashSet::new();
    found.retain(|c| seen.insert(c.clone()));
    found
}

/// Recorre sentencias (`prop: valor;` o `preludio { … }`). Lo que parece un color tras un `:`
/// queda pendiente: se confirma al acabar la declaración (`;` o fin del bloque) y se descarta
/// si resulta ser el preludio de un bloque, como el `:hover #bad` de un selector.
fn statements(p: &mut Parser<'_>, found: &mut Vec<String>) {
    let mut pending: Vec<String> = Vec::new();
    let mut after_colon = false;
    loop {
        let start = p.position();
        let tok = match p.next_including_whitespace_and_comments() {
            Ok(t) => t.clone(),
            Err(_) => break,
        };
        match tok {
            Token::Colon => after_colon = true,
            Token::Semicolon => {
                found.append(&mut pending);
                after_colon = false;
            }
            Token::CurlyBracketBlock => {
                pending.clear();
                after_colon = false;
                let _ = p.parse_nested_block(|inner| {
                    statements(inner, found);
                    Ok::<(), ParseError<()>>(())
                });
            }
            _ if after_colon => value_token(p, &tok, start, &mut pending),
            Token::Function(_) | Token::ParenthesisBlock | Token::SquareBracketBlock => skip_block(p),
            _ => {}
        }
    }
    found.append(&mut pending);
}

/// Un token dentro de un valor: color hexadecimal, función de color, o función o paréntesis
/// que puede contener colores (`linear-gradient(#fff, rgb(…))`, `var(--x, #000)`).
fn value_token(p: &mut Parser<'_>, tok: &Token<'_>, start: cssparser::SourcePosition, out: &mut Vec<String>) {
    match tok {
        Token::Hash(v) | Token::IDHash(v) if is_hex_color(v) => out.push(format!("#{}", v.to_ascii_lowercase())),
        Token::Function(name) if COLOR_FUNCTIONS.contains(&name.to_ascii_lowercase().as_str()) => {
            skip_block(p);
            out.push(p.slice_from(start).split_whitespace().collect::<Vec<_>>().join(" "));
        }
        Token::Function(_) | Token::ParenthesisBlock | Token::SquareBracketBlock => {
            let _ = p.parse_nested_block(|inner| {
                loop {
                    let start = inner.position();
                    let Ok(t) = inner.next_including_whitespace_and_comments().cloned() else { break };
                    value_token(inner, &t, start, out);
                }
                Ok::<(), ParseError<()>>(())
            });
        }
        Token::CurlyBracketBlock => skip_block(p),
        _ => {}
    }
}

fn skip_block(p: &mut Parser<'_>) {
    let _ = p.parse_nested_block(|inner| {
        while inner.next_including_whitespace_and_comments().is_ok() {}
        Ok::<(), ParseError<()>>(())
    });
}

/// Colores del CSS de una página: sus `<style>` y sus atributos `style`, sin repetir y en orden.
pub fn page_colors(html: &str) -> Vec<String> {
    let doc = crate::dom::Document::parse_plain(html);
    let mut found = Vec::new();
    for (id, _) in doc.element_tree() {
        let css = match doc.tag(id).as_deref() {
            Some("style") => doc.text(id),
            _ => doc.attr(id, "style"),
        };
        if let Some(css) = css {
            found.extend(css_colors(&css));
        }
    }
    let mut seen = HashSet::new();
    found.retain(|c| seen.insert(c.clone()));
    found
}

/// Direcciones `http://` y `https://` que aparecen en un texto, sin repetir y en orden.
/// Terminan en un espacio, comilla, `<`, `>` o `)`; se quita la puntuación final (`.`, `,`…).
pub fn external_urls(text: &str) -> Vec<String> {
    let lower = text.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut from = 0;
    while let Some(rel) = lower[from..].find("http") {
        let start = from + rel;
        let scheme_len = if lower[start..].starts_with("https://") {
            8
        } else if lower[start..].starts_with("http://") {
            7
        } else {
            from = start + 4;
            continue;
        };
        // Que no sea el final de otra palabra (`xhttp://`).
        if lower[..start].chars().next_back().is_some_and(|c| c.is_alphanumeric()) {
            from = start + scheme_len;
            continue;
        }
        let rest = &text[start..];
        let len = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | ')' | '`'))
            .unwrap_or(rest.len());
        let url = rest[..len].trim_end_matches(['.', ',', ';', ':', '!', '?']);
        if url.len() > scheme_len && seen.insert(url.to_string()) {
            out.push(url.to_string());
        }
        from = start + len.max(scheme_len);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_files_by_extension() {
        assert_eq!(kind_of("img/Foto.PNG"), AssetKind::Image);
        assert_eq!(kind_of("a.svg"), AssetKind::Image);
        assert_eq!(kind_of("media/intro.webm"), AssetKind::Media);
        assert_eq!(kind_of("fonts/x.woff2"), AssetKind::Font);
        assert_eq!(kind_of("js/app.mjs"), AssetKind::Script);
        assert_eq!(kind_of("css/main.css"), AssetKind::Style);
        assert_eq!(kind_of("index.HTM"), AssetKind::Page);
        assert_eq!(kind_of("notas.txt"), AssetKind::Other);
        assert_eq!(kind_of("png"), AssetKind::Other);
        assert_eq!(kind_of("img/.png"), AssetKind::Other);
        assert_eq!(kind_of("carpeta.css\\archivo"), AssetKind::Other);
    }

    #[test]
    fn collects_colors_from_declaration_values_only() {
        let css = "#add, .x:hover #bad { color: #FFF; background: #1e90ffcc; }\n\
                   @media (max-width: 600px) { #cab { border: 1px solid #123456 } }\n\
                   a { color: #fff; }";
        assert_eq!(css_colors(css), ["#fff", "#1e90ffcc", "#123456"]);
    }

    #[test]
    fn collects_color_functions_and_colors_inside_other_functions() {
        let css = ".a { color: rgb(255 0 0 / 50%); background: linear-gradient(to right, #000, hsl( 120 ,  50%, 50% )); }\n\
                   .b { color: var(--marca, oklch(70% 0.1 200)); }";
        assert_eq!(css_colors(css), ["rgb(255 0 0 / 50%)", "#000", "hsl( 120 , 50%, 50% )", "oklch(70% 0.1 200)"]);
    }

    #[test]
    fn works_on_style_attributes_and_ignores_comments_and_bad_hex() {
        assert_eq!(css_colors("color: #abc; border-color:#ABCDEF"), ["#abc", "#abcdef"]);
        assert_eq!(css_colors("/* color: #fff */ a { color: #12; width: 10px }"), Vec::<String>::new());
        assert_eq!(css_colors("a { background: url(#fff) }"), Vec::<String>::new());
        assert_eq!(css_colors(""), Vec::<String>::new());
    }

    #[test]
    fn page_colors_come_from_style_blocks_and_style_attributes_only() {
        let html = "<html><head><style>a { color: #ABC } #fff { margin: 0 }</style></head>\
                    <body><p style=\"background: rgb(1, 2, 3); color: #abc\">Nota: #123456</p>\
                    <a href=\"#bad\">x</a><script>const c = '#999';</script></body></html>";
        assert_eq!(page_colors(html), ["#abc", "rgb(1, 2, 3)"]);
        assert!(page_colors("").is_empty());
    }

    #[test]
    fn finds_external_urls_once_and_in_order() {
        let text = r#"<link href="https://cdn.example.com/a.css"><a href='http://example.org/x?y=1'>x</a>
            Ver https://example.org/doc. Y otra vez https://cdn.example.com/a.css, fin.
            url(https://fonts.example.net/f.woff2) xhttp://no.es https:// HTTPS://Mayus.example/X"#;
        assert_eq!(
            external_urls(text),
            [
                "https://cdn.example.com/a.css",
                "http://example.org/x?y=1",
                "https://example.org/doc",
                "https://fonts.example.net/f.woff2",
                "HTTPS://Mayus.example/X",
            ]
        );
        assert!(external_urls("sin enlaces, httpx y http:/roto").is_empty());
    }
}
