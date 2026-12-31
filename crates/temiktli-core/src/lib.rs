//! Núcleo de Temiktli: documento HTML5 editable con `NodeId` estables, comandos con
//! deshacer/rehacer y el protocolo de mensajes con los webviews.

pub mod apply;
pub mod assets;
mod clean;
mod command;
mod css;
pub mod csv;
mod dom;
mod emmet;
pub mod i18n;
pub mod library;
mod lint;
pub mod markers;
pub mod plaintext;
pub mod richedit;
pub mod richpaste;
pub mod prefs;
mod pretty;
mod protocol;
mod fast;
mod fmtcss;
mod fmtjson;
mod reformat;
pub mod server;
pub mod shortcuts;
mod source;
mod spanparse;
mod tagcheck;
mod tags;
pub mod diff;
pub mod table;
pub mod tagsearch;
pub mod template;

pub use clean::{CleanReport, clean_fragment};
pub use command::{Command, DeleteNode, History, InsertElement, MoveNode, ReplaceDocument, SetAttr, SetText, StepName};
pub use css::{CssRule, CssStyle, DeclView, PageStyle, RuleView, Sheet, add_rule, page_style, with_page_style, parse_rules, remove_rule, rule_views_for, set_decl, set_selector};
pub use dom::{Document, ID_ATTR, MAX_INNER_HTML, MAX_PAGE_DEPTH, is_void, valid_attr_name};
pub use emmet::{Expansion, expand_abbreviation};
pub use i18n::{t, tn, tnr, tr};
pub use tags::{CATEGORIES as TAG_CATEGORIES, Category as TagCategory, is_insertable, menu_json as tag_menu_json};
pub use lint::{Category, Fix, FixAction, Issue, Review, ReviewCounts, Severity, TagCheck, sort_issues};
pub use fmtcss::{CssFlavor, FormatError, FormatProblem, indent_css, minify_css};
pub use fmtjson::{indent_json, minify_json};
pub use reformat::{Reformatted, SkipWhy, SkippedStyle, indent_html, minify_html};
pub use server::Dialect;
pub use protocol::{ContrastItem, FileEntry, FromWebview, NodeId, OpenCss, OutlineEdit, OutlineItem, OutlineSent, PanelState, StyleSource, Patch, SelectionInfo, SiteEdit};
pub use source::{SaveMode, SavedHtml, SourceIndex, fragment_elements, keeps_every_tag, source_reads};

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r##"<!DOCTYPE html><html><body><div class="hero big"><h1>Hola</h1><p>Texto <a href="#">enlace</a></p></div></body></html>"##;

    fn id_of_tag(doc: &Document, tag: &str) -> NodeId {
        (1..100).find(|&i| doc.tag(i).as_deref() == Some(tag)).unwrap()
    }

    #[test]
    fn assigns_ids_and_paths() {
        let d = Document::parse(SAMPLE);
        let h1 = id_of_tag(&d, "h1");
        assert_eq!(d.path(h1).unwrap(), "html > body > div.hero > h1");
    }

    #[test]
    fn maps_elements_to_source_positions_and_back() {
        let d = Document::parse(SAMPLE);
        let html = d.to_saved_html().html;
        let (h1, a, div) = (id_of_tag(&d, "h1"), id_of_tag(&d, "a"), id_of_tag(&d, "div"));
        let r = d.tag_range(&html, h1).unwrap();
        assert_eq!(&html[r.clone()], "<h1>");
        assert_eq!(&html[d.tag_range(&html, div).unwrap()], r#"<div class="hero big">"#);
        // Dentro del texto de h1: h1. Dentro de «enlace»: a. Entre elementos: el contenedor.
        assert_eq!(d.element_at(&html, r.end + 1), Some(h1));
        assert_eq!(d.element_at(&html, html.find("enlace").unwrap() + 2), Some(a));
        assert_eq!(d.element_at(&html, html.find("Texto").unwrap()), Some(id_of_tag(&d, "p")));
        assert_eq!(d.element_at(&html, html.find("<div").unwrap() + 1), Some(div));
        // Fuera de cualquier elemento con etiqueta propia (el doctype).
        assert_eq!(d.element_at(&html, 2), None);
        // Un texto que no es el del documento no se interpreta.
        assert_eq!(d.element_at("<p>otro</p>", 1), None);
    }

    const MIXED: &str = "<!DOCTYPE html><html><body>\n  <h2 class=\"t\">A day at <em>Riviera</em> Maya</h2>\n  <p>Fuera</p>\n</body></html>";

    #[test]
    fn selection_offers_inner_html_only_when_plain_text_does_not_fit() {
        let d = Document::parse(MIXED);
        let h2 = d.selection_info(id_of_tag(&d, "h2")).unwrap();
        assert_eq!(h2.text, None);
        assert_eq!(h2.inner_html.as_deref(), Some("A day at <em>Riviera</em> Maya"));
        assert!(!h2.inner_html.as_deref().unwrap().contains(ID_ATTR));
        // Un elemento de solo texto usa el cuadro Texto, no este.
        let p = d.selection_info(id_of_tag(&d, "p")).unwrap();
        assert!(p.text.is_some() && p.inner_html.is_none());
        // El cuerpo es demasiado grande y delicado: se edita en el código.
        let body = d.selection_info(id_of_tag(&d, "body")).unwrap();
        assert!(body.inner_html.is_none());
        // Interior enorme: no se ofrece, pero se avisa.
        let big = format!("<div><b>x</b>{}</div>", "y".repeat(25_000));
        let d = Document::parse(&big);
        let div = d.selection_info(id_of_tag(&d, "div")).unwrap();
        assert!(div.inner_html.is_none() && div.inner_large);
    }

    #[test]
    fn replacing_the_inner_html_changes_only_that_element_and_keeps_the_format() {
        let d = Document::parse(MIXED);
        let h2 = id_of_tag(&d, "h2");
        let html = d.to_saved_html().html;
        let new = d.with_inner_html(&html, h2, "Un día en <strong>Riviera</strong>").unwrap();
        assert_eq!(
            new,
            "<!DOCTYPE html><html><body>\n  <h2 class=\"t\">Un día en <strong>Riviera</strong></h2>\n  <p>Fuera</p>\n</body></html>"
        );
        // Quedarse vacío también vale.
        assert!(d.with_inner_html(&html, h2, "").unwrap().contains("<h2 class=\"t\"></h2>"));
        // Elementos sin interior no se editan.
        let d2 = Document::parse("<p>a<br>b</p>");
        let br = id_of_tag(&d2, "br");
        assert!(d2.with_inner_html(&d2.to_saved_html().html, br, "x").is_err());
    }

    #[test]
    fn copy_takes_the_original_text_and_paste_inserts_it_after_the_target() {
        let html = "<!DOCTYPE html><html><body>\n  <ul>\n    <li class=\"a\">Uno <b>x</b></li>\n    <li>Dos</li>\n  </ul>\n  <p>Fin</p>\n</body></html>";
        let d = Document::parse(html);
        let saved = d.to_saved_html().html;
        let li = id_of_tag(&d, "li");
        let (text, elements) = d.outer_source(&saved, li).unwrap();
        assert_eq!(text, "<li class=\"a\">Uno <b>x</b></li>");
        assert_eq!(elements, 2); // el li y su <b>

        // Pegar tras el <p>: justo detrás de su cierre, sin tocar el resto del formato.
        let p = id_of_tag(&d, "p");
        let new = d.with_pasted(&saved, p, &text, elements).unwrap();
        assert!(new.contains("<p>Fin</p><li class=\"a\">Uno <b>x</b></li>\n</body>"), "{new}");
        // Pegar tras un <li>: se queda como hermano suyo dentro de la lista.
        let new = d.with_pasted(&saved, li, &text, elements).unwrap();
        assert_eq!(Document::parse(&new).element_tree().len(), d.element_tree().len() + 2);
        // Con el cuerpo seleccionado, se pega al final del cuerpo.
        let body = id_of_tag(&d, "body");
        let new = d.with_pasted(&saved, body, "<hr>", 1).unwrap();
        assert!(new.contains("</p>\n<hr></body>"), "{new}");
        // No hay dónde pegar si se selecciona <html> o <head>.
        assert!(d.with_pasted(&saved, id_of_tag(&d, "html"), "<hr>", 1).is_err());
    }

    const TABLE: &str = "<table><tbody><tr><td>x</td></tr></tbody></table>";

    #[test]
    fn with_inserted_goes_inside_the_parent_at_its_position() {
        let html = "<!DOCTYPE html><html><body><div id=\"a\">\n  <p>1</p>\n  <p>2</p>\n</div></body></html>";
        let d = Document::parse(html);
        let saved = d.to_saved_html().html;
        let div = id_of_tag(&d, "div");
        let second = (1..50).filter(|&i| d.tag(i).as_deref() == Some("p")).nth(1).unwrap();
        let (_, index) = d.parent_and_index(second).unwrap();
        let (new, key) = d.with_inserted(&saved, div, index, TABLE, fragment_elements(TABLE, Dialect::Html)).unwrap();
        assert!(new.contains(&format!("<p>1</p>\n  {TABLE}<p>2</p>")), "{new}");
        let after = Document::parse(&new);
        assert_eq!(after.tag(after.node_at_key(&key).unwrap()).as_deref(), Some("table"));
    }

    #[test]
    fn with_inserted_at_the_end_when_index_is_past_the_last_child() {
        let html = "<!DOCTYPE html><html><body><div><p>1</p><p>2</p></div><footer>f</footer></body></html>";
        let d = Document::parse(html);
        let saved = d.to_saved_html().html;
        let div = id_of_tag(&d, "div");
        let (new, key) = d.with_inserted(&saved, div, d.child_count(div), TABLE, fragment_elements(TABLE, Dialect::Html)).unwrap();
        assert!(new.contains(&format!("<p>2</p>{TABLE}</div>")), "{new}");
        let after = Document::parse(&new);
        let table = after.node_at_key(&key).unwrap();
        assert_eq!(after.tag(table).as_deref(), Some("table"));
        assert_eq!(after.closest(table, "div").and_then(|d| after.tag(d)).as_deref(), Some("div"));
    }

    #[test]
    fn rows_of_a_big_table_are_read_in_linear_time() {
        // Un CSV de 1 MB da decenas de miles de filas: leerlas no puede costar celdas × elementos.
        let rows: String = (0..16000).map(|i| format!("<tr><td>{i}</td><td>b</td><td>c</td><td>d</td><td>e</td></tr>")).collect();
        let d = Document::parse(&format!("<!DOCTYPE html><html><body><table>{rows}</table></body></html>"));
        let table = id_of_tag(&d, "table");
        let start = std::time::Instant::now();
        let read = d.table_rows(table);
        let took = start.elapsed();
        assert_eq!(read.len(), 16000);
        assert_eq!(read[15999], ["15999", "b", "c", "d", "e"]);
        assert!(took < std::time::Duration::from_secs(2), "table_rows tardó {took:?}");
    }

    #[test]
    fn externalizing_keeps_the_other_attributes() {
        let html = "<!DOCTYPE html>\r\n<html><head><script type=\"module\" defer>\r\nconst a = \"x\";\r\n</script></head>\r\n<body><p>t</p></body></html>";
        let d = Document::parse(html);
        let saved = d.to_saved_html().html;
        let script = id_of_tag(&d, "script");
        let new = d.with_script_externalized(&saved, script, "js/p.js").unwrap();
        assert_eq!(
            new,
            saved.replace("<script type=\"module\" defer>\r\nconst a = \"x\";\r\n</script>", "<script type=\"module\" defer src=\"js/p.js\"></script>"),
        );
        let after = Document::parse(&new);
        let s = id_of_tag(&after, "script");
        assert_eq!(after.attr(s, "type").as_deref(), Some("module"));
        assert_eq!(after.attr(s, "src").as_deref(), Some("js/p.js"));
    }

    #[test]
    fn externalizing_escapes_the_src() {
        let d = Document::parse("<!DOCTYPE html><html><head><script>x()</script></head><body></body></html>");
        let saved = d.to_saved_html().html;
        let new = d.with_script_externalized(&saved, id_of_tag(&d, "script"), "js/a\"b&c.js").unwrap();
        assert!(new.contains("<script src=\"js/a&quot;b&amp;c.js\"></script>"), "{new}");
    }

    #[test]
    fn externalizing_refuses_a_script_with_src() {
        let d = Document::parse("<!DOCTYPE html><html><head><script src=\"a.js\"></script></head><body><p>x</p></body></html>");
        let saved = d.to_saved_html().html;
        assert!(d.with_script_externalized(&saved, id_of_tag(&d, "script"), "js/b.js").is_err());
        assert!(d.with_script_externalized(&saved, id_of_tag(&d, "p"), "js/b.js").is_err());
    }

    #[test]
    fn with_inserted_rejects_what_the_parser_moves() {
        let d = Document::parse("<!DOCTYPE html><html><body><div><p>1</p></div></body></html>");
        let saved = d.to_saved_html().html;
        let div = id_of_tag(&d, "div");
        assert!(d.with_inserted(&saved, div, 0, "<tr><td>x</td></tr>", 2).is_err());
    }

    #[test]
    fn paste_is_refused_when_the_browser_would_reorganize_it() {
        let html = "<!DOCTYPE html><html><body><div id=\"d\"><p>x</p></div></body></html>";
        let d = Document::parse(html);
        let saved = d.to_saved_html().html;
        let p = id_of_tag(&d, "p");
        // Una celda fuera de una tabla la descarta el parser: el recuento no cuadra.
        assert!(d.with_pasted(&saved, p, "<td>celda</td>", 1).is_err());
        // Cierres sueltos: rechazados antes de pegar.
        assert!(d.with_pasted(&saved, p, "</div><p>otro</p>", 1).is_err());
    }

    const WRAP_PAGE: &str = "<!DOCTYPE html><html><head><title>t</title></head><body><div id=\"d\"><p id=\"x\">Hola  <b>tú</b></p></div></body></html>";

    #[test]
    fn wrapping_an_element_keeps_its_source() {
        let d = Document::parse(WRAP_PAGE);
        let saved = d.to_saved_html().html;
        let x = id_of_tag(&d, "p");
        let new = d.with_wrapped(&saved, x, "<section>\n", "\n</section>").unwrap();
        assert!(new.contains("<section>\n<p id=\"x\">Hola  <b>tú</b></p>\n</section>"), "{new}");
        assert_eq!(Document::parse(&new).to_saved_html().mode, SaveMode::Preserved);
    }

    #[test]
    fn wrapping_with_only_comments_works() {
        let d = Document::parse(WRAP_PAGE);
        let saved = d.to_saved_html().html;
        let x = id_of_tag(&d, "p");
        let new = d
            .with_wrapped(&saved, x, "<!-- TemplateBeginIf cond=\"x\" -->\n", "\n<!-- TemplateEndIf -->")
            .unwrap();
        assert!(
            new.contains("<!-- TemplateBeginIf cond=\"x\" -->\n<p id=\"x\">Hola  <b>tú</b></p>\n<!-- TemplateEndIf -->"),
            "{new}"
        );
        assert_eq!(Document::parse(&new).to_saved_html().mode, SaveMode::Preserved);
    }

    #[test]
    fn wrapping_into_invalid_nesting_is_refused() {
        let d = Document::parse("<!DOCTYPE html><html><head><title>t</title></head><body><div id=\"d\"><b>x</b></div></body></html>");
        let saved = d.to_saved_html().html;
        assert!(d.with_wrapped(&saved, id_of_tag(&d, "div"), "<p>", "</p>").is_err());
    }

    #[test]
    fn wrapping_body_is_refused() {
        let d = Document::parse(WRAP_PAGE);
        let saved = d.to_saved_html().html;
        for tag in ["html", "head", "body"] {
            assert!(d.with_wrapped(&saved, id_of_tag(&d, tag), "<section>", "</section>").is_err(), "{tag}");
        }
    }

    fn unwrap_page(body: &str) -> (Document, String) {
        let d = Document::parse(&format!("<!DOCTYPE html><html><head><title>t</title></head><body>{body}</body></html>"));
        let saved = d.to_saved_html().html;
        (d, saved)
    }

    #[test]
    fn unwrapping_keeps_the_content_source() {
        let (d, saved) = unwrap_page("<p>antes</p><div id=\"x\">Hola  <b>tú</b>\n<i>y</i></div><p>después</p>");
        let new = d.with_unwrapped(&saved, id_of_tag(&d, "div")).unwrap();
        assert!(new.contains("<p>antes</p>Hola  <b>tú</b>\n<i>y</i><p>después</p>"), "{new}");
        assert!(!new.contains("<div"), "{new}");
        assert_eq!(Document::parse(&new).to_saved_html().mode, SaveMode::Preserved);
    }

    #[test]
    fn unwrapping_an_empty_element_removes_it() {
        let (d, saved) = unwrap_page("<p>a<span id=\"x\"></span>b</p>");
        let new = d.with_unwrapped(&saved, id_of_tag(&d, "span")).unwrap();
        assert!(new.contains("<p>ab</p>"), "{new}");
    }

    #[test]
    fn unwrapping_into_invalid_nesting_is_refused() {
        // Un `<ul>` con texto suelto sí se guarda tal cual, así que se usa una tabla: sin su
        // `<tbody>`, la `<tr>` quedaría directa en `<table>` y el parser la reorganizaría.
        let (d, saved) = unwrap_page("<table><tbody id=\"x\"><tr><td>1</td></tr></tbody></table>");
        assert!(d.with_unwrapped(&saved, id_of_tag(&d, "tbody")).is_err());
    }

    #[test]
    fn unwrapping_body_or_void_is_refused() {
        let (d, saved) = unwrap_page("<p>a</p><img id=\"x\" src=\"a.png\">");
        for tag in ["html", "head", "body", "img"] {
            assert!(d.with_unwrapped(&saved, id_of_tag(&d, tag)).is_err(), "{tag}");
        }
    }

    const NEST_PAGE: &str = "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>t</title></head><body>\
        <ul><li>uno</li></ul><dl><dt>t</dt><dd>d</dd></dl><select><option>a</option></select>\
        <figure><img src=\"a.png\" alt=\"\"><figcaption>c</figcaption></figure><p>texto</p></body></html>";

    #[test]
    fn wrapping_in_a_div_follows_the_nesting_rules() {
        let d = Document::parse(NEST_PAGE);
        let saved = d.to_saved_html().html;
        // El texto literal reparsea igual, así que solo la regla de anidado lo impide: un
        // `<div>` no va en el `<head>` ni en una lista.
        for tag in ["title", "meta", "li"] {
            let e = d.with_wrapped_in_div(&saved, id_of_tag(&d, tag)).unwrap_err();
            assert!(e.contains("Cannot wrap"), "{tag}: {e}");
        }
        let new = d.with_wrapped_in_div(&saved, id_of_tag(&d, "p")).unwrap();
        assert!(new.contains("<div><p>texto</p></div>"), "{new}");
        assert_eq!(Document::parse(&new).to_saved_html().mode, SaveMode::Preserved);
    }

    #[test]
    fn unwrapping_is_refused_when_a_child_cannot_go_in_the_parent() {
        let d = Document::parse(NEST_PAGE);
        let saved = d.to_saved_html().html;
        // Los `<li>`, `<dt>`, `<option>` y `<figcaption>` quedarían sueltos en el `<body>`.
        for tag in ["ul", "dl", "select", "figure"] {
            let e = d.with_unwrapped(&saved, id_of_tag(&d, tag)).unwrap_err();
            assert!(e.contains("Cannot remove"), "{tag}: {e}");
        }
    }

    #[test]
    fn rejects_html_that_would_break_the_surrounding_document() {
        let d = Document::parse(MIXED);
        let h2 = id_of_tag(&d, "h2");
        let html = d.to_saved_html().html;
        // Un cierre sin apertura cerraría el h2 antes de tiempo.
        let e = d.with_inner_html(&html, h2, "texto</h2><p>intruso").unwrap_err();
        assert!(e.contains("</h2>"), "{e}");
        let e = d.with_inner_html(&html, h2, "a</div>b").unwrap_err();
        assert!(e.contains("</div>"), "{e}");
        // Un script sin cerrar se tragaría el resto del archivo.
        let e = d.with_inner_html(&html, h2, "<script>alert(1)").unwrap_err();
        assert!(e.contains("script"), "{e}");
        // Etiquetas bien balanceadas, incluso anidadas o autocerradas, sí pasan.
        assert!(d.with_inner_html(&html, h2, "<b><i>x</i></b><br><img src=a.png alt=''>").is_ok());
        // Y un script completo también.
        assert!(d.with_inner_html(&html, h2, "<script>var a = 1 < 2;</script>").is_ok());
    }

    #[test]
    fn structural_key_finds_the_same_element_in_a_replaced_document() {
        let d = Document::parse(SAMPLE);
        let a = id_of_tag(&d, "a");
        let key = d.structural_key(a).unwrap();
        // Mismo árbol con otro texto: ids nuevos, misma posición.
        let edited = Document::parse(&SAMPLE.replace("Texto", "Otro texto más largo"));
        let found = edited.node_at_key(&key).unwrap();
        assert_eq!(edited.tag(found).as_deref(), Some("a"));
        // Un hermano nuevo después no mueve nada: sigue siendo el mismo enlace.
        let after = Document::parse(&SAMPLE.replace("</p>", "</p><h2>x</h2>"));
        assert_eq!(after.tag(after.node_at_key(&key).unwrap()).as_deref(), Some("a"));
        // Uno nuevo antes desplaza las posiciones: la clave ya no apunta a nada.
        let before = Document::parse(&SAMPLE.replace("<h1>", "<h2>x</h2><h1>"));
        assert_eq!(before.node_at_key(&key), None);
        // Una posición que no existe da None.
        assert_eq!(d.node_at_key(&[0, 9, 9]), None);
        assert_eq!(d.node_at_key(&[]), None);
    }

    #[test]
    fn canvas_html_has_ids_clean_html_does_not() {
        let d = Document::parse(SAMPLE);
        assert!(d.to_canvas_html().contains(ID_ATTR));
        let clean = d.to_clean_html();
        assert!(!clean.contains(ID_ATTR));
        assert!(clean.contains("<h1>Hola</h1>"));
    }

    #[test]
    fn the_canvas_never_moves_by_itself() {
        let tag = "<meta http-equiv=\"Refresh\" content=\"5;url=otra.html\">";
        let src = format!("<!DOCTYPE html><html><head><meta http-equiv=\"X-UA-Compatible\" content=\"IE=edge\">{tag}</head><body><div>{tag}</div></body></html>");
        for (dialect, src) in [(Dialect::Html, src.clone()), (Dialect::Server, format!("<%@ Page %>\n{src}"))] {
            let d = Document::parse_in(&src, dialect);
            let div = d.subtree_html(id_of_tag(&d, "div")).unwrap();
            for shown in [d.to_canvas_html(), d.canvas_frame().unwrap(), d.canvas_body().unwrap().1, div] {
                assert!(!shown.contains("Refresh") && shown.contains("5;url=otra.html"), "{shown}");
            }
            assert!(d.to_canvas_html().contains("http-equiv=\"X-UA-Compatible\""));
            // En el documento sigue estando.
            assert_eq!(d.to_saved_html().html.matches("http-equiv=\"Refresh\"").count(), 2);
        }
    }

    /// Saber si una página de servidor se puede editar no necesita analizarla otra vez cuando
    /// guardarla sin cambios devuelve el mismo texto: en una página grande es medio segundo.
    #[test]
    fn a_server_page_is_analysed_only_once() {
        let src = "<%@ Page %>\n<form runat=\"server\">\n<p><%= X %></p>\n</form>\n";
        let before = crate::dom::PARSES.with(std::cell::Cell::get);
        let doc = Document::parse_in(src, Dialect::Server);
        assert!(doc.design_editable());
        assert_eq!(crate::dom::PARSES.with(std::cell::Cell::get) - before, 1);
        assert_eq!(doc.to_saved_html().html, src);
    }

    /// El texto para guardar se pide varias veces en cada orden: solo la primera lo calcula, y
    /// cualquier cambio del árbol lo renueva. Página suelta, sin cambios: no hay ni que comprobarlo.
    #[test]
    fn the_saved_text_is_worked_out_once_per_change() {
        let parses = || crate::dom::PARSES.with(std::cell::Cell::get);
        for (src, dialect) in [
            ("<div>\n<p title=a>x</p>\n<ul><li>1</li></ul></div>\n", Dialect::Html),
            ("<%@ Page %>\n<div>\n<p title=a>x</p>\n<ul><li>1</li></ul></div>\n", Dialect::Server),
        ] {
            let mut d = Document::parse_in(src, dialect);
            let at = parses();
            assert_eq!(d.to_saved_html().html, src);
            assert_eq!(parses(), at, "sin cambios no se analiza nada");
            let (p, ul, li, div) = (id_of_tag(&d, "p"), id_of_tag(&d, "ul"), id_of_tag(&d, "li"), id_of_tag(&d, "div"));
            // Cada forma de cambiar el árbol, y lo que ha de decir el texto justo después.
            let check = |d: &Document, want: &str, not: &str| {
                let at = parses();
                let saved = d.to_saved_html();
                assert!(saved.html.contains(want) && (not.is_empty() || !saved.html.contains(not)), "{want} / {not}: {}", saved.html);
                assert_eq!(d.to_saved_html(), saved);
                assert!(parses() - at <= 1, "repetir no vuelve a analizar");
            };
            d.set_attr(p, "title", Some("b".into()));
            check(&d, "title=\"b\"", "title=a");
            d.set_text(p, "nuevo");
            check(&d, ">nuevo<", ">x<");
            let (parent, index) = d.detach(li).unwrap();
            check(&d, "<ul></ul>", "<li>");
            d.insert(parent, index, li).unwrap();
            check(&d, "<li>1</li>", "");
            let hr = d.create_element("hr").unwrap();
            d.insert(div, 0, hr).unwrap();
            check(&d, "<hr>", "");
            d.detach(hr).unwrap();
            d.set_text(p, "x");
            d.set_attr(p, "title", Some("a".into()));
            assert_eq!(d.to_saved_html().html, src, "de vuelta al principio");
            let _ = ul;
        }
    }

    /// Los pasos viejos del historial se guardan como texto. Deshacerlos y rehacerlos da lo mismo
    /// que si no, con los mismos ids: los pasos que hay entre medias se refieren a ellos.
    #[test]
    fn old_steps_shrink_and_still_undo_and_redo() {
        for (head, dialect) in [("", Dialect::Html), ("<%@ Page %>\n", Dialect::Server)] {
            let page = |n: usize| format!("{head}<div><p>{n}</p><i>{}</i></div>\n", "y".repeat(n));
            let mut d = Document::parse_in(&page(0), dialect);
            let mut h = History::default();
            let mut seen = vec![(d.to_canvas_html(), d.to_saved_html())];
            for n in 1..12 {
                let step: Box<dyn Command> = match n % 4 {
                    3 => Box::new(SetAttr::new(id_of_tag(&d, "p"), "title".into(), Some(n.to_string()))),
                    2 => Box::new(InsertElement::new(id_of_tag(&d, "div"), 1, "hr".into())),
                    _ => Box::new(ReplaceDocument::new(&page(n), dialect)),
                };
                h.execute(&mut d, step).unwrap();
                seen.push((d.to_canvas_html(), d.to_saved_html()));
            }
            for _ in 0..2 {
                for want in seen.iter().rev().skip(1) {
                    h.undo(&mut d).unwrap();
                    assert_eq!((d.to_canvas_html(), d.to_saved_html()), *want);
                }
                assert!(h.undo(&mut d).is_none());
                for want in seen.iter().skip(1) {
                    h.redo(&mut d).unwrap();
                    assert_eq!((d.to_canvas_html(), d.to_saved_html()), *want);
                }
                assert!(h.redo(&mut d).is_none());
            }
        }
    }

    /// Saber dónde está cada elemento en el texto recién leído no lo vuelve a leer; tras un cambio, sí.
    #[test]
    fn the_map_of_the_page_as_read_is_reused() {
        let src = "<div>\n<p title=a>x</p></div>\n";
        let mut d = Document::parse(src);
        let p = id_of_tag(&d, "p");
        let at = crate::source::source_reads();
        assert_eq!(&src[d.source_index(src).unwrap().tag_range(p).unwrap()], "<p title=a>");
        assert_eq!(crate::source::source_reads(), at);
        d.set_attr(p, "title", Some("otro".into()));
        let now = d.to_saved_html().html;
        assert_eq!(&now[d.source_index(&now).unwrap().tag_range(p).unwrap()], "<p title=\"otro\">");
        assert_eq!(crate::source::source_reads(), at + 1);
        // El texto viejo ya no es el de este árbol: se comprueba leyéndolo.
        d.rebase_source(&now);
        let at = crate::source::source_reads();
        assert!(d.source_index(&now).is_some());
        assert_eq!(crate::source::source_reads(), at);
    }

    #[test]
    fn attrs_hide_internal_marker() {
        let d = Document::parse(SAMPLE);
        let div = id_of_tag(&d, "div");
        assert_eq!(d.attrs(div), vec![("class".to_string(), "hero big".to_string())]);
    }

    #[test]
    fn text_only_for_text_only_elements() {
        let d = Document::parse(SAMPLE);
        assert_eq!(d.text(id_of_tag(&d, "h1")).as_deref(), Some("Hola"));
        assert_eq!(d.text(id_of_tag(&d, "p")), None); // tiene un <a> dentro
    }

    #[test]
    fn set_attr_and_undo_redo() {
        let mut d = Document::parse(SAMPLE);
        let mut h = History::default();
        let div = id_of_tag(&d, "div");

        let p = h.execute(&mut d, Box::new(SetAttr::new(div, "id".into(), Some("main".into())))).unwrap();
        assert_eq!(p, vec![Patch::SetAttr { id: div, name: "id".into(), value: Some("main".into()) }]);
        assert_eq!(d.attr(div, "id").as_deref(), Some("main"));

        h.undo(&mut d).unwrap();
        assert_eq!(d.attr(div, "id"), None);
        h.redo(&mut d).unwrap();
        assert_eq!(d.attr(div, "id").as_deref(), Some("main"));
    }

    #[test]
    fn set_attr_rejects_bad_names_and_marker() {
        let mut d = Document::parse(SAMPLE);
        let mut h = History::default();
        let div = id_of_tag(&d, "div");
        for bad in ["", "1x", "a b", "on\"click", ID_ATTR] {
            let r = h.execute(&mut d, Box::new(SetAttr::new(div, bad.into(), Some("x".into()))));
            assert!(r.is_err(), "debería rechazar {bad:?}");
        }
        assert!(!h.can_undo());
    }

    #[test]
    fn set_attr_removal_is_undoable() {
        let mut d = Document::parse(SAMPLE);
        let mut h = History::default();
        let div = id_of_tag(&d, "div");
        h.execute(&mut d, Box::new(SetAttr::new(div, "class".into(), None))).unwrap();
        assert_eq!(d.attr(div, "class"), None);
        h.undo(&mut d).unwrap();
        assert_eq!(d.attr(div, "class").as_deref(), Some("hero big"));
    }

    #[test]
    fn set_text_and_undo() {
        let mut d = Document::parse(SAMPLE);
        let mut h = History::default();
        let h1 = id_of_tag(&d, "h1");
        h.execute(&mut d, Box::new(SetText::new(h1, "Adiós".into()))).unwrap();
        assert!(d.to_clean_html().contains("<h1>Adiós</h1>"));
        h.undo(&mut d).unwrap();
        assert!(d.to_clean_html().contains("<h1>Hola</h1>"));
    }

    #[test]
    fn set_text_rejected_on_mixed_content() {
        let mut d = Document::parse(SAMPLE);
        let mut h = History::default();
        let p = id_of_tag(&d, "p");
        assert!(h.execute(&mut d, Box::new(SetText::new(p, "x".into()))).is_err());
    }

    #[test]
    fn insert_undo_redo_keeps_same_id() {
        let mut d = Document::parse(SAMPLE);
        let mut h = History::default();
        let div = id_of_tag(&d, "div");
        let at = d.child_count(div);

        let patches = h.execute(&mut d, Box::new(InsertElement::new(div, at, "h2".into()))).unwrap();
        let Patch::Insert { html, index, .. } = &patches[0] else { panic!("esperaba Insert") };
        assert_eq!(*index, at);
        assert!(html.contains("<h2") && html.contains(ID_ATTR));
        let new_id = (1..200).find(|&i| d.tag(i).as_deref() == Some("h2")).unwrap();
        assert_eq!(d.child_count(div), at + 1);

        h.undo(&mut d).unwrap();
        assert_eq!(d.child_count(div), at);
        h.redo(&mut d).unwrap();
        assert_eq!(d.child_count(div), at + 1);
        assert_eq!(d.parent_and_index(new_id), Some((div, at)));
    }

    #[test]
    fn insert_list_gives_ids_to_children() {
        let mut d = Document::parse(SAMPLE);
        let mut h = History::default();
        let div = id_of_tag(&d, "div");
        h.execute(&mut d, Box::new(InsertElement::new(div, 0, "ul".into()))).unwrap();
        assert_eq!((1..200).filter(|&i| d.tag(i).as_deref() == Some("li")).count(), 2);
    }

    /// Una página con un sitio válido para cada etiqueta que necesita padre concreto.
    const CONTEXT: &str = r##"<!DOCTYPE html><html lang="es"><head><meta charset="utf-8"><title>T</title></head><body>
<main id="main"><p id="p">Texto</p>
<ul id="ul"><li>uno</li></ul><dl id="dl"><dt>t</dt><dd>d</dd></dl>
<table id="table"><thead id="thead"><tr><th>H</th></tr></thead><tbody id="tbody"><tr id="tr"><td id="td">c</td></tr></tbody></table>
<select id="select"><option>a</option></select><fieldset id="fieldset"><legend>l</legend></fieldset>
<details id="details"><summary>s</summary></details><figure id="figure"><img src="a.png" alt=""></figure>
<picture id="picture"><img src="a.png" alt=""></picture><video id="video"></video><audio id="audio"></audio>
<object id="object"></object><map name="m" id="map"><area alt="" shape="rect" coords="0,0,1,1"></map>
<table id="t2"><colgroup id="colgroup"><col></colgroup><tbody><tr><td>x</td></tr></tbody></table></main></body></html>"##;

    /// Dónde seleccionar para insertar cada etiqueta que depende de un padre.
    fn context_for(tag: &str) -> &'static str {
        match tag {
            "li" => "ul",
            "dt" | "dd" => "dl",
            "option" => "select",
            "optgroup" => "select",
            "tr" => "tbody",
            "th" | "td" => "tr",
            "thead" | "tbody" | "tfoot" | "caption" | "colgroup" => "table",
            "col" => "colgroup",
            "legend" => "fieldset",
            "summary" => "details",
            "figcaption" => "figure",
            "source" => "picture",
            "track" => "video",
            "param" => "object",
            "area" => "map",
            _ => "main",
        }
    }

    #[test]
    fn every_tag_in_the_catalog_survives_saving_and_reopening_unchanged() {
        let mut problems = Vec::new();
        for category_def in TAG_CATEGORIES {
            let category = category_def.name;
            for tag in category_def.all_tags() {
                let mut d = Document::parse(CONTEXT);
                let sel = (1..600).find(|&n| d.attr(n, "id").as_deref() == Some(context_for(tag))).unwrap();
                let spot = d.insertion_point(tag, Some(sel));
                if matches!(tag, "html" | "head" | "body" | "title") {
                    assert!(spot.is_err(), "<{tag}> debería rechazarse");
                    continue;
                }
                let (parent, index) = match spot {
                    Ok(s) => s,
                    Err(e) => {
                        problems.push(format!("[{category}] <{tag}>: sin sitio: {e}"));
                        continue;
                    }
                };
                let mut h = History::default();
                if let Err(e) = h.execute(&mut d, Box::new(InsertElement::new(parent, index, tag.into()))) {
                    problems.push(format!("[{category}] <{tag}>: no se pudo crear: {e}"));
                    continue;
                }
                // Lo guardado, vuelto a leer, tiene que ser exactamente lo que había: si el
                // navegador reorganizara algo, aparecería aquí como un guardado «normalizado».
                let saved = d.to_saved_html();
                if let SaveMode::Normalized(why) = saved.mode {
                    problems.push(format!("[{category}] <{tag}>: el guardado se reformateó ({why})"));
                    continue;
                }
                if Document::parse(&saved.html).fingerprint_loose() != d.fingerprint_loose() {
                    problems.push(format!("[{category}] <{tag}>: al reabrirlo no es lo mismo"));
                }
            }
        }
        assert!(problems.is_empty(), "\n{}", problems.join("\n"));
    }

    #[test]
    fn title_is_inserted_when_the_head_has_none() {
        let mut d = Document::parse("<!DOCTYPE html><html><head></head><body><p>x</p></body></html>");
        let (parent, index) = d.insertion_point("title", None).unwrap();
        let mut h = History::default();
        h.execute(&mut d, Box::new(InsertElement::new(parent, index, "title".into()))).unwrap();
        assert!(d.to_saved_html().html.contains("<title>Page title</title>"));
        // Ahora ya tiene uno.
        assert!(d.insertion_point("title", None).is_err());
    }

    #[test]
    fn cannot_insert_unknown_tag_or_inside_void() {
        let mut d = Document::parse(SAMPLE);
        let mut h = History::default();
        let div = id_of_tag(&d, "div");
        // Fuera del catálogo (obsoleta) o ya existente en el documento: no se crea.
        assert!(h.execute(&mut d, Box::new(InsertElement::new(div, 0, "marquee".into()))).is_err());
        assert!(h.execute(&mut d, Box::new(InsertElement::new(div, 0, "body".into()))).is_err());

        h.execute(&mut d, Box::new(InsertElement::new(div, 0, "img".into()))).unwrap();
        let img = id_of_tag(&d, "img");
        assert!(h.execute(&mut d, Box::new(InsertElement::new(img, 0, "p".into()))).is_err());
    }

    #[test]
    fn delete_and_undo_restores_position() {
        let mut d = Document::parse(SAMPLE);
        let mut h = History::default();
        let h1 = id_of_tag(&d, "h1");
        let before = d.parent_and_index(h1).unwrap();

        let p = h.execute(&mut d, Box::new(DeleteNode::new(h1))).unwrap();
        assert_eq!(p, vec![Patch::Remove { id: h1 }]);
        assert!(!d.to_clean_html().contains("<h1>"));

        let back = h.undo(&mut d).unwrap().1;
        assert!(matches!(back[0], Patch::Insert { .. }));
        assert_eq!(d.parent_and_index(h1), Some(before));
        assert!(d.to_clean_html().contains("<h1>Hola</h1>"));
    }

    #[test]
    fn cannot_delete_structural_elements() {
        let mut d = Document::parse(SAMPLE);
        let mut h = History::default();
        for tag in ["html", "head", "body"] {
            let id = id_of_tag(&d, tag);
            assert!(h.execute(&mut d, Box::new(DeleteNode::new(id))).is_err(), "{tag}");
        }
    }

    #[test]
    fn new_action_clears_redo() {
        let mut d = Document::parse(SAMPLE);
        let mut h = History::default();
        let div = id_of_tag(&d, "div");
        h.execute(&mut d, Box::new(SetAttr::new(div, "id".into(), Some("a".into())))).unwrap();
        h.undo(&mut d).unwrap();
        assert!(h.can_redo());
        h.execute(&mut d, Box::new(SetAttr::new(div, "id".into(), Some("b".into())))).unwrap();
        assert!(!h.can_redo());
    }

    #[test]
    fn selection_info_flags_structural_elements() {
        let d = Document::parse(SAMPLE);
        assert!(!d.selection_info(id_of_tag(&d, "body")).unwrap().can_delete);
        assert!(d.selection_info(id_of_tag(&d, "h1")).unwrap().can_delete);
    }

    #[test]
    fn every_step_of_the_path_can_be_selected() {
        let d = Document::parse("<html><body><div class=\"hero big\"><section><h1>T</h1></section></div></body></html>");
        let h1 = id_of_tag(&d, "h1");
        let info = d.selection_info(h1).unwrap();
        // La ruta de texto sigue igual que antes.
        assert_eq!(info.path, "html > body > div.hero > section > h1");
        // Un tramo por elemento, de html al seleccionado, cada uno con el id de su elemento.
        let labels: Vec<&str> = info.crumbs.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["html", "body", "div.hero", "section", "h1"]);
        assert_eq!(info.crumbs.last().unwrap().id, h1);
        for (crumb, tag) in info.crumbs.iter().zip(["html", "body", "div", "section", "h1"]) {
            assert_eq!(d.tag(crumb.id).as_deref(), Some(tag));
            assert!(d.is_attached(crumb.id));
        }
        // Y cada tramo se puede seleccionar: tiene su propia ruta, prefijo de la completa.
        let div = info.crumbs[2].id;
        assert_eq!(d.selection_info(div).unwrap().path, "html > body > div.hero");
    }

    #[test]
    fn outline_lists_elements_and_text_in_order() {
        let d = Document::parse(
            r#"<html><head><title>T</title></head><body><div id="m" class="a b"><p>Hola   mundo</p></div></body></html>"#,
        );
        let items = d.outline();
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, ["html", "head", "title", "body", "div#m.a", "p", "Hola mundo"]);
        let depths: Vec<usize> = items.iter().map(|i| i.depth).collect();
        assert_eq!(depths, [0, 1, 2, 1, 2, 3, 4]);
        assert!(!items[2].kids);
        assert!(items[1].kids);
        let last = items.last().unwrap();
        assert!(last.text && last.id == 0 && last.key.is_empty() && !last.kids);
        assert!(items[..6].iter().all(|i| !i.text && i.id != 0));
    }

    /// Lo recordado del recorrido y los ids escritos siguen a los cambios.
    #[test]
    fn the_remembered_walk_follows_every_change() {
        for dialect in [Dialect::Html, Dialect::Server] {
            let mut d = Document::parse_in("<html><body><div class=\"a\" title=\"t\"><p>x<b>y</b></p><i>z</i></div></body></html>", dialect);
            let mut hist = History::default();
            let check = |d: &Document, why: &str| {
                let kept = d.element_tree();
                d.tree.take();
                assert_eq!(kept, d.element_tree(), "{why}");
                for (id, _) in &kept {
                    assert_eq!(d.crumbs(*id).unwrap().last().unwrap().id, *id, "{why}");
                    for (name, value) in d.attrs(*id) {
                        assert_eq!(d.attr(*id, &name), Some(value), "{why}");
                    }
                }
            };
            check(&d, "al abrir");
            let (div, p, i) = (d.find_tag("div").unwrap(), d.find_tag("p").unwrap(), d.find_tag("i").unwrap());
            hist.execute(&mut d, Box::new(SetAttr::new(div, "class".into(), Some("b".into())))).unwrap();
            assert_eq!(d.attr(div, "class").as_deref(), Some("b"));
            check(&d, "atributo");
            hist.execute(&mut d, Box::new(MoveNode::new(i, div, 0))).unwrap();
            check(&d, "mover");
            hist.execute(&mut d, Box::new(DeleteNode::new(p))).unwrap();
            check(&d, "borrar");
            while hist.undo(&mut d).is_some() {
                check(&d, "deshacer");
            }
            assert_eq!(d.attr(div, "class").as_deref(), Some("a"));
        }
        assert_eq!(apply::base_href("<head><BASE href=' x/ '></head>").as_deref(), Some("x/"));
        assert_eq!(apply::base_href("<head></head><p>&lt;base href=x></p>"), None);
    }

    /// Aplicar lo que se manda deja el árbol como si se mandara entero, y lo que no cambia no viaja.
    #[test]
    fn only_the_changed_lines_of_the_outline_travel() {
        let apply = |old: &[OutlineItem], e: OutlineEdit| -> Vec<OutlineItem> {
            let mut tail = old[old.len() - e.tail..].to_vec();
            tail.iter_mut().filter(|i| !i.text).for_each(|i| i.id = (i.id as i64 + e.shift) as u64);
            [old[..e.from].to_vec(), e.items, tail].concat()
        };
        let row = |n: usize| format!("<div class=\"c{n}\"><p>t{n}</p><br></div>");
        let page = |rows: &[usize]| rows.iter().map(|n| row(*n)).collect::<String>();
        let all: Vec<usize> = (0..30).collect();
        let put = |at: usize, n: usize| { let mut v = all.clone(); v.insert(at, n); v };
        let cut = |at: usize| { let mut v = all.clone(); v.remove(at); v };
        let swapped = { let mut v = all.clone(); v.swap(3, 20); v };
        let (mut sent, mut shown) = (OutlineSent::new(), Vec::new());
        // Cada página, y cuántas líneas viajan como mucho para llegar a ella desde la anterior.
        for (rows, most) in [
            (all.clone(), 200), (all.clone(), 0), (put(10, 99), 8), (all.clone(), 8), (put(0, 7), 8), (all.clone(), 8), (put(30, 50), 8),
            (all.clone(), 8), (cut(4), 12), (swapped, 90), (vec![], 4), (vec![1, 1, 1], 20), (vec![1, 1], 8), (all.clone(), 200),
        ] {
            let items = Document::parse(&page(&rows)).outline();
            match OutlineEdit::between(&mut sent, items.clone()) {
                Some(edit) => {
                    assert!(edit.items.len() <= most, "{rows:?}: {}", edit.items.len());
                    shown = apply(&shown, edit);
                }
                None => assert_eq!(most, 0, "{rows:?}"),
            }
            // La clave no viaja: el panel la recalcula entera.
            let plain = |v: &[OutlineItem]| v.iter().map(|i| OutlineItem { key: vec![], ..i.clone() }).collect::<Vec<_>>();
            assert_eq!(plain(&shown), plain(&items), "{rows:?}");
        }
    }

    #[test]
    fn outline_cuts_long_text_by_chars() {
        let d = Document::parse(&format!("<body><p>{}</p></body>", "ñ".repeat(60)));
        let text = d.outline().into_iter().find(|i| i.text).unwrap();
        assert_eq!(text.label, format!("{}…", "ñ".repeat(40)));
    }

    #[test]
    fn outline_skips_comments_and_whitespace_and_raw_text_children() {
        let d = Document::parse("<body><!-- c --><div>\n  </div><script>var a;</script><p>x</p></body>");
        let labels: Vec<String> = d.outline().into_iter().map(|i| i.label).collect();
        assert_eq!(labels, ["html", "head", "body", "div", "script", "p", "x"]);
    }

    #[test]
    fn outline_marks_what_can_be_deleted_or_unwrapped() {
        let d = Document::parse(
            "<html><head><title>T</title><style>a{}</style></head><body><img><div><textarea>t</textarea><script>1</script></div></body></html>",
        );
        let flags = |tag: &str| {
            let it = d.outline().into_iter().find(|i| i.label == tag).unwrap();
            (it.can_delete, it.can_unwrap)
        };
        assert_eq!(flags("body"), (false, false));
        assert_eq!(flags("html"), (false, false));
        assert_eq!(flags("img"), (true, false));
        assert_eq!(flags("div"), (true, true));
        for raw in ["script", "style", "title", "textarea"] {
            assert_eq!(flags(raw), (true, false), "{raw}");
        }
    }

    #[test]
    fn unique_head_elements_cannot_be_duplicated() {
        let d = Document::parse(
            "<html><head><meta charset=\"utf-8\"><base href=\"/\"><title>T</title><meta name=\"x\" content=\"y\"></head><body><p>a</p></body></html>",
        );
        let item = |label: &str, nth: usize| d.outline().into_iter().filter(|i| i.label == label).nth(nth).unwrap();
        // Solo puede haber un título, una base y una declaración de juego de caracteres.
        for (label, nth) in [("title", 0), ("base", 0), ("meta", 0), ("html", 0), ("head", 0), ("body", 0)] {
            let it = item(label, nth);
            assert!(!it.can_duplicate && !d.duplicate_allowed(it.id), "{label}");
        }
        for (label, nth) in [("meta", 1), ("p", 0)] {
            let it = item(label, nth);
            assert!(it.can_duplicate && d.duplicate_allowed(it.id), "{label} {nth}");
        }
    }

    #[test]
    fn outline_marks_what_can_be_wrapped_in_a_div() {
        let d = Document::parse(NEST_PAGE);
        let can_wrap = |tag: &str| d.outline().into_iter().find(|i| i.label == tag).unwrap().can_wrap;
        for tag in ["title", "meta", "li", "dt", "option", "figcaption", "html", "head", "body"] {
            assert!(!can_wrap(tag), "{tag}");
        }
        for tag in ["ul", "dl", "select", "figure", "img", "p"] {
            assert!(can_wrap(tag), "{tag}");
        }
    }

    #[test]
    fn outline_keys_find_the_same_node() {
        let d = Document::parse(SAMPLE);
        let items: Vec<_> = d.outline().into_iter().filter(|i| !i.text).collect();
        assert!(items.len() > 4);
        for item in items {
            assert_eq!(d.node_at_key(&item.key), Some(item.id), "{}", item.label);
            assert_eq!(d.structural_key(item.id), Some(item.key.clone()));
        }
    }

    #[test]
    fn lookup_helpers_and_attachment_tracking() {
        let mut d = Document::parse(SAMPLE);
        let mut h = History::default();
        let body = d.find_tag("body").unwrap();
        let div = id_of_tag(&d, "div");
        assert_eq!(d.child_at(body, 0), Some(div));
        assert_eq!(d.child_at(body, 9), None);
        assert!(d.is_attached(div));

        h.execute(&mut d, Box::new(DeleteNode::new(div))).unwrap();
        assert!(!d.is_attached(div));
        h.undo(&mut d).unwrap();
        assert!(d.is_attached(div));
        assert!(!d.is_attached(9999));
    }

    #[test]
    fn rows_of_a_table_skip_nested_tables() {
        let d = Document::parse(
            "<table><thead><tr><th>A</th><th>B, C</th></tr></thead><tbody><tr><td>x <b>y</b></td>\
             <td><table><tr><td>in</td></tr></table></td></tr></tbody></table>",
        );
        let outer = id_of_tag(&d, "table");
        assert_eq!(
            d.table_rows(outer),
            vec![vec!["A".to_string(), "B, C".into()], vec!["x y".into(), "in".into()]]
        );
        // Desde algo de dentro se llega a la tabla más cercana.
        assert_eq!(d.closest(id_of_tag(&d, "b"), "table"), Some(outer));
        assert_eq!(d.closest(outer, "table"), Some(outer));
        assert_eq!(d.closest(id_of_tag(&d, "b"), "ul"), None);
        // Lo de línea no parte palabras; lo de bloque sí separa.
        let d = Document::parse("<div>pal<b>abra</b><p>uno</p><p>dos</p>tres<br>cuatro</div>");
        assert_eq!(d.text_content(id_of_tag(&d, "div")), "palabra uno dos tres cuatro");
    }

    #[test]
    fn the_recent_file_messages_are_read_from_json() {
        let m: FromWebview = serde_json::from_str(r#"{"type":"OpenRecent","index":3}"#).unwrap();
        assert!(matches!(m, FromWebview::OpenRecent { index: 3 }));
        let m: FromWebview = serde_json::from_str(r#"{"type":"ClearRecent"}"#).unwrap();
        assert!(matches!(m, FromWebview::ClearRecent));
        let m: FromWebview = serde_json::from_str(r#"{"type":"MenusReady"}"#).unwrap();
        assert!(matches!(m, FromWebview::MenusReady));
        let m: FromWebview = serde_json::from_str(r#"{"type":"NewDocument","layout":"sidebar"}"#).unwrap();
        assert!(matches!(m, FromWebview::NewDocument { ref layout } if layout == "sidebar"));
        let m: FromWebview = serde_json::from_str(r#"{"type":"Revert"}"#).unwrap();
        assert!(matches!(m, FromWebview::Revert));
        let m: FromWebview = serde_json::from_str(r#"{"type":"ConvertToUtf8"}"#).unwrap();
        assert!(matches!(m, FromWebview::ConvertToUtf8));
    }

    #[test]
    fn the_code_view_messages_are_read_from_json() {
        let m: FromWebview = serde_json::from_str(r#"{"type":"CodeNotice","notice":"comment_nested"}"#).unwrap();
        assert!(matches!(m, FromWebview::CodeNotice { ref notice } if notice == "comment_nested"));
        let m: FromWebview = serde_json::from_str(r#"{"type":"CodeCommand","name":"duplicate"}"#).unwrap();
        assert!(matches!(m, FromWebview::CodeCommand { ref name } if name == "duplicate"));
    }

    #[test]
    fn message_roundtrip() {
        let m: FromWebview = serde_json::from_str(r#"{"type":"Ready"}"#).unwrap();
        assert!(matches!(m, FromWebview::Ready));
        let m: FromWebview = serde_json::from_str(r#"{"type":"Select","id":7}"#).unwrap();
        assert!(matches!(m, FromWebview::Select { id: 7, at: None }));
        let m: FromWebview = serde_json::from_str(r#"{"type":"SetAttr","id":3,"name":"class","value":null}"#).unwrap();
        assert!(matches!(m, FromWebview::SetAttr { id: 3, value: None, .. }));
        let m: FromWebview = serde_json::from_str(r#"{"type":"Undo"}"#).unwrap();
        assert!(matches!(m, FromWebview::Undo));
        let m: FromWebview = serde_json::from_str(r#"{"type":"SetViewport","width":375}"#).unwrap();
        assert!(matches!(m, FromWebview::SetViewport { width: Some(375) }));
        let m: FromWebview = serde_json::from_str(r#"{"type":"SetViewport","width":null}"#).unwrap();
        assert!(matches!(m, FromWebview::SetViewport { width: None }));
        let m: FromWebview = serde_json::from_str(r#"{"type":"SetTheme","theme":"dark"}"#).unwrap();
        assert!(matches!(m, FromWebview::SetTheme { ref theme } if theme == "dark"));
        let m: FromWebview =
            serde_json::from_str(r#"{"type":"SetDecl","style":4,"rule":1,"name":"color","value":null}"#).unwrap();
        assert!(matches!(m, FromWebview::SetDecl { style: 4, rule: 1, value: None, .. }));
        let m: FromWebview = serde_json::from_str(r#"{"type":"SetSource","html":"<p>x</p>","tab":"p:0"}"#).unwrap();
        assert!(matches!(m, FromWebview::SetSource { ref html, ref tab } if html == "<p>x</p>" && tab == "p:0"));
        let m: FromWebview = serde_json::from_str(r#"{"type":"SetCodeView","open":false}"#).unwrap();
        assert!(matches!(m, FromWebview::SetCodeView { open: false }));
        let m: FromWebview = serde_json::from_str(r#"{"type":"CloseTab","tab":"f:C:\\web\\a.css"}"#).unwrap();
        assert!(matches!(m, FromWebview::CloseTab { ref tab } if tab == r"f:C:\web\a.css"));
        assert!(matches!(serde_json::from_str(r#"{"type":"NewTab"}"#), Ok(FromWebview::NewTab)));
        assert!(matches!(serde_json::from_str(r#"{"type":"CloseActiveTab"}"#), Ok(FromWebview::CloseActiveTab)));
        let m: FromWebview = serde_json::from_str(r#"{"type":"CycleTab","step":-1}"#).unwrap();
        assert!(matches!(m, FromWebview::CycleTab { step: -1 }));
        let m: FromWebview = serde_json::from_str(r#"{"type":"OpenCss","path":"css/a.css"}"#).unwrap();
        assert!(matches!(m, FromWebview::OpenCss { ref path } if path == "css/a.css"));
        let m: FromWebview =
            serde_json::from_str(r#"{"type":"SetFileText","tab":"f:C:\\web\\a.css","text":"p{}"}"#).unwrap();
        assert!(matches!(m, FromWebview::SetFileText { ref text, ref tab } if text == "p{}" && tab == r"f:C:\web\a.css"));
        let m: FromWebview = serde_json::from_str(r#"{"type":"CanvasScroll","v":3,"y":120.5}"#).unwrap();
        assert!(matches!(m, FromWebview::CanvasScroll { v: 3, y } if y == 120.5));
        let m: FromWebview = serde_json::from_str(r#"{"type":"OpenLinked","path":"C:\\web\\css\\a.css"}"#).unwrap();
        assert!(matches!(m, FromWebview::OpenLinked { ref path } if path == r"C:\web\css\a.css"));
        let m: FromWebview = serde_json::from_str(r#"{"type":"ActivateTab","tab":"p:2"}"#).unwrap();
        assert!(matches!(m, FromWebview::ActivateTab { ref tab } if tab == "p:2"));
        let m: FromWebview = serde_json::from_str(
            r#"{"type":"SetFileDecl","path":"a.css","rule":2,"name":"color","value":"red"}"#,
        )
        .unwrap();
        assert!(matches!(m, FromWebview::SetFileDecl { rule: 2, value: Some(ref v), .. } if v == "red"));
        let m: FromWebview = serde_json::from_str(r#"{"type":"InsertImage","path":"img/a.png"}"#).unwrap();
        assert!(matches!(m, FromWebview::InsertImage { ref path } if path == "img/a.png"));
        let m: FromWebview = serde_json::from_str(r#"{"type":"NewFile","path":"css/n.css"}"#).unwrap();
        assert!(matches!(m, FromWebview::NewFile { ref path } if path == "css/n.css"));
        let m: FromWebview = serde_json::from_str(r#"{"type":"IndentHtml"}"#).unwrap();
        assert!(matches!(m, FromWebview::IndentHtml));
        let m: FromWebview = serde_json::from_str(r#"{"type":"MinifyHtml"}"#).unwrap();
        assert!(matches!(m, FromWebview::MinifyHtml));
        let m: FromWebview = serde_json::from_str(r#"{"type":"DeletePath","path":"img"}"#).unwrap();
        assert!(matches!(m, FromWebview::DeletePath { ref path } if path == "img"));
        let m: FromWebview =
            serde_json::from_str(r#"{"type":"RenamePath","path":"css/a.css","new_name":"b.css"}"#).unwrap();
        assert!(
            matches!(m, FromWebview::RenamePath { ref path, ref new_name } if path == "css/a.css" && new_name == "b.css")
        );
        let m: FromWebview = serde_json::from_str(r#"{"type":"RefreshFiles"}"#).unwrap();
        assert!(matches!(m, FromWebview::RefreshFiles));
        let m: FromWebview = serde_json::from_str(r#"{"type":"CheckDisk"}"#).unwrap();
        assert!(matches!(m, FromWebview::CheckDisk));
        let m: FromWebview = serde_json::from_str(r#"{"type":"SearchSite"}"#).unwrap();
        assert!(matches!(m, FromWebview::SearchSite { open: false, filter: None }));
        let m: FromWebview = serde_json::from_str(r#"{"type":"SearchSite","open":true}"#).unwrap();
        assert!(matches!(m, FromWebview::SearchSite { open: true, filter: None }));
        let m: FromWebview =
            serde_json::from_str(r#"{"type":"GoTo","path":"a.css","line":3,"col":4,"len":5}"#).unwrap();
        assert!(matches!(m, FromWebview::GoTo { ref path, line: 3, col: 4, len: 5, tab: None } if path == "a.css"));
        let m: FromWebview =
            serde_json::from_str(r#"{"type":"GoTo","path":"a","line":0,"col":0,"len":1,"tab":"p:3"}"#).unwrap();
        assert!(matches!(m, FromWebview::GoTo { tab: Some(ref tab), .. } if tab == "p:3"));
        let m: FromWebview = serde_json::from_str(r#"{"type":"SaveSnippet","name":"Mi tarjeta"}"#).unwrap();
        assert!(matches!(m, FromWebview::SaveSnippet { ref name } if name == "Mi tarjeta"));
        let m: FromWebview = serde_json::from_str(r#"{"type":"DeleteSnippet","index":7}"#).unwrap();
        assert!(matches!(m, FromWebview::DeleteSnippet { index: 7 }));
        let m: FromWebview = serde_json::from_str(r#"{"type":"SetAutoReview","on":false}"#).unwrap();
        assert!(matches!(m, FromWebview::SetAutoReview { on: false }));
        let m: FromWebview = serde_json::from_str(r#"{"type":"SetPrefs","prefs":{"tab_size":4}}"#).unwrap();
        assert!(matches!(m, FromWebview::SetPrefs { ref prefs } if prefs["tab_size"] == 4));
        let m: FromWebview = serde_json::from_str(r#"{"type":"LegacyPrefs","wrap":true}"#).unwrap();
        assert!(matches!(m, FromWebview::LegacyPrefs { wrap: Some(true), auto_review: None }));
        let m: FromWebview = serde_json::from_str(r#"{"type":"OpenPreferences"}"#).unwrap();
        assert!(matches!(m, FromWebview::OpenPreferences));
        let m: FromWebview = serde_json::from_str(r#"{"type":"ResetPrefs"}"#).unwrap();
        assert!(matches!(m, FromWebview::ResetPrefs));
        let m: FromWebview = serde_json::from_str(r#"{"type":"ClosePreferences"}"#).unwrap();
        assert!(matches!(m, FromWebview::ClosePreferences));
        let m: FromWebview =
            serde_json::from_str(r#"{"type":"CreateLanguageTemplate","code":"eo","name":"Esperanto"}"#).unwrap();
        assert!(matches!(m, FromWebview::CreateLanguageTemplate { ref code, ref name } if code == "eo" && name == "Esperanto"));
        let m: FromWebview = serde_json::from_str(r#"{"type":"OpenLanguagesFolder"}"#).unwrap();
        assert!(matches!(m, FromWebview::OpenLanguagesFolder));
        let m: FromWebview = serde_json::from_str(r#"{"type":"FixIssue","index":4}"#).unwrap();
        assert!(matches!(m, FromWebview::FixIssue { index: 4 }));
        let m: FromWebview = serde_json::from_str(r#"{"type":"GoToLine","line":7}"#).unwrap();
        assert!(matches!(m, FromWebview::GoToLine { line: 7 }));
        let m: FromWebview = serde_json::from_str(
            r#"{"type":"ReplaceInSite","count":3,"files":[{"path":"a.css","from_len":4,"text":"b{}"}]}"#,
        )
        .unwrap();
        assert!(matches!(m, FromWebview::ReplaceInSite { count: 3, ref files }
            if files.len() == 1 && files[0].from_len == 4 && files[0].text == "b{}" && files[0].tab.is_none()));
        let m: FromWebview = serde_json::from_str(r#"{"type":"Matches","id":9,"rules":[true,false]}"#).unwrap();
        assert!(matches!(m, FromWebview::Matches { id: 9, ref rules } if rules == &[true, false]));
    }

    #[test]
    fn the_tree_messages_round_trip() {
        let m: FromWebview = serde_json::from_str(r#"{"type":"SetDomOpen","open":true}"#).unwrap();
        assert!(matches!(m, FromWebview::SetDomOpen { open: true }));
        let m: FromWebview = serde_json::from_str(r#"{"type":"TreeAction","id":4,"action":"wrap"}"#).unwrap();
        assert!(matches!(m, FromWebview::TreeAction { id: 4, ref action } if action == "wrap"));
        let m: FromWebview =
            serde_json::from_str(r#"{"type":"TreeDragOver","id":4,"target":9,"place":"inside"}"#).unwrap();
        assert!(matches!(m, FromWebview::TreeDragOver { id: 4, target: 9, ref place } if place == "inside"));
        let m: FromWebview = serde_json::from_str(r#"{"type":"HistoryGoTo","done":0}"#).unwrap();
        assert!(matches!(m, FromWebview::HistoryGoTo { done: 0 }));
    }

    #[test]
    fn library_messages_parse() {
        let parse = |s: &str| serde_json::from_str::<FromWebview>(s).unwrap();
        assert!(matches!(parse(r#"{"type":"InsertLibraryItem","path":"Library/pie.lbi"}"#), FromWebview::InsertLibraryItem { path } if path == "Library/pie.lbi"));
        assert!(matches!(parse(r#"{"type":"CreateLibraryItem","name":"Pie"}"#), FromWebview::CreateLibraryItem { name } if name == "Pie"));
        assert!(matches!(parse(r#"{"type":"OpenLibraryItem"}"#), FromWebview::OpenLibraryItem));
        assert!(matches!(parse(r#"{"type":"DetachLibraryItem"}"#), FromWebview::DetachLibraryItem));
    }

    #[test]
    fn insert_piece_messages_parse() {
        let m: FromWebview =
            serde_json::from_str(r#"{"type":"InsertPiece","id":"html.div","today":"2026-12-09"}"#).unwrap();
        assert!(matches!(m, FromWebview::InsertPiece { ref id, ref today } if id == "html.div" && today == "2026-12-09"));
        let m: FromWebview = serde_json::from_str(r#"{"type":"Focus","view":"code"}"#).unwrap();
        assert!(matches!(m, FromWebview::Focus { ref view } if view == "code"));
        let m: FromWebview = serde_json::from_str(r#"{"type":"SetFavorite","id":"form.email","on":true}"#).unwrap();
        assert!(matches!(m, FromWebview::SetFavorite { ref id, on: true } if id == "form.email"));
        let m: FromWebview = serde_json::from_str(r#"{"type":"SetInsertCategory","category":"php"}"#).unwrap();
        assert!(matches!(m, FromWebview::SetInsertCategory { ref category } if category == "php"));
        // Fragmentos propios: nuevo (`index: null`) o el que se edita.
        let m: FromWebview = serde_json::from_str(
            r#"{"type":"SaveUserSnippet","index":null,"name":"Aviso","description":"","folder":"Propios","before":"<strong>","after":"</strong>"}"#,
        )
        .unwrap();
        assert!(matches!(m, FromWebview::SaveUserSnippet { index: None, ref name, ref folder, ref before, ref after, .. }
            if name == "Aviso" && folder == "Propios" && before == "<strong>" && after == "</strong>"));
        let m: FromWebview = serde_json::from_str(
            r#"{"type":"SaveUserSnippet","index":3,"name":"A","description":"d","folder":"","before":"<hr>","after":""}"#,
        )
        .unwrap();
        assert!(matches!(m, FromWebview::SaveUserSnippet { index: Some(3), ref description, .. } if description == "d"));
        // «Nuevo fragmento» pide la selección; «Editar», el fragmento entero.
        let m: FromWebview = serde_json::from_str(r#"{"type":"SnippetDraft"}"#).unwrap();
        assert!(matches!(m, FromWebview::SnippetDraft { index: None }));
        let m: FromWebview = serde_json::from_str(r#"{"type":"SnippetDraft","index":2}"#).unwrap();
        assert!(matches!(m, FromWebview::SnippetDraft { index: Some(2) }));
        let m: FromWebview = serde_json::from_str(r#"{"type":"DraftText","text":"Hola"}"#).unwrap();
        assert!(matches!(m, FromWebview::DraftText { ref text } if text == "Hola"));
        let m: FromWebview = serde_json::from_str(r#"{"type":"PieceInserted","name":"Línea"}"#).unwrap();
        assert!(matches!(m, FromWebview::PieceInserted { ref name } if name == "Línea"));
        // El menú de fragmentos ya no inserta por posición.
        assert!(serde_json::from_str::<FromWebview>(r#"{"type":"InsertSnippet","index":2}"#).is_err());
    }

    #[test]
    fn a_discarded_command_leaves_nothing_to_undo_or_redo() {
        let mut d = Document::parse(SAMPLE);
        let mut h = History::default();
        let div = id_of_tag(&d, "div");
        h.execute(&mut d, Box::new(SetAttr::new(div, "id".into(), Some("a".into())))).unwrap();
        h.execute(&mut d, Box::new(SetAttr::new(div, "id".into(), Some("b".into())))).unwrap();
        let back = h.discard_last(&mut d).unwrap();
        assert_eq!(back, vec![Patch::SetAttr { id: div, name: "id".into(), value: Some("a".into()) }]);
        assert_eq!(d.attr(div, "id").as_deref(), Some("a"));
        assert!(!h.can_redo());
        // Lo anterior sigue deshaciéndose.
        h.undo(&mut d).unwrap();
        assert_eq!(d.attr(div, "id"), None);
    }

    #[test]
    fn a_discarded_command_keeps_what_could_be_redone() {
        let mut d = Document::parse(SAMPLE);
        let mut h = History::default();
        let div = id_of_tag(&d, "div");
        h.execute(&mut d, Box::new(SetAttr::new(div, "id".into(), Some("a".into())))).unwrap();
        h.undo(&mut d).unwrap();
        h.execute(&mut d, Box::new(SetAttr::new(div, "class".into(), Some("x".into())))).unwrap();
        h.discard_last(&mut d).unwrap();
        // La orden descartada no cuenta: lo deshecho antes se puede rehacer.
        assert!(h.can_redo());
        h.redo(&mut d).unwrap();
        assert_eq!(d.attr(div, "id").as_deref(), Some("a"));
    }

    const INSTANCE: &str = "<!DOCTYPE html><html><!-- InstanceBegin template=\"/Templates/b.dwt\" --><head>\
        <!-- InstanceBeginEditable name=\"t\" --><title>T</title><!-- InstanceEndEditable --></head>\
        <body><nav><a href=\"/\">Menú</a></nav><main><!-- InstanceBeginEditable name=\"body\" --><p>Hola <b>x</b></p>\
        <!-- InstanceEndEditable --></main><footer>Pie</footer></body><!-- InstanceEnd --></html>";

    #[test]
    fn template_locks_what_lies_outside_every_region() {
        let d = Document::parse(INSTANCE);
        let html = d.to_saved_html().html;
        let locked = d.template_locked(&html);
        for tag in ["nav", "a", "footer"] {
            assert!(locked.contains(&id_of_tag(&d, tag)), "{tag} debería estar bloqueado");
        }
        // Lo de dentro de una región, y lo que contiene una región, no.
        for tag in ["title", "p", "b", "main", "body", "head", "html"] {
            assert!(!locked.contains(&id_of_tag(&d, tag)), "{tag} no debería estar bloqueado");
        }
        // Una página normal, o con marcas rotas, no bloquea nada.
        let plain = Document::parse(SAMPLE);
        assert!(plain.template_locked(&plain.to_saved_html().html).is_empty());
        let broken = Document::parse(&INSTANCE.replace("<!-- InstanceEndEditable --></main>", "</main>"));
        assert!(broken.template_locked(&broken.to_saved_html().html).is_empty());
    }
}
