//! Comparar el sitio con el servidor y sincronizar, sin nada de ventanas.
//!
//! La regla de todo esto: ante la duda, no tocar. Lo que no se pudo listar o leer queda
//! bloqueado (nunca «no está»), y antes de cada escritura o borrado se vuelve a mirar que el
//! destino siga como en la comparación.

use crate::fileops::Trash;
use crate::sass::{fingerprint, preserve};
use crate::transport::{Entry, MAX_ENTRIES, MAX_LISTING, Remote, RemoteError};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use temiktli_core::t;

/// La carpeta de las plantillas del sitio.
const TEMPLATE_DIR: &str = "Templates";

/// Archivos de cada lado, como mucho.
const MAX_FILES: usize = 50_000;
const MAX_DEPTH: usize = 32;
/// Carpetas del servidor que se listan, como mucho.
const MAX_DIRS: usize = 10_000;

/// Lo que no se sincroniza en un sitio, además de `.git`, `node_modules` y los temporales.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Exclusions {
    pub templates: bool,
    pub library: bool,
}

impl Exclusions {
    fn excludes(&self, rel: &str, dir: bool) -> bool {
        let mut parts = rel.split('/').peekable();
        let mut first = true;
        while let Some(part) = parts.next() {
            let is_dir = dir || parts.peek().is_some();
            if part.eq_ignore_ascii_case(".git") || part.eq_ignore_ascii_case("node_modules") {
                return true;
            }
            // Los temporales de una escritura (`….temiktli-tmp`) o de una subida que se cortó
            // (`.nombre.temiktli-….tmp` y `.old`, de `transport::side_names`).
            let lower = part.to_ascii_lowercase();
            if lower.contains(".temiktli-tmp")
                || (lower.starts_with('.') && lower.contains(".temiktli-") && (lower.ends_with(".tmp") || lower.ends_with(".old")))
            {
                return true;
            }
            if first
                && is_dir
                && ((self.templates && part.eq_ignore_ascii_case(TEMPLATE_DIR))
                    || (self.library && part.eq_ignore_ascii_case(temiktli_core::library::LIBRARY_DIR)))
            {
                return true;
            }
            first = false;
        }
        false
    }
}

/// Lo último que quedó igual en los dos lados.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Baseline {
    pub hash: String,
    pub size: u64,
    pub mtime: Option<i64>,
}

pub(crate) type Synced = BTreeMap<String, Baseline>;

