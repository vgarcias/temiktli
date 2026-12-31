//! Cuánto tardan las operaciones del núcleo con páginas grandes, y cuánta memoria retiene el historial.
//! `cargo run --release -p temiktli-core --example medir`. Ver scripts/bench/README.md.

use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;
use temiktli_core::{Dialect, Document, History, ReplaceDocument, SetAttr};

/// Cuenta la memoria viva: así la medida no depende de lo que el sistema reparta.
struct Counting;
static LIVE: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        LIVE.fetch_add(l.size(), Ordering::Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        LIVE.fetch_sub(l.size(), Ordering::Relaxed);
        unsafe { System.dealloc(p, l) }
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

fn page(size: usize, server: bool) -> String {
    let mut out = String::from(if server { "<%@ Page Language=\"C#\" %>\n" } else { "" });
    out.push_str("<!DOCTYPE html>\n<html lang=\"es\">\n<head>\n<meta charset=\"utf-8\">\n<title>x</title>\n</head>\n<body>\n");
    let mut i = 0;
    while out.len() < size {
        out.push_str(&format!(
            "  <div class=\"noticia\" id=\"n{i}\">\n    <h3>Noticia {i}</h3>\n    <p>Texto <b>{i}</b> con <a href=\"n{i}.html\">enlace</a>.</p>\n    <ul>\n      <li>Uno</li>\n      <li>Dos</li>\n    </ul>\n  </div>\n"
        ));
        i += 1;
    }
    out.push_str("</body>\n</html>\n");
    out
}

fn time<R>(name: &str, mut f: impl FnMut() -> R) {
    let mut took: Vec<f64> = (0..7)
        .map(|_| {
            let t = Instant::now();
            black_box(f());
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    took.sort_by(f64::total_cmp);
    println!("  {name:<44} {:>8.1} ms", took[3]);
}

fn mb(bytes: usize) -> f64 {
    bytes as f64 / 1_048_576.0
}

fn main() {
    for (label, size, server) in [("HTML, 100 KB", 100_000, false), ("HTML, 1 MB", 1_000_000, false), ("ASPX, 1 MB", 1_000_000, true)] {
        let dialect = if server { Dialect::Server } else { Dialect::Html };
        let html = page(size, server);
        println!("{label}");
        time("analizar", || Document::parse_in(&html, dialect));
        let mut doc = Document::parse_in(&html, dialect);
        let mut history = History::default();
        let h3 = (1..).find(|&i| doc.tag(i).as_deref() == Some("h3")).unwrap();
        time("texto para guardar, sin cambios", || doc.to_saved_html());
        let mut n = 0;
        time("cambiar un atributo y dar el texto 4 veces", || {
            n += 1;
            history.execute(&mut doc, Box::new(SetAttr::new(h3, "title".into(), Some(n.to_string())))).unwrap();
            (0..4).map(|_| doc.to_saved_html().html.len()).sum::<usize>()
        });
        let text = doc.to_saved_html().html;
        time("situar cada elemento en el texto", || doc.source_index(&text));
        time("HTML del lienzo", || doc.to_canvas_html());
        time("cuerpo del lienzo", || doc.canvas_body());
        time("árbol del panel", || doc.outline());
        time("ruta y datos de un elemento", || doc.selection_info(h3));
        time("posición de un elemento", || doc.structural_key(h3));
        time("clases de la página", || doc.class_attrs());

        let before = LIVE.load(Ordering::Relaxed);
        let mut doc = Document::parse_in(&html, dialect);
        let one = LIVE.load(Ordering::Relaxed) - before;
        let mut history = History::default();
        for i in 0..20 {
            let next = html.replace("Noticia 1<", &format!("Noticia 1 {i}<"));
            history.execute(&mut doc, Box::new(ReplaceDocument::new(&next, dialect))).unwrap();
        }
        let all = LIVE.load(Ordering::Relaxed) - before;
        println!("  {:<44} {:>8.1} MB", "memoria de la página", mb(one));
        println!("  {:<44} {:>8.1} MB", "…con 20 cambios desde el código", mb(all));
        time("deshacer y rehacer uno", || {
            history.undo(&mut doc);
            history.redo(&mut doc);
        });
    }
}
