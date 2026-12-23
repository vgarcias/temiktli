//! Copias del original de cada archivo, fuera del sitio. Antes de sobrescribir un archivo por
//! primera vez, Temiktli guarda su original en la carpeta de copias (`backups`, en su carpeta
//! de datos), repitiendo debajo la ruta completa del archivo: quien sube la carpeta del sitio
//! tal cual no sube con ella un `config.php.bak`.

use crate::{filekind, fileops, site};
use std::path::{Component, Path, PathBuf, Prefix};
use temiktli_core::t;

/// La copia que se acaba de hacer del original de un archivo.
#[derive(Debug, PartialEq, Eq)]
pub enum Kept {
    /// En la carpeta de copias.
    Stored(PathBuf),
    /// Al lado del archivo, como `<nombre>.bak`: cuando la carpeta de copias no puede recibirla.
    Beside(PathBuf),
}

/// Dónde cae, dentro de `store`, lo que está en la ruta absoluta `abs`: `store` seguido de la
/// ruta entera. La unidad pasa a ser una carpeta con su letra en mayúscula y un recurso de red,
/// `UNC/servidor/recurso`; la forma resuelta de Windows (`\\?\D:\…`) da lo mismo que la normal.
/// `None` si la ruta no es absoluta, lleva `.` o `..`, o empieza de una forma que no se conoce.
pub fn mirror(store: &Path, abs: &Path) -> Option<PathBuf> {
    if !abs.is_absolute() {
        return None;
    }
    let mut out = store.to_path_buf();
    for part in abs.components() {
        match part {
            Component::Prefix(prefix) => match prefix.kind() {
                Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                    out.push((letter as char).to_ascii_uppercase().to_string());
                }
                Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
                    out.push("UNC");
                    out.push(server);
                    out.push(share);
                }
                _ => return None,
            },
            Component::RootDir => {}
            Component::Normal(name) => out.push(name),
            Component::CurDir | Component::ParentDir => return None,
        }
    }
    Some(out)
}

/// La copia de antes: `<nombre>.bak` junto al archivo.
pub fn beside(target: &Path) -> Option<PathBuf> {
    let mut name = target.file_name()?.to_os_string();
    name.push(".bak");
    Some(target.with_file_name(name))
}

/// El temporal en el que se escribe la copia que acabará en `to`.
fn tmp_of(to: &Path) -> PathBuf {
    let mut tmp = to.as_os_str().to_os_string();
    tmp.push(".temiktli-tmp");
    PathBuf::from(tmp)
}