/// Lo que se ha visto de un archivo del servidor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Seen {
    pub size: u64,
    pub mtime: Option<i64>,
    /// La huella de lo que se espera que tenga, si se sabe.
    pub hash: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Status {
    Upload,
    Download,
    Equal,
    Conflict,
    OnlyLocal,
    OnlyRemote,
    Blocked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Action {
    Up,
    Down,
    DelLocal,
    DelRemote,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Row {
    pub path: String,
    pub status: Status,
    /// Lo que se puede elegir.
    pub actions: Vec<Action>,
    /// Lo que viene marcado. Nunca un conflicto ni un borrado.
    pub marked: Option<Action>,
    /// Clave de la explicación (`tool.remote.note_*`), o vacía.
    pub note: String,
    /// La huella del archivo local, si está.
    pub local: Option<String>,
    pub remote: Option<Seen>,
}

/// El resultado de comparar.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Comparison {
    pub rows: Vec<Row>,
    /// Carpetas o nombres que no se han podido mirar, ya redactados.
    pub warnings: Vec<String>,
    /// Lo que la comparación ha averiguado y hay que recordar (`None`: olvidarlo).
    pub learned: Vec<(String, Option<Baseline>)>,
}

/// El motivo de un error del servidor, para enseñarlo.
pub(crate) fn remote_reason(e: &RemoteError) -> String {
    match e {
        RemoteError::Auth => t!("tool.remote.err_auth"),
        RemoteError::HostKey { .. } => t!("tool.remote.err_hostkey"),
        RemoteError::NotFound => t!("tool.remote.err_not_found"),
        RemoteError::TooMuch => t!("tool.connections.error.too_much"),
        RemoteError::Other(why) => why.clone(),
    }
}

/// Por qué se paró una comparación.
#[derive(Debug)]
pub(crate) enum Stop {
    Cancelled,
    Remote(RemoteError),
    Local(String),
}

// ---------- Rutas ----------

/// ¿Vale `part` como nombre de archivo en cualquier sistema (sobre todo en Windows)?
fn safe_name(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or("").trim_end().to_uppercase();
    let device = crate::site::RESERVED_NAMES.contains(&stem.as_str())
        || matches!(stem.as_str(), "CONIN$" | "CONOUT$")
        || ["COM", "LPT"].iter().any(|p| stem.strip_prefix(p).is_some_and(|n| matches!(n, "¹" | "²" | "³")));
    !(part.is_empty()
        || part == "."
        || part == ".."
        || part.len() > 255
        || part.ends_with(['.', ' '])
        || part.chars().any(|c| c.is_control() || "<>:\"|?*/\\".contains(c))
        || device)
}

fn safe_rel(rel: &str) -> bool {
    rel.split('/').all(safe_name)
}

/// Dónde cae `rel` dentro de `root`, mirando cada paso que ya existe: nada de enlaces ni uniones,
/// ni otro nombre que el pedido (otra grafía o un nombre corto de Windows). El motivo, si no.
pub(crate) fn confined(root: &Path, rel: &str) -> Result<PathBuf, String> {
    if !safe_rel(rel) {
        return Err(t!("tool.remote.note_name"));
    }
    let root = root.canonicalize().map_err(|e| t!("tool.remote.err_disk", error = e))?;
    let mut at = root.clone();
    let parts: Vec<&str> = rel.split('/').collect();
    let mut missing = false;
    for (i, part) in parts.iter().enumerate() {
        at.push(part);
        if missing {
            continue;
        }
        let meta = match at.symlink_metadata() {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                missing = true;
                continue;
            }
            Err(e) => return Err(t!("tool.remote.err_disk", error = e)),
        };
        if meta.file_type().is_symlink() {
            return Err(t!("tool.remote.note_link"));
        }
        let real = at.canonicalize().map_err(|e| t!("tool.remote.err_disk", error = e))?;
        if !real.starts_with(&root) {
            return Err(t!("tool.remote.note_link"));
        }
        if real.file_name().and_then(|n| n.to_str()) != Some(*part) {
            return Err(t!("tool.remote.note_case"));
        }
        if meta.is_dir() == (i + 1 == parts.len()) {
            return Err(t!("tool.remote.note_kind"));
        }
    }
    Ok(at)
}

/// El contenido de `rel`, o `None` si no está.
fn read_local(root: &Path, rel: &str) -> Result<Option<Vec<u8>>, String> {
    match std::fs::read(confined(root, rel)?) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(t!("tool.remote.err_disk", error = e)),
    }
}

// ---------- Listar ----------

/// Lo que hay a un lado, y lo que no se ha podido mirar (una ruta y todo lo que cuelgue de ella).
#[derive(Default)]
struct Listing {
    files: BTreeMap<String, Entry>,
    blocked: BTreeMap<String, &'static str>,
    /// Los anteriores que apartó una subida, y el archivo que eran.
    aside: Vec<(String, String)>,
}

