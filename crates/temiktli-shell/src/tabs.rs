//! Modelo puro de la fila de pestañas y de la sesión (Fase 19): qué pestañas hay, en qué orden,
//! cuál está activa y qué se reabre al arrancar. Nada de esto toca el disco ni la interfaz.

use crate::recent::same_file;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Identificador de una página abierta (estable mientras dura la sesión).
pub type PageId = u64;

/// Una pestaña: una página del documento o un archivo de código (por su ruta absoluta).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TabId {
    Page(PageId),
    File(PathBuf),
}

impl TabId {
    /// El texto con el que viaja por los mensajes de los webviews: `p:<id>` o `f:<ruta>`.
    pub fn encode(&self) -> String {
        match self {
            TabId::Page(id) => format!("p:{id}"),
            TabId::File(path) => format!("f:{}", path.to_string_lossy()),
        }
    }

    /// Lo contrario de `encode`; `None` si el texto no es una pestaña.
    pub fn decode(s: &str) -> Option<TabId> {
        if let Some(id) = s.strip_prefix("p:") {
            id.parse().ok().map(TabId::Page)
        } else {
            s.strip_prefix("f:").filter(|p| !p.is_empty()).map(|p| TabId::File(PathBuf::from(p)))
        }
    }
}

/// La fila: pestañas en orden de apertura y cuál está activa.
#[derive(Default)]
pub struct TabRow {
    order: Vec<TabId>,
    active: Option<TabId>,
    /// La página que muestra el lienzo: la última página activa (sigue ahí con un archivo activo).
    last_page: Option<PageId>,
    /// Páginas por orden de activación, la más reciente al final (para elegir `last_page` al cerrar).
    seen: Vec<PageId>,
    next_untitled: u32,
}

impl TabRow {
    /// Añade la pestaña al final si no está, y la activa.
    pub fn open(&mut self, tab: TabId) {
        if !self.order.contains(&tab) {
            self.order.push(tab.clone());
        }
        self.activate(&tab);
    }

    /// Añade la pestaña al final si no está, sin activarla.
    pub fn add(&mut self, tab: TabId) {
        if !self.order.contains(&tab) {
            self.order.push(tab);
        }
    }

    /// Activa una pestaña abierta; `false` si no está.
    pub fn activate(&mut self, tab: &TabId) -> bool {
        if !self.order.contains(tab) {
            return false;
        }
        if let TabId::Page(id) = tab {
            self.seen.retain(|s| s != id);
            self.seen.push(*id);
            self.last_page = Some(*id);
        }
        self.active = Some(tab.clone());
        true
    }

    /// Quita la pestaña. Si era la activa, activa la vecina de la derecha (si no, la de la
    /// izquierda) y la devuelve; `None` si no era la activa o si la fila queda vacía.
    pub fn close(&mut self, tab: &TabId) -> Option<TabId> {
        let at = self.order.iter().position(|t| t == tab)?;
        self.order.remove(at);
        if let TabId::Page(id) = tab {
            self.seen.retain(|s| s != id);
            if self.last_page == Some(*id) {
                self.last_page = self.seen.last().copied();
            }
        }
        if self.active.as_ref() != Some(tab) {
            return None;
        }
        self.active = self.order.get(at).or_else(|| at.checked_sub(1).and_then(|i| self.order.get(i))).cloned();
        if let Some(TabId::Page(id)) = &self.active {
            self.seen.retain(|s| s != id);
            self.seen.push(*id);
            self.last_page = Some(*id);
        }
        self.active.clone()
    }

    /// Deja como pestañas de archivo las de `keys` (los búferes abiertos): quita las que ya no
    /// están y añade al final, sin activarlas, las nuevas. Si se quita la activa, la fila queda sin
    /// activa: quien sincroniza sabe cuál lo es ahora.
    pub fn sync_files(&mut self, keys: &[PathBuf]) {
        let gone = |t: &TabId| matches!(t, TabId::File(k) if !keys.contains(k));
        if self.active.as_ref().is_some_and(gone) {
            self.active = None;
        }
        self.order.retain(|t| !gone(t));
        for key in keys {
            let tab = TabId::File(key.clone());
            if !self.order.contains(&tab) {
                self.order.push(tab);
            }
        }
    }

    pub fn order(&self) -> &[TabId] {
        &self.order
    }

    #[cfg(test)]
    pub fn active(&self) -> Option<&TabId> {
        self.active.as_ref()
    }

    /// La pestaña que queda `step` lugares después (o antes, si es negativo) de `from`, de forma
    /// circular. Si `from` no está en la fila (la página de relleno), adelante da la primera y
    /// atrás la última; `None` si la fila está vacía.
    pub fn step(&self, from: &TabId, step: i32) -> Option<TabId> {
        let n = self.order.len() as i64;
        if n == 0 {
            return None;
        }
        let to = match self.order.iter().position(|t| t == from) {
            Some(i) => (i as i64 + i64::from(step)).rem_euclid(n),
            None if step < 0 => n - 1,
            None => 0,
        };
        self.order.get(to as usize).cloned()
    }