/// Copia `from` en `to`, creando sus carpetas. La copia se escribe en un temporal junto a `to`
/// (`<nombre>.temiktli-tmp`) y solo entera pasa a llamarse `to`: ni un error ni un corte a media
/// copia dejan en `to` algo a medias, que más adelante pasaría por el original. Un temporal que
/// quedó de un corte anterior se descarta. `to` no debe existir como archivo.
fn copy_whole(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = tmp_of(to);
    let _ = std::fs::remove_file(&tmp);
    std::fs::copy(from, &tmp).and_then(|_| std::fs::rename(&tmp, to)).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Guarda una copia byte a byte de `target` antes de que Temiktli lo sobrescriba, y dice cuál
/// hizo. Solo la primera vez: si el archivo ya tiene copia —en la carpeta de copias `store` o,
/// de antes, a su lado— no se hace otra, y así la copia sigue siendo el original aunque se
/// guarde muchas veces. Si la carpeta de copias no puede recibirla (no hay, sin permiso, un
/// nombre que choca), va al lado del archivo. Un error significa que no hay copia en ningún
/// sitio: debe impedir guardar.
pub fn keep_original(store: Option<&Path>, target: &Path) -> Result<Option<Kept>, String> {
    if !target.is_file() {
        return Ok(None); // archivo nuevo: no hay nada que proteger
    }
    // Solo un archivo es una copia: una carpeta con ese nombre no guarda ningún original.
    let bak = beside(target);
    // Un corte durante una copia de reserva pudo dejar su temporal dentro del sitio, con parte
    // del original: se quita, vaya donde vaya esta copia.
    if let Some(stale) = bak.as_deref().map(tmp_of).filter(|t| t.is_file()) {
        let _ = std::fs::remove_file(stale);
    }
    if bak.as_deref().is_some_and(Path::is_file) {
        return Ok(None);
    }
    // La ruta se resuelve para que el mismo archivo, se llegue a él por donde se llegue, tenga
    // una sola copia.
    let dest = store.and_then(|s| mirror(s, &std::fs::canonicalize(target).ok()?));
    if let Some(dest) = dest {
        if dest.is_file() {
            return Ok(None);
        }
        if copy_whole(target, &dest).is_ok() {
            return Ok(Some(Kept::Stored(dest)));
        }
    }
    let bak = bak.ok_or_else(|| t("status.save_path_without_name"))?;
    copy_whole(target, &bak).map_err(|e| e.to_string())?;
    Ok(Some(Kept::Beside(bak)))
}

/// La copia que se guardó del original de `target`, si la hay: la de la carpeta de copias o, si
/// no, la de su lado (`keep_original` no hace la primera cuando ya hay una al lado).
pub fn original(store: Option<&Path>, target: &Path) -> Option<PathBuf> {
    let stored = store.and_then(|s| mirror(s, &std::fs::canonicalize(target).ok()?));
    stored.filter(|p| p.is_file()).or_else(|| beside(target).filter(|p| p.is_file()))
}

// ---------- Mudar las copias de antes ----------

/// ¿Es `rel` una copia de las de antes, de un archivo que Temiktli edita? Su nombre acaba en
/// `.bak` y, sin él, es de un tipo de la tabla (`index.html.bak` sí; `datos.sql.bak` no).
pub fn is_legacy(rel: &str) -> bool {
    let Some(cut) = rel.len().checked_sub(4) else { return false };
    match (rel.get(..cut), rel.get(cut..)) {
        (Some(file), Some(ext)) => ext.eq_ignore_ascii_case(".bak") && filekind::of(file).is_some(),
        _ => false,
    }
}

/// Las copias de antes que hay en el sitio `root`, con su ruta ya resuelta. Se mira el sitio
/// entero como lo hace «Comprobar enlaces»: sin lo oculto, sin enlaces simbólicos y sin
/// `node_modules` ni `target`.
pub fn legacy_in(root: &Path) -> Vec<PathBuf> {
    let mut all = Vec::new();
    fileops::walk_all(root, "", &mut all);
    legacy_among(root, &all)
}

/// Las copias de antes entre las entradas `all` del sitio `root`, con su ruta ya resuelta.
fn legacy_among(root: &Path, all: &[(String, bool)]) -> Vec<PathBuf> {
    all.iter()
        .filter(|(rel, is_dir)| !is_dir && is_legacy(rel))
        .filter_map(|(rel, _)| site::resolve_in_root(root, rel))
        .collect()
}

/// Cuántas copias de antes hay en `root`, como `legacy_in`, si se pueden contar mirando como
/// mucho `max_entries` entradas y durante `max_time`. `None` si el sitio es demasiado grande
/// para contarlo al abrir un menú.
pub fn count_legacy(root: &Path, max_entries: usize, max_time: std::time::Duration) -> Option<usize> {
    let until = std::time::Instant::now() + max_time;
    let mut all = Vec::new();
    let mut left = max_entries;
    fileops::walk_within(root, "", &mut all, &mut left, Some(until)).then(|| legacy_among(root, &all).len())
}

/// `dest` si ahí no hay nada; si no, `dest.2`, `dest.3`… el primero libre. Así mudar una copia
/// nunca pisa otra.
pub fn free_dest(dest: &Path) -> PathBuf {
    let mut free = dest.to_path_buf();
    let mut n = 1u32;
    while free.exists() {
        n += 1;
        let mut name = dest.as_os_str().to_os_string();
        name.push(format!(".{n}"));
        free = PathBuf::from(name);
    }
    free
}

/// Mueve copiando: el origen solo se borra con la copia ya escrita, y si no se puede borrar se
/// deshace la copia, para que no queden dos.
pub fn copy_then_remove(from: &Path, to: &Path) -> std::io::Result<()> {
    copy_whole(from, to)?;
    std::fs::remove_file(from).inspect_err(|_| {
        let _ = std::fs::remove_file(to);
    })
}

/// Mueve `from` a `to` (que no existe), creando sus carpetas. Entre unidades distintas no se
/// puede renombrar: entonces se copia y se borra.
pub fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::rename(from, to).or_else(|_| copy_then_remove(from, to))
}

