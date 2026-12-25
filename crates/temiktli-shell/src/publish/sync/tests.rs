//! Con un servidor de memoria al que se le pueden pedir fallos.

use super::*;
use std::fs;

/// Un servidor de mentira: los archivos con su fecha, las carpetas, y lo que se le pida que falle.
#[derive(Default)]
pub(crate) struct Memory {
    pub files: BTreeMap<String, (Vec<u8>, Option<i64>)>,
    pub dirs: BTreeSet<String>,
    /// `"op ruta"` que falla siempre (`list sub`, `write a.txt`).
    pub fail: Vec<String>,
    /// Tras esta operación (`"write a.txt"`), se corta: todo falla desde ahí.
    pub cut_at: Option<String>,
    pub dead: bool,
    pub clock: i64,
    pub log: Vec<String>,
    /// Lo que un servidor mentiroso mete en el listado de la raíz.
    pub lies: Vec<String>,
    /// Las carpetas cuya lista no acaba nunca.
    pub endless: Vec<String>,
    /// El aviso que deja escribir cada archivo.
    pub note: BTreeMap<String, String>,
    pub noted: Vec<String>,
}

impl Memory {
    pub(crate) fn put(&mut self, path: &str, bytes: &[u8]) {
        self.clock += 1;
        for (i, _) in path.match_indices('/') {
            self.dirs.insert(path[..i].to_string());
        }
        self.files.insert(path.to_string(), (bytes.to_vec(), Some(self.clock)));
    }

    fn op(&mut self, op: &str) -> Result<(), RemoteError> {
        self.log.push(op.to_string());
        if self.cut_at.as_deref() == Some(op) {
            self.dead = true;
        }
        if self.dead || self.fail.iter().any(|f| f == op) {
            return Err(RemoteError::Other("corte".into()));
        }
        Ok(())
    }
}

impl Remote for Memory {
    fn list(&mut self, dir: &str) -> Result<Vec<Entry>, RemoteError> {
        self.op(&format!("list {dir}"))?;
        if self.endless.iter().any(|d| d == dir) {
            return Err(RemoteError::TooMuch);
        }
        if !dir.is_empty() && !self.dirs.contains(dir) {
            return Err(RemoteError::NotFound);
        }
        let child = |p: &&String| split(p).0 == dir;
        let dirs = self.dirs.iter().filter(child).map(|p| Entry { path: p.clone(), dir: true, size: 0, mtime: None });
        let files = self.files.iter().filter(|(p, _)| child(p)).map(|(p, (b, m))| Entry { path: p.clone(), dir: false, size: b.len() as u64, mtime: *m });
        let lies = self.lies.iter().filter(|_| dir.is_empty()).map(|p| Entry { path: p.clone(), dir: false, size: 4, mtime: Some(1) });
        Ok(dirs.chain(files).chain(lies).collect())
    }

    fn read(&mut self, path: &str) -> Result<Vec<u8>, RemoteError> {
        self.op(&format!("read {path}"))?;
        self.files.get(path).map(|(b, _)| b.clone()).ok_or(RemoteError::NotFound)
    }

    fn write(&mut self, path: &str, bytes: &[u8]) -> Result<(), RemoteError> {
        self.op(&format!("write {path}"))?;
        self.put(path, bytes);
        self.noted.extend(self.note.get(path).cloned());
        Ok(())
    }

    fn notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.noted)
    }

    fn mkdir(&mut self, path: &str) -> Result<(), RemoteError> {
        self.op(&format!("mkdir {path}"))?;
        self.dirs.insert(path.to_string());
        Ok(())
    }

    fn remove_file(&mut self, path: &str) -> Result<(), RemoteError> {
        self.op(&format!("remove {path}"))?;
        self.files.remove(path).map(drop).ok_or(RemoteError::NotFound)
    }
}

/// Una papelera de mentira: una carpeta.
struct Bin(PathBuf);

impl Trash for Bin {
    fn send(&self, abs: &Path) -> Result<(), String> {
        fs::create_dir_all(&self.0).unwrap();
        fs::rename(abs, self.0.join(abs.file_name().unwrap())).map_err(|e| e.to_string())
    }
}

struct Site {
    root: PathBuf,
    base: PathBuf,
    synced: Synced,
    remote: Memory,
}

