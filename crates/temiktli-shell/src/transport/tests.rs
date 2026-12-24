//! Las pruebas de las conexiones: lo común aquí; cada protocolo, contra un servidor mínimo que
//! corre dentro de la propia prueba, en `127.0.0.1`.

use super::*;
use std::collections::BTreeMap;
use std::path::PathBuf;

mod ftps_server;
mod sftp_server;

pub(super) const PASSWORD: &str = "s3creta-Ñ-de-prueba";

pub(super) fn temp(name: &str) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!("temiktli-transport-{name}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Una conexión a un servidor de prueba, con un id propio para que los secretos no se mezclen.
pub(super) fn connection(protocol: Protocol, port: u16) -> Connection {
    static N: AtomicU64 = AtomicU64::new(0);
    let id = format!("prueba-{}", N.fetch_add(1, Ordering::Relaxed));
    Connection { id, name: "Prueba".into(), protocol, host: "127.0.0.1".into(), port: Some(port), user: "ana".into(), ..Default::default() }
}

/// Los nombres de las pruebas, con los archivos de `root` y lo que contienen.
pub(super) fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            if e.path().is_dir() {
                dirs.push(e.path());
            } else {
                let rel = e.path().strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
                out.insert(rel, std::fs::read(e.path()).unwrap());
            }
        }
    }
    out
}

/// Lo que se puede hacer una vez dentro, igual en los dos protocolos. `root` tiene la carpeta
/// remota `web` con `enlace` y `especial`, que el servidor dice que son un enlace y una tubería.
pub(super) fn exercise(remote: &mut dyn Remote, root: &Path) {
    let mut names: Vec<(String, bool, u64)> = remote.list("").unwrap().into_iter().map(|e| (e.path, e.dir, e.size)).collect();
    names.sort();
    assert_eq!(names, [(".htaccess".into(), false, 1), ("index.html".into(), false, 5), ("sub".into(), true, 0)]);
    let inside = remote.list("sub").unwrap();
    assert_eq!(inside.len(), 1);
    assert_eq!((inside[0].path.as_str(), inside[0].mtime.is_some()), ("sub/con espacios.txt", true));

    assert_eq!(remote.read("index.html").unwrap(), b"viejo");
    assert_eq!(remote.read("no.html"), Err(RemoteError::NotFound));
    assert_eq!(remote.read("no/no.html"), Err(RemoteError::NotFound));
    assert_eq!(remote.list("no"), Err(RemoteError::NotFound));

    let big: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    remote.write("index.html", &big).unwrap();
    assert_eq!(remote.read("index.html").unwrap(), big);
    remote.write("vacio.txt", b"").unwrap();
    assert_eq!(remote.read("vacio.txt").unwrap(), b"");
    remote.write("sub/lf.txt", b"a\nb\r\n").unwrap();
    assert_eq!(remote.read("sub/lf.txt").unwrap(), b"a\nb\r\n");

    remote.mkdir("nueva").unwrap();
    remote.mkdir("nueva").unwrap();
    remote.mkdir("nueva/dentro").unwrap();
    remote.write("nueva/dentro/a.css", b"a{}").unwrap();
    assert!(remote.mkdir("index.html").is_err());
    remote.remove_file("nueva/dentro/a.css").unwrap();
    assert_eq!(remote.remove_file("nueva/dentro/a.css"), Err(RemoteError::NotFound));

    // Ni enlaces, ni archivos especiales, ni carpetas como si fueran archivos.
    for path in ["enlace", "especial", "sub"] {
        assert!(remote.read(path).is_err(), "leer {path}");
        assert!(remote.write(path, b"x").is_err(), "escribir {path}");
        assert!(remote.remove_file(path).is_err(), "borrar {path}");
    }
    assert!(remote.list("enlace").is_err() && remote.write("enlace/x", b"x").is_err());

    // Nada que salga de la carpeta ni que cuele órdenes.
    for path in ["", "../fuera", "sub/../../fuera", "/etc/passwd", "a\\b", "a\nDELE index.html", "a\r", "a\0b", "a//b", "."] {
        assert!(remote.read(path).is_err(), "{path:?}");
        assert!(remote.write(path, b"x").is_err(), "{path:?}");
        assert!(remote.remove_file(path).is_err(), "{path:?}");
        assert!(remote.mkdir(path).is_err(), "{path:?}");
        assert!(path.is_empty() || remote.list(path).is_err(), "{path:?}");
    }

    let left: Vec<String> = files(&root.join("web")).into_keys().collect();
    assert_eq!(left, [".htaccess", "enlace", "especial", "index.html", "sub/con espacios.txt", "sub/lf.txt", "vacio.txt"]);
    assert!(!root.join("fuera").exists());
}

