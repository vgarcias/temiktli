//! La conexión con el servidor (SFTP y FTPS) y los datos de cada conexión (Fase 37).
//!
//! Aquí está lo común: los tipos, las rutas que se admiten y el cambio de un archivo por otro.
//! `sftp.rs` y `ftps.rs` hablan con el servidor, y `secrets.rs` guarda las contraseñas.
#![allow(dead_code)]

use crate::*;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

mod ftps;
pub(crate) mod secrets;
mod sftp;

/// Plazo para conectar y para cada respuesta del servidor. En las pruebas, más cortos.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(if cfg!(test) { 8 } else { 20 });
const IO_TIMEOUT: Duration = Duration::from_secs(if cfg!(test) { 8 } else { 30 });
/// De un archivo del servidor, como mucho: se lee entero en memoria.
const MAX_READ: u64 = 512 * 1024 * 1024;
/// De un solo listado, como mucho: lo que ocupa, lo que trae y lo que tarda. Un servidor que no
/// acabara nunca llenaría la memoria.
pub(crate) const MAX_LISTING: usize = if cfg!(test) { 1 << 20 } else { 16 << 20 };
pub(crate) const MAX_ENTRIES: usize = if cfg!(test) { 5_000 } else { 100_000 };
const LIST_TIMEOUT: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 120 });

/// Algo que hay en el servidor. `path`, relativo a la carpeta remota del sitio y con `/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Entry {
    pub path: String,
    pub dir: bool,
    pub size: u64,
    /// Segundos desde 1970 (UTC), si el servidor lo dice.
    pub mtime: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RemoteError {
    /// El servidor no se conoce (`known` vacío) o su huella no es la de siempre.
    HostKey { found: String, known: Option<String> },
    Auth,
    NotFound,
    /// La lista de archivos del servidor pasa de lo que se admite.
    TooMuch,
    /// Un motivo ya redactado para enseñarlo. Nunca lleva la contraseña.
    Other(String),
}

