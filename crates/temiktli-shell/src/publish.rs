//! La ventana «Publicar»: comparar el sitio con el servidor, revisar y sincronizar (Fase 37).
//!
//! La red va en un hilo (`tool_work`). Lo que cambia en el disco lo aplica el hilo de la ventana
//! (`publish_apply`), que es quien sabe qué pestañas tienen cambios: el hilo de red le deja el
//! cambio y espera la respuesta. Un plan vale para un sitio y una conexión, y se gasta al usarlo.

pub(crate) mod sync;

use crate::transport::{Connection, Remote, RemoteError};
use crate::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sync::{Action, Baseline, Comparison, Exclusions, LocalJob, Report, Row, Status, Stop, Synced, remote_reason};

/// Más grande que esto no se compara línea a línea.
const MAX_DIFF_BYTES: usize = 5 * 1024 * 1024;
/// Cada cuántos archivos terminados se apunta lo sincronizado.
const SAVE_EVERY: usize = 25;

// ---------- Lo que se recuerda ----------

/// `publish.json`: las exclusiones de cada sitio y lo último sincronizado con cada conexión.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Memory {
    sites: BTreeMap<String, Exclusions>,
    synced: BTreeMap<String, Synced>,
}

fn memory_path() -> Option<PathBuf> {
    config::data_dir().map(|d| d.join("publish.json"))
}

fn load_memory(path: Option<&Path>) -> Memory {
    path.and_then(read_memory).unwrap_or_default()
}

/// Lo recordado; vacío si no hay archivo, y `None` si lo hay y no se puede leer.
fn read_memory(path: &Path) -> Option<Memory> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).ok(),
        Err(e) => (e.kind() == std::io::ErrorKind::NotFound).then(Memory::default),
    }
}

/// Vuelve a leer, cambia y escribe entero: así no se pierde lo que apuntó otra ventana de Temiktli.
/// Si no se puede escribir, la próxima comparación leerá más: no es un fallo.
fn change_memory(path: Option<&Path>, change: impl FnOnce(&mut Memory)) {
    let Some(path) = path else { return };
    // Escribir encima de lo que no se ha podido leer lo borraría.
    let Some(mut memory) = read_memory(path) else { return };
    change(&mut memory);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string(&memory) {
        let _ = sass::write_whole(path, text.as_bytes());
    }
}

fn remember(path: Option<&Path>, key: &str, changes: &[(String, Option<Baseline>)]) {
    if changes.is_empty() {
        return;
    }
    change_memory(path, |memory| {
        let synced = memory.synced.entry(key.to_string()).or_default();
        for (rel, base) in changes {
            match base {
                Some(base) => synced.insert(rel.clone(), base.clone()),
                None => synced.remove(rel),
            };
        }
    });
}

fn site_key(root: &Path) -> String {
    site::file_key(root).to_string_lossy().into_owned()
}

/// Cambiar a dónde apunta una conexión hace olvidar lo que se sabía de ella.
fn connection_key(root: &Path, c: &Connection) -> String {
    format!("{}|{:?}|{}|{:?}|{}|{}|{}", c.id, c.protocol, c.host, c.port, c.user, c.remote_dir, site_key(root))
}

// ---------- Conexiones ----------

fn connections(root: &Path) -> Vec<Connection> {
    #[allow(unused_mut)]
    let mut all = transport::connections_of(root);
    #[cfg(debug_assertions)]
    all.extend(folder::connection(root));
    all
}

fn connect(to: &Connection) -> Result<Box<dyn Remote>, RemoteError> {
    #[cfg(debug_assertions)]
    if let Some(remote) = folder::connect(to) {
        return remote;
    }
    transport::connect(to)
}

/// Un «servidor» que es una carpeta de este equipo, para la prueba de extremo a extremo. Solo en
/// compilaciones de depuración y con `TEMIKTLI_REMOTE_DIR`. Con un archivo `.sin-acceso` dentro,
/// rechaza la entrada; con `.sin-permisos`, dice que no pudo conservarlos.
#[cfg(debug_assertions)]
mod folder {
    use super::*;
    use crate::transport::Entry;

    const ID: &str = "debug-folder";

