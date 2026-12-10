//! Snippets: fragmentos HTML con nombre que se guardan una vez y se reinsertan donde se quiera.
//! Los de serie vienen con el editor como piezas (`pieces`); los del usuario se guardan en un archivo
//! suyo (`snippets.json`, en la carpeta de datos: ver `config::data_dir`), no dentro de cada
//! sitio, para que estén en cualquier documento y no ensucien las carpetas del proyecto.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use temiktli_core::t;

/// Un fragmento propio. `html` es el código de antes (se llama así para que los archivos de antes,
/// con solo `name` y `html`, se sigan leyendo igual); `after` no vacío = envuelve la selección.
/// Los campos vacíos no se escriben: un archivo de antes queda como estaba.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct Snippet {
    pub name: String,
    pub html: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Carpeta del menú; vacía = «Mis snippets».
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub folder: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub after: String,
}

/// Tope de snippets propios y de tamaño de cada uno: lo que pasa de ahí no es un fragmento
/// reutilizable, es un documento.
pub const MAX_SNIPPETS: usize = 200;
pub const MAX_HTML_BYTES: usize = 100_000;
pub const MAX_NAME_CHARS: usize = 60;
pub const MAX_DESC_CHARS: usize = 200;
pub const MAX_FOLDER_CHARS: usize = 60;

/// Imagen gris de 400x200 para que la tarjeta de los fragmentos de serie se vea (como la de
/// «Insertar img»). Los de serie son piezas (`pieces`, carpeta `snip_temiktli`).
pub(crate) const PLACEHOLDER: &str = "data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='400' height='200'><rect width='400' height='200' fill='%23ccd'/></svg>";

/// Dónde se guarda el archivo del usuario: en la carpeta de datos (la del sistema, o `data`
/// junto al programa en modo portable).
pub fn storage_path() -> Option<PathBuf> {
    crate::config::data_dir().map(|d| d.join("snippets.json"))
}

/// Un nombre válido: con texto, sin saltos de línea y no demasiado largo.
pub fn clean_name(raw: &str) -> Result<String, String> {
    let name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err(t("snippets.name_empty"));
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(t!("snippets.name_too_long", max = MAX_NAME_CHARS));
    }
    Ok(name)
}

/// Un fragmento propio válido con lo que escribió el usuario en el editor: nombre, descripción
/// y carpeta en una línea, con los espacios juntos y dentro de sus topes; el código tal cual,
/// con algo antes y las dos partes juntas dentro del tope de tamaño.
pub fn clean_snippet(name: &str, description: &str, folder: &str, before: &str, after: &str) -> Result<Snippet, String> {
    let squash = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = clean_name(name)?;
    let description = squash(description);
    if description.chars().count() > MAX_DESC_CHARS {
        return Err(t!("snippets.desc_too_long", max = MAX_DESC_CHARS));
    }
    let folder = squash(folder);
    if folder.chars().count() > MAX_FOLDER_CHARS {
        return Err(t!("snippets.folder_too_long", max = MAX_FOLDER_CHARS));
    }
    if before.trim().is_empty() {
        return Err(t("snippets.code_empty"));
    }
    if before.len() + after.len() > MAX_HTML_BYTES {
        return Err(t("snippets.code_too_large"));
    }
    Ok(Snippet { name, html: before.to_string(), description, folder, after: after.to_string() })
}

/// Lo que se lee del archivo. Si está corrupto no se pierde: se aparta como `.bad` y se
/// avisa, para que el siguiente guardado no lo pise con una lista vacía.
pub struct Loaded {
    pub snippets: Vec<Snippet>,
    pub warning: Option<String>,
}

pub fn load(path: &Path) -> Loaded {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Loaded { snippets: Vec::new(), warning: None };
        }
        Err(e) => {
            return Loaded { snippets: Vec::new(), warning: Some(t!("snippets.read_failed", error = e)) };
        }
    };
    match serde_json::from_slice::<Vec<Snippet>>(&bytes) {
        Ok(list) => {
            // Lo que no cumple los límites (archivo editado a mano) se ignora, no se arregla.
            let snippets = list
                .into_iter()
                .filter(|s| clean_snippet(&s.name, &s.description, &s.folder, &s.html, &s.after).is_ok())
                .take(MAX_SNIPPETS)
                .collect();
            Loaded { snippets, warning: None }
        }
        Err(_) => {
            let mut bad = path.as_os_str().to_owned();
            bad.push(".bad");
            let kept = std::fs::rename(path, &bad).is_ok();
            Loaded {
                snippets: Vec::new(),
                warning: Some(t(if kept { "snippets.file_damaged_moved" } else { "snippets.file_damaged" })),
            }
        }
    }
}

