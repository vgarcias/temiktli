//! Archivos recientes: la lista que se guarda en `config.json` (ver `config::Config::recent`).
//! Cada entrada lleva el archivo y la raíz del sitio con la que se abrió, para restaurarla al
//! volver a abrirlo. Aquí solo se ordena la lista: nada de esto toca el disco.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Cuántos archivos se recuerdan.
pub const MAX_RECENT: usize = 12;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Recent {
    pub path: PathBuf,
    /// Raíz del sitio que tenía el documento; `None` si no tenía.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<PathBuf>,
}

impl Recent {
    /// La entrada de un documento abierto. Las rutas se guardan (y se muestran) absolutas y sin
    /// el prefijo `\\?\`.
    pub fn of(path: &Path, root: Option<&Path>) -> Recent {
        let tidy = |p: &Path| plain(&std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()));
        Recent { path: tidy(path), root: root.map(tidy) }
    }
}

/// La lista con `entry` la primera: quita la entrada anterior del mismo archivo y deja como
/// mucho `MAX_RECENT`, descartando las más antiguas.
pub fn remember(list: &[Recent], entry: Recent) -> Vec<Recent> {
    let mut out = forget(list, &entry.path);
    out.insert(0, entry);
    out.truncate(MAX_RECENT);
    out
}

/// La lista sin el archivo `path`.
pub fn forget(list: &[Recent], path: &Path) -> Vec<Recent> {
    list.iter().filter(|r| !same_file(&r.path, path)).cloned().collect()
}

/// La lista tras renombrar `from` como `to` (un archivo, o una carpeta con lo que contiene): las
/// entradas que estaban ahí, y sus raíces, pasan a la ruta nueva. Si el nombre nuevo ya estaba en
/// la lista (el archivo que se reemplazó), queda una sola entrada.
pub fn moved(list: &[Recent], from: &Path, to: &Path) -> Vec<Recent> {
    let follow = |p: &Path| rebase(p, from, to).unwrap_or_else(|| p.to_path_buf());
    let mut out: Vec<Recent> = Vec::new();
    for r in list {
        let entry = Recent { path: follow(&r.path), root: r.root.as_deref().map(follow) };
        if !out.iter().any(|o| same_file(&o.path, &entry.path)) {
            out.push(entry);
        }
    }
    out
}

/// La lista sin `base` ni lo que hay dentro (un archivo o una carpeta enviados a la Papelera).
pub fn forget_under(list: &[Recent], base: &Path) -> Vec<Recent> {
    list.iter().filter(|r| rebase(&r.path, base, base).is_none()).cloned().collect()
}

/// La raíz de sitio con la que se recordó el archivo `path`, si está en la lista y tenía una.
pub fn root_of(list: &[Recent], path: &Path) -> Option<PathBuf> {
    list.iter().find(|r| same_file(&r.path, path))?.root.clone()
}

/// `path` con su tramo inicial `from` cambiado por `to`, si `path` es `from` o está dentro. Se
/// compara por componentes (`blog-viejo` no está dentro de `blog`) y como en `same_file`.
fn rebase(path: &Path, from: &Path, to: &Path) -> Option<PathBuf> {
    let (path, from) = (plain(path), plain(from));
    let mut rest = path.components();
    for want in from.components() {
        let got = rest.next()?;
        if !same_file(Path::new(got.as_os_str()), Path::new(want.as_os_str())) {
            return None;
        }
    }
    let rest = rest.as_path();
    Some(if rest.as_os_str().is_empty() { plain(to) } else { plain(to).join(rest) })
}

/// ¿Nombran el mismo archivo? Sin mirar el disco (el archivo puede no existir ya): se quita el
/// prefijo `\\?\` y, en Windows, no cuentan las mayúsculas ni el tipo de barra.
pub fn same_file(a: &Path, b: &Path) -> bool {
    let (a, b) = (plain(a), plain(b));
    if cfg!(windows) {
        let fold = |p: &Path| p.components().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect::<Vec<_>>();
        fold(&a) == fold(&b)
    } else {
        a == b
    }
}

