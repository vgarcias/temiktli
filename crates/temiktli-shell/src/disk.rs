//! Los archivos abiertos frente al disco: qué se leyó de cada uno y si otro programa lo cambió.

use super::*;
use std::hash::{DefaultHasher, Hasher};
use std::io::ErrorKind;
use std::time::SystemTime;

/// La huella de un archivo: con la fecha y el tamaño se ve deprisa si pudo cambiar; con el
/// contenido, si de verdad cambió.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DiskMark {
    modified: Option<SystemTime>,
    len: u64,
    hash: u64,
}

impl DiskMark {
    /// La de `path`, recién leído o escrito con `bytes`.
    pub(crate) fn of(path: &Path, bytes: &[u8]) -> DiskMark {
        DiskMark::dated(modified(path), bytes)
    }

    fn dated(modified: Option<SystemTime>, bytes: &[u8]) -> DiskMark {
        let mut hasher = DefaultHasher::new();
        hasher.write(bytes);
        DiskMark { modified, len: bytes.len() as u64, hash: hasher.finish() }
    }

    /// Largo y huella del contenido, para apuntarlos fuera.
    pub(crate) fn parts(&self) -> (u64, u64) {
        (self.len, self.hash)
    }

    /// ¿Es el mismo contenido, aunque la fecha sea otra?
    pub(crate) fn same_content(&self, other: &DiskMark) -> bool {
        self.len == other.len && self.hash == other.hash
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Los bytes de `path` y su huella. La fecha se toma antes de leer: si el archivo cambia entre
/// medias, la próxima comprobación lo ve.
fn read_bytes(path: &Path) -> std::io::Result<(Vec<u8>, DiskMark)> {
    let date = modified(path);
    let bytes = std::fs::read(path)?;
    let mark = DiskMark::dated(date, &bytes);
    Ok((bytes, mark))
}

/// Como `encoding::read`, con la huella de los mismos bytes.
pub(crate) fn read(path: &Path) -> std::io::Result<(Option<(String, FileEncoding)>, DiskMark)> {
    let (bytes, mark) = read_bytes(path)?;
    Ok((encoding::decode(&path.to_string_lossy(), &bytes), mark))
}

/// Lo que una pestaña sabe de su archivo.
#[derive(Clone, Debug, Default)]
pub(crate) struct DiskState {
    /// Lo último que se leyó o se escribió. `None`: el archivo no existe.
    pub(crate) known: Option<DiskMark>,
    /// La versión de otro programa por la que ya se preguntó, sin que se aceptara ni se
    /// descartara: no se vuelve a preguntar por ella hasta que se guarde.
    pub(crate) asked: Option<DiskMark>,
    /// Lo que se sabe es de una versión de otro programa que se recargó, sin nada nuestro guardado
    /// después.
    reloaded: Option<DiskMark>,
}

/// Qué le pasó a un archivo desde la última vez que se leyó o se escribió.
#[derive(Debug)]
pub(crate) enum DiskChange {
    Same,
    Changed(DiskMark),
    Gone,
    /// No se pudo mirar: el motivo.
    Unreadable(String),
}

impl DiskState {
    /// Compara `path` con lo que se sabe de él. `deep`: también el contenido cuando la fecha y el
    /// tamaño coinciden (antes de guardar).
    pub(crate) fn check(&mut self, path: &Path, deep: bool) -> DiskChange {
        let missing = |known: &Option<DiskMark>| if known.is_some() { DiskChange::Gone } else { DiskChange::Same };
        let meta = match std::fs::metadata(path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == ErrorKind::NotFound => return missing(&self.known),
            Err(e) => return DiskChange::Unreadable(e.to_string()),
        };
        let looks_same = |k: &DiskMark| k.modified.is_some() && k.modified == meta.modified().ok() && k.len == meta.len();
        if !deep && self.known.as_ref().is_some_and(looks_same) {
            return DiskChange::Same;
        }
        match read_bytes(path) {
            Ok((_, mark)) if self.known.as_ref().is_some_and(|k| k.same_content(&mark)) => {
                self.known = Some(mark);
                DiskChange::Same
            }
            Ok((_, mark)) => DiskChange::Changed(mark),
            Err(e) if e.kind() == ErrorKind::NotFound => missing(&self.known),
            Err(e) => DiskChange::Unreadable(e.to_string()),
        }
    }

    /// El archivo tiene una versión, `mark`, que no es de la que parte lo de aquí: guardar la
    /// preguntará; volver a la ventana, no.
    pub(crate) fn unaccepted(&mut self, mark: DiskMark) {
        self.settle(None);
        self.asked = Some(mark);
    }

    /// ¿Se preguntó ya por la versión `mark`?
    pub(crate) fn is_asked(&self, mark: &DiskMark) -> bool {
        self.asked.as_ref().is_some_and(|a| a.same_content(mark))
    }

    /// Lo que hay en el disco es ya lo que se sabe: se leyó, se escribió o se decidió sobre ello.
    pub(crate) fn settle(&mut self, mark: Option<DiskMark>) {
        self.known = mark;
        self.asked = None;
        self.reloaded = None;
    }

    /// `settle` tras recargar la versión `mark`.
    fn settle_reloaded(&mut self, mark: DiskMark) {
        self.settle(Some(mark.clone()));
        self.reloaded = Some(mark);
    }

    /// Se deshizo la recarga: la pestaña vuelve a no tener lo del otro programa, así que guardarla
    /// pregunta. Volver a la ventana, no: se acaba de deshacer a propósito.
    pub(crate) fn reload_undone(&mut self) {
        if let Some(mark) = self.reloaded.take() {
            self.known = None;
            self.asked = Some(mark);
        }
    }

    /// Se rehízo la recarga que se había deshecho: la pestaña vuelve a tener lo de esa versión.
    pub(crate) fn reload_redone(&mut self) {
        if self.known.is_none() && let Some(mark) = self.asked.take() {
            self.settle_reloaded(mark);
        }
    }
}

/// Qué se hace con una pestaña cuyo archivo cambió otro programa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OnChange {
    /// Recargarla sin preguntar: no tiene nada propio que perder.
    Reload,
    Ask,
    /// El disco tiene justo lo de la pestaña: ya está guardado.
    Adopt,
    /// Ya se preguntó por esa versión, o no se pudo recargar.
    Nothing,
}

/// `dirty`: la pestaña tiene cambios propios. `same_text`: el disco tiene justo lo que ella.
/// `asked`: ya se preguntó por esa versión, o no se pudo recargar.
pub(crate) fn on_change(dirty: bool, same_text: bool, asked: bool) -> OnChange {
    match (dirty, same_text, asked) {
        (_, true, _) => OnChange::Adopt,
        (_, _, true) => OnChange::Nothing,
        (true, ..) => OnChange::Ask,
        (false, ..) => OnChange::Reload,
    }
}

/// Qué se hace antes de escribir una pestaña en su archivo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BeforeSave {
    Write,
    /// Cambió en el disco y la pestaña no tiene nada propio: se recarga en vez de escribirla.
    Reload,
    Ask(DiskMark),
    /// No se pudo mirar el archivo: el motivo.
    Refuse(String),
}

