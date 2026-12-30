//! Recuperar el trabajo tras un cierre inesperado (F03).
//!
//! Cada Temiktli abierto tiene su carpeta en `data_dir()/recovery/`, con un candado que el sistema
//! suelta cuando el proceso muere (un PID se reutiliza; el candado, no). Poco después de un cambio,
//! cada pestaña sin guardar se copia a un archivo suyo, desde un hilo y sustituyéndolo entero. Lo
//! guardado o descartado se quita, y la salida normal borra la carpeta. Al arrancar, lo que quedó en
//! carpetas sin dueño se ofrece en el menú `recovery`: recuperar nunca escribe en el archivo.

use crate::*;
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::sync::mpsc;
use std::time::{SystemTime, UNIX_EPOCH};

/// El nombre con el que el menú manda `Tool`, y el del menú.
pub(crate) const TOOL: &str = "recovery";
/// Cuánto se espera tras un cambio para copiarlo. Con lo que tarda la vista de código en mandar lo
/// tecleado (3 s como mucho), lo perdido no pasa de 5 s.
const DELAY: Duration = Duration::from_millis(1500);
/// Una carpeta sin copias y sin dueño se borra pasado este tiempo (puede estar naciendo).
const EMPTY_AGE: Duration = Duration::from_secs(60);

/// Una pestaña copiada.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub(crate) struct Entry {
    pub is_page: bool,
    pub path: Option<PathBuf>,
    pub root: Option<PathBuf>,
    pub name: String,
    pub encoding: String,
    #[serde(default)]
    pub bom: bool,
    pub eol: String,
    /// Largo y huella del archivo que se había leído o escrito (`DiskMark`).
    pub disk: Option<(u64, u64)>,
    #[serde(default)]
    pub saved_at: u64,
    pub text: String,
}

impl Entry {
    fn file_encoding(&self) -> FileEncoding {
        FileEncoding::from_parts(&self.encoding, self.bom).unwrap_or(FileEncoding::UTF8)
    }

    /// Lo que se escribiría al guardarla.
    fn bytes(&self) -> Option<Vec<u8>> {
        self.file_encoding().encode(&self.text).ok()
    }
}

/// Qué le pasó al archivo de una copia.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Same,
    Changed,
    Gone,
    Untitled,
    /// El archivo tiene justo lo copiado: no hay nada que recuperar.
    Saved,
}

fn mark_of(bytes: &[u8]) -> (u64, u64) {
    DiskMark::of(Path::new(""), bytes).parts()
}

fn state(entry: &Entry) -> State {
    let Some(path) = &entry.path else { return State::Untitled };
    match fs::read(path) {
        Ok(now) if entry.bytes().is_some_and(|b| b == now) => State::Saved,
        Ok(now) if entry.disk == Some(mark_of(&now)) => State::Same,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => State::Gone,
        _ => State::Changed,
    }
}

/// Escribe `entry` en `path` sin dejar nunca a medias lo que hubiera: a un temporal y, ya en disco,
/// encima.
fn write_entry(path: &Path, entry: &Entry) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    let mut file = File::create(&tmp)?;
    file.write_all(&serde_json::to_vec(entry)?)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&tmp, path)
}

/// El candado de la carpeta `dir`, si nadie lo tiene.
fn lock(dir: &Path) -> Option<File> {
    let file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(dir.join("lock")).ok()?;
    file.try_lock().ok()?;
    Some(file)
}

/// Quita la carpeta `dir` si no le queda nada que conservar. `held`: su candado.
fn remove_instance(dir: &Path, held: File) {
    let Ok(files) = fs::read_dir(dir) else { return };
    let files: Vec<PathBuf> = files.flatten().map(|f| f.path()).collect();
    if files.iter().any(|f| f.extension().is_some_and(|e| e == "json")) {
        return;
    }
    drop(held);
    for file in files {
        let _ = fs::remove_file(file);
    }
    let _ = fs::remove_dir(dir);
}

/// Una carpeta sin dueño con copias; mientras viva este valor, es nuestra.
pub(crate) struct Dead {
    dir: PathBuf,
    held: File,
    pub entries: Vec<(PathBuf, Entry)>,
}

impl Dead {
    fn discard(self) {
        for (file, _) in &self.entries {
            let _ = fs::remove_file(file);
        }
        remove_instance(&self.dir, self.held);
    }
}

