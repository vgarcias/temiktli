//! Guardar: la pestaña activa, todas, cada página en su archivo con su copia del original, y las
//! preguntas por los cambios pendientes al cerrar o salir.

use super::*;

/// Mensaje de la barra de estado tras guardar: avisa si el archivo se reformateó entero.
/// Si se acaba de guardar una copia del original (`kept`), dice dónde quedó: en la carpeta de
/// copias o, si no pudo ser, con qué nombre al lado del archivo.
pub(crate) fn save_status(target: &Path, kept: Option<&backups::Kept>, mode: &SaveMode) -> String {
    let mut msg = t!("status.saved", path = target.display());
    match mode {
        SaveMode::Preserved => msg.push_str(&t("status.saved_preserved")),
        SaveMode::Normalized(why) => msg.push_str(&t!("status.saved_normalized", why = why)),
    }
    msg.push_str(&kept_note(kept));
    msg
}

/// Lo que el aviso de guardado dice de la copia del original: dónde quedó, si se hizo una.
fn kept_note(kept: Option<&backups::Kept>) -> String {
    match kept {
        Some(backups::Kept::Stored(_)) => t("status.saved_backup"),
        Some(backups::Kept::Beside(bak)) => {
            bak.file_name().map(|name| t!("status.saved_backup_beside", name = name.to_string_lossy())).unwrap_or_default()
        }
        None => String::new(),
    }
}

/// Nota para la barra de estado con las copias que se quedaron al lado de su archivo (la
/// reserva cuando la carpeta de copias no pudo recibirlas). Vacía si no hay ninguna.
pub(crate) fn beside_note(kept: &[backups::Kept]) -> String {
    let names: Vec<String> = kept
        .iter()
        .filter_map(|k| match k {
            backups::Kept::Beside(bak) => bak.file_name().map(|n| n.to_string_lossy().into_owned()),
            backups::Kept::Stored(_) => None,
        })
        .collect();
    if names.is_empty() {
        return String::new();
    }
    t!("status.saved_backup_beside", name = names.join(", "))
}

/// La carpeta de copias: `backups`, en la carpeta de datos de Temiktli (junto al programa en
/// modo portable). `None` si el sistema no da una carpeta de datos.
pub(crate) fn backup_store() -> Option<PathBuf> {
    config::data_dir().map(|dir| dir.join("backups"))
}

/// Por qué no se puede guardar un texto en `encoding`: el carácter que no existe en ella.
pub(crate) fn unencodable_text(e: Unencodable, encoding: FileEncoding) -> String {
    t!("status.unencodable", char = e.ch, line = e.line, encoding = encoding.name())
}

/// Lo que el aviso de guardado dice si `text`, del archivo `path`, declara otra codificación que la
/// suya (`encoding`).
fn mismatch_note(path: &Path, text: &str, encoding: FileEncoding) -> String {
    match encoding.declared_mismatch(&path.to_string_lossy(), text) {
        Some(declared) => t!("status.declared_mismatch", declared = declared, encoding = encoding.name()),
        None => String::new(),
    }
}

/// El texto de la pestaña `tab` como se escribe en su archivo: su fin de línea y su codificación.
pub(crate) fn tab_on_disk(tab: &TextBuf) -> Result<Vec<u8>, Unencodable> {
    tab.encoding.encode(&eol::tab_to_disk(&tab.raw, &tab.saved, &tab.text, tab.eol))
}

/// Escribe el búfer `tab` en su archivo, con la copia de su original en `store` (la primera vez),
/// el fin de línea y la codificación que tenía; lo escrito pasa a ser lo guardado. Devuelve la copia
/// hecha. Si algo no cabe en la codificación no toca nada, ni hace la copia.
fn write_buf(tab: &mut TextBuf, store: Option<&Path>) -> Result<Option<backups::Kept>, String> {
    let bytes = tab_on_disk(tab).map_err(|e| unencodable_text(e, tab.encoding))?;
    let kept = backups::keep_original(store, &tab.abs)?;
    std::fs::write(&tab.abs, &bytes).map_err(|e| e.to_string())?;
    let mark = DiskMark::of(&tab.abs, &bytes);
    mark_saved(tab, mark);
    Ok(kept)
}

/// El archivo de `tab` tiene ya su texto, con la huella `mark`: es lo guardado.
pub(crate) fn mark_saved(tab: &mut TextBuf, mark: DiskMark) {
    tab.raw = eol::tab_to_disk(&tab.raw, &tab.saved, &tab.text, tab.eol);
    tab.saved = tab.text.clone();
    tab.saved_encoding = tab.encoding;
    tab.detached = false;
    tab.disk.settle(Some(mark));
}

/// Si guardar `saved` (el `to_saved_html()` de `doc`) escribiría el texto anterior de una
/// página de servidor en lugar de lo editado, el aviso que lo explica: entonces no se guarda.
pub(crate) fn server_save_refusal(doc: &Document, saved: &SavedHtml) -> Option<String> {
    match &saved.mode {
        SaveMode::Normalized(why) if doc.is_server() => Some(t!("status.server_save_refused", why = why)),
        _ => None,
    }
}

/// La próxima pestaña que guarda «Guardar todo» de las que tienen cambios (`dirty`), sin las ya
/// intentadas (`tried`). Primero lo que pone al día otras páginas, por orden (`depth`, ver
/// `save_rank`): los elementos de biblioteca y las plantillas; luego las demás páginas, y al final
/// los archivos.
fn next_to_save(dirty: Vec<tabs::TabId>, tried: &[tabs::TabId], depth: impl Fn(PageId) -> Option<usize>) -> Option<tabs::TabId> {
    dirty.into_iter().filter(|tab| !tried.contains(tab)).min_by_key(|tab| match tab {
        tabs::TabId::Page(id) => depth(*id).map_or((1, 0), |depth| (0, depth)),
        tabs::TabId::File(_) => (2, 0),
    })
}