/// De qué archivo es `.nombre.temiktli-….old` (`transport::side_names`).
fn set_aside(rel: &str) -> Option<String> {
    let (dir, name) = split(rel);
    let name = name.strip_prefix('.')?.strip_suffix(".old")?.rsplit_once(".temiktli-")?.0;
    Some(if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") })
}

fn walk_local(root: &Path, excl: Exclusions, cancel: &AtomicBool) -> Result<Listing, Stop> {
    let root = root.canonicalize().map_err(|e| Stop::Local(e.to_string()))?;
    let mut out = Listing::default();
    let mut pending = vec![(root.clone(), String::new(), 0)];
    while let Some((dir, prefix, depth)) = pending.pop() {
        if cancel.load(Ordering::Relaxed) {
            return Err(Stop::Cancelled);
        }
        let entries = match std::fs::read_dir(&dir).and_then(Iterator::collect::<std::io::Result<Vec<_>>>) {
            Ok(entries) => entries,
            Err(e) if prefix.is_empty() => return Err(Stop::Local(e.to_string())),
            Err(_) => {
                out.blocked.insert(prefix.trim_end_matches('/').to_string(), "unreadable");
                continue;
            }
        };
        for entry in entries {
            let Ok(name) = entry.file_name().into_string() else {
                out.blocked.insert(format!("{prefix}{}", entry.file_name().to_string_lossy()), "name");
                continue;
            };
            let rel = format!("{prefix}{name}");
            let Ok(meta) = entry.path().symlink_metadata() else {
                out.blocked.insert(rel, "unreadable");
                continue;
            };
            let link = meta.file_type().is_symlink();
            if excl.excludes(&rel, meta.is_dir() || (link && entry.path().is_dir())) {
                continue;
            }
            if link {
                out.blocked.insert(rel, "link");
            } else if !safe_name(&name) {
                out.blocked.insert(rel, "name");
            } else if meta.is_dir() {
                if depth >= MAX_DEPTH {
                    out.blocked.insert(rel, "incomplete");
                } else {
                    pending.push((entry.path(), format!("{rel}/"), depth + 1));
                }
            } else {
                if out.files.len() >= MAX_FILES {
                    return Err(Stop::Local(t!("tool.remote.err_too_many", max = MAX_FILES)));
                }
                out.files.insert(rel.clone(), Entry { path: rel, dir: false, size: meta.len(), mtime: None });
            }
        }
    }
    Ok(out)
}

/// ¿Sigue contestando el servidor? Sirve para distinguir un archivo que falla de un corte.
fn alive(remote: &mut dyn Remote) -> bool {
    remote.list("").is_ok()
}

fn walk_remote(remote: &mut dyn Remote, excl: Exclusions, cancel: &AtomicBool, progress: &mut dyn FnMut(usize, usize, &str)) -> Result<Listing, Stop> {
    let mut out = Listing::default();
    let mut pending = vec![(String::new(), 0)];
    let mut listed = 0;
    // Todo lo que nombra el servidor, se sincronice o no: es lo que se guarda en memoria.
    let (mut named, mut letters) = (0, 0);
    while let Some((dir, depth)) = pending.pop() {
        // Un enlace a una carpeta de más arriba haría listar sin fin.
        listed += 1;
        if listed > MAX_DIRS {
            return Err(Stop::Remote(RemoteError::Other(t!("tool.remote.err_too_many", max = MAX_DIRS))));
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(Stop::Cancelled);
        }
        progress(out.files.len(), 0, &dir);
        let entries = match remote.list(&dir) {
            Ok(entries) => entries,
            Err(e @ (RemoteError::Auth | RemoteError::HostKey { .. } | RemoteError::TooMuch)) => return Err(Stop::Remote(e)),
            Err(e) if dir.is_empty() || !alive(remote) => return Err(Stop::Remote(e)),
            Err(_) => {
                out.blocked.insert(dir, "incomplete");
                continue;
            }
        };
        named += entries.len();
        letters += entries.iter().map(|e| e.path.len()).sum::<usize>();
        if named > MAX_ENTRIES || letters > MAX_LISTING {
            return Err(Stop::Remote(RemoteError::TooMuch));
        }
        for entry in entries {
            let name = if dir.is_empty() { Some(entry.path.as_str()) } else { entry.path.strip_prefix(&dir).and_then(|r| r.strip_prefix('/')) };
            // Un nombre que se sale de su carpeta no se sigue ni se escribe.
            let Some(name) = name.filter(|n| safe_name(n)) else {
                out.blocked.insert(entry.path.clone(), "name");
                continue;
            };
            let rel = if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") };
            if excl.excludes(&rel, entry.dir) {
                if let Some(file) = set_aside(&rel).filter(|f| !excl.excludes(f, false)) {
                    out.aside.push((rel, file));
                }
                continue;
            }
            if entry.dir {
                if depth >= MAX_DEPTH {
                    out.blocked.insert(rel, "incomplete");
                } else {
                    pending.push((rel, depth + 1));
                }
            } else {
                if out.files.len() >= MAX_FILES {
                    return Err(Stop::Remote(RemoteError::Other(t!("tool.remote.err_too_many", max = MAX_FILES))));
                }
                out.files.insert(rel, entry);
            }
        }
    }
    Ok(out)
}

/// La ruta y cada carpeta que la contiene.
fn prefixes(rel: &str) -> impl Iterator<Item = &str> {
    rel.match_indices('/').map(|(i, _)| &rel[..i]).chain(std::iter::once(rel))
}

/// Las rutas (archivos o carpetas) que, sin contar mayúsculas, se escriben de más de una manera.
fn collisions<'a>(paths: impl Iterator<Item = &'a String>) -> BTreeSet<String> {
    let mut spellings: BTreeMap<String, &str> = BTreeMap::new();
    let mut twice = BTreeSet::new();
    for path in paths {
        for prefix in prefixes(path) {
            let lower = prefix.to_lowercase();
            match spellings.get(&lower) {
                Some(first) if *first != prefix => {
                    twice.insert(lower);
                }
                Some(_) => {}
                None => {
                    spellings.insert(lower, prefix);
                }
            }
        }
    }
    twice
}