/// Las carpetas de `root` sin dueño que tienen algo que recuperar, las más antiguas primero. Lo que
/// ya está guardado se borra; lo que no se entiende se deja.
pub(crate) fn scan(root: &Path, own: Option<&Path>) -> Vec<Dead> {
    let Ok(dirs) = fs::read_dir(root) else { return Vec::new() };
    let mut found = Vec::new();
    for dir in dirs.flatten().map(|d| d.path()) {
        if !dir.is_dir() || own == Some(dir.as_path()) {
            continue;
        }
        let Some(held) = lock(&dir) else { continue };
        let mut entries = Vec::new();
        let mut unreadable = false;
        for file in fs::read_dir(&dir).into_iter().flatten().flatten().map(|f| f.path()) {
            if file.extension().is_none_or(|e| e != "json") {
                continue;
            }
            match fs::read(&file).ok().and_then(|b| serde_json::from_slice::<Entry>(&b).ok()) {
                Some(entry) if state(&entry) == State::Saved => {
                    let _ = fs::remove_file(&file);
                }
                Some(entry) => entries.push((file, entry)),
                None => unreadable = true,
            }
        }
        if !entries.is_empty() {
            entries.sort_by_key(|(_, e)| (!e.is_page, e.saved_at));
            found.push(Dead { dir, held, entries });
        } else if !unreadable
            && fs::metadata(&dir).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > EMPTY_AGE)
        {
            remove_instance(&dir, held);
        }
    }
    found.sort_by_key(|d| d.entries.iter().map(|(_, e)| e.saved_at).min());
    found
}

enum Job {
    Put(PathBuf, Box<Entry>),
    Remove(PathBuf),
    /// Contesta cuando todo lo anterior está hecho.
    #[cfg(test)]
    Flush(mpsc::Sender<()>),
}

/// La carpeta de este Temiktli y el hilo que escribe en ella.
struct Instance {
    dir: PathBuf,
    held: File,
    jobs: mpsc::Sender<Job>,
    writer: std::thread::JoinHandle<()>,
}

impl Instance {
    fn create(root: &Path, failed: Arc<Mutex<Vec<PathBuf>>>) -> Option<Instance> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_nanos();
        let dir = root.join(format!("{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).ok()?;
        let held = lock(&dir)?;
        let (jobs, queue) = mpsc::channel::<Job>();
        let writer = std::thread::spawn(move || {
            for job in queue {
                match job {
                    Job::Put(path, entry) => {
                        if let Err(e) = write_entry(&path, &entry) {
                            eprintln!("no se pudo copiar el trabajo sin guardar: {e}");
                            failed.lock().expect("copias fallidas").push(path);
                        }
                    }
                    Job::Remove(path) => {
                        let _ = fs::remove_file(path);
                    }
                    #[cfg(test)]
                    Job::Flush(done) => {
                        let _ = done.send(());
                    }
                }
            }
        });
        Some(Instance { dir, held, jobs, writer })
    }

    /// Termina lo pendiente y suelta la carpeta, sin borrar nada.
    fn stop(self) -> (PathBuf, File) {
        drop(self.jobs);
        let _ = self.writer.join();
        (self.dir, self.held)
    }
}

#[derive(Default)]
pub(crate) struct Recovery {
    root: Option<PathBuf>,
    own: Option<Instance>,
    /// Por cada archivo de copia, la firma de lo último que se mandó escribir.
    written: HashMap<String, u64>,
    failed: Arc<Mutex<Vec<PathBuf>>>,
    /// No se pudo copiar algo; ya se dijo.
    broken: bool,
    warned: bool,
    due: Option<Instant>,
    /// Lo que dejaron otros y aún no se ha recuperado ni descartado.
    pending: Vec<Dead>,
    /// Lo que se está escribiendo en el lienzo y aún no es un cambio: página, versión de su
    /// documento y lo escrito.
    draft: Option<(PageId, u32, Draft)>,
    /// Lo que se está escribiendo en la vista de código y aún no se ha aplicado.
    typed: Option<Typed>,
}

#[derive(Clone, Debug, PartialEq, Hash)]
enum Draft {
    Text(NodeId, String),
    /// Con formato, en los bloques seguidos que se dicen.
    Rich(Vec<NodeId>, Vec<RichNode>),
}

struct Typed {
    tab: tabs::TabId,
    /// Lo que había debajo (la versión del documento o la firma del texto): si cambia, ya no vale.
    base: u64,
    text: String,
}

impl Recovery {
    /// `root`: la carpeta de las copias (`None`: sin carpeta de datos, no se copia nada).
    pub(crate) fn new(root: Option<PathBuf>) -> Recovery {
        Recovery { root, ..Recovery::default() }
    }

    /// Con lo que dejaron quienes ya no viven.
    pub(crate) fn start() -> Recovery {
        let mut recovery = Recovery::new(config::data_dir().map(|d| d.join("recovery")));
        recovery.pending = recovery.root.as_deref().map(|r| scan(r, None)).unwrap_or_default();
        recovery
    }

