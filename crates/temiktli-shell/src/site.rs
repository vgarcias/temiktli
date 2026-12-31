//! La carpeta del sitio: listar sus archivos, resolver rutas relativas sin salir de ella y
//! vincular hojas de estilo al `<head>`. Todo lo que llega desde los webviews como "ruta de
//! archivo" pasa por `resolve_in_root`.

use crate::filekind;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use temiktli_core::assets::{self, AssetKind};
use temiktli_core::{FileEntry, t};

const MAX_DEPTH: usize = 4;
const MAX_ENTRIES: usize = 800;

/// Las carpetas que no se recorren (`Prefs::skip_dirs`); `None`: las de serie. Es de todo el programa
/// porque el sitio se recorre desde muchos sitios, también en otros hilos.
static SKIP_DIRS: RwLock<Option<Vec<String>>> = RwLock::new(None);

/// Pone las carpetas que no se recorren. Devuelve si son otras que las de antes.
pub(crate) fn set_skip_dirs(names: &[String]) -> bool {
    let mut now = SKIP_DIRS.write().unwrap_or_else(|e| e.into_inner());
    let changed = now.as_deref() != Some(names);
    *now = Some(names.to_vec());
    changed
}

/// ¿Es `name` una carpeta que no se recorre?
pub(crate) fn is_skipped_dir(name: &str) -> bool {
    match SKIP_DIRS.read().unwrap_or_else(|e| e.into_inner()).as_deref() {
        Some(names) => names.iter().any(|n| n == name),
        None => temiktli_core::prefs::SKIP_DIRS.contains(&name),
    }
}

/// Archivos y carpetas bajo `root`, en orden de árbol (carpetas antes que archivos).
/// Se omiten lo oculto, las copias `.bak`, carpetas pesadas y los enlaces simbólicos
/// (podrían apuntar fuera del sitio).
pub fn list_site(root: &Path) -> Vec<FileEntry> {
    let mut out = Vec::new();
    walk(root, "", 0, &mut out);
    out
}

fn walk(dir: &Path, prefix: &str, depth: usize, out: &mut Vec<FileEntry>) {
    if depth > MAX_DEPTH || out.len() >= MAX_ENTRIES {
        return;
    }
    let Ok(read) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<(String, bool)> = read
        .filter_map(Result::ok)
        .filter_map(|e| {
            let ty = e.file_type().ok()?;
            if ty.is_symlink() {
                return None;
            }
            let name = e.file_name().into_string().ok()?;
            let skip = name.starts_with('.')
                || name.to_ascii_lowercase().ends_with(".bak")
                || (ty.is_dir() && is_skipped_dir(&name));
            (!skip).then_some((name, ty.is_dir()))
        })
        .collect();
    entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
    for (name, is_dir) in entries {
        if out.len() >= MAX_ENTRIES {
            return;
        }
        let rel = format!("{prefix}{name}");
        let tab = !is_dir && filekind::opens_in_tab(&rel);
        let page = !is_dir && is_page(&rel);
        out.push(FileEntry { path: rel.clone(), is_dir, tab, page });
        if is_dir {
            walk(&dir.join(&name), &format!("{rel}/"), depth + 1, out);
        }
    }
}

/// Ruta absoluta del archivo `rel` (con `/`) si existe y, ya resuelta, está dentro de `root`.
/// Rechaza vacíos, `.`/`..`, rutas absolutas, unidades (`C:`) y barras invertidas.
pub fn resolve_in_root(root: &Path, rel: &str) -> Option<PathBuf> {
    if rel.is_empty() || rel.contains(['\\', ':']) || rel.starts_with('/') {
        return None;
    }
    if rel.split('/').any(|s| s.is_empty() || s == "." || s == "..") {
        return None;
    }
    let root = root.canonicalize().ok()?;
    let full = root.join(rel).canonicalize().ok()?;
    (full.starts_with(&root) && full.is_file()).then_some(full)
}