/// El turno de guardado de la página `id` si al guardarla se ponen al día otras: los elementos de
/// biblioteca, que también cambian plantillas, y después cada plantilla tras aquella con la que se
/// hizo. `None` en las demás.
fn save_rank(pages: &[&Page], id: PageId) -> Option<usize> {
    if pages.iter().any(|p| p.id == id && p.path.as_deref().is_some_and(is_library_item)) {
        return Some(0);
    }
    template_depth(pages, id).map(|depth| depth + 1)
}

/// De cuántas plantillas abiertas en `pages` desciende la plantilla `id`: 0 si no se hizo con otra
/// (o esa no está abierta). `None` si no es una plantilla. Una cadena que vuelve sobre sí misma se
/// corta.
fn template_depth(pages: &[&Page], id: PageId) -> Option<usize> {
    let mut page = *pages.iter().find(|p| p.id == id && is_template_page(p))?;
    let mut depth = 0;
    while depth < pages.len() {
        let parent = template::template_of(&page.doc.to_saved_html().html)
            .and_then(|rel| site::resolve_in_root(page.root.as_deref()?, rel.trim_start_matches('/')))
            .map(|abs| site::file_key(&abs))
            .and_then(|key| pages.iter().find(|p| p.path.as_deref().is_some_and(|path| site::file_key(path) == key)));
        let Some(parent) = parent else { break };
        page = parent;
        depth += 1;
    }
    Some(depth)
}

/// Lo que el aviso de un guardado de varios archivos añade si algunos (`names`) declaran otra
/// codificación que la suya.
fn mismatch_list(names: &[String]) -> String {
    if names.is_empty() { String::new() } else { t!("status.declared_mismatch_many", list = names.join(", ")) }
}

/// «Guardado todo»: sin nada guardado, que no había nada; con uno, su propio aviso; si no, cuántos, y
/// cuáles declaran otra codificación que la suya (`mismatched`).
fn saved_all_status(mut saved: Vec<String>, mismatched: &[String]) -> String {
    match saved.len() {
        0 => t("status.nothing_to_save"),
        1 => saved.remove(0),
        n => t!("status.saved_all", n = n) + &mismatch_list(mismatched),
    }
}

/// La pregunta de salir con cambios, según las pestañas que los tienen (`dirty`, sus nombres):
/// ninguna, no se pregunta; una, se la nombra; varias, se dice cuántas.
fn unsaved_prompt(dirty: &[String]) -> Option<String> {
    match dirty {
        [] => None,
        [one] => Some(t!("dialog.unsaved_text", file = one)),
        many => Some(t!("dialog.unsaved_many_text", count = many.len())),
    }
}

/// ¿Puede «Guardar como» escribir en `target`? No si es el archivo de otra pestaña abierta
/// (`open`, sus rutas), por cualquier camino (`site::file_key`): habría dos copias del mismo archivo.
fn save_as_target_is_free(target: &Path, open: &[PathBuf]) -> bool {
    let key = site::file_key(target);
    !open.iter().any(|p| site::file_key(p) == key)
}

/// El nombre de archivo que propone «Guardar como»: el que tiene o, sin ruta, el de un archivo
/// nuevo («Sin título N» es solo para mostrar).
fn proposed_file_name(path: Option<&Path>) -> String {
    path.and_then(Path::file_name).map_or_else(|| t("app.new_file_name"), |n| n.to_string_lossy().into_owned())
}

/// Lo que dice la lista de lo que no se guardó de una pestaña: su nombre y, si lo hay, el motivo
/// (el aviso que dejó, sin su ⚠). Sin motivo es que se canceló su «Guardar como».
fn unsaved_entry(name: &str, reason: &str) -> String {
    let reason = reason.trim_start_matches('⚠').trim();
    if reason.is_empty() { name.to_string() } else { format!("{name} ({reason})") }
}

impl App {
    /// ¿Hay algo sin guardar, en alguna página abierta o en algún archivo abierto? La página de
    /// relleno no cuenta: en cuanto se edita deja de serlo.
    pub(crate) fn any_dirty(&self) -> bool {
        self.all_pages().any(|p| p.dirty && !p.filler)
            || self.text_files.iter().any(TextBuf::dirty)
    }

    /// `true` si la pestaña `tab` se puede cerrar: no tiene cambios, se guardaron («Sí») o se
    /// descartan a propósito («No»). «Cancelar», o un guardado que no se hizo, la dejan abierta.
    pub(crate) fn confirm_close_tab(&mut self, tab: &tabs::TabId) -> bool {
        let Some((name, true)) = self.tab_state(tab) else { return true };
        let answer = MessageDialog::new()
            .set_level(MessageLevel::Warning)
            .set_title(t("dialog.unsaved_title"))
            .set_description(t!("dialog.close_unsaved_text", file = name))
            .set_buttons(MessageButtons::YesNoCancel)
            .show();
        match answer {
            MessageDialogResult::Yes => self.save_tab(tab, false),
            MessageDialogResult::No => true,
            _ => false,
        }
    }

    /// Las pestañas con cambios sin guardar: las páginas (la de relleno no cuenta) y después los
    /// archivos. Son lo mismo que mira `any_dirty`.
    pub(crate) fn dirty_tabs(&self) -> Vec<tabs::TabId> {
        self.all_pages()
            .filter(|p| p.dirty && !p.filler)
            .map(|p| tabs::TabId::Page(p.id))
            .chain(self.text_files.iter().filter(|b| b.dirty()).map(|b| tabs::TabId::File(b.key.clone())))
            .collect()
    }

