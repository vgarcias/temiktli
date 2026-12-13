//! Páginas de servidor (`.aspx`, `.ascx`, `.master`): se analizan con el código tapado, se
//! guardan con el texto original y nada de lo que sale del núcleo lleva el relleno.

use temiktli_core::{
    Dialect, Document, History, InsertElement, MoveNode, NodeId, ReplaceDocument, SaveMode, SavedHtml, SetAttr, SetText,
    fragment_elements, t,
};

const S: Dialect = Dialect::Server;
const FILL: char = '\u{1a}';

/// Los ejemplos, por nombre.
const FIXTURES: &[(&str, &str)] = &[
    ("completa.aspx", include_str!("fixtures/server/completa.aspx")),
    ("contenido.aspx", include_str!("fixtures/server/contenido.aspx")),
    ("maestra.master", include_str!("fixtures/server/maestra.master")),
    ("control_vb.ascx", include_str!("fixtures/server/control_vb.ascx")),
    ("repetidor_en_tabla.aspx", include_str!("fixtures/server/repetidor_en_tabla.aspx")),
    ("bucle_en_tabla.aspx", include_str!("fixtures/server/bucle_en_tabla.aspx")),
    ("rejilla.aspx", include_str!("fixtures/server/rejilla.aspx")),
    ("atributos.aspx", include_str!("fixtures/server/atributos.aspx")),
];

fn load(name: &str) -> &'static str {
    FIXTURES.iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("no hay {name}")).1
}

fn preserved(html: &str) -> SavedHtml {
    SavedHtml { html: html.to_string(), mode: SaveMode::Preserved }
}

/// Los elementos del documento recién analizado (sus ids son correlativos desde 1).
fn elements(d: &Document) -> Vec<NodeId> {
    (1..).take_while(|&i| d.contains(i)).collect()
}

/// El primer elemento con esa etiqueta que cumple `pred`.
fn find(d: &Document, tag: &str, pred: impl Fn(NodeId) -> bool) -> NodeId {
    elements(d)
        .into_iter()
        .find(|&i| d.tag(i).as_deref() == Some(tag) && pred(i))
        .unwrap_or_else(|| panic!("falta <{tag}>"))
}

#[test]
fn every_fixture_round_trips() {
    for (name, src) in FIXTURES {
        let d = Document::parse_in(src, S);
        assert!(d.is_server(), "{name}");
        assert!(d.design_editable(), "{name}");
        assert_eq!(d.to_saved_html(), preserved(src), "{name}");
    }
}

#[test]
fn editing_a_text_changes_only_that_text() {
    for (name, src) in FIXTURES {
        let mut d = Document::parse_in(src, S);
        let Some(h1) = d.find_tag("h1") else { continue };
        let old = d.text(h1).unwrap_or_else(|| panic!("{name}: el h1 es texto simple"));
        let mut h = History::default();
        h.execute(&mut d, Box::new(SetText::new(h1, "Titular nuevo".into()))).unwrap();
        let expected = src.replacen(&format!("<h1>{old}</h1>"), "<h1>Titular nuevo</h1>", 1);
        assert_ne!(expected, *src, "{name}");
        assert_eq!(d.to_saved_html(), preserved(&expected), "{name}");
    }
}

