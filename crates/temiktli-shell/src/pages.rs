//! Las páginas abiertas: qué guarda cada una, la fila de pestañas, el paso de una a otra por el
//! lienzo, lo que llega tarde para una que ya no está en él, y la sesión.

use super::*;

/// Por qué no se puede editar un elemento en el lienzo.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub(crate) struct Lock {
    /// Lo fija la plantilla (o, en una página de servidor, su diseño está bloqueado).
    pub(crate) fixed: bool,
    /// El elemento de biblioteca del que es copia.
    pub(crate) item: Option<String>,
}

/// Cómo se vigila una orden que cambia el documento (`App::run_guarded`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Guard {
    /// Una orden del diseño: respeta lo que fija la plantilla y, en una página de servidor,
    /// se deshace si su resultado no se puede guardar conservando el texto.
    Design,
    /// Texto escrito por el usuario (la vista de código, «Reemplazar en el sitio»): respeta la
    /// plantilla, pero en una página de servidor nunca se rechaza.
    Typed,
    /// Las órdenes que cambian a propósito lo que fija la plantilla (o reajustan enlaces).
    Unlocked,
}

/// Qué le pasa a una página abierta (su ruta en el sitio) al renombrar o borrar desde Archivos.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PageFate {
    /// No le afecta.
    Stays,
    /// Sigue abierta con esta ruta nueva.
    Moves(String),
    /// Su archivo se fue a la Papelera: sigue abierta sin archivo, con sus cambios.
    Gone,
}

/// La suerte de la página abierta `rel` al renombrar `from` a `to` (`is_dir`, una carpeta).
/// `replaced`: si el renombrado reemplaza algo que ya estaba en `to`, si eso era una carpeta.
pub(crate) fn fate_on_rename(rel: &str, from: &str, to: &str, is_dir: bool, replaced: Option<bool>) -> PageFate {
    if replaced.is_some_and(|was_dir| relink::points_into(rel, to, was_dir)) {
        return PageFate::Gone;
    }
    match rename_open_path(rel, from, to, is_dir) {
        Some(new) => PageFate::Moves(new),
        None => PageFate::Stays,
    }
}

/// La suerte de la página abierta `rel` al borrar `gone` (`is_dir`, una carpeta).
pub(crate) fn fate_on_delete(rel: &str, gone: &str, is_dir: bool) -> PageFate {
    if relink::points_into(rel, gone, is_dir) { PageFate::Gone } else { PageFate::Stays }
}

/// La raíz de sitio con la que se guarda en la sesión un archivo de código: la de la primera
/// página abierta de `roots` que lo contiene (por `site::file_key`) o, si ninguna, su carpeta.
pub(crate) fn session_file_root(file: &Path, roots: &[PathBuf]) -> Option<PathBuf> {
    let key = site::file_key(file);
    roots.iter().find(|root| key.starts_with(site::file_key(root))).cloned().or_else(|| file.parent().map(Path::to_path_buf))
}

/// El aviso de cuántos archivos de la sesión faltaban al arrancar (`None` si no faltaba ninguno).
fn session_missing_note(missing: usize) -> Option<String> {
    (missing > 0).then(|| tn("status.session_missing", missing))
}

/// Lo que pertenece a una página abierta: su documento, su selección, su deshacer, su estado
/// en la vista de código y en el panel. `App` lleva la página activa en `page`.
pub(crate) struct Page {
    /// Identifica la página en la fila de pestañas (`tabs::TabId::Page`).
    pub(crate) id: PageId,
    pub(crate) doc: Document,
    pub(crate) history: History,
    pub(crate) selection: Option<NodeId>,
    pub(crate) path: Option<PathBuf>,
    /// Raíz del sitio: se conserva mientras el documento abierto esté dentro de ella.
    pub(crate) root: Option<PathBuf>,
    pub(crate) dirty: bool,
    /// Reglas de todos los `<style>` tal como se enviaron al lienzo para comprobar coincidencias.
    pub(crate) probed_rules: Vec<RuleView>,
    /// De ellas, las que afectan al elemento seleccionado (respuesta del lienzo).
    pub(crate) matched_rules: Vec<RuleView>,
    /// Las clases de la página para Propiedades (`page_classes`), al día con la última selección.
    pub(crate) classes: Vec<String>,
    /// La versión del documento de la que son `classes`.
    pub(crate) classes_of: Option<u32>,
    /// Sube con cada cambio del documento; invalida `span_index`.
    pub(crate) doc_version: u32,
    /// Interior escrito (y si es demasiado grande) del elemento seleccionado en una página de
    /// servidor, para la versión del documento y el id dados (ver `selection_info`).
    pub(crate) inner_cache: std::cell::RefCell<Option<(u32, NodeId, InnerShown)>>,
    /// Desde dónde cuentan los enlaces, con la versión del documento y la ruta de las que salió.
    pub(crate) base_cache: std::cell::RefCell<Option<(u32, String, relink::LinkBase)>>,
    /// Elementos que fija la plantilla de la página, o que son de la copia de un elemento de
    /// biblioteca, y la versión del documento para la que se
    /// calcularon y enviaron al lienzo (`None`: hay que volver a enviarlos).
    pub(crate) locks: Option<(u32, HashMap<NodeId, Lock>)>,
    /// La plantilla de la que sale la página; se calcula a la vez que `locks`.
    pub(crate) from_template: Option<String>,
    /// ¿Se avisó ya de que el diseño de esta página de servidor está bloqueado? Se avisa una
    /// vez cada vez que queda bloqueado (al abrirla, o al escribir en el código algo que lo
    /// bloquea), no en cada pulsación.
    pub(crate) lock_told: bool,
    /// Última revisión y la versión del documento sobre la que se hizo (`None` = sin
    /// revisión vigente). Los ids que contiene solo valen mientras el documento no cambie.
    pub(crate) review: Option<(u32, Vec<Issue>)>,
    /// Dónde empieza cada elemento en el texto de esa revisión, para ordenar el contraste.
    pub(crate) review_positions: HashMap<NodeId, usize>,
    /// Por qué esa revisión no comprobó las etiquetas mal cerradas, si no lo hizo.
    pub(crate) review_note: Option<String>,
    /// Lo que midió el lienzo del contraste en esa revisión (comprobados, omitidos); `None`
    /// mientras mide. Con ella se vuelve a mostrar la revisión al volver a la página.
    pub(crate) contrast: Option<(usize, usize)>,
    /// Dónde está cada elemento en `code_text` (versión del documento, largo del texto, mapa).
    /// Construirlo recorre todo el HTML, así que se reutiliza mientras nada cambie.
    pub(crate) span_index: Option<(u32, usize, Option<SourceIndex>)>,
    /// El documento cambió desde el último envío a la vista de código.
    pub(crate) code_dirty: bool,
    /// El próximo envío debe pisar el texto aunque el usuario tenga el foco allí.
    pub(crate) code_force: bool,
    /// El documento tal como lo conoce la vista de código: su texto, con sus fines de línea, la
    /// última vez que se le envió o que ella lo devolvió. La vista no tiene este texto sino su
    /// texto de vista (`eol::view_text`), sin ningún `\r`.
    pub(crate) code_text: String,
    /// El último fin de línea que tuvo `code_text`: el que recibe lo que vuelve de la vista
    /// mientras el documento no tiene ningún salto de línea (vaciado en el código, por ejemplo).
    pub(crate) doc_eol: eol::Eol,
    /// La codificación del archivo del documento, con la que se guarda.
    pub(crate) encoding: FileEncoding,
    /// Lo que se sabe de su archivo, para ver si otro programa lo cambia.
    pub(crate) disk: DiskState,
    /// Selección (línea, columna, largo) que la vista de código aplica al mostrar su próximo texto.
    pub(crate) pending_goto: Option<(usize, usize, usize)>,
    /// Elemento elegido que la vista de código marca al mostrar su próximo texto.
    pub(crate) pending_show: Option<NodeId>,
    /// Orden en que se hicieron los cambios deshacibles (documento y hojas externas).
    pub(crate) undo_log: Vec<Step>,
    pub(crate) redo_log: Vec<Step>,
    /// El último árbol enviado al panel y su `doc_version` (`None` = hay que enviarlo entero).
    pub(crate) outline_sent: Option<(u32, temiktli_core::OutlineSent)>,
    /// Nombres del Historial (deshacer, rehacer) enviados la última vez (`None` = enviarlos).
    pub(crate) names_sent: SentNames,
    /// Número de «Sin título N» si la página no tiene ruta.
    pub(crate) untitled: Option<u32>,
    /// Página de relleno cuando no hay ninguna pestaña: no se dibuja ni cuenta para cambios.
    pub(crate) filler: bool,
    /// Desplazamiento vertical del lienzo (lo informa el lienzo mientras la página está activa).
    pub(crate) canvas_scroll: f64,
    /// Desplazamiento y cursor que devolvió la vista de código (opaco para Rust).
    pub(crate) code_view: Option<String>,
    /// La versión de su última carga en el lienzo (`App::load_version`).
    pub(crate) canvas_load: u32,
}

