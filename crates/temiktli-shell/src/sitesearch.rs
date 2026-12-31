//! «Buscar en el sitio» con filtros: qué archivos entran según su tipo, qué parte de cada uno se
//! puede tocar (según `temiktli_core::tagsearch`) y la comprobación de que un reemplazo sigue
//! siendo sobre el texto en que se calculó.

use crate::eol;
use crate::filekind::{self, Lang};
use crate::pages::{Page, SiteReplace, replace_page_text};
use serde_json::{Value, json};
use temiktli_core::SiteEdit;
use temiktli_core::tagsearch::{Kind, Mode, SearchFilter, allowed, tag_search, text_hash, utf16_ranges};

/// Un archivo en el que buscar. `tab` es el de buscar en las pestañas.
pub(crate) struct Found {
    pub path: String,
    pub tab: Option<String>,
    pub text: String,
}

/// Un archivo de una búsqueda: con su texto, o por leer del disco.
pub(crate) enum Wanted {
    Text(Found),
    Disk { path: String, root: std::path::PathBuf },
}

/// El tamaño máximo de un archivo del disco en el que se busca.
const MAX_FILE: u64 = 1_000_000;

/// Los textos de `wanted`, en su orden, hasta sumar `max`, y cuántos quedan fuera (por eso, por su
/// tamaño o porque no se pueden leer).
pub(crate) fn read_wanted(wanted: Vec<Wanted>, max: usize) -> (Vec<Found>, usize) {
    let (mut files, mut total, mut skipped) = (Vec::new(), 0, 0);
    let mut wanted = wanted.into_iter();
    loop {
        // Por tandas: lo que no va a caber no llega a estar todo a la vez en memoria.
        let batch: Vec<Wanted> = wanted.by_ref().take(64).collect();
        if batch.is_empty() {
            return (files, skipped);
        }
        let read = crate::fileops::in_parallel(&batch, |w| match w {
            Wanted::Text(_) => None,
            Wanted::Disk { path, root } => crate::site::resolve_in_root(root, path)
                .filter(|abs| std::fs::metadata(abs).is_ok_and(|m| m.len() <= MAX_FILE))
                .and_then(|abs| crate::encoding::read(&abs).ok().flatten())
                // Como lo tendrá su pestaña si un reemplazo lo abre: las longitudes y las
                // posiciones que calcula el menú tienen que valer para ese texto.
                .map(|(raw, _)| crate::from_disk(&raw).0),
        });
        for (w, text) in batch.into_iter().zip(read) {
            let found = match w {
                Wanted::Text(found) => Some(found),
                Wanted::Disk { path, .. } => text.map(|text| Found { path, tab: None, text }),
            };
            match found {
                Some(f) if total + f.text.len() <= max => {
                    total += f.text.len();
                    files.push(f);
                }
                _ => skipped += 1,
            }
        }
    }
}

/// La respuesta al menú de una búsqueda sin filtros: el menú busca en los textos.
pub(crate) fn plain(files: Vec<Found>, skipped: usize, open: bool) -> String {
    let files: Vec<_> = files
        .into_iter()
        .map(|f| match f.tab {
            Some(tab) => json!({ "path": f.path, "tab": tab, "text": f.text }),
            None => json!({ "path": f.path, "text": f.text }),
        })
        .collect();
    json!({ "files": files, "skipped": skipped, "open": open }).to_string()
}

/// ¿Es una pestaña de página sin un nombre que lo diga («Sin título 1»)?
fn unnamed_page(path: &str, tab: Option<&str>) -> bool {
    filekind::of(path).is_none() && tab.is_some_and(|t| t.starts_with("p:"))
}

fn is_page_file(path: &str, tab: Option<&str>) -> bool {
    unnamed_page(path, tab) || filekind::of(path).is_some_and(|k| matches!(k.lang, Lang::Html | Lang::Php))
}

/// ¿Entra `path` en los tipos elegidos? Con filtro de etiqueta, solo las páginas.
pub(crate) fn includes(filter: &SearchFilter, path: &str, tab: Option<&str>) -> bool {
    if filter.tag.is_some() && !is_page_file(path, tab) {
        return false;
    }
    let lang = filekind::of(path).map(|k| k.lang);
    match filter.types.as_str() {
        "pages" => is_page_file(path, tab),
        "styles" => lang == Some(Lang::Css),
        "scripts" => lang == Some(Lang::Js),
        "ext" => {
            let ext = path.rsplit_once('.').map(|(_, e)| e).unwrap_or_default();
            filter
                .exts
                .split([',', ';', ' '])
                .map(|e| e.trim().trim_start_matches('*').trim_start_matches('.'))
                .any(|e| !e.is_empty() && e.eq_ignore_ascii_case(ext))
        }
        _ => true,
    }
}

