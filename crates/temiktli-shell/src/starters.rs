//! Maquetas de «Archivo → Nuevo»: documentos de partida. Su contenido va siempre en inglés (no
//! se traduce, tampoco su `lang`); lo que se traduce es su nombre en el menú.

/// Clave de cada maqueta y la del texto con su nombre, en el orden en que se ofrecen.
pub const STARTERS: [(&str, &str); 4] = [
    ("blank", "menu.file.new_blank"),
    ("basic", "menu.file.new_basic"),
    ("sidebar", "menu.file.new_sidebar"),
    ("landing", "menu.file.new_landing"),
];

/// El HTML de la maqueta `kind`. `None` para una clave desconocida y para `"blank"`: la página
/// en blanco la pone el editor (`blank_html`), también con `lang="en"`.
pub fn starter_html(kind: &str) -> Option<String> {
    let (style, body) = match kind {
        "basic" => (BASIC_CSS, BASIC_BODY),
        "sidebar" => (SIDEBAR_CSS, SIDEBAR_BODY),
        "landing" => (LANDING_CSS, LANDING_BODY),
        _ => return None,
    };
    Some(format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>Untitled</title>\n<style>\n{style}</style>\n</head>\n<body>\n{body}</body>\n</html>\n"
    ))
}

const BASIC_CSS: &str = "body { margin: 0; font-family: system-ui, sans-serif; line-height: 1.5; color: #222; }
header, footer { padding: 1rem 2rem; background: #f2f2f2; }
main { max-width: 48rem; margin: 0 auto; padding: 2rem; }
";

const BASIC_BODY: &str = "<header>
  <h1>Site title</h1>
</header>
<main>
  <h2>Welcome</h2>
  <p>Write your content here.</p>
</main>
<footer>
  <p>Footer text</p>
</footer>
";

const SIDEBAR_CSS: &str = "body { margin: 0; font-family: system-ui, sans-serif; line-height: 1.5; color: #222; }
.container { display: flex; min-height: 100vh; }
aside { flex: 0 0 14rem; padding: 1.5rem; background: #f2f2f2; }
main { flex: 1; padding: 1.5rem 2rem; }
";

const SIDEBAR_BODY: &str = "<div class=\"container\">
  <aside>
    <h3>Menu</h3>
    <ul>
      <li>Home</li>
      <li>About</li>
      <li>Contact</li>
    </ul>
  </aside>
  <main>
    <h1>Page title</h1>
    <p>Write your content here.</p>
  </main>
</div>
";

const LANDING_CSS: &str = "body { margin: 0; font-family: system-ui, sans-serif; line-height: 1.5; color: #222; }
.hero { padding: 5rem 2rem; text-align: center; background: #1f3a5f; color: #fff; }
.hero h1 { margin: 0 0 0.5rem; font-size: 2.5rem; }
.features { display: flex; flex-wrap: wrap; gap: 2rem; max-width: 60rem; margin: 0 auto; padding: 3rem 2rem; }
.features section { flex: 1 1 14rem; }
footer { padding: 1.5rem 2rem; text-align: center; background: #f2f2f2; }
";

const LANDING_BODY: &str = "<header class=\"hero\">
  <h1>Your product</h1>
  <p>One sentence that says what it does and for whom.</p>
</header>
<main class=\"features\">
  <section>
    <h2>First benefit</h2>
    <p>Explain the first reason to choose it.</p>
  </section>
  <section>
    <h2>Second benefit</h2>
    <p>Explain the second reason to choose it.</p>
  </section>
  <section>
    <h2>Third benefit</h2>
    <p>Explain the third reason to choose it.</p>
  </section>
</main>
<footer>
  <p>Contact details and legal notes</p>
</footer>
";

#[cfg(test)]
mod tests {
    use super::*;
    use temiktli_core::{Document, ReviewCounts, SaveMode};

    /// Las maquetas con HTML propio (todas menos la página en blanco).
    fn pages() -> Vec<(&'static str, String)> {
        STARTERS.iter().filter(|(kind, _)| *kind != "blank").map(|(kind, _)| (*kind, starter_html(kind).unwrap())).collect()
    }

    #[test]
    fn the_menu_offers_four_starters_and_the_blank_page_comes_first() {
        let kinds: Vec<_> = STARTERS.iter().map(|(kind, _)| *kind).collect();
        assert_eq!(kinds, ["blank", "basic", "sidebar", "landing"]);
        // La página en blanco no tiene HTML aquí: la pone el editor, con el `lang` del idioma activo.
        assert_eq!(starter_html("blank"), None);
        assert_eq!(pages().len(), 3);
    }

    #[test]
    fn every_starter_parses_and_has_a_title() {
        for (kind, html) in pages() {
            let doc = Document::parse(&html);
            assert!(doc.find_tag("title").is_some(), "{kind}: sin <title>");
            assert!(doc.find_tag("body").is_some(), "{kind}: sin <body>");
            assert!(html.contains("<title>Untitled</title>"), "{kind}");
            assert!(html.contains("<meta charset=\"utf-8\">") && html.contains("<meta name=\"viewport\""), "{kind}");
        }
    }

    #[test]
    fn starters_are_english_and_self_contained() {
        for (kind, html) in pages() {
            assert!(html.starts_with("<!DOCTYPE html>\n<html lang=\"en\">\n"), "{kind}");
            // Nada que cargar de fuera: ni hojas ni scripts de una CDN.
            assert!(!html.contains("http") && !html.contains("<link") && !html.contains("<script"), "{kind}");
            assert!(html.is_ascii(), "{kind}: texto de ejemplo con caracteres no ASCII");
        }
    }

    #[test]
    fn each_starter_has_the_structure_its_name_promises() {
        let count = |html: &str, tag: &str| html.matches(&format!("<{tag}")).count();
        let basic = starter_html("basic").unwrap();
        assert!(basic.contains("<header>") && basic.contains("<main>") && basic.contains("<footer>"));
        assert_eq!((count(&basic, "h1"), count(&basic, "h2")), (1, 1));
        let sidebar = starter_html("sidebar").unwrap();
        assert!(sidebar.contains("<div class=\"container\">") && sidebar.contains("<aside>") && sidebar.contains("<main>"));
        assert!(sidebar.contains("display: flex"));
        let landing = starter_html("landing").unwrap();
        assert_eq!((count(&landing, "h1"), count(&landing, "section"), count(&landing, "footer")), (1, 3, 1));
    }

    #[test]
    fn a_starter_is_saved_exactly_as_written() {
        // Guardar una maqueta recién creada no la reformatea.
        for (kind, html) in pages() {
            let saved = Document::parse(&html).to_saved_html();
            assert!(matches!(saved.mode, SaveMode::Preserved), "{kind} se reformatea");
            assert_eq!(saved.html, html, "{kind}");
        }
    }

    #[test]
    fn starters_pass_the_review() {
        // Una maqueta da buen ejemplo: sin errores ni advertencias de HTML o accesibilidad.
        for (kind, html) in pages() {
            let issues = Document::parse(&html).lint();
            let counts = ReviewCounts::of(&issues);
            assert_eq!((counts.errors, counts.warnings), (0, 0), "{kind}: {issues:#?}");
            let review = Document::parse(&html).review(None);
            assert_eq!(review.tags, temiktli_core::TagCheck::Done, "{kind}");
            assert!(review.issues.iter().all(|i| !i.rule.ends_with("-tag")), "{kind}: {:#?}", review.issues);
        }
    }

    #[test]
    fn unknown_layout_is_none() {
        assert_eq!(starter_html("desconocida"), None);
        assert_eq!(starter_html(""), None);
        assert_eq!(starter_html("Basic"), None);
    }
}
