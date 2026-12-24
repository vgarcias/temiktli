//! La codificación de los archivos: el único sitio donde los bytes de un archivo del sitio pasan a
//! texto y el texto vuelve a bytes. Cada archivo se guarda en la que tenía; solo se abre si volver
//! a codificar su texto da los mismos bytes, así que lo que no se edita no cambia.

use std::ops::Range;
use std::path::Path;

use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252};

use crate::eol;
use crate::filekind::{self, Lang};

/// Cómo está escrito un archivo: su codificación y si empieza con la marca de orden de bytes (BOM),
/// que se repone al guardar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileEncoding {
    encoding: &'static Encoding,
    bom: bool,
}

/// El primer carácter de un texto que no existe en la codificación de su archivo, y su línea
/// (desde 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unencodable {
    pub ch: char,
    pub line: usize,
}

/// Cuánto del principio de un archivo se mira para saber qué codificación declara (como hacen los
/// navegadores con una página).
const DECLARED_WITHIN: usize = 1024;

impl FileEncoding {
    /// UTF-8 sin BOM: la de lo que Temiktli crea.
    pub const UTF8: FileEncoding = FileEncoding { encoding: &encoding_rs::UTF_8_INIT, bom: false };

    /// UTF-8 con BOM.
    pub const UTF8_BOM: FileEncoding = FileEncoding { bom: true, ..FileEncoding::UTF8 };

    /// La de `name()` y `has_bom()`, para leer lo que se apuntó; `None` si no se conoce.
    pub fn from_parts(name: &str, bom: bool) -> Option<FileEncoding> {
        Encoding::for_label(name.as_bytes()).map(|encoding| FileEncoding { encoding, bom })
    }

    pub fn has_bom(self) -> bool {
        self.bom
    }

    /// Su nombre para enseñarlo; `None` si es UTF-8.
    pub fn label(self) -> Option<&'static str> {
        (self.encoding != UTF_8).then(|| self.name())
    }

    pub fn name(self) -> &'static str {
        self.encoding.name()
    }

    /// `text` como se escribe en el archivo, con su BOM si lo tenía. Nunca cambia un carácter por
    /// otro: si alguno no existe en la codificación, dice cuál y no da nada.
    pub fn encode(self, text: &str) -> Result<Vec<u8>, Unencodable> {
        let encoding = self.encoding;
        if encoding == UTF_8 {
            let bom = if self.bom { "\u{feff}" } else { "" };
            return Ok([bom, text].concat().into_bytes());
        }
        // `encoding_rs` lee UTF-16 pero no lo escribe.
        if encoding == UTF_16LE || encoding == UTF_16BE {
            let to_bytes = if encoding == UTF_16LE { u16::to_le_bytes } else { u16::to_be_bytes };
            let bom = self.bom.then_some(0xfeff);
            return Ok(bom.into_iter().chain(text.encode_utf16()).flat_map(to_bytes).collect());
        }
        let (bytes, _, unmappable) = encoding.encode(text);
        // Algunas codificaciones escriben un carácter parecido (Shift_JIS, «¥» como «\»): se lee lo
        // escrito para comprobar que es el mismo texto.
        let back = encoding.decode_without_bom_handling(&bytes).0;
        if !unmappable && back == text {
            return Ok(bytes.into_owned());
        }
        Err(first_unencodable(encoding, text))
    }

    /// La codificación que declara `text` si no es la de su archivo (`name`): quien lo lea después
    /// lo entendería mal. `None` si no importa: con BOM manda el BOM, con solo ASCII los bytes son
    /// los mismos y en una página de servidor la declaración habla de la respuesta.
    pub fn declared_mismatch(self, name: &str, text: &str) -> Option<String> {
        if self.bom || text.is_ascii() || is_server_page(name) {
            return None;
        }
        let label = &text[declarations(name, text).into_iter().next()?];
        (Encoding::for_label(label.as_bytes())? != self.encoding).then(|| label.to_string())
    }
}

/// El primer carácter de `text` que `encoding` no puede escribir tal cual.
fn first_unencodable(encoding: &'static Encoding, text: &str) -> Unencodable {
    let mut buf = [0; 4];
    let fits = |c: char| {
        let s = &*c.encode_utf8(&mut buf);
        let (bytes, _, unmappable) = encoding.encode(s);
        !unmappable && encoding.decode_without_bom_handling(&bytes).0 == s
    };
    let at = text.chars().map(fits).position(|fits| !fits).and_then(|n| text.char_indices().nth(n));
    let (byte, ch) = at.unwrap_or((0, char::REPLACEMENT_CHARACTER));
    Unencodable { ch, line: eol::view_line_col(text, byte).0 + 1 }
}