fn ext_of(rel: &str) -> String {
    rel.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

/// ¿Es una página que se abre como documento? `.html`, `.htm`, una plantilla `.dwt`, un elemento de
/// biblioteca `.lbi` o una página de servidor.
pub fn is_page(rel: &str) -> bool {
    matches!(ext_of(rel).as_str(), "html" | "htm" | temiktli_core::template::TEMPLATE_EXT | temiktli_core::library::LIBRARY_EXT) || is_server_page(rel)
}

/// ¿Es una página de servidor (`.aspx`, `.ascx`, `.master`)?
pub fn is_server_page(rel: &str) -> bool {
    temiktli_core::server::SERVER_PAGE_EXTS.contains(&ext_of(rel).as_str())
}

pub fn is_image(rel: &str) -> bool {
    assets::kind_of(rel) == AssetKind::Image
}

/// Texto alternativo de partida: el nombre del archivo sin extensión y con espacios.
pub fn alt_from(rel: &str) -> String {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    stem.replace(['-', '_'], " ").trim().to_string()
}

pub(crate) const RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
    "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

const MAX_NEW_DEPTH: usize = 8;

/// Cada componente debe ser un nombre válido en Windows (y nunca `.` ni `..`).
pub(crate) fn check_segments(parts: &[&str]) -> Result<(), String> {
    if parts.len() > MAX_NEW_DEPTH {
        return Err(t!("site.too_deep", max = MAX_NEW_DEPTH));
    }
    for part in parts {
        let stem = part.split('.').next().unwrap_or("").to_ascii_uppercase();
        let bad_char = part.chars().any(|c| c.is_control() || "<>:\"|?*".contains(c));
        if part.is_empty() || *part == "." || *part == ".." || part.len() > 100 || bad_char
            || part.ends_with('.') || part.ends_with(' ') || RESERVED_NAMES.contains(&stem.as_str())
        {
            return Err(t!("site.invalid_name", name = part));
        }
    }
    Ok(())
}

/// El archivo del elemento de biblioteca que el usuario llama `name`, con su extensión la escriba o
/// no. `None` si no vale como nombre de archivo, o si rompería las marcas de las páginas.
pub fn library_file_name(name: &str) -> Option<String> {
    let name = name.trim();
    let ext = format!(".{}", temiktli_core::library::LIBRARY_EXT);
    let stem = match name.len().checked_sub(ext.len()).and_then(|at| name.get(at..)) {
        Some(end) if end.eq_ignore_ascii_case(&ext) => &name[..name.len() - ext.len()],
        _ => name,
    };
    let bad = stem.contains(['/', '\\', '"', '\'']) || stem.contains("--");
    (!bad && check_segments(&[stem]).is_ok()).then(|| format!("{stem}{ext}"))
}

/// ¿Lo escrito en el campo "nuevo" pide una carpeta? Sí si termina en `/` o si el último
/// nombre no tiene extensión (`img`, `assets/fuentes/`); si la tiene, es un archivo.
pub fn wants_folder(rel: &str) -> bool {
    let rel = rel.trim();
    rel.ends_with('/') || !rel.rsplit('/').next().unwrap_or("").contains('.')
}

/// La entrada de `dir` que se llama `name` sin distinguir mayúsculas. Un sitio debe poder
/// copiarse a Windows o macOS, donde `index.html` e `INDEX.HTML` son el mismo archivo, así que
/// también en Linux (donde el sistema de archivos sí los distingue) cuentan como existentes.
pub(crate) fn entry_named(dir: &Path, name: &str) -> Option<PathBuf> {
    let wanted = name.to_lowercase();
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .find(|e| e.file_name().to_string_lossy().to_lowercase() == wanted)
        .map(|e| e.path())
}

/// Ruta absoluta de la carpeta nueva `rel`, creando las intermedias que falten. Cada
/// componente que ya existe debe ser una carpeta que, resuelta, siga dentro del sitio (un
/// enlace simbólico no puede sacar la creación de él). No se admite una que ya exista.
pub fn new_folder_target(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let rel = rel.trim().trim_end_matches('/');
    if rel.is_empty() || rel.starts_with('/') || rel.contains('\\') {
        return Err(t("site.relative_path_folder"));
    }
    let parts: Vec<&str> = rel.split('/').collect();
    check_segments(&parts)?;
    let root = root.canonicalize().map_err(|e| t!("site.root_unreadable", error = e))?;
    let mut base = root.clone();
    for (i, part) in parts.iter().enumerate() {
        let Some(next) = entry_named(&base, part) else {
            return Ok(base.join(parts[i..].join("/")));
        };
        base = next.canonicalize().map_err(|e| t!("site.unresolved", name = part, error = e))?;
        if !base.starts_with(&root) || !base.is_dir() {
            return Err(t!("site.not_a_site_folder", name = part));
        }
    }
    Err(t!("site.already_exists", path = rel))
}

/// Ruta absoluta donde crear el archivo nuevo `rel`, si es seguro: extensión permitida,
/// nombre válido en Windows, carpeta existente dentro del sitio y sin pisar nada.
pub fn new_file_target(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let rel = rel.trim();
    if !filekind::creatable(rel) {
        return Err(t!("site.new_file_types", list = filekind::creatable_list()));
    }
    if rel.starts_with('/') || rel.contains('\\') {
        return Err(t("site.relative_path_file"));
    }
    let parts: Vec<&str> = rel.split('/').collect();
    check_segments(&parts)?;
    let (name, dirs) = parts.split_last().expect("al menos un componente");
    let root = root.canonicalize().map_err(|e| t!("site.root_unreadable", error = e))?;
    let dir = root.join(dirs.join("/")).canonicalize().map_err(|_| t!("site.folder_missing", folder = dirs.join("/")))?;
    if !dir.starts_with(&root) || !dir.is_dir() {
        return Err(t("site.folder_outside"));
    }
    let target = dir.join(name);
    if entry_named(&dir, name).is_some() {
        return Err(t!("site.already_exists", path = rel));
    }
    Ok(target)
}

/// Contenido inicial de un archivo nuevo: una página nace con su esqueleto, una hoja de estilo
/// con un comentario que la nombra y un `.svg` con su elemento raíz (sin él no es una imagen).
/// Lo demás nace vacío.
pub fn new_file_template(rel: &str) -> String {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    if is_page(rel) {
        return format!(
            "<!DOCTYPE html>\n<html lang=\"es\">\n<head>\n  <meta charset=\"utf-8\">\n  \
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n  \
             <title>{}</title>\n</head>\n<body>\n  \n</body>\n</html>\n",
            stem.replace('&', "&amp;").replace('<', "&lt;")
        );
    }
    match ext_of(rel).as_str() {
        "css" => format!("/* {stem} */\n"),
        "svg" => "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 100 100\">\n</svg>\n".to_string(),
        _ => String::new(),
    }
}

/// Clave para comparar rutas del sitio sin importar mayúsculas (Windows no las distingue).
pub fn rel_key(rel: &str) -> String {
    rel.to_lowercase()
}

/// Clave de un archivo por su ruta absoluta: la misma para el mismo archivo por cualquier camino
/// (`web/blog/../css/a.css` = `web/css/a.css`), sin el prefijo `\\?\` y, en Windows, en
/// minúsculas. Si el archivo aún no existe, se resuelve la carpeta más profunda que exista y se le
/// añade el resto, quitado `.` y `..`: la clave es la que tendrá cuando exista. Nunca falla.
///
/// `.` y `..` se quitan antes de resolver nada, de forma léxica (`a/enlace/../b` es `a/b` aunque
/// `enlace` sea un enlace simbólico a otra carpeta): solo la parte que existe se resuelve con el
/// sistema (`canonicalize`), que sí sigue los enlaces.
pub fn file_key(p: &Path) -> PathBuf {
    use std::path::Component;
    let mut lexical = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !matches!(lexical.components().next_back(), None | Some(Component::RootDir | Component::Prefix(_))) {
                    lexical.pop();
                }
            }
            other => lexical.push(other.as_os_str()),
        }
    }
    let mut base = lexical.as_path();
    let mut rest = Vec::new();
    let resolved = loop {
        if let Ok(full) = base.canonicalize() {
            break crate::recent::plain(&full);
        }
        match (base.parent(), base.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name.to_os_string());
                base = parent;
            }
            _ => {
                rest.clear();
                break lexical.clone();
            }
        }
    };
    let mut key = resolved;
    key.extend(rest.iter().rev());
    if cfg!(windows) { PathBuf::from(key.to_string_lossy().to_lowercase()) } else { key }
}

