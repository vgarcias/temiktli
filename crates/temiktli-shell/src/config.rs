//! Configuración persistente de Temiktli: el idioma de la interfaz, los archivos recientes y
//! las preferencias del panel Insertar (favoritos y categoría).
//! Vive en `config.json`, en la carpeta de datos (`data_dir`), junto a `snippets.json`. Un
//! archivo ausente o dañado se trata como configuración vacía: nunca impide arrancar. Quien
//! cambia una parte lee el archivo, la modifica y lo escribe, para no pisar la otra.

use crate::recent::Recent;
use crate::transport::Connection;
use crate::tabs::Session;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use temiktli_core::prefs::Prefs;

// Sin `Eq`: `Prefs` guarda los divisores como `f64`.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Config {
    /// `"system"` (el idioma de Windows) o un código de `i18n::LANGUAGES`. `None` = sin elegir,
    /// que equivale a `"system"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// Archivos recientes, el último abierto el primero (ver `recent`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recent: Vec<Recent>,
    /// Piezas favoritas del panel Insertar, por id (`form.email`, `tag.p`), en el orden en que
    /// se marcaron. Un id que ya no existe se ignora al leer (ver `catalog_json`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub favorites: Vec<String>,
    /// Última categoría elegida en el panel Insertar (`"common"`, un grupo o `"favorites"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insert_category: Option<String>,
    /// Las preferencias de la ventana «Preferencias». Se leen campo a campo: un campo malo
    /// (o un `prefs` que no es un objeto) vuelve a su valor por defecto sin tocar lo demás.
    #[serde(default, deserialize_with = "temiktli_core::prefs::lenient")]
    pub prefs: Prefs,
    /// Las conexiones con servidores de todos los sitios, sin contraseñas (ver `transport`). Una
    /// entrada que no se entiende se salta sin perder lo demás.
    #[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = "connections_lenient")]
    pub(crate) connections: Vec<Connection>,
    /// Las pestañas abiertas al cerrar, para reabrirlas al arrancar (ver `tabs`).
    #[serde(default, skip_serializing_if = "Session::is_empty")]
    pub session: Session,
}

fn connections_lenient<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Vec<Connection>, D::Error> {
    let value = serde_json::Value::deserialize(from)?;
    let items = value.as_array().cloned().unwrap_or_default();
    Ok(items.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect())
}

/// Archivo que, junto al ejecutable, activa el modo portable.
pub const PORTABLE_MARKER: &str = "portable.txt";

/// Carpeta de los datos del usuario (`config.json`, `snippets.json`). En modo portable (un
/// `portable.txt` junto al ejecutable, o un ejecutable cuyo nombre contiene «portable», como
/// `Temiktli-portable.exe`) es la carpeta `data` de al lado, para llevar el programa y sus
/// datos juntos, p. ej. en una memoria USB; si no, `Temiktli` dentro de la carpeta de
/// configuración del sistema (`%APPDATA%`, `~/Library/Application Support`, `~/.config`).
pub fn data_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok();
    data_dir_in(exe.as_deref(), dirs::config_dir())
}

fn data_dir_in(exe: Option<&Path>, config_dir: Option<PathBuf>) -> Option<PathBuf> {
    if let Some(exe) = exe {
        // Solo el nombre del ejecutable, no el de su carpeta.
        let named = exe.file_stem().is_some_and(|s| s.to_string_lossy().to_lowercase().contains("portable"));
        if let Some(dir) = exe.parent().filter(|d| named || d.join(PORTABLE_MARKER).is_file()) {
            return Some(dir.join("data"));
        }
    }
    Some(config_dir?.join("Temiktli"))
}

/// Dónde se guarda la configuración.
pub fn storage_path() -> Option<PathBuf> {
    data_dir().map(|d| d.join("config.json"))
}