    pub(crate) fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Algo pudo cambiar: la copia se hará dentro de un momento (sin aplazar la ya prevista).
    pub(crate) fn note(&mut self, now: Instant) {
        self.due.get_or_insert(now + DELAY);
    }

    pub(crate) fn due(&self) -> Option<Instant> {
        self.due
    }

    fn file(&mut self, name: &str) -> Option<PathBuf> {
        if self.own.is_none() {
            self.own = Instance::create(self.root.as_deref()?, self.failed.clone());
        }
        Some(self.own.as_ref()?.dir.join(name))
    }

    fn has(&self, name: &str, sig: u64) -> bool {
        self.written.get(name) == Some(&sig)
    }

    /// Manda copiar `entry` en `name`, si no es lo mismo que ya se copió (`sig`).
    fn put(&mut self, name: &str, sig: u64, mut entry: Entry) -> bool {
        if self.has(name, sig) {
            return false;
        }
        let Some(path) = self.file(name) else {
            self.broken = true;
            return false;
        };
        entry.saved_at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let Some(own) = &self.own else { return false };
        let sent = own.jobs.send(Job::Put(path, Box::new(entry))).is_ok();
        if sent {
            self.written.insert(name.to_string(), sig);
        }
        sent
    }

    /// Quita las copias que no estén en `keep`: se guardaron o se cerraron.
    fn keep_only(&mut self, keep: &[String]) {
        let Some(own) = &self.own else { return };
        self.written.retain(|name, _| {
            let stays = keep.contains(name);
            if !stays {
                let _ = own.jobs.send(Job::Remove(own.dir.join(name)));
            }
            stays
        });
    }

    /// Lo que no se pudo escribir se vuelve a intentar.
    fn forget_failed(&mut self) {
        for path in self.failed.lock().expect("copias fallidas").drain(..) {
            self.broken = true;
            if let Some(name) = path.file_name() {
                self.written.remove(name.to_string_lossy().as_ref());
            }
        }
    }

    /// ¿Hay que decir que no se está copiando lo no guardado? Una vez por sesión.
    fn take_warning(&mut self) -> bool {
        let tell = self.broken && !self.warned;
        self.warned |= tell;
        tell
    }

    /// Salida normal: lo nuestro se borra. Lo de otros sin decidir se queda.
    pub(crate) fn shutdown(&mut self) {
        self.keep_only(&[]);
        if let Some(own) = self.own.take() {
            let (dir, held) = own.stop();
            remove_instance(&dir, held);
        }
    }

    #[cfg(test)]
    fn flush(&self) {
        let (done, wait) = mpsc::channel();
        if let Some(own) = &self.own {
            own.jobs.send(Job::Flush(done)).unwrap();
            wait.recv().unwrap();
        }
    }

    #[cfg(test)]
    fn dir(&self) -> Option<PathBuf> {
        self.own.as_ref().map(|o| o.dir.clone())
    }

    /// Como una muerte repentina: las copias quedan y el candado se suelta.
    #[cfg(test)]
    fn die(&mut self) {
        if let Some(own) = self.own.take() {
            own.stop();
        }
    }
}

/// El texto que se copia de `page`: el de la vista de código si está al día (así no se vuelve a
/// escribir el documento a cada pulsación), o el que se guardaría. Con `draft` (lo que se está
/// escribiendo en el lienzo), aplicado y revertido: la página queda como estaba.
fn page_text(page: &mut Page, draft: Option<&Draft>) -> String {
    if let Some(Draft::Rich(from, blocks)) = draft
        && let Ok(edit) = page.doc.with_rich_blocks(&page.doc.to_saved_html().html, from, blocks)
    {
        return edit.html;
    }
    if let Some(Draft::Text(id, text)) = draft
        && page.history.execute(&mut page.doc, Box::new(SetText::new(*id, text.clone()))).is_ok()
    {
        let saved = page.doc.to_saved_html();
        page.history.discard_last(&mut page.doc);
        if server_save_refusal(&page.doc, &saved).is_none() {
            return saved.html;
        }
    }
    if !page.code_dirty && !page.code_text.is_empty() {
        return page.code_text.clone();
    }
    page.doc.to_saved_html().html
}

fn eol_name(eol: Eol) -> &'static str {
    match eol {
        Eol::Lf => "lf",
        Eol::CrLf => "crlf",
        Eol::Cr => "cr",
    }
}

fn eol_named(name: &str) -> Eol {
    match name {
        "crlf" => Eol::CrLf,
        "cr" => Eol::Cr,
        _ => Eol::Lf,
    }
}

