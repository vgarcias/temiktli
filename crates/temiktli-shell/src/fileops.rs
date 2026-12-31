//! Operaciones de archivos del sitio que pueden romper enlaces: medir a quién afectan,
//! renombrar y enviar a la Papelera. La lógica vive aquí, sin ventanas, para poder probarla.

use std::path::{Path, PathBuf};

use crate::encoding;
use crate::relink;
use crate::site;
use temiktli_core::{Category, Dialect, Document, ReviewCounts, Severity, t};

/// Un archivo del sitio que enlaza al elemento afectado, y cuántas veces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Referrer {
    pub rel: String,
    pub links: usize,
}

/// Lo que cambia (o se rompe) si se renombra o borra un elemento del sitio.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Impact {
    /// Archivos que enlazan al elemento (o a algo dentro, si es carpeta), por ruta.
    pub referrers: Vec<Referrer>,
    /// `.html/.htm/.css` que no se pudieron leer como texto.
    pub not_checked: usize,
    /// Archivos y subcarpetas que contiene el elemento (0 y 0 si es un archivo).
    pub files: usize,
    pub dirs: usize,
}

/// Todo lo que hay bajo `dir` (carpetas y archivos, con ruta del sitio), sin los límites de
/// profundidad y número de `site::list_site`. Se omiten lo oculto, las carpetas pesadas y
/// los enlaces simbólicos (podrían apuntar fuera del sitio).
pub(crate) fn walk_all(dir: &Path, prefix: &str, out: &mut Vec<(String, bool)>) {
    let mut left = usize::MAX;
    walk_within(dir, prefix, out, &mut left, None);
}

/// Como `walk_all`, pero mirando como mucho `left` entradas (las omitidas también cuentan) y
/// hasta `until`. `false` si se agotan las entradas o pasa el plazo: entonces `out` está a
/// medias. El plazo se comprueba al entrar en cada carpeta, y de una carpeta enorme no se lee
/// más de lo que queda.
pub(crate) fn walk_within(
    dir: &Path,
    prefix: &str,
    out: &mut Vec<(String, bool)>,
    left: &mut usize,
    until: Option<std::time::Instant>,
) -> bool {
    if until.is_some_and(|u| std::time::Instant::now() >= u) {
        return false;
    }
    let Ok(read) = std::fs::read_dir(dir) else { return true };
    let raw: Vec<_> = read.take(left.saturating_add(1)).collect();
    if raw.len() > *left {
        return false;
    }
    *left -= raw.len();
    let mut entries: Vec<(String, bool)> = raw
        .into_iter()
        .filter_map(Result::ok)
        .filter_map(|e| {
            let ty = e.file_type().ok()?;
            if ty.is_symlink() {
                return None;
            }
            let name = e.file_name().into_string().ok()?;
            let skip = name.starts_with('.') || (ty.is_dir() && site::is_skipped_dir(&name));
            (!skip).then_some((name, ty.is_dir()))
        })
        .collect();
    entries.sort();
    for (name, is_dir) in entries {
        let rel = format!("{prefix}{name}");
        out.push((rel.clone(), is_dir));
        if is_dir && !walk_within(&dir.join(&name), &format!("{rel}/"), out, left, until) {
            return false;
        }
    }
    true
}

/// Las carpetas del sitio, para `relink`.
pub fn site_folders(root: Option<&Path>) -> impl Fn(&str) -> bool + '_ {
    move |rel| root.is_some_and(|root| rel.split('/').fold(root.to_path_buf(), |p, seg| p.join(seg)).is_dir())
}

/// Qué archivos enlazan a `target_rel` (o a algo dentro, si `is_dir`) y qué contiene.
/// `ignore_inside` (borrar) descarta los archivos que están dentro del propio destino:
/// se van con él. No se revisa un `.html/.htm/.css` que no sea UTF-8 legible: se cuenta
/// en `not_checked` para avisar en vez de ignorarlo en silencio.
pub fn impact(root: &Path, target_rel: &str, is_dir: bool, ignore_inside: bool) -> Impact {
    let mut all = Vec::new();
    walk_all(root, "", &mut all);
    let mut im = Impact::default();
    let folders = site_folders(Some(root));
    for (rel, entry_is_dir) in &all {
        let inside = relink::points_into(rel, target_rel, true) && !rel.eq_ignore_ascii_case(target_rel);
        if is_dir && inside {
            if *entry_is_dir {
                im.dirs += 1;
            } else {
                im.files += 1;
            }
        }
        if *entry_is_dir {
            continue;
        }
        let Some(kind) = relink::kind_of(rel) else { continue };
        if ignore_inside && relink::points_into(rel, target_rel, is_dir) {
            continue;
        }
        let Some(text) = read_text(&root.join(rel)) else {
            im.not_checked += 1;
            continue;
        };
        let links = relink::site_links(&text, kind, rel, &folders).iter().filter(|l| relink::points_into(&l.to, target_rel, is_dir)).count();
        if links > 0 {
            im.referrers.push(Referrer { rel: rel.clone(), links });
        }
    }
    im.referrers.sort_by(|a, b| a.rel.cmp(&b.rel));
    im
}

/// Dónde van los elementos borrados. En la aplicación es la Papelera de Windows; en los
/// tests, una carpeta cualquiera (o un fallo), para no tocar la Papelera real.
pub trait Trash {
    fn send(&self, abs: &Path) -> Result<(), String>;
}

pub struct SystemTrash;

impl Trash for SystemTrash {
    fn send(&self, abs: &Path) -> Result<(), String> {
        trash::delete(abs).map_err(|e| t!("site.trash_failed", error = e))
    }
}

/// Ruta absoluta de `rel` (archivo o carpeta del sitio) si existe, está dentro de `root` y no
/// es un enlace simbólico (podría llevar fuera del sitio).
pub(crate) fn locate(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let bad = || t!("site.not_a_site_item", path = rel);
    if rel.is_empty()
        || rel.starts_with('/')
        || rel.contains(['\\', ':'])
        || rel.split('/').any(|s| s.is_empty() || s == "." || s == "..")
    {
        return Err(bad());
    }
    let root = root.canonicalize().map_err(|e| t!("site.root_unreadable", error = e))?;
    let abs = root.join(rel);
    let meta = std::fs::symlink_metadata(&abs).map_err(|_| bad())?;
    if meta.file_type().is_symlink() {
        return Err(bad());
    }
    let parent = abs.parent().and_then(|p| p.canonicalize().ok()).ok_or_else(bad)?;
    if !parent.starts_with(&root) {
        return Err(bad());
    }
    Ok(abs)
}

/// Lo que hay que saber de un renombrado antes de hacerlo.
#[derive(Debug, Clone)]
pub struct RenamePlan {
    pub from_rel: String,
    pub to_rel: String,
    pub from_abs: PathBuf,
    pub to_abs: PathBuf,
    pub is_dir: bool,
    /// El nombre nuevo es idéntico al actual.
    pub unchanged: bool,
    /// Un archivo cambia de extensión (incluido quitarla o añadirla).
    pub ext_changed: bool,
    /// Ya hay otro elemento con ese nombre en la carpeta.
    pub exists: bool,
    pub exists_is_dir: bool,
}

/// Prepara el renombrado de `rel` a `new_name` (solo el nombre, sin carpetas): valida el
/// nombre como los de Windows y mide lo que el usuario debe confirmar. No toca el disco.
pub fn plan_rename(root: &Path, rel: &str, new_name: &str) -> Result<RenamePlan, String> {
    let from_abs = locate(root, rel)?;
    if new_name.contains(['/', '\\']) {
        return Err(t("site.name_has_slash"));
    }
    site::check_segments(&[new_name])?;
    let current = rel.rsplit('/').next().unwrap_or(rel);
    let to_rel = format!("{}{new_name}", &rel[..rel.len() - current.len()]);
    let to_abs = from_abs.with_file_name(new_name);
    let is_dir = from_abs.is_dir();
    let unchanged = new_name == current;
    let case_only = !unchanged && new_name.to_lowercase() == current.to_lowercase();
    // Cambiar solo mayúsculas apunta al mismo elemento: no es «ya existe».
    let exists = !unchanged && !case_only && std::fs::symlink_metadata(&to_abs).is_ok();
    let ext = |n: &str| n.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    Ok(RenamePlan {
        from_rel: rel.to_string(),
        to_rel,
        exists_is_dir: exists && to_abs.is_dir(),
        ext_changed: !is_dir && ext(current) != ext(new_name),
        from_abs,
        to_abs,
        is_dir,
        unchanged,
        exists,
    })
}

