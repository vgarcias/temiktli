//! Temiktli, Fase 1: ventana tao con dos webviews hijos. El lienzo muestra la página
//! (proyección del DOM de Rust) y el panel ofrece Propiedades e Insertar. Toda
//! edición pasa por un `Command` y vuelve al lienzo como `Patch`.

// Sin consola en Windows al abrir la aplicación; en desarrollo (debug) se conserva para ver los logs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accent;
mod backups;
mod codecolors;
mod dropfile;
mod compare;
mod config;
mod connections;
mod disk;
mod encoding;
mod eol;
mod filekind;
mod fileops;
mod git;
mod pages;
mod pieces;
mod publish;
mod recovery;
mod recent;
mod relink;
mod sass;
mod saving;
mod site;
mod sitesearch;
mod snippets;
mod spell;
mod starters;
mod tabs;
mod tools;
mod transport;

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use disk::{DiskMark, DiskState};
use encoding::{FileEncoding, Unencodable};
use eol::{Eol, from_disk, lf};
use recent::Recent;
use tabs::PageId;
use rfd::{FileDialog, MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use tao::dpi::LogicalSize;
use tao::event::{ElementState, Event, MouseButton, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget};
use tao::window::{CursorIcon, Window, WindowBuilder};
use temiktli_core::table::TableOp;
use temiktli_core::assets::{self, AssetKind};
use temiktli_core::library;
use temiktli_core::markers;
use temiktli_core::plaintext;
use temiktli_core::prefs::Prefs;
use temiktli_core::richedit::{self, RichEdit, RichNode};
use temiktli_core::richpaste;
use temiktli_core::shortcuts;
use temiktli_core::template;
use temiktli_core::tagsearch::SearchFilter;
use temiktli_core::{
    Command, DeleteNode, Dialect, Document, FileEntry, FromWebview, History, InsertElement, MoveNode, NodeId, OpenCss,
    OutlineEdit, PanelState, Patch, ReplaceDocument, RuleView, SaveMode, SavedHtml, SelectionInfo, SetAttr, SetText, Sheet, SiteEdit, StepName, StyleSource,
    add_rule, CssStyle, remove_rule, set_selector, PageStyle, page_style, with_page_style,
    SourceIndex, Category, ContrastItem, FixAction, Issue, ReviewCounts, Severity, i18n,
    CssFlavor, FormatError, FormatProblem, SkipWhy, SkippedStyle,
    expand_abbreviation, parse_rules, rule_views_for, set_decl, t, tn, tnr, MAX_INNER_HTML,
};
use wry::dpi::{PhysicalPosition, PhysicalSize, Position, Size};
use wry::http::{Request, Response, header::CONTENT_TYPE};
use wry::{PageLoadEvent, Rect, WebView, WebViewBuilder};
use pages::*;
use saving::*;

/// Pide al lienzo el contraste de sus textos; responde con `Contrast`.
const MEASURE_CONTRAST: &str = "window.__tk && window.__tk.contrast()";

/// Documento nuevo: con el que arranca la aplicación, el de «Archivo → Nuevo → Página en blanco»
/// y el que queda al cerrar el archivo. Como las maquetas (`starters.rs`), lleva siempre
/// `lang="en"`, sea cual sea el idioma de la interfaz.
fn blank_html() -> String {
    "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<title></title>\n</head>\n<body>\n</body>\n</html>\n"
        .to_string()
}
const INJECT_JS: &str = include_str!("../assets/editor-inject.js");
/// Escribir y dar formato en el lienzo; va dentro de `editor-inject.js`, en su `const makeWriter`.
const RICHWRITE_JS: &str = include_str!("../assets/richwrite.js");
/// La regla de los atajos, una sola expresión de función: cada vista la recibe en `window.__keys` y el
/// lienzo en su `const keymap`, ya con la tabla y las teclas de las preferencias (`keymap_js`).
const KEYMAP_JS: &str = include_str!("../assets/keymap.js");
const I18N_JS: &str = include_str!("../assets/i18n.js");
const THEME_CSS: &str = include_str!("../assets/theme.css");
const PANEL_HTML_SRC: &str = include_str!("../assets/panel.html");
const TOOLBAR_HTML: &str = include_str!("../assets/toolbar.html");
const POPUP_HTML_SRC: &str = include_str!("../assets/popup.html");
const CODE_HTML: &str = include_str!("../assets/code.html");
const PREFS_HTML_SRC: &str = include_str!("../assets/prefs.html");
const HIGHLIGHT_JS: &str = include_str!("../assets/highlight.js");
const COMPLETE_JS: &str = include_str!("../assets/complete.js");
const FIND_JS: &str = include_str!("../assets/find.js");
const SITEFILTER_JS: &str = include_str!("../assets/sitefilter.js");
const CODEOPS_JS: &str = include_str!("../assets/codeops.js");
const FOLD_JS: &str = include_str!("../assets/fold.js");
const INVISIBLES_JS: &str = include_str!("../assets/invisibles.js");
const DROPFILE_JS: &str = include_str!("../assets/dropfile.js");
const CODEWIN_JS: &str = include_str!("../assets/codewin.js");
/// Qué palabras revisa el corrector (`window.spellWords`), en la vista de código y en el lienzo.
const SPELLWORDS_JS: &str = include_str!("../assets/spellwords.js");
const DOMTREE_JS: &str = include_str!("../assets/domtree.js");
/// Los campos por tipo de elemento de Propiedades (`window.propFields`).
const PROPFIELDS_JS: &str = include_str!("../assets/propfields.js");

/// La vista de código con coloreador y autocompletado incluidos (un solo documento, sin
/// cargas externas).
fn code_page(prefs: &Prefs) -> String {
    with_i18n(CODE_HTML, prefs)
        .replacen("/*HIGHLIGHT_JS*/", HIGHLIGHT_JS, 1)
        .replacen("/*COMPLETE_JS*/", COMPLETE_JS, 1)
        .replacen("/*FIND_JS*/", FIND_JS, 1)
        .replacen("/*CODEOPS_JS*/", CODEOPS_JS, 1)
        .replacen("/*FOLD_JS*/", FOLD_JS, 1)
        .replacen("/*CODEWIN_JS*/", CODEWIN_JS, 1)
        .replacen("/*INVISIBLES_JS*/", INVISIBLES_JS, 1)
        .replacen("/*DROPFILE_JS*/", DROPFILE_JS, 1)
        .replacen("/*SPELLWORDS_JS*/", SPELLWORDS_JS, 1)
}

/// El script que deja las preferencias a mano de la vista de código antes de que se pinte.
fn code_prefs_init(prefs: &Prefs) -> String {
    format!("window.__codePrefsInitial = {};", serde_json::to_string(prefs).expect("json"))
}

/// Los comandos de la vista de código, con el nombre que usan sus teclas y el menú Edición →
/// Código (la lógica está en `codeops.js`).
const CODE_COMMANDS: [&str; 12] = [
    "comment", "duplicate", "upper", "lower", "goto", "parent", "child", "balance", "fold", "unfold", "fold_all", "unfold_all",
];

/// El JS que ejecuta el comando `name` en la vista de código, o `None` si no es uno de los
/// suyos: lo que llega de una vista no se evalúa sin mirarlo.
fn code_command_js(name: &str) -> Option<String> {
    CODE_COMMANDS.contains(&name).then(|| format!("window.__code && window.__code.command(\"{name}\")"))
}

/// El texto de la barra de estado para un aviso de la vista de código (`CodeNotice`), o `None`
/// si no se conoce. Los da `toggleComment` de `codeops.js`: lo que se quería comentar ya lleva
/// un comentario, o mezcla HTML con parte de un bloque de CSS o de JS. `too_big`: el archivo pasa de
/// `PAIR_LIMIT` y se queda sin plegado ni pareja de etiquetas.
fn code_notice_key(notice: &str) -> Option<&'static str> {
    match notice {
        "comment_nested" => Some("status.comment_nested"),
        "comment_mixed" => Some("status.comment_mixed"),
        "comment_unsupported" => Some("status.comment_unsupported"),
        "too_big" => Some("status.code_too_big"),
        _ => None,
    }
}

/// El lenguaje de la pestaña activa de la vista de código, con el nombre que entienden las
/// vistas: el del tipo de su archivo o, sin pestaña activa, el del documento.
fn active_lang(active_file: Option<&str>) -> &'static str {
    active_file.map_or(filekind::Lang::Html, filekind::tab_lang).code()
}

/// El panel con la lógica del árbol DOM incluida (un solo documento, sin cargas externas).
fn panel_page(prefs: &Prefs) -> String {
    with_i18n(PANEL_HTML_SRC, prefs).replacen("/*DOMTREE_JS*/", DOMTREE_JS, 1).replacen("/*PROPFIELDS_JS*/", PROPFIELDS_JS, 1)
}

/// La barra de menús.
fn toolbar_page(prefs: &Prefs) -> String {
    with_i18n(TOOLBAR_HTML, prefs)
}

/// Los menús desplegables, con el motor de búsqueda y el catálogo de etiquetas incluidos
/// (los nombres de las categorías ya en el idioma activo).
fn popup_page(prefs: &Prefs) -> String {
    let categories = temiktli_core::tag_menu_json().to_string();
    // Las maquetas de «Nuevo»: su clave y su nombre en el idioma activo.
    let starters = serde_json::to_string(&starters::STARTERS.map(|(kind, name)| (kind, t(name)))).expect("json");
    with_i18n(POPUP_HTML_SRC, prefs)
        .replacen("/*FIND_JS*/", FIND_JS, 1)
        .replacen("/*SITEFILTER_JS*/", SITEFILTER_JS, 1)
        // Los marcadores llevan su valor vacío (`[]`): se sustituyen juntos.
        .replacen("/*TAGS_JSON*/[]", &categories, 1)
        .replacen("/*STARTERS_JSON*/[]", &starters, 1)
}

/// La ventana Preferencias.
fn prefs_page(prefs: &Prefs) -> String {
    with_i18n(PREFS_HTML_SRC, prefs).replacen("/*CODE_THEMES*/null", codecolors::THEMES_JSON, 1)
}

/// ¿Es esta la primera vez que se avisa? Marca la bandera: las siguientes veces, no.
fn first_warning(warned: &mut bool) -> bool {
    !std::mem::replace(warned, true)
}

/// La carpeta de los idiomas de archivo: `languages` dentro de la carpeta de datos (sin carpeta de
/// datos no hay idiomas externos).
fn languages_dir() -> Option<PathBuf> {
    config::data_dir().map(|d| d.join("languages"))
}

/// El idioma guardado en `config.json`, al arrancar: lo que se pasa a `resolve_language` y si
/// falta. Un código que ya no está disponible (su archivo se borró o se rompió) se trata como si
/// no hubiera idioma guardado; `config.json` no se reescribe, así que si el archivo vuelve, el
/// idioma vuelve. «system» (o un valor vacío) no es un idioma que pueda faltar.
fn startup_language(saved: Option<&str>, available: impl Fn(&str) -> bool) -> (Option<String>, bool) {
    match saved {
        Some(code) if !code.trim().is_empty() && code != "system" && !available(code) => (None, true),
        other => (other.map(str::to_string), false),
    }
}

/// El aviso de arranque sobre los idiomas de archivo: una sola línea con los archivos ignorados y
/// el idioma guardado que falta (`missing` = código guardado y nombre del idioma que se usa en su
/// lugar). Vacío si no hay nada que decir.
fn language_startup_notice(ignored: &[String], missing: Option<(&str, &str)>) -> String {
    let mut parts = Vec::new();
    if !ignored.is_empty() {
        parts.push(t!("status.languages_ignored", files = ignored.join(", ")));
    }
    if let Some((code, language)) = missing {
        parts.push(t!("status.language_missing", code = code, language = language));
    }
    parts.join(" ")
}

/// Cómo se pinta un aviso de la ventana Preferencias: `Ok` y `Info` no van en rojo (`Info` es un
/// «no hizo falta»); `Bad` sí.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NoticeKind {
    Ok,
    Info,
    Bad,
}

impl NoticeKind {
    /// Cómo llega a la página.
    fn as_str(self) -> &'static str {
        match self {
            NoticeKind::Ok => "ok",
            NoticeKind::Info => "info",
            NoticeKind::Bad => "bad",
        }
    }
}

/// Qué pasó al pedir la plantilla de un idioma.
#[derive(Debug)]
enum TemplateOutcome {
    Written(PathBuf),
    Exists(PathBuf),
    BadCode,
    Failed(String),
}

/// Escribe `dir/<code>.json` con la plantilla del idioma activo (`i18n::template`). Valida el
/// código con la regla de los idiomas de archivo y no toca un archivo que ya exista.
fn write_language_template(dir: &Path, code: &str, name: &str) -> TemplateOutcome {
    let code = code.trim();
    if !i18n::valid_code(code) {
        return TemplateOutcome::BadCode;
    }
    let path = dir.join(format!("{code}.json"));
    if path.exists() {
        return TemplateOutcome::Exists(path);
    }
    let name = if name.trim().is_empty() { code } else { name.trim() };
    if let Err(e) = std::fs::create_dir_all(dir) {
        return TemplateOutcome::Failed(e.to_string());
    }
    // `create_new`: si alguien lo creó entre la comprobación y la escritura, tampoco se pisa.
    let file = std::fs::OpenOptions::new().write(true).create_new(true).open(&path);
    match file {
        Ok(mut f) => match std::io::Write::write_all(&mut f, i18n::template(code, name).as_bytes()) {
            Ok(()) => TemplateOutcome::Written(path),
            Err(e) => TemplateOutcome::Failed(e.to_string()),
        },
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => TemplateOutcome::Exists(path),
        Err(e) => TemplateOutcome::Failed(e.to_string()),
    }
}

/// Lo que recibe la ventana Preferencias (`__prefs.update`): las preferencias, si hay dónde
/// guardarlas, el idioma elegido (que vive fuera de `Prefs`) y, con un acento corregido para que
/// se lea, los dos colores que se usan (`accent_colors`; si no, `null`). `code_base` son los colores del
/// código del tema elegido, antes de los cambiados a mano.
fn prefs_window_json(prefs: &Prefs, storage: bool, language: &str, languages_dir: bool) -> String {
    let accent_colors = prefs
        .accent
        .as_deref()
        .map(accent::accent_colors)
        .filter(|c| c.adjusted)
        .map(|c| serde_json::json!({ "light": c.light, "dark": c.dark }));
    let (light, dark) = codecolors::base(prefs);
    serde_json::json!({ "prefs": prefs, "code_base": { "light": light, "dark": dark }, "storage": storage, "language": language, "languages_dir": languages_dir, "accent_colors": accent_colors, "spell": spell::window_info() })
        .to_string()
}

/// Los textos del idioma activo (con el inglés debajo) incrustados en `i18n.js`.
fn i18n_js() -> String {
    I18N_JS.replacen("/*I18N_JSON*/{}", &i18n::flat_json(), 1)
}

/// Una página de webview con su `i18n.js` puesto en el marcador `/*I18N_JS*/` y los colores
/// compartidos (`theme.css`) en el marcador `/*THEME_CSS*/`. Delante del diccionario, en el mismo
/// `<script>` del `<head>`, lleva el tema y el acento de las preferencias (`accent::theme_js`): la
/// página nace ya con ellos y no parpadea. Detrás del diccionario van los atajos (`window.__keys`).
fn with_i18n(page: &str, prefs: &Prefs) -> String {
    let head = format!(
        "{}\n{}\nwindow.__keys = {};",
        accent::theme_js(prefs),
        i18n_js(),
        keymap_js(prefs)
    );
    page.replacen("/*THEME_CSS*/", THEME_CSS, 1).replacen("/*I18N_JS*/", &head, 1)
}

/// La tecla de cada orden con estas preferencias, en JSON.
fn keys_json(prefs: &Prefs) -> String {
    serde_json::to_string(&shortcuts::effective(&prefs.shortcuts, cfg!(target_os = "macos"))).expect("json")
}

/// La regla de los atajos (`keymap.js`) lista para usar.
fn keymap_js(prefs: &Prefs) -> String {
    format!("({KEYMAP_JS})({}, {}, {})", shortcuts::TABLE, cfg!(target_os = "macos"), keys_json(prefs))
}

/// El JS que cambia las teclas del lienzo ya cargado.
fn canvas_keys_js(prefs: &Prefs) -> String {
    format!("window.__tk && window.__tk.setKeys({})", keys_json(prefs))
}

/// El script del lienzo con sus (pocos) textos en el idioma activo y los atajos.
fn inject_js(prefs: &Prefs) -> String {
    let rules = serde_json::json!({ "blocks": richedit::BLOCKS, "inline": richedit::INLINE }).to_string();
    let script = INJECT_JS
        .replacen("/*RICHWRITE*/null", RICHWRITE_JS.trim_end(), 1)
        .replacen("/*WRITE_RULES*/null", &rules, 1)
        .replacen("/*I18N_JSON*/{}", &i18n::flat_json(), 1)
        .replacen("/*KEYMAP*/null", &keymap_js(prefs), 1);
    // El lector de palabras del corrector, delante. El `;` evita que su 'use strict' valga para todo.
    format!(";{SPELLWORDS_JS}\n{script}")
}


const PANEL_WIDTH_LOGICAL: f64 = 340.0;
/// Nombre del lienzo. Se sirve en la carpeta del documento dentro del sitio (p. ej.
/// `/Templates/__canvas.html` para una plantilla) para que sus rutas relativas funcionen.
const CANVAS_FILE: &str = "__canvas.html";

/// WebView2 expone los protocolos propios como `http://<nombre>.localhost`.
#[cfg(windows)]
const ORIGIN: &str = "http://tk.localhost";
#[cfg(not(windows))]
const ORIGIN: &str = "tk://localhost";


// ---------- Servidor del protocolo tk:// ----------

#[derive(Default)]
struct Shared {
    canvas_html: String,
    /// Raíz del sitio: único lugar desde el que se sirven recursos.
    site_root: Option<PathBuf>,
    /// Carpeta del documento dentro del sitio (`""` o `"Templates/"`): ahí se sirve el lienzo.
    canvas_dir: String,
    /// Hojas de estilo abiertas en la vista de código: lo que el lienzo debe ver aunque
    /// aún no estén guardadas. Clave: `site::file_key` del archivo.
    overrides: HashMap<PathBuf, String>,
}

type SharedRef = Arc<Mutex<Shared>>;

fn canvas_url(dir: &str, version: u32) -> String {
    format!("{ORIGIN}/{dir}{CANVAS_FILE}?v={version}")
}

/// La versión de una dirección de `canvas_url`.
fn url_version(url: &str) -> u32 {
    let query = url.split_once('?').map_or("", |(_, q)| q);
    query.split(['&', '#']).find_map(|p| p.strip_prefix("v=")).and_then(|v| v.parse().ok()).unwrap_or(0)
}

/// `true` si `url` es la de un lienzo (de la página que se edita o de una anterior), no la de otro
/// archivo del sitio ni la de otro servidor.
fn is_canvas_url(url: &str) -> bool {
    let path = url.strip_prefix(ORIGIN).unwrap_or_default().split(['?', '#']).next().unwrap_or_default();
    path.starts_with('/') && path.rsplit('/').next() == Some(CANVAS_FILE)
}

/// Adónde puede ir el lienzo. En Windows solo se pregunta por él, y no sale de la página que se
/// edita. En macOS y Linux se pregunta también por sus marcos, que pueden ser otros archivos del sitio.
fn canvas_may_go(url: &str) -> bool {
    if cfg!(windows) { is_canvas_url(url) } else { url.strip_prefix(ORIGIN).is_some_and(|rest| rest.starts_with('/')) }
}

/// Solo manda la página que se edita, no otra del sitio a la que haya ido ni lo que lleve en sus
/// marcos. (En Linux `url` es siempre la de la página, también si el mensaje sale de un marco: ahí lo
/// impiden `serve` y `canvas_may_go`.) Desde otra página solo vale pedir que se vuelva a la que se edita.
fn canvas_may_say(url: &str, msg: &Result<FromWebview, serde_json::Error>) -> bool {
    is_canvas_url(url)
        || matches!(msg, Ok(FromWebview::FromCanvas { msg, .. }) if matches!(**msg, FromWebview::CanvasSwapFailed))
}

/// Lo que pide el lienzo. Nada de lo que se le sirve ejecuta scripts, ni la página que se edita ni los
/// archivos que incluya (tampoco los manejadores en línea como onclick). El script del editor se
/// inyecta desde el host y no depende de la página.
fn serve(shared: &SharedRef, req: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let mut res = respond(shared, req);
    res.headers_mut().insert("Content-Security-Policy", wry::http::HeaderValue::from_static("script-src 'none'"));
    res
}

fn respond(shared: &SharedRef, req: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let path = percent_decode(req.uri().path());
    let shared = shared.lock().expect("estado compartido");

    if path.strip_prefix('/').and_then(|p| p.strip_suffix(CANVAS_FILE)) == Some(shared.canvas_dir.as_str()) {
        return Response::builder()
            .status(200)
            .header(CONTENT_TYPE, "text/html; charset=utf-8")
            .header("Cache-Control", "no-store")
            .body(Cow::Owned(shared.canvas_html.clone().into_bytes()))
            .expect("respuesta");
    }

    // Un archivo del sitio que se llame como el lienzo no puede pasar por él.
    if path.rsplit('/').next() == Some(CANVAS_FILE) {
        return Response::builder().status(404).body(Cow::Borrowed(&b"not found"[..])).expect("respuesta");
    }

    // Una ruta con unidad (`C:`) o barras invertidas no es del sitio: `join` la tomaría entera.
    // Solo una hoja de estilo puede venir de una pestaña (`sheet_overrides`): para lo demás no se
    // calcula la clave, que resuelve la ruta en disco con el estado compartido tomado.
    let wanted = from_site_root(&path);
    let override_key = (!shared.overrides.is_empty() && !wanted.contains([':', '\\']) && filekind::is_sheet(wanted))
        .then(|| shared.site_root.as_deref().map(|root| site::file_key(&root.join(wanted))))
        .flatten();
    if let Some(css) = override_key.and_then(|k| shared.overrides.get(&k)) {
        return Response::builder()
            .status(200)
            .header(CONTENT_TYPE, "text/css; charset=utf-8")
            .header("Cache-Control", "no-store")
            .body(Cow::Owned(css.clone().into_bytes()))
            .expect("respuesta");
    }

    match read_site_file(shared.site_root.as_deref(), &path) {
        Some((bytes, mime)) => Response::builder()
            .status(200)
            .header(CONTENT_TYPE, mime)
            .header("Cache-Control", "no-store")
            .body(Cow::Owned(bytes))
            .expect("respuesta"),
        None => Response::builder().status(404).body(Cow::Borrowed(&b"not found"[..])).expect("respuesta"),
    }
}

/// Ruta del sitio de una ruta pedida al lienzo. Un `~/` (raíz del sitio en las páginas de
/// servidor) llega como el segmento `/~/` de la ruta relativa de la página: vale lo que sigue a
/// su última aparición. El resultado pasa luego por la misma comprobación que cualquier ruta.
fn from_site_root(url_path: &str) -> &str {
    match url_path.rfind("/~/") {
        Some(p) => &url_path[p + 3..],
        None => url_path.trim_start_matches('/'),
    }
}

/// Lee un archivo del sitio. Rechaza cualquier ruta que, ya resuelta, salga de la raíz. Lo que se
/// sirve como UTF-8 se convierte desde la codificación de su archivo; si no se reconoce, va tal cual.
fn read_site_file(root: Option<&Path>, url_path: &str) -> Option<(Vec<u8>, &'static str)> {
    let full = site::resolve_in_root(root?, from_site_root(url_path))?;
    let (bytes, mime) = (std::fs::read(&full).ok()?, mime_for(&full));
    if mime.ends_with("charset=utf-8")
        && let Some((text, _)) = encoding::decode(&full.to_string_lossy(), &bytes)
    {
        return Some((text.into_bytes(), mime));
    }
    Some((bytes, mime))
}

fn mime_for(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("html" | "htm" | "dwt" | "lbi") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("woff") => "font/woff",
        Some("woff2") => "font/woff2",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Respuesta a `ExpandAbbreviation` para la vista de código: dónde empieza la abreviatura, su
/// expansión y dónde dejar el cursor dentro de ella, con las posiciones en unidades UTF-16
/// (las de JavaScript). `None` si no hay nada que expandir.
fn expansion_reply(before: &str, unit: &str) -> Option<serde_json::Value> {
    let e = expand_abbreviation(before, before.len(), unit)?;
    Some(serde_json::json!({
        "start": before[..e.start].encode_utf16().count(),
        "caret": e.text[..e.caret].encode_utf16().count(),
        "text": e.text,
    }))
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = std::str::from_utf8(&b[i + 1..i + 3]).ok();
            if let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Caracteres de código que enseña la vista previa del menú de fragmentos.
const PREVIEW_CHARS: usize = 400;

/// El código de un fragmento para la vista previa: las dos partes juntas, recortadas (con `…`
/// al final si no caben).
fn snippet_preview(before: &str, after: &str) -> String {
    let whole = format!("{before}{after}");
    if whole.chars().count() <= PREVIEW_CHARS {
        return whole;
    }
    whole.chars().take(PREVIEW_CHARS - 1).chain(['…']).collect()
}

fn kind_name(kind: pieces::Kind) -> &'static str {
    match kind {
        pieces::Kind::Html => "html",
        pieces::Kind::Head => "head",
        pieces::Kind::Code => "code",
        pieces::Kind::Region => "region",
    }
}

/// Un fragmento propio es `html` si envuelve (`after` no vacío, como las piezas de serie) o si
/// su texto tiene elementos; si no, solo va al código.
fn user_kind(s: &snippets::Snippet) -> pieces::Kind {
    if !s.after.is_empty() || temiktli_core::fragment_elements(&format!("{}{}", s.html, s.after), Dialect::Html) > 0 {
        pieces::Kind::Html
    } else {
        pieces::Kind::Code
    }
}

/// Lo que necesita el menú Snippets: las carpetas (`id` y nombre: las de serie en su orden y
/// luego las del usuario, «Mis snippets» la primera y las demás por orden alfabético) y cada
/// fragmento con su clave (el id de la pieza de serie, o `user:<n>` para el propio número `n`),
/// nombre, descripción, carpeta, tipo y una vista previa recortada. El código entero no viaja:
/// el menú devuelve la clave del que se elige (y pide el propio entero para editarlo).
fn snippet_menu(user: &[snippets::Snippet]) -> serde_json::Value {
    let mut folders: Vec<serde_json::Value> = pieces::SNIPPET_FOLDERS
        .iter()
        .map(|g| serde_json::json!({ "id": g, "name": pieces::group_name(g) }))
        .collect();
    // Las carpetas que solo cambian en mayúsculas son una: la primera forma en que se escribió.
    let mut spelled: Vec<&str> = Vec::new();
    let canonical: Vec<&str> = user
        .iter()
        .map(|s| {
            let f = s.folder.as_str();
            match spelled.iter().find(|o| o.to_lowercase() == f.to_lowercase()) {
                Some(&o) => o,
                None => {
                    spelled.push(f);
                    f
                }
            }
        })
        .collect();
    let mut own = spelled;
    own.sort_by_key(|f| (!f.is_empty(), f.to_lowercase()));
    for f in own.into_iter().filter(|f| !pieces::SNIPPET_FOLDERS.contains(f)) {
        let name = if f.is_empty() { t("menu.snippets.mine") } else { f.to_string() };
        folders.push(serde_json::json!({ "id": f, "name": name }));
    }
    let built_in = pieces::PIECES.iter().filter(|p| pieces::SNIPPET_FOLDERS.contains(&p.group)).map(|p| {
        let (before, after) = pieces::texts(p);
        serde_json::json!({
            "key": p.id, "name": pieces::name(p), "desc": pieces::desc(p).unwrap_or_default(), "folder": p.group,
            "kind": kind_name(p.kind), "preview": snippet_preview(&before, &after), "builtin": true,
        })
    });
    let mine = user.iter().zip(&canonical).enumerate().map(|(i, (s, folder))| {
        serde_json::json!({
            "key": format!("user:{i}"), "name": s.name, "desc": s.description, "folder": folder,
            "kind": kind_name(user_kind(s)), "preview": snippet_preview(&s.html, &s.after), "builtin": false,
        })
    });
    serde_json::json!({ "folders": folders, "items": built_in.chain(mine).collect::<Vec<_>>() })
}

/// Dos nombres de fragmento son el mismo si solo cambian en mayúsculas (también las no ASCII).
fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Guarda `s` entre los fragmentos propios: sustituye al número `index` si se edita o va al
/// final si es nuevo. Devuelve su número. Un nombre no se repite entre los propios (sin mirar
/// mayúsculas), salvo el del que se edita; `Err` es el aviso.
fn store_user_snippet(list: &mut Vec<snippets::Snippet>, index: Option<usize>, s: snippets::Snippet) -> Result<usize, String> {
    if index.is_some_and(|i| i >= list.len()) {
        return Err(t("status.snippet_gone"));
    }
    let taken = list.iter().enumerate().any(|(i, o)| Some(i) != index && same_name(&o.name, &s.name));
    if taken {
        return Err(t!("status.snippet_name_taken", name = s.name));
    }
    match index {
        Some(i) => {
            list[i] = s;
            Ok(i)
        }
        None if list.len() >= snippets::MAX_SNIPPETS => Err(t!("status.snippet_limit", max = snippets::MAX_SNIPPETS)),
        None => {
            list.push(s);
            Ok(list.len() - 1)
        }
    }
}

/// «Guardar la selección como fragmento» con el nombre `name` y el código `html`. Con el nombre
/// de uno propio sencillo lo sustituye (el código nuevo; carpeta y descripción se quedan) y
/// devuelve `true`; uno que envuelve no se pisa (sería perder su «después»). Si no existe, va al
/// final (`false`). `Err` es el aviso.
fn selection_as_snippet(list: &mut Vec<snippets::Snippet>, name: &str, html: String) -> Result<bool, String> {
    match list.iter().position(|s| same_name(&s.name, name)) {
        Some(i) if !list[i].after.is_empty() => Err(t!("status.snippet_wrap_taken", name = name)),
        Some(i) => {
            list[i].html = html;
            Ok(true)
        }
        None if list.len() >= snippets::MAX_SNIPPETS => Err(t!("status.snippet_limit", max = snippets::MAX_SNIPPETS)),
        None => {
            list.push(snippets::Snippet { name: name.to_string(), html, ..Default::default() });
            Ok(false)
        }
    }
}

/// La vista (`code` o `canvas`) que pasa a tener el foco con un mensaje `Focus { view }`, o
/// `None` si no cambia nada (la misma otra vez, o una que no cuenta): entonces no hay que
/// volver a mandar el estado.
fn focus_change(current: &str, view: &str) -> Option<&'static str> {
    let to = match view {
        "code" => "code",
        "canvas" => "canvas",
        _ => return None,
    };
    (to != current).then_some(to)
}

/// El número del fragmento propio de una clave `user:<n>`.
fn user_index(key: &str) -> Option<usize> {
    key.strip_prefix("user:")?.parse().ok()
}

/// La fecha `today` (`YYYY-MM-DD`) escrita con `pattern` (`{d}`, `{m}` y `{y}`, de
/// `content.date_format`). `None` si no es una fecha que exista.
fn format_date(today: &str, pattern: &str) -> Option<String> {
    let b = today.as_bytes();
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' || !digits(0..4) || !digits(5..7) || !digits(8..10) {
        return None;
    }
    let (y, m, d): (u32, u32, u32) = (today[..4].parse().ok()?, today[5..7].parse().ok()?, today[8..].parse().ok()?);
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if d == 0 || d > days {
        return None;
    }
    Some(pattern.replace("{d}", &today[8..]).replace("{m}", &today[5..7]).replace("{y}", &today[..4]))
}

/// Dónde va la próxima pieza: si solo se ve una de las dos vistas, en esa; si se ven las dos,
/// en la última que tuvo el foco (`last_focus`, de los mensajes `Focus`).
fn insert_where(arrangement: Arrangement, last_focus: &str) -> &'static str {
    match arrangement {
        Arrangement::CodeOnly => "code",
        Arrangement::CanvasOnly => "canvas",
        Arrangement::Below | Arrangement::Side if last_focus == "code" => "code",
        Arrangement::Below | Arrangement::Side => "canvas",
    }
}

// ---------- Panel Insertar: categorías y favoritos ----------

/// ¿Se puede marcar `id` como favorito? Las piezas del catálogo del panel y las etiquetas de
/// Comunes (`tag.<t>`, si el editor sabe crear `<t>`). Los fragmentos viven en su menú.
fn valid_favorite(id: &str) -> bool {
    match id.strip_prefix("tag.") {
        Some(tag) => temiktli_core::is_insertable(tag),
        None => pieces::find(id).is_some_and(pieces::is_catalog),
    }
}

/// ¿Es una categoría del panel Insertar? Comunes, un grupo del catálogo o Favoritos.
fn valid_category(category: &str) -> bool {
    category == "common" || category == "favorites" || pieces::CATALOG_GROUPS.contains(&category)
}

/// Los favoritos tras marcar (`on`) o desmarcar `id`: uno nuevo va al final y no se repite; uno
/// que no existe no entra.
fn toggle_favorite(favorites: &[String], id: &str, on: bool) -> Vec<String> {
    let mut out: Vec<String> = favorites.iter().filter(|f| f.as_str() != id).cloned().collect();
    if on && valid_favorite(id) {
        match favorites.iter().position(|f| f == id) {
            Some(at) => out.insert(at, id.to_string()),
            None => out.push(id.to_string()),
        }
    }
    out
}

/// Los favoritos que lee `config.json`: sin los que ya no existen ni los repetidos (queda la
/// primera aparición).
fn clean_favorites(favorites: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for f in favorites {
        if valid_favorite(&f) && !out.contains(&f) {
            out.push(f);
        }
    }
    out
}

/// Lo que necesita el panel Insertar para dibujarse: los grupos del catálogo, sus piezas (nombre,
/// descripción y tipo traducidos aquí), los favoritos que aún existen y la categoría elegida
/// (Comunes si no hay o ya no existe).
fn catalog_json(favorites: &[String], category: Option<&str>) -> serde_json::Value {
    let groups: Vec<_> = pieces::CATALOG_GROUPS
        .iter()
        .map(|g| serde_json::json!({ "id": g, "name": pieces::group_name(g) }))
        .collect();
    let list: Vec<_> = pieces::PIECES
        .iter()
        .filter(|p| pieces::is_catalog(p))
        .map(|p| {
            serde_json::json!({ "id": p.id, "group": p.group, "name": pieces::name(p), "desc": pieces::desc(p), "kind": kind_name(p.kind) })
        })
        .collect();
    let favorites: Vec<&String> = favorites.iter().filter(|f| valid_favorite(f)).collect();
    let category = category.filter(|c| valid_category(c)).unwrap_or("common");
    serde_json::json!({ "groups": groups, "pieces": list, "favorites": favorites, "category": category })
}

/// Una pieza lista para insertar: su nombre, de qué tipo es y su texto sin marcas, con la
/// posición del cursor (parte `"before"` o `"after"`, en unidades UTF-16 de esa parte).
#[derive(Debug)]
struct ReadyPiece {
    name: String,
    kind: pieces::Kind,
    before: String,
    after: String,
    caret: Option<(&'static str, usize)>,
}

#[derive(Debug, PartialEq)]
enum PieceError {
    /// No hay pieza (ni fragmento propio) con ese id.
    Unknown,
    /// La pieza lleva la fecha de hoy y `today` no es una fecha válida.
    BadDate,
}

/// Prepara la pieza `id` (o el fragmento propio `user:<n>` de `user`). Las marcas (`{date}` y
/// `|`) solo existen en las piezas del catálogo: en los fragmentos todo es código tal cual.
fn ready_piece(id: &str, user: &[snippets::Snippet], today: &str, date_pattern: &str) -> Result<ReadyPiece, PieceError> {
    if let Some(n) = user_index(id) {
        let s = user.get(n).ok_or(PieceError::Unknown)?;
        return Ok(ReadyPiece { name: s.name.clone(), kind: user_kind(s), before: s.html.clone(), after: s.after.clone(), caret: None });
    }
    let p = pieces::find(id).ok_or(PieceError::Unknown)?;
    let (mut before, mut after) = pieces::texts(p);
    let mut caret = None;
    if p.caret {
        if before.contains("{date}") || after.contains("{date}") {
            let date = format_date(today, date_pattern).ok_or(PieceError::BadDate)?;
            before = markers::fill_date(&before, &date);
            after = markers::fill_date(&after, &date);
        }
        let (b, at_before) = markers::split_caret(&before);
        let (a, at_after) = markers::split_caret(&after);
        caret = at_before.map(|at| ("before", at)).or_else(|| at_after.map(|at| ("after", at)));
        (before, after) = (b, a);
    }
    Ok(ReadyPiece { name: pieces::name(p), kind: p.kind, before, after, caret })
}

/// Cómo va una pieza de HTML en el árbol del documento.
#[derive(Debug)]
enum TreePlan {
    /// Ya envuelta: el documento nuevo y la posición estructural del elemento envuelto.
    Wrapped { html: String, key: Option<Vec<usize>> },
    /// Se pega `fragment` (con `elements` elementos) tras `target`, o al final si es el `<body>`.
    Paste { target: NodeId, fragment: String, elements: usize },
}

/// Qué hacer con una pieza de HTML en el lienzo con `selection` seleccionado. Si envuelve y hay
/// un elemento seleccionado (no `html`/`head`/`body`), lo rodea; si no, va como bloque tras la
/// selección (o al final del cuerpo). Una que envuelve sin elementos (solo comentarios de
/// plantilla) no tiene sentido sin algo que rodear. `Err` es el aviso para la barra de estado.
fn plan_in_tree(doc: &Document, selection: Option<NodeId>, piece: &ReadyPiece) -> Result<TreePlan, String> {
    let attached = selection.filter(|&id| doc.is_attached(id));
    let wrappable = attached.filter(|&id| !matches!(doc.tag(id).as_deref(), Some("html" | "head" | "body") | None));
    let whole = format!("{}{}", piece.before, piece.after);
    let elements = temiktli_core::fragment_elements(&whole, doc.dialect());
    if !piece.after.is_empty() {
        if let Some(target) = wrappable {
            let current = doc.to_saved_html().html;
            let html = doc.with_wrapped(&current, target, &piece.before, &piece.after).map_err(|e| format!("⚠ {e}"))?;
            let key = doc.structural_key(target).and_then(|k| wrapped_key(&k, &piece.before, &piece.after));
            return Ok(TreePlan::Wrapped { html, key });
        }
        if elements == 0 {
            return Err(t!("status.piece_needs_selection", name = piece.name));
        }
    }
    let target = attached.or_else(|| doc.find_tag("body")).ok_or_else(|| t("status.no_body"))?;
    Ok(TreePlan::Paste { target, fragment: whole, elements })
}

/// Dónde queda un elemento que estaba en `key` tras envolverlo con `before`/`after`: se mira
/// dónde cae un elemento de prueba puesto en su lugar entre los dos trozos, dentro de un cuerpo.
fn wrapped_key(key: &[usize], before: &str, after: &str) -> Option<Vec<usize>> {
    let probe = Document::parse(&format!(
        "<!DOCTYPE html><html><head></head><body>{before}<tk-probe></tk-probe>{after}</body></html>"
    ));
    // La clave de la prueba empieza por <html> y <body>: lo demás es su sitio dentro del trozo.
    let inner = probe.structural_key(probe.find_tag("tk-probe")?)?;
    let (first, rest) = inner.get(2..)?.split_first()?;
    let (last, parent) = key.split_last()?;
    let mut out = parent.to_vec();
    out.push(last + first);
    out.extend_from_slice(rest);
    Some(out)
}

/// El documento con una pieza del `<head>` al final de su `<head>`; `Err` (el aviso) si el
/// documento no tiene un `<head>` escrito.
fn head_with_piece(doc: &Document, piece: &ReadyPiece) -> Result<String, String> {
    site::insert_in_head(&doc.to_saved_html().html, &format!("{}{}", piece.before, piece.after))
        .ok_or_else(|| format!("⚠ {}", t("source.no_head")))
}

/// Aviso tras pedir que se abra la carpeta de copias. Abierta, lo dice: dejar la barra vacía
/// borraría sin decir nada un aviso anterior, quizá de un fallo.
fn opened_status(result: std::io::Result<()>) -> String {
    match result {
        Ok(()) => t("status.backups_opened"),
        Err(e) => t!("status.backups_open_failed", error = e),
    }
}

/// Lo que la vista previa añade al aviso del guardado: que se abrió en el navegador o por qué no.
fn preview_note(result: std::io::Result<()>) -> String {
    match result {
        Ok(()) => t("status.preview_opened"),
        Err(e) => t!("status.preview_failed", error = e),
    }
}

/// Dónde escribe Propiedades de página sus reglas: la primera hoja `.css` del sitio enlazada; si
/// no hay, el primer `<style>`. `None` si la página no tiene ninguna.
fn page_style_target(sources: &[StyleSource]) -> Option<&StyleSource> {
    sources.iter().find(|s| s.file.is_some()).or_else(|| sources.first())
}

/// Una `<table>` hecha de un CSV, lista para insertar.
#[derive(Debug)]
struct CsvTable {
    html: String,
    /// Cuántos elementos tiene `html`.
    elements: usize,
    rows: usize,
    cols: usize,
}

/// El contenido de un CSV o TSV (`tsv_name`: el archivo se llama `.tsv`) como `<table>` para
/// insertar. `Err` con el aviso si no se puede.
fn csv_table_fragment(bytes: &[u8], tsv_name: bool) -> Result<CsvTable, String> {
    use temiktli_core::csv;
    if bytes.len() as u64 > csv::MAX_CSV_BYTES {
        return Err(t("status.csv_too_big"));
    }
    let text = csv::decode_csv(bytes).ok_or_else(|| t("status.csv_not_utf8"))?;
    let rows = csv::parse_delimited(&text, csv::detect_separator(&text, tsv_name));
    let html = csv::table_html(&rows).ok_or_else(|| t("status.csv_empty"))?;
    let elements = temiktli_core::fragment_elements(&html, Dialect::Html);
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    Ok(CsvTable { html, elements, rows: rows.len(), cols })
}

/// Motivo de un archivo que «actualizar enlaces» no reescribió porque no se pudo copiar su
/// original: dice que fue la copia, no la escritura.
fn relink_copy_failed(error: String) -> String {
    t!("status.relink_backup_failed", error = error)
}

/// Las extensiones que ofrecen los diálogos Abrir y Guardar como: las páginas (`site::is_page`).
const PAGE_FILTER: [&str; 7] = ["html", "htm", template::TEMPLATE_EXT, library::LIBRARY_EXT, "aspx", "ascx", "master"];

/// Hasta dónde se cuentan las copias de antes al abrir el menú Archivo.
const BACKUPS_COUNT_ENTRIES: usize = 5_000;
const BACKUPS_COUNT_TIME: std::time::Duration = std::time::Duration::from_millis(200);

/// El texto de una página en disco, su codificación y la huella del archivo. Si no se puede leer o no se reconoce su
/// codificación, el aviso que lo explica.
fn read_page(path: &Path) -> Result<(String, FileEncoding, DiskMark), String> {
    let (read, mark) = disk::read(path).map_err(|e| t!("status.read_failed", error = e))?;
    let (text, encoding) = read.ok_or_else(|| t("status.file_unknown_encoding"))?;
    Ok((text, encoding, mark))
}

/// Ruta de `file` relativa a `root` (con `/`), si existe y está dentro. Ambas se canonicalizan:
/// la del panel viene de una raíz resuelta (`\\?\D:\…`) y la del documento no.
/// Raíz del sitio del documento `path` y su carpeta dentro de ella (`""`, o `"blog/"` con la
/// barra). Si el documento está dentro de la raíz actual `current_root`, esa se conserva: así
/// una página de una subcarpeta abierta desde el sitio sigue viendo sus recursos de arriba. Si
/// no, la raíz es la carpeta del documento; una plantilla (`.dwt`) guardada en `Templates/`, o un
/// elemento de biblioteca (`.lbi`) en `Library/`, pertenece al sitio de la carpeta de arriba.
fn site_layout(path: Option<&Path>, current_root: Option<&Path>) -> (Option<PathBuf>, String) {
    let Some(dir) = path.and_then(Path::parent) else { return (None, String::new()) };
    if let Some(root) = current_root
        && let Some(rel) = rel_dir_within(root, dir)
    {
        let folder = if rel.is_empty() { rel } else { format!("{rel}/") };
        return (Some(root.to_path_buf()), folder);
    }
    // La carpeta propia de ese tipo de archivo, si la tiene.
    let home = path.and_then(Path::extension).and_then(|e| {
        [(template::TEMPLATE_EXT, template::TEMPLATES_DIR), (library::LIBRARY_EXT, library::LIBRARY_DIR)]
            .into_iter()
            .find(|(ext, _)| e.eq_ignore_ascii_case(ext))
            .map(|(_, home)| home)
    });
    let folder = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match dir.parent() {
        Some(up) if home.is_some_and(|home| folder.eq_ignore_ascii_case(home)) => {
            (Some(up.to_path_buf()), format!("{folder}/"))
        }
        _ => (Some(dir.to_path_buf()), String::new()),
    }
}

/// La raíz del sitio para el documento `path`: la actual si el documento está dentro; si no, la
/// que ese archivo tenía en Recientes (si sigue dentro de ella); si no, la de `site_layout`.
fn pick_root(path: Option<&Path>, current_root: Option<&Path>, recent: &[Recent]) -> Option<PathBuf> {
    let holds = |root: &Path| path.and_then(Path::parent).is_some_and(|dir| rel_dir_within(root, dir).is_some());
    let root = match current_root {
        Some(root) if holds(root) => Some(root.to_path_buf()),
        _ => path.and_then(|p| recent::root_of(recent, p)).filter(|root| holds(root)),
    };
    site_layout(path, root.as_deref()).0
}

/// ¿Son la misma carpeta? (Rutas escritas de forma distinta, p. ej. `\\?\D:\…` y `D:\…`.)
fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Como `rel_within`, para un archivo que aún puede no existir (su carpeta sí).
fn rel_for_new(root: &Path, file: &Path) -> Option<String> {
    let name = file.file_name()?.to_string_lossy().into_owned();
    let parent = file.parent()?;
    if same_dir(parent, root) {
        return Some(name);
    }
    Some(format!("{}/{name}", rel_within(root, parent)?))
}

fn rel_within(root: &Path, file: &Path) -> Option<String> {
    let file = file.canonicalize().ok()?;
    let rel = file.strip_prefix(root.canonicalize().ok()?).ok()?;
    Some(rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"))
}

/// Una hoja de estilo del disco ya leída, con su fecha y su tamaño de entonces.
struct CachedSheet {
    stamp: Option<(Option<std::time::SystemTime>, u64)>,
    rel: String,
    rules: Vec<RuleView>,
}

/// Las clases de una página, ordenadas y sin repetir: las de los atributos `class` de sus
/// elementos (`doc`) y cada `.nombre` de los selectores de sus hojas (`selectors`), también
/// compuestos o con pseudoclases (`.a.b:hover` da `a` y `b`); no cuenta lo que va entre
/// corchetes ni entre comillas (`[href$=".pdf"]`).
fn page_classes(doc: impl Iterator<Item = String>, selectors: impl Iterator<Item = String>) -> Vec<String> {
    // Un token con comillas, llaves, paréntesis o `< > % = ;` es un resto de plantilla o de código.
    let plausible = |c: &str| !c.chars().any(|ch| "\"'{}()<>%=;".contains(ch));
    let mut out: std::collections::BTreeSet<String> =
        doc.flat_map(|c| c.split_whitespace().filter(|t| plausible(t)).map(str::to_string).collect::<Vec<_>>()).collect();
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_' || !c.is_ascii();
    // El nombre que empieza en `chars[from]`, con los escapes de CSS resueltos (`md\:flex` da
    // `md:flex`, `\31 0` da `10`), y cuántos caracteres ocupa.
    let read_name = |chars: &[char], from: usize| -> (String, usize) {
        let (mut name, mut i) = (String::new(), from);
        while i < chars.len() {
            let c = chars[i];
            if c == '\\' && i + 1 < chars.len() {
                let hex: String = chars[i + 1..].iter().take(6).take_while(|c| c.is_ascii_hexdigit()).collect();
                if hex.is_empty() {
                    name.push(chars[i + 1]);
                    i += 2;
                } else {
                    name.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
                    i += 1 + hex.len();
                    if chars.get(i) == Some(&' ') {
                        i += 1;
                    }
                }
            } else if ident(c) {
                name.push(c);
                i += 1;
            } else {
                break;
            }
        }
        (name, i - from)
    };
    for sel in selectors {
        let chars: Vec<char> = sel.chars().collect();
        let (mut i, mut depth, mut quote) = (0, 0usize, None::<char>);
        while i < chars.len() {
            let c = chars[i];
            match (quote, c) {
                (Some(q), _) if c == q => quote = None,
                (Some(_), _) => {}
                (None, '"' | '\'') => quote = Some(c),
                (None, '[') => depth += 1,
                (None, ']') => depth = depth.saturating_sub(1),
                // `.5em` no es una clase; `.\31 0` sí (empieza por un escape).
                (None, '.') if depth == 0 && chars.get(i + 1).is_some_and(|c| !c.is_ascii_digit()) => {
                    let (name, used) = read_name(&chars, i + 1);
                    if !name.is_empty() {
                        i += used;
                        out.insert(name);
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }
    out.into_iter().collect()
}

/// Si `after` cambia algo de lo que la plantilla fija en la página `before`, o la copia de un
/// elemento de biblioteca, el aviso que lo explica.
fn guard_locked(before: &str, after: &str) -> Result<(), String> {
    if template::changes_locked_text(before, after) {
        return Err(t("status.template_locked"));
    }
    match library::changed_item(before, after) {
        Some(file) => Err(t!("status.library_locked", file = file)),
        None => Ok(()),
    }
}

/// Una plantilla del sitio para el formulario de aplicarla: las regiones que pueden recibir el
/// contenido o por qué no vale.
#[derive(Debug, serde::Serialize)]
struct TemplateChoice {
    path: String,
    regions: Vec<String>,
    error: Option<String>,
}

/// ¿Es `rel` una plantilla de la carpeta de plantillas del sitio?
fn is_site_template(rel: &str) -> bool {
    let rel = rel.to_ascii_lowercase();
    rel.starts_with(&format!("{}/", template::TEMPLATES_DIR.to_ascii_lowercase())) && rel.ends_with(&format!(".{}", template::TEMPLATE_EXT))
}

/// ¿Se le puede aplicar una plantilla a `rel`? Es una página, y no de servidor, plantilla ni elemento.
fn takes_template(rel: &str) -> bool {
    let ext = Path::new(rel).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    site::is_page(rel) && !site::is_server_page(rel) && ![template::TEMPLATE_EXT, library::LIBRARY_EXT].contains(&ext.as_str())
}

/// El texto en disco de la plantilla `rel`, con `\n`, y su codificación.
fn read_template(root: &Path, rel: &str) -> Result<(String, FileEncoding), String> {
    let path = site::resolve_in_root(root, rel).filter(|_| is_site_template(rel)).ok_or_else(|| t!("status.cannot_open", path = rel))?;
    match encoding::read(&path) {
        Ok(Some((text, encoding))) => Ok((lf(&text), encoding)),
        Ok(None) => Err(t!("status.unknown_encoding", path = rel)),
        Err(e) => Err(t!("status.cannot_read", path = rel, error = e)),
    }
}

fn template_choices(root: &Path, page: Option<&str>) -> Vec<TemplateChoice> {
    let mut entries = Vec::new();
    fileops::walk_all(root, "", &mut entries);
    let mut list: Vec<TemplateChoice> = entries
        .into_iter()
        .filter(|(rel, is_dir)| !is_dir && is_site_template(rel))
        .map(|(path, _)| match read_template(root, &path).and_then(|(text, _)| temiktli_core::apply::targets(&text, page)) {
            Ok(regions) => TemplateChoice { path, regions, error: None },
            Err(why) => TemplateChoice { path, regions: Vec::new(), error: Some(why) },
        })
        .collect();
    list.sort_by_key(|c| c.path.to_ascii_lowercase());
    list
}

/// `page` (la página `page_rel` del sitio) con la plantilla `rel`, que se lee del disco, y su contenido
/// en `region`. Con `\n` en cada línea.
fn apply_template_text(root: &Path, rel: &str, page: &str, page_rel: &str, page_encoding: FileEncoding, region: &str) -> Result<temiktli_core::apply::Applied, String> {
    let (text, encoding) = read_template(root, rel)?;
    // La página declararía la codificación de la plantilla y se guardaría en la suya.
    if encoding.name() != page_encoding.name() {
        return Err(t!("template.apply_encoding", page = page_encoding.name(), template = encoding.name()));
    }
    let page = lf(page);
    let from_here = |text: &str, rel: &str| relink::rebase(text, relink::Kind::Html, rel, page_rel).0;
    let mut applied = temiktli_core::apply::apply(&from_here(&text, rel), &format!("/{rel}"), &page, region)?;
    // Lo que se escribió fuera de las regiones de la plantilla de ahora no pasa a la nueva.
    let old = template::template_of(&page).and_then(|from| {
        let from = from.trim_start_matches('/').to_string();
        Some(from_here(&read_template(root, &from).ok()?.0, &from))
    });
    applied.lost.extend(temiktli_core::apply::outside_text(old.as_deref(), &page));
    Ok(applied)
}

fn apply_template_step(doc: &Document, html: &str, rel: &str) -> Box<dyn Command> {
    Box::new(ReplaceDocument::new(html, doc.dialect()).named(StepName::new("step.apply_template").arg("file", rel)))
}

/// El nombre en el historial de una orden de Edición → Tabla: el mismo que en el menú.
fn table_step(op: TableOp) -> StepName {
    StepName::new(match op {
        TableOp::RowAbove => "menu.table.row_above",
        TableOp::RowBelow => "menu.table.row_below",
        TableOp::ColumnLeft => "menu.table.column_left",
        TableOp::ColumnRight => "menu.table.column_right",
        TableOp::DeleteRow => "menu.table.delete_row",
        TableOp::DeleteColumn => "menu.table.delete_column",
        TableOp::MergeRight => "menu.table.merge_right",
        TableOp::MergeDown => "menu.table.merge_down",
        TableOp::Split => "menu.table.split",
    })
}

fn detach_template_name(from: &str) -> StepName {
    StepName::new("step.detach_template").arg("file", from)
}

/// El paso que separa `doc` de su plantilla, y la ruta de esta. `None` si no sale de ninguna.
fn detach_template_step(doc: &Document) -> Option<(Box<dyn Command>, String)> {
    if doc.is_server() {
        return None;
    }
    let (new, from) = template::detach(&doc.to_saved_html().html)?;
    Some((Box::new(ReplaceDocument::new(&new, doc.dialect()).named(detach_template_name(&from))), from))
}

/// Por qué no puede pasar de `before` a `after` el texto de la pestaña `rel`: el de una página (una
/// puesta al día que no estaba abierta queda así) respeta lo mismo que abierta en el lienzo.
fn tab_refuses(rel: &str, before: &str, after: &str) -> Option<String> {
    let page = filekind::tab_lang(rel) == filekind::Lang::Html && !site::is_server_page(rel);
    page.then(|| guard_locked(before, after).err()).flatten()
}

/// Por qué no vale el resultado de una orden del diseño sobre un documento de servidor.
/// `editable` es el `design_editable()` del documento tras la orden.
fn server_refusal(before: &str, after: &SavedHtml, editable: bool) -> Option<String> {
    if !editable || after.mode != SaveMode::Preserved {
        // Guardar escribiría el texto anterior (o el diseño quedaría sin poder editarse).
        Some(t("status.server_edit_refused"))
    } else if temiktli_core::server::outside_regions(before) != temiktli_core::server::outside_regions(&after.html) {
        Some(t("status.server_outside_region"))
    } else {
        None
    }
}

/// Lo que se comprueba antes de una orden del diseño en una página de servidor.
#[derive(Clone, Copy, Debug)]
enum ServerCheck<'a> {
    /// Limpiar, Indentar, Reducir, plantilla, región, vista previa: no se ofrecen.
    Unavailable,
    /// Escribe en el `<head>`.
    NeedsHead,
    /// Escribe en el `<body>` (Añadir script).
    NeedsBody,
    /// Cambia el texto de ese elemento.
    Text(NodeId),
    /// Cambia (o quita) ese atributo.
    Attr(NodeId, &'a str, Option<&'a str>),
}

/// El aviso que impide la orden, o `None`. En un documento que no es de servidor, siempre `None`.
/// `saved` es el texto actual del documento (`to_saved_html().html`).
fn server_precheck(doc: &Document, saved: &str, check: ServerCheck) -> Option<String> {
    if !doc.is_server() {
        return None;
    }
    // ¿Está la etiqueta escrita en el texto? (Un control o una página de contenido no la tienen.)
    let written = |tag: &str| doc.find_tag(tag).is_some_and(|id| doc.tag_range(saved, id).is_some());
    match check {
        ServerCheck::Unavailable => Some(t("status.server_not_available")),
        ServerCheck::NeedsHead => (!written("head")).then(|| t("status.server_no_head")),
        ServerCheck::NeedsBody => (!written("body")).then(|| t("status.server_no_head")),
        // Un texto con código no se puede escribir como texto (`text` da `None`): se perdería.
        ServerCheck::Text(id) => {
            (doc.has_server_code(id) && doc.text(id).is_none()).then(|| t("status.server_text_has_code"))
        }
        ServerCheck::Attr(id, name, value) => {
            if doc.attr_has_server_code(id, &name.to_ascii_lowercase()) {
                Some(t!("status.server_attr_has_code", name = name))
            } else if value.is_some_and(temiktli_core::server::has_code) {
                Some(t("status.server_code_in_value"))
            } else {
                None
            }
        }
    }
}

/// ¿Lleva `fragment` código de servidor (bloques o controles), leído como página de servidor?
fn fragment_has_server_code(fragment: &str) -> bool {
    let doc = Document::parse_in(fragment, Dialect::Server);
    doc.find_tag("html").is_some_and(|html| doc.has_server_code(html))
}

/// Como `rel_within`, para una carpeta: `""` si es la propia raíz.
fn rel_dir_within(root: &Path, dir: &Path) -> Option<String> {
    if same_dir(root, dir) {
        return Some(String::new());
    }
    rel_within(root, dir)
}

/// Pregunta «Aceptar / Cancelar» con aviso; `true` si el usuario acepta.
fn confirm(title: &str, text: String) -> bool {
    MessageDialog::new()
        .set_level(MessageLevel::Warning)
        .set_title(title)
        .set_description(text)
        .set_buttons(MessageButtons::OkCancel)
        .show()
        == MessageDialogResult::Ok
}

/// «2,0 KB → 1,0 KB (-50 %)»: cuánto ocupaba el HTML y cuánto ocupa ahora.
fn size_summary(before: usize, after: usize) -> String {
    let size = |n: usize| {
        if n < 1024 {
            t!("units.bytes", n = n)
        } else {
            let kb = format!("{:.1}", n as f64 / 1024.0).replace('.', &i18n::decimal_separator());
            t!("units.kilobytes", n = kb)
        }
    };
    let change = if before == after || before == 0 {
        t("units.size_unchanged")
    } else {
        let pct = ((after as f64 - before as f64) / before as f64 * 100.0).round() as i64;
        t!("units.percent", sign = if pct > 0 { "+" } else { "" }, pct = pct)
    };
    t!("units.size_change", before = size(before), after = size(after), change = change)
}

/// Texto del diálogo de borrado: qué va a la Papelera, qué enlaces se rompen y qué se pierde.
fn delete_summary(rel: &str, is_dir: bool, im: &fileops::Impact, dirty_tabs: usize, pages: usize) -> String {
    let mut s = if is_dir {
        t!("dialog.delete_folder", path = rel, files = tn("units.file", im.files), folders = tn("units.folder", im.dirs))
    } else {
        t!("dialog.delete_file", path = rel)
    };
    s.push_str(&t("dialog.delete_recoverable"));
    if !im.referrers.is_empty() {
        let links: usize = im.referrers.iter().map(|r| r.links).sum();
        s.push_str(&t!("dialog.delete_breaks", links = tn("units.link", links), files = tn("units.file", im.referrers.len())));
        s.push_str(&referrer_lines(&im.referrers));
    }
    if im.not_checked > 0 {
        s.push_str(&t!("dialog.delete_unchecked", files = tn("units.file", im.not_checked)));
    }
    if dirty_tabs > 0 {
        s.push_str(&tnr("dialog.delete_dirty", dirty_tabs, &[("sheets", &tn("units.sheet", dirty_tabs))]));
    }
    s.push_str(&pages_unbound_note(pages));
    s
}

/// Lo que añaden los diálogos de borrar y de reemplazar cuando hay páginas abiertas dentro: no se
/// cierran, se quedan sin archivo y con sus cambios.
fn pages_unbound_note(pages: usize) -> String {
    if pages == 0 {
        return String::new();
    }
    tnr("dialog.pages_unbound", pages, &[("pages", &tn("units.page", pages))])
}

/// El estado en JSON para el panel y para la barra y los menús. A estos no les va lo que solo
/// pinta el panel (el árbol, los archivos y las clases): en una página grande el árbol son megas,
/// y mandarlo tres veces dejaba la ventana parada.
fn state_jsons(mut state: PanelState) -> (String, String) {
    let panel = serde_json::to_string(&state).expect("json");
    if state.outline.is_none() && state.files.is_none() && state.classes.is_none() {
        let bars = panel.clone();
        return (panel, bars);
    }
    (state.outline, state.files, state.classes) = (None, None, None);
    let bars = serde_json::to_string(&state).expect("json");
    (panel, bars)
}

/// Los nombres del Historial que viajan en `PanelState`: solo si cambiaron desde lo último
/// enviado (`sent`); si no, `None` y el panel conserva los que tiene. El historial no tiene
/// límite: mandarlo entero en cada actualización no sale gratis.
type SentNames = Option<(Vec<String>, Vec<String>)>;
fn names_to_send(sent: &mut SentNames, undo: Vec<String>, redo: Vec<String>) -> (Option<Vec<String>>, Option<Vec<String>>) {
    if matches!(sent, Some((u, r)) if *u == undo && *r == redo) {
        return (None, None);
    }
    *sent = Some((undo.clone(), redo.clone()));
    (Some(undo), Some(redo))
}

/// Respuesta al panel mientras se arrastra en el árbol DOM (`dropState`): si se puede soltar
/// `place` de `target` y, si no, por qué. Repite la fila (`target`, `place`) a la que contesta.
fn tree_drop_reply(check: Result<(NodeId, usize), String>, target: NodeId, place: &str) -> serde_json::Value {
    let (ok, why) = match check {
        Ok(_) => (true, None),
        Err(why) => (false, Some(why)),
    };
    serde_json::json!({ "ok": ok, "why": why, "target": target, "place": place })
}

/// Nueva ruta de un archivo abierto (`open`) cuando se renombra `old` a `new`: él mismo o una
/// carpeta que lo contiene. `None` si el renombrado no le afecta.
fn rename_open_path(open: &str, old: &str, new: &str, is_dir: bool) -> Option<String> {
    relink::points_into(open, old, is_dir).then(|| format!("{new}{}", open.get(old.len()..).unwrap_or("")))
}

/// La ruta en el sitio `root` del archivo del búfer `c`, o `None` si es de otro sitio. `c.rel` es
/// la del sitio con el que se abrió (solo para mostrar): vale si en `root` es el mismo archivo; si
/// no, sale de su clave, con las mayúsculas de su ruta. El archivo puede no existir aún.
fn buffer_rel(root: &Path, c: &TextBuf) -> Option<String> {
    if site::file_key(&root.join(&c.rel)) == c.key {
        return Some(c.rel.clone());
    }
    let names = |p: &Path| p.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>();
    let inside = names(c.key.strip_prefix(site::file_key(root)).ok()?);
    let abs = names(&c.abs);
    let rel = inside.join("/");
    let shown = abs[abs.len().saturating_sub(inside.len())..].join("/");
    Some(if site::rel_key(&shown) == site::rel_key(&rel) { shown } else { rel })
}

/// Los búferes que el árbol de Archivos marca como abiertos: los del sitio que enseña (`root`).
fn open_list(files: &[TextBuf], root: Option<&Path>) -> Vec<OpenCss> {
    let Some(root) = root else { return Vec::new() };
    files.iter().filter_map(|c| Some(OpenCss { path: buffer_rel(root, c)?, dirty: c.dirty() })).collect()
}

/// Un búfer del sitio en el que se renombra: su clave y su ruta en el sitio, antes y después (las
/// mismas si el renombrado no le afecta).
#[derive(Debug, PartialEq, Eq)]
struct BufferMove {
    was: PathBuf,
    key: PathBuf,
    old: String,
    now: String,
}

/// Lleva a su ruta nueva los búferes afectados por renombrar `from` a `to` (ya hecho en el disco).
/// `rels`: la clave y la ruta en el sitio de cada búfer suyo, de antes de renombrar (`buffer_rel`).
/// Los búferes de otros sitios, que no están en `rels`, no se tocan ni salen en el resultado.
fn move_buffers(files: &mut [TextBuf], root: &Path, rels: &[(PathBuf, String)], (from, to): (&str, &str), is_dir: bool) -> Vec<BufferMove> {
    let mut moves = Vec::new();
    for c in files {
        let Some((_, old)) = rels.iter().find(|(key, _)| *key == c.key) else { continue };
        let was = c.key.clone();
        let now = match rename_open_path(old, from, to, is_dir) {
            Some(new) => {
                if let Some(abs) = site::resolve_in_root(root, &new) {
                    c.abs = abs;
                }
                c.key = site::file_key(&root.join(&new));
                c.rel = new.clone();
                new
            }
            None => old.clone(),
        };
        moves.push(BufferMove { was, key: c.key.clone(), old: old.clone(), now });
    }
    moves
}

/// Reajusta los enlaces de una pestaña abierta cuando se renombra `from` a `to` (un archivo, o
/// una carpeta si `is_dir`), leyéndola como lo que es: una hoja de estilo o una página.
/// `old_rel` y `new_rel` son la ruta de la pestaña antes y después del renombrado. `None` si su
/// tipo no lleva enlaces que el editor entienda (un `.js`, un `.svg`: no se tocan) o si ninguno
/// cambió; si no, el texto nuevo y cuántos enlaces cambió.
fn retarget_tab(text: &str, old_rel: &str, new_rel: &str, from: &str, to: &str, is_dir: bool, folders: relink::Folders) -> Option<(String, usize)> {
    let kind = relink::kind_of(new_rel)?;
    let (new_text, n) = relink::retarget(text, kind, old_rel, new_rel, from, to, is_dir, folders);
    (n > 0).then_some((new_text, n))
}

/// Lo que «actualizar enlaces» no reescribe en disco: lo abierto (los búferes y todas las
/// páginas, por su ruta en el sitio ya renombrada), que se actualiza en memoria.
fn relink_skip(buffers: Vec<String>, pages: Vec<String>) -> Vec<String> {
    let mut skip = buffers;
    skip.extend(pages);
    skip
}

/// Cómo está un archivo de la fila de enlazados.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Linked {
    /// Existe en el sitio: un clic lo abre.
    Opens,
    /// No existe: en rojo y sin acción.
    Missing,
    /// Fuera de la carpeta del sitio: no se abre como pestaña (en rojo y sin acción, con su motivo).
    Outside,
}

/// Los enlazados de una página (sus `names`, en orden): el texto escrito, la ruta absoluta (contra
/// `links`; lo que no es del sitio, contra la carpeta de la página `dir`) y cómo está. El mismo
/// archivo escrito de dos maneras sale una vez (`site::file_key`). Lo que sale de la raíz del
/// sitio no se puede abrir como pestaña.
fn linked_entries(
    names: Vec<String>,
    links: &relink::LinkBase,
    root: &Path,
    dir: &Path,
    is_file: impl Fn(&Path) -> bool,
) -> Vec<(String, PathBuf, Linked)> {
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for name in names {
        let (abs, inside) = match links.resolve(&name) {
            Some(rel) => (rel.split('/').fold(root.to_path_buf(), |p, seg| p.join(seg)), true),
            None => (dir.join(&name), false),
        };
        let key = site::file_key(&abs);
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        let state = match (inside, is_file(&abs)) {
            (true, true) => Linked::Opens,
            (false, true) => Linked::Outside,
            (_, false) => Linked::Missing,
        };
        out.push((name, abs, state));
    }
    out
}

/// Texto del diálogo «¿Reemplazar?»: avisa de las pestañas abiertas con cambios sin guardar que
/// se cerrarían con lo reemplazado.
fn replace_text(plan: &fileops::RenamePlan, dirty_tabs: usize, pages: usize) -> String {
    let what = t(if plan.exists_is_dir { "dialog.replace_what_folder" } else { "dialog.replace_what_file" });
    let mut s = t!("dialog.replace_text", what = what, path = plan.to_rel);
    if dirty_tabs > 0 {
        s.push_str(&tnr("dialog.replace_dirty", dirty_tabs, &[("sheets", &tn("units.sheet", dirty_tabs))]));
    }
    s.push_str(&pages_unbound_note(pages));
    s
}

/// Aviso cuando nadie enlaza (que sepamos) pero hay archivos que no se pudieron revisar.
fn unchecked_text(plan: &fileops::RenamePlan, not_checked: usize) -> String {
    t!("dialog.rename_only_unchecked", from = plan.from_rel, to = plan.to_rel, unchecked = tn("units.unchecked", not_checked))
}

/// La clave (`site::file_key`) de un archivo cuando la de `old` pasa a ser `new`: él mismo o,
/// si `is_dir`, algo de dentro de esa carpeta. `None` si el cambio no le afecta.
fn rename_key(key: &Path, old: &Path, new: &Path, is_dir: bool) -> Option<PathBuf> {
    if key == old {
        Some(new.to_path_buf())
    } else if is_dir {
        key.strip_prefix(old).ok().map(|rest| new.join(rest))
    } else {
        None
    }
}

/// ¿Es la clave `key` la de `base` o, si `base` es una carpeta (`is_dir`), la de algo de dentro?
fn key_within(key: &Path, base: &Path, is_dir: bool) -> bool {
    key == base || (is_dir && key.starts_with(base))
}

/// Actualiza el archivo de los pasos de deshacer/rehacer tras renombrar `from` a `to` (rutas
/// relativas, y sus claves), y la ruta que nombran (`file`) para el Historial. Los pasos de archivos
/// de otro sitio (fuera de `root_key`) no cambian: su ruta puede ser igual, pero es otro archivo.
fn remap_steps(steps: &mut [Step], (from, to): (&str, &str), (from_key, to_key): (&Path, &Path), root_key: &Path, is_dir: bool) {
    for step in steps {
        if let Step::Text(edit) = step {
            if !edit.file.starts_with(root_key) {
                continue;
            }
            if let Some(new_key) = rename_key(&edit.file, from_key, to_key, is_dir) {
                edit.file = new_key;
            }
            for (_, value) in edit.name.args.iter_mut().filter(|(key, _)| key == "file") {
                if let Some(new_value) = rename_open_path(value, from, to, is_dir) {
                    *value = new_value;
                }
            }
        }
    }
}

/// Texto del diálogo de renombrado cuando otros archivos enlazan al elemento. Los botones
/// son los estándar de Windows (Sí / No / Cancelar), así que el texto dice qué hace cada uno.
fn rename_summary(plan: &fileops::RenamePlan, im: &fileops::Impact) -> String {
    let what = t(if plan.is_dir { "dialog.rename_what_folder" } else { "dialog.rename_what_file" });
    let mut s = t!("dialog.rename_question", what = what, from = plan.from_rel, to = plan.to_rel);
    let links: usize = im.referrers.iter().map(|r| r.links).sum();
    s.push_str(&t!("dialog.rename_links", links = tn("units.link", links), files = tn("units.file", im.referrers.len())));
    s.push_str(&referrer_lines(&im.referrers));
    if im.not_checked > 0 {
        s.push_str(&t!("dialog.rename_unchecked", unchecked = tn("units.unchecked", im.not_checked)));
    }
    s.push_str(&t("dialog.rename_buttons"));
    s
}

/// Líneas « • archivo (n)» de los primeros archivos que enlazan, y cuántos más hay.
fn referrer_lines(referrers: &[fileops::Referrer]) -> String {
    const MAX_LISTED: usize = 8;
    let mut s = String::new();
    for r in referrers.iter().take(MAX_LISTED) {
        s.push_str(&t!("dialog.referrer_line", file = r.rel, links = r.links));
    }
    if referrers.len() > MAX_LISTED {
        s.push_str(&t!("dialog.referrer_more", n = referrers.len() - MAX_LISTED));
    }
    s
}

// ---------- Aplicación ----------

/// El texto `page` de la página `page_rel` con las copias del elemento de biblioteca `item_rel` al
/// día de su archivo (`lbi`): sus enlaces, vistos desde la página, y el fin de línea de ella. `None`
/// si no hay ninguna copia o ya lo estaban.
fn library_update(page: &str, page_rel: &str, lbi: &str, item_rel: &str, folders: relink::Folders) -> Option<String> {
    library::update(page, item_rel, &library_content(page, page_rel, lbi, item_rel, folders))
}

/// Una copia del elemento de biblioteca `item_rel` (`lbi`, el texto de su archivo) lista para
/// insertar en `page`, con sus marcas. `None` si es una página entera, si contiene otro (o marcas
/// sueltas) o si su ruta no cabe en una marca.
fn library_copy(page: &str, page_rel: &str, lbi: &str, item_rel: &str, folders: relink::Folders) -> Option<String> {
    if !library::is_fragment(lbi) {
        return None;
    }
    let copy = library::wrap(&library_content(page, page_rel, lbi, item_rel, folders), &format!("/{item_rel}"));
    let found = library::items(&copy);
    (found.len() == 1 && found[0].outer == (0..copy.len())).then_some(copy)
}

/// El trozo `range` de la página `html` (`page_rel`) hecho elemento de biblioteca (`item_rel`): la
/// página con sus marcas alrededor y el texto del archivo, que declara la codificación `charset`.
/// `None` si no vale: contiene marcas de plantilla, toca otro elemento o suelto pierde etiquetas
/// (una fila sin su tabla).
fn make_library_item(html: &str, range: std::ops::Range<usize>, page_rel: &str, item_rel: &str, charset: &str, folders: relink::Folders) -> Option<(String, String)> {
    let content = html.get(range.clone())?;
    let touches = library::items(html).iter().any(|i| i.outer.start < range.end && range.start < i.outer.end);
    let template_marks = content.split("<!--").skip(1).any(|c| ["Template", "Instance"].iter().any(|w| c.trim_start().starts_with(w)));
    if touches || template_marks {
        return None;
    }
    let moved = relink::rebase(content, relink::Kind::Html, &relink::base_of(html, page_rel, folders), item_rel).0;
    let eol = eol::eol_of(html);
    let file = format!("<meta charset=\"{}\">{}{moved}", charset.to_ascii_lowercase(), eol::to_disk("\n", eol));
    // Tal como quedará en una página: si el analizador pierde algo, ni se abriría bien ni se vería.
    if !temiktli_core::keeps_every_tag(content) {
        return None;
    }
    let page = [&html[..range.start], &library::wrap(content, &format!("/{item_rel}")), &html[range.end..]].concat();
    Some((page, file))
}

/// Lo que el elemento de biblioteca `item_rel` (`lbi`, el texto de su archivo) pone en `page`.
fn library_content(page: &str, page_rel: &str, lbi: &str, item_rel: &str, folders: relink::Folders) -> String {
    let body = library::body_of(lbi);
    let content = relink::rebase(body, relink::Kind::Html, item_rel, &relink::base_of(page, page_rel, folders)).0;
    eol::to_disk(&lf(&content), eol::eol_of(page))
}

/// ¿Es una plantilla (`.dwt`) el archivo de la página?
fn is_template_page(page: &Page) -> bool {
    page.path.as_deref().and_then(Path::extension).is_some_and(|e| e.eq_ignore_ascii_case(template::TEMPLATE_EXT))
}

/// Páginas abiertas, por id, con su ruta en el sitio.
type PageRels = Vec<(PageId, String)>;

/// ¿Es un elemento de biblioteca (`.lbi`)?
fn is_library_item(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(library::LIBRARY_EXT))
}

struct App {
    /// Las copias de lo que está sin guardar, y lo que dejaron otros.
    recovery: recovery::Recovery,
    /// La ventana principal, dueña de las preguntas que no dejan seguir escribiendo detrás.
    window: std::rc::Rc<Window>,
    /// La página activa (la que muestra el lienzo).
    page: Page,
    /// Las demás páginas abiertas, inactivas. Cambiar de página es un `mem::swap` con `page`.
    pages: Vec<Page>,
    /// La última página de relleno que dejó el lienzo al abrirse otra: no está abierta, pero lo
    /// tecleado en ella justo antes puede llegar después (`pages::with_late_page`).
    retired_filler: Option<Page>,
    /// La fila de pestañas: páginas y archivos, en orden de apertura, y cuál está activa.
    tabs: tabs::TabRow,
    /// El id de la próxima página que se abra o se cree.
    next_page_id: PageId,
    /// Desplazamiento y cursor que la vista de código debe reponer con el próximo texto que
    /// reciba (al volver a una página).
    code_view_restore: Option<String>,
    status: String,
    /// El bucle de eventos, para lo que se calcula en otro hilo (`review_site`).
    proxy: EventLoopProxy<FromWebview>,
    /// La última revisión del sitio pedida: el resultado de una anterior ya no se enseña.
    site_review_run: u64,
    /// La última búsqueda en el sitio: un análisis de otra anterior se descarta.
    site_search_run: u64,
    /// Mientras se reabre la sesión, el lienzo espera a la última página (`restore_session`): si
    /// alguna ha llegado ya a `enter_page`. `None`: no se está reabriendo.
    canvas_held: Option<bool>,
    /// La última petición de los recursos del sitio, igual.
    site_assets_run: u64,
    /// Las reglas de las hojas enlazadas que no están en una pestaña, para no leerlas en cada
    /// mensaje (`all_rule_views`).
    sheet_cache: std::cell::RefCell<HashMap<PathBuf, CachedSheet>>,
    /// La carpeta de lo último comprobado en Revisión → Todo el sitio (`None`: nada a la vista).
    site_checked: Option<Option<PathBuf>>,
    /// Cuántos avisos se han dado (ver `PanelState::status_seq`).
    status_seq: u64,
    shared: SharedRef,
    load_version: u32,
    /// La de la primera carga desde que la página actual llegó al lienzo: lo que venga de una
    /// anterior es de otra página.
    canvas_since: u32,
    /// Lo que el lienzo tiene fuera del `<body>`, con su carpeta (`canvas_frame`).
    canvas_frame: Option<String>,
    /// La última carga del lienzo ya terminó: puede cambiar el cuerpo sin recargarse.
    canvas_ready: bool,
    /// Lo que se está guardando a mitad de escribir: el lienzo sigue en esos bloques.
    keep_writing: Option<RichEdit>,
    /// Ancho lógico del lienzo para probar diseño responsivo (`None` = todo el espacio).
    viewport: Option<u32>,
    /// "system" | "light" | "dark": el `prefers-color-scheme` que ve la página.
    theme: String,
    /// Idioma elegido en el menú ("system" o un código), para marcarlo; el activo ya está
    /// cargado en `i18n` y solo cambia al reiniciar.
    language: String,
    /// Dónde se guarda `config.json`; `None` si no hay carpeta de datos.
    config_path: Option<PathBuf>,
    /// Archivos recientes tal como se mostraron por última vez (`OpenRecent` usa sus posiciones).
    recent: Vec<Recent>,
    /// Se arrancó sin documento que abrir: en cuanto cargue la vista de menús, la pantalla de inicio.
    start_pending: bool,
    /// La sesión tal como está en `config.json` (o se escribió la última vez): `save_session` solo
    /// escribe si la fila de pestañas ya no es esta.
    session_saved: tabs::Session,
    /// Vista de código HTML bajo el lienzo; siempre disponible, visible por defecto.
    code: WebView,
    code_open: bool,
    arrangement: Arrangement,
    /// La última vista que recibió el foco (`"canvas"` o `"code"`): ahí van las piezas.
    last_focus: &'static str,
    /// Favoritos del panel Insertar (ids que existen) y la categoría elegida, como en `config.json`.
    favorites: Vec<String>,
    insert_category: Option<String>,
    /// Últimas zonas aplicadas a los webviews (y cuáles son visibles), para no repetir trabajo.
    last_layout: Option<(Zones, (bool, bool), Option<Px>)>,
    /// Lo último que se dijo a la franja sobre el ancho de prueba recortado (pedido, visto).
    clip_sent: Option<Option<(u32, u32)>>,
    /// Archivos enlazados de la página activa (nombre escrito, ruta absoluta, si existe) y de qué
    /// dependen (`linked_key`): solo se recalculan si cambia la página, su documento o el árbol del sitio.
    linked: Vec<(String, PathBuf, Linked)>,
    linked_key: Option<(PageId, u32, Option<PathBuf>, usize)>,
    /// Lo último que se dijo a la fila de enlazados de la franja (JSON), para no repetirlo.
    linked_sent: Option<String>,
    /// La carpeta de los idiomas de archivo, calculada una vez al arrancar (`languages_dir`).
    languages_dir: Option<PathBuf>,
    /// Escala, tema y ventana de Preferencias con los que se ajustaron las ventanas (`sync_windows`).
    synced_windows: Option<(u16, String, Option<tao::window::WindowId>, bool)>,
    /// Menú desplegable abierto (`insert`, `view`, `search` o `review`) y dónde empieza (lógico).
    open_menu: Option<String>,
    menu_x: f64,
    /// El alto (px CSS) bajo la fila de menús con el tamaño de ahora (`popup_room_css`), y el
    /// último que se dijo a la vista de menús: sus submenús no bajan de ahí.
    popup_room: Option<f64>,
    room_sent: Option<f64>,
    /// Tamaño (lógico) que el menú abierto dijo necesitar.
    menu_dims: Option<(f64, f64)>,
    /// Último menú que se cerró y cuándo: pulsar su botón justo después significa «cerrar».
    menu_closed: Option<(String, Instant)>,
    /// Elemento copiado: su texto original y cuántos elementos contiene.
    clipboard: Option<(String, usize)>,
    /// Snippets propios del usuario y el archivo donde se guardan.
    user_snippets: Vec<snippets::Snippet>,
    snippets_path: Option<PathBuf>,
    toolbar: WebView,
    popup: WebView,
    /// Cuánto ocupa el código en cada disposición; el usuario lo cambia arrastrando el divisor.
    fractions: Fractions,
    /// El ratón está sobre el divisor / se está arrastrando.
    over_divider: bool,
    dragging: bool,
    /// Revisar el documento automáticamente después de guardar.
    auto_review: bool,
    /// Las preferencias del usuario, tal como están en `config.json`.
    prefs: Prefs,
    /// El webview de la ventana Preferencias, si está abierta.
    prefs_view: Option<WebView>,
    /// Alguien pidió abrir la ventana Preferencias: lo lee y lo limpia el bucle de eventos.
    want_prefs_window: bool,
    /// Las ventanas de herramienta abiertas y las que se han pedido abrir (ver `tools.rs`).
    tools: Vec<tools::ToolView>,
    want_tools: Vec<&'static str>,
    /// Las compilaciones de Sass y Less en marcha.
    sass: sass::State,
    spell: spell::State,
    /// Lo que enseña la ventana «Comparar».
    diff: compare::Compare,
    git: git::State,
    /// Lo que está haciendo la ventana «Conexiones».
    connections: connections::State,
    publish: publish::Publish,
    /// Ya se avisó en esta sesión de que las preferencias no se guardan (sin almacenamiento o con
    /// un fallo al escribir): se avisa una vez, no en cada cambio de disposición o de divisor.
    prefs_save_warned: bool,
    /// A quién dar el foco del sistema en cuanto las vistas se recoloquen (ver `PendingFocus`).
    pending_focus: Option<PendingFocus>,
    /// Cuándo guardar el zoom que cambió (Ctrl + rueda manda decenas de pasos): `config.json` se
    /// escribe una vez, al pararse. `None` = nada pendiente.
    zoom_save_due: Option<Instant>,
    /// Archivos abiertos como pestañas de la vista de código: hojas de estilo externas y
    /// `.html` del sitio que no son el documento (tras reemplazar en ellos).
    text_files: Vec<TextBuf>,
    /// El panel Estilos muestra todas las reglas de la página (diseñador de CSS).
    styles_all: bool,
    /// Pestaña de código activa (clave `site::file_key` del archivo); `None` = el documento HTML.
    active_file: Option<PathBuf>,
    /// El texto de la pestaña activa cambió sin que lo escribiera la vista de código: hay que
    /// mandárselo aunque el usuario esté escribiendo en ella.
    stale_tab: bool,
    /// Contenido de la carpeta del sitio y si el panel necesita recibirlo de nuevo.
    site_files: Vec<FileEntry>,
    files_dirty: bool,
    /// Las clases que el panel ya tiene (`PanelState::classes`); `None` = mandarlas.
    classes_sent: Option<Vec<String>>,
    /// La sección DOM del panel está abierta: el estado lleva el árbol del documento.
    dom_open: bool,
    canvas: WebView,
    panel: WebView,
}

/// Un archivo abierto como pestaña de la vista de código (una hoja de estilo, un `.js`, un
/// `.svg`…, o una página que no es el documento): lo editado en memoria frente a lo último
/// guardado en disco. Qué tipos se abren lo dice `filekind`.
struct TextBuf {
    /// La ruta relativa a la raíz del sitio, con `/`: solo para mostrar.
    rel: String,
    /// La ruta con la que se lee y se escribe el archivo.
    abs: PathBuf,
    /// La identidad del archivo (`site::file_key` de `abs`): un único búfer por archivo.
    key: PathBuf,
    /// Siempre con `\n` en cada línea, como lo tiene la vista de código.
    text: String,
    saved: String,
    /// El texto de `saved` tal como está en el disco: con sus
    /// fines de línea, mezclados o no, para que al guardar lo que no se tocó quede igual. Vacío
    /// si el archivo aún no existe.
    raw: String,
    /// El fin de línea del archivo: el que reciben las líneas nuevas o cambiadas al guardar.
    eol: Eol,
    /// La codificación del archivo, con la que se guarda.
    encoding: FileEncoding,
    /// La que tiene ahora en el disco: distinta de `encoding` si se convirtió y falta guardar.
    saved_encoding: FileEncoding,
    /// Lo que se sabe de su archivo, para ver si otro programa lo cambia.
    disk: DiskState,
    /// El disco ya no tiene lo guardado (`saved`): se borró, u otro programa lo cambió y se
    /// prefirió lo de aquí. Hay algo que guardar aunque el texto sea el mismo.
    detached: bool,
}

/// Un paso del deshacer unificado: un comando del documento (que guarda `History`) o un
/// cambio hecho desde fuera de la vista de código en el texto de una pestaña (una declaración
/// desde el panel Estilos, o «Reemplazar en el sitio»).
enum Step {
    Doc,
    Text(TextEdit),
}

struct TextEdit {
    /// El archivo del paso, por su clave (`TextBuf::key`).
    file: PathBuf,
    before: String,
    after: String,
    /// Lo que hizo el paso, para el aviso de deshacer/rehacer y el panel Historial.
    name: StepName,
}

/// ¿Se puede deshacer (o rehacer) un paso de texto? Solo si el archivo tiene el texto que dejó
/// el paso (`expected`). Los búferes son de todas las páginas: si otra página (o su pestaña) lo
/// cambió después, aplicar el paso pisaría ese cambio.
fn text_step_applies(current: &str, expected: &str) -> bool {
    current == expected
}

/// Qué pasó al deshacer o rehacer un paso de texto (`App::restore_text`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Restored {
    /// Aplicado.
    Done,
    /// Ya no se puede aplicar nunca (su archivo cambió después): se descarta.
    Stale,
    /// No se pudo intentar (el archivo no se pudo leer): sigue esperando.
    Failed,
}

/// Deja el paso de texto `edit`, sacado de la pila `from`, donde le toca según `restored`:
/// aplicado, en la otra pila (`to`); sin poder intentarlo, otra vez en `from`; y si ya no vale, en
/// ninguna (se descarta).
fn settle_text_step(edit: TextEdit, restored: Restored, from: &mut Vec<Step>, to: &mut Vec<Step>) {
    match restored {
        Restored::Done => to.push(Step::Text(edit)),
        Restored::Failed => from.push(Step::Text(edit)),
        Restored::Stale => {}
    }
}

/// Los nombres de los pasos de `log` (una pila del deshacer, del más antiguo al último; para el
/// rehacer, la pila al revés), en el mismo orden. Los de documento no llevan nombre en `log`:
/// salen, uno por paso, de `doc` (`History::undo_names` / `redo_names`). Si faltan, `edit_code`.
fn history_names<'a>(log: impl IntoIterator<Item = &'a Step>, doc: &[StepName]) -> Vec<StepName> {
    let mut doc = doc.iter();
    log.into_iter()
        .map(|step| match step {
            Step::Doc => doc.next().cloned().unwrap_or_else(|| StepName::new("step.edit_code")),
            Step::Text(e) => e.name.clone(),
        })
        .collect()
}

/// Cuántos pasos hay que mover para que queden `done` hechos, con `done_now` hechos y `can_redo`
/// por rehacer: `(true, n)` = deshacer `n`, `(false, n)` = rehacer `n`. `None` si `done` ya es
/// el actual o si rehacer pasaría de lo que hay.
fn history_moves(done_now: usize, done: usize, can_redo: usize) -> Option<(bool, usize)> {
    if done < done_now {
        Some((true, done_now - done))
    } else if done > done_now && done - done_now <= can_redo {
        Some((false, done - done_now))
    } else {
        None
    }
}

impl TextBuf {
    fn dirty(&self) -> bool {
        self.text != self.saved || self.encoding != self.saved_encoding || self.detached
    }
}

/// Una pestaña para `rel` con `text` sin guardar: sobre el archivo que hay (`on_disk`: su texto, que
/// es lo guardado, y su codificación) o, si aún no existe, vacía en disco (sucia desde el principio)
/// y con el fin de línea `eol`.
fn new_text_buf(rel: &str, abs: PathBuf, on_disk: Option<(&str, FileEncoding)>, text: &str, eol: Eol) -> TextBuf {
    let (raw, encoding) = on_disk.unwrap_or(("", FileEncoding::UTF8));
    let (saved, disk_eol) = from_disk(raw);
    let eol = if on_disk.is_some() { disk_eol } else { eol };
    let key = site::file_key(&abs);
    TextBuf { rel: rel.to_string(), abs, key, text: lf(text), saved, raw: raw.to_string(), eol, encoding, saved_encoding: encoding, disk: DiskState::default(), detached: false }
}

/// Convierte a UTF-8 el archivo de la página `page`, con la declaración cambiada: queda con cambios
/// sin guardar y sin historial (deshacer repondría la declaración de antes).
/// Devuelve cómo salió el texto convertido: `Normalized` si hubo que reescribir la página entera.
fn convert_page(page: &mut Page) -> SaveMode {
    let name = page.path.as_deref().map(Path::to_string_lossy).unwrap_or_default().into_owned();
    let saved = page.doc.to_saved_html();
    let (text, encoding) = encoding::to_utf8(&name, &saved.html);
    reparse(page, &text, page.doc.dialect());
    page.encoding = encoding;
    page.dirty = true;
    saved.mode
}

/// El aviso de la conversión, con el de guardar si la página se reescribió entera.
fn convert_status(mode: &SaveMode) -> String {
    let mut msg = t("status.converted");
    if let SaveMode::Normalized(why) = mode {
        msg.push_str(&t!("status.saved_normalized", why = why));
    }
    msg
}

/// Como `convert_page`, para una pestaña de texto. Sus pasos de deshacer los quita quien llama.
fn convert_buf(buf: &mut TextBuf) {
    (buf.text, buf.encoding) = encoding::to_utf8(&buf.rel, &buf.text);
}

/// El documento de una página que se abre desde `text`: un error si anida tanto que no se puede
/// editar (`Document::too_deep`).
fn page_doc(text: &str, dialect: Dialect) -> Result<Document, String> {
    let doc = Document::parse_in(text, dialect);
    if doc.too_deep() {
        return Err(t!("command.page_too_deep", max = temiktli_core::MAX_PAGE_DEPTH));
    }
    Ok(doc)
}

/// Rehace `page` desde `text` con el `dialect` dado, ya como lo tiene el disco: sin cambios, sin
/// historial ni selección.
fn reparse(page: &mut Page, text: &str, dialect: Dialect) {
    install_doc(page, Document::parse_in(text, dialect), text);
}

/// Como `reparse`, con el documento ya leído de `text`.
fn install_doc(page: &mut Page, doc: Document, text: &str) {
    page.doc = doc;
    page.doc_version += 1;
    page.history = History::default();
    page.lock_told = false;
    // Los pasos del documento ya no existen; los de las hojas de estilo siguen valiendo.
    page.undo_log.retain(|s| matches!(s, Step::Text(_)));
    page.redo_log.retain(|s| matches!(s, Step::Text(_)));
    // Documento nuevo: árbol nuevo aunque la versión coincidiera.
    page.outline_sent = None;
    page.selection = None;
    page.dirty = false;
    page.code_dirty = true;
    page.code_force = true;
    // El fin de línea vuelve a ser el del disco, no el que se recordaba de lo descartado.
    page.doc_eol = eol::eol_of(text);
}

/// ¿Se puede externalizar `id`? Un `<script>` de JavaScript sin `src` y con texto (mirado en el
/// nodo, no en lo que recibe el panel, que puede venir recortado).
fn can_externalize(doc: &Document, id: Option<NodeId>) -> bool {
    id.filter(|&id| {
        doc.is_attached(id)
            && doc.tag(id).as_deref() == Some("script")
            && doc.attr(id, "src").is_none()
            && is_javascript_type(doc.attr(id, "type").as_deref())
    })
        .and_then(|id| doc.text(id))
        .is_some_and(|t| !t.trim().is_empty())
}

/// ¿Puede `rel` recibir el código de un `<script>`? Solo un `.js`: otro destino (la propia
/// página, por ejemplo) se sobrescribiría con JavaScript.
fn externalize_target_ok(rel: &str) -> bool {
    Path::new(rel).extension().is_some_and(|e| e.eq_ignore_ascii_case("js"))
}

/// ¿Es JavaScript un `<script>` con este `type`? Sin tipo, vacío, `module` o un tipo MIME de
/// JavaScript; no un bloque de datos (`application/ld+json`, `importmap`) ni una plantilla.
fn is_javascript_type(ty: Option<&str>) -> bool {
    let Some(ty) = ty else { return true };
    let essence = ty.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    essence.is_empty()
        || essence == "module"
        || matches!(
            essence.as_str(),
            "text/javascript"
                | "application/javascript"
                | "application/x-javascript"
                | "application/ecmascript"
                | "text/ecmascript"
                | "text/x-javascript"
                | "text/jscript"
                | "text/livescript"
        )
}

/// Por qué `rel`, que pesa `size` bytes, no se abre en una pestaña: la clave del aviso, o `None`
/// si se puede. Solo los tipos de la tabla (`filekind`) se abren; los que no son páginas ni
/// hojas tienen además un tope de tamaño.
fn tab_refusal(rel: &str, size: u64) -> Option<&'static str> {
    if filekind::of(rel).is_none() {
        Some("status.tab_unsupported")
    } else if filekind::size_capped(rel) && size > filekind::MAX_TAB_BYTES {
        Some("status.tab_too_big")
    } else {
        None
    }
}

/// Los archivos en los que busca «Buscar en el sitio», en el orden en que se leen: primero las
/// páginas y las hojas de estilo y después los demás tipos de la tabla, cada grupo en el orden
/// del árbol. Si el tope de tamaño corta la lectura, lo que queda fuera es lo que menos se
/// busca. El documento abierto no entra: va aparte, con lo editado.
fn search_order<'a>(files: &'a [FileEntry], doc_rel: &str) -> Vec<&'a FileEntry> {
    let doc = site::rel_key(doc_rel);
    let (mut first, rest): (Vec<_>, Vec<_>) = files
        .iter()
        .filter(|f| !f.is_dir && filekind::searchable(&f.path) && site::rel_key(&f.path) != doc)
        .partition(|f| filekind::of(&f.path).is_some_and(|k| k.class != filekind::Class::Text));
    first.extend(rest);
    first
}

/// Cuánto texto se manda como mucho al menú Buscar, entre todos los archivos.
const SEARCH_MAX_TOTAL: usize = 8_000_000;

/// El texto de una pestaña abierta para el menú Buscar: `path` es lo que se lee en los resultados
/// y `tab` la pestaña a la que vuelve lo que se haga con él (`GoTo`, `SiteEdit`).
#[derive(serde::Serialize, Debug, PartialEq)]
struct OpenText {
    path: String,
    tab: String,
    text: String,
}

/// Los textos de las pestañas `order`, con sus cambios sin guardar y como los tiene la vista de
/// código, y cuántas no caben en `max`. Se nombran por su ruta en el sitio `root` de la página
/// activa; las de otro sitio, por su ruta completa, y una página sin archivo, «Sin título N».
fn open_texts(order: &[tabs::TabId], pages: &[&Page], files: &[TextBuf], root: Option<&Path>, max: usize) -> (Vec<OpenText>, usize) {
    let shown = |path: &Path| {
        root.and_then(|r| rel_within(r, path)).unwrap_or_else(|| recent::plain(path).display().to_string())
    };
    let (mut texts, mut total, mut skipped) = (Vec::new(), 0, 0);
    for tab in order {
        let found = match tab {
            tabs::TabId::Page(id) => pages.iter().find(|p| p.id == *id).map(|p| {
                let name = p.path.as_deref().map_or_else(|| p.name(), shown);
                (name, eol::view_text(&p.doc.to_saved_html().html).into_owned())
            }),
            tabs::TabId::File(key) => files.iter().find(|b| b.key == *key).map(|b| (shown(&b.abs), b.text.clone())),
        };
        let Some((path, text)) = found else { continue };
        if total + text.len() > max {
            skipped += 1;
            continue;
        }
        total += text.len();
        texts.push(OpenText { path, tab: tab.encode(), text });
    }
    (texts, skipped)
}

/// Dónde está el texto de una pestaña abierta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OpenPlace {
    /// La página del lienzo.
    Canvas,
    /// Posición en `App::pages`.
    Page(usize),
    /// Posición en `App::text_files`.
    File(usize),
}

/// Dónde está la pestaña `tab` (`TabId::encode`); `None` si ya no está abierta.
fn open_place(tab: &str, canvas: PageId, pages: &[Page], files: &[TextBuf]) -> Option<OpenPlace> {
    match tabs::TabId::decode(tab)? {
        tabs::TabId::Page(id) if id == canvas => Some(OpenPlace::Canvas),
        tabs::TabId::Page(id) => pages.iter().position(|p| p.id == id).map(OpenPlace::Page),
        tabs::TabId::File(key) => files.iter().position(|b| b.key == key).map(OpenPlace::File),
    }
}

/// Lo que el lienzo recibe de las pestañas en vez de lo que hay en disco: solo las hojas de
/// estilo. Cualquier otra pestaña (una imagen `.svg`, un `.js`) le sigue llegando del disco,
/// con su tipo: servida desde aquí saldría como hoja de estilo.
fn sheet_overrides(tabs: &[TextBuf]) -> HashMap<PathBuf, String> {
    tabs.iter().filter(|c| filekind::is_sheet(&c.rel)).map(|c| (c.key.clone(), c.text.clone())).collect()
}

/// El interior que Propiedades ofrece para editar y si era demasiado grande (`inner_html`, `inner_large`).
type InnerShown = (Option<String>, bool);

/// Lo que Indentar o Reducir hacen con el texto de una pestaña.
enum Formatted {
    /// No sabe formatear su lenguaje.
    Unsupported,
    /// Una página de servidor: como en el lienzo, no se reformatea.
    ServerPage,
    /// Ya estaba así.
    Same,
    /// No se entiende: no se toca.
    Failed(FormatError),
    /// El texto nuevo, y los `<style>` que se dejaron como estaban (en un HTML).
    Changed(String, Vec<SkippedStyle>),
}

/// Indenta (o reduce, con `minify`) el texto de la pestaña `rel` según su lenguaje.
fn format_tab(rel: &str, text: &str, minify: bool) -> Formatted {
    let result = match filekind::tab_lang(rel) {
        filekind::Lang::Css => {
            let flavor = CssFlavor::of(rel);
            if minify { temiktli_core::minify_css(text, flavor) } else { temiktli_core::indent_css(text, flavor, 0) }.map(|t| (t, Vec::new()))
        }
        filekind::Lang::Json => if minify { temiktli_core::minify_json(text) } else { temiktli_core::indent_json(text) }.map(|t| (t, Vec::new())),
        filekind::Lang::Html if site::is_server_page(rel) => return Formatted::ServerPage,
        filekind::Lang::Html => {
            let out = if minify { temiktli_core::minify_html(text) } else { temiktli_core::indent_html(text) };
            Ok((out.text, out.skipped))
        }
        _ => return Formatted::Unsupported,
    };
    match result {
        Ok((new, skipped)) if new == text => {
            let _ = skipped;
            Formatted::Same
        }
        Ok((new, skipped)) => Formatted::Changed(new, skipped),
        Err(e) => Formatted::Failed(e),
    }
}

/// El nombre del paso del historial al formatear la pestaña `rel`.
fn format_step(rel: &str, minify: bool) -> &'static str {
    match (filekind::tab_lang(rel), minify) {
        (filekind::Lang::Css, false) => "step.indent_css",
        (filekind::Lang::Css, true) => "step.minify_css",
        (filekind::Lang::Json, false) => "step.indent_json",
        (filekind::Lang::Json, true) => "step.minify_json",
        (_, false) => "step.indent_html",
        (_, true) => "step.minify_html",
    }
}

/// Qué impide formatear, dicho con su línea.
fn problem_text(e: &FormatError) -> String {
    let line = e.line;
    match &e.problem {
        FormatProblem::UnclosedBrace => t!("format.unclosed_brace", line = line),
        FormatProblem::ExtraBrace => t!("format.extra_brace", line = line),
        FormatProblem::UnclosedString => t!("format.unclosed_string", line = line),
        FormatProblem::UnclosedComment => t!("format.unclosed_comment", line = line),
        FormatProblem::UnclosedParen => t!("format.unclosed_paren", line = line),
        FormatProblem::Unexpected(c) => t!("format.unexpected", ch = c, line = line),
        FormatProblem::TrailingComma => t!("format.trailing_comma", line = line),
        FormatProblem::Empty => t("format.empty"),
        FormatProblem::TooDeep => t!("format.too_deep", line = line),
    }
}

/// El aviso de la barra cuando no se pudo indentar (o reducir, con `minify`).
fn format_failed(minify: bool, e: &FormatError) -> String {
    t!(if minify { "status.minify_failed" } else { "status.indent_failed" }, what = problem_text(e))
}

/// Lo que se añade al aviso si se dejaron `<style>` como estaban: el primero, y cuántos más.
fn skipped_text(skipped: &[SkippedStyle]) -> Option<String> {
    let first = skipped.first()?;
    let why = match &first.why {
        SkipWhy::ServerCode => t("status.style_why_server"),
        SkipWhy::Broken(e) => problem_text(e),
    };
    let more = if skipped.len() > 1 { t!("status.style_skipped_more", n = skipped.len() - 1) } else { String::new() };
    Some(t!("status.style_skipped", line = first.line, why = why, more = more))
}

fn with_skipped(msg: String, skipped: &[SkippedStyle]) -> String {
    match skipped_text(skipped) {
        Some(note) => format!("{msg}. {note}"),
        None => msg,
    }
}

/// Revisa `page`: sin cambios sin guardar, con lo que se analizó al abrirla o al guardarla; con
/// cambios, con su texto actual.
fn review_page(page: &mut Page) -> temiktli_core::Review {
    if !page.dirty {
        return page.doc.review(None);
    }
    // Con cambios: el texto actual, con el mapa de la vista de código (que la vista necesita de
    // todos modos), para no leer la página dos veces.
    let current = page.doc.to_saved_html().html;
    if page.code_text != current {
        page.doc_eol = eol::eol_or(&current, page.doc_eol);
        page.code_text = current;
        // La vista enseñaba otro texto: que reciba este, para que sus posiciones sean las del mapa.
        page.code_dirty = true;
    }
    page_index(page);
    match page.span_index.as_ref().and_then(|c| c.2.as_ref()) {
        Some(ix) => page.doc.review_indexed(ix),
        None => page.doc.review(Some(&page.code_text)),
    }
}

/// Mapa de posiciones de `code_text`, reutilizado mientras el documento y el texto no cambien.
fn page_index(page: &mut Page) -> Option<&SourceIndex> {
    let key = (page.doc_version, page.code_text.len());
    if page.span_index.as_ref().is_none_or(|c| (c.0, c.1) != key) {
        let ix = page.doc.source_index(&page.code_text);
        page.span_index = Some((key.0, key.1, ix));
    }
    page.span_index.as_ref().and_then(|c| c.2.as_ref())
}

/// Añade a `issues` los textos de poco contraste que midió el lienzo, y los deja en el orden del
/// archivo: `positions` son las de la revisión (el texto revisado).
fn add_contrast(issues: &mut Vec<Issue>, positions: &HashMap<NodeId, usize>, items: Vec<ContrastItem>) {
    for it in items {
        let (min, size) = if it.large { (3.0, t("lint.contrast_size_large")) } else { (4.5, t("lint.contrast_size_normal")) };
        issues.push(Issue {
            id: Some(it.id),
            severity: Severity::Warning,
            category: Category::Accessibility,
            rule: "contrast".into(),
            message: t!("lint.contrast", ratio = it.ratio, min = min, size = size, fg = it.fg, bg = it.bg),
            // Mejorar el contraste es una decisión de diseño (qué color usar): sin arreglo mecánico.
            fix: None,
            line: None,
            pos: positions.get(&it.id).copied(),
        });
    }
    temiktli_core::sort_issues(issues);
}

/// Anchos que ofrece el selector del panel. Cualquier otro valor se rechaza.
const VIEWPORT_PRESETS: [u32; 5] = [375, 414, 768, 1024, 1280];

fn eval(view: &WebView, js: &str) {
    if let Err(e) = view.evaluate_script(js) {
        eprintln!("evaluate_script falló: {e}");
    }
}

/// Gravedad de un aviso de la barra de estado. La convención vive aquí, en un solo sitio:
/// - empieza por `⚠`: la orden falló (`error`);
/// - lleva un `⚠` más adelante: la orden se cumplió, pero con una pega que hay que leer
///   («Guardado: … ⚠ reformateado por completo») (`warning`);
/// - sin `⚠`: una simple confirmación (`info`).
fn status_kind(status: &str) -> &'static str {
    if status.is_empty() {
        "none"
    } else if status.trim_start().starts_with('⚠') {
        "error"
    } else if status.contains('⚠') {
        "warning"
    } else {
        "info"
    }
}

impl App {
    /// Al seleccionar otro elemento se retira el aviso, salvo que sea un fallo o una advertencia:
    /// esos se quedan hasta que otra orden deje su propio aviso (un simple clic no borra «no se guardó»).
    fn clear_notice(&mut self) {
        if matches!(status_kind(&self.status), "info" | "none") {
            self.status.clear();
        }
    }

    fn file_name(&self) -> String {
        self.page.name()
    }

    fn title(&self) -> String {
        format!("{}{}", if self.any_dirty() { "● " } else { "" }, t!("app.window_title", file = self.file_name()))
    }

    fn state(&mut self) -> PanelState {
        // La lista de archivos solo viaja cuando cambió.
        let files = std::mem::take(&mut self.files_dirty).then(|| self.site_files.clone());
        // El árbol, igual: solo con la sección DOM abierta y si el documento cambió. El documento
        // siempre es HTML (uno en blanco si no hay archivo), así que siempre hay árbol que mandar.
        let outline = if self.dom_open && self.page.outline_sent.as_ref().is_none_or(|(v, _)| *v != self.page.doc_version) {
            let mut sent = self.page.outline_sent.take().map(|(_, sent)| sent).unwrap_or_default();
            let edit = OutlineEdit::between(&mut sent, self.page.doc.outline());
            self.page.outline_sent = Some((self.page.doc_version, sent));
            edit
        } else {
            None
        };
        let names = |list: Vec<StepName>| list.iter().map(StepName::text).collect();
        let (undo_names, redo_names) = names_to_send(
            &mut self.page.names_sent,
            names(history_names(&self.page.undo_log, &self.page.history.undo_names())),
            names(history_names(self.page.redo_log.iter().rev(), &self.page.history.redo_names())),
        );
        PanelState {
            outline,
            undo_names,
            redo_names,
            selection: self.page.selection.and_then(|id| self.selection_info(id)),
            can_undo: !self.page.undo_log.is_empty(),
            can_redo: !self.page.redo_log.is_empty(),
            can_paste: self.clipboard.is_some(),
            can_export_table: self.selected_table().is_some(),
            table_ops: self.table_ops(),
            can_externalize: can_externalize(&self.page.doc, self.page.selection),
            can_apply_template: self.template_taker().is_some(),
            page_template: self.page_template(),
            library_item: self.selected_item(),
            can_make_library: self.can_make_library(),
            review: self.review_counts(),
            dirty: self.any_dirty(),
            file_name: self.file_name(),
            doc_path: self.doc_rel(),
            links_from: self.link_base().from().to_string(),
            status: self.status.clone(),
            status_kind: status_kind(&self.status).to_string(),
            status_seq: self.status_seq,
            viewport: self.viewport,
            theme: self.theme.clone(),
            language: self.language.clone(),
            rules: self.page.matched_rules.clone(),
            styles_all: self.styles_all,
            all_rules: if self.styles_all { self.all_rule_views() } else { Vec::new() },
            style_sources: if self.styles_all { self.style_sources() } else { Vec::new() },
            code_open: self.code_open,
            layout: self.arrangement.name().to_string(),
            files,
            classes: (self.classes_sent.as_ref() != Some(&self.page.classes)).then(|| {
                self.classes_sent = Some(self.page.classes.clone());
                self.page.classes.clone()
            }),
            has_folder: self.page.path.is_some(),
            css_open: open_list(&self.text_files, self.site_root().as_deref()),
            active_file: self.active_rel(),
            active_lang: active_lang(self.active_rel().as_deref()).to_string(),
            encoding: self.active_encoding().label().map(str::to_string),
            server_page: self.page.doc.is_server(),
            recent: self.recent.iter().map(|r| r.path.display().to_string()).collect(),
            insert_where: insert_where(self.arrangement, self.last_focus).to_string(),
            prefs: self.prefs.clone(),
        }
    }

    /// Las preferencias, a la vista de código: no toca su texto ni su selección.
    fn push_code_prefs(&self) {
        let json = serde_json::to_string(&self.prefs).expect("json");
        eval(&self.code, &format!("window.__code && window.__code.prefs && window.__code.prefs({json})"));
    }

    /// Manda las preferencias a la vista de código y a la ventana Preferencias (si está abierta).
    /// La ventana recibe además si hay dónde guardarlas y el idioma (`prefs_window_json`).
    fn push_prefs(&self) {
        self.push_code_prefs();
        if let Some(view) = &self.prefs_view {
            let data = prefs_window_json(&self.prefs, self.config_path.is_some(), &self.language, self.languages_dir.is_some());
            eval(view, &format!("window.__prefs && window.__prefs.update({data})"));
        }
        // El tema, el acento y los atajos, en cada vista propia. El lienzo solo recibe los atajos y el
        // acento de la selección: la página del usuario no cambia de tema.
        let theme = format!("{};window.__keys && window.__keys.set({});", accent::theme_js(&self.prefs), keys_json(&self.prefs));
        for view in [&self.panel, &self.toolbar, &self.code, &self.popup].into_iter().chain(self.prefs_view.as_ref()).chain(self.tools.iter().map(|t| &t.view)) {
            eval(view, &theme);
        }
        eval(&self.canvas, &accent::canvas_accent_js(&self.prefs));
        eval(&self.canvas, &canvas_keys_js(&self.prefs));
        self.apply_zoom();
    }

    /// Zoom de cada vista: la escala de la interfaz en las propias y el zoom del lienzo en el
    /// lienzo. El zoom nativo del teclado sigue apagado.
    fn apply_zoom(&self) {
        let ui = self.prefs.ui_factor();
        for view in [&self.panel, &self.toolbar, &self.code, &self.popup].into_iter().chain(self.prefs_view.as_ref()).chain(self.tools.iter().map(|t| &t.view)) {
            let _ = view.zoom(ui);
        }
        let _ = self.canvas.zoom(self.prefs.zoom_factor());
    }

    /// Lo que de las preferencias vive en las ventanas y no en sus vistas: el tamaño mínimo (crece
    /// con la escala) y el tema de la barra de título. Solo toca la ventana si algo cambió desde la
    /// última vez, o si la de Preferencias es otra.
    fn sync_windows(&mut self, main: &Window, prefs_window: Option<&Window>) {
        let linked_row = !self.linked.is_empty();
        let key = (self.prefs.ui_scale, self.prefs.ui_theme.clone(), prefs_window.map(Window::id), linked_row);
        if self.synced_windows.as_ref() == Some(&key) {
            return;
        }
        self.synced_windows = Some(key);
        let ui = self.prefs.ui_factor();
        let theme = window_theme(&self.prefs);
        for tool in &self.tools {
            tool.window.set_theme(theme);
        }
        for (w, base) in [(Some(main), main_min_logical(linked_row)), (prefs_window, PREFS_MIN_LOGICAL)] {
            let Some(w) = w else { continue };
            let min = capped_min_size(base, ui, screen_size(w), w.scale_factor());
            w.set_min_inner_size(Some(min));
            w.set_theme(theme);
            // Una ventana ya más pequeña que el nuevo mínimo crece hasta él.
            let (min, now) = (min.to_physical::<u32>(w.scale_factor()), w.inner_size());
            if now.width < min.width || now.height < min.height {
                w.set_inner_size(PhysicalSize::new(now.width.max(min.width), now.height.max(min.height)));
                // Al crecer pudo salirse de su monitor: se mete dentro, sin centrarla.
                fit_window_to_screen(w, false);
            }
        }
    }

    /// La ventana Preferencias se cerró: `sync_windows` deja de contar con ella, así que una
    /// llamada con `None` no vuelve a tocar la principal si nada más cambió.
    fn forget_prefs_window(&mut self) {
        if let Some((_, _, prefs, _)) = &mut self.synced_windows {
            *prefs = None;
        }
    }

    /// Guarda `self.prefs` en `config.json` (sin pisar el resto de la configuración) y las reparte
    /// a las vistas. Siempre las dos cosas: si la ventana Preferencias se quedara con un valor
    /// viejo (la disposición elegida en la barra, el divisor), su siguiente `SetPrefs` lo desharía.
    fn save_prefs(&mut self) {
        // Se guarda todo: el zoom pendiente, también.
        self.zoom_save_due = None;
        let problem = match &self.config_path {
            None => Some(t("status.prefs_no_storage")),
            Some(path) => store_prefs(path, &self.prefs).err().map(|e| t!("status.prefs_save_failed", error = e)),
        };
        // El aviso sale una sola vez por sesión: un fallo después de un guardado bueno avisa su primera vez.
        if let Some(message) = problem.filter(|_| first_warning(&mut self.prefs_save_warned)) {
            self.status = message;
        }
        self.push_prefs();
    }

    /// Anota en `prefs` un cambio hecho fuera de la ventana Preferencias; si cambió algo, lo
    /// guarda y lo reparte.
    fn note_pref(&mut self, change: PrefChange) {
        if note_pref(&mut self.prefs, change) {
            self.save_prefs();
        }
    }

    /// Un paso de zoom (teclado, rueda o Vista → Zoom): se anota y se reparte enseguida, pero
    /// `config.json` se escribe 400 ms después del último paso (`flush_zoom_save`). En el tope no
    /// cambia nada y no hace nada.
    fn note_zoom(&mut self, step: i32) {
        if note_pref(&mut self.prefs, PrefChange::Zoom(step)) {
            self.push_prefs();
            self.zoom_save_due = Some(Instant::now() + Duration::from_millis(400));
        }
    }

    /// Guarda el zoom pendiente si ya llegó su hora. Si el guardado dejó un aviso, la barra lo ve.
    fn flush_zoom_save(&mut self, now: Instant) {
        if zoom_save_ready(self.zoom_save_due, now) {
            let before = self.status.clone();
            self.save_prefs();
            if self.status != before {
                self.push_state();
            }
        }
    }

    /// Guarda el zoom pendiente sin mirar la hora (al salir).
    fn flush_zoom_save_now(&mut self) {
        if self.zoom_save_due.is_some() {
            self.save_prefs();
        }
    }

    /// Elige el elemento `id`, si sigue en el documento, y lo enseña en el lienzo y en el código.
    fn select_element(&mut self, id: NodeId) {
        if !self.page.doc.contains(id) {
            return;
        }
        self.close_menu(); // si viene de un aviso de Revisión, se ve el elemento
        self.page.selection = Some(id);
        self.clear_notice();
        if self.is_locked(id) {
            self.status = if self.page.doc.is_server() { t("status.server_locked_design") } else { self.locked_notice(id) };
        } else if self.status.is_empty() && !self.design_locked() && self.can_write(id) {
            self.status = t!("status.write_hint", enter = t("keys.enter"));
        }
        self.highlight();
        // Con un archivo activo, el código pasa a la página: es donde está lo elegido.
        if self.code_open && self.active_file.is_some() {
            self.activate(None);
        }
        self.show_in_code(id);
        // Viene del panel, de un aviso de la revisión o del lienzo: si no se ve, se trae.
        eval(&self.canvas, &format!("window.__tk && window.__tk.reveal({id})"));
    }

    /// ¿Se puede escribir en `id` desde el lienzo? En su bloque o, si no lo tiene, en su texto.
    fn can_write(&self, id: NodeId) -> bool {
        let doc = &self.page.doc;
        match doc.write_target(id) {
            Some(block) if block == id || doc.write_refusal(block).is_none() => doc.write_refusal(block).is_none(),
            _ => doc.text(id).is_some() && !doc.has_server_code(id) && !matches!(doc.tag(id).as_deref(), Some("script" | "style" | "title")),
        }
    }

    /// Lo escrito en el lienzo en los bloques seguidos `from` (`EditRich`), como un paso. Siempre se
    /// contesta al lienzo, que espera: con el cuerpo nuevo o, si no cambió nada, con `kept`.
    fn write_rich(&mut self, from: &[NodeId], blocks: &[RichNode], keep: bool) {
        // Lo manda la carga de ahora: aunque le falten imágenes por llegar, se le puede cambiar el cuerpo.
        self.canvas_ready = true;
        if self.canvas_frame.is_none() {
            self.canvas_frame = self.frame();
        }
        let html = self.page.doc.to_saved_html().html;
        let edit = match self.page.doc.with_rich_blocks(&html, from, blocks) {
            Ok(edit) => edit,
            Err(why) => {
                self.status = if self.design_locked() { t("status.server_locked_design") } else { format!("⚠ {why}") };
                return self.update_canvas();
            }
        };
        if edit.html == html {
            self.recovery_rich_draft(Vec::new(), Vec::new());
            return eval(&self.canvas, "window.__tk && window.__tk.kept()");
        }
        let key = self.selection_key().map(|key| edit.moved(key, from.len()));
        let step = ReplaceDocument::new(&edit.html, self.page.doc.dialect()).named(StepName::new("step.edit_text"));
        self.keep_writing = keep.then_some(edit);
        let ran = self.run(Box::new(step));
        self.keep_writing = None;
        match ran {
            Some(patches) => {
                self.restore_selection(&patches, key);
                self.page.code_force = true;
            }
            None => self.update_canvas(),
        }
    }

    /// Da el foco que dejó una tecla F (`pending_focus`), ya con las vistas en su sitio.
    fn apply_pending_focus(&mut self) {
        match self.pending_focus.take() {
            Some(PendingFocus::Section(section)) => {
                let _ = self.panel.focus();
                // El panel muestra la sección él mismo, sin esperar al estado.
                let arg = serde_json::to_string(&section).expect("json");
                eval(&self.panel, &format!("window.__panel && window.__panel.showSection({arg})"));
            }
            Some(PendingFocus::MainView) => {
                let _ = if self.arrangement.canvas_visible() { self.canvas.focus() } else { self.code.focus() };
            }
            None => {}
        }
    }

    /// Una orden que lleva a una sección del panel la vuelve a mostrar si Preferencias la ocultó, y
    /// lo dice en la barra de estado.
    fn reveal_section(&mut self, section: &str) {
        // Nunca enciende el panel: con él apagado, la sección queda visible para cuando se encienda.
        if !unhide_section(&mut self.prefs, section) {
            return;
        }
        self.save_prefs();
        // Un error de la inserción (⚠) se queda: es lo que hay que ver.
        if !self.status.starts_with('⚠') {
            self.status = t!("status.section_shown", section = t(&format!("panel.{section}.title")));
        }
    }

    /// Sanea y aplica unas preferencias nuevas, las guarda y las reparte a las vistas.
    fn set_prefs(&mut self, next: Prefs) {
        let (prefs, arrangement, fractions) = apply_prefs((self.arrangement, self.fractions), next);
        self.prefs = prefs;
        self.auto_review = self.prefs.review_on_save();
        if site::set_skip_dirs(&self.prefs.skip_dirs) {
            self.refresh_files();
        }
        if let Some(f) = fractions {
            self.fractions = f;
        }
        // `set_arrangement` ya deja `prefs.layout` igual: no guarda por su cuenta.
        if let Some(a) = arrangement {
            self.set_arrangement(a);
        }
        self.save_prefs();
    }

    /// Lo que Propiedades muestra de `id`. En una página de servidor, el interior que se ofrece
    /// para editar es el escrito, con su código (el del núcleo lo trae vaciado), con el mismo
    /// límite de tamaño.
    fn selection_info(&self, id: NodeId) -> Option<SelectionInfo> {
        let mut info = self.page.doc.selection_info(id)?;
        if self.page.doc.is_server() && info.text.is_none() && info.can_delete {
            // Reanalizar la página en cada envío (también al arrastrar) es caro: se guarda por
            // (versión del documento, id).
            let mut cache = self.page.inner_cache.borrow_mut();
            let hit = cache.as_ref().filter(|(v, n, _)| *v == self.page.doc_version && *n == id);
            let inner = match hit {
                Some((_, _, inner)) => inner.clone(),
                None => {
                    let inner = match self.page.doc.inner_source(&self.page.doc.to_saved_html().html, id) {
                        Some(inner) if inner.len() > MAX_INNER_HTML => (None, true),
                        other => (other, false),
                    };
                    *cache = Some((self.page.doc_version, id, inner.clone()));
                    inner
                }
            };
            (info.inner_html, info.inner_large) = inner;
        }
        Some(info)
    }

    fn push_state(&mut self) {
        // Las rutas de esa lista son de su carpeta: en otra abrirían archivos que no son.
        if self.site_checked.as_ref().is_some_and(|root| *root != self.site_root()) {
            self.site_checked = None;
            self.site_review_run += 1;
            self.site_search_run += 1;
            self.site_assets_run += 1;
            eval(&self.popup, "window.__popup && window.__popup.siteForget()");
        }
        let (panel, bars) = state_jsons(self.state());
        eval(&self.panel, &format!("window.__panel && window.__panel.update({panel})"));
        eval(&self.toolbar, &format!("window.__toolbar && window.__toolbar.update({bars})"));
        eval(&self.popup, &format!("window.__popup && window.__popup.update({bars})"));
    }

    // ---------- Carpeta del sitio y hojas de estilo ----------

    fn site_root(&self) -> Option<PathBuf> {
        self.doc_layout().0
    }

    /// Raíz del sitio y carpeta del documento dentro de ella (ver `site_layout`).
    fn doc_layout(&self) -> (Option<PathBuf>, String) {
        site_layout(self.page.path.as_deref(), self.page.root.as_deref())
    }

    /// Cambia la ruta del documento y, si sale de la raíz actual, la raíz: la que ese archivo
    /// tenía en Recientes o, si no la hay, su carpeta (ver `pick_root`).
    fn set_path(&mut self, path: Option<PathBuf>) {
        self.page.path = path;
        self.page.root = pick_root(self.page.path.as_deref(), self.page.root.as_deref(), &self.recent);
    }

    /// Ruta del documento dentro del sitio (`index.html`, `Templates/base.dwt`). Sin ruta
    /// guardada, su nombre provisional.
    fn doc_rel(&self) -> String {
        format!("{}{}", self.doc_layout().1, self.file_name())
    }

    /// Desde dónde cuentan los enlaces del documento, con su `<base>`. Se guarda por (versión del
    /// documento, ruta): hace falta en cada envío al panel, y leerla es analizar la página.
    fn link_base(&self) -> relink::LinkBase {
        let rel = self.doc_rel();
        let mut cache = self.page.base_cache.borrow_mut();
        if let Some((version, of, base)) = cache.as_ref()
            && *version == self.page.doc_version
            && *of == rel
        {
            return base.clone();
        }
        let base = relink::LinkBase::of(&self.page.doc.to_saved_html().html, &rel, &fileops::site_folders(self.site_root().as_deref()));
        *cache = Some((self.page.doc_version, rel, base.clone()));
        base
    }

    fn refresh_files(&mut self) {
        self.site_files = self.site_root().map(|r| site::list_site(&r)).unwrap_or_default();
        self.files_dirty = true;
        // Desde dónde cuentan los enlaces depende de qué carpetas hay.
        for page in self.all_pages() {
            page.base_cache.take();
        }
    }

    /// Deja en `Shared` el contenido de las hojas de estilo abiertas, para que el lienzo vea lo
    /// editado (las demás pestañas no: `sheet_overrides`).
    fn sync_overrides(&self) {
        let mut s = self.shared.lock().expect("estado compartido");
        s.overrides = sheet_overrides(&self.text_files);
    }

    /// El lienzo vuelve a pedir sus hojas de estilo (sin recargar la página ni perder el scroll).
    fn refresh_canvas_css(&self) {
        eval(&self.canvas, "window.__tk && window.__tk.refreshCss()");
    }

    /// Posición del búfer del archivo de clave `key` (`site::file_key`).
    fn find_buf(&self, key: &Path) -> Option<usize> {
        self.text_files.iter().position(|c| c.key == key)
    }

    /// La clave (`site::file_key`) del archivo `rel` del sitio de la página activa. Es el borde
    /// entre lo que dicen los webviews (rutas relativas) y la identidad de los búferes.
    fn file_key_of(&self, rel: &str) -> Option<PathBuf> {
        self.site_root().map(|root| site::file_key(&root.join(rel)))
    }

    /// La ruta relativa que se muestra del búfer de clave `key`: la del búfer abierto o, si ya no
    /// lo está, la que sale de la raíz del sitio (con las mayúsculas del árbol si figura en él).
    fn rel_of_key(&self, key: &Path) -> Option<String> {
        if let Some(i) = self.find_buf(key) {
            return Some(self.text_files[i].rel.clone());
        }
        let root = site::file_key(&self.site_root()?);
        let rel = key.strip_prefix(&root).ok()?;
        let rel = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
        let shown = self.site_files.iter().find(|f| site::rel_key(&f.path) == site::rel_key(&rel)).map(|f| f.path.clone());
        Some(shown.unwrap_or(rel))
    }

    /// La ruta relativa de la pestaña de código activa (`None` = el documento HTML).
    fn active_rel(&self) -> Option<String> {
        self.active_file.as_deref().and_then(|k| self.find_buf(k)).map(|i| self.text_files[i].rel.clone())
    }

    /// Posición de la pestaña abierta `rel` (el mismo archivo por cualquier camino: `file_key`).
    fn tab_index(&self, rel: &str) -> Option<usize> {
        match self.file_key_of(rel) {
            Some(key) => self.find_buf(&key),
            None => {
                let key = site::rel_key(rel);
                self.text_files.iter().position(|c| site::rel_key(&c.rel) == key)
            }
        }
    }

    /// Carga un archivo de texto del sitio como pestaña (sin activarla) si aún no lo está: uno
    /// de los tipos de la tabla (`filekind`), incluido un `.html` que no está abierto como página
    /// (p. ej. una página puesta al día por su plantilla, que queda sin guardar).
    /// Devuelve su posición, o `None` explicando en la barra de estado por qué no.
    fn load_buffer(&mut self, rel: &str) -> Option<usize> {
        if let Some(i) = self.tab_index(rel) {
            return Some(i);
        }
        let Some(root) = self.site_root() else {
            self.status = t("status.css_no_folder");
            return None;
        };
        self.load_buffer_in(&root, rel)
    }

    /// `load_buffer` del archivo `rel` del sitio de raíz `root`, que puede no ser el de la página
    /// del lienzo (al reabrir la sesión). `rel` es solo para mostrar: el búfer es del archivo.
    fn load_buffer_in(&mut self, root: &Path, rel: &str) -> Option<usize> {
        let abs = site::resolve_in_root(root, rel);
        if let Some(i) = abs.as_deref().and_then(|a| self.find_buf(&site::file_key(a))) {
            return Some(i);
        }
        let size = abs.as_deref().and_then(|a| std::fs::metadata(a).ok()).map_or(0, |m| m.len());
        if let Some(key) = tab_refusal(rel, size) {
            self.status = t!(key, path = rel);
            return None;
        }
        // Una página abierta (esta o una inactiva) se edita como documento, nunca como texto aparte:
        // serían dos copias del mismo archivo.
        if site::is_page(rel)
            && ((self.site_root().as_deref() == Some(root) && site::rel_key(rel) == site::rel_key(&self.doc_rel()))
                || abs.as_deref().is_some_and(|a| find_page(&self.open_pages(), &site::file_key(a)).is_some()))
        {
            return None;
        }
        let Some(abs) = abs else {
            self.status = t!("status.cannot_open", path = rel);
            return None;
        };
        match disk::read(&abs) {
            Ok((Some((raw, encoding)), mark)) => {
                let mut buf = new_text_buf(rel, abs, Some((&raw, encoding)), &raw, Eol::Lf);
                buf.disk.settle(Some(mark));
                self.text_files.push(buf);
                self.sync_overrides();
                Some(self.text_files.len() - 1)
            }
            Ok((None, _)) => {
                self.status = t!("status.unknown_encoding", path = rel);
                None
            }
            Err(e) => {
                self.status = t!("status.cannot_read", path = rel, error = e);
                None
            }
        }
    }

    fn open_tab(&mut self, rel: &str) {
        let Some(i) = self.load_buffer(rel) else { return };
        // La vista de código tiene que estar a la vista para editar.
        self.show_code();
        let key = self.text_files[i].key.clone();
        self.activate(Some(key));
    }

    /// Todas las reglas CSS del documento: las de sus `<style>` y las de las hojas
    /// vinculadas (la abierta en pestaña si la hay, con lo editado; si no, la del disco).
    fn all_rule_views(&self) -> Vec<RuleView> {
        let mut out = Vec::new();
        let mut cache = self.sheet_cache.borrow_mut();
        let mut kept = HashMap::new();
        for source in self.style_sources() {
            match source.file {
                None => {
                    if let Some(css) = self.page.doc.style_css(source.style) {
                        out.extend(rule_views_for(&css, source.style, None));
                    }
                }
                Some(rel) => {
                    if let Some(i) = self.tab_index(&rel) {
                        out.extend(rule_views_for(&self.text_files[i].text, 0, Some(&rel)));
                        continue;
                    }
                    let Some(abs) = self.site_root().and_then(|r| site::resolve_in_root(&r, &rel)) else { continue };
                    let stamp = std::fs::metadata(&abs).ok().map(|m| (m.modified().ok(), m.len()));
                    let known = kept.remove(&abs).or_else(|| cache.remove(&abs)).filter(|c: &CachedSheet| c.stamp == stamp && c.rel == rel);
                    let sheet = known.or_else(|| {
                        let (text, _) = encoding::read(&abs).ok().flatten()?;
                        Some(CachedSheet { stamp, rules: rule_views_for(&text, 0, Some(&rel)), rel })
                    });
                    let Some(sheet) = sheet else { continue };
                    out.extend(sheet.rules.iter().cloned());
                    kept.insert(abs, sheet);
                }
            }
        }
        // Solo las de la página de ahora: la caché no crece.
        *cache = kept;
        out
    }

    /// El CSS de la hoja del sitio `rel`: el de su pestaña si está abierta (con lo editado); si
    /// no, el del disco.
    fn sheet_text(&self, rel: &str) -> Option<String> {
        match self.tab_index(rel) {
            Some(i) => Some(self.text_files[i].text.clone()),
            None => self
                .site_root()
                .and_then(|r| site::resolve_in_root(&r, rel))
                .and_then(|abs| encoding::read(&abs).ok().flatten())
                .map(|(text, _)| text),
        }
    }

    // ---------- Propiedades de página ----------

    /// Manda al menú el título de la página, su fuente y colores (los de la hoja en la que se
    /// escribirán) y el nombre de esa hoja.
    fn send_page_props(&mut self) {
        // Un título con código de servidor (`text` da `None`) se enseña tal como está escrito;
        // al aceptar, si no se cambió no llega, y si se cambió se rechaza (`set_page_props`).
        let title = self
            .page.doc
            .find_tag("title")
            .and_then(|id| match self.page.doc.text(id) {
                None if self.page.doc.has_server_code(id) => self.page.doc.inner_source(&self.page.doc.to_saved_html().html, id),
                text => text,
            })
            .unwrap_or_default();
        let sources = self.style_sources();
        let (css, target) = match page_style_target(&sources) {
            Some(StyleSource { file: Some(rel), .. }) => (self.sheet_text(rel), rel.clone()),
            Some(s) => (self.page.doc.style_css(s.style), "<style>".to_string()),
            None => (None, "<style>".to_string()),
        };
        let style = css.as_deref().map(page_style).unwrap_or_default();
        let json = serde_json::json!({ "title": title, "style": style, "target": target });
        eval(&self.popup, &format!("window.__popup && window.__popup.pageProps({json})"));
    }

    /// Aplica lo cambiado en Propiedades de página: el título en `<title>` y la fuente y los
    /// colores en las reglas `body` y `a` de la hoja de la página (ver `page_style_target`).
    fn set_page_props(&mut self, title: Option<String>, style: PageStyle) {
        // Todo lo que puede fallar se comprueba antes de tocar nada: o se aplica todo, o nada.
        // En una página de servidor: hace falta su `<head>`, y un título o un `<style>` con
        // código no se cambian desde aquí (el título sin cambiar no llega: `title` es `None`).
        if self.server_refuses(Some(ServerCheck::NeedsHead)) {
            return;
        }
        if let Some(id) = self.page.doc.find_tag("title").filter(|_| title.is_some())
            && self.server_refuses(Some(ServerCheck::Text(id)))
        {
            return;
        }
        if style != PageStyle::default()
            && let Some(StyleSource { file: None, style: id }) = page_style_target(&self.style_sources()).cloned()
            && self.server_refuses(Some(ServerCheck::Text(id)))
        {
            return;
        }
        let target = if style != PageStyle::default() {
            if with_page_style("", &style, &self.css_style()).is_none() {
                self.status = t("status.invalid_declaration");
                return;
            }
            let target = page_style_target(&self.style_sources()).cloned();
            match &target {
                Some(StyleSource { file: Some(rel), .. }) => {
                    if self.load_buffer(rel).is_none() {
                        if !self.status.starts_with('⚠') {
                            self.status = t!("status.cannot_open", path = rel);
                        }
                        return;
                    }
                }
                Some(_) => {}
                None => {
                    if site::insert_in_head(&self.page.doc.to_saved_html().html, "<style></style>").is_none() {
                        self.status = t("status.css_no_head");
                        return;
                    }
                }
            }
            Some(target)
        } else {
            None
        };
        let mut changed = false;
        if let Some(title) = title {
            if !self.set_page_title(title.trim()) {
                return;
            }
            changed = true;
        }
        if let Some(target) = target {
            // Un aviso anterior no cuenta como el rechazo de este paso (ver más abajo).
            self.status.clear();
            let css_style = self.css_style();
            let done = match target {
                Some(target) => self.edit_sheet(target.style, target.file.as_deref(), "step.page_props", |css| {
                    with_page_style(css, &style, &css_style).filter(|new| new != css)
                }),
                None => {
                    let css = with_page_style("", &style, &css_style).unwrap_or_default();
                    let html = self.page.doc.to_saved_html().html;
                    match site::insert_in_head(&html, &format!("<style>\n{css}</style>")) {
                        Some(out) => self.run(Box::new(ReplaceDocument::new(&out, self.page.doc.dialect()).named(StepName::new("step.page_props")))).is_some(),
                        None => {
                            self.status = t("status.css_no_head");
                            return;
                        }
                    }
                }
            };
            if !done && self.status.starts_with('⚠') {
                // El título ya quedó aplicado (es un paso aparte, que se puede deshacer): el motivo
                // del rechazo no se pisa con «aplicado».
                return;
            }
            changed |= done;
        }
        self.status = t(if changed { "status.page_props_applied" } else { "status.page_props_unchanged" });
    }

    /// Pone el título de la página: el texto de su `<title>` o, si no tiene, uno nuevo en el
    /// `<head>`. `false` (con el aviso) si no se pudo.
    fn set_page_title(&mut self, title: &str) -> bool {
        match self.page.doc.find_tag("title") {
            Some(id) => self.run(Box::new(SetText::new(id, title.to_string()))).is_some(),
            None if title.is_empty() => true,
            None => {
                let html = self.page.doc.to_saved_html().html;
                let escaped = title.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
                match site::insert_in_head(&html, &format!("<title>{escaped}</title>")) {
                    Some(out) => self.run(Box::new(ReplaceDocument::new(&out, self.page.doc.dialect()).named(StepName::new("step.page_props")))).is_some(),
                    None => {
                        self.status = t("status.css_no_head");
                        false
                    }
                }
            }
        }
    }

    /// Hojas de estilo de la página, en orden: cada `<style>` y cada `.css` del sitio enlazado
    /// (el enlace se resuelve desde la carpeta del documento o la de su `<base>`).
    fn style_sources(&self) -> Vec<StyleSource> {
        let links = self.link_base();
        self.page.doc
            .sheets()
            .into_iter()
            .filter_map(|sheet| match sheet {
                Sheet::Inline { style, .. } => Some(StyleSource { style, file: None }),
                Sheet::Linked { href } => links.resolve(&href)
                    .filter(|rel| rel.to_ascii_lowercase().ends_with(".css"))
                    .map(|rel| StyleSource { style: 0, file: Some(rel) }),
            })
            .collect()
    }

    /// Aplica `edit` al CSS de una hoja: el `.css` `file` (que queda abierto con el cambio sin
    /// guardar) o el `<style>` `style` (un comando del documento). Ambos se pueden deshacer.
    /// `key` es la clave `step.*` del paso: en un `.css`, con el archivo como dato `file`.
    fn edit_sheet(&mut self, style: NodeId, file: Option<&str>, key: &str, edit: impl FnOnce(&str) -> Option<String>) -> bool {
        match file {
            Some(rel) => {
                let Some(i) = self.load_buffer(rel) else { return false };
                let Some(new) = edit(&self.text_files[i].text) else { return false };
                self.commit_text(i, new, StepName::new(key).arg("file", rel));
                self.page.code_dirty = true;
                true
            }
            None => {
                if self.server_refuses(Some(ServerCheck::Text(style))) {
                    return false;
                }
                let Some(new) = self.page.doc.style_css(style).and_then(|css| edit(&css)) else { return false };
                self.run(Box::new(SetText::new(style, new))).is_some()
            }
        }
    }

    /// Las reglas de la hoja (para localizar la número `index`).
    fn sheet_rule(&mut self, style: NodeId, file: Option<&str>, index: usize) -> Option<temiktli_core::CssRule> {
        let css = match file {
            Some(rel) => self.load_buffer(rel).map(|i| self.text_files[i].text.clone()),
            None => self.page.doc.style_css(style),
        }?;
        parse_rules(&css).into_iter().nth(index)
    }

    /// Cómo escribe el CSS nuevo: la sangría y la línea en blanco de Preferencias.
    fn css_style(&self) -> CssStyle {
        CssStyle { unit: self.prefs.css_unit(), blank_line: self.prefs.css_blank_line }
    }

    fn add_css_rule(&mut self, style: NodeId, file: Option<&str>, selector: &str, context: Option<&str>) {
        let css_style = self.css_style();
        if self.edit_sheet(style, file, "step.add_rule", |css| add_rule(css, selector, context, &css_style)) {
            self.status = t!("status.rule_added", selector = selector.trim());
        } else if !self.status.starts_with('⚠') {
            self.status = t("status.invalid_selector");
        }
    }

    fn remove_css_rule(&mut self, style: NodeId, file: Option<&str>, index: usize) {
        let Some(rule) = self.sheet_rule(style, file, index) else { return };
        let selector = rule.selector.clone();
        if self.edit_sheet(style, file, "step.remove_rule", |css| Some(remove_rule(css, &rule))) {
            self.status = t!("status.rule_removed", selector = selector);
        }
    }

    fn set_css_selector(&mut self, style: NodeId, file: Option<&str>, index: usize, selector: &str) {
        let Some(rule) = self.sheet_rule(style, file, index) else { return };
        if !self.edit_sheet(style, file, "step.set_selector", |css| set_selector(css, &rule, selector)) && !self.status.starts_with('⚠') {
            self.status = t("status.invalid_selector");
        }
    }

    /// Crea un `<style>` vacío al final del `<head>` para definir estilos en la página.
    fn add_style_block(&mut self) {
        if self.server_refuses(Some(ServerCheck::NeedsHead)) {
            return;
        }
        let html = self.page.doc.to_saved_html().html;
        match site::insert_in_head(&html, "<style>\n</style>") {
            Some(out) => {
                if self.run(Box::new(ReplaceDocument::new(&out, self.page.doc.dialect()).named(StepName::new("step.add_style_block")))).is_some() {
                    self.status = t("status.style_added");
                }
            }
            None => self.status = t("status.css_no_head"),
        }
    }

    /// Cambia una declaración de una regla de un `.css` externo. La hoja pasa a estar
    /// abierta (y con cambios sin guardar) como si se hubiera editado en su pestaña.
    fn set_file_decl(&mut self, rel: &str, rule: usize, name: &str, value: Option<&str>) {
        let Some(i) = self.load_buffer(rel) else { return };
        let css_style = self.css_style();
        let text = &self.text_files[i].text;
        let edited = parse_rules(text).get(rule).and_then(|r| set_decl(text, r, name, value, &css_style));
        let Some(new) = edited else {
            self.status = t("status.invalid_declaration");
            return;
        };
        self.commit_text(i, new, StepName::new("step.set_decl").arg("prop", name).arg("file", rel));
        self.page.code_dirty = true; // si esa hoja está en pantalla, se actualiza
    }

    /// Cambia el texto de la pestaña abierta `i` dejando el cambio en el historial. Lo que llega
    /// de fuera de la vista de código (un reemplazo en el sitio, una página rehecha desde su
    /// plantilla) puede traer `\r\n`: se deja con `\n`, como todo texto de pestaña.
    fn commit_text(&mut self, i: usize, new: String, name: StepName) {
        let new = if new.contains('\r') { lf(&new) } else { new };
        let before = std::mem::replace(&mut self.text_files[i].text, new.clone());
        self.page.undo_log.push(Step::Text(TextEdit { file: self.text_files[i].key.clone(), before, after: new, name }));
        self.page.redo_log.clear();
        self.tab_text_changed(i);
    }

    /// El texto de la pestaña `i` cambió: si es una hoja de estilo, el lienzo la vuelve a pedir
    /// para ver lo editado. Las demás no le llegan desde su pestaña, así que no hay nada que pedir.
    fn tab_text_changed(&self, i: usize) {
        if filekind::is_sheet(&self.text_files[i].rel) {
            self.sync_overrides();
            self.refresh_canvas_css();
        }
    }

    /// Aplica a varios archivos el reemplazo calculado en el panel, tras confirmarlo. Lo
    /// aplicado queda sin guardar y se deshace paso a paso: cada página (la del lienzo, las
    /// abiertas y las que se abren para esto, inactivas) como un paso de la suya, y los demás
    /// archivos (hojas, un `.js`…) como pestañas con cambios. Los de buscar en las pestañas
    /// (`SiteEdit::tab`) van a la suya y no abren ninguna.
    fn replace_in_site(&mut self, count: usize, files: Vec<SiteEdit>) {
        if files.is_empty() {
            return;
        }
        let answer = MessageDialog::new()
            .set_level(MessageLevel::Warning)
            .set_title(t("dialog.replace_in_files_title"))
            .set_description(t!("dialog.replace_in_files_text", count = count, files = files.len()))
            .set_buttons(MessageButtons::YesNo)
            .show();
        if answer != MessageDialogResult::Yes {
            self.status = t("status.replace_cancelled");
            return;
        }
        let (mut done, mut stale, mut locked) = (0, 0, None);
        for f in files {
            // Solo los tipos en los que busca «Buscar en el sitio»: el panel no manda otros.
            if f.tab.is_none() && !filekind::searchable(&f.path) {
                continue;
            }
            let result = if let Some(tab) = &f.tab {
                match open_place(tab, self.page.id, &self.pages, &self.text_files) {
                    Some(OpenPlace::Canvas) => self.replace_in_canvas_page(&f),
                    Some(OpenPlace::Page(i)) => sitesearch::replace_in_page(&mut self.pages[i], &f, REPLACE_IN_TABS),
                    Some(OpenPlace::File(i)) => self.replace_in_file(i, f),
                    // Se cerró desde la búsqueda.
                    None => SiteReplace::Stale,
                }
            } else if site::rel_key(&f.path) == site::rel_key(&self.doc_rel()) {
                self.replace_in_canvas_page(&f)
            } else if site::is_page(&f.path) {
                self.replace_in_other_page(&f)
            } else {
                let Some(i) = self.load_buffer(&f.path) else { stale += 1; continue };
                self.replace_in_file(i, f)
            };
            match result {
                SiteReplace::Done => done += 1,
                SiteReplace::Stale => stale += 1,
                SiteReplace::Locked(why) => locked = locked.or(Some(why)),
            }
        }
        self.page.code_dirty = true;
        let mut msg = t!("status.replaced_in_files", n = done);
        if stale > 0 {
            msg.push_str(&t!("status.replaced_stale", n = stale));
        }
        // Si una página rechazó el cambio (su plantilla, un elemento de biblioteca), el aviso va
        // delante del resultado.
        if let Some(why) = locked {
            msg = format!("{why} {msg}");
        }
        self.status = msg;
    }

    /// «Reemplazar en el sitio» en el archivo de código abierto `i`.
    fn replace_in_file(&mut self, i: usize, f: SiteEdit) -> SiteReplace {
        if self.text_files[i].text.encode_utf16().count() != f.from_len || !sitesearch::same_text(&f, &self.text_files[i].text) {
            return SiteReplace::Stale;
        }
        if let Some(why) = tab_refuses(&self.text_files[i].rel, &self.text_files[i].text, &f.text) {
            return SiteReplace::Locked(why);
        }
        let step = replace_step(&f);
        self.commit_text(i, f.text, StepName::new(step));
        SiteReplace::Done
    }

    /// «Reemplazar en el sitio» en la página del lienzo, como un comando más de su deshacer. El
    /// menú leyó su texto de vista: con él se mide, y lo que devuelve recibe su fin de línea.
    fn replace_in_canvas_page(&mut self, f: &SiteEdit) -> SiteReplace {
        let before = self.page.doc.to_saved_html().html;
        if !sitesearch::same_text(f, &before) {
            return SiteReplace::Stale;
        }
        let Some(text) = eol::replacement(&before, f.from_len, &f.text) else {
            return SiteReplace::Stale;
        };
        let step = ReplaceDocument::new(&text, self.page.doc.dialect()).named(StepName::new(replace_step(f)));
        if self.run_guarded(Box::new(step), Guard::Typed).is_some() {
            self.page.code_force = true;
            SiteReplace::Done
        } else if let Err(why) = guard_locked(&before, &text)
            && !self.page.doc.is_server()
        {
            SiteReplace::Locked(why)
        } else {
            SiteReplace::Stale
        }
    }

    /// «Reemplazar en el sitio» en una página que no es la del lienzo: si ya está abierta, en ella;
    /// si no, se abre (inactiva, con su pestaña al final) solo si el cambio se aplica. En los dos
    /// casos queda con cambios y con el reemplazo como un paso de su deshacer (`replace_page_text`).
    fn replace_in_other_page(&mut self, f: &SiteEdit) -> SiteReplace {
        let Some(abs) = self.site_root().and_then(|r| site::resolve_in_root(&r, &f.path)) else {
            return SiteReplace::Stale;
        };
        let key = site::file_key(&abs);
        // La del lienzo, nombrada por otro camino.
        if self.page.path.as_deref().is_some_and(|p| site::file_key(p) == key) {
            return self.replace_in_canvas_page(f);
        }
        if let Some(i) = self.inactive_page(&key) {
            return sitesearch::replace_in_page(&mut self.pages[i], f, REPLACE_IN_SITE);
        }
        // Abierto como texto (una página puesta al día por su plantilla): la página nace de él y
        // el búfer se cierra, así que se queda abierta aunque el reemplazo no se aplique.
        let from_buffer = self.find_buf(&key).is_some();
        let mut page = match self.load_page(&abs, self.page.root.clone()) {
            Ok(page) => page,
            Err(_) => return SiteReplace::Stale,
        };
        let result = sitesearch::replace_in_page(&mut page, f, REPLACE_IN_SITE);
        if result == SiteReplace::Done || from_buffer {
            self.tabs.add(tabs::TabId::Page(page.id));
            self.pages.push(page);
        }
        result
    }

    /// Fija el texto de una pestaña (abriéndola si hace falta) como resultado de deshacer o
    /// rehacer. Si no es lo que se esperaba (`from`), no la toca: hay cambios posteriores (de otra
    /// página o escritos en su pestaña) que se perderían, y el paso ya no vale (`Stale`, con aviso).
    fn restore_text(&mut self, edit: &TextEdit, from: &str, to: &str) -> Restored {
        let i = match self.find_buf(&edit.file) {
            Some(i) => i,
            None => {
                let Some(rel) = self.rel_of_key(&edit.file) else {
                    // Fuera del sitio de la página: no hay forma de nombrarlo para abrirlo.
                    self.status = t!("status.undo_file_gone", file = edit.file.display());
                    return Restored::Stale;
                };
                // El archivo está abierto ahora como página: ya no tiene búfer (`load_buffer` no lo
                // abriría) y el paso nunca podría aplicarse.
                if find_page(&self.open_pages(), &edit.file).is_some() {
                    self.status = t!("status.undo_now_page", file = rel);
                    return Restored::Stale;
                }
                let Some(i) = self.load_buffer(&rel) else { return Restored::Failed };
                i
            }
        };
        if !text_step_applies(&self.text_files[i].text, from) {
            self.status = t!("status.undo_stale", file = self.text_files[i].rel);
            return Restored::Stale;
        }
        self.text_files[i].text = to.to_string();
        self.tab_text_changed(i);
        self.page.code_dirty = true;
        self.page.code_force = true;
        Restored::Done
    }

    /// Posición estructural de la selección: sobrevive a un reemplazo del documento entero.
    fn selection_key(&self) -> Option<Vec<usize>> {
        self.page.selection.and_then(|id| self.page.doc.structural_key(id))
    }

    /// Si el paso recargó el documento (los ids ya no valen), vuelve a seleccionar lo que
    /// ocupa la misma posición. Para cambios puntuales la selección ya se conserva por id.
    fn restore_selection(&mut self, patches: &[Patch], key: Option<Vec<usize>>) {
        if patches.contains(&Patch::Reload) {
            self.page.selection = key.and_then(|k| self.page.doc.node_at_key(&k));
            self.highlight();
        }
    }

    /// Deshace el último paso sin proyectarlo: su nombre y, si era del documento, sus parches
    /// (`None` en un paso de hoja, que ya dejó su pestaña al día). `None` si no hay nada que
    /// deshacer o el paso no se pudo aplicar: si su archivo cambió después, el paso se descarta;
    /// si no se pudo leer, sigue siendo el último. En ambos casos `restore_text` dejó el aviso.
    fn step_back(&mut self) -> Option<(StepName, Option<Vec<Patch>>)> {
        match self.page.undo_log.pop()? {
            Step::Doc => {
                let (name, patches) = self.page.history.undo(&mut self.page.doc)?;
                if name.key == disk::RELOAD_STEP {
                    self.page.disk.reload_undone();
                }
                self.page.redo_log.push(Step::Doc);
                Some((name, Some(patches)))
            }
            Step::Text(e) => {
                let restored = self.restore_text(&e, &e.after, &e.before);
                if restored == Restored::Done && e.name.key == disk::RELOAD_STEP && let Some(i) = self.find_buf(&e.file) {
                    self.text_files[i].disk.reload_undone();
                }
                let name = (restored == Restored::Done).then(|| e.name.clone());
                settle_text_step(e, restored, &mut self.page.undo_log, &mut self.page.redo_log);
                name.map(|n| (n, None))
            }
        }
    }

    /// Como `step_back`, rehaciendo el próximo paso.
    fn step_forward(&mut self) -> Option<(StepName, Option<Vec<Patch>>)> {
        match self.page.redo_log.pop()? {
            Step::Doc => {
                let (name, patches) = self.page.history.redo(&mut self.page.doc)?;
                if name.key == disk::RELOAD_STEP {
                    self.page.disk.reload_redone();
                }
                self.page.undo_log.push(Step::Doc);
                Some((name, Some(patches)))
            }
            Step::Text(e) => {
                let restored = self.restore_text(&e, &e.before, &e.after);
                if restored == Restored::Done && e.name.key == disk::RELOAD_STEP && let Some(i) = self.find_buf(&e.file) {
                    self.text_files[i].disk.reload_redone();
                }
                let name = (restored == Restored::Done).then(|| e.name.clone());
                settle_text_step(e, restored, &mut self.page.redo_log, &mut self.page.undo_log);
                name.map(|n| (n, None))
            }
        }
    }

    fn undo(&mut self) {
        if self.page.undo_log.is_empty() {
            self.status = t("status.nothing_to_undo");
            return;
        }
        let key = self.selection_key();
        match self.step_back() {
            Some((name, Some(patches))) => {
                self.after_history(&t!("status.undo", label = name.text()), &patches);
                self.restore_selection(&patches, key);
            }
            Some((name, None)) => self.status = t!("status.undo", label = name.text()),
            None => {}
        }
    }

    fn redo(&mut self) {
        if self.page.redo_log.is_empty() {
            self.status = t("status.nothing_to_redo");
            return;
        }
        let key = self.selection_key();
        match self.step_forward() {
            Some((name, Some(patches))) => {
                self.after_history(&t!("status.redo", label = name.text()), &patches);
                self.restore_selection(&patches, key);
            }
            Some((name, None)) => self.status = t!("status.redo", label = name.text()),
            None => {}
        }
    }

    /// Historial: deshace o rehace hasta que queden `done` pasos hechos, como una serie de
    /// deshacer/rehacer, pero el lienzo, el código y el panel se refrescan una sola vez al final
    /// (una recarga si cambió más de un paso del documento) y la selección se busca por la
    /// posición que tenía antes. Si un paso no se puede aplicar, se para ahí con su aviso.
    fn history_go_to(&mut self, done: usize) {
        let Some((back, n)) = history_moves(self.page.undo_log.len(), done, self.page.redo_log.len()) else { return };
        let key = self.selection_key();
        let mut doc_patches = Vec::new();
        let mut doc_steps = 0;
        let mut stopped = false;
        for _ in 0..n {
            match if back { self.step_back() } else { self.step_forward() } {
                Some((_, Some(patches))) => {
                    doc_steps += 1;
                    doc_patches = patches;
                }
                Some((_, None)) => {}
                None => {
                    stopped = true;
                    break;
                }
            }
        }
        // El paso que falló dejó su aviso (`restore_text`): se conserva.
        let status = if stopped {
            self.status.clone()
        } else {
            match history_names(&self.page.undo_log, &self.page.history.undo_names()).last() {
                Some(name) => t!("status.history_jump", name = name.text()),
                None => t("status.history_start"),
            }
        };
        if doc_steps > 0 {
            let patches = if doc_steps > 1 { vec![Patch::Reload] } else { doc_patches };
            self.after_history(&status, &patches);
            self.restore_selection(&patches, key);
        } else {
            self.status = status;
        }
    }

    fn set_file_text(&mut self, key: &Path, text: String) {
        let Some(i) = self.find_buf(key) else { return };
        if self.text_files[i].text == text {
            return;
        }
        if let Some(why) = tab_refuses(&self.text_files[i].rel, &self.text_files[i].text, &text) {
            // La vista de código, que ya enseña lo tecleado, vuelve al texto que vale.
            self.status = why;
            self.stale_tab = true;
            return;
        }
        self.text_files[i].text = text;
        self.tab_text_changed(i);
    }

    fn link_css(&mut self, rel: &str) {
        if self.server_refuses(Some(ServerCheck::NeedsHead)) {
            return;
        }
        let html = self.page.doc.to_saved_html().html;
        // Desde la carpeta del documento (una plantilla está en Templates/).
        let href = self.link_base().href(rel);
        if site::is_linked(&html, &href) {
            self.status = t!("status.css_already_linked", path = rel);
        } else if let Some(linked) = site::insert_link(&html, &href) {
            if self.run(Box::new(ReplaceDocument::new(&linked, self.page.doc.dialect()).named(StepName::new("step.link_css").arg("file", rel)))).is_some() {
                self.status = t!("status.css_linked", path = rel);
                // Se muestra el HTML para que se vea la etiqueta insertada.
                self.show_code();
                self.activate(None);
            }
        } else {
            self.status = t("status.css_no_head");
        }
    }

    /// Abre otro documento HTML de la carpeta del sitio en su pestaña (o activa la que ya lo tiene).
    fn open_path(&mut self, rel: &str) {
        if !site::is_page(rel) {
            self.status = t("status.html_only");
            return;
        }
        let Some(abs) = self.site_root().and_then(|r| site::resolve_in_root(&r, rel)) else {
            self.status = t!("status.cannot_open", path = rel);
            return;
        };
        match self.open_page(&abs) {
            Ok(()) => self.status = t!("status.opened", path = abs.display()),
            Err(e) => self.status = format!("⚠ {e}"),
        }
    }

    /// Comprueba los enlaces de la carpeta del sitio y envía el informe al menú Revisión. El
    /// documento y las pestañas abiertas cuentan con sus cambios sin guardar.
    fn check_links(&mut self) {
        // Una revisión del sitio en marcha no debe pisar después esta lista.
        self.site_review_run += 1;
        let run = self.site_review_run;
        self.site_checked = Some(self.site_root());
        let Some((root, open)) = self.site_with_open() else {
            self.show_links("null");
            return;
        };
        let started = self.in_background(move || {
            let json = serde_json::to_string(&fileops::check_site_links(&root, &open)).expect("json");
            FromWebview::LinksChecked { run, json }
        });
        if !started {
            self.show_links("null");
        }
    }

    fn show_links(&self, json: &str) {
        eval(&self.popup, &format!("window.__popup && window.__popup.links({json})"));
    }

    /// La carpeta del sitio y lo abierto en ella, con sus cambios sin guardar.
    fn site_with_open(&self) -> Option<(PathBuf, Vec<(String, String)>)> {
        let root = self.site_root()?;
        let mut open = vec![(self.doc_rel(), self.page.doc.to_saved_html().html)];
        open.extend(self.open_buffers(&root));
        Some((root, open))
    }

    /// Revisa las páginas y plantillas del sitio en otro hilo, para no parar la ventana; el
    /// resultado vuelve como `SiteReviewed`. Las abiertas cuentan con sus cambios sin guardar.
    fn review_site(&mut self) {
        self.site_review_run += 1;
        let run = self.site_review_run;
        self.site_checked = Some(self.site_root());
        let Some(root) = self.site_root() else {
            self.show_site_review("null");
            return;
        };
        let mut open: Vec<(String, String)> = self
            .page_rels(&root)
            .into_iter()
            .filter_map(|(id, rel)| {
                let page = self.all_pages().find(|p| p.id == id).filter(|p| p.dirty)?;
                Some((rel, page.doc.to_saved_html().html))
            })
            .collect();
        open.extend(self.text_files.iter().filter(|c| c.dirty()).filter_map(|c| Some((buffer_rel(&root, c)?, c.text.clone()))));
        let started = self.in_background(move || {
            let json = serde_json::to_string(&fileops::review_site(&root, &open)).expect("json");
            FromWebview::SiteReviewed { run, json }
        });
        if !started {
            self.show_site_review("null");
        }
    }

    fn show_site_review(&self, json: &str) {
        eval(&self.popup, &format!("window.__popup && window.__popup.siteReview({json})"));
    }

    // ---------- Recursos del sitio ----------

    /// Envía al panel los recursos del sitio (con lo abierto y sin guardar incluido).
    fn list_assets(&mut self) {
        self.site_assets_run += 1;
        let run = self.site_assets_run;
        let Some((root, open)) = self.site_with_open() else {
            self.show_assets("null");
            return;
        };
        self.in_background(move || {
            let json = serde_json::to_string(&fileops::site_assets(&root, &open)).expect("json");
            FromWebview::AssetsListed { run, json }
        });
    }

    fn show_assets(&self, json: &str) {
        eval(&self.panel, &format!("window.__panel && window.__panel.assets({json})"));
    }

    /// Inserta un vídeo o un audio del sitio donde iría un elemento nuevo.
    fn insert_media(&mut self, rel: &str) {
        let Some(root) = self.site_root() else {
            self.status = t("status.image_no_folder");
            return;
        };
        if assets::kind_of(rel) != AssetKind::Media || site::resolve_in_root(&root, rel).is_none() {
            self.status = t!("status.media_cannot_insert", path = rel);
            return;
        }
        let tag = dropfile::media_tag(rel);
        let attrs = vec![
            ("src".to_string(), self.link_base().href(rel)),
            ("controls".to_string(), String::new()),
        ];
        if self.insert_with(tag.into(), attrs) {
            self.status = t!("status.media_inserted", path = rel);
        }
    }

    /// Contesta a la vista de código qué se escribe para el archivo `path` en `at` de la pestaña `tab`. Si
    /// ahí lo impide la plantilla o la biblioteca, o el archivo no está, avisa y no contesta.
    fn file_piece(&mut self, path: &str, context: &str, at: usize, tab: &str) {
        if !code_edit_target(Some(&self.active_tab_id()), tab) {
            return;
        }
        let Some(root) = self.site_root() else {
            self.status = t("status.image_no_folder");
            return;
        };
        if !site::resolve_in_root(&root, path).is_some_and(|p| p.is_file()) {
            self.status = t!("status.file_cannot_insert", path = path);
            return;
        }
        let buf = self.active_file.as_deref().and_then(|k| self.find_buf(k)).map(|i| &self.text_files[i]);
        let (before, href) = match buf {
            None => (eol::view_text(&self.page.doc.to_saved_html().html).into_owned(), self.link_base().href(path)),
            Some(b) if filekind::tab_lang(&b.rel) == filekind::Lang::Html => {
                (b.text.clone(), relink::LinkBase::of(&b.text, &b.rel, &fileops::site_folders(Some(&root))).href(path))
            }
            Some(b) => (b.text.clone(), relink::href_from(&b.rel, path)),
        };
        let text = dropfile::piece(path, &href, context);
        let Some(byte) = dropfile::byte_at(&before, at) else { return };
        let after = format!("{}{text}{}", &before[..byte], &before[byte..]);
        let refused = match buf {
            None => guard_locked(&before, &after).err(),
            Some(b) => tab_refuses(&b.rel, &before, &after),
        };
        if let Some(why) = refused {
            self.status = why;
            return;
        }
        let json = serde_json::json!({ "text": text, "at": at, "name": path });
        eval(&self.code, &format!("window.__code && window.__code.insertFile({json})"));
    }

    /// Carga un script del sitio en la página: `<script src>` antes de `</body>`.
    fn add_script(&mut self, rel: &str) {
        if assets::kind_of(rel) != AssetKind::Script {
            self.status = t!("status.media_cannot_insert", path = rel);
            return;
        }
        if self.server_refuses(Some(ServerCheck::NeedsBody)) {
            return;
        }
        let html = self.page.doc.to_saved_html().html;
        let src = self.link_base().href(rel);
        if site::has_script(&html, &src) {
            self.status = t!("status.script_already", path = rel);
        } else if let Some(out) = site::insert_script(&html, &src) {
            if self.run(Box::new(ReplaceDocument::new(&out, self.page.doc.dialect()).named(StepName::new("step.add_script").arg("file", rel)))).is_some() {
                self.status = t!("status.script_added", path = rel);
            }
        } else {
            self.status = t("status.script_no_body");
        }
    }

    // ---------- Plantillas ----------

    fn is_template(&self) -> bool {
        is_template_page(&self.page)
    }

    /// «Guardar como plantilla»: el documento pasa a ser una plantilla `.dwt` (por omisión en
    /// `Templates/` del sitio) con regiones editables, y sus enlaces relativos se reescriben
    /// para seguir funcionando desde allí. Es un cambio que se puede deshacer, como «Guardar como».
    fn save_as_template(&mut self) {
        if self.server_refuses(Some(ServerCheck::Unavailable)) {
            return;
        }
        let Some(root) = self.site_root() else {
            self.status = t("status.template_need_site");
            return;
        };
        let dir = root.join(template::TEMPLATES_DIR);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.status = t!("status.file_create_failed", path = template::TEMPLATES_DIR, error = e);
            return;
        }
        let stem = Path::new(&self.file_name()).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let Some(mut target) = FileDialog::new()
            .add_filter(t("dialog.template_filter"), &[template::TEMPLATE_EXT])
            .set_directory(&dir)
            .set_file_name(format!("{stem}.{}", template::TEMPLATE_EXT))
            .save_file()
        else {
            return;
        };
        if !target.extension().is_some_and(|e| e.eq_ignore_ascii_case(template::TEMPLATE_EXT)) {
            target.set_extension(template::TEMPLATE_EXT);
        }
        // Antes de convertir la página: si el destino está abierto en otra pestaña, no se guarda.
        if self.target_taken(&target, false) {
            return;
        }
        let html = self.page.doc.to_saved_html().html;
        let mut tpl = match template::make_template(&html) {
            Ok(t) => t,
            Err(e) => {
                self.status = format!("⚠ {e}");
                return;
            }
        };
        // Desde la carpeta de la plantilla, los enlaces relativos siguen apuntando a lo mismo.
        let (new_root, new_dir) = site_layout(Some(&target), self.page.root.as_deref());
        if let (Some(new_root), Some(name)) = (new_root, target.file_name())
            && same_dir(&new_root, &root)
        {
            let new_rel = format!("{new_dir}{}", name.to_string_lossy());
            tpl = relink::rebase(&tpl, relink::Kind::Html, &self.doc_rel(), &new_rel).0;
        }
        if tpl != html {
            let key = self.selection_key();
            // Las marcas de página pasan a ser de plantilla: no es editar lo bloqueado.
            if let Some(patches) = self.run_unlocked(Box::new(ReplaceDocument::new(&tpl, self.page.doc.dialect()).named(StepName::new("step.make_template")))) {
                self.restore_selection(&patches, key);
            }
        }
        if self.save_to(target) {
            self.status = format!("{}{}", t!("status.template_created", path = self.doc_rel()), self.status);
        }
    }

    /// «Nueva página desde plantilla»: elige una plantilla y dónde crear la página, la escribe
    /// (con los enlaces reescritos para su carpeta) y la abre.
    fn new_page_from_template(&mut self) {
        let Some(root) = self.site_root() else {
            self.status = t("status.template_need_site");
            return;
        };
        let Some(tpl_path) = FileDialog::new()
            .add_filter(t("dialog.template_filter"), &[template::TEMPLATE_EXT])
            .set_directory(root.join(template::TEMPLATES_DIR))
            .pick_file()
        else {
            return;
        };
        let Some(tpl_rel) = rel_within(&root, &tpl_path) else {
            self.status = t("status.template_outside");
            return;
        };
        let (tpl_text, encoding) = match encoding::read(&tpl_path) {
            Ok(Some(read)) => read,
            Ok(None) => {
                self.status = t!("status.unknown_encoding", path = tpl_rel);
                return;
            }
            Err(e) => {
                self.status = t!("status.cannot_read", path = tpl_rel, error = e);
                return;
            }
        };
        let Some(page) = FileDialog::new()
            .add_filter("HTML", &["html", "htm"])
            .set_directory(&root)
            .set_file_name(t("app.new_file_name"))
            .save_file()
        else {
            return;
        };
        let Some(page_rel) = rel_for_new(&root, &page) else {
            self.status = t("status.template_outside");
            return;
        };
        // Un archivo abierto en una pestaña (también la del lienzo) no se pisa desde el disco: su
        // pestaña seguiría con el texto de antes y, al guardarla, borraría la página nueva.
        if self.target_taken(&page, true) {
            return;
        }
        let here = relink::rebase(&tpl_text, relink::Kind::Html, &tpl_rel, &page_rel).0;
        let html = match template::instance_from_template(&here, &format!("/{tpl_rel}")) {
            Ok(h) => h,
            Err(e) => {
                self.status = format!("⚠ {e}");
                return;
            }
        };
        // Con la codificación de la plantilla, que es la que declara su `<head>`.
        let bytes = encoding.encode(&eol::to_disk(&lf(&html), eol::default_eol(&self.prefs)));
        let written = bytes.map_err(|e| unencodable_text(e, encoding)).and_then(|bytes| {
            let kept = backups::keep_original(backup_store().as_deref(), &page)?;
            std::fs::write(&page, bytes).map_err(|e| e.to_string())?;
            Ok(kept)
        });
        let kept = match written {
            Ok(k) => k,
            Err(e) => {
                self.status = t!("status.save_failed", error = e);
                return;
            }
        };
        match self.open_page(&page) {
            Ok(()) => {
                self.status = t!("status.page_from_template", path = page_rel, template = tpl_rel);
                self.status.push_str(&beside_note(kept.as_slice()));
            }
            Err(e) => self.status = format!("⚠ {e}"),
        }
    }

    /// Marca el elemento seleccionado de la plantilla abierta como región editable. Con el
    /// `<body>` seleccionado, la región es su contenido.
    fn make_region(&mut self, name: &str) {
        if self.server_refuses(Some(ServerCheck::Unavailable)) {
            return;
        }
        if !self.is_template() {
            self.status = t("status.region_only_template");
            return;
        }
        let Some(id) = self.page.selection else {
            self.status = t("status.region_select");
            return;
        };
        let html = self.page.doc.to_saved_html().html;
        let tag = self.page.doc.tag(id).unwrap_or_default();
        let range = self.page.doc.source_index(&html).and_then(|index| match tag.as_str() {
            "html" | "head" => None,
            "body" => index.inner_range(id),
            _ => index.outer_range(id),
        });
        let Some(range) = range else {
            self.status = t("status.region_select");
            return;
        };
        match template::wrap_in_region(&html, range, name) {
            Ok(out) => {
                let key = self.selection_key();
                let step = StepName::new("step.make_region").arg("name", name.trim());
                if let Some(patches) = self.run(Box::new(ReplaceDocument::new(&out, self.page.doc.dialect()).named(step))) {
                    self.restore_selection(&patches, key);
                }
                self.status = t!("status.region_created", name = name.trim());
            }
            Err(e) => self.status = format!("⚠ {e}"),
        }
    }

    /// Tras guardar la plantilla de `self.page` (la del lienzo, o una inactiva con
    /// `with_inactive_page`): reconstruye cada página hecha con ella (conservando sus regiones).
    /// Las abiertas como páginas (inactivas: la plantilla es la de `self.page`) cambian en memoria,
    /// como un paso de su deshacer; las demás quedan como pestañas de texto sin guardar. Añade el
    /// resultado al aviso.
    fn update_template_pages(&mut self) {
        let Some(root) = self.site_root() else { return };
        let tpl_rel = self.doc_rel();
        let tpl_text = self.page.doc.to_saved_html().html;
        if let Err(e) = template::regions(&tpl_text, template::Marks::Template) {
            self.status.push_str(&format!(" ⚠ {e}"));
            return;
        }
        let (page_rels, open) = self.open_elsewhere(&root);
        let (mut updated, mut dropped, mut failed) = (0, Vec::new(), Vec::new());
        for (rel, text) in fileops::template_pages(&root, &tpl_rel, &open) {
            let here = relink::rebase(&tpl_text, relink::Kind::Html, &tpl_rel, &rel).0;
            match template::update_instance(&here, &format!("/{tpl_rel}"), &text) {
                Ok(up) => {
                    if !up.dropped.is_empty() {
                        dropped.push(format!("{rel} ({})", up.dropped.join(", ")));
                    }
                    if up.html != text {
                        if self.apply_to_page(&page_rels, &rel, up.html, StepName::new("step.update_from_template").arg("file", &tpl_rel)) {
                            updated += 1;
                        } else {
                            failed.push(rel);
                        }
                    }
                }
                Err(e) => failed.push(format!("{rel}: {e}")),
            }
        }
        if updated > 0 {
            self.status.push_str(&t!("status.template_pages_updated", n = updated));
            self.page.code_dirty = true;
        }
        if !dropped.is_empty() {
            self.status.push_str(&t!("status.template_pages_dropped", list = dropped.join("; ")));
        }
        if !failed.is_empty() {
            self.status.push_str(&t!("status.template_pages_failed", list = failed.join("; ")));
        }
    }

    /// Inserta una copia del elemento de biblioteca `rel` del sitio donde está el usuario, como una
    /// pieza (`insert_piece`): en el cursor del código o tras la selección del lienzo. Se lee del
    /// disco, que es lo que tienen las demás páginas.
    fn insert_library_item(&mut self, rel: &str) {
        let in_code = insert_where(self.arrangement, self.last_focus) == "code";
        // Lo que recibe la copia: la página o, en el código, la pestaña de texto activa.
        let active = self.active_file.as_deref().filter(|_| in_code).and_then(|key| self.find_buf(key)).map(|i| &self.text_files[i]);
        let (page, page_rel) = match active {
            Some(buf) => (buf.text.clone(), buf.rel.clone()),
            None => (self.page.doc.to_saved_html().html, self.doc_rel()),
        };
        let Some(root) = self.site_root() else {
            self.status = t("status.library_need_site");
            return;
        };
        let takes = |rel: &str| filekind::tab_lang(rel) == filekind::Lang::Html && !site::is_server_page(rel) && !is_library_item(Path::new(rel));
        if (active.is_none() && self.page.doc.is_server()) || !takes(&page_rel) {
            self.status = t("status.library_only_page");
            return;
        }
        let abs = site::resolve_in_root(&root, rel).filter(|abs| is_library_item(abs));
        let Some((lbi, _)) = abs.and_then(|abs| encoding::read(&abs).ok().flatten()) else {
            self.status = t!("status.cannot_open", path = rel);
            return;
        };
        let Some(copy) = library_copy(&page, &page_rel, &lbi, rel, &fileops::site_folders(Some(&root))) else {
            self.status = t("status.library_only_page");
            return;
        };
        if in_code {
            self.show_code();
            let json = serde_json::json!({ "name": rel, "before": lf(&copy), "after": "", "caret": null });
            let _ = self.code.focus();
            eval(&self.code, &format!("window.__code && window.__code.insertPiece({json})"));
            return;
        }
        let target = self.page.selection.filter(|&id| self.page.doc.is_attached(id)).or_else(|| self.page.doc.find_tag("body"));
        let Some(target) = target else {
            self.status = t("status.no_body");
            return;
        };
        let elements = temiktli_core::fragment_elements(&copy, self.page.doc.dialect());
        self.paste_fragment(target, &copy, elements, &t!("status.library_inserted", file = rel), StepName::new("step.insert_library").arg("file", rel));
    }

    /// El archivo de la pestaña de texto activa, si se ve: con solo el lienzo a la vista, lo que hay
    /// delante es su página.
    fn shown_file(&self) -> Option<&Path> {
        self.active_file.as_deref().filter(|_| self.code_open)
    }

    /// La pestaña de texto activa, si es una página (y no de servidor): lo que se ve no es entonces la
    /// página del lienzo.
    fn active_html_tab(&self) -> Option<usize> {
        let i = self.find_buf(self.shown_file()?)?;
        let rel = &self.text_files[i].rel;
        (filekind::tab_lang(rel) == filekind::Lang::Html && !site::is_server_page(rel)).then_some(i)
    }

    /// La plantilla de la que sale la página activa.
    fn page_template(&self) -> Option<String> {
        match self.active_html_tab() {
            Some(i) => template::template_of(&self.text_files[i].text),
            None => self.page.from_template.clone(),
        }
    }

    /// La página activa, si se le puede aplicar una plantilla: su sitio, su ruta en él y su pestaña de
    /// texto (`None`: es la del lienzo).
    fn template_taker(&self) -> Option<(PathBuf, String, Option<usize>)> {
        let tab = self.active_html_tab();
        // Con delante una pestaña que no es una página (CSS, JS, de servidor) no se actúa sobre la del lienzo.
        if tab.is_none() && self.shown_file().is_some() {
            return None;
        }
        let rel = match tab {
            Some(i) => self.text_files[i].rel.clone(),
            None if self.page.path.is_some() && !self.page.doc.is_server() => self.doc_rel(),
            None => return None,
        };
        Some((self.site_root()?, rel, tab)).filter(|(_, rel, _)| takes_template(rel))
    }

    /// El texto de la página de `template_taker`, con su codificación.
    fn template_taker_text(&self, tab: Option<usize>) -> (String, FileEncoding) {
        match tab {
            Some(i) => (self.text_files[i].text.clone(), self.text_files[i].encoding),
            None => (self.page.doc.to_saved_html().html, self.page.encoding),
        }
    }

    /// Lo que quedaría en la página activa con la plantilla `path`, y dónde (como `template_taker`).
    fn with_template(&self, path: &str, region: &str) -> Result<(temiktli_core::apply::Applied, Option<usize>), String> {
        let (root, rel, tab) = self.template_taker().ok_or_else(|| t("menu.file.apply_template_disabled"))?;
        let (text, encoding) = self.template_taker_text(tab);
        Ok((apply_template_text(&root, path, &text, &rel, encoding, region)?, tab))
    }

    fn send_template_choices(&self) {
        let list = self.template_taker().map(|(root, _, tab)| template_choices(&root, Some(&lf(&self.template_taker_text(tab).0)))).unwrap_or_default();
        let json = serde_json::to_string(&list).expect("json");
        eval(&self.popup, &format!("window.__popup && window.__popup.applyTemplate({json})"));
    }

    /// Dice al menú qué se perdería. La respuesta lleva la elección, por si ya ha cambiado.
    fn check_template(&self, path: &str, region: &str) {
        let (lost, warnings, error) = match self.with_template(path, region) {
            Ok((applied, _)) => (applied.lost, applied.warnings, None),
            Err(why) => (Vec::new(), Vec::new(), Some(why)),
        };
        let json = serde_json::json!({ "path": path, "region": region, "lost": lost, "warnings": warnings, "error": error });
        eval(&self.popup, &format!("window.__popup && window.__popup.applyLost({json})"));
    }

    /// Aplica la plantilla `path` del sitio a la página activa, en un paso que se deshace.
    fn apply_template(&mut self, path: &str, region: &str) {
        let (applied, tab) = match self.with_template(path, region) {
            Ok(done) => done,
            Err(why) => {
                self.status = format!("⚠ {why}");
                return;
            }
        };
        if let Some(i) = tab {
            self.commit_text(i, applied.html, StepName::new("step.apply_template").arg("file", path));
            self.stale_tab = true;
        } else {
            let html = eol::to_disk(&applied.html, self.page.doc_eol);
            if let Err(why) = page_doc(&html, self.page.doc.dialect()) {
                self.status = format!("⚠ {why}");
                return;
            }
            if self.run_unlocked(apply_template_step(&self.page.doc, &html, path)).is_none() {
                return;
            }
            self.page.code_force = true;
        }
        self.status = t!("status.template_applied", file = path);
        if !applied.lost.is_empty() {
            self.status.push_str(&t!("status.template_applied_lost", list = applied.lost.join(" · ")));
        }
        for warning in &applied.warnings {
            self.status.push_str(&format!(" ⚠ {warning}"));
        }
    }

    /// Separa la página activa de su plantilla: quita sus marcas y deja lo demás como está.
    fn detach_template(&mut self) {
        let from = if let Some(i) = self.active_html_tab() {
            template::detach(&self.text_files[i].text).map(|(new, from)| {
                self.commit_text(i, new, detach_template_name(&from));
                self.stale_tab = true;
                from
            })
        } else if let Some((step, from)) = detach_template_step(&self.page.doc) {
            let key = self.selection_key();
            let Some(patches) = self.run_unlocked(step) else { return };
            self.restore_selection(&patches, key);
            self.page.code_force = true;
            Some(from)
        } else {
            None
        };
        self.status = match from {
            Some(from) => t!("status.template_detached", file = from),
            None => t("menu.edit.template_detach_disabled"),
        };
    }

    /// Quita las marcas de la copia en la que está la selección: pasa a ser HTML corriente.
    fn detach_library_item(&mut self) {
        let html = self.page.doc.to_saved_html().html;
        let at = self.page.selection.and_then(|id| self.page.doc.source_index(&html)?.outer_range(id));
        let item = at.and_then(|at| library::items(&html).into_iter().find(|i| i.content.start <= at.start && at.end <= i.content.end));
        let detached = item.and_then(|item| Some((library::detach(&html, item.outer.start)?, item.path)));
        let Some((new, file)) = detached.filter(|_| !self.page.doc.is_server()) else {
            self.status = t("status.library_select");
            return;
        };
        // Se salta la vigilancia del elemento, no la de la plantilla.
        if template::changes_locked_text(&html, &new) {
            self.status = t("status.template_locked");
            return;
        }
        let key = self.selection_key();
        let step = ReplaceDocument::new(&new, self.page.doc.dialect()).named(StepName::new("step.detach_library").arg("file", &file));
        if let Some(patches) = self.run_unlocked(Box::new(step)) {
            self.restore_selection(&patches, key);
            self.page.code_force = true;
            self.status = t!("status.library_detached", file = file);
        }
    }

    /// ¿Vale la selección para crear un elemento de biblioteca? Lo que depende del texto se mira al
    /// crearlo (`make_library_item`).
    fn can_make_library(&self) -> bool {
        let Some(path) = self.page.path.as_deref() else { return false };
        !self.page.doc.is_server()
            && !is_library_item(path)
            && self.page.selection.is_some_and(|id| {
                self.lock_of(id).is_none() && !matches!(self.page.doc.tag(id).as_deref(), Some("html" | "head") | None)
            })
    }

    /// Guarda lo seleccionado (con el `<body>`, su contenido) como `Library/<name>.lbi`, sin pisar
    /// nada, y lo rodea en la página con las marcas de su copia.
    fn create_library_item(&mut self, name: &str) {
        let Some(root) = self.site_root().filter(|_| self.page.path.is_some()) else {
            self.status = t("status.library_need_site");
            return;
        };
        let Some(file_name) = site::library_file_name(name) else {
            self.status = t("status.library_bad_name");
            return;
        };
        let rel = format!("{}/{file_name}", library::LIBRARY_DIR);
        let html = self.page.doc.to_saved_html().html;
        let range = self.page.selection.filter(|_| self.can_make_library()).and_then(|id| {
            let index = self.page.doc.source_index(&html)?;
            if self.page.doc.tag(id).as_deref() == Some("body") { index.inner_range(id) } else { index.outer_range(id) }
        });
        let made = range.and_then(|range| make_library_item(&html, range, &self.doc_rel(), &rel, self.page.encoding.name(), &fileops::site_folders(self.site_root().as_deref())));
        let Some((page, text)) = made else {
            self.status = t("status.library_cannot_make");
            return;
        };
        // Antes de escribir nada: lo que fija la plantilla no se marca.
        if let Err(why) = guard_locked(&html, &page) {
            self.status = why;
            return;
        }
        let bytes = match self.page.encoding.encode(&text) {
            Ok(bytes) => bytes,
            Err(e) => {
                self.status = format!("⚠ {}", unencodable_text(e, self.page.encoding));
                return;
            }
        };
        let dir = root.join(library::LIBRARY_DIR);
        if site::entry_named(&dir, &file_name).is_some() {
            self.status = format!("⚠ {}", t!("site.already_exists", path = rel));
            return;
        }
        // `create_new` falla si el archivo apareció entretanto: nunca se sobrescribe.
        let written = std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::OpenOptions::new().write(true).create_new(true).open(dir.join(&file_name)))
            .and_then(|mut f| std::io::Write::write_all(&mut f, &bytes));
        if let Err(e) = written {
            self.status = t!("status.file_create_failed", path = rel, error = e);
            return;
        }
        self.refresh_files();
        let key = self.selection_key();
        let step = ReplaceDocument::new(&page, self.page.doc.dialect()).named(StepName::new("step.make_library").arg("file", &rel));
        match self.run(Box::new(step)) {
            Some(patches) => {
                self.restore_selection(&patches, key);
                self.page.code_force = true;
                self.status = t!("status.library_created", file = rel);
            }
            // El archivo se queda: se dice junto al motivo.
            None => self.status = format!("{} · {}", self.status, t!("status.file_created", path = rel)),
        }
    }

    /// Lo abierto en el sitio `root` además de `self.page`: las páginas (id y ruta), y el texto, con
    /// sus cambios sin guardar, de ellas y de los búferes.
    fn open_elsewhere(&self, root: &Path) -> (PageRels, Vec<(String, String)>) {
        let page_rels: PageRels = self.page_rels(root).into_iter().filter(|(id, _)| *id != self.page.id).collect();
        let mut open: Vec<(String, String)> = page_rels
            .iter()
            .filter_map(|(id, rel)| self.pages.iter().find(|p| p.id == *id).map(|p| (rel.clone(), p.doc.to_saved_html().html)))
            .collect();
        open.extend(self.open_buffers(root));
        (page_rels, open)
    }

    /// Deja la página `rel` del sitio con el texto `html`, como un paso `name` que se deshace: una
    /// abierta (de `page_rels`), en memoria —cargarla como texto daría dos copias—; las demás, como
    /// pestaña de texto sin guardar. `false` si no se pudo.
    fn apply_to_page(&mut self, page_rels: &[(PageId, String)], rel: &str, html: String, name: StepName) -> bool {
        let page = page_rels.iter().find(|(_, r)| site::rel_key(r) == site::rel_key(rel)).map(|(id, _)| *id);
        match page.and_then(|id| self.pages.iter().position(|p| p.id == id)) {
            Some(i) => replace_page_unlocked(&mut self.pages[i], &html, name),
            None => match self.load_buffer(rel) {
                Some(i) => {
                    self.stale_tab |= self.active_file.as_ref() == Some(&self.text_files[i].key);
                    self.commit_text(i, html, name);
                    true
                }
                None => false,
            },
        }
    }

    /// Tras guardar el elemento de biblioteca de `self.page`: pone al día cada copia en las páginas y
    /// plantillas del sitio, que quedan sin guardar como en `update_template_pages`. Añade el
    /// resultado al aviso.
    fn update_library_pages(&mut self) {
        let Some(root) = self.site_root() else { return };
        let item_rel = self.doc_rel();
        let item = self.page.doc.to_saved_html().html;
        let (page_rels, open) = self.open_elsewhere(&root);
        let pages = fileops::library_pages(&root, &item_rel, &open);
        let folders = fileops::site_folders(Some(&root));
        if pages.is_empty() {
            return;
        }
        if library_copy("", &item_rel, &item, &item_rel, &folders).is_none() {
            let why = if library::is_fragment(&item) { "status.library_nested" } else { "status.library_full_page" };
            self.status.push_str(&t(why));
            return;
        }
        let (mut updated, mut failed) = (0, Vec::new());
        for (rel, text) in pages {
            let Some(html) = library_update(&text, &rel, &item, &item_rel, &folders) else { continue };
            if self.apply_to_page(&page_rels, &rel, html, StepName::new("step.update_from_library").arg("file", &item_rel)) {
                updated += 1;
            } else {
                failed.push(rel);
            }
        }
        if updated > 0 {
            self.status.push_str(&t!("status.library_pages_updated", n = updated));
            self.page.code_dirty = true;
        }
        if !failed.is_empty() {
            self.status.push_str(&t!("status.template_pages_failed", list = failed.join("; ")));
        }
    }

    /// Envía al menú Buscar el texto de los archivos del sitio en los que se busca (los tipos de
    /// la tabla, en el orden de `search_order`). Lo abierto y editado va con sus cambios sin
    /// guardar; lo que pasa de un tamaño, o del total, se cuenta como omitido.
    fn search_site(&mut self, filter: Option<SearchFilter>) {
        if self.site_files.is_empty() {
            self.refresh_files();
        }
        let cur = self.doc_rel();
        // El documento va como lo tiene la vista de código (su texto de vista): las posiciones
        // y los largos que calcula el menú tienen que valer allí.
        let wanted = |path: &str| filter.as_ref().is_none_or(|f| sitesearch::includes(f, path, None));
        let mut files = Vec::new();
        let ready = |path: &str, text: String| sitesearch::Wanted::Text(sitesearch::Found { path: path.to_string(), tab: None, text });
        if filter.as_ref().is_none_or(|f| sitesearch::includes(f, &cur, Some(&tabs::TabId::Page(self.page.id).encode()))) {
            files.push(ready(&cur, eol::view_text(&self.page.doc.to_saved_html().html).into_owned()));
        }
        // Lo que está abierto, por su clave. Buscar la de cada archivo del sitio es ir al disco: solo
        // la de los que se llaman como algo abierto.
        let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_lowercase());
        let open_names: std::collections::HashSet<String> =
            self.pages.iter().filter_map(|p| name(p.path.as_deref()?)).chain(self.text_files.iter().filter_map(|c| name(&c.key))).collect();
        let root = self.site_root();
        for f in search_order(&self.site_files, &cur).into_iter().filter(|f| wanted(&f.path)) {
            let may_be_open = name(Path::new(&f.path)).is_some_and(|n| open_names.contains(&n));
            // Una página abierta en otra pestaña va con sus cambios, como su texto de vista: un
            // reemplazo se le aplica a ella (`replace_page_text`).
            let page = may_be_open.then(|| self.file_key_of(&f.path)).flatten().and_then(|k| self.inactive_page(&k));
            if let Some(p) = page {
                files.push(ready(&f.path, eol::view_text(&self.pages[p].doc.to_saved_html().html).into_owned()));
            } else if let Some(i) = may_be_open.then(|| self.tab_index(&f.path)).flatten() {
                files.push(ready(&f.path, self.text_files[i].text.clone()));
            } else if let Some(root) = &root {
                files.push(sitesearch::Wanted::Disk { path: f.path.clone(), root: root.clone() });
            }
        }
        self.send_search(filter, files, 0, false);
    }

    /// Como `search_site`, con el texto de las pestañas abiertas, en su orden (`open_texts`).
    fn search_tabs(&mut self, filter: Option<SearchFilter>) {
        let pages: Vec<&Page> = self.all_pages().collect();
        let (files, skipped) = open_texts(self.tabs.order(), &pages, &self.text_files, self.site_root().as_deref(), SEARCH_MAX_TOTAL);
        let files = files
            .into_iter()
            .filter(|f| filter.as_ref().is_none_or(|x| sitesearch::includes(x, &f.path, Some(&f.tab))))
            .map(|f| sitesearch::Wanted::Text(sitesearch::Found { path: f.path, tab: Some(f.tab), text: f.text }))
            .collect();
        self.send_search(filter, files, skipped, true);
    }

    /// Manda al menú Buscar lo encontrado. Leer los archivos y, con filtros, analizar cada página va
    /// en otro hilo y vuelve como `SiteSearched`; una búsqueda posterior deja sin efecto la anterior.
    fn send_search(&mut self, filter: Option<SearchFilter>, files: Vec<sitesearch::Wanted>, skipped: usize, open: bool) {
        self.site_search_run += 1;
        let run = self.site_search_run;
        self.in_background(move || {
            // El total de lo ya abierto lo limita `open_texts`.
            let (files, left) = sitesearch::read_wanted(files, SEARCH_MAX_TOTAL);
            let json = match filter {
                Some(filter) => sitesearch::analyze(&filter, files, skipped + left, open),
                None => sitesearch::plain(files, skipped + left, open),
            };
            FromWebview::SiteSearched { run, json }
        });
    }

    /// Calcula `work` en otro hilo, para no parar la ventana; lo que da llega como un mensaje más.
    /// `false`, con su aviso, si no se pudo empezar.
    fn in_background(&mut self, work: impl FnOnce() -> FromWebview + Send + 'static) -> bool {
        let proxy = self.proxy.clone();
        // La pila de la ventana principal (ver `build.rs`): analizar recorre el árbol entero.
        let spawned = std::thread::Builder::new().stack_size(16 << 20).spawn(move || {
            let _ = proxy.send_event(work());
        });
        if let Err(e) = &spawned {
            self.status = format!("⚠ {e}");
        }
        spawned.is_ok()
    }

    fn show_search(&self, json: &str) {
        eval(&self.popup, &format!("window.__popup && window.__popup.searchData({json})"));
    }

    /// Único sitio que cambia la disposición: la recuerda en las preferencias (y guarda si cambió).
    fn set_arrangement(&mut self, a: Arrangement) {
        self.arrangement = a;
        self.note_pref(PrefChange::Layout(a));
        self.code_open = a.code_visible();
        // Una vista que acaba de aparecer necesita el texto actual.
        self.page.code_dirty = self.code_open;
        self.page.code_force = self.code_open;
    }

    /// Muestra la vista de código; si estaba oculta, vuelve a la disposición de abajo.
    fn show_code(&mut self) {
        if self.arrangement == Arrangement::CanvasOnly {
            self.set_arrangement(Arrangement::Below);
        }
        self.code_open = true;
    }

    /// ¿Muestra la vista de código el HTML del documento, tal como lo conoce Rust?
    fn code_shows_html(&self) -> bool {
        self.code_open && self.active_file.is_none() && !self.page.code_dirty
    }

    // ---------- Menús desplegables y portapapeles de elementos ----------

    /// Abre el menú `name` bajo su botón. Pulsar el botón del menú abierto lo cierra: el
    /// clic en la barra ya le quitó el foco al menú (que se cerró solo), así que también
    /// cuenta como «cerrar» si el mismo menú se cerró hace un instante.
    fn open_menu(&mut self, name: String, x: f64) {
        if self.open_menu.as_deref() == Some(name.as_str()) {
            self.close_menu();
            return;
        }
        let just_closed = self
            .menu_closed
            .as_ref()
            .is_some_and(|(n, t)| *n == name && t.elapsed() < Duration::from_millis(400));
        if just_closed {
            self.menu_closed = None;
            return;
        }
        if name == "file" {
            // Cuántas copias de antes quedan en el sitio: el menú lo dice en la orden de mudarlas.
            // Va antes de abrirlo, para que se mida ya con su texto. Se cuenta con límite: la
            // raíz puede ser la carpeta de un documento suelto, y recorrerla entera en cada clic
            // en Archivo sería lento. Si no da tiempo, va `null` y la orden sale sin número.
            // La carpeta va para la segunda pulsación, que la nombra.
            let (n, folder) = match self.site_root() {
                Some(root) => (
                    backups::count_legacy(&root, BACKUPS_COUNT_ENTRIES, BACKUPS_COUNT_TIME),
                    recent::plain(&root).display().to_string(),
                ),
                None => (Some(0), String::new()),
            };
            let n = n.map_or_else(|| "null".to_string(), |n| n.to_string());
            let folder = serde_json::to_string(&folder).expect("json");
            eval(&self.popup, &format!("window.__popup && window.__popup.backups({n}, {folder})"));
        }
        if name == "file" || name == recovery::TOOL {
            let list = self.recovery_list();
            eval(&self.popup, &format!("window.__popup && window.__popup.recovery({list})"));
        }
        // El alto disponible va antes que el menú: sus submenús se colocan con él.
        if let Some(room) = self.popup_room {
            eval(&self.popup, &format!("window.__popup && window.__popup.room({room})"));
            self.room_sent = Some(room);
        }
        let json = serde_json::to_string(&name).expect("json");
        eval(&self.popup, &format!("window.__popup && window.__popup.open({json})"));
        eval(&self.toolbar, &format!("window.__toolbar && window.__toolbar.menu({json})"));
        self.open_menu = Some(name);
        self.menu_x = x;
        self.menu_dims = None; // el menú medirá lo que necesita nada más abrirse
        let _ = self.popup.focus();
    }

    fn close_menu(&mut self) {
        if let Some(name) = self.open_menu.take() {
            self.menu_closed = Some((name, Instant::now()));
            eval(&self.toolbar, "window.__toolbar && window.__toolbar.menu(null)");
            // La vista de menús deja de verse: que no se quede con uno «abierto».
            eval(&self.popup, "window.__popup && window.__popup.closed()");
        }
    }

    /// Guarda el texto original del elemento seleccionado para pegarlo después.
    fn copy_selection(&mut self) {
        let Some(id) = self.page.selection else {
            self.status = t("status.copy_select");
            return;
        };
        let tag = self.page.doc.tag(id).unwrap_or_default();
        if matches!(tag.as_str(), "html" | "head" | "body") {
            self.status = t!("status.copy_forbidden", tag = tag);
            return;
        }
        let html = self.page.doc.to_saved_html().html;
        match self.page.doc.outer_source(&html, id) {
            Some((text, elements)) => {
                self.clipboard = Some((text, elements));
                self.status = t!("status.copied", tag = tag);
            }
            None => self.status = t("status.element_not_located"),
        }
    }

    /// Pega lo copiado justo después del elemento seleccionado y selecciona la copia.
    fn paste_clipboard(&mut self) {
        let Some((fragment, elements)) = self.clipboard.clone() else {
            self.status = t("status.nothing_to_paste");
            return;
        };
        let Some(target) = self.page.selection else {
            self.status = t("status.paste_select");
            return;
        };
        let had_code = self.page.doc.is_server() && fragment_has_server_code(&fragment);
        if self.paste_fragment(target, &fragment, elements, &t("status.pasted"), StepName::new("step.paste")) {
            self.warn_copied_code(had_code);
        }
    }

    /// Ctrl+V en la página: lo copiado en Temiktli o, si no hay nada, lo del sistema: `html`, con su
    /// formato, o el texto en párrafos si no lo hay o se pidió `plain`.
    fn paste_text(&mut self, text: &str, plain: bool, html: Option<&str>) {
        if !plain && self.clipboard.is_some() {
            return self.paste_clipboard();
        }
        let rich = html.filter(|h| !plain && h.len() <= 4 * richpaste::MAX).map(richpaste::convert).unwrap_or_default();
        let (fragment, elements, done, step) = if rich.html.is_empty() {
            let (fragment, elements) = plaintext::paragraphs(text);
            (fragment, elements, t("status.text_pasted"), "step.paste_text")
        } else {
            let elements = temiktli_core::fragment_elements(&rich.html, self.page.doc.dialect());
            let done = if rich.images == 0 { t("status.rich_pasted") } else { tn("status.rich_pasted_no_images", rich.images) };
            (rich.html, elements, done, "step.paste_rich")
        };
        if elements == 0 {
            self.status = t(if rich.images > 0 { "status.only_images" } else { "status.nothing_to_paste" });
            return;
        }
        let Some(target) = self.page.selection else {
            self.status = t("status.paste_select");
            return;
        };
        if !self.page.doc.takes_paragraph_after(target) {
            self.status = t("status.paste_no_paragraph");
            return;
        }
        let fragment = eol::to_disk(&fragment, self.page.doc_eol);
        self.paste_fragment(target, &fragment, elements, &done, StepName::new(step));
    }

    /// Inserta `fragment` justo después de `target` (al final del cuerpo si es el `<body>`) y
    /// selecciona lo insertado. Sirve para pegar lo copiado y para los snippets: las mismas
    /// comprobaciones, el mismo deshacer.
    /// `true` si se insertó.
    fn paste_fragment(&mut self, target: NodeId, fragment: &str, elements: usize, done: &str, name: StepName) -> bool {
        if self.server_refuses(None) {
            return false;
        }
        let current = self.page.doc.to_saved_html().html;
        let new = match self.page.doc.with_pasted(&current, target, fragment, elements) {
            Ok(new) => new,
            Err(e) => {
                self.status = format!("⚠ {e}");
                return false;
            }
        };
        // La copia queda justo después del elemento (o al final del cuerpo): su posición es
        // la del elemento con el último índice sumado en uno.
        let is_body = self.page.doc.tag(target).as_deref() == Some("body");
        let mut key = self.page.doc.structural_key(target);
        if let Some(k) = key.as_mut().filter(|_| !is_body)
            && let Some(last) = k.last_mut()
        {
            *last += 1;
        }
        match self.run(Box::new(ReplaceDocument::new(&new, self.page.doc.dialect()).named(name))) {
            Some(patches) => {
                self.restore_selection(&patches, key);
                self.page.code_force = true;
                self.status = done.into();
                true
            }
            None => false,
        }
    }

    /// Tras pegar o duplicar en una página de servidor algo con código (`had_code`, mirado
    /// antes de la orden): la copia lleva código que no se ve. Se añade al aviso de la orden.
    fn warn_copied_code(&mut self, had_code: bool) {
        if had_code {
            self.status = format!("{} · {}", self.status, t("status.server_copied_with_code"));
        }
    }

    // ---------- Snippets ----------

    /// Manda al menú la lista de claves y nombres (no el HTML) y cuáles son los de serie.
    fn send_snippets(&self) {
        let list = snippet_menu(&self.user_snippets);
        let json = serde_json::to_string(&list).expect("json");
        eval(&self.popup, &format!("window.__popup && window.__popup.snippets({json})"));
    }

    // ---------- Panel Insertar ----------

    /// Manda al panel el catálogo con los favoritos y la categoría elegida (`__panel.catalog`).
    fn send_catalog(&self) {
        let json = catalog_json(&self.favorites, self.insert_category.as_deref());
        eval(&self.panel, &format!("window.__panel && window.__panel.catalog({json})"));
    }

    /// Marca o desmarca un favorito, lo guarda y devuelve al panel el catálogo al día (también si
    /// no cambió nada: así la estrella vuelve a su estado real).
    fn set_favorite(&mut self, id: &str, on: bool) {
        let next = toggle_favorite(&self.favorites, id, on);
        if next != self.favorites {
            self.favorites = next;
            self.save_insert_prefs();
            // Sin carpeta de datos no hay dónde guardarlos: se avisa (como con el idioma).
            if self.config_path.is_none() {
                self.status = t("status.insert_prefs_no_storage");
            }
        }
        self.send_catalog();
    }

    fn set_insert_category(&mut self, category: &str) {
        if valid_category(category) && self.insert_category.as_deref() != Some(category) {
            self.insert_category = Some(category.to_string());
            self.save_insert_prefs();
        }
    }

    /// Guarda favoritos y categoría en `config.json`, con el resto intacto. Sin carpeta de datos
    /// viven solo en esta sesión.
    fn save_insert_prefs(&mut self) {
        let Some(path) = self.config_path.clone() else { return };
        let mut cfg = config::load(&path);
        cfg.favorites = self.favorites.clone();
        cfg.insert_category = self.insert_category.clone();
        if let Err(e) = config::save(&path, &cfg) {
            self.status = t!("status.insert_prefs_save_failed", error = e);
        }
    }

    /// Escribe los snippets propios en disco; si falla, quedan en memoria y se avisa.
    fn persist_snippets(&mut self) {
        let Some(path) = &self.snippets_path else {
            self.status = t("status.snippets_no_storage");
            return;
        };
        if let Err(e) = snippets::save(path, &self.user_snippets) {
            self.status = t!("status.snippets_save_failed", error = e);
        }
    }

    /// Guarda el elemento seleccionado, con su texto original, como snippet propio.
    fn save_snippet(&mut self, raw_name: &str) {
        let name = match snippets::clean_name(raw_name) {
            Ok(n) => n,
            Err(e) => {
                self.status = format!("⚠ {e}");
                return;
            }
        };
        let Some(id) = self.page.selection else {
            self.status = t("status.snippet_select");
            return;
        };
        let tag = self.page.doc.tag(id).unwrap_or_default();
        if matches!(tag.as_str(), "html" | "head" | "body") {
            self.status = t!("status.snippet_root_forbidden", tag = tag);
            return;
        }
        let saved = self.page.doc.to_saved_html().html;
        let Some((html, elements)) = self.page.doc.outer_source(&saved, id) else {
            self.status = t("status.element_not_located");
            return;
        };
        if html.len() > snippets::MAX_HTML_BYTES {
            self.status = t("status.snippet_too_large");
            return;
        }
        // Que se pueda volver a insertar: lo que el parser reorganizaría fuera de su sitio
        // (una fila suelta, p. ej.) no sirve de snippet.
        let built_in = pieces::PIECES.iter().filter(|p| p.group == "snip_temiktli");
        if built_in.map(pieces::name).any(|b| same_name(&b, &name)) {
            self.status = t!("status.snippet_builtin_name", name = name);
            return;
        }
        if temiktli_core::fragment_elements(&html, self.page.doc.dialect()) != elements {
            self.status = t!("status.snippet_needs_parent", tag = tag);
            return;
        }
        // Con el mismo nombre que uno propio sencillo lo sustituye (la descripción y la carpeta
        // se quedan); uno que envuelve no se pisa.
        let replaced = match selection_as_snippet(&mut self.user_snippets, &name, html) {
            Ok(replaced) => replaced,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        self.persist_snippets();
        self.send_snippets();
        if !self.status.starts_with('⚠') {
            self.status = t!(if replaced { "status.snippet_updated" } else { "status.snippet_saved" }, name = name);
        }
    }

    // ---------- Tablas y CSV ----------

    /// La tabla seleccionada o la que contiene la selección.
    fn selected_table(&self) -> Option<NodeId> {
        self.page.selection.filter(|&id| self.page.doc.is_attached(id)).and_then(|id| self.page.doc.closest(id, "table"))
    }

    /// Etiquetas → Tabla desde CSV: el archivo elegido, como tabla donde iría una `<table>` nueva.
    fn insert_csv_table(&mut self) {
        let mut dialog = FileDialog::new().add_filter(t("dialog.csv_filter"), &["csv", "tsv", "txt"]);
        if let Some(dir) = self.page.path.as_deref().and_then(Path::parent) {
            dialog = dialog.set_directory(dir);
        }
        let Some(file) = dialog.pick_file() else { return };
        let tsv = file.extension().is_some_and(|e| e.eq_ignore_ascii_case("tsv"));
        let too_big = std::fs::metadata(&file).is_ok_and(|m| m.len() > temiktli_core::csv::MAX_CSV_BYTES);
        let read = if too_big { Ok(vec![0; temiktli_core::csv::MAX_CSV_BYTES as usize + 1]) } else { std::fs::read(&file) };
        let bytes = match read {
            Ok(b) => b,
            Err(e) => {
                self.status = t!("status.csv_cannot_read", path = file.display(), error = e);
                return;
            }
        };
        let table = match csv_table_fragment(&bytes, tsv) {
            Ok(f) => f,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        let (parent, index) = match self.page.doc.insertion_point("table", self.page.selection) {
            Ok(spot) => spot,
            Err(why) => {
                self.status = format!("⚠ {why}");
                return;
            }
        };
        let current = self.page.doc.to_saved_html().html;
        let (new, key) = match self.page.doc.with_inserted(&current, parent, index, &table.html, table.elements) {
            Ok(r) => r,
            Err(e) => {
                self.status = format!("⚠ {e}");
                return;
            }
        };
        if let Some(patches) = self.run(Box::new(ReplaceDocument::new(&new, self.page.doc.dialect()).named(StepName::new("step.insert_csv_table")))) {
            self.restore_selection(&patches, Some(key));
            self.page.code_force = true;
            self.status = t!("status.csv_inserted", rows = table.rows, cols = table.cols);
        }
    }

    /// Edición → Exportar tabla a CSV: el texto de cada celda, en UTF-8 con BOM (lo que espera una
    /// hoja de cálculo para leer bien los acentos). Si el archivo existe, antes se guarda su original.
    fn export_table_csv(&mut self) {
        let Some(table) = self.selected_table() else {
            self.status = t("status.csv_no_table");
            return;
        };
        let stem = Path::new(&self.file_name()).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let mut dialog = FileDialog::new()
            .add_filter("CSV", &["csv"])
            .set_file_name(format!("{}.csv", t!("dialog.csv_table_name", page = stem)));
        if let Some(dir) = self.page.path.as_deref().and_then(Path::parent) {
            dialog = dialog.set_directory(dir);
        }
        let Some(target) = dialog.save_file() else { return };
        let kept = match backups::keep_original(backup_store().as_deref(), &target) {
            Ok(k) => k,
            Err(e) => {
                self.status = t!("status.save_backup_failed", error = e);
                return;
            }
        };
        let text = format!("\u{feff}{}", temiktli_core::csv::to_csv(&self.page.doc.table_rows(table)));
        self.status = match std::fs::write(&target, text) {
            Ok(()) => {
                self.refresh_files();
                t!("status.csv_exported", path = target.display()) + &beside_note(&kept.into_iter().collect::<Vec<_>>())
            }
            Err(e) => t!("status.csv_export_failed", error = e),
        };
    }

    // ---------- Externalizar JavaScript ----------

    /// Abre (o reutiliza) la pestaña `rel` con `text` sin guardar: sobre lo que tenga el archivo
    /// si existe, o vacía en disco si es nuevo. El cambio de la pestaña es un paso de deshacer.
    /// `None` (con el aviso) si el archivo existe y no se puede leer como texto.
    fn load_new_buffer(&mut self, rel: &str, abs: PathBuf, text: &str, name: StepName) -> Option<usize> {
        if let Some(i) = self.tab_index(rel) {
            self.commit_text(i, lf(text), name);
            return Some(i);
        }
        let on_disk = if abs.is_file() {
            match disk::read(&abs) {
                Ok((Some(read), mark)) => Some((read, mark)),
                Ok((None, _)) => {
                    self.status = t!("status.unknown_encoding", path = rel);
                    return None;
                }
                Err(e) => {
                    self.status = t!("status.cannot_read", path = rel, error = e);
                    return None;
                }
            }
        } else {
            None
        };
        let mark = on_disk.as_ref().map(|(_, mark)| mark.clone());
        let on_disk = on_disk.as_ref().map(|((raw, encoding), _)| (raw.as_str(), *encoding));
        let mut buf = new_text_buf(rel, abs, on_disk, text, eol::default_eol(&self.prefs));
        buf.disk.settle(mark);
        // Un archivo nuevo enlazado desde una página que no es UTF-8 lo leería el navegador con la
        // codificación de la página: con BOM lo lee bien.
        if on_disk.is_none() && self.page.encoding.label().is_some() {
            buf.encoding = FileEncoding::UTF8_BOM;
            buf.saved_encoding = buf.encoding;
        }
        self.page.undo_log.push(Step::Text(TextEdit { file: buf.key.clone(), before: buf.saved.clone(), after: buf.text.clone(), name }));
        self.page.redo_log.clear();
        self.text_files.push(buf);
        Some(self.text_files.len() - 1)
    }

    /// Edición → Externalizar JavaScript: el texto del `<script>` seleccionado pasa a un `.js` del
    /// sitio (pestaña sin guardar, antes de tocar la página) y el `<script>` queda con `src` y
    /// vacío, en un solo paso.
    fn externalize_script(&mut self) {
        // Un `<script>` con código de servidor no sale de la página: antes de abrir nada.
        if let Some(id) = self.page.selection.filter(|&id| self.page.doc.tag(id).as_deref() == Some("script"))
            && self.server_refuses(Some(ServerCheck::Text(id)))
        {
            return;
        }
        let Some(id) = self.page.selection.filter(|_| can_externalize(&self.page.doc, self.page.selection)) else {
            self.status = t("status.externalize_not_script");
            return;
        };
        let Some(root) = self.site_root().filter(|_| self.page.path.is_some()) else {
            self.status = t("status.externalize_needs_save");
            return;
        };
        let stem = Path::new(&self.file_name()).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let js_dir = site::resolve_in_root(&root, "js").filter(|d| d.is_dir());
        let dir = js_dir.or_else(|| self.page.path.as_deref().and_then(Path::parent).map(Path::to_path_buf));
        let mut dialog = FileDialog::new().add_filter("JavaScript", &["js"]).set_file_name(format!("{stem}.js"));
        if let Some(dir) = dir {
            dialog = dialog.set_directory(dir);
        }
        let Some(target) = dialog.save_file() else { return };
        let Some(rel) = rel_for_new(&root, &target) else {
            self.status = t("status.externalize_outside");
            return;
        };
        if !externalize_target_ok(&rel) {
            self.status = t!("status.externalize_not_js", path = rel);
            return;
        }
        let src = self.link_base().href(&rel);
        let current = self.page.doc.to_saved_html().html;
        let new = match self.page.doc.with_script_externalized(&current, id, &src) {
            Ok(new) => new,
            Err(e) => {
                self.status = format!("⚠ {e}");
                return;
            }
        };
        // `can_externalize` ya exige texto; si faltara, no se escribe un `.js` vacío.
        let Some(text) = self.page.doc.text(id) else {
            self.status = t("status.externalize_not_script");
            return;
        };
        let key = self.page.doc.structural_key(id);
        // El código va primero a la pestaña: si algo falla después, no se ha perdido.
        let step = StepName::new("step.externalize_script");
        let existing = self.tab_index(&rel).map(|j| (j, self.text_files[j].text.clone()));
        let redo = std::mem::take(&mut self.page.redo_log);
        let Some(i) = self.load_new_buffer(&rel, target, &text, step.clone()) else {
            self.page.redo_log = redo;
            return;
        };
        if let Some(patches) = self.run(Box::new(ReplaceDocument::new(&new, self.page.doc.dialect()).named(step))) {
            self.restore_selection(&patches, key);
            self.page.code_force = true;
            self.status = t!("status.script_externalized", path = self.text_files[i].rel.clone());
        } else {
            // La página no cambió (el aviso ya está en la barra): la pestaña tampoco se queda.
            self.page.undo_log.pop();
            match existing {
                Some((j, prior)) => {
                    self.text_files[j].text = prior;
                    self.tab_text_changed(j);
                }
                None => {
                    self.text_files.pop();
                }
            }
            self.page.redo_log = redo;
            self.page.code_dirty = true;
        }
    }

    /// Inserta la pieza `id` (o el fragmento propio `user:<n>`) donde está el usuario: en el
    /// cursor de la vista de código, como texto (un paso del deshacer de esa vista), o en el
    /// lienzo, en el árbol del documento (un paso del deshacer del documento).
    fn insert_piece(&mut self, id: &str, today: &str) {
        let piece = match ready_piece(id, &self.user_snippets, today, &t("content.date_format")) {
            Ok(p) => p,
            Err(PieceError::BadDate) => {
                self.status = t("status.piece_bad_date");
                return;
            }
            Err(PieceError::Unknown) => {
                self.status = t!("status.piece_unknown", id = id);
                return;
            }
        };
        let done = t!("status.piece_inserted", name = piece.name);
        // Un fragmento propio (`user:<n>`) y una pieza de serie se nombran distinto.
        let step = StepName::new(if id.starts_with("user:") { "step.insert_snippet" } else { "step.insert_piece" }).arg("name", &piece.name);
        if insert_where(self.arrangement, self.last_focus) == "code" {
            self.show_code();
            let caret = piece.caret.map(|(part, at)| serde_json::json!({ "part": part, "at": at }));
            let json = serde_json::json!({ "name": piece.name, "before": piece.before, "after": piece.after, "caret": caret });
            let _ = self.code.focus();
            // «Insertado» lo dice la vista de código al terminar (`PieceInserted`): si no está
            // lista, no se dice nada que no haya pasado.
            eval(&self.code, &format!("window.__code && window.__code.insertPiece({json})"));
            return;
        }
        match piece.kind {
            pieces::Kind::Code => self.status = t("status.piece_code_only"),
            // Las regiones editables las crea el panel Insertar (con su nombre): desde aquí, aviso.
            pieces::Kind::Region => self.status = t("status.piece_region_panel"),
            pieces::Kind::Head => {
                if self.server_refuses(Some(ServerCheck::NeedsHead)) {
                    return;
                }
                let new = match head_with_piece(&self.page.doc, &piece) {
                    Ok(new) => new,
                    Err(e) => {
                        self.status = e;
                        return;
                    }
                };
                let key = self.selection_key();
                if let Some(patches) = self.run(Box::new(ReplaceDocument::new(&new, self.page.doc.dialect()).named(step))) {
                    self.restore_selection(&patches, key);
                    self.page.code_force = true;
                    self.status = done;
                }
            }
            pieces::Kind::Html => self.insert_piece_in_tree(&piece, &done, step),
        }
    }

    /// Una pieza de HTML en el lienzo (ver `plan_in_tree`): envolviendo la selección o pegada
    /// como bloque.
    fn insert_piece_in_tree(&mut self, piece: &ReadyPiece, done: &str, name: StepName) {
        match plan_in_tree(&self.page.doc, self.page.selection, piece) {
            Err(e) => self.status = e,
            Ok(TreePlan::Wrapped { html, key }) => {
                if let Some(patches) = self.run(Box::new(ReplaceDocument::new(&html, self.page.doc.dialect()).named(name))) {
                    self.restore_selection(&patches, key);
                    self.page.code_force = true;
                    self.status = done.into();
                }
            }
            Ok(TreePlan::Paste { target, fragment, elements }) => {
                self.paste_fragment(target, &fragment, elements, done, name);
            }
        }
    }

    /// Borra el snippet propio número `index`. Los de serie no están en esa lista.
    fn delete_snippet(&mut self, index: usize) {
        if index >= self.user_snippets.len() {
            // Ya no existe: se avisa y el menú recibe la lista al día (así redibuja y no se queda
            // esperando el foco del borrado).
            self.status = t("status.snippet_gone");
            self.send_snippets();
            return;
        }
        let removed = self.user_snippets.remove(index);
        self.persist_snippets();
        self.send_snippets();
        if !self.status.starts_with('⚠') {
            self.status = t!("status.snippet_deleted", name = removed.name);
        }
    }

    /// Guarda un fragmento propio desde el editor del menú (nuevo o el número `index`). El menú
    /// sigue abierto: si vale recibe la lista al día y la clave del guardado (para dejarle el
    /// foco); si no, el aviso, para mostrarlo en el formulario sin perder lo escrito.
    fn save_user_snippet(&mut self, index: Option<usize>, fields: [&str; 5]) {
        let [name, description, folder, before, after] = fields;
        let stored = snippets::clean_snippet(name, description, folder, before, after)
            .and_then(|s| store_user_snippet(&mut self.user_snippets, index, s));
        let n = match stored {
            Ok(n) => n,
            Err(e) => {
                // Unos avisos ya traen su «⚠» (los de la barra de estado) y otros no.
                let plain = e.trim_start_matches('⚠').trim_start();
                let json = serde_json::to_string(plain).expect("json");
                eval(&self.popup, &format!("window.__popup && window.__popup.snippetError({json})"));
                self.status = format!("⚠ {plain}");
                return;
            }
        };
        self.persist_snippets();
        self.send_snippets();
        let key = serde_json::to_string(&format!("user:{n}")).expect("json");
        eval(&self.popup, &format!("window.__popup && window.__popup.snippetSaved({key})"));
        if !self.status.starts_with('⚠') {
            let name = self.user_snippets[n].name.clone();
            self.status = t!(if index.is_some() { "status.snippet_updated" } else { "status.snippet_saved" }, name = name);
        }
    }

    /// El editor de fragmentos pide con qué abrirse: el propio número `index` entero para
    /// editarlo, o (nuevo) la selección de donde está el usuario: en el código se le pide a esa
    /// vista (responde con `DraftText`); en el lienzo, el HTML del elemento seleccionado.
    fn snippet_draft(&mut self, index: Option<usize>) {
        if let Some(i) = index {
            let Some(s) = self.user_snippets.get(i) else {
                self.status = t("status.snippet_gone");
                self.send_snippets();
                return;
            };
            let json = serde_json::json!({
                "index": i, "name": s.name, "description": s.description, "folder": s.folder, "before": s.html, "after": s.after,
            });
            eval(&self.popup, &format!("window.__popup && window.__popup.snippetDraft({json})"));
            return;
        }
        if insert_where(self.arrangement, self.last_focus) == "code" {
            eval(&self.code, "window.__code && window.__code.selectedText()");
            return;
        }
        let selected = self
            .page.selection
            .filter(|&id| self.page.doc.is_attached(id) && !matches!(self.page.doc.tag(id).as_deref(), Some("html" | "head" | "body") | None));
        let before = selected
            .and_then(|id| self.page.doc.outer_source(&self.page.doc.to_saved_html().html, id))
            .map(|(html, _)| html)
            .unwrap_or_default();
        self.send_draft(&before);
    }

    /// Abre el editor de un fragmento nuevo con `before` como código.
    fn send_draft(&self, before: &str) {
        let json = serde_json::json!({ "before": before });
        eval(&self.popup, &format!("window.__popup && window.__popup.snippetDraft({json})"));
    }

    /// Sustituye el interior del elemento `id` por `inner` (HTML). Es como escribirlo en la
    /// vista de código: solo cambia ese trozo del texto, se puede deshacer, y el elemento
    /// sigue seleccionado aunque el lienzo se recargue.
    fn set_inner_html(&mut self, id: NodeId, inner: &str) {
        if self.server_refuses(None) {
            return;
        }
        let current = self.page.doc.to_saved_html().html;
        let new = match self.page.doc.with_inner_html(&current, id, inner) {
            Ok(new) => new,
            Err(e) => {
                self.status = format!("⚠ {e}");
                return;
            }
        };
        if new == current {
            return;
        }
        let key = self.page.doc.structural_key(id);
        if let Some(patches) = self.run(Box::new(ReplaceDocument::new(&new, self.page.doc.dialect()).named(StepName::new("step.set_inner_html")))) {
            self.restore_selection(&patches, key);
            self.page.code_force = true;
        }
    }

    /// Limpia el HTML del elemento seleccionado, o de todo el `<body>` si no hay selección (o es
    /// `<html>`/`<head>`). Es una sola acción que se puede deshacer.
    fn clean_html(&mut self) {
        if self.server_refuses(Some(ServerCheck::Unavailable)) {
            return;
        }
        let Some(body) = self.page.doc.find_tag("body") else {
            self.status = t("status.no_body");
            return;
        };
        let selected = self
            .page.selection
            .filter(|&id| self.page.doc.is_attached(id))
            .filter(|&id| !matches!(self.page.doc.tag(id).as_deref(), Some("html" | "head")));
        let (target, whole) = match selected {
            Some(id) => (id, false),
            None => (body, true),
        };
        let current = self.page.doc.to_saved_html().html;
        let (new, report) = match self.page.doc.with_cleaned_inner(&current, target) {
            Ok(done) => done,
            Err(e) => {
                self.status = format!("⚠ {e}");
                return;
            }
        };
        let scope = t(if whole { "status.clean_scope_document" } else { "status.clean_scope_selection" });
        if report.total() == 0 {
            self.status = t!("status.clean_nothing", scope = scope);
            return;
        }
        let key = self.page.doc.structural_key(target);
        if let Some(patches) = self.run(Box::new(ReplaceDocument::new(&new, self.page.doc.dialect()).named(StepName::new("step.clean_html")))) {
            self.restore_selection(&patches, key);
            self.page.code_force = true;
            self.status = t!("status.clean_done", scope = scope, report = report.describe());
        }
    }

    /// «Indentar código» / «Reducir código» (`minify`) sobre la pestaña activa: la página, o una
    /// pestaña de CSS, LESS, SCSS, JSON o HTML. Una sola acción que se puede deshacer.
    fn reformat(&mut self, minify: bool) {
        let done = t(if minify { "status.minify_done" } else { "status.indent_done" });
        let Some(i) = self.active_file.as_deref().and_then(|k| self.find_buf(k)) else {
            self.reformat_html(minify, &done);
            return;
        };
        let rel = self.text_files[i].rel.clone();
        let before = self.text_files[i].text.len();
        self.status = match format_tab(&rel, &self.text_files[i].text, minify) {
            Formatted::Unsupported => t("menu.review.format_unavailable"),
            Formatted::ServerPage => t("status.server_not_available"),
            Formatted::Same => t!("status.reformat_nothing", done = done),
            Formatted::Failed(e) => format_failed(minify, &e),
            Formatted::Changed(new, _) if tab_refuses(&rel, &self.text_files[i].text, &new).is_some() => {
                tab_refuses(&rel, &self.text_files[i].text, &new).unwrap_or_default()
            }
            Formatted::Changed(new, skipped) => {
                let after = new.len();
                self.commit_text(i, new, StepName::new(format_step(&rel, minify)).arg("file", &rel));
                self.page.code_dirty = true;
                self.page.code_force = true;
                with_skipped(t!("status.reformat_done", done = done, sizes = size_summary(before, after)), &skipped)
            }
        };
    }

    /// Reformatea todo el HTML del documento (y el CSS de sus `<style>`). `done` abre el mensaje
    /// de la barra de estado.
    fn reformat_html(&mut self, minify: bool, done: &str) {
        if self.server_refuses(Some(ServerCheck::Unavailable)) {
            return;
        }
        let current = self.page.doc.to_saved_html().html;
        let out = if minify { temiktli_core::minify_html(&current) } else { temiktli_core::indent_html(&current) };
        if out.text == current {
            self.status = with_skipped(t!("status.reformat_nothing", done = done), &out.skipped);
            return;
        }
        let key = self.selection_key();
        let name = StepName::new(if minify { "step.minify_html" } else { "step.indent_html" });
        if let Some(patches) = self.run(Box::new(ReplaceDocument::new(&out.text, self.page.doc.dialect()).named(name))) {
            self.restore_selection(&patches, key);
            self.page.code_force = true;
            let msg = t!("status.reformat_done", done = done, sizes = size_summary(current.len(), out.text.len()));
            self.status = with_skipped(msg, &out.skipped);
        }
    }

    /// Revisa el documento: las reglas de HTML salen al instante y el contraste, que lo mide
    /// el lienzo, llega después en `Contrast`.
    fn start_review(&mut self) {
        let review = review_page(&mut self.page);
        self.page.review = Some((self.page.doc_version, review.issues));
        self.page.review_positions = review.positions;
        self.page.review_note = review.tags.note();
        self.page.contrast = None;
        self.send_review(None);
        eval(&self.canvas, MEASURE_CONTRAST);
    }

    /// Revisión automática tras guardar: deja el resultado en el menú Revisión y lo resume en
    /// la barra de estado. Nunca impide ni retrasa el guardado, que ya está hecho.
    fn review_after_save(&mut self) {
        self.start_review();
        if let Some(counts) = self.review_counts() {
            self.status.push_str(&t!("status.review_after_save", summary = counts.describe()));
            if counts.total() > 0 {
                self.status.push_str(&t("status.review_see_menu"));
            }
        }
    }

    /// Resultado de la última revisión, mientras siga vigente.
    fn review_counts(&self) -> Option<ReviewCounts> {
        self.page.review.as_ref().filter(|(v, _)| *v == self.page.doc_version).map(|(_, issues)| ReviewCounts::of(issues))
    }

    /// Aplica el arreglo de un clic del aviso `index` de la última revisión y vuelve a revisar, para
    /// que la lista refleje el resultado. Cuenta como cualquier otra edición: se puede deshacer.
    fn fix_issue(&mut self, index: usize) {
        let (fix, issue) = match &self.page.review {
            Some((v, issues)) if *v == self.page.doc_version => match issues.get(index) {
                Some(i) => (i.fix.clone(), i.message.clone()),
                None => return,
            },
            // Los ids de la revisión ya no valen: aplicar un arreglo podría tocar otro elemento.
            _ => {
                self.status = t("status.review_stale");
                return;
            }
        };
        let Some(fix) = fix else { return };

        let applied = match &fix.action {
            FixAction::SetAttr { id, name, value } => {
                !self.server_refuses(Some(ServerCheck::Attr(*id, name, value.as_deref())))
                    && self.run(Box::new(SetAttr::new(*id, name.clone(), value.clone()))).is_some()
            }
            FixAction::InsertInHead { .. } | FixAction::AddDoctype => {
                let current = self.page.doc.to_saved_html().html;
                let edited = match &fix.action {
                    FixAction::InsertInHead { html } => self.page.doc.with_head_prepended(&current, html),
                    _ => self.page.doc.with_doctype(&current),
                };
                match edited {
                    Ok(new) => {
                        // Los ids cambian al reemplazar el texto: la selección se conserva por posición.
                        let key = self.selection_key();
                        match self.run(Box::new(ReplaceDocument::new(&new, self.page.doc.dialect()).named(StepName::new("step.fix_issue").arg("issue", &issue)))) {
                            Some(patches) => {
                                self.restore_selection(&patches, key);
                                self.page.code_force = true;
                                true
                            }
                            None => false,
                        }
                    }
                    Err(e) => {
                        self.status = format!("⚠ {e}");
                        false
                    }
                }
            }
        };
        if applied {
            self.status = t!("status.fixed", label = fix.label);
            self.start_review();
        }
    }

    /// Añade a la revisión los textos de poco contraste que midió el lienzo.
    fn finish_review(&mut self, items: Vec<ContrastItem>, checked: usize, skipped: usize) {
        let version = self.page.doc_version;
        // Llegó tarde: el documento ya cambió, o es del lienzo de otra página (esta ya no mide).
        let measuring = self.page.contrast.is_none();
        let Some((_, issues)) = self.page.review.as_mut().filter(|(v, _)| *v == version && measuring) else {
            return;
        };
        add_contrast(issues, &self.page.review_positions, items);
        self.page.contrast = Some((checked, skipped));
        self.send_review(self.page.contrast);
    }

    /// Envía la revisión al panel. `contrast` es `None` mientras el lienzo aún mide.
    fn send_review(&self, contrast: Option<(usize, usize)>) {
        let Some((_, issues)) = &self.page.review else { return };
        let json = serde_json::json!({
            "issues": issues,
            "note": self.page.review_note,
            "contrast": contrast.map(|(checked, skipped)| serde_json::json!({ "checked": checked, "skipped": skipped })),
        });
        eval(&self.popup, &format!("window.__popup && window.__popup.review({json})"));
    }

    /// Si el documento cambió desde la revisión, sus ids ya no valen: se avisa al panel.
    fn expire_review(&mut self) {
        if self.page.review.as_ref().is_some_and(|(v, _)| *v != self.page.doc_version) {
            self.page.review = None;
            eval(&self.popup, "window.__popup && window.__popup.reviewStale()");
        }
    }

    /// Mapa de posiciones de `code_text`, reutilizado mientras el documento y el texto no cambien.
    fn source_index(&mut self) -> Option<&SourceIndex> {
        page_index(&mut self.page)
    }

    /// Marca en la vista de código la etiqueta de inicio del elemento seleccionado en el lienzo. Si
    /// la vista aún no tiene el texto actual de la página, se marca cuando lo reciba (`push_code`).
    fn show_in_code(&mut self, id: NodeId) {
        if !self.code_shows_html() {
            self.page.pending_show = (self.code_open && self.active_file.is_none()).then_some(id);
            return;
        }
        let Some(r) = self.source_index().and_then(|ix| ix.tag_range(id)) else { return };
        // La vista tiene el texto de vista (sin `\r`): la posición y el largo se dan sobre él.
        let (line, col) = eol::view_line_col(&self.page.code_text, r.start);
        let len = eol::view_len(&self.page.code_text[r]);
        eval(&self.code, &format!("window.__code && window.__code.show({line}, {col}, {len})"));
    }

    /// El cursor de la vista de código cayó en `offset` (UTF-16): se selecciona ese elemento.
    fn select_from_cursor(&mut self, offset: usize) {
        if !self.code_shows_html() {
            return;
        }
        let pos = eol::view_offset_to_byte(&self.page.code_text, offset);
        if let Some(id) = self.source_index().and_then(|ix| ix.element_at(pos))
            && self.page.selection != Some(id)
        {
            self.page.selection = Some(id);
            self.clear_notice();
            self.highlight();
            eval(&self.canvas, &format!("window.__tk && window.__tk.reveal({id})"));
        }
    }

    /// Abre `rel` en la vista de código (una página como documento; lo demás, en su pestaña) y
    /// selecciona la coincidencia.
    fn go_to(&mut self, rel: &str, line: usize, col: usize, len: usize) {
        if filekind::opens_in_tab(rel) {
            self.open_tab(rel);
            if self.tab_index(rel).is_none() {
                return;
            }
        } else if let Some(i) = self.tab_index(rel) {
            // Un .html con cambios pendientes en su pestaña: se muestra esa pestaña.
            self.show_code();
            let key = self.text_files[i].key.clone();
            self.activate(Some(key));
        } else if site::rel_key(rel) != site::rel_key(&self.doc_rel()) {
            self.open_path(rel);
            if site::rel_key(rel) != site::rel_key(&self.doc_rel()) {
                return; // cancelado o no se pudo abrir
            }
            self.show_code();
            self.activate(None);
        } else {
            self.show_code();
            self.activate(None);
        }
        self.page.pending_goto = Some((line, col, len));
    }

    /// Como `go_to`, en la pestaña abierta `tab` (`TabId::encode`). Si ya se cerró, nada.
    fn go_to_tab(&mut self, tab: &str, line: usize, col: usize, len: usize) {
        let Some(tab) = tabs::TabId::decode(tab).filter(|tab| self.tab_state(tab).is_some()) else { return };
        self.show_code();
        self.activate_tab(&tab);
        self.page.pending_goto = Some((line, col, len));
    }

    /// La fila de pestañas de la franja superior (solo se redibuja si cambia): páginas y archivos
    /// en el orden de apertura. `name` es lo que se lee en la pestaña y `title` lo que dice al
    /// pasar por encima (la ruta completa, o que no se guardó todavía).
    fn push_tabs(&self) {
        let entries: Vec<_> = self
            .tabs
            .order()
            .iter()
            .filter_map(|tab| {
                let (name, title, dirty, page) = match tab {
                    tabs::TabId::Page(id) => {
                        let p = if *id == self.page.id { &self.page } else { self.pages.iter().find(|p| p.id == *id)? };
                        let title = p.path.as_ref().map_or_else(|| t("tabs.not_saved"), |path| recent::plain(path).display().to_string());
                        (p.name(), title, p.dirty, true)
                    }
                    tabs::TabId::File(key) => {
                        let buf = &self.text_files[self.find_buf(key)?];
                        let name = buf.rel.rsplit('/').next().unwrap_or(&buf.rel).to_string();
                        (name, recent::plain(key).display().to_string(), buf.dirty(), false)
                    }
                };
                Some(serde_json::json!({ "id": tab.encode(), "name": name, "title": title, "dirty": dirty, "page": page }))
            })
            .collect();
        let tabs = serde_json::json!({ "tabs": entries, "active": self.active_tab_id().encode() });
        eval(&self.toolbar, &format!("window.__toolbar && window.__toolbar.tabs({tabs})"));
    }

    /// Los archivos que enlaza la página activa (hojas y scripts locales): el texto escrito en el
    /// documento, su ruta absoluta (resuelta contra la carpeta de la página, `link_base`) y si
    /// existe dentro del sitio, sin repetir el mismo archivo (`linked_entries`). Una página sin
    /// guardar no tiene carpeta: no enlaza nada que se pueda abrir.
    fn linked_view(&self) -> Vec<(String, PathBuf, Linked)> {
        let (Some(root), Some(dir)) = (self.site_root(), self.page.path.as_deref().and_then(Path::parent)) else {
            return Vec::new();
        };
        linked_entries(site::linked_files_in(&self.page.doc), &self.link_base(), &root, dir, Path::is_file)
    }

    /// Manda a la fila de enlazados de la franja los de la página activa (solo si cambian). Se
    /// recalculan al cambiar de página, de documento o del árbol del sitio, no en cada envío; la
    /// fila ocupa sitio en la franja (`Shape::linked_row`) solo si hay alguno.
    fn push_linked(&mut self) {
        let key = (self.page.id, self.page.doc_version, self.page.path.clone(), self.site_files.len());
        if self.linked_key.as_ref() != Some(&key) {
            self.linked_key = Some(key);
            self.linked = self.linked_view();
        }
        let files: Vec<_> = self
            .linked
            .iter()
            .map(|(name, path, state)| {
                let path = recent::plain(path).display().to_string();
                let title = match state {
                    Linked::Opens => path.clone(),
                    Linked::Missing => t!("tabs.linked_missing", path = path),
                    Linked::Outside => t!("tabs.linked_outside", path = path),
                };
                serde_json::json!({ "name": name, "path": path, "missing": *state != Linked::Opens, "title": title })
            })
            .collect();
        let json = serde_json::json!({ "label": t("tabs.linked"), "files": files }).to_string();
        if self.linked_sent.as_deref() != Some(&json) {
            eval(&self.toolbar, &format!("window.__toolbar && window.__toolbar.linked({json})"));
            self.linked_sent = Some(json);
        }
    }

    /// Abre (o activa, si ya lo está) un archivo de la fila de enlazados. Solo vale lo que la fila
    /// enseña y existe: cualquier otra ruta, o una que desapareció, no hace nada.
    fn open_linked(&mut self, path: &str) {
        let Some((_, abs, Linked::Opens)) = self.linked.iter().find(|(_, abs, _)| recent::plain(abs).display().to_string() == path) else {
            return;
        };
        if !abs.is_file() {
            return;
        }
        let key = site::file_key(abs);
        // Ya abierto: por su clave (su ruta puede ser la de otro sitio).
        if self.find_buf(&key).is_some() {
            self.activate_tab(&tabs::TabId::File(key));
        } else if let Some(rel) = self.rel_of_key(&key) {
            self.open_tab(&rel);
        }
    }

    /// Lleva al lienzo el resultado de un comando: parches puntuales, o el documento otra vez
    /// si cambió entero (la selección deja de ser válida).
    fn project(&mut self, patches: &[Patch]) {
        if patches.contains(&Patch::Reload) {
            self.page.selection = None;
            self.update_canvas();
        } else {
            for p in patches {
                self.send_patch(p);
            }
            self.canvas_frame = self.frame();
            // El documento cambió (insertar, borrar, deshacer…): el destino pudo moverse.
            self.send_insert_mark();
        }
    }

    /// Envía el HTML actual a la vista de código si cambió desde el último envío.
    fn push_code(&mut self) {
        if std::mem::take(&mut self.stale_tab) {
            self.page.code_dirty = true;
            self.page.code_force = true;
        }
        if !self.code_open || !self.page.code_dirty {
            return;
        }
        // Lo que se muestra es la pestaña activa (en el lenguaje de su tipo) o el documento.
        let (text, kind, server) = match self.active_file.as_deref().and_then(|k| self.find_buf(k)).map(|i| &self.text_files[i]) {
            // Una pestaña con la extensión de una página de servidor también pinta sus bloques de
            // servidor.
            Some(buf) => (buf.text.clone(), active_lang(Some(&buf.rel)), site::is_server_page(&buf.rel)),
            None => {
                // `code_text` es el documento tal cual, con sus fines de línea; a la vista va su
                // texto de vista, que es lo que el cuadro de texto tendrá y devolverá.
                self.page.code_text = self.page.doc.to_saved_html().html;
                self.page.doc_eol = eol::eol_or(&self.page.code_text, self.page.doc_eol);
                (eol::view_text(&self.page.code_text).into_owned(), "html", self.page.doc.is_server())
            }
        };
        let json = serde_json::to_string(&text).expect("json");
        // La pestaña a la que pertenece el texto: lo que la vista devuelva irá con ella.
        let tab = serde_json::to_string(&self.active_tab_id().encode()).expect("json");
        let view = serde_json::to_string(&self.code_view_restore.take()).expect("json");
        eval(
            &self.code,
            &format!("window.__code && window.__code.set({json}, {}, '{kind}', {server}, {tab}, {view})", self.page.code_force),
        );
        self.page.code_dirty = false;
        self.page.code_force = false;
        if let Some((line, col, len)) = self.page.pending_goto.take() {
            eval(&self.code, &format!("window.__code && window.__code.goto({line}, {col}, {len})"));
        }
        if let Some(id) = self.page.pending_show.take() {
            self.show_in_code(id);
        }
    }

    fn send_patch(&self, patch: &Patch) {
        let json = serde_json::to_string(patch).expect("json");
        eval(&self.canvas, &format!("window.__tk && window.__tk.apply({json})"));
    }

    fn highlight(&self) {
        self.send_patch(&Patch::Highlight { id: self.page.selection });
        self.send_insert_mark();
    }

    /// Envía al lienzo qué elementos fija la plantilla o un elemento de biblioteca, si el documento cambió desde el último
    /// envío.
    fn push_locks(&mut self) {
        if self.page.locks.as_ref().is_some_and(|(v, _)| *v == self.page.doc_version) {
            return;
        }
        // En una página de servidor no hay plantilla que valga: si su diseño está bloqueado, lo
        // está entero.
        let mut locks: HashMap<NodeId, Lock> = HashMap::new();
        self.page.from_template = None;
        if self.page.doc.is_server() {
            if self.design_locked() {
                locks.extend(self.page.doc.outline().into_iter().filter(|i| !i.text).map(|i| (i.id, Lock { fixed: true, item: None })));
            }
        } else {
            let html = self.page.doc.to_saved_html().html;
            self.page.from_template = template::template_of(&html);
            locks.extend(self.page.doc.template_locked(&html).into_iter().map(|id| (id, Lock { fixed: true, item: None })));
            for (id, file) in self.page.doc.library_locked(&html) {
                locks.entry(id).or_default().item = Some(file);
            }
        }
        let mut ids: Vec<NodeId> = locks.keys().copied().collect();
        ids.sort_unstable();
        let json = serde_json::to_string(&ids).expect("json");
        let blocked = serde_json::to_string(&self.page.doc.write_blocked()).expect("json");
        eval(&self.canvas, &format!("window.__tk && (window.__tk.setLocked({json}), window.__tk.setNoWrite({blocked}))"));
        self.page.locks = Some((self.page.doc_version, locks));
    }

    /// ¿Es una página de servidor cuyo diseño no se puede editar sin arriesgar su texto?
    fn design_locked(&self) -> bool {
        self.page.doc.is_server() && !self.page.doc.design_editable()
    }

    /// Antes de una orden del diseño en una página de servidor: si su diseño está bloqueado o
    /// `check` (si la hay) la impide, deja el aviso y da `true`. En HTML, siempre `false`.
    fn server_refuses(&mut self, check: Option<ServerCheck>) -> bool {
        if !self.page.doc.is_server() {
            return false;
        }
        // Lo que no se ofrece en una página de servidor no se ofrece, esté o no bloqueado su diseño.
        let why = match check {
            Some(c @ ServerCheck::Unavailable) => server_precheck(&self.page.doc, "", c),
            _ if self.design_locked() => Some(t("status.server_locked_design")),
            Some(c) => server_precheck(&self.page.doc, &self.page.doc.to_saved_html().html, c),
            None => None,
        };
        match why {
            Some(why) => {
                self.status = why;
                true
            }
            None => false,
        }
    }

    /// Avisa, una vez, de que el diseño de la página de servidor está bloqueado: al abrirla o
    /// cuando el texto escrito en el código la deja así. El aviso va detrás del que haya.
    fn notice_locked_design(&mut self) {
        if !self.design_locked() {
            self.page.lock_told = false;
            return;
        }
        if self.page.lock_told {
            return;
        }
        self.page.lock_told = true;
        let notice = t("status.server_locked_design");
        if self.status.is_empty() {
            self.status = notice;
        } else if !self.status.contains(&notice) {
            self.status = format!("{} · {notice}", self.status);
        }
    }

    /// Por qué no se puede editar, mover ni recibir nada el elemento bloqueado `id`: lo fija la
    /// plantilla, es de un elemento de biblioteca o, en una página de servidor, su diseño está
    /// bloqueado (sin el «⚠», que pone quien lo cuenta).
    fn locked_notice(&self, id: NodeId) -> String {
        // Dentro de lo que fija la plantilla, manda la plantilla.
        let file = self.lock_of(id).filter(|lock| !lock.fixed).and_then(|lock| lock.item.as_ref());
        if self.page.doc.is_server() {
            t("status.server_locked_design").trim_start_matches('⚠').trim_start().to_string()
        } else if let Some(file) = file {
            t!("status.library_locked_select", file = file)
        } else {
            t("status.template_locked_select")
        }
    }

    /// ¿Lo fija la plantilla o un elemento de biblioteca? (Según lo último enviado al lienzo, que es lo que ve el usuario.)
    fn is_locked(&self, id: NodeId) -> bool {
        self.lock_of(id).is_some()
    }

    fn lock_of(&self, id: NodeId) -> Option<&Lock> {
        self.page.locks.as_ref().and_then(|(_, locks)| locks.get(&id))
    }

    /// La ruta (como está en su marca) del elemento de biblioteca del que viene la selección.
    fn selected_item(&self) -> Option<String> {
        self.lock_of(self.page.selection?)?.item.clone()
    }

    /// Dónde caería `id` soltado en `place` de `target` (padre y posición), o por qué no se puede:
    /// lo que fija la plantilla no se mueve, y el resto sigue las reglas de anidación.
    fn drop_check(&self, id: NodeId, target: NodeId, place: &str) -> Result<(NodeId, usize), String> {
        if let Some(locked) = [id, target].into_iter().find(|id| self.is_locked(*id)) {
            return Err(self.locked_notice(locked));
        }
        self.page.doc.resolve_drop(id, target, place)
    }

    fn drag_over(&mut self, id: NodeId, target: NodeId, place: &str) {
        match self.drop_check(id, target, place) {
            Ok((parent, index)) => {
                self.send_patch(&Patch::InsertMark { parent: Some(parent), index });
                self.send_patch(&Patch::DropState { ok: true, why: None });
            }
            Err(why) => {
                self.send_patch(&Patch::InsertMark { parent: None, index: 0 });
                self.send_patch(&Patch::DropState { ok: false, why: Some(why) });
            }
        }
    }

    /// Arrastrando en el árbol DOM: la misma regla que `drag_over`, pero la respuesta va al
    /// panel (que pinta dónde caería) y el lienzo no se toca. La respuesta repite `target` y
    /// `place` para que el panel descarte la de una fila por la que ya pasó.
    fn tree_drag_over(&self, id: NodeId, target: NodeId, place: &str) {
        let reply = tree_drop_reply(self.drop_check(id, target, place), target, place);
        eval(&self.panel, &format!("window.__panel && window.__panel.dropState({reply})"));
    }

    /// Una orden del menú contextual del árbol DOM sobre `id`: `duplicate` (la copia justo
    /// detrás, seleccionada), `wrap` (con `<div>`, que queda seleccionado), `unwrap` (quita la
    /// etiqueta; queda seleccionado el primer hijo que sube o, si no sube ninguno, el padre) o
    /// `delete`. Una orden desconocida (un panel más nuevo) se ignora.
    fn tree_action(&mut self, id: NodeId, action: &str) {
        let Some(tag) = self.page.doc.tag(id).filter(|_| self.page.doc.is_attached(id)) else {
            self.status = format!("⚠ {}", t("command.element_gone"));
            return;
        };
        if self.server_refuses(None) {
            return;
        }
        match action {
            "duplicate" => {
                // Ni `html`, `head`, `body`, ni lo único del `<head>` (título, base, juego de caracteres).
                if !self.page.doc.duplicate_allowed(id) {
                    self.status = t!("status.duplicate_forbidden", tag = tag);
                    return;
                }
                let html = self.page.doc.to_saved_html().html;
                match self.page.doc.outer_source(&html, id) {
                    Some((fragment, elements)) => {
                        let done = t!("status.duplicated", tag = tag);
                        let had_code = self.page.doc.has_server_code(id);
                        if self.paste_fragment(id, &fragment, elements, &done, StepName::new("step.duplicate").arg("tag", &tag)) {
                            self.warn_copied_code(had_code);
                        }
                    }
                    None => self.status = t("status.element_not_located"),
                }
            }
            "wrap" => {
                let html = self.page.doc.to_saved_html().html;
                // El `<div>` ocupa el sitio del elemento.
                let key = self.page.doc.structural_key(id);
                let wrapped = self.page.doc.with_wrapped_in_div(&html, id);
                self.replace_from_tree(wrapped, StepName::new("step.wrap").arg("tag", &tag), key);
            }
            "unwrap" => {
                let html = self.page.doc.to_saved_html().html;
                // Con hijos elemento, el primero sube al sitio del elemento; si no, el padre.
                let has_kids = self.page.doc.outer_source(&html, id).is_some_and(|(_, elements)| elements > 1);
                let mut key = self.page.doc.structural_key(id);
                if let Some(k) = key.as_mut().filter(|_| !has_kids) {
                    k.pop();
                }
                let unwrapped = self.page.doc.with_unwrapped(&html, id);
                self.replace_from_tree(unwrapped, StepName::new("step.unwrap").arg("tag", &tag), key);
            }
            "delete" => self.delete_node(id),
            _ => {}
        }
    }

    /// Elimina `id` y deja la selección vacía.
    fn delete_node(&mut self, id: NodeId) {
        if self.page.doc.is_server() {
            self.delete_by_text(id);
        } else if self.run(Box::new(DeleteNode::new(id))).is_some() {
            self.page.selection = None;
            self.highlight();
        }
    }

    /// `delete_node` en una página de servidor: se quita su texto, sin tocar el resto. Si
    /// llevaba código de servidor (que en el diseño no se ve), se avisa.
    fn delete_by_text(&mut self, id: NodeId) {
        if self.server_refuses(None) {
            return;
        }
        let tag = self.page.doc.tag(id).unwrap_or_default();
        let had_code = self.page.doc.has_server_code(id);
        let saved = self.page.doc.to_saved_html().html;
        let removed = match self.page.doc.with_removed(&saved, id) {
            Ok(removed) => removed,
            Err(e) => {
                self.status = format!("⚠ {e}");
                return;
            }
        };
        let step = ReplaceDocument::new(&removed, self.page.doc.dialect()).named(StepName::new("step.delete_element").arg("tag", &tag));
        if self.run(Box::new(step)).is_some() {
            self.page.selection = None;
            self.highlight();
            self.page.code_force = true;
            if had_code {
                self.status = t("status.server_deleted_with_code");
            }
        }
    }

    /// Formato en Propiedades: `id` pasa a ser `tag` (`with_retagged`), un paso de deshacer;
    /// sigue seleccionado.
    fn retag(&mut self, id: NodeId, tag: &str) {
        let Some(old) = self.page.doc.tag(id).filter(|_| self.page.doc.is_attached(id)) else {
            self.status = format!("⚠ {}", t("command.element_gone"));
            return;
        };
        if old == tag || self.server_refuses(None) {
            return;
        }
        let html = self.page.doc.to_saved_html().html;
        let key = self.page.doc.structural_key(id);
        let retagged = self.page.doc.with_retagged(&html, id, tag);
        self.replace_from_tree(retagged, StepName::new("step.retag").arg("from", &old).arg("to", tag), key);
    }

    /// «+ Fila» en Propiedades (`with_row_added`): queda seleccionada la fila nueva.
    fn add_row(&mut self, id: NodeId) {
        if !self.page.doc.is_attached(id) {
            self.status = format!("⚠ {}", t("command.element_gone"));
            return;
        }
        if self.server_refuses(None) {
            return;
        }
        let html = self.page.doc.to_saved_html().html;
        match self.page.doc.with_row_added(&html, id) {
            Ok((new, key)) => self.replace_from_tree(Ok(new), StepName::new("step.add_row"), Some(key)),
            Err(e) => self.status = format!("⚠ {e}"),
        }
    }

    /// Lo que Edición → Tabla puede hacer con la celda seleccionada. Nada en una página de servidor o
    /// en lo que fija una plantilla o un elemento de biblioteca.
    fn table_ops(&self) -> Vec<TableOp> {
        match self.page.selection {
            Some(id) if !self.page.doc.is_server() && self.page.doc.is_attached(id) && !self.is_locked(id) => self.page.doc.table_ops(id),
            _ => Vec::new(),
        }
    }

    /// Una orden de Edición → Tabla, como un paso que se deshace.
    fn table_op(&mut self, op: TableOp) {
        let Some(id) = self.page.selection.filter(|&id| self.page.doc.is_attached(id) && !self.page.doc.is_server()) else {
            self.status = format!("⚠ {}", t("command.table_no_cell"));
            return;
        };
        let html = self.page.doc.to_saved_html().html;
        match self.page.doc.with_table_op(&html, id, op) {
            Ok(edit) => {
                let version = self.page.doc_version;
                self.replace_from_tree(Ok(edit.html), table_step(op), Some(edit.key));
                if self.page.doc_version != version && !edit.lost.is_empty() {
                    self.status = t!("status.table_merged_lost", list = edit.lost.join(" "));
                }
            }
            Err(e) => self.status = format!("⚠ {e}"),
        }
    }

    /// Sustituye el documento por `html` (calculado desde el árbol) como un paso `name` y
    /// selecciona lo que quede en la posición `key`. Un error se dice en la barra de estado.
    fn replace_from_tree(&mut self, html: Result<String, String>, name: StepName, key: Option<Vec<usize>>) {
        match html {
            Ok(html) => {
                if let Some(patches) = self.run(Box::new(ReplaceDocument::new(&html, self.page.doc.dialect()).named(name))) {
                    self.restore_selection(&patches, key);
                    self.page.code_force = true;
                }
            }
            Err(e) => self.status = format!("⚠ {e}"),
        }
    }

    /// Soltó `id` en `place` de `target`. Si las reglas de anidación no lo permiten, no se toca
    /// nada: el elemento sigue donde estaba y la barra de estado dice por qué.
    fn move_element(&mut self, id: NodeId, target: NodeId, place: &str) {
        match self.drop_check(id, target, place) {
            Ok((parent, index)) => {
                let same_place =
                    self.page.doc.parent_and_index(id).is_some_and(|(p, i)| p == parent && (index == i || index == i + 1));
                if same_place {
                    self.status = t("status.moved_same_place");
                } else if self.page.doc.is_server() {
                    self.move_by_text(id, parent, index);
                } else if self.run(Box::new(MoveNode::new(id, parent, index))).is_some() {
                    self.page.selection = Some(id);
                    self.status = t!("status.moved", path = self.page.doc.path(id).unwrap_or_default());
                }
            }
            Err(why) => self.status = t!("status.move_rejected", why = why),
        }
        self.highlight();
    }

    /// `move_element` en una página de servidor: su texto pasa, tal cual, al hueco de destino
    /// (`index` de `parent`, como en `MoveNode`), y queda seleccionado.
    fn move_by_text(&mut self, id: NodeId, parent: NodeId, index: usize) {
        if self.server_refuses(None) {
            return;
        }
        let tag = self.page.doc.tag(id).unwrap_or_default();
        let saved = self.page.doc.to_saved_html().html;
        let (moved, key) = match self.page.doc.with_moved(&saved, id, parent, index) {
            Ok(done) => done,
            Err(why) => {
                self.status = t!("status.move_rejected", why = why);
                return;
            }
        };
        let step = ReplaceDocument::new(&moved, self.page.doc.dialect()).named(StepName::new("step.move_element").arg("tag", &tag));
        if let Some(patches) = self.run(Box::new(step)) {
            self.restore_selection(&patches, Some(key));
            self.page.code_force = true;
            let path = self.page.selection.and_then(|id| self.page.doc.path(id)).unwrap_or_default();
            self.status = t!("status.moved", path = path);
        }
    }

    /// Pinta en el lienzo dónde caerá el próximo elemento.
    fn send_insert_mark(&self) {
        self.send_patch(&insert_mark(&self.page.doc, self.page.selection));
    }

    /// Ejecuta un comando y proyecta sus parches al lienzo.
    fn run(&mut self, cmd: Box<dyn Command>) -> Option<Vec<Patch>> {
        self.run_guarded(cmd, Guard::Design)
    }

    /// `run` para las órdenes que cambian a propósito lo que fija la plantilla (convertir la
    /// página en plantilla).
    fn run_unlocked(&mut self, cmd: Box<dyn Command>) -> Option<Vec<Patch>> {
        self.run_guarded(cmd, Guard::Unlocked)
    }

    /// Ejecuta `cmd` en la página del lienzo (`execute_guarded`) y lleva el resultado a las vistas.
    fn run_guarded(&mut self, cmd: Box<dyn Command>, guard: Guard) -> Option<Vec<Patch>> {
        match execute_guarded(&mut self.page, cmd, guard) {
            Ran::Done(patches) => {
                self.project(&patches);
                self.status.clear();
                Some(patches)
            }
            Ran::Failed(why) => {
                self.status = why;
                None
            }
            Ran::Refused { why, applied, back } => {
                // El lienzo pudo mostrar ya el cambio (texto escrito en él): se le envía y se
                // deshace (una recarga basta si alguno recarga), y la vista de código vuelve al
                // texto del documento.
                if !applied.contains(&Patch::Reload) {
                    self.project(&applied);
                }
                self.keep_writing = None;
                self.project(&back);
                // Los nodos vueltos a crear en el lienzo no llevan las marcas de bloqueo.
                self.page.locks = None;
                self.page.code_dirty = true;
                self.page.code_force = true;
                self.status = why;
                None
            }
        }
    }

    fn handle(&mut self, msg: FromWebview) {
        let msg = match msg {
            FromWebview::FromCanvas { v, msg } => match canvas_message_fate(&msg, v, self.load_version, self.canvas_since) {
                CanvasFate::Handle => *msg,
                CanvasFate::Drop => return,
                CanvasFate::LatePick => match late_pick(&self.page.doc, &msg) {
                    Some(id) => FromWebview::Select { id, at: None },
                    None => return,
                },
                CanvasFate::LateText => {
                    self.late_canvas_text(v, &msg);
                    return;
                }
            },
            msg => msg,
        };
        // El lienzo avisa del foco con cada pulsación: si no cambia de vista no hay nada que hacer
        // (ni estado que volver a mandar).
        if matches!(&msg, FromWebview::Focus { view } if focus_change(self.last_focus, view).is_none()) {
            return;
        }
        // Al volver a la ventana, casi siempre sin novedades: entonces no hay estado que mandar.
        if matches!(msg, FromWebview::CheckDisk) && !self.check_disk(None) {
            return;
        }
        // Lo escrito en la vista de código antes de cambiar de pestaña llega tarde: no es de la
        // pestaña activa, sino de la suya. El texto de un archivo va al suyo por su clave
        // (`set_file_text`); el HTML, a su página si sigue abierta (`late_source`).
        if let FromWebview::SetSource { tab, html } = &msg
            && !code_edit_target(Some(&self.active_tab_id()), tab)
            && !self.late_source(tab, html)
        {
            return;
        }
        // Desplazamientos que informan el lienzo y la vista de código: se anotan en la página, sin
        // nada más que enviar. Los de un lienzo ya sustituido (otra versión) no son de esta página.
        match &msg {
            FromWebview::CanvasScroll { v, y } => {
                if *v == self.load_version && y.is_finite() {
                    self.page.canvas_scroll = *y;
                    self.spell_canvas();
                }
                return;
            }
            FromWebview::CodeView { tab, view } => {
                if self.active_file.is_none() && code_edit_target(Some(&self.active_tab_id()), tab) {
                    self.page.code_view = Some(view.clone());
                }
                return;
            }
            _ => {}
        }
        // Lo que se está escribiendo en el lienzo: solo se anota, para la copia.
        if let FromWebview::EditDraft { id, text } = msg {
            self.recovery_draft(id, text);
            return;
        }
        if let FromWebview::EditRichDraft { from, blocks } = msg {
            self.recovery_rich_draft(from, blocks);
            return;
        }
        if let FromWebview::CodeDraft { tab, text } = msg {
            if code_edit_target(Some(&self.active_tab_id()), &tab) {
                self.recovery_typed(text);
            }
            return;
        }
        if matches!(msg, FromWebview::SetSource { .. } | FromWebview::SetFileText { .. }) {
            self.recovery_applied();
        }
        let is_matches = matches!(msg, FromWebview::Matches { .. });
        // Lo único que escribe el usuario en la vista de código; todo lo demás viene de fuera.
        let from_code = matches!(msg, FromWebview::SetSource { .. } | FromWebview::SetFileText { .. });
        // Órdenes que siempre dejan un aviso con su resultado: repetirlas cuenta como aviso nuevo
        // aunque el texto no cambie (guardar otra vez, volver a vincular la misma hoja).
        let reports = matches!(
            msg,
            FromWebview::Save | FromWebview::SaveAs | FromWebview::SaveAll | FromWebview::LinkCss { .. } | FromWebview::Copy | FromWebview::Paste
                | FromWebview::PasteText { .. } | FromWebview::FilePiece { .. }
                | FromWebview::Revert | FromWebview::ConvertToUtf8 | FromWebview::OpenBackups | FromWebview::MoveBackups
                | FromWebview::InsertCsvTable | FromWebview::ExportTableCsv | FromWebview::SetPageProps { .. }
                | FromWebview::ApplyTemplate { .. } | FromWebview::ExternalizeScript | FromWebview::PreviewInBrowser | FromWebview::RefreshView
                | FromWebview::CleanHtml | FromWebview::IndentHtml | FromWebview::MinifyHtml
                | FromWebview::CodeNotice { .. } | FromWebview::SaveUserSnippet { .. }
                | FromWebview::TreeAction { .. } | FromWebview::Retag { .. } | FromWebview::AddRow { .. } | FromWebview::TableOp { .. }
                | FromWebview::WriteRefused { .. }
        );
        let status_before = self.status.clone();
        match msg {
            FromWebview::Ready => {
                self.page.locks = None; // un lienzo recién cargado no tiene las marcas
                self.highlight();
                // Cualquier vista que termina de cargar necesita el código actual.
                self.page.code_dirty = true;
                self.page.code_force = true;
                self.files_dirty = true;
                self.classes_sent = None;
                // El árbol no se vuelve a mandar aquí: `Ready` no dice qué vista lo envía y el
                // lienzo lo manda tras cada recarga. Un panel recargado manda `SetDomOpen` justo
                // después, y eso basta para que reciba el árbol.
                // Los nombres del Historial sí: son pocos datos y un panel recargado no los tiene.
                self.page.names_sent = None;
                self.send_snippets();
                self.send_catalog();
                // Las vistas traen las preferencias, el tema y el acento de serie desde el arranque;
                // aquí se repiten por si esta carga es una vista recargada (aplicarlas dos veces no
                // cambia nada). Panel, barra, menú y código mandan este mismo `Ready`.
                self.push_prefs();
            }
            // `push_locks`, al final de `handle`, le manda las marcas a la página ya cargada.
            FromWebview::CanvasLoaded { v } => {
                // La de una carga anterior no dice nada de la última.
                if v == self.load_version {
                    self.canvas_ready = true;
                    // La del arranque no pasa por `load_canvas`.
                    if self.canvas_frame.is_none() {
                        self.canvas_frame = self.frame();
                    }
                }
                // El documento nuevo nace con el acento y las teclas con que se creó el lienzo: se le
                // ponen los de ahora.
                eval(&self.canvas, &accent::canvas_accent_js(&self.prefs));
                eval(&self.canvas, &canvas_keys_js(&self.prefs));
                self.canvas_renewed();
            }
            FromWebview::CanvasSwapFailed => {
                self.sync_shared();
                self.reload_canvas();
            }
            FromWebview::SpellPick { id, word, lang, nth, x, y } => self.spell_pick(id, word, lang, nth, x, y),
            FromWebview::MenusReady => {
                // Antes que la pantalla de inicio: lo que quedó de un cierre inesperado.
                let start = std::mem::take(&mut self.start_pending);
                if self.recovery.has_pending() {
                    self.open_menu(recovery::TOOL.to_string(), 0.0);
                } else if start {
                    self.open_menu(START_MENU.to_string(), 0.0);
                }
            }
            FromWebview::InsertImage { path } => self.insert_image(&path),
            FromWebview::NewFile { path } => self.new_file(&path),
            FromWebview::OpenPath { path } => self.open_path(&path),
            FromWebview::OpenCss { path } => self.open_tab(&path),
            FromWebview::OpenLinked { path } => self.open_linked(&path),
            FromWebview::NewTab => self.open_menu(START_MENU.to_string(), 0.0),
            FromWebview::CycleTab { step } => {
                if let Some(tab) = self.tabs.step(&self.active_tab_id(), step) {
                    self.activate_tab(&tab);
                    self.check_disk(Some(&tab));
                }
            }
            FromWebview::CloseActiveTab => {
                let tab = self.active_tab_id();
                self.close_tab(&tab);
            }
            FromWebview::ActivateTab { tab } => {
                if let Some(tab) = tabs::TabId::decode(&tab) {
                    self.activate_tab(&tab);
                    self.check_disk(Some(&tab));
                }
            }
            FromWebview::CloseTab { tab } => {
                if let Some(tab) = tabs::TabId::decode(&tab) {
                    self.close_tab(&tab);
                }
            }
            FromWebview::SetFileText { tab, text } => {
                if let Some(tabs::TabId::File(key)) = tabs::TabId::decode(&tab) {
                    self.set_file_text(&key, text);
                }
            }
            // Ya atendidos al principio.
            FromWebview::CheckDisk | FromWebview::CanvasScroll { .. } | FromWebview::CodeView { .. } | FromWebview::FromCanvas { .. } => {}
            FromWebview::LinkCss { path } => self.link_css(&path),
            FromWebview::DeletePath { path } => self.delete_path(&path),
            FromWebview::RenamePath { path, new_name } => self.rename_path(&path, &new_name),
            FromWebview::RefreshFiles => self.refresh_files(),
            FromWebview::SearchSite { open: false, filter } => self.search_site(filter),
            FromWebview::SearchSite { open: true, filter } => self.search_tabs(filter),
            FromWebview::SiteSearched { run, json } => {
                if run == self.site_search_run {
                    self.show_search(&json);
                }
            }
            FromWebview::CheckLinks => self.check_links(),
            FromWebview::ReviewSite => self.review_site(),
            FromWebview::SiteReviewed { run, json } => {
                if run == self.site_review_run {
                    self.show_site_review(&json);
                }
            }
            FromWebview::LinksChecked { run, json } => {
                if run == self.site_review_run {
                    self.show_links(&json);
                }
            }
            FromWebview::ListAssets => self.list_assets(),
            FromWebview::AssetsListed { run, json } => {
                if run == self.site_assets_run {
                    self.show_assets(&json);
                }
            }
            FromWebview::SetStylesMode { all } => self.styles_all = all,
            FromWebview::AddRule { style, file, selector, context } => {
                self.add_css_rule(style, file.as_deref(), &selector, context.as_deref());
            }
            FromWebview::RemoveRule { style, file, rule } => self.remove_css_rule(style, file.as_deref(), rule),
            FromWebview::SetSelector { style, file, rule, selector } => {
                self.set_css_selector(style, file.as_deref(), rule, &selector);
            }
            FromWebview::AddStyleBlock => self.add_style_block(),
            FromWebview::InsertMedia { path } => self.insert_media(&path),
            FromWebview::DragFile { path } => {
                let json = serde_json::to_string(&path).expect("json");
                eval(&self.code, &format!("window.__code && window.__code.fileDrag({json})"));
            }
            FromWebview::InsertFileAtCursor { path } => {
                self.show_code();
                // Si estaba oculta, primero el texto de ahora: la vista pregunta por el que tiene.
                self.push_code();
                let _ = self.code.focus();
                let json = serde_json::to_string(&path).expect("json");
                eval(&self.code, &format!("window.__code && window.__code.fileAtCursor({json})"));
            }
            FromWebview::FilePiece { path, context, at, tab } => self.file_piece(&path, &context, at, &tab),
            FromWebview::AddScript { path } => self.add_script(&path),
            FromWebview::SaveAsTemplate => {
                self.close_menu();
                self.save_as_template();
            }
            FromWebview::NewFromTemplate => {
                self.close_menu();
                self.new_page_from_template();
            }
            FromWebview::MakeRegion { name } => {
                self.close_menu();
                self.make_region(&name);
            }
            FromWebview::ApplyTemplateRequest => self.send_template_choices(),
            FromWebview::ApplyTemplateCheck { path, region } => self.check_template(&path, &region),
            FromWebview::ApplyTemplate { path, region } => {
                self.close_menu();
                self.apply_template(&path, &region);
            }
            FromWebview::DetachTemplate => {
                self.close_menu();
                self.detach_template();
            }
            FromWebview::InsertLibraryItem { path } => self.insert_library_item(&path),
            FromWebview::OpenLibraryItem => {
                self.close_menu();
                match self.selected_item() {
                    Some(file) => self.open_path(file.trim_start_matches('/')),
                    None => self.status = t("status.library_select"),
                }
            }
            FromWebview::DetachLibraryItem => {
                self.close_menu();
                self.detach_library_item();
            }
            FromWebview::CreateLibraryItem { name } => {
                self.close_menu();
                self.create_library_item(&name);
            }
            FromWebview::ReplaceInSite { count, files } => self.replace_in_site(count, files),
            FromWebview::GoTo { path, line, col, len, tab } => {
                self.close_menu(); // el resultado se ve en el código: el menú estorbaría
                match tab {
                    Some(tab) => self.go_to_tab(&tab, line, col, len),
                    None => self.go_to(&path, line, col, len),
                }
            }
            FromWebview::SetSource { html, .. } => {
                // Lo que ya muestra la vista de código no es un cambio. Lo que sí lo es vuelve
                // con `\n` en cada línea: recibe el fin de línea del documento.
                if let Some(html) = eol::from_view(&self.page.code_text, &html, self.page.doc_eol) {
                    // Los ids cambian al reemplazar el documento: la selección se conserva
                    // por posición para que el lienzo no «olvide» lo que se estaba mirando.
                    let key = self.selection_key();
                    let step = ReplaceDocument::new(&html, self.page.doc.dialect()).named(StepName::new("step.type_code"));
                    let done = self.run_guarded(Box::new(step), Guard::Typed);
                    if let Some(patches) = &done {
                        self.restore_selection(patches, key);
                    }
                    // Rechazado por tocar lo que fija la plantilla: `run` pidió devolver a la
                    // vista el texto del documento, que no cambió.
                    let refused = done.is_none() && self.page.code_force;
                    if !refused {
                        self.page.code_text = html;
                        self.page.doc_eol = eol::eol_or(&self.page.code_text, self.page.doc_eol);
                        // El texto escrito es ya el de la vista: no hace falta devolvérselo.
                        self.page.code_dirty = false;
                    }
                }
            }
            FromWebview::SetFileDecl { path, rule, name, value } => {
                self.set_file_decl(&path, rule, &name, value.as_deref());
            }
            FromWebview::SetCodeView { open } => {
                if open {
                    self.show_code();
                } else {
                    self.set_arrangement(Arrangement::CanvasOnly);
                }
            }
            FromWebview::SetLayout { layout } => match Arrangement::parse(&layout) {
                Some(a) => self.set_arrangement(a),
                None => self.status = t!("status.layout_unsupported", layout = layout),
            },
            FromWebview::Select { id, .. } => self.select_element(id),
            FromWebview::GoToLine { line } => {
                self.close_menu(); // el aviso se ve en el código: el menú estorbaría
                self.show_code();
                self.activate(None);
                // La vista de código cuenta líneas y columnas desde 0; el aviso, las líneas desde 1.
                self.page.pending_goto = Some((line.saturating_sub(1), 0, 0));
            }
            FromWebview::GoToElement { id } => {
                if self.page.doc.contains(id) {
                    self.select_element(id);
                    self.reveal_section("dom");
                }
            }
            FromWebview::CursorAt { offset } => self.select_from_cursor(offset),
            FromWebview::ExpandAbbreviation { before, unit } => {
                let reply = serde_json::to_string(&expansion_reply(&before, &unit)).expect("json");
                eval(&self.code, &format!("window.__code && window.__code.expansion({reply})"));
            }
            FromWebview::CodeCommand { name } => {
                self.close_menu();
                // Sin la vista de código a la vista no hay sobre qué actuar.
                if self.code_open
                    && let Some(js) = code_command_js(&name)
                {
                    let _ = self.code.focus();
                    eval(&self.code, &js);
                }
            }
            FromWebview::CodeNotice { notice } => {
                // Un aviso desconocido (una vista más nueva que este código) se deja pasar.
                if let Some(key) = code_notice_key(&notice) {
                    self.status = t(key);
                }
            }
            FromWebview::Copy => self.copy_selection(),
            FromWebview::Paste => self.paste_clipboard(),
            FromWebview::PasteText { text, plain, html } => self.paste_text(&text, plain, html.as_deref()),
            FromWebview::OpenMenu { name, x } => self.open_menu(name, x),
            FromWebview::ShowSection { section } => {
                if temiktli_core::prefs::SECTIONS.contains(&section.as_str()) {
                    self.close_menu();
                    let mut next = self.prefs.clone();
                    if show_section_prefs(&mut next, &section) {
                        self.set_prefs(next);
                    }
                    // El foco y la sección, tras recolocar las vistas (`apply_pending_focus`).
                    self.pending_focus = Some(PendingFocus::Section(section));
                }
            }
            FromWebview::TogglePanel => {
                let next = Prefs { show_panel: !self.prefs.show_panel, ..self.prefs.clone() };
                // Apagado, el panel no debe quedarse con el foco: vuelve a la vista principal.
                if !next.show_panel {
                    self.pending_focus = Some(PendingFocus::MainView);
                }
                self.set_prefs(next);
            }
            FromWebview::RefreshView => {
                self.refresh_files();
                self.reload_canvas();
                self.status = t("status.refreshed");
            }
            FromWebview::OpenMenuByKey { name } => {
                if is_key_menu(&name) {
                    let _ = self.toolbar.focus();
                    let arg = serde_json::to_string(&name).expect("json");
                    eval(&self.toolbar, &format!("window.__toolbar && window.__toolbar.openMenuNamed({arg})"));
                }
            }
            FromWebview::CloseMenu { refocus } => {
                let was_open = self.open_menu.is_some();
                self.close_menu();
                if refocus && was_open {
                    let _ = self.toolbar.focus();
                    eval(&self.toolbar, "window.__toolbar && window.__toolbar.refocus()");
                }
            }
            FromWebview::MenuSize { width, height } => {
                // Un tamaño absurdo (o NaN) no debe descolocar la ventana.
                if width.is_finite() && height.is_finite() && width >= 40.0 && height >= 20.0 {
                    self.menu_dims = Some((width.min(900.0), height.min(900.0)));
                }
            }
            FromWebview::SetInner { id, html } => self.set_inner_html(id, &html),
            FromWebview::Review => self.start_review(),
            FromWebview::FixIssue { index } => self.fix_issue(index),
            FromWebview::CleanHtml => {
                self.close_menu();
                self.clean_html();
            }
            FromWebview::IndentHtml => {
                self.close_menu();
                self.reformat(false);
            }
            FromWebview::MinifyHtml => {
                self.close_menu();
                self.reformat(true);
            }
            FromWebview::SetLanguage { lang } => {
                self.close_menu();
                self.set_language(lang);
                // La ventana Preferencias vuelve a mostrar el idioma guardado (si no se pudo
                // guardar, el de antes).
                self.push_prefs();
            }
            FromWebview::SetAutoReview { on } => {
                self.auto_review = on;
                self.note_pref(PrefChange::AutoReview(on));
            }
            // El menú no se cierra aquí: lo cierra quien manda el paso si debe (con el editor de
            // fragmentos abierto, Ctrl + `+` no lo cierra).
            FromWebview::ZoomCanvas { step } => self.note_zoom(step),
            FromWebview::SetCodeFirst { on } => {
                self.close_menu();
                self.note_pref(PrefChange::CodeFirst(on));
            }
            FromWebview::TogglePref { name } => {
                self.close_menu();
                if let Some(change) = toggled_pref(&self.prefs, &name) {
                    self.note_pref(change);
                }
            }
            FromWebview::SetPrefs { prefs } => self.set_prefs(Prefs::from_value(&prefs)),
            FromWebview::ResetPrefs => {
                // `wrap` y `review_on_save` quedan fijados: así no se vuelven a migrar.
                let fixed = Prefs { wrap: Some(false), review_on_save: Some(true), ..Prefs::default() };
                self.set_prefs(fixed);
            }
            FromWebview::CreateLanguageTemplate { code, name } => self.create_language_template(&code, &name),
            FromWebview::OpenLanguagesFolder => self.open_languages_folder(),
            FromWebview::OpenPreferences => {
                self.close_menu();
                self.want_prefs_window = true;
            }
            FromWebview::ClosePreferences => self.prefs_view = None,
            FromWebview::OpenTool { tool } => self.open_tool(&tool),
            FromWebview::CloseTool { tool } => self.close_tool(&tool),
            FromWebview::Tool { tool, msg } => self.tool_msg(&tool, msg),
            FromWebview::EditDraft { .. } | FromWebview::EditRichDraft { .. } | FromWebview::CodeDraft { .. } => {} // Atendidos antes.
            FromWebview::ToolDone { tool, run, msg } => self.tool_done(&tool, run, msg),
            FromWebview::LegacyPrefs { wrap, auto_review } => {
                if merge_legacy(&mut self.prefs, wrap, auto_review) {
                    self.auto_review = self.prefs.review_on_save();
                    self.save_prefs();
                }
            }
            FromWebview::SaveSnippet { name } => {
                self.close_menu();
                self.save_snippet(&name);
            }
            FromWebview::InsertPiece { id, today } => {
                self.close_menu();
                self.insert_piece(&id, &today);
                self.reveal_section("insert");
            }
            // Ya filtrado al principio: solo llega si cambia la vista.
            FromWebview::Focus { view } => {
                if let Some(to) = focus_change(self.last_focus, &view) {
                    self.last_focus = to;
                }
            }
            FromWebview::SetFavorite { id, on } => self.set_favorite(&id, on),
            FromWebview::SetInsertCategory { category } => self.set_insert_category(&category),
            FromWebview::DeleteSnippet { index } => self.delete_snippet(index),
            FromWebview::SaveUserSnippet { index, name, description, folder, before, after } => {
                self.save_user_snippet(index, [&name, &description, &folder, &before, &after]);
            }
            FromWebview::SnippetDraft { index } => self.snippet_draft(index),
            FromWebview::DraftText { text } => self.send_draft(&text),
            FromWebview::PieceInserted { name } => self.status = t!("status.piece_inserted", name = name),
            FromWebview::Contrast { items, checked, skipped } => self.finish_review(items, checked, skipped),
            FromWebview::EditRich { from, blocks, keep } => self.write_rich(&from, &blocks, keep),
            FromWebview::WriteRefused { id } => {
                let block = self.page.doc.write_target(id).unwrap_or(id);
                if self.is_locked(block) {
                    self.status = format!("⚠ {}", self.locked_notice(block));
                } else if let Some(why) = self.page.doc.write_refusal(block) {
                    self.status = format!("⚠ {}", t(why));
                }
            }
            FromWebview::EditText { id, text } => {
                if self.server_refuses(Some(ServerCheck::Text(id))) {
                    // Su texto con código no se puede escribir (`text` da `None`): el lienzo,
                    // que ya muestra lo tecleado, vuelve a cargar el documento, que no cambió.
                    self.update_canvas();
                } else if self.page.doc.text(id).as_deref() != Some(text.as_str())
                    && self.run(Box::new(SetText::new(id, text))).is_none()
                {
                    // El lienzo ya muestra el texto editado: devolverle el real.
                    if let Some(real) = self.page.doc.text(id) {
                        self.send_patch(&Patch::SetText { id, text: real });
                    }
                }
            }
            FromWebview::SetAttr { id, name, value } => {
                if self.page.doc.attr(id, &name.to_ascii_lowercase()) != value
                    && !self.server_refuses(Some(ServerCheck::Attr(id, &name, value.as_deref())))
                {
                    self.run(Box::new(SetAttr::new(id, name, value)));
                }
            }
            FromWebview::Insert { tag } => {
                self.insert(tag);
                self.reveal_section("insert");
            }
            FromWebview::Delete => match self.page.selection {
                Some(id) => self.delete_node(id),
                None => self.status = t("status.delete_select"),
            },
            FromWebview::DragOver { id, target, place } => self.drag_over(id, target, &place),
            FromWebview::MoveElement { id, target, place } => self.move_element(id, target, &place),
            FromWebview::DragEnd => self.send_insert_mark(),
            FromWebview::SetDomOpen { open } => {
                self.dom_open = open;
                // Al abrir, el árbol viaja en este mismo ciclo aunque el documento no cambiara.
                if open {
                    self.page.outline_sent = None;
                }
            }
            FromWebview::TreeAction { id, action } => self.tree_action(id, &action),
            FromWebview::Retag { id, tag } => self.retag(id, &tag),
            FromWebview::AddRow { id } => self.add_row(id),
            FromWebview::TableOp { op } => {
                self.close_menu();
                self.table_op(op);
            }
            FromWebview::TreeDragOver { id, target, place } => self.tree_drag_over(id, target, &place),
            FromWebview::HistoryGoTo { done } => self.history_go_to(done),
            FromWebview::Undo => self.undo(),
            FromWebview::Redo => self.redo(),
            FromWebview::Open => self.open_dialog(),
            FromWebview::Save => {
                let tab = self.active_tab_id();
                self.save_tab(&tab, false);
            }
            // «Guardar como» es de páginas: la del lienzo, aunque la pestaña activa sea un archivo.
            FromWebview::SaveAs => {
                self.save_tab(&tabs::TabId::Page(self.page.id), true);
            }
            FromWebview::SaveAll => {
                self.save_all();
            }
            FromWebview::CloseDocument => self.close_document(),
            FromWebview::Revert => {
                self.close_menu();
                self.revert();
            }
            FromWebview::ConvertToUtf8 => {
                self.close_menu();
                self.convert_to_utf8();
            }
            FromWebview::OpenBackups => {
                self.close_menu();
                self.open_backups();
            }
            FromWebview::MoveBackups => {
                self.close_menu();
                self.move_backups();
            }
            FromWebview::PagePropsRequest => self.send_page_props(),
            FromWebview::SetPageProps { title, style } => {
                self.close_menu();
                self.set_page_props(title, style);
            }
            FromWebview::InsertCsvTable => {
                self.close_menu();
                self.insert_csv_table();
            }
            FromWebview::ExportTableCsv => {
                self.close_menu();
                self.export_table_csv();
            }
            FromWebview::ExternalizeScript => {
                self.close_menu();
                self.externalize_script();
            }
            FromWebview::PreviewInBrowser => {
                self.close_menu();
                self.preview_in_browser();
            }
            FromWebview::NewDocument { layout } => {
                self.close_menu();
                self.new_document(&layout);
            }
            FromWebview::OpenRecent { index } => {
                self.close_menu();
                self.open_recent(index);
            }
            FromWebview::ClearRecent => {
                self.close_menu();
                self.clear_recent();
            }
            FromWebview::SetViewport { width } => match width {
                None => self.viewport = None,
                Some(w) if VIEWPORT_PRESETS.contains(&w) => self.viewport = Some(w),
                Some(w) => self.status = t!("status.viewport_unsupported", width = w),
            },
            FromWebview::SetTheme { theme } => match theme.as_str() {
                "system" | "light" | "dark" => {
                    self.theme = theme;
                    self.apply_theme();
                }
                other => self.status = t!("status.theme_unknown", theme = other),
            },
            FromWebview::SetDecl { style, rule, name, value } => {
                // Un `<style>` con código de servidor no se toca desde Estilos.
                if !self.server_refuses(Some(ServerCheck::Text(style))) {
                    match self.page.doc.css_with_decl(style, rule, &name, value.as_deref(), &self.css_style()) {
                        Some(css) => {
                            self.run(Box::new(SetText::new(style, css)));
                        }
                        None => self.status = t("status.invalid_declaration"),
                    }
                }
            }
            FromWebview::Matches { id, rules } => {
                // Una respuesta tardía (otra selección, o CSS ya cambiado) se descarta.
                if Some(id) == self.page.selection && rules.len() == self.page.probed_rules.len() {
                    self.page.matched_rules = self
                        .page.probed_rules
                        .iter()
                        .zip(rules)
                        .filter(|(_, hit)| *hit)
                        .map(|(r, _)| r.clone())
                        .collect();
                }
            }
        }
        if !is_matches {
            self.request_matches();
        }
        // Un cambio que no nació en el editor de código se muestra siempre: el usuario no
        // está escribiendo ahí (aunque ese webview aún crea tener el foco).
        if !from_code && self.page.code_dirty {
            self.page.code_force = true;
        }
        self.notice_locked_design();
        if !self.status.is_empty() && (reports || self.status != status_before) {
            self.status_seq += 1;
        }
        self.adopt_filler();
        self.sync_tab_row();
        self.save_session();
        self.recovery_prune();
        self.push_locks();
        self.push_tabs();
        self.push_linked();
        self.push_code();
        self.push_state();
        self.expire_review();
        self.spell_sync();
    }

    /// Pide al lienzo qué reglas CSS afectan al elemento seleccionado; la respuesta llega
    /// como `Matches`.
    fn request_matches(&mut self) {
        let Some(id) = self.page.selection else {
            self.page.probed_rules.clear();
            self.page.matched_rules.clear();
            return;
        };
        let rules = self.all_rule_views();
        let same = rules == self.page.probed_rules && self.page.classes_of == Some(self.page.doc_version);
        self.page.probed_rules = rules;
        // Reunirlas recorre la página entera: solo si cambió ella o alguna hoja.
        if !same {
            self.page.classes_of = Some(self.page.doc_version);
            self.page.classes = page_classes(self.page.doc.class_attrs().into_iter(), self.page.probed_rules.iter().map(|r| r.selector.clone()));
        }
        let probe: Vec<_> = self
            .page.probed_rules
            .iter()
            .map(|r| serde_json::json!({ "selector": r.selector, "context": r.context }))
            .collect();
        let json = serde_json::to_string(&probe).expect("json");
        eval(&self.canvas, &format!("window.__tk && window.__tk.matchRules({id}, {json})"));
    }

    /// El reparto de la ventana con las preferencias de ahora.
    fn shape(&self) -> Shape {
        Shape::new(&self.prefs, self.viewport, self.arrangement, self.fractions, !self.linked.is_empty())
    }

    fn relayout(&mut self, window: &Window) {
        let size = window.inner_size();
        let z = boxes((size.width, size.height), window.scale_factor(), &self.shape());
        let vis = (self.arrangement.canvas_visible(), self.code_open);
        let ui = self.prefs.ui_factor();
        let popup = self.open_menu.as_deref().map(|name| {
            let p = popup_px((size.width, size.height), window.scale_factor(), ui, name, self.menu_x, self.menu_dims);
            // Las sugerencias salen donde se pulsó, sin salirse de la ventana.
            if name != spell::MENU {
                return p;
            }
            let (x, y) = self.spell.at;
            (x.clamp(0, size.width.saturating_sub(p.2) as i32), y.clamp(0, size.height.saturating_sub(p.3) as i32), p.2, p.3)
        });
        // El aviso de la franja (ancho de prueba recortado) depende del ancho de prueba, que puede
        // cambiar sin que cambie el reparto.
        let clip = if vis.0 {
            viewport_seen(z.canvas.2, self.viewport, window.scale_factor(), self.prefs.zoom_factor())
                .zip(self.viewport)
                .map(|(seen, width)| (width, seen))
        } else {
            None
        };
        if self.clip_sent != Some(clip) {
            self.clip_sent = Some(clip);
            let args = clip.map_or("null, null".to_string(), |(w, seen)| format!("{w}, {seen}"));
            eval(&self.toolbar, &format!("window.__toolbar && window.__toolbar.clip({args})"));
        }
        // El alto que les queda a los submenús: se guarda para el próximo menú y, si hay uno
        // abierto y cambió (la ventana o la escala), se le dice ya.
        let room = popup_room_css((size.width, size.height), window.scale_factor(), ui);
        self.popup_room = Some(room);
        if self.open_menu.is_some() && self.room_sent != Some(room) {
            self.room_sent = Some(room);
            eval(&self.popup, &format!("window.__popup && window.__popup.room({room})"));
        }
        if self.last_layout == Some((z, vis, popup)) {
            return;
        }
        self.last_layout = Some((z, vis, popup));
        let _ = self.toolbar.set_bounds(rect(z.toolbar.0, z.toolbar.1, z.toolbar.2, z.toolbar.3));
        if let Some(p) = popup {
            let _ = self.popup.set_bounds(rect(p.0, p.1, p.2, p.3));
        }
        let _ = self.popup.set_visible(popup.is_some());
        let _ = self.canvas.set_bounds(rect(z.canvas.0, z.canvas.1, z.canvas.2, z.canvas.3));
        let _ = self.canvas.set_visible(vis.0);
        let _ = self.code.set_bounds(rect(z.code.0, z.code.1, z.code.2, z.code.3));
        let _ = self.code.set_visible(vis.1);
        let _ = self.panel.set_bounds(rect(z.panel.0, z.panel.1, z.panel.2, z.panel.3));
        let _ = self.panel.set_visible(z.panel.2 > 0);
        // Lo que dejó libre un webview al encogerse no se borra solo.
        paint_window_background(window);
    }

    /// El ratón se movió sobre la ventana principal (solo llega desde lo que no cubre un
    /// webview, o desde cualquier sitio mientras se arrastra con el ratón capturado).
    fn pointer_moved(&mut self, window: &Window, pos: (f64, f64)) {
        let size = (window.inner_size().width, window.inner_size().height);
        let scale = window.scale_factor();
        if self.dragging {
            if let Some(f) = fraction_at(size, scale, &self.shape(), pos) {
                match self.arrangement {
                    Arrangement::Below => self.fractions.below = f,
                    Arrangement::Side => self.fractions.side = f,
                    Arrangement::CodeOnly | Arrangement::CanvasOnly => {}
                }
                self.relayout(window);
            }
            return;
        }
        let z = boxes(size, scale, &self.shape());
        let over = z.divider.is_some_and(|d| inside(d, pos));
        if over != self.over_divider {
            self.over_divider = over;
            window.set_cursor_icon(match (over, self.arrangement) {
                (true, Arrangement::Side) => CursorIcon::ColResize,
                (true, _) => CursorIcon::RowResize,
                (false, _) => CursorIcon::Default,
            });
        }
    }

    /// Botón izquierdo del ratón: pulsar sobre el divisor empieza a arrastrarlo.
    fn pointer_button(&mut self, window: &Window, pressed: bool) {
        if pressed && self.over_divider {
            self.dragging = true;
            capture_mouse(window, true);
        } else if !pressed && self.dragging {
            self.dragging = false;
            capture_mouse(window, false);
            // El divisor queda donde se soltó: se recuerda para la próxima vez.
            self.note_pref(PrefChange::Split(self.fractions));
        }
    }

    /// Fuerza el `prefers-color-scheme` del lienzo (solo el lienzo: el panel sigue al sistema).
    fn apply_theme(&mut self) {
        #[cfg(windows)]
        {
            use wry::{Theme, WebViewExtWindows};
            let t = match self.theme.as_str() {
                "light" => Theme::Light,
                "dark" => Theme::Dark,
                _ => Theme::Auto,
            };
            if let Err(e) = self.canvas.set_theme(t) {
                self.status = t!("status.theme_failed", error = e);
            }
        }
    }

    /// Un aviso en la ventana Preferencias, junto a los botones de idioma (si está abierta).
    fn prefs_notice(&self, text: &str, kind: NoticeKind) {
        if let Some(view) = &self.prefs_view {
            let text = serde_json::to_string(text).expect("json");
            let kind = kind.as_str();
            eval(view, &format!("window.__prefs && window.__prefs.notice({text}, '{kind}')"));
        }
    }

    /// «Crear plantilla de idioma…»: escribe `languages/<código>.json` y lo dice en la ventana.
    fn create_language_template(&mut self, code: &str, name: &str) {
        let Some(dir) = self.languages_dir.clone() else {
            self.prefs_notice(&t("prefs.languages_no_storage"), NoticeKind::Bad);
            return;
        };
        let (text, kind) = match write_language_template(&dir, code, name) {
            TemplateOutcome::Written(path) => (t!("prefs.template_written", path = path.display()), NoticeKind::Ok),
            TemplateOutcome::Exists(path) => (t!("prefs.template_exists", path = path.display()), NoticeKind::Info),
            TemplateOutcome::BadCode => (t!("prefs.template_bad_code", code = code.trim()), NoticeKind::Bad),
            TemplateOutcome::Failed(e) => (t!("status.file_create_failed", path = dir.display(), error = e), NoticeKind::Bad),
        };
        self.prefs_notice(&text, kind);
    }

    /// «Abrir carpeta de idiomas»: la crea si falta y la abre en el explorador del sistema.
    fn open_languages_folder(&mut self) {
        let Some(dir) = self.languages_dir.clone() else {
            self.prefs_notice(&t("prefs.languages_no_storage"), NoticeKind::Bad);
            return;
        };
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.prefs_notice(&t!("status.file_create_failed", path = dir.display(), error = e), NoticeKind::Bad);
        } else if let Err(e) = backups::open_folder(&dir) {
            self.prefs_notice(&t!("prefs.languages_open_failed", path = dir.display(), error = e), NoticeKind::Bad);
        }
    }

    /// Guarda el idioma elegido en el menú («system» o un código). Se aplica al reiniciar: los
    /// webviews ya tienen sus textos incrustados y el núcleo su diccionario.
    fn set_language(&mut self, lang: String) {
        if lang != "system" && !i18n::is_available(&lang) {
            return;
        }
        let name = if lang == "system" {
            t("prefs.language_system")
        } else {
            i18n::language_names().into_iter().find(|(c, _)| *c == lang).map(|(_, n)| n).unwrap_or_default()
        };
        let Some(path) = &self.config_path else {
            self.status = t("status.language_no_storage");
            return;
        };
        let mut cfg = config::load(path);
        cfg.language = Some(lang.clone());
        match config::save(path, &cfg) {
            Ok(()) => {
                self.language = lang;
                self.status = t!("status.language_saved", name = name);
                // La barra de estado pasa desapercibida y el cambio no se ve hasta reiniciar:
                // un diálogo deja claro que hay que hacerlo. Con la ventana Preferencias abierta no:
                // cada flecha sobre su desplegable cerrado cambia el idioma, y el aviso sale junto
                // al selector.
                if self.prefs_view.is_none() {
                    MessageDialog::new()
                        .set_level(MessageLevel::Info)
                        .set_title(t("prefs.language"))
                        .set_description(self.status.clone())
                        .set_buttons(MessageButtons::Ok)
                        .show();
                }
            }
            Err(e) => self.status = t!("status.language_save_failed", error = e),
        }
    }

    fn after_history(&mut self, status: &str, patches: &[Patch]) {
        self.page.doc_version += 1;
        self.project(patches);
        self.page.dirty = true;
        // Deshacer/rehacer puede cambiar el código por debajo del cursor: se fuerza.
        self.page.code_dirty = true;
        self.page.code_force = true;
        self.status = status.into();
        // Deshacer una inserción deja la selección apuntando a un nodo descolgado.
        if self.page.selection.is_some_and(|id| !self.page.doc.is_attached(id)) {
            self.page.selection = None;
        }
        self.highlight();
    }

    /// Dónde cae un elemento nuevo según la selección, al estilo de un panel Insertar.
    fn insert(&mut self, tag: String) {
        self.insert_with(tag, Vec::new());
    }

    /// Inserta una imagen del sitio como `<img src alt>`, donde caería cualquier elemento nuevo.
    fn insert_image(&mut self, rel: &str) {
        let Some(root) = self.site_root() else {
            self.status = t("status.image_no_folder");
            return;
        };
        if !site::is_image(rel) || site::resolve_in_root(&root, rel).is_none() {
            self.status = t!("status.image_cannot_insert", path = rel);
            return;
        }
        let attrs = vec![
            // Desde la carpeta del documento (una plantilla está en Templates/).
            ("src".to_string(), self.link_base().href(rel)),
            ("alt".to_string(), site::alt_from(rel)),
        ];
        if self.insert_with("img".into(), attrs) {
            self.status = t!("status.image_inserted", path = rel);
        }
    }

    /// Crea una carpeta (si lo escrito termina en `/` o no tiene extensión) o un archivo nuevo
    /// en la carpeta del sitio, sin pisar nada. Un archivo creado se abre.
    fn new_file(&mut self, rel: &str) {
        let rel = rel.trim();
        let Some(root) = self.site_root() else {
            self.status = t("status.new_no_folder");
            return;
        };
        if site::wants_folder(rel) {
            let shown = rel.trim_end_matches('/');
            match site::new_folder_target(&root, rel).and_then(|dir| {
                std::fs::create_dir_all(&dir).map_err(|e| t!("status.folder_create_failed", path = shown, error = e))
            }) {
                Ok(()) => {
                    self.refresh_files();
                    self.status = t!("status.folder_created", path = shown);
                }
                Err(e) => self.status = format!("⚠ {e}"),
            }
            return;
        }
        let target = match site::new_file_target(&root, rel) {
            Ok(t) => t,
            Err(e) => {
                self.status = format!("⚠ {e}");
                return;
            }
        };
        let new_eol = eol::default_eol(&self.prefs);
        // `create_new` falla si el archivo apareció entretanto: nunca se sobrescribe.
        let created = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .and_then(|mut f| std::io::Write::write_all(&mut f, eol::to_disk(&site::new_file_template(rel), new_eol).as_bytes()));
        if let Err(e) = created {
            self.status = t!("status.file_create_failed", path = rel, error = e);
            return;
        }
        self.refresh_files();
        // Una página se abre como documento; lo demás, en su pestaña de la vista de código.
        if filekind::opens_in_tab(rel) {
            self.open_tab(rel);
        } else {
            self.open_path(rel);
        }
        if !self.status.starts_with('⚠') {
            self.status = t!("status.file_created", path = rel);
        }
    }

    /// Id y ruta dentro de `root` (con `/`) de cada página abierta que está en ese sitio: la del
    /// lienzo y las inactivas. Se mide antes de mover o borrar nada: se canonicaliza (para que
    /// coincida con las rutas del panel aunque Windows las escriba distinto), y después de
    /// borrarlo o moverlo ya no se puede.
    fn page_rels(&self, root: &Path) -> Vec<(PageId, String)> {
        self.all_pages().filter(|p| !p.filler).filter_map(|p| Some((p.id, rel_within(root, p.path.as_deref()?)?))).collect()
    }

    /// Los búferes del sitio `root`: su ruta en él y su texto. Los de otros sitios no cuentan:
    /// pueden tener la misma ruta relativa que un archivo de este.
    fn open_buffers(&self, root: &Path) -> Vec<(String, String)> {
        self.text_files.iter().filter_map(|c| Some((buffer_rel(root, c)?, c.text.clone()))).collect()
    }

    /// Cuántos búferes con cambios son `rel` del sitio `root` o, si es una carpeta, están dentro.
    fn dirty_buffers_in(&self, root: &Path, rel: &str, is_dir: bool) -> usize {
        self.text_files
            .iter()
            .filter(|c| c.dirty() && buffer_rel(root, c).is_some_and(|r| relink::points_into(&r, rel, is_dir)))
            .count()
    }

    /// Envía a la Papelera un archivo o carpeta del sitio tras confirmarlo (con el detalle de
    /// lo que contiene y de los enlaces que se romperán). Las páginas abiertas que son lo borrado,
    /// o están dentro (la del lienzo y las inactivas), siguen abiertas sin ruta, con sus cambios.
    fn delete_path(&mut self, rel: &str) {
        let Some(root) = self.site_root() else {
            self.status = t("status.delete_no_folder");
            return;
        };
        let abs = match fileops::locate(&root, rel) {
            Ok(a) => a,
            Err(e) => {
                self.status = format!("⚠ {e}");
                return;
            }
        };
        let is_dir = abs.is_dir();
        // Hay que medirlo antes de borrar: después ya no se puede canonicalizar la ruta.
        let gone_pages: Vec<PageId> =
            self.page_rels(&root).into_iter().filter(|(_, r)| fate_on_delete(r, rel, is_dir) == PageFate::Gone).map(|(id, _)| id).collect();
        let im = fileops::impact(&root, rel, is_dir, true);
        let dirty_tabs = self.dirty_buffers_in(&root, rel, is_dir);
        let answer = MessageDialog::new()
            .set_level(MessageLevel::Warning)
            .set_title(t("dialog.delete_title"))
            .set_description(delete_summary(rel, is_dir, &im, dirty_tabs, gone_pages.len()))
            .set_buttons(MessageButtons::OkCancel)
            .show();
        if answer != MessageDialogResult::Ok {
            return;
        }
        let gone_key = site::file_key(&root.join(rel));
        if let Err(e) = fileops::delete_to_trash(&root, rel, &fileops::SystemTrash) {
            self.status = format!("⚠ {e}");
            return;
        }
        // Las pestañas abiertas dentro de lo borrado se cierran (sus pasos de deshacer, también).
        let gone_file = |k: &Path| key_within(k, &gone_key, is_dir);
        self.text_files.retain(|c| !gone_file(&c.key));
        // Los búferes son de todas las páginas: sus pasos también se van de todas.
        let keep = |s: &Step| !matches!(s, Step::Text(e) if gone_file(&e.file));
        for page in self.all_pages_mut() {
            page.undo_log.retain(keep);
            page.redo_log.retain(keep);
        }
        self.sync_overrides();
        self.refresh_canvas_css();
        if self.active_file.as_deref().is_some_and(gone_file) {
            self.activate(None);
        }
        // Lo borrado deja de ofrecerse en Recientes. Las páginas abiertas, también por su propia
        // ruta: puede estar escrita de otra forma que la del panel.
        let gone_abs = rel.split('/').fold(root.clone(), |p, seg| p.join(seg));
        let gone_paths: Vec<PathBuf> =
            self.all_pages().filter(|p| gone_pages.contains(&p.id)).filter_map(|p| p.path.clone()).collect();
        let saved = self.update_recent(|list| gone_paths.iter().fold(recent::forget_under(list, &gone_abs), |l, p| recent::forget(&l, p)));
        if let Err(e) = saved {
            eprintln!("no se pudo guardar la lista de recientes: {e}");
        }
        // Las páginas borradas quedan sin ruta: siguen abiertas, con sus cambios.
        let shown_gone = gone_pages.contains(&self.page.id);
        for id in gone_pages {
            self.unbind_page(id);
        }
        if shown_gone {
            self.sync_shared();
            self.reload_canvas();
        }
        self.refresh_files();
        self.status = t!("status.sent_to_trash", path = rel);
    }

    /// Renombra un archivo o carpeta del sitio. Pide confirmación si cambia la extensión, si
    /// reemplaza algo y —decidiendo el usuario— si otros archivos enlazan al elemento. Lo que
    /// está abierto sigue abierto con su ruta nueva; los enlaces de los archivos abiertos se
    /// actualizan en memoria (no en disco) para no pisar su trabajo.
    fn rename_path(&mut self, rel: &str, new_name: &str) {
        let Some(root) = self.site_root() else {
            self.status = t("status.rename_no_folder");
            return;
        };
        let plan = match fileops::plan_rename(&root, rel, new_name) {
            Ok(p) => p,
            Err(e) => {
                self.status = format!("⚠ {e}");
                return;
            }
        };
        if plan.unchanged {
            self.status = t("status.rename_unchanged");
            return;
        }
        let ext_of = |n: &str| n.rsplit_once('.').map_or(t("dialog.extension_none"), |(_, e)| format!(".{e}"));
        let current = plan.from_rel.rsplit('/').next().unwrap_or(&plan.from_rel);
        if plan.ext_changed
            && !confirm(
                &t("dialog.extension_title"),
                t!("dialog.extension_text", name = plan.from_rel, from = ext_of(current), to = ext_of(new_name)),
            )
        {
            return;
        }
        // Antes de mover nada: dónde está cada página abierta (la del lienzo y las inactivas),
        // relativa al sitio, y qué le pasa (después ya no se puede canonicalizar su ruta).
        let replaced_dir = plan.exists.then_some(plan.exists_is_dir);
        let fates: Vec<(PageId, String, PageFate)> = self
            .page_rels(&root)
            .into_iter()
            .map(|(id, r)| {
                let fate = fate_on_rename(&r, &plan.from_rel, &plan.to_rel, plan.is_dir, replaced_dir);
                (id, r, fate)
            })
            .collect();
        if plan.exists {
            // Las pestañas abiertas dentro de lo reemplazado se cierran, y las páginas se quedan
            // sin archivo: que el usuario lo sepa.
            let dirty_tabs = self.dirty_buffers_in(&root, &plan.to_rel, plan.exists_is_dir);
            let pages = fates.iter().filter(|(_, _, f)| *f == PageFate::Gone).count();
            if !confirm(&t("dialog.replace_title"), replace_text(&plan, dirty_tabs, pages)) {
                return;
            }
        }
        let im = fileops::impact(&root, &plan.from_rel, plan.is_dir, false);
        let mut update_links = false;
        if im.referrers.is_empty() && im.not_checked > 0 {
            // Nada que actualizar, pero no todo se pudo revisar: no se renombra sin avisar.
            if !confirm(&t("dialog.rename_title"), unchecked_text(&plan, im.not_checked)) {
                return;
            }
        }
        if !im.referrers.is_empty() {
            let answer = MessageDialog::new()
                .set_level(MessageLevel::Warning)
                .set_title(t("dialog.rename_title"))
                .set_description(rename_summary(&plan, &im))
                .set_buttons(MessageButtons::YesNoCancel)
                .show();
            match answer {
                MessageDialogResult::Yes => update_links = true,
                MessageDialogResult::No => {}
                _ => return,
            }
        }
        let (from_key, to_key) = (site::file_key(&root.join(&plan.from_rel)), site::file_key(&root.join(&plan.to_rel)));
        let root_key = site::file_key(&root);
        // Los búferes de este sitio: los de otros pueden tener la misma ruta relativa.
        let buffers: Vec<(PathBuf, String)> =
            self.text_files.iter().filter_map(|c| Some((c.key.clone(), buffer_rel(&root, c)?))).collect();
        if let Err(e) = fileops::apply_rename(&plan, plan.exists, &fileops::SystemTrash) {
            self.status = format!("⚠ {e}");
            return;
        }
        let (from, to, is_dir) = (plan.from_rel.as_str(), plan.to_rel.as_str(), plan.is_dir);

        // Lo que estaba abierto y fue reemplazado (ya está en la Papelera) se cierra; las
        // páginas quedan sin ruta, con sus cambios.
        let replaced_file = |k: &Path| plan.exists && key_within(k, &to_key, plan.exists_is_dir);
        let active_replaced = self.active_file.as_deref().is_some_and(replaced_file);
        self.text_files.retain(|c| !replaced_file(&c.key));
        let keep = |s: &Step| !matches!(s, Step::Text(e) if replaced_file(&e.file));
        for page in self.all_pages_mut() {
            page.undo_log.retain(keep);
            page.redo_log.retain(keep);
        }
        if active_replaced {
            self.activate(None);
        }
        // Cada página abierta: sin archivo si se reemplazó; con su ruta nueva si se renombró ella
        // o su carpeta. `live`: las que siguen con archivo en el sitio (id, ruta antes y ahora).
        let in_site = |rel: &str| rel.split('/').fold(root.clone(), |p, seg| p.join(seg));
        let mut live: Vec<(PageId, String, String)> = Vec::new();
        let mut page_moves: Vec<(PathBuf, PathBuf)> = Vec::new();
        for (id, old, fate) in fates {
            match fate {
                PageFate::Gone => self.unbind_page(id),
                PageFate::Moves(new) => {
                    let before = self.all_pages().find(|p| p.id == id).and_then(|p| p.path.clone());
                    self.move_page(id, in_site(&new));
                    let after = self.all_pages().find(|p| p.id == id).and_then(|p| p.path.clone());
                    if let (Some(a), Some(b)) = (before, after)
                        && a != b
                    {
                        page_moves.push((a, b));
                    }
                    live.push((id, old, new));
                }
                PageFate::Stays => live.push((id, old.clone(), old)),
            }
        }
        // Los recientes siguen a lo renombrado (un archivo, o lo que hay en la carpeta): si no, al
        // arrancar no se reabriría. Las páginas abiertas, también por su propia ruta: puede estar
        // escrita de otra forma que la del panel.
        let (old_abs, new_abs) = (in_site(from), in_site(to));
        let saved = self.update_recent(|list| page_moves.iter().fold(recent::moved(list, &old_abs, &new_abs), |l, (a, b)| recent::moved(&l, a, b)));
        if let Err(e) = saved {
            eprintln!("no se pudo guardar la lista de recientes: {e}");
        }
        // Rutas nuevas de las pestañas abiertas (y la activa).
        let moves = move_buffers(&mut self.text_files, &root, &buffers, (from, to), is_dir);
        if let Some(m) = moves.iter().find(|m| self.active_file.as_ref() == Some(&m.was)) {
            self.active_file = Some(m.key.clone());
        }
        // Deshacer / rehacer deben apuntar a la hoja con su nombre nuevo.
        for page in self.all_pages_mut() {
            remap_steps(&mut page.undo_log, (from, to), (&from_key, &to_key), &root_key, is_dir);
            remap_steps(&mut page.redo_log, (from, to), (&from_key, &to_key), &root_key, is_dir);
        }

        let mut report = fileops::RelinkReport::default();
        let mut in_memory = 0;
        if update_links {
            // Lo abierto (los búferes y todas las páginas) se actualiza en memoria; el resto, en
            // disco. Si una página abierta se reescribiera en disco, al guardarla pisaría el cambio.
            let skip = relink_skip(
                moves.iter().map(|m| m.now.clone()).collect(),
                live.iter().map(|(_, _, now)| now.clone()).collect(),
            );
            // Cada archivo que se reescribe en disco guarda antes su original, como al guardar.
            let store = backup_store();
            let folders = fileops::site_folders(Some(&root));
            report = fileops::relink_site(&root, &plan, &skip, &mut |p| {
                backups::keep_original(store.as_deref(), p).map_err(relink_copy_failed)
            });
            for c in &mut self.text_files {
                let Some(m) = moves.iter().find(|m| m.key == c.key) else { continue };
                // Cada pestaña según su tipo: las que no son hoja ni página no se tocan.
                if let Some((text, n)) = retarget_tab(&c.text, &m.old, &m.now, from, to, is_dir, &folders) {
                    c.text = text;
                    in_memory += n;
                }
            }
            for (id, old, now) in &live {
                if *id == self.page.id {
                    let html = self.page.doc.to_saved_html().html;
                    let (new_html, n) = relink::retarget(&html, relink::Kind::Html, old, now, from, to, is_dir, &folders);
                    // Reajustar enlaces no es editar lo que fija la plantilla: la plantilla y las
                    // demás páginas reciben el mismo cambio.
                    if n > 0 && self.run_unlocked(Box::new(ReplaceDocument::new(&new_html, self.page.doc.dialect()).named(StepName::new("step.relink")))).is_some() {
                        in_memory += n;
                    }
                } else if let Some(i) = self.pages.iter().position(|p| p.id == *id) {
                    // Una inactiva: como un paso de su propio deshacer.
                    in_memory += retarget_page(&mut self.pages[i], old, now, from, to, is_dir, &folders);
                }
            }
        }

        self.sync_overrides();
        self.sync_shared();
        self.refresh_canvas_css();
        self.reload_canvas();
        self.page.code_dirty = true;
        self.page.code_force = true;
        self.refresh_files();
        self.status = t!("status.renamed", from = from, to = to);
        if update_links {
            let done = report.updated.len() + usize::from(in_memory > 0);
            if done > 0 {
                self.status.push_str(&t!("status.renamed_links_updated", files = tn("units.file", done)));
            }
            self.status.push_str(&beside_note(&report.kept));
            if !report.failed.is_empty() {
                let names: Vec<_> = report.failed.iter().map(|(r, e)| format!("{r}: {e}")).collect();
                self.status.push_str(&t!("status.renamed_links_failed", list = names.join("; ")));
            }
        }
    }

    /// Inserta el elemento donde corresponda; `true` si se insertó (si no, el aviso dice por qué).
    fn insert_with(&mut self, tag: String, attrs: Vec<(String, String)>) -> bool {
        // Dónde cae lo decide el núcleo según lo seleccionado (una celda en una fila, un
        // <title> en el <head>…); si no hay sitio válido, dice qué hay que seleccionar.
        let (parent, index) = match self.page.doc.insertion_point(&tag, self.page.selection) {
            Ok(spot) => spot,
            Err(why) => {
                self.status = format!("⚠ {why}");
                return false;
            }
        };
        if self.page.doc.is_server() {
            return self.insert_by_text(&tag, &attrs, parent, index);
        }

        let Some(patches) = self.run(Box::new(InsertElement::with_attrs(parent, index, tag, attrs))) else {
            return false;
        };
        if let Some(Patch::Insert { parent, index, .. }) = patches.first()
            && let Some(id) = self.page.doc.child_at(*parent, *index)
        {
            self.page.selection = Some(id);
            self.highlight();
        }
        true
    }

    /// `insert_with` en una página de servidor: el HTML del elemento nuevo se escribe en el
    /// hueco `index` de `parent`, sin tocar el resto del texto, y queda seleccionado.
    fn insert_by_text(&mut self, tag: &str, attrs: &[(String, String)], parent: NodeId, index: usize) -> bool {
        if self.server_refuses(None) {
            return false;
        }
        let Some(fragment) = Document::fragment_for(tag, attrs) else {
            self.status = format!("⚠ {}", t!("command.cannot_insert_tag", tag = tag));
            return false;
        };
        let elements = temiktli_core::fragment_elements(&fragment, self.page.doc.dialect());
        let saved = self.page.doc.to_saved_html().html;
        let (inserted, key) = match self.page.doc.with_inserted(&saved, parent, index, &fragment, elements) {
            Ok(done) => done,
            Err(e) => {
                self.status = format!("⚠ {e}");
                return false;
            }
        };
        let step = ReplaceDocument::new(&inserted, self.page.doc.dialect()).named(StepName::new("step.insert_element").arg("tag", tag));
        let Some(patches) = self.run(Box::new(step)) else { return false };
        self.restore_selection(&patches, Some(key));
        self.page.code_force = true;
        true
    }

    // ---------- Archivos ----------

    fn sync_shared(&self) {
        let mut s = self.shared.lock().expect("estado compartido");
        s.canvas_html = self.page.doc.to_canvas_html();
        (s.site_root, s.canvas_dir) = self.doc_layout();
    }

    /// Lo que el lienzo tendría fuera del `<body>` con el documento de ahora. La carpeta cuenta: de
    /// ella salen las rutas relativas.
    fn frame(&self) -> Option<String> {
        Some(format!("{}\0{}", self.doc_layout().1, self.page.doc.canvas_frame()?))
    }

    /// El documento de la página del lienzo es otro: se le cambia el cuerpo si lo de fuera es igual, que
    /// no deja un hueco en que se pierdan teclas; si no, se recarga.
    fn update_canvas(&mut self) {
        self.sync_shared();
        // En qué bloques se sigue escribiendo y qué número tiene ahora cada elemento suyo.
        let keep = self.keep_writing.take().map(|edit| {
            serde_json::json!({ "marks": edit.marks, "ids": self.page.doc.rich_ids(&edit) })
        });
        // Un `shadowrootmode` solo lo monta una carga de verdad.
        let body = self.page.doc.canvas_body().filter(|(_, inner)| !inner.contains("shadowrootmode"));
        let frame = self.frame();
        let (Some((open, inner)), true) = (body, self.canvas_ready && frame.is_some() && frame == self.canvas_frame) else {
            return self.reload_canvas();
        };
        self.load_version += 1;
        self.page.canvas_load = self.load_version;
        let json = |s: &str| serde_json::to_string(s).expect("json");
        eval(&self.canvas, &format!("window.__tk.swap({},{},{},{},{})", self.load_version, json(&open), json(&inner), json(CANVAS_FILE), serde_json::json!(keep)));
        self.highlight();
        self.canvas_renewed();
    }

    /// El lienzo tiene un documento sin marcas: se le vuelven a poner (`push_locks`, al final de
    /// `handle`, los bloqueos).
    fn canvas_renewed(&mut self) {
        self.page.locks = None;
        self.spell_loaded();
        // Una revisión pedida justo antes se midió en el documento anterior.
        if self.page.contrast.is_none() && self.review_counts().is_some() {
            eval(&self.canvas, MEASURE_CONTRAST);
        }
    }

    fn reload_canvas(&mut self) {
        self.load_canvas("");
    }

    /// Carga otro documento: el lienzo empieza arriba en vez de reponer el scroll anterior.
    fn reload_canvas_fresh(&mut self) {
        self.load_canvas("&fresh=1");
    }

    fn load_canvas(&mut self, extra: &str) {
        self.load_version += 1;
        self.page.canvas_load = self.load_version;
        self.canvas_ready = false;
        self.canvas_frame = self.frame();
        let dir = self.doc_layout().1;
        if let Err(e) = self.canvas.load_url(&format!("{}{extra}", canvas_url(&dir, self.load_version))) {
            eprintln!("load_url falló: {e}");
        }
    }

    /// Archivo → Abrir: la página elegida se abre en su pestaña. No hace falta preguntar por lo
    /// pendiente: lo abierto sigue abierto.
    fn open_dialog(&mut self) {
        let mut dialog = FileDialog::new().add_filter("HTML", &PAGE_FILTER);
        if let Some(dir) = self.page.path.as_deref().and_then(Path::parent) {
            dialog = dialog.set_directory(dir);
        }
        let Some(path) = dialog.pick_file() else { return };
        match self.open_page(&path) {
            Ok(()) => self.status = t!("status.opened", path = path.display()),
            Err(e) => self.status = format!("⚠ {e}"),
        }
    }

    /// Archivo → Revertir al disco: descarta los cambios del documento y vuelve a leerlo. Solo el
    /// documento: las hojas de estilo abiertas y la raíz del sitio se quedan como están. No se
    /// puede deshacer (el historial del documento queda vacío), así que con cambios sin guardar
    /// se pregunta antes. Si el archivo no se puede leer, el documento no se toca.
    fn revert(&mut self) {
        let Some(path) = self.page.path.clone() else {
            self.status = t("status.revert_no_file");
            return;
        };
        if self.page.dirty && !confirm(&t("dialog.revert_title"), t!("dialog.revert_text", name = self.file_name())) {
            return;
        }
        let (text, encoding, mark) = match read_page(&path) {
            Ok(read) => read,
            Err(e) => {
                self.status = format!("⚠ {e}");
                return;
            }
        };
        let doc = match page_doc(&text, Dialect::of_path(&path.to_string_lossy())) {
            Ok(doc) => doc,
            Err(e) => {
                self.status = format!("⚠ {e}");
                return;
            }
        };
        self.page.encoding = encoding;
        self.page.disk.settle(Some(mark));
        install_doc(&mut self.page, doc, &text);
        self.sync_shared();
        self.reload_canvas_fresh();
        self.status = t!("status.reverted", path = path.display());
    }

    /// La codificación del archivo de la pestaña activa.
    fn active_encoding(&self) -> FileEncoding {
        self.active_file.as_deref().and_then(|key| self.find_buf(key)).map_or(self.page.encoding, |i| self.text_files[i].encoding)
    }

    /// Archivo → Convertir a UTF-8: la pestaña activa (`convert_page`, `convert_buf`). No escribe
    /// nada hasta que se guarde.
    fn convert_to_utf8(&mut self) {
        if self.active_encoding().label().is_none() {
            return;
        }
        if let Some(i) = self.active_file.as_deref().and_then(|key| self.find_buf(key)) {
            convert_buf(&mut self.text_files[i]);
            let key = self.text_files[i].key.clone();
            self.forget_text_steps(&key);
            self.tab_text_changed(i);
            self.page.code_dirty = true;
            self.page.code_force = true;
        } else {
            // Con un cambio que no se puede trasladar al texto, se convertiría el de antes.
            let saved = self.page.doc.to_saved_html();
            if self.server_save_refused(&saved) {
                return;
            }
            let mode = convert_page(&mut self.page);
            self.sync_shared();
            self.reload_canvas_fresh();
            self.status = convert_status(&mode);
            return;
        }
        self.status = t("status.converted");
    }

    /// Quita del deshacer y el rehacer de todas las páginas los pasos del archivo de texto `key`.
    fn forget_text_steps(&mut self, key: &Path) {
        let keep = |s: &Step| !matches!(s, Step::Text(e) if e.file == key);
        for p in self.all_pages_mut() {
            p.undo_log.retain(keep);
            p.redo_log.retain(keep);
        }
    }

    /// Rehace el documento de `self.page` desde `text` con el `dialect` dado, ya como lo tiene el
    /// disco: sin cambios, sin historial ni selección (lo hace «Guardar como» con otra extensión,
    /// que cambia cómo se lee el archivo). Las pestañas y sus pasos de deshacer siguen valiendo.
    fn reparse_page(&mut self, text: &str, dialect: Dialect) {
        reparse(&mut self.page, text, dialect);
    }

    /// Archivo → Nuevo: la maqueta `layout` en una página nueva sin ruta (ver `starters`).
    fn new_document(&mut self, layout: &str) {
        let Some((_, name)) = starters::STARTERS.iter().find(|(kind, _)| *kind == layout) else {
            self.status = t!("status.unknown_layout", layout = layout);
            return;
        };
        self.new_page(starters::starter_html(layout).unwrap_or_else(blank_html));
        self.status = t!("status.new_document", name = t(name));
    }

    // ---------- Archivos recientes ----------

    /// Aplica `change` a la lista de recientes y la guarda si cambió. La lista se lee de
    /// `config.json` en ese momento (otra ventana del programa puede haberla cambiado) y se
    /// escribe con el resto de la configuración intacto. Sin carpeta de datos, la lista vive
    /// solo en esta sesión.
    fn update_recent(&mut self, change: impl FnOnce(&[Recent]) -> Vec<Recent>) -> Result<(), String> {
        let Some(path) = self.config_path.clone() else {
            self.recent = change(&self.recent);
            return Ok(());
        };
        let mut cfg = config::load(&path);
        self.recent = change(&cfg.recent);
        if self.recent == cfg.recent {
            return Ok(());
        }
        cfg.recent = self.recent.clone();
        config::save(&path, &cfg)
    }

    /// Apunta el documento abierto, con su raíz de sitio, como el más reciente. No es una orden
    /// del usuario: si no se puede guardar, no se avisa en la barra de estado.
    fn remember_current(&mut self) {
        let Some(path) = self.page.path.clone() else { return };
        let entry = Recent::of(&path, self.page.root.as_deref());
        if let Err(e) = self.update_recent(|list| recent::remember(list, entry)) {
            eprintln!("no se pudo guardar la lista de recientes: {e}");
        }
    }

    /// Archivo → Recientes: abre el número `index` de la lista con la raíz de sitio que tenía
    /// (si el archivo sigue dentro de ella).
    fn open_recent(&mut self, index: usize) {
        let Some(entry) = self.recent.get(index).cloned() else { return };
        if !entry.path.is_file() {
            // Borrado o movido desde entonces: no se vuelve a ofrecer.
            if let Err(e) = self.update_recent(|list| recent::forget(list, &entry.path)) {
                eprintln!("no se pudo guardar la lista de recientes: {e}");
            }
            self.status = t!("status.recent_missing", path = entry.path.display());
            return;
        }
        // Con la raíz que tenía, si el archivo sigue dentro de ella.
        match self.open_page_in(&entry.path, entry.root.clone()) {
            Ok(()) => self.status = t!("status.opened", path = entry.path.display()),
            Err(e) => self.status = format!("⚠ {e}"),
        }
    }

    // ---------- Sesión ----------

    /// Archivo → Recientes → Vaciar lista.
    fn clear_recent(&mut self) {
        match self.update_recent(|_| Vec::new()) {
            Ok(()) => self.status = t("status.recent_cleared"),
            Err(e) => self.status = t!("status.recent_save_failed", error = e),
        }
    }

    /// Archivo → Cerrar: cierra la página del lienzo (si no tiene cambios sin guardar).
    fn close_document(&mut self) {
        if !self.page.filler {
            self.close_tab(&tabs::TabId::Page(self.page.id));
        }
    }

    /// Archivo → Vista previa en el navegador (F12): guarda exactamente como Ctrl+S y, solo si se
    /// guardó, abre el documento con el programa del sistema para `.html`. El aviso del guardado
    /// se queda y se le añade el de la vista previa. Una plantilla no se abre (el sistema no sabe).
    fn preview_in_browser(&mut self) {
        if self.server_refuses(Some(ServerCheck::Unavailable)) {
            return;
        }
        if self.is_template() {
            self.status = t("status.preview_template");
            return;
        }
        if self.page.path.as_deref().is_some_and(is_library_item) {
            self.status = t("status.preview_library");
            return;
        }
        // El navegador lee del disco la página y lo que enlaza: se guardan ella y los archivos
        // abiertos con cambios (sus hojas y scripts).
        if !self.save_tab(&tabs::TabId::Page(self.page.id), false) || !self.save_tabs() {
            return;
        }
        if let Some(path) = self.page.path.clone() {
            let note = preview_note(backups::open_in_system(&recent::plain(&path)));
            self.status.push_str(&note);
        }
    }

}

#[cfg(test)]
pub(crate) mod tests {
    /// La única carpeta del sitio de estas pruebas.
    fn in_t(dir: &str) -> bool {
        dir == "t"
    }

    /// La barra y los menús no reciben lo que solo pinta el panel: en una página grande el árbol
    /// son megas de JSON.
    #[test]
    fn only_the_panel_gets_the_outline_the_files_and_the_classes() {
        let state = super::PanelState {
            outline: Some(OutlineEdit { from: 0, tail: 0, shift: 0, items: Vec::new() }),
            files: Some(Vec::new()),
            classes: Some(vec!["hero".into()]),
            status: "listo".into(),
            ..Default::default()
        };
        let (panel, bars) = super::state_jsons(state.clone());
        let read = |json: &str| serde_json::from_str::<super::PanelState>(json).expect("json");
        assert_eq!(read(&panel), state);
        assert_eq!(read(&bars), super::PanelState { outline: None, files: None, classes: None, ..state });
    }

    #[test]
    fn the_devtools_port_must_be_a_plain_unprivileged_number() {
        assert_eq!(super::devtools_port(Some(" 9222 ")), Some(9222));
        for bad in [None, Some(""), Some("80"), Some("9222; --otro"), Some("70000"), Some("-1")] {
            assert_eq!(super::devtools_port(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_template_in_templates_belongs_to_the_site_above() {
        use std::path::{Path, PathBuf};
        let site = PathBuf::from("web");
        let tpl = site.join("Templates").join("base.dwt");
        assert_eq!(super::site_layout(Some(&tpl), None), (Some(site.clone()), "Templates/".to_string()));
        // Mayúsculas distintas (Windows) también.
        let tpl = site.join("templates").join("base.DWT");
        assert_eq!(super::site_layout(Some(&tpl), None), (Some(site.clone()), "templates/".to_string()));
        // Una página en Templates/, o una plantilla en otra carpeta, son de su propia carpeta.
        let page = site.join("Templates").join("p.html");
        assert_eq!(super::site_layout(Some(&page), None), (Some(site.join("Templates")), String::new()));
        let loose = site.join("base.dwt");
        assert_eq!(super::site_layout(Some(&loose), None), (Some(site), String::new()));
        assert_eq!(super::site_layout(None::<&Path>, None), (None, String::new()));
    }

    #[test]
    fn a_template_page_only_accepts_changes_inside_its_regions() {
        let page = "<!-- InstanceBegin template=\"/Templates/b.dwt\" --><nav>Menú</nav>\
            <!-- InstanceBeginEditable name=\"body\" --><p>Hola</p><!-- InstanceEndEditable --><!-- InstanceEnd -->";
        assert_eq!(super::guard_locked(page, &page.replace("Hola", "Adiós")), Ok(()));
        assert_eq!(super::guard_locked(page, &page.replace("Menú", "Otro")), Err(t("status.template_locked")));
        assert_eq!(super::guard_locked("<p>a</p>", "<nav>b</nav>"), Ok(()));
    }

    /// Una página de contenido: lo que se ve va dentro de sus regiones.
    const CONTENT_PAGE: &str = "<%@ Page Title=\"C\" MasterPageFile=\"~/Site.Master\" %>\n\
        <asp:Content ID=\"Cuerpo\" ContentPlaceHolderID=\"Main\" runat=\"server\">\n    <h2>Noticias</h2>\n</asp:Content>\n";
    /// Una página de servidor completa, con código en textos y en un atributo.
    const FULL_PAGE: &str = "<%@ Page Language=\"C#\" %>\n<!DOCTYPE html>\n<html>\n<head runat=\"server\">\n\
        <title><%: T %></title>\n<script>var u = \"<%= Url %>\";</script>\n<script>var u = 1;</script>\n</head>\n<body>\n\
        <h1>Hola</h1>\n<p>Hoy: <%= DateTime.Now %></p>\n<a href=\"<%= U %>\" title=\"t\" class=\"c\">enlace</a>\n</body>\n</html>\n";
    /// Un control: ni `<head>` ni `<body>` escritos.
    const CONTROL: &str = "<%@ Control Language=\"C#\" %>\n<div>\n<a href=\"<%= U %>\">x</a>\n</div>\n";

    fn preserved(html: String) -> SavedHtml {
        SavedHtml { html, mode: SaveMode::Preserved }
    }

    /// Los elementos `tag` de `doc`, en orden (los ids se dan en orden de documento al analizar).
    fn tagged(doc: &Document, tag: &str) -> Vec<NodeId> {
        (1..500).filter(|&id| doc.tag(id).as_deref() == Some(tag)).collect()
    }

    #[test]
    fn server_refusal_reasons() {
        let before = CONTENT_PAGE;
        let inside = before.replace("</h2>\n", "</h2>\n    <p>n</p>\n");
        assert_eq!(server_refusal(before, &preserved(inside.clone()), true), None);
        let outside = format!("{before}<p>n</p>\n");
        assert_eq!(server_refusal(before, &preserved(outside), true), Some(t("status.server_outside_region")));
        let normalized = SavedHtml { html: before.to_string(), mode: SaveMode::Normalized("x".into()) };
        assert_eq!(server_refusal(before, &normalized, true), Some(t("status.server_edit_refused")));
        assert_eq!(server_refusal(before, &preserved(inside), false), Some(t("status.server_edit_refused")));
        // Lo que ya estaba fuera de las regiones no cuenta: solo que cambie.
        let with_outside = format!("{before}<p>fuera</p>\n");
        let changed = with_outside.replace("Noticias", "Avisos");
        assert_eq!(server_refusal(&with_outside, &preserved(changed), true), None);
        // Una página completa no tiene regiones: cualquier resultado que se guarde tal cual vale.
        assert_eq!(server_refusal(FULL_PAGE, &preserved(format!("{FULL_PAGE}<p>n</p>\n")), true), None);
        assert_eq!(server_refusal(FULL_PAGE, &preserved(FULL_PAGE.replace("Hola", "Adiós")), true), None);
    }

    /// Guardar nunca escribe el texto anterior de una página de servidor como si fuera lo editado.
    #[test]
    fn saving_a_server_page_refuses_its_previous_text() {
        let mut doc = Document::parse_in(FULL_PAGE, Dialect::Server);
        assert_eq!(server_save_refusal(&doc, &doc.to_saved_html()), None);
        // Se fuerza lo que no se puede trasladar: el mapa apunta a otro texto.
        doc.rebase_source("<%@ Page Language=\"C#\" %>\n<p>otro</p>\n");
        let saved = doc.to_saved_html();
        let SaveMode::Normalized(why) = &saved.mode else { panic!("se esperaba Normalized: {saved:?}") };
        let msg = server_save_refusal(&doc, &saved).expect("debe rechazarse");
        assert_eq!(msg, t!("status.server_save_refused", why = why));
        assert_eq!(status_kind(&msg), "error");
        // En HTML, lo normalizado se guarda como siempre (con su aviso).
        let html = Document::parse(FULL_PAGE);
        let normalized = SavedHtml { html: FULL_PAGE.to_string(), mode: SaveMode::Normalized("x".into()) };
        assert_eq!(server_save_refusal(&html, &normalized), None);
    }

    #[test]
    fn server_precheck_reasons() {
        let full = Document::parse_in(FULL_PAGE, Dialect::Server);
        let full_saved = full.to_saved_html().html;
        let control = Document::parse_in(CONTROL, Dialect::Server);
        let control_saved = control.to_saved_html().html;
        let check = |d: &Document, s: &str, c: ServerCheck| server_precheck(d, s, c);
        let refused = |key: &str| Some(t(key));

        assert_eq!(check(&full, &full_saved, ServerCheck::Unavailable), refused("status.server_not_available"));
        assert_eq!(check(&full, &full_saved, ServerCheck::NeedsHead), None);
        assert_eq!(check(&full, &full_saved, ServerCheck::NeedsBody), None);
        assert_eq!(check(&control, &control_saved, ServerCheck::NeedsHead), refused("status.server_no_head"));
        assert_eq!(check(&control, &control_saved, ServerCheck::NeedsBody), refused("status.server_no_head"));

        let scripts = tagged(&full, "script");
        let title = full.find_tag("title").unwrap();
        assert_eq!(check(&full, &full_saved, ServerCheck::Text(scripts[0])), refused("status.server_text_has_code"));
        assert_eq!(check(&full, &full_saved, ServerCheck::Text(title)), refused("status.server_text_has_code"));
        assert_eq!(check(&full, &full_saved, ServerCheck::Text(scripts[1])), None);

        let a = full.find_tag("a").unwrap();
        assert_eq!(
            check(&full, &full_saved, ServerCheck::Attr(a, "href", Some("x"))),
            Some(t!("status.server_attr_has_code", name = "href"))
        );
        assert_eq!(check(&full, &full_saved, ServerCheck::Attr(a, "title", Some("<%= x %>"))), refused("status.server_code_in_value"));
        assert_eq!(check(&full, &full_saved, ServerCheck::Attr(a, "class", Some("y"))), None);
        assert_eq!(check(&full, &full_saved, ServerCheck::Attr(a, "class", None)), None);

        // En un documento HTML no hay nada que comprobar.
        let html = Document::parse(FULL_PAGE);
        let html_saved = html.to_saved_html().html;
        let (h_scripts, h_title, h_a) = (tagged(&html, "script"), html.find_tag("title").unwrap(), html.find_tag("a").unwrap());
        for c in [
            ServerCheck::Unavailable,
            ServerCheck::NeedsHead,
            ServerCheck::NeedsBody,
            ServerCheck::Text(h_scripts[0]),
            ServerCheck::Text(h_title),
            ServerCheck::Attr(h_a, "href", Some("x")),
            ServerCheck::Attr(h_a, "title", Some("<%= x %>")),
        ] {
            assert_eq!(check(&html, &html_saved, c), None);
        }
        let plain_control = Document::parse(CONTROL);
        assert_eq!(check(&plain_control, &plain_control.to_saved_html().html, ServerCheck::NeedsHead), None);
    }

    #[test]
    fn a_fragment_with_blocks_or_controls_has_server_code() {
        assert!(fragment_has_server_code("<p>Hoy: <%= DateTime.Now %></p>"));
        assert!(fragment_has_server_code("<div><asp:Button ID=\"b\" runat=\"server\" /></div>"));
        assert!(fragment_has_server_code("<a href=\"<%= U %>\">x</a>"));
        assert!(!fragment_has_server_code("<p class=\"a\">Hola <b>mundo</b></p>"));
    }

    /// Insertar al final del cuerpo de una página de contenido cae fuera de sus regiones: el
    /// núcleo lo hace y `server_refusal` lo rechaza; dentro de una región vale.
    #[test]
    fn inserting_outside_the_regions_of_a_content_page_is_refused() {
        let doc = Document::parse_in(CONTENT_PAGE, Dialect::Server);
        assert!(doc.design_editable());
        let body = doc.find_tag("body").unwrap();
        let frag = Document::fragment_for("p", &[]).unwrap();
        let n = temiktli_core::fragment_elements(&frag, Dialect::Server);
        let (after, _) = doc.with_inserted(CONTENT_PAGE, body, usize::MAX, &frag, n).unwrap();
        let after = Document::parse_in(&after, Dialect::Server);
        assert_eq!(
            server_refusal(CONTENT_PAGE, &after.to_saved_html(), after.design_editable()),
            Some(t("status.server_outside_region"))
        );
        let h2 = doc.find_tag("h2").unwrap();
        let (parent, index) = doc.parent_and_index(h2).unwrap();
        let (after, _) = doc.with_inserted(CONTENT_PAGE, parent, index + 1, &frag, n).unwrap();
        let after = Document::parse_in(&after, Dialect::Server);
        assert_eq!(server_refusal(CONTENT_PAGE, &after.to_saved_html(), after.design_editable()), None);
    }

    #[test]
    fn undo_returns_the_exact_text() {
        let mut doc = Document::parse_in(FULL_PAGE, Dialect::Server);
        assert!(doc.design_editable());
        let mut history = History::default();
        let h1 = doc.find_tag("h1").unwrap();
        history.execute(&mut doc, Box::new(SetText::new(h1, "Adiós".into()))).unwrap();
        let p = doc.find_tag("p").unwrap();
        assert!(doc.has_server_code(p));
        let removed = doc.with_removed(&doc.to_saved_html().html, p).unwrap();
        history.execute(&mut doc, Box::new(ReplaceDocument::new(&removed, Dialect::Server))).unwrap();
        let a = doc.find_tag("a").unwrap();
        history.execute(&mut doc, Box::new(SetAttr::new(a, "class".into(), Some("d".into())))).unwrap();
        let last = doc.to_saved_html();
        assert_eq!(last.mode, SaveMode::Preserved);
        assert!(last.html.contains("<h1>Adiós</h1>") && !last.html.contains("DateTime") && last.html.contains("class=\"d\""));
        assert!(last.html.contains("href=\"<%= U %>\"") && last.html.contains("<title><%: T %></title>"));
        for _ in 0..3 {
            history.undo(&mut doc).unwrap();
        }
        assert_eq!(doc.to_saved_html().html, FULL_PAGE);
        for _ in 0..3 {
            history.redo(&mut doc).unwrap();
        }
        assert_eq!(doc.to_saved_html().html, last.html);
    }

    /// Sitio temporal con `blog/x.html`, `Templates/base.dwt` y otra carpeta fuera.
    pub(crate) fn layout_fixture(name: &str) -> (PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("temiktli-layout-{name}-{}", std::process::id()));
        let root = base.join("web");
        let other = base.join("otro");
        for d in [root.join("blog"), root.join("Templates"), other.clone()] {
            std::fs::create_dir_all(d).unwrap();
        }
        for f in [root.join("index.html"), root.join("blog/x.html"), root.join("Templates/base.dwt"), other.join("p.html")] {
            std::fs::write(f, "<p>x</p>").unwrap();
        }
        (root, other)
    }

    #[test]
    fn a_file_outside_the_current_root_gets_back_the_root_it_had_in_recents() {
        use crate::recent::Recent;
        let (root, other) = layout_fixture("pick-root");
        let blog = root.join("blog");
        let page = blog.join("x.html");
        let known = [Recent { path: page.clone(), root: Some(root.clone()) }];
        // Abierta por argumento o con el diálogo (sin raíz, o con la de otro sitio): la recordada.
        assert_eq!(super::pick_root(Some(&page), None, &known), Some(root.clone()));
        assert_eq!(super::pick_root(Some(&page), Some(&other), &known), Some(root.clone()));
        // Dentro de la raíz actual, esa manda.
        assert_eq!(super::pick_root(Some(&page), Some(&blog), &known), Some(blog.clone()));
        // Sin recuerdo, o si el archivo ya no está dentro de la raíz recordada: su carpeta.
        assert_eq!(super::pick_root(Some(&page), None, &[]), Some(blog.clone()));
        let stale = [Recent { path: page.clone(), root: Some(other) }];
        assert_eq!(super::pick_root(Some(&page), None, &stale), Some(blog));
        assert_eq!(super::pick_root(None, Some(&root), &known), None);
    }

    #[test]
    fn revert_keeps_the_document_when_the_file_is_gone() {
        // «Revertir» solo sustituye el documento si `read_page` da el texto. Sus dos fallos:
        let (root, _) = layout_fixture("revert");
        let gone = super::read_page(&root.join("borrado.html")).unwrap_err();
        assert!(gone.starts_with(&t!("status.read_failed", error = "")), "{gone}");
        std::fs::write(root.join("binario.html"), b"\x89PNG\0").unwrap();
        assert_eq!(super::read_page(&root.join("binario.html")), Err(t("status.file_unknown_encoding")));
    }

    #[test]
    fn read_page_strips_the_bom_and_says_there_was_one() {
        let (root, _) = layout_fixture("bom");
        std::fs::write(root.join("bom.html"), "\u{feff}<p>ñ</p>").unwrap();
        let read = |name: &str| super::read_page(&root.join(name)).map(|(text, encoding, _)| (text, encoding));
        assert_eq!(read("bom.html"), Ok(("<p>ñ</p>".to_string(), FileEncoding::UTF8_BOM)));
        assert_eq!(read("index.html"), Ok(("<p>x</p>".to_string(), FileEncoding::UTF8)));
    }

    /// La pestaña del archivo `path`, como la abre la aplicación.
    pub(crate) fn tab_from_disk(path: &Path) -> TextBuf {
        let (read, mark) = crate::disk::read(path).unwrap();
        let (raw, encoding) = read.unwrap();
        let mut buf = new_text_buf(&path.file_name().unwrap().to_string_lossy(), path.to_path_buf(), Some((&raw, encoding)), &raw, Eol::Lf);
        buf.disk.settle(Some(mark));
        buf
    }

    /// Lee `name` con `read_page`, cambia el `<h1>` a `Mañana` si `edit`, y lo escribe en el mismo
    /// archivo con su codificación. Devuelve los bytes que quedan en disco.
    pub(crate) fn round_trip(root: &Path, name: &str, original: impl AsRef<[u8]>, edit: bool) -> Vec<u8> {
        let path = root.join(name);
        std::fs::write(&path, original).unwrap();
        let (text, encoding, _) = super::read_page(&path).unwrap();
        let mut doc = Document::parse_in(&text, Dialect::of_path(&path.to_string_lossy()));
        if edit {
            let h1 = doc.find_tag("h1").expect("h1");
            History::default().execute(&mut doc, Box::new(SetText::new(h1, "Mañana".into()))).unwrap();
        }
        std::fs::write(&path, encoding.encode(&doc.to_saved_html().html).unwrap()).unwrap();
        std::fs::read(&path).unwrap()
    }

    #[test]
    fn a_library_item_opens_and_saves_untouched() {
        let dir = std::env::temp_dir().join(format!("tk-lbi-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for text in [
            "<meta charset=\"utf-8\">\r\n<footer>\r\n  <h1>Hoy</h1>\r\n</footer>\r\n",
            "<meta http-equiv=\"Content-Type\" content=\"text/html; charset=utf-8\"><h1>Hoy</h1> y <b>más</b>",
            "<h1>Hoy</h1>\n<p>Dos</p>",
        ] {
            assert_eq!(String::from_utf8(round_trip(&dir, "pie.lbi", text, false)).unwrap(), text);
            assert_eq!(String::from_utf8(round_trip(&dir, "pie.lbi", text, true)).unwrap(), text.replace("Hoy", "Mañana"));
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_library_item_belongs_to_the_site_above() {
        let lib = Path::new("web").join("Library").join("pie.lbi");
        assert_eq!(super::site_layout(Some(&lib), None), (Some(PathBuf::from("web")), "Library/".into()));
        // Solo en su carpeta, y solo ese tipo.
        for other in [Path::new("web").join("pie.lbi"), Path::new("web").join("Library").join("x.dwt")] {
            assert_eq!(super::site_layout(Some(&other), None), (other.parent().map(Path::to_path_buf), String::new()));
        }
        assert!(super::is_library_item(&lib) && !super::is_library_item(Path::new("a.html")));
        assert_eq!(super::mime_for(&lib), "text/html; charset=utf-8");
    }

    #[test]
    fn the_review_uses_the_current_text_only_with_unsaved_changes() {
        let html = "<!DOCTYPE html><html><body><h1>a</h1>\n</div></body></html>";
        let mut page = Page::new(1, Document::parse(html), None, None, FileEncoding::UTF8, Eol::Lf);
        let line = |page: &mut Page| review_page(page).issues.iter().find(|i| i.rule == "stray-end-tag").and_then(|i| i.line);
        assert_eq!(line(&mut page), Some(2));
        let h1 = page.doc.find_tag("h1").unwrap();
        page.history.execute(&mut page.doc, Box::new(SetText::new(h1, "uno\ndos".into()))).unwrap();
        page.doc_version += 1;
        page.dirty = true;
        assert_eq!(line(&mut page), Some(3), "cuenta el salto de línea que se escribió");
    }

    #[test]
    fn contrast_follows_the_reviewed_text_when_dirty() {
        let html = "<!DOCTYPE html><html><body><h1>a</h1>\n</div><p>b</p></body></html>";
        let mut page = Page::new(1, Document::parse(html), None, None, FileEncoding::UTF8, Eol::Lf);
        let h1 = page.doc.find_tag("h1").unwrap();
        page.history.execute(&mut page.doc, Box::new(SetText::new(h1, "x".repeat(500)))).unwrap();
        page.dirty = true;
        let review = review_page(&mut page);
        let mut issues = review.issues;
        let p = page.doc.find_tag("p").unwrap();
        let item = ContrastItem { id: p, ratio: 2.0, fg: "#777".into(), bg: "#888".into(), large: false };
        add_contrast(&mut issues, &review.positions, vec![item]);
        let rules: Vec<&str> = issues.iter().filter(|i| i.severity == Severity::Warning && i.pos.is_some()).map(|i| i.rule.as_str()).collect();
        assert_eq!(rules, ["stray-end-tag", "contrast"]);
    }

    #[test]
    fn review_with_the_code_index_reads_the_page_once() {
        let html = "<!DOCTYPE html><html><body><h1>a</h1>\n</div><p>b</p></body></html>";
        let mut page = Page::new(1, Document::parse(html), None, None, FileEncoding::UTF8, Eol::Lf);
        let h1 = page.doc.find_tag("h1").unwrap();
        page.history.execute(&mut page.doc, Box::new(SetText::new(h1, "uno".into()))).unwrap();
        page.doc_version += 1;
        page.dirty = true;
        page.code_dirty = false;
        let before = temiktli_core::source_reads();
        let first = review_page(&mut page);
        let again = review_page(&mut page);
        assert!(page_index(&mut page).is_some());
        assert_eq!(temiktli_core::source_reads() - before, 1);
        assert!(page.code_dirty, "la vista de código debe recibir el texto revisado");
        assert_eq!(first.issues.len(), again.issues.len());
        assert!(first.issues.iter().any(|i| i.rule == "stray-end-tag"));
    }

    #[test]
    fn contrast_issues_keep_the_order_of_the_file() {
        let html = "<!DOCTYPE html><html><body><p>a</p>\n</div><p>b</p></body></html>";
        let doc = Document::parse(html);
        let ids: Vec<NodeId> = ["<p>a", "<p>b"].iter().map(|p| doc.element_at(html, html.find(p).unwrap() + 1).unwrap()).collect();
        let item = |id| ContrastItem { id, ratio: 2.0, fg: "#777".into(), bg: "#888".into(), large: false };
        let review = doc.review(None);
        let mut issues = review.issues;
        add_contrast(&mut issues, &review.positions, vec![item(ids[1]), item(ids[0])]);
        let warnings: Vec<(&str, Option<usize>)> =
            issues.iter().filter(|i| i.severity == Severity::Warning && i.pos.is_some()).map(|i| (i.rule.as_str(), i.pos)).collect();
        let rules: Vec<&str> = warnings.iter().map(|w| w.0).collect();
        assert_eq!(rules, ["contrast", "stray-end-tag", "contrast"], "{warnings:?}");
    }

    #[test]
    fn a_review_without_an_element_goes_to_its_line() {
        assert!(POPUP_HTML_SRC.contains("GoToLine") && POPUP_HTML_SRC.contains("data.note"));
    }

    #[test]
    fn formatting_a_tab_uses_its_language() {
        let changed = |f: Formatted| match f {
            Formatted::Changed(t, _) => t,
            _ => panic!("sin cambios"),
        };
        assert_eq!(changed(format_tab("css/a.css", "a{b:c}", false)), "a {\n\tb: c;\n}\n");
        assert_eq!(changed(format_tab("css/a.scss", "a{ // x\n b:c}", true)), "a{b:c}");
        assert_eq!(changed(format_tab("datos.json", "[1, 2]", true)), "[1,2]");
        assert_eq!(changed(format_tab("otra.html", "<p>a</p>\n<p>b</p>", true)), "<p>a</p><p>b</p>");
        assert!(matches!(format_tab("a.css", "a {\n\tb: c;\n}\n", false), Formatted::Same));
        assert!(matches!(format_tab("js/app.js", "var a=1;", false), Formatted::Unsupported));
        assert!(matches!(format_tab("notas.txt", "x", true), Formatted::Unsupported));
        assert_eq!(format_step("a.less", false), "step.indent_css");
        assert_eq!(format_step("a.json", true), "step.minify_json");
        assert_eq!(format_step("a.html", false), "step.indent_html");
    }

    #[test]
    fn broken_json_changes_nothing_and_says_where() {
        let Formatted::Failed(e) = format_tab("a.json", "[1,\n]", false) else { panic!("se formateó") };
        assert_eq!(problem_text(&e), t!("format.trailing_comma", line = 2));
        let Formatted::Failed(e) = format_tab("a.css", "a{b:'c}", false) else { panic!("se formateó") };
        assert_eq!(problem_text(&e), t!("format.unclosed_string", line = 1));
        let deep = format!("{}1{}", "[".repeat(300), "]".repeat(300));
        let Formatted::Failed(e) = format_tab("a.json", &deep, true) else { panic!("se formateó") };
        assert_eq!(problem_text(&e), t!("format.too_deep", line = 1));
        assert!(!problem_text(&e).contains("format.too_deep"), "falta el texto: {}", problem_text(&e));
    }

    #[test]
    fn a_page_too_deep_is_not_opened() {
        let deep = format!("{}x{}", "<div>".repeat(3000), "</div>".repeat(3000));
        let Err(e) = page_doc(&deep, Dialect::Html) else { panic!("se abrió") };
        assert_eq!(e, t!("command.page_too_deep", max = temiktli_core::MAX_PAGE_DEPTH));
        assert!(page_doc("<p>a</p>", Dialect::Html).is_ok());
    }

    #[test]
    fn a_server_page_tab_is_not_formatted() {
        assert!(matches!(format_tab("a.aspx", "<p>a</p>\n<p>b</p>", true), Formatted::ServerPage));
        assert!(matches!(format_tab("x/b.Master", "<p>a</p>", false), Formatted::ServerPage));
        assert!(matches!(format_tab("a.html", "<p>a</p>\n<p>b</p>", true), Formatted::Changed(..)));
    }

    #[test]
    fn a_skipped_style_is_named_in_the_status() {
        assert_eq!(skipped_text(&[]), None);
        let one = SkippedStyle { line: 4, why: SkipWhy::ServerCode };
        let broken = SkippedStyle { line: 9, why: SkipWhy::Broken(FormatError { line: 10, problem: FormatProblem::UnclosedBrace }) };
        let text = skipped_text(std::slice::from_ref(&one)).unwrap();
        assert!(text.contains('4') && text.contains(&t("status.style_why_server")), "{text}");
        let text = skipped_text(&[broken, one]).unwrap();
        assert!(text.contains(&t!("format.unclosed_brace", line = 10)) && text.contains(&t!("status.style_skipped_more", n = 1)), "{text}");
    }

    #[test]
    fn the_review_menu_turns_formatting_off_for_other_tabs() {
        assert!(POPUP_HTML_SRC.contains("menu.review.format_unavailable"));
        assert!(POPUP_HTML_SRC.contains("FORMATTABLE"));
    }

    #[test]
    fn converting_a_page_marks_it_dirty_and_drops_its_history() {
        let (root, _) = layout_fixture("convertpage");
        let path = root.join("v.html");
        std::fs::write(&path, b"<meta charset=\"iso-8859-1\">\r\n<h1>A\xf1o</h1>\r\n").unwrap();
        let (text, encoding, _) = super::read_page(&path).unwrap();
        let mut page = Page::new(1, Document::parse(&text), Some(path), Some(root), encoding, Eol::CrLf);
        let h1 = page.doc.find_tag("h1").unwrap();
        page.history.execute(&mut page.doc, Box::new(SetText::new(h1, "Mañana".into()))).unwrap();
        let other = TextEdit { file: PathBuf::from("a.css"), before: String::new(), after: String::new(), name: StepName::new("step.edit_code") };
        page.undo_log = vec![Step::Doc, Step::Text(other)];
        convert_page(&mut page);
        let html = page.doc.to_saved_html().html;
        assert_eq!(html, "<meta charset=\"utf-8\">\r\n<h1>Mañana</h1>\r\n", "con lo editado sin guardar");
        assert_eq!(page.encoding, FileEncoding::UTF8);
        assert!(page.dirty);
        assert!(page.history.undo_names().is_empty() && matches!(page.undo_log[..], [Step::Text(_)]), "los de otros archivos siguen");
    }

    #[test]
    fn converting_with_a_full_reformat_says_so() {
        let encoding = crate::encoding::decode("a.html", b"\xe9").unwrap().1;
        let mut page = Page::new(1, Document::parse("<p>a</p>"), None, None, encoding, Eol::Lf);
        assert_eq!(convert_status(&convert_page(&mut page)), t("status.converted"));
        // Un `<tbody>` sin escribir: lo insertado no tiene dónde anclarse y la página se reescribe entera.
        let mut page = Page::new(2, Document::parse("<table><tr><td>a</td></tr></table>"), None, None, encoding, Eol::Lf);
        let tbody = page.doc.find_tag("tbody").unwrap();
        page.history.execute(&mut page.doc, Box::new(InsertElement::new(tbody, 0, "tr".into()))).unwrap();
        let msg = convert_status(&convert_page(&mut page));
        assert!(msg.starts_with(&t("status.converted")) && msg.contains('⚠'), "{msg}");
        assert_eq!(status_kind(&msg), "warning");
    }

    #[test]
    fn converting_a_tab_marks_it_dirty_even_if_its_text_does_not_change() {
        let (root, _) = layout_fixture("converttab");
        std::fs::write(root.join("a.css"), b"/* a\xf1o */\r\n").unwrap();
        std::fs::write(root.join("b.css"), b"@charset \"iso-8859-1\";\r\n/* a\xf1o */\r\n").unwrap();
        for (name, expected) in [("a.css", "\u{feff}/* año */\r\n"), ("b.css", "@charset \"utf-8\";\r\n/* año */\r\n")] {
            let mut tab = tab_from_disk(&root.join(name));
            assert!(!tab.dirty());
            convert_buf(&mut tab);
            assert!(tab.dirty(), "{name}");
            assert_eq!(tab_on_disk(&tab).unwrap(), expected.as_bytes());
        }
    }

    #[test]
    fn the_file_menu_offers_to_convert_only_what_is_not_utf8() {
        let menu = &POPUP_HTML_SRC[POPUP_HTML_SRC.find("id=\"m-file\"").expect("menú Archivo")..];
        let revert = menu.find("data-msg=\"Revert\"").expect("Revertir");
        let convert = menu.find("data-msg=\"ConvertToUtf8\"").expect("Convertir a UTF-8");
        assert!(revert < convert && !menu[revert + 1..convert].contains("data-msg"), "va tras Revertir");
        assert!(POPUP_HTML_SRC.contains("$('i-utf8').disabled = !state.encoding;"));
        assert!(TOOLBAR_HTML.contains("showEncoding(s.encoding)"));
    }

    #[test]
    fn a_tab_keeps_the_mixed_line_endings_of_what_it_did_not_touch() {
        let raw = "// a\r\nb\nc\rd\r\n";
        let mut tab = new_text_buf("U.cs", PathBuf::from("U.cs"), Some((raw, FileEncoding::UTF8_BOM)), raw, Eol::Lf);
        assert!(!tab.dirty());
        let tab_on_disk = |tab: &TextBuf| String::from_utf8(super::tab_on_disk(tab).unwrap()).unwrap();
        assert_eq!(tab_on_disk(&tab), format!("\u{feff}{raw}"), "sin tocar, idéntico");
        tab.text = tab.text.replace("b\n", "B\n");
        assert_eq!(tab_on_disk(&tab), "\u{feff}// a\r\nB\nc\rd\r\n");
        // Tras guardar, lo guardado es la nueva base: una segunda edición tampoco unifica.
        tab.raw = eol::tab_to_disk(&tab.raw, &tab.saved, &tab.text, tab.eol);
        tab.saved = tab.text.clone();
        tab.text.push_str("e\n");
        assert_eq!(tab_on_disk(&tab), "\u{feff}// a\r\nB\nc\rd\r\ne\r\n");
        // Una pestaña nueva, sin archivo, toma el fin de línea por defecto.
        let new = new_text_buf("n.js", PathBuf::from("n.js"), None, "a\nb\n", Eol::CrLf);
        assert_eq!(tab_on_disk(&new), "a\r\nb\r\n");
        // Un texto que entra desde fuera con `\r` se guarda sin duplicar saltos.
        let mut t = tab_with_disk("a\r\nb\r\n");
        t.text = lf("a\r\nX\rb\n");
        assert_eq!(tab_on_disk(&t), "a\r\nX\r\nb\r\n");
    }

    fn tab_with_disk(raw: &str) -> TextBuf {
        new_text_buf("p.js", PathBuf::from("p.js"), Some((raw, FileEncoding::UTF8)), raw, Eol::Lf)
    }

    #[test]
    fn a_tab_keeps_its_bom_on_disk() {
        let (root, _) = layout_fixture("tabbom");
        let write = |name: &str, raw: &str, edit: &str| {
            let abs = root.join(name);
            std::fs::write(&abs, raw).unwrap();
            let mut tab = tab_from_disk(&abs);
            tab.text = tab.text.replace("uno", edit);
            std::fs::write(&abs, tab_on_disk(&tab).unwrap()).unwrap();
            std::fs::read_to_string(&abs).unwrap()
        };
        assert_eq!(write("U.cs", "\u{feff}// uno\r\n", "dos"), "\u{feff}// dos\r\n");
        assert_eq!(write("V.vb", "' uno\r\n", "dos"), "' dos\r\n");
        assert_eq!(write("Default.aspx", "\u{feff}<p>uno</p>\n", "dos"), "\u{feff}<p>dos</p>\n");
        assert_eq!(write("a.js", "\u{feff}// uno\n", "dos"), "\u{feff}// dos\n");
        assert_eq!(write("a.css", "\u{feff}/* uno */\n", "dos"), "\u{feff}/* dos */\n");
        // Y no lo gana quien no lo tenía.
        assert_eq!(write("b.css", "/* uno */\n", "dos"), "/* dos */\n");
    }

    #[test]
    fn layout_keeps_the_root_for_a_page_inside_it() {
        let (root, _) = layout_fixture("inside");
        let at = |rel: &str| super::site_layout(Some(&root.join(rel)), Some(&root));
        assert_eq!(at("blog/x.html"), (Some(root.clone()), "blog/".to_string()));
        assert_eq!(at("index.html"), (Some(root.clone()), String::new()));
        assert_eq!(at("Templates/base.dwt"), (Some(root.clone()), "Templates/".to_string()));
    }

    #[test]
    fn layout_leaves_the_root_for_a_file_outside_it() {
        let (root, other) = layout_fixture("outside");
        assert_eq!(super::site_layout(Some(&other.join("p.html")), Some(&root)), (Some(other), String::new()));
        // Una carpeta de arriba tampoco es «dentro».
        let up = root.parent().unwrap().to_path_buf();
        let page = root.join("index.html");
        assert_eq!(super::site_layout(Some(&page), Some(&root.join("blog"))).0, Some(root.clone()));
        assert_eq!(super::site_layout(Some(&page), Some(&up)), (Some(up), "web/".to_string()));
    }

    #[test]
    fn abbreviation_replies_count_positions_like_javascript() {
        // «ñ» y «€» ocupan una unidad UTF-16 pero 2 y 3 bytes: las posiciones deben ser las de JS.
        let before = "<p>ñ €</p>\n  ul>li.año*2";
        let r = super::expansion_reply(before, "  ").unwrap();
        let js_len = before.encode_utf16().count();
        assert_eq!(r["start"], js_len - "ul>li.año*2".encode_utf16().count());
        let text = r["text"].as_str().unwrap();
        assert_eq!(text, "<ul>\n    <li class=\"año\"></li>\n    <li class=\"año\"></li>\n  </ul>");
        let caret = r["caret"].as_u64().unwrap() as usize;
        let upto: String = text.encode_utf16().take(caret).map(|u| char::from_u32(u as u32).unwrap()).collect();
        assert!(upto.ends_with("<li class=\"año\">"));
        assert_eq!(super::expansion_reply("hola", "  "), None);
    }

    #[test]
    fn abbreviation_replies_indent_with_the_unit_the_view_asks_for() {
        let r = super::expansion_reply("ul>li", "\t").unwrap();
        assert_eq!(r["text"], "<ul>\n\t<li></li>\n</ul>");
        let r = super::expansion_reply("ul>li", "    ").unwrap();
        assert_eq!(r["text"], "<ul>\n    <li></li>\n</ul>");
    }

    #[test]
    fn the_code_view_gets_its_prefs_before_it_paints() {
        let p = Prefs { code_font_size: 18, ..Prefs::default() };
        let js = code_prefs_init(&p);
        assert!(js.starts_with("window.__codePrefsInitial = {") && js.contains("\"code_font_size\":18"));
        assert!(CODE_HTML.contains("window.__codePrefsInitial"), "code.html no la lee");
    }

    use super::*;
    use std::fs;

    #[test]
    fn rel_within_gives_a_site_path_for_files_inside_only() {
        let base = std::env::temp_dir().join(format!("temiktli-relwithin-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("site");
        fs::create_dir_all(root.join("blog")).unwrap();
        fs::write(root.join("blog/p.html"), "").unwrap();
        fs::write(base.join("fuera.html"), "").unwrap();
        assert_eq!(rel_within(&root, &root.join("blog/p.html")).as_deref(), Some("blog/p.html"));
        // La raíz sin canonicalizar (como la guarda la aplicación) también vale.
        assert_eq!(rel_within(&root.join("blog").join(".."), &root.join("blog/p.html")).as_deref(), Some("blog/p.html"));
        assert_eq!(rel_within(&root, &base.join("fuera.html")), None);
        assert_eq!(rel_within(&root, &root.join("no-existe.html")), None);
    }

    #[test]
    fn open_files_follow_a_rename() {
        assert_eq!(rename_open_path("css/a.css", "css/a.css", "css/b.css", false).as_deref(), Some("css/b.css"));
        assert_eq!(rename_open_path("img/x/a.png", "img", "fotos", true).as_deref(), Some("fotos/x/a.png"));
        assert_eq!(rename_open_path("IMG/a.png", "img", "fotos", true).as_deref(), Some("fotos/a.png"));
        assert_eq!(rename_open_path("img2/a.png", "img", "fotos", true), None);
        assert_eq!(rename_open_path("css/a.css", "css/b.css", "css/c.css", false), None);
        // Un archivo no «contiene» a otros aunque comparta prefijo.
        assert_eq!(rename_open_path("css/a.css/x", "css/a.css", "css/b.css", false), None);
    }

    fn plan(from: &str, to: &str, is_dir: bool) -> fileops::RenamePlan {
        fileops::RenamePlan {
            from_rel: from.into(),
            to_rel: to.into(),
            from_abs: PathBuf::new(),
            to_abs: PathBuf::new(),
            is_dir,
            unchanged: false,
            ext_changed: false,
            exists: false,
            exists_is_dir: false,
        }
    }

    #[test]
    fn rename_summary_lists_affected_files_and_explains_the_buttons() {
        let im = fileops::Impact {
            referrers: vec![referrer("index.html", 2), referrer("blog/p.html", 1)],
            not_checked: 1,
            ..Default::default()
        };
        let text = rename_summary(&plan("css/main.css", "css/tema.css", false), &im);
        for part in ["“css/main.css”", "“css/tema.css”", "3 links", "2 files", "index.html (2)", "blog/p.html (1)",
            "Yes", "update", "No", "without touching", "Cancel", "1 file could not be checked"]
        {
            assert!(text.contains(part), "falta «{part}» en: {text}");
        }
        let text = rename_summary(&plan("img", "fotos", true), &im);
        assert!(text.contains("folder “img”"), "{text}");
    }

    #[test]
    fn replace_text_warns_about_unsaved_sheets() {
        let mut p = plan("css/a.css", "css/b.css", false);
        p.exists = true;
        let text = replace_text(&p, 0, 0);
        assert!(text.contains("The file “css/b.css”") && text.contains("Recycle Bin"), "{text}");
        assert!(!text.contains("unsaved"), "{text}");
        p.exists_is_dir = true;
        let text = replace_text(&p, 2, 0);
        assert!(text.contains("The folder “css/b.css”"), "{text}");
        // Las pestañas ya no son solo hojas de estilo: el aviso habla de archivos abiertos.
        assert!(text.contains("2 open files") && text.contains("unsaved") && text.contains("lost"), "{text}");
        assert!(replace_text(&p, 1, 0).contains("1 open file with"), "{}", replace_text(&p, 1, 0));
    }

    #[test]
    fn a_renamed_file_is_followed_by_sheets_and_pages_only() {
        // Se renombra img/a.png a img/b.png con varias pestañas abiertas que no se mueven.
        let go = |rel: &str, text: &str| retarget_tab(text, rel, rel, "img/a.png", "img/b.png", false, &in_t);
        assert_eq!(
            go("css/main.css", "a { background: url(../img/a.png) }"),
            Some(("a { background: url(../img/b.png) }".to_string(), 1))
        );
        // Una página abierta en pestaña se lee como página (antes se leía como hoja y no cambiaba).
        assert_eq!(go("otra.html", r#"<img src="img/a.png">"#), Some((r#"<img src="img/b.png">"#.to_string(), 1)));
        assert_eq!(go("Templates/base.dwt", r#"<img src="../img/a.png">"#), Some((r#"<img src="../img/b.png">"#.to_string(), 1)));
        // Los demás tipos no llevan enlaces que el editor entienda: no se tocan, aunque lo parezcan.
        assert_eq!(go("js/app.js", r#"const u = "url(../img/a.png)";"#), None);
        assert_eq!(go("img/logo.svg", r#"<image href="a.png"/><style>.a { fill: url(a.png) }</style>"#), None);
        assert_eq!(go("notas.txt", r#"<img src="img/a.png"> url(img/a.png)"#), None);
        assert_eq!(go("css/tema.scss", "a { background: url(../img/a.png) }"), None);
        // Una hoja que no enlaza el archivo se queda como está.
        assert_eq!(go("css/otra.css", "a { color: red; background: url(../img/c.png) }"), None);
    }

    #[test]
    fn unchecked_text_says_how_many_files_were_not_checked() {
        let p = plan("css/a.css", "css/b.css", false);
        let one = unchecked_text(&p, 1);
        assert!(one.contains("“css/a.css”") && one.contains("1 file could not be checked"), "{one}");
        assert!(unchecked_text(&p, 3).contains("3 files could not be checked"));
    }

    #[test]
    fn undo_steps_follow_a_renamed_sheet() {
        // Las claves de los pasos son rutas absolutas (`site::file_key`) bajo la raíz `/s`.
        let key = |rel: &str| Path::new("/s").join(rel);
        let css = |rel: &str| Step::Text(TextEdit { file: key(rel), before: "a".into(), after: "b".into(), name: StepName::new("step.set_decl") });
        let file_of = |s: &Step| match s {
            Step::Text(e) => e.file.clone(),
            Step::Doc => "doc".into(),
        };
        let mut steps = vec![css("css/main.css"), Step::Doc, css("img2/x.css"), css("css/sub/b.css"), css("cssx/c.css")];
        remap_steps(&mut steps, ("css", "estilos"), (&key("css"), &key("estilos")), Path::new("/s"), true);
        let files: Vec<_> = steps.iter().map(file_of).collect();
        assert_eq!(
            files,
            [key("estilos/main.css"), "doc".into(), key("img2/x.css"), key("estilos/sub/b.css"), key("cssx/c.css")]
        );
        let mut one = vec![css("a.css"), css("a.css.bak")];
        remap_steps(&mut one, ("a.css", "b.css"), (&key("a.css"), &key("b.css")), Path::new("/s"), false);
        assert_eq!(file_of(&one[0]), key("b.css"));
        assert_eq!(file_of(&one[1]), key("a.css.bak"));
    }

    #[test]
    fn undo_step_names_follow_a_renamed_sheet() {
        // El Historial nombra la hoja del paso («Cambiar color en css/a.css»): tras renombrarla,
        // el nombre dice la ruta nueva; los demás argumentos y las otras hojas no cambian.
        let named = |rel: &str| {
            let name = StepName::new("step.set_decl").arg("prop", "color").arg("file", rel);
            Step::Text(TextEdit { file: Path::new("/s").join(rel), before: "a".into(), after: "b".into(), name })
        };
        let args_of = |s: &Step| match s {
            Step::Text(e) => e.name.args.clone(),
            Step::Doc => Vec::new(),
        };
        let mut steps = vec![named("css/a.css"), named("otra/b.css")];
        remap_steps(&mut steps, ("css", "estilos"), (Path::new("/s/css"), Path::new("/s/estilos")), Path::new("/s"), true);
        let pair = |k: &str, v: &str| (k.to_string(), v.to_string());
        assert_eq!(args_of(&steps[0]), vec![pair("prop", "color"), pair("file", "estilos/a.css")]);
        assert_eq!(args_of(&steps[1]), vec![pair("prop", "color"), pair("file", "otra/b.css")]);
        // La hoja de otro sitio con la misma ruta no se ha renombrado: su paso la sigue nombrando.
        let mut foreign = named("css/a.css");
        if let Step::Text(e) = &mut foreign {
            e.file = PathBuf::from("/otro/css/a.css");
        }
        let mut steps = vec![foreign];
        remap_steps(&mut steps, ("css", "estilos"), (Path::new("/s/css"), Path::new("/s/estilos")), Path::new("/s"), true);
        assert_eq!(args_of(&steps[0]), vec![pair("prop", "color"), pair("file", "css/a.css")]);
    }

    #[test]
    fn history_names_travel_only_when_they_change() {
        let v = |xs: &[&str]| xs.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let mut sent = None;
        // La primera vez van; si no cambian, no (el panel conserva lo último).
        assert_eq!(names_to_send(&mut sent, v(&["A"]), v(&[])), (Some(v(&["A"])), Some(v(&[]))));
        assert_eq!(names_to_send(&mut sent, v(&["A"]), v(&[])), (None, None));
        // Deshacer pasa un nombre al rehacer: van los dos.
        assert_eq!(names_to_send(&mut sent, v(&[]), v(&["A"])), (Some(v(&[])), Some(v(&["A"]))));
        // Olvidar lo enviado (una vista recargada) los vuelve a mandar.
        sent = None;
        assert_eq!(names_to_send(&mut sent, v(&[]), v(&["A"])), (Some(v(&[])), Some(v(&["A"]))));
        // El panel guarda el último historial si llega `null`.
        assert!(PANEL_HTML_SRC.contains("if (s.undo_names == null) return;"));
    }

    #[test]
    fn a_reloaded_panel_asks_for_the_dom_tree_right_after_ready() {
        // `Ready` no vuelve a mandar el árbol (lo manda también el lienzo tras cada recarga): es
        // el `SetDomOpen` que sigue al `Ready` del panel el que lo pide.
        let ready = PANEL_HTML_SRC.rfind("send({ type: 'Ready' });").unwrap();
        let rest = &PANEL_HTML_SRC[ready..];
        assert!(rest.trim_start_matches("send({ type: 'Ready' });").trim_start().starts_with("sendDomOpen();"));
    }

    fn sheet_step(rel: &str, key: &str) -> Step {
        Step::Text(TextEdit { file: PathBuf::from(rel), before: "a".into(), after: "b".into(), name: StepName::new(key) })
    }

    #[test]
    fn history_names_interleave_document_and_sheet_steps() {
        let log = [Step::Doc, sheet_step("a.css", "step.set_decl"), Step::Doc];
        let doc = [StepName::new("step.clean_html"), StepName::new("step.type_code")];
        let keys: Vec<_> = history_names(&log, &doc).into_iter().map(|n| n.key).collect();
        assert_eq!(keys, ["step.clean_html", "step.set_decl", "step.type_code"]);
    }

    #[test]
    fn history_names_tolerate_a_short_document_list() {
        let log = [Step::Doc, sheet_step("a.css", "step.set_decl"), Step::Doc];
        let keys: Vec<_> = history_names(&log, &[StepName::new("step.clean_html")]).into_iter().map(|n| n.key).collect();
        assert_eq!(keys, ["step.clean_html", "step.set_decl", "step.edit_code"]);
    }

    fn referrer(rel: &str, links: usize) -> fileops::Referrer {
        fileops::Referrer { rel: rel.into(), links }
    }

    #[test]
    fn delete_summary_for_a_loose_file() {
        let text = delete_summary("css/main.css", false, &fileops::Impact::default(), 0, 0);
        assert!(text.contains("“css/main.css”") && text.contains("Recycle Bin"), "{text}");
        assert!(!text.contains("link") && !text.contains("unsaved"), "{text}");
    }

    #[test]
    fn delete_summary_for_a_folder_lists_contents_and_broken_links() {
        let im = fileops::Impact {
            referrers: vec![referrer("a.html", 2), referrer("blog/b.html", 1)],
            not_checked: 0,
            files: 3,
            dirs: 1,
        };
        let text = delete_summary("img", true, &im, 0, 0);
        for part in ["folder “img”", "3 files", "1 subfolder", "3 links", "2 files", "a.html (2)", "blog/b.html (1)"] {
            assert!(text.contains(part), "falta «{part}» en: {text}");
        }
        let one = fileops::Impact { files: 1, dirs: 2, ..Default::default() };
        let text = delete_summary("img", true, &one, 0, 0);
        assert!(text.contains("1 file") && text.contains("2 subfolders"), "{text}");
    }

    #[test]
    fn delete_summary_warns_about_unchecked_files_and_unsaved_sheets() {
        let im = fileops::Impact { not_checked: 2, ..Default::default() };
        let text = delete_summary("a.png", false, &im, 0, 0);
        assert!(text.contains("2 files") && text.contains("could not be checked"), "{text}");
        let text = delete_summary("css", true, &fileops::Impact::default(), 1, 0);
        assert!(text.contains("1 open file") && text.contains("unsaved"), "{text}");
    }

    #[test]
    fn delete_summary_cuts_a_long_list_of_referrers() {
        let many: Vec<_> = (0..12).map(|i| referrer(&format!("p{i}.html"), 1)).collect();
        let im = fileops::Impact { referrers: many, ..Default::default() };
        let text = delete_summary("x.png", false, &im, 0, 0);
        assert!(text.contains("p0.html") && !text.contains("p11.html") && text.contains("and 4 more"), "{text}");
    }

    #[test]
    fn code_page_embeds_the_highlighter_without_breaking_out_of_its_script() {
        let page = code_page(&Prefs::default());
        for marker in ["/*HIGHLIGHT_JS*/", "/*COMPLETE_JS*/", "/*FIND_JS*/", "/*CODEOPS_JS*/", "/*FOLD_JS*/", "/*CODEWIN_JS*/", "/*INVISIBLES_JS*/", "/*DROPFILE_JS*/", "/*SPELLWORDS_JS*/"] {
            assert!(!page.contains(marker), "{marker} sin sustituir");
        }
        assert!(page.contains("root.highlightHtml") && page.contains("root.htmlComplete"));
        assert!(page.contains("root.htmlFind") && page.contains("root.codeOps") && page.contains("root.codeFold") && page.contains("root.codeWin"));
        assert!(page.contains("root.spellWords") && inject_js(&Prefs::default()).contains("root.spellWords"));
        // Once bloques <script> (textos, coloreador, autocompletado, búsqueda, comandos, plegado, líneas a
        // la vista, invisibles, archivos del panel, corrector y lógica): otro cierre dentro del JS insertado rompería la página.
        assert_eq!(page.matches("</script").count(), 11);
    }

    #[test]
    fn panel_page_embeds_the_dom_tree_without_breaking_out_of_its_script() {
        let page = panel_page(&Prefs::default());
        assert!(!page.contains("/*DOMTREE_JS*/"), "marcador sin sustituir");
        assert!(!page.contains("/*PROPFIELDS_JS*/"), "marcador sin sustituir");
        assert!(page.contains("root.propFields = {") && PANEL_HTML_SRC.contains("window.propFields"));
        assert!(page.contains("root.domTree") && PANEL_HTML_SRC.contains("window.domTree"));
        // Tres bloques <script> (textos, árbol y panel): otro cierre dentro del JS insertado
        // rompería la página.
        assert_eq!(page.matches("</script").count(), 3);
    }

    #[test]
    fn a_notice_from_the_code_view_names_its_status_text() {
        assert_eq!(code_notice_key("comment_nested"), Some("status.comment_nested"));
        assert_eq!(code_notice_key("comment_mixed"), Some("status.comment_mixed"));
        assert_eq!(code_notice_key("comment_unsupported"), Some("status.comment_unsupported"));
        // Los tres avisos que sabe dar codeops.js llegan con ese nombre desde la vista de código.
        assert!(CODE_HTML.contains("'comment_' + r.error"));
        for error in ["nested", "mixed", "unsupported"] {
            assert!(CODEOPS_JS.contains(&format!("error: '{error}'")), "{error}");
            // …y cada uno tiene su texto.
            let key = code_notice_key(&format!("comment_{error}")).expect("aviso conocido");
            assert!(t(key).starts_with('⚠'), "{key}: {}", t(key));
        }
        assert!(CODE_HTML.contains("notice: 'too_big'"));
        assert_eq!(code_notice_key("too_big"), Some("status.code_too_big"));
        assert!(t("status.code_too_big").starts_with('⚠'));
        assert_eq!(code_notice_key("otro"), None);
        assert_eq!(code_notice_key(""), None);
    }

    #[test]
    fn the_code_menu_knows_the_language_of_the_active_tab() {
        // El menú decide por el lenguaje que le dice Rust, no por cómo acaba el nombre del archivo.
        assert!(POPUP_HTML_SRC.contains("state.active_lang"));
        assert!(!POPUP_HTML_SRC.contains(r"/\.css$/i.test(state.active_file"));
        // Sin pestaña activa es el del documento; si no, el del tipo de su archivo.
        assert_eq!(active_lang(None), "html");
        assert_eq!(active_lang(Some("otra.html")), "html");
        assert_eq!(active_lang(Some("css/main.css")), "css");
        assert_eq!(active_lang(Some("js/app.js")), "js");
        assert_eq!(active_lang(Some("datos.json")), "json");
        assert_eq!(active_lang(Some("img/logo.svg")), "xml");
        assert_eq!(active_lang(Some("notas.txt")), "text");
        assert_eq!(active_lang(Some("index.php")), "php");
        assert_eq!(active_lang(Some("Util.cs")), "cs");
        assert_eq!(active_lang(Some("Util.vb")), "vb");
        assert_eq!(active_lang(Some("Default.aspx")), "html");
        assert_eq!(active_lang(Some("renombrado.bin")), "text");
    }

    #[test]
    fn a_code_command_from_the_menu_runs_only_if_its_name_is_a_known_one() {
        let js = code_command_js("duplicate").expect("comando conocido");
        assert!(js.contains(r#"__code.command("duplicate")"#), "{js}");
        // Los ocho del menú, con el nombre que entiende la vista de código.
        for name in ["comment", "duplicate", "upper", "lower", "goto", "parent", "child", "balance", "fold", "unfold", "fold_all", "unfold_all"] {
            assert!(code_command_js(name).is_some(), "{name}");
            assert!(CODE_HTML.contains(&format!("'{name}'")), "{name} no está en code.html");
            assert!(POPUP_HTML_SRC.contains(&format!(r#"data-code="{name}""#)), "{name} no está en el menú");
        }
        // Lo que llega de una vista no se evalúa sin mirarlo.
        assert_eq!(code_command_js(r#"x");alert(1)//"#), None);
        assert_eq!(code_command_js(""), None);
        assert_eq!(code_command_js("Duplicate"), None);
    }

    #[test]
    fn the_site_search_reads_pages_and_sheets_first() {
        let entry = |path: &str, is_dir: bool| FileEntry { path: path.into(), is_dir, tab: false, page: false };
        let files = [
            entry("a.js", false),
            entry("css", true),
            entry("css/main.css", false),
            entry("datos.json", false),
            entry("index.html", false),
            entry("logo.png", false),
            entry("normal.html", false),
        ];
        let order = |doc: &str| search_order(&files, doc).iter().map(|f| f.path.as_str()).collect::<Vec<_>>();
        // Lo que más se busca va primero, por si el tope de tamaño corta la lectura; el documento
        // no se lee del disco (va aparte, con lo editado) y lo que no es de la tabla no se lee.
        assert_eq!(order("index.html"), ["css/main.css", "normal.html", "a.js", "datos.json"]);
        assert_eq!(order("INDEX.HTML"), ["css/main.css", "normal.html", "a.js", "datos.json"]);
        assert_eq!(order("fuera/otro.html"), ["css/main.css", "index.html", "normal.html", "a.js", "datos.json"]);
        // Una carpeta con nombre de archivo no se lee; lo de dentro, según su tipo.
        let odd = [entry("v1.js", true), entry("v1.js/LEEME", false), entry("v1.js/app.mjs", false)];
        assert_eq!(search_order(&odd, "index.html").iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["v1.js/app.mjs"]);
    }

    #[test]
    fn the_files_panel_opens_in_a_tab_what_the_listing_marks() {
        // El panel no repite la lista de tipos: abre en pestaña lo que el listado marca con `tab`,
        // y lo ofrece también en el menú contextual (un .svg, con un clic, se inserta como imagen).
        assert!(PANEL_HTML_SRC.contains("f.tab"));
        assert!(PANEL_HTML_SRC.contains(r#"id="ctx-open""#));
    }

    #[test]
    fn the_properties_breadcrumb_selects_through_the_same_message_as_the_canvas() {
        assert!(PANEL_HTML_SRC.contains("sel.crumbs") && PANEL_HTML_SRC.contains("className: 'crumb"));
        assert!(PANEL_HTML_SRC.contains("type: 'Select', id: c.id"));
        let m: FromWebview = serde_json::from_str(r#"{"type":"Select","id":7}"#).unwrap();
        assert!(matches!(m, FromWebview::Select { id: 7, at: None }));
    }

    #[test]
    fn the_canvas_loaded_message_parses() {
        // Lo manda el propio webview (`with_on_page_load_handler`), no un script de la página.
        let m: FromWebview = serde_json::from_str(r#"{"type":"CanvasLoaded","v":3}"#).unwrap();
        assert!(matches!(m, FromWebview::CanvasLoaded { v: 3 }));
        assert_eq!(url_version(&format!("{}&fresh=1&at=2", canvas_url("a?v=9/", 12).replace("a?v=9/", "a/"))), 12);
        assert_eq!(url_version("tk://localhost/x"), 0);
    }

    #[test]
    fn dragging_the_blue_tab_talks_to_rust_with_messages_it_understands() {
        let js = include_str!("../assets/editor-inject.js");
        for ty in ["DragOver", "MoveElement", "DragEnd"] {
            assert!(js.contains(&format!("type: '{ty}'")), "{ty} falta en el lienzo");
        }
        assert!(js.contains("DropState(p)") && js.contains("startDrag"));
        for json in [
            r#"{"type":"DragOver","id":4,"target":5,"place":"after"}"#,
            r#"{"type":"MoveElement","id":4,"target":5,"place":"inside"}"#,
            r#"{"type":"DragEnd"}"#,
        ] {
            assert!(serde_json::from_str::<FromWebview>(json).is_ok(), "{json}");
        }
        let ok = serde_json::to_string(&Patch::DropState { ok: false, why: Some("no".into()) }).unwrap();
        assert_eq!(ok, r#"{"type":"DropState","ok":false,"why":"no"}"#);
    }

    #[test]
    fn the_tree_drop_reply_names_the_row_it_answers() {
        // El panel descarta la respuesta de una fila por la que ya pasó: tiene que decir cuál es.
        let yes = tree_drop_reply(Ok((3, 0)), 9, "inside");
        assert_eq!(yes, serde_json::json!({ "ok": true, "why": null, "target": 9, "place": "inside" }));
        let no = tree_drop_reply(Err("no cabe".into()), 5, "after");
        assert_eq!(no, serde_json::json!({ "ok": false, "why": "no cabe", "target": 5, "place": "after" }));
        // Y el panel la compara con la fila marcada; al soltar siempre pide el movimiento.
        let panel = include_str!("../assets/panel.html");
        assert!(panel.contains("reply.target !== drag.target || reply.place !== drag.place"));
    }

    #[test]
    fn a_document_without_a_file_is_called_new_html_in_each_language() {
        assert_eq!(t("app.new_file_name"), "new.html");
        let es = i18n::Dict::parse(i18n::LANGUAGES.iter().find(|(c, _)| *c == "es").unwrap().1).unwrap();
        assert_eq!(es.get("app.new_file_name"), Some("nuevo.html"));
        assert!(!include_str!("main.rs").contains(concat!("Sin ", "título.html")));
    }

    #[test]
    fn the_language_setting_travels_in_the_state_and_the_menu_sends_it_back() {
        for value in ["system", "es", "pl"] {
            let json = format!(r#"{{"type":"SetLanguage","lang":"{value}"}}"#);
            assert!(matches!(serde_json::from_str::<FromWebview>(&json), Ok(FromWebview::SetLanguage { lang }) if lang == value));
        }
        // El idioma se elige en la ventana Preferencias, que lo recibe con las preferencias.
        assert!(PREFS_HTML_SRC.contains("type: 'SetLanguage'") && PREFS_HTML_SRC.contains("data-lang"));
        assert!(PREFS_HTML_SRC.contains("data.language"));
        // Cada página lleva su diccionario incrustado: ni marcador ni claves sin resolver.
        for page in [code_page(&Prefs::default()), panel_page(&Prefs::default()), popup_page(&Prefs::default()), toolbar_page(&Prefs::default()), prefs_page(&Prefs::default()), inject_js(&Prefs::default())] {
            assert!(!page.contains("/*I18N_JS*/") && !page.contains("/*I18N_JSON*/"), "marcador sin sustituir");
            assert!(page.contains("\"menu.file.open\":\"Open…\"") || page.contains("\"canvas.no_box\""), "sin diccionario");
        }
        // Las cuatro vistas comparten los colores: ninguna trae su propia paleta ni deja el marcador.
        for page in [code_page(&Prefs::default()), panel_page(&Prefs::default()), popup_page(&Prefs::default()), toolbar_page(&Prefs::default()), prefs_page(&Prefs::default())] {
            assert!(!page.contains("/*THEME_CSS*/"), "marcador de colores sin sustituir");
            assert!(page.contains("--accent:") && page.contains("--line-ctl:"), "sin colores compartidos");
        }
        for src in [CODE_HTML, PANEL_HTML_SRC, POPUP_HTML_SRC, TOOLBAR_HTML, PREFS_HTML_SRC] {
            assert!(!src.contains(":root"), "una vista define colores propios en vez de usar theme.css");
        }
    }

    /// Dos funciones con el mismo nombre en un guion no dan error: la segunda pisa a la primera.
    #[test]
    fn no_view_declares_the_same_function_twice() {
        for (view, src) in [("code", CODE_HTML), ("panel", PANEL_HTML_SRC), ("popup", POPUP_HTML_SRC), ("toolbar", TOOLBAR_HTML), ("prefs", PREFS_HTML_SRC)] {
            let mut seen = std::collections::HashSet::new();
            for line in src.lines().filter_map(|l| l.strip_prefix("  ")) {
                if let Some(name) = line.strip_prefix("async ").unwrap_or(line).strip_prefix("function ").and_then(|l| l.split('(').next()) {
                    assert!(seen.insert(name), "{view}: {name}");
                }
            }
            assert!(!seen.is_empty(), "{view}");
        }
    }

    #[test]
    fn the_dark_variables_also_follow_data_theme() {
        // Las dos copias del bloque oscuro (la del sistema y la forzada) declaran lo mismo.
        let body = |open: &str| -> Vec<String> {
            let rest = THEME_CSS.split(open).nth(1).unwrap_or("");
            rest.lines().skip(1).map(str::trim).take_while(|l| *l != "}").filter(|l| !l.is_empty()).map(String::from).collect()
        };
        let (media, forced) = (body(":root:not([data-theme=\"light\"]) {"), body(":root[data-theme=\"dark\"] {"));
        assert!(media.len() > 20, "bloque oscuro vacío o mal extraído");
        assert_eq!(media, forced, "las dos copias del bloque oscuro difieren");
        assert!(THEME_CSS.contains(r#":root[data-theme="dark"]"#));
        assert!(THEME_CSS.contains(r#":root:not([data-theme="light"])"#));
        // El acento propio se usa si está, y si no el de serie.
        // La marca de lo elegido y las etiquetas del código siguen al acento en los tres bloques.
        assert_eq!(THEME_CSS.matches("--sel-mark: color-mix(in srgb, var(--accent)").count(), 3);
        assert_eq!(THEME_CSS.matches("-tag, var(--accent-").count(), 3);
        assert!(THEME_CSS.contains("var(--accent-l, #0968c6)") && THEME_CSS.contains("var(--accent-d, #6fb0f5)"));
        // Con `ui_theme` forzado, la página del primer instante ya lo lleva puesto.
        let p = Prefs { ui_theme: "dark".into(), ..Prefs::default() };
        for page in [code_page(&p), panel_page(&p), popup_page(&p), toolbar_page(&p), prefs_page(&p)] {
            assert!(page.contains("dataset.theme='dark'"), "sin tema desde el primer instante");
        }
    }

    #[test]
    fn the_new_document_has_the_requested_structure() {
        assert_eq!(
            blank_html(),
            "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<title></title>\n</head>\n<body>\n</body>\n</html>\n"
        );
        let doc = Document::parse(&blank_html());
        assert!(doc.find_tag("head").is_some() && doc.find_tag("body").is_some());
    }

    #[test]
    fn the_new_menu_gets_every_starter_with_its_name_in_the_active_language() {
        let page = popup_page(&Prefs::default());
        assert!(!page.contains("/*STARTERS_JSON*/"), "marcador sin sustituir");
        assert!(
            page.contains(r#"const STARTERS = [["blank","Blank page"],["basic","Basic: header, content, footer"],["sidebar","Two columns with sidebar"],["landing","Landing page"]];"#),
            "el menú Nuevo no recibe las maquetas"
        );
        assert!(POPUP_HTML_SRC.contains("type: 'NewDocument'") && POPUP_HTML_SRC.contains("data-sub=\"new\""));
    }

    #[test]
    fn the_insert_mark_follows_the_same_rule_as_inserting() {
        let doc = Document::parse("<html><head></head><body><div id=\"a\"><p>x</p></div><p id=\"b\">y</p></body></html>");
        let body = doc.find_tag("body").unwrap();
        // Sin selección: al final del cuerpo.
        assert_eq!(insert_mark(&doc, None), Patch::InsertMark { parent: Some(body), index: 2 });
        // Un párrafo (solo texto) no admite hijos: va justo después.
        let b = doc.child_at(body, 1).unwrap();
        assert_eq!(insert_mark(&doc, Some(b)), Patch::InsertMark { parent: Some(body), index: 2 });
        // Un div admite hijos: va dentro, al final.
        let a = doc.child_at(body, 0).unwrap();
        assert_eq!(insert_mark(&doc, Some(a)), Patch::InsertMark { parent: Some(a), index: 1 });
        // Y es exactamente lo que hace insertion_point.
        assert_eq!(doc.insertion_point("div", Some(a)), Ok((a, 1)));
    }

    #[test]
    fn the_canvas_script_draws_the_insert_mark() {
        let js = include_str!("../assets/editor-inject.js");
        assert!(js.contains("InsertMark(p)") && js.contains("data-tk-insertmark"));
        let json = serde_json::to_string(&Patch::InsertMark { parent: Some(3), index: 1 }).unwrap();
        assert_eq!(json, r#"{"type":"InsertMark","parent":3,"index":1}"#);
    }

    #[test]
    fn the_window_icon_data_is_a_valid_rgba_image() {
        assert_eq!(include_bytes!("../assets/icon-64.rgba").len() as u32, ICON_SIDE * ICON_SIDE * 4);
        assert!(window_icon().is_some());
    }

    #[test]
    fn packaging_icons_exist_and_are_valid() {
        let icns: &[u8] = include_bytes!("../assets/icon.icns");
        assert_eq!(&icns[..4], b"icns");
        let png: &[u8] = include_bytes!("../assets/icon-512.png");
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        let width = u32::from_be_bytes(png[16..20].try_into().unwrap());
        assert!(width >= 512, "icon-512.png mide {width} px de ancho");
    }

    #[test]
    fn startup_failure_text_names_the_error_and_the_runtime_to_install() {
        let text = startup_failure_text("COM error 0x80070002");
        assert!(text.contains("COM error 0x80070002"), "{text}");
        assert!(text.contains("developer.microsoft.com/microsoft-edge/webview2"), "{text}");
        assert!(text.contains("libwebkit2gtk-4.1"), "{text}");
    }

    #[test]
    fn the_initial_window_keeps_room_below_it() {
        let area = (0, 0, 1920, 1040); // pantalla de 1080 menos una barra de tareas de 40
        // Cabe: solo se centra.
        assert_eq!(fit_rect((1280, 800), area, 20), (320, 110, 1280, 800));
        // Demasiado alta: se encoge para dejar 20 libres abajo.
        let (_, y, _, h) = fit_rect((1280, 1100), area, 20);
        assert_eq!((y, h), (0, 1020));
        assert!(y + h as i32 <= area.3 - 20);
        // Demasiado ancha: no se sale por los lados.
        let (x, _, w, _) = fit_rect((3000, 800), area, 20);
        assert_eq!((x, w), (0, 1920));
        // Un área con origen distinto (segundo monitor a la izquierda) se respeta.
        assert_eq!(fit_rect((1000, 700), (-1920, 0, 0, 1000), 20).0, -1460);
    }

    /// Un reparto a escala 1.0 y con el lienzo primero: lo de siempre.
    fn shape(arrangement: Arrangement, frac: Fractions, panel_logical: f64) -> Shape {
        Shape { viewport: None, arrangement, frac, panel_logical, ui: 1.0, zoom: 1.0, code_first: false, linked_row: false }
    }

    #[test]
    fn arrangements_split_the_window_without_overlap() {
        let (w, h, scale) = (1600, 1000, 1.0);
        let panel_w = PANEL_WIDTH_LOGICAL as u32;
        let area = w - panel_w;
        let gap = divider_px(scale);
        let bar = toolbar_px(scale, false);
        let rest = h - bar; // lo que queda bajo la barra de herramientas
        let f = Fractions::default();

        let z = boxes((w, h), scale, &shape(Arrangement::Below, f, PANEL_WIDTH_LOGICAL));
        // La barra ocupa todo el ancho, arriba; todo lo demás cuelga de ella.
        assert_eq!(z.toolbar, (0, 0, w, bar));
        assert_eq!(z.panel, (area as i32, bar as i32, panel_w, rest));
        // Lienzo, franja y código se suceden de arriba abajo, sin huecos ni solapes.
        assert_eq!(z.canvas.1, bar as i32);
        assert_eq!(z.divider, Some((0, bar as i32 + z.canvas.3 as i32, area, gap)));
        assert_eq!((z.code.0, z.code.1 as u32, z.code.2), (0, bar + z.canvas.3 + gap, area));
        assert_eq!(z.canvas.3 + gap + z.code.3, rest);

        let z = boxes((w, h), scale, &shape(Arrangement::Side, f, PANEL_WIDTH_LOGICAL));
        assert_eq!(z.divider, Some((z.canvas.2 as i32, bar as i32, gap, rest)));
        assert_eq!(z.code.0 as u32, z.canvas.2 + gap);
        assert_eq!(z.canvas.2 + gap + z.code.2, area);
        assert_eq!((z.canvas.3, z.code.3), (rest, rest));

        let z = boxes((w, h), scale, &shape(Arrangement::CodeOnly, f, PANEL_WIDTH_LOGICAL));
        assert_eq!((z.canvas.2, z.canvas.3, z.divider), (0, 0, None));
        assert_eq!((z.code.2, z.code.3), (area, rest));

        let z = boxes((w, h), scale, &shape(Arrangement::CanvasOnly, f, PANEL_WIDTH_LOGICAL));
        assert_eq!((z.code.2, z.code.3, z.divider), (0, 0, None));
        assert_eq!((z.canvas.2, z.canvas.3), (area, rest));
    }

    #[test]
    fn viewport_seen_only_when_clipped() {
        assert_eq!(viewport_seen(1500, Some(768), 1.0, 1.5), None); // 1152 cabe
        assert_eq!(viewport_seen(900, Some(768), 1.0, 1.5), Some(600)); // 900 / 1.5
        assert_eq!(viewport_seen(900, Some(768), 1.25, 1.0), Some(720)); // 900 / 1.25
        assert_eq!(viewport_seen(500, None, 1.0, 1.0), None);
    }

    #[test]
    fn boxes_without_panel_give_its_width_away() {
        let (w, h, scale) = (1600, 1000, 1.0);
        let gap = divider_px(scale);
        let bar = toolbar_px(scale, false);
        let f = Fractions::default();
        for a in [Arrangement::Below, Arrangement::Side, Arrangement::CodeOnly, Arrangement::CanvasOnly] {
            let z = boxes((w, h), scale, &shape(a, f, 0.0));
            assert_eq!(z.panel, (w as i32, bar as i32, 0, h - bar), "{a:?}");
            let used = match a {
                Arrangement::Side => z.canvas.2 + gap + z.code.2,
                Arrangement::CodeOnly => z.code.2,
                _ => z.canvas.2.max(z.code.2),
            };
            assert_eq!(used, w, "{a:?}");
        }
        // Arrastrar el divisor cuenta con el ancho entero.
        let f = fraction_at((w, h), scale, &shape(Arrangement::Side, Fractions::default(), 0.0), (800.0, 300.0)).unwrap();
        let z = boxes((w, h), scale, &shape(Arrangement::Side, Fractions { below: 0.38, side: f }, 0.0));
        assert!((f64::from(z.divider.unwrap().0) + f64::from(gap) / 2.0 - 800.0).abs() <= 1.0);
    }

    #[test]
    fn showing_a_hidden_section_takes_it_out_of_the_hidden_list() {
        let mut p = Prefs { hidden_sections: vec!["dom".into(), "insert".into()], ..Prefs::default() };
        assert!(!unhide_section(&mut p, "files"));
        assert!(unhide_section(&mut p, "insert"));
        assert_eq!(p.hidden_sections, ["dom"]);
        assert!(!unhide_section(&mut p, "insert"));
    }

    #[test]
    fn an_f_key_section_turns_the_panel_on_and_unhides_it() {
        // Panel apagado y DOM oculta: Ctrl+F7 cambia las dos cosas.
        let mut p = Prefs { show_panel: false, hidden_sections: vec!["dom".into(), "files".into()], ..Prefs::default() };
        assert!(show_section_prefs(&mut p, "dom"));
        assert!(p.show_panel);
        assert_eq!(p.hidden_sections, ["files"]);
        // Ya visible: nada que cambiar.
        assert!(!show_section_prefs(&mut p, "dom"));
        // Una sección desconocida no toca nada, ni enciende el panel.
        let mut off = Prefs { show_panel: false, ..Prefs::default() };
        assert!(!show_section_prefs(&mut off, "nope"));
        assert!(!off.show_panel);
        // Solo el panel apagado también cuenta como cambio.
        assert!(show_section_prefs(&mut off, "files") && off.show_panel);
    }

    #[test]
    fn the_page_classes_come_from_its_elements_and_its_sheets() {
        let doc = ["titulo  caja", "", "caja nota"].map(String::from);
        let selectors = [".a.b:hover", "a.c > .d", "#id, p", "[href$=\".pdf\"]", ":not(.e)", ".f-1_x::before"].map(String::from);
        assert_eq!(page_classes(doc.into_iter(), selectors.into_iter()), ["a", "b", "c", "caja", "d", "e", "f-1_x", "nota", "titulo"]);
        // Los escapes de CSS (las clases de Tailwind) dan la clase tal como va en el atributo.
        let tw = [r".md\:flex", r".w-1\/2:hover", r".\31 0", r".hover\:bg-\[\#fff\]"].map(String::from);
        assert_eq!(page_classes(std::iter::empty(), tw.into_iter()), ["10", "hover:bg-[#fff]", "md:flex", "w-1/2"]);
        // De los atributos, solo lo que puede ser una clase (no restos de plantillas o código; los
        // bloques `<% %>` ya los quita `class_attrs`).
        let doc = ["item caja", "a\"b ok {{c}} <x>"].map(String::from);
        assert_eq!(page_classes(doc.into_iter(), std::iter::empty()), ["caja", "item", "ok"]);
    }

    #[test]
    fn the_properties_messages_are_understood() {
        for json in [r#"{"type":"Retag","id":1,"tag":"h2"}"#, r#"{"type":"AddRow","id":1}"#] {
            assert!(serde_json::from_str::<FromWebview>(json).is_ok(), "{json}");
        }
        for msg in ["Retag", "AddRow"] {
            assert!(PANEL_HTML_SRC.contains(&format!("type: '{msg}'")), "{msg}");
        }
    }

    #[test]
    fn format_and_add_row_keep_to_the_template_regions() {
        let page = "<!-- InstanceBegin template=\"/Templates/b.dwt\" --><html><head><title>t</title></head><body>\
            <h2 id=\"fijo\">Fijo</h2><!-- InstanceBeginEditable name=\"body\" --><h2 id=\"mio\" class=\"x\">Mío</h2>\
            <table><tr><td>a</td></tr></table><!-- InstanceEndEditable --></body></html><!-- InstanceEnd -->";
        let doc = Document::parse(page);
        let html = doc.to_saved_html().html;
        assert_eq!(doc.class_attrs(), ["x"]);
        let inside = doc.with_retagged(&html, by_id(&doc, "mio"), "h3").unwrap();
        assert_eq!(super::guard_locked(&html, &inside), Ok(()));
        let outside = doc.with_retagged(&html, by_id(&doc, "fijo"), "h3").unwrap();
        assert_eq!(super::guard_locked(&html, &outside), Err(t("status.template_locked")));
        let (row, _) = doc.with_row_added(&html, doc.find_tag("td").unwrap()).unwrap();
        assert_eq!(super::guard_locked(&html, &row), Ok(()));
    }

    #[test]
    fn the_table_menu_offers_every_op() {
        use temiktli_core::table::TableOp::*;
        for op in [RowAbove, RowBelow, ColumnLeft, ColumnRight, DeleteRow, DeleteColumn, MergeRight, MergeDown, Split] {
            assert!(POPUP_HTML_SRC.contains(&format!("data-table=\"{op:?}\"")), "{op:?}");
            let msg = serde_json::from_str::<FromWebview>(&format!(r#"{{"type":"TableOp","op":"{op:?}"}}"#)).unwrap();
            assert!(matches!(msg, FromWebview::TableOp { op: o } if o == op));
        }
    }

    #[test]
    fn a_table_op_is_one_step_and_keeps_to_the_template_regions() {
        let table = |id: &str| format!("<table id=\"{id}\">\r\n  <tr><td id=\"{id}1\">a</td><td>b</td></tr>\r\n</table>");
        let html = format!("<!-- InstanceBegin template=\"/Templates/b.dwt\" --><html><head><title>t</title></head><body>{}\
            <!-- InstanceBeginEditable name=\"body\" -->{}<!-- InstanceEndEditable --></body></html><!-- InstanceEnd -->", table("f"), table("m"));
        let op = temiktli_core::table::TableOp::MergeRight;
        let mut page = Page::new(1, Document::parse(&html), None, None, FileEncoding::UTF8, Eol::CrLf);
        let edit = page.doc.with_table_op(&html, by_id(&page.doc, "m1"), op).unwrap();
        let step = ReplaceDocument::new(&edit.html, page.doc.dialect()).named(table_step(op));
        assert!(matches!(execute_guarded(&mut page, Box::new(step), Guard::Typed), Ran::Done(_)));
        assert!(page.doc.to_saved_html().html.contains("<td id=\"m1\" colspan=\"2\">a<br>b</td></tr>\r\n"));
        page.history.undo(&mut page.doc);
        assert_eq!(page.doc.to_saved_html().html, html);
        let fixed = page.doc.with_table_op(&html, by_id(&page.doc, "f1"), op).unwrap();
        assert_eq!(super::guard_locked(&html, &fixed.html), Err(t("status.template_locked")));
    }

    #[test]
    fn the_f_key_messages_are_understood() {
        for json in [
            r#"{"type":"ShowSection","section":"dom"}"#,
            r#"{"type":"TogglePanel"}"#,
            r#"{"type":"RefreshView"}"#,
            r#"{"type":"OpenMenuByKey","name":"help"}"#,
        ] {
            assert!(serde_json::from_str::<FromWebview>(json).is_ok(), "{json}");
        }
    }

    #[test]
    fn the_panel_is_shown_unless_hidden_or_without_sections() {
        assert_eq!(panel_logical(&Prefs::default()), PANEL_WIDTH_LOGICAL);
        assert_eq!(panel_logical(&Prefs { show_panel: false, ..Prefs::default() }), 0.0);
        let all = temiktli_core::prefs::SECTIONS.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(panel_logical(&Prefs { hidden_sections: all.clone(), ..Prefs::default() }), 0.0);
        let some = Prefs { hidden_sections: all[1..].to_vec(), ..Prefs::default() };
        assert_eq!(panel_logical(&some), PANEL_WIDTH_LOGICAL);
    }

    #[test]
    fn a_menu_opens_under_its_button_and_never_leaves_the_window() {
        let (size, scale) = ((1600, 1000), 1.25);
        let bar = menu_row_px(scale) as i32;
        assert!(bar < toolbar_px(scale, false) as i32, "la barra incluye además la franja de avisos");
        // Bajo la fila de menús, con su borde izquierdo donde el botón.
        let p = popup_px(size, scale, 1.0, "file", 200.0, None);
        assert_eq!((p.0, p.1), ((200.0 * scale) as i32, bar));
        // Un botón junto al borde derecho: el menú se desplaza para caber.
        let p = popup_px(size, scale, 1.0, "search", 1500.0, None);
        assert_eq!(p.0 as u32 + p.2, size.0);
        // En una ventana pequeña, el menú se encoge hasta lo que hay.
        let p = popup_px((300, 200), scale, 1.0, "review", 10.0, None);
        assert!(p.2 <= 300 && p.3 as i32 + p.1 <= 200, "{p:?}");
        // Un nombre desconocido no rompe nada.
        let _ = popup_px(size, scale, 1.0, "nada", 0.0, None);
        // Si el menú dice cuánto necesita (p. ej. con un submenú abierto), se respeta.
        let p = popup_px(size, scale, 1.0, "view", 100.0, Some((420.0, 150.0)));
        assert_eq!((p.2, p.3), ((420.0 * scale) as u32, (150.0 * scale) as u32));
    }

    #[test]
    fn popup_room_is_the_window_below_the_menu_row_in_css() {
        let room = popup_room_css((1216, 716), 1.0, 1.6);
        assert!((room - (716.0 - f64::from(menu_row_px(1.6))) / 1.6).abs() < 0.01);
        assert!(room < 640.0); // el viejo `MAX_BOTTOM` no cabía
    }

    #[test]
    fn popup_px_scales_with_ui() {
        let size = (1600, 1000);
        let (a, b) = (popup_px(size, 1.0, 1.0, "file", 200.0, None), popup_px(size, 1.0, 1.5, "file", 200.0, None));
        assert_eq!((b.2, b.3), ((240.0 * 1.5) as u32, (150.0 * 1.5) as u32));
        assert_eq!((a.2, a.3), (240, 150));
        // Cuelga de su botón: `x_css` por el factor del sistema y por la escala.
        assert_eq!(b.0, (200.0_f64 * 1.0 * 1.5) as i32);
        // Y bajo la fila de menús, que también crece.
        assert_eq!(b.1, (MENU_ROW_LOGICAL * 1.5).round() as i32);
        let c = popup_px(size, 1.25, 1.5, "file", 200.0, None);
        assert_eq!(c.0, (200.0_f64 * 1.25 * 1.5) as i32);
    }

    #[test]
    fn the_start_screen_opens_centered_and_never_leaves_the_window() {
        let (size, scale) = ((1600, 1000), 1.25);
        let bar = menu_row_px(scale) as i32;
        // No cuelga de ningún botón: da igual la `x` que se le pase.
        let p = popup_px(size, scale, 1.0, START_MENU, 700.0, Some((400.0, 300.0)));
        assert_eq!((p.2, p.3), (500, 375));
        assert_eq!(p.0, (1600 - 500) / 2, "centrada a lo ancho");
        // Bajo la fila de menús, con más aire debajo que encima.
        let (above, below) = (p.1 - bar, 1000 - (p.1 + p.3 as i32));
        assert!(above > 0 && below > above, "{p:?}");
        // Antes de medirse ya tiene un tamaño razonable y centrado.
        let p = popup_px(size, scale, 1.0, START_MENU, 0.0, None);
        assert!(p.2 > 0 && 1600 - (p.0 as u32 * 2 + p.2) <= 1, "centrada salvo el píxel del redondeo: {p:?}");
        // En una ventana pequeña se encoge hasta lo que hay, bajo la barra.
        let p = popup_px((300, 200), scale, 1.0, START_MENU, 0.0, Some((400.0, 300.0)));
        assert!(p.0 == 0 && p.2 == 300 && p.1 == bar && p.1 + p.3 as i32 <= 200, "{p:?}");
    }

    #[test]
    fn a_narrow_canvas_is_centered_in_the_space_it_gets() {
        let f = Fractions::default();
        let gap = divider_px(1.0);
        let narrow = Shape { viewport: Some(375), ..shape(Arrangement::Side, f, PANEL_WIDTH_LOGICAL) };
        let z = boxes((1600, 1000), 1.0, &narrow);
        assert_eq!(z.canvas.2, 375);
        let left_w = z.code.0 as u32 - gap;
        assert_eq!(z.canvas.0 as u32, (left_w - 375) / 2);
        // Más ancho que el espacio disponible: se recorta, sin salirse.
        let z = boxes((1600, 1000), 1.0, &Shape { viewport: Some(1024), ..narrow });
        assert_eq!((z.canvas.0, z.canvas.2), (0, z.code.0 as u32 - gap));
    }

    #[test]
    fn a_test_width_keeps_what_the_page_sees_whatever_the_zoom() {
        let (w, h) = (1600, 1000);
        let base = shape(Arrangement::Side, Fractions::default(), PANEL_WIDTH_LOGICAL);
        let gap = divider_px(1.0);
        // 375 con zoom 1.5 a escala 1: el marco mide 375 × 1,5 (562,5 → 562 al truncar).
        let s = Shape { viewport: Some(375), zoom: 1.5, ..base };
        let z = boxes((w, h), 1.0, &s);
        assert_eq!(z.canvas.2, 562);
        // Con escala del sistema: ancho × escala × zoom, y a 1.0 es lo de antes.
        assert_eq!(boxes((2400, h), 1.25, &s).canvas.2, (375.0_f64 * 1.25 * 1.5) as u32);
        assert_eq!(boxes((w, h), 1.0, &Shape { zoom: 1.0, ..s }).canvas.2, 375);
        // Con zoom 0,5 el marco es la mitad.
        assert_eq!(boxes((w, h), 1.0, &Shape { zoom: 0.5, ..s }).canvas.2, 187);
        // Sigue centrado en el espacio que le toca y sin salirse de él.
        let area = z.code.0 as u32 - gap;
        assert_eq!(z.canvas.0 as u32, (area - 562) / 2);
        let wide = boxes((w, h), 1.0, &Shape { viewport: Some(1024), zoom: 1.5, ..base });
        assert_eq!((wide.canvas.0, wide.canvas.2), (0, area));
        // El divisor no depende del zoom: arrastrar y repartir siguen coincidiendo.
        let f = fraction_at((w, h), 1.0, &s, (500.0, 300.0)).unwrap();
        assert_eq!(Some(f), fraction_at((w, h), 1.0, &base, (500.0, 300.0)));
        let z = boxes((w, h), 1.0, &Shape { frac: Fractions { below: 0.38, side: f }, ..s });
        let centre = f64::from(z.divider.unwrap().0) + f64::from(gap) / 2.0;
        assert!((centre - 500.0).abs() <= 1.0, "centro {centre}");
    }

    #[test]
    fn dragging_the_divider_gives_the_code_view_the_space_under_the_pointer() {
        let (w, h, scale) = (1600, 1000, 1.0);
        let gap = f64::from(divider_px(scale));
        // Abajo: el centro de la franja sigue al ratón.
        let below = |f| shape(Arrangement::Below, f, PANEL_WIDTH_LOGICAL);
        let side = |f| shape(Arrangement::Side, f, PANEL_WIDTH_LOGICAL);
        let d = Fractions::default();
        let f = fraction_at((w, h), scale, &below(d), (300.0, 400.0)).unwrap();
        let z = boxes((w, h), scale, &below(Fractions { below: f, side: 0.45 }));
        let centre = f64::from(z.divider.unwrap().1) + gap / 2.0;
        assert!((centre - 400.0).abs() <= 1.0, "centro {centre}");
        // Al lado, lo mismo en horizontal.
        let f = fraction_at((w, h), scale, &side(d), (500.0, 300.0)).unwrap();
        let z = boxes((w, h), scale, &side(Fractions { below: 0.38, side: f }));
        let centre = f64::from(z.divider.unwrap().0) + gap / 2.0;
        assert!((centre - 500.0).abs() <= 1.0, "centro {centre}");
        // Ni el lienzo ni el código desaparecen por arrastrar hasta el borde.
        assert_eq!(fraction_at((w, h), scale, &below(d), (0.0, 0.0)), Some(MAX_FRACTION));
        assert_eq!(fraction_at((w, h), scale, &below(d), (0.0, 999.0)), Some(MIN_FRACTION));
        // Sin divisor no hay nada que arrastrar.
        let only = |a| shape(a, d, PANEL_WIDTH_LOGICAL);
        assert_eq!(fraction_at((w, h), scale, &only(Arrangement::CodeOnly), (1.0, 1.0)), None);
        assert_eq!(fraction_at((w, h), scale, &only(Arrangement::CanvasOnly), (1.0, 1.0)), None);
    }

    #[test]
    fn the_toolbar_grows_by_the_tabs_row() {
        assert_eq!(toolbar_logical(false), 38.0 + 30.0 + 24.0);
        assert_eq!(toolbar_logical(true), 38.0 + 30.0 + 24.0 + 24.0);
        // Las zonas de la ventana cuentan con la fila: la barra mide lo que dice la función.
        let z = boxes((1600, 1000), 1.0, &shape(Arrangement::Below, Fractions::default(), PANEL_WIDTH_LOGICAL));
        assert_eq!(z.toolbar.3, 92);
        assert_eq!(z.canvas.1, 92, "el lienzo empieza donde acaba la barra");
    }

    #[test]
    fn the_linked_row_takes_room_only_when_the_page_links_something() {
        let base = shape(Arrangement::Below, Fractions::default(), PANEL_WIDTH_LOGICAL);
        let with = Shape { linked_row: true, ..base };
        let (a, b) = (boxes((1600, 1000), 1.0, &base), boxes((1600, 1000), 1.0, &with));
        assert_eq!(b.toolbar.3, a.toolbar.3 + LINKED_ROW_LOGICAL as u32);
        assert_eq!(b.canvas.1, b.toolbar.3 as i32, "el lienzo empieza donde acaba la barra con la fila");
        assert_eq!(b.canvas.1 as u32 + b.canvas.3 + divider_px(1.0) + b.code.3, 1000, "nada se solapa ni sobra");
        // Arrastrar el divisor cuenta con la barra más alta.
        let (w, h) = (1600, 1000);
        let side = Shape { linked_row: true, ..shape(Arrangement::Below, Fractions::default(), 0.0) };
        let bar = f64::from(toolbar_px(1.0, true));
        let f = fraction_at((w, h), 1.0, &Shape { code_first: true, ..side }, (10.0, bar + (f64::from(h) - bar) * 0.3)).unwrap();
        assert!((f - 0.3).abs() < 0.01, "{f}");
        // La ventana mínima crece con la fila, y vuelve a lo de antes sin ella.
        assert_eq!(main_min_logical(false), MAIN_MIN_LOGICAL);
        assert_eq!(main_min_logical(true), (MAIN_MIN_LOGICAL.0, MAIN_MIN_LOGICAL.1 + LINKED_ROW_LOGICAL));
        // La franja dibuja la fila y manda la apertura; la fila vacía se oculta.
        assert!(TOOLBAR_HTML.contains("linked: showLinked") && TOOLBAR_HTML.contains("type: 'OpenLinked'"));
        assert!(TOOLBAR_HTML.contains("row.hidden = data.files.length === 0"));
    }

    #[test]
    fn the_tabs_row_is_drawn_by_the_toolbar_and_not_by_the_code_view() {
        assert!(TOOLBAR_HTML.contains("__toolbar.tabs") && TOOLBAR_HTML.contains("type: 'ActivateTab'"));
        assert!(TOOLBAR_HTML.contains("type: 'CloseTab'") && TOOLBAR_HTML.contains("type: 'NewTab'"));
        assert!(!CODE_HTML.contains("CloseFile") && !CODE_HTML.contains("ActivateFile") && !CODE_HTML.contains("id=\"tabs\""));
        assert!(!CODE_HTML.contains("__code.tabs") && !CODE_HTML.contains("tabs(data)"));
    }

    #[test]
    fn save_all_is_in_the_file_menu() {
        // Archivo → Guardar todo, justo después de Guardar como, con su atajo.
        let menu = &POPUP_HTML_SRC[POPUP_HTML_SRC.find("id=\"m-file\"").expect("menú Archivo")..];
        let menu = &menu[..menu.find("id=\"sub-recent\"").expect("fin de la lista de Archivo")];
        let save_as = menu.find("data-msg=\"SaveAs\"").expect("Guardar como");
        let save_all = menu.find("data-msg=\"SaveAll\"").expect("Guardar todo en Archivo");
        assert!(save_as < save_all && !menu[save_as + 1..save_all].contains("data-msg"), "Guardar todo va tras Guardar como");
        assert!(menu[save_all..].contains("data-i18n=\"menu.file.save_all\""));
        assert!(serde_json::from_str::<FromWebview>(r#"{"type":"SaveAll"}"#).is_ok());
    }

    #[test]
    fn ui_scale_grows_the_bar_the_panel_and_the_divider() {
        let (w, h) = (1600, 1000);
        let ui = 1.6;
        let s = Shape { ui, ..shape(Arrangement::Side, Fractions::default(), PANEL_WIDTH_LOGICAL) };
        let z = boxes((w, h), 1.0, &s);
        assert_eq!(z.toolbar.3, (toolbar_logical(false) * ui).round() as u32);
        assert_eq!(z.panel.2, (PANEL_WIDTH_LOGICAL * ui) as u32);
        let gap = (DIVIDER_LOGICAL * ui).round() as u32;
        assert_eq!(z.divider.unwrap().2, gap);
        assert_eq!(z.canvas.2 + gap + z.code.2 + z.panel.2, w);
        // Con el factor del sistema, se multiplican los dos.
        let z = boxes((w, h), 1.25, &s);
        assert_eq!(z.toolbar.3, (toolbar_logical(false) * 1.25 * ui).round() as u32);
        // El ancho de página del lienzo es del sitio, no de la interfaz: solo el factor del sistema.
        let narrow = Shape { viewport: Some(375), ..s };
        assert_eq!(boxes((w, h), 1.0, &narrow).canvas.2, 375);
        assert_eq!(boxes((w, h), 1.25, &narrow).canvas.2, (375.0_f64 * 1.25) as u32);
    }

    #[test]
    fn place_inside_moves_only_what_sticks_out() {
        let area = (0, 0, 1920, 1040);
        assert_eq!(place_inside((100, 100, 720, 520), area), (100, 100)); // ya dentro
        assert_eq!(place_inside((1500, -30, 720, 520), area), (1200, 0)); // sale por la derecha y por arriba
        assert_eq!(place_inside((-2500, 900, 720, 520), (-1920, 0, 0, 1080)), (-1920, 560)); // monitor a la izquierda
        assert_eq!(place_inside((50, 50, 3000, 2000), area), (0, 0)); // más grande que el área
    }

    #[test]
    fn preferences_fit_whole_in_a_short_work_area() {
        // 1366×768 al 150 % (área útil de 728 px físicos: 485 lógicos) y 1920×1080 al 200 % (1032:
        // 516 lógicos): menos de 520 lógicos de alto. Preferencias, marco y barra de título
        // incluidos, cabe entera en el área, aunque la principal esté pegada abajo.
        for (area, scale) in [((0, 0, 1366, 728), 1.5), ((0, 0, 1920, 1032), 2.0), ((-1366, 0, 0, 728), 1.5)] {
            for ui in [1.0, 1.6] {
                let main = ((area.0, area.3 - 400), (1000, 400));
                let (size, min, (x, y)) = prefs_placement(ui, scale, main, Some(area));
                let w = (size.width * scale).round() as i32 + (CHROME_LOGICAL.0 * scale).round() as i32;
                let h = (size.height * scale).round() as i32 + (CHROME_LOGICAL.1 * scale).round() as i32;
                assert!(x >= area.0 && y >= area.1, "{area:?} {scale} {ui}: ({x}, {y})");
                assert!(x + w <= area.2 && y + h <= area.3, "{area:?} {scale} {ui}: ({x}, {y}) {w}×{h}");
                assert!(min.width <= size.width && min.height <= size.height, "{min:?} {size:?}");
            }
        }
        // Con sitio de sobra, los 720 × 520 de siempre, centrada sobre la principal.
        let (size, _, (x, y)) = prefs_placement(1.0, 1.0, ((0, 0), (1600, 1000)), Some((0, 0, 1920, 1040)));
        assert_eq!((size.width, size.height), (720.0, 520.0));
        let (w, h) = (720 + CHROME_LOGICAL.0 as i32, 520 + CHROME_LOGICAL.1 as i32);
        assert_eq!((x, y), ((1600 - w) / 2, (1000 - h) / 2));
    }

    #[test]
    fn the_smallest_window_at_160_shares_out_like_the_smallest_at_100() {
        // En px CSS, la ventana mínima al 160 % reparte barra, panel, lienzo y código igual que la
        // mínima al 100 % (±1 px): la fila de menús que cabe al 100 % cabe al 160 %.
        let css = |scale: f64, ui: f64, a: Arrangement| {
            let size = ((MAIN_MIN_LOGICAL.0 * ui * scale) as u32, (MAIN_MIN_LOGICAL.1 * ui * scale) as u32);
            let z = boxes(size, scale, &Shape { ui, ..shape(a, Fractions::default(), PANEL_WIDTH_LOGICAL) });
            let k = scale * ui;
            let px = |p: Px| [f64::from(p.0) / k, f64::from(p.1) / k, f64::from(p.2) / k, f64::from(p.3) / k];
            [("barra", px(z.toolbar)), ("panel", px(z.panel)), ("lienzo", px(z.canvas)), ("código", px(z.code))]
        };
        for a in [Arrangement::Below, Arrangement::Side] {
            for scale in [1.0, 1.25] {
                let small = css(scale, 1.0, a);
                let big = css(scale, 1.6, a);
                for ((name, s), (_, b)) in small.iter().zip(big.iter()) {
                    for i in 0..4 {
                        assert!((s[i] - b[i]).abs() <= 1.0, "{name} en {a:?} (scale {scale}): {s:?} al 100 %, {b:?} al 160 %");
                    }
                }
            }
        }
        // Y en toda disposición (con el código delante o detrás), cada zona visible de la mínima
        // al 160 % tiene tamaño y cabe dentro de la ventana.
        for scale in [1.0, 1.25, 1.5] {
            let ui = 1.6;
            let size = ((MAIN_MIN_LOGICAL.0 * ui * scale) as u32, (MAIN_MIN_LOGICAL.1 * ui * scale) as u32);
            for a in [Arrangement::Below, Arrangement::Side, Arrangement::CodeOnly, Arrangement::CanvasOnly] {
                for code_first in [false, true] {
                    let s = Shape { ui, code_first, ..shape(a, Fractions::default(), PANEL_WIDTH_LOGICAL) };
                    let z = boxes(size, scale, &s);
                    let mut seen = vec![("barra", z.toolbar), ("panel", z.panel)];
                    if a.canvas_visible() {
                        seen.push(("lienzo", z.canvas));
                    }
                    if a.code_visible() {
                        seen.push(("código", z.code));
                    }
                    for (name, p) in seen {
                        assert!(p.2 > 0 && p.3 > 0, "{name} sin tamaño en {a:?} (code_first {code_first}, scale {scale}): {p:?}");
                        assert!(p.0 >= 0 && p.1 >= 0, "{name} fuera: {p:?}");
                        assert!(p.0 as u32 + p.2 <= size.0 && p.1 as u32 + p.3 <= size.1, "{name} se sale: {p:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn code_first_swaps_canvas_and_code() {
        let (w, h) = (1600, 1000);
        for a in [Arrangement::Below, Arrangement::Side] {
            let canvas_first = boxes((w, h), 1.0, &shape(a, Fractions::default(), PANEL_WIDTH_LOGICAL));
            let code_first = boxes((w, h), 1.0, &Shape { code_first: true, ..shape(a, Fractions::default(), PANEL_WIDTH_LOGICAL) });
            // El código mide lo mismo y el lienzo también: solo cambian de sitio.
            assert_eq!((code_first.code.2, code_first.code.3), (canvas_first.code.2, canvas_first.code.3), "{a:?}");
            assert_eq!((code_first.canvas.2, code_first.canvas.3), (canvas_first.canvas.2, canvas_first.canvas.3), "{a:?}");
            assert_eq!(code_first.panel, canvas_first.panel);
            assert_eq!(code_first.toolbar, canvas_first.toolbar);
            let bar = canvas_first.toolbar.3 as i32;
            match a {
                Arrangement::Below => {
                    assert!(code_first.code.1 < code_first.canvas.1);
                    assert_eq!(code_first.code.1, bar);
                    assert_eq!(code_first.divider.unwrap().1, bar + code_first.code.3 as i32);
                }
                _ => {
                    assert!(code_first.code.0 < code_first.canvas.0);
                    assert_eq!(code_first.code.0, 0);
                    assert_eq!(code_first.divider.unwrap().0, code_first.code.2 as i32);
                }
            }
        }
        // «Solo lienzo» y «solo código» no cambian.
        for a in [Arrangement::CodeOnly, Arrangement::CanvasOnly] {
            let s = shape(a, Fractions::default(), PANEL_WIDTH_LOGICAL);
            assert_eq!(boxes((w, h), 1.0, &s), boxes((w, h), 1.0, &Shape { code_first: true, ..s }));
        }
    }

    #[test]
    fn dragging_the_divider_with_code_first_keeps_the_code_share() {
        let (w, h) = (1600, 1000);
        let s = Shape { code_first: true, ..shape(Arrangement::Side, Fractions::default(), 0.0) };
        let f = fraction_at((w, h), 1.0, &s, (f64::from(w) * 0.3, 300.0)).unwrap();
        assert!((f - 0.3).abs() < 0.01, "{f}");
        // Sin `code_first`, el mismo punto da la parte del código que queda a su derecha.
        let plain = Shape { code_first: false, ..s };
        let f = fraction_at((w, h), 1.0, &plain, (f64::from(w) * 0.3, 300.0)).unwrap();
        assert!((f - 0.7).abs() < 0.01, "{f}");
        // Abajo, con el código arriba: a un 30 % del alto de debajo de la barra.
        let below = Shape { code_first: true, ..shape(Arrangement::Below, Fractions::default(), 0.0) };
        let bar = f64::from(toolbar_px(1.0, false));
        let f = fraction_at((w, h), 1.0, &below, (10.0, bar + (f64::from(h) - bar) * 0.3)).unwrap();
        assert!((f - 0.3).abs() < 0.01, "{f}");
        // Y el divisor cae donde se soltó.
        let z = boxes((w, h), 1.0, &Shape { frac: Fractions { below: f, side: 0.45 }, ..below });
        let centre = f64::from(z.divider.unwrap().1) + f64::from(divider_px(1.0)) / 2.0;
        assert!((centre - (bar + (f64::from(h) - bar) * 0.3)).abs() <= 1.0, "centro {centre}");
    }

    #[test]
    fn the_minimum_size_never_exceeds_the_screen() {
        // 1366x768 al 100 % con la escala al 160 %: se recorta a lo que cabe.
        let m = capped_min_size(MAIN_MIN_LOGICAL, 1.6, Some((1366, 768)), 1.0);
        assert!(m.width <= 1366.0 - CHROME_LOGICAL.0 && m.height <= 768.0 - CHROME_LOGICAL.1 - BOTTOM_MARGIN_LOGICAL, "{m:?}");
        assert_eq!(m.width, 760.0 * 1.6);
        // 1920x1080 al 150 % son 1280x720 lógicos.
        let m = capped_min_size(MAIN_MIN_LOGICAL, 1.6, Some((1920, 1080)), 1.5);
        assert!(m.height <= 720.0 - CHROME_LOGICAL.1 - BOTTOM_MARGIN_LOGICAL, "{m:?}");
        // Un monitor grande: base por escala, sin recorte.
        let m = capped_min_size(MAIN_MIN_LOGICAL, 1.6, Some((3840, 2160)), 1.0);
        assert_eq!((m.width, m.height), (760.0 * 1.6, 480.0 * 1.6));
        // Sin saber la pantalla, no se recorta.
        assert_eq!(capped_min_size(PREFS_MIN_LOGICAL, 1.0, None, 1.0), min_size(PREFS_MIN_LOGICAL, 1.0));
    }

    #[test]
    fn window_theme_follows_ui_theme() {
        use tao::window::Theme;
        let with = |t: &str| Prefs { ui_theme: t.into(), ..Prefs::default() };
        assert_eq!(window_theme(&with("system")), None);
        assert_eq!(window_theme(&with("light")), Some(Theme::Light));
        assert_eq!(window_theme(&with("dark")), Some(Theme::Dark));
    }

    #[test]
    fn the_divider_is_only_where_the_window_is_not_covered_by_a_view() {
        let z = boxes((1600, 1000), 1.25, &shape(Arrangement::Below, Fractions::default(), PANEL_WIDTH_LOGICAL));
        let d = z.divider.unwrap();
        let mid = (f64::from(d.0) + 10.0, f64::from(d.1) + f64::from(d.3) / 2.0);
        assert!(inside(d, mid));
        // Un punto del lienzo o del código no es el divisor.
        assert!(!inside(d, (mid.0, f64::from(z.canvas.1) + 10.0)));
        assert!(!inside(d, (mid.0, f64::from(z.code.1) + 10.0)));
        // Y con tamaños diminutos nada se sale de la ventana ni da un desbordamiento.
        for (w, h) in [(0, 0), (10, 10), (400, 30), (30, 400)] {
            for a in [Arrangement::Below, Arrangement::Side] {
                let s = Shape { viewport: Some(375), ..shape(a, Fractions::default(), PANEL_WIDTH_LOGICAL) };
                let _ = boxes((w, h), 1.25, &s);
                let _ = boxes((w, h), 1.25, &Shape { ui: 1.6, code_first: true, ..s });
            }
        }
    }

    #[test]
    fn arrangement_names_round_trip_and_unknown_ones_are_rejected() {
        for a in [Arrangement::Below, Arrangement::Side, Arrangement::CodeOnly, Arrangement::CanvasOnly] {
            assert_eq!(Arrangement::parse(a.name()), Some(a));
        }
        assert_eq!(Arrangement::parse("diagonal"), None);
        assert!(Arrangement::Below.code_visible() && !Arrangement::CanvasOnly.code_visible());
        assert!(Arrangement::Side.canvas_visible() && !Arrangement::CodeOnly.canvas_visible());
    }

    #[test]
    fn popup_page_embeds_the_search_engine_without_breaking_out_of_its_script() {
        let page = popup_page(&Prefs::default());
        assert!(!page.contains("/*FIND_JS*/"), "marcador sin sustituir");
        assert!(page.contains("root.htmlFind"));
        // Tres bloques <script> (textos, motor de búsqueda y lógica de los menús).
        assert_eq!(page.matches("</script").count(), 3);
        // El panel ya no lleva el motor: no tiene búsqueda.
        assert!(!panel_page(&Prefs::default()).contains("htmlFind"));
    }

    /// Regresión de un bloqueo real: cada `MenuSize` que manda el menú provoca una actualización de
    /// estado hacia él; si esa actualización lo redibuja y vuelve a avisar, el bucle no termina nunca
    /// y la aplicación deja de responder. Se comprobó simulándolo en un navegador; aquí se vigila
    /// que las dos cortafuegos del código siguen en su sitio.
    #[test]
    fn the_menu_never_answers_a_state_update_with_a_size_report_that_changes_nothing() {
        // 1) Solo avisa del tamaño cuando cambia de verdad…
        assert!(POPUP_HTML_SRC.contains("if (key === lastReported) return;"));
        // 2) …y reinicia ese recuerdo al abrir un menú (Rust olvida el tamaño al abrirlo).
        assert!(POPUP_HTML_SRC.contains("lastReported = '';"));
        // 3) Y la actualización de estado no redibuja los snippets si nada cambió para ellos.
        assert!(POPUP_HTML_SRC.contains("const changed = canSave !== lastCanSave;"));
        // Dentro de `update` no hay ninguna llamada directa a redibujar sin condición.
        let update = POPUP_HTML_SRC.split("update(s) {").nth(1).expect("update");
        let update = update.split("snippets(list) {").next().unwrap();
        assert!(update.matches("renderSnippets()").count() == 1 && update.contains("changed &&"));
    }

    fn mine(name: &str, html: &str, folder: &str, after: &str) -> snippets::Snippet {
        snippets::Snippet { name: name.into(), html: html.into(), folder: folder.into(), after: after.into(), ..Default::default() }
    }

    #[test]
    fn the_snippet_menu_gets_folders_items_and_a_short_preview() {
        let long = format!("<p>{}</p>", "x".repeat(600));
        let list = vec![
            snippets::Snippet { description: "Resalta".into(), ..mine("Aviso", "<strong>", "Propios", "</strong>") },
            mine("Nota", "/* nota */", "", ""),
            mine("Largo", &long, "Propios", ""),
            mine("Otra cosa", "<hr>", "Archivo", ""),
        ];
        let menu = snippet_menu(&list);
        // Carpetas: las diez de serie en su orden, con su nombre traducido; luego las del usuario
        // («Mis snippets», la vacía, primero; las demás por orden alfabético), sin repetir.
        let folders = menu["folders"].as_array().unwrap();
        let ids: Vec<&str> = folders.iter().map(|f| f["id"].as_str().unwrap()).collect();
        assert_eq!(&ids[..10], pieces::SNIPPET_FOLDERS);
        assert_eq!(&ids[10..], ["", "Archivo", "Propios"]);
        assert_eq!(folders[2]["name"], pieces::group_name("snip_effects"));
        assert_eq!(folders[10]["name"], t("menu.snippets.mine"));
        assert_eq!(folders[12]["name"], "Propios");
        // Los de serie: los 69 de las diez carpetas, con descripción, tipo y vista previa.
        let items = menu["items"].as_array().unwrap();
        let built_in: Vec<_> = items.iter().filter(|m| m["builtin"] == true).collect();
        assert_eq!(built_in.len(), 69);
        let shadow = built_in.iter().find(|m| m["key"] == "snip_effects.box_shadow").unwrap();
        let p = pieces::find("snip_effects.box_shadow").unwrap();
        assert_eq!(shadow["name"], pieces::name(p));
        assert_eq!(shadow["desc"], pieces::desc(p).unwrap());
        assert_eq!(shadow["folder"], "snip_effects");
        assert_eq!(shadow["kind"], "code");
        assert!(shadow["preview"].as_str().unwrap().contains("box-shadow"));
        let card = built_in.iter().find(|m| m["key"] == "snip_temiktli.card").unwrap();
        assert_eq!((card["kind"].as_str(), card["folder"].as_str()), (Some("html"), Some("snip_temiktli")));
        // Los propios, por `user:<n>`, con su carpeta; su tipo sale de si tienen elementos.
        let user: Vec<_> = items.iter().filter(|m| m["builtin"] == false).collect();
        assert_eq!(user.len(), 4);
        assert_eq!(
            *user[0],
            serde_json::json!({ "key": "user:0", "name": "Aviso", "desc": "Resalta", "folder": "Propios", "kind": "html",
                                "preview": "<strong></strong>", "builtin": false })
        );
        assert_eq!((user[1]["kind"].as_str(), user[1]["folder"].as_str(), user[1]["desc"].as_str()), (Some("code"), Some(""), Some("")));
        // La vista previa se recorta a 400 caracteres.
        let cut = user[2]["preview"].as_str().unwrap();
        assert_eq!(cut.chars().count(), 400);
        assert!(cut.starts_with("<p>xxx") && cut.ends_with('…'));
        // La página usa justo esos campos y mensajes.
        for field in ["s.builtin", "s.name", "s.key", "s.desc", "s.folder", "s.kind", "s.preview", "c.folders", "c.items"] {
            assert!(POPUP_HTML_SRC.contains(field), "{field}");
        }
        for msg in ["SaveSnippet", "InsertPiece", "DeleteSnippet", "SaveUserSnippet", "SnippetDraft"] {
            assert!(POPUP_HTML_SRC.contains(&format!("type: '{msg}'")), "{msg}");
        }
        for f in ["snippetDraft(d) {", "snippetSaved(key) {", "snippetError(text) {"] {
            assert!(POPUP_HTML_SRC.contains(f), "{f}");
        }
        // El filtro tiene su etiqueta, y el tipo es un grupo de botones de radio.
        assert!(POPUP_HTML_SRC.contains("htmlFor: 'snip-filter'") && POPUP_HTML_SRC.contains("type: 'radio'"));
        assert!(POPUP_HTML_SRC.contains("wireSubmenus('m-snippets')"));
        // La vista de código responde con lo seleccionado.
        assert!(CODE_HTML.contains("selectedText() {") && CODE_HTML.contains("type: 'DraftText'"));
        assert!(!POPUP_HTML_SRC.contains("InsertSnippet"));
        assert_eq!(user_index("user:1"), Some(1));
        assert_eq!(user_index("user:x"), None);
        assert_eq!(user_index("snip_temiktli.card"), None);
    }

    #[test]
    fn a_user_snippet_is_added_edited_in_place_and_names_do_not_repeat() {
        let mut list = vec![mine("Aviso", "<b>", "Propios", "</b>")];
        // Nuevo: al final; su número es el de su `user:<n>`.
        assert_eq!(store_user_snippet(&mut list, None, mine("Nota", "<hr>", "", "")), Ok(1));
        assert_eq!(list.len(), 2);
        // Editar cambia ese, sin moverlo (aunque se cambie de carpeta).
        assert_eq!(store_user_snippet(&mut list, Some(0), mine("Aviso", "<b>", "Otra", "</b>")), Ok(0));
        assert_eq!((list[0].folder.as_str(), list.len()), ("Otra", 2));
        // Un nombre que ya tiene otro de los propios no vale (sin mirar mayúsculas)…
        assert!(store_user_snippet(&mut list, None, mine("NOTA", "<p>", "", "")).is_err());
        assert!(store_user_snippet(&mut list, Some(0), mine("nota", "<p>", "", "")).is_err());
        // …pero el que se edita puede quedarse con el suyo.
        assert!(store_user_snippet(&mut list, Some(1), mine("nota", "<p>", "", "")).is_ok());
        // Uno que no existe no se edita; y hay un tope.
        assert!(store_user_snippet(&mut list, Some(9), mine("Z", "<p>", "", "")).is_err());
        let mut full: Vec<_> = (0..snippets::MAX_SNIPPETS).map(|i| mine(&format!("s{i}"), "<p>", "", "")).collect();
        assert!(store_user_snippet(&mut full, None, mine("uno más", "<p>", "", "")).is_err());
        assert!(store_user_snippet(&mut full, Some(3), mine("s3", "<hr>", "", "")).is_ok());
    }

    #[test]
    fn a_user_wrap_snippet_is_html_even_with_only_comments() {
        // Como las piezas de serie: uno que envuelve (`after` no vacío) va también al lienzo.
        assert_eq!(kind_name(user_kind(&mine("C", "<!-- a -->", "", "<!-- b -->"))), "html");
        assert_eq!(kind_name(user_kind(&mine("N", "/* nota */", "", ""))), "code");
        assert_eq!(kind_name(user_kind(&mine("P", "<hr>", "", ""))), "html");
    }

    #[test]
    fn saving_the_selection_replaces_a_plain_own_snippet_but_not_a_wrap() {
        let mut list = vec![
            snippets::Snippet { description: "Raya".into(), ..mine("Linea", "<hr>", "Propios", "") },
            mine("Aviso", "<b>", "", "</b>"),
        ];
        // Con el nombre de uno sencillo lo sustituye: código nuevo, carpeta y descripción intactas.
        assert_eq!(selection_as_snippet(&mut list, "linea", "<p>x</p>".into()), Ok(true));
        assert_eq!(
            (list[0].name.as_str(), list[0].html.as_str(), list[0].folder.as_str(), list[0].description.as_str()),
            ("Linea", "<p>x</p>", "Propios", "Raya")
        );
        // Con el de uno que envuelve se niega, con su aviso, y no toca nada.
        assert_eq!(selection_as_snippet(&mut list, "AVISO", "<p>y</p>".into()), Err(t!("status.snippet_wrap_taken", name = "AVISO")));
        assert_eq!((list[1].html.as_str(), list[1].after.as_str()), ("<b>", "</b>"));
        // Un nombre nuevo va al final; y hay un tope.
        assert_eq!(selection_as_snippet(&mut list, "Nuevo", "<i>z</i>".into()), Ok(false));
        assert_eq!(list.len(), 3);
        let mut full: Vec<_> = (0..snippets::MAX_SNIPPETS).map(|i| mine(&format!("s{i}"), "<p>", "", "")).collect();
        assert!(selection_as_snippet(&mut full, "uno más", "<p>".into()).is_err());
        assert_eq!(selection_as_snippet(&mut full, "s3", "<hr>".into()), Ok(true));
    }

    #[test]
    fn snippet_names_are_compared_the_same_way_for_non_ascii_letters() {
        // «Línea» y «LÍNEA» son el mismo nombre, por las dos vías (guardar y guardar la selección).
        let mut list = vec![mine("Línea", "<hr>", "", "")];
        assert!(store_user_snippet(&mut list, None, mine("LÍNEA", "<p>", "", "")).is_err());
        assert_eq!(selection_as_snippet(&mut list, "LÍNEA", "<p>x</p>".into()), Ok(true));
        assert_eq!((list.len(), list[0].html.as_str()), (1, "<p>x</p>"));
    }

    #[test]
    fn the_snippet_menu_has_its_fallbacks_and_keyboard_returns() {
        // «Nuevo» abre el editor vacío si la vista de código no responde con lo seleccionado.
        assert!(POPUP_HTML_SRC.contains("openEditor({ before: '' })"));
        // Flecha arriba desde el primer fragmento vuelve al filtro.
        assert!(POPUP_HTML_SRC.contains("e.key === 'ArrowUp' && i === 0 && current === 'snippets'"));
        // Las marcas combinantes de `fold` se escriben con escapes, no literales.
        assert!(POPUP_HTML_SRC.contains(r"replace(/[\u0300-\u036f]/g, '')"));
        assert!(!POPUP_HTML_SRC.contains('\u{300}') && !POPUP_HTML_SRC.contains('\u{36f}'));
        // La vista de código avisa de lo insertado, con el nombre de la pieza.
        assert!(CODE_HTML.contains("type: 'PieceInserted', name: piece.name"));
    }

    #[test]
    fn user_folders_that_differ_only_in_case_are_one() {
        let list = vec![mine("a", "<hr>", "Propios", ""), mine("b", "<hr>", "propios", ""), mine("c", "<hr>", "Propios", "")];
        let menu = snippet_menu(&list);
        let ids: Vec<&str> = menu["folders"].as_array().unwrap().iter().map(|f| f["id"].as_str().unwrap()).collect();
        assert_eq!(&ids[10..], ["Propios"]);
        // Los tres van a esa carpeta, con la primera forma en que se escribió.
        let items = menu["items"].as_array().unwrap();
        let user: Vec<&str> = items.iter().filter(|m| m["builtin"] == false).map(|m| m["folder"].as_str().unwrap()).collect();
        assert_eq!(user, ["Propios", "Propios", "Propios"]);
    }

    #[test]
    fn a_repeated_focus_changes_nothing() {
        // Solo un cambio de vista cuenta (y empuja el estado); el mismo foco otra vez, no.
        assert_eq!(focus_change("canvas", "code"), Some("code"));
        assert_eq!(focus_change("code", "canvas"), Some("canvas"));
        assert_eq!(focus_change("canvas", "canvas"), None);
        assert_eq!(focus_change("code", "code"), None);
        assert_eq!(focus_change("code", "otra"), None);
        // La vista de código avisa al recibir el foco la ventana entera (pestañas, buscar), no
        // solo el área de texto.
        assert!(CODE_HTML.contains("window.addEventListener('focus', () => send({ type: 'Focus', view: 'code' }))"));
    }

    #[test]
    fn a_date_is_formatted_per_language() {
        assert_eq!(format_date("2026-12-09", "{d}/{m}/{y}").as_deref(), Some("09/12/2026"));
        assert_eq!(format_date("2026-12-09", "{d}.{m}.{y}").as_deref(), Some("09.12.2026"));
        assert_eq!(format_date("2026-12-09", "{y}-{m}-{d}").as_deref(), Some("2026-12-09"));
        assert_eq!(format_date("2028-02-29", "{d}/{m}/{y}").as_deref(), Some("29/02/2028"));
        for bad in ["2026-13-01", "2026-02-29", "2026-04-31", "2026-00-10", "2026-12-00", "26-12-09", "2026/12/09", "", "2026-12-9x"] {
            assert_eq!(format_date(bad, "{d}/{m}/{y}"), None, "{bad}");
        }
        // Cada idioma tiene su patrón, y los tres trozos están en él.
        for (_, json) in i18n::LANGUAGES {
            let d = i18n::Dict::parse(json).unwrap();
            let p = d.get("content.date_format").unwrap_or_else(|| panic!("{}: sin content.date_format", d.code()));
            assert!(format_date("2026-12-09", p).is_some_and(|s| s.contains("09") && s.contains("12") && s.contains("2026")));
        }
    }

    #[test]
    fn where_to_insert_follows_layout_and_focus() {
        assert_eq!(insert_where(Arrangement::CodeOnly, "canvas"), "code");
        assert_eq!(insert_where(Arrangement::CanvasOnly, "code"), "canvas");
        for a in [Arrangement::Below, Arrangement::Side] {
            assert_eq!(insert_where(a, "code"), "code");
            assert_eq!(insert_where(a, "canvas"), "canvas");
            assert_eq!(insert_where(a, "otra"), "canvas");
        }
    }

    #[test]
    fn favorites_read_from_the_config_lose_repeats_and_unknown_ones() {
        let read = |v: &[&str]| clean_favorites(v.iter().map(|s| s.to_string()).collect());
        assert_eq!(read(&["tag.p", "form.email", "tag.p", "nada.nada", "form.email"]), ["tag.p", "form.email"]);
        assert!(read(&[]).is_empty());
    }

    #[test]
    fn catalog_json_drops_unknown_favorites() {
        let favs: Vec<String> = ["html.div", "tag.p", "no.existe", "tag.zzz"].map(String::from).to_vec();
        let c = catalog_json(&favs, Some("form"));
        assert_eq!(c["favorites"], serde_json::json!(["html.div", "tag.p"]));
        assert_eq!(c["category"], "form");
        // Una categoría desconocida (o ninguna) vuelve a Comunes; Favoritos y los grupos valen.
        assert_eq!(catalog_json(&favs, Some("nada"))["category"], "common");
        assert_eq!(catalog_json(&favs, None)["category"], "common");
        assert_eq!(catalog_json(&favs, Some("favorites"))["category"], "favorites");
        // Los grupos del catálogo, en su orden, con su nombre traducido.
        let groups = c["groups"].as_array().unwrap();
        let ids: Vec<&str> = groups.iter().map(|g| g["id"].as_str().unwrap()).collect();
        assert_eq!(ids, pieces::CATALOG_GROUPS);
        assert_eq!(groups[1]["name"], pieces::group_name("form"));
        // Solo las piezas del catálogo (no los fragmentos), con su tipo y su descripción.
        let list = c["pieces"].as_array().unwrap();
        assert_eq!(list.len(), 127);
        let get = |id: &str| list.iter().find(|p| p["id"] == id).unwrap_or_else(|| panic!("{id}")).clone();
        let email = get("form.email");
        assert_eq!(email["group"], "form");
        assert_eq!(email["kind"], "html");
        assert_eq!(email["name"], pieces::name(pieces::find("form.email").unwrap()));
        assert!(email["desc"].is_null());
        assert_eq!(get("php.echo")["kind"], "code");
        assert_eq!(get("html.viewport")["kind"], "head");
        let region = get("templates.editable");
        assert_eq!(region["kind"], "region");
        assert!(region["desc"].is_string());
        assert!(!list.iter().any(|p| p["id"].as_str().unwrap().starts_with("snip_")));
    }

    #[test]
    fn a_favorite_is_added_once_removed_and_only_if_it_exists() {
        let none: Vec<String> = Vec::new();
        let one = toggle_favorite(&none, "form.email", true);
        assert_eq!(one, ["form.email"]);
        assert_eq!(toggle_favorite(&one, "form.email", true), one);
        let two = toggle_favorite(&one, "tag.p", true);
        assert_eq!(two, ["form.email", "tag.p"]);
        assert_eq!(toggle_favorite(&two, "form.email", false), ["tag.p"]);
        assert_eq!(toggle_favorite(&two, "no.existe", true), two);
        assert_eq!(toggle_favorite(&two, "tag.zzz", true), two);
        assert_eq!(toggle_favorite(&two, "snip_temiktli.card", true), two);
        assert!(valid_category("common") && valid_category("favorites") && valid_category("php"));
        assert!(!valid_category("snip_css") && !valid_category(""));
    }

    #[test]
    fn the_panel_speaks_the_tree_and_history_messages() {
        for msg in ["SetDomOpen", "TreeAction", "TreeDragOver", "HistoryGoTo", "MoveElement", "DragEnd"] {
            assert!(PANEL_HTML_SRC.contains(&format!("'{msg}'")), "{msg}");
        }
        assert!(PANEL_HTML_SRC.contains("dropState("));
    }

    #[test]
    fn history_moves_count_steps_to_undo_or_redo() {
        assert_eq!(history_moves(5, 2, 0), Some((true, 3)));
        assert_eq!(history_moves(2, 4, 3), Some((false, 2)));
        assert_eq!(history_moves(2, 5, 3), Some((false, 3)));
        assert_eq!(history_moves(2, 6, 3), None);
        assert_eq!(history_moves(3, 3, 0), None);
        assert_eq!(history_moves(3, 0, 0), Some((true, 3)));
    }

    #[test]
    fn the_insert_panel_speaks_the_catalog_messages() {
        for msg in ["SetFavorite", "SetInsertCategory", "InsertPiece", "MakeRegion", "Insert"] {
            assert!(PANEL_HTML_SRC.contains(&format!("type: '{msg}'")), "{msg}");
        }
        assert!(PANEL_HTML_SRC.contains("catalog(c) {"));
        assert!(PANEL_HTML_SRC.contains("<select id=\"insert-cat\"") && PANEL_HTML_SRC.contains("for=\"insert-cat\""));
        assert!(PANEL_HTML_SRC.contains("aria-pressed"));
    }

    #[test]
    fn a_piece_is_ready_with_its_caret_its_date_and_literal_bars_in_snippets() {
        // Catálogo: la marca sale del texto y queda como posición (UTF-16) en su parte.
        let r = ready_piece("html.hyperlink", &[], "2026-12-09", "{d}/{m}/{y}").unwrap();
        assert_eq!((r.before.as_str(), r.after.as_str()), ("<a href=\"\">", "</a>"));
        assert_eq!(r.caret, Some(("before", 9)));
        assert_eq!(r.kind, pieces::Kind::Html);
        let r = ready_piece("html.section", &[], "2026-12-09", "{d}/{m}/{y}").unwrap();
        assert_eq!((r.before.as_str(), r.after.as_str(), r.caret), ("<section>", "</section>", Some(("after", 0))));
        // La fecha, con el formato del idioma; si la de hoy no se entiende, no se inserta.
        let r = ready_piece("html.date", &[], "2026-12-09", "{d}.{m}.{y}").unwrap();
        assert_eq!((r.before.as_str(), r.caret), ("09.12.2026", None));
        assert_eq!(ready_piece("html.date", &[], "hoy", "{d}/{m}/{y}").err(), Some(PieceError::BadDate));
        // Las piezas sin fecha no la necesitan.
        assert!(ready_piece("html.hr", &[], "", "{d}/{m}/{y}").is_ok());
        // Los fragmentos de serie no tienen marcas: su `|` es código.
        let r = ready_piece("snip_js.cookies", &[], "2026-12-09", "{d}/{m}/{y}").unwrap();
        assert!(r.before.contains("(^|;)") && r.caret.is_none());
        // Los propios: su HTML tal cual; sin elementos son código.
        let list = vec![
            mine("Tarjeta", "<p>a|b {date}</p>", "", ""),
            mine("Nota", "<!-- nota -->", "", ""),
            mine("Aviso", "<strong>", "Propios", "</strong>"),
        ];
        let r = ready_piece("user:0", &list, "2026-12-09", "{d}/{m}/{y}").unwrap();
        assert_eq!((r.name.as_str(), r.before.as_str(), r.after.as_str(), r.caret, r.kind), ("Tarjeta", "<p>a|b {date}</p>", "", None, pieces::Kind::Html));
        assert_eq!(ready_piece("user:1", &list, "x", "{d}/{m}/{y}").unwrap().kind, pieces::Kind::Code);
        // Uno que envuelve trae sus dos partes; sus elementos se cuentan con las dos juntas.
        let r = ready_piece("user:2", &list, "x", "").unwrap();
        assert_eq!((r.before.as_str(), r.after.as_str(), r.caret, r.kind), ("<strong>", "</strong>", None, pieces::Kind::Html));
        assert_eq!(ready_piece("user:3", &list, "x", "").err(), Some(PieceError::Unknown));
        assert_eq!(ready_piece("no.existe", &list, "x", "").err(), Some(PieceError::Unknown));
        // En el lienzo, el propio que envuelve rodea el elemento seleccionado, como los de serie.
        let d = Document::parse(PIECE_PAGE);
        let Ok(TreePlan::Wrapped { html, .. }) = plan_in_tree(&d, Some(by_id(&d, "p")), &r) else {
            panic!("no envolvió");
        };
        assert!(html.contains("<strong><p id=\"p\">Texto</p></strong>"), "{html}");
    }

    const PIECE_PAGE: &str = "<!DOCTYPE html><html lang=\"es\"><head><meta charset=\"utf-8\">\
                              <title>T</title></head>\
                              <body><main><h2>Hola</h2><p id=\"p\">Texto</p></main></body></html>";

    fn piece(id: &str) -> ReadyPiece {
        ready_piece(id, &[], "2026-12-09", "{d}/{m}/{y}").unwrap()
    }

    fn by_id(d: &Document, id: &str) -> NodeId {
        (1..200).find(|&n| d.attr(n, "id").as_deref() == Some(id)).unwrap()
    }

    #[test]
    fn wrapping_in_the_canvas_keeps_the_file_and_selects_the_wrapped_element() {
        let d = Document::parse(PIECE_PAGE);
        let p = by_id(&d, "p");
        let Ok(TreePlan::Wrapped { html, key }) = plan_in_tree(&d, Some(p), &piece("html.section")) else {
            panic!("no envolvió");
        };
        assert!(html.contains("<section><p id=\"p\">Texto</p></section>"), "{html}");
        let after = Document::parse(&html);
        assert!(matches!(after.to_saved_html().mode, SaveMode::Preserved));
        // La selección queda en el elemento envuelto (el <p>), no en lo que lo envuelve.
        let sel = after.node_at_key(&key.unwrap()).unwrap();
        assert_eq!((after.tag(sel).as_deref(), after.attr(sel, "id").as_deref()), (Some("p"), Some("p")));

        // Con un envoltorio de varias capas sin elementos delante (solo comentarios), igual.
        let Ok(TreePlan::Wrapped { html, key }) = plan_in_tree(&d, Some(p), &piece("templates.optional")) else {
            panic!("no envolvió");
        };
        let after = Document::parse(&html);
        assert!(matches!(after.to_saved_html().mode, SaveMode::Preserved));
        assert_eq!(after.attr(after.node_at_key(&key.unwrap()).unwrap(), "id").as_deref(), Some("p"));
    }

    #[test]
    fn a_wrapping_piece_without_elements_needs_a_selection() {
        let d = Document::parse(PIECE_PAGE);
        let optional = piece("templates.optional");
        let warning = t!("status.piece_needs_selection", name = optional.name);
        assert_eq!(plan_in_tree(&d, None, &optional).err(), Some(warning.clone()));
        // El <body> no se envuelve: cuenta como no tener selección.
        assert_eq!(plan_in_tree(&d, d.find_tag("body"), &optional).err(), Some(warning));
        // Una que envuelve y sí tiene elementos va como bloque al final del cuerpo.
        let body = d.find_tag("body").unwrap();
        assert!(matches!(plan_in_tree(&d, None, &piece("html.section")),
            Ok(TreePlan::Paste { target, ref fragment, elements: 1 }) if target == body && fragment == "<section></section>"));
    }

    #[test]
    fn a_head_piece_goes_into_the_head_and_keeps_the_file() {
        let d = Document::parse(PIECE_PAGE);
        let html = head_with_piece(&d, &piece("html.keywords")).unwrap();
        let at = html.find("<meta name=\"keywords\" content=\"\">").expect("sin meta");
        assert!(at < html.find("</head>").unwrap());
        assert!(matches!(Document::parse(&html).to_saved_html().mode, SaveMode::Preserved));
        // Sin <head> escrito no hay dónde ponerla: se dice.
        assert!(head_with_piece(&Document::parse("<p>x</p>"), &piece("html.keywords")).is_err());
    }

    #[test]
    fn the_edit_menu_has_the_html_cleanup_command_wired_to_rust() {
        assert!(POPUP_HTML_SRC.contains("id=\"cleanhtml\"") && POPUP_HTML_SRC.contains("data-msg=\"CleanHtml\""));
        let m: FromWebview = serde_json::from_str(r#"{"type":"CleanHtml"}"#).unwrap();
        assert!(matches!(m, FromWebview::CleanHtml));
    }

    #[test]
    fn the_edit_menu_has_the_indent_and_minify_commands_wired_to_rust() {
        for (id, msg) in [("indenthtml", "IndentHtml"), ("minifyhtml", "MinifyHtml")] {
            assert!(POPUP_HTML_SRC.contains(&format!("id=\"{id}\"")), "{id}");
            assert!(POPUP_HTML_SRC.contains(&format!("data-msg=\"{msg}\"")), "{msg}");
        }
        // Van en el menú Edición (reescriben el documento; Revisión solo comprueba), debajo de
        // «Limpiar HTML (Word)».
        let at = |s: &str| POPUP_HTML_SRC.find(s).unwrap_or_else(|| panic!("falta {s}"));
        assert!(at("id=\"cleanhtml\"") < at("id=\"indenthtml\"") && at("id=\"indenthtml\"") < at("id=\"minifyhtml\""));
        assert!(at("id=\"m-edit\"") < at("id=\"cleanhtml\"") && at("id=\"minifyhtml\"") < at("id=\"m-tags\""));
    }

    #[test]
    fn size_summary_shows_the_saving() {
        // En inglés el decimal es un punto; en español, `$meta.decimal_separator` lo vuelve coma.
        assert_eq!(size_summary(2048, 1024), "2.0 KB → 1.0 KB (-50 %)");
        assert_eq!(size_summary(900, 600), "900 B → 600 B (-33 %)");
        assert_eq!(size_summary(1000, 1000), "1000 B → 1000 B (no change)");
        assert_eq!(size_summary(0, 0), "0 B → 0 B (no change)");
        assert!(size_summary(100, 150).contains("+50 %"));
    }

    #[test]
    fn set_prefs_sanitizes_saves_and_moves_the_layout() {
        let shown = || (Arrangement::Below, Fractions::default());
        let path = std::env::temp_dir().join(format!("temiktli-prefs-{}", std::process::id())).join("config.json");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
        // El idioma ya guardado no se pierde al guardar las preferencias.
        config::save(&path, &config::Config { language: Some("es".into()), ..Default::default() }).unwrap();
        let sent = serde_json::json!({ "layout": "side", "split_side": 0.6, "tab_size": 0 });
        let (prefs, arrangement, fractions) = apply_prefs(shown(), Prefs::from_value(&sent));
        assert_eq!(arrangement, Some(Arrangement::Side));
        assert_eq!(fractions.map(|f| f.side), Some(0.6));
        assert_eq!(fractions.map(|f| f.below), Some(0.38));
        assert_eq!(prefs.tab_size, 2);
        store_prefs(&path, &prefs).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"side\"") && text.contains("0.6"), "{text}");
        let cfg = config::load(&path);
        assert_eq!(cfg.prefs, prefs);
        assert_eq!(cfg.language.as_deref(), Some("es"));
        // Sin cambios de disposición ni de divisores, no se mueve nada.
        let now = (Arrangement::Side, Fractions { below: 0.38, side: 0.6 });
        let (_, a, f) = apply_prefs(now, Prefs { tab_size: 4, ..prefs.clone() });
        assert!(a.is_none() && f.is_none());
        // Se compara con la disposición que se ve, no con la guardada: «below» llega con «solo lienzo».
        let (_, a, _) = apply_prefs((Arrangement::CanvasOnly, Fractions::default()), Prefs::default());
        assert_eq!(a, Some(Arrangement::Below));
        // Un conjunto que no pasó por `from_value` también se sanea.
        let (p, _, _) = apply_prefs(shown(), Prefs { tab_size: 0, layout: "x".into(), ..Prefs::default() });
        assert_eq!((p.tab_size, p.layout.as_str()), (2, "below"));
    }

    #[test]
    fn legacy_prefs_only_fill_what_is_missing() {
        let mut p = Prefs { wrap: Some(false), ..Prefs::default() };
        assert!(merge_legacy(&mut p, Some(true), Some(false)));
        assert_eq!(p.wrap, Some(false), "lo ya guardado no se pisa");
        assert_eq!(p.review_on_save, Some(false), "lo que faltaba se rellena");
        assert!(!merge_legacy(&mut p, Some(true), Some(true)));
        assert_eq!(p.review_on_save, Some(false));
        // Si no llega nada, se queda sin migrar.
        let mut q = Prefs::default();
        assert!(!merge_legacy(&mut q, None, None));
        assert_eq!((q.wrap, q.review_on_save), (None, None));
    }

    #[test]
    fn the_preferences_window_has_its_sections_and_controls() {
        // Forma A: la lista de secciones (un tablist vertical) y un tabpanel por sección.
        assert!(PREFS_HTML_SRC.contains(r#"<nav id="prefs-sections" role="tablist" aria-orientation="vertical">"#));
        for section in ["general", "code", "css", "view", "panels", "shortcuts"] {
            assert!(PREFS_HTML_SRC.contains(&format!(r#"data-section="{section}""#)), "{section}");
        }
        assert_eq!(PREFS_HTML_SRC.matches(r#"role="tab""#).count(), 6);
        assert_eq!(PREFS_HTML_SRC.matches(r#"role="tabpanel""#).count(), 6);
        // Un control por cada preferencia; la disposición, las secciones ocultas y los atajos van aparte.
        let fields = serde_json::to_value(Prefs::default()).unwrap();
        for field in fields.as_object().unwrap().keys() {
            if ["layout", "hidden_sections", "shortcuts", "code_colors"].contains(&field.as_str()) {
                continue;
            }
            assert!(PREFS_HTML_SRC.contains(&format!(r#"data-pref="{field}""#)), "falta el control de {field}");
        }
        for value in ["below", "side"] {
            assert!(PREFS_HTML_SRC.contains(&format!(r#"data-value="{value}""#)), "{value}");
        }
        for section in temiktli_core::prefs::SECTIONS {
            assert!(PREFS_HTML_SRC.contains(&format!(r#"data-section-toggle="{section}""#)), "{section}");
        }
        for msg in ["SetPrefs", "ResetPrefs", "ClosePreferences"] {
            assert!(PREFS_HTML_SRC.contains(&format!("type: '{msg}'")), "{msg}");
        }
        // Restablecer pide confirmación en la propia página, no con un diálogo del navegador.
        assert!(PREFS_HTML_SRC.contains(r#"id="prefs-reset""#) && !PREFS_HTML_SRC.contains("confirm("));
        assert!(PREFS_HTML_SRC.contains("window.__prefs") && PREFS_HTML_SRC.contains("update(data)"));
        // Lo que recibe: las preferencias, si hay dónde guardarlas y el idioma.
        let json: serde_json::Value = serde_json::from_str(&prefs_window_json(&Prefs::default(), false, "es", false)).unwrap();
        assert_eq!(json["prefs"]["tab_size"], 2);
        assert_eq!(json["storage"], false);
        assert_eq!(json["language"], "es");
        assert_eq!(json["languages_dir"], false, "sin carpeta de datos no hay carpeta de idiomas");
        assert!(json["accent_colors"].is_null(), "sin acento no hay aviso");
        // Idiomas de archivo: los dos botones, el diálogo de la plantilla (en la página) y su aviso.
        for needle in [
            r#"id="prefs-template""#, r#"id="template-name""#, r#"id="template-code""#, r#"id="open-languages""#,
            "type: 'CreateLanguageTemplate'", "type: 'OpenLanguagesFolder'", "notice(text, kind)", "prefs.languages_no_storage",
            "data.languages_dir",
        ] {
            assert!(PREFS_HTML_SRC.contains(needle), "{needle}");
        }
        // Un acento que se lee tal cual no avisa; uno corregido manda los dos colores que se usan.
        let with = |a: &str| -> serde_json::Value {
            let p = Prefs { accent: Some(a.into()), ..Prefs::default() };
            serde_json::from_str(&prefs_window_json(&p, true, "es", true)).unwrap()
        };
        assert!(with("#0968c6")["accent_colors"].is_null());
        let shown = &with("#ffff00")["accent_colors"];
        assert!(shown["light"].as_str().is_some_and(|c| c != "#ffff00") && shown["dark"] == "#ffff00");
        assert!(PREFS_HTML_SRC.contains("data.storage") && PREFS_HTML_SRC.contains("prefs.no_storage"));
        // Archivo → Preferencias… abre la ventana.
        assert!(POPUP_HTML_SRC.contains(r#"data-msg="OpenPreferences""#));
    }

    #[test]
    fn a_missing_saved_language_is_resolved_as_none() {
        let available = |c: &str| c == "es" || c == "eo";
        assert_eq!(startup_language(Some("eo"), available), (Some("eo".to_string()), false));
        assert_eq!(startup_language(Some("xx"), available), (None, true), "el idioma guardado ya no existe");
        assert_eq!(startup_language(Some("system"), available), (Some("system".to_string()), false));
        assert_eq!(startup_language(Some(" "), available), (Some(" ".to_string()), false), "un valor vacío no es un idioma que falte");
        assert_eq!(startup_language(None, available), (None, false));
    }

    #[test]
    fn the_language_startup_notice_names_the_language_in_use() {
        let notice = language_startup_notice(&[], Some(("eo", "English")));
        assert!(notice.contains("eo") && notice.contains("English"), "{notice}");
        assert_eq!(language_startup_notice(&[], None), "");
        let both = language_startup_notice(&["x.json".to_string()], Some(("eo", "English")));
        assert!(both.contains("x.json") && both.contains("English"), "{both}");
    }

    #[test]
    fn the_template_is_not_written_over_an_existing_file() {
        let dir = std::env::temp_dir().join(format!("temiktli-template-{}", std::process::id())).join("languages");
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
        // La carpeta no existe: se crea.
        let TemplateOutcome::Written(path) = write_language_template(&dir, "eo", "Esperanto") else { panic!("no se escribió") };
        assert_eq!(path, dir.join("eo.json"));
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("\"Esperanto\"") && written.contains("\"menu\""));
        // Ya existe (aunque el usuario lo haya cambiado): no se toca.
        std::fs::write(&path, "mío").unwrap();
        assert!(matches!(write_language_template(&dir, "eo", "Otro"), TemplateOutcome::Exists(p) if p == path));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "mío");
        // Códigos que no valen: no se escribe nada.
        for bad in ["", "no vale!", "../x", "system", "SYSTEM", "CON", "nul", "Com1", "a-muy-largo-a-muy-largo-x"] {
            assert!(matches!(write_language_template(&dir, bad, "X"), TemplateOutcome::BadCode), "{bad}");
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn changes_made_outside_the_window_reach_it() {
        // Lo que recibe la ventana tras cambiar la disposición, el divisor o `autorev` fuera de ella.
        let shown = |p: &Prefs| -> serde_json::Value { serde_json::from_str(&prefs_window_json(p, true, "system", true)).unwrap() };
        let mut p = Prefs::default();
        assert!(note_pref(&mut p, PrefChange::Layout(Arrangement::Side)));
        assert_eq!(shown(&p)["prefs"]["layout"], "side");
        assert!(!note_pref(&mut p, PrefChange::Layout(Arrangement::Side)), "sin cambio no se guarda");
        assert!(note_pref(&mut p, PrefChange::Split(Fractions { below: 0.38, side: 0.6 })));
        assert_eq!(shown(&p)["prefs"]["split_side"], 0.6);
        assert!(!note_pref(&mut p, PrefChange::Split(Fractions { below: 0.38, side: 0.6 })));
        assert!(note_pref(&mut p, PrefChange::AutoReview(false)));
        assert_eq!(shown(&p)["prefs"]["review_on_save"], false);
        // Sin migrar (`None`) también se fija aunque valga lo mismo: así no se vuelve a migrar.
        let mut q = Prefs::default();
        assert!(note_pref(&mut q, PrefChange::AutoReview(true)));
        assert_eq!(q.review_on_save, Some(true));
        // Todo guardado de preferencias las reparte, y esos tres caminos pasan por `note_pref`.
        let src = include_str!("main.rs");
        let save = src.split("fn save_prefs(&mut self) {").nth(1).unwrap().split("\n    }\n").next().unwrap();
        assert!(save.contains("self.push_prefs();"), "save_prefs no reparte");
        for call in ["PrefChange::Layout(a)", "PrefChange::Split(self.fractions)", "PrefChange::AutoReview(on)"] {
            assert!(src.contains(&format!("self.note_pref({call})")), "{call}");
        }
    }

    #[test]
    fn a_save_problem_is_warned_once_per_session() {
        let mut warned = false;
        assert!(first_warning(&mut warned));
        assert!(!first_warning(&mut warned) && !first_warning(&mut warned));
        // `save_prefs` solo marca la bandera al fallar: un guardado bueno no la toca.
        let src = include_str!("main.rs");
        let save = src.split("fn save_prefs(&mut self) {").nth(1).unwrap().split("\n    }").next().unwrap();
        assert!(save.contains("first_warning(&mut self.prefs_save_warned)"));
    }

    #[test]
    fn revealing_a_section_never_turns_the_panel_on() {
        let src = include_str!("main.rs");
        let reveal = src.split("fn reveal_section(&mut self, section: &str) {").nth(1).unwrap().split("\n    }").next().unwrap();
        assert!(!reveal.contains("show_panel"), "reveal_section toca show_panel");
        let lang = src.split("fn set_language(&mut self, lang: String) {").nth(1).unwrap().split("\n    }").next().unwrap();
        assert!(lang.contains("self.prefs_view.is_none()"), "set_language abre el diálogo con Preferencias abierta");
    }

    #[test]
    fn zoom_and_code_first_are_noted_and_saved() {
        let mut p = Prefs::default();
        assert!(note_pref(&mut p, PrefChange::Zoom(1)));
        assert_eq!(p.canvas_zoom, 110);
        assert!(note_pref(&mut p, PrefChange::Zoom(-1)) && note_pref(&mut p, PrefChange::Zoom(-1)));
        assert_eq!(p.canvas_zoom, 90);
        assert!(note_pref(&mut p, PrefChange::Zoom(0)), "Ctrl+0 vuelve a 100");
        assert_eq!(p.canvas_zoom, 100);
        assert!(!note_pref(&mut p, PrefChange::Zoom(0)), "ya al 100 %: nada que guardar");
        p.canvas_zoom = 150;
        assert!(!note_pref(&mut p, PrefChange::Zoom(1)), "en el tope no cambia, no se guarda");
        assert!(note_pref(&mut p, PrefChange::CodeFirst(true)) && p.code_first);
        assert!(!note_pref(&mut p, PrefChange::CodeFirst(true)));
        // Código primero pasa por `note_pref` (que guarda y reparte); el zoom, por `note_zoom`, que
        // reparte enseguida y guarda al pararse.
        let src = include_str!("main.rs");
        assert!(src.contains("self.note_pref(PrefChange::CodeFirst(on))"));
        assert!(src.contains("self.note_zoom(step)"));
        // El porcentaje de la barra viaja con las preferencias: la barra lo lee de `prefs.canvas_zoom`.
        assert!(TOOLBAR_HTML.contains("canvas_zoom") && TOOLBAR_HTML.contains("status.zoom"));
    }

    #[test]
    fn the_wheel_zoom_is_saved_when_it_stops() {
        // `App` no se construye en pruebas (lleva webviews): la decisión se prueba en `zoom_save_ready`.
        let now = Instant::now();
        let due = now + Duration::from_millis(400);
        assert!(!zoom_save_ready(None, now), "nada pendiente: no se guarda");
        assert!(!zoom_save_ready(Some(due), now), "antes de la hora no se guarda");
        assert!(zoom_save_ready(Some(due), due), "a la hora se guarda");
        assert!(zoom_save_ready(Some(due), due + Duration::from_millis(1)));
        // El brazo `ZoomCanvas` anota y reparte sin guardar, y fija el guardado a 400 ms.
        let src = include_str!("main.rs");
        let zoom = src.split("fn note_zoom(&mut self, step: i32) {").nth(1).unwrap().split("\n    }\n").next().unwrap();
        assert!(zoom.contains("note_pref(&mut self.prefs, PrefChange::Zoom(step))"));
        assert!(zoom.contains("self.push_prefs();") && !zoom.contains("save_prefs") && !zoom.contains("store_prefs"));
        assert!(zoom.contains("Duration::from_millis(400)"));
        // `flush_zoom_save` usa esa decisión; `save_prefs` siempre vacía lo pendiente (ya lo guarda todo).
        let flush = src.split("fn flush_zoom_save(&mut self, now: Instant) {").nth(1).unwrap().split("\n    }\n").next().unwrap();
        assert!(flush.contains("zoom_save_ready(self.zoom_save_due, now)") && flush.contains("self.save_prefs()"));
        let save = src.split("fn save_prefs(&mut self) {").nth(1).unwrap().split("\n    }\n").next().unwrap();
        assert!(save.contains("self.zoom_save_due = None;"));
        // El bucle espera hasta la hora, guarda al llegar y antes de salir.
        // El bucle está detrás de las pruebas: su última aparición (la primera es este texto).
        let run = src.rsplit_once("event_loop.run(move |event, target, flow| {").unwrap().1;
        assert!(run.contains("ControlFlow::WaitUntil(due)"));
        assert!(run.contains("Event::NewEvents(_) => app.flush_zoom_save(Instant::now())"));
        let exits: Vec<&str> = run.split("*flow = ControlFlow::Exit;").collect();
        assert!(exits.len() > 1);
        for before in &exits[..exits.len() - 1] {
            assert!(before.trim_end().ends_with("app.leave();"), "se sale sin pasar por `leave`");
        }
        let leave = include_str!("saving.rs").split("fn leave(&mut self) {").nth(1).unwrap().split("\n    }\n").next().unwrap();
        assert!(leave.contains("self.flush_zoom_save_now();"), "antes de salir no se guarda el zoom pendiente");
    }

    #[test]
    fn every_view_uses_the_key_table() {
        // Una sola regla (`keymap.js`): las vistas la reciben en `window.__keys` y el lienzo en su marcador.
        for (name, src) in [
            ("panel.html", PANEL_HTML_SRC),
            ("toolbar.html", TOOLBAR_HTML),
            ("popup.html", POPUP_HTML_SRC),
            ("code.html", CODE_HTML),
            ("prefs.html", PREFS_HTML_SRC),
            ("tool.js", include_str!("../assets/tool.js")),
        ] {
            assert!(src.contains("window.__keys") && src.contains(".match(e"), "{name}: sin la regla de los atajos");
        }
        assert!(INJECT_JS.contains("/*KEYMAP*/null") && INJECT_JS.contains("keymap.match(e, "));
        assert!(INJECT_JS.contains("/*RICHWRITE*/null") && RICHWRITE_JS.contains("/*WRITE_RULES*/null"));
        let mine = Prefs::from_value(&serde_json::json!({ "shortcuts": { "duplicate": "Ctrl+K" } }));
        for page in [inject_js(&mine), with_i18n(TOOLBAR_HTML, &mine)] {
            assert!(page.contains(r#""duplicate":"Ctrl+K""#) && page.contains("BY_PLACE") && !page.contains("/*KEYMAP*/"));
        }
        assert!(canvas_keys_js(&mine).contains(r#""duplicate":"Ctrl+K""#));
        // El campo de renombrar deja pasar las teclas F a la regla.
        assert!(PANEL_HTML_SRC.contains("if (!/^F\\d+$/.test(e.key)) e.stopPropagation();"), "el campo de renombrar se traga las teclas F");
    }

    #[test]
    fn no_key_is_written_outside_the_table() {
        // Los menús, la Ayuda y los textos sacan las teclas de `shortcuts.json`.
        let menus = POPUP_HTML_SRC.replace(['1', '2', '3', '4', '5', '6', '7', '8', '9', '0'], "");
        assert_eq!(menus.matches("<kbd>").count(), menus.matches("<kbd></kbd>").count(), "un <kbd> con la tecla escrita");
        let tools = [include_str!("../assets/tool.js")];
        for src in [PANEL_HTML_SRC, TOOLBAR_HTML, POPUP_HTML_SRC, CODE_HTML, PREFS_HTML_SRC, INJECT_JS].into_iter().chain(tools) {
            let code: String = src.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
            for key in ["'Ctrl+", "'Alt+", "=== 's'", "=== 'o'", "=== 'w'", "=== 'f'", "=== 'h'", "=== 'g'", "=== 'd'", "=== 'u'", "=== 'm'", "'Tab')"] {
                let found = code.lines().find(|l| l.contains(key) && l.contains("mod ") && !l.contains("!mod"));
                assert!(found.is_none(), "{key}: {found:?}");
            }
            for n in [1, 3, 4, 5, 7, 8, 9, 11, 12] {
                assert!(!code.contains(&format!("'F{n}'")), "F{n} escrita en una vista");
            }
        }
        for (lang, text) in [("es", include_str!("../locales/es.json")), ("en", include_str!("../locales/en.json"))] {
            assert!(!text.contains("F3)") && !text.contains("F12"), "{lang}: una tecla en un texto");
        }
    }

    #[test]
    fn every_order_can_be_carried_out_and_is_in_a_menu() {
        // Buscar y las sugerencias no están en ningún menú: las hace la vista de código (`runKey`).
        const IN_THE_CODE: [&str; 5] = ["find", "replace", "next_match", "prev_match", "complete"];
        for o in &shortcuts::table().orders {
            match &o.msg {
                Some(msg) => {
                    let msg: FromWebview = serde_json::from_value(msg.clone()).unwrap_or_else(|e| panic!("{}: {e}", o.id));
                    match msg {
                        FromWebview::OpenMenuByKey { name } => assert!(is_key_menu(&name) && TOOLBAR_HTML.contains(&format!("data-menu=\"{name}\"")), "{name}"),
                        FromWebview::ShowSection { section } => assert!(temiktli_core::prefs::SECTIONS.contains(&section.as_str())),
                        FromWebview::OpenTool { tool } => assert!(tools::TOOLS.iter().any(|(t, _)| *t == tool), "{tool}"),
                        FromWebview::SetLayout { layout } => assert!(Arrangement::parse(&layout).is_some()),
                        FromWebview::TogglePref { name } => assert!(toggled_pref(&Prefs::default(), &name).is_some(), "{name}"),
                        FromWebview::CloseActiveTab | FromWebview::CycleTab { .. } | FromWebview::RefreshView => {}
                        _ => {
                            let shown = POPUP_HTML_SRC.contains(&format!("data-order=\"{}\"", o.id)) || POPUP_HTML_SRC.contains(&format!("dataset.order = '{}'", o.id));
                            assert!(shown, "{} no enseña su tecla en su menú", o.id);
                        }
                    }
                }
                None if o.scope == shortcuts::Scope::Write => assert!(RICHWRITE_JS.contains(&format!("'{}'", o.id)), "{}", o.id),
                None if IN_THE_CODE.contains(&o.id.as_str()) => assert!(CODE_HTML.contains(&format!("'{}'", o.id)), "{}", o.id),
                None => {
                    assert!(code_command_js(&o.id).is_some(), "{}", o.id);
                    assert!(POPUP_HTML_SRC.contains(&format!("data-order=\"{}\"", o.id)), "{}", o.id);
                }
            }
        }
        // Y al revés: un menú no nombra una orden que no existe.
        for id in POPUP_HTML_SRC.split("data-order=\"").skip(1).filter_map(|s| s.split('"').next()) {
            assert!(shortcuts::table().orders.iter().any(|o| o.id == id), "{id}");
        }
        assert!(!is_key_menu("file"));
    }

    #[test]
    fn the_focus_goes_where_a_key_asks() {
        // El foco del sistema: la sección recibe el foco después de recolocar las vistas (con el
        // panel recién encendido aún no se ve), y al apagar el panel el foco vuelve a la vista principal.
        let src = include_str!("main.rs");
        let handler = |name: &str| {
            let start = format!("            FromWebview::{name} =>");
            src.split(start.as_str()).nth(1).unwrap().split("\n            FromWebview::").next().unwrap().to_string()
        };
        assert!(!handler("ShowSection { section }").contains("self.panel.focus()"), "ShowSection enfoca el panel antes de recolocarlo");
        assert!(handler("ShowSection { section }").contains("PendingFocus::Section"));
        assert!(handler("TogglePanel").contains("PendingFocus::MainView"));
        let after_message = src.rsplit("app.handle(msg);").next().unwrap().split("\n            }").next().unwrap();
        assert!(after_message.contains("app.relayout(&window);\n                app.apply_pending_focus();"), "el foco pendiente no se da tras recolocar");
        // Lo que Rust llama en el panel y en la barra existe.
        assert!(PANEL_HTML_SRC.contains("showSection(name)"));
        assert!(TOOLBAR_HTML.contains("openMenuNamed(name)"));
    }

    #[test]
    fn the_wheel_zooms_only_the_canvas() {
        // Ctrl + rueda, solo en el lienzo.
        assert!(INJECT_JS.contains("'wheel'") && INJECT_JS.contains("deltaY"));
        for (name, src) in [("panel.html", PANEL_HTML_SRC), ("toolbar.html", TOOLBAR_HTML), ("code.html", CODE_HTML)] {
            assert!(!src.contains("'wheel'"), "{name}: la rueda es solo del lienzo");
        }
        // Vista → Zoom y Vista → Código primero.
        assert!(POPUP_HTML_SRC.contains(r#"id="sub-zoom""#) && POPUP_HTML_SRC.contains("type: 'SetCodeFirst'"));
    }

    #[test]
    fn the_language_moved_to_preferences() {
        assert!(!POPUP_HTML_SRC.contains("data-sub=\"language\"") && !POPUP_HTML_SRC.contains("sub-language"));
        assert!(PREFS_HTML_SRC.contains("type: 'SetLanguage'"));
        assert!(PREFS_HTML_SRC.contains("$languages"));
    }

    #[test]
    fn auto_review_has_its_switch_and_its_indicator() {
        // La casilla del menú Revisión y el indicador del botón de la barra existen.
        assert!(POPUP_HTML_SRC.contains("id=\"autorev\""));
        assert!(POPUP_HTML_SRC.contains("type: 'SetAutoReview'"));
        // Ya no se escribe en `localStorage` (solo se lee una vez, para migrar), y Vista tiene su casilla.
        assert!(!POPUP_HTML_SRC.contains("setItem('tk-auto-review'"));
        assert!(POPUP_HTML_SRC.contains("id=\"panel-toggle\"") && POPUP_HTML_SRC.contains("show_panel"));
        assert!(TOOLBAR_HTML.contains("show_snippets"));
        assert!(TOOLBAR_HTML.contains("id=\"badge\"") && TOOLBAR_HTML.contains("s.review"));
        // El estado que reciben las vistas lleva el resultado de la revisión.
        let counts = ReviewCounts { errors: 2, warnings: 0, infos: 1 };
        let json = serde_json::to_string(&counts).unwrap();
        assert_eq!(json, r#"{"errors":2,"warnings":0,"infos":1}"#);
        // Los nombres que lee la barra son los que Rust envía.
        for field in ["errors", "warnings", "infos"] {
            assert!(TOOLBAR_HTML.contains(&format!("r.{field}")), "{field}");
        }
    }

    #[test]
    fn the_tag_menu_is_built_from_the_catalog_the_editor_can_create() {
        let page = popup_page(&Prefs::default());
        assert!(!page.contains("/*TAGS_JSON*/"), "marcador sin sustituir");
        // El JSON insertado es una lista de { name, tags, groups } con los nombres traducidos.
        let json = temiktli_core::tag_menu_json().to_string();
        assert!(page.contains(&format!("const CATEGORIES = {json};")));
        assert_eq!(temiktli_core::TAG_CATEGORIES.len(), 16);
        // Cada etiqueta del menú, esté suelta o en un subgrupo, es una que el editor sabe crear
        // (y «canva» era canvas).
        let all: Vec<&str> = temiktli_core::TAG_CATEGORIES.iter().flat_map(|c| c.all_tags()).collect();
        assert!(all.iter().all(|t| temiktli_core::is_insertable(t)));
        assert!(all.contains(&"canvas") && !all.contains(&"canva"));
        // Formato va repartido en subgrupos y llega así al menú.
        assert!(page.contains("\"groups\":[[\"Emphasis and style\""));
        // Sigue habiendo tres bloques <script> en la página, así que el JSON no rompe nada.
        assert_eq!(page.matches("</script").count(), 3);
    }

    #[test]
    fn every_menu_the_toolbar_opens_exists_in_the_popup() {
        for name in ["file", "edit", "search", "tags", "snippets", "view", "review", "help"] {
            assert!(TOOLBAR_HTML.contains(&format!("data-menu=\"{name}\"")), "{name} falta en la barra");
            assert!(POPUP_HTML_SRC.contains(&format!("id=\"m-{name}\"")), "{name} falta en el menú");
        }
        // Insertar etiquetas va justo después de Buscar archivos.
        let pos = |m: &str| TOOLBAR_HTML.find(&format!("data-menu=\"{m}\"")).unwrap();
        assert!(pos("search") < pos("tags") && pos("tags") < pos("view"));
        // Snippets va a continuación de Insertar etiquetas.
        assert!(pos("tags") < pos("snippets") && pos("snippets") < pos("view"));
        // Insertar volvió al panel: ya no es un menú.
        assert!(!TOOLBAR_HTML.contains("data-menu=\"insert\""));
        assert!(PANEL_HTML_SRC.contains("id=\"insert\""));
        // Cada orden de Archivo y Edición es un mensaje que Rust entiende.
        for msg in ["Open", "Save", "SaveAs", "CloseDocument", "Copy", "Paste", "Undo", "Redo"] {
            assert!(POPUP_HTML_SRC.contains(&format!("data-msg=\"{msg}\"")), "{msg} falta en el menú");
            let json = format!(r#"{{"type":"{msg}"}}"#);
            assert!(serde_json::from_str::<FromWebview>(&json).is_ok(), "{msg} no se entiende");
        }
        // Los submenús de Vista ofrecen todo lo que antes había en las listas.
        for value in ["375", "414", "768", "1024", "1280", "below", "side", "code", "canvas", "system", "light", "dark"] {
            assert!(POPUP_HTML_SRC.contains(&format!("data-value=\"{value}\"")), "{value} falta en Vista");
        }
    }

    #[test]
    fn every_test_width_is_offered_and_the_toolbar_keeps_four_buttons() {
        assert_eq!(VIEWPORT_PRESETS, [375, 414, 768, 1024, 1280]);
        for w in VIEWPORT_PRESETS {
            assert!(POPUP_HTML_SRC.contains(&format!("data-value=\"{w}\"")), "{w} falta en Vista");
            let shown = [format!("data-width=\"{w}\""), format!("data-also=\"{w}\"")];
            assert!(shown.iter().any(|s| TOOLBAR_HTML.contains(s.as_str())), "{w}: ningún botón de la barra lo marca");
        }
        assert_eq!(TOOLBAR_HTML.matches("data-width=").count(), 4);
    }

    #[test]
    fn the_status_kind_tells_failures_from_plain_notices() {
        assert_eq!(status_kind(""), "none");
        assert_eq!(status_kind(&t!("status.moved", path = "body > p")), "info");
        // Un fallo de lectura recibe su ⚠ al asignarse (`format!("⚠ {e}")`): cuenta como error.
        assert_eq!(status_kind(&format!("⚠ {}", t!("status.read_failed", error = "x"))), "error");
        // Un guardado que se hizo, pero reformateando el archivo: advertencia, no fallo.
        let bad = save_status(Path::new("a.html"), None, &SaveMode::Normalized("motivo".into()));
        assert_eq!(status_kind(&bad), "warning");
        assert_eq!(status_kind(&t!("status.move_rejected", why = "x")), "error");
    }

    #[test]
    fn the_beside_note_stands_out() {
        assert!(t!("status.saved_backup_beside", name = "x").contains('⚠'));
    }

    #[test]
    fn opening_the_backups_folder_says_so() {
        let ok = opened_status(Ok(()));
        assert_eq!(ok, t("status.backups_opened"));
        assert!(!ok.is_empty() && !ok.starts_with('['), "{ok}");
        assert!(opened_status(Err(std::io::Error::other("no hay explorador"))).contains("no hay explorador"));
    }

    #[test]
    fn page_style_target_skips_external_sheets() {
        let inline = |style| StyleSource { style, file: None };
        let linked = |rel: &str| StyleSource { style: 0, file: Some(rel.to_string()) };
        let both = [inline(7), linked("css/main.css")];
        assert_eq!(page_style_target(&both), Some(&both[1]));
        let styles = [inline(7), inline(9)];
        assert_eq!(page_style_target(&styles), Some(&styles[0]));
        assert_eq!(page_style_target(&[]), None);
        // Una hoja de otro sitio no llega como archivo del sitio: no puede ser el destino.
        assert_eq!(relink::resolve("index.html", "https://ejemplo.invalid/x.css"), None);
    }

    #[test]
    fn a_csv_becomes_a_table_fragment() {
        let CsvTable { html, elements, rows, cols } = csv_table_fragment(b"a;b\n1;2;3\n4", false).unwrap();
        assert!(html.contains("<th>a</th>") && html.contains("<td>2</td>"), "{html}");
        assert_eq!(elements, temiktli_core::fragment_elements(&html, Dialect::Html));
        assert_eq!((rows, cols), (3, 3), "el aviso cuenta lo leído, sin volver a leer la tabla");
        for (bytes, key) in [(&[0xffu8][..], "status.csv_not_utf8"), (&b""[..], "status.csv_empty"), (&b"\r\n\r\n"[..], "status.csv_empty")] {
            let e = csv_table_fragment(bytes, false).unwrap_err();
            assert_eq!(e, t(key));
            assert!(!e.starts_with('['), "falta la clave: {e}");
        }
        let big = vec![b'a'; temiktli_core::csv::MAX_CSV_BYTES as usize + 1];
        assert_eq!(csv_table_fragment(&big, false).unwrap_err(), t("status.csv_too_big"));
    }

    #[test]
    fn a_failed_copy_while_relinking_says_it_was_the_copy() {
        let msg = relink_copy_failed("Acceso denegado".to_string());
        assert_eq!(msg, t!("status.relink_backup_failed", error = "Acceso denegado"));
        assert!(!msg.starts_with('['), "falta la clave: {msg}");
        assert!(msg.contains("Acceso denegado"), "{msg}");
    }

    /// Carpeta temporal única con `site/index.css` y un `secreto.txt` fuera de `site`.
    fn fixture(name: &str) -> (PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("temiktli-test-{name}-{}", std::process::id()));
        let site = base.join("site");
        fs::create_dir_all(&site).unwrap();
        fs::write(site.join("index.css"), "body{}").unwrap();
        fs::write(base.join("secreto.txt"), "no debe salir").unwrap();
        (base, site)
    }

    #[test]
    fn serves_files_inside_root() {
        let (base, site) = fixture("ok");
        let (bytes, mime) = read_site_file(Some(&site), "/index.css").unwrap();
        assert_eq!(bytes, b"body{}");
        assert!(mime.starts_with("text/css"));
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn refuses_path_traversal() {
        let (base, site) = fixture("trav");
        for evil in ["/../secreto.txt", "/..%2Fsecreto.txt", "/..%5Csecreto.txt", "/sub/../../secreto.txt"] {
            assert!(read_site_file(Some(&site), &percent_decode(evil)).is_none(), "{evil}");
        }
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn tilde_in_the_url_is_the_site_root() {
        let (base, site) = fixture("tilde");
        fs::create_dir_all(site.join("img")).unwrap();
        fs::write(site.join("img/a.png"), "png").unwrap();
        fs::write(site.join("x.txt"), "x").unwrap();
        let read = |p: &str| read_site_file(Some(&site), &percent_decode(p)).map(|(b, _)| b);
        assert_eq!(read("/blog/~/img/a.png").as_deref(), Some(&b"png"[..]));
        assert_eq!(read("/~/img/a.png").as_deref(), Some(&b"png"[..]));
        // La última aparición manda.
        assert_eq!(read("/a/~/b/~/x.txt").as_deref(), Some(&b"x"[..]));
        // Nunca sale de la raíz, ni escrito con `%2e`, ni con `\`.
        for evil in ["/~/../secreto.txt", "/~/..%2Fsecreto.txt", "/~/%2e%2e/secreto.txt", "/~/..%5Csecreto.txt", "/~/sub/../../secreto.txt", "/~/", "/blog/~/"] {
            assert!(read(evil).is_none(), "{evil}");
        }
        assert!(read_site_file(None, "/~/img/a.png").is_none());
        // Un `~` que no es un segmento entero no cuenta.
        assert!(read("/blog~/img/a.png").is_none());
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn refuses_without_root_or_for_missing_files() {
        let (base, site) = fixture("none");
        assert!(read_site_file(None, "/index.css").is_none());
        assert!(read_site_file(Some(&site), "/nope.css").is_none());
        let _ = fs::remove_dir_all(base);
    }

    fn tab(root: &Path, rel: &str, text: &str) -> TextBuf {
        let abs = root.join(rel);
        let key = site::file_key(&abs);
        TextBuf { rel: rel.into(), abs, key, text: text.into(), saved: text.into(), raw: text.into(), eol: Eol::Lf, encoding: FileEncoding::UTF8, saved_encoding: FileEncoding::UTF8, disk: DiskState::default(), detached: false }
    }

    #[test]
    fn the_preview_note_follows_the_save_notice() {
        assert!(preview_note(Ok(())).starts_with(" · "), "{}", preview_note(Ok(())));
        let failed = preview_note(Err(std::io::Error::other("sin navegador")));
        assert!(failed.starts_with(" · ") && failed.contains('⚠') && failed.contains("sin navegador"), "{failed}");
    }

    #[test]
    fn a_new_tab_for_a_missing_file_is_dirty_from_the_start() {
        let b = new_text_buf("js/p.js", PathBuf::from("p.js"), None, "a();\r\nb();\n", Eol::CrLf);
        assert_eq!(b.saved, "");
        assert_eq!(b.text, "a();\nb();\n");
        assert_eq!(b.eol, Eol::CrLf);
        assert!(b.dirty());
    }

    #[test]
    fn a_new_tab_over_an_existing_file_keeps_what_was_saved() {
        let b = new_text_buf("js/p.js", PathBuf::from("p.js"), Some(("viejo();\r\n", FileEncoding::UTF8_BOM)), "nuevo();\n", Eol::Lf);
        assert_eq!(b.saved, "viejo();\n");
        assert_eq!(b.text, "nuevo();\n");
        assert_eq!(b.eol, Eol::CrLf);
        assert!(b.dirty());
    }

    #[test]
    fn only_an_inline_script_with_text_can_be_externalized() {
        let d = Document::parse("<!DOCTYPE html><html><head><script>x()</script><script src=\"a.js\"></script><script> </script></head><body><p>t</p></body></html>");
        let scripts: Vec<NodeId> = (1..50).filter(|&i| d.tag(i).as_deref() == Some("script")).collect();
        let p = (1..50).find(|&i| d.tag(i).as_deref() == Some("p")).unwrap();
        assert!(can_externalize(&d, Some(scripts[0])));
        assert!(!can_externalize(&d, Some(scripts[1])));
        assert!(!can_externalize(&d, Some(scripts[2])));
        assert!(!can_externalize(&d, Some(p)));
        assert!(!can_externalize(&d, None));
        // Solo JavaScript: un bloque de datos o una plantilla no se ejecutan desde un `src`.
        for (ty, ok) in [
            ("text/javascript", true),
            ("application/javascript", true),
            ("Text/JavaScript; charset=utf-8", true),
            ("module", true),
            ("", true),
            ("application/ld+json", false),
            ("importmap", false),
            ("text/x-template", false),
            ("speculationrules", false),
        ] {
            let d = Document::parse(&format!("<!DOCTYPE html><html><head><script type=\"{ty}\">{{\"a\":1}}</script></head><body></body></html>"));
            let s = (1..50).find(|&i| d.tag(i).as_deref() == Some("script")).unwrap();
            assert_eq!(can_externalize(&d, Some(s)), ok, "type=\"{ty}\"");
        }
    }

    #[test]
    fn a_script_is_externalized_only_to_a_js_file() {
        assert!(externalize_target_ok("js/pagina.js"));
        assert!(externalize_target_ok("JS/Pagina.JS"));
        assert!(!externalize_target_ok("pagina.html"));
        assert!(!externalize_target_ok("js/pagina"));
        assert!(!externalize_target_ok("js/pagina.mjs.txt"));
        let msg = t("status.externalize_not_js");
        assert!(msg.starts_with('⚠') && !msg.starts_with("[status."), "{msg}");
    }

    #[test]
    fn a_tab_is_refused_by_type_or_size() {
        assert_eq!(tab_refusal("media/intro.mp4", 10), Some("status.tab_unsupported"));
        assert_eq!(tab_refusal("grande.js", 1_000_001), Some("status.tab_too_big"));
        assert_eq!(tab_refusal("grande.js", 1_000_000), None);
        // Las hojas y las páginas ya se abrían sin límite, y así siguen.
        assert_eq!(tab_refusal("css/enorme.css", 5_000_000), None);
        assert_eq!(tab_refusal("otra.html", 5_000_000), None);
        // Los dos avisos existen y nombran el archivo.
        for key in ["status.tab_unsupported", "status.tab_too_big"] {
            assert!(t!(key, path = "js/a.js").contains("js/a.js"), "{key}: {}", t!(key, path = "js/a.js"));
        }
    }

    #[test]
    fn only_sheets_reach_the_canvas() {
        let root = std::env::temp_dir().join("tk-sheets-only");
        let tabs = [tab(&root, "css/Main.css", "p{}"), tab(&root, "img/logo.svg", "<svg/>"), tab(&root, "js/app.js", "x"), tab(&root, "otra.html", "<p>")];
        let served = sheet_overrides(&tabs);
        assert_eq!(served.len(), 1, "{served:?}");
        assert_eq!(served.get(&site::file_key(&root.join("css/Main.css"))).map(String::as_str), Some("p{}"));
    }

    #[test]
    fn the_canvas_gets_site_text_as_utf8() {
        let (root, _) = layout_fixture("serveenc");
        std::fs::write(root.join("a.css"), b"a::after{content:\"\xbb\"}").unwrap();
        std::fs::write(root.join("marco.html"), b"<meta charset=windows-1251>\xcf").unwrap();
        std::fs::write(root.join("a.png"), b"\x89PNG\xff\0").unwrap();
        std::fs::write(root.join("roto.css"), b"a\0\xff").unwrap();
        let get = |path: &str| read_site_file(Some(&root), path).unwrap().0;
        assert_eq!(get("/a.css"), "a::after{content:\"»\"}".as_bytes());
        assert_eq!(get("/marco.html"), "<meta charset=windows-1251>П".as_bytes());
        // Lo que no es texto, o no se entiende, va tal cual.
        assert_eq!(get("/a.png"), b"\x89PNG\xff\0");
        assert_eq!(get("/roto.css"), b"a\0\xff");
    }

    #[test]
    fn an_open_svg_tab_is_served_from_disk_as_an_image() {
        let (base, site) = fixture("svgtab");
        fs::create_dir_all(site.join("img")).unwrap();
        fs::write(site.join("img/logo.svg"), "<svg>disco</svg>").unwrap();
        let tabs = [tab(&site, "img/logo.svg", "<svg>sin guardar</svg>"), tab(&site, "index.css", "p{}")];
        let shared: SharedRef = Arc::new(Mutex::new(Shared {
            canvas_html: String::new(),
            site_root: Some(site.clone()),
            canvas_dir: String::new(),
            overrides: sheet_overrides(&tabs),
        }));
        let get = |path: &str| {
            let req = Request::builder().uri(format!("{ORIGIN}{path}")).body(Vec::new()).unwrap();
            let res = serve(&shared, &req);
            let mime = res.headers().get(CONTENT_TYPE).map(|v| v.to_str().unwrap().to_string()).unwrap_or_default();
            (String::from_utf8(res.body().to_vec()).unwrap(), mime)
        };
        // El lienzo ve la imagen del disco, como imagen: lo editado en su pestaña no es una hoja.
        let (body, mime) = get("/img/logo.svg");
        assert_eq!(body, "<svg>disco</svg>");
        assert!(mime.starts_with("image/svg"), "{mime}");
        // Una hoja abierta sí se sirve con lo editado (en disco dice «body{}»).
        let (body, mime) = get("/index.css");
        assert_eq!(body, "p{}");
        assert!(mime.starts_with("text/css"), "{mime}");
        // La hoja se busca por su archivo, no por cómo se escribió la ruta.
        if cfg!(windows) {
            assert_eq!(get("/INDEX.css").0, "p{}");
        }
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn a_text_step_that_no_longer_matches_is_dropped() {
        // Deshacer en la página A un cambio de CSS que la página B cambió después: el texto ya no
        // es el que dejó el paso, así que no se aplica (pisaría lo de B) y se descarta con aviso.
        assert!(text_step_applies("p { color: red }", "p { color: red }"));
        assert!(!text_step_applies("p { color: blue }", "p { color: red }"));
        let edit = |n: &str| TextEdit {
            file: PathBuf::from("a.css"),
            before: String::new(),
            after: String::new(),
            name: StepName::new(n),
        };
        let names = |log: &[Step]| log.iter().map(|s| match s { Step::Text(e) => e.name.key.clone(), Step::Doc => "doc".into() }).collect::<Vec<_>>();
        let (mut undo, mut redo) = (vec![Step::Doc], Vec::new());
        // Aplicado: pasa a la otra pila. Ya no coincide: se descarta. No se pudo leer: se queda.
        settle_text_step(edit("a"), Restored::Done, &mut undo, &mut redo);
        settle_text_step(edit("b"), Restored::Stale, &mut undo, &mut redo);
        settle_text_step(edit("c"), Restored::Failed, &mut undo, &mut redo);
        assert_eq!((names(&undo), names(&redo)), (vec!["doc".to_string(), "c".into()], vec!["a".to_string()]));
        let notice = t!("status.undo_stale", file = "css/a.css");
        assert!(notice.contains("css/a.css") && !notice.contains("undo_stale"), "{notice}");
        // El cambio pudo hacerse en su propia pestaña, desde esta misma página: el aviso no culpa a otra.
        assert!(!notice.contains("another page"), "{notice}");
    }

    #[test]
    fn a_key_is_within_itself_or_its_folder() {
        let (css, a) = (PathBuf::from("/web/css"), PathBuf::from("/web/css/a.css"));
        assert!(key_within(&a, &a, false) && key_within(&a, &css, true));
        assert!(!key_within(&a, &css, false), "un archivo no contiene a otro");
        assert!(!key_within(&PathBuf::from("/web/css2/a.css"), &css, true), "ni comparte prefijo de texto");
    }

    #[test]
    fn the_canvas_cannot_ask_for_a_replacement() {
        let msg = r#"{"type":"ReplaceInSite","count":1,"files":[{"path":"a.css","from_len":0,"text":"x"}]}"#;
        assert!(canvas_message(msg).is_err());
        assert!(serde_json::from_str::<FromWebview>(msg).is_ok());
    }

    #[test]
    fn only_the_canvas_is_the_canvas() {
        for url in [canvas_url("", 0), canvas_url("Templates/", 7), format!("{}&fresh=1&at=20#x", canvas_url("con%20espacio/", 3))] {
            assert!(is_canvas_url(&url) && canvas_may_go(&url), "{url}");
        }
        for url in [
            format!("{ORIGIN}/otra.html"),
            format!("{ORIGIN}/otra.html?x=/{CANVAS_FILE}"),
            format!("{ORIGIN}/otra.html#/{CANVAS_FILE}"),
            format!("{ORIGIN}/no{CANVAS_FILE}"),
            format!("{ORIGIN}.example.com/{CANVAS_FILE}"),
            format!("https://example.com/{CANVAS_FILE}"),
            "about:srcdoc".into(),
            String::new(),
        ] {
            assert!(!is_canvas_url(&url), "{url}");
        }
        assert!(!canvas_may_go("https://example.com/") && !canvas_may_go(&format!("{ORIGIN}.example.com/")));
        // Donde se pregunta también por los marcos, los del sitio se siguen viendo.
        assert_eq!(canvas_may_go(&format!("{ORIGIN}/otra.html")), !cfg!(windows));
    }

    #[test]
    fn only_the_canvas_gives_orders() {
        let may = |url: &str, body: &str| canvas_may_say(url, &canvas_message(body));
        let (own, other) = (canvas_url("", 3), format!("{ORIGIN}/otra.html"));
        for body in [r#"{"type":"Save","v":3}"#, r#"{"type":"Undo"}"#, r#"{"type":"EditText","id":2,"text":"x","v":3}"#] {
            assert!(may(&own, body) && !may(&other, body), "{body}");
        }
        assert!(may(&other, r#"{"type":"CanvasSwapFailed","v":3}"#));
    }

    #[test]
    fn nothing_served_to_the_canvas_runs_scripts() {
        let (base, site) = fixture("sinscripts");
        fs::create_dir_all(site.join("x")).unwrap();
        for (name, text) in [("x/__canvas.html", "<p>falso"), ("marco.html", "<p>x"), ("dibujo.svg", "<svg/>"), ("a.css", "p{}"), ("b.css", "p{}")] {
            fs::write(site.join(name), text).unwrap();
        }
        let shared: SharedRef = Arc::new(Mutex::new(Shared {
            canvas_html: String::new(),
            site_root: Some(site.clone()),
            canvas_dir: String::new(),
            overrides: sheet_overrides(&[tab(&site, "b.css", "p{color:red}")]),
        }));
        for path in ["/__canvas.html?v=1", "/marco.html", "/dibujo.svg", "/a.css", "/b.css", "/no-existe.html"] {
            let res = serve(&shared, &Request::builder().uri(format!("{ORIGIN}{path}")).body(Vec::new()).unwrap());
            let policy: Vec<_> = res.headers().get_all("Content-Security-Policy").iter().collect();
            assert_eq!(policy, ["script-src 'none'"], "{path}");
        }
        // Un archivo con el nombre del lienzo no se sirve: pasaría por él.
        let res = serve(&shared, &Request::builder().uri(format!("{ORIGIN}/x/{CANVAS_FILE}?v=1")).body(Vec::new()).unwrap());
        assert_eq!(res.status(), 404);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn canvas_messages_carry_their_load() {
        let m = canvas_message(r#"{"type":"Select","id":7,"v":4}"#).unwrap();
        assert!(matches!(m, FromWebview::FromCanvas { v: 4, msg } if matches!(*msg, FromWebview::Select { id: 7, at: None })));
        assert!(matches!(canvas_message(r#"{"type":"Undo"}"#).unwrap(), FromWebview::Undo));
        assert!(serde_json::from_str::<FromWebview>(r#"{"type":"FromCanvas","v":1,"msg":{"type":"Undo"}}"#).is_err());
    }

    #[test]
    fn a_page_opened_over_a_pending_buffer_takes_its_text() {
        let disk = || -> Result<(String, FileEncoding), String> { Ok(("<p>disco</p>\r\n".into(), FileEncoding::UTF8)) };
        // Sin búfer, o con uno sin cambios: lo del disco, sin cambios.
        assert_eq!(opened_page_text(None, disk), Ok(("<p>disco</p>\r\n".into(), FileEncoding::UTF8, false)));
        let mut buf = new_text_buf("a.html", PathBuf::from("a.html"), Some(("<p>uno</p>\r\n<p>dos</p>\r\n", FileEncoding::UTF8_BOM)), "<p>uno</p>\n<p>dos</p>\n", Eol::Lf);
        assert_eq!(opened_page_text(Some(&buf), disk), Ok(("<p>disco</p>\r\n".into(), FileEncoding::UTF8, false)));
        // Con cambios (p. ej. de «Reemplazar en el sitio»): su texto, en la forma del disco (sus
        // fines de línea y su BOM), y la página nace con cambios. El disco no se lee.
        buf.text = "<p>UNO</p>\n<p>dos</p>\n".into();
        let unread = || -> Result<(String, FileEncoding), String> { panic!("no debe leer el disco") };
        assert_eq!(opened_page_text(Some(&buf), unread), Ok(("<p>UNO</p>\r\n<p>dos</p>\r\n".into(), FileEncoding::UTF8_BOM, true)));
        // Un error al leer el disco se devuelve tal cual.
        assert_eq!(opened_page_text(None, || Err("no existe".into())), Err("no existe".into()));
    }

    /// Una página de plantilla: el pie lo fija la plantilla; `main` es su región editable.
    pub(crate) const INSTANCE: &str = "<!DOCTYPE html>\n<html><!-- InstanceBegin template=\"/Templates/base.dwt\" -->\n<head><title>A</title></head>\n<body>\n\
        <!-- InstanceBeginEditable name=\"main\" --><p>Pie común propio</p><!-- InstanceEndEditable -->\n<footer>Pie común</footer>\n</body>\n<!-- InstanceEnd --></html>\n";

    #[test]
    fn the_open_tabs_search_names_every_tab_and_finds_it_again() {
        use tabs::TabId;
        let base = std::env::temp_dir().join(format!("tk-open-texts-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (root, other) = (base.join("web"), base.join("otro"));
        fs::create_dir_all(root.join("css")).unwrap();
        fs::create_dir_all(&other).unwrap();
        for f in [root.join("a.html"), other.join("b.html"), root.join("css").join("m.css")] {
            fs::write(f, "").unwrap();
        }
        let page = |id, path: Option<PathBuf>, html: &str| Page::new(id, Document::parse(html), path, None, FileEncoding::UTF8, Eol::CrLf);
        let canvas = page(1, Some(root.join("a.html")), "<p>a</p>\r\n<p>a</p>");
        let mut untitled = page(3, None, "<p>nueva</p>");
        untitled.untitled = Some(2);
        let pages = [page(2, Some(other.join("b.html")), "<p>b</p>"), untitled];
        let mut sheet = new_text_buf("css/m.css", root.join("css").join("m.css"), Some(("a{}", FileEncoding::UTF8)), "a{}", Eol::Lf);
        sheet.text = "b{}".into();
        let css = TabId::File(sheet.key.clone());
        let files = [sheet];
        let order = [TabId::Page(1), TabId::Page(2), css.clone(), TabId::Page(3)];
        let all: Vec<&Page> = std::iter::once(&canvas).chain(&pages).collect();
        let (texts, skipped) = open_texts(&order, &all, &files, Some(&root), 1000);
        assert_eq!(skipped, 0);
        let names: Vec<_> = texts.iter().map(|t| t.path.as_str()).collect();
        assert_eq!((names[0], names[2], names[3]), ("a.html", "css/m.css", t!("tabs.untitled", n = 2).as_str()));
        assert!(Path::new(names[1]).is_absolute() && names[1].ends_with("b.html"), "de otro sitio: {}", names[1]);
        assert!(!texts[0].text.contains('\r'), "el texto de la vista de código");
        assert_eq!(texts[2].text, "b{}", "con lo que no se guardó");
        // Lo que vuelve con cada pestaña va a la suya.
        let place = |tab: &str| open_place(tab, 1, &pages, &files);
        let places: Vec<_> = texts.iter().map(|t| place(&t.tab)).collect();
        assert_eq!(places, [Some(OpenPlace::Canvas), Some(OpenPlace::Page(0)), Some(OpenPlace::File(0)), Some(OpenPlace::Page(1))]);
        assert_eq!((place("p:9"), place("f:c:/x.css"), place("")), (None, None, None), "ya no está abierta");
        // Lo que no cabe se cuenta, y lo siguiente que sí cabe entra.
        let first = texts[0].text.len();
        let (few, skipped) = open_texts(&order, &all, &files, Some(&root), first + 3);
        assert_eq!((few.len(), skipped), (2, 2));
        assert_eq!(few[1].tab, css.encode());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_site_replace_on_a_page_is_an_undoable_step_of_that_page() {
        let html = "<!DOCTYPE html>\n<html><head><title>A</title></head>\n<body>\n<p>Pie común</p>\n</body>\n</html>\n";
        let mut page = Page::new(3, Document::parse(html), Some(PathBuf::from("a.html")), None, FileEncoding::UTF8, Eol::Lf);
        let view = eol::view_text(&page.doc.to_saved_html().html).into_owned();
        let len = view.encode_utf16().count();
        let new = view.replace("Pie común", "Pie nuevo");
        assert_eq!(replace_page_text(&mut page, len, &new, REPLACE_IN_SITE), SiteReplace::Done);
        assert!(page.dirty, "la página queda con cambios");
        assert!(page.doc.to_saved_html().html.contains("Pie nuevo"));
        assert!(matches!(page.undo_log.last(), Some(Step::Doc)), "un paso de su propio deshacer");
        page.history.undo(&mut page.doc).expect("se deshace");
        assert!(page.doc.to_saved_html().html.contains("Pie común"));
        // Si cambió desde la búsqueda (ya no mide lo mismo), no se toca.
        let mut changed = Page::new(4, Document::parse(html), None, None, FileEncoding::UTF8, Eol::Lf);
        assert_eq!(replace_page_text(&mut changed, len + 1, &new, REPLACE_IN_SITE), SiteReplace::Stale);
        assert!(!changed.dirty && changed.undo_log.is_empty());
    }

    #[test]
    fn percent_decode_handles_edge_cases() {
        assert_eq!(percent_decode("/a%20b"), "/a b");
        assert_eq!(percent_decode("/100%"), "/100%");
        assert_eq!(percent_decode("/%zz"), "/%zz");
        assert_eq!(percent_decode("/%é"), "/%é"); // no debe entrar en pánico
    }

    #[test]
    fn the_relink_on_disk_skips_open_buffers_and_every_open_page() {
        let skip = relink_skip(vec!["css/a.css".to_string()], vec!["index.html".to_string(), "contact.html".to_string()]);
        assert_eq!(skip, vec!["css/a.css", "index.html", "contact.html"]);
    }

    #[test]
    fn an_inactive_page_gets_its_links_retargeted_as_an_undoable_step() {
        let html = "<!DOCTYPE html>\n<html><head><link rel=\"stylesheet\" href=\"../css/a.css\"></head>\n<body><p>x</p></body></html>\n";
        let mut page = Page::new(7, Document::parse(html), Some(PathBuf::from("blog/x.html")), None, FileEncoding::UTF8, Eol::Lf);
        assert_eq!(retarget_page(&mut page, "blog/x.html", "blog/x.html", "css/a.css", "css/b.css", false, &in_t), 1);
        assert!(page.doc.to_saved_html().html.contains("href=\"../css/b.css\""));
        assert!(page.dirty && matches!(page.undo_log.last(), Some(Step::Doc)));
        page.history.undo(&mut page.doc).expect("se deshace");
        assert!(page.doc.to_saved_html().html.contains("../css/a.css"));
        // Sin enlaces que cambien no hay paso.
        let mut other = Page::new(8, Document::parse(html), None, None, FileEncoding::UTF8, Eol::Lf);
        assert_eq!(retarget_page(&mut other, "blog/x.html", "blog/x.html", "img/a.png", "img/b.png", false, &in_t), 0);
        assert!(!other.dirty && other.undo_log.is_empty());
        // Lo que fija la plantilla también se reajusta (no es editarlo).
        let locked = INSTANCE.replace("<head><title>A</title></head>", "<head><title>A</title><link rel=\"stylesheet\" href=\"../css/a.css\"></head>");
        let mut inst = Page::new(9, Document::parse(&locked), Some(PathBuf::from("blog/x.html")), None, FileEncoding::UTF8, Eol::Lf);
        assert_eq!(retarget_page(&mut inst, "blog/x.html", "blog/x.html", "css/a.css", "css/b.css", false, &in_t), 1);
    }

    #[test]
    fn an_open_page_is_updated_from_its_template_as_an_undoable_step() {
        let mut page = Page::new(10, Document::parse(INSTANCE), Some(PathBuf::from("a.html")), None, FileEncoding::UTF8, Eol::Lf);
        let new = INSTANCE.replace("<footer>Pie común</footer>", "<footer>Pie nuevo</footer>");
        assert!(replace_page_unlocked(&mut page, &new, StepName::new("step.update_from_template").arg("file", "Templates/base.dwt")));
        assert!(page.dirty && page.doc.to_saved_html().html.contains("Pie nuevo"));
        assert!(matches!(page.undo_log.last(), Some(Step::Doc)));
        page.history.undo(&mut page.doc).expect("se deshace");
        assert_eq!(page.doc.to_saved_html().html, INSTANCE);
    }

    #[test]
    fn an_item_inside_the_fixed_part_is_updated() {
        let old = "<!-- #BeginLibraryItem \"/Library/pie.lbi\" --><p>Viejo</p><!-- #EndLibraryItem -->";
        let html = INSTANCE.replace("<footer>Pie común</footer>", &format!("<footer>{old}</footer>"));
        let mut page = Page::new(11, Document::parse(&html), Some(PathBuf::from("a.html")), None, FileEncoding::UTF8, Eol::Lf);
        let new = library_update(&html, "a.html", "<meta charset=\"utf-8\">\n<p>Nuevo</p>", "Library/pie.lbi", &in_t).expect("cambia");
        assert_eq!(new, html.replace("Viejo", "Nuevo"));
        assert!(replace_page_unlocked(&mut page, &new, StepName::new("step.update_from_library").arg("file", "Library/pie.lbi")));
        assert_eq!(page.doc.to_saved_html().html, new);
        page.history.undo(&mut page.doc).expect("se deshace");
        assert_eq!(page.doc.to_saved_html().html, html);
        assert_eq!(library_update(&new, "a.html", "<p>Nuevo</p>", "Library/pie.lbi", &in_t), None);
    }

    #[test]
    fn an_item_reaches_each_page_with_its_links_and_its_line_ends() {
        let page = "<body>\r\n<!-- #BeginLibraryItem \"/Library/pie.lbi\" --><!-- #EndLibraryItem -->\r\n</body>\r\n";
        let item = "<p>\n<img src=\"../img/a.png\"><a href=\"/x.html\">x</a></p>";
        let at = |rel: &str| library_update(page, rel, item, "Library/pie.lbi", &in_t).expect("cambia");
        assert!(at("blog/p.html").contains("--><p>\r\n<img src=\"../img/a.png\"><a href=\"/x.html\">x</a></p><!--"), "{}", at("blog/p.html"));
        assert!(at("index.html").contains("<img src=\"img/a.png\">"));
        assert!(at("a/b/p.html").contains("<img src=\"../../img/a.png\">"));
    }

    #[test]
    fn a_piece_of_a_page_becomes_a_library_item() {
        let html = "<html><head></head><body>\r\n<h1>Uno</h1>\r\n<footer>\r\n<img src=\"../img/a.png\"></footer>\r\n<table><tr><td>x</td></tr></table></body></html>";
        let doc = Document::parse(html);
        let range = |doc: &Document, html: &str, tag: &str| doc.source_index(html).unwrap().outer_range(doc.find_tag(tag).unwrap()).unwrap();
        let (page, file) = make_library_item(html, range(&doc, html, "footer"), "blog/x.html", "Library/pie.lbi", "utf-8", &in_t).expect("vale");
        assert_eq!(page, html.replace("<footer>", "<!-- #BeginLibraryItem \"/Library/pie.lbi\" --><footer>").replace("</footer>", "</footer><!-- #EndLibraryItem -->"));
        assert_eq!(file, "<meta charset=\"utf-8\">\r\n<footer>\r\n<img src=\"../img/a.png\"></footer>");
        // Desde una página de la raíz, el enlace se reescribe; y al volver a ella es el de antes.
        let root = html.replace("../img", "img");
        let at = range(&Document::parse(&root), &root, "footer");
        let (page, file) = make_library_item(&root, at, "index.html", "Library/pie.lbi", "utf-8", &in_t).expect("vale");
        assert!(file.contains("src=\"../img/a.png\""));
        assert_eq!(library_update(&page, "index.html", &file, "Library/pie.lbi", &in_t), None);
        // Con `<base>`, desde donde ella dice; si no es una carpeta del sitio, desde la raíz.
        for (base, in_page, in_item) in [("/t/", "img/a.png", "../t/img/a.png"), ("https://x.example/", "img/a.png", "../img/a.png"), ("/misitio/", "img/a.png", "../img/a.png")] {
            let based = root.replace("<head>", &format!("<head><base href=\"{base}\">"));
            let at = range(&Document::parse(&based), &based, "footer");
            let (page, file) = make_library_item(&based, at, "blog/x.html", "Library/pie.lbi", "utf-8", &in_t).expect("vale");
            assert!(file.contains(&format!("src=\"{in_item}\"")), "{file}");
            assert!(page.contains(&format!("src=\"{in_page}\"")));
            assert_eq!(library_update(&page, "blog/x.html", &file, "Library/pie.lbi", &in_t), None, "{base}");
        }
        // Una fila suelta no se podría abrir: el analizador la pierde fuera de su tabla.
        assert_eq!(make_library_item(html, range(&doc, html, "tr"), "a.html", "Library/f.lbi", "utf-8", &in_t), None);
        // Ni con otro elemento dentro, ni dentro de otro, ni con una región de plantilla.
        let all = page.find("<body>").unwrap() + 6..page.find("</body>").unwrap();
        assert_eq!(make_library_item(&page, all, "index.html", "Library/z.lbi", "utf-8", &in_t), None);
        let img = range(&Document::parse(&page), &page, "img");
        assert_eq!(make_library_item(&page, img, "index.html", "Library/z.lbi", "utf-8", &in_t), None);
        let body = range(&Document::parse(INSTANCE), INSTANCE, "body");
        assert_eq!(make_library_item(INSTANCE, body, "a.html", "Library/z.lbi", "utf-8", &in_t), None);
    }

    #[test]
    fn a_text_tab_of_a_page_keeps_its_items() {
        let html = "<body><h1>a</h1><!-- #BeginLibraryItem \"/Library/pie.lbi\" --><p>x</p><!-- #EndLibraryItem --></body>";
        assert_eq!(tab_refuses("a.html", html, &html.replace("<p>x", "<p>y")), Some(t!("status.library_locked", file = "/Library/pie.lbi")));
        assert_eq!(tab_refuses("a.html", html, &html.replace("<h1>a", "<h1>b")), None);
        for free in ["a.aspx", "a.css", "a.txt"] {
            assert_eq!(tab_refuses(free, html, ""), None);
            assert_eq!(tab_refuses(free, html, &html.replace("<p>x", "<p>y")), None);
        }
        assert_eq!(tab_refuses("a.html", INSTANCE, &INSTANCE.replace("Pie común</footer>", "Otro</footer>")), Some(t("status.template_locked")));
    }

    #[test]
    fn an_item_is_inserted_with_its_marks_and_its_links() {
        let lbi = "<meta charset=\"utf-8\">\n<footer><img src=\"../img/a.png\"></footer>";
        let html = "<!DOCTYPE html>\n<html><head><title>x</title></head><body>\n<h1>Uno</h1>\n</body></html>\n";
        let fragment = library_copy(html, "blog/p.html", lbi, "Library/pie.lbi", &in_t).expect("vale");
        assert_eq!(fragment, "<!-- #BeginLibraryItem \"/Library/pie.lbi\" --><footer><img src=\"../img/a.png\"></footer><!-- #EndLibraryItem -->");
        let doc = Document::parse(html);
        let new = doc.with_pasted(html, doc.find_tag("h1").unwrap(), &fragment, 2).expect("se pega");
        // Las marcas sobreviven al documento.
        assert_eq!(library::items(&Document::parse(&new).to_saved_html().html).len(), 1);
        assert_eq!(library_copy(html, "p.html", &fragment, "Library/otro.lbi", &in_t), None, "no se anidan");
        assert_eq!(library_copy(html, "p.html", html, "Library/otro.lbi", &in_t), None, "ni una página entera");
        assert_eq!(library_copy(html, "p.html", "<p>x</p><!-- #EndLibraryItem -->", "Library/otro.lbi", &in_t), None, "ni marcas sueltas");
    }

    #[test]
    fn a_page_is_detached_from_its_template_in_one_step() {
        assert!(POPUP_HTML_SRC.contains("data-msg=\"DetachTemplate\""));
        let mut page = Page::new(1, Document::parse(INSTANCE), None, None, FileEncoding::UTF8, Eol::Lf);
        let (step, from) = detach_template_step(&page.doc).expect("sale de una plantilla");
        assert_eq!(from, "/Templates/base.dwt");
        assert!(matches!(execute_guarded(&mut page, step, Guard::Unlocked), Ran::Done(_)));
        let html = page.doc.to_saved_html().html;
        assert!(!html.contains("Instance") && html.contains("<footer>Pie común</footer>"), "{html}");
        assert!(page.doc.template_locked(&html).is_empty());
        assert!(detach_template_step(&page.doc).is_none(), "ya separada");
        page.history.undo(&mut page.doc);
        assert_eq!(page.doc.to_saved_html().html, INSTANCE);
        // En una página de servidor no hay plantilla que valga.
        assert!(detach_template_step(&Document::parse_in(INSTANCE, Dialect::Server)).is_none());
    }

    const APPLY_TPL: &str = "<!DOCTYPE html>\r\n<html lang=\"es\"><head><meta charset=\"utf-8\">\r\n<!-- TemplateBeginEditable name=\"t\" --><title>S</title><!-- TemplateEndEditable -->\r\n<link rel=\"stylesheet\" href=\"../css/main.css\">\r\n</head>\r\n<body><a href=\"../index.html\">Inicio</a><!-- TemplateBeginEditable name=\"main\" -->x<!-- TemplateEndEditable --></body></html>\r\n";

    #[test]
    fn a_template_is_applied_with_its_links() {
        let (root, _) = layout_fixture("apply");
        fs::write(root.join("Templates/base.dwt"), APPLY_TPL).unwrap();
        let page = "<!DOCTYPE html>\n<html lang=\"es\"><head><title>P</title><link rel=\"stylesheet\" href=\"../css/main.css\"></head>\n<body><img src=\"../img/a.png\"><a href=\"y.html\">y</a></body></html>\n";
        let run = |rel: &str, enc: FileEncoding, region: &str| apply_template_text(&root, rel, page, "blog/x.html", enc, region);
        let out = run("Templates/base.dwt", FileEncoding::UTF8, "main").expect("se aplica");
        assert_eq!(out.html.matches("href=\"../css/main.css\"").count(), 1);
        assert!(out.html.contains("href=\"../index.html\"") && out.html.contains("<img src=\"../img/a.png\"><a href=\"y.html\">"), "{}", out.html);
        assert_eq!(template::template_of(&out.html).as_deref(), Some("/Templates/base.dwt"));
        assert!(!out.html.contains('\r') && out.lost.is_empty(), "{:?}", out.lost);
        // Desde la raíz, los de la plantilla se escriben de otra forma.
        let top = apply_template_text(&root, "Templates/base.dwt", "<body>a</body>", "index.html", FileEncoding::UTF8, "main").unwrap();
        assert!(top.html.contains("href=\"css/main.css\"") && top.html.contains("href=\"index.html\""));
        // Otra codificación: se dice cuáles y no se aplica.
        let latin = encoding::decode("a.html", b"\xe9").unwrap().1;
        let why = run("Templates/base.dwt", latin, "main").unwrap_err();
        assert!(why.contains(latin.name()) && why.contains("UTF-8"), "{why}");
        // Cambiar de plantilla nombra lo escrito fuera de sus regiones, y no los enlaces ajustados.
        fs::write(root.join("Templates/dos.dwt"), APPLY_TPL.replace("Inicio", "Portada")).unwrap();
        let swap = |page: &str| apply_template_text(&root, "Templates/dos.dwt", page, "blog/x.html", FileEncoding::UTF8, "main").unwrap().lost;
        assert!(swap(&out.html).is_empty(), "{:?}", swap(&out.html));
        assert!(swap(&out.html.replace("</body>", "<p>Fuera</p></body>")).iter().any(|l| l.contains("Fuera")));
        assert!(swap(&out.html.replace("base.dwt", "ida.dwt")).iter().any(|l| l.contains("ida.dwt")));
        // Lo que no es una plantilla de la carpeta, o ya no está.
        for bad in ["index.html", "../fuera.dwt", "Templates/no.dwt", "blog/otra.dwt"] {
            assert!(run(bad, FileEncoding::UTF8, "main").is_err(), "{bad}");
        }
    }

    #[test]
    fn applying_a_template_is_one_step() {
        let mut page = Page::new(1, Document::parse(INSTANCE), None, None, FileEncoding::UTF8, Eol::Lf);
        let new = temiktli_core::apply::apply(&lf(APPLY_TPL), "/Templates/otra.dwt", INSTANCE, "main").unwrap().html;
        let step = apply_template_step(&page.doc, &new, "Templates/otra.dwt");
        assert!(matches!(execute_guarded(&mut page, step, Guard::Unlocked), Ran::Done(_)));
        assert_eq!(page.doc.to_saved_html().html, new);
        assert!(new.contains("Pie común propio"));
        page.history.undo(&mut page.doc);
        assert_eq!(page.doc.to_saved_html().html, INSTANCE);
    }

    #[test]
    fn only_a_page_can_take_a_template() {
        for rel in ["index.html", "blog/x.HTM"] {
            assert!(takes_template(rel), "{rel}");
        }
        for rel in ["Templates/base.dwt", "Library/pie.lbi", "a.aspx", "a.master", "a.css", "a.txt", ""] {
            assert!(!takes_template(rel), "{rel}");
        }
    }

    #[test]
    fn templates_are_listed_with_their_regions() {
        let (root, _) = layout_fixture("applylist");
        fs::write(root.join("Templates/base.dwt"), APPLY_TPL).unwrap();
        fs::write(root.join("Templates/mala.dwt"), "<p>x</p>").unwrap();
        fs::write(root.join("Templates/nota.html"), "x").unwrap();
        fs::write(root.join("blog/suelta.dwt"), APPLY_TPL).unwrap();
        let list = template_choices(&root, None);
        assert_eq!(list.len(), 2, "{list:?}");
        assert_eq!((list[0].path.as_str(), list[0].regions.as_slice(), &list[0].error), ("Templates/base.dwt", &["main".to_string()][..], &None));
        assert_eq!(list[1].path, "Templates/mala.dwt");
        assert!(list[1].regions.is_empty() && list[1].error.is_some());
    }

    #[test]
    fn the_menus_speak_the_library_messages() {
        assert!(PANEL_HTML_SRC.contains("library: ['InsertLibraryItem'"));
        for msg in ["OpenLibraryItem", "DetachLibraryItem"] {
            assert!(POPUP_HTML_SRC.contains(&format!("data-msg=\"{msg}\"")), "{msg}");
        }
        assert!(POPUP_HTML_SRC.contains("'CreateLibraryItem'"));
    }

    #[test]
    fn linked_files_are_resolved_without_duplicates_and_outside_the_root_cannot_be_opened() {
        let base = std::env::temp_dir().join(format!("tk-linked-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("web");
        fs::create_dir_all(root.join("css")).unwrap();
        fs::create_dir_all(root.join("blog")).unwrap();
        fs::write(root.join("css").join("a.css"), "").unwrap();
        fs::write(base.join("fuera.css"), "").unwrap();
        let names = ["../css/a.css", "../css/./a.css", "/css/a.css", "../../fuera.css", "../css/no.css"];
        let got = linked_entries(names.iter().map(|n| n.to_string()).collect(), &relink::LinkBase::of("", "blog/x.html", &in_t), &root, &root.join("blog"), Path::is_file);
        let shown: Vec<(&str, Linked)> = got.iter().map(|(n, _, state)| (n.as_str(), *state)).collect();
        // La subcarpeta sube a css/a.css (una vez, aunque se escriba de tres maneras); lo de fuera de
        // la raíz existe pero no se abre; lo que no existe, tampoco.
        assert_eq!(shown, vec![("../css/a.css", Linked::Opens), ("../../fuera.css", Linked::Outside), ("../css/no.css", Linked::Missing)]);
        assert_eq!(site::file_key(&got[0].1), site::file_key(&root.join("css").join("a.css")));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_rename_leaves_alone_the_buffers_of_another_site() {
        let base = std::env::temp_dir().join(format!("tk-move-buffers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (web, other) = (base.join("web"), base.join("otro"));
        for root in [&web, &other] {
            fs::create_dir_all(root.join("css")).unwrap();
            fs::write(root.join("css").join("main.css"), "").unwrap();
        }
        // El mismo nombre en los dos sitios; se renombra el de `web`.
        let mut files = vec![tab(&other, "css/main.css", "o{}"), tab(&web, "css/main.css", "w{}")];
        let (foreign_key, foreign_abs) = (files[0].key.clone(), files[0].abs.clone());
        let rels: Vec<(PathBuf, String)> = files.iter().filter_map(|c| Some((c.key.clone(), buffer_rel(&web, c)?))).collect();
        fs::rename(web.join("css").join("main.css"), web.join("css").join("new.css")).unwrap();
        let moves = move_buffers(&mut files, &web, &rels, ("css/main.css", "css/new.css"), false);
        assert_eq!((&files[0].key, &files[0].abs, files[0].rel.as_str()), (&foreign_key, &foreign_abs, "css/main.css"), "el del otro sitio sigue en su archivo");
        assert_eq!((files[1].key.clone(), files[1].rel.as_str()), (site::file_key(&web.join("css").join("new.css")), "css/new.css"));
        assert_eq!(moves.len(), 1, "{moves:?}");
        assert_eq!((moves[0].old.as_str(), moves[0].now.as_str()), ("css/main.css", "css/new.css"));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn the_file_tree_marks_only_the_open_files_of_its_site() {
        let base = std::env::temp_dir().join("tk-open-list");
        let mut foreign = tab(&base.join("otro"), "css/main.css", "o{}");
        foreign.text.push(' ');
        let files = [foreign, tab(&base.join("web"), "js/app.js", "x"), tab(&base.join("web").join("blog"), "b.css", "b{}")];
        let shown: Vec<(String, bool)> = open_list(&files, Some(&base.join("web"))).into_iter().map(|c| (c.path, c.dirty)).collect();
        assert_eq!(shown, vec![("js/app.js".to_string(), false), ("blog/b.css".to_string(), false)]);
        assert!(open_list(&files, None).is_empty(), "sin sitio no hay árbol que marcar");
    }

    #[test]
    fn a_buffer_opened_from_an_inner_site_has_its_path_in_the_outer_one() {
        let base = std::env::temp_dir().join(format!("tk-buffer-rel-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("web").join("Blog")).unwrap();
        fs::write(base.join("web").join("Blog").join("A.css"), "").unwrap();
        // Abierto con `web/Blog` como sitio: en `web` es `Blog/A.css`, y fuera de él no es nada.
        let c = tab(&base.join("web").join("Blog"), "A.css", "");
        assert_eq!(buffer_rel(&base.join("web").join("Blog"), &c).as_deref(), Some("A.css"));
        assert_eq!(buffer_rel(&base.join("web"), &c).as_deref(), Some("Blog/A.css"));
        assert_eq!(buffer_rel(&base.join("otro"), &c), None);
        // Uno nuevo, aún sin archivo, también es de su sitio.
        let new = tab(&base.join("web"), "js/nuevo.js", "");
        assert_eq!(buffer_rel(&base.join("web"), &new).as_deref(), Some("js/nuevo.js"));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn the_delete_and_replace_dialogs_count_the_open_pages_left_without_a_file() {
        let text = delete_summary("blog", true, &fileops::Impact::default(), 0, 2);
        assert!(text.contains("2 open pages") && text.contains("without a file"), "{text}");
        assert!(!delete_summary("blog", true, &fileops::Impact::default(), 0, 0).contains("without a file"));
        let mut p = plan("a.html", "b.html", false);
        p.exists = true;
        let text = replace_text(&p, 0, 1);
        assert!(text.contains("1 open page ") && text.contains("without a file"), "{text}");
    }
}

// ---------- Ventana ----------

/// El destino del próximo elemento para el lienzo. Se calcula como un bloque genérico (`div`):
/// es lo que ocurre con casi todas las etiquetas; las que tienen reglas propias (`li`, `td`,
/// `title`…) se colocan al insertarlas y el mensaje de estado lo dice.
fn insert_mark(doc: &Document, selection: Option<NodeId>) -> Patch {
    match doc.insertion_point("div", selection) {
        Ok((parent, index)) => Patch::InsertMark { parent: Some(parent), index },
        Err(_) => Patch::InsertMark { parent: None, index: 0 },
    }
}

/// Lado (px) de `assets/icon-64.rgba`: píxeles RGBA crudos, sin cabecera.
const ICON_SIDE: u32 = 64;

/// Icono de la ventana (barra de título, barra de tareas, Alt+Tab).
fn window_icon() -> Option<tao::window::Icon> {
    tao::window::Icon::from_rgba(include_bytes!("../assets/icon-64.rgba").to_vec(), ICON_SIDE, ICON_SIDE).ok()
}

/// Espacio mínimo (lógico) que la ventana inicial deja libre bajo ella, sobre la barra de tareas.
const BOTTOM_MARGIN_LOGICAL: f64 = 20.0;

/// Área útil (sin la barra de tareas) del monitor en el que está `window`, como
/// `(izq, arr, der, abajo)` físicos. Con varios monitores las coordenadas pueden ser negativas.
#[cfg(windows)]
fn monitor_work_area(window: &Window) -> Option<(i32, i32, i32, i32)> {
    use std::ffi::c_void;
    use tao::platform::windows::WindowExtWindows;
    #[repr(C)]
    struct Rect32 {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[repr(C)]
    struct MonitorInfo {
        size: u32,
        monitor: Rect32,
        work: Rect32,
        flags: u32,
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MonitorFromWindow(hwnd: *mut c_void, flags: u32) -> *mut c_void;
        fn GetMonitorInfoW(monitor: *mut c_void, info: *mut MonitorInfo) -> i32;
    }
    const MONITOR_DEFAULTTONEAREST: u32 = 0x0000_0002;
    let zero = || Rect32 { left: 0, top: 0, right: 0, bottom: 0 };
    let mut info = MonitorInfo { size: std::mem::size_of::<MonitorInfo>() as u32, monitor: zero(), work: zero(), flags: 0 };
    // SAFETY: `hwnd` es la ventana viva de `window`; `info` es un MONITORINFO válido, con su
    // tamaño puesto, vivo durante la llamada, que solo escribe en él.
    let ok = unsafe {
        let monitor = MonitorFromWindow(window.hwnd() as *mut c_void, MONITOR_DEFAULTTONEAREST);
        !monitor.is_null() && GetMonitorInfoW(monitor, &mut info) != 0
    };
    let r = &info.work;
    (ok && r.right > r.left && r.bottom > r.top).then_some((r.left, r.top, r.right, r.bottom))
}

/// Fuera de Windows no hay área útil: el monitor entero en el que está `window` (o el principal).
#[cfg(not(windows))]
fn monitor_work_area(window: &Window) -> Option<(i32, i32, i32, i32)> {
    let m = window.current_monitor().or_else(|| window.primary_monitor())?;
    let (p, s) = (m.position(), m.size());
    Some((p.x, p.y, p.x + s.width as i32, p.y + s.height as i32))
}

/// La posición de `rect` (x, y, ancho, alto) movida lo justo para que quepa en `area`
/// (izq, arr, der, abajo). Si es más grande que el área, queda pegada arriba a la izquierda.
fn place_inside(rect: (i32, i32, u32, u32), area: (i32, i32, i32, i32)) -> (i32, i32) {
    let (x, y, w, h) = rect;
    let x = x.min(area.2.saturating_sub(w as i32)).max(area.0);
    let y = y.min(area.3.saturating_sub(h as i32)).max(area.1);
    (x, y)
}

/// Tamaño y posición exteriores `(x, y, ancho, alto)` para una ventana de `outer` (ancho, alto)
/// dentro de `area` (izq, arr, der, abajo): se encoge lo justo para dejar `margin` libre abajo y
/// se centra en lo que queda.
fn fit_rect(outer: (u32, u32), area: (i32, i32, i32, i32), margin: i32) -> (i32, i32, u32, u32) {
    let avail_w = (area.2 - area.0).max(1) as u32;
    let avail_h = (area.3 - area.1 - margin).max(1) as u32;
    let (w, h) = (outer.0.min(avail_w), outer.1.min(avail_h));
    let x = area.0 + ((avail_w - w) / 2) as i32;
    let y = area.1 + ((avail_h - h) / 2) as i32;
    (x, y, w, h)
}

/// Acomoda la ventana para que no se salga de su monitor ni tape la barra de tareas: la encoge
/// solo si no cabe. Con `center` (la principal, recién creada) la centra en el monitor; sin él
/// (una ventana que acaba de crecer) la mueve lo justo para meterla dentro.
fn fit_window_to_screen(window: &Window, center: bool) {
    let Some(area) = monitor_work_area(window) else { return };
    let margin = (BOTTOM_MARGIN_LOGICAL * window.scale_factor()).round() as i32;
    let outer = window.outer_size();
    let (x, y, w, h) = fit_rect((outer.width, outer.height), area, margin);
    if (w, h) != (outer.width, outer.height) {
        // El marco y la barra de título no cuentan en el tamaño interior: se resta la diferencia.
        let inner = window.inner_size();
        window.set_inner_size(PhysicalSize::new(
            inner.width.saturating_sub(outer.width - w).max(1),
            inner.height.saturating_sub(outer.height - h).max(1),
        ));
    }
    if center {
        window.set_outer_position(PhysicalPosition::new(x, y));
        return;
    }
    let Ok(at) = window.outer_position() else { return };
    let inside = place_inside((at.x, at.y, w, h), (area.0, area.1, area.2, area.3 - margin));
    if inside != (at.x, at.y) {
        window.set_outer_position(PhysicalPosition::new(inside.0, inside.1));
    }
}

fn rect(x: i32, y: i32, w: u32, h: u32) -> Rect {
    Rect {
        position: Position::Physical(PhysicalPosition::new(x, y)),
        size: Size::Physical(PhysicalSize::new(w, h)),
    }
}

/// Pinta de negro el fondo de la ventana que no cubre ningún webview. Al cambiar el tamaño o
/// la posición de un webview, Windows deja ahí lo que había antes (p. ej. una franja blanca
/// del lienzo cuando se estrecha). Los webviews son ventanas hijas y quedan excluidos del
/// pintado, así que solo se toca el hueco.
#[cfg(windows)]
fn paint_window_background(window: &Window) {
    use tao::platform::windows::WindowExtWindows;
    use std::ffi::c_void;
    #[repr(C)]
    struct Rc {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetDC(hwnd: *mut c_void) -> *mut c_void;
        fn ReleaseDC(hwnd: *mut c_void, hdc: *mut c_void) -> i32;
        fn GetClientRect(hwnd: *mut c_void, rect: *mut Rc) -> i32;
        fn FillRect(hdc: *mut c_void, rect: *const Rc, brush: *mut c_void) -> i32;
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateSolidBrush(color: u32) -> *mut c_void;
        fn DeleteObject(object: *mut c_void) -> i32;
    }
    // COLORREF es 0x00BBGGRR: #2b2f36, un gris oscuro que se lee como divisor entre vistas.
    const BACKGROUND: u32 = 0x0036_2f2b;
    let hwnd = window.hwnd() as *mut c_void;
    let mut r = Rc { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: `hwnd` es la ventana viva de `window`; el DC y el pincel creados aquí se
    // liberan antes de salir.
    unsafe {
        if GetClientRect(hwnd, &mut r) == 0 {
            return;
        }
        let hdc = GetDC(hwnd);
        if hdc.is_null() {
            return;
        }
        let brush = CreateSolidBrush(BACKGROUND);
        FillRect(hdc, &r, brush);
        DeleteObject(brush);
        ReleaseDC(hwnd, hdc);
    }
}

#[cfg(not(windows))]
fn paint_window_background(_window: &Window) {}

/// Mientras se arrastra el divisor, el ratón se «captura» para seguir recibiendo sus
/// movimientos aunque pase por encima de un webview (que de otro modo se los quedaría).
#[cfg(windows)]
fn capture_mouse(window: &Window, on: bool) {
    use std::ffi::c_void;
    use tao::platform::windows::WindowExtWindows;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetCapture(hwnd: *mut c_void) -> *mut c_void;
        fn ReleaseCapture() -> i32;
    }
    // SAFETY: `hwnd` es la ventana viva de `window`; ambas llamadas solo afectan al ratón.
    unsafe {
        if on {
            SetCapture(window.hwnd() as *mut c_void);
        } else {
            ReleaseCapture();
        }
    }
}

#[cfg(not(windows))]
fn capture_mouse(_window: &Window, _on: bool) {}

/// Zonas de la ventana: lienzo arriba o a la izquierda y código debajo o a la derecha (si está
/// abierto); con «Código primero», al revés. El panel, de ancho fijo, a la derecha. Con
/// `viewport`, el lienzo tiene ese ancho lógico (recortado al espacio disponible) y queda centrado.
struct Layout {
    toolbar: Rect,
    canvas: Rect,
    code: Rect,
    panel: Rect,
}

fn layout(window: &Window, shape: &Shape) -> Layout {
    let size = window.inner_size();
    let z = boxes((size.width, size.height), window.scale_factor(), shape);
    Layout {
        toolbar: rect(z.toolbar.0, z.toolbar.1, z.toolbar.2, z.toolbar.3),
        canvas: rect(z.canvas.0, z.canvas.1, z.canvas.2, z.canvas.3),
        code: rect(z.code.0, z.code.1, z.code.2, z.code.3),
        panel: rect(z.panel.0, z.panel.1, z.panel.2, z.panel.3),
    }
}

/// Alto (lógico) de la fila de menús.
const MENU_ROW_LOGICAL: f64 = 38.0;
/// Alto (lógico) de la franja de avisos, bajo los menús: el último aviso se queda ahí, entero,
/// hasta la siguiente acción.
const STATUS_ROW_LOGICAL: f64 = 24.0;
/// Alto (lógico) de la fila de pestañas de páginas y archivos, bajo los menús.
const TABS_ROW_LOGICAL: f64 = 30.0;
/// Alto (lógico) de la fila de archivos enlazados de la página activa, bajo las pestañas (solo
/// está cuando la página enlaza algo).
const LINKED_ROW_LOGICAL: f64 = 24.0;

/// Alto (lógico) de la barra de herramientas: menús, pestañas, la fila de enlazados si la hay
/// (`linked_row`) y la franja de avisos.
fn toolbar_logical(linked_row: bool) -> f64 {
    MENU_ROW_LOGICAL + TABS_ROW_LOGICAL + if linked_row { LINKED_ROW_LOGICAL } else { 0.0 } + STATUS_ROW_LOGICAL
}

/// Tamaño mínimo (lógico, con la escala al 100 %) de la ventana principal. Por debajo de esto la
/// fila de menús no cabe (en alemán ocupa unos 700 px) y se recortaría.
const MAIN_MIN_LOGICAL: (f64, f64) = (760.0, 480.0);
/// Tamaño mínimo (lógico, con la escala al 100 %) de la ventana Preferencias.
const PREFS_MIN_LOGICAL: (f64, f64) = (560.0, 400.0);

/// El tamaño mínimo de una ventana con la escala `ui`.
fn min_size((w, h): (f64, f64), ui: f64) -> LogicalSize<f64> {
    LogicalSize::new(w * ui, h * ui)
}

/// Lo que la barra de título y el marco quitan (lógico) al alto y al ancho útil de la pantalla.
const CHROME_LOGICAL: (f64, f64) = (16.0, 32.0);

/// El mínimo de una ventana, `base * ui`, sin pasar de lo que cabe en una pantalla de `screen`
/// píxeles físicos (con factor `scale`): se le resta el marco, la barra de título y el margen
/// inferior de `fit_window_to_screen`.
fn capped_min_size(base: (f64, f64), ui: f64, screen: Option<(u32, u32)>, scale: f64) -> LogicalSize<f64> {
    let want = min_size(base, ui);
    let Some((sw, sh)) = screen else { return want };
    let max_w = f64::from(sw) / scale - CHROME_LOGICAL.0;
    let max_h = f64::from(sh) / scale - CHROME_LOGICAL.1 - BOTTOM_MARGIN_LOGICAL;
    LogicalSize::new(want.width.min(max_w.max(1.0)), want.height.min(max_h.max(1.0)))
}

/// El tamaño (físico) del área útil del monitor donde está `window`.
fn screen_size(window: &Window) -> Option<(u32, u32)> {
    let a = monitor_work_area(window)?;
    Some(((a.2 - a.0) as u32, (a.3 - a.1) as u32))
}

/// `scale` ya trae la escala de la interfaz multiplicada por el factor del sistema.
fn toolbar_px(scale: f64, linked_row: bool) -> u32 {
    (toolbar_logical(linked_row) * scale).round() as u32
}

/// El tamaño mínimo (lógico, con la escala al 100 %) de la ventana principal: el de siempre y,
/// con la fila de enlazados a la vista, lo que ella ocupa (el lienzo y el código no pierden su mínimo).
fn main_min_logical(linked_row: bool) -> (f64, f64) {
    (MAIN_MIN_LOGICAL.0, MAIN_MIN_LOGICAL.1 + if linked_row { LINKED_ROW_LOGICAL } else { 0.0 })
}

/// Dónde acaba la fila de menús: de ahí cuelgan los menús desplegables (tapan la franja de avisos).
fn menu_row_px(scale: f64) -> u32 {
    (MENU_ROW_LOGICAL * scale).round() as u32
}

/// La pantalla de inicio: un menú más de la vista de menús, que no cuelga de ningún botón.
const START_MENU: &str = "start";

/// Dónde cae el menú flotante `name`: bajo la barra, con su borde izquierdo en `x_css` (lógico)
/// pero sin salirse de la ventana. Su tamaño (lógico) es el que el propio menú dijo que
/// necesita (`measured`); hasta entonces, una estimación según el menú. La pantalla de inicio
/// va centrada a lo ancho y, a lo alto, a un tercio del espacio libre.
fn popup_px(size: (u32, u32), scale: f64, ui: f64, name: &str, x_css: f64, measured: Option<(f64, f64)>) -> Px {
    // El menú vive en una vista con zoom `ui`: sus medidas en CSS son lógicas de esa vista.
    let scale = scale * ui;
    let (w_css, h_css) = measured.unwrap_or(match name {
        START_MENU | recovery::TOOL => (420.0, 300.0),
        // Una entrada más (Preferencias…) que antes: el propio menú da luego su tamaño exacto.
        "file" => (240.0, 150.0),
        "edit" => (260.0, 150.0),
        "tags" => (260.0, 520.0),
        "snippets" => (300.0, 260.0),
        "view" => (240.0, 120.0),
        "search" | "review" => (470.0, 540.0),
        _ => (340.0, 200.0),
    });
    let bar = menu_row_px(scale);
    let w = ((w_css * scale) as u32).min(size.0);
    let h = ((h_css * scale) as u32).min(size.1.saturating_sub(bar));
    if name == START_MENU || name == recovery::TOOL {
        let free = size.1.saturating_sub(bar).saturating_sub(h);
        return (((size.0 - w) / 2) as i32, (bar + free / 3) as i32, w, h);
    }
    let x = ((x_css * scale) as i32).clamp(0, (size.0 - w) as i32);
    (x, bar as i32, w, h)
}

/// El alto, en px CSS de la vista de menús (con zoom `ui`), que queda bajo la fila de menús: lo
/// más que puede bajar un submenú sin salirse de la ventana.
fn popup_room_css(size: (u32, u32), scale: f64, ui: f64) -> f64 {
    let scale = scale * ui;
    f64::from(size.1.saturating_sub(menu_row_px(scale))) / scale
}

/// Rectángulo `(x, y, ancho, alto)` en píxeles físicos.
type Px = (i32, i32, u32, u32);

/// Cuánto ocupa la vista de código: fracción del alto (debajo) o del ancho (al lado).
#[derive(Clone, Copy, PartialEq, Debug)]
struct Fractions {
    below: f64,
    side: f64,
}

impl Default for Fractions {
    fn default() -> Self {
        Self { below: 0.38, side: 0.45 }
    }
}

impl Fractions {
    fn of(p: &Prefs) -> Self {
        Self { below: p.split_below, side: p.split_side }
    }
}

/// Sanea `next` (por si no pasó por `Prefs::from_value`) y dice qué hay que mover en la ventana,
/// comparando con lo que se ve ahora (`current`): la disposición si es otra y los divisores si
/// cambió alguno.
fn apply_prefs(current: (Arrangement, Fractions), next: Prefs) -> (Prefs, Option<Arrangement>, Option<Fractions>) {
    let next = Prefs::from_value(&serde_json::to_value(&next).expect("json"));
    let arrangement = Arrangement::parse(&next.layout).filter(|a| *a != current.0);
    let fractions = (Fractions::of(&next) != current.1).then(|| Fractions::of(&next));
    (next, arrangement, fractions)
}

/// Guarda `prefs` en `config.json` leyéndolo antes, para no pisar el resto de la configuración.
fn store_prefs(path: &Path, prefs: &Prefs) -> Result<(), String> {
    let mut cfg = config::load(path);
    cfg.prefs = prefs.clone();
    config::save(path, &cfg)
}

/// Un cambio de preferencias hecho fuera de la ventana Preferencias.
#[derive(Clone, Copy, Debug)]
enum PrefChange {
    /// Vista → Disposición o la barra.
    Layout(Arrangement),
    /// Soltar el divisor.
    Split(Fractions),
    /// La casilla `autorev` del menú Revisión.
    AutoReview(bool),
    /// Ctrl + `+`/`-`/`0`, Ctrl + rueda o Vista → Zoom: `+1` acerca, `-1` aleja, `0` vuelve a 100 %.
    Zoom(i32),
    /// La casilla Vista → Código primero.
    CodeFirst(bool),
    /// Vista → Caracteres invisibles.
    Invisibles(bool),
}

/// El cambio que da la vuelta a la preferencia `name`, o `None` si no es una de las que tienen tecla.
fn toggled_pref(prefs: &Prefs, name: &str) -> Option<PrefChange> {
    match name {
        "code_first" => Some(PrefChange::CodeFirst(!prefs.code_first)),
        "show_invisibles" => Some(PrefChange::Invisibles(!prefs.show_invisibles)),
        _ => None,
    }
}

/// Anota `change` en `prefs`. Devuelve si cambió algo (y entonces hay que guardar y repartir).
fn note_pref(prefs: &mut Prefs, change: PrefChange) -> bool {
    match change {
        PrefChange::Layout(a) if prefs.layout != a.name() => prefs.layout = a.name().to_string(),
        PrefChange::Split(f) if Fractions::of(prefs) != f => {
            prefs.split_below = f.below;
            prefs.split_side = f.side;
        }
        PrefChange::AutoReview(on) if prefs.review_on_save != Some(on) => prefs.review_on_save = Some(on),
        PrefChange::Zoom(step) => {
            let before = prefs.canvas_zoom;
            prefs.step_zoom(step);
            if prefs.canvas_zoom == before {
                return false;
            }
        }
        PrefChange::CodeFirst(on) if prefs.code_first != on => prefs.code_first = on,
        PrefChange::Invisibles(on) if prefs.show_invisibles != on => prefs.show_invisibles = on,
        _ => return false,
    }
    true
}

/// Si el zoom pendiente (`due`) ya debe guardarse a la hora `now`.
fn zoom_save_ready(due: Option<Instant>, now: Instant) -> bool {
    due.is_some_and(|due| due <= now)
}

/// Lo que la vista guardaba antes en `localStorage` solo rellena lo que `Prefs` aún no tiene.
/// Devuelve si cambió algo.
fn merge_legacy(prefs: &mut Prefs, wrap: Option<bool>, auto_review: Option<bool>) -> bool {
    let mut changed = false;
    if prefs.wrap.is_none() && wrap.is_some() {
        prefs.wrap = wrap;
        changed = true;
    }
    if prefs.review_on_save.is_none() && auto_review.is_some() {
        prefs.review_on_save = auto_review;
        changed = true;
    }
    changed
}

/// Ni el lienzo ni el código pueden quedar más pequeños que esto al arrastrar el divisor.
const MIN_FRACTION: f64 = 0.15;
const MAX_FRACTION: f64 = 0.75;
/// Grosor (lógico) de la franja libre entre el lienzo y el código: es lo que se agarra.
const DIVIDER_LOGICAL: f64 = 6.0;

fn divider_px(scale: f64) -> u32 {
    (DIVIDER_LOGICAL * scale).round().max(1.0) as u32
}

/// Cómo se reparte la ventana entre el lienzo y la vista de código.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Arrangement {
    /// Lienzo arriba y código debajo.
    Below,
    /// Lienzo a la izquierda y código a la derecha del lienzo.
    Side,
    CodeOnly,
    CanvasOnly,
}

impl Arrangement {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "below" => Self::Below,
            "side" => Self::Side,
            "code" => Self::CodeOnly,
            "canvas" => Self::CanvasOnly,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Self::Below => "below",
            Self::Side => "side",
            Self::CodeOnly => "code",
            Self::CanvasOnly => "canvas",
        }
    }

    fn code_visible(self) -> bool {
        self != Self::CanvasOnly
    }

    fn canvas_visible(self) -> bool {
        self != Self::CodeOnly
    }
}

/// Zonas de la ventana en píxeles físicos.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Zones {
    /// Barra de herramientas: arriba, a todo el ancho.
    toolbar: Px,
    canvas: Px,
    code: Px,
    panel: Px,
    /// La franja libre entre lienzo y código (solo cuando se ven los dos).
    divider: Option<Px>,
}

/// Lo que decide el reparto de la ventana, además de su tamaño y el factor del sistema.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Shape {
    viewport: Option<u32>,
    arrangement: Arrangement,
    frac: Fractions,
    panel_logical: f64,
    /// La escala de la interfaz (1.0 = 100 %).
    ui: f64,
    /// El zoom del lienzo (1.0 = 100 %). Solo cuenta con un ancho de prueba: el marco crece o
    /// encoge con el zoom y la página sigue viendo el ancho anunciado.
    zoom: f64,
    code_first: bool,
    /// ¿La franja superior lleva la fila de archivos enlazados (la página activa enlaza algo)?
    linked_row: bool,
}

impl Shape {
    fn new(prefs: &Prefs, viewport: Option<u32>, arrangement: Arrangement, frac: Fractions, linked_row: bool) -> Self {
        Self {
            linked_row,
            viewport,
            arrangement,
            frac,
            panel_logical: panel_logical(prefs),
            ui: prefs.ui_factor(),
            zoom: prefs.zoom_factor(),
            code_first: prefs.code_first,
        }
    }
}

/// El tema de la barra de título: el del sistema (`None`) o el forzado en Preferencias.
fn window_theme(prefs: &Prefs) -> Option<tao::window::Theme> {
    match prefs.ui_theme.as_str() {
        "light" => Some(tao::window::Theme::Light),
        "dark" => Some(tao::window::Theme::Dark),
        _ => None,
    }
}

/// Los píxeles CSS que ve la página cuando el marco del lienzo (`canvas_w_px`) no alcanza el ancho
/// de prueba pedido (`w × escala × zoom`, truncado como en `boxes`). Si cabe, o no hay ancho de
/// prueba, da `None`.
fn viewport_seen(canvas_w_px: u32, viewport: Option<u32>, scale: f64, zoom: f64) -> Option<u32> {
    let wanted = (f64::from(viewport?) * scale * zoom) as u32;
    (canvas_w_px < wanted).then(|| (f64::from(canvas_w_px) / (scale * zoom)).round() as u32)
}

/// Reparte la ventana. El panel ocupa siempre la columna derecha; con `viewport`, el lienzo
/// tiene ese ancho lógico (recortado al espacio que le toca) y queda centrado. Lo que no
/// se ve mide 0. Entre lienzo y código queda una franja libre de la ventana (`divider`). Con
/// `code_first`, el código va antes (arriba o a la izquierda) y la franja sigue entre los dos.
fn boxes(size: (u32, u32), scale: f64, shape: &Shape) -> Zones {
    let Shape { viewport, arrangement, frac, panel_logical, ui, zoom, code_first, linked_row } = *shape;
    let (width, full_height) = size;
    // La interfaz (barra, panel, divisor) crece con `ui`; el ancho de página del lienzo, no.
    let ui_scale = scale * ui;
    // Lo de debajo de la barra de herramientas se reparte en `height`, desde `top`.
    let bar = toolbar_px(ui_scale, linked_row).min(full_height);
    let top = bar as i32;
    let height = full_height - bar;
    let panel_w = ((panel_logical * ui_scale) as u32).min(width / 2);
    let area_w = width - panel_w;
    let gap = divider_px(ui_scale);
    let (canvas_area, code_area, divider): (Px, Px, Option<Px>) = match arrangement {
        Arrangement::Below => {
            let gap = gap.min(height);
            let code_h = ((f64::from(height) * frac.below) as u32).min(height - gap);
            let canvas_h = height - gap - code_h;
            if code_first {
                (
                    (0, (code_h + gap) as i32, area_w, canvas_h),
                    (0, 0, area_w, code_h),
                    Some((0, code_h as i32, area_w, gap)),
                )
            } else {
                (
                    (0, 0, area_w, canvas_h),
                    (0, (canvas_h + gap) as i32, area_w, code_h),
                    Some((0, canvas_h as i32, area_w, gap)),
                )
            }
        }
        Arrangement::Side => {
            let gap = gap.min(area_w);
            let code_w = ((f64::from(area_w) * frac.side) as u32).min(area_w - gap);
            let canvas_w = area_w - gap - code_w;
            if code_first {
                (
                    ((code_w + gap) as i32, 0, canvas_w, height),
                    (0, 0, code_w, height),
                    Some((code_w as i32, 0, gap, height)),
                )
            } else {
                (
                    (0, 0, canvas_w, height),
                    ((canvas_w + gap) as i32, 0, code_w, height),
                    Some((canvas_w as i32, 0, gap, height)),
                )
            }
        }
        Arrangement::CodeOnly => ((0, 0, 0, 0), (0, 0, area_w, height), None),
        Arrangement::CanvasOnly => ((0, 0, area_w, height), (0, 0, 0, 0), None),
    };
    // El webview del lienzo aplica el zoom, así que con `zoom` el marco mide ancho × escala × zoom y
    // la página sigue viendo `w` píxeles CSS en sus `@media`.
    let canvas_w = viewport.map_or(canvas_area.2, |w| ((f64::from(w) * scale * zoom) as u32).min(canvas_area.2));
    let x = canvas_area.0 + ((canvas_area.2 - canvas_w) / 2) as i32;
    let shift = |(x, y, w, h): Px| (x, y + top, w, h);
    Zones {
        toolbar: (0, 0, width, bar),
        canvas: shift((x, canvas_area.1, canvas_w, canvas_area.3)),
        code: shift(code_area),
        panel: (area_w as i32, top, panel_w, height),
        divider: divider.map(shift),
    }
}

/// El foco que una tecla F deja para después de recolocar las vistas: dárselo antes a un panel que
/// acaba de encenderse (aún de ancho 0) o dejarlo en uno que se apaga lo perdería.
#[derive(Debug, Clone, PartialEq, Eq)]
enum PendingFocus {
    /// La sección del panel (`ShowSection`): el panel recibe el foco y la muestra.
    Section(String),
    /// El panel se apagó (F4): el foco vuelve al lienzo o, si no se ve, a la vista de código.
    MainView,
}

/// Una tecla de sección (`ShowSection`): enciende el panel y quita `section` de las ocultas.
/// Devuelve si cambió algo; una sección desconocida no cambia nada.
fn show_section_prefs(prefs: &mut Prefs, section: &str) -> bool {
    if !temiktli_core::prefs::SECTIONS.contains(&section) {
        return false;
    }
    let was_off = !prefs.show_panel;
    prefs.show_panel = true;
    unhide_section(prefs, section) | was_off
}

/// Los menús que se abren con una tecla (`OpenMenuByKey`).
fn is_key_menu(name: &str) -> bool {
    matches!(name, "help" | "snippets" | "search" | "review")
}

/// Quita `section` de las secciones ocultas. Devuelve si estaba oculta.
fn unhide_section(prefs: &mut Prefs, section: &str) -> bool {
    let before = prefs.hidden_sections.len();
    prefs.hidden_sections.retain(|s| s != section);
    prefs.hidden_sections.len() != before
}

/// Ancho (lógico) del panel lateral: 0 si Preferencias lo oculta o no deja ninguna sección.
fn panel_logical(prefs: &Prefs) -> f64 {
    if prefs.show_panel && prefs.hidden_sections.len() < temiktli_core::prefs::SECTIONS.len() {
        PANEL_WIDTH_LOGICAL
    } else {
        0.0
    }
}

/// La fracción de código que corresponde a arrastrar el divisor hasta el punto `(x, y)`
/// (el centro de la franja sigue al ratón), o `None` si la disposición no tiene divisor.
fn fraction_at(size: (u32, u32), scale: f64, shape: &Shape, (x, y): (f64, f64)) -> Option<f64> {
    let Shape { arrangement, panel_logical, ui, code_first, linked_row, .. } = *shape;
    let scale = scale * ui;
    let (width, full_height) = size;
    let bar = toolbar_px(scale, linked_row).min(full_height);
    let height = f64::from(full_height - bar);
    let y = y - f64::from(bar);
    let panel_w = ((panel_logical * scale) as u32).min(width / 2);
    let area_w = f64::from(width - panel_w);
    let half = f64::from(divider_px(scale)) / 2.0;
    // Con el código primero, la franja arranca donde acaba él; si no, donde acaba lo que queda
    // por debajo o a la derecha.
    let f = match (arrangement, code_first) {
        (Arrangement::Below, false) => (height - y - half) / height.max(1.0),
        (Arrangement::Below, true) => (y - half) / height.max(1.0),
        (Arrangement::Side, false) => (area_w - x - half) / area_w,
        (Arrangement::Side, true) => (x - half) / area_w,
        (Arrangement::CodeOnly | Arrangement::CanvasOnly, _) => return None,
    };
    Some(f.clamp(MIN_FRACTION, MAX_FRACTION))
}

fn inside((x, y, w, h): Px, (px, py): (f64, f64)) -> bool {
    px >= f64::from(x) && px < f64::from(x) + f64::from(w) && py >= f64::from(y) && py < f64::from(y) + f64::from(h)
}

fn forward(proxy: &EventLoopProxy<FromWebview>, body: &str) {
    send_on(proxy, serde_json::from_str(body), body);
}

/// El mensaje del lienzo que hay en `body`, envuelto con la versión de su carga si la trae.
fn canvas_message(body: &str) -> Result<FromWebview, serde_json::Error> {
    #[derive(serde::Deserialize)]
    struct Load {
        v: Option<u32>,
    }
    let msg = serde_json::from_str(body)?;
    // La página que se edita no es de fiar: no manda en las ventanas de herramienta.
    if matches!(msg, FromWebview::OpenTool { .. } | FromWebview::CloseTool { .. } | FromWebview::Tool { .. } | FromWebview::ReplaceInSite { .. } | FromWebview::CodeDraft { .. }) {
        return Err(serde::de::Error::custom("no es un mensaje del lienzo"));
    }
    Ok(match serde_json::from_str::<Load>(body)?.v {
        Some(v) => FromWebview::FromCanvas { v, msg: Box::new(msg) },
        None => msg,
    })
}

fn send_on(proxy: &EventLoopProxy<FromWebview>, msg: Result<FromWebview, serde_json::Error>, body: &str) {
    match msg {
        Ok(msg) => {
            let _ = proxy.send_event(msg);
        }
        Err(e) => eprintln!("mensaje IPC inválido ({e}): {body}"),
    }
}

/// Separa `--lang xx` del resto de argumentos: `(idioma pedido, primer argumento que no es
/// una opción)`.
fn parse_args(args: impl IntoIterator<Item = String>) -> (Option<String>, Option<String>) {
    let mut lang = None;
    let mut path = None;
    let mut args = args.into_iter();
    while let Some(a) = args.next() {
        if a == "--lang" {
            lang = args.next();
        } else if let Some(v) = a.strip_prefix("--lang=") {
            lang = Some(v.to_string());
        } else if !a.starts_with("--") && path.is_none() {
            path = Some(a);
        }
    }
    (lang, path)
}

/// Constructor común de las WebView. En compilaciones de depuración (nunca en la versión
/// publicada), con `TEMIKTLI_DEVTOOLS_PORT=<puerto>`, WebView2 abre ese puerto de depuración
/// remota para que las pruebas de interfaz (Playwright por CDP) puedan controlar la app. Las
/// cinco WebView comparten entorno, así que todas llevan los mismos argumentos.
fn webview_builder<'a>() -> WebViewBuilder<'a> {
    let builder = WebViewBuilder::new();
    // Las teclas propias del navegador interno (Ctrl+P, F5, Ctrl+F…), apagadas: las que valen son las
    // de Temiktli. Copiar, pegar, deshacer y mover el cursor no son de esas.
    #[cfg(windows)]
    use wry::WebViewBuilderExtWindows;
    #[cfg(windows)]
    let builder = builder.with_browser_accelerator_keys(false);
    #[cfg(all(windows, debug_assertions))]
    if let Some(port) = devtools_port(std::env::var("TEMIKTLI_DEVTOOLS_PORT").ok().as_deref()) {
        // Los que wry pone por omisión se sustituyen al dar otros: se repiten.
        const WRY_DEFAULT_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";
        return builder.with_additional_browser_args(format!("{WRY_DEFAULT_ARGS} --remote-debugging-port={port}"));
    }
    builder
}

/// Puerto de depuración pedido: un número de 1024 a 65535.
#[cfg(any(test, all(windows, debug_assertions)))]
fn devtools_port(value: Option<&str>) -> Option<u16> {
    value?.trim().parse::<u16>().ok().filter(|p| *p >= 1024)
}

/// Texto del aviso cuando la aplicación no puede arrancar (típicamente, falta el motor web:
/// WebView2 en Windows 10 o WebKitGTK en Linux).
fn startup_failure_text(error: &str) -> String {
    t!("status.startup_failed", error = error)
}

/// Tamaño interior inicial, mínimo y posición exterior (física) de la ventana Preferencias, con la
/// escala de la interfaz `ui`, el factor del sistema `scale`, la principal en `main` (posición y
/// tamaño exteriores) y el área útil `area` (izq, arr, der, abajo) de su monitor, si se sabe.
fn prefs_placement(
    ui: f64,
    scale: f64,
    main: ((i32, i32), (u32, u32)),
    area: Option<(i32, i32, i32, i32)>,
) -> (LogicalSize<f64>, LogicalSize<f64>, (i32, i32)) {
    window_placement((720.0, 520.0), PREFS_MIN_LOGICAL, ui, scale, main, area)
}

/// Lo mismo para cualquier ventana propia, con su tamaño de siempre y su mínimo.
fn window_placement(
    usual: (f64, f64),
    min: (f64, f64),
    ui: f64,
    scale: f64,
    main: ((i32, i32), (u32, u32)),
    area: Option<(i32, i32, i32, i32)>,
) -> (LogicalSize<f64>, LogicalSize<f64>, (i32, i32)) {
    let screen = area.map(|a| ((a.2 - a.0) as u32, (a.3 - a.1) as u32));
    // Con la escala alta el mínimo escalado supera los 720 × 520: ya nace con él, para que
    // `sync_windows` no la agrande después (y la mueva).
    let min = capped_min_size(min, ui, screen, scale);
    // Los 720 × 520 de siempre, recortados (como el mínimo) a lo que cabe en el área.
    let usual = capped_min_size(usual, 1.0, screen, scale);
    let size = LogicalSize::new(usual.width.max(min.width), usual.height.max(min.height));
    // Centrada sobre la principal (con varios monitores las coordenadas pueden ser negativas),
    // pero dentro del monitor de la principal: si esta se sale por un borde, Preferencias no. La
    // posición es la de la esquina exterior: se cuentan el marco y la barra de título.
    let ((at_x, at_y), (outer_w, outer_h)) = main;
    let physical: PhysicalSize<u32> = size.to_physical(scale);
    let chrome: PhysicalSize<u32> = LogicalSize::new(CHROME_LOGICAL.0, CHROME_LOGICAL.1).to_physical(scale);
    let (w, h) = (physical.width + chrome.width, physical.height + chrome.height);
    let x = at_x + (outer_w as i32 - w as i32) / 2;
    let y = at_y + (outer_h as i32 - h as i32) / 2;
    let at = match area {
        Some(area) => place_inside((x, y, w, h), area),
        None => (x, y),
    };
    (size, min, at)
}

/// Abre la ventana Preferencias o, si ya está abierta, la trae al frente: solo hay una. Es una
/// ventana propia, propiedad de la principal en Windows (siempre por encima de ella, se oculta
/// al minimizarla y desaparece con ella), pero no modal.
fn show_prefs_window(
    app: &mut App,
    slot: &mut Option<Window>,
    main: &Window,
    target: &EventLoopWindowTarget<FromWebview>,
    proxy: &EventLoopProxy<FromWebview>,
) {
    if let Some(w) = slot.as_ref() {
        w.set_minimized(false);
        w.set_focus();
        if let Some(view) = &app.prefs_view {
            let _ = view.focus();
        }
        return;
    }
    let (outer, at) = (main.outer_size(), main.outer_position().unwrap_or_default());
    let (size, min, (x, y)) = prefs_placement(
        app.prefs.ui_factor(),
        main.scale_factor(),
        ((at.x, at.y), (outer.width, outer.height)),
        monitor_work_area(main),
    );
    let builder = WindowBuilder::new()
        .with_title(t("prefs.title"))
        .with_window_icon(window_icon())
        .with_inner_size(size)
        .with_min_inner_size(min)
        .with_theme(window_theme(&app.prefs))
        .with_position(tao::dpi::PhysicalPosition::new(x, y));
    #[cfg(windows)]
    let builder = {
        use tao::platform::windows::{WindowBuilderExtWindows, WindowExtWindows};
        builder.with_owner_window(main.hwnd())
    };
    // Esto ocurre tras `handle`, que ya repartió el estado: un fallo se anuncia aquí mismo.
    let failed = |app: &mut App, e: String| {
        app.status = t!("status.prefs_window_failed", error = e);
        app.status_seq += 1;
        app.push_state();
    };
    let w = match builder.build(target) {
        Ok(w) => w,
        Err(e) => return failed(app, e.to_string()),
    };
    let data = prefs_window_json(&app.prefs, app.config_path.is_some(), &app.language, app.languages_dir.is_some());
    let proxy = proxy.clone();
    let built = webview_builder()
        .with_html(prefs_page(&app.prefs))
        // Lo que se manda antes de que la página termine de cargar se perdería: el estado inicial
        // va ya en el documento.
        .with_initialization_script(format!("window.__prefsInitial = {data};"))
        .with_ipc_handler(move |req| forward(&proxy, req.body()))
        .build(&w);
    match built {
        Ok(view) => {
            app.prefs_view = Some(view);
            *slot = Some(w);
            app.push_prefs();
        }
        Err(e) => failed(app, e.to_string()),
    }
}

fn main() {
    if let Err(e) = run() {
        // Sin consola (subsistema gráfico) un error de arranque sería invisible.
        MessageDialog::new()
            .set_level(MessageLevel::Error)
            .set_title(t("status.startup_failed_title"))
            .set_description(startup_failure_text(&e.to_string()))
            .show();
        std::process::exit(1);
    }
}

fn run() -> wry::Result<()> {
    // Compilar Sass va en otro proceso de este mismo programa: ni ventana ni configuración.
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|a| a == sass::WORKER_ARG) {
        std::process::exit(sass::worker(args));
    }
    // Idioma de la interfaz: --lang, TEMIKTLI_LANG, config.json, el de Windows, inglés.
    let (cli_lang, arg_path) = parse_args(std::env::args().skip(1));
    let config_path = config::storage_path();
    let cfg = config_path.as_deref().map(config::load).unwrap_or_default();
    let env_lang = std::env::var("TEMIKTLI_LANG").ok();
    // Idiomas de archivo, antes de decidir el idioma: el guardado puede ser uno de ellos.
    let languages_folder = languages_dir();
    let loaded = languages_folder.as_deref().map(i18n::load_external).unwrap_or_default();
    let (saved_lang, language_missing) = startup_language(cfg.language.as_deref(), i18n::is_available);
    let lang = i18n::resolve_language(
        cli_lang.as_deref(),
        env_lang.as_deref(),
        saved_lang.as_deref(),
        i18n::system_language().as_deref(),
    );
    // `resolve_language` solo da códigos disponibles (o inglés).
    i18n::set_language(&lang).expect("idioma disponible");
    // `config.json` no se toca: si el archivo del idioma vuelve, el idioma vuelve.
    // El selector de Preferencias lo recibe como está registrado («es», aunque se guardara «ES»).
    let language_setting = cfg.language.clone().map_or_else(|| "system".into(), |c| i18n::canonical_code(&c).unwrap_or(c));
    let language_name = i18n::language_names().into_iter().find(|(c, _)| *c == i18n::language()).map(|(_, n)| n).unwrap_or_default();
    let language_notice =
        language_startup_notice(&loaded.ignored, language_missing.then_some((language_setting.as_str(), language_name.as_str())));

    // Qué abrir: las pestañas de la última sesión que siguen existiendo y, si hay, el archivo
    // pasado por argumento (que se añade o se activa). Una ruta relativa se completa ya: la raíz
    // del sitio y los recientes necesitan saber dónde está de verdad. Las pestañas se abren una
    // vez montada la aplicación (`App::restore_session`); hasta entonces, la página de relleno.
    let arg_path = arg_path.map(|a| std::path::absolute(&a).unwrap_or_else(|_| PathBuf::from(a)));
    let from_arg = arg_path.is_some();
    let (session_tabs, session_active, session_missing) = tabs::startup_tabs(arg_path, &cfg.session, Path::is_file);
    let new_eol = eol::default_eol(&cfg.prefs);
    site::set_skip_dirs(&cfg.prefs.skip_dirs);
    let doc = Document::parse(&eol::to_disk(&blank_html(), new_eol));
    let mut status = String::new();

    // Los snippets propios: si el archivo estaba dañado se avisa y se sigue con la lista vacía.
    let snippets_path = snippets::storage_path();
    let loaded = snippets_path.as_deref().map(snippets::load);
    let (user_snippets, snippet_warning) = match loaded {
        Some(l) => (l.snippets, l.warning),
        None => (Vec::new(), None),
    };
    if let Some(warning) = snippet_warning {
        status = format!("⚠ {warning}");
    }
    if !language_notice.is_empty() {
        status = if status.is_empty() { language_notice } else { format!("{status} {language_notice}") };
    }

    let (root, canvas_dir) = (None, String::new());
    let shared: SharedRef = Arc::new(Mutex::new(Shared {
        canvas_html: doc.to_canvas_html(),
        site_root: root.clone(),
        canvas_dir: canvas_dir.clone(),
        overrides: HashMap::new(),
    }));

    let event_loop = EventLoopBuilder::<FromWebview>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("Temiktli")
        .with_window_icon(window_icon())
        .with_inner_size(LogicalSize::new(1280.0, 800.0))
        // Por debajo de esto la fila de menús no cabe, y la escala lo agranda.
        .with_min_inner_size(min_size(MAIN_MIN_LOGICAL, 1.0))
        .with_theme(window_theme(&cfg.prefs))
        .build(&event_loop)
        .expect("ventana");
    fit_window_to_screen(&window, true);
    let arrangement = Arrangement::parse(&cfg.prefs.layout).unwrap_or(Arrangement::Below);
    let fractions = Fractions::of(&cfg.prefs);
    let lay = layout(&window, &Shape::new(&cfg.prefs, None, arrangement, fractions, false));

    let (canvas_proxy, panel_proxy, code_proxy, toolbar_proxy, popup_proxy) = (
        event_loop.create_proxy(),
        event_loop.create_proxy(),
        event_loop.create_proxy(),
        event_loop.create_proxy(),
        event_loop.create_proxy(),
    );
    let shared_for_protocol = shared.clone();

    let canvas = webview_builder()
        .with_bounds(lay.canvas)
        .with_custom_protocol("tk".into(), move |_id, req| serve(&shared_for_protocol, &req))
        .with_url(canvas_url(&canvas_dir, 0))
        .with_initialization_script(format!("{}{}", accent::canvas_accent_init(&cfg.prefs), inject_js(&cfg.prefs)))
        // Nunca salir del documento: enlaces y redirecciones de la página no navegan.
        .with_navigation_handler(|url| canvas_may_go(&url))
        // Cada recarga del lienzo estrena un documento sin marcas: un `eval` mandado al pedir la
        // carga puede caer en la página que se sustituye, así que se reenvían al terminar de cargar.
        .with_on_page_load_handler({
            let proxy = canvas_proxy.clone();
            move |event, url| {
                if matches!(event, PageLoadEvent::Finished) {
                    let _ = proxy.send_event(FromWebview::CanvasLoaded { v: url_version(&url) });
                }
            }
        })
        .with_ipc_handler(move |req| {
            let msg = canvas_message(req.body());
            if canvas_may_say(&req.uri().to_string(), &msg) {
                send_on(&canvas_proxy, msg, req.body());
            }
        })
        .build_as_child(&window)?;

    let panel = webview_builder()
        .with_bounds(lay.panel)
        .with_html(panel_page(&cfg.prefs))
        .with_ipc_handler(move |req| forward(&panel_proxy, req.body()))
        .build_as_child(&window)?;

    let code = webview_builder()
        .with_bounds(lay.code)
        .with_html(code_page(&cfg.prefs))
        // Las preferencias de código, antes de que la página se pinte (como la ventana Preferencias).
        .with_initialization_script(code_prefs_init(&cfg.prefs))
        .with_ipc_handler(move |req| forward(&code_proxy, req.body()))
        .build_as_child(&window)?;

    let toolbar = webview_builder()
        .with_bounds(lay.toolbar)
        .with_html(toolbar_page(&cfg.prefs))
        .with_ipc_handler(move |req| forward(&toolbar_proxy, req.body()))
        .build_as_child(&window)?;

    // El último en crearse queda por encima de los demás: es el menú flotante, oculto hasta
    // que se abre uno desde la barra.
    let popup = webview_builder()
        .with_bounds(lay.toolbar)
        .with_visible(false)
        .with_html(popup_page(&cfg.prefs))
        .with_ipc_handler(move |req| forward(&popup_proxy, req.body()))
        .build_as_child(&window)?;

    // La página en blanco, con el fin de línea de Preferencias, es la de relleno: no es una
    // pestaña hasta que se edita. Las de la sesión la sustituyen al abrirse.
    let mut page = Page::new(0, doc, None, root, FileEncoding::UTF8, new_eol);
    page.filler = true;
    let window = std::rc::Rc::new(window);
    let mut app = App {
        window: window.clone(),
        page,
        pages: Vec::new(),
        retired_filler: None,
        tabs: tabs::TabRow::default(),
        next_page_id: 1,
        code_view_restore: None,
        status,
        proxy: event_loop.create_proxy(),
        site_review_run: 0,
        site_search_run: 0,
        site_assets_run: 0,
        canvas_held: None,
        sheet_cache: Default::default(),
        site_checked: None,
        status_seq: 0,
        shared,
        load_version: 0,
        canvas_since: 0,
        canvas_frame: None,
        canvas_ready: false,
        keep_writing: None,
        viewport: None,
        theme: "system".into(),
        language: language_setting,
        config_path,
        recent: cfg.recent,
        // Se decide tras reabrir la sesión.
        start_pending: false,
        session_saved: cfg.session.clone(),
        text_files: Vec::new(),
        styles_all: false,
        active_file: None,
        stale_tab: false,
        site_files: Vec::new(),
        files_dirty: true,
        classes_sent: None,
        dom_open: false,
        code,
        code_open: arrangement.code_visible(),
        arrangement,
        last_focus: "canvas",
        // Un id que ya no existe (de otra versión) se olvida al leer.
        favorites: clean_favorites(cfg.favorites),
        insert_category: cfg.insert_category.filter(|c| valid_category(c)),
        last_layout: None,
        clip_sent: None,
        linked: Vec::new(),
        linked_key: None,
        linked_sent: None,
        languages_dir: languages_folder,
        synced_windows: None,
        open_menu: None,
        menu_x: 0.0,
        popup_room: None,
        room_sent: None,
        menu_dims: None,
        menu_closed: None,
        clipboard: None,
        user_snippets,
        snippets_path,
        toolbar,
        popup,
        fractions,
        over_divider: false,
        dragging: false,
        auto_review: cfg.prefs.review_on_save(),
        prefs: cfg.prefs.clone(),
        prefs_view: None,
        want_prefs_window: false,
        tools: Vec::new(),
        want_tools: Vec::new(),
        diff: Default::default(),
        git: Default::default(),
        connections: Default::default(),
        publish: Default::default(),
        recovery: recovery::Recovery::start(),
        sass: Default::default(),
        spell: Default::default(),
        prefs_save_warned: false,
        pending_focus: None,
        zoom_save_due: None,
        canvas,
        panel,
    };
    app.refresh_files();
    app.restore_session(&session_tabs, session_active, session_missing);
    // Nada que reabrir (o no se pudo leer): la pantalla de inicio. Si falló el archivo pedido por
    // argumento, basta su aviso.
    app.start_pending = !from_arg && app.tabs.order().is_empty();
    window.set_title(&app.title());
    app.apply_zoom();
    app.sync_windows(&window, None);

    let main_id = window.id();
    let prefs_proxy = event_loop.create_proxy();
    // La ventana Preferencias, si está abierta. Su webview vive en `app.prefs_view`: se suelta
    // antes que ella.
    let mut prefs_window: Option<Window> = None;

    event_loop.run(move |event, target, flow| {
        *flow = ControlFlow::Wait;
        match event {
            // Al despertar el bucle, por la hora del zoom pendiente o por cualquier otra cosa: si
            // ya pasó su hora, se guarda (un despertar a destiempo no lo deja esperando).
            Event::NewEvents(_) => app.flush_zoom_save(Instant::now()),
            // Con el bucle ya sin eventos: copiar lo que cambió, si toca.
            Event::MainEventsCleared => app.recovery_tick(Instant::now()),
            Event::UserEvent(msg) => {
                app.handle(msg);
                app.recovery.note(Instant::now());
                if app.take_exit() && app.confirm_discard() && !app.hold_exit() {
                    app.leave();
                    *flow = ControlFlow::Exit;
                    return;
                }
                if app.prefs_view.is_none() {
                    prefs_window = None;
                    app.forget_prefs_window();
                }
                if std::mem::take(&mut app.want_prefs_window) {
                    show_prefs_window(&mut app, &mut prefs_window, &window, target, &prefs_proxy);
                }
                tools::show_tools(&mut app, &window, target, &prefs_proxy);
                app.diff_watch();
                app.git_watch();
                window.set_title(&app.title());
                app.sync_windows(&window, prefs_window.as_ref());
                app.relayout(&window);
                app.apply_pending_focus();
            }
            // La ✕ de la ventana Preferencias la cierra; nada más de ella toca la principal.
            Event::WindowEvent { window_id, event, .. } if window_id != main_id => {
                if !matches!(event, WindowEvent::CloseRequested) {
                } else if app.tools.iter().any(|t| t.window.id() == window_id) {
                    app.tools.retain(|t| t.window.id() != window_id);
                } else {
                    app.prefs_view = None;
                    prefs_window = None;
                    app.forget_prefs_window();
                }
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. },
                ..
            } => app.relayout(&window),
            // Se vuelve a la ventana. Va como un mensaje: puede preguntar, y un diálogo abierto
            // dentro de este evento dejaría el foco a medias.
            Event::WindowEvent { event: WindowEvent::Focused(true), .. } => {
                let _ = prefs_proxy.send_event(FromWebview::CheckDisk);
            }
            Event::WindowEvent { event: WindowEvent::CursorMoved { position, .. }, .. } => {
                app.pointer_moved(&window, (position.x, position.y));
            }
            Event::WindowEvent {
                event: WindowEvent::MouseInput { state, button: MouseButton::Left, .. },
                ..
            } => app.pointer_button(&window, state == ElementState::Pressed),
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                let mut leaving = false;
                if !app.confirm_discard() {
                    app.take_exit();
                } else if app.hold_exit() {
                    // Lo recién guardado se está compilando, o se está subiendo un archivo: se sale
                    // al acabar (`take_exit`).
                    let why = if app.publish.syncing() { "status.publish_exit_wait" } else { "status.sass_exit_wait" };
                    app.status = t(why);
                    app.status_seq += 1;
                } else {
                    leaving = true;
                }
                if leaving {
                    app.leave();
                    *flow = ControlFlow::Exit;
                } else {
                    // No se sale: lo que sí se guardó, y el aviso de lo que no, se ven.
                    app.sync_tab_row();
                    app.push_tabs();
                    app.push_linked();
                    app.push_code();
                    app.push_state();
                    window.set_title(&app.title());
                }
            }
            _ => {}
        }
        // Con un zoom o una copia pendientes, el bucle despierta a su hora aunque no llegue nada más.
        let due = app.zoom_save_due.into_iter().chain(app.recovery.due()).min();
        if let (Some(due), ControlFlow::Wait) = (due, *flow) {
            *flow = ControlFlow::WaitUntil(due);
        }
    });
}