    /// Guarda una pestaña (Ctrl+S, la activa): una página, la del lienzo o una inactiva (`as_new`:
    /// «Guardar como»), o el archivo de un búfer. Solo esa pestaña. `false` si no se guardó (falló,
    /// no se debía o se canceló su «Guardar como»), con el motivo en la barra.
    pub(crate) fn save_tab(&mut self, tab: &tabs::TabId, as_new: bool) -> bool {
        match tab {
            tabs::TabId::File(key) => self.save_file(key),
            tabs::TabId::Page(id) if *id == self.page.id => self.save_page(as_new, true),
            tabs::TabId::Page(id) => {
                let version = self.page.doc_version;
                let saved = self.with_inactive_page(*id, |app| app.save_page(as_new, false)).unwrap_or(false);
                // Una plantilla guardada inactiva pudo poner al día la página del lienzo.
                if self.page.doc_version != version {
                    self.sync_shared();
                    self.reload_canvas();
                }
                // Pudo crear un archivo en el sitio de la página del lienzo.
                self.refresh_files();
                saved
            }
        }
    }

    /// Guarda la página de `self.page` en su ruta o, sin ruta o con `as_new`, donde se elija.
    /// `shown`: si es la del lienzo; si no (`with_inactive_page`), las vistas no se tocan.
    pub(crate) fn save_page(&mut self, as_new: bool, shown: bool) -> bool {
        // Antes de preguntar dónde: si no se va a guardar, el diálogo sobra.
        let saved = self.page.doc.to_saved_html();
        if self.server_save_refused(&saved) {
            return false;
        }
        if !as_new && let Some(path) = self.page.path.clone() {
            let name = self.page.name();
            match disk::allow_save(&mut self.page.disk, &path, self.page.dirty, &name) {
                Ok(true) => {}
                Ok(false) => return self.reloaded_instead(name, |app| app.reload_current(shown)),
                Err(why) => {
                    self.status = t!("status.save_failed", error = why);
                    return false;
                }
            }
        }
        let target = match (&self.page.path, as_new) {
            (Some(p), false) => p.clone(),
            _ => {
                // El título dice qué página se guarda: con Guardar todo puede no ser la del lienzo.
                let mut dialog = FileDialog::new()
                    .set_title(t!("dialog.save_page_title", name = self.page.name()))
                    .add_filter("HTML", &PAGE_FILTER)
                    .set_file_name(proposed_file_name(self.page.path.as_deref()));
                if let Some(dir) = self.page.path.as_deref().and_then(Path::parent) {
                    dialog = dialog.set_directory(dir);
                }
                let Some(target) = dialog.save_file() else { return false };
                if self.target_taken(&target, false) {
                    return false;
                }
                target
            }
        };
        self.write_saved(target, saved, shown)
    }

    /// Guardar una pestaña sin cambios propios cuyo archivo cambió otro programa: se recarga con
    /// `reload` en vez de escribirla encima. `false`, con el motivo en la barra, si no se pudo.
    fn reloaded_instead(&mut self, name: String, reload: impl FnOnce(&mut Self) -> Result<(), String>) -> bool {
        let result = reload(self);
        self.status = match &result {
            Ok(()) => t!("status.disk_reloaded", list = name),
            Err(why) => t!("status.disk_reload_failed", list = format!("{name} ({})", why.trim_start_matches('⚠').trim())),
        };
        result.is_ok()
    }

    /// `true` (con el aviso en la barra) si `target` es el archivo de otra pestaña abierta: «Guardar
    /// como» no escribe ahí (`save_as_target_is_free`). La página de `self.page` es la que se guarda
    /// y no cuenta; con `with_current`, sí (se escribe otro archivo, como una página nueva).
    pub(crate) fn target_taken(&mut self, target: &Path, with_current: bool) -> bool {
        let current = if with_current { self.page.path.clone() } else { None };
        let open: Vec<PathBuf> = current
            .into_iter()
            .chain(self.pages.iter().filter_map(|p| p.path.clone()))
            .chain(self.text_files.iter().map(|b| b.abs.clone()))
            .collect();
        if save_as_target_is_free(target, &open) {
            return false;
        }
        let name = target.file_name().map_or_else(|| target.display().to_string(), |n| n.to_string_lossy().into_owned());
        self.status = t!("status.save_as_open_elsewhere", file = name);
        true
    }

    /// Guarda el documento (la página del lienzo) en `target`. Si es una plantilla, actualiza las
    /// páginas hechas con ella, que quedan como pestañas sin guardar.
    pub(crate) fn save_to(&mut self, target: PathBuf) -> bool {
        let saved = self.page.doc.to_saved_html();
        self.write_saved(target, saved, true)
    }