impl Site {
    fn new(name: &str) -> Site {
        let base = std::env::temp_dir().join(format!("tk-publish-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("sitio");
        fs::create_dir_all(&root).unwrap();
        Site { root, base, synced: Synced::new(), remote: Memory::default() }
    }

    fn file(&self, rel: &str, bytes: &[u8]) {
        let path = self.root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn local(&self, rel: &str) -> Option<Vec<u8>> {
        fs::read(self.root.join(rel)).ok()
    }

    fn compare_with(&mut self, excl: Exclusions) -> Comparison {
        let found = compare(&self.root, &mut self.remote, &self.synced, excl, &AtomicBool::new(false), &mut |_, _, _| {}).unwrap();
        for (rel, base) in &found.learned {
            remember(&mut self.synced, rel, base.clone());
        }
        found
    }

    fn compare(&mut self) -> Comparison {
        self.compare_with(Exclusions::default())
    }

    fn run(&mut self, todo: &[(Row, Action)]) -> Report {
        self.run_with(todo, &[], &AtomicBool::new(false))
    }

    fn run_with(&mut self, todo: &[(Row, Action)], dirty: &[&str], cancel: &AtomicBool) -> Report {
        let (root, store, bin) = (self.root.clone(), self.base.join("copias"), Bin(self.base.join("papelera")));
        let synced = &mut self.synced;
        let mut local = |job: LocalJob| apply_local(&root, &job, dirty.contains(&job.rel.as_str()), Some(&store), &bin).map(drop);
        execute(&root, &mut self.remote, todo, cancel, &mut local, &mut |rel, base| remember(synced, rel, base), &mut |_, _, _| {})
    }

    /// Lo marcado de serie.
    fn marked(&mut self) -> Vec<(Row, Action)> {
        self.compare().rows.into_iter().filter_map(|r| r.marked.map(|a| (r, a))).collect()
    }
}

fn remember(synced: &mut Synced, rel: &str, base: Option<Baseline>) {
    match base {
        Some(base) => synced.insert(rel.to_string(), base),
        None => synced.remove(rel),
    };
}

fn find<'a>(found: &'a Comparison, path: &str) -> &'a Row {
    found.rows.iter().find(|r| r.path == path).unwrap_or_else(|| panic!("falta {path}"))
}

fn one(found: &Comparison, path: &str, action: Action) -> Vec<(Row, Action)> {
    vec![(find(found, path).clone(), action)]
}

fn junction(from: &Path, to: &Path) {
    #[cfg(windows)]
    assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(from).arg(to).output().unwrap().status.success());
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, from).unwrap();
}

#[test]
fn the_first_comparison_marks_only_what_is_new_and_never_a_conflict() {
    let mut s = Site::new("primera");
    s.file("igual.txt", b"uno");
    s.file("distinto.txt", b"aqui");
    s.file("mismo-largo.txt", b"abc");
    s.file("solo-aqui.txt", b"a");
    s.file("index.html.bak", b"copia");
    s.remote.put("igual.txt", b"uno");
    s.remote.put("distinto.txt", b"alli distinto");
    s.remote.put("mismo-largo.txt", b"xyz");
    s.remote.put("sub/solo-alli.txt", b"r");
    let found = s.compare();
    let view = |p: &str| (find(&found, p).status, find(&found, p).marked);
    assert_eq!(view("igual.txt"), (Status::Equal, None));
    assert_eq!(view("distinto.txt"), (Status::Conflict, None));
    assert_eq!(view("mismo-largo.txt"), (Status::Conflict, None));
    assert_eq!(view("solo-aqui.txt"), (Status::OnlyLocal, Some(Action::Up)));
    assert_eq!(view("index.html.bak"), (Status::OnlyLocal, None));
    assert_eq!(view("sub/solo-alli.txt"), (Status::OnlyRemote, Some(Action::Down)));
    assert!(s.synced.contains_key("igual.txt") && !s.synced.contains_key("distinto.txt"));
    assert!(!s.remote.log.contains(&"read distinto.txt".to_string()), "con otro tamaño no hace falta leer");
}

#[test]
fn after_syncing_each_side_is_told_apart_and_deletions_are_never_marked() {
    let mut s = Site::new("despues");
    for name in ["a", "b", "c", "d", "e", "f"] {
        s.file(name, b"base");
    }
    let todo = s.marked();
    assert_eq!((todo.len(), s.run(&todo).done.len()), (6, 6));
    assert!(s.marked().is_empty());
    s.file("a", b"nuevo aqui");
    s.remote.put("b", b"nuevo alli");
    s.file("c", b"aqui");
    s.remote.put("c", b"alli");
    fs::remove_file(s.root.join("d")).unwrap();
    s.remote.files.remove("e");
    // Mismo tamaño y otra fecha, pero el mismo contenido: sigue igual.
    s.remote.put("f", b"base");
    let found = s.compare();
    let view = |p: &str| (find(&found, p).status, find(&found, p).marked);
    assert_eq!(view("a"), (Status::Upload, Some(Action::Up)));
    assert_eq!(view("b"), (Status::Download, Some(Action::Down)));
    assert_eq!(view("c"), (Status::Conflict, None));
    assert_eq!(view("d"), (Status::OnlyRemote, None));
    assert_eq!(view("e"), (Status::OnlyLocal, None));
    assert_eq!(view("f").0, Status::Equal);
}