/// Lo que se puede hacer en el servidor. Las rutas son relativas a la carpeta remota del sitio, con
/// `/` y sin `..`. Se usa siempre fuera del hilo de la ventana.
pub(crate) trait Remote: Send {
    /// Lo que hay directamente en `dir` (`""`: la carpeta del sitio). Los enlaces simbólicos y los
    /// archivos especiales no salen.
    fn list(&mut self, dir: &str) -> Result<Vec<Entry>, RemoteError>;
    fn read(&mut self, path: &str) -> Result<Vec<u8>, RemoteError>;
    /// Sustituye el archivo entero sin dejarlo a medias si se corta (temporal y cambio de nombre).
    /// Si el servidor no deja renombrar encima, el anterior se aparta con otro nombre antes y se
    /// devuelve si algo falla; si no se puede devolver, el error dice dónde quedó.
    fn write(&mut self, path: &str, bytes: &[u8]) -> Result<(), RemoteError>;
    /// Crear una carpeta que ya está no es un error.
    fn mkdir(&mut self, path: &str) -> Result<(), RemoteError>;
    fn remove_file(&mut self, path: &str) -> Result<(), RemoteError>;
    /// Lo que hay que contar de lo último que se escribió aunque saliera bien. Cada aviso sale una vez.
    fn notes(&mut self) -> Vec<String> {
        Vec::new()
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Protocol {
    #[default]
    Sftp,
    Ftps,
}

impl Protocol {
    pub(crate) fn default_port(self) -> u16 {
        match self {
            Protocol::Sftp => 22,
            Protocol::Ftps => 21,
        }
    }
}

/// Una conexión guardada. Las contraseñas y frases de paso no están aquí: van al almacén del sistema.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
#[serde(default)]
pub(crate) struct Connection {
    /// Fijo aunque cambie el nombre.
    pub id: String,
    pub name: String,
    pub protocol: Protocol,
    pub host: String,
    pub port: Option<u16>,
    pub user: String,
    /// Archivo de clave privada, si no se entra con contraseña.
    pub key_file: Option<String>,
    pub remote_dir: String,
    /// La carpeta local del sitio al que pertenece.
    pub site: String,
    /// Huella aceptada del servidor (`SHA256:…`).
    pub fingerprint: Option<String>,
}

impl Connection {
    pub(crate) fn port_or_default(&self) -> u16 {
        self.port.unwrap_or_else(|| self.protocol.default_port())
    }

    /// Con qué nombre se guarda su secreto. Lleva a quién se le manda: si cambian el servidor, el
    /// puerto, el usuario o la forma de entrar, el secreto de antes ya no se encuentra y hay que
    /// volver a escribirlo, aunque el cambio se hiciera a mano en `config.json`.
    pub(crate) fn account(&self) -> String {
        let protocol = match self.protocol {
            Protocol::Sftp => "sftp",
            Protocol::Ftps => "ftps",
        };
        let kind = if self.uses_key() { "clave" } else { "contraseña" };
        format!("{}|{protocol}|{kind}|{}@{}:{}", self.id, self.user, self.host.to_lowercase(), self.port_or_default())
    }

    pub(crate) fn uses_key(&self) -> bool {
        self.protocol == Protocol::Sftp && self.key_file.as_deref().is_some_and(|k| !k.is_empty())
    }
}

/// Las conexiones guardadas en `config`, las del sitio `site`.
pub(crate) fn connections_in(config: &Path, site: &Path) -> Vec<Connection> {
    let key = site::file_key(site);
    config::load(config).connections.into_iter().filter(|c| site::file_key(Path::new(&c.site)) == key).collect()
}

/// Las conexiones del sitio `site`.
pub(crate) fn connections_of(site: &Path) -> Vec<Connection> {
    config::storage_path().map(|p| connections_in(&p, site)).unwrap_or_default()
}

/// Lo que se puede usar para conectar; si no, por qué.
pub(crate) fn check_connection(c: &Connection) -> Result<(), String> {
    let host_ok = !c.host.is_empty() && !c.host.chars().any(|ch| ch.is_whitespace() || ch.is_control() || "/\\@".contains(ch));
    if !host_ok {
        return Err(t("tool.connections.error.host"));
    }
    if c.port == Some(0) {
        return Err(t("tool.connections.error.port"));
    }
    if c.user.is_empty() || c.user.chars().any(char::is_control) {
        return Err(t("tool.connections.error.user"));
    }
    let dir = &c.remote_dir;
    if dir.contains('\\') || dir.chars().any(char::is_control) || dir.split('/').any(|s| s == "..") {
        return Err(t("tool.connections.error.remote_dir"));
    }
    Ok(())
}

/// Conecta (en un hilo de trabajo). Lee el secreto del almacén del sistema, o el que se escribió en
/// esta sesión. La clave del servidor (o su certificado) se comprueba antes de mandar nada.
pub(crate) fn connect(to: &Connection) -> Result<Box<dyn Remote>, RemoteError> {
    check_connection(to).map_err(RemoteError::Other)?;
    let secret = secrets::lookup(&to.account());
    Ok(match to.protocol {
        Protocol::Sftp => Box::new(sftp::Sftp::connect(to, secret.as_deref())?),
        Protocol::Ftps => Box::new(ftps::Ftps::connect(to, secret.as_deref())?),
    })
}

/// ¿Vale como nombre de un archivo o carpeta? Ni para salir de la carpeta ni para colar órdenes.
fn ok_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.chars().any(|c| c == '/' || c == '\\' || c.is_control())
}

/// Las partes de una ruta relativa, si todas valen.
fn segments(path: &str) -> Result<Vec<&str>, RemoteError> {
    let parts: Vec<&str> = path.split('/').collect();
    if parts.iter().all(|p| ok_name(p)) { Ok(parts) } else { Err(RemoteError::Other(t!("tool.connections.error.path", path = path.escape_debug()))) }
}

/// `dir` y `name` en una ruta del servidor. Cualquiera de los dos puede estar vacío.
fn join(dir: &str, name: &str) -> String {
    match (dir, name) {
        ("", _) => name.to_string(),
        (_, "") => dir.to_string(),
        _ => format!("{}/{name}", dir.trim_end_matches('/')),
    }
}

/// La carpeta y el nombre de una ruta relativa.
fn split_parent(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

/// Dos nombres junto a `path`, que no estén usados: el del temporal y el de la copia apartada.
fn side_names(path: &str) -> (String, String) {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    let tag = format!("{:x}", nanos ^ (u64::from(std::process::id()) << 40) ^ (COUNTER.fetch_add(1, Ordering::Relaxed) << 56));
    let (dir, name) = split_parent(path);
    // El nombre nuevo no puede pasar del máximo del servidor (255 bytes).
    let mut cut = name.len().min(150);
    while !name.is_char_boundary(cut) {
        cut -= 1;
    }
    let side = |ext| join(dir, &format!(".{}.temiktli-{tag}.{ext}", &name[..cut]));
    (side("tmp"), side("old"))
}

/// Lo que hace falta para poner un archivo recién subido en el lugar de otro.
trait Swap {
    fn rename(&mut self, from: &str, to: &str) -> Result<(), RemoteError>;
    fn exists(&mut self, path: &str) -> Result<bool, RemoteError>;
    fn delete(&mut self, path: &str) -> Result<(), RemoteError>;
}

fn reason(error: &RemoteError) -> String {
    match error {
        RemoteError::Other(text) => text.clone(),
        RemoteError::NotFound => t("tool.connections.error.not_found"),
        RemoteError::TooMuch => t("tool.connections.error.too_much"),
        RemoteError::Auth => t("tool.connections.error.auth"),
        RemoteError::HostKey { .. } => t("tool.connections.error.host_key"),
    }
}

/// Pone `temp` en `target`. Si el servidor no deja renombrar encima, aparta antes el anterior en
/// `backup`: nunca se borra antes de que el nuevo esté en su sitio.
fn swap_in(fs: &mut impl Swap, temp: &str, target: &str, backup: &str) -> Result<(), RemoteError> {
    let Err(first) = fs.rename(temp, target) else { return Ok(()) };
    if !matches!(fs.exists(target), Ok(true)) {
        let _ = fs.delete(temp);
        return Err(first);
    }
    let halfway = |error: &RemoteError| RemoteError::Other(t!("tool.connections.error.halfway", file = target, old = backup, new = temp, error = reason(error)));
    // Puede que se apartara y se perdiera la respuesta: se dice dónde mirar.
    if let Err(e) = fs.rename(target, backup) {
        return Err(halfway(&e));
    }
    if let Err(e) = fs.rename(temp, target) {
        if fs.rename(backup, target).is_err() {
            return Err(halfway(&e));
        }
        let _ = fs.delete(temp);
        return Err(e);
    }
    let _ = fs.delete(backup);
    Ok(())
}

/// El aviso de que un archivo sustituido no conserva los permisos que tenía.
fn mode_note(mode: u32) -> String {
    t!("tool.remote.note_mode", mode = format!("{mode:03o}"))
}

/// Segundos desde 1970 de una fecha UTC del calendario gregoriano.
fn epoch(year: i64, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(day) - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    days * 86_400 + i64::from(hour) * 3600 + i64::from(minute) * 60 + i64::from(second)
}


#[cfg(test)]
mod tests;