    /// `save_to` con el texto ya calculado (`to_saved_html` reanaliza la página), para la página de
    /// `self.page`; `shown`, si es la del lienzo (si no, las vistas no se tocan). Solo la página:
    /// los archivos abiertos se guardan en sus pestañas.
    fn write_saved(&mut self, target: PathBuf, saved: SavedHtml, shown: bool) -> bool {
        // Una página de servidor cuyo cambio no se puede trasladar a su texto no se guarda: se
        // escribiría el texto anterior y se daría por guardado lo editado. Sigue con cambios.
        if self.server_save_refused(&saved) {
            return false;
        }
        let bytes = match self.page.encoding.encode(&saved.html) {
            Ok(bytes) => bytes,
            Err(e) => {
                self.status = t!("status.save_failed", error = unencodable_text(e, self.page.encoding));
                return false;
            }
        };
        // Temiktli reescribe el archivo normalizado: antes se conserva el original.
        let store = backup_store();
        let kept = match backups::keep_original(store.as_deref(), &target) {
            Ok(k) => k,
            Err(e) => {
                self.status = t!("status.save_backup_failed", error = e);
                return false;
            }
        };
        if let Err(e) = std::fs::write(&target, &bytes) {
            self.status = t!("status.save_failed", error = e);
            return false;
        }
        self.page.disk.settle(Some(DiskMark::of(&target, &bytes)));
        // Cambia el sitio si cambia su raíz o la carpeta del documento dentro de él (el
        // lienzo se sirve ahí): p. ej. al guardar una página como plantilla en Templates/.
        let before = self.doc_layout();
        self.set_path(Some(target.clone()));
        let moved = before != self.doc_layout();
        // Un documento nuevo, o guardado con otro nombre, pasa a ser un archivo reciente.
        self.remember_current();
        self.page.dirty = false;
        // La página de relleno guardada (sin editarla, con «Guardar como») ya es una de verdad:
        // sin su pestaña no se vería ni entraría en la sesión.
        adopt_saved_filler(&mut self.page, &mut self.tabs);
        // Lo guardado es ahora el punto de partida de las próximas ediciones.
        let dialect = Dialect::of_path(&target.to_string_lossy());
        if dialect == self.page.doc.dialect() {
            self.page.doc.rebase_source(&saved.html);
        } else {
            // Guardado con otra extensión (de `.html` a `.aspx`, o al revés): el archivo se
            // lee de otra manera, así que el documento se rehace desde lo guardado.
            self.reparse_page(&saved.html, dialect);
            if shown {
                self.sync_shared();
                self.reload_canvas_fresh();
            }
        }
        self.status = save_status(&target, kept.as_ref(), &saved.mode);
        self.status.push_str(&mismatch_note(&target, &saved.html, self.page.encoding));
        if shown {
            if moved {
                // Cambió la carpeta: los recursos relativos se resuelven desde la nueva. Los
                // búferes abiertos y sus pasos de deshacer siguen valiendo (van por ruta absoluta).
                self.page.code_dirty = true;
                self.page.code_force = true;
                self.sync_shared();
                self.reload_canvas();
            }
            self.refresh_files();
        }
        // Una plantilla o un elemento de biblioteca pone al día sus páginas, sea o no la del lienzo.
        if self.is_template() {
            self.update_template_pages();
        } else if self.page.path.as_deref().is_some_and(is_library_item) {
            self.update_library_pages();
        }
        // A un elemento de biblioteca le faltan a propósito el título, el idioma…: no se revisa solo.
        if shown && self.auto_review && !self.page.path.as_deref().is_some_and(is_library_item) {
            self.review_after_save();
        }
        self.after_saved(&target);
        true
    }

    /// Guarda el búfer del archivo de clave `key` (`write_buf`). Sin cambios no se reescribe.
    pub(crate) fn save_file(&mut self, key: &Path) -> bool {
        let Some(i) = self.find_buf(key) else { return false };
        // Para el aviso, sin el prefijo `\\?\` de la ruta canónica.
        let path = recent::plain(&self.text_files[i].abs);
        let (name, dirty) = (self.text_files[i].rel.clone(), self.text_files[i].dirty());
        match disk::allow_save(&mut self.text_files[i].disk, &path, dirty, &name) {
            Ok(true) => {}
            Ok(false) => return self.reloaded_instead(name, |app| app.reload_tab(&tabs::TabId::File(key.to_path_buf()))),
            Err(why) => {
                self.status = t!("status.save_failed", error = format!("{name}: {why}"));
                return false;
            }
        }
        if !self.text_files[i].dirty() {
            self.status = t!("status.saved", path = path.display());
            return true;
        }
        match write_buf(&mut self.text_files[i], backup_store().as_deref()) {
            Ok(kept) => {
                let tab = &self.text_files[i];
                let mismatch = mismatch_note(&path, &tab.text, tab.encoding);
                self.status = format!("{}{}{mismatch}", t!("status.saved", path = path.display()), kept_note(kept.as_ref()));
                self.after_saved(&path);
                true
            }
            Err(e) => {
                self.status = t!("status.save_failed", error = format!("{}: {e}", self.text_files[i].rel));
                false
            }
        }
    }

    /// `true` (con el aviso en la barra) si `saved` no se debe guardar: `server_save_refusal`.
    pub(crate) fn server_save_refused(&mut self, saved: &SavedHtml) -> bool {
        match server_save_refusal(&self.page.doc, saved) {
            Some(msg) => {
                self.status = msg;
                true
            }
            None => false,
        }
    }

    /// Escribe todos los búferes con cambios (`write_buf`), para la vista previa en el navegador.
    /// Añade el resultado a la barra de estado; `false` si alguno no se pudo guardar.
    pub(crate) fn save_tabs(&mut self) -> bool {
        let mut saved = 0;
        let mut errors = Vec::new();
        let mut kept = Vec::new();
        let mut mismatched = Vec::new();
        let mut written = Vec::new();
        let store = backup_store();
        for tab in self.text_files.iter_mut().filter(|c| c.dirty()) {
            let allowed = disk::allow_save(&mut tab.disk, &tab.abs, true, &tab.rel);
            match allowed.and_then(|_| write_buf(tab, store.as_deref())) {
                Ok(k) => {
                    saved += 1;
                    kept.extend(k);
                    written.push(tab.abs.clone());
                    if !mismatch_note(&tab.abs, &tab.text, tab.encoding).is_empty() {
                        mismatched.push(tab.rel.clone());
                    }
                }
                Err(e) => errors.push(format!("{}: {e}", tab.rel)),
            }
        }
        if saved > 0 {
            self.status.push_str(&t!("status.css_saved", n = saved));
            self.status.push_str(&beside_note(&kept));
            self.status.push_str(&mismatch_list(&mismatched));
        }
        if !errors.is_empty() {
            self.status.push_str(&t!("status.css_save_failed", list = errors.join("; ")));
        }
        for path in written {
            self.after_saved(&path);
        }
        errors.is_empty()
    }