/// Hace el renombrado en disco. Si el nombre ya existe solo sigue con `replace`, y entonces
/// el existente va a la Papelera (si eso falla no se renombra nada).
pub fn apply_rename(plan: &RenamePlan, replace: bool, trash: &dyn Trash) -> Result<(), String> {
    if plan.unchanged {
        return Ok(());
    }
    if plan.exists {
        if !replace {
            return Err(t!("site.already_exists", path = plan.to_rel));
        }
        trash.send(&plan.to_abs)?;
    }
    std::fs::rename(&plan.from_abs, &plan.to_abs).map_err(|e| t!("site.rename_failed", path = plan.from_rel, error = e))
}

/// El texto del archivo `abs`, en la codificación que tenga. `None` si no se puede leer como texto.
/// `f` de cada elemento, en su orden, repartido entre varios hilos: leer miles de archivos de uno en
/// uno es casi todo esperar al disco. Deja libre la mitad de los núcleos.
pub(crate) fn in_parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    let workers = (cores / 2).clamp(1, 8).min(items.len());
    if workers <= 1 {
        return items.iter().map(f).collect();
    }
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        while let i = next.fetch_add(1, Ordering::Relaxed)
            && let Some(item) = items.get(i)
        {
            done.push((i, f(item)));
        }
        done
    };
    let mut all: Vec<(usize, R)> = std::thread::scope(|s| {
        let threads: Vec<_> = (0..workers).map(|_| s.spawn(work)).collect();
        threads.into_iter().flat_map(|t| t.join().expect("hilo de lectura")).collect()
    });
    all.sort_unstable_by_key(|(i, _)| *i);
    all.into_iter().map(|(_, r)| r).collect()
}

fn read_text(abs: &Path) -> Option<String> {
    encoding::read(abs).ok()?.map(|(text, _)| text)
}

#[derive(Debug, Default)]
pub struct RelinkReport {
    pub updated: Vec<String>,
    pub failed: Vec<(String, String)>,
    pub kept: Vec<crate::backups::Kept>,
}

/// Tras renombrar en disco: reescribe en disco los enlaces de los demás archivos. `skip`
/// son rutas (tras el renombrado) de archivos abiertos con cambios en memoria.
/// Antes de reescribir cada archivo, `keep` guarda su original (en producción,
/// `backups::keep_original`): si no hay copia posible, ese archivo no se reescribe y va a
/// `failed` con el motivo. Las copias hechas quedan en `kept`.
pub fn relink_site(
    root: &Path,
    plan: &RenamePlan,
    skip: &[String],
    keep: &mut dyn FnMut(&Path) -> Result<Option<crate::backups::Kept>, String>,
) -> RelinkReport {
    let mut all = Vec::new();
    walk_all(root, "", &mut all);
    let mut report = RelinkReport::default();
    let folders = site_folders(Some(root));
    for (rel, entry_is_dir) in all {
        let Some(kind) = relink::kind_of(&rel).filter(|_| !entry_is_dir) else { continue };
        if skip.iter().any(|s| site::rel_key(s) == site::rel_key(&rel)) {
            continue;
        }
        // Los que no se pueden leer ya se avisaron en `Impact::not_checked`. La ruta se une por
        // partes: con una raíz `\\?\` de Windows, `/` no separa carpetas.
        let abs = rel.split('/').fold(root.to_path_buf(), |p, s| p.join(s));
        let Ok(Some((text, encoding))) = encoding::read(&abs) else { continue };
        let from_old = location_before(plan, &rel);
        let (new_body, n) = relink::retarget(&text, kind, &from_old, &rel, &plan.from_rel, &plan.to_rel, plan.is_dir, &folders);
        if n == 0 {
            continue;
        }
        // Antes de la copia: un nombre que no existe en la codificación de este archivo no se
        // puede escribir en él, y entonces no se toca.
        let out = match encoding.encode(&new_body) {
            Ok(out) => out,
            Err(e) => {
                report.failed.push((rel, crate::saving::unencodable_text(e, encoding)));
                continue;
            }
        };
        let kept = match keep(&abs) {
            Ok(kept) => kept,
            Err(e) => {
                report.failed.push((rel, e));
                continue;
            }
        };
        match std::fs::write(&abs, out) {
            Ok(()) => report.updated.push(rel),
            Err(e) => report.failed.push((rel, e.to_string())),
        }
        // La copia se hizo aunque la escritura fallase: sigue siendo el original.
        report.kept.extend(kept);
    }
    report
}

/// Dónde estaba `rel` antes del renombrado: si el elemento renombrado es él o una carpeta que
/// lo contiene, su ruta cambió; el resto no se movió.
fn location_before(plan: &RenamePlan, rel: &str) -> String {
    if relink::points_into(rel, &plan.to_rel, plan.is_dir) {
        format!("{}{}", plan.from_rel, rel.get(plan.to_rel.len()..).unwrap_or(""))
    } else {
        rel.to_string()
    }
}

/// Envía `rel` (archivo o carpeta del sitio) a la Papelera. Si no se puede, no se borra por
/// ninguna otra vía: el error vuelve tal cual.
pub fn delete_to_trash(root: &Path, rel: &str, trash: &dyn Trash) -> Result<(), String> {
    trash.send(&locate(root, rel)?)
}

// ---------- Comprobar enlaces ----------

/// Un enlace del sitio a un archivo que no existe. `line` y `col` (desde 0) y `len` están en
/// unidades UTF-16, como las que espera `GoTo`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct BrokenLink {
    pub file: String,
    pub value: String,
    pub line: usize,
    pub col: usize,
    pub len: usize,
}

/// Resultado de comprobar los enlaces de todo el sitio.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LinkReport {
    pub broken: Vec<BrokenLink>,
    /// Páginas a las que no enlaza ningún otro archivo (salvo las `index.*`, que son la entrada).
    pub orphans: Vec<String>,
    /// `.html/.htm/.css` revisados, y los que no se pudieron leer (de codificación desconocida, demasiado grandes…).
    pub checked: usize,
    pub not_checked: usize,
}

/// Tamaño máximo de un archivo que se revisa.
const MAX_CHECKED_FILE: u64 = 2_000_000;

/// Comprueba los enlaces de los archivos del sitio. `entries` es todo lo que hay en él (como
/// lo da `walk_all`); `read` da el texto de un archivo (`None` si no se puede leer); `exists`
/// mira si existe algo que no está en `entries` (lo oculto no se lista). Los enlaces externos,
/// los anclas solas y los que salen de la carpeta del sitio no se comprueban. Se compara sin
/// distinguir mayúsculas, como Windows.
pub fn check_links(
    entries: &[(String, bool)],
    read: &(dyn Fn(&str) -> Option<String> + Sync),
    exists: &(dyn Fn(&str) -> bool + Sync),
) -> LinkReport {
    let known: std::collections::HashSet<String> = entries.iter().map(|(r, _)| r.to_lowercase()).collect();
    let dirs: std::collections::HashSet<String> = entries.iter().filter(|(_, is_dir)| *is_dir).map(|(r, _)| r.to_lowercase()).collect();
    let folders = |rel: &str| dirs.contains(&rel.to_lowercase());
    let mut linked: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut report = LinkReport::default();
    let mut pages = Vec::new();
    let mut files = Vec::new();
    for (rel, is_dir) in entries {
        let Some(kind) = relink::kind_of(rel).filter(|_| !is_dir) else { continue };
        files.push((rel, kind));
        // Una plantilla o un elemento de biblioteca no se visitan: que nadie los enlace no los
        // hace huérfanos.
        let is_template = [temiktli_core::template::TEMPLATE_EXT, temiktli_core::library::LIBRARY_EXT]
            .iter()
            .any(|ext| rel.to_ascii_lowercase().ends_with(&format!(".{ext}")));
        // Una página de servidor tampoco: se llega a ella desde código, no desde un enlace.
        if kind == relink::Kind::Html && !is_template && !site::is_server_page(rel) {
            pages.push(rel.clone());
        }
    }
    // De cada archivo, a qué enlaza y qué enlaces suyos están rotos.
    let checked = in_parallel(&files, |(rel, kind)| {
        let text = read(rel)?;
        let (mut to, mut broken) = (Vec::new(), Vec::new());
        for relink::SiteLink { at: r, to: target, sure } in relink::site_links(&text, *kind, rel, &folders) {
            let key = target.to_lowercase();
            // Con la `<base>` en otro dominio no se sabe si debería estar aquí.
            let found = !sure || known.contains(&key) || exists(&target);
            // Un enlace de una página a sí misma no la saca de huérfana.
            if key != rel.to_lowercase() {
                to.push(key);
            }
            if found {
                continue;
            }
            let before = &text[..r.start];
            let line_start = before.rfind('\n').map_or(0, |p| p + 1);
            broken.push(BrokenLink {
                file: rel.to_string(),
                value: r.value.clone(),
                line: before.matches('\n').count(),
                col: before[line_start..].encode_utf16().count(),
                len: r.value.encode_utf16().count(),
            });
        }
        Some((to, broken))
    });
    for file in checked {
        let Some((to, broken)) = file else {
            report.not_checked += 1;
            continue;
        };
        report.checked += 1;
        linked.extend(to);
        report.broken.extend(broken);
    }
    report.orphans = pages
        .into_iter()
        .filter(|p| {
            let name = p.rsplit('/').next().unwrap_or(p).to_lowercase();
            !matches!(name.as_str(), "index.html" | "index.htm") && !linked.contains(&p.to_lowercase())
        })
        .collect();
    report
}