pub(crate) fn escape_attr(v: &str) -> String {
    v.replace('&', "&amp;").replace('"', "&quot;")
}

/// Los archivos locales que enlaza la página: hojas (`<link rel="stylesheet" href>`) y scripts
/// (`<script src>`), tal como están escritos, en orden de aparición y sin repetir. Se descartan los
/// remotos (`://`), los sin protocolo (`//…`) y los `data:`.
pub fn linked_files_in(doc: &temiktli_core::Document) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for v in doc.linked_refs() {
        let lower = v.to_ascii_lowercase();
        if v.starts_with("//") || lower.starts_with("data:") || v.contains("://") || out.contains(&v) {
            continue;
        }
        out.push(v);
    }
    out
}

#[cfg(test)]
fn linked_files(html: &str) -> Vec<String> {
    linked_files_in(&temiktli_core::Document::parse(html))
}

/// ¿Alguna etiqueta `<link>` del documento apunta ya a `rel`?
pub fn is_linked(html: &str, rel: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    let want = rel.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find("<link") {
        let start = from + i;
        let end = lower[start..].find('>').map_or(lower.len(), |e| start + e);
        if lower[start..end].contains(&want) {
            return true;
        }
        from = end.max(start + 1);
    }
    false
}

/// Posición del `</head>` (no del `</header>`, que empieza igual). Es el primero del
/// documento: la cabecera siempre precede al cuerpo.
fn find_head_close(html: &str) -> Option<usize> {
    let lower = html.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find("</head") {
        let at = from + i;
        let next = lower.as_bytes().get(at + "</head".len()).copied();
        if matches!(next, None | Some(b'>' | b' ' | b'\t' | b'\r' | b'\n' | b'/')) {
            return Some(at);
        }
        from = at + 1;
    }
    None
}

