//! Fines de línea. El cuadro de texto de la vista de código convierte `\r\n` y `\r` en `\n`, así
//! que lo que la vista tiene nunca lleva `\r`. Una pestaña guarda su texto así en memoria, junto
//! con el texto crudo del disco y su fin de línea: al guardar, `tab_to_disk` deja byte a byte lo
//! que no se tocó. El documento, en cambio, se queda en memoria tal como está en disco: aquí se
//! convierte solo al cruzar hacia la vista de código o el menú Buscar —su «texto de vista»— y al
//! volver, junto con las posiciones que van y vienen entre los dos textos.

use std::borrow::Cow;

use temiktli_core::prefs::Prefs;

/// Fin de línea de un archivo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eol {
    Lf,
    CrLf,
    /// Solo lo elige Preferencias para los archivos nuevos; ningún archivo leído lo tiene.
    Cr,
}

/// El fin de línea de lo que Temiktli crea: el de Preferencias o, sin elegir, el de la plataforma.
pub fn default_eol(prefs: &Prefs) -> Eol {
    match prefs.new_file_eol.as_deref() {
        Some("crlf") => Eol::CrLf,
        Some("cr") => Eol::Cr,
        Some("lf") => Eol::Lf,
        _ if cfg!(windows) => Eol::CrLf,
        _ => Eol::Lf,
    }
}

/// `text` con `\n` en cada línea.
pub fn lf(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// El fin de línea de un texto: `\r\n` si es el de la mayoría de sus saltos de línea, `\r` si
/// los `\r` sueltos son más que los demás; si no, `\n`.
pub fn eol_of(raw: &str) -> Eol {
    let crlf = raw.matches("\r\n").count();
    let bare = raw.matches('\n').count() - crlf;
    let cr = raw.matches('\r').count() - crlf;
    if cr > crlf && cr > bare {
        Eol::Cr
    } else if crlf > bare {
        Eol::CrLf
    } else {
        Eol::Lf
    }
}

// ---------- El documento visto desde la vista de código ----------

/// ¿Es este `\r` (el byte `i` de `raw`) la primera mitad de un `\r\n`? Ese no está en la vista.
fn cr_of_crlf(raw: &str, i: usize) -> bool {
    raw.as_bytes().get(i..).is_some_and(|rest| rest.starts_with(b"\r\n"))
}

/// El texto de vista de `raw`: con `\n` en cada línea, como lo tiene la vista de código. Si no
/// lleva ningún `\r` es el mismo texto, sin copiarlo.
pub fn view_text(raw: &str) -> Cow<'_, str> {
    if raw.contains('\r') { Cow::Owned(lf(raw)) } else { Cow::Borrowed(raw) }
}

/// Lo que devuelve la vista de código (`edited`, con `\n`) frente al documento `raw`: `None` si
/// es lo que ya mostraba —no es un cambio—; si no, el texto nuevo: lo que no cambió, tal como
/// estaba, y lo que cambió con el fin de línea del documento (`last` si el documento no tiene
/// ningún salto de línea, ver `eol_or`).
pub fn from_view(raw: &str, edited: &str, last: Eol) -> Option<String> {
    let view = view_text(raw);
    (view != edited).then(|| splice(raw, &view, edited, eol_or(raw, last)))
}