/// `dirty`: la pestaña tiene cambios propios.
pub(crate) fn before_save(state: &mut DiskState, path: &Path, dirty: bool) -> BeforeSave {
    match state.check(path, true) {
        DiskChange::Same | DiskChange::Gone => BeforeSave::Write,
        DiskChange::Changed(_) if !dirty => BeforeSave::Reload,
        DiskChange::Changed(mark) => BeforeSave::Ask(mark),
        DiskChange::Unreadable(why) => BeforeSave::Refuse(why),
    }
}

/// `before_save` de la pestaña `name`, con su pregunta: `Ok(true)`, escribirla; `Ok(false)`,
/// recargarla. Error: no se guarda, y por qué.
pub(crate) fn allow_save(state: &mut DiskState, path: &Path, dirty: bool, name: &str) -> Result<bool, String> {
    match before_save(state, path, dirty) {
        BeforeSave::Write => Ok(true),
        BeforeSave::Reload => Ok(false),
        BeforeSave::Refuse(why) => Err(why),
        BeforeSave::Ask(mark) => {
            if confirm(&t("dialog.overwrite_title"), t!("dialog.overwrite_text", file = name)) {
                return Ok(true);
            }
            // Al cerrarse la pregunta se vuelve a la ventana: que no salga la otra por lo mismo.
            state.asked = Some(mark);
            Err(t("status.save_conflict"))
        }
    }
}