/// Inserta `<link rel="stylesheet" href="…">` justo antes de `</head>`, en su propia línea
/// y con la sangría del cierre más dos espacios. `None` si el texto no tiene `</head>`.
/// Añade `<script src="…"></script>` justo antes del último `</body>`, en su propia línea con
/// la sangría del cuerpo si `</body>` empieza la suya. `None` si no hay `</body>`.
pub fn insert_script(html: &str, src: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let at = lower.rmatch_indices("</body").map(|(i, _)| i).find(|&i| {
        matches!(lower.as_bytes().get(i + 6), Some(b'>' | b' ' | b'\t' | b'\r' | b'\n'))
    })?;
    let tag = format!("<script src=\"{}\"></script>", escape_attr(src));
    let line_start = html[..at].rfind('\n').map_or(0, |i| i + 1);
    let lead = &html[line_start..at];
    let (pos, text) = if lead.trim().is_empty() {
        let eol = if html[..line_start].ends_with("\r\n") { "\r\n" } else { "\n" };
        (line_start, format!("{lead}  {tag}{eol}"))
    } else {
        (at, tag)
    };
    Some(format!("{}{}{}", &html[..pos], text, &html[pos..]))
}

/// ¿Carga ya la página el script `src`?
pub fn has_script(html: &str, src: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    let want = escape_attr(src).to_ascii_lowercase();
    lower.match_indices("<script").any(|(i, _)| {
        let end = lower[i..].find('>').map_or(lower.len(), |e| i + e);
        lower[i..end].contains(&want)
    })
}

pub fn insert_link(html: &str, href: &str) -> Option<String> {
    insert_in_head(html, &format!("<link rel=\"stylesheet\" href=\"{}\">", escape_attr(href)))
}

