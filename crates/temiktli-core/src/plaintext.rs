//! Texto de otro programa convertido en párrafos de HTML.

/// Los párrafos (`<p>`) de `text`, uno por línea, y cuántos elementos tienen en total. Una línea en blanco
/// separa párrafos y un salto suelto es un `<br>`; si no hay ninguna línea en blanco, cada línea es un
/// párrafo. Solo con blancos no hay nada: `("", 0)`.
pub fn paragraphs(text: &str) -> (String, usize) {
    let text = text.replace("\r\n", "\n").replace(['\r', '\u{2028}', '\u{2029}'], "\n");
    let lines: Vec<&str> = text.trim().split('\n').map(str::trim).collect();
    let blocks: Vec<Vec<&str>> = if lines.iter().any(|l| l.is_empty()) {
        lines.split(|l| l.is_empty()).filter(|b| !b.is_empty()).map(<[&str]>::to_vec).collect()
    } else {
        lines.iter().map(|l| vec![*l]).collect()
    };
    let escape = |l: &&str| {
        let l: String = l.chars().filter(|c| !c.is_control() || *c == '\t').collect();
        l.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
    };
    let blocks: Vec<Vec<String>> = blocks.iter().filter(|b| b.iter().any(|l| !l.is_empty())).map(|b| b.iter().map(escape).collect()).collect();
    let elements = blocks.iter().map(Vec::len).sum();
    let html: Vec<String> = blocks.iter().map(|b| format!("<p>{}</p>", b.join("<br>"))).collect();
    (html.join("\n"), elements)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_line_separates_paragraphs() {
        assert_eq!(paragraphs("a\r\nb\r\n\r\nc"), ("<p>a<br>b</p>\n<p>c</p>".into(), 3));
        assert_eq!(paragraphs("a\n \t\n\n\nb"), ("<p>a</p>\n<p>b</p>".into(), 2));
    }

    #[test]
    fn without_blank_lines_each_line_is_a_paragraph() {
        assert_eq!(paragraphs("a\nb"), ("<p>a</p>\n<p>b</p>".into(), 2));
        assert_eq!(paragraphs("\n\n  a  \n b \n\n"), ("<p>a</p>\n<p>b</p>".into(), 2), "los extremos no cuentan");
    }

    #[test]
    fn the_text_is_never_markup() {
        assert_eq!(paragraphs("1 < 2 & <b>x</b>"), ("<p>1 &lt; 2 &amp; &lt;b&gt;x&lt;/b&gt;</p>".into(), 1));
        assert_eq!(paragraphs("a\0b"), ("<p>ab</p>".into(), 1));
    }

    #[test]
    fn only_blanks_give_nothing() {
        assert_eq!(paragraphs(" \r\n\t\n"), (String::new(), 0));
        assert_eq!(paragraphs(""), (String::new(), 0));
    }
}