fn signature(what: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    what.hash(&mut hasher);
    hasher.finish()
}

fn page_file(id: PageId) -> String {
    format!("p{id}.json")
}

fn buf_file(key: &Path) -> String {
    format!("f{:016x}.json", signature(key))
}

impl App {
    /// Lo que se está escribiendo en el elemento `id` del lienzo (`EditDraft`).
    pub(crate) fn recovery_draft(&mut self, id: NodeId, text: String) {
        if self.page.doc.text(id).is_some() {
            self.recovery.draft = Some((self.page.id, self.page.doc_version, Draft::Text(id, text)));
        }
    }

    /// Lo mismo, con formato (`EditRichDraft`). Sin bloques, se dejó como estaba.
    pub(crate) fn recovery_rich_draft(&mut self, from: Vec<NodeId>, blocks: Vec<RichNode>) {
        self.recovery.draft = (!blocks.is_empty()).then_some((self.page.id, self.page.doc_version, Draft::Rich(from, blocks)));
    }

    /// El borrador del lienzo que aún vale para `page`: el documento no ha cambiado y es otro texto.
    fn draft_of(&self, page: &Page) -> Option<Draft> {
        let (id, version, draft) = self.recovery.draft.as_ref()?;
        let other = match draft {
            Draft::Text(node, text) => page.doc.text(*node).is_some_and(|now| now != *text),
            Draft::Rich(..) => true,
        };
        (*id == page.id && *version == page.doc_version && other).then(|| draft.clone())
    }

    /// Lo que se está escribiendo en la pestaña activa de la vista de código (`CodeDraft`).
    pub(crate) fn recovery_typed(&mut self, text: String) {
        let tab = self.active_tab_id();
        // Como al aplicarlo: el cuadro da `\n` en cada línea, y lo que ya había no es un cambio.
        self.recovery.typed = match &tab {
            tabs::TabId::Page(_) => {
                eol::from_view(&self.page.code_text, &text, self.page.doc_eol).map(|text| Typed { base: self.page.doc_version.into(), text, tab })
            }
            tabs::TabId::File(key) => self.find_buf(key).map(|i| Typed { base: signature(&self.text_files[i].text), text, tab: tab.clone() }),
        };
    }

    /// Lo escrito en la vista de código llegó para aplicarse: el borrador sobra.
    pub(crate) fn recovery_applied(&mut self) {
        self.recovery.typed = None;
    }

    fn typed_page(&self, page: &Page) -> Option<&str> {
        let typed = self.recovery.typed.as_ref()?;
        (typed.tab == tabs::TabId::Page(page.id) && typed.base == u64::from(page.doc_version)).then_some(typed.text.as_str())
    }

    fn typed_buf(&self, buf: &TextBuf) -> Option<&str> {
        let typed = self.recovery.typed.as_ref()?;
        let ours = matches!(&typed.tab, tabs::TabId::File(key) if *key == buf.key);
        (ours && typed.text != buf.text && typed.base == signature(&buf.text)).then_some(typed.text.as_str())
    }

    /// Los archivos de copia de las pestañas que tienen algo sin guardar.
    fn recovery_names(&self) -> Vec<String> {
        let pages = self.all_pages().filter(|p| !p.filler && (p.dirty || self.draft_of(p).is_some() || self.typed_page(p).is_some())).map(|p| page_file(p.id));
        pages.chain(self.text_files.iter().filter(|b| b.dirty() || self.typed_buf(b).is_some()).map(|b| buf_file(&b.key))).collect()
    }

    /// Tras cada orden: lo que se guardó o se cerró deja de estar copiado ya.
    pub(crate) fn recovery_prune(&mut self) {
        if !self.recovery.written.is_empty() {
            let keep = self.recovery_names();
            self.recovery.keep_only(&keep);
        }
    }