impl Page {
    /// Una página recién abierta o creada: `doc` sin cambios, sin historial ni selección.
    pub(crate) fn new(id: PageId, doc: Document, path: Option<PathBuf>, root: Option<PathBuf>, encoding: FileEncoding, doc_eol: Eol) -> Page {
        Page {
            id,
            doc,
            history: History::default(),
            selection: None,
            path,
            root,
            dirty: false,
            probed_rules: Vec::new(),
            matched_rules: Vec::new(),
            classes: Vec::new(),
            classes_of: None,
            doc_version: 0,
            inner_cache: std::cell::RefCell::new(None),
            base_cache: std::cell::RefCell::new(None),
            locks: None,
            from_template: None,
            lock_told: false,
            review: None,
            review_note: None,
            contrast: None,
            span_index: None,
            review_positions: HashMap::new(),
            code_dirty: true,
            code_force: true,
            code_text: String::new(),
            doc_eol,
            encoding,
            disk: DiskState::default(),
            pending_goto: None,
            pending_show: None,
            undo_log: Vec::new(),
            redo_log: Vec::new(),
            outline_sent: None,
            names_sent: None,
            untitled: None,
            filler: false,
            canvas_scroll: 0.0,
            code_view: None,
            canvas_load: 0,
        }
    }

    /// El nombre de la página: el de su archivo o, sin ruta, «Sin título N» (la de relleno, que no
    /// tiene número, lleva el nombre de un archivo nuevo).
    pub(crate) fn name(&self) -> String {
        match (self.path.as_ref().and_then(|p| p.file_name()), self.untitled) {
            (Some(n), _) => n.to_string_lossy().into_owned(),
            (None, Some(n)) => t!("tabs.untitled", n = n),
            (None, None) => t("app.new_file_name"),
        }
    }
}

/// ¿Es `msg_tab` (`TabId::encode`, lo que manda la vista de código con lo escrito) la pestaña
/// activa? Lo que se escribió antes de cambiar de pestaña llega tarde y va a la suya, no a la activa.
pub(crate) fn code_edit_target(active: Option<&tabs::TabId>, msg_tab: &str) -> bool {
    active.is_some_and(|a| tabs::TabId::decode(msg_tab).as_ref() == Some(a))
}

/// ¿Quitar el búfer de clave `gone` deja sin su pestaña a la activa (`active`, el `active_file`)?
/// Si es así, hay que activar otra: si no, la vista de código seguiría escribiendo para un búfer
/// que ya no existe.
fn closes_active_file(active: Option<&Path>, gone: &Path) -> bool {
    active == Some(gone)
}

/// Lo que pasó al ejecutar una orden en una página (`execute_guarded`).
pub(crate) enum Ran {
    /// Aplicada, con sus parches.
    Done(Vec<Patch>),
    /// No se aplicó: el motivo.
    Failed(String),
    /// Se aplicó y se revirtió porque tocaba lo que no debía: el motivo, sus parches y los que
    /// la deshacen (el lienzo pudo mostrar ya el cambio).
    Refused { why: String, applied: Vec<Patch>, back: Vec<Patch> },
}

/// Ejecuta `cmd` en `page` vigilado según `guard` (ver `App::run_guarded`), sin tocar las vistas:
/// vale también para una página que no está en el lienzo. Aplicada, queda con cambios y como
/// un paso más de su deshacer.
pub(crate) fn execute_guarded(page: &mut Page, cmd: Box<dyn Command>, guard: Guard) -> Ran {
    // Una página de servidor con el diseño bloqueado solo se edita en la vista de código.
    let server = page.doc.is_server();
    if server && guard == Guard::Design && !page.doc.design_editable() {
        return Ran::Failed(t("status.server_locked_design"));
    }
    // En una página de plantilla, lo que fija la plantilla no se cambia, ni en ninguna la copia de
    // un elemento de biblioteca: la orden se
    // aplica, se compara y, si lo tocó, se revierte y se olvida. En una página de servidor
    // las marcas de plantilla son comentarios corrientes; lo que se vigila es que el
    // resultado de una orden del diseño se pueda guardar conservando el texto.
    let checked = if server { guard == Guard::Design } else { guard != Guard::Unlocked };
    let before = if checked { page.doc.to_saved_html().html } else { String::new() };
    let locked = checked && !server && (template::locked_text(&before).is_some() || !library::items(&before).is_empty());
    let patches = match page.history.execute(&mut page.doc, cmd) {
        Ok(patches) => patches,
        Err(e) => return Ran::Failed(format!("⚠ {e}")),
    };
    let refusal = if locked {
        guard_locked(&before, &page.doc.to_saved_html().html).err()
    } else if server && checked {
        server_refusal(&before, &page.doc.to_saved_html(), page.doc.design_editable())
    } else {
        None
    };
    if let Some(why) = refusal {
        // Lo que se podía rehacer sigue igual (`discard_last`).
        let back = page.history.discard_last(&mut page.doc).unwrap_or_default();
        return Ran::Refused { why, applied: patches, back };
    }
    page.doc_version += 1;
    page.undo_log.push(Step::Doc);
    page.redo_log.clear();
    page.dirty = true;
    page.code_dirty = true;
    Ran::Done(patches)
}

/// Lo tecleado en la vista de código para `page`, que ya no está en el lienzo: llegó después de
/// cambiar de pestaña. Queda como un paso de su deshacer, sin tocar las vistas. Si la página
/// cambió desde que la vista tuvo su texto, no se aplica: pisaría ese cambio. `Some`: el motivo
/// por el que no se aplicó.
fn apply_late_source(page: &mut Page, html: &str) -> Option<String> {
    if page.code_dirty {
        return None;
    }
    let html = eol::from_view(&page.code_text, html, page.doc_eol)?;
    let key = page.selection.and_then(|id| page.doc.structural_key(id));
    let step = ReplaceDocument::new(&html, page.doc.dialect()).named(StepName::new("step.type_code"));
    match execute_guarded(page, Box::new(step), Guard::Typed) {
        Ran::Done(patches) => {
            if patches.contains(&Patch::Reload) {
                page.selection = key.and_then(|k| page.doc.node_at_key(&k));
            }
            page.doc_eol = eol::eol_or(&html, page.doc_eol);
            page.code_text = html;
            None
        }
        Ran::Failed(why) | Ran::Refused { why, .. } => Some(why),
    }
}

/// Como `apply_late_source`, con el texto escrito en el lienzo en el elemento `id` de `page`.
fn apply_late_text(page: &mut Page, id: NodeId, text: &str) -> Option<String> {
    // Sin texto propio que cambiar (no existe, o lleva código de servidor) no hay nada que hacer.
    if page.doc.text(id).is_none_or(|now| now == text) {
        return None;
    }
    match execute_guarded(page, Box::new(SetText::new(id, text.to_string())), Guard::Design) {
        Ran::Done(_) => None,
        Ran::Failed(why) | Ran::Refused { why, .. } => Some(why),
    }
}

/// Como `apply_late_text`, con lo escrito con formato en los bloques `from`.
fn apply_late_rich(page: &mut Page, from: &[NodeId], blocks: &[RichNode]) -> Option<String> {
    let html = page.doc.to_saved_html().html;
    let edit = match page.doc.with_rich_blocks(&html, from, blocks) {
        Ok(edit) if edit.html == html => return None,
        Ok(edit) => edit,
        Err(why) => return Some(format!("⚠ {why}")),
    };
    let key = page.selection.and_then(|id| page.doc.structural_key(id)).map(|key| edit.moved(key, from.len()));
    let step = ReplaceDocument::new(&edit.html, page.doc.dialect()).named(StepName::new("step.edit_text"));
    match execute_guarded(page, Box::new(step), Guard::Design) {
        Ran::Done(_) => {
            page.selection = key.and_then(|k| page.doc.node_at_key(&k));
            None
        }
        Ran::Failed(why) | Ran::Refused { why, .. } => Some(why),
    }
}

