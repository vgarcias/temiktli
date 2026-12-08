//! Tablas en texto delimitado (CSV y TSV): leer un archivo para insertarlo como `<table>` y
//! escribir las filas de una tabla para exportarlas. Formato habitual (RFC 4180): campos entre
//! comillas con el separador, saltos de línea o `""` dentro.

/// Tamaño máximo de un archivo que se inserta como tabla.
pub const MAX_CSV_BYTES: u64 = 1_048_576;

/// El texto del archivo, sin la marca de orden de bytes. `None` si no es UTF-8.
pub fn decode_csv(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok()?;
    Some(text.strip_prefix('\u{feff}').unwrap_or(text).to_string())
}

/// El separador del archivo: el tabulador si es un `.tsv` o su primera línea lleva tabuladores;
/// si no, `;` si esa línea tiene (fuera de comillas) más `;` que `,`; si no, `,`.
pub fn detect_separator(text: &str, tsv_name: bool) -> char {
    if tsv_name {
        return '\t';
    }
    let (mut tabs, mut semis, mut commas, mut quoted) = (0, 0, 0, false);
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            '\r' | '\n' if !quoted => break,
            '\t' if !quoted => tabs += 1,
            ';' if !quoted => semis += 1,
            ',' if !quoted => commas += 1,
            _ => {}
        }
    }
    if tabs > 0 {
        '\t'
    } else if semis > commas {
        ';'
    } else {
        ','
    }
}

/// Las filas del texto, cada una con sus campos. Las líneas vacías del final no cuentan.
pub fn parse_delimited(text: &str, sep: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => quoted = true,
            c if c == sep => row.push(std::mem::take(&mut field)),
            // `\r\n`: la línea la termina el `\n`.
            '\r' if chars.peek() == Some(&'\n') => {}
            '\r' | '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            c => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    while rows.last().is_some_and(|r| r.len() == 1 && r[0].is_empty()) {
        rows.pop();
    }
    rows
}

/// Una `<table>` con las filas: la primera, de cabecera. `None` si no hay filas.
pub fn table_html(rows: &[Vec<String>]) -> Option<String> {
    let (head, body) = rows.split_first()?;
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let row = |cells: &[String], tag: &str| {
        let mut out = String::from("<tr>");
        for i in 0..width {
            let text = cells.get(i).map_or("", String::as_str);
            out.push_str(&format!("<{tag}>{}</{tag}>", escape(text)));
        }
        out.push_str("</tr>");
        out
    };
    let mut html = format!("<table><thead>{}</thead>", row(head, "th"));
    if !body.is_empty() {
        html.push_str("<tbody>");
        for r in body {
            html.push_str(&row(r, "td"));
        }
        html.push_str("</tbody>");
    }
    html.push_str("</table>");
    Some(html)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Las filas en CSV: `,` entre campos, `\r\n` tras cada fila, comillas solo donde hacen falta.
pub fn to_csv(rows: &[Vec<String>]) -> String {
    let mut out = String::new();
    for row in rows {
        let fields: Vec<String> = row
            .iter()
            .map(|f| {
                let needs = f.contains([',', '"', '\r', '\n'])
                    || f.starts_with(char::is_whitespace)
                    || f.ends_with(char::is_whitespace);
                if needs { format!("\"{}\"", f.replace('"', "\"\"")) } else { f.clone() }
            })
            .collect();
        out.push_str(&fields.join(","));
        out.push_str("\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(r: &[&[&str]]) -> Vec<Vec<String>> {
        r.iter().map(|row| row.iter().map(|s| s.to_string()).collect()).collect()
    }

    #[test]
    fn decode_csv_drops_the_bom() {
        assert_eq!(decode_csv(b"\xEF\xBB\xBFa,b").as_deref(), Some("a,b"));
        assert_eq!(decode_csv(b"a,b").as_deref(), Some("a,b"));
        assert_eq!(decode_csv(&[0xff, 0xfe]), None);
    }

    #[test]
    fn separator_follows_the_first_line() {
        assert_eq!(detect_separator("a;b;c\n1,5;2", false), ';');
        assert_eq!(detect_separator("a,b\n", false), ',');
        assert_eq!(detect_separator("a\tb", false), '\t');
        assert_eq!(detect_separator("a,b", true), '\t');
        // El `;` entre comillas es texto, no separador.
        assert_eq!(detect_separator("\"x;y\",b", false), ',');
    }

    #[test]
    fn a_spanish_spreadsheet_export_keeps_its_cells() {
        let text = decode_csv("\u{feff}Nombre;Nota\r\n\"Pérez; Ana\";\"línea1\r\nlínea2\"\r\n\r\n".as_bytes()).unwrap();
        let sep = detect_separator(&text, false);
        assert_eq!(parse_delimited(&text, sep), rows(&[&["Nombre", "Nota"], &["Pérez; Ana", "línea1\r\nlínea2"]]));
    }

    #[test]
    fn doubled_quotes_are_one_quote() {
        assert_eq!(parse_delimited("\"di \"\"hola\"\"\",2", ','), rows(&[&["di \"hola\"", "2"]]));
        assert_eq!(parse_delimited("a,,\"\"\nb", ','), rows(&[&["a", "", ""], &["b"]]));
    }

    #[test]
    fn table_html_has_a_header_and_pads_short_rows() {
        let html = table_html(&rows(&[&["A", "B"], &["1"]])).unwrap();
        assert!(html.contains("<thead><tr><th>A</th><th>B</th></tr></thead>"), "{html}");
        assert!(html.contains("<tbody><tr><td>1</td><td></td></tr></tbody>"), "{html}");
        let html = table_html(&rows(&[&["<b>&"]])).unwrap();
        assert!(html.contains("&lt;b&gt;&amp;"), "{html}");
        assert_eq!(table_html(&[]), None);
    }

    #[test]
    fn to_csv_quotes_only_what_needs_it() {
        assert_eq!(
            to_csv(&rows(&[&["a", "b,c"], &["di \"x\"", " y"]])),
            "a,\"b,c\"\r\n\"di \"\"x\"\"\",\" y\"\r\n"
        );
        assert_eq!(to_csv(&rows(&[&["línea1\nlínea2"]])), "\"línea1\nlínea2\"\r\n");
    }
}