    pub(super) fn connection(root: &Path) -> Option<Connection> {
        let dir = std::env::var("TEMIKTLI_REMOTE_DIR").ok()?;
        Some(Connection { id: ID.into(), name: "Carpeta de prueba".into(), host: dir, site: root.display().to_string(), ..Default::default() })
    }

    pub(super) fn connect(to: &Connection) -> Option<Result<Box<dyn Remote>, RemoteError>> {
        if to.id != ID {
            return None;
        }
        let dir = PathBuf::from(&to.host);
        Some(if dir.join(".sin-acceso").exists() { Err(RemoteError::Auth) } else { Ok(Box::new(Folder(dir, Vec::new()))) })
    }

    struct Folder(PathBuf, Vec<String>);

    fn fail(e: std::io::Error) -> RemoteError {
        if e.kind() == std::io::ErrorKind::NotFound { RemoteError::NotFound } else { RemoteError::Other(e.to_string()) }
    }

    impl Remote for Folder {
        fn list(&mut self, dir: &str) -> Result<Vec<Entry>, RemoteError> {
            let mut out = Vec::new();
            for entry in std::fs::read_dir(self.0.join(dir)).map_err(fail)? {
                let entry = entry.map_err(fail)?;
                let meta = entry.metadata().map_err(fail)?;
                let name = entry.file_name().to_string_lossy().into_owned();
                let path = if dir.is_empty() { name } else { format!("{dir}/{name}") };
                let mtime = meta.modified().ok().and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64);
                out.push(Entry { path, dir: meta.is_dir(), size: meta.len(), mtime });
            }
            Ok(out)
        }

        fn read(&mut self, path: &str) -> Result<Vec<u8>, RemoteError> {
            std::fs::read(self.0.join(path)).map_err(fail)
        }

        fn write(&mut self, path: &str, bytes: &[u8]) -> Result<(), RemoteError> {
            if self.0.join(".sin-permisos").exists() {
                self.1.push(t!("tool.remote.note_mode", mode = "755"));
            }
            sass::write_whole(&self.0.join(path), bytes).map_err(fail)
        }

        fn notes(&mut self) -> Vec<String> {
            std::mem::take(&mut self.1)
        }

        fn mkdir(&mut self, path: &str) -> Result<(), RemoteError> {
            std::fs::create_dir(self.0.join(path)).map_err(fail)
        }

        fn remove_file(&mut self, path: &str) -> Result<(), RemoteError> {
            std::fs::remove_file(self.0.join(path)).map_err(fail)
        }
    }
}

// ---------- Lo que hace el hilo de red ----------

/// El motivo de un fallo y si se arregla en la ventana Conexiones.
fn failure(e: &RemoteError) -> Value {
    let fix = matches!(e, RemoteError::Auth | RemoteError::HostKey { .. });
    let text = match e {
        RemoteError::HostKey { found, known: Some(known) } => t!("tool.remote.hostkey_changed", found = found, known = known),
        RemoteError::HostKey { found, known: None } => t!("tool.remote.hostkey_new", found = found),
        e => remote_reason(e),
    };
    json!({ "type": "failed", "text": text, "fix": fix })
}

fn compare_work(root: &Path, to: &Connection, synced: &Synced, excl: Exclusions, cancel: &AtomicBool, progress: &mut dyn FnMut(usize, usize, &str)) -> Value {
    let found = connect(to).map_err(Stop::Remote).and_then(|mut remote| sync::compare(root, remote.as_mut(), synced, excl, cancel, progress));
    match found {
        Ok(found) => json!({ "type": "compared", "found": found }),
        Err(Stop::Cancelled) => json!({ "type": "failed", "text": t("tool.remote.cancelled") }),
        // Sin la carpeta del sitio en el servidor no hay nada que comparar.
        Err(Stop::Remote(RemoteError::NotFound)) => json!({ "type": "failed", "text": t("tool.remote.err_no_folder"), "fix": true }),
        Err(Stop::Remote(e)) => failure(&e),
        Err(Stop::Local(why)) => json!({ "type": "failed", "text": t!("tool.remote.err_disk", error = why) }),
    }
}