/// Qué se hace con un mensaje del lienzo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CanvasFate {
    Handle,
    /// Texto escrito en el lienzo de otra página: va a la suya (`apply_late_text`).
    LateText,
    /// Clic en un lienzo que la misma página ya recargó: se busca por su posición (`late_pick`).
    LatePick,
    Drop,
}

/// Lo elegido con un `Select` de una carga anterior de la misma página: lo que está ahora en su
/// posición, si sigue siendo la misma etiqueta.
pub(crate) fn late_pick(doc: &Document, msg: &FromWebview) -> Option<NodeId> {
    let FromWebview::Select { at: Some((tag, key)), .. } = msg else { return None };
    doc.node_at_key(key).filter(|id| doc.tag(*id).as_deref() == Some(tag))
}

/// Qué se hace con `msg`, que mandó la carga `v` del lienzo: va por la `current`, y la página actual
/// llegó en la `since`. Los ids de elementos solo valen en su carga; las órdenes sobre lo
/// seleccionado, mientras siga la misma página (un segundo Ctrl+Z puede salir del lienzo que el
/// primero hizo recargar).
pub(crate) fn canvas_message_fate(msg: &FromWebview, v: u32, current: u32, since: u32) -> CanvasFate {
    use FromWebview as M;
    if v == current {
        return CanvasFate::Handle;
    }
    let same_page = v >= since;
    match msg {
        M::EditText { .. } | M::EditRich { .. } if !same_page => CanvasFate::LateText,
        M::Select { .. } if same_page => CanvasFate::LatePick,
        M::EditDraft { .. } | M::EditText { .. } | M::EditRich { .. } | M::EditRichDraft { .. } | M::WriteRefused { .. } | M::Select { .. } | M::MoveElement { .. } | M::DragOver { .. } | M::DragEnd | M::Contrast { .. } | M::Matches { .. } => {
            CanvasFate::Drop
        }
        M::CanvasScroll { .. } => CanvasFate::Drop,
        M::Undo | M::Redo | M::Delete | M::Copy | M::Paste if !same_page => CanvasFate::Drop,
        _ => CanvasFate::Handle,
    }
}

/// Cómo quedó un archivo en «Reemplazar en el sitio».
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SiteReplace {
    Done,
    /// Cambió desde la búsqueda (o no se pudo leer): no se tocó.
    Stale,
    /// El cambio tocaba lo que fija su plantilla o un elemento de biblioteca: no se tocó, y por qué.
    Locked(String),
}

/// El nombre en el Historial de un reemplazo en los archivos del sitio y en las pestañas abiertas.
pub(crate) const REPLACE_IN_SITE: &str = "step.replace_in_site";
pub(crate) const REPLACE_IN_TABS: &str = "step.replace_in_tabs";

/// Cuál de los dos es `edit`.
pub(crate) fn replace_step(edit: &SiteEdit) -> &'static str {
    if edit.tab.is_some() { REPLACE_IN_TABS } else { REPLACE_IN_SITE }
}

/// «Reemplazar en el sitio» en una página que no es la del lienzo: `new_text` (el texto de vista
/// que calculó el menú, con `\n`) pasa a ser su documento como un paso de su deshacer, con el fin
/// de línea que tenía. Si ya no mide `from_len` (cambió desde la búsqueda), no se toca.
/// `step` es el nombre de ese paso.
pub(crate) fn replace_page_text(page: &mut Page, from_len: usize, new_text: &str, step: &str) -> SiteReplace {
    let Some(text) = eol::replacement(&page.doc.to_saved_html().html, from_len, new_text) else {
        return SiteReplace::Stale;
    };
    let step = ReplaceDocument::new(&text, page.doc.dialect()).named(StepName::new(step));
    match execute_guarded(page, Box::new(step), Guard::Typed) {
        Ran::Done(patches) => {
            // Un documento rehecho: lo seleccionado ya no existe.
            if patches.contains(&Patch::Reload) {
                page.selection = None;
            }
            SiteReplace::Done
        }
        Ran::Refused { why, .. } => SiteReplace::Locked(why),
        Ran::Failed(_) => SiteReplace::Stale,
    }
}

/// Pasa a ser el documento de `page` (una que no está en el lienzo) el HTML `html`, como un paso
/// de su deshacer, sin la vigilancia de la plantilla (`Guard::Unlocked`): reajustar enlaces o
/// ponerla al día con su plantilla no es editar lo que la plantilla fija. `true` si se aplicó.
pub(crate) fn replace_page_unlocked(page: &mut Page, html: &str, name: StepName) -> bool {
    let step = ReplaceDocument::new(html, page.doc.dialect()).named(name);
    match execute_guarded(page, Box::new(step), Guard::Unlocked) {
        Ran::Done(patches) => {
            if patches.contains(&Patch::Reload) {
                page.selection = None;
            }
            page.code_force = true;
            true
        }
        Ran::Refused { .. } | Ran::Failed(_) => false,
    }
}

/// Reajusta en memoria los enlaces de una página abierta que no está en el lienzo cuando se
/// renombra `from` a `to` (`old_rel` y `new_rel`: su ruta antes y después), como un paso de su
/// deshacer. Devuelve cuántos enlaces cambió (0: no se tocó).
pub(crate) fn retarget_page(page: &mut Page, old_rel: &str, new_rel: &str, from: &str, to: &str, is_dir: bool, folders: relink::Folders) -> usize {
    let html = page.doc.to_saved_html().html;
    let (new_html, n) = relink::retarget(&html, relink::Kind::Html, old_rel, new_rel, from, to, is_dir, folders);
    if n > 0 && replace_page_unlocked(page, &new_html, StepName::new("step.relink")) { n } else { 0 }
}

/// La página de relleno que se acaba de guardar pasa a ser una de verdad, con su pestaña (activa:
/// la de relleno siempre es la del lienzo). Cualquier otra no cambia.
pub(crate) fn adopt_saved_filler(page: &mut Page, tabs: &mut tabs::TabRow) {
    if page.filler {
        page.filler = false;
        tabs.open(tabs::TabId::Page(page.id));
    }
}

/// El texto con el que se abre una página como documento, su codificación y si
/// nace con cambios: el de su búfer de texto si ya estaba abierta así (con lo editado y sin
/// guardar, en la forma del disco: sus fines de línea), o el del disco (`read`) si no lo hay o no
/// tiene cambios.
pub(crate) fn opened_page_text(
    buf: Option<&TextBuf>,
    read: impl FnOnce() -> Result<(String, FileEncoding), String>,
) -> Result<(String, FileEncoding, bool), String> {
    match buf {
        Some(b) if b.dirty() => Ok((eol::tab_to_disk(&b.raw, &b.saved, &b.text, b.eol), b.encoding, true)),
        _ => read().map(|(text, encoding)| (text, encoding, false)),
    }
}

/// Intercambia `page` con la página de `pages` cuyo id es `shown`. `false`, sin tocar nada, si no
/// está entre ellas.
fn put_page_back(page: &mut Page, pages: &mut [Page], shown: PageId) -> bool {
    let Some(other) = pages.iter_mut().find(|p| p.id == shown) else { return false };
    std::mem::swap(page, other);
    true
}

/// Aplica con `apply` lo que llega tarde a la página inactiva que cumple `is`: una de `pages` o la
/// de relleno que dejó el lienzo (`retired`), que si cambia pasa a ser una de verdad, «Sin título N»,
/// con su pestaña al final y sin activarla. `None`: no está; si no, lo que devolvió `apply`.
fn with_late_page(
    pages: &mut Vec<Page>,
    retired: &mut Option<Page>,
    tabs: &mut tabs::TabRow,
    is: impl Fn(&Page) -> bool,
    apply: impl FnOnce(&mut Page) -> Option<String>,
) -> Option<Option<String>> {
    let Some(page) = retired.as_mut().filter(|p| is(p)) else {
        return pages.iter_mut().find(|p| is(p)).map(apply);
    };
    let why = apply(page);
    if page.dirty && let Some(mut page) = retired.take() {
        page.filler = false;
        page.untitled = Some(tabs.untitled_name());
        tabs.add(tabs::TabId::Page(page.id));
        pages.push(page);
    }
    Some(why)
}