/// ¿Tiene el archivo de `page`, con la huella `mark`, justo lo que se guardaría de ella?
fn page_is_on_disk(page: &Page, mark: &DiskMark) -> bool {
    let saved = page.doc.to_saved_html();
    // Si guardar escribiría el texto de antes, ese texto no es lo editado.
    server_save_refusal(&page.doc, &saved).is_none()
        && page.encoding.encode(&saved.html).is_ok_and(|bytes| DiskMark::dated(None, &bytes).same_content(mark))
}

/// Como `page_is_on_disk`, para un archivo de texto.
fn buf_is_on_disk(buf: &TextBuf, mark: &DiskMark) -> bool {
    tab_on_disk(buf).is_ok_and(|bytes| DiskMark::dated(None, &bytes).same_content(mark))
}

/// Lo que la comprobación cuenta en la barra: los nombres de las pestañas de cada caso.
#[derive(Default)]
struct DiskNews {
    reloaded: Vec<String>,
    kept: Vec<String>,
    gone: Vec<String>,
    failed: Vec<String>,
}

impl DiskNews {
    fn text(&self) -> String {
        [
            ("status.disk_gone", &self.gone),
            ("status.disk_reload_failed", &self.failed),
            ("status.disk_reloaded", &self.reloaded),
            ("status.disk_kept", &self.kept),
        ]
        .into_iter()
        .filter(|(_, names)| !names.is_empty())
        .map(|(key, names)| t!(key, list = names.join(", ")))
        .collect::<Vec<_>>()
        .join(" · ")
    }
}

impl App {
    /// Comprueba si otro programa cambió los archivos de las pestañas abiertas (o solo el de
    /// `only`). Las que no tienen cambios propios se recargan; por las demás se pregunta una sola
    /// vez, todas juntas. `true` si algo cambió.
    pub(crate) fn check_disk(&mut self, only: Option<&tabs::TabId>) -> bool {
        let open: Vec<tabs::TabId> = match only {
            Some(tab) => vec![tab.clone()],
            None => {
                let pages = self.all_pages().map(|p| tabs::TabId::Page(p.id));
                pages.chain(self.text_files.iter().map(|b| tabs::TabId::File(b.key.clone()))).collect()
            }
        };
        let (mut news, mut ask, mut adopted) = (DiskNews::default(), Vec::new(), false);
        for tab in open {
            let Some((name, dirty)) = self.tab_state(&tab) else { continue };
            let Some((path, state)) = self.disk_state(&tab) else { continue };
            let mark = match state.check(&path, false) {
                DiskChange::Same | DiskChange::Unreadable(_) => continue,
                DiskChange::Gone => {
                    self.keep_mine(&tab, None);
                    news.gone.push(name);
                    continue;
                }
                DiskChange::Changed(mark) => mark,
            };
            let asked = state.is_asked(&mark);
            match on_change(dirty, self.is_on_disk(&tab, &mark), asked) {
                OnChange::Nothing => {}
                OnChange::Adopt => {
                    self.adopt_disk(&tab, mark);
                    adopted = true;
                }
                OnChange::Reload => self.reload_noting(&tab, mark, name, &mut news),
                OnChange::Ask => ask.push((tab, mark, name)),
            }
        }
        if !ask.is_empty() {
            let list = ask.iter().map(|(_, _, name)| name.as_str()).collect::<Vec<_>>().join("\n");
            // Con la ventana como dueña, que queda bloqueada: lo que se escribiera detrás llegaría
            // después de recargar y pisaría lo recargado.
            let answer = MessageDialog::new()
                .set_parent(&*self.window)
                .set_level(MessageLevel::Warning)
                .set_title(t("dialog.disk_changed_title"))
                .set_description(t!("dialog.disk_changed_text", list = list))
                .set_buttons(MessageButtons::YesNo)
                .show();
            for (tab, mark, name) in ask {
                if answer == MessageDialogResult::Yes {
                    self.reload_noting(&tab, mark, name, &mut news);
                } else {
                    self.keep_mine(&tab, Some(mark));
                    news.kept.push(name);
                }
            }
        }
        let text = news.text();
        if text.is_empty() {
            return adopted;
        }
        self.status = text;
        true
    }