/// Los dos lados de un archivo, para «Ver diferencias»: el del servidor y el de aquí.
fn diff_work(root: &Path, to: &Connection, row: &Row) -> Value {
    let rel = &row.path;
    let text = |bytes: Vec<u8>| -> Result<String, String> {
        if bytes.len() > MAX_DIFF_BYTES {
            return Err(t!("tool.diff.too_big", name = rel));
        }
        match encoding::decode(rel, &bytes) {
            Some((text, _)) if !text.contains('\0') => Ok(text),
            _ => Err(t!("tool.diff.binary", name = rel)),
        }
    };
    let there = if row.remote.is_some() {
        match connect(to).and_then(|mut remote| remote.read(rel)) {
            Ok(bytes) => text(bytes),
            Err(e) => return failure(&e),
        }
    } else {
        Ok(String::new())
    };
    let here = if row.local.is_some() {
        sync::confined(root, rel).and_then(|p| std::fs::read(p).map_err(|e| t!("tool.remote.err_disk", error = e))).and_then(text)
    } else {
        Ok(String::new())
    };
    match (there, here) {
        (Ok(left), Ok(right)) => json!({ "type": "diff", "path": rel, "left": left, "right": right }),
        (Err(why), _) | (_, Err(why)) => json!({ "type": "failed", "text": why }),
    }
}

// ---------- La ventana principal ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Busy {
    Compare,
    Sync,
    Diff,
}

struct Plan {
    id: u64,
    root: PathBuf,
    to: Connection,
    found: Comparison,
}

/// El sitio y la conexión del trabajo en marcha.
struct Context {
    root: PathBuf,
    to: Connection,
}

type Slot = Arc<Mutex<Option<(LocalJob, Sender<Result<(), String>>)>>>;

#[derive(Default)]
pub(crate) struct Publish {
    run: u64,
    busy: Option<Busy>,
    cancel: Arc<AtomicBool>,
    /// La conexión elegida.
    chosen: Option<String>,
    plan: Option<Plan>,
    context: Option<Context>,
    /// El cambio en el disco que espera el hilo de red.
    job: Slot,
    report: Option<Report>,
    /// Lo que hay que decir, y si se arregla en Conexiones.
    note: (String, bool),
    /// Se pidió cerrar la aplicación y se espera a que acabe el archivo en curso.
    leaving: bool,
}

impl Publish {
    pub(crate) fn syncing(&self) -> bool {
        self.busy == Some(Busy::Sync)
    }

    /// Al salir: ¿hay que esperar al archivo que se está subiendo? Cortarlo podría dejar el servidor
    /// sin él. Lo que quede no se hace. Pedirlo otra vez no espera más.
    pub(crate) fn hold_exit(&mut self) -> bool {
        self.leaving = self.syncing() && !self.leaving;
        if self.leaving {
            self.cancel.store(true, Ordering::Relaxed);
        }
        self.leaving
    }

    pub(crate) fn take_exit(&mut self) -> bool {
        !self.syncing() && std::mem::take(&mut self.leaving)
    }
}

/// Cuenta por dónde va, como mucho diez veces por segundo.
fn reporter(proxy: EventLoopProxy<FromWebview>, run: u64) -> impl FnMut(usize, usize, &str) {
    let mut last: Option<Instant> = None;
    move |done, total, name| {
        if last.is_none_or(|l| l.elapsed() > Duration::from_millis(100)) {
            last = Some(Instant::now());
            let msg = json!({ "type": "progress", "done": done, "total": total, "name": name });
            let _ = proxy.send_event(FromWebview::ToolDone { tool: tools::REMOTE.to_string(), run, msg });
        }
    }
}

fn summary(report: &Report) -> String {
    let mut text = t!("tool.remote.summary", done = report.done.len(), failed = report.failed.len(), pending = report.pending.len());
    if report.cancelled {
        text = format!("{} {text}", t("tool.remote.cancelled"));
    }
    if report.lost {
        text = format!("{} {text}", t("tool.remote.lost"));
    }
    text
}

impl App {
    /// Las pestañas con cambios sin guardar, por su archivo.
    fn publish_dirty(&self) -> HashSet<PathBuf> {
        let files = self.text_files.iter().filter(|b| b.dirty()).map(|b| b.key.clone());
        let pages = self.all_pages().filter(|p| p.dirty).filter_map(|p| p.path.as_deref().map(site::file_key));
        files.chain(pages).collect()
    }