/// Cuántas copias se mudaron y cuántas no se pudo (esas siguen donde estaban), con el motivo
/// del primer fallo de disco, si lo hubo.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Moved {
    pub moved: usize,
    pub failed: usize,
    pub first_error: Option<String>,
}

/// La ruta del archivo del que `bak` es la copia: la misma, sin el `.bak` final.
fn original_of(bak: &Path) -> Option<PathBuf> {
    let name = bak.file_name()?.to_str()?;
    Some(bak.with_file_name(name.get(..name.len().checked_sub(4)?)?))
}

/// Muda a la carpeta de copias `store` las copias de antes del sitio `root`: cada una va a
/// donde iría la copia de su archivo, exista este todavía o no.
pub fn move_legacy(store: &Path, root: &Path) -> Moved {
    let mut out = Moved::default();
    for bak in legacy_in(root) {
        // `legacy_in` da rutas ya resueltas: sin el `.bak`, es la del archivo. Una ruta que no
        // se sabe traducir cuenta como fallo, sin motivo de disco que decir.
        let done = match original_of(&bak).and_then(|file| mirror(store, &file)) {
            Some(dest) => move_file(&bak, &free_dest(&dest)).map_err(|e| e.to_string()),
            None => Err(String::new()),
        };
        match done {
            Ok(()) => out.moved += 1,
            Err(e) => {
                out.failed += 1;
                if out.first_error.is_none() && !e.is_empty() {
                    out.first_error = Some(e);
                }
            }
        }
    }
    out
}

// ---------- Abrir la carpeta de copias ----------

/// La carpeta que enseña «Abrir la carpeta de copias»: la del sitio `root` dentro de la carpeta
/// de copias si ya tiene alguna; si no, la carpeta de copias; `None` si aún no existe.
pub fn folder_to_open(store: &Path, root: Option<&Path>) -> Option<PathBuf> {
    root.and_then(|r| std::fs::canonicalize(r).ok())
        .and_then(|r| mirror(store, &r))
        .filter(|dir| dir.is_dir())
        .or_else(|| store.is_dir().then(|| store.to_path_buf()))
}

/// El explorador de archivos de Windows, en la carpeta del sistema: buscarlo por nombre miraría
/// antes en la carpeta del programa. Sin `SystemRoot`, por nombre.
#[cfg(windows)]
fn explorer_program() -> PathBuf {
    std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from("explorer"), |root| PathBuf::from(root).join("explorer.exe"))
}

/// `dir` entre comillas, como un solo argumento, sin pasar por texto: un nombre que no es
/// Unicode válido llega entero.
#[cfg(windows)]
fn quoted(dir: &Path) -> std::ffi::OsString {
    let mut out = std::ffi::OsString::from("\"");
    out.push(dir.as_os_str());
    out.push("\"");
    out
}

/// Abre `dir` en el explorador de archivos del sistema, sin esperar a que se cierre.
pub fn open_folder(dir: &Path) -> std::io::Result<()> {
    open_in_system(dir)
}