// ---------- Comparar ----------

fn row(path: &str, status: Status, actions: &[Action], marked: Option<Action>, note: &str) -> Row {
    Row { path: path.to_string(), status, actions: actions.to_vec(), marked, note: note.to_string(), local: None, remote: None }
}

/// Qué pasa con un archivo que está en los dos lados. `None`: no se pudo saber.
fn both(
    remote: &mut dyn Remote,
    entry: &Entry,
    local: &str,
    local_size: u64,
    base: Option<&Baseline>,
    learned: &mut Vec<(String, Option<Baseline>)>,
) -> Result<Row, RemoteError> {
    let rel = &entry.path;
    let mut seen = Seen { size: entry.size, mtime: entry.mtime, hash: None };
    // Con el mismo tamaño y la misma fecha que la última vez, el remoto es el de entonces.
    let unmoved = base.is_some_and(|b| b.size == entry.size && entry.mtime.is_some() && b.mtime == entry.mtime);
    if unmoved {
        seen.hash = base.map(|b| b.hash.clone());
    } else if entry.mtime.is_none() || entry.size == local_size || base.is_some_and(|b| b.size == entry.size) {
        seen.hash = Some(fingerprint(&remote.read(rel)?));
    }
    let local_changed = base.is_none_or(|b| b.hash != local);
    let remote_changed = base.is_none_or(|b| seen.hash.as_ref() != Some(&b.hash));
    let now = Baseline { hash: local.to_string(), size: entry.size, mtime: entry.mtime };
    let choose = [Action::Up, Action::Down];
    let mut out = if seen.hash.as_deref() == Some(local) {
        if base != Some(&now) {
            learned.push((rel.clone(), Some(now)));
        }
        row(rel, Status::Equal, &[], None, "")
    } else if local_changed && !remote_changed {
        row(rel, Status::Upload, &choose, Some(Action::Up), "")
    } else if remote_changed && !local_changed {
        row(rel, Status::Download, &choose, Some(Action::Down), "")
    } else {
        // Sin saber cuál es el bueno (o cambiaron los dos).
        row(rel, Status::Conflict, &choose, None, if base.is_none() { "unknown" } else { "both" })
    };
    out.local = Some(local.to_string());
    out.remote = Some(seen);
    Ok(out)
}