/// El texto del archivo `name` (su tipo sale de la extensión) y su codificación. Por orden: el BOM;
/// UTF-8, si los bytes lo son y no son solo ASCII; la que declara; UTF-8 si solo hay ASCII; y
/// Windows-1252. `None` si es binario o si volver a codificar el texto no daría los mismos bytes.
pub fn decode(name: &str, bytes: &[u8]) -> Option<(String, FileEncoding)> {
    if let Some((encoding, len)) = Encoding::for_bom(bytes) {
        let text = encoding.decode_without_bom_handling_and_without_replacement(&bytes[len..])?.into_owned();
        // Un UTF-32 se leería como UTF-16 lleno de nulos.
        let wide_nulls = encoding != UTF_8 && text.contains('\0');
        return (!wide_nulls).then_some((text, FileEncoding { encoding, bom: true }));
    }
    let ascii = bytes.is_ascii();
    if let Ok(text) = std::str::from_utf8(bytes)
        && (!ascii || is_server_page(name) || declared(name, bytes).is_none_or(|e| e == UTF_8))
    {
        return Some((text.to_string(), FileEncoding::UTF8));
    }
    if bytes.contains(&0) {
        return None;
    }
    let encoding = declared(name, bytes).filter(|&e| ascii || e != UTF_8).unwrap_or(WINDOWS_1252);
    let text = encoding.decode_without_bom_handling_and_without_replacement(bytes)?.into_owned();
    let found = FileEncoding { encoding, bom: false };
    found.encode(&text).is_ok_and(|back| back == bytes).then_some((text, found))
}

/// `decode` de lo que hay en `path`. `Ok(None)` si no se reconoce su codificación.
pub fn read(path: &Path) -> std::io::Result<Option<(String, FileEncoding)>> {
    Ok(decode(&path.to_string_lossy(), &std::fs::read(path)?))
}

/// `text` (del archivo `name`) para guardarlo en UTF-8: con su declaración cambiada, si tiene una,
/// y la codificación con la que se guarda, con BOM si sin él no se leería como UTF-8 (`needs_bom`).
pub fn to_utf8(name: &str, text: &str) -> (String, FileEncoding) {
    let mut out = text.to_string();
    for range in declarations(name, text).into_iter().rev() {
        let label = &text[range.clone()];
        // Lo que escribe el servidor (`<%= … %>`) no es un nombre que se pueda cambiar.
        if Encoding::for_label(label.as_bytes()) != Some(UTF_8) && !label.contains('<') {
            out.replace_range(range, "utf-8");
        }
    }
    let bom = needs_bom(name, &out);
    (out, if bom { FileEncoding::UTF8_BOM } else { FileEncoding::UTF8 })
}

/// ¿Necesita el BOM el archivo `name`, con el texto `text`, para que lo lean como UTF-8? Sí el código
/// de servidor (ASP.NET lo leería con la codificación del sistema) y lo que lee el navegador si no
/// lo declara donde él mira: una página, una hoja o un script. En los demás sobra o hace daño.
fn needs_bom(name: &str, text: &str) -> bool {
    let within = |ranges: Vec<Range<usize>>| ranges.first().is_some_and(|r| r.end <= DECLARED_WITHIN);
    match filekind::tab_lang(name) {
        Lang::Html => is_server_page(name) || !within(metas(text)),
        Lang::Css => !within(declarations(name, text)),
        Lang::Js | Lang::Cs | Lang::Vb => true,
        Lang::Json | Lang::Xml | Lang::Php | Lang::Text => false,
    }
}

fn is_server_page(name: &str) -> bool {
    temiktli_core::Dialect::of_path(name) == temiktli_core::Dialect::Server
}

/// La primera codificación conocida que declara el principio de `bytes`. UTF-16 no cuenta: si lo
/// fuera, la declaración no se podría leer como ASCII.
fn declared(name: &str, bytes: &[u8]) -> Option<&'static Encoding> {
    let head: String =
        bytes.iter().take(DECLARED_WITHIN).map(|&b| if b.is_ascii() { char::from(b) } else { '?' }).collect();
    declarations(name, &head)
        .into_iter()
        .find_map(|r| Encoding::for_label_no_replacement(head[r].as_bytes()))
        .filter(|&e| e != UTF_16LE && e != UTF_16BE && e != encoding_rs::X_USER_DEFINED)
}