/// Recursos del sitio para el panel: archivos por tipo (rutas del sitio) y los colores y las
/// direcciones externas que usan sus páginas y hojas de estilo.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SiteAssets {
    pub images: Vec<String>,
    pub media: Vec<String>,
    pub scripts: Vec<String>,
    pub styles: Vec<String>,
    pub fonts: Vec<String>,
    pub colors: Vec<String>,
    pub urls: Vec<String>,
    /// Los elementos de biblioteca (`.lbi`).
    pub library: Vec<String>,
}

/// Máximo de páginas y hojas que se leen buscando colores y direcciones.
const MAX_ASSET_TEXTS: usize = 400;
/// Máximo de colores y de direcciones que se devuelven.
const MAX_ASSET_VALUES: usize = 300;

/// Los recursos de la carpeta `root`. Los archivos de `open` (ruta y texto) se leen de ahí,
/// con sus cambios sin guardar.
pub fn site_assets(root: &Path, open: &[(String, String)]) -> SiteAssets {
    use temiktli_core::assets::{self, AssetKind};
    let mut entries = Vec::new();
    walk_all(root, "", &mut entries);
    let mut out = SiteAssets::default();
    let (mut colors, mut urls) = (Vec::new(), Vec::new());
    let mut read_count = 0;
    for (rel, is_dir) in entries {
        if is_dir {
            continue;
        }
        let kind = assets::kind_of(&rel);
        match kind {
            AssetKind::Image => out.images.push(rel.clone()),
            AssetKind::Media => out.media.push(rel.clone()),
            AssetKind::Script => out.scripts.push(rel.clone()),
            AssetKind::Style => out.styles.push(rel.clone()),
            AssetKind::Font => out.fonts.push(rel.clone()),
            AssetKind::Page | AssetKind::Other => {}
        }
        if crate::is_library_item(Path::new(&rel)) {
            out.library.push(rel.clone());
        }
        let is_page = site::is_page(&rel);
        if !(is_page || kind == AssetKind::Style) || read_count >= MAX_ASSET_TEXTS {
            continue;
        }
        let text = match open.iter().find(|(r, _)| site::rel_key(r) == site::rel_key(&rel)) {
            Some((_, t)) => Some(t.clone()),
            None => std::fs::metadata(root.join(&rel))
                .ok()
                .filter(|m| m.len() <= MAX_CHECKED_FILE)
                .and_then(|_| read_text(&root.join(&rel))),
        };
        let Some(text) = text else { continue };
        read_count += 1;
        colors.extend(if is_page { assets::page_colors(&text) } else { assets::css_colors(&text) });
        urls.extend(assets::external_urls(&text));
    }
    let unique = |mut v: Vec<String>| {
        let mut seen = std::collections::HashSet::new();
        v.retain(|x| seen.insert(x.clone()));
        v.truncate(MAX_ASSET_VALUES);
        v
    };
    out.colors = unique(colors);
    out.urls = unique(urls);
    out
}

/// Páginas del sitio (no las de servidor, que no se hacen con plantilla) hechas desde la plantilla `template_rel` (ruta del sitio, p. ej.
/// `Templates/base.dwt`), con su texto. Las de `open` (ruta y texto) se leen de ahí, con sus
/// cambios sin guardar; las que no se pueden leer se omiten.
pub fn template_pages(root: &Path, template_rel: &str, open: &[(String, String)]) -> Vec<(String, String)> {
    pages_where(root, template_rel, open, |text| {
        temiktli_core::template::template_of(text)
            .is_some_and(|from| site::rel_key(from.trim_start_matches('/')) == site::rel_key(template_rel))
    })
}

/// Páginas y plantillas del sitio (no las de servidor) con alguna copia del elemento de biblioteca
/// `item_rel` (`Library/pie.lbi`), con su texto; `open`, como en `template_pages`.
pub fn library_pages(root: &Path, item_rel: &str, open: &[(String, String)]) -> Vec<(String, String)> {
    use temiktli_core::library;
    pages_where(root, item_rel, open, |text| library::items(text).iter().any(|i| library::same_path(&i.path, item_rel)))
}

/// Las páginas del sitio que no son de servidor, ni `source`, y cuyo texto cumple `wanted`.
fn pages_where(root: &Path, source: &str, open: &[(String, String)], wanted: impl Fn(&str) -> bool) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    walk_all(root, "", &mut entries);
    entries
        .into_iter()
        .filter(|(rel, is_dir)| !is_dir && site::is_page(rel) && !site::is_server_page(rel) && !rel.eq_ignore_ascii_case(source))
        .filter_map(|(rel, _)| {
            let text = match open.iter().find(|(r, _)| site::rel_key(r) == site::rel_key(&rel)) {
                Some((_, t)) => t.clone(),
                None => read_text(&root.join(&rel))?,
            };
            wanted(&text).then_some((rel, text))
        })
        .collect()
}

/// `check_links` sobre la carpeta `root`. Los archivos de `open` (ruta del sitio y texto) se
/// leen de ahí y no del disco: así cuentan los cambios sin guardar.
pub fn check_site_links(root: &Path, open: &[(String, String)]) -> LinkReport {
    let mut entries = Vec::new();
    walk_all(root, "", &mut entries);
    let read = |rel: &str| -> Option<String> {
        if let Some((_, text)) = open.iter().find(|(r, _)| site::rel_key(r) == site::rel_key(rel)) {
            return Some(text.clone());
        }
        let abs = root.join(rel);
        if std::fs::metadata(&abs).ok()?.len() > MAX_CHECKED_FILE {
            return None;
        }
        read_text(&abs)
    };
    let exists = |rel: &str| site::resolve_in_root(root, rel).is_some_and(|p| p.exists());
    check_links(&entries, &read, &exists)
}

// ---------- Revisar todo el sitio ----------

/// Un aviso de una página del sitio. `line` y `col` (desde 0, `col` en unidades UTF-16) son los
/// que espera `GoTo`; los avisos de todo el documento van a su principio.
#[derive(Debug, Clone, serde::Serialize)]
pub struct SiteIssue {
    pub severity: Severity,
    pub category: Category,
    pub rule: String,
    pub message: String,
    pub line: usize,
    pub col: usize,
}

/// Los avisos de una página. `summary` es su recuento; `note`, por qué no se comprobaron las
/// etiquetas mal cerradas, si no se comprobaron.
#[derive(Debug, Clone, serde::Serialize)]
pub struct PageIssues {
    pub file: String,
    pub summary: String,
    pub note: Option<String>,
    pub issues: Vec<SiteIssue>,
}

/// Resultado de revisar las páginas y plantillas del sitio (sin el contraste, que necesita el
/// lienzo).
#[derive(Debug, Default, Clone, serde::Serialize)]
pub struct SiteReview {
    /// Solo las páginas con avisos.
    pub pages: Vec<PageIssues>,
    pub clean: usize,
    /// Las que no se pudieron leer, pesan demasiado o anidan demasiado.
    pub unread: Vec<String>,
    pub counts: ReviewCounts,
    pub summary: String,
    /// Avisos contados que no se listan.
    pub omitted: usize,
}

/// Máximo de avisos que se listan entre todas las páginas: con más, el menú tarda en pintarlos.
const MAX_SITE_ISSUES: usize = 1000;