/// La página abierta cuyo archivo tiene la clave `key` (`site::file_key`), entre `pages`
/// (id y ruta de cada una).
pub(crate) fn find_page(pages: &[(PageId, Option<PathBuf>)], key: &Path) -> Option<PageId> {
    pages.iter().find(|(_, path)| path.as_deref().is_some_and(|p| site::file_key(p) == key)).map(|(id, _)| *id)
}

impl App {
    /// Activa la pestaña del búfer de clave `key` (`None` = el documento HTML).
    pub(crate) fn activate(&mut self, key: Option<PathBuf>) {
        if key.as_deref().is_some_and(|k| self.find_buf(k).is_none()) {
            return;
        }
        self.active_file = key;
        self.page.code_dirty = true;
        self.page.code_force = true;
    }

    /// La pestaña activa: el archivo de código activo o, si no hay, la página del lienzo (aunque
    /// sea la de relleno, que no está en la fila).
    pub(crate) fn active_tab_id(&self) -> tabs::TabId {
        match &self.active_file {
            Some(key) => tabs::TabId::File(key.clone()),
            None => tabs::TabId::Page(self.page.id),
        }
    }

    /// Activa una pestaña de la fila: una página pasa al lienzo (si no estaba ya) y su documento a
    /// la vista de código; un archivo se muestra en la vista de código (que aparece si estaba
    /// oculta) sin cambiar la página del lienzo.
    pub(crate) fn activate_tab(&mut self, tab: &tabs::TabId) {
        match tab {
            tabs::TabId::Page(id) if *id == self.page.id => self.activate(None),
            tabs::TabId::Page(id) => self.switch_to_page(*id),
            tabs::TabId::File(key) => {
                if self.find_buf(key).is_some() {
                    self.show_code();
                    self.activate(Some(key.clone()));
                }
            }
        }
    }

    /// Cierra una pestaña; con cambios sin guardar, antes pregunta (`confirm_close_tab`). Si era la
    /// activa, se activa su vecina en la fila.
    pub(crate) fn close_tab(&mut self, tab: &tabs::TabId) {
        if !self.confirm_close_tab(tab) {
            return;
        }
        // Antes de cambiar de texto: la vista de código olvida lo que guardaba de ella.
        let encoded = serde_json::to_string(&tab.encode()).expect("json");
        eval(&self.code, &format!("window.__code && window.__code.forget({encoded})"));
        match tab {
            tabs::TabId::File(key) => self.close_file(key),
            tabs::TabId::Page(id) => self.close_page(*id),
        }
    }

    /// El nombre de una pestaña abierta y si tiene cambios sin guardar (la página de relleno nunca
    /// los tiene: no es una pestaña). `None` si no está abierta.
    pub(crate) fn tab_state(&self, tab: &tabs::TabId) -> Option<(String, bool)> {
        match tab {
            tabs::TabId::File(key) => self.find_buf(key).map(|i| (self.text_files[i].rel.clone(), self.text_files[i].dirty())),
            tabs::TabId::Page(id) => self.all_pages()
                .find(|p| p.id == *id)
                .map(|p| (p.name(), p.dirty && !p.filler)),
        }
    }

    fn close_file(&mut self, key: &Path) {
        let Some(i) = self.find_buf(key) else { return };
        let was_active = closes_active_file(self.active_file.as_deref(), key);
        let gone = self.text_files.remove(i);
        self.sync_overrides();
        // Una hoja cerrada sin guardar sus cambios: el lienzo vuelve a la del disco.
        if gone.dirty() && filekind::is_sheet(&gone.rel) {
            self.refresh_canvas_css();
        }
        let next = self.tabs.close(&tabs::TabId::File(gone.key));
        if was_active {
            // Pasa a su vecina, o al documento si no queda nada.
            match next {
                Some(tab) => self.activate_tab(&tab),
                None => self.activate(None),
            }
        }
    }

    /// Cierra la página `id`. Si es la del lienzo, el lienzo pasa a la última página que estuvo
    /// activa; si no queda ninguna, a la de relleno, y sin pestañas se abre la pantalla de inicio.
    fn close_page(&mut self, id: PageId) {
        let current = self.page.id == id && !self.page.filler;
        let Some(page) = (if current { Some(&self.page) } else { self.pages.iter().find(|p| p.id == id) }) else { return };
        let name = page.name();
        let next = self.tabs.close(&tabs::TabId::Page(id));
        if current {
            match self.tabs.last_page().and_then(|last| self.pages.iter().position(|p| p.id == last)) {
                Some(i) => self.page = self.pages.remove(i),
                None => self.page = self.filler_page(),
            }
            self.enter_page();
            if let Some(tabs::TabId::File(key)) = next {
                self.activate(Some(key));
            }
            if self.tabs.order().is_empty() {
                self.open_menu(START_MENU.to_string(), 0.0);
            }
        } else {
            self.pages.retain(|p| p.id != id);
        }
        self.status = t!("status.closed", name = name);
    }

    /// Una página en blanco de relleno, para cuando no queda ninguna pestaña de página.
    fn filler_page(&mut self) -> Page {
        let new_eol = eol::default_eol(&self.prefs);
        let doc = Document::parse(&eol::to_disk(&blank_html(), new_eol));
        let mut page = Page::new(self.take_page_id(), doc, None, None, FileEncoding::UTF8, new_eol);
        page.filler = true;
        page
    }

    pub(crate) fn take_page_id(&mut self) -> PageId {
        self.next_page_id += 1;
        self.next_page_id - 1
    }

    /// La página de relleno que se editó pasa a ser una página de verdad, «Sin título N».
    pub(crate) fn adopt_filler(&mut self) {
        if self.page.filler && self.page.dirty {
            self.page.filler = false;
            self.page.untitled = Some(self.tabs.untitled_name());
            self.tabs.open(tabs::TabId::Page(self.page.id));
        }
    }

    /// Deja la fila de pestañas al día con los archivos abiertos y la pestaña activa.
    pub(crate) fn sync_tab_row(&mut self) {
        let keys: Vec<PathBuf> = self.text_files.iter().map(|c| c.key.clone()).collect();
        self.tabs.sync_files(&keys);
        let active = self.active_tab_id();
        self.tabs.activate(&active);
    }

    /// Todas las páginas: la del lienzo (aunque sea la de relleno) y las inactivas.
    pub(crate) fn all_pages(&self) -> impl Iterator<Item = &Page> {
        std::iter::once(&self.page).chain(&self.pages)
    }

    /// Como `all_pages`, para cambiarlas.
    pub(crate) fn all_pages_mut(&mut self) -> impl Iterator<Item = &mut Page> {
        std::iter::once(&mut self.page).chain(&mut self.pages)
    }

    /// Id y ruta de cada página abierta (la de relleno no cuenta).
    pub(crate) fn open_pages(&self) -> Vec<(PageId, Option<PathBuf>)> {
        self.all_pages().filter(|p| !p.filler).map(|p| (p.id, p.path.clone())).collect()
    }

    /// Posición en `pages` de la página inactiva cuyo archivo tiene la clave `key`.
    pub(crate) fn inactive_page(&self, key: &Path) -> Option<usize> {
        self.pages.iter().position(|p| !p.filler && p.path.as_deref().is_some_and(|p| site::file_key(p) == key))
    }

    /// Abre la página `path` en una pestaña nueva y la activa, con la raíz de sitio de la página
    /// activa si está dentro. Si ya está abierta, solo la activa.
    pub(crate) fn open_page(&mut self, path: &Path) -> Result<(), String> {
        let root = self.page.root.clone();
        self.open_page_in(path, root)
    }

    /// `open_page` dándole la raíz de sitio que se prefiere (`root`, si la página está dentro;
    /// si no, la que tenía en Recientes o su carpeta: `pick_root`).
    pub(crate) fn open_page_in(&mut self, path: &Path, root: Option<PathBuf>) -> Result<(), String> {
        if let Some(id) = find_page(&self.open_pages(), &site::file_key(path)) {
            self.activate_tab(&tabs::TabId::Page(id));
            return Ok(());
        }
        let page = self.load_page(path, root)?;
        self.push_page(page);
        self.remember_current();
        Ok(())
    }