    /// El archivo de una pestaña y lo que se sabe de él. `None` si no tiene archivo.
    fn disk_state(&mut self, tab: &tabs::TabId) -> Option<(PathBuf, &mut DiskState)> {
        match tab {
            tabs::TabId::Page(id) => {
                let page = self.page_mut(*id).filter(|p| !p.filler)?;
                Some((page.path.clone()?, &mut page.disk))
            }
            tabs::TabId::File(key) => {
                let i = self.find_buf(key)?;
                let buf = &mut self.text_files[i];
                Some((buf.abs.clone(), &mut buf.disk))
            }
        }
    }

    fn is_on_disk(&self, tab: &tabs::TabId, mark: &DiskMark) -> bool {
        match tab {
            tabs::TabId::Page(id) => self.all_pages().find(|p| p.id == *id).is_some_and(|p| page_is_on_disk(p, mark)),
            tabs::TabId::File(key) => self.find_buf(key).is_some_and(|i| buf_is_on_disk(&self.text_files[i], mark)),
        }
    }

    /// La pestaña conserva lo suyo, que ya no es lo que hay en el disco (`mark`; `None`: el archivo
    /// no está): queda sin guardar, y guardarla no vuelve a preguntar por esa versión.
    fn keep_mine(&mut self, tab: &tabs::TabId, mark: Option<DiskMark>) {
        match tab {
            tabs::TabId::Page(id) => {
                if let Some(page) = self.page_mut(*id) {
                    page.dirty = true;
                    page.disk.settle(mark);
                }
            }
            tabs::TabId::File(key) => {
                if let Some(i) = self.find_buf(key) {
                    self.text_files[i].detached = true;
                    self.text_files[i].disk.settle(mark);
                }
            }
        }
    }

    /// El disco tiene justo lo de la pestaña: queda como recién guardada.
    fn adopt_disk(&mut self, tab: &tabs::TabId, mark: DiskMark) {
        match tab {
            tabs::TabId::Page(id) => {
                if let Some(page) = self.page_mut(*id) {
                    let html = page.doc.to_saved_html().html;
                    page.doc.rebase_source(&html);
                    page.dirty = false;
                    page.disk.settle(Some(mark));
                }
            }
            tabs::TabId::File(key) => {
                if let Some(i) = self.find_buf(key) {
                    mark_saved(&mut self.text_files[i], mark);
                }
            }
        }
    }

    /// Recarga la pestaña y lo apunta en `news`. Si no se puede, no se insiste con esa versión.
    fn reload_noting(&mut self, tab: &tabs::TabId, mark: DiskMark, name: String, news: &mut DiskNews) {
        match self.reload_tab(tab) {
            Ok(()) => news.reloaded.push(name),
            Err(why) => {
                if let Some((_, state)) = self.disk_state(tab) {
                    state.asked = Some(mark);
                }
                news.failed.push(format!("{name} ({})", why.trim_start_matches('⚠').trim()));
            }
        }
    }

    /// Vuelve a leer del disco la pestaña `tab`, como un paso que se deshace, y pone al día las
    /// vistas si se está viendo.
    pub(crate) fn reload_tab(&mut self, tab: &tabs::TabId) -> Result<(), String> {
        match tab {
            tabs::TabId::Page(id) if *id == self.page.id => self.reload_current(true),
            tabs::TabId::Page(id) => self.page_mut(*id).map_or(Ok(()), |page| reload_page(page).map(|_| ())),
            tabs::TabId::File(key) => {
                let Some(i) = self.find_buf(key) else { return Ok(()) };
                let edit = reload_buf(&mut self.text_files[i])?;
                if edit.before != edit.after {
                    // Sin vaciar lo que se podía rehacer: no es algo que haya hecho el usuario.
                    self.page.undo_log.push(Step::Text(edit));
                    self.tab_text_changed(i);
                }
                if self.active_file.as_deref() == Some(key) {
                    self.page.code_dirty = true;
                    self.page.code_force = true;
                }
                Ok(())
            }
        }
    }