    pub fn last_page(&self) -> Option<PageId> {
        self.last_page
    }

    /// El número del siguiente «Sin título N»: 1, 2, 3… y no se reutiliza.
    pub fn untitled_name(&mut self) -> u32 {
        self.next_untitled += 1;
        self.next_untitled
    }
}

/// Las pestañas con archivo que se reabren al arrancar (ver `config::Config::session`).
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
pub struct Session {
    #[serde(default)]
    pub tabs: Vec<SessionTab>,
    /// Índice (en `tabs`) de la pestaña activa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<usize>,
}

impl Session {
    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }
}

/// Una pestaña de la sesión: el archivo y la raíz del sitio con la que estaba abierto.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct SessionTab {
    pub path: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<PathBuf>,
}

/// La sesión de una fila de pestañas: por cada una, su ruta y su raíz de sitio (`None` en las
/// páginas sin guardar, que no entran). `active` es la posición de la activa en `tabs`; si la activa
/// no entra, queda la última anterior que sí entra (o ninguna).
pub fn session_of(tabs: &[(Option<PathBuf>, Option<PathBuf>)], active: Option<usize>) -> Session {
    let mut kept = Vec::new();
    let mut chosen = None;
    for (i, (path, root)) in tabs.iter().enumerate() {
        let Some(path) = path else { continue };
        kept.push(SessionTab { path: path.clone(), root: root.clone() });
        if active.is_some_and(|a| i <= a) {
            chosen = Some(kept.len() - 1);
        }
    }
    Session { tabs: kept, active: chosen }
}