/// La ruta sin el prefijo `\\?\` de Windows (`\\?\UNC\servidor\…` pasa a `\\servidor\…`).
pub(crate) fn plain(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str) -> Recent {
        Recent { path: PathBuf::from(path), root: None }
    }

    #[test]
    fn remember_puts_the_newest_first_and_caps_at_12() {
        let mut list = Vec::new();
        for i in 0..13 {
            list = remember(&list, entry(&format!("sitio/pagina-{i}.html")));
        }
        assert_eq!(list.len(), MAX_RECENT);
        assert_eq!(list.len(), 12);
        assert_eq!(list[0], entry("sitio/pagina-12.html"));
        // Se cae la más antigua, no la más nueva.
        assert_eq!(list[11], entry("sitio/pagina-1.html"));
    }

    #[test]
    fn remembering_a_known_file_moves_it_to_the_front_once() {
        let list = vec![entry("a.html"), entry("b.html"), entry("c.html")];
        let again = Recent { path: PathBuf::from("c.html"), root: Some(PathBuf::from("sitio")) };
        assert_eq!(remember(&list, again.clone()), vec![again, entry("a.html"), entry("b.html")]);
    }

    #[test]
    #[cfg(windows)]
    fn remember_dedupes_case_and_verbatim_prefix() {
        let first = entry(r"C:\Web\A.html");
        let again = Recent { path: PathBuf::from(r"\\?\c:\web\a.html"), root: Some(PathBuf::from(r"c:\web")) };
        assert_eq!(remember(&remember(&[], first), again.clone()), vec![again]);
    }

    #[test]
    #[cfg(windows)]
    fn same_file_ignores_the_separator_and_the_unc_verbatim_prefix() {
        assert!(same_file(Path::new("C:/Web/a.html"), Path::new(r"C:\Web\a.html")));
        assert!(same_file(Path::new(r"\\?\UNC\nas\web\a.html"), Path::new(r"\\nas\web\a.html")));
        assert!(!same_file(Path::new(r"C:\Web\a.html"), Path::new(r"C:\Web\b.html")));
        assert!(!same_file(Path::new(r"C:\Web\a.html"), Path::new(r"D:\Web\a.html")));
    }

    #[test]
    fn an_entry_is_stored_with_absolute_paths() {
        let here = std::env::current_dir().unwrap();
        let made = Recent::of(Path::new("pagina.html"), Some(Path::new("sitio")));
        assert_eq!(made, Recent { path: here.join("pagina.html"), root: Some(here.join("sitio")) });
        assert_eq!(Recent::of(&here.join("a.html"), None), Recent { path: here.join("a.html"), root: None });
    }

    #[test]
    #[cfg(windows)]
    fn an_entry_is_stored_without_the_verbatim_prefix() {
        let made = Recent::of(Path::new(r"\\?\C:\Web\blog\a.html"), Some(Path::new(r"\\?\C:\Web")));
        assert_eq!(made, Recent { path: PathBuf::from(r"C:\Web\blog\a.html"), root: Some(PathBuf::from(r"C:\Web")) });
    }

    #[test]
    fn moved_follows_a_renamed_file() {
        let list = vec![entry("sitio/about.html"), entry("sitio/index.html")];
        let got = moved(&list, Path::new("sitio/about.html"), Path::new("sitio/acerca.html"));
        assert_eq!(got, vec![entry("sitio/acerca.html"), entry("sitio/index.html")]);
    }

    #[test]
    fn moved_follows_everything_inside_a_renamed_folder_and_the_roots_too() {
        let inside = Recent { path: PathBuf::from("sitio/blog/x.html"), root: Some(PathBuf::from("sitio/blog")) };
        let deeper = Recent { path: PathBuf::from("sitio/blog/2026/y.html"), root: Some(PathBuf::from("sitio")) };
        // Una carpeta que solo empieza igual no es la renombrada.
        let sibling = entry("sitio/blog-viejo/z.html");
        let got = moved(&[inside, deeper, sibling.clone()], Path::new("sitio/blog"), Path::new("sitio/notas"));
        assert_eq!(
            got,
            vec![
                Recent { path: PathBuf::from("sitio/notas/x.html"), root: Some(PathBuf::from("sitio/notas")) },
                Recent { path: PathBuf::from("sitio/notas/2026/y.html"), root: Some(PathBuf::from("sitio")) },
                sibling,
            ]
        );
    }

    #[test]
    fn moved_keeps_one_entry_when_the_new_name_was_already_listed() {
        // Renombrar encima de otro archivo (lo reemplaza): no quedan dos entradas del mismo.
        let list = vec![entry("b.html"), entry("a.html"), entry("c.html")];
        assert_eq!(moved(&list, Path::new("a.html"), Path::new("b.html")), vec![entry("b.html"), entry("c.html")]);
    }

    #[test]
    fn forget_under_drops_the_file_or_everything_in_the_folder() {
        let list = vec![entry("sitio/blog/x.html"), entry("sitio/blog-viejo/z.html"), entry("sitio/index.html")];
        assert_eq!(
            forget_under(&list, Path::new("sitio/blog")),
            vec![entry("sitio/blog-viejo/z.html"), entry("sitio/index.html")]
        );
        assert_eq!(
            forget_under(&list, Path::new("sitio/index.html")),
            vec![entry("sitio/blog/x.html"), entry("sitio/blog-viejo/z.html")]
        );
        assert_eq!(forget_under(&list, Path::new("otro")), list);
    }

    #[test]
    #[cfg(windows)]
    fn moved_and_forget_under_ignore_case_and_the_verbatim_prefix() {
        let list = vec![entry(r"C:\Web\Blog\x.html")];
        let got = moved(&list, Path::new(r"\\?\c:\web\blog"), Path::new(r"\\?\C:\Web\notas"));
        assert_eq!(got, vec![entry(r"C:\Web\notas\x.html")]);
        assert_eq!(forget_under(&list, Path::new(r"\\?\c:\web\blog")), vec![]);
    }

    #[test]
    fn root_of_gives_the_root_a_file_was_remembered_with() {
        let in_site = Recent { path: PathBuf::from("sitio/blog/x.html"), root: Some(PathBuf::from("sitio")) };
        let list = vec![entry("suelta.html"), in_site];
        assert_eq!(root_of(&list, Path::new("sitio/blog/x.html")), Some(PathBuf::from("sitio")));
        assert_eq!(root_of(&list, Path::new("suelta.html")), None);
        assert_eq!(root_of(&list, Path::new("nunca-abierta.html")), None);
    }

    #[test]
    fn forget_removes_only_that_path() {
        let list = vec![entry("a.html"), entry("b.html"), entry("c.html")];
        assert_eq!(forget(&list, Path::new("b.html")), vec![entry("a.html"), entry("c.html")]);
        assert_eq!(forget(&list, Path::new("otro.html")), list);
    }
}