#[test]
fn a_download_keeps_what_was_there_and_replaces_it_whole() {
    let mut s = Site::new("bajar");
    s.file("a.html", b"mio");
    s.remote.put("a.html", b"del servidor");
    let found = s.compare();
    let todo = one(&found, "a.html", Action::Down);
    assert_eq!(s.run(&todo).done.len(), 1);
    assert_eq!(s.local("a.html").unwrap(), b"del servidor");
    let kept = crate::backups::original(Some(&s.base.join("copias")), &s.root.join("a.html")).unwrap();
    assert_eq!(fs::read(kept).unwrap(), b"mio");
    assert_eq!(fs::read_dir(&s.root).unwrap().count(), 1, "sin temporales");
    assert_eq!(find(&s.compare(), "a.html").status, Status::Equal);
}

#[test]
fn nothing_is_overwritten_if_it_changed_after_comparing() {
    let mut s = Site::new("cambio");
    for name in ["subir", "bajar", "borrar-alli", "borrar-aqui"] {
        s.file(name, b"base");
    }
    let todo = s.marked();
    s.run(&todo);
    s.file("subir", b"mio 1");
    s.remote.put("bajar", b"suyo 1");
    fs::remove_file(s.root.join("borrar-alli")).unwrap();
    s.remote.files.remove("borrar-aqui");
    s.file("nuevo", b"n");
    let found = s.compare();
    let todo = [
        one(&found, "subir", Action::Up),
        one(&found, "bajar", Action::Down),
        one(&found, "borrar-alli", Action::DelRemote),
        one(&found, "borrar-aqui", Action::DelLocal),
        one(&found, "nuevo", Action::Up),
    ]
    .concat();
    // Todo cambia entre la comparación y el botón.
    s.remote.put("subir", b"de otro");
    s.file("bajar", b"recien guardado");
    s.remote.put("borrar-alli", b"de otro");
    s.remote.put("borrar-aqui", b"de vuelta");
    s.remote.put("NUEVO", b"de otro");
    let report = s.run(&todo);
    assert!(report.done.is_empty() && report.failed.len() == 5, "{report:?}");
    assert_eq!(s.remote.files["subir"].0, b"de otro");
    assert_eq!(s.local("bajar").unwrap(), b"recien guardado");
    assert_eq!(s.remote.files["borrar-alli"].0, b"de otro");
    assert!(s.local("borrar-aqui").is_some() && !s.remote.files.contains_key("nuevo"));
    // Lo que se recordaba sigue valiendo: ahora son conflictos, y lo borrado aquí no vuelve solo.
    let found = s.compare();
    assert_eq!((find(&found, "subir").status, find(&found, "subir").marked), (Status::Conflict, None));
    assert_eq!((find(&found, "borrar-alli").status, find(&found, "borrar-alli").marked), (Status::Conflict, None));
}

#[test]
fn the_same_size_and_date_is_still_read_before_overwriting() {
    let mut s = Site::new("misma-fecha");
    s.file("a", b"base");
    let todo = s.marked();
    s.run(&todo);
    s.file("a", b"mio");
    let found = s.compare();
    let date = s.remote.files["a"].1;
    s.remote.files.insert("a".into(), (b"otra".to_vec(), date));
    let report = s.run(&one(&found, "a", Action::Up));
    assert_eq!((report.done.len(), report.failed.len()), (0, 1));
    assert_eq!(s.remote.files["a"].0, b"otra");
    // La fecha engañó una vez: ahora se lee.
    assert_eq!(find(&s.compare(), "a").status, Status::Conflict);
}

#[test]
fn deletions_happen_only_when_chosen_and_local_ones_go_to_the_bin() {
    let mut s = Site::new("borrar");
    s.file("aqui", b"1");
    s.remote.put("alli", b"2");
    let found = s.compare();
    let todo = [one(&found, "aqui", Action::DelLocal), one(&found, "alli", Action::DelRemote)].concat();
    let report = s.run(&todo);
    assert_eq!(report.done.len(), 2, "{report:?}");
    assert!(s.local("aqui").is_none() && s.remote.files.is_empty());
    assert_eq!(fs::read(s.base.join("papelera/aqui")).unwrap(), b"1");
}