    fn publish_conns(&mut self) -> (Option<PathBuf>, Vec<Connection>) {
        let root = self.site_root();
        let all = root.as_deref().map(connections).unwrap_or_default();
        if !all.iter().any(|c| Some(&c.id) == self.publish.chosen.as_ref()) {
            self.publish.chosen = all.first().map(|c| c.id.clone());
        }
        (root, all)
    }

    /// ¿Sigue valiendo el plan? Si el sitio o la conexión cambiaron, se descarta.
    fn publish_check(&mut self, root: Option<&Path>, all: &[Connection]) {
        let chosen = self.publish.chosen.as_ref();
        let stale = self.publish.plan.as_ref().is_some_and(|p| Some(p.root.as_path()) != root || Some(&p.to.id) != chosen || !all.contains(&p.to));
        if stale {
            self.publish.plan = None;
            self.publish.note = (t("tool.remote.stale"), false);
        }
    }

    fn publish_push(&mut self) {
        let (root, all) = self.publish_conns();
        if self.publish.busy.is_none() {
            self.publish_check(root.as_deref(), &all);
        }
        let excl = root.as_deref().and_then(|r| load_memory(memory_path().as_deref()).sites.get(&site_key(r)).copied()).unwrap_or_default();
        let p = &self.publish;
        let data = json!({
            "type": "state",
            "site": root.as_deref().map(|r| r.display().to_string()),
            "conns": all.iter().map(|c| json!([c.id, c.name])).collect::<Vec<_>>(),
            "conn": p.chosen,
            "templates": excl.templates,
            "library": excl.library,
            "busy": p.busy.map(|b| match b { Busy::Compare => "compare", Busy::Sync => "sync", Busy::Diff => "diff" }),
            "plan": p.plan.as_ref().map(|plan| json!({ "id": plan.id, "rows": plan.found.rows, "warnings": plan.found.warnings })),
            "report": p.report.as_ref().map(|r| json!({
                "summary": summary(r), "done": r.done, "failed": r.failed, "notes": r.notes, "pending": r.pending })),
            "note": p.note.0,
            "fix": p.note.1,
        });
        self.push_tool(tools::REMOTE, &data);
    }

    /// Empieza un trabajo en un hilo.
    fn publish_start(&mut self, busy: Busy, work: impl FnOnce(u64, Arc<AtomicBool>) -> Box<dyn FnOnce() -> Value + Send>) {
        self.publish.run += 1;
        self.publish.cancel = Arc::default();
        self.publish.note = Default::default();
        let run = self.publish.run;
        let work = work(run, self.publish.cancel.clone());
        match self.tool_work(tools::REMOTE, run, work) {
            Ok(()) => self.publish.busy = Some(busy),
            Err(e) => self.publish.note = (e.to_string(), false),
        }
    }

    pub(crate) fn remote_msg(&mut self, msg: Value) {
        let idle = self.publish.busy.is_none();
        match msg["op"].as_str() {
            Some("select") if idle => {
                self.publish.chosen = msg["conn"].as_str().map(str::to_string);
                self.publish.report = None;
            }
            Some("exclude") if idle => {
                if let Some(root) = self.site_root() {
                    let excl = Exclusions { templates: msg["templates"] == true, library: msg["library"] == true };
                    change_memory(memory_path().as_deref(), |m| {
                        m.sites.insert(site_key(&root), excl);
                    });
                    if self.publish.plan.take().is_some() {
                        self.publish.note = (t("tool.remote.stale"), false);
                    }
                }
            }
            Some("compare") if idle => self.publish_compare(),
            Some("cancel") => {
                self.publish.cancel.store(true, Ordering::Relaxed);
                // Comparar o ver diferencias no cambia nada: se deja de esperar ya. Sincronizar
                // acaba el archivo que tiene entre manos y dice qué quedó.
                if matches!(self.publish.busy, Some(Busy::Compare | Busy::Diff)) {
                    self.publish.run += 1;
                    self.publish.busy = None;
                    self.publish.note = (t("tool.remote.cancelled"), false);
                }
            }
            Some("connections") => self.open_tool(tools::CONNECTIONS),
            Some("diff") if idle => self.publish_diff(msg["i"].as_u64()),
            Some("sync") if idle => self.publish_sync(&msg),
            _ => {}
        }
        self.publish_push();
    }