/// Lee la configuración; si no existe o no se entiende, la vacía.
pub fn load(path: &Path) -> Config {
    std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// Escribe la configuración, creando la carpeta si hace falta.
pub fn save(path: &Path, config: &Config) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(config).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("temiktli-config-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("sub").join("config.json")
    }

    #[test]
    fn saves_and_loads_the_language_and_creates_the_folder() {
        let path = temp("roundtrip");
        let cfg = Config { language: Some("es".into()), ..Config::default() };
        save(&path, &cfg).unwrap();
        assert_eq!(load(&path), cfg);
        assert!(std::fs::read_to_string(&path).unwrap().contains("\"language\": \"es\""));
    }

    #[test]
    fn recent_and_language_live_together() {
        let path = temp("recent");
        let recent = vec![
            Recent { path: PathBuf::from("sitio").join("blog").join("x.html"), root: Some(PathBuf::from("sitio")) },
            Recent { path: PathBuf::from("suelto.html"), root: None },
        ];
        let cfg = Config { language: Some("es".into()), recent, ..Config::default() };
        save(&path, &cfg).unwrap();
        assert_eq!(load(&path), cfg);
        // Sin recientes, el archivo no los menciona.
        save(&path, &Config { language: Some("es".into()), ..Config::default() }).unwrap();
        assert!(!std::fs::read_to_string(&path).unwrap().contains("recent"));
        // Un config.json anterior a los recientes: solo el idioma.
        std::fs::write(&path, r#"{ "language": "fr" }"#).unwrap();
        assert_eq!(load(&path), Config { language: Some("fr".into()), ..Config::default() });
    }

    #[test]
    fn favorites_and_insert_category_survive_and_an_old_file_has_none() {
        let path = temp("favorites");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        // Un config.json anterior al panel Insertar: sin favoritos y sin categoría.
        std::fs::write(&path, r#"{ "language": "es", "recent": [] }"#).unwrap();
        let old = load(&path);
        assert_eq!(old.language.as_deref(), Some("es"));
        assert!(old.favorites.is_empty());
        assert_eq!(old.insert_category, None);
        // Guardar y volver a leer conserva los dos (y el idioma).
        let cfg = Config {
            favorites: vec!["form.email".into(), "tag.p".into()],
            insert_category: Some("favorites".into()),
            ..old
        };
        save(&path, &cfg).unwrap();
        assert_eq!(load(&path), cfg);
        // Sin favoritos ni categoría, el archivo no los menciona.
        save(&path, &Config::default()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("favorites") && !text.contains("insert_category"), "{text}");
    }

    #[test]
    fn prefs_live_with_recent_and_favorites() {
        let path = temp("prefs");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        // Un campo malo dentro de `prefs` no hace perder el resto de la configuración.
        std::fs::write(
            &path,
            r#"{ "language": "es", "favorites": ["tag.p"], "recent": [{"path":"a.html","root":null}],
                 "prefs": { "tab_size": "x", "use_tabs": true } }"#,
        )
        .unwrap();
        let cfg = load(&path);
        assert_eq!(cfg.language.as_deref(), Some("es"));
        assert_eq!(cfg.favorites, vec!["tag.p".to_string()]);
        assert_eq!(cfg.recent.len(), 1);
        assert_eq!(cfg.prefs.tab_size, 2);
        assert!(cfg.prefs.use_tabs);
        // Un `prefs` que ni es un objeto también da los valores por defecto.
        std::fs::write(&path, r#"{ "language": "fr", "favorites": ["tag.p"], "prefs": 5 }"#).unwrap();
        let cfg = load(&path);
        assert_eq!(cfg.prefs, temiktli_core::prefs::Prefs::default());
        assert_eq!(cfg.favorites, vec!["tag.p".to_string()]);
        // Un archivo sin `prefs`.
        std::fs::write(&path, r#"{ "language": "es" }"#).unwrap();
        assert_eq!(load(&path).prefs, temiktli_core::prefs::Prefs::default());
        // Guardar y volver a leer devuelve lo mismo.
        let mut cfg = load(&path);
        cfg.prefs.tab_size = 4;
        cfg.prefs.accent = Some("#112233".into());
        cfg.prefs.hidden_sections = vec!["dom".into()];
        cfg.prefs.wrap = Some(true);
        save(&path, &cfg).unwrap();
        assert_eq!(load(&path), cfg);
    }

    #[test]
    fn a_config_without_session_reads_as_empty() {
        let path = temp("session-old");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"{ "language": "es" }"#).unwrap();
        assert!(load(&path).session.is_empty());
        // Una sesión vacía no se escribe.
        save(&path, &Config::default()).unwrap();
        assert!(!std::fs::read_to_string(&path).unwrap().contains("session"));
    }

    #[test]
    fn a_session_survives_a_round_trip() {
        use crate::tabs::SessionTab;
        let path = temp("session");
        let session = Session {
            tabs: vec![
                SessionTab { path: PathBuf::from("sitio").join("a.html"), root: Some(PathBuf::from("sitio")) },
                SessionTab { path: PathBuf::from("suelto.html"), root: None },
            ],
            active: Some(1),
        };
        let cfg = Config { session, ..Config::default() };
        save(&path, &cfg).unwrap();
        assert_eq!(load(&path), cfg);
    }

    #[test]
    fn portable_txt_next_to_the_program_keeps_the_data_beside_it() {
        let exe_dir = temp("portable").parent().unwrap().to_path_buf();
        std::fs::create_dir_all(&exe_dir).unwrap();
        let exe = exe_dir.join("temiktli.exe");
        let system = Some(PathBuf::from("José Pérez").join("AppData"));
        // Sin la marca: la carpeta del sistema.
        assert_eq!(data_dir_in(Some(&exe), system.clone()), Some(system.clone().unwrap().join("Temiktli")));
        // Una carpeta llamada portable.txt no cuenta: tiene que ser un archivo.
        std::fs::create_dir_all(exe_dir.join(PORTABLE_MARKER)).unwrap();
        assert_eq!(data_dir_in(Some(&exe), system.clone()), Some(system.clone().unwrap().join("Temiktli")));
        std::fs::remove_dir(exe_dir.join(PORTABLE_MARKER)).unwrap();
        // Con la marca (aunque esté vacía): `data` junto al programa, haya o no carpeta del sistema.
        std::fs::write(exe_dir.join(PORTABLE_MARKER), "").unwrap();
        assert_eq!(data_dir_in(Some(&exe), system), Some(exe_dir.join("data")));
        assert_eq!(data_dir_in(Some(&exe), None), Some(exe_dir.join("data")));
    }

    #[test]
    fn a_program_named_portable_keeps_the_data_beside_it() {
        // Sin `portable.txt`: solo cuenta el nombre del ejecutable, sin distinguir mayúsculas.
        let dir = std::env::temp_dir().join(format!("temiktli-portable-name-{}", std::process::id()));
        let system = Some(PathBuf::from("José Pérez").join("AppData"));
        let in_system = Some(system.clone().unwrap().join("Temiktli"));
        for name in ["temiktli-portable.exe", "Temiktli_PORTABLE.exe", "portable"] {
            assert_eq!(data_dir_in(Some(&dir.join(name)), system.clone()), Some(dir.join("data")), "{name}");
        }
        assert_eq!(data_dir_in(Some(&dir.join("temiktli-portable.exe")), None), Some(dir.join("data")));
        assert_eq!(data_dir_in(Some(&dir.join("temiktli.exe")), system.clone()), in_system);
        // La palabra en la carpeta no cuenta.
        let folder = dir.join("portable");
        assert_eq!(data_dir_in(Some(&folder.join("temiktli.exe")), system), in_system);
    }

    #[test]
    fn without_a_system_folder_or_marker_there_is_nowhere_to_save() {
        assert_eq!(data_dir_in(None, None), None);
        assert_eq!(data_dir_in(Some(&Path::new("no-existe").join("temiktli.exe")), None), None);
    }

    #[test]
    fn config_and_snippets_share_the_data_folder() {
        let cfg = storage_path().unwrap();
        assert_eq!(cfg.file_name().unwrap(), "config.json");
        assert_eq!(cfg.parent(), crate::snippets::storage_path().unwrap().parent());
    }

    #[test]
    fn a_missing_or_damaged_file_is_an_empty_config() {
        let path = temp("damaged");
        assert_eq!(load(&path), Config::default());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{ no es json").unwrap();
        assert_eq!(load(&path), Config::default());
    }
}