    /// Si toca, copia lo que cambió.
    pub(crate) fn recovery_tick(&mut self, now: Instant) {
        if self.recovery.due.is_none_or(|due| now < due) {
            return;
        }
        self.recovery.due = None;
        self.recovery.forget_failed();
        let retrying = self.recovery.broken;
        let mut sent = false;
        self.recovery_prune();
        let ids: Vec<PageId> = self.all_pages().filter(|p| !p.filler).map(|p| p.id).collect();
        for id in ids {
            let Some(page) = self.all_pages().find(|p| p.id == id) else { continue };
            let draft = self.draft_of(page);
            let typed = self.typed_page(page).map(str::to_string);
            if !page.dirty && draft.is_none() && typed.is_none() {
                continue;
            }
            let name = page_file(id);
            let sig = signature((page.doc_version, &page.path, page.encoding.name(), page.encoding.has_bom(), &draft, &typed));
            if self.recovery.has(&name, sig) {
                continue;
            }
            let page_name = page.name();
            let Some(page) = self.page_mut(id) else { continue };
            let text = match typed {
                Some(text) => text,
                None => page_text(page, draft.as_ref()),
            };
            let entry = Entry {
                is_page: true,
                path: page.path.as_deref().map(recent::plain),
                root: page.root.as_deref().map(recent::plain),
                name: page_name,
                encoding: page.encoding.name().to_string(),
                bom: page.encoding.has_bom(),
                eol: eol_name(eol::eol_or(&text, page.doc_eol)).to_string(),
                disk: page.disk.known.as_ref().map(DiskMark::parts),
                saved_at: 0,
                text,
            };
            sent |= self.recovery.put(&name, sig, entry);
        }
        let roots: Vec<PathBuf> = self.all_pages().filter(|p| !p.filler).filter_map(|p| p.root.clone()).collect();
        for i in 0..self.text_files.len() {
            let buf = &self.text_files[i];
            let typed = self.typed_buf(buf);
            if !buf.dirty() && typed.is_none() {
                continue;
            }
            let text = typed.unwrap_or(&buf.text);
            let name = buf_file(&buf.key);
            let sig = signature((text, &buf.abs, buf.encoding.name(), buf.encoding.has_bom(), eol_name(buf.eol)));
            if self.recovery.has(&name, sig) {
                continue;
            }
            let entry = Entry {
                is_page: false,
                path: Some(recent::plain(&buf.abs)),
                root: session_file_root(&buf.abs, &roots).as_deref().map(recent::plain),
                name: buf.rel.clone(),
                encoding: buf.encoding.name().to_string(),
                bom: buf.encoding.has_bom(),
                eol: eol_name(buf.eol).to_string(),
                disk: buf.disk.known.as_ref().map(DiskMark::parts),
                saved_at: 0,
                text: eol::tab_to_disk(&buf.raw, &buf.saved, text, buf.eol),
            };
            sent |= self.recovery.put(&name, sig, entry);
        }
        // Otra vuelta para saber si el hilo pudo escribirlo. Si ya había fallado, no: sin parar.
        if sent && !retrying {
            self.recovery.note(now);
        }
        if self.recovery.take_warning() {
            self.status = t("recovery.no_copy");
            self.status_seq += 1;
            self.push_state();
        }
    }

    /// La lista para el menú.
    pub(crate) fn recovery_list(&self) -> String {
        let items: Vec<_> = self
            .recovery
            .pending
            .iter()
            .flat_map(|d| &d.entries)
            .map(|(_, e)| {
                let note = match state(e) {
                    State::Changed => Some(t("recovery.changed")),
                    State::Gone => Some(t("recovery.gone")),
                    _ => None,
                };
                let folder = e.path.as_deref().and_then(Path::parent).map(|p| p.display().to_string());
                serde_json::json!({ "name": e.name, "folder": folder.unwrap_or_else(|| t("recovery.untitled")), "at": e.saved_at, "note": note })
            })
            .collect();
        serde_json::Value::from(items).to_string()
    }

    /// Lo que pide el menú: recuperar todo o descartarlo (la confirmación la pide él).
    pub(crate) fn recovery_msg(&mut self, msg: serde_json::Value) {
        self.close_menu();
        match msg.get("op").and_then(serde_json::Value::as_str) {
            Some("restore") => self.recovery_restore(),
            Some("discard") => {
                for dead in std::mem::take(&mut self.recovery.pending) {
                    dead.discard();
                }
                self.status = t("recovery.discarded");
            }
            _ => return,
        }
        if self.tabs.order().is_empty() && !self.page.dirty {
            self.open_menu(START_MENU.to_string(), 0.0);
        }
    }

    /// ¿Está ya su archivo abierto como página? La sesión reabre así las que una plantilla puso al
    /// día, que se copiaron como texto.
    fn open_as_page(&self, entry: &Entry) -> bool {
        entry.path.as_deref().is_some_and(|p| find_page(&self.open_pages(), &site::file_key(p)).is_some())
    }