/// Dónde están en `text` los nombres de codificación que declara un archivo como `name`: el
/// `@charset` de una hoja, el `encoding` de un `<?xml … ?>` y los `<meta>` de una página.
fn declarations(name: &str, text: &str) -> Vec<Range<usize>> {
    match filekind::tab_lang(name) {
        Lang::Css => {
            let open = "@charset \"";
            let len = text.strip_prefix(open).and_then(|rest| rest.find("\";"));
            len.map(|len| open.len()..open.len() + len).into_iter().collect()
        }
        Lang::Xml => xml_declaration(text).into_iter().collect(),
        // Los `<meta>` primero: en una página mandan sobre el `<?xml … ?>`.
        Lang::Html => metas(text).into_iter().chain(xml_declaration(text)).collect(),
        Lang::Php => metas(text),
        _ => Vec::new(),
    }
}

fn xml_declaration(text: &str) -> Option<Range<usize>> {
    let end = text.strip_prefix("<?xml").and_then(|rest| rest.find("?>"))? + "<?xml".len();
    attributes(text, "<?xml".len(), end).into_iter().find(|(name, _)| name == "encoding").map(|(_, value)| value)
}

/// El nombre de la codificación en cada `<meta>` de `text` que la declara, fuera de comentarios.
fn metas(text: &str) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(open) = text[at..].find('<').map(|i| at + i) {
        at = open + 1;
        if let Some(close) = skip_code(text, open) {
            let Some(close) = close else { break };
            at = close;
        } else if bytes.get(open + 1..open + 5).is_some_and(|tag| tag.eq_ignore_ascii_case(b"meta"))
            && bytes.get(open + 5).is_some_and(|b| b.is_ascii_whitespace() || *b == b'/')
            && let Some(end) = tag_end(bytes, open + 5)
        {
            found.extend(meta_label(text, attributes(text, open + 5, end)));
            at = end;
        }
    }
    found
}

/// Si en `open` empieza algo cuyo texto no son etiquetas (un comentario, código de servidor, o el
/// contenido de `<script>`, `<style>` o `<textarea>`), dónde seguir buscando: `Some(None)` si no
/// se cierra.
fn skip_code(text: &str, open: usize) -> Option<Option<usize>> {
    let rest = &text[open..];
    let until = |end: &str, from: usize| Some(rest[from..].find(end).map(|i| open + from + i + end.len()));
    if rest.starts_with("<!--") {
        return until("-->", 4);
    }
    if rest.starts_with("<%") {
        return until("%>", 2);
    }
    if rest.starts_with("<?") {
        return until("?>", 2);
    }
    let b = rest.as_bytes();
    for name in ["script", "style", "textarea"] {
        let n = name.len();
        let named = b.get(1..=n).is_some_and(|t| t.eq_ignore_ascii_case(name.as_bytes()));
        if named && b.get(n + 1).is_some_and(|c| c.is_ascii_whitespace() || matches!(c, b'>' | b'/')) {
            // El primer `</name` (sin distinguir mayúsculas) tras la etiqueta de apertura.
            let found = rest[n + 1..]
                .match_indices("</")
                .map(|(i, _)| n + 1 + i)
                .find(|&i| b.get(i + 2..i + 2 + n).is_some_and(|t| t.eq_ignore_ascii_case(name.as_bytes())));
            return Some(found.map(|i| open + i + 2 + n));
        }
    }
    None
}

/// Dónde acaba (su `>`) la etiqueta cuyos atributos empiezan en `at`; `None` si está cortada.
fn tag_end(bytes: &[u8], at: usize) -> Option<usize> {
    let mut quote = None;
    for (i, &b) in bytes.iter().enumerate().skip(at) {
        match quote {
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None if b == b'"' || b == b'\'' => quote = Some(b),
            None if b == b'>' => return Some(i),
            None => {}
        }
    }
    None
}