    fn publish_compare(&mut self) {
        let (root, all) = self.publish_conns();
        let Some(root) = root else { return };
        let Some(to) = all.into_iter().find(|c| Some(&c.id) == self.publish.chosen.as_ref()) else { return };
        self.publish.plan = None;
        self.publish.report = None;
        let memory = load_memory(memory_path().as_deref());
        let excl = memory.sites.get(&site_key(&root)).copied().unwrap_or_default();
        let synced = memory.synced.get(&connection_key(&root, &to)).cloned().unwrap_or_default();
        let proxy = self.proxy.clone();
        self.publish.context = Some(Context { root: root.clone(), to: to.clone() });
        self.publish_start(Busy::Compare, |run, cancel| Box::new(move || compare_work(&root, &to, &synced, excl, &cancel, &mut reporter(proxy, run))));
    }

    fn publish_diff(&mut self, i: Option<u64>) {
        let (root, all) = self.publish_conns();
        self.publish_check(root.as_deref(), &all);
        let Some(plan) = &self.publish.plan else { return };
        let Some(row) = i.and_then(|i| plan.found.rows.get(i as usize)).filter(|r| r.status != Status::Blocked).cloned() else { return };
        let (root, to) = (plan.root.clone(), plan.to.clone());
        self.publish_start(Busy::Diff, |_, _| Box::new(move || diff_work(&root, &to, &row)));
    }

    /// Lo marcado, comprobado contra el plan: la página solo dice qué filas y qué hacer con ellas.
    fn publish_chosen(&mut self, msg: &Value) -> Option<Vec<(Row, Action)>> {
        let (root, all) = self.publish_conns();
        self.publish_check(root.as_deref(), &all);
        let plan = self.publish.plan.as_ref().filter(|p| msg["plan"].as_u64() == Some(p.id))?;
        let mut todo = Vec::new();
        let mut seen = HashSet::new();
        for item in msg["items"].as_array()? {
            let i = item[0].as_u64()? as usize;
            let row = plan.found.rows.get(i)?;
            let action: Action = serde_json::from_value(item[1].clone()).ok()?;
            if !row.actions.contains(&action) || !seen.insert(i) {
                return None;
            }
            todo.push((row.clone(), action));
        }
        (!todo.is_empty()).then_some(todo)
    }

    fn publish_ask(&self, title: &str, text: String) -> bool {
        let dialog = MessageDialog::new().set_level(MessageLevel::Warning).set_title(title).set_description(text).set_buttons(MessageButtons::OkCancel);
        let dialog = match self.tools.iter().find(|t| t.name == tools::REMOTE) {
            Some(tool) => dialog.set_parent(&tool.window),
            None => dialog,
        };
        dialog.show() == MessageDialogResult::Ok
    }

    fn publish_sync(&mut self, msg: &Value) {
        let Some(todo) = self.publish_chosen(msg) else { return };
        let Some(root) = self.publish.plan.as_ref().map(|p| p.root.clone()) else { return };
        let dirty = self.publish_dirty();
        let unsaved: Vec<&str> = todo
            .iter()
            .filter(|(row, a)| *a == Action::Up && dirty.contains(&site::file_key(&root.join(&row.path))))
            .map(|(row, _)| row.path.as_str())
            .collect();
        if !unsaved.is_empty() && !self.publish_ask(&t("tool.remote.unsaved_title"), t!("tool.remote.unsaved_text", list = unsaved.join("\n"))) {
            return;
        }
        let count = |action| todo.iter().filter(|(_, a)| *a == action).count();
        let (here, there) = (count(Action::DelLocal), count(Action::DelRemote));
        if here + there > 0 && !self.publish_ask(&t("tool.remote.delete_title"), t!("tool.remote.delete_text", here = here, there = there)) {
            return;
        }
        // Las preguntas dejan pasar otros mensajes: el plan tiene que seguir siendo el mismo.
        if self.publish_chosen(msg).as_ref() != Some(&todo) {
            return;
        }
        let Some(plan) = self.publish.plan.take() else { return };
        self.publish.report = None;
        self.publish.context = Some(Context { root: plan.root.clone(), to: plan.to.clone() });
        let (proxy, slot) = (self.proxy.clone(), self.publish.job.clone());
        self.publish_start(Busy::Sync, |run, cancel| Box::new(move || sync_work(&plan.root, &plan.to, &todo, &cancel, proxy, slot, run)));
    }