/// La respuesta al menú de una búsqueda con filtros. Analiza cada página: va en otro hilo.
pub(crate) fn analyze(filter: &SearchFilter, files: Vec<Found>, skipped: usize, open: bool) -> String {
    let (mut out, mut server, mut locked, mut unread) = (Vec::new(), 0, 0, 0);
    for f in files {
        // Sin un tipo en el nombre solo llega una página sin guardar.
        let kind = if filekind::of(&f.path).is_none() { Kind::Html } else { Kind::of_path(&f.path) };
        let mut entry = json!({ "path": f.path });
        if let Some(tab) = &f.tab {
            entry["tab"] = json!(tab);
        }
        match &filter.tag {
            None => entry["ranges"] = json!(utf16_ranges(&f.text, &allowed(&f.text, kind))),
            Some(tag) => {
                let Some(found) = tag_search(&f.text, kind, tag) else {
                    unread += 1;
                    continue;
                };
                server += found.server;
                locked += found.locked;
                if tag.mode == Mode::Inside {
                    if found.scopes.is_empty() {
                        continue;
                    }
                    entry["ranges"] = json!(utf16_ranges(&f.text, &found.scopes));
                } else {
                    if found.hits.is_empty() {
                        continue;
                    }
                    entry["hits"] = json!(utf16_ranges(&f.text, &found.hits));
                    let at: Vec<_> = found.edits.iter().map(|e| e.range.clone()).collect();
                    let edits: Vec<Value> = utf16_ranges(&f.text, &at).iter().zip(&found.edits).map(|([a, b], e)| json!([a, b, e.with])).collect();
                    entry["edits"] = json!(edits);
                }
            }
        }
        entry["text"] = json!(f.text);
        out.push(entry);
    }
    json!({ "files": out, "skipped": skipped, "open": open, "filtered": filter.id, "server": server, "locked": locked, "unread": unread })
        .to_string()
}

/// ¿Es `raw` (el texto de un documento) el mismo sobre el que se calculó `edit`? Medir lo mismo
/// no basta: entre la vista previa y aplicar puede haber cambiado sin cambiar de largo.
pub(crate) fn same_text(edit: &SiteEdit, raw: &str) -> bool {
    edit.from_hash.is_none_or(|h| h == text_hash(&eol::view_text(raw)))
}

/// `replace_page_text`, solo si la página sigue como cuando se calculó el reemplazo.
pub(crate) fn replace_in_page(page: &mut Page, edit: &SiteEdit, step: &str) -> SiteReplace {
    if !same_text(edit, &page.doc.to_saved_html().html) {
        return SiteReplace::Stale;
    }
    replace_page_text(page, edit.from_len, &edit.text, step)
}

#[cfg(test)]
mod tests {
    use super::*;
    use temiktli_core::tagsearch::{Cond, TagFilter};

    fn types(types: &str, exts: &str) -> SearchFilter {
        SearchFilter { types: types.into(), exts: exts.into(), ..Default::default() }
    }

    #[test]
    fn files_are_chosen_by_type_or_extension() {
        let all = ["a.html", "a.php", "a.css", "a.scss", "a.js", "a.json", "A.ASPX"];
        let pick = |f: &SearchFilter| all.into_iter().filter(|p| includes(f, p, None)).collect::<Vec<_>>();
        assert_eq!(pick(&types("all", "")), all);
        assert_eq!(pick(&types("pages", "")), ["a.html", "a.php", "A.ASPX"]);
        assert_eq!(pick(&types("styles", "")), ["a.css", "a.scss"]);
        assert_eq!(pick(&types("scripts", "")), ["a.js"]);
        assert_eq!(pick(&types("ext", " .css, *.JSON;aspx ")), ["a.css", "a.json", "A.ASPX"]);
        assert_eq!(pick(&types("ext", "")), Vec::<&str>::new());
        let tag = TagFilter { mode: Mode::Tag, tag: "p".into(), cond: Cond::Any, attr: String::new(), value: String::new(), op: None };
        assert_eq!(pick(&SearchFilter { tag: Some(tag), ..types("all", "") }), ["a.html", "a.php", "A.ASPX"]);
        assert!(includes(&types("pages", ""), "Sin título 1", Some("p:3")));
    }

    #[test]
    fn the_answer_gives_positions_in_utf16_and_drops_files_without_hits() {
        let tag = TagFilter { mode: Mode::Inside, tag: "b".into(), cond: Cond::Any, attr: String::new(), value: String::new(), op: None };
        let filter = SearchFilter { id: 7, tag: Some(tag), ..Default::default() };
        let files = ["ñ<b>x</b>", "nada"].map(|t| Found { path: "a.html".into(), tab: None, text: t.into() });
        let v: Value = serde_json::from_str(&analyze(&filter, files.into(), 2, false)).unwrap();
        assert_eq!(v["filtered"], 7);
        assert_eq!(v["skipped"], 2);
        assert_eq!(v["files"].as_array().unwrap().len(), 1);
        assert_eq!(v["files"][0]["ranges"], json!([[4, 5]]));
    }

    #[test]
    fn a_change_of_the_same_length_is_not_replaced_over() {
        let edit = |hash| SiteEdit { path: "a.html".into(), from_len: 4, text: "x".into(), tab: None, from_hash: hash };
        assert!(same_text(&edit(None), "abcd"));
        assert!(same_text(&edit(Some(text_hash("a\nb"))), "a\r\nb"));
        assert!(!same_text(&edit(Some(text_hash("abcd"))), "abce"));
        let doc = temiktli_core::Document::parse("<p>uno</p>");
        let mut page = Page::new(1, doc, None, None, crate::encoding::FileEncoding::UTF8, eol::Eol::Lf);
        let old = SiteEdit { path: "a.html".into(), from_len: 10, text: "<p>dos</p>".into(), tab: None, from_hash: Some(text_hash("<p>UNO</p>")) };
        assert_eq!(replace_in_page(&mut page, &old, "step.replace_in_site"), SiteReplace::Stale);
        assert_eq!(page.doc.to_saved_html().html, "<p>uno</p>");
        let now = SiteEdit { from_hash: Some(text_hash("<p>uno</p>")), ..old };
        assert_eq!(replace_in_page(&mut page, &now, "step.replace_in_site"), SiteReplace::Done);
    }
}