    /// Archivo → Abrir la carpeta de copias: la del sitio si ya tiene alguna copia; si no, la de
    /// todas. Dice si se abrió, si falló o si no hay nada que abrir.
    pub(crate) fn open_backups(&mut self) {
        self.status = match backup_store() {
            None => t("status.backups_no_store"),
            Some(store) => match backups::folder_to_open(&store, self.site_root().as_deref()) {
                None => t("status.backups_none"),
                Some(dir) => opened_status(backups::open_folder(&dir)),
            },
        };
    }

    /// Archivo → Mudar las copias .bak del sitio: lleva a la carpeta de copias las que quedaron
    /// junto a los archivos del sitio y dice cuántas. La confirmación la pide el menú (una
    /// segunda pulsación que nombra la carpeta): aquí ya no se pregunta.
    pub(crate) fn move_backups(&mut self) {
        let Some(store) = backup_store() else {
            self.status = t("status.backups_no_store");
            return;
        };
        let Some(root) = self.site_root() else { return };
        let done = backups::move_legacy(&store, &root);
        let mut msg = tn("status.backups_moved", done.moved);
        if done.failed > 0 {
            msg.push_str(&tn("status.backups_move_failed", done.failed));
            if let Some(error) = &done.first_error {
                msg.push_str(&t!("status.backups_move_reason", error = error));
            }
        }
        self.status = msg;
    }

    /// Al salir: `true` si se puede (nada pendiente, todo guardado, o descartado a propósito). Una
    /// sola pregunta por todo lo pendiente (`unsaved_prompt`); «Sí» lo guarda todo.
    pub(crate) fn confirm_discard(&mut self) -> bool {
        let dirty: Vec<String> = self.dirty_tabs().iter().filter_map(|tab| self.tab_state(tab)).map(|(name, _)| name).collect();
        let Some(text) = unsaved_prompt(&dirty) else { return true };
        let answer = MessageDialog::new()
            .set_level(MessageLevel::Warning)
            .set_title(t("dialog.unsaved_title"))
            .set_description(text)
            .set_buttons(MessageButtons::YesNoCancel)
            .show();
        match answer {
            MessageDialogResult::Yes => self.save_all_noting("status.exit_save_failed"),
            MessageDialogResult::No => true,
            _ => false,
        }
    }

    /// Al salir: ¿hay que esperar a algo a medias (compilar lo guardado, el archivo que se sube)?
    pub(crate) fn hold_exit(&mut self) -> bool {
        let sass = self.sass.hold_exit();
        self.publish.hold_exit() || sass
    }

    /// ¿Se estaba esperando para salir y ya acabó todo?
    pub(crate) fn take_exit(&mut self) -> bool {
        if self.sass.busy() || self.publish.syncing() {
            return false;
        }
        let sass = self.sass.take_exit();
        self.publish.take_exit() || sass
    }

    /// Lo último antes de salir: el zoom que aún esperaba su hora, las pestañas que se quedan abiertas
    /// para la próxima vez y las copias de recuperación, que ya no hacen falta.
    pub(crate) fn leave(&mut self) {
        self.flush_zoom_save_now();
        self.save_session();
        self.recovery.shutdown();
    }

    /// Archivo → Guardar todo (Ctrl+Alt+S).
    pub(crate) fn save_all(&mut self) -> bool {
        self.save_all_noting("status.save_all_failed")
    }

    /// ¿Declara el archivo de la pestaña `tab` otra codificación que la suya (`mismatch_note`)?
    fn declares_another(&self, tab: &tabs::TabId) -> bool {
        match tab {
            tabs::TabId::Page(id) => self.all_pages().find(|p| p.id == *id).is_some_and(|p| {
                p.path.as_deref().is_some_and(|path| !mismatch_note(path, &p.doc.to_saved_html().html, p.encoding).is_empty())
            }),
            tabs::TabId::File(key) => self.find_buf(key).is_some_and(|i| {
                let buf = &self.text_files[i];
                !mismatch_note(&buf.abs, &buf.text, buf.encoding).is_empty()
            }),
        }
    }

    /// `next_to_save` con las páginas abiertas.
    fn next_unsaved(&self, tried: &[tabs::TabId]) -> Option<tabs::TabId> {
        let pages: Vec<&Page> = self.all_pages().collect();
        next_to_save(self.dirty_tabs(), tried, |id| save_rank(&pages, id))
    }