#[test]
fn editing_an_attribute_keeps_the_code_next_to_it() {
    let src = load("atributos.aspx");
    assert!(src.contains(r#"<a class="x" href="<%= ResolveUrl("~/About.aspx") %>">"#));
    let mut d = Document::parse_in(src, S);
    let a = d.find_tag("a").unwrap();
    let mut h = History::default();
    h.execute(&mut d, Box::new(SetAttr::new(a, "class".into(), Some("y".into())))).unwrap();
    let expected = src.replacen(r#"class="x""#, r#"class="y""#, 1);
    assert_eq!(d.to_saved_html(), preserved(&expected));
}

#[test]
fn saving_twice_keeps_patching() {
    let src = load("completa.aspx");
    let mut d = Document::parse_in(src, S);
    let mut h = History::default();
    let h1 = d.find_tag("h1").unwrap();
    h.execute(&mut d, Box::new(SetText::new(h1, "Otro titular".into()))).unwrap();
    let first = d.to_saved_html();
    assert_eq!(first.mode, SaveMode::Preserved);
    let s1 = first.html;
    assert_eq!(s1, src.replacen("<h1>Bienvenido</h1>", "<h1>Otro titular</h1>", 1));
    d.rebase_source(&s1);
    assert_eq!(d.to_saved_html(), preserved(&s1));

    let p = find(&d, "p", |i| d.attr(i, "class").as_deref() == Some("nota"));
    h.execute(&mut d, Box::new(SetAttr::new(p, "class".into(), Some("y".into())))).unwrap();
    let expected = s1.replacen(r#"<p class="nota">"#, r#"<p class="y">"#, 1);
    assert_eq!(d.to_saved_html(), preserved(&expected));
}

#[test]
fn an_edit_that_cannot_be_saved_stays_unsaved_after_saving() {
    let src = load("completa.aspx");
    let mut d = Document::parse_in(src, S);
    let mut h = History::default();
    // Un valor con un bloque escrito a mano: reanalizado, el bloque se tapa y no cuadra.
    let h1 = d.find_tag("h1").unwrap();
    h.execute(&mut d, Box::new(SetAttr::new(h1, "title".into(), Some("<%= T %>".into())))).unwrap();
    let saved = d.to_saved_html();
    assert_eq!(saved.html, src);
    assert!(matches!(saved.mode, SaveMode::Normalized(_)), "{:?}", saved.mode);
    // Quien guarda vuelve a tomar lo guardado como punto de partida: lo editado sigue sin
    // guardar, no pasa a darse por bueno.
    d.rebase_source(&saved.html);
    let again = d.to_saved_html();
    assert_eq!(again.html, src);
    assert!(matches!(again.mode, SaveMode::Normalized(_)), "{:?}", again.mode);
}

#[test]
fn full_page_keeps_head_and_doctype() {
    let d = Document::parse_in(load("completa.aspx"), S);
    let title = d.find_tag("title").unwrap();
    let path = d.path(title).unwrap();
    assert!(path.starts_with("html > head"), "{path}");
    let canvas = d.to_canvas_html();
    let rest = canvas.strip_prefix("<!--").unwrap_or_else(|| panic!("{canvas}"));
    let rest = &rest[rest.find("-->").unwrap() + 3..];
    assert!(rest.trim_start().starts_with("<!DOCTYPE html>"), "{canvas}");
}

#[test]
fn table_rows_stay_in_the_table() {
    for name in ["repetidor_en_tabla.aspx", "bucle_en_tabla.aspx"] {
        let d = Document::parse_in(load(name), S);
        let tr = d.find_tag("tr").unwrap();
        let path = d.path(tr).unwrap();
        assert!(path.contains("table"), "{name}: {path}");
    }
}

#[test]
fn canvas_never_shows_code_or_fill() {
    for (name, src) in FIXTURES {
        let canvas = Document::parse_in(src, S).to_canvas_html();
        for bad in ["<%", "&lt;%", "asp:", "\u{1a}"] {
            assert!(!canvas.contains(bad), "{name}: {bad:?} en {canvas}");
        }
    }
}

#[test]
fn text_with_a_block_is_not_plain_text() {
    for (src, tag) in [("<p>Hoy es <%= Now %>.</p>", "p"), ("<title><%: T %> - Sitio</title>", "title")] {
        let mut d = Document::parse_in(src, S);
        let id = d.find_tag(tag).unwrap();
        assert_eq!(d.text(id), None, "{src}");
        let mut h = History::default();
        assert!(h.execute(&mut d, Box::new(SetText::new(id, "otro".into()))).is_err(), "{src}");
        assert_eq!(d.to_saved_html(), preserved(src), "{src}");
    }
}

/// Todo lo público que devuelve texto del árbol, junto.
fn everything_public(d: &Document) -> String {
    let mut out = String::new();
    for id in elements(d) {
        let push = |out: &mut String, s: &str| {
            out.push_str(s);
            out.push('\n');
        };
        for (k, v) in d.attrs(id) {
            push(&mut out, &k);
            push(&mut out, &v);
            push(&mut out, &d.attr(id, &k).unwrap_or_default());
        }
        push(&mut out, &d.text(id).unwrap_or_default());
        push(&mut out, &d.text_content(id));
        push(&mut out, &d.inner_html(id).unwrap_or_default());
        push(&mut out, &d.subtree_html(id).unwrap_or_default());
        push(&mut out, &d.style_css(id).unwrap_or_default());
        push(&mut out, &d.path(id).unwrap_or_default());
        push(&mut out, &serde_json::to_string(&d.selection_info(id)).unwrap());
        push(&mut out, &serde_json::to_string(&d.crumbs(id)).unwrap());
        push(&mut out, &serde_json::to_string(&d.table_rows(id)).unwrap());
    }
    out.push_str(&serde_json::to_string(&d.outline()).unwrap());
    out.push_str(&serde_json::to_string(&d.lint()).unwrap());
    out.push_str(&serde_json::to_string(&d.style_blocks()).unwrap());
    out.push_str(&d.to_canvas_html());
    out.push_str(&d.to_clean_html());
    out.push_str(&d.to_saved_html().html);
    out
}

/// Ejemplos pequeños con código en todos los sitios donde puede caer.
const EVERYWHERE: &[&str] = &[
    r#"<a id="<%= Id %>" class="<%= C %> b" href="x" <%= Extra %> data-<%= n %>="1">t</a>"#,
    "<style>p { color: <%= Color %>; }</style><p>x</p>",
    "<script>var a = '<%= A %>';</script><textarea><%= T %></textarea>",
    "<table><tr><td>a <%= b %></td><td><%# c %></td></tr></table>",
    "<!-- nota <%= x %> --><p title='<%$ Resources:T %>'>y</p>",
    "<!DOCTYPE <%= D %>><html><head><title><%: T %></title></head><body><h1 id='<%= I %>'>h</h1></body></html>",
];

#[test]
fn nothing_public_carries_the_fill() {
    let all = FIXTURES.iter().map(|(n, s)| (*n, *s)).chain(EVERYWHERE.iter().map(|s| (*s, *s)));
    for (name, src) in all {
        let d = Document::parse_in(src, S);
        let out = everything_public(&d);
        assert!(!out.contains(FILL), "{name}: {}", out.replace(FILL, "·"));
    }
}

#[test]
fn shown_values_keep_the_code_and_drop_it_where_it_cannot_be_shown() {
    let d = Document::parse_in(EVERYWHERE[0], S);
    let a = d.find_tag("a").unwrap();
    // El atributo que nace de un bloque no se da; el que lo lleva en el nombre, tampoco.
    assert_eq!(
        d.attrs(a),
        [("id".to_string(), "<%= Id %>".to_string()), ("class".into(), "<%= C %> b".into()), ("href".into(), "x".into())]
    );
    // En la ruta y el resumen no hay clase ni id con código.
    assert_eq!(d.path(a).unwrap(), "html > body > a.b");
    let item = d.outline().into_iter().find(|i| i.id == a).unwrap();
    assert_eq!(item.label, "a.b");
}

#[test]
fn undoing_an_attribute_with_code_does_not_send_the_fill_to_the_canvas() {
    let src = load("atributos.aspx");
    let mut d = Document::parse_in(src, S);
    let span = d.find_tag("span").unwrap();
    let mut h = History::default();
    h.execute(&mut d, Box::new(SetAttr::new(span, "class".into(), Some("c".into())))).unwrap();
    let (_, patches) = h.undo(&mut d).unwrap();
    let json = serde_json::to_string(&patches).unwrap();
    assert!(!json.contains(FILL), "{json}");
    assert_eq!(d.to_saved_html(), preserved(src));
}

#[test]
fn canvas_drops_addresses_with_code() {
    let d = Document::parse_in(r#"<img class="a <%= C %>" src="img/<%= N %>.png" alt="x">"#, S);
    let canvas = d.to_canvas_html();
    assert!(canvas.contains(r#"class="a ""#), "{canvas}");
    assert!(canvas.contains(r#"alt="x""#), "{canvas}");
    assert!(!canvas.contains("src="), "{canvas}");
}

#[test]
fn hostile_server_pages_never_normalize() {
    for src in [
        "",
        "<",
        "<<<>>>",
        "<b><p>x</b></p><% a %>",
        "<div><% x %>",
        "<table><tr><td>x<tr><td>y</table><%= z %>",
        "a\u{1a}b<p>x</p>",
        "<p><% sin cerrar</p>",
    ] {
        let mut d = Document::parse_in(src, S);
        assert_eq!(d.to_saved_html(), preserved(src), "{src:?}");
        let editable = d.design_editable();
        // El primer elemento escrito en el texto (con etiqueta propia), si lo hay.
        let Some(first) = elements(&d).into_iter().find(|&i| d.tag_range(src, i).is_some()) else { continue };
        let mut h = History::default();
        h.execute(&mut d, Box::new(SetAttr::new(first, "data-x".into(), Some("1".into())))).unwrap();
        let saved = d.to_saved_html();
        if editable && saved.mode == SaveMode::Preserved {
            assert!(saved.html.contains("data-x"), "{src:?}: {}", saved.html);
            assert!(!saved.html.contains(FILL) && !saved.html.contains("&lt;%"), "{src:?}: {}", saved.html);
        } else {
            assert_eq!(saved.html, src, "{src:?}");
            assert!(matches!(saved.mode, SaveMode::Normalized(_)), "{src:?}");
        }
        if editable && saved.mode != SaveMode::Preserved {
            // Solo pasa si el parche tampoco vale en HTML: `<b><p>x</b></p>` crea una copia
            // implícita del `<b>` dentro del `<p>`, y al reanalizar la copia hereda `data-x`.
            let html = src.split("<%").next().unwrap();
            let mut plain = Document::parse(html);
            let first = elements(&plain).into_iter().find(|&i| plain.tag_range(html, i).is_some()).unwrap();
            h.execute(&mut plain, Box::new(SetAttr::new(first, "data-x".into(), Some("1".into())))).unwrap();
            assert_ne!(plain.to_saved_html().mode, SaveMode::Preserved, "{src:?}");
        }
    }
}

#[test]
fn server_tags_in_raw_text_elements_survive_byte_for_byte() {
    // Dentro de `<title>` y `<textarea>` una etiqueta de servidor es texto para el analizador:
    // no se tapa, pero el texto guardado es el original, con y sin ediciones en otro sitio.
    for src in [
        "<html><head><title><asp:Label ID=\"t\" runat=\"server\" /> - Sitio</title></head><body><h1>a</h1></body></html>",
        "<html><head><title>x</title></head><body><textarea><asp:Label runat=\"server\" />\r\n  <%= T %></textarea><h1>a</h1></body></html>",
    ] {
        let mut d = Document::parse_in(src, S);
        assert!(d.design_editable(), "{src}");
        assert_eq!(d.to_saved_html(), preserved(src), "{src}");
        let h1 = d.find_tag("h1").unwrap();
        let mut h = History::default();
        h.execute(&mut d, Box::new(SetText::new(h1, "b".into()))).unwrap();
        assert_eq!(d.to_saved_html(), preserved(&src.replacen("<h1>a</h1>", "<h1>b</h1>", 1)), "{src}");
        assert!(!everything_public(&d).contains(FILL), "{src}");
    }
}

#[test]
fn an_unclosed_block_is_never_shown_as_text_and_the_page_stays_locked() {
    let src = "<p>antes</p>\n<% if (x) {\n<p>despues</p>";
    let mut d = Document::parse_in(src, S);
    assert!(!d.design_editable());
    let canvas = d.to_canvas_html();
    for bad in ["<%", "&lt;%", "if (x)", "despues", "\u{1a}"] {
        assert!(!canvas.contains(bad), "{bad:?} en {canvas}");
    }
    assert!(canvas.contains("antes"), "{canvas}");
    assert!(!everything_public(&d).contains(FILL));
    // Nada de esto cambia lo que se guarda.
    assert_eq!(d.to_saved_html(), preserved(src));
    let p = d.find_tag("p").unwrap();
    let mut h = History::default();
    h.execute(&mut d, Box::new(SetAttr::new(p, "data-x".into(), Some("1".into())))).unwrap();
    let saved = d.to_saved_html();
    assert_eq!(saved.html, src);
    assert!(matches!(saved.mode, SaveMode::Normalized(_)), "{:?}", saved.mode);
}

#[test]
fn an_unanalyzable_page_saves_its_own_text() {
    let src = "a\u{1a}b<p>x</p>";
    let d = Document::parse_in(src, S);
    assert!(!d.design_editable());
    assert_eq!(d.to_saved_html(), preserved(src));
}

#[test]
fn html_dialect_is_untouched() {
    let src = "<p>Hoy <%= x %></p><asp:Label runat=\"server\" />";
    let d = Document::parse(src);
    let canvas = d.to_canvas_html();
    assert!(canvas.contains("&lt;%= x %&gt;"), "{canvas}");
    assert!(canvas.contains("<asp:label"), "{canvas}");
    assert!(!d.is_server());
    assert!(d.design_editable());
    assert_eq!(d.dialect(), Dialect::Html);
    assert_eq!(Document::parse_in(src, Dialect::Html).to_canvas_html(), canvas);
}

#[test]
fn crlf_pages_round_trip_and_patch() {
    let src = "<%@ Page %>\r\n<div>\r\n  <h1>T</h1>\r\n  <% if (a) { %>\r\n  <p>x</p>\r\n  <% } %>\r\n</div>\r\n";
    let mut d = Document::parse_in(src, S);
    assert!(d.design_editable());
    assert_eq!(d.to_saved_html(), preserved(src));
    let h1 = d.find_tag("h1").unwrap();
    let mut h = History::default();
    h.execute(&mut d, Box::new(SetText::new(h1, "U".into()))).unwrap();
    assert_eq!(d.to_saved_html(), preserved(&src.replace("<h1>T</h1>", "<h1>U</h1>")));
}

// ---------- Órdenes de texto con el dialecto del documento ----------

/// Una lista con código en el segundo elemento.
const LIST: &str = "<ul>\n  <li>a</li>\n  <li>b <%= x %></li>\n  <li>c</li>\n</ul>\n";

/// El elemento `n` (desde 0) con esa etiqueta.
fn nth(d: &Document, tag: &str, n: usize) -> NodeId {
    elements(d).into_iter().filter(|&i| d.tag(i).as_deref() == Some(tag)).nth(n).unwrap_or_else(|| panic!("falta <{tag}> {n}"))
}

#[test]
fn inserting_lands_on_the_right_side_of_the_marks() {
    let src = load("contenido.aspx");
    let d = Document::parse_in(src, S);
    let body = d.find_tag("body").unwrap();
    let h1 = d.find_tag("h1").unwrap();
    let (parent, i) = d.parent_and_index(h1).unwrap();
    assert_eq!(parent, body);
    let (new, key) = d.with_inserted(src, body, i + 1, "<p>n</p>", 1).unwrap();
    // Tras el h1 y antes del cierre de la primera región, en su propia línea.
    assert_eq!(new, src.replacen("<h1>Uno</h1>\n</asp:Content>", "<h1>Uno</h1>\n    <p>n</p>\n</asp:Content>", 1));
    let after = Document::parse_in(&new, S);
    assert_eq!(after.tag(after.node_at_key(&key).unwrap()).as_deref(), Some("p"));
    assert!(after.design_editable());
}

#[test]
fn appending_to_a_control_goes_to_the_end() {
    let src = load("control_vb.ascx");
    let d = Document::parse_in(src, S);
    let body = d.find_tag("body").unwrap();
    let (new, key) = d.with_inserted(src, body, d.child_count(body), "<p>n</p>", 1).unwrap();
    assert!(new.trim_end().ends_with("<p>n</p>"), "{new}");
    assert!(new.starts_with("<%@ Control Language=\"VB\""), "{new}");
    assert_eq!(new, format!("{}\n<p>n</p>\n", src.trim_end()));
    let after = Document::parse_in(&new, S);
    assert_eq!(after.tag(after.node_at_key(&key).unwrap()).as_deref(), Some("p"));
}

#[test]
fn appending_to_a_content_page_lands_outside_the_regions_for_the_shell_to_refuse() {
    // El core no aplica la regla de las regiones: coloca al final del texto, como en un
    // control, y es el shell quien ve que lo de fuera de las regiones ha cambiado.
    let src = load("contenido.aspx");
    let d = Document::parse_in(src, S);
    let body = d.find_tag("body").unwrap();
    let (new, _) = d.with_inserted(src, body, d.child_count(body), "<p>n</p>", 1).unwrap();
    let last_close = new.rfind("</asp:Content>").unwrap();
    assert!(new.find("<p>n</p>").unwrap() > last_close, "{new}");
    assert_ne!(temiktli_core::server::outside_regions(&new), temiktli_core::server::outside_regions(src));
}

#[test]
fn removing_takes_the_code_inside_and_nothing_else() {
    let d = Document::parse_in(LIST, S);
    let li2 = nth(&d, "li", 1);
    assert_eq!(d.with_removed(LIST, li2).unwrap(), "<ul>\n  <li>a</li>\n  <li>c</li>\n</ul>\n");
    // Lo mismo en HTML, con un elemento sin código.
    let plain = "<ul>\n  <li>a</li>\n  <li>b</li>\n</ul>\n";
    let h = Document::parse(plain);
    assert_eq!(h.with_removed(plain, nth(&h, "li", 0)).unwrap(), "<ul>\n  <li>b</li>\n</ul>\n");
    // Si comparte línea con otra cosa, solo se va el elemento.
    let inline = "<p>a <b>b</b> <%= c %></p>";
    let d = Document::parse_in(inline, S);
    assert_eq!(d.with_removed(inline, nth(&d, "b", 0)).unwrap(), "<p>a  <%= c %></p>");
}

#[test]
fn moving_carries_the_original_bytes() {
    let d = Document::parse_in(LIST, S);
    let (ul, li2) = (nth(&d, "ul", 0), nth(&d, "li", 1));
    let (new, key) = d.with_moved(LIST, li2, ul, 0).unwrap();
    assert_eq!(new, "<ul>\n  <li>b <%= x %></li>\n  <li>a</li>\n  <li>c</li>\n</ul>\n");
    let after = Document::parse_in(&new, S);
    let moved = after.node_at_key(&key).unwrap();
    assert_eq!(after.tag(moved).as_deref(), Some("li"));
    assert!(after.has_server_code(moved));
    // Al final de la lista.
    let (new, key) = d.with_moved(LIST, li2, ul, d.child_count(ul)).unwrap();
    assert_eq!(new, "<ul>\n  <li>a</li>\n  <li>c</li>\n  <li>b <%= x %></li>\n</ul>\n");
    let after = Document::parse_in(&new, S);
    assert!(after.has_server_code(after.node_at_key(&key).unwrap()));
}

#[test]
fn moving_a_data_bound_element_keeps_its_quotes() {
    let src = "<div>\n  <p>x</p>\n  <img runat=\"server\" src='<%# Eval(\"Url\") %>' />\n</div>\n";
    let d = Document::parse_in(src, S);
    let (div, img) = (nth(&d, "div", 0), nth(&d, "img", 0));
    let (new, _) = d.with_moved(src, img, div, 0).unwrap();
    assert!(new.contains(r#"<img runat="server" src='<%# Eval("Url") %>' />"#), "{new}");
    // Una imagen es un elemento en línea: en un <div> va pegada, como al guardar un movimiento
    // (un salto de línea delante sería un espacio visible).
    assert_eq!(new, "<div><img runat=\"server\" src='<%# Eval(\"Url\") %>' />\n  <p>x</p>\n</div>\n");
}

#[test]
fn between_two_marks_is_refused() {
    let src = "<div><% a %><% b %></div>";
    let d = Document::parse_in(src, S);
    let div = nth(&d, "div", 0);
    assert_eq!(d.with_inserted(src, div, 1, "<p>n</p>", 1), Err(t("source.cannot_place_here")));
    assert_ne!(t("source.cannot_place_here"), "source.cannot_place_here");
    // Al principio y al final sí hay sitio.
    assert_eq!(d.with_inserted(src, div, 0, "<p>n</p>", 1).unwrap().0, "<div><p>n</p><% a %><% b %></div>");
    assert_eq!(d.with_inserted(src, div, 2, "<p>n</p>", 1).unwrap().0, "<div><% a %><% b %><p>n</p></div>");
}

#[test]
fn pasting_code_is_checked_tapado() {
    let src = "<div>\n  <p>x</p>\n</div>\n";
    let d = Document::parse_in(src, S);
    let p = nth(&d, "p", 0);
    let inner = r#"Ver <a href="<%= U("x") %>">y</a>"#;
    assert_eq!(d.with_inner_html(src, p, inner).unwrap(), src.replace("<p>x</p>", &format!("<p>{inner}</p>")));
    // Un cierre dentro de un bloque es código, no HTML: en una página de servidor no cuenta.
    let code = r#"a <%= "</b>" %>"#;
    assert_eq!(d.with_inner_html(src, p, code).unwrap(), src.replace("<p>x</p>", &format!("<p>{code}</p>")));
    // En HTML, el mismo texto se rechaza.
    let h = Document::parse(src);
    assert!(h.with_inner_html(src, nth(&h, "p", 0), code).is_err());
}

#[test]
fn replace_document_keeps_the_dialect() {
    let mut d = Document::parse("<p>a</p>");
    let mut h = History::default();
    h.execute(&mut d, Box::new(ReplaceDocument::new("<% a %><p>x</p>", S))).unwrap();
    assert!(d.is_server());
    assert_eq!(d.to_saved_html(), preserved("<% a %><p>x</p>"));
    h.undo(&mut d).unwrap();
    assert!(!d.is_server());
    assert_eq!(d.to_saved_html(), preserved("<p>a</p>"));
}

#[test]
fn copied_source_carries_the_code() {
    let d = Document::parse_in(LIST, S);
    let li2 = nth(&d, "li", 1);
    assert_eq!(d.outer_source(LIST, li2), Some(("<li>b <%= x %></li>".to_string(), 1)));
    let frag = "<asp:Label runat=\"server\" /><p>x</p>";
    assert_eq!(fragment_elements(frag, S), 1);
    assert_eq!(fragment_elements(frag, Dialect::Html), 2);
}

#[test]
fn duplicating_repeats_the_code() {
    let d = Document::parse_in(LIST, S);
    let li2 = nth(&d, "li", 1);
    let new = d.with_pasted(LIST, li2, "<li>b <%= x %></li>", 1).unwrap();
    assert_eq!(new.matches("<%= x %>").count(), 2, "{new}");
    let again = Document::parse_in(&new, S);
    assert!(again.design_editable());
    assert_eq!(again.to_saved_html(), preserved(&new));
}

#[test]
fn template_marks_do_nothing_in_a_server_page() {
    let page = "<!DOCTYPE html><html><!-- InstanceBegin template=\"/Templates/b.dwt\" --><head>\
        <!-- InstanceBeginEditable name=\"t\" --><title>T</title><!-- InstanceEndEditable --></head>\
        <body><nav>Menú</nav><main><!-- InstanceBeginEditable name=\"body\" --><p>Hola</p>\
        <!-- InstanceEndEditable --></main></body><!-- InstanceEnd --></html>";
    // En HTML la plantilla fija el menú.
    assert!(!Document::parse(page).template_locked(page).is_empty());
    for src in [page.to_string(), format!("<%@ Page %>\n{page}")] {
        let d = Document::parse_in(&src, S);
        assert!(d.template_locked(&src).is_empty(), "{src}");
    }
}

#[test]
fn fragment_for_matches_a_new_element() {
    // Lo que guarda hoy una página HTML tras insertar el elemento.
    let saved_after_insert = |tag: &str, attrs: Vec<(String, String)>| {
        let mut d = Document::parse("<body></body>");
        let body = d.find_tag("body").unwrap();
        let mut h = History::default();
        h.execute(&mut d, Box::new(InsertElement::with_attrs(body, 0, tag.into(), attrs))).unwrap();
        let saved = d.to_saved_html();
        assert_eq!(saved.mode, SaveMode::Preserved);
        saved.html.strip_prefix("<body>").unwrap().strip_suffix("</body>").unwrap().to_string()
    };
    assert_eq!(Document::fragment_for("p", &[]), Some(saved_after_insert("p", vec![])));
    let attrs = vec![("src".to_string(), "a \"b\".png".to_string()), ("alt".to_string(), "x".to_string())];
    assert_eq!(Document::fragment_for("img", &attrs), Some(saved_after_insert("img", attrs.clone())));
    assert_eq!(Document::fragment_for("ul", &[]), Some(saved_after_insert("ul", vec![])));
    for none in ["body", "html", "head", "no-such-tag"] {
        assert_eq!(Document::fragment_for(none, &[]), None, "{none}");
    }
    assert_eq!(Document::fragment_for("p", &[("on\"x".to_string(), "1".to_string())]), None);
}

#[test]
fn inner_source_is_the_text_between_the_tags() {
    let d = Document::parse_in(LIST, S);
    assert_eq!(d.inner_source(LIST, nth(&d, "li", 1)).as_deref(), Some("b <%= x %>"));
    assert_eq!(
        d.inner_source(LIST, nth(&d, "ul", 0)).as_deref(),
        Some("\n  <li>a</li>\n  <li>b <%= x %></li>\n  <li>c</li>\n")
    );
    assert_eq!(d.inner_source("<p>otro texto</p>", nth(&d, "li", 1)), None);
}

#[test]
fn moving_in_html_writes_what_saving_the_move_writes() {
    let src = "<body>\n  <h1>T</h1>\n  <p>a</p>\n  <div>\n    <p>b</p>\n  </div>\n</body>";
    let d = Document::parse(src);
    let (body, h1, p, div) = (nth(&d, "body", 0), nth(&d, "h1", 0), nth(&d, "p", 0), nth(&d, "div", 0));
    let (_, h1_at) = d.parent_and_index(h1).unwrap();
    for (what, parent, index) in [(p, div, d.child_count(div)), (div, body, h1_at), (h1, body, d.child_count(body)), (p, div, 0)] {
        let mut tree = Document::parse(src);
        let mut h = History::default();
        h.execute(&mut tree, Box::new(MoveNode::new(what, parent, index))).unwrap();
        let saved = tree.to_saved_html();
        assert_eq!(saved.mode, SaveMode::Preserved);
        let (new, key) = d.with_moved(src, what, parent, index).unwrap();
        assert_eq!(new, saved.html, "{:?} → {index}", d.tag(what));
        assert_eq!(Some(key), tree.structural_key(what));
    }
}

#[test]
fn removing_and_moving_refuse_what_they_cannot_do() {
    let d = Document::parse_in(LIST, S);
    let (ul, li1, li2) = (nth(&d, "ul", 0), nth(&d, "li", 0), nth(&d, "li", 1));
    for root in ["html", "head", "body"] {
        let id = d.find_tag(root).unwrap();
        assert!(d.with_removed(LIST, id).is_err(), "{root}");
        assert!(d.with_moved(LIST, id, ul, 0).is_err(), "{root}");
    }
    // Dentro de sí mismo o de un descendiente suyo.
    assert!(d.with_moved(LIST, ul, ul, 0).is_err());
    assert!(d.with_moved(LIST, ul, li1, 0).is_err());
    // Fuera de rango.
    assert!(d.with_moved(LIST, li2, ul, d.child_count(ul) + 1).is_err());
    // Un texto que no es el del documento.
    assert!(d.with_removed("<p>otro</p>", li2).is_err());
    assert!(d.with_moved("<p>otro</p>", li2, ul, 0).is_err());
    // Ids que no existen.
    assert!(d.with_removed(LIST, 9999).is_err());
    assert!(d.with_moved(LIST, 9999, ul, 0).is_err());
    assert!(d.with_moved(LIST, li2, 9999, 0).is_err());
}

#[test]
fn removing_what_would_reorganize_the_page_is_refused() {
    // Sin la única fila, el <tbody> implícito desaparecería: no quedarían los elementos de
    // antes menos el borrado, y se rechaza.
    let src = "<table><tr><td>1</td></tr></table><% x %>";
    let d = Document::parse_in(src, S);
    assert!(d.with_removed(src, nth(&d, "tr", 0)).is_err());
}

#[test]
fn text_with_accents_moves_and_removes_cleanly() {
    let src = "<div>\n  <p>áé <%= ñ %></p>\n  <p>ü</p>\n</div>\n";
    for dialect in [S, Dialect::Html] {
        let d = Document::parse_in(src, dialect);
        let (div, p1, p2) = (nth(&d, "div", 0), nth(&d, "p", 0), nth(&d, "p", 1));
        let removed = d.with_removed(src, p1).unwrap();
        assert_eq!(removed, "<div>\n  <p>ü</p>\n</div>\n");
        let (moved, _) = d.with_moved(src, p2, div, 0).unwrap();
        assert_eq!(moved, "<div>\n  <p>ü</p>\n  <p>áé <%= ñ %></p>\n</div>\n");
        assert_eq!(Document::parse_in(&moved, dialect).to_saved_html(), preserved(&moved));
    }
}

#[test]
fn inserted_code_keeps_its_bytes_and_plain_html_is_formatted() {
    let src = "<div>\n  <p>x</p>\n</div>\n";
    let d = Document::parse_in(src, S);
    let div = nth(&d, "div", 0);
    let end = d.child_count(div);
    for frag in [
        r#"<div><asp:HyperLink runat="server"><asp:Image runat="server" /></asp:HyperLink></div>"#,
        "<ul><li><%= x %></li></ul>",
    ] {
        let (new, _) = d.with_inserted(src, div, end, frag, fragment_elements(frag, S)).unwrap();
        // En su propia línea, pero con el fragmento letra por letra.
        assert_eq!(new, format!("<div>\n  <p>x</p>\n  {frag}\n</div>\n"));
        assert!(Document::parse_in(&new, S).design_editable(), "{new}");
        assert_eq!(Document::parse_in(&new, S).to_saved_html(), preserved(&new));
    }
    // Sin código, se reparte en líneas como un elemento nuevo.
    let frag = "<ul><li>a</li><li>b</li></ul>";
    let (new, _) = d.with_inserted(src, div, end, frag, 3).unwrap();
    assert_eq!(new, "<div>\n  <p>x</p>\n  <ul>\n    <li>a</li>\n    <li>b</li>\n  </ul>\n</div>\n");
}
