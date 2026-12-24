//! La conexión con el servidor (SFTP y FTPS) y los datos de cada conexión (Fase 37).
#![allow(dead_code)]

use crate::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;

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
    /// Un motivo ya redactado para enseñarlo. Nunca lleva la contraseña.
    Other(String),
}

/// Lo que se puede hacer en el servidor. Las rutas son relativas a la carpeta remota del sitio, con
/// `/` y sin `..`. Se usa siempre fuera del hilo de la ventana.
pub(crate) trait Remote: Send {
    /// Lo que hay directamente en `dir` (`""`: la carpeta del sitio).
    fn list(&mut self, dir: &str) -> Result<Vec<Entry>, RemoteError>;
    fn read(&mut self, path: &str) -> Result<Vec<u8>, RemoteError>;
    /// Sustituye el archivo entero sin dejarlo a medias si se corta (temporal y cambio de nombre).
    fn write(&mut self, path: &str, bytes: &[u8]) -> Result<(), RemoteError>;
    fn mkdir(&mut self, path: &str) -> Result<(), RemoteError>;
    fn remove_file(&mut self, path: &str) -> Result<(), RemoteError>;
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Protocol {
    #[default]
    Sftp,
    Ftps,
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

/// Las conexiones del sitio `site`.
pub(crate) fn connections_of(_site: &Path) -> Vec<Connection> {
    Vec::new()
}

/// Conecta (en un hilo de trabajo). Lee el secreto del almacén del sistema.
pub(crate) fn connect(_to: &Connection) -> Result<Box<dyn Remote>, RemoteError> {
    Err(RemoteError::NotFound)
}

impl App {
    pub(crate) fn connections_msg(&mut self, _msg: Value) {}

    pub(crate) fn connections_done(&mut self, _run: u64, _msg: Value) {}
}