    /// El hilo de red deja un cambio en el disco: se aplica aquí, donde se sabe qué está abierto.
    fn publish_apply(&mut self) {
        let Some((job, reply)) = self.publish.job.lock().ok().and_then(|mut j| j.take()) else { return };
        let Some(Context { root, to }) = &self.publish.context else { return };
        let (root, to) = (root.clone(), to.clone());
        // Sin la ventana no se sigue; ni con una conexión que ya no es la que se comparó.
        if !self.tools.iter().any(|t| t.name == tools::REMOTE) || !connections(&root).contains(&to) {
            self.publish.cancel.store(true, Ordering::Relaxed);
            let _ = reply.send(Err(t("tool.remote.stale")));
            return;
        }
        let key = site::file_key(&root.join(&job.rel));
        let dirty = self.publish_dirty().contains(&key);
        let store = saving::backup_store();
        let applied = sync::apply_local(&root, &job, dirty, store.as_deref(), &fileops::SystemTrash);
        // El archivo ya está escrito: que la pestaña no se recargue se dice, pero no es una bajada fallida.
        if applied.is_ok() && job.bytes.is_some() && let Err(e) = self.publish_reload(&key) {
            self.status = format!("⚠ {}: {e}", job.rel);
            self.status_seq += 1;
        }
        let _ = reply.send(applied.map(drop));
    }

    /// Las pestañas (sin cambios) del archivo recién bajado, al día.
    fn publish_reload(&mut self, key: &Path) -> Result<(), String> {
        let mut tabs: Vec<tabs::TabId> =
            self.all_pages().filter(|p| p.path.as_deref().is_some_and(|p| site::file_key(p) == key)).map(|p| tabs::TabId::Page(p.id)).collect();
        if self.find_buf(key).is_some() {
            tabs.push(tabs::TabId::File(key.to_path_buf()));
        }
        for tab in tabs {
            self.reload_tab(&tab)?;
        }
        self.diff_saved(key);
        self.push_state();
        Ok(())
    }

    pub(crate) fn remote_done(&mut self, run: u64, msg: Value) {
        if run != self.publish.run {
            return;
        }
        match msg["type"].as_str() {
            Some("progress") => {
                if self.tools.iter().any(|t| t.name == tools::REMOTE) {
                    self.push_tool(tools::REMOTE, &msg);
                } else {
                    self.publish.cancel.store(true, Ordering::Relaxed);
                }
                return;
            }
            Some("apply") => return self.publish_apply(),
            Some("compared") => {
                self.publish.busy = None;
                if let (Ok(found), Some(Context { root, to })) = (serde_json::from_value::<Comparison>(msg["found"].clone()), &self.publish.context) {
                    remember(memory_path().as_deref(), &connection_key(root, to), &found.learned);
                    self.publish.plan = Some(Plan { id: run, root: root.clone(), to: to.clone(), found });
                }
            }
            Some("synced") => {
                self.publish.busy = None;
                if let Ok(report) = serde_json::from_value::<Report>(msg["report"].clone()) {
                    self.status = summary(&report);
                    self.status_seq += 1;
                    self.publish.report = Some(report);
                }
                if let Some(why) = msg["text"].as_str() {
                    self.publish.note = (why.to_string(), msg["fix"] == true);
                }
                self.refresh_files();
                self.refresh_canvas_css();
                self.push_state();
            }
            Some("diff") => {
                self.publish.busy = None;
                let text = |key: &str| msg[key].as_str().unwrap_or_default().to_string();
                let side = |title: &str, side: &str| compare::DiffSide { title: t!(title, name = text("path")), text: text(side) };
                let (left, right) = (side("tool.remote.diff_there", "left"), side("tool.remote.diff_here", "right"));
                self.show_diff(left, right);
            }
            Some("failed") => {
                self.publish.busy = None;
                self.publish.note = (msg["text"].as_str().unwrap_or_default().to_string(), msg["fix"] == true);
            }
            _ => return,
        }
        self.publish_push();
    }
}