    /// La página del archivo `path` (que no está abierta como página), sin ponerla en la fila. Si
    /// el archivo ya está abierto como texto (lo deja así una plantilla actualizada), la página
    /// nace de ese texto, con sus cambios, y el búfer se cierra: nunca dos copias del mismo archivo.
    pub(crate) fn load_page(&mut self, path: &Path, root: Option<PathBuf>) -> Result<Page, String> {
        let key = site::file_key(path);
        let buf = self.find_buf(&key);
        let mut disk = DiskState::default();
        let (text, encoding, dirty) = opened_page_text(buf.map(|i| &self.text_files[i]), || {
            let (text, encoding, mark) = read_page(path)?;
            disk.settle(Some(mark));
            Ok((text, encoding))
        })?;
        // El texto de un búfer con cambios parte de lo que el búfer leyó, no de lo que haya ahora.
        if let Some(i) = buf.filter(|_| dirty) {
            disk = self.text_files[i].disk.clone();
        }
        let doc = page_doc(&text, Dialect::of_path(&path.to_string_lossy()))?;
        let root = pick_root(Some(path), root.as_deref(), &self.recent);
        // Su fin de línea es el suyo: `push_code` lo toma de su texto.
        let mut page = Page::new(self.take_page_id(), doc, Some(path.to_path_buf()), root, encoding, Eol::Lf);
        page.dirty = dirty;
        page.disk = disk;
        if let Some(i) = buf {
            let gone = self.text_files.remove(i);
            self.sync_overrides();
            self.tabs.close(&tabs::TabId::File(gone.key.clone()));
            // Si era la pestaña activa, la vista de código pasa al documento del lienzo (al
            // abrirla como página activa, `enter_page` hace lo mismo; al reemplazar en el sitio
            // queda inactiva y la activa no puede quedarse apuntando a un búfer que ya no existe).
            if closes_active_file(self.active_file.as_deref(), &gone.key) {
                self.activate(None);
            }
            // Sus pasos de texto ya no tienen búfer que deshacer (el archivo es ahora una página).
            self.forget_text_steps(&gone.key);
        }
        Ok(page)
    }

    /// Una página nueva sin ruta («Sin título N») con el HTML `html`, activa.
    pub(crate) fn new_page(&mut self, html: String) {
        let new_eol = eol::default_eol(&self.prefs);
        let mut page = Page::new(self.take_page_id(), Document::parse(&eol::to_disk(&html, new_eol)), None, None, FileEncoding::UTF8, new_eol);
        page.untitled = Some(self.tabs.untitled_name());
        self.push_page(page);
    }

    /// `page` pasa a ser la activa, en una pestaña nueva al final de la fila. La que había queda
    /// inactiva (la de relleno, en cambio, desaparece: `retired_filler`).
    pub(crate) fn push_page(&mut self, page: Page) {
        let id = page.id;
        self.leave_page();
        let old = std::mem::replace(&mut self.page, page);
        if old.filler {
            self.retired_filler = Some(old);
        } else {
            self.pages.push(old);
        }
        self.tabs.open(tabs::TabId::Page(id));
        self.enter_page();
    }

    /// Pasa al lienzo la página abierta `id`. La que estaba se queda como la dejó (su selección,
    /// su deshacer, sus desplazamientos ya informados por el lienzo y la vista de código).
    fn switch_to_page(&mut self, id: PageId) {
        if id == self.page.id {
            self.activate(None);
            return;
        }
        let Some(i) = self.pages.iter().position(|p| p.id == id) else { return };
        self.leave_page();
        std::mem::swap(&mut self.page, &mut self.pages[i]);
        if self.pages[i].filler {
            self.retired_filler = Some(self.pages.remove(i));
        }
        self.enter_page();
    }

    /// `self.page` deja el lienzo (queda inactiva): el contraste que su lienzo aún medía ya no
    /// llegará, así que su revisión se queda sin él.
    fn leave_page(&mut self) {
        if self.page.review.is_some() && self.page.contrast.is_none() {
            self.page.contrast = Some((0, 0));
        }
    }

    /// La página de `self.page` acaba de llegar al lienzo: todas las vistas pasan a ella.
    pub(crate) fn enter_page(&mut self) {
        self.active_file = None;
        if !self.page.filler {
            self.tabs.activate(&tabs::TabId::Page(self.page.id));
        }
        let page = &mut self.page;
        page.code_dirty = true;
        page.code_force = true;
        // El lienzo, el árbol y el Historial del panel muestran otra página: se le mandan los suyos.
        page.locks = None;
        page.outline_sent = None;
        page.names_sent = None;
        self.code_view_restore = self.page.code_view.clone();
        match &mut self.canvas_held {
            Some(held) => *held = true,
            None => self.show_page(),
        }
    }

    /// La otra mitad de `enter_page`: la página de `self.page`, en el lienzo.
    fn show_page(&mut self) {
        self.refresh_files();
        self.sync_shared();
        self.load_canvas(&format!("&fresh=1&at={}", self.page.canvas_scroll.max(0.0).round()));
        self.canvas_since = self.load_version;
        match &self.page.review {
            Some((v, _)) if *v == self.page.doc_version => self.send_review(self.page.contrast),
            _ => eval(&self.popup, "window.__popup && window.__popup.reviewStale()"),
        }
    }

    /// HTML tecleado para una pestaña que ya no es la activa. `true`: es de la página del lienzo
    /// (lo activo es un archivo) y sigue el camino normal; el de otra página se aplica aquí
    /// (`apply_late_source`).
    pub(crate) fn late_source(&mut self, tab: &str, html: &str) -> bool {
        let Some(tabs::TabId::Page(id)) = tabs::TabId::decode(tab) else { return false };
        if id == self.page.id {
            return !self.page.code_dirty;
        }
        let late = with_late_page(&mut self.pages, &mut self.retired_filler, &mut self.tabs, |p| p.id == id, |p| apply_late_source(p, html));
        if let Some(why) = late {
            if let Some(why) = why {
                self.status = why;
            }
            self.push_tabs();
            self.push_state();
        }
        false
    }

    /// Texto escrito en el lienzo de otra página (la de la carga `v`), que llega después de cambiar:
    /// se aplica a ella si sigue abierta.
    pub(crate) fn late_canvas_text(&mut self, v: u32, msg: &FromWebview) {
        let late = with_late_page(&mut self.pages, &mut self.retired_filler, &mut self.tabs, |p| p.canvas_load == v, |p| match msg {
            FromWebview::EditText { id, text } => apply_late_text(p, *id, text),
            FromWebview::EditRich { from, blocks, .. } => apply_late_rich(p, from, blocks),
            _ => None,
        });
        let Some(why) = late else { return };
        if let Some(why) = why {
            self.status = why;
        }
        self.push_tabs();
        self.push_state();
    }

    /// La página abierta `id` (la del lienzo o una inactiva).
    pub(crate) fn page_mut(&mut self, id: PageId) -> Option<&mut Page> {
        self.all_pages_mut().find(|p| p.id == id)
    }

    /// La página `id` se queda sin archivo (se fue a la Papelera): sigue abierta, con sus cambios,
    /// como «Sin título N», y «Guardar» pide dónde guardarla (el archivo no se recrea solo).
    pub(crate) fn unbind_page(&mut self, id: PageId) {
        if self.page_mut(id).is_none() {
            return;
        }
        let n = self.tabs.untitled_name();
        if let Some(page) = self.page_mut(id) {
            page.path = None;
            page.root = None;
            page.untitled = Some(n);
            page.dirty = true;
            page.code_dirty = true;
            page.code_force = true;
        }
    }

    /// La página `id` sigue abierta con su archivo en `path` (se renombró él o su carpeta), y su
    /// raíz de sitio con él (`pick_root`).
    pub(crate) fn move_page(&mut self, id: PageId, path: PathBuf) {
        if id == self.page.id {
            self.set_path(Some(path));
        } else if let Some(i) = self.pages.iter().position(|p| p.id == id) {
            let root = pick_root(Some(&path), self.pages[i].root.as_deref(), &self.recent);
            self.pages[i].path = Some(path);
            self.pages[i].root = root;
        }
    }