/// Pone `tag` justo antes de `</head>`: en su propia línea, con la sangría de la cabecera, si
/// `</head>` empieza la suya. `None` si no hay `</head>`.
pub fn insert_in_head(html: &str, tag: &str) -> Option<String> {
    let at = find_head_close(html)?;
    let line_start = html[..at].rfind('\n').map_or(0, |i| i + 1);
    let lead = &html[line_start..at];
    let (pos, text) = if lead.trim().is_empty() {
        let eol = if html[..line_start].ends_with("\r\n") { "\r\n" } else { "\n" };
        // Cada línea de una etiqueta de varias líneas lleva la misma sangría.
        let tag = tag.replace('\n', &format!("{eol}{lead}  "));
        (line_start, format!("{lead}  {tag}{eol}"))
    } else {
        (at, tag.to_string())
    };
    Some(format!("{}{}{}", &html[..pos], text, &html[pos..]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn site(name: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!("temiktli-site-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("site");
        fs::create_dir_all(root.join("css")).unwrap();
        fs::create_dir_all(root.join("img")).unwrap();
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::create_dir_all(root.join("node_modules")).unwrap();
        fs::write(root.join("index.html"), "<p>x</p>").unwrap();
        fs::write(root.join("Zeta.html"), "").unwrap();
        fs::write(root.join("index.html.bak"), "").unwrap();
        fs::write(root.join("css/main.css"), "p{}").unwrap();
        fs::write(root.join("img/a.png"), "").unwrap();
        fs::write(base.join("secreto.txt"), "no sirvas esto").unwrap();
        root
    }

    #[test]
    fn the_listing_says_which_files_open_in_a_tab() {
        let root = site("tab");
        fs::create_dir_all(root.join("js")).unwrap();
        fs::create_dir_all(root.join("media")).unwrap();
        fs::write(root.join("js/app.js"), "").unwrap();
        fs::write(root.join("img/logo.svg"), "<svg/>").unwrap();
        fs::write(root.join("media/v.mp4"), "").unwrap();
        let listing = list_site(&root);
        // Ni las páginas (se abren como documento), ni las imágenes, ni las carpetas.
        let tabs: Vec<&str> = listing.iter().filter(|e| e.tab).map(|e| e.path.as_str()).collect();
        assert_eq!(tabs, ["css/main.css", "img/logo.svg", "js/app.js"]);
        assert!(listing.iter().any(|e| e.path == "js" && e.is_dir && !e.tab));
        assert!(listing.iter().any(|e| e.path == "media/v.mp4" && !e.tab));
        // Un listado sin el dato (de antes de que existiera) se lee como «no».
        let old: FileEntry = serde_json::from_str(r#"{"path":"a.js","is_dir":false}"#).unwrap();
        assert!(!old.tab);
    }

    #[test]
    fn server_pages_are_pages_and_their_code_behind_is_not() {
        assert!(is_page("Default.aspx") && is_page("c/Menu.ASCX") && is_page("m/Site.Master"));
        assert!(is_server_page("m/Site.Master") && is_server_page("Default.aspx"));
        assert!(!is_server_page("a.html") && !is_server_page("t.dwt"));
        assert!(!is_page("Default.aspx.cs") && !is_page("Default.aspx.vb"));
        assert!(is_page("a.html") && is_page("t.dwt"));
    }

    #[test]
    fn the_listing_says_which_files_are_pages() {
        let root = site("page");
        fs::write(root.join("Default.aspx"), "").unwrap();
        fs::write(root.join("Util.cs"), "").unwrap();
        fs::write(root.join("x.png"), "").unwrap();
        let listing = list_site(&root);
        let by = |f: fn(&FileEntry) -> bool| -> Vec<String> {
            listing.iter().filter(|e| f(e)).map(|e| e.path.clone()).collect()
        };
        assert_eq!(by(|e| e.page), ["Default.aspx", "index.html", "Zeta.html"]);
        assert_eq!(by(|e| e.tab), ["css/main.css", "Util.cs"]);
        // Un listado de antes de que existiera el dato se lee como «no es página».
        let old: FileEntry = serde_json::from_str(r#"{"path":"a.html","is_dir":false}"#).unwrap();
        assert!(!old.page);
    }

    #[test]
    fn lists_in_tree_order_and_skips_noise() {
        let root = site("list");
        let paths: Vec<_> = list_site(&root).into_iter().map(|e| (e.path, e.is_dir)).collect();
        assert_eq!(
            paths,
            [
                ("css".to_string(), true),
                ("css/main.css".to_string(), false),
                ("img".to_string(), true),
                ("img/a.png".to_string(), false),
                ("index.html".to_string(), false),
                ("Zeta.html".to_string(), false),
            ]
        );
    }

    #[test]
    fn resolves_only_files_inside_the_site() {
        let root = site("resolve");
        assert!(resolve_in_root(&root, "css/main.css").is_some());
        assert!(resolve_in_root(&root, "index.html").is_some());
        for bad in [
            "", "css", "../secreto.txt", "css/../../secreto.txt", "./index.html", "/index.html",
            "C:/Windows/win.ini", "css\\main.css", "css//main.css", "nada.css", "css/",
        ] {
            assert!(resolve_in_root(&root, bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn link_is_inserted_on_its_own_line_before_head_closes() {
        let html = "<html>\n<head>\n  <title>T</title>\n</head>\n<body></body></html>";
        let out = insert_link(html, "css/main.css").unwrap();
        assert_eq!(
            out,
            "<html>\n<head>\n  <title>T</title>\n  <link rel=\"stylesheet\" href=\"css/main.css\">\n</head>\n<body></body></html>"
        );
        // Un <head> en una sola línea: la etiqueta va justo antes del cierre.
        let out = insert_link("<head><title>T</title></head>", "a&b.css").unwrap();
        assert_eq!(out, "<head><title>T</title><link rel=\"stylesheet\" href=\"a&amp;b.css\"></head>");
        // CRLF se respeta; sin </head> no se inventa nada.
        let out = insert_link("<head>\r\n</head>", "a.css").unwrap();
        assert_eq!(out, "<head>\r\n  <link rel=\"stylesheet\" href=\"a.css\">\r\n</head>");
        assert!(insert_link("<p>sin cabecera</p>", "a.css").is_none());
    }

    #[test]
    fn link_goes_in_head_not_in_a_header_element() {
        // Regresión: «</header>» empieza igual que «</head» y se confundía con él.
        let html = "<html>\n<head>\n<title>T</title>\n</head>\n<body>\n<header>\n  <h1>x</h1>\n</header>\n</body></html>";
        let out = insert_link(html, "a.css").unwrap();
        let link = out.find("<link").unwrap();
        assert!(link < out.find("</head>").unwrap(), "{out}");
        assert!(link < out.find("<body>").unwrap(), "{out}");
        assert_eq!(out.matches("<link").count(), 1);
        // Sin <head> pero con <header>: no hay dónde vincular.
        assert!(insert_link("<body><header></header></body>", "a.css").is_none());
        // «</head >» con espacio sí es el cierre.
        assert!(insert_link("<head></head >", "a.css").is_some());
    }

    #[test]
    fn a_style_block_goes_at_the_end_of_the_head_with_its_indentation() {
        let html = "<html>\r\n  <head>\r\n    <title>x</title>\r\n  </head>\r\n</html>";
        let out = insert_in_head(html, "<style>\n</style>").unwrap();
        assert_eq!(out, "<html>\r\n  <head>\r\n    <title>x</title>\r\n    <style>\r\n    </style>\r\n  </head>\r\n</html>");
        assert_eq!(insert_in_head("<head><title>x</title></head>", "<style>\n</style>").unwrap(),
            "<head><title>x</title><style>\n</style></head>");
        assert_eq!(insert_in_head("<p>x</p>", "<style></style>"), None);
    }

    #[test]
    fn scripts_go_before_the_end_of_the_body() {
        let html = "<html>\r\n<body>\r\n  <p>x</p>\r\n</body>\r\n</html>";
        let out = insert_script(html, "js/app.js").unwrap();
        assert_eq!(out, "<html>\r\n<body>\r\n  <p>x</p>\r\n  <script src=\"js/app.js\"></script>\r\n</body>\r\n</html>");
        assert!(has_script(&out, "js/app.js") && !has_script(&out, "js/otro.js"));
        // En la misma línea; `</bodyx>` no cuenta; sin `</body>`, nada.
        assert_eq!(insert_script("<body><p>x</p></BODY>", "a.js").unwrap(), "<body><p>x</p><script src=\"a.js\"></script></BODY>");
        assert_eq!(insert_script("<p>x</p></bodyx>", "a.js"), None);
    }

    #[test]
    fn images_get_a_safe_src_and_a_readable_alt() {
        assert!(is_image("img/Foto.PNG") && is_image("a.svg") && !is_image("a.css") && !is_image("png"));
        assert_eq!(alt_from("img/logo-principal_2024.png"), "logo principal 2024");
        assert_eq!(alt_from("sin-ext"), "sin ext");
    }

    #[test]
    fn new_files_are_created_only_where_it_is_safe() {
        let root = site("newfile");
        assert!(new_file_target(&root, "css/nuevo.css").is_ok());
        assert!(new_file_target(&root, "pagina.html").is_ok());
        for (bad, why) in [
            ("css/main.css", "ya existe"),
            ("INDEX.HTML", "ya existe (Windows no distingue mayúsculas)"),
            ("a.zip", "extensión no permitida"),
            ("sin-ext", "sin extensión"),
            ("../fuera.css", "sube de carpeta"),
            ("css/../../fuera.css", "sube de carpeta"),
            ("/abs.css", "ruta absoluta"),
            ("C:/x.css", "unidad"),
            ("css\\x.css", "barra invertida"),
            ("noexiste/x.css", "carpeta inexistente"),
            ("css//x.css", "componente vacío"),
            ("con.css", "nombre reservado de Windows"),
            ("a<b.css", "carácter prohibido"),
        ] {
            assert!(new_file_target(&root, bad).is_err(), "{bad}: {why}");
        }
        assert!(new_file_target(&root, "css/").is_err());
    }

    #[test]
    fn new_files_can_be_of_any_type_the_editor_opens() {
        let root = site("newtypes");
        fs::create_dir_all(root.join("js")).unwrap();
        for ok in [
            "js/nuevo.js", "a.mjs", "a.json", "a.xml", "a.svg", "a.txt", "a.md", "a.php", "a.less", "a.scss",
            "css/nuevo.css", "pagina.html", "otra.htm", "DATOS.JSON",
        ] {
            assert!(new_file_target(&root, ok).is_ok(), "{ok}");
        }
        // Lo demás se rechaza diciendo qué tipos sí: una plantilla nace con «Guardar como plantilla».
        for bad in ["a.zip", "a.dwt", "a.png", ".json"] {
            let err = new_file_target(&root, bad).expect_err(bad);
            assert!(err.contains(".json") && err.contains(".scss") && err.contains(".html"), "{bad}: {err}");
            assert!(!err.contains(".dwt"), "{bad}: {err}");
        }
    }

    #[test]
    fn the_new_field_tells_folders_from_files() {
        for folder in ["img", "img/", "assets/fuentes", "assets/fuentes/", " css "] {
            assert!(wants_folder(folder), "{folder}");
        }
        for file in ["a.css", "css/a.css", "pagina.html", "x.txt", ".oculto"] {
            assert!(!wants_folder(file), "{file}");
        }
    }

    #[test]
    fn new_folders_are_created_only_inside_the_site() {
        let root = site("newfolder");
        let canon = root.canonicalize().unwrap();
        assert_eq!(new_folder_target(&root, "fuentes").unwrap(), canon.join("fuentes"));
        assert_eq!(new_folder_target(&root, "fuentes/").unwrap(), canon.join("fuentes"));
        // Las intermedias que faltan se crean; las que existen se respetan.
        assert_eq!(new_folder_target(&root, "css/temas/oscuro").unwrap(), canon.join("css").join("temas/oscuro"));
        assert_eq!(new_folder_target(&root, "a/b/c").unwrap(), canon.join("a/b/c"));
        for (bad, why) in [
            ("css", "ya existe"),
            ("CSS/", "ya existe (Windows no distingue mayúsculas)"),
            ("index.html/sub", "un archivo no es carpeta"),
            ("../fuera", "sube de carpeta"),
            ("css/../../fuera", "sube de carpeta"),
            ("/abs", "ruta absoluta"),
            ("C:/x", "unidad"),
            ("a\\b", "barra invertida"),
            ("a//b", "componente vacío"),
            ("con", "nombre reservado"),
            ("a<b", "carácter prohibido"),
            ("", "vacío"),
            ("/", "vacío"),
            ("1/2/3/4/5/6/7/8/9", "demasiado profunda"),
        ] {
            assert!(new_folder_target(&root, bad).is_err(), "{bad}: {why}");
        }
    }

    #[test]
    fn new_file_templates_match_their_type() {
        assert_eq!(new_file_template("css/tema.css"), "/* tema */\n");
        let html = new_file_template("pagina.html");
        assert!(html.starts_with("<!DOCTYPE html>") && html.contains("<title>pagina</title>"));
        assert!(html.contains("<meta charset=\"utf-8\">"));
        assert!(new_file_template("a&b.html").contains("<title>a&amp;b</title>"));
        assert!(new_file_template("OTRA.HTM").starts_with("<!DOCTYPE html>"));
        // Los demás tipos nacen vacíos: un esqueleto de página dentro de un .js sería basura.
        for empty in ["a.js", "a.mjs", "a.json", "notas.txt", "a.md", "a.php", "a.xml", "a.less", "a.scss", "A.JSON"] {
            assert_eq!(new_file_template(empty), "", "{empty}");
        }
        // …menos un .svg, que sin su elemento raíz no es una imagen.
        assert_eq!(
            new_file_template("img/logo.svg"),
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 100 100\">\n</svg>\n"
        );
    }

    #[test]
    fn linked_files_lists_local_sheets_and_scripts_in_order() {
        let html = "<head><link rel=\"stylesheet\" href=\"css/a.css\"><script src=\"js/b.js\"></script>\
                    <link rel=\"icon\" href=\"f.ico\"></head>";
        assert_eq!(linked_files(html), ["css/a.css", "js/b.js"]);
    }

    #[test]
    fn linked_files_skip_remote_protocol_relative_data_and_empty() {
        let html = "<head><link rel=stylesheet href='https://x/a.css'><script src='//cdn/a.js'></script>\
                    <link rel=stylesheet href='data:text/css,p{}'><script src=\"\"></script>\
                    <script src='http://x/b.js'></script><link rel=stylesheet href='css/ok.css'></head>";
        assert_eq!(linked_files(html), ["css/ok.css"]);
    }

    #[test]
    fn linked_files_are_not_repeated() {
        let html = "<head><link rel=stylesheet href='css/a.css'><script src='js/b.js'></script>\
                    <link rel=stylesheet href='css/a.css'><script src='js/b.js'></script></head>";
        assert_eq!(linked_files(html), ["css/a.css", "js/b.js"]);
    }

    #[test]
    fn rel_with_several_words_counts() {
        let html = "<head><LINK REL='preload stylesheet' href='css/a.css'><link rel='preload' href='css/b.css'></head>";
        assert_eq!(linked_files(html), ["css/a.css"]);
    }

    #[test]
    fn detects_existing_links() {
        let html = "<head><LINK rel=stylesheet href='css/Main.css'><link rel=icon href=x.ico></head>";
        assert!(is_linked(html, "css/main.css"));
        assert!(!is_linked(html, "css/other.css"));
        assert!(!is_linked("<p>css/main.css</p>", "css/main.css"));
    }

    #[test]
    fn a_library_item_name_is_a_file_name() {
        assert_eq!(library_file_name(" Pie "), Some("Pie.lbi".into()));
        assert_eq!(library_file_name("pie.LBI"), Some("pie.lbi".into()));
        assert_eq!(library_file_name("menú v1.2"), Some("menú v1.2.lbi".into()));
        for bad in ["", "  ", ".lbi", "a/b", "a\\b", "..", "a\"b", "a'b", "a--b", "CON", "a>b"] {
            assert_eq!(library_file_name(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn entry_named_ignores_case_on_every_system() {
        let root = std::env::temp_dir().join(format!("tk-entry-named-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("css")).unwrap();
        std::fs::write(root.join("index.html"), "").unwrap();
        assert_eq!(entry_named(&root, "INDEX.HTML"), Some(root.join("index.html")));
        assert_eq!(entry_named(&root, "Css"), Some(root.join("css")));
        assert_eq!(entry_named(&root, "otro.html"), None);
        assert_eq!(entry_named(&root.join("no-existe"), "x"), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn same_file_by_two_routes_is_one_key() {
        let base = std::env::temp_dir().join(format!("tk-file-key-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let web = base.join("web");
        fs::create_dir_all(web.join("css")).unwrap();
        fs::create_dir_all(web.join("blog")).unwrap();
        fs::write(web.join("css/a.css"), "p{}").unwrap();
        let key = file_key(&web.join("css").join("a.css"));
        assert_eq!(file_key(&web.join("blog").join("..").join("css").join("a.css")), key);
        assert_eq!(file_key(&web.join(".").join("css").join("a.css")), key);
        if cfg!(windows) {
            assert_eq!(file_key(&base.join("WEB").join("CSS").join("A.CSS")), key);
            assert!(!key.to_string_lossy().starts_with(r"\\?\"), "{key:?}");
        }
        // Un archivo que aún no existe tiene la misma clave que tendrá cuando exista.
        let new = file_key(&web.join("blog").join("..").join("css").join("b.css"));
        fs::write(web.join("css/b.css"), "").unwrap();
        assert_eq!(new, file_key(&web.join("css").join("b.css")));
        assert_ne!(new, key);
        let _ = fs::remove_dir_all(&base);
    }
}