    fn recovery_restore(&mut self) {
        let mut done = 0;
        let (mut changed, mut gone, mut failed) = (Vec::new(), Vec::new(), Vec::new());
        let mut last = None;
        let mut left = Vec::new();
        for mut dead in std::mem::take(&mut self.recovery.pending) {
            let mut kept = Vec::new();
            for (file, entry) in std::mem::take(&mut dead.entries) {
                let was = state(&entry);
                let result = if was == State::Saved {
                    Ok(None)
                } else if entry.is_page || self.open_as_page(&entry) {
                    self.restore_page(&entry, was).map(Some)
                } else {
                    self.restore_buf(&entry).map(Some)
                };
                match result {
                    Ok(tab) => {
                        self.adopt_copy(&file, tab.as_ref());
                        if let Some(tab) = tab {
                            done += 1;
                            match was {
                                State::Changed => changed.push(entry.name),
                                State::Gone => gone.push(entry.name),
                                _ => {}
                            }
                            last = Some(tab);
                        }
                    }
                    Err(why) => {
                        failed.push(format!("{}: {why}", entry.name));
                        kept.push((file, entry));
                    }
                }
            }
            dead.entries = kept;
            if dead.entries.is_empty() {
                remove_instance(&dead.dir, dead.held);
            } else {
                left.push(dead);
            }
        }
        self.recovery.pending = left;
        self.sync_overrides();
        self.refresh_files();
        // La página del lienzo pudo cambiar por debajo: se vuelve a enseñar entera.
        if !self.page.filler {
            self.enter_page();
        }
        self.refresh_canvas_css();
        self.sync_tab_row();
        if let Some(tab) = last {
            self.activate_tab(&tab);
        }
        let mut status = vec![t!("recovery.restored", n = done)];
        for (key, names) in [("recovery.changed_list", changed), ("recovery.gone_list", gone), ("recovery.failed", failed)] {
            if !names.is_empty() {
                status.push(t!(key, list = names.join(", ")));
            }
        }
        self.status = status.join(" ");
        self.recovery.note(Instant::now());
    }

    /// La copia recuperada pasa a ser la de la pestaña `tab` de este Temiktli (un solo cambio de
    /// nombre: en ningún momento se queda sin copia). Sin pestaña, ya no hace falta.
    fn adopt_copy(&mut self, file: &Path, tab: Option<&tabs::TabId>) {
        let name = match tab {
            Some(tabs::TabId::Page(id)) => page_file(*id),
            Some(tabs::TabId::File(key)) => buf_file(key),
            None => {
                let _ = fs::remove_file(file);
                return;
            }
        };
        if let Some(target) = self.recovery.file(&name)
            && fs::rename(file, target).is_ok()
        {
            // Firma que no es de nada: la próxima copia la sustituye.
            self.recovery.written.insert(name, 0);
        }
    }

    /// La página de `entry`, como pestaña con cambios sin guardar. No escribe en su archivo.
    fn restore_page(&mut self, entry: &Entry, was: State) -> Result<tabs::TabId, String> {
        let name = entry.path.as_deref().map_or_else(|| entry.name.clone(), |p| p.to_string_lossy().into_owned());
        let dialect = Dialect::of_path(&name);
        let doc = page_doc(&entry.text, dialect)?;
        let encoding = entry.file_encoding();
        let open = entry.path.as_deref().and_then(|p| find_page(&self.open_pages(), &site::file_key(p)));
        // Si ya tiene cambios, no se pisan: la copia va aparte, sin nombre.
        let taken = open.is_some_and(|id| self.all_pages().any(|p| p.id == id && p.dirty && p.doc.to_saved_html().html != entry.text));
        if let Some(id) = open.filter(|_| !taken) {
            let page = self.page_mut(id).ok_or_else(|| t!("status.cannot_open", path = name.clone()))?;
            install_doc(page, doc, &entry.text);
            recovered(page, entry, was, encoding);
            return Ok(tabs::TabId::Page(id));
        }
        let path = entry.path.clone().filter(|_| !taken);
        let mut page = match &path {
            Some(path) if path.is_file() => {
                let mut page = self.load_page(path, entry.root.clone())?;
                install_doc(&mut page, doc, &entry.text);
                page
            }
            _ => {
                let id = self.take_page_id();
                let root = path.as_deref().and_then(|p| pick_root(Some(p), entry.root.as_deref(), &self.recent));
                let mut page = Page::new(id, doc, path.clone(), root, encoding, eol_named(&entry.eol));
                if path.is_none() {
                    page.untitled = Some(self.tabs.untitled_name());
                }
                page
            }
        };
        recovered(&mut page, entry, if path.is_some() { was } else { State::Untitled }, encoding);
        let id = page.id;
        self.push_page(page);
        Ok(tabs::TabId::Page(id))
    }