#[test]
fn an_unsaved_tab_is_not_overwritten_nor_deleted() {
    let mut s = Site::new("sin-guardar");
    s.file("a", b"mio");
    s.remote.put("a", b"suyo");
    s.file("b", b"b");
    let found = s.compare();
    let todo = [one(&found, "a", Action::Down), one(&found, "b", Action::DelLocal)].concat();
    let report = s.run_with(&todo, &["a", "b"], &AtomicBool::new(false));
    assert_eq!(report.failed.len(), 2);
    assert!(report.failed.iter().all(|f| f.2 == t!("tool.remote.err_unsaved")));
    assert_eq!((s.local("a").unwrap(), s.local("b").unwrap()), (b"mio".to_vec(), b"b".to_vec()));
}

#[test]
fn a_cut_halfway_says_what_was_done_and_remembers_only_that() {
    let mut s = Site::new("corte");
    for name in ["a", "b", "c"] {
        s.file(name, b"x");
    }
    let todo = s.marked();
    s.remote.cut_at = Some("write b".into());
    let report = s.run(&todo);
    let names = |v: &[(Action, String)]| v.iter().map(|(_, p)| p.clone()).collect::<Vec<_>>();
    assert!(report.lost && !report.cancelled);
    assert_eq!(names(&report.done), ["a"]);
    assert_eq!(report.failed.len(), 1);
    assert_eq!(names(&report.pending), ["c"]);
    assert_eq!(s.synced.keys().collect::<Vec<_>>(), ["a"]);
}

#[test]
fn one_failure_does_not_stop_the_rest_and_cancel_leaves_them_untried() {
    let mut s = Site::new("cancelar");
    for name in ["a", "b", "c"] {
        s.file(name, b"x");
    }
    let todo = s.marked();
    s.remote.fail = vec!["write a".into()];
    let report = s.run(&todo);
    assert_eq!((report.failed.len(), report.done.len(), report.lost), (1, 2, false));
    let report = s.run_with(&todo, &[], &AtomicBool::new(true));
    assert!(report.cancelled && report.done.is_empty() && report.pending.len() == 3);
}

#[test]
fn an_incomplete_listing_is_never_read_as_missing() {
    let mut s = Site::new("incompleto");
    s.file("sub/a", b"x");
    s.file("sub/b", b"x");
    let todo = s.marked();
    s.run(&todo);
    s.remote.fail = vec!["list sub".into()];
    let found = s.compare();
    assert!(found.rows.iter().all(|r| r.status == Status::Blocked && r.actions.is_empty()), "{:?}", found.rows);
    assert_eq!(found.warnings.len(), 1);
    assert_eq!(s.synced.len(), 2, "y no se olvida nada");
    // Con la raíz no se compara nada.
    s.remote.fail = vec!["list ".into()];
    assert!(matches!(
        compare(&s.root, &mut s.remote, &s.synced, Exclusions::default(), &AtomicBool::new(false), &mut |_, _, _| {}),
        Err(Stop::Remote(_))
    ));
}

#[test]
fn exclusions_hide_both_sides() {
    let mut s = Site::new("excluidos");
    for name in [".git/config", "sub/node_modules/x.js", "a.temiktli-tmp", "Templates/t.dwt", "Library/l.lbi", ".htaccess"] {
        s.file(name, b"x");
        s.remote.put(&format!("r/{name}"), b"x");
        s.remote.put(name, b"y");
    }
    s.remote.put("Sub.7.temiktli-tmp", b"y");
    let paths = |c: &Comparison| c.rows.iter().map(|r| r.path.clone()).filter(|p| !p.starts_with("r/")).collect::<Vec<_>>();
    assert_eq!(paths(&s.compare()), [".htaccess", "Library/l.lbi", "Templates/t.dwt"]);
    assert_eq!(paths(&s.compare_with(Exclusions { templates: true, library: true })), [".htaccess"]);
    assert!(!s.remote.log.iter().any(|l| l.contains(".git") || l.contains("node_modules")), "ni se listan");
}