/// Guarda la lista escribiendo primero un archivo temporal y renombrándolo: un corte a mitad
/// no deja el archivo a medias.
pub fn save(path: &Path, snippets: &[Snippet]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(snippets).map_err(|e| e.to_string())?;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(name: &str, html: &str) -> Snippet {
        Snippet { name: name.into(), html: html.into(), ..Default::default() }
    }

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tk-snippets-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn names_are_trimmed_squashed_and_bounded() {
        assert_eq!(clean_name("  Mi   tarjeta \n nueva ").unwrap(), "Mi tarjeta nueva");
        assert!(clean_name("   ").is_err());
        assert!(clean_name(&"a".repeat(MAX_NAME_CHARS)).is_ok());
        assert!(clean_name(&"a".repeat(MAX_NAME_CHARS + 1)).is_err());
        // Cuenta letras, no bytes: las tildes no estorban.
        assert!(clean_name(&"ñ".repeat(MAX_NAME_CHARS)).is_ok());
    }

    #[test]
    fn saved_snippets_come_back_exactly_and_a_missing_file_is_just_empty() {
        let d = dir("roundtrip");
        let file = d.join("Temiktli").join("snippets.json"); // la carpeta no existe aún
        assert!(load(&file).snippets.is_empty() && load(&file).warning.is_none());
        let list = vec![
            plain("Tarjeta", "<div class=\"a\">\n  <p>ñandú \"x\" &amp; y</p>\n</div>"),
            plain("Otra", "<hr>"),
        ];
        save(&file, &list).unwrap();
        let back = load(&file);
        assert_eq!(back.snippets, list);
        assert!(back.warning.is_none());
        // No queda el archivo temporal.
        assert!(!file.with_extension("json.tmp").exists());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_damaged_file_is_kept_aside_not_overwritten() {
        let d = dir("corrupt");
        let file = d.join("snippets.json");
        std::fs::write(&file, "{ esto no es una lista").unwrap();
        let loaded = load(&file);
        assert!(loaded.snippets.is_empty());
        assert!(loaded.warning.as_deref().unwrap().contains("snippets.json.bad"));
        assert_eq!(std::fs::read_to_string(d.join("snippets.json.bad")).unwrap(), "{ esto no es una lista");
        assert!(!file.exists(), "el original se apartó, no se dejó para pisarlo");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn entries_that_break_the_limits_are_ignored_on_load() {
        let d = dir("limits");
        let file = d.join("s.json");
        let mut list = vec![
            plain("Bien", "<p>x</p>"),
            plain("", "<p>sin nombre</p>"),
            plain("Vacío", "  "),
            plain("Enorme", &"x".repeat(MAX_HTML_BYTES + 1)),
            Snippet { after: "x".repeat(MAX_HTML_BYTES), ..plain("Partes enormes", "<b>") },
            Snippet { folder: "c".repeat(MAX_FOLDER_CHARS + 1), ..plain("Carpeta larga", "<b>") },
            Snippet { description: "d".repeat(MAX_DESC_CHARS + 1), ..plain("Descripción larga", "<b>") },
        ];
        std::fs::write(&file, serde_json::to_string(&list).unwrap()).unwrap();
        assert_eq!(load(&file).snippets, vec![list.remove(0)]);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn an_old_file_still_loads() {
        let d = dir("old");
        let file = d.join("snippets.json");
        // Un archivo de antes: solo nombre y HTML.
        std::fs::write(&file, r#"[{"name":"Viejo","html":"<p>x</p>"}]"#).unwrap();
        let loaded = load(&file);
        assert!(loaded.warning.is_none());
        let s = &loaded.snippets[0];
        assert_eq!((s.name.as_str(), s.html.as_str()), ("Viejo", "<p>x</p>"));
        assert!(s.description.is_empty() && s.folder.is_empty() && s.after.is_empty());
        // Guardar y volver a cargar da lo mismo, y los campos vacíos no se escriben.
        save(&file, &loaded.snippets).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(!text.contains("folder") && !text.contains("after") && !text.contains("description"), "{text}");
        assert_eq!(load(&file).snippets, loaded.snippets);
        // Uno nuevo, con todo, también va y vuelve.
        let full = vec![Snippet {
            name: "Aviso".into(),
            html: "<strong>".into(),
            description: "Resalta".into(),
            folder: "Propios".into(),
            after: "</strong>".into(),
        }];
        save(&file, &full).unwrap();
        assert_eq!(load(&file).snippets, full);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn clean_snippet_checks_every_field() {
        let ok = clean_snippet("  Mi   aviso ", " Resalta  algo ", " Mis   cosas ", "<strong>", "</strong>").unwrap();
        assert_eq!(ok.name, "Mi aviso");
        assert_eq!(ok.description, "Resalta algo");
        assert_eq!(ok.folder, "Mis cosas");
        assert_eq!((ok.html.as_str(), ok.after.as_str()), ("<strong>", "</strong>"));
        // Sin carpeta ni descripción vale (va a «Mis snippets»).
        assert!(clean_snippet("A", "", "", "<hr>", "").is_ok_and(|s| s.folder.is_empty() && s.after.is_empty()));
        assert!(clean_snippet("  ", "", "", "<hr>", "").is_err());
        assert!(clean_snippet("A", &"d".repeat(MAX_DESC_CHARS), "", "<hr>", "").is_ok());
        assert!(clean_snippet("A", &"d".repeat(MAX_DESC_CHARS + 1), "", "<hr>", "").is_err());
        assert!(clean_snippet("A", "", &"c".repeat(MAX_FOLDER_CHARS), "<hr>", "").is_ok());
        assert!(clean_snippet("A", "", &"c".repeat(MAX_FOLDER_CHARS + 1), "<hr>", "").is_err());
        // El código de antes no puede faltar (solo «después» no es un fragmento).
        assert!(clean_snippet("A", "", "", "  \n", "</b>").is_err());
        // El tope de tamaño cuenta las dos partes.
        let half = "x".repeat(MAX_HTML_BYTES / 2);
        assert!(clean_snippet("A", "", "", &half, &half).is_ok());
        assert!(clean_snippet("A", "", "", &half, &format!("{half}x")).is_err());
        // El código se guarda tal cual: ni se recorta ni se tocan sus espacios.
        assert_eq!(clean_snippet("A", "", "", "  <p> a  b</p>\n", "").unwrap().html, "  <p> a  b</p>\n");
    }

    #[cfg(windows)]
    #[test]
    fn windows_data_dir_is_still_appdata() {
        let appdata = PathBuf::from(std::env::var_os("APPDATA").unwrap());
        assert_eq!(storage_path().unwrap(), appdata.join("Temiktli").join("snippets.json"));
    }
}
