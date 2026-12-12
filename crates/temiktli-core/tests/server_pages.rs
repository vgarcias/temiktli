//! Páginas de servidor (`.aspx`, `.ascx`, `.master`): se analizan con el código tapado, se
//! guardan con el texto original y nada de lo que sale del núcleo lleva el relleno.

use temiktli_core::{Dialect, Document, History, NodeId, SaveMode, SavedHtml, SetAttr, SetText};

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