    /// Guarda todas las pestañas con cambios, en el orden de `next_to_save`: los elementos de biblioteca, las plantillas, las
    /// páginas (las que no tienen ruta, con su «Guardar como») y los archivos. Lo pendiente se vuelve
    /// a mirar tras cada una: una plantilla pone al día sus páginas, que se guardan en esta pasada.
    /// Si una falla sigue con las demás: se guarda todo lo que se puede. `true` solo si se guardó
    /// todo; si no, la barra lista lo que quedó sin guardar (con `failed_key`) y por qué.
    fn save_all_noting(&mut self, failed_key: &str) -> bool {
        let mut saved = Vec::new();
        let mut failed = Vec::new();
        let mut mismatched = Vec::new();
        let (mut tried, mut refused) = (Vec::new(), Vec::new());
        while let Some(tab) = self.next_unsaved(&tried) {
            tried.push(tab.clone());
            let Some((name, _)) = self.tab_state(&tab) else { continue };
            self.status.clear();
            if self.save_tab(&tab, false) {
                saved.push(std::mem::take(&mut self.status));
                // Una página sin nombre acaba de recibir el suyo.
                mismatched.extend(self.tab_state(&tab).map(|(name, _)| name).filter(|_| self.declares_another(&tab)));
            } else {
                failed.push(unsaved_entry(&name, &self.status));
                refused.push(tab);
            }
        }
        // Guardada y otra vez con cambios (dos plantillas hechas la una con la otra): no está todo
        // guardado, así que se dice y no se sale.
        for tab in self.dirty_tabs().into_iter().filter(|tab| !refused.contains(tab)) {
            failed.extend(self.tab_state(&tab).map(|(name, _)| unsaved_entry(&name, "")));
        }
        self.status = if failed.is_empty() {
            saved_all_status(saved, &mismatched)
        } else {
            t!(failed_key, list = failed.join("; ")) + &mismatch_list(&mismatched)
        };
        self.refresh_files();
        failed.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_page_keeps_its_bom_and_eol() {
        let (root, _) = crate::tests::layout_fixture("serverbom");
        let with_bom = "\u{feff}<%@ Page %>\r\n<h1>Año</h1>\r\n";
        let without = "<%@ Page %>\r\n<h1>Año</h1>\r\n";
        for name in ["a.aspx", "b.ascx", "c.master"] {
            // Abrir y guardar sin editar: los mismos bytes.
            assert_eq!(crate::tests::round_trip(&root, name, with_bom, false), with_bom.as_bytes(), "{name}");
            assert_eq!(crate::tests::round_trip(&root, name, without, false), without.as_bytes(), "{name}");
            // Editado: el original con solo ese texto cambiado, con su BOM y sus «\r\n».
            assert_eq!(crate::tests::round_trip(&root, name, with_bom, true), with_bom.replace("Año", "Mañana").into_bytes(), "{name}");
            assert_eq!(crate::tests::round_trip(&root, name, without, true), without.replace("Año", "Mañana").into_bytes(), "{name}");
        }
        // Un `.html`, igual: sin `<meta charset>`, el BOM es lo que dice que es UTF-8.
        for html in ["\u{feff}<h1>Año</h1>\r\n", "<h1>Año</h1>\r\n"] {
            assert_eq!(crate::tests::round_trip(&root, "d.html", html, false), html.as_bytes());
            assert_eq!(crate::tests::round_trip(&root, "e.html", html, true), html.replace("Año", "Mañana").into_bytes());
        }
    }

    #[test]
    fn a_windows_1252_page_is_saved_byte_for_byte() {
        let (root, _) = crate::tests::layout_fixture("latin1page");
        let page = b"<%@ Page %>\r\n<h1>A\xf1o</h1>\r\n<p>caf\xe9 \x80 \x93x\x94</p>\n";
        let edited = b"<%@ Page %>\r\n<h1>Ma\xf1ana</h1>\r\n<p>caf\xe9 \x80 \x93x\x94</p>\n";
        for name in ["a.aspx", "a.master"] {
            assert_eq!(crate::tests::round_trip(&root, name, page, false), page, "{name}");
            assert_eq!(crate::tests::round_trip(&root, name, page, true), edited, "{name}");
        }
        let html = &page["<%@ Page %>\r\n".len()..];
        assert_eq!(crate::tests::round_trip(&root, "a.html", html, false), html);
        assert_eq!(crate::tests::round_trip(&root, "a.html", html, true), &edited["<%@ Page %>\r\n".len()..]);
        // Solo ASCII pero declarada: lo que se escriba va en la declarada.
        let ascii = b"<meta charset=\"iso-8859-1\">\r\n<h1>x</h1>";
        assert_eq!(crate::tests::round_trip(&root, "b.html", ascii, true), b"<meta charset=\"iso-8859-1\">\r\n<h1>Ma\xf1ana</h1>");
    }

    #[test]
    fn a_windows_1252_tab_is_saved_byte_for_byte() {
        let (root, _) = crate::tests::layout_fixture("latin1tab");
        for name in ["a.css", "U.cs"] {
            let path = root.join(name);
            fs::write(&path, b"/* ni\xf1o */\r\nuno\n/* \x80 */\r\n").unwrap();
            let mut tab = crate::tests::tab_from_disk(&path);
            assert_eq!(tab.text, "/* niño */\nuno\n/* € */\n");
            assert_eq!(tab_on_disk(&tab).unwrap(), fs::read(&path).unwrap(), "sin tocar, idéntico");
            tab.text = tab.text.replace("uno", "año");
            write_buf(&mut tab, Some(&root.join("copias"))).unwrap();
            assert_eq!(fs::read(&path).unwrap(), b"/* ni\xf1o */\r\na\xf1o\n/* \x80 */\r\n", "{name}");
            assert!(!tab.dirty());
            // Convertida, se guarda como un cambio más.
            convert_buf(&mut tab);
            write_buf(&mut tab, Some(&root.join("copias"))).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), "\u{feff}/* niño */\r\naño\n/* € */\r\n", "{name}");
            assert!(!tab.dirty());
        }
    }

    #[test]
    fn a_detached_file_is_dirty_until_saved() {
        let (root, _) = crate::tests::layout_fixture("detached");
        let path = root.join("a.css");
        fs::write(&path, b"uno").unwrap();
        let mut tab = crate::tests::tab_from_disk(&path);
        fs::remove_file(&path).unwrap();
        tab.detached = true;
        assert!(tab.dirty(), "el disco ya no tiene lo guardado");
        write_buf(&mut tab, Some(&root.join("copias"))).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"uno");
        assert!(!tab.dirty());
        assert!(matches!(tab.disk.check(&path, true), disk::DiskChange::Same));
    }

    #[test]
    fn an_unencodable_save_writes_nothing() {
        let (root, _) = crate::tests::layout_fixture("unencodable");
        let (path, store) = (root.join("a.css"), root.join("copias"));
        fs::write(&path, b"/* ni\xf1o */\n").unwrap();
        let mut tab = crate::tests::tab_from_disk(&path);
        tab.text.push_str("/* 😀 */\n");
        let error = write_buf(&mut tab, Some(&store)).unwrap_err();
        assert_eq!(error, t!("status.unencodable", char = "😀", line = 2, encoding = "windows-1252"));
        assert_eq!(fs::read(&path).unwrap(), b"/* ni\xf1o */\n");
        assert!(!store.exists() && !root.join("a.css.bak").exists() && tab.dirty());
    }

    #[test]
    fn a_declaration_that_contradicts_the_file_is_told() {
        let encoding = crate::encoding::decode("a.html", b"\xe9").unwrap().1;
        let note = mismatch_note(Path::new("a.html"), "<meta charset=\"utf-8\">é", encoding);
        assert_eq!(note, t!("status.declared_mismatch", declared = "utf-8", encoding = "windows-1252"));
        assert_eq!(mismatch_note(Path::new("a.html"), "é", encoding), "");
        let utf8 = mismatch_note(Path::new("a.html"), "<meta charset=\"iso-8859-1\">é", FileEncoding::UTF8);
        assert!(utf8.contains("iso-8859-1") && utf8.contains("UTF-8"), "{utf8}");
    }

    #[test]
    fn save_status_warns_only_when_the_file_was_reformatted() {
        let t = Path::new("a.html");
        // Con la copia en la carpeta de copias (la que queda al lado sí avisa: ver
        // `the_beside_note_stands_out`).
        let kept = backups::Kept::Stored(PathBuf::from("copias").join("a.html"));
        let ok = save_status(t, Some(&kept), &SaveMode::Preserved);
        assert!(ok.contains("original formatting kept"), "{ok}");
        assert!(!ok.contains('⚠'), "{ok}");
        let bad = save_status(t, None, &SaveMode::Normalized("motivo".into()));
        assert!(bad.contains('⚠') && bad.contains("motivo"));
    }

    #[test]
    fn save_status_says_where_the_original_went() {
        let target = Path::new("a.html");
        // En la carpeta de copias: se dice eso, sin la ruta (es larga y no cabe en la barra).
        let stored = backups::Kept::Stored(PathBuf::from("copias").join("a.html"));
        let msg = save_status(target, Some(&stored), &SaveMode::Preserved);
        assert!(msg.ends_with(&t("status.saved_backup")), "{msg}");
        assert!(!msg.contains('{') && !msg.contains("copias"), "{msg}");
        // Al lado del archivo (el caso de reserva): se dice el nombre de la copia.
        let beside = backups::Kept::Beside(PathBuf::from("sitio").join("index.html.bak"));
        let msg = save_status(target, Some(&beside), &SaveMode::Preserved);
        assert!(msg.ends_with("index.html.bak"), "{msg}");
        // Sin copia nueva, el aviso no habla de ninguna.
        let msg = save_status(target, None, &SaveMode::Preserved);
        assert!(!msg.contains(".bak") && !msg.contains(t("status.saved_backup").trim()), "{msg}");
    }

    #[test]
    fn beside_note_names_the_copies_left_beside_their_files() {
        use backups::Kept::{Beside, Stored};
        let kept = [
            Stored(PathBuf::from("copias").join("main.css")),
            Beside(PathBuf::from("sitio").join("config.php.bak")),
            Beside(PathBuf::from("sitio").join("js").join("app.js.bak")),
        ];
        assert_eq!(beside_note(&kept), t!("status.saved_backup_beside", name = "config.php.bak, app.js.bak"));
        // Solo en la carpeta de copias, o sin copia nueva: no hay nada que decir.
        assert_eq!(beside_note(&kept[..1]), "");
        assert_eq!(beside_note(&[]), "");
    }

    #[test]
    fn the_unsaved_prompt_names_one_tab_and_counts_several() {
        // Nada pendiente: no se pregunta.
        assert_eq!(unsaved_prompt(&[]), None);
        // Una sola pestaña: el texto de siempre, con su nombre.
        let one = unsaved_prompt(&["index.html".to_string()]).expect("una pendiente");
        assert_eq!(one, t!("dialog.unsaved_text", file = "index.html"));
        // Varias: cuántas, sin nombrar ninguna.
        let dirty = ["index.html".to_string(), "main.css".to_string(), t!("tabs.untitled", n = 1)];
        let many = unsaved_prompt(&dirty).expect("tres pendientes");
        assert_eq!(many, t!("dialog.unsaved_many_text", count = 3));
        assert!(many.contains('3') && !many.contains("index.html"), "{many}");
    }

    #[test]
    fn save_as_refuses_a_file_open_in_another_tab() {
        let base = std::env::temp_dir().join(format!("tk-save-as-free-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("web").join("css")).unwrap();
        fs::create_dir_all(base.join("web").join("blog")).unwrap();
        fs::write(base.join("web").join("index.html"), "").unwrap();
        fs::write(base.join("web").join("css").join("a.css"), "").unwrap();
        let open = vec![base.join("web").join("index.html"), base.join("web").join("css").join("a.css")];
        // El mismo archivo por otro camino es el de otra pestaña.
        assert!(!save_as_target_is_free(&base.join("web").join("blog").join("..").join("index.html"), &open));
        assert!(!save_as_target_is_free(&base.join("web").join("css").join("a.css"), &open));
        // En Windows, también con otras mayúsculas.
        #[cfg(windows)]
        assert!(!save_as_target_is_free(&base.join("WEB").join("Index.HTML"), &open));
        // Un archivo nuevo, o uno que no está abierto, sí.
        assert!(save_as_target_is_free(&base.join("web").join("otra.html"), &open));
        assert!(save_as_target_is_free(&base.join("web").join("index.html"), &[]));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn save_as_proposes_a_file_name_without_spaces_for_an_untitled_page() {
        // «Sin título N» es solo para mostrar: como nombre de archivo se propone el de un archivo nuevo.
        assert_eq!(proposed_file_name(None), t("app.new_file_name"));
        assert!(!proposed_file_name(None).contains(' '));
        assert_eq!(proposed_file_name(Some(Path::new("web/index.html"))), "index.html");
    }

    #[test]
    fn save_all_saves_templates_first_then_pages_then_files() {
        use tabs::TabId;
        let (page, template, file) = (TabId::Page(1), TabId::Page(2), TabId::File(PathBuf::from("a.css")));
        let depth = |id: PageId| (id == 2).then_some(0);
        let dirty = || vec![page.clone(), template.clone(), file.clone()];
        assert_eq!(next_to_save(dirty(), &[], depth), Some(template.clone()), "pone al día sus páginas antes de que se guarden");
        assert_eq!(next_to_save(dirty(), std::slice::from_ref(&template), depth), Some(page.clone()));
        assert_eq!(next_to_save(dirty(), &[template.clone(), page.clone()], depth), Some(file.clone()));
        // Lo que falló sigue con cambios, pero no se intenta dos veces.
        assert_eq!(next_to_save(dirty(), &dirty(), depth), None);
    }

    #[test]
    fn a_template_made_from_another_is_saved_after_it() {
        use tabs::TabId;
        let root = std::env::temp_dir().join(format!("tk-template-depth-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("Templates")).unwrap();
        let page = |id, name: &str, from: Option<&str>| {
            let mark = from.map_or(String::new(), |f| format!("<!-- InstanceBegin template=\"/Templates/{f}\" -->"));
            let end = if from.is_some() { "<!-- InstanceEnd -->" } else { "" };
            let html = format!("<html>{mark}<head><title>A</title></head><body><p>x</p></body>{end}</html>");
            let path = root.join("Templates").join(name);
            fs::write(&path, &html).unwrap();
            Page::new(id, Document::parse(&html), Some(path), Some(root.clone()), FileEncoding::UTF8, Eol::Lf)
        };
        let (grandchild, child, mother) = (page(1, "nieta.dwt", Some("hija.dwt")), page(2, "hija.dwt", Some("madre.dwt")), page(3, "madre.dwt", None));
        let plain = page(4, "pagina.html", Some("madre.dwt"));
        let pages = [&grandchild, &child, &mother, &plain];
        let depths = [1, 2, 3, 4].map(|id| template_depth(&pages, id));
        assert_eq!(depths, [Some(2), Some(1), Some(0), None]);
        let mut tried = Vec::new();
        while let Some(tab) = next_to_save([4, 1, 2, 3].map(TabId::Page).to_vec(), &tried, |id| template_depth(&pages, id)) {
            tried.push(tab);
        }
        assert_eq!(tried, [3, 2, 1, 4].map(TabId::Page));
        // Un elemento de biblioteca va antes que todas: también las pone al día a ellas.
        let item = Page::new(7, Document::parse("<p>x</p>"), Some(root.join("Library").join("pie.lbi")), Some(root.clone()), FileEncoding::UTF8, Eol::Lf);
        let pages = [&grandchild, &child, &mother, &plain, &item];
        let mut tried = Vec::new();
        while let Some(tab) = next_to_save([4, 1, 2, 3, 7].map(TabId::Page).to_vec(), &tried, |id| save_rank(&pages, id)) {
            tried.push(tab);
        }
        assert_eq!(tried, [7, 3, 2, 1, 4].map(TabId::Page));
        // Dos hechas la una con la otra: no se queda dando vueltas.
        let (a, b) = (page(5, "a.dwt", Some("b.dwt")), page(6, "b.dwt", Some("a.dwt")));
        assert!(template_depth(&[&a, &b], 5).is_some());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn save_all_says_so_when_there_was_nothing_to_save() {
        assert_eq!(saved_all_status(vec![], &[]), t("status.nothing_to_save"));
        assert_eq!(saved_all_status(vec!["Saved a.html".into()], &[]), "Saved a.html");
        assert_eq!(saved_all_status(vec!["a".into(), "b".into()], &[]), t!("status.saved_all", n = 2));
    }

    #[test]
    fn save_all_names_the_files_that_declare_another_encoding() {
        let names = ["uno.html".to_string(), "dos.html".to_string()];
        let many = saved_all_status(vec!["a".into(), "b".into(), "c".into()], &names);
        assert!(many.starts_with(&t!("status.saved_all", n = 3)), "{many}");
        assert!(many.contains('⚠') && many.contains("uno.html, dos.html"), "{many}");
        // Con uno solo, su propio aviso ya lo dice.
        assert_eq!(saved_all_status(vec!["Saved a.html · ⚠".into()], &names[..1]), "Saved a.html · ⚠");
    }
}