pub(super) fn site(name: &str) -> PathBuf {
    let root = temp(name);
    std::fs::create_dir_all(root.join("web/sub")).unwrap();
    for (path, text) in [("web/index.html", "viejo"), ("web/.htaccess", "x"), ("web/sub/con espacios.txt", "y"), ("web/enlace", "z"), ("web/especial", "z")] {
        std::fs::write(root.join(path), text).unwrap();
    }
    root
}

#[test]
fn only_plain_names_and_relative_paths_are_accepted() {
    for ok in ["a", "a.html", ".htaccess", "con espacios", "ñandú", "..a", "a..", "c:x"] {
        assert!(ok_name(ok), "{ok:?}");
    }
    for bad in ["", ".", "..", "a/b", "a\\b", "a\nb", "a\rb", "a\0b", "a\tb"] {
        assert!(!ok_name(bad), "{bad:?}");
    }
    assert_eq!(segments("a/b/c").unwrap(), ["a", "b", "c"]);
    assert!(segments("a/").is_err() && segments("/a").is_err());
}

#[test]
fn a_connection_with_a_bad_server_user_or_folder_is_refused() {
    let good = connection(Protocol::Sftp, 22);
    assert!(check_connection(&good).is_ok());
    assert!(check_connection(&Connection { remote_dir: "/var/www/html".into(), ..good.clone() }).is_ok());
    for bad in [
        Connection { host: "".into(), ..good.clone() },
        Connection { host: "otro@ejemplo".into(), ..good.clone() },
        Connection { host: "ejemplo.org/x".into(), ..good.clone() },
        Connection { port: Some(0), ..good.clone() },
        Connection { user: "".into(), ..good.clone() },
        Connection { user: "ana\r\nDELE x".into(), ..good.clone() },
        Connection { remote_dir: "a/../..".into(), ..good.clone() },
        Connection { remote_dir: "a\nb".into(), ..good.clone() },
    ] {
        assert!(check_connection(&bad).is_err(), "{bad:?}");
    }
}

/// El secreto va ligado a quién se le manda.
#[test]
fn the_secret_is_not_found_once_the_server_the_user_or_the_way_in_changes() {
    let base = connection(Protocol::Ftps, 2121);
    secrets::keep(&base.account(), PASSWORD, true);
    assert_eq!(secrets::lookup(&base.account()).as_deref(), Some(PASSWORD));
    for changed in [
        Connection { host: "otro.example".into(), ..base.clone() },
        Connection { port: Some(2122), ..base.clone() },
        Connection { user: "eva".into(), ..base.clone() },
        Connection { protocol: Protocol::Sftp, ..base.clone() },
        Connection { protocol: Protocol::Sftp, key_file: Some("k".into()), ..base.clone() },
    ] {
        assert_eq!(secrets::lookup(&changed.account()), None, "{changed:?}");
    }
    // El nombre y la carpeta no cambian a quién se le manda.
    let renamed = Connection { name: "otra".into(), remote_dir: "x".into(), host: "127.0.0.1".into(), ..base.clone() };
    assert_eq!(renamed.account(), base.account());
}

#[derive(Default)]
struct FakeFs {
    files: BTreeMap<String, &'static str>,
    /// Los cambios de nombre que fallan, contando desde 1.
    failing: Vec<usize>,
    renames: usize,
}