/// Sincroniza en el hilo de red.
fn sync_work(root: &Path, to: &Connection, todo: &[(Row, Action)], cancel: &AtomicBool, proxy: EventLoopProxy<FromWebview>, slot: Slot, run: u64) -> Value {
    let mut remote = match connect(to) {
        Ok(remote) => remote,
        Err(e) => {
            let report = Report { pending: todo.iter().map(|(r, a)| (*a, r.path.clone())).collect(), ..Default::default() };
            let mut out = failure(&e);
            out["type"] = json!("synced");
            out["report"] = json!(report);
            return out;
        }
    };
    let (path, key) = (memory_path(), connection_key(root, to));
    let mut changes = Vec::new();
    let waker = proxy.clone();
    let mut local = |job: LocalJob| {
        let (reply, answer) = channel();
        if let Ok(mut slot) = slot.lock() {
            *slot = Some((job, reply));
        }
        let msg = json!({ "type": "apply" });
        if waker.send_event(FromWebview::ToolDone { tool: tools::REMOTE.to_string(), run, msg }).is_err() {
            slot.lock().ok().and_then(|mut s| s.take());
        }
        answer.recv().unwrap_or_else(|_| Err(t("tool.remote.cancelled")))
    };
    let mut record = |rel: &str, base: Option<Baseline>| {
        changes.push((rel.to_string(), base));
        if changes.len() >= SAVE_EVERY {
            remember(path.as_deref(), &key, &changes);
            changes.clear();
        }
    };
    let report = sync::execute(root, remote.as_mut(), todo, cancel, &mut local, &mut record, &mut reporter(proxy, run));
    remember(path.as_deref(), &key, &changes);
    json!({ "type": "synced", "report": report })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_remembered_is_added_to_what_was_there() {
        let dir = std::env::temp_dir().join(format!("tk-publish-memoria-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("publish.json");
        let base = |h: &str| Some(Baseline { hash: h.into(), size: 1, mtime: None });
        remember(Some(&path), "x", &[("a".into(), base("1")), ("b".into(), base("2"))]);
        remember(Some(&path), "y", &[("a".into(), base("3"))]);
        remember(Some(&path), "x", &[("a".into(), None)]);
        let memory = load_memory(Some(&path));
        assert_eq!(memory.synced["x"].keys().collect::<Vec<_>>(), ["b"]);
        assert_eq!(memory.synced["y"]["a"].hash, "3");
    }

    #[test]
    fn a_memory_that_cannot_be_read_is_not_overwritten() {
        let path = std::env::temp_dir().join(format!("tk-publish-rota-{}.json", std::process::id()));
        std::fs::write(&path, "{\"synced\": a medias").unwrap();
        remember(Some(&path), "x", &[("a".into(), None)]);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"synced\": a medias");
        let _ = std::fs::remove_file(&path);
    }

    /// Cerrar a mitad de una subida espera al archivo en curso y no empieza más.
    #[test]
    fn closing_waits_for_the_file_being_sent() {
        let mut p = Publish::default();
        assert!(!p.hold_exit() && !p.take_exit());
        p.busy = Some(Busy::Sync);
        assert!(p.hold_exit() && p.cancel.load(Ordering::Relaxed));
        assert!(!p.take_exit());
        p.busy = None;
        assert!(p.take_exit() && !p.take_exit());
        // Insistir sale ya.
        p.busy = Some(Busy::Sync);
        assert!(p.hold_exit() && !p.hold_exit());
    }

    #[test]
    fn pointing_a_connection_elsewhere_forgets_what_was_synced() {
        let root = std::env::temp_dir();
        let one = Connection { id: "c".into(), host: "a".into(), ..Default::default() };
        let other = Connection { remote_dir: "/otra".into(), ..one.clone() };
        let renamed = Connection { name: "nuevo".into(), ..one.clone() };
        assert_ne!(connection_key(&root, &one), connection_key(&root, &other));
        assert_eq!(connection_key(&root, &one), connection_key(&root, &renamed));
    }
}