/// Abre `path` con lo que el sistema tenga para él (una carpeta en el explorador, un `.html` en
/// el navegador predeterminado), sin esperar a que se cierre.
pub fn open_in_system(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        // Entre comillas siempre: sin ellas, una coma en la ruta parte el argumento.
        let mut c = std::process::Command::new(explorer_program());
        c.raw_arg(quoted(path));
        c
    };
    #[cfg(not(windows))]
    let mut command = {
        let mut c = std::process::Command::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" });
        c.arg(path);
        c
    };
    let mut child = command.spawn()?;
    // Alguien tiene que recoger el proceso cuando acabe.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const ORIGINAL: &[u8] = b"<HTML lang=es>\r\n<p>sin cerrar";

    /// Una carpeta temporal con `site/` (con `index.html` y `css/`) y la ruta de una carpeta de
    /// copias que aún no existe: `(base, site, store)`.
    fn fixture(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("temiktli-test-bk-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let site = base.join("site");
        fs::create_dir_all(site.join("css")).unwrap();
        fs::write(site.join("index.html"), ORIGINAL).unwrap();
        let store = base.join("store");
        (base, site, store)
    }

    #[test]
    fn the_original_is_found_wherever_it_was_kept() {
        let (base, site, store) = fixture("original");
        let page = site.join("index.html");
        assert_eq!(original(Some(&store), &page), None);
        fs::write(site.join("index.html.bak"), "de antes").unwrap();
        assert_eq!(original(Some(&store), &page), Some(site.join("index.html.bak")));
        let kept = stored(&store, &page);
        fs::create_dir_all(kept.parent().unwrap()).unwrap();
        fs::write(&kept, ORIGINAL).unwrap();
        assert_eq!(original(Some(&store), &page), Some(kept));
        let _ = fs::remove_dir_all(&base);
    }

    /// Dónde debe quedar la copia de `file` (que existe).
    fn stored(store: &Path, file: &Path) -> PathBuf {
        mirror(store, &fs::canonicalize(file).unwrap()).unwrap()
    }

    #[cfg(windows)]
    #[test]
    fn mirror_repeats_the_whole_path() {
        let s = Path::new(r"C:\datos\backups");
        for (abs, want) in [
            (r"D:\sitio\css\main.css", r"C:\datos\backups\D\sitio\css\main.css"),
            (r"d:\x.html", r"C:\datos\backups\D\x.html"),
            (r"\\?\D:\sitio\a.html", r"C:\datos\backups\D\sitio\a.html"),
            (r"\\servidor\recurso\sitio\a.html", r"C:\datos\backups\UNC\servidor\recurso\sitio\a.html"),
            (r"\\?\UNC\servidor\recurso\sitio\a.html", r"C:\datos\backups\UNC\servidor\recurso\sitio\a.html"),
            (r"D:\", r"C:\datos\backups\D"),
        ] {
            assert_eq!(mirror(s, Path::new(abs)).as_deref(), Some(Path::new(want)), "{abs}");
        }
        for abs in [r"css\main.css", r"D:sitio\a.html", r"\sitio\a.html", r"D:\sitio\..\a.html"] {
            assert_eq!(mirror(s, Path::new(abs)), None, "{abs}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn mirror_repeats_the_whole_path_on_unix() {
        let s = Path::new("/datos/backups");
        assert_eq!(
            mirror(s, Path::new("/home/ana/sitio/a.html")).as_deref(),
            Some(Path::new("/datos/backups/home/ana/sitio/a.html"))
        );
        assert_eq!(mirror(s, Path::new("sitio/a.html")), None);
        assert_eq!(mirror(s, Path::new("/home/ana/../a.html")), None);
    }

    #[test]
    fn the_first_save_keeps_the_original_in_the_store() {
        let (base, site, store) = fixture("first");
        let file = site.join("index.html");
        let want = stored(&store, &file);

        assert_eq!(keep_original(Some(&store), &file), Ok(Some(Kept::Stored(want.clone()))));
        assert_eq!(fs::read(&want).unwrap(), ORIGINAL);
        assert!(!site.join("index.html.bak").exists());

        // Tras guardar (el archivo cambia), la copia sigue siendo el original.
        fs::write(&file, "<html>normalizado</html>").unwrap();
        assert_eq!(keep_original(Some(&store), &file), Ok(None));
        assert_eq!(fs::read(&want).unwrap(), ORIGINAL);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn copy_whole_replaces_a_stale_temporary() {
        let (base, site, _) = fixture("staletmp");
        let to = site.join("css").join("copia.html");
        // Un corte anterior dejó el temporal a medias.
        fs::write(site.join("css").join("copia.html.temiktli-tmp"), "basura").unwrap();
        copy_whole(&site.join("index.html"), &to).unwrap();
        assert_eq!(fs::read(&to).unwrap(), ORIGINAL);
        assert!(!site.join("css").join("copia.html.temiktli-tmp").exists());
        // El temporal no pasa nunca por una copia de antes.
        assert!(!is_legacy("copia.html.temiktli-tmp") && !is_legacy("index.html.bak.temiktli-tmp"));
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn a_stale_temporary_beside_the_file_does_not_stay_in_the_site() {
        let (base, site, store) = fixture("staleside");
        // Un corte durante una copia de reserva dejó, dentro del sitio, parte del original.
        let stale = site.join("index.html.bak.temiktli-tmp");
        fs::write(&stale, "<HTML lang=es>\r\n<p>sin").unwrap();
        let file = site.join("index.html");
        assert_eq!(keep_original(Some(&store), &file), Ok(Some(Kept::Stored(stored(&store, &file)))));
        assert!(!stale.exists());
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn copy_whole_leaves_nothing_when_the_source_is_missing() {
        let (base, site, _) = fixture("nosource");
        let to = site.join("css").join("copia.html");
        assert!(copy_whole(&site.join("no-existe.html"), &to).is_err());
        assert!(!to.exists());
        assert!(!site.join("css").join("copia.html.temiktli-tmp").exists());
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn a_folder_named_like_the_bak_is_not_a_copy() {
        let (base, site, store) = fixture("bakdir");
        fs::create_dir(site.join("index.html.bak")).unwrap();
        let file = site.join("index.html");
        let want = stored(&store, &file);
        assert_eq!(keep_original(Some(&store), &file), Ok(Some(Kept::Stored(want.clone()))));
        assert_eq!(fs::read(&want).unwrap(), ORIGINAL);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn without_any_place_for_the_copy_keep_original_fails() {
        let (base, site, store) = fixture("noplace");
        // Ni la carpeta de copias (es un archivo) ni el lado del archivo (hay una carpeta .bak).
        fs::write(&store, "no soy una carpeta").unwrap();
        fs::create_dir(site.join("index.html.bak")).unwrap();
        let file = site.join("index.html");
        assert!(keep_original(Some(&store), &file).is_err());
        assert_eq!(fs::read(&file).unwrap(), ORIGINAL);
        let _ = fs::remove_dir_all(base);
    }

    #[cfg(windows)]
    #[test]
    fn copy_then_remove_undoes_the_copy_when_the_source_stays() {
        let (base, site, _) = fixture("ctrro");
        let from = site.join("index.html");
        let to = site.join("css").join("copia.html");
        // Otro programa tiene el origen abierto sin dejar borrarlo (Rust sí borra un archivo de
        // solo lectura en Windows, así que eso no serviría).
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        let held = fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(&from).unwrap();
        let result = copy_then_remove(&from, &to);
        drop(held);
        assert!(result.is_err());
        assert!(!to.exists());
        assert_eq!(fs::read(&from).unwrap(), ORIGINAL);
        let _ = fs::remove_dir_all(base);
    }

    #[cfg(unix)]
    #[test]
    fn copy_then_remove_undoes_the_copy_when_the_source_stays() {
        use std::os::unix::fs::PermissionsExt;
        let (base, site, _) = fixture("ctrro");
        let from = site.join("index.html");
        let to = base.join("fuera").join("copia.html");
        // Sin permiso de escritura en su carpeta, el origen no se puede borrar.
        fs::set_permissions(&site, fs::Permissions::from_mode(0o555)).unwrap();
        let result = copy_then_remove(&from, &to);
        fs::set_permissions(&site, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(result.is_err());
        assert!(!to.exists());
        assert_eq!(fs::read(&from).unwrap(), ORIGINAL);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn a_new_file_or_a_folder_has_nothing_to_keep() {
        let (base, site, store) = fixture("nothing");
        assert_eq!(keep_original(Some(&store), &site.join("nuevo.html")), Ok(None));
        // Un directorio no es un archivo: no se finge una copia.
        assert_eq!(keep_original(Some(&store), &site), Ok(None));
        assert!(!store.exists());
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn a_file_with_its_bak_beside_gets_no_second_copy() {
        let (base, site, store) = fixture("legacy");
        fs::write(site.join("index.html.bak"), "el original de antes").unwrap();
        assert_eq!(keep_original(Some(&store), &site.join("index.html")), Ok(None));
        assert!(!store.exists());
        assert_eq!(fs::read(site.join("index.html.bak")).unwrap(), b"el original de antes");
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn without_a_store_the_copy_goes_beside() {
        let (base, site, _) = fixture("nostore");
        let file = site.join("index.html");
        let bak = site.join("index.html.bak");
        assert_eq!(keep_original(None, &file), Ok(Some(Kept::Beside(bak.clone()))));
        assert_eq!(fs::read(&bak).unwrap(), ORIGINAL);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn a_store_that_cannot_take_the_copy_falls_back_beside() {
        let (base, site, store) = fixture("clash");
        // Donde debería estar la carpeta de copias hay un archivo: no se puede crear nada dentro.
        fs::write(&store, "no soy una carpeta").unwrap();
        let file = site.join("index.html");
        let bak = site.join("index.html.bak");
        assert_eq!(keep_original(Some(&store), &file), Ok(Some(Kept::Beside(bak.clone()))));
        assert_eq!(fs::read(&bak).unwrap(), ORIGINAL);
        assert_eq!(fs::read(&file).unwrap(), ORIGINAL);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn a_folder_where_the_copy_should_be_falls_back_beside() {
        let (base, site, store) = fixture("dirclash");
        let file = site.join("index.html");
        // En la carpeta de copias hay una carpeta con el nombre que tendría la copia.
        fs::create_dir_all(stored(&store, &file)).unwrap();
        let bak = site.join("index.html.bak");
        assert_eq!(keep_original(Some(&store), &file), Ok(Some(Kept::Beside(bak.clone()))));
        assert_eq!(fs::read(&bak).unwrap(), ORIGINAL);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn another_spelling_of_the_path_is_the_same_copy() {
        let (base, site, store) = fixture("spelling");
        let file = site.join("index.html");
        let want = stored(&store, &file);
        assert_eq!(keep_original(Some(&store), &file), Ok(Some(Kept::Stored(want.clone()))));
        fs::write(&file, "cambiado").unwrap();

        let around = site.join("css").join("..").join("index.html");
        assert_eq!(keep_original(Some(&store), &around), Ok(None));
        #[cfg(windows)]
        {
            let upper = PathBuf::from(file.to_string_lossy().to_uppercase());
            assert_eq!(keep_original(Some(&store), &upper), Ok(None));
        }
        assert_eq!(fs::read(&want).unwrap(), ORIGINAL);
        assert!(!site.join("index.html.bak").exists());
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn only_baks_of_editable_files_are_legacy() {
        for rel in ["index.html.bak", "css/main.css.bak", "js/app.js.bak", "config.php.bak", "Templates/base.dwt.bak", "INDEX.HTML.BAK"] {
            assert!(is_legacy(rel), "{rel}");
        }
        for rel in ["datos.sql.bak", "foto.png.bak", "algo.bak", "html.bak", ".bak", "index.html", "index.html.bak2", "", "ñ", "añ"] {
            assert!(!is_legacy(rel), "{rel}");
        }
    }

    #[test]
    fn legacy_in_skips_what_the_site_hides() {
        let (base, site, _) = fixture("legacyin");
        for rel in ["a.html.bak", "css/b.css.bak", "datos.sql.bak", "node_modules/x/c.js.bak", ".oculto/d.html.bak"] {
            let file = rel.split('/').fold(site.clone(), |p, part| p.join(part));
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "x").unwrap();
        }
        let want = vec![
            fs::canonicalize(site.join("a.html.bak")).unwrap(),
            fs::canonicalize(site.join("css").join("b.css.bak")).unwrap(),
        ];
        assert_eq!(legacy_in(&site), want);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn count_legacy_counts_like_legacy_in_within_its_limits() {
        let (base, site, _) = fixture("count");
        for rel in ["a.html.bak", "css/b.css.bak", "datos.sql.bak", "node_modules/x/c.js.bak", ".oculto/d.html.bak"] {
            let file = rel.split('/').fold(site.clone(), |p, part| p.join(part));
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "x").unwrap();
        }
        let roomy = std::time::Duration::from_secs(60);
        assert_eq!(count_legacy(&site, 1000, roomy), Some(legacy_in(&site).len()));
        // El sitio tiene más entradas que el límite: no se sabe cuántas hay.
        assert_eq!(count_legacy(&site, 2, roomy), None);
        // Sin tiempo, tampoco.
        assert_eq!(count_legacy(&site, 1000, std::time::Duration::ZERO), None);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn free_dest_never_points_at_something_that_exists() {
        let (base, site, _) = fixture("free");
        let dest = site.join("main.css");
        assert_eq!(free_dest(&dest), dest);
        fs::write(&dest, "1").unwrap();
        assert_eq!(free_dest(&dest), site.join("main.css.2"));
        // Una carpeta con ese nombre también lo ocupa.
        fs::create_dir(site.join("main.css.2")).unwrap();
        assert_eq!(free_dest(&dest), site.join("main.css.3"));
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn copy_then_remove_moves_the_bytes() {
        let (base, site, _) = fixture("ctr");
        let from = site.join("index.html");
        let to = site.join("css").join("copia.html");
        copy_then_remove(&from, &to).unwrap();
        assert_eq!(fs::read(&to).unwrap(), ORIGINAL);
        assert!(!from.exists());
        // Sin origen no hay nada que mudar, y no queda un destino a medias.
        let ghost = site.join("css").join("otra.html");
        assert!(copy_then_remove(&from, &ghost).is_err());
        assert!(!ghost.exists());
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn move_legacy_moves_each_bak_to_the_copy_of_its_file() {
        let (base, site, store) = fixture("move");
        fs::write(site.join("index.html.bak"), "viejo").unwrap();
        // Su archivo ya no existe: se muda igual.
        fs::write(site.join("css").join("huerfana.css.bak"), "sin su hoja").unwrap();
        fs::write(site.join("datos.sql.bak"), "select 1;").unwrap();
        let root = fs::canonicalize(&site).unwrap();

        assert_eq!(move_legacy(&store, &site), Moved { moved: 2, failed: 0, first_error: None });
        assert_eq!(fs::read(mirror(&store, &root.join("index.html")).unwrap()).unwrap(), b"viejo");
        assert_eq!(fs::read(mirror(&store, &root.join("css").join("huerfana.css")).unwrap()).unwrap(), b"sin su hoja");
        assert!(!site.join("index.html.bak").exists());
        assert!(!site.join("css").join("huerfana.css.bak").exists());
        // Lo que no es de un archivo que Temiktli edita, y el propio archivo, siguen como estaban.
        assert_eq!(fs::read(site.join("datos.sql.bak")).unwrap(), b"select 1;");
        assert_eq!(fs::read(site.join("index.html")).unwrap(), ORIGINAL);
        // Ya no queda nada que mudar.
        assert_eq!(move_legacy(&store, &site), Moved { moved: 0, failed: 0, first_error: None });
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn a_taken_destination_is_never_overwritten() {
        let (base, site, store) = fixture("taken");
        let file = site.join("index.html");
        let copy = stored(&store, &file);
        assert_eq!(keep_original(Some(&store), &file), Ok(Some(Kept::Stored(copy.clone()))));
        // Después aparece una .bak al lado (restaurada a mano, o de otra herramienta).
        fs::write(site.join("index.html.bak"), "otra").unwrap();

        assert_eq!(move_legacy(&store, &site), Moved { moved: 1, failed: 0, first_error: None });
        assert_eq!(fs::read(&copy).unwrap(), ORIGINAL);
        let mut second = copy.into_os_string();
        second.push(".2");
        assert_eq!(fs::read(PathBuf::from(second)).unwrap(), b"otra");
        assert!(!site.join("index.html.bak").exists());
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn a_bak_that_cannot_be_moved_stays_and_is_counted() {
        let (base, site, store) = fixture("stuck");
        fs::write(site.join("index.html.bak"), "viejo").unwrap();
        // Donde debería estar la carpeta de copias hay un archivo.
        fs::write(&store, "no soy una carpeta").unwrap();
        let done = move_legacy(&store, &site);
        assert_eq!((done.moved, done.failed), (0, 1));
        // El aviso podrá decir por qué.
        assert!(done.first_error.as_deref().is_some_and(|e| !e.is_empty()), "{done:?}");
        assert_eq!(fs::read(site.join("index.html.bak")).unwrap(), b"viejo");
        let _ = fs::remove_dir_all(base);
    }

    #[cfg(windows)]
    #[test]
    fn explorer_comes_from_the_system_folder() {
        if std::env::var_os("SystemRoot").is_some() {
            let program = explorer_program();
            assert!(program.is_absolute(), "{program:?}");
            assert!(program.ends_with("explorer.exe"), "{program:?}");
        }
        assert_eq!(quoted(Path::new(r"C:\a,b")), std::ffi::OsString::from("\"C:\\a,b\""));
    }

    #[test]
    fn the_folder_to_open_is_the_sites_when_it_has_copies() {
        let (base, site, store) = fixture("open");
        assert_eq!(folder_to_open(&store, Some(&site)), None);
        fs::create_dir_all(&store).unwrap();
        assert_eq!(folder_to_open(&store, Some(&site)), Some(store.clone()));

        keep_original(Some(&store), &site.join("index.html")).unwrap();
        let in_store = mirror(&store, &fs::canonicalize(&site).unwrap()).unwrap();
        assert_eq!(folder_to_open(&store, Some(&site)), Some(in_store));
        assert_eq!(folder_to_open(&store, None), Some(store.clone()));
        let _ = fs::remove_dir_all(base);
    }
}