impl Swap for FakeFs {
    fn rename(&mut self, from: &str, to: &str) -> Result<(), RemoteError> {
        self.renames += 1;
        if self.failing.contains(&self.renames) || self.files.contains_key(to) {
            return Err(RemoteError::Other("no".into()));
        }
        let data = self.files.remove(from).ok_or(RemoteError::NotFound)?;
        self.files.insert(to.to_string(), data);
        Ok(())
    }
    fn exists(&mut self, path: &str) -> Result<bool, RemoteError> {
        Ok(self.files.contains_key(path))
    }
    fn delete(&mut self, path: &str) -> Result<(), RemoteError> {
        self.files.remove(path).map(drop).ok_or(RemoteError::NotFound)
    }
}

fn swap(failing: &[usize]) -> (Result<(), RemoteError>, Vec<(String, &'static str)>) {
    let mut fs = FakeFs { files: [("a".to_string(), "viejo"), ("temporal-nuevo".to_string(), "nuevo")].into(), failing: failing.to_vec(), renames: 0 };
    let result = swap_in(&mut fs, "temporal-nuevo", "a", "copia-vieja");
    (result, fs.files.into_iter().collect())
}

#[test]
fn replacing_a_file_never_leaves_the_user_without_the_old_one() {
    let at = |name: &str, text| (name.to_string(), text);
    // El servidor no renombra encima: se aparta el anterior y luego se quita.
    assert_eq!(swap(&[]), (Ok(()), vec![at("a", "nuevo")]));
    // No se deja apartar: todo como estaba (el temporal queda, y se dice).
    let (result, left) = swap(&[2]);
    assert!(matches!(&result, Err(RemoteError::Other(m)) if m.contains("copia-vieja")), "{result:?}");
    assert_eq!(left, [at("a", "viejo"), at("temporal-nuevo", "nuevo")]);
    // No entra el nuevo: vuelve el anterior.
    let (result, left) = swap(&[3]);
    assert_eq!((result, left), (Err(RemoteError::Other("no".into())), vec![at("a", "viejo")]));
    // Tampoco vuelve: se dice dónde quedaron los dos.
    let (result, left) = swap(&[3, 4]);
    assert!(matches!(&result, Err(RemoteError::Other(m)) if m.contains("copia-vieja") && m.contains("temporal-nuevo")), "{result:?}");
    assert_eq!(left, [at("copia-vieja", "viejo"), at("temporal-nuevo", "nuevo")]);
}

#[test]
fn the_temporary_names_sit_next_to_the_file_and_fit_the_server() {
    let (temp, old) = side_names("sub/index.html");
    assert!(temp.starts_with("sub/.index.html.temiktli-") && temp.ends_with(".tmp") && old.ends_with(".old"), "{temp} {old}");
    let (again, _) = side_names("sub/index.html");
    assert_ne!(temp, again);
    let long = "ñ".repeat(127);
    let (temp, _) = side_names(&long);
    assert!(temp.len() <= 255 && segments(&temp).is_ok(), "{}", temp.len());
}

#[test]
fn the_dates_of_the_server_are_read_as_utc() {
    assert_eq!(epoch(1970, 1, 1, 0, 0, 0), 0);
    assert_eq!(epoch(2026, 1, 2, 3, 4, 5), 1_767_323_045);
    assert_eq!(epoch(2024, 2, 29, 12, 0, 0), 1_709_208_000);
}

#[test]
fn the_connections_of_a_site_are_read_from_the_config_and_a_bad_one_does_not_lose_the_rest() {
    let dir = temp("config");
    let (mine, other) = (dir.join("sitio"), dir.join("otro"));
    let path = dir.join("config.json");
    let of = |site: &Path, name: &str| Connection { name: name.into(), site: site.to_string_lossy().into_owned(), ..connection(Protocol::Sftp, 22) };
    let mut cfg = config::Config { language: Some("es".into()), connections: vec![of(&mine, "a"), of(&other, "b")], ..Default::default() };
    config::save(&path, &cfg).unwrap();
    assert_eq!(connections_in(&path, &mine.join(".")).iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["a"]);
    cfg.connections.clear();
    config::save(&path, &cfg).unwrap();
    assert!(!std::fs::read_to_string(&path).unwrap().contains("connections"));
    std::fs::write(&path, r#"{"language":"es","connections":[{"protocol":"telnet"},{"name":"c","site":"x"},7]}"#).unwrap();
    let loaded = config::load(&path);
    assert_eq!((loaded.language.as_deref(), loaded.connections.len()), (Some("es"), 1));
}

/// Publicar de principio a fin a través de `remote`: comparar, hacer lo elegido y volver a comparar.
/// `root` es como en `exercise`.
pub(super) fn publish(remote: &mut dyn Remote, root: &Path) {
    use crate::publish::sync::{self, Action, Status, Synced};
    use std::sync::atomic::AtomicBool;
    let web = root.join("web");
    let here = temp("publicar");
    let put = |dir: &Path, rel: &str, text: &str| {
        std::fs::create_dir_all(dir.join(rel).parent().unwrap()).unwrap();
        std::fs::write(dir.join(rel), text).unwrap();
    };
    // Lo que deja una subida cortada, y el anterior que se apartó: ni se bajan ni se borran.
    put(&web, ".index.html.temiktli-1a2b.tmp", "a medias");
    put(&web, "sub/.a.css.temiktli-1a2b.old", "apartado");
    put(&here, "index.html", "nuevo de aquí");
    put(&here, "nueva/dentro/á b.css", "a{}");

    let (cancel, mut synced) = (AtomicBool::new(false), Synced::new());
    let mut quiet = |_: usize, _: usize, _: &str| {};
    let found = sync::compare(&here, remote, &synced, Default::default(), &cancel, &mut quiet).unwrap();
    let seen: Vec<_> = found.rows.iter().map(|r| (r.path.as_str(), r.status, r.marked)).collect();
    assert_eq!(
        seen,
        [
            (".htaccess", Status::OnlyRemote, Some(Action::Down)),
            ("index.html", Status::Conflict, None),
            ("nueva/dentro/á b.css", Status::OnlyLocal, Some(Action::Up)),
            ("sub/con espacios.txt", Status::OnlyRemote, Some(Action::Down)),
        ]
    );
    let todo: Vec<_> = found.rows.iter().map(|r| (r.clone(), r.marked.unwrap_or(Action::Up))).collect();
    let mut local = |job: sync::LocalJob| {
        let dest = here.join(&job.rel);
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        std::fs::write(dest, job.bytes.unwrap()).map_err(|e| e.to_string())
    };
    let mut record = |rel: &str, base: Option<sync::Baseline>| {
        synced.insert(rel.to_string(), base.unwrap());
    };
    let report = sync::execute(&here, remote, &todo, &cancel, &mut local, &mut record, &mut quiet);
    assert!(report.failed.is_empty() && report.pending.is_empty() && report.done.len() == 4, "{report:?}");
    assert_eq!(std::fs::read_to_string(web.join("index.html")).unwrap(), "nuevo de aquí");
    assert_eq!(std::fs::read_to_string(web.join("nueva/dentro/á b.css")).unwrap(), "a{}");
    assert_eq!(std::fs::read(here.join("sub/con espacios.txt")).unwrap(), std::fs::read(web.join("sub/con espacios.txt")).unwrap());
    assert!(web.join(".index.html.temiktli-1a2b.tmp").exists() && web.join("sub/.a.css.temiktli-1a2b.old").exists());

    let again = sync::compare(&here, remote, &synced, Default::default(), &cancel, &mut quiet).unwrap();
    assert!(again.rows.iter().all(|r| r.status == Status::Equal), "{:?}", again.rows);

    // Borrar allí lo que ya no está aquí: solo si se elige.
    std::fs::remove_file(here.join("index.html")).unwrap();
    let gone = sync::compare(&here, remote, &synced, Default::default(), &cancel, &mut quiet).unwrap();
    let row = gone.rows.iter().find(|r| r.path == "index.html").unwrap();
    assert_eq!((row.status, row.marked), (Status::OnlyRemote, None));
    let todo = [(row.clone(), Action::DelRemote)];
    let report = sync::execute(&here, remote, &todo, &cancel, &mut |_| Err("no toca".into()), &mut |_, _| {}, &mut quiet);
    assert!(report.done.len() == 1 && !web.join("index.html").exists(), "{report:?}");
}