    /// Como `restore_page`, para un archivo de texto.
    fn restore_buf(&mut self, entry: &Entry) -> Result<tabs::TabId, String> {
        let path = entry.path.as_deref().ok_or_else(|| t("status.revert_no_file"))?;
        let text = lf(&entry.text);
        let encoding = entry.file_encoding();
        let dir = path.parent().ok_or_else(|| t!("status.cannot_open", path = path.display()))?;
        let found = entry.root.as_deref().and_then(|root| Some((rel_within(root, path)?, root)));
        let i = if path.is_file() {
            let (rel, root) = found.or_else(|| Some((rel_within(dir, path)?, dir))).ok_or_else(|| t!("status.cannot_open", path = path.display()))?;
            self.status.clear();
            let i = self.load_buffer_in(root, &rel).ok_or_else(|| {
                if self.status.is_empty() { t!("status.cannot_open", path = path.display()) } else { self.status.clone() }
            })?;
            if self.text_files[i].dirty() && self.text_files[i].text != text {
                return Err(t("status.save_conflict"));
            }
            i
        } else {
            let rel = found.map_or_else(|| entry.name.clone(), |(rel, _)| rel);
            let key = site::file_key(path);
            match self.find_buf(&key) {
                Some(i) => i,
                None => {
                    self.text_files.push(new_text_buf(&rel, path.to_path_buf(), None, "", eol_named(&entry.eol)));
                    self.text_files.len() - 1
                }
            }
        };
        let was = state(entry);
        let buf = &mut self.text_files[i];
        buf.text = text;
        buf.encoding = encoding;
        match was {
            State::Changed => {
                if let Some(mark) = buf.disk.known.take() {
                    buf.disk.unaccepted(mark);
                }
            }
            State::Gone => buf.detached = true,
            _ => {}
        }
        Ok(tabs::TabId::File(buf.key.clone()))
    }
}