    /// `reload_page` de `self.page`; `shown`: si es la del lienzo, que muestra lo nuevo.
    pub(crate) fn reload_current(&mut self, shown: bool) -> Result<(), String> {
        let patches = reload_page(&mut self.page)?;
        if shown {
            // `project` quita la selección al recargar el lienzo; la nueva ya vale.
            let selection = self.page.selection;
            // Otro programa pudo cambiar también sus estilos y sus imágenes: se carga todo otra vez.
            self.canvas_ready = false;
            self.project(&patches);
            self.page.selection = selection;
            self.highlight();
        }
        Ok(())
    }
}

/// El nombre en el Historial del paso de una recarga.
pub(crate) const RELOAD_STEP: &str = "step.reload_disk";

/// Vuelve a leer del disco la página `page`, como un paso de su deshacer, sin la vigilancia de la
/// plantilla: queda sin cambios y con la selección en la misma posición. No toca las vistas:
/// devuelve los parches. Error: el motivo, y la página no se tocó.
pub(crate) fn reload_page(page: &mut Page) -> Result<Vec<Patch>, String> {
    let path = page.path.clone().ok_or_else(|| t("status.revert_no_file"))?;
    let (text, encoding, mark) = read_page(&path)?;
    let dialect = page.doc.dialect();
    // Solo para rechazar lo que no se puede editar, antes de tocar nada.
    page_doc(&text, dialect)?;
    let key = page.selection.and_then(|id| page.doc.structural_key(id));
    let step = ReplaceDocument::new(&text, dialect).named(StepName::new(RELOAD_STEP));
    let patches = match execute_guarded(page, Box::new(step), Guard::Unlocked) {
        Ran::Done(patches) => patches,
        Ran::Failed(why) | Ran::Refused { why, .. } => return Err(why),
    };
    if patches.contains(&Patch::Reload) {
        page.selection = key.and_then(|k| page.doc.node_at_key(&k));
    }
    page.doc.rebase_source(&text);
    page.encoding = encoding;
    page.doc_eol = eol::eol_or(&text, page.doc_eol);
    page.dirty = false;
    page.code_force = true;
    page.disk.settle_reloaded(mark);
    Ok(patches)
}