#[test]
fn hostile_names_from_the_server_never_reach_the_disk() {
    let mut s = Site::new("nombres");
    for name in ["../fuera", "a/../../fuera", "c:x", "con", "NUL.txt", "a\\..\\b", "punto.", "COM¹"] {
        s.remote.lies.push(name.to_string());
    }
    let found = s.compare();
    assert!(found.rows.is_empty() && found.warnings.len() == 8, "{:?} {:?}", found.rows, found.warnings);
    // Aunque alguien lo pidiera, el disco no se deja.
    for name in ["../fuera", "c:x", "a\\b", "con", "/etc/x"] {
        assert!(confined(&s.root, name).is_err(), "{name}");
    }
    assert!(!s.base.join("fuera").exists());
}

#[test]
fn names_that_differ_only_in_case_are_left_alone() {
    let mut s = Site::new("mayusculas");
    s.file("Img/a.png", b"x");
    s.file("Uno.txt", b"x");
    s.remote.put("img/a.png", b"y");
    s.remote.put("uno.txt", b"y");
    s.remote.put("dos.txt", b"1");
    s.remote.put("DOS.txt", b"2");
    let found = s.compare();
    assert_eq!(found.rows.len(), 6);
    assert!(found.rows.iter().all(|r| r.status == Status::Blocked && r.note == "case"), "{:?}", found.rows);
}

#[test]
fn links_and_junctions_are_neither_followed_nor_written_through() {
    let mut s = Site::new("uniones");
    let outside = s.base.join("fuera");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("secreto"), b"s").unwrap();
    s.remote.put("enlace/secreto", b"otro");
    s.remote.put("luego/nuevo", b"n");
    let found = s.compare();
    let todo = one(&found, "luego/nuevo", Action::Down);
    junction(&s.root.join("enlace"), &outside);
    // Una unión puesta después de comparar.
    junction(&s.root.join("luego"), &outside);
    let report = s.run(&todo);
    assert_eq!((report.done.len(), report.failed.len()), (0, 1), "{report:?}");
    assert!(!outside.join("nuevo").exists());
    let found = s.compare();
    assert!(found.rows.iter().all(|r| r.status == Status::Blocked), "{:?}", found.rows);
    assert_eq!(fs::read(outside.join("secreto")).unwrap(), b"s");
}

/// Una subida cortada puede dejar el archivo apartado y nada en su sitio: se dice cuál.
#[test]
fn what_a_cut_upload_left_aside_is_told() {
    let mut s = Site::new("apartado");
    s.remote.put("sub/.falta.html.temiktli-1a.old", b"antes");
    s.remote.put(".esta.html.temiktli-1a.old", b"antes");
    s.remote.put("esta.html", b"ahora");
    let found = s.compare();
    assert_eq!(found.warnings.len(), 1, "{:?}", found.warnings);
    assert!(found.warnings[0].starts_with("sub/.falta.html.temiktli-1a.old: ") && found.warnings[0].contains("sub/falta.html"));
}

#[test]
fn a_server_that_lists_too_much_stops_the_comparison() {
    use crate::transport::{MAX_ENTRIES, MAX_LISTING};
    let stopped = |site: &mut Site| {
        let found = compare(&site.root, &mut site.remote, &site.synced, Exclusions::default(), &AtomicBool::new(false), &mut |_, _, _| {});
        matches!(found, Err(Stop::Remote(RemoteError::TooMuch)))
    };
    let mut site = Site::new("sin-fin");
    site.remote.put("a.txt", b"a");
    site.remote.put("sub/b.txt", b"b");
    assert!(!stopped(&mut site));
    // Una carpeta cuya lista no acaba: no es una carpeta más que no se puede leer.
    site.remote.endless = vec!["sub".into()];
    assert!(stopped(&mut site));
    site.remote.endless.clear();
    // Entre todas las carpetas también hay un tope, y cuenta lo que no se sincroniza.
    site.remote.lies = (0..=MAX_ENTRIES).map(|i| format!("x{i}.temiktli-tmp")).collect();
    assert!(stopped(&mut site));
    site.remote.lies = (0..20).map(|i| format!("{i}{}", "a".repeat(MAX_LISTING / 10))).collect();
    assert!(stopped(&mut site));
}

#[test]
fn what_a_good_upload_leaves_to_tell_goes_with_its_file() {
    let mut site = Site::new("avisos");
    site.file("a.txt", b"a");
    site.file("b.txt", b"b");
    site.remote.note.insert("a.txt".into(), "ojo".into());
    let todo = site.marked();
    let report = site.run(&todo);
    assert_eq!(report.done.len(), 2);
    assert_eq!(report.notes, [(Action::Up, "a.txt".to_string(), "ojo".to_string())]);
}