pub(crate) fn compare(
    root: &Path,
    remote: &mut dyn Remote,
    synced: &Synced,
    excl: Exclusions,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize, &str),
) -> Result<Comparison, Stop> {
    let there = walk_remote(remote, excl, cancel, progress)?;
    let here = walk_local(root, excl, cancel)?;
    let paths: BTreeSet<&String> = there.files.keys().chain(here.files.keys()).collect();
    let twice = collisions(paths.iter().copied());
    let mut blocked = here.blocked.clone();
    blocked.extend(there.blocked.iter().map(|(k, v)| (k.clone(), *v)));
    let cut = there.aside.iter().filter(|(_, file)| !there.files.contains_key(file));
    let mut warnings: Vec<String> = cut.map(|(old, file)| format!("{old}: {}", t!("tool.remote.note_cut", file = file))).collect();
    warnings.extend(blocked.iter().map(|(path, why)| format!("{path}: {}", t(&format!("tool.remote.note_{why}")))));
    let mut out = Comparison { warnings, ..Default::default() };

    for (i, rel) in paths.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(Stop::Cancelled);
        }
        let rel = rel.as_str();
        progress(i, paths.len(), rel);
        let why = prefixes(rel)
            .find_map(|p| blocked.get(p).copied().or_else(|| twice.contains(&p.to_lowercase()).then_some("case")))
            .or_else(|| (!safe_rel(rel)).then_some("name"));
        if let Some(why) = why {
            out.rows.push(row(rel, Status::Blocked, &[], None, why));
            continue;
        }
        let local = match here.files.get(rel) {
            None => None,
            Some(_) => match read_local(root, rel) {
                Ok(Some(bytes)) => Some((fingerprint(&bytes), bytes.len() as u64)),
                _ => {
                    out.rows.push(row(rel, Status::Blocked, &[], None, "unreadable"));
                    continue;
                }
            },
        };
        let base = synced.get(rel);
        let next = match (local, there.files.get(rel)) {
            (Some((hash, size)), Some(entry)) => match both(remote, entry, &hash, size, base, &mut out.learned) {
                Ok(next) => next,
                Err(e @ (RemoteError::Auth | RemoteError::HostKey { .. } | RemoteError::TooMuch)) => return Err(Stop::Remote(e)),
                Err(e) if !alive(remote) => return Err(Stop::Remote(e)),
                Err(_) => row(rel, Status::Blocked, &[], None, "unreadable"),
            },
            (Some((hash, _)), None) => {
                let actions = [Action::Up, Action::DelLocal];
                let mut next = match base {
                    None => {
                        // Las copias de antes pueden llevar código o claves: no se marcan solas.
                        let legacy = crate::backups::is_legacy(rel);
                        row(rel, Status::OnlyLocal, &actions, (!legacy).then_some(Action::Up), if legacy { "backup" } else { "" })
                    }
                    Some(b) if b.hash == hash => row(rel, Status::OnlyLocal, &actions, None, "deleted_there"),
                    Some(_) => row(rel, Status::Conflict, &actions, None, "deleted_there_changed"),
                };
                next.local = Some(hash);
                next
            }
            (None, Some(entry)) => {
                let actions = [Action::Down, Action::DelRemote];
                let mut seen = Seen { size: entry.size, mtime: entry.mtime, hash: None };
                if entry.mtime.is_none() {
                    match remote.read(rel) {
                        Ok(bytes) => seen.hash = Some(fingerprint(&bytes)),
                        Err(e) if !alive(remote) => return Err(Stop::Remote(e)),
                        Err(_) => {
                            out.rows.push(row(rel, Status::Blocked, &[], None, "unreadable"));
                            continue;
                        }
                    }
                }
                let mut next = match base {
                    None => row(rel, Status::OnlyRemote, &actions, Some(Action::Down), ""),
                    Some(b) => {
                        let same = b.size == entry.size
                            && match (&seen.hash, entry.mtime) {
                                (Some(h), _) => *h == b.hash,
                                (None, m) => m == b.mtime,
                            };
                        if same {
                            seen.hash = Some(b.hash.clone());
                            row(rel, Status::OnlyRemote, &actions, None, "deleted_here")
                        } else {
                            row(rel, Status::Conflict, &actions, None, "deleted_here_changed")
                        }
                    }
                };
                next.remote = Some(seen);
                next
            }
            (None, None) => continue,
        };
        out.rows.push(next);
    }
    // Lo que ya no está en ningún lado se olvida (salvo si no se pudo mirar).
    for rel in synced.keys() {
        if !paths.contains(rel) && !excl.excludes(rel, false) && !prefixes(rel).any(|p| blocked.contains_key(p)) {
            out.learned.push((rel.clone(), None));
        }
    }
    Ok(out)
}

// ---------- Sincronizar ----------

/// Un cambio en el disco, que aplica quien sabe qué pestañas hay abiertas.
#[derive(Debug, Clone)]
pub(crate) struct LocalJob {
    pub rel: String,
    /// La huella que tenía al comparar (`None`: no estaba).
    pub expected: Option<String>,
    /// Lo que se escribe; `None`: borrar, a la papelera.
    pub bytes: Option<Vec<u8>>,
}