    /// La sesión de la fila de ahora: las pestañas con archivo, en su orden, cada una con su raíz
    /// de sitio (la de la página; la de un archivo de código, la de la primera página abierta que lo
    /// contiene, empezando por la del lienzo, o su carpeta: `session_file_root`), y la activa. Las
    /// páginas sin guardar no entran.
    fn session_now(&self) -> tabs::Session {
        let plain = |p: &Path| recent::plain(p);
        let roots: Vec<PathBuf> = self.all_pages().filter(|p| !p.filler).filter_map(|p| p.root.clone()).collect();
        let row: Vec<_> = self
            .tabs
            .order()
            .iter()
            .map(|tab| match tab {
                tabs::TabId::Page(id) => {
                    let page = self.all_pages().find(|p| p.id == *id);
                    (page.and_then(|p| p.path.as_deref()).map(plain), page.and_then(|p| p.root.as_deref()).map(plain))
                }
                tabs::TabId::File(key) => match self.find_buf(key) {
                    Some(i) => {
                        let abs = &self.text_files[i].abs;
                        (Some(plain(abs)), session_file_root(abs, &roots).as_deref().map(plain))
                    }
                    None => (None, None),
                },
            })
            .collect();
        let active = self.active_tab_id();
        tabs::session_of(&row, self.tabs.order().iter().position(|t| *t == active))
    }

    /// Guarda en `config.json` las pestañas abiertas, para reabrirlas al arrancar. Se llama con cada
    /// mensaje, pero solo escribe si la fila cambió (se abrió, se cerró o se activó una pestaña),
    /// no con cada tecla. Lee antes el archivo, como `update_recent`, para no pisar lo demás; un
    /// fallo no se avisa: no es una orden del usuario.
    pub(crate) fn save_session(&mut self) {
        let session = self.session_now();
        if session == self.session_saved {
            return;
        }
        self.session_saved = session.clone();
        let Some(path) = self.config_path.clone() else { return };
        let mut cfg = config::load(&path);
        if cfg.session == session {
            return;
        }
        cfg.session = session;
        if let Err(e) = config::save(&path, &cfg) {
            eprintln!("no se pudo guardar la sesión: {e}");
        }
    }

    /// Reabre las pestañas de la sesión (ver `tabs::startup_tabs`) en su orden, cada página con la
    /// raíz de sitio que tenía, y deja activa la `active`. Las que no se pueden abrir se avisan; si
    /// faltaban archivos de la sesión (`missing`), también.
    pub(crate) fn restore_session(&mut self, session: &[tabs::SessionTab], active: Option<usize>, missing: usize) {
        let mut opened = Vec::new();
        let mut failure = None;
        // Cada una pasa a ser la activa al abrirse, pero al lienzo solo va la que se queda.
        self.canvas_held = Some(false);
        for tab in session {
            let name = tab.path.to_string_lossy();
            let result = if filekind::opens_in_tab(&name) {
                // Un archivo de código se abre en la raíz de sitio con la que se guardó; una sesión
                // de antes, sin ella, en la de la página que ya está en el lienzo. Si ya no lo
                // contiene, en su carpeta.
                let root = tab.root.clone().or_else(|| self.site_root());
                let found = root.and_then(|root| Some((rel_within(&root, &tab.path)?, root)));
                let found = found.or_else(|| {
                    let dir = tab.path.parent()?.to_path_buf();
                    Some((rel_within(&dir, &tab.path)?, dir))
                });
                match found.and_then(|(rel, root)| self.load_buffer_in(&root, &rel)) {
                    Some(i) => {
                        let key = self.text_files[i].key.clone();
                        self.sync_tab_row();
                        Ok(tabs::TabId::File(key))
                    }
                    None => Err(t!("status.cannot_open", path = tab.path.display())),
                }
            } else {
                self.open_page_in(&tab.path, tab.root.clone()).map(|()| tabs::TabId::Page(self.page.id))
            };
            match result {
                Ok(id) => opened.push(Some(id)),
                Err(e) => {
                    failure.get_or_insert_with(|| t!("status.startup_open_failed", path = tab.path.display(), error = e));
                    opened.push(None);
                }
            }
        }
        if let Some(Some(tab)) = active.and_then(|a| opened.get(a)) {
            self.activate_tab(tab);
        }
        if self.canvas_held.take() == Some(true) {
            self.show_page();
        }
        self.sync_tab_row();
        if !self.page.filler {
            self.remember_current();
        }
        let missing = session_missing_note(missing);
        let before = Some(std::mem::take(&mut self.status)).filter(|s| !s.is_empty());
        self.status = [before, failure, missing].into_iter().flatten().collect::<Vec<_>>().join(" ");
    }