/// Qué abrir al arrancar: las pestañas de la sesión que siguen existiendo (según `exists`), la
/// posición de la activa y cuántas faltaban. Si la activa ya no existe pasa a la siguiente que
/// exista (o, si no hay, a la anterior). El argumento de la línea de órdenes se añade al final y
/// queda activo; si ya estaba en la sesión no se duplica, solo se activa.
pub fn startup_tabs(
    arg: Option<PathBuf>,
    session: &Session,
    exists: impl Fn(&Path) -> bool,
) -> (Vec<SessionTab>, Option<usize>, usize) {
    let wanted = session.active.unwrap_or(0);
    let mut tabs = Vec::new();
    let mut active = None;
    let mut missing = 0;
    let mut before = None;
    for (i, tab) in session.tabs.iter().enumerate() {
        if !exists(&tab.path) {
            missing += 1;
            continue;
        }
        if i <= wanted {
            before = Some(tabs.len());
        }
        if active.is_none() && i >= wanted {
            active = Some(tabs.len());
        }
        tabs.push(tab.clone());
    }
    let mut active = active.or(before);
    if let Some(arg) = arg {
        match tabs.iter().position(|t| same_file(&t.path, &arg)) {
            Some(i) => active = Some(i),
            None => {
                // Una pestaña de la sesión que ya no estaba (la omitida) conserva su raíz.
                let root = session.tabs.iter().find(|t| same_file(&t.path, &arg)).and_then(|t| t.root.clone());
                tabs.push(SessionTab { path: arg, root });
                active = Some(tabs.len() - 1);
            }
        }
    }
    (tabs, active, missing)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(n: PageId) -> TabId {
        TabId::Page(n)
    }
    fn f(path: &str) -> TabId {
        TabId::File(PathBuf::from(path))
    }
    fn st(path: &str) -> SessionTab {
        SessionTab { path: PathBuf::from(path), root: None }
    }
    fn session(paths: &[&str], active: Option<usize>) -> Session {
        Session { tabs: paths.iter().map(|x| st(x)).collect(), active }
    }

    #[test]
    fn open_appends_and_activates() {
        let mut row = TabRow::default();
        row.open(p(1));
        row.open(f("a.css"));
        row.open(p(2));
        assert_eq!(row.order(), &[p(1), f("a.css"), p(2)]);
        assert_eq!(row.active(), Some(&p(2)));
        assert_eq!(row.last_page(), Some(2));
    }

    #[test]
    fn opening_an_open_tab_only_activates_it() {
        let mut row = TabRow::default();
        row.open(p(1));
        row.open(p(2));
        row.open(p(1));
        assert_eq!(row.order(), &[p(1), p(2)]);
        assert_eq!(row.active(), Some(&p(1)));
    }

    #[test]
    fn adding_a_tab_keeps_the_active_one() {
        let mut row = TabRow::default();
        row.open(p(1));
        // Una página abierta por «Reemplazar en el sitio»: al final, sin activarse.
        row.add(p(2));
        row.add(p(2));
        assert_eq!(row.order(), &[p(1), p(2)]);
        assert_eq!(row.active(), Some(&p(1)));
        assert_eq!(row.last_page(), Some(1));
    }

    #[test]
    fn activating_a_file_keeps_the_last_page() {
        let mut row = TabRow::default();
        row.open(p(1));
        row.open(f("a.css"));
        row.open(p(2));
        assert!(row.activate(&p(2)));
        assert!(row.activate(&f("a.css")));
        assert_eq!(row.last_page(), Some(2));
        assert!(!row.activate(&p(9)));
        assert_eq!(row.active(), Some(&f("a.css")));
    }

    #[test]
    fn closing_the_active_tab_activates_the_right_neighbour() {
        let mut row = TabRow::default();
        row.open(p(1));
        row.open(f("a.css"));
        row.open(p(2));
        row.activate(&f("a.css"));
        assert_eq!(row.close(&f("a.css")), Some(p(2)));
        assert_eq!(row.close(&p(2)), Some(p(1)));
        assert_eq!(row.close(&p(1)), None);
        assert_eq!(row.active(), None);
        assert!(row.order().is_empty());
    }

    #[test]
    fn closing_an_inactive_tab_keeps_the_active_one() {
        let mut row = TabRow::default();
        row.open(p(1));
        row.open(p(2));
        // Cerrar una inactiva no cambia la activa (y no devuelve nueva activa).
        assert_eq!(row.close(&p(1)), None);
        assert_eq!(row.active(), Some(&p(2)));
    }

    #[test]
    fn closing_the_last_page_moves_last_page_to_the_most_recent_open_page() {
        let mut row = TabRow::default();
        row.open(p(1));
        row.open(p(2));
        row.open(f("a.css"));
        row.activate(&p(1));
        row.activate(&p(2));
        row.activate(&f("a.css"));
        row.close(&p(2));
        assert_eq!(row.last_page(), Some(1));
        row.close(&p(1));
        assert_eq!(row.last_page(), None);
    }

    #[test]
    fn file_tabs_follow_the_open_buffers_without_moving_the_active_one() {
        let mut row = TabRow::default();
        row.open(p(1));
        row.open(f("a.css"));
        row.open(f("b.js"));
        row.activate(&p(1));
        // `b.js` se cerró por otro camino (borrado desde Archivos) y se abrió `c.css` sin activarlo.
        row.sync_files(&[PathBuf::from("a.css"), PathBuf::from("c.css")]);
        assert_eq!(row.order(), &[p(1), f("a.css"), f("c.css")]);
        assert_eq!(row.active(), Some(&p(1)));
        // Si se va la activa, la fila queda sin activa (quien la sincroniza decide cuál).
        row.activate(&f("a.css"));
        row.sync_files(&[PathBuf::from("c.css")]);
        assert_eq!(row.order(), &[p(1), f("c.css")]);
        assert_eq!(row.active(), None);
        assert_eq!(row.last_page(), Some(1));
    }

    #[test]
    fn stepping_walks_the_row_in_a_circle() {
        let mut row = TabRow::default();
        row.open(p(1));
        row.open(f("a.css"));
        row.open(p(2));
        assert_eq!(row.step(&p(1), 1), Some(f("a.css")));
        assert_eq!(row.step(&p(2), 1), Some(p(1)), "tras la última, la primera");
        assert_eq!(row.step(&p(1), -1), Some(p(2)), "antes de la primera, la última");
        assert_eq!(row.step(&p(2), -1), Some(f("a.css")));
        // Una pestaña que no está en la fila (la página de relleno): adelante, la primera; atrás, la última.
        assert_eq!(row.step(&p(9), 1), Some(p(1)));
        assert_eq!(row.step(&p(9), -1), Some(p(2)));
        assert_eq!(TabRow::default().step(&p(1), 1), None);
    }

    #[test]
    fn untitled_numbers_are_not_reused() {
        let mut row = TabRow::default();
        assert_eq!(row.untitled_name(), 1);
        assert_eq!(row.untitled_name(), 2);
        assert_eq!(row.untitled_name(), 3);
    }

    #[test]
    fn tab_ids_round_trip() {
        for id in [p(7), f("mi sitio/css:a b.css"), f(r"C:\web\a.css")] {
            assert_eq!(TabId::decode(&id.encode()), Some(id));
        }
        assert_eq!(p(7).encode(), "p:7");
        assert_eq!(TabId::decode("x:1"), None);
        assert_eq!(TabId::decode("p:no"), None);
        assert_eq!(TabId::decode(""), None);
    }

    fn always(_: &Path) -> bool {
        true
    }

    #[test]
    fn startup_tabs_restore_the_session_and_its_active_tab() {
        let s = session(&["a.html", "b.html", "c.html"], Some(1));
        assert_eq!(startup_tabs(None, &s, always), (s.tabs.clone(), Some(1), 0));
    }

    #[test]
    fn startup_tabs_skip_missing_files_and_count_them() {
        let s = session(&["a.html", "b.html", "c.html"], Some(1));
        let (tabs, active, missing) = startup_tabs(None, &s, |p| p != Path::new("b.html"));
        assert_eq!(tabs, vec![st("a.html"), st("c.html")]);
        assert_eq!((active, missing), (Some(1), 1));
    }

    #[test]
    fn startup_tabs_add_the_argument_as_active() {
        let s = session(&["a.html", "b.html", "c.html"], Some(0));
        let (tabs, active, missing) = startup_tabs(Some(PathBuf::from("d.html")), &s, always);
        assert_eq!(tabs, vec![st("a.html"), st("b.html"), st("c.html"), st("d.html")]);
        assert_eq!((active, missing), (Some(3), 0));
        let (tabs, active, _) = startup_tabs(Some(PathBuf::from("b.html")), &s, always);
        assert_eq!(tabs.len(), 3);
        assert_eq!(active, Some(1));
    }

    #[test]
    fn startup_tabs_with_no_session_and_no_argument_is_empty() {
        assert_eq!(startup_tabs(None, &Session::default(), always), (vec![], None, 0));
    }

    #[test]
    fn startup_tabs_with_only_an_argument_opens_just_it() {
        let (tabs, active, missing) = startup_tabs(Some(PathBuf::from("x.html")), &Session::default(), always);
        assert_eq!((tabs, active, missing), (vec![st("x.html")], Some(0), 0));
    }

    #[test]
    fn startup_tabs_fall_back_to_the_previous_when_no_later_file_exists() {
        let s = session(&["a.html", "b.html"], Some(1));
        let (tabs, active, _) = startup_tabs(None, &s, |p| p == Path::new("a.html"));
        assert_eq!((tabs, active), (vec![st("a.html")], Some(0)));
    }

    #[test]
    fn startup_tabs_with_an_active_index_out_of_range_activates_the_last_existing_tab() {
        let s = session(&["a.html", "b.html"], Some(7));
        assert_eq!(startup_tabs(None, &s, always), (s.tabs.clone(), Some(1), 0));
        let (tabs, active, _) = startup_tabs(None, &s, |p| p == Path::new("a.html"));
        assert_eq!((tabs, active), (vec![st("a.html")], Some(0)));
    }

    #[test]
    fn the_argument_that_is_a_missing_session_tab_keeps_its_root() {
        let mut s = session(&["a.html", "b.html"], Some(0));
        s.tabs[1].root = Some(PathBuf::from("site"));
        let (tabs, active, missing) = startup_tabs(Some(PathBuf::from("b.html")), &s, |p| p != Path::new("b.html"));
        assert_eq!(tabs, vec![st("a.html"), SessionTab { path: PathBuf::from("b.html"), root: Some(PathBuf::from("site")) }]);
        assert_eq!((active, missing), (Some(1), 1));
    }

    fn row(items: &[(Option<&str>, Option<&str>)]) -> Vec<(Option<PathBuf>, Option<PathBuf>)> {
        items.iter().map(|(p, r)| (p.map(PathBuf::from), r.map(PathBuf::from))).collect()
    }

    #[test]
    fn session_of_leaves_out_the_pages_without_a_path_and_moves_the_active_index() {
        let tabs = row(&[(Some("a.html"), Some("site")), (None, None), (Some("a.css"), None), (Some("b.html"), None)]);
        let s = session_of(&tabs, Some(3));
        assert_eq!(
            s,
            Session {
                tabs: vec![
                    SessionTab { path: PathBuf::from("a.html"), root: Some(PathBuf::from("site")) },
                    st("a.css"),
                    st("b.html"),
                ],
                active: Some(2),
            }
        );
    }

    #[test]
    fn session_of_with_an_untitled_page_active_points_at_the_last_earlier_tab_with_a_path() {
        let tabs = row(&[(Some("a.html"), None), (Some("b.html"), None), (None, None), (Some("c.html"), None)]);
        assert_eq!(session_of(&tabs, Some(2)).active, Some(1));
        let first = row(&[(None, None), (Some("a.html"), None)]);
        assert_eq!(session_of(&first, Some(0)).active, None);
        assert_eq!(session_of(&first, None).active, None);
    }

    #[test]
    fn session_of_a_row_with_nothing_saved_is_empty() {
        assert!(session_of(&row(&[(None, None)]), Some(0)).is_empty());
        assert!(session_of(&[], None).is_empty());
    }

    #[test]
    fn a_session_is_empty_without_tabs() {
        assert!(Session::default().is_empty());
        assert!(!session(&["a.html"], None).is_empty());
    }
}