/// `page` ya tiene el texto de `entry`: queda con cambios. Si su archivo cambió después de la copia,
/// guardarla preguntará antes de pisarlo.
fn recovered(page: &mut Page, entry: &Entry, was: State, encoding: FileEncoding) {
    page.encoding = encoding;
    page.doc_eol = eol::eol_or(&entry.text, eol_named(&entry.eol));
    page.dirty = true;
    if was == State::Changed
        && let Some(path) = &page.path
        && let Ok(bytes) = fs::read(path)
    {
        page.disk.unaccepted(DiskMark::of(path, &bytes));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// `scan`, cuando tiene que haber algo. En Unix, un proceso que otra prueba esté arrancando a la
    /// vez hereda el candado hasta su `exec`, y por un instante la carpeta parece tener dueño.
    fn scan_dead(root: &Path) -> Vec<Dead> {
        for _ in 0..100 {
            let dead = scan(root, None);
            if !dead.is_empty() {
                return dead;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Vec::new()
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tk-recovery-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn entry(path: Option<PathBuf>, text: &str) -> Entry {
        Entry { is_page: true, path, name: "a.html".into(), encoding: "UTF-8".into(), eol: "lf".into(), text: text.into(), ..Entry::default() }
    }

    #[test]
    fn a_live_instance_is_left_alone_and_a_dead_one_is_offered() {
        let root = temp("live");
        let mut first = Recovery::new(Some(root.clone()));
        assert!(first.put("p1.json", 1, entry(None, "uno")));
        first.flush();
        let mut second = Recovery::new(Some(root.clone()));
        assert!(second.put("p1.json", 1, entry(None, "dos")));
        second.flush();
        assert!(scan(&root, None).is_empty(), "las dos viven: no se ofrece nada");
        // Muere la primera: sus archivos quedan y el candado se suelta.
        first.die();
        let dead = scan_dead(&root);
        assert_eq!(dead.len(), 1);
        assert_eq!(dead[0].entries[0].1.text, "uno");
        // Mientras alguien la tiene reclamada, nadie más la ve.
        assert!(scan(&root, None).is_empty());
        drop(dead);
        // La salida normal de la segunda borra lo suyo y no toca lo ajeno.
        second.shutdown();
        let dead = scan_dead(&root);
        assert_eq!(dead.iter().map(|d| d.entries[0].1.text.as_str()).collect::<Vec<_>>(), ["uno"]);
        for d in dead {
            d.discard();
        }
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0, "descartado, no queda nada");
    }

    #[test]
    fn an_unchanged_tab_is_not_written_again_and_a_saved_one_is_removed() {
        let root = temp("again");
        let mut r = Recovery::new(Some(root.clone()));
        assert!(r.put("p1.json", 7, entry(None, "uno")));
        assert!(!r.put("p1.json", 7, entry(None, "uno")), "lo mismo no se copia otra vez");
        assert!(r.put("p1.json", 8, entry(None, "dos")));
        r.keep_only(&[]);
        r.flush();
        r.die();
        assert!(scan(&root, None).is_empty(), "guardado o cerrado: fuera");
    }

    #[test]
    fn a_copy_that_cannot_be_made_is_told_once() {
        let root = temp("told");
        // Ni siquiera se puede crear la carpeta: hay un archivo en su sitio.
        fs::write(root.join("f"), "").unwrap();
        let mut r = Recovery::new(Some(root.join("f")));
        assert!(!r.put("p1.json", 1, entry(None, "uno")));
        assert!(r.take_warning() && !r.take_warning());
        // Falla al escribir, en el hilo.
        let mut r = Recovery::new(Some(root.clone()));
        assert!(r.put("no/existe.json", 1, entry(None, "uno")));
        assert!(!r.take_warning());
        r.flush();
        r.forget_failed();
        assert!(r.take_warning());
        r.shutdown();
    }

    #[test]
    fn a_half_written_copy_does_not_spoil_the_previous_one() {
        let root = temp("half");
        let mut r = Recovery::new(Some(root.clone()));
        r.put("p1.json", 1, entry(None, "bueno"));
        r.flush();
        let dir = r.dir().unwrap();
        r.die();
        // Lo que deja un proceso muerto a mitad de escribir, y un archivo que no se entiende.
        fs::write(dir.join("p1.tmp"), "{\"text\":\"med").unwrap();
        fs::write(dir.join("p2.json"), "{roto").unwrap();
        let dead = scan_dead(&root);
        assert_eq!(dead[0].entries.len(), 1);
        assert_eq!(dead[0].entries[0].1.text, "bueno");
        for d in dead {
            d.discard();
        }
        assert!(dir.join("p2.json").exists(), "lo que no se entiende no se borra");
    }

    #[test]
    fn the_copy_knows_what_happened_to_its_file() {
        let dir = temp("state");
        let path = dir.join("a.html");
        let original = b"<p>ni\xf1o</p>\r\n";
        fs::write(&path, original).unwrap();
        let mut e = entry(Some(path.clone()), "<p>niña</p>\r\n");
        e.encoding = "windows-1252".into();
        e.disk = Some(mark_of(original));
        assert_eq!(state(&e), State::Same);
        assert_eq!(e.bytes().unwrap(), b"<p>ni\xf1a</p>\r\n");
        fs::write(&path, b"otra cosa").unwrap();
        assert_eq!(state(&e), State::Changed);
        fs::write(&path, b"<p>ni\xf1a</p>\r\n").unwrap();
        assert_eq!(state(&e), State::Saved, "ya se guardó: no hay nada que recuperar");
        fs::remove_file(&path).unwrap();
        assert_eq!(state(&e), State::Gone);
        assert_eq!(state(&entry(None, "x")), State::Untitled);
    }

    #[test]
    fn what_is_being_typed_in_the_canvas_is_copied_without_touching_the_page() {
        let doc = Document::parse("<!DOCTYPE html>\n<html><body><p>uno</p></body></html>\n");
        let mut page = Page::new(1, doc, None, None, FileEncoding::UTF8, Eol::Lf);
        let p = page.doc.find_tag("p").unwrap();
        let before = page.doc.to_saved_html().html;
        let text = page_text(&mut page, Some(&Draft::Text(p, "uno y dos".into())));
        assert_eq!(text, before.replace("uno", "uno y dos"));
        assert_eq!(page.doc.to_saved_html().html, before);
        // Con su formato.
        let blocks = serde_json::from_value(serde_json::json!([{ "n": 1, "id": p, "tag": "p", "kids": ["uno ", { "n": 2, "tag": "strong", "kids": ["dos"] }] }])).unwrap();
        let text = page_text(&mut page, Some(&Draft::Rich(vec![p], blocks)));
        assert_eq!(text, before.replace("uno", "uno <strong>dos</strong>"));
        assert_eq!(page.doc.to_saved_html().html, before);
        assert!(!page.history.can_undo() && !page.dirty);
        // Con la vista de código al día, su texto es el del documento: no se vuelve a escribir.
        page.code_dirty = false;
        page.code_text = "<p>tal cual".into();
        assert_eq!(page_text(&mut page, None), "<p>tal cual");
    }

    #[test]
    fn saving_a_recovered_page_asks_before_overwriting_a_later_change() {
        let path = temp("later").join("a.html");
        fs::write(&path, "<p>de otro programa</p>").unwrap();
        let mut page = Page::new(1, Document::parse("<p>mio</p>"), Some(path.clone()), None, FileEncoding::UTF8, Eol::Lf);
        recovered(&mut page, &entry(Some(path.clone()), "<p>mio</p>"), State::Changed, FileEncoding::UTF8);
        assert!(page.dirty);
        assert!(matches!(crate::disk::before_save(&mut page.disk, &path, true), crate::disk::BeforeSave::Ask(_)));
    }
}