    /// Ejecuta `f` con la página inactiva `id` en `self.page` y después la devuelve a su sitio, sin
    /// llevarla al lienzo ni a las vistas: solo para lo que no las toca (guardarla, con
    /// `save_page(_, false)`). `None` si no está abierta.
    pub(crate) fn with_inactive_page<R>(&mut self, id: PageId, f: impl FnOnce(&mut Self) -> R) -> Option<R> {
        let i = self.pages.iter().position(|p| p.id == id)?;
        let shown = self.page.id;
        std::mem::swap(&mut self.page, &mut self.pages[i]);
        let result = f(self);
        if !put_page_back(&mut self.page, &mut self.pages, shown) {
            // No debería pasar: `f` cerró la página del lienzo. Antes que perder lo abierto, la que
            // se estaba usando pasa a ser la del lienzo.
            eprintln!("la página {shown} ya no está abierta: el lienzo pasa a la {}", self.page.id);
            debug_assert!(false, "{shown}");
            self.enter_page();
        }
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn an_untitled_page_is_named_by_its_number() {
        let mut page = Page::new(2, Document::parse("<p>x</p>"), None, None, FileEncoding::UTF8, Eol::Lf);
        assert_eq!(page.name(), t("app.new_file_name"), "sin número, el nombre de archivo nuevo");
        page.untitled = Some(3);
        assert_eq!(page.name(), t!("tabs.untitled", n = 3));
        assert!(page.name().contains('3') && !page.name().contains("tabs."), "{}", page.name());
        page.path = Some(PathBuf::from("web/contacto.html"));
        assert_eq!(page.name(), "contacto.html", "con ruta, el nombre del archivo");
    }

    #[test]
    fn a_missing_canvas_page_is_reported_not_a_crash() {
        let page = |id| Page::new(id, Document::parse("<p>x</p>"), None, None, FileEncoding::UTF8, Eol::Lf);
        let (mut current, mut pages) = (page(2), vec![page(1), page(3)]);
        assert!(put_page_back(&mut current, &mut pages, 1));
        assert_eq!((current.id, pages[0].id, pages[1].id), (1, 2, 3));
        assert!(!put_page_back(&mut current, &mut pages, 9));
        assert_eq!((current.id, pages[0].id, pages[1].id), (1, 2, 3), "no se toca nada");
    }

    #[test]
    fn a_message_from_an_old_canvas_never_reaches_another_page() {
        use CanvasFate::{Drop, Handle, LatePick, LateText};
        // La página actual llegó al lienzo en la carga 5 y va por la 7.
        let fate = |m: &FromWebview, v| canvas_message_fate(m, v, 7, 5);
        let select = FromWebview::Select { id: 3, at: None };
        let text = FromWebview::EditText { id: 3, text: "x".into() };
        assert_eq!((fate(&select, 7), fate(&select, 6), fate(&select, 4)), (Handle, LatePick, Drop));
        assert_eq!((fate(&text, 7), fate(&text, 6), fate(&text, 4)), (Handle, Drop, LateText));
        let rich = FromWebview::EditRich { from: vec![3], blocks: vec![], keep: false };
        assert_eq!((fate(&rich, 7), fate(&rich, 6), fate(&rich, 4)), (Handle, Drop, LateText));
        let draft = FromWebview::EditRichDraft { from: vec![3], blocks: vec![] };
        assert_eq!((fate(&draft, 7), fate(&draft, 6), fate(&draft, 4)), (Handle, Drop, Drop));
        for m in [FromWebview::Undo, FromWebview::Redo, FromWebview::Delete, FromWebview::Copy, FromWebview::Paste] {
            assert_eq!((fate(&m, 7), fate(&m, 6), fate(&m, 4)), (Handle, Handle, Drop), "{m:?}");
        }
        for m in [FromWebview::Save, FromWebview::CloseActiveTab, FromWebview::ZoomCanvas { step: 1 }] {
            assert_eq!((fate(&m, 6), fate(&m, 4)), (Handle, Handle), "{m:?}");
        }
    }

    #[test]
    fn a_late_pick_finds_the_element_by_its_place() {
        let doc = Document::parse("<body><h1>a</h1><p>uno</p><p>dos</p></body>");
        let p = doc.outline().into_iter().filter(|i| !i.text && doc.tag(i.id).as_deref() == Some("p")).last().unwrap().id;
        let key = doc.structural_key(p).unwrap();
        let pick = |tag: &str, key: &[usize]| late_pick(&doc, &FromWebview::Select { id: 99_999, at: Some((tag.into(), key.to_vec())) });
        assert_eq!(pick("p", &key), Some(p));
        assert_eq!(pick("h2", &key), None, "ahí hay otra etiqueta");
        assert_eq!(pick("p", &[0, 9, 9]), None);
        assert_eq!(late_pick(&doc, &FromWebview::Select { id: p, at: None }), None, "sin posición no se adivina");
    }

    #[test]
    fn late_canvas_text_goes_to_its_page_unless_it_cannot() {
        let mut page = Page::new(3, Document::parse("<p>uno</p>"), None, None, FileEncoding::UTF8, Eol::Lf);
        let p = page.doc.outline().into_iter().find(|i| !i.text && page.doc.tag(i.id).as_deref() == Some("p")).unwrap().id;
        assert_eq!(apply_late_text(&mut page, p, "dos"), None);
        assert!(page.doc.to_saved_html().html.contains("<p>dos</p>") && page.dirty && page.undo_log.len() == 1);
        assert_eq!(apply_late_text(&mut page, p, "dos"), None);
        assert_eq!(page.undo_log.len(), 1, "el mismo texto no es un cambio");
        let _ = apply_late_text(&mut page, 99_999, "x");
        assert_eq!(page.undo_log.len(), 1, "un elemento que no existe no cambia nada");
    }

    #[test]
    fn late_formatting_goes_to_its_page() {
        let mut page = Page::new(3, Document::parse("<p>uno</p><h2>t</h2>"), None, None, FileEncoding::UTF8, Eol::Lf);
        let (p, h2) = (page.doc.find_tag("p").unwrap(), page.doc.find_tag("h2").unwrap());
        page.selection = Some(h2);
        let half = |text: &str| serde_json::json!({ "n": 1, "id": p, "tag": "p", "kids": [{ "n": 2, "tag": "strong", "kids": [text] }] });
        let blocks: Vec<RichNode> = serde_json::from_value(serde_json::json!([half("u"), half("no")])).unwrap();
        assert_eq!(apply_late_rich(&mut page, &[p], &blocks), None);
        assert_eq!(page.doc.to_saved_html().html, "<p><strong>u</strong></p>\n<p><strong>no</strong></p><h2>t</h2>");
        assert!(page.dirty && page.undo_log.len() == 1);
        assert_eq!(page.selection.and_then(|id| page.doc.tag(id)).as_deref(), Some("h2"), "lo elegido sigue siéndolo");
        assert!(apply_late_rich(&mut page, &[99_999], &blocks).is_some_and(|why| why.starts_with('⚠')));
        assert_eq!(page.undo_log.len(), 1);
    }

    #[test]
    fn late_canvas_text_respects_the_template() {
        let mut page = Page::new(5, Document::parse(crate::tests::INSTANCE), Some(PathBuf::from("a.html")), None, FileEncoding::UTF8, Eol::Lf);
        let before = page.doc.to_saved_html().html;
        let title = page.doc.outline().into_iter().find(|i| !i.text && page.doc.tag(i.id).as_deref() == Some("title")).unwrap().id;
        assert_eq!(apply_late_text(&mut page, title, "otro"), Some(t("status.template_locked")));
        assert_eq!(page.doc.to_saved_html().html, before);
    }

    #[test]
    fn late_code_reaches_its_own_page_as_an_undo_step() {
        let html = "<p>uno</p>\r\n<p>dos</p>\r\n";
        let mut page = Page::new(3, Document::parse(html), None, None, FileEncoding::UTF8, Eol::CrLf);
        page.code_text = html.into();
        page.code_dirty = false;
        // El mismo texto no es un cambio.
        assert_eq!(apply_late_source(&mut page, "<p>uno</p>\n<p>dos</p>\n"), None);
        assert!(!page.dirty && page.undo_log.is_empty());
        assert_eq!(apply_late_source(&mut page, "<p>uno</p>\n<p>tres</p>\n"), None);
        assert_eq!(page.doc.to_saved_html().html, "<p>uno</p>\r\n<p>tres</p>\r\n");
        assert!(page.dirty && page.undo_log.len() == 1);
        // La página cambió después por otro camino: lo tardío no lo pisa.
        page.code_dirty = true;
        assert_eq!(apply_late_source(&mut page, "<p>viejo</p>\n"), None);
        assert!(page.doc.to_saved_html().html.contains("tres"));
    }

    #[test]
    fn late_code_respects_what_the_template_locks() {
        let mut page = Page::new(5, Document::parse(crate::tests::INSTANCE), Some(PathBuf::from("a.html")), None, FileEncoding::UTF8, Eol::Lf);
        page.code_text = crate::tests::INSTANCE.into();
        page.code_dirty = false;
        let before = page.doc.to_saved_html().html;
        let edited = format!("{}<p>fuera</p>", eol::view_text(crate::tests::INSTANCE));
        assert_eq!(apply_late_source(&mut page, &edited), Some(t("status.template_locked")));
        assert_eq!(page.doc.to_saved_html().html, before);
    }

    /// Una página con un elemento de biblioteca dentro de un `<div>`.
    fn with_item() -> Page {
        let html = "<!DOCTYPE html>\n<html><head><title>x</title></head><body>\n<h1>Uno</h1>\n<div><!-- #BeginLibraryItem \"/Library/pie.lbi\" -->\
            <footer><p>Hola</p></footer><!-- #EndLibraryItem --></div>\n</body></html>\n";
        Page::new(6, Document::parse(html), Some(PathBuf::from("a.html")), None, FileEncoding::UTF8, Eol::Lf)
    }

    #[test]
    fn a_library_item_is_guarded() {
        let mut page = with_item();
        let before = page.doc.to_saved_html().html;
        let (h1, p, div) = (page.doc.find_tag("h1").unwrap(), page.doc.find_tag("p").unwrap(), page.doc.find_tag("div").unwrap());
        let text = |id, s: &str| Box::new(SetText::new(id, s.into()));
        let why = match execute_guarded(&mut page, text(p, "Adiós"), Guard::Design) {
            Ran::Refused { why, .. } => why,
            _ => panic!("cambió el elemento"),
        };
        assert_eq!(why, t!("status.library_locked", file = "/Library/pie.lbi"));
        assert_eq!(page.doc.to_saved_html().html, before);
        assert!(matches!(execute_guarded(&mut page, text(h1, "Dos"), Guard::Design), Ran::Done(_)));
        assert!(matches!(execute_guarded(&mut page, text(p, "Adiós"), Guard::Unlocked), Ran::Done(_)));
        // Entero sí se quita.
        assert!(matches!(execute_guarded(&mut page, Box::new(DeleteNode::new(div)), Guard::Design), Ran::Done(_)));
    }

    #[test]
    fn replacing_inside_an_item_is_locked() {
        let mut page = with_item();
        let text = page.doc.to_saved_html().html;
        let len = eol::view_text(&text).encode_utf16().count();
        let why = t!("status.library_locked", file = "/Library/pie.lbi");
        assert_eq!(replace_page_text(&mut page, len, &text.replace("Hola", "Adiós"), REPLACE_IN_SITE), SiteReplace::Locked(why));
        assert_eq!(replace_page_text(&mut page, len, &text.replace("Uno", "Dos"), REPLACE_IN_SITE), SiteReplace::Done);
    }

    #[test]
    fn late_code_edit_is_not_for_the_active_tab() {
        use tabs::TabId;
        let page = TabId::Page(3);
        let sheet = TabId::File(PathBuf::from(r"C:\web\css\a.css"));
        assert!(code_edit_target(Some(&page), "p:3"));
        assert!(code_edit_target(Some(&sheet), &sheet.encode()));
        // Lo que la vista de código escribió antes de cambiar de pestaña no es de la activa.
        assert!(!code_edit_target(Some(&page), "p:2"));
        assert!(!code_edit_target(Some(&page), &sheet.encode()));
        assert!(!code_edit_target(Some(&sheet), "p:3"));
        assert!(!code_edit_target(None, "p:3"));
        assert!(!code_edit_target(Some(&page), ""));
    }

    #[test]
    fn closing_the_active_buffer_leaves_no_active_file_behind() {
        let (css, page) = (Path::new("c:/web/css/a.css"), Path::new("c:/web/x.html"));
        // El búfer que se quita era el activo (p. ej. una página puesta al día por su plantilla
        // que pasa a ser página al reemplazar en el sitio): la pestaña activa tiene que cambiar.
        assert!(closes_active_file(Some(page), page));
        // Otro búfer activo, o ninguno (la página del lienzo): no cambia nada.
        assert!(!closes_active_file(Some(css), page));
        assert!(!closes_active_file(None, page));
    }

    #[test]
    fn a_site_replace_respects_what_the_template_fixes() {
        let mut page = Page::new(5, Document::parse(crate::tests::INSTANCE), Some(PathBuf::from("a.html")), None, FileEncoding::UTF8, Eol::Lf);
        let view = eol::view_text(&page.doc.to_saved_html().html).into_owned();
        let len = view.encode_utf16().count();
        // El pie lo fija la plantilla: no se cambia, y la página sigue como estaba.
        let locked = view.replace("<footer>Pie común</footer>", "<footer>Pie nuevo</footer>");
        assert_eq!(replace_page_text(&mut page, len, &locked, REPLACE_IN_SITE), SiteReplace::Locked(t("status.template_locked")));
        assert!(!page.dirty && page.undo_log.is_empty());
        assert_eq!(page.doc.to_saved_html().html, crate::tests::INSTANCE);
        // Dentro de su región editable, sí.
        let free = view.replace("Pie común propio", "Pie nuevo propio");
        assert_eq!(replace_page_text(&mut page, len, &free, REPLACE_IN_SITE), SiteReplace::Done);
        assert!(page.dirty);
    }

    #[test]
    fn opening_an_already_open_page_finds_it_by_key() {
        let base = std::env::temp_dir().join(format!("tk-find-page-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("web").join("blog")).unwrap();
        fs::write(base.join("web").join("index.html"), "").unwrap();
        fs::write(base.join("web").join("blog").join("x.html"), "").unwrap();
        let pages = vec![
            (1, None),
            (2, Some(base.join("web").join("index.html"))),
            (5, Some(base.join("web").join("blog").join("x.html"))),
        ];
        // El mismo archivo por otro camino (y, en Windows, con otras mayúsculas) es la misma página.
        let key = site::file_key(&base.join("web").join("blog").join("..").join("index.html"));
        assert_eq!(find_page(&pages, &key), Some(2));
        if cfg!(windows) {
            assert_eq!(find_page(&pages, &site::file_key(&base.join("WEB").join("BLOG").join("X.HTML"))), Some(5));
        }
        assert_eq!(find_page(&pages, &site::file_key(&base.join("web").join("otra.html"))), None);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn an_open_page_follows_a_rename_or_is_left_without_a_file() {
        // Ella misma, o la carpeta que la contiene: pasa a la ruta nueva.
        assert_eq!(fate_on_rename("contacto.html", "contacto.html", "contact.html", false, None), PageFate::Moves("contact.html".into()));
        assert_eq!(fate_on_rename("blog/x.html", "blog", "notas", true, None), PageFate::Moves("notas/x.html".into()));
        assert_eq!(fate_on_rename("index.html", "contacto.html", "contact.html", false, None), PageFate::Stays);
        // Renombrar A a B con B abierta: B fue a la Papelera y su página queda sin archivo.
        assert_eq!(fate_on_rename("b.html", "a.html", "b.html", false, Some(false)), PageFate::Gone);
        assert_eq!(fate_on_rename("viejo/p.html", "nuevo", "viejo", true, Some(true)), PageFate::Gone);
        // …y la que se renombra a B sí pasa a B.
        assert_eq!(fate_on_rename("a.html", "a.html", "b.html", false, Some(false)), PageFate::Moves("b.html".into()));
        // Borrar: lo de dentro de lo borrado queda sin archivo.
        assert_eq!(fate_on_delete("blog/x.html", "blog", true), PageFate::Gone);
        assert_eq!(fate_on_delete("blog/x.html", "blog/x.html", false), PageFate::Gone);
        assert_eq!(fate_on_delete("blogs.html", "blog", true), PageFate::Stays);
    }

    #[test]
    fn a_session_file_keeps_the_root_of_an_open_page_that_holds_it_or_its_folder() {
        let base = std::env::temp_dir().join(format!("tk-session-root-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("web").join("css")).unwrap();
        fs::create_dir_all(base.join("otro")).unwrap();
        fs::write(base.join("web").join("css").join("a.css"), "").unwrap();
        fs::write(base.join("suelto.css"), "").unwrap();
        let roots = vec![base.join("otro"), base.join("web")];
        assert_eq!(session_file_root(&base.join("web").join("css").join("a.css"), &roots), Some(base.join("web")));
        if cfg!(windows) {
            assert_eq!(session_file_root(&base.join("WEB").join("CSS").join("A.css"), &roots), Some(base.join("web")));
        }
        // Sin página que lo contenga: su carpeta.
        assert_eq!(session_file_root(&base.join("suelto.css"), &roots), Some(base.clone()));
        assert_eq!(session_file_root(&base.join("suelto.css"), &[]), Some(base.clone()));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn saving_the_filler_page_gives_it_a_tab() {
        let mut row = tabs::TabRow::default();
        let mut page = Page::new(11, Document::parse("<p>x</p>"), Some(PathBuf::from("a.html")), None, FileEncoding::UTF8, Eol::Lf);
        page.filler = true;
        adopt_saved_filler(&mut page, &mut row);
        assert!(!page.filler);
        assert_eq!(row.order(), &[tabs::TabId::Page(11)]);
        assert_eq!(row.active(), Some(&tabs::TabId::Page(11)));
        // Una página corriente no cambia.
        let mut other = Page::new(12, Document::parse("<p>x</p>"), Some(PathBuf::from("b.html")), None, FileEncoding::UTF8, Eol::Lf);
        adopt_saved_filler(&mut other, &mut row);
        assert_eq!(row.order(), &[tabs::TabId::Page(11)]);
    }

    #[test]
    fn late_text_for_the_retired_filler_page_gives_it_a_tab() {
        let mut filler = Page::new(0, Document::parse("<p>uno</p>"), None, None, FileEncoding::UTF8, Eol::Lf);
        filler.filler = true;
        filler.code_text = "<p>uno</p>".into();
        filler.code_dirty = false;
        let (mut pages, mut retired, mut row) = (Vec::new(), Some(filler), tabs::TabRow::default());
        row.open(tabs::TabId::Page(1));
        let mut late = |retired: &mut Option<Page>, pages: &mut Vec<Page>, html: &str| {
            with_late_page(pages, retired, &mut row, |p| p.id == 0, |p| apply_late_source(p, html))
        };
        // Sin cambios sigue siendo de relleno: no aparece ninguna pestaña.
        assert_eq!(late(&mut retired, &mut pages, "<p>uno</p>"), Some(None));
        assert!(retired.is_some() && pages.is_empty());
        assert_eq!(late(&mut retired, &mut pages, "<p>dos</p>"), Some(None));
        assert!(retired.is_none());
        assert!(pages[0].dirty && !pages[0].filler && pages[0].untitled == Some(1));
        assert!(pages[0].doc.to_saved_html().html.contains("dos"));
        // Lo siguiente que llegue ya va a la página abierta.
        assert_eq!(late(&mut retired, &mut pages, "<p>tres</p>"), Some(None));
        assert_eq!((pages.len(), pages[0].untitled), (1, Some(1)));
        assert_eq!(row.order(), &[tabs::TabId::Page(1), tabs::TabId::Page(0)]);
        assert_eq!(row.active(), Some(&tabs::TabId::Page(1)), "la que se abrió sigue activa");
    }

    #[test]
    fn the_missing_session_files_note_agrees_in_number() {
        assert_eq!(session_missing_note(0), None);
        let one = session_missing_note(1).unwrap();
        assert!(one.contains("1 file") && !one.contains("files"), "{one}");
        let two = session_missing_note(2).unwrap();
        assert!(two.contains("2 files"), "{two}");
    }
}