/// `raw` con su texto de vista `view` cambiado por `edited`: el principio y el final que los dos
/// comparten se quedan byte a byte como en `raw`, con sus fines de línea aunque estén mezclados;
/// solo el tramo del medio, el que cambió, se escribe con `eol`.
fn splice(raw: &str, view: &str, edited: &str, eol: Eol) -> String {
    let head: usize = view.chars().zip(edited.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum();
    let room = view.len().min(edited.len()) - head;
    let tail: usize = view[head..]
        .chars()
        .rev()
        .zip(edited[head..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .scan(0, |sum, n| {
            *sum += n;
            (*sum <= room).then_some(n)
        })
        .sum();
    let to_raw = |at: usize| view_offset_to_byte(raw, view[..at].encode_utf16().count());
    let (start, end) = (to_raw(head), to_raw(view.len() - tail));
    let middle = &edited[head..edited.len() - tail];
    [&raw[..start], &to_disk(middle, eol), &raw[end..]].concat()
}

/// El fin de línea de `raw` si tiene algún salto de línea; si no, `last`: un documento vaciado
/// no olvida el que tenía.
pub fn eol_or(raw: &str, last: Eol) -> Eol {
    if raw.contains(['\n', '\r']) { eol_of(raw) } else { last }
}

/// Un reemplazo del menú Buscar sobre el documento `raw`: `new_text` con el fin de línea del
/// documento. `None` si el documento ya no mide lo que medía cuando el menú lo leyó (`from_len`,
/// en unidades UTF-16 de su texto de vista): cambió desde entonces.
pub fn replacement(raw: &str, from_len: usize, new_text: &str) -> Option<String> {
    (view_len(raw) == from_len).then(|| splice(raw, &view_text(raw), new_text, eol_of(raw)))
}

/// El byte de `raw` que corresponde a la posición `offset` (en unidades UTF-16, como las de
/// JavaScript) de su texto de vista. La posición de un salto de línea cae en su primer byte;
/// una más allá del final, en el final.
pub fn view_offset_to_byte(raw: &str, offset: usize) -> usize {
    let mut units = 0;
    for (i, c) in raw.char_indices() {
        if units >= offset {
            return i;
        }
        if !cr_of_crlf(raw, i) {
            units += c.len_utf16();
        }
    }
    raw.len()
}

/// Línea y columna (desde 0, en unidades UTF-16) que tiene en el texto de vista el byte `byte`
/// de `raw`. Son saltos de línea `\r\n`, `\n` y un `\r` suelto.
pub fn view_line_col(raw: &str, byte: usize) -> (usize, usize) {
    let before = &raw[..byte];
    let (mut line, mut start) = (0, 0);
    for (i, b) in before.bytes().enumerate() {
        if b == b'\n' || (b == b'\r' && !cr_of_crlf(raw, i)) {
            line += 1;
            start = i + 1;
        }
    }
    // Justo entre el `\r` y el `\n` de un salto, ese `\r` no es una columna más.
    let end = if byte > start && cr_of_crlf(raw, byte - 1) { byte - 1 } else { byte };
    (line, raw[start..end].encode_utf16().count())
}

/// Lo que mide `part` en el texto de vista, en unidades UTF-16.
pub fn view_len(part: &str) -> usize {
    part.char_indices().filter(|&(i, _)| !cr_of_crlf(part, i)).map(|(_, c)| c.len_utf16()).sum()
}

/// Un texto leído del disco como lo tiene la vista de código —sin la marca de orden de bytes
/// y con `\n` en cada línea— y el fin de línea que tenía.
pub fn from_disk(raw: &str) -> (String, Eol) {
    let raw = raw.trim_start_matches('\u{feff}');
    (lf(raw), eol_of(raw))
}

/// `raw` sin la marca de orden de bytes.
pub fn without_bom(raw: &str) -> &str {
    raw.trim_start_matches('\u{feff}')
}

/// Como `from_disk`, y si el texto empezaba con la marca de orden de bytes.
pub fn from_disk_keeping_bom(raw: &str) -> (String, Eol, bool) {
    let bom = raw.starts_with('\u{feff}');
    let (text, eol) = from_disk(raw);
    (text, eol, bom)
}

/// El texto de una pestaña como se escribe en el disco: con el fin de línea de su archivo.
pub fn to_disk(text: &str, eol: Eol) -> String {
    match eol {
        Eol::Lf => text.to_string(),
        // Pasando antes por `lf`, un `\r\n` que se hubiera colado no se duplica.
        Eol::CrLf => lf(text).replace('\n', "\r\n"),
        Eol::Cr => lf(text).replace('\n', "\r"),
    }
}

/// El texto de una pestaña como se escribe en el disco, con lo que no cambió tal como estaba:
/// `raw` es lo que se leyó del disco (sin la marca de orden de bytes), `saved` su texto con `\n`
/// (lo que la pestaña tenía como guardado) y `text` lo editado. Lo que no se tocó conserva sus
/// fines de línea aunque estén mezclados; lo escrito lleva `eol`. Si `raw` ya no corresponde a
/// `saved`, todo se escribe con `eol`.
pub fn tab_to_disk(raw: &str, saved: &str, text: &str, eol: Eol) -> String {
    if view_text(raw) == saved { splice(raw, saved, text, eol) } else { to_disk(text, eol) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_files_take_the_preferred_eol() {
        let with = |v: Option<&str>| Prefs { new_file_eol: v.map(str::to_string), ..Prefs::default() };
        assert_eq!(default_eol(&with(Some("lf"))), Eol::Lf);
        assert_eq!(default_eol(&with(Some("crlf"))), Eol::CrLf);
        assert_eq!(default_eol(&with(Some("cr"))), Eol::Cr);
        let platform = if cfg!(windows) { Eol::CrLf } else { Eol::Lf };
        assert_eq!(default_eol(&with(None)), platform);
        assert_eq!(to_disk("a\nb\n", Eol::Cr), "a\rb\r");
        assert_eq!(to_disk("a\r\nb\n", Eol::Cr), "a\rb\r");
    }

    #[test]
    fn a_cr_file_round_trips_without_newlines() {
        let raw = to_disk("a\nb\n", Eol::Cr);
        let (saved, eol) = from_disk(&raw);
        assert_eq!(eol, Eol::Cr);
        assert_eq!(tab_to_disk(&raw, &saved, &saved, eol), raw);
        assert_eq!(tab_to_disk(&raw, &saved, "a\nb\nc\n", eol), "a\rb\rc\r");
        // Buscar → Reemplazar y la vista de código también respetan el `\r`.
        assert_eq!(replacement(&raw, view_len(&raw), "x\ny\n").as_deref(), Some("x\ry\r"));
        assert_eq!(from_view(&raw, "a\nX\n", Eol::Lf).as_deref(), Some("a\rX\r"));
        assert_eq!(view_line_col(&raw, 2), (1, 0));
    }

    #[test]
    fn a_tab_leaves_the_untouched_lines_byte_for_byte() {
        // Fines mezclados y un «\r» suelto: solo cambia la línea editada.
        let raw = "a\r\nb\nc\rd\r\ne\r\n";
        let (saved, eol) = from_disk(raw);
        assert_eq!(tab_to_disk(raw, &saved, &saved, eol), raw, "sin editar, idéntico");
        let got = tab_to_disk(raw, &saved, "a\nb\nc\nD\ne\n", eol);
        assert_eq!(got, "a\r\nb\nc\rD\r\ne\r\n");
        // Una línea nueva lleva el fin de línea de la pestaña.
        assert_eq!(tab_to_disk(raw, &saved, "a\nb\nc\nd\nX\ne\n", eol), "a\r\nb\nc\rd\r\nX\r\ne\r\n");
        // Sin archivo en disco: todo con el fin de línea por defecto.
        assert_eq!(tab_to_disk("", "", "a\nb\n", Eol::CrLf), "a\r\nb\r\n");
        assert_eq!(tab_to_disk("", "", "a\nb\n", Eol::Lf), "a\nb\n");
        // Un `raw` que ya no corresponde a lo guardado se ignora.
        assert_eq!(tab_to_disk("x\r\ny", "otro", "a\nb", Eol::CrLf), "a\r\nb");
    }

    #[test]
    fn a_tab_keeps_the_line_endings_of_its_file() {
        // La vista de código trabaja con «\n»: el fin de línea del archivo se recuerda al
        // leerlo y se repone al guardarlo.
        let raw = "// a\r\nlet b;\r\n";
        let (text, eol) = from_disk(raw);
        assert_eq!((text.as_str(), eol), ("// a\nlet b;\n", Eol::CrLf));
        assert_eq!(to_disk(&text, eol), raw, "abrir y guardar no cambia el archivo");
        assert_eq!(to_disk("// a\nlet c;\n// fin\n", Eol::CrLf), "// a\r\nlet c;\r\n// fin\r\n");
        // Con «\n», o sin saltos, todo sigue como estaba.
        for raw in ["a\nb\n", "una sola línea", "", "\n"] {
            let (text, eol) = from_disk(raw);
            assert_eq!((text.as_str(), eol), (raw, Eol::Lf), "{raw:?}");
            assert_eq!(to_disk(&text, eol), raw, "{raw:?}");
        }
        // La marca de orden de bytes se quita al abrir.
        assert_eq!(from_disk("\u{feff}a\r\nb"), ("a\nb".to_string(), Eol::CrLf));
        // Mezclados: manda el de la mayoría de las líneas. Un «\r» suelto cuenta como salto,
        // igual que en el cuadro de texto de la vista de código.
        assert_eq!(from_disk("a\r\nb\r\nc\n"), ("a\nb\nc\n".to_string(), Eol::CrLf));
        assert_eq!(from_disk("a\nb\nc\r\n"), ("a\nb\nc\n".to_string(), Eol::Lf));
        assert_eq!(from_disk("a\rb"), ("a\nb".to_string(), Eol::Cr));
        // Los que ya eran de mayoría CRLF o LF no cambian, aunque lleven algún `\r` suelto.
        assert_eq!(eol_of("a\r\nb\r\nc\rd"), Eol::CrLf);
        assert_eq!(eol_of("a\nb\nc\rd"), Eol::Lf);
        assert_eq!(eol_of("a\rb\rc\nd"), Eol::Cr);
        assert_eq!(eol_or("a\rb", Eol::Lf), Eol::Cr);
        // Lo que entra en una pestaña desde fuera de la vista de código (un reemplazo en el
        // sitio, una página rehecha desde su plantilla) se deja también con «\n»…
        assert_eq!(lf("a\r\nb\rc\n"), "a\nb\nc\n");
        // …y un «\r\n» que se hubiera colado no se duplica al guardar.
        assert_eq!(to_disk("a\r\nb\n", Eol::CrLf), "a\r\nb\r\n");
    }

    #[test]
    fn from_disk_keeping_bom_says_whether_there_was_one() {
        assert_eq!(from_disk_keeping_bom("\u{feff}a\r\nb"), ("a\nb".to_string(), Eol::CrLf, true));
        assert_eq!(from_disk_keeping_bom("a\r\nb"), ("a\nb".to_string(), Eol::CrLf, false));
        assert_eq!(from_disk_keeping_bom(""), (String::new(), Eol::Lf, false));
        // `from_disk` sigue siendo lo mismo sin el dato.
        assert_eq!(from_disk("\u{feff}a\r\nb"), ("a\nb".to_string(), Eol::CrLf));
    }

    #[test]
    fn the_view_text_has_only_newlines() {
        assert_eq!(view_text("a\r\nb\rc\nd"), "a\nb\nc\nd");
        // Sin ningún «\r» no hay nada que convertir: no se copia.
        assert!(matches!(view_text("a\nb"), Cow::Borrowed("a\nb")));
        assert!(matches!(view_text(""), Cow::Borrowed("")));
    }

    #[test]
    fn the_majority_decides_the_line_ending() {
        assert_eq!(eol_of("a\r\nb\r\nc\n"), Eol::CrLf);
        assert_eq!(eol_of("a\r\nb\nc\n"), Eol::Lf);
        assert_eq!(eol_of("a\r\nb\n"), Eol::Lf); // empate: no se añade ningún «\r»
        assert_eq!(eol_of(""), Eol::Lf);
        assert_eq!(eol_of("una sola línea"), Eol::Lf);
    }

    #[test]
    fn what_the_view_shows_is_not_a_change() {
        assert_eq!(from_view("a\r\nb\r\n", "a\nb\n", Eol::Lf), None);
        assert_eq!(from_view("a\nb\n", "a\nb\n", Eol::Lf), None);
        // Tampoco con fines de línea mezclados, ni con un «\r» suelto.
        assert_eq!(from_view("a\r\nb\nc\rd", "a\nb\nc\nd", Eol::Lf), None);
    }

    #[test]
    fn an_edit_takes_the_line_ending_of_the_document() {
        assert_eq!(from_view("a\r\nb\r\n", "a\nX\nb\n", Eol::Lf).as_deref(), Some("a\r\nX\r\nb\r\n"));
        assert_eq!(from_view("a\nb\n", "a\nX\n", Eol::Lf).as_deref(), Some("a\nX\n"));
        // Mezclados: lo que no se tocó conserva su fin de línea; lo escrito lleva el de la mayoría.
        assert_eq!(from_view("a\r\nb\r\nc\n", "a\nb\nc\nd\n", Eol::Lf).as_deref(), Some("a\r\nb\r\nc\nd\r\n"));
        assert_eq!(from_view("a\r\nb\nc\n", "a\nb\nc\nd\n", Eol::Lf).as_deref(), Some("a\r\nb\nc\nd\n"));
        // Un documento vacío (o de una línea) no tiene fin de línea que imponer: va el último
        // que tuvo.
        assert_eq!(from_view("", "a\nb\n", Eol::Lf).as_deref(), Some("a\nb\n"));
    }

    #[test]
    fn an_edit_leaves_the_untouched_lines_byte_for_byte() {
        // Un archivo con fines mezclados, editado en una línea del medio: solo cambia esa.
        let raw = "<%@ Page %>\r\n<p>uno</p>\n<p>dos</p>\r\n<p>tres</p>\n";
        let got = from_view(raw, "<%@ Page %>\n<p>uno</p>\n<p>DOS</p>\n<p>tres</p>\n", Eol::Lf).unwrap();
        assert_eq!(got, "<%@ Page %>\r\n<p>uno</p>\n<p>DOS</p>\r\n<p>tres</p>\n");
        // Un salto nuevo lleva el fin de línea del documento (aquí, empate: «\n»).
        let got = from_view(raw, "<%@ Page %>\n<p>uno</p>\n\n<p>dos</p>\n<p>tres</p>\n", Eol::Lf).unwrap();
        assert_eq!(got, "<%@ Page %>\r\n<p>uno</p>\n\n<p>dos</p>\r\n<p>tres</p>\n");
        // Borrar un salto «\r\n» lo quita entero, sin dejar un «\r» suelto.
        assert_eq!(from_view("a\r\nb\nc", "ab\nc", Eol::Lf).as_deref(), Some("ab\nc"));
        // Letras anchas antes y después del cambio.
        assert_eq!(from_view("😀\r\nñ\nx", "😀\nñ!\nx", Eol::Lf).as_deref(), Some("😀\r\nñ!\nx"));
        // Un «\r» suelto que no se tocó sigue ahí.
        assert_eq!(from_view("a\rb\r\nc", "a\nb\nC", Eol::Lf).as_deref(), Some("a\rb\r\nC"));
        // Repetidos: el principio y el final comunes no se pisan.
        assert_eq!(from_view("aa\r\n", "aaa\n", Eol::Lf).as_deref(), Some("aaa\r\n"));
    }

    #[test]
    fn the_view_always_gets_back_what_was_typed() {
        let raws = ["", "a", "a\r\nb\nc\rd", "\r\n\r\n", "\n\r\n\r", "😀\r\nñ\nx\r\n", "aa\r\naa\naa"];
        let views = ["", "a", "\n", "x\ny", "aa\naa\naa", "😀\nñ\nx\n", "a\n\nb", "\n\n\n", "ñ"];
        for raw in raws {
            for edited in views {
                if let Some(got) = from_view(raw, edited, Eol::CrLf) {
                    assert_eq!(view_text(&got), edited, "{raw:?} → {edited:?}");
                    assert!(!got.contains("\r\r"), "{raw:?} → {edited:?}: {got:?}");
                }
            }
        }
    }

    #[test]
    fn a_replacement_leaves_the_untouched_lines_too() {
        assert_eq!(replacement("a\r\nb\nc", 5, "a\nB\nc").as_deref(), Some("a\r\nB\nc"));
    }

    #[test]
    fn eol_or_keeps_the_last_ending_while_there_is_none() {
        assert_eq!(eol_or("", Eol::CrLf), Eol::CrLf);
        assert_eq!(eol_or("<p>x</p>", Eol::CrLf), Eol::CrLf);
        assert_eq!(eol_or("", Eol::Lf), Eol::Lf);
    }

    #[test]
    fn eol_or_takes_the_text_s_own_ending_when_it_has_one() {
        assert_eq!(eol_or("a\nb", Eol::CrLf), Eol::Lf);
        assert_eq!(eol_or("a\r\nb", Eol::Lf), Eol::CrLf);
    }

    #[test]
    fn from_view_of_an_emptied_document_keeps_the_last_ending() {
        // Vaciada en el código (el documento quedó en «») y pegado después: el fin de línea de antes.
        assert_eq!(from_view("", "a\nb\n", Eol::CrLf).as_deref(), Some("a\r\nb\r\n"));
        assert_eq!(from_view("<p>x</p>", "a\nb\n", Eol::CrLf).as_deref(), Some("a\r\nb\r\n"));
    }

    /// Línea y columna de un byte de `text` como se calculaban cuando el documento iba tal cual
    /// a la vista de código: la referencia para un texto sin `\r`.
    fn line_col_utf16(text: &str, byte: usize) -> (usize, usize) {
        let before = &text[..byte];
        let line = before.matches('\n').count();
        let start = before.rfind('\n').map_or(0, |i| i + 1);
        (line, before[start..].encode_utf16().count())
    }

    /// Byte de `text` de una posición en unidades UTF-16, como se calculaba entonces.
    fn utf16_to_byte(text: &str, offset: usize) -> usize {
        let mut units = 0;
        for (i, c) in text.char_indices() {
            if units >= offset {
                return i;
            }
            units += c.len_utf16();
        }
        text.len()
    }

    #[test]
    fn utf16_positions_round_trip_with_multibyte_text() {
        let t = "ñ<a>\n😀<b>";
        let b = t.find("<b>").unwrap();
        assert_eq!(view_line_col(t, b), (1, 2)); // 😀 ocupa 2 unidades UTF-16
        assert_eq!(view_line_col(t, t.find("<a>").unwrap()), (0, 1));
        assert_eq!(view_offset_to_byte(t, 1), "ñ".len());
        assert_eq!(view_offset_to_byte(t, 5 + 2), b); // «ñ<a>\n» son 5 unidades, más 😀
        assert_eq!(view_offset_to_byte(t, 999), t.len());
    }

    #[test]
    fn a_page_without_cr_is_untouched() {
        let page = "<p>á</p>\n<p>😀</p>\n";
        assert!(matches!(view_text(page), Cow::Borrowed(_)));
        assert_eq!(view_len(page), page.encode_utf16().count());
        for offset in 0..=page.encode_utf16().count() + 2 {
            assert_eq!(view_offset_to_byte(page, offset), utf16_to_byte(page, offset), "{offset}");
        }
        for (byte, _) in page.char_indices().chain([(page.len(), ' ')]) {
            assert_eq!(view_line_col(page, byte), line_col_utf16(page, byte), "{byte}");
        }
        assert_eq!(from_view(page, "<p>a</p>\n", Eol::Lf).as_deref(), Some("<p>a</p>\n"));
    }

    #[test]
    fn a_replacement_is_measured_on_the_view_text() {
        assert_eq!(replacement("a\r\nb", 3, "a\nc").as_deref(), Some("a\r\nc"));
        // La longitud con los «\r» no es la que vio el menú: el texto cambió desde la búsqueda.
        assert_eq!(replacement("a\r\nb", 4, "a\nc"), None);
        assert_eq!(replacement("a\nb", 3, "a\nc").as_deref(), Some("a\nc"));
        assert_eq!(replacement("a\nb", 2, "a\nc"), None);
    }

    #[test]
    fn positions_cross_line_endings_and_wide_letters() {
        // Del cursor de la vista al byte del documento: el «\r» de un «\r\n» no está en la vista.
        for (offset, byte) in [(0, 0), (1, 1), (2, 3), (3, 4), (9, 4)] {
            assert_eq!(view_offset_to_byte("a\r\nb", offset), byte, "{offset}");
        }
        assert_eq!(view_offset_to_byte("😀\r\nb", 3), 6); // 😀 ocupa 2 unidades UTF-16 y 4 bytes
        assert_eq!(view_offset_to_byte("a\rb", 2), 2); // un «\r» suelto es un salto de línea más
        assert_eq!(view_offset_to_byte("", 5), 0);
        // Del byte del documento a la línea y la columna de la vista.
        assert_eq!(view_line_col("á\r\nbc", 5), (1, 1));
        assert_eq!(view_line_col("a\rbc", 3), (1, 1));
        assert_eq!(view_line_col("á😀x", 6), (0, 3));
        assert_eq!(view_line_col("a\r\n\r\nb", 5), (2, 0));
        assert_eq!(view_line_col("ab\r\nc", 3), (0, 2)); // entre el «\r» y el «\n»: fin de la línea
        // Lo que mide en la vista un trozo del documento.
        assert_eq!(view_len("<p\r\n  class=\"x\">"), 15);
        assert_eq!(view_len("a\rb😀"), 5);
    }
}