/// Como `reload_page`, para el archivo de texto `buf`: devuelve el paso de deshacer, que apunta
/// quien llama.
pub(crate) fn reload_buf(buf: &mut TextBuf) -> Result<TextEdit, String> {
    let (text, encoding, mark) = read_page(&buf.abs)?;
    let (saved, eol) = from_disk(&text);
    let before = std::mem::replace(&mut buf.text, saved.clone());
    buf.saved = saved;
    buf.raw = text;
    buf.eol = eol;
    buf.encoding = encoding;
    buf.saved_encoding = encoding;
    buf.detached = false;
    buf.disk.settle_reloaded(mark);
    Ok(TextEdit { file: buf.key.clone(), before, after: buf.text.clone(), name: StepName::new(RELOAD_STEP) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File};

    fn file(name: &str, bytes: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tk-disk-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    fn known(path: &Path) -> DiskState {
        let mut state = DiskState::default();
        state.settle(Some(DiskMark::of(path, &fs::read(path).unwrap())));
        state
    }

    fn set_date(path: &Path, date: SystemTime) {
        File::options().write(true).open(path).unwrap().set_modified(date).unwrap();
    }

    fn date(path: &Path) -> SystemTime {
        fs::metadata(path).unwrap().modified().unwrap()
    }

    #[test]
    fn our_own_write_is_not_a_change() {
        let path = file("propia.css", b"uno");
        let mut state = known(&path);
        assert!(matches!(state.check(&path, false), DiskChange::Same));
        assert!(matches!(state.check(&path, true), DiskChange::Same));
    }

    #[test]
    fn a_new_date_with_the_same_bytes_is_not_a_change() {
        let path = file("fecha.css", b"uno");
        let mut state = known(&path);
        let later = date(&path) + Duration::from_secs(60);
        set_date(&path, later);
        assert!(matches!(state.check(&path, false), DiskChange::Same));
        assert_eq!(state.known.unwrap().modified, Some(later), "la próxima vez basta con la fecha");
    }

    #[test]
    fn other_content_is_a_change() {
        let path = file("otro.css", b"uno");
        let mut state = known(&path);
        fs::write(&path, b"otro").unwrap();
        let DiskChange::Changed(mark) = state.check(&path, false) else { panic!("no se vio el cambio") };
        assert!(mark.same_content(&DiskMark::of(&path, b"otro")));
        // Sin resolverlo, sigue cambiado.
        assert!(matches!(state.check(&path, false), DiskChange::Changed(_)));
    }

    #[test]
    fn same_size_and_date_is_only_seen_in_depth() {
        let path = file("igual.css", b"uno");
        let mut state = known(&path);
        let before = date(&path);
        fs::write(&path, b"dos").unwrap();
        set_date(&path, before);
        assert!(matches!(state.check(&path, false), DiskChange::Same));
        assert!(matches!(state.check(&path, true), DiskChange::Changed(_)));
    }

    #[test]
    fn a_missing_file_is_gone_once() {
        let path = file("borrado.css", b"uno");
        let mut state = known(&path);
        fs::remove_file(&path).unwrap();
        assert!(matches!(state.check(&path, false), DiskChange::Gone));
        state.settle(None);
        assert!(matches!(state.check(&path, false), DiskChange::Same));
        fs::write(&path, b"uno").unwrap();
        assert!(matches!(state.check(&path, false), DiskChange::Changed(_)));
    }

    #[test]
    fn a_folder_in_its_place_is_unreadable() {
        let path = file("carpeta.css", b"uno");
        let mut state = known(&path);
        fs::remove_file(&path).unwrap();
        fs::create_dir_all(&path).unwrap();
        assert!(matches!(state.check(&path, true), DiskChange::Unreadable(_)));
        fs::remove_dir(&path).unwrap();
    }

    #[test]
    fn a_version_already_asked_about_is_remembered() {
        let path = file("preguntado.css", b"uno");
        let (one, two) = (DiskMark::of(&path, b"uno"), DiskMark::of(&path, b"dos"));
        let mut state = DiskState { known: None, asked: Some(one.clone()), reloaded: None };
        assert!(state.is_asked(&one) && !state.is_asked(&two));
        state.settle(Some(two));
        assert!(!state.is_asked(&one), "resuelto, no queda nada preguntado");
    }

    #[test]
    fn what_to_do_with_a_changed_file() {
        // (con cambios propios, el disco tiene justo lo de la pestaña, ya se preguntó)
        for asked in [false, true] {
            assert_eq!(on_change(true, true, asked), OnChange::Adopt);
            assert_eq!(on_change(false, true, asked), OnChange::Adopt);
        }
        assert_eq!(on_change(false, false, false), OnChange::Reload);
        assert_eq!(on_change(true, false, false), OnChange::Ask);
        assert_eq!(on_change(true, false, true), OnChange::Nothing);
        assert_eq!(on_change(false, false, true), OnChange::Nothing, "no se pudo recargar: no se insiste");
    }

    #[test]
    fn saving_over_a_changed_file_asks_first() {
        let path = file("guardar.css", b"uno");
        let mut state = known(&path);
        assert_eq!(before_save(&mut state, &path, true), BeforeSave::Write);
        // El mismo tamaño y la misma fecha: se ve igual.
        let before = date(&path);
        fs::write(&path, b"dos").unwrap();
        set_date(&path, before);
        let BeforeSave::Ask(mark) = before_save(&mut state, &path, true) else { panic!("no preguntó") };
        assert_eq!(before_save(&mut state, &path, false), BeforeSave::Reload, "sin cambios propios no hay nada que escribir");
        // Cancelado: guardar otra vez vuelve a preguntar.
        state.asked = Some(mark.clone());
        assert_eq!(before_save(&mut state, &path, true), BeforeSave::Ask(mark.clone()));
        // «Conservar lo mío» ya decidió sobre esa versión, no sobre la siguiente.
        state.settle(Some(mark));
        assert_eq!(before_save(&mut state, &path, true), BeforeSave::Write);
        fs::write(&path, b"tres").unwrap();
        assert!(matches!(before_save(&mut state, &path, true), BeforeSave::Ask(_)));
        // Borrado: guardar lo vuelve a crear. Una carpeta en su lugar: no.
        fs::remove_file(&path).unwrap();
        assert_eq!(before_save(&mut state, &path, true), BeforeSave::Write);
        fs::create_dir_all(&path).unwrap();
        assert!(matches!(before_save(&mut state, &path, true), BeforeSave::Refuse(_)));
        fs::remove_dir(&path).unwrap();
    }

    #[test]
    fn an_undone_reload_does_not_allow_overwriting() {
        // Se recargó sola lo de otro programa y se deshizo: guardar lo pisaría, así que pregunta.
        let (mut page, path) = page("deshecha.html", b"<h1>uno</h1>");
        fs::write(&path, b"<h1>suyo</h1>").unwrap();
        reload_page(&mut page).unwrap();
        page.disk.reload_undone();
        let DiskChange::Changed(mark) = page.disk.check(&path, false) else { panic!("ya no se ve el cambio") };
        assert!(page.disk.is_asked(&mark), "al volver a la ventana no se pregunta por lo que se acaba de deshacer");
        assert!(matches!(before_save(&mut page.disk, &path, true), BeforeSave::Ask(_)));
        // Igual en una hoja.
        let path = file("deshecha.css", b"uno");
        let mut buf = crate::tests::tab_from_disk(&path);
        fs::write(&path, b"suyo").unwrap();
        reload_buf(&mut buf).unwrap();
        buf.disk.reload_undone();
        assert!(matches!(before_save(&mut buf.disk, &path, true), BeforeSave::Ask(_)));
    }

    #[test]
    fn a_redone_reload_saves_without_asking() {
        let (mut page, path) = page("rehecha.html", b"<h1>uno</h1>");
        fs::write(&path, b"<h1>suyo</h1>").unwrap();
        reload_page(&mut page).unwrap();
        page.disk.reload_undone();
        page.disk.reload_redone();
        assert_eq!(before_save(&mut page.disk, &path, true), BeforeSave::Write);
        page.disk.reload_undone();
        assert!(matches!(before_save(&mut page.disk, &path, true), BeforeSave::Ask(_)), "y se puede volver a deshacer");
        // Rehacer cuando lo del disco es nuestro no cambia nada.
        page.disk.settle(None);
        page.disk.reload_redone();
        assert!(page.disk.known.is_none());
    }

    #[test]
    fn undoing_past_a_save_of_ours_does_not_ask() {
        // Recargada, editada y guardada: lo que hay en el disco es nuestro.
        let path = file("guardada.css", b"uno");
        let mut buf = crate::tests::tab_from_disk(&path);
        fs::write(&path, b"suyo").unwrap();
        reload_buf(&mut buf).unwrap();
        fs::write(&path, b"mio").unwrap();
        buf.disk.settle(Some(DiskMark::of(&path, b"mio")));
        buf.disk.reload_undone();
        assert_eq!(before_save(&mut buf.disk, &path, true), BeforeSave::Write);
    }

    #[test]
    fn a_tab_knows_when_the_disk_has_its_text() {
        let (mut page, path) = page("mismo.html", b"<h1>uno</h1>");
        let on_disk = |bytes: &[u8]| DiskMark::of(&path, bytes);
        assert!(page_is_on_disk(&page, &on_disk(b"<h1>uno</h1>")));
        assert!(!page_is_on_disk(&page, &on_disk(b"<h1>dos</h1>")));
        let h1 = page.doc.find_tag("h1").unwrap();
        execute_guarded(&mut page, Box::new(SetText::new(h1, "dos".into())), Guard::Design);
        assert!(page_is_on_disk(&page, &on_disk(b"<h1>dos</h1>")));
    }

    /// La página del archivo `name`, abierta con `bytes`, y su ruta.
    fn page(name: &str, bytes: &[u8]) -> (Page, PathBuf) {
        let path = file(name, bytes);
        let (text, encoding, mark) = read_page(&path).unwrap();
        let mut page = Page::new(1, page_doc(&text, Dialect::of_path(name)).unwrap(), Some(path.clone()), None, encoding, Eol::Lf);
        page.disk.settle(Some(mark));
        (page, path)
    }

    fn html(page: &Page) -> String {
        page.doc.to_saved_html().html
    }

    #[test]
    fn a_reloaded_page_is_clean_and_undoable() {
        for name in ["recarga.html", "recarga.aspx"] {
            let (mut page, path) = page(name, b"<h1>uno</h1>\r\n");
            fs::write(&path, "<h1 class=x>dos</h1>\r\n<p>más</p>\r\n").unwrap();
            reload_page(&mut page).unwrap();
            assert_eq!(html(&page), "<h1 class=x>dos</h1>\r\n<p>más</p>\r\n", "{name}");
            assert!(!page.dirty && matches!(page.undo_log[..], [Step::Doc]), "{name}");
            assert!(matches!(page.disk.check(&path, true), DiskChange::Same), "{name}");
            page.history.undo(&mut page.doc).unwrap();
            assert_eq!(html(&page), "<h1>uno</h1>\r\n", "{name}");
        }
    }

    #[test]
    fn a_reload_keeps_the_unsaved_text_one_undo_away() {
        let (mut page, path) = page("pendiente.html", b"<h1>uno</h1>");
        let h1 = page.doc.find_tag("h1").unwrap();
        execute_guarded(&mut page, Box::new(SetText::new(h1, "mio".into())), Guard::Design);
        assert!(page.dirty);
        fs::write(&path, "<h1>suyo</h1>").unwrap();
        reload_page(&mut page).unwrap();
        assert!(!page.dirty);
        page.history.undo(&mut page.doc).unwrap();
        assert_eq!(html(&page), "<h1>mio</h1>");
    }

    #[test]
    fn a_reloaded_page_takes_the_new_encoding() {
        let (mut page, path) = page("codif.html", "<h1>Año</h1>".as_bytes());
        fs::write(&path, b"<h1>A\xf1o</h1>").unwrap();
        reload_page(&mut page).unwrap();
        assert_eq!(page.encoding.name(), "windows-1252");
        assert_eq!(page.encoding.encode(&html(&page)).unwrap(), b"<h1>A\xf1o</h1>");
    }

    #[test]
    fn a_reloaded_template_instance_is_not_refused() {
        let (mut page, path) = page("instancia.html", crate::tests::INSTANCE.as_bytes());
        let new = crate::tests::INSTANCE.replace("<footer>Pie común", "<footer>Pie nuevo");
        fs::write(&path, &new).unwrap();
        reload_page(&mut page).unwrap();
        assert_eq!(html(&page), new);
    }

    #[test]
    fn an_unreadable_version_leaves_the_tab_alone() {
        let (mut page, path) = page("ilegible.html", b"<h1>uno</h1>");
        let mut buf = crate::tests::tab_from_disk(&path);
        let before = page.disk.known.clone();
        fs::write(&path, b"\x89PNG\0").unwrap();
        assert_eq!(reload_page(&mut page).unwrap_err(), t("status.file_unknown_encoding"));
        assert!(reload_buf(&mut buf).is_err());
        assert_eq!((html(&page).as_str(), page.dirty, page.disk.known), ("<h1>uno</h1>", false, before.clone()));
        assert_eq!((buf.text.as_str(), buf.dirty(), buf.disk.known), ("<h1>uno</h1>", false, before));
    }

    #[test]
    fn a_reloaded_file_is_clean_and_keeps_its_eol() {
        let path = file("recarga.css", b"uno\n");
        let mut buf = crate::tests::tab_from_disk(&path);
        buf.text.push_str("mio\n");
        buf.detached = true;
        fs::write(&path, b"dos\r\ntres\r\n").unwrap();
        let edit = reload_buf(&mut buf).unwrap();
        assert!(!buf.dirty());
        assert_eq!(tab_on_disk(&buf).unwrap(), b"dos\r\ntres\r\n");
        assert_eq!((edit.before.as_str(), edit.after.as_str()), ("uno\nmio\n", "dos\ntres\n"));
        assert_eq!(edit.file, buf.key);
        assert!(matches!(buf.disk.check(&path, true), DiskChange::Same));
    }

    #[test]
    fn reading_gives_the_mark_of_what_was_read() {
        let path = file("leido.css", b"/* ni\xf1o */");
        let (read, mark) = read(&path).unwrap();
        assert_eq!(read.unwrap().0, "/* niño */");
        assert_eq!(mark, DiskMark::of(&path, b"/* ni\xf1o */"));
    }
}
