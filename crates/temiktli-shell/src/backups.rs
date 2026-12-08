//! Copias del original de cada archivo, fuera del sitio. Antes de sobrescribir un archivo por
//! primera vez, Temiktli guarda su original en la carpeta de copias (`backups`, en su carpeta
//! de datos), repitiendo debajo la ruta completa del archivo: quien sube la carpeta del sitio
//! tal cual no sube con ella un `config.php.bak`.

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

/// Copia `from` en `to`, creando sus carpetas. Si falla, no deja en `to` una copia a medias,
/// que más adelante pasaría por el original. `to` no debe existir como archivo.
fn copy_whole(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::copy(from, to).map(drop).inspect_err(|_| {
        let _ = std::fs::remove_file(to);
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
    let bak = beside(target);
    if bak.as_deref().is_some_and(Path::exists) {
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
}