/// La codificación de un `<meta>`: su `charset` o, si es el de `Content-Type`, la de su `content`.
fn meta_label(text: &str, attrs: Vec<(String, Range<usize>)>) -> Option<Range<usize>> {
    let get = |wanted: &str| attrs.iter().find(|(name, _)| name == wanted).map(|(_, value)| value.clone());
    if let Some(charset) = get("charset") {
        return Some(charset);
    }
    if !text[get("http-equiv")?].trim().eq_ignore_ascii_case("content-type") {
        return None;
    }
    let content = get("content")?;
    let value = text[content.clone()].to_ascii_lowercase();
    let after = value.find("charset")? + "charset".len();
    let rest = value[after..].trim_start().strip_prefix('=')?.trim_start_matches([' ', '\t', '\r', '\n', '"', '\'']);
    let len = rest.find(|c: char| c.is_ascii_whitespace() || matches!(c, ';' | '"' | '\'')).unwrap_or(rest.len());
    let start = content.start + value.len() - rest.len();
    (len > 0).then_some(start..start + len)
}

/// Los atributos con valor de `text[at..end]`: su nombre en minúsculas y dónde está el valor, sin
/// comillas.
fn attributes(text: &str, mut at: usize, end: usize) -> Vec<(String, Range<usize>)> {
    let bytes = &text.as_bytes()[..end];
    let skip = |from: usize, while_: &dyn Fn(u8) -> bool| {
        bytes[from..].iter().position(|&b| !while_(b)).map_or(end, |i| from + i)
    };
    let space = |b: u8| b.is_ascii_whitespace();
    let mut found = Vec::new();
    while at < end {
        let start = skip(at, &|b| space(b) || b == b'/' || b == b'=');
        let name_end = skip(start, &|b| !space(b) && b != b'=' && b != b'/');
        let equals = skip(name_end, &space);
        at = name_end.max(at + 1);
        if bytes.get(equals) != Some(&b'=') {
            continue;
        }
        let open = skip(equals + 1, &space);
        let value = match bytes.get(open) {
            Some(&q) if q == b'"' || q == b'\'' => open + 1..skip(open + 1, &|b| b != q),
            _ => open..skip(open, &|b| !space(b)),
        };
        at = value.end + 1;
        found.push((text[start..name_end].to_ascii_lowercase(), value));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w1252() -> FileEncoding {
        decode("a.txt", b"\xe9").unwrap().1
    }

    #[test]
    fn windows_1252_round_trips_every_byte() {
        let bytes: Vec<u8> = (1..=255).collect();
        let (text, enc) = decode("a.txt", &bytes).unwrap();
        assert_eq!(enc.label(), Some("windows-1252"));
        assert!(text.contains('€') && text.contains('ñ'));
        assert_eq!(enc.encode(&text).unwrap(), bytes);
    }

    #[test]
    fn a_declared_encoding_is_used() {
        for (name, bytes, label, has) in [
            ("a.html", &b"<meta charset=\"windows-1251\">\xcf"[..], "windows-1251", 'П'),
            ("a.html", b"<META content='text/html; charset=ISO-8859-2' http-equiv=Content-Type>\xb3", "ISO-8859-2", 'ł'),
            ("a.aspx", b"<%@ Page %><meta charset=iso-8859-2>\xb3", "ISO-8859-2", 'ł'),
            ("a.php", b"<?php ?><meta charset=iso-8859-2>\xb3", "ISO-8859-2", 'ł'),
            ("a.css", b"@charset \"iso-8859-2\";\xb3", "ISO-8859-2", 'ł'),
            ("a.svg", b"<?xml version='1.0' encoding='iso-8859-2'?>\xb3", "ISO-8859-2", 'ł'),
            ("a.html", b"<meta charset=\"shift_jis\">\x93\xfa", "Shift_JIS", '日'),
            // No cuentan: en un comentario, sin `http-equiv`, desconocida, de otro tipo de archivo
            // o una que el propio archivo desmiente.
            ("a.html", b"<!-- <meta charset=iso-8859-2> -->\xe9", "windows-1252", 'é'),
            ("a.html", b"<meta name=x content='charset=iso-8859-2'>\xe9", "windows-1252", 'é'),
            ("a.html", b"<meta charset=inventada>\xe9", "windows-1252", 'é'),
            ("a.js", b"// <meta charset=iso-8859-2>\xe9", "windows-1252", 'é'),
            ("a.html", b"<meta charset=utf-8>\xe9", "windows-1252", 'é'),
            ("a.html", b"<meta charset=utf-16>\xe9", "windows-1252", 'é'),
        ] {
            let (text, enc) = decode(name, bytes).unwrap();
            assert_eq!(enc.label(), Some(label), "{text}");
            assert!(text.ends_with(has), "{text}");
            assert_eq!(enc.encode(&text).unwrap(), bytes);
        }
    }

    #[test]
    fn meta_inside_script_style_or_server_code_is_not_a_declaration() {
        for text in [
            "<script>var a = \"<meta charset=iso-8859-2>\";</script>",
            "<SCRIPT type=text/javascript>document.write('<meta charset=iso-8859-2>')</SCRIPT>",
            "<style>/* <meta charset=iso-8859-2> */</style>",
            "<textarea><meta charset=iso-8859-2></textarea>",
            "<% Response.Write(\"<meta charset=iso-8859-2>\") %>",
            "<?php echo '<meta charset=iso-8859-2>'; ?>",
        ] {
            assert!(metas(text).is_empty(), "{text}");
        }
        // Lo de después del código sí cuenta, y también lo de `<noscript>`.
        for text in ["<script>x</script><meta charset=iso-8859-2>", "<?php ?><meta charset=iso-8859-2>", "<noscript><meta charset=iso-8859-2></noscript>"] {
            assert_eq!(metas(text).len(), 1, "{text}");
        }
    }

    #[test]
    fn valid_utf8_wins_over_the_declaration() {
        let page = "<meta charset=\"iso-8859-1\">ñ";
        assert_eq!(decode("a.html", page.as_bytes()), Some((page.to_string(), FileEncoding::UTF8)));
        assert_eq!(FileEncoding::UTF8.label(), None);
    }

    #[test]
    fn ascii_follows_its_declaration_except_in_server_pages() {
        let page = b"<meta charset=\"iso-8859-1\">";
        assert_eq!(decode("a.html", page).unwrap().1.label(), Some("windows-1252"));
        for name in ["a.aspx", "a.ASCX", "a.master"] {
            assert_eq!(decode(name, page).unwrap().1, FileEncoding::UTF8, "{name}");
        }
        assert_eq!(decode("a.html", b"<p>x").unwrap().1, FileEncoding::UTF8);
        assert_eq!(decode("a.html", b"").unwrap().1, FileEncoding::UTF8);
        // Declarar UTF-8 no cambia nada, ni siquiera con un byte nulo suelto.
        assert_eq!(decode("a.html", b"<meta charset=utf-8>a\0").unwrap().1, FileEncoding::UTF8);
    }

    #[test]
    fn utf16_and_boms_round_trip() {
        let le: Vec<u8> = "\u{feff}ñ😀".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let be: Vec<u8> = "\u{feff}ñ😀".encode_utf16().flat_map(u16::to_be_bytes).collect();
        for (bytes, label) in [("\u{feff}ñ😀".as_bytes().to_vec(), None), (le, Some("UTF-16LE")), (be, Some("UTF-16BE"))] {
            let (text, enc) = decode("a.html", &bytes).unwrap();
            assert_eq!((text.as_str(), enc.label()), ("ñ😀", label));
            assert_eq!(enc.encode(&text).unwrap(), bytes);
        }
        // Un segundo BOM es texto: también se queda.
        let two = "\u{feff}\u{feff}a".as_bytes();
        let (text, enc) = decode("a.css", two).unwrap();
        assert_eq!(enc.encode(&text).unwrap(), two);
    }

    #[test]
    fn binary_and_broken_files_are_refused() {
        for bytes in [
            &[0xff, 0xfe, 0x41][..],
            b"a\0\xe9",
            b"\xef\xbb\xbf\xe9",
            // UTF-16 con un sustituto suelto, y UTF-32.
            b"\xff\xfe\x00\xd8",
            b"\xff\xfe\0\0a\0\0\0",
            // Declara una que sus bytes no cumplen.
            b"<meta charset=shift_jis>\x93",
        ] {
            assert_eq!(decode("a.html", bytes), None, "{bytes:?}");
        }
    }

    #[test]
    fn what_does_not_fit_is_named() {
        assert_eq!(w1252().encode("a\nb😀"), Err(Unencodable { ch: '😀', line: 2 }));
        assert_eq!(w1252().encode("a\r\nb\r\n日本"), Err(Unencodable { ch: '日', line: 3 }));
        // Shift_JIS escribiría «¥» como «\»: no es el mismo carácter.
        let sjis = decode("a.html", b"<meta charset=shift_jis>").unwrap().1;
        assert_eq!(sjis.encode("日\n¥"), Err(Unencodable { ch: '¥', line: 2 }));
    }

    #[test]
    fn a_contradicting_declaration_is_told() {
        let says = |enc: FileEncoding, name: &str, text: &str| enc.declared_mismatch(name, text);
        assert_eq!(says(w1252(), "a.html", "<meta charset=\"utf-8\">ñ").as_deref(), Some("utf-8"));
        assert_eq!(says(FileEncoding::UTF8, "a.css", "@charset \"iso-8859-1\";ñ").as_deref(), Some("iso-8859-1"));
        assert_eq!(says(w1252(), "a.html", "<meta charset=\"iso-8859-1\">ñ"), None);
        assert_eq!(says(w1252(), "a.html", "ñ"), None);
        // Con solo ASCII las dos dan los mismos bytes, y en una página de servidor habla de la
        // respuesta, no del archivo.
        assert_eq!(says(w1252(), "a.html", "<meta charset=\"utf-8\">n"), None);
        assert_eq!(says(w1252(), "a.aspx", "<meta charset=\"utf-8\">ñ"), None);
        // Con BOM manda el BOM.
        let bom = decode("a.html", "\u{feff}a".as_bytes()).unwrap().1;
        assert_eq!(says(bom, "a.html", "<meta charset=\"iso-8859-1\">ñ"), None);
    }

    #[test]
    fn converting_rewrites_the_declaration() {
        for (name, text, expected, bom) in [
            ("a.html", "<meta charset=\"ISO-8859-1\" >ñ", "<meta charset=\"utf-8\" >ñ", false),
            (
                "a.html",
                "<meta http-equiv='Content-Type' content='text/html; charset=windows-1252'/>",
                "<meta http-equiv='Content-Type' content='text/html; charset=utf-8'/>",
                false,
            ),
            ("a.css", "@charset \"iso-8859-1\";\na{}", "@charset \"utf-8\";\na{}", false),
            ("a.xml", "<?xml version=\"1.0\" encoding=\"iso-8859-1\"?><a/>", "<?xml version=\"1.0\" encoding=\"utf-8\"?><a/>", false),
            ("a.aspx", "<%@ Page %>\r\n<meta charset=latin1>ñ", "<%@ Page %>\r\n<meta charset=utf-8>ñ", true),
            ("a.cs", "// ñ", "// ñ", true),
            // Sin declaración que el navegador vaya a leer, el BOM es lo que dice que es UTF-8.
            ("a.html", "<p>ñ</p>", "<p>ñ</p>", true),
            ("a.css", "/* ñ */", "/* ñ */", true),
            ("a.js", "// ñ", "// ñ", true),
            // A estos un BOM les haría daño, o no les hace falta.
            ("a.php", "<?php // ñ", "<?php // ñ", false),
            ("a.json", "[\"ñ\"]", "[\"ñ\"]", false),
            ("a.xml", "<a>ñ</a>", "<a>ñ</a>", false),
            (
                "a.html",
                "<?xml version=\"1.0\" encoding=\"iso-8859-1\"?><p>ñ</p>",
                "<?xml version=\"1.0\" encoding=\"utf-8\"?><p>ñ</p>",
                true,
            ),
            ("a.html", "<meta charset=\"UTF-8\">", "<meta charset=\"UTF-8\">", false),
            ("a.html", "<p>charset=iso-8859-1</p>", "<p>charset=iso-8859-1</p>", true),
        ] {
            let (got, enc) = to_utf8(name, text);
            assert_eq!(got, expected);
            assert_eq!(enc.label(), None);
            let start = if bom { "\u{feff}" } else { "" };
            assert_eq!(enc.encode(&got).unwrap(), format!("{start}{expected}").as_bytes(), "{name}");
        }
        // Una declaración que queda más allá de donde miran los navegadores no basta.
        let far = format!("{}<meta charset=latin1>", " ".repeat(5000));
        assert_eq!(to_utf8("a.html", &far).1, FileEncoding::UTF8_BOM);
        // Pero también cambia.
        let far = format!("<%@ Page %>{}<meta charset=latin1>", " ".repeat(5000));
        assert!(to_utf8("a.aspx", &far).0.ends_with("<meta charset=utf-8>"));
    }
}
