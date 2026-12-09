//! Marcas de las piezas insertables: dónde queda el cursor tras insertar (`|`) y dónde va
//! la fecha de hoy (`{date}`).

/// Quita el primer `|` de `text` y devuelve el texto sin él y la posición donde estaba, en
/// unidades UTF-16 (las que usan las vistas web) del texto ya sin la marca. `None` si no hay.
pub fn split_caret(text: &str) -> (String, Option<usize>) {
    match text.find('|') {
        Some(at) => {
            let caret = text[..at].encode_utf16().count();
            (format!("{}{}", &text[..at], &text[at + 1..]), Some(caret))
        }
        None => (text.to_string(), None),
    }
}

/// `text` con cada `{date}` sustituido por `date`.
pub fn fill_date(text: &str, date: &str) -> String {
    text.replace("{date}", date)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_caret_returns_the_position_in_utf16_units() {
        assert_eq!(split_caret("<p>|</p>"), ("<p></p>".to_string(), Some(3)));
        assert_eq!(split_caret("ñ|x"), ("ñx".to_string(), Some(1)));
        // Un carácter fuera del plano básico ocupa dos unidades.
        assert_eq!(split_caret("😀|x"), ("😀x".to_string(), Some(2)));
    }

    #[test]
    fn split_caret_only_removes_the_first_marker() {
        assert_eq!(split_caret("a|b|c"), ("ab|c".to_string(), Some(1)));
    }

    #[test]
    fn split_caret_without_marker_leaves_the_text() {
        assert_eq!(split_caret("sin"), ("sin".to_string(), None));
    }

    #[test]
    fn fill_date_replaces_every_marker() {
        assert_eq!(fill_date("© {date} y {date}", "09/12/2026"), "© 09/12/2026 y 09/12/2026");
        assert_eq!(fill_date("sin fecha", "09/12/2026"), "sin fecha");
    }
}