/// Revisa las páginas y plantillas de la carpeta `root` (no los elementos de biblioteca, que
/// son trozos de página). Las de `open` (ruta del sitio y texto) se leen de ahí, con sus
/// cambios sin guardar. No escribe nada.
pub fn review_site(root: &Path, open: &[(String, String)]) -> SiteReview {
    let mut entries = Vec::new();
    walk_all(root, "", &mut entries);
    let mut report = SiteReview::default();
    let mut listed = 0;
    for (rel, is_dir) in entries {
        if is_dir || relink::kind_of(&rel) != Some(relink::Kind::Html) || crate::is_library_item(Path::new(&rel)) {
            continue;
        }
        let text = match open.iter().find(|(r, _)| site::rel_key(r) == site::rel_key(&rel)) {
            Some((_, text)) => Some(text.clone()),
            None => std::fs::metadata(root.join(&rel))
                .ok()
                .filter(|m| m.len() <= MAX_CHECKED_FILE)
                .and_then(|_| read_text(&root.join(&rel))),
        };
        let Some((text, doc)) = text
            .map(|t| {
                let doc = Document::parse_in(&t, Dialect::of_path(&rel));
                (t, doc)
            })
            .filter(|(_, doc)| !doc.too_deep())
        else {
            report.unread.push(rel);
            continue;
        };
        let review = doc.review(None);
        if review.issues.is_empty() {
            report.clean += 1;
            continue;
        }
        let counts = ReviewCounts::of(&review.issues);
        report.counts.errors += counts.errors;
        report.counts.warnings += counts.warnings;
        report.counts.infos += counts.infos;
        let take = review.issues.len().min(MAX_SITE_ISSUES - listed);
        listed += take;
        report.omitted += review.issues.len() - take;
        let issues = review
            .issues
            .into_iter()
            .take(take)
            .map(|i| {
                let (line, col) = match (i.pos, i.line) {
                    (Some(pos), _) => {
                        let before = &text[..pos];
                        let start = before.rfind('\n').map_or(0, |p| p + 1);
                        (before.matches('\n').count(), before[start..].encode_utf16().count())
                    }
                    (None, line) => (line.map_or(0, |l| l.saturating_sub(1)), 0),
                };
                SiteIssue { severity: i.severity, category: i.category, rule: i.rule, message: i.message, line, col }
            })
            .collect();
        report.pages.push(PageIssues { file: rel, summary: counts.describe(), note: review.tags.note(), issues });
    }
    report.summary = report.counts.describe();
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::fs;

    /// Papelera de mentira: mueve a una carpeta temporal (o falla) y recuerda qué recibió.
    struct FakeTrash {
        dir: PathBuf,
        fail: bool,
        got: RefCell<Vec<PathBuf>>,
    }

    impl FakeTrash {
        fn new(root: &Path, fail: bool) -> Self {
            let dir = root.parent().unwrap().join("papelera");
            fs::create_dir_all(&dir).unwrap();
            FakeTrash { dir, fail, got: RefCell::new(Vec::new()) }
        }
    }

    impl Trash for FakeTrash {
        fn send(&self, abs: &Path) -> Result<(), String> {
            if self.fail {
                return Err("la Papelera no está disponible".into());
            }
            self.got.borrow_mut().push(abs.to_path_buf());
            let name = format!("{}-{}", self.got.borrow().len(), abs.file_name().unwrap().to_string_lossy());
            fs::rename(abs, self.dir.join(name)).map_err(|e| e.to_string())
        }
    }

    fn site(name: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!("temiktli-fileops-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("site");
        for d in ["css", "img", "blog", ".git"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        fs::write(root.join("css/main.css"), "p{}").unwrap();
        fs::write(root.join("img/a.png"), "").unwrap();
        root
    }

    fn entries(list: &[(&str, bool)]) -> Vec<(String, bool)> {
        list.iter().map(|(r, d)| (r.to_string(), *d)).collect()
    }

    #[test]
    fn check_links_finds_broken_links_with_their_position_and_orphan_pages() {
        let all = entries(&[
            ("about.html", false),
            ("blog", true),
            ("css", true),
            ("css/main.css", false),
            ("img", true),
            ("img/a.png", false),
            ("index.html", false),
            ("orphan.html", false),
            ("roto.html", false),
            ("solo.html", false),
            ("Templates", true),
            ("Templates/base.dwt", false),
            ("Library/pie.lbi", false),
        ]);
        let index = "<a href=\"about.html\">a</a> <a href=\"https://x.example/\">x</a> <a href=\"#top\">t</a>\n\
                     <img src=\"img/missing.png\"> <img src=\"Img/A.PNG\"> <a href=\"../fuera.html\">f</a>\n\
                     <a href=\"blog/\">b</a> <a href=\"/.well-known/x\">w</a> <link href=\"css/main.css\" rel=\"stylesheet\">";
        let css = "body { color: red }\n/* ñandú */ .x { background: url(../img/gone.png) }";
        let read = |rel: &str| -> Option<String> {
            match rel {
                "index.html" => Some(index.to_string()),
                "about.html" => Some("<a href=\"index.html\">inicio</a>".into()),
                "css/main.css" => Some(css.to_string()),
                "orphan.html" => Some("<p>nadie me enlaza</p>".into()),
                "solo.html" => Some("<a href=\"solo.html\">yo</a>".into()),
                // Sus enlaces sí se comprueban (desde su carpeta).
                "Library/pie.lbi" => Some("<a href=\"../about.html\">a</a><img src=\"../img/nada.png\">".into()),
                "Templates/base.dwt" => Some("<link href=\"../css/main.css\"><img src=\"../img/no.png\">".into()),
                _ => None,
            }
        };
        let exists = |rel: &str| rel == ".well-known/x";
        let r = check_links(&all, &read, &exists);
        assert_eq!(
            r.broken,
            [
                BrokenLink { file: "css/main.css".into(), value: "../img/gone.png".into(), line: 1, col: 33, len: 15 },
                BrokenLink { file: "index.html".into(), value: "img/missing.png".into(), line: 1, col: 10, len: 15 },
                BrokenLink { file: "Templates/base.dwt".into(), value: "../img/no.png".into(), line: 0, col: 39, len: 13 },
                BrokenLink { file: "Library/pie.lbi".into(), value: "../img/nada.png".into(), line: 0, col: 39, len: 15 },
            ]
        );
        // `about.html` tiene quien la enlace; la que se enlaza a sí misma y la ilegible no.
        assert_eq!(r.orphans, ["orphan.html", "roto.html", "solo.html"]);
        assert_eq!((r.checked, r.not_checked), (7, 1));
    }

    #[test]
    fn server_pages_are_never_orphans_but_their_links_are_checked() {
        let all = entries(&[
            ("Default.aspx", false),
            ("Suelta.aspx", false),
            ("img", true),
            ("img/a.png", false),
            ("index.html", false),
            ("otra.html", false),
            ("Site.master", false),
        ]);
        let read = |rel: &str| -> Option<String> {
            match rel {
                "index.html" => Some(r#"<a href="Default.aspx">d</a>"#.into()),
                "Default.aspx" => Some(r#"<img src="~/img/no.png"><img src="~/img/a.png"><a href="<%= U %>">u</a>"#.into()),
                "Suelta.aspx" => Some("<p>sin enlaces</p>".into()),
                "Site.master" => Some("<p><%= 1 %></p>".into()),
                "otra.html" => Some("<p>nadie</p>".into()),
                _ => None,
            }
        };
        let r = check_links(&all, &read, &|_| false);
        assert_eq!(r.orphans, ["otra.html"]);
        assert_eq!(r.broken.len(), 1, "{:?}", r.broken);
        assert_eq!((r.broken[0].file.as_str(), r.broken[0].value.as_str()), ("Default.aspx", "~/img/no.png"));
        assert_eq!((r.broken[0].line, r.broken[0].col, r.broken[0].len), (0, 10, 12));
        assert_eq!(r.checked, 5);
    }

    #[test]
    fn renaming_a_file_updates_the_tilde_links_of_server_pages() {
        let root = site("relinktilde");
        fs::create_dir_all(root.join("blog")).unwrap();
        let page = "\u{feff}<% var s = \"x>\"; %><img src=\"~/img/a.png?v=1\"><img src=\"<%= P %>/img/a.png\">";
        fs::write(root.join("blog/p.aspx"), page).unwrap();
        let t = FakeTrash::new(&root, false);
        let plan = plan_rename(&root, "img/a.png", "b.png").unwrap();
        let im = impact(&root, "img/a.png", false, false);
        assert_eq!(im.referrers, [Referrer { rel: "blog/p.aspx".into(), links: 1 }]);
        apply_rename(&plan, false, &t).unwrap();
        let report = relink_site(&root, &plan, &[], &mut |_| Ok(None));
        assert_eq!(report.updated, ["blog/p.aspx"]);
        assert_eq!(
            fs::read_to_string(root.join("blog/p.aspx")).unwrap(),
            "\u{feff}<% var s = \"x>\"; %><img src=\"~/img/b.png?v=1\"><img src=\"<%= P %>/img/a.png\">"
        );
    }

    #[test]
    fn site_assets_lists_files_by_kind_and_the_colors_and_urls_in_use() {
        let root = site("assets");
        fs::create_dir_all(root.join("media")).unwrap();
        fs::write(root.join("media/intro.mp4"), "").unwrap();
        fs::write(root.join("app.js"), "").unwrap();
        fs::write(root.join("css/main.css"), "a { color: #FF0000 } /* https://en-un-comentario.example */").unwrap();
        fs::write(root.join("index.html"), "<p style=\"color: #00ff00\">ver https://ejemplo.example/doc</p>").unwrap();
        fs::write(root.join(".git/x.png"), "").unwrap();
        // El documento abierto añade un color que aún no está guardado.
        let open = [("index.html".to_string(), "<p style=\"color: #00ff00; background: #0000ff\">https://ejemplo.example/doc</p>".to_string())];
        let a = site_assets(&root, &open);
        assert_eq!(a.images, ["img/a.png"]);
        assert_eq!(a.media, ["media/intro.mp4"]);
        assert_eq!(a.scripts, ["app.js"]);
        assert_eq!(a.styles, ["css/main.css"]);
        assert!(a.fonts.is_empty());
        assert_eq!(a.colors, ["#ff0000", "#00ff00", "#0000ff"]);
        assert_eq!(a.urls, ["https://en-un-comentario.example", "https://ejemplo.example/doc"]);
    }

    #[test]
    fn template_pages_finds_the_pages_made_from_a_template() {
        let root = site("tplpages");
        fs::create_dir_all(root.join("Templates")).unwrap();
        let mark = |t: &str| format!("<html><!-- InstanceBegin template=\"{t}\" codeOutsideHTMLIsLocked=\"false\" --><body></body><!-- InstanceEnd --></html>");
        fs::write(root.join("Templates/base.dwt"), "<html><body></body></html>").unwrap();
        fs::write(root.join("index.html"), mark("/Templates/base.dwt")).unwrap();
        fs::write(root.join("blog/p.html"), mark("/templates/BASE.dwt")).unwrap();
        fs::write(root.join("otra.html"), mark("/Templates/otra.dwt")).unwrap();
        fs::write(root.join("suelta.html"), "<p>x</p>").unwrap();
        let pages = template_pages(&root, "Templates/base.dwt", &[]);
        let names: Vec<&str> = pages.iter().map(|(r, _)| r.as_str()).collect();
        assert_eq!(names, ["blog/p.html", "index.html"]);
        // Lo abierto cuenta con sus cambios: aquí index.html ya no viene de la plantilla.
        let open = [("index.html".to_string(), "<p>suelta</p>".to_string())];
        let pages = template_pages(&root, "Templates/base.dwt", &open);
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].0, "blog/p.html");
    }

    #[test]
    fn library_pages_finds_pages_and_templates() {
        let root = site("libpages");
        for dir in ["Templates", "Library"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        let with = |path: &str| format!("<body><!-- #BeginLibraryItem \"{path}\" --><p>x</p><!-- #EndLibraryItem --></body>");
        for (rel, path) in [
            ("index.html", "/Library/pie.lbi"),
            ("blog/p.html", "/library/PIE.lbi"),
            ("Templates/base.dwt", "/Library/pie.lbi"),
            ("otra.html", "/Library/otro.lbi"),
            ("x.aspx", "/Library/pie.lbi"),
            ("Library/pie.lbi", "/Library/pie.lbi"),
        ] {
            fs::write(root.join(rel), with(path)).unwrap();
        }
        let names = |open: &[(String, String)]| -> Vec<String> { library_pages(&root, "Library/pie.lbi", open).into_iter().map(|(r, _)| r).collect() };
        let mut found = names(&[]);
        found.sort();
        assert_eq!(found, ["Templates/base.dwt", "blog/p.html", "index.html"]);
        // Lo abierto cuenta con sus cambios.
        let mut found = names(&[("index.html".into(), "<p>x</p>".into()), ("otra.html".into(), with("/Library/pie.lbi"))]);
        found.sort();
        assert_eq!(found, ["Templates/base.dwt", "blog/p.html", "otra.html"]);
        // Y el panel Recursos los ofrece.
        assert_eq!(site_assets(&root, &[]).library, ["Library/pie.lbi"]);
    }

    #[test]
    fn template_pages_leaves_out_server_pages() {
        let root = site("tplserver");
        fs::create_dir_all(root.join("Templates")).unwrap();
        let mark = "<html><!-- InstanceBegin template=\"/Templates/base.dwt\" codeOutsideHTMLIsLocked=\"false\" --><body></body><!-- InstanceEnd --></html>";
        fs::write(root.join("Templates/base.dwt"), "<html><body></body></html>").unwrap();
        fs::write(root.join("x.aspx"), mark).unwrap();
        fs::write(root.join("m.master"), mark).unwrap();
        fs::write(root.join("index.html"), mark).unwrap();
        let names: Vec<String> = template_pages(&root, "Templates/base.dwt", &[]).into_iter().map(|(r, _)| r).collect();
        assert_eq!(names, ["index.html"]);
    }

    #[test]
    fn check_site_links_uses_unsaved_text_of_open_files() {
        let root = site("checklinks");
        fs::write(root.join("index.html"), "<img src=\"img/no-existe.png\"><a href=\"css/main.css\">x</a>").unwrap();
        let on_disk = check_site_links(&root, &[]);
        assert_eq!(on_disk.broken.len(), 1);
        assert_eq!(on_disk.broken[0].value, "img/no-existe.png");
        // El documento abierto ya lo arregló, aunque no se haya guardado. Lo oculto no se revisa.
        let open = [("index.html".to_string(), "<img src=\"img/a.png\">".to_string())];
        let fixed = check_site_links(&root, &open);
        assert!(fixed.broken.is_empty());
        assert_eq!(fixed.checked, 2); // index.html y css/main.css
    }

    #[test]
    fn review_site_groups_the_issues_of_every_page_and_template() {
        let root = site("reviewsite");
        for dir in ["Templates", "Library"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        let page = |body: &str| {
            format!("<!DOCTYPE html>\r\n<html lang=\"es\">\r\n<head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>P</title></head>\r\n<body><main><h1>P</h1>\r\n{body}\r\n</main></body>\r\n</html>\r\n")
        };
        fs::write(root.join("index.html"), page("<p>ñ<img src=\"img/a.png\"></p>")).unwrap();
        fs::write(root.join("bien.html"), page("<p>bien</p>")).unwrap();
        fs::write(root.join("Templates/base.dwt"), page("<img src=\"../img/a.png\">")).unwrap();
        // Un elemento de biblioteca no es una página.
        fs::write(root.join("Library/pie.lbi"), "<img src=\"../img/a.png\">").unwrap();
        // Windows-1252: el aviso cita el identificador, que tiene que leerse bien.
        let mut latin = page("<p id=\"a?o\">x</p><p id=\"a?o\">y</p>").replace("utf-8", "windows-1252").into_bytes();
        for b in &mut latin {
            if *b == b'?' {
                *b = 0xf1;
            }
        }
        fs::write(root.join("latin.html"), latin).unwrap();
        fs::write(root.join("enorme.html"), "x".repeat(MAX_CHECKED_FILE as usize + 1)).unwrap();
        fs::write(root.join("hondo.html"), "<div>".repeat(temiktli_core::MAX_PAGE_DEPTH + 10)).unwrap();

        let r = review_site(&root, &[]);
        let files: Vec<&str> = r.pages.iter().map(|p| p.file.as_str()).collect();
        assert_eq!(files, ["Templates/base.dwt", "index.html", "latin.html"], "{:?}", r.pages);
        assert_eq!(r.clean, 1);
        assert_eq!(r.unread, ["enorme.html", "hondo.html"]);
        assert_eq!((r.counts.total(), r.omitted), (3, 0), "{:?}", r.pages);
        let img = &r.pages[1].issues[0];
        assert_eq!((img.rule.as_str(), img.line, img.col), ("img-alt", 4, 4));
        assert!(r.pages[2].issues[0].message.contains("año"), "{}", r.pages[2].issues[0].message);
        assert_eq!(r.pages[2].issues[0].line, 4);

        // Lo abierto cuenta con sus cambios sin guardar, y nada se escribe.
        let before = fs::read(root.join("index.html")).unwrap();
        let open = [("index.html".to_string(), page("<p>arreglado</p>"))];
        let r = review_site(&root, &open);
        assert_eq!((r.pages.len(), r.clean), (2, 2));
        assert_eq!(fs::read(root.join("index.html")).unwrap(), before);
    }

    #[test]
    fn review_site_lists_at_most_a_bounded_number_of_issues_but_counts_them_all() {
        let root = site("reviewmany");
        let imgs = "<img src=\"img/a.png\">".repeat(400);
        for i in 0..4 {
            fs::write(root.join(format!("p{i}.html")), format!("<!DOCTYPE html><html lang=\"es\"><body>{imgs}")).unwrap();
        }
        let r = review_site(&root, &[]);
        let listed: usize = r.pages.iter().map(|p| p.issues.len()).sum();
        assert_eq!(listed, MAX_SITE_ISSUES);
        assert_eq!(r.omitted, r.counts.total() - listed);
        assert_eq!(r.pages.len(), 4, "cada página con avisos se nombra");
    }

    #[test]
    fn impact_lists_files_that_link_to_a_file() {
        let root = site("file");
        fs::write(root.join("index.html"), r#"<link href="css/main.css">"#).unwrap();
        fs::write(root.join("blog/p.html"), r#"<link href="../css/main.css"><a href="x.html">"#).unwrap();
        fs::write(root.join("otra.html"), "<p>nada</p>").unwrap();
        let im = impact(&root, "css/main.css", false, false);
        assert_eq!(
            im.referrers,
            [
                Referrer { rel: "blog/p.html".into(), links: 1 },
                Referrer { rel: "index.html".into(), links: 1 },
            ]
        );
        assert_eq!((im.not_checked, im.files, im.dirs), (0, 0, 0));
    }

    #[test]
    fn impact_of_a_folder_counts_inner_links_and_contents() {
        let root = site("dir");
        fs::create_dir_all(root.join("img/sub")).unwrap();
        fs::write(root.join("img/sub/b.png"), "").unwrap();
        fs::write(
            root.join("index.html"),
            r#"<img src="img/a.png"><img src="img/sub/b.png"><img src="img2/c.png">"#,
        )
        .unwrap();
        let im = impact(&root, "img", true, true);
        assert_eq!(im.referrers, [Referrer { rel: "index.html".into(), links: 2 }]);
        assert_eq!((im.files, im.dirs), (2, 1));
    }

    #[test]
    fn delete_ignores_links_from_inside_the_target() {
        let root = site("inside");
        fs::write(root.join("img/leeme.html"), r#"<img src="a.png"><img src="/img/a.png">"#).unwrap();
        assert!(impact(&root, "img", true, true).referrers.is_empty());
        let im = impact(&root, "img", true, false);
        // `a.png` (relativo) y `/img/a.png` (absoluto) apuntan los dos a `img/a.png`.
        assert_eq!(im.referrers, [Referrer { rel: "img/leeme.html".into(), links: 2 }]);
    }

    /// Páginas cuya `<base>` dice dónde está publicado el sitio, no una carpeta suya.
    #[test]
    fn links_are_followed_under_the_base_where_the_site_is_published() {
        for (base, broken) in [("/misitio/", 1), ("https://www.misitio.example/", 0)] {
            let root = site("base-publicada");
            fs::create_dir_all(root.join("img")).unwrap();
            fs::write(root.join("img/logo.png"), "x").unwrap();
            let page = format!("<base href=\"{base}\"><img src=\"img/logo.png\"><img src=\"img/falta.png\">");
            fs::write(root.join("blog/p.html"), &page).unwrap();
            assert_eq!(impact(&root, "img/logo.png", false, true).referrers, [Referrer { rel: "blog/p.html".into(), links: 1 }], "{base}");
            let found: Vec<String> = check_site_links(&root, &[]).broken.into_iter().filter(|b| b.file == "blog/p.html").map(|b| b.value).collect();
            assert_eq!(found, vec!["img/falta.png"; broken], "{base}");
            let t = FakeTrash::new(&root, false);
            let plan = plan_rename(&root, "img/logo.png", "marca.png").unwrap();
            apply_rename(&plan, false, &t).unwrap();
            relink_site(&root, &plan, &[], &mut |_| Ok(None));
            assert_eq!(fs::read_to_string(root.join("blog/p.html")).unwrap(), page.replace("logo", "marca"), "{base}");
        }
    }

    #[test]
    fn impact_reports_unreadable_files() {
        let root = site("utf8");
        fs::write(root.join("mal.html"), [0xff, 0xfe, 0x41]).unwrap();
        fs::write(root.join("bien.html"), r#"<link href="css/main.css">"#).unwrap();
        let im = impact(&root, "css/main.css", false, false);
        assert_eq!(im.not_checked, 1);
        assert_eq!(im.referrers.len(), 1);
    }

    #[test]
    fn impact_skips_hidden_folders_and_reads_a_bom() {
        let root = site("hidden");
        fs::write(root.join(".git/x.html"), r#"<link href="css/main.css">"#).unwrap();
        fs::write(root.join("bom.html"), "\u{feff}<link href=\"css/main.css\">").unwrap();
        let im = impact(&root, "css/main.css", false, false);
        assert_eq!(im.referrers, [Referrer { rel: "bom.html".into(), links: 1 }]);
    }

    #[test]
    fn impact_goes_deeper_than_the_panel_listing() {
        let root = site("deep");
        let deep = root.join("a/b/c/d/e/f");
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("p.html"), r#"<link href="../../../../../../css/main.css">"#).unwrap();
        let im = impact(&root, "css/main.css", false, false);
        assert_eq!(im.referrers, [Referrer { rel: "a/b/c/d/e/f/p.html".into(), links: 1 }]);
    }

    #[test]
    fn plan_rename_flags() {
        let root = site("plan");
        fs::write(root.join("css/a.css"), "").unwrap();
        let plan = plan_rename(&root, "css/main.css", "tema.css").unwrap();
        assert_eq!(plan.to_rel, "css/tema.css");
        assert!(!plan.ext_changed && !plan.exists && !plan.unchanged && !plan.is_dir);
        assert!(plan_rename(&root, "css/main.css", "tema.txt").unwrap().ext_changed);
        assert!(plan_rename(&root, "css/main.css", "tema").unwrap().ext_changed);
        assert!(plan_rename(&root, "css/main.css", "main.css").unwrap().unchanged);
        let case = plan_rename(&root, "css/main.css", "Main.css").unwrap();
        // Solo cambian las mayúsculas: es el mismo elemento, no «ya existe».
        assert!(!case.exists && !case.unchanged);
        let taken = plan_rename(&root, "css/main.css", "a.css").unwrap();
        assert!(taken.exists && !taken.exists_is_dir);
        // Una carpeta no tiene «extensión» que avisar, aunque el nombre lleve un punto.
        let dir = plan_rename(&root, "img", "fotos.v2").unwrap();
        assert!(dir.is_dir && !dir.ext_changed);
        fs::create_dir_all(root.join("css/sub")).unwrap();
        assert!(plan_rename(&root, "css/main.css", "sub").unwrap().exists_is_dir);
    }

    #[test]
    fn plan_rename_rejects_bad_names_and_paths() {
        let root = site("planbad");
        for bad in ["", "a/b.css", "a\\b.css", "a<b.css", "con.css", "..", ".", "x.", "x "] {
            assert!(plan_rename(&root, "css/main.css", bad).is_err(), "{bad:?}");
        }
        for bad_rel in ["", "nada.css", "../fuera.css", "css/../../x", "/css/main.css", "css//main.css", "C:/x"] {
            assert!(plan_rename(&root, bad_rel, "otro.css").is_err(), "{bad_rel:?}");
        }
    }

    #[test]
    fn apply_rename_moves_a_file_and_a_folder() {
        let root = site("apply");
        let t = FakeTrash::new(&root, false);
        apply_rename(&plan_rename(&root, "css/main.css", "tema.css").unwrap(), false, &t).unwrap();
        assert!(root.join("css/tema.css").is_file() && !root.join("css/main.css").exists());
        apply_rename(&plan_rename(&root, "img", "fotos").unwrap(), false, &t).unwrap();
        assert!(root.join("fotos/a.png").is_file() && !root.join("img").exists());
        assert!(t.got.borrow().is_empty());
    }

    #[test]
    fn apply_rename_case_only_works() {
        let root = site("case");
        let t = FakeTrash::new(&root, false);
        let plan = plan_rename(&root, "css/main.css", "MAIN.css").unwrap();
        apply_rename(&plan, false, &t).unwrap();
        let names: Vec<_> = fs::read_dir(root.join("css")).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, ["MAIN.css"]);
        assert!(t.got.borrow().is_empty(), "no hay nada que reemplazar");
    }

    #[test]
    fn apply_rename_replace_sends_existing_to_trash() {
        let root = site("replace");
        fs::write(root.join("css/otro.css"), "viejo").unwrap();
        let plan = plan_rename(&root, "css/main.css", "otro.css").unwrap();
        // Sin permiso para reemplazar: error y nada cambia.
        let t = FakeTrash::new(&root, false);
        assert!(apply_rename(&plan, false, &t).is_err());
        assert_eq!(fs::read_to_string(root.join("css/otro.css")).unwrap(), "viejo");
        assert!(root.join("css/main.css").exists());
        // Con la Papelera rota: error y el origen sigue donde estaba.
        let broken = FakeTrash::new(&root, true);
        assert!(apply_rename(&plan, true, &broken).is_err());
        assert!(root.join("css/main.css").exists());
        assert_eq!(fs::read_to_string(root.join("css/otro.css")).unwrap(), "viejo");
        // Con permiso: el existente va a la Papelera y el renombrado ocupa su sitio.
        apply_rename(&plan, true, &t).unwrap();
        assert_eq!(fs::read_to_string(root.join("css/otro.css")).unwrap(), "p{}");
        assert!(!root.join("css/main.css").exists());
        assert_eq!(t.got.borrow().len(), 1);
    }

    #[test]
    fn apply_rename_replace_works_across_types() {
        let root = site("types");
        let t = FakeTrash::new(&root, false);
        // Un archivo sobre una carpeta (las dos en `css`).
        fs::create_dir_all(root.join("css/carpeta")).unwrap();
        let plan = plan_rename(&root, "css/main.css", "carpeta").unwrap();
        assert!(plan.exists && plan.exists_is_dir);
        apply_rename(&plan, true, &t).unwrap();
        assert!(root.join("css/carpeta").is_file() && !root.join("css/main.css").exists());
        // Una carpeta sobre un archivo (las dos en la raíz).
        fs::write(root.join("pagina.html"), "").unwrap();
        let plan = plan_rename(&root, "img", "pagina.html").unwrap();
        assert!(plan.exists && !plan.exists_is_dir);
        apply_rename(&plan, true, &t).unwrap();
        assert!(root.join("pagina.html").is_dir() && root.join("pagina.html/a.png").is_file());
    }

    #[test]
    fn relink_site_updates_other_files_on_disk() {
        let root = site("relink");
        fs::write(root.join("index.html"), "<p>\r\n</p><link href=\"css/main.css\">\r\n").unwrap();
        fs::write(root.join("blog/p.html"), "<link href='../css/main.css?v=1'>").unwrap();
        fs::write(root.join("abierto.html"), "<link href=\"css/main.css\">").unwrap();
        fs::write(root.join("bom.html"), "\u{feff}<link href=\"css/main.css\">").unwrap();
        fs::write(root.join("estilo.css"), "@import 'css/main.css';").unwrap();
        let t = FakeTrash::new(&root, false);
        let plan = plan_rename(&root, "css/main.css", "tema.css").unwrap();
        apply_rename(&plan, false, &t).unwrap();
        let report = relink_site(&root, &plan, &["Abierto.html".to_string()], &mut |_| Ok(None));
        assert_eq!(report.updated, ["blog/p.html", "bom.html", "estilo.css", "index.html"]);
        assert!(report.failed.is_empty());
        let read = |p: &str| fs::read_to_string(root.join(p)).unwrap();
        assert_eq!(read("index.html"), "<p>\r\n</p><link href=\"css/tema.css\">\r\n");
        assert_eq!(read("blog/p.html"), "<link href='../css/tema.css?v=1'>");
        assert_eq!(read("bom.html"), "\u{feff}<link href=\"css/tema.css\">");
        assert_eq!(read("estilo.css"), "@import 'css/tema.css';");
        assert_eq!(read("abierto.html"), "<link href=\"css/main.css\">", "lo abierto lo trata la aplicación");
    }

    #[test]
    fn relink_site_folder_rename_fixes_inner_absolute_links() {
        let root = site("relinkdir");
        fs::write(root.join("img/p.html"), "<img src=\"/img/a.png\"><img src=\"a.png\">").unwrap();
        fs::write(root.join("index.html"), "<img src=\"img/a.png\">").unwrap();
        let t = FakeTrash::new(&root, false);
        let plan = plan_rename(&root, "img", "fotos").unwrap();
        apply_rename(&plan, false, &t).unwrap();
        let report = relink_site(&root, &plan, &[], &mut |_| Ok(None));
        assert_eq!(report.updated, ["fotos/p.html", "index.html"]);
        let read = |p: &str| fs::read_to_string(root.join(p)).unwrap();
        assert_eq!(read("fotos/p.html"), "<img src=\"/fotos/a.png\"><img src=\"a.png\">");
        assert_eq!(read("index.html"), "<img src=\"fotos/a.png\">");
    }

    #[test]
    fn relink_site_reports_failures_and_continues() {
        let root = site("relinkfail");
        fs::write(root.join("index.html"), "<link href=\"css/main.css\">").unwrap();
        fs::write(root.join("blog/p.html"), "<link href=\"../css/main.css\">").unwrap();
        let mut perms = fs::metadata(root.join("index.html")).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(root.join("index.html"), perms).unwrap();
        let t = FakeTrash::new(&root, false);
        let plan = plan_rename(&root, "css/main.css", "tema.css").unwrap();
        apply_rename(&plan, false, &t).unwrap();
        let report = relink_site(&root, &plan, &[], &mut |_| Ok(None));
        assert_eq!(report.updated, ["blog/p.html"]);
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].0, "index.html");
        let mut perms = fs::metadata(root.join("index.html")).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        fs::set_permissions(root.join("index.html"), perms).unwrap();
    }

    #[test]
    fn relink_site_keeps_each_original_before_rewriting_it() {
        let root = site("relinkkeep");
        let store = root.parent().unwrap().join("store");
        let index = "\u{feff}<img src=\"img/a.png\">";
        fs::write(root.join("index.html"), index).unwrap();
        fs::write(root.join("img/p.html"), "<img src=\"/img/a.png\">").unwrap();
        fs::write(root.join("otra.html"), "<p>nada</p>").unwrap();
        let t = FakeTrash::new(&root, false);
        let plan = plan_rename(&root, "img", "fotos").unwrap();
        apply_rename(&plan, false, &t).unwrap();
        let report = relink_site(&root, &plan, &[], &mut |p| crate::backups::keep_original(Some(&store), p));
        assert_eq!(report.updated, ["fotos/p.html", "index.html"]);
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        assert_eq!(report.kept.len(), 2);
        assert!(report.kept.iter().all(|k| matches!(k, crate::backups::Kept::Stored(_))), "{:?}", report.kept);
        let copy = |rel: &str| {
            let abs = fs::canonicalize(rel.split('/').fold(root.clone(), |p, s| p.join(s))).unwrap();
            crate::backups::mirror(&store, &abs).unwrap()
        };
        // La copia es el original byte a byte, con su BOM; la del archivo movido, bajo su ruta nueva.
        assert_eq!(fs::read_to_string(copy("index.html")).unwrap(), index);
        assert_eq!(fs::read_to_string(copy("fotos/p.html")).unwrap(), "<img src=\"/img/a.png\">");
        // Lo que no enlaza a lo renombrado no se reescribe ni recibe copia.
        assert!(!copy("otra.html").exists());
    }

    #[test]
    fn relink_site_writes_nothing_without_a_copy() {
        let root = site("relinknocopy");
        fs::write(root.join("index.html"), "<link href=\"css/main.css\">").unwrap();
        fs::write(root.join("blog/p.html"), "<link href=\"../css/main.css\">").unwrap();
        let t = FakeTrash::new(&root, false);
        let plan = plan_rename(&root, "css/main.css", "tema.css").unwrap();
        apply_rename(&plan, false, &t).unwrap();
        let report = relink_site(&root, &plan, &[], &mut |p| {
            if p.ends_with("index.html") { Err("sin copia".to_string()) } else { Ok(None) }
        });
        assert_eq!(report.updated, ["blog/p.html"]);
        assert_eq!(report.failed, [("index.html".to_string(), "sin copia".to_string())]);
        assert_eq!(fs::read_to_string(root.join("index.html")).unwrap(), "<link href=\"css/main.css\">");
    }

    #[test]
    fn relink_site_reports_copies_left_beside() {
        let root = site("relinkbeside");
        fs::write(root.join("index.html"), "<link href=\"css/main.css\">").unwrap();
        let t = FakeTrash::new(&root, false);
        let plan = plan_rename(&root, "css/main.css", "tema.css").unwrap();
        apply_rename(&plan, false, &t).unwrap();
        let report = relink_site(&root, &plan, &[], &mut |p| Ok(Some(crate::backups::Kept::Beside(p.with_extension("html.bak")))));
        assert_eq!(report.updated, ["index.html"]);
        assert_eq!(report.kept, [crate::backups::Kept::Beside(root.join("index.html.bak"))]);
    }

    #[test]
    fn relink_site_with_the_real_copy_falls_back_beside_and_never_copies_twice() {
        let root = site("relinkreal");
        let base = root.parent().unwrap().to_path_buf();
        let link = "<link href=\"css/main.css\">";
        fs::write(root.join("index.html"), link).unwrap();
        fs::write(root.join("blog/p.html"), "<link href=\"../css/main.css\">").unwrap();
        // Donde debería estar la carpeta de copias hay un archivo: la copia va al lado, como .bak.
        let store = base.join("store");
        fs::write(&store, "no soy una carpeta").unwrap();
        // `blog/p.html` ya tiene su copia de antes: no recibe otra.
        fs::write(root.join("blog/p.html.bak"), "la de antes").unwrap();
        let t = FakeTrash::new(&root, false);
        let plan = plan_rename(&root, "css/main.css", "tema.css").unwrap();
        apply_rename(&plan, false, &t).unwrap();
        let report = relink_site(&root, &plan, &[], &mut |p| crate::backups::keep_original(Some(&store), p));
        assert_eq!(report.updated, ["blog/p.html", "index.html"]);
        let bak = root.join("index.html.bak");
        assert_eq!(report.kept, [crate::backups::Kept::Beside(bak.clone())]);
        assert_eq!(fs::read_to_string(&bak).unwrap(), link);
        assert_eq!(fs::read_to_string(root.join("blog/p.html.bak")).unwrap(), "la de antes");
    }

    #[test]
    fn relinking_keeps_each_files_encoding() {
        let root = site("relinkenc");
        let page = b"<p>ni\xf1o \x80</p>\r\n<link href=\"css/main.css\">\n";
        fs::write(root.join("latin.html"), page).unwrap();
        let utf16 = |s: &str| format!("\u{feff}{s}").encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        fs::write(root.join("ancha.html"), utf16("<link href=\"css/main.css\">ñ")).unwrap();
        let im = impact(&root, "css/main.css", false, false);
        assert_eq!((im.not_checked, im.referrers.len()), (0, 2));
        let plan = plan_rename(&root, "css/main.css", "tema.css").unwrap();
        apply_rename(&plan, false, &FakeTrash::new(&root, false)).unwrap();
        let report = relink_site(&root, &plan, &[], &mut |_| Ok(None));
        assert_eq!(report.updated, ["ancha.html", "latin.html"]);
        assert_eq!(fs::read(root.join("latin.html")).unwrap(), b"<p>ni\xf1o \x80</p>\r\n<link href=\"css/tema.css\">\n");
        assert_eq!(fs::read(root.join("ancha.html")).unwrap(), utf16("<link href=\"css/tema.css\">ñ"));
    }

    #[test]
    fn a_new_name_that_does_not_fit_leaves_the_file_alone() {
        let root = site("relinkfit");
        let page = b"<p>ni\xf1o</p><link href=\"css/main.css\">";
        fs::write(root.join("latin.html"), page).unwrap();
        fs::write(root.join("utf8.html"), "<p>ñ</p><link href=\"css/main.css\">").unwrap();
        let plan = plan_rename(&root, "css/main.css", "日本.css").unwrap();
        apply_rename(&plan, false, &FakeTrash::new(&root, false)).unwrap();
        let mut copied = Vec::new();
        let report = relink_site(&root, &plan, &[], &mut |p| {
            copied.push(p.file_name().unwrap().to_owned());
            Ok(None)
        });
        assert_eq!(report.updated, ["utf8.html"], "los demás se actualizan");
        assert_eq!(report.failed.len(), 1);
        assert!(report.failed[0].0 == "latin.html" && report.failed[0].1.contains("windows-1252"), "{:?}", report.failed);
        assert_eq!(fs::read(root.join("latin.html")).unwrap(), page);
        assert_eq!(copied, ["utf8.html"], "sin copia de lo que no se toca");
    }

    #[test]
    fn links_assets_and_templates_read_other_encodings() {
        let root = site("readenc");
        let mark = "<html><!-- InstanceBegin template=\"/Templates/base.dwt\" --><body style=\"color:#123456\">";
        let page = [mark.as_bytes(), b"ni\xf1o<a href=\"a\xf1o.html\">x</a><!-- InstanceEnd --></body></html>"].concat();
        fs::write(root.join("latin.html"), page).unwrap();
        let links = check_site_links(&root, &[]);
        assert!(links.broken.iter().any(|b| b.file == "latin.html" && b.value == "año.html"), "{links:?}");
        assert!(site_assets(&root, &[]).colors.iter().any(|c| c.eq_ignore_ascii_case("#123456")));
        let pages = template_pages(&root, "Templates/base.dwt", &[]);
        assert!(matches!(&pages[..], [(rel, text)] if rel == "latin.html" && text.contains("niño")), "{pages:?}");
    }

    #[test]
    fn relink_site_keeps_the_copy_of_a_file_it_could_not_write() {
        let root = site("relinkro");
        let store = root.parent().unwrap().join("store");
        let link = "<link href=\"css/main.css\">";
        fs::write(root.join("index.html"), link).unwrap();
        let mut perms = fs::metadata(root.join("index.html")).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(root.join("index.html"), perms).unwrap();
        let t = FakeTrash::new(&root, false);
        let plan = plan_rename(&root, "css/main.css", "tema.css").unwrap();
        apply_rename(&plan, false, &t).unwrap();
        let report = relink_site(&root, &plan, &[], &mut |p| crate::backups::keep_original(Some(&store), p));
        let mut perms = fs::metadata(root.join("index.html")).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        fs::set_permissions(root.join("index.html"), perms).unwrap();
        assert!(report.updated.is_empty());
        assert_eq!(report.failed.len(), 1);
        // La copia se hizo antes de que fallase la escritura: es el original, y se informa.
        assert_eq!(report.kept.len(), 1);
        let copy = crate::backups::mirror(&store, &fs::canonicalize(root.join("index.html")).unwrap()).unwrap();
        assert_eq!(fs::read_to_string(copy).unwrap(), link);
        assert_eq!(fs::read_to_string(root.join("index.html")).unwrap(), link);
    }

    #[cfg(windows)]
    #[test]
    fn relink_site_handles_a_verbatim_root() {
        let root = fs::canonicalize(site("relinkverbatim")).unwrap();
        assert!(root.to_string_lossy().starts_with(r"\\?\"));
        fs::write(root.join("blog").join("p.html"), "<link href=\"../css/main.css\">").unwrap();
        let t = FakeTrash::new(&root, false);
        let plan = plan_rename(&root, "css/main.css", "tema.css").unwrap();
        apply_rename(&plan, false, &t).unwrap();
        let report = relink_site(&root, &plan, &[], &mut |_| Ok(None));
        assert_eq!(report.updated, ["blog/p.html"]);
        assert_eq!(fs::read_to_string(root.join("blog").join("p.html")).unwrap(), "<link href=\"../css/tema.css\">");
    }

    #[test]
    fn links_are_checked_from_the_base_tag() {
        let all: Vec<(String, bool)> = [("p.html", false), ("fuera.html", false), ("t", true), ("t/a.css", false)].map(|(r, d)| (r.to_string(), d)).to_vec();
        let read = |rel: &str| match rel {
            "p.html" => Some("<base href=\"/t/\"><link href=\"a.css\"><img src=\"no.png\"><a href=\"../fuera.html\">f</a>".to_string()),
            "fuera.html" => Some("<base href=\"https://x.example/\"><a href=\"no.html\">n</a>".to_string()),
            _ => Some(String::new()),
        };
        let broken = check_links(&all, &read, &|_| false).broken;
        assert_eq!(broken.iter().map(|b| (b.file.as_str(), b.value.as_str())).collect::<Vec<_>>(), [("p.html", "no.png")]);
    }

    #[test]
    fn delete_to_trash_calls_trash_and_never_removes() {
        let root = site("delete");
        let t = FakeTrash::new(&root, false);
        delete_to_trash(&root, "img", &t).unwrap();
        assert!(!root.join("img").exists());
        assert_eq!(t.got.borrow().len(), 1);
        // Si la Papelera falla, el archivo sigue ahí: nunca se borra por otra vía.
        let broken = FakeTrash::new(&root, true);
        assert!(delete_to_trash(&root, "css/main.css", &broken).is_err());
        assert!(root.join("css/main.css").is_file());
        // Fuera del sitio o inexistente: error, y la Papelera ni se toca.
        for bad in ["../x", "nada.css", "", "/css/main.css"] {
            assert!(delete_to_trash(&root, bad, &t).is_err(), "{bad:?}");
        }
        assert_eq!(t.got.borrow().len(), 1);
    }
}