/// Aplica un cambio en el disco. `dirty`: está abierto con cambios sin guardar.
pub(crate) fn apply_local(root: &Path, job: &LocalJob, dirty: bool, store: Option<&Path>, trash: &dyn Trash) -> Result<PathBuf, String> {
    if dirty {
        return Err(t!("tool.remote.err_unsaved"));
    }
    let target = confined(root, &job.rel)?;
    let unchanged = || -> Result<Option<Vec<u8>>, String> {
        let current = read_local(root, &job.rel)?;
        if current.as_deref().map(fingerprint) != job.expected {
            return Err(t!("tool.remote.err_local_changed"));
        }
        Ok(current)
    };
    let current = unchanged()?;
    let Some(bytes) = &job.bytes else {
        if current.is_some() {
            trash.send(&target)?;
        }
        return Ok(target);
    };
    let disk = |e: std::io::Error| t!("tool.remote.err_disk", error = e);
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir).map_err(disk)?;
    }
    if let Some(current) = &current {
        preserve(store, &target, current).map_err(|e| t!("tool.remote.err_backup", error = e))?;
    }
    // Entero o nada: a un temporal nuevo (nunca uno que ya estuviera) y, completo, se renombra.
    let mut tmp = target.as_os_str().to_os_string();
    tmp.push(format!(".{}.temiktli-tmp", std::process::id()));
    let tmp = PathBuf::from(tmp);
    let mut file = std::fs::File::options().write(true).create_new(true).open(&tmp).map_err(disk)?;
    let written = file
        .write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(disk)
        .and_then(|()| unchanged().map(drop))
        .and_then(|()| {
            drop(file);
            std::fs::rename(&tmp, &target).map_err(disk)
        });
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written.map(|()| target)
}

/// Lo que pasó al sincronizar.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Report {
    pub done: Vec<(Action, String)>,
    /// Se intentó y no se pudo, o no se quiso pisar: qué y por qué.
    pub failed: Vec<(Action, String, String)>,
    /// Se hizo, pero hay algo que contar.
    #[serde(default)]
    pub notes: Vec<(Action, String, String)>,
    /// Ni se intentó.
    pub pending: Vec<(Action, String)>,
    pub cancelled: bool,
    /// El servidor dejó de contestar.
    pub lost: bool,
}

enum Fail {
    /// Este no; los demás sí.
    Skip(String),
    /// Como `Skip`, y además lo que se recordaba del archivo del servidor era falso: se olvida
    /// para que la próxima vez se lea.
    Stale(String),
    /// Puede ser un corte.
    Server(RemoteError),
}

impl From<RemoteError> for Fail {
    fn from(e: RemoteError) -> Fail {
        Fail::Server(e)
    }
}

/// La carpeta y el nombre de `rel`.
fn split(rel: &str) -> (&str, &str) {
    rel.rsplit_once('/').unwrap_or(("", rel))
}

