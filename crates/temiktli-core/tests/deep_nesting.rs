//! Una página con miles de elementos anidados no debe cerrar la aplicación: se lee sin desbordar
//! la pila y dice que anida de más, y hasta `MAX_PAGE_DEPTH` todo lo que se hace con una página
//! abierta cabe en 8 MB de pila, la de la ventana principal (en Windows, por `build.rs` del shell).

use temiktli_core::{Document, MAX_PAGE_DEPTH, indent_html, minify_html};

fn page(depth: usize) -> String {
    format!("<!DOCTYPE html><html><head><title>t</title></head><body>{}x{}</body></html>", "<div>".repeat(depth), "</div>".repeat(depth))
}

fn on_stack(mb: usize, f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(mb << 20).spawn(f).unwrap().join().unwrap();
}

#[test]
fn a_page_too_deep_is_read_and_says_so() {
    on_stack(1, || {
        assert!(Document::parse(&page(10_000)).too_deep());
        // `html` y `body` también cuentan.
        assert!(Document::parse(&page(MAX_PAGE_DEPTH - 1)).too_deep());
        assert!(!Document::parse(&page(MAX_PAGE_DEPTH - 2)).too_deep());
        assert!(!Document::parse("<p>a</p>").too_deep());
    });
}

#[test]
fn everything_fits_in_eight_megabytes_up_to_the_limit() {
    on_stack(8, || {
        let text = page(MAX_PAGE_DEPTH - 2);
        let doc = Document::parse(&text);
        assert!(!doc.too_deep());
        let saved = doc.to_saved_html().html;
        drop(doc.to_canvas_html());
        drop(doc.outline());
        drop(doc.review(None));
        drop(doc.review(Some(&saved)));
        drop(doc.source_index(&saved));
        drop(indent_html(&text));
        drop(minify_html(&text));
    });
}