/// Lo que hay ahora en el servidor con ese nombre (sin contar mayúsculas).
fn entries_like(remote: &mut dyn Remote, rel: &str) -> Result<Vec<Entry>, RemoteError> {
    let (dir, name) = split(rel);
    let name = name.to_lowercase();
    match remote.list(dir) {
        Ok(all) => Ok(all.into_iter().filter(|e| split(&e.path).1.to_lowercase() == name).collect()),
        Err(RemoteError::NotFound) => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

/// El archivo del servidor sigue con el tamaño y la fecha de la comparación (o sigue sin estar).
fn check_entry(remote: &mut dyn Remote, rel: &str, seen: Option<&Seen>) -> Result<(), Fail> {
    let found = entries_like(remote, rel)?;
    let same = match (seen, found.as_slice()) {
        (None, []) => true,
        (Some(s), [e]) => e.path == rel && !e.dir && e.size == s.size && e.mtime == s.mtime,
        _ => false,
    };
    if same { Ok(()) } else { Err(Fail::Skip(t!("tool.remote.err_remote_changed"))) }
}

/// Lee del servidor y comprueba que sea lo que se esperaba.
fn read_expected(remote: &mut dyn Remote, rel: &str, seen: &Seen) -> Result<Vec<u8>, Fail> {
    check_entry(remote, rel, Some(seen))?;
    let bytes = remote.read(rel)?;
    if bytes.len() as u64 != seen.size || seen.hash.as_ref().is_some_and(|h| *h != fingerprint(&bytes)) {
        return Err(Fail::Stale(t!("tool.remote.err_remote_changed")));
    }
    Ok(bytes)
}

/// Crea en el servidor las carpetas que faltan hasta `rel`.
fn make_dirs(remote: &mut dyn Remote, rel: &str) -> Result<(), Fail> {
    for (i, _) in rel.match_indices('/') {
        let dir = &rel[..i];
        match entries_like(remote, dir)?.as_slice() {
            [e] if e.dir && e.path == dir => {}
            [] => remote.mkdir(dir)?,
            _ => return Err(Fail::Skip(t!("tool.remote.err_remote_changed"))),
        }
    }
    Ok(())
}

/// Hace una acción. Devuelve lo que hay que recordar del archivo (`None`: olvidarlo).
fn act(
    root: &Path,
    remote: &mut dyn Remote,
    row: &Row,
    action: Action,
    local: &mut dyn FnMut(LocalJob) -> Result<(), String>,
) -> Result<Option<Baseline>, Fail> {
    let rel = row.path.as_str();
    match action {
        Action::Up => {
            let bytes = read_local(root, rel).map_err(Fail::Skip)?;
            let hash = bytes.as_deref().map(fingerprint);
            let (Some(bytes), Some(hash)) = (bytes, hash.filter(|h| Some(h) == row.local.as_ref())) else {
                return Err(Fail::Skip(t!("tool.remote.err_local_changed")));
            };
            match &row.remote {
                Some(seen) if seen.hash.is_some() => drop(read_expected(remote, rel, seen)?),
                seen => check_entry(remote, rel, seen.as_ref())?,
            }
            make_dirs(remote, rel)?;
            remote.write(rel, &bytes)?;
            match entries_like(remote, rel)?.iter().find(|e| e.path == rel) {
                Some(e) if e.size == bytes.len() as u64 => Ok(Some(Baseline { hash, size: e.size, mtime: e.mtime })),
                _ => Err(Fail::Skip(t!("tool.remote.err_not_stored"))),
            }
        }
        Action::Down => {
            let Some(seen) = &row.remote else { return Err(Fail::Skip(t!("tool.remote.err_remote_changed"))) };
            let bytes = read_expected(remote, rel, seen)?;
            let now = Baseline { hash: fingerprint(&bytes), size: seen.size, mtime: seen.mtime };
            local(LocalJob { rel: rel.to_string(), expected: row.local.clone(), bytes: Some(bytes) }).map_err(Fail::Skip)?;
            Ok(Some(now))
        }
        Action::DelRemote => {
            if read_local(root, rel).map_err(Fail::Skip)?.is_some() {
                return Err(Fail::Skip(t!("tool.remote.err_local_changed")));
            }
            let Some(seen) = &row.remote else { return Err(Fail::Skip(t!("tool.remote.err_remote_changed"))) };
            match &seen.hash {
                Some(_) => drop(read_expected(remote, rel, seen)?),
                None => check_entry(remote, rel, Some(seen))?,
            }
            remote.remove_file(rel)?;
            Ok(None)
        }
        Action::DelLocal => {
            // Si ha aparecido en el servidor, ya no es «solo aquí».
            check_entry(remote, rel, None)?;
            local(LocalJob { rel: rel.to_string(), expected: row.local.clone(), bytes: None }).map_err(Fail::Skip)?;
            Ok(None)
        }
    }
}

/// Hace lo elegido, en orden. `record` recibe lo que de verdad terminó, o lo que hay que olvidar.
pub(crate) fn execute(
    root: &Path,
    remote: &mut dyn Remote,
    todo: &[(Row, Action)],
    cancel: &AtomicBool,
    local: &mut dyn FnMut(LocalJob) -> Result<(), String>,
    record: &mut dyn FnMut(&str, Option<Baseline>),
    progress: &mut dyn FnMut(usize, usize, &str),
) -> Report {
    let mut report = Report::default();
    for (i, (row, action)) in todo.iter().enumerate() {
        report.cancelled = cancel.load(Ordering::Relaxed);
        if report.cancelled || report.lost {
            report.pending.push((*action, row.path.clone()));
            continue;
        }
        progress(i, todo.len(), &row.path);
        let result = act(root, remote, row, *action, local);
        report.notes.extend(remote.notes().into_iter().map(|note| (*action, row.path.clone(), note)));
        let why = match result {
            Ok(base) => {
                record(&row.path, base);
                report.done.push((*action, row.path.clone()));
                continue;
            }
            Err(Fail::Skip(why)) => why,
            Err(Fail::Stale(why)) => {
                record(&row.path, None);
                why
            }
            Err(Fail::Server(e)) => {
                report.lost = matches!(e, RemoteError::Auth | RemoteError::HostKey { .. }) || !alive(remote);
                remote_reason(&e)
            }
        };
        report.failed.push((*action, row.path.clone(), why));
    }
    report
}

#[cfg(test)]
pub(crate) mod tests;
