//! SFTP, sobre `russh` y `russh-sftp`. Cada conexión lleva su propio ejecutor y se usa desde un
//! hilo de trabajo como si fuera síncrona.

use super::*;
use russh::client::{self, KeyboardInteractiveAuthResponse as Interactive};
use russh::MethodKind;
use russh::keys::{self, HashAlg, PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use russh_sftp::client::SftpSession;
use russh_sftp::client::error::Error as SftpError;
use russh_sftp::protocol::{FileAttributes, FileType, OpenFlags, StatusCode};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::runtime::Runtime;

const CHUNK: usize = 64 * 1024;

/// Acepta solo la huella guardada y apunta la que enseñó el servidor. Se comprueba al negociar,
/// antes de que se mande el usuario.
struct Checker {
    known: Option<String>,
    seen: Arc<Mutex<Option<String>>>,
}

impl client::Handler for Checker {
    type Error = russh::Error;

    async fn check_server_key(&mut self, key: &PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        let found = key.public_key().fingerprint(HashAlg::Sha256).to_string();
        let known = self.known.as_deref() == Some(found.as_str());
        *self.seen.lock().unwrap_or_else(|p| p.into_inner()) = Some(found);
        Ok(known)
    }
}

fn other(key: &str) -> RemoteError {
    RemoteError::Other(t(&format!("tool.connections.error.{key}")))
}

/// Un error del servidor, ya redactado. No se copia su texto: es ajeno.
fn sftp_error(error: SftpError) -> RemoteError {
    match error {
        SftpError::Status(s) => match s.status_code {
            StatusCode::NoSuchFile => RemoteError::NotFound,
            StatusCode::PermissionDenied => other("denied"),
            StatusCode::NoConnection | StatusCode::ConnectionLost => other("lost"),
            code => RemoteError::Other(t!("tool.connections.error.refused", code = code as u32)),
        },
        SftpError::Timeout => other("timeout"),
        _ => other("lost"),
    }
}

/// Lo que queda por recibir. La biblioteca lee un listado hasta el final por largo que sea: al
/// pasarse, se corta la conexión.
#[derive(Clone)]
struct Allowance(Arc<AtomicU64>);

impl Allowance {
    fn set(&self, bytes: u64) {
        self.0.store(bytes, Ordering::Relaxed);
    }
    fn spent(&self) -> bool {
        self.0.load(Ordering::Relaxed) == 0
    }
}

struct Metered<S> {
    inner: S,
    left: Allowance,
}

impl<S: AsyncRead + Unpin> AsyncRead for Metered<S> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        let before = buf.filled().len();
        std::task::ready!(Pin::new(&mut self.inner).poll_read(cx, buf))?;
        let left = self.left.0.load(Ordering::Relaxed);
        if left != u64::MAX {
            self.left.set(left.saturating_sub((buf.filled().len() - before) as u64));
            if self.left.spent() {
                return Poll::Ready(Err(std::io::ErrorKind::OutOfMemory.into()));
            }
        }
        Poll::Ready(Ok(()))
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Metered<S> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

/// Espera `future` como mucho `IO_TIMEOUT`.
async fn limit<T>(future: impl Future<Output = T>) -> Result<T, RemoteError> {
    tokio::time::timeout(IO_TIMEOUT, future).await.map_err(|_| other("timeout"))
}

/// Lee la clave privada de `path`. Con frase de paso y sin ella (o mala), `Auth`.
fn load_key(path: &str, passphrase: Option<&str>) -> Result<keys::PrivateKey, RemoteError> {
    let text = std::fs::read_to_string(path).map_err(|e| RemoteError::Other(t!("tool.connections.error.key_unreadable", error = e)))?;
    if let Ok(key) = keys::decode_secret_key(&text, None) {
        return Ok(key);
    }
    if !text.contains("PRIVATE KEY") {
        return Err(other("key_bad"));
    }
    match passphrase {
        Some(p) => keys::decode_secret_key(&text, Some(p)).map_err(|_| RemoteError::Auth),
        None => Err(RemoteError::Auth),
    }
}

async fn authenticate(handle: &mut client::Handle<Checker>, to: &Connection, secret: Option<&str>) -> Result<(), RemoteError> {
    let lost = |_| other("lost");
    if to.uses_key() {
        let key = load_key(to.key_file.as_deref().unwrap_or_default(), secret)?;
        // RSA solo con SHA-2.
        let hash = if key.algorithm().is_rsa() {
            Some(handle.best_supported_rsa_hash().await.map_err(lost)?.flatten().unwrap_or(HashAlg::Sha256))
        } else {
            None
        };
        let result = handle.authenticate_publickey(&to.user, PrivateKeyWithHashAlg::new(Arc::new(key), hash)).await.map_err(lost)?;
        return if result.success() { Ok(()) } else { Err(RemoteError::Auth) };
    }
    let password = secret.ok_or(RemoteError::Auth)?;
    let remaining = match handle.authenticate_password(&to.user, password).await.map_err(lost)? {
        client::AuthResult::Success => return Ok(()),
        client::AuthResult::Failure { remaining_methods, .. } => remaining_methods,
    };
    // Algunos servidores piden la contraseña como «pregunta y respuesta».
    if !remaining.contains(&MethodKind::KeyboardInteractive) {
        return Err(RemoteError::Auth);
    }
    let mut reply = handle.authenticate_keyboard_interactive_start(&to.user, None::<String>).await.map_err(lost)?;
    let mut answered = false;
    for _ in 0..4 {
        reply = match reply {
            Interactive::Success => return Ok(()),
            Interactive::Failure { .. } => break,
            Interactive::InfoRequest { prompts, .. } => {
                // La contraseña, una vez y solo a una pregunta que no se ve al escribir.
                let answers = match prompts.as_slice() {
                    [] => Vec::new(),
                    [p] if !p.echo && !answered => {
                        answered = true;
                        vec![password.to_string()]
                    }
                    _ => break,
                };
                handle.authenticate_keyboard_interactive_respond(answers).await.map_err(lost)?
            }
        };
    }
    Err(RemoteError::Auth)
}

pub(super) struct Sftp {
    runtime: Runtime,
    session: SftpSession,
    /// Mantiene viva la conexión.
    _handle: client::Handle<Checker>,
    base: String,
    allowance: Allowance,
    /// Lo que hay que contar de lo último que se escribió.
    notes: Vec<String>,
}

async fn open(to: &Connection, secret: Option<&str>, allowance: Allowance) -> Result<(client::Handle<Checker>, SftpSession), RemoteError> {
    let seen = Arc::new(Mutex::new(None));
    let checker = Checker { known: to.fingerprint.clone(), seen: seen.clone() };
    let mut config = client::Config::default();
    config.keepalive_interval = Some(Duration::from_secs(30));
    let config = Arc::new(config);
    let address = (to.host.as_str(), to.port_or_default());
    let connected = tokio::time::timeout(CONNECT_TIMEOUT, client::connect(config, address, checker)).await;
    let mut handle = match connected {
        Ok(Ok(handle)) => handle,
        failed => {
            let found = seen.lock().unwrap_or_else(|p| p.into_inner()).take();
            return Err(match (found, failed) {
                (Some(found), _) if to.fingerprint.as_deref() != Some(found.as_str()) => RemoteError::HostKey { found, known: to.fingerprint.clone() },
                (_, Err(_)) => other("timeout"),
                (_, Ok(Err(russh::Error::IO(e)))) => RemoteError::Other(t!("tool.connections.error.connect", error = e)),
                _ => other("handshake"),
            });
        }
    };
    limit(authenticate(&mut handle, to, secret)).await??;
    let session = limit(async {
        let channel = handle.channel_open_session().await.map_err(|_| other("no_sftp"))?;
        channel.request_subsystem(true, "sftp").await.map_err(|_| other("no_sftp"))?;
        SftpSession::new(Metered { inner: channel.into_stream(), left: allowance }).await.map_err(|_| other("no_sftp"))
    })
    .await??;
    session.set_timeout(IO_TIMEOUT.as_secs());
    Ok((handle, session))
}

impl Sftp {
    pub(super) fn connect(to: &Connection, secret: Option<&str>) -> Result<Sftp, RemoteError> {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| RemoteError::Other(e.to_string()))?;
        let allowance = Allowance(Arc::new(AtomicU64::new(u64::MAX)));
        let (handle, session) = runtime.block_on(open(to, secret, allowance.clone()))?;
        Ok(Sftp { runtime, session, _handle: handle, base: to.remote_dir.clone(), allowance, notes: Vec::new() })
    }

    fn full(&self, rel: &str) -> String {
        match join(&self.base, rel) {
            empty if empty.is_empty() => ".".to_string(),
            full => full,
        }
    }

    /// Los atributos de `rel` sin seguir un enlace; `None` si no está.
    async fn lstat(&self, rel: &str) -> Result<Option<FileAttributes>, RemoteError> {
        match self.session.symlink_metadata(self.full(rel)).await {
            Ok(attrs) => Ok(Some(attrs)),
            Err(SftpError::Status(s)) if s.status_code == StatusCode::NoSuchFile => Ok(None),
            Err(e) => Err(sftp_error(e)),
        }
    }

    /// Cada carpeta de `dir` es una carpeta de verdad, no un enlace que saque de la del sitio.
    async fn check_dirs(&self, dir: &str) -> Result<(), RemoteError> {
        if dir.is_empty() {
            return Ok(());
        }
        let mut at = String::new();
        for part in segments(dir)? {
            at = join(&at, part);
            if self.lstat(&at).await?.is_none_or(|a| a.file_type() != FileType::Dir) {
                return Err(RemoteError::NotFound);
            }
        }
        Ok(())
    }

    /// Comprueba la ruta de un archivo y devuelve lo que hay en ella.
    async fn file(&self, path: &str) -> Result<Option<FileAttributes>, RemoteError> {
        segments(path)?;
        self.check_dirs(split_parent(path).0).await?;
        let attrs = self.lstat(path).await?;
        match &attrs {
            Some(a) if a.file_type() != FileType::File => Err(RemoteError::Other(t!("tool.connections.error.not_a_file", path = path))),
            _ => Ok(attrs),
        }
    }

    async fn list_dir(&self, dir: &str) -> Result<Vec<Entry>, RemoteError> {
        self.check_dirs(dir).await?;
        self.allowance.set(MAX_LISTING as u64);
        let found = limit(self.session.read_dir(self.full(dir))).await;
        // Si se pasó, se queda a cero: esta conexión ya no sirve.
        if self.allowance.spent() {
            return Err(RemoteError::TooMuch);
        }
        self.allowance.set(u64::MAX);
        let mut out = Vec::new();
        for (i, item) in found?.map_err(sftp_error)?.enumerate() {
            if i >= MAX_ENTRIES {
                return Err(RemoteError::TooMuch);
            }
            // Un nombre que no es UTF-8 llega alterado y no se podría volver a pedir.
            let name = item.file_name();
            if !ok_name(&name) || name.contains('\u{FFFD}') {
                continue;
            }
            let mut attrs = item.metadata();
            // Sin permisos en la lista, el tipo se pregunta aparte.
            if attrs.permissions.is_none() {
                match self.lstat(&join(dir, &name)).await? {
                    Some(a) => attrs = a,
                    None => continue,
                }
            }
            let is_dir = match attrs.file_type() {
                FileType::Dir => true,
                FileType::File => false,
                _ => continue,
            };
            out.push(Entry { path: join(dir, &name), dir: is_dir, size: if is_dir { 0 } else { attrs.len() }, mtime: attrs.mtime.map(i64::from) });
        }
        Ok(out)
    }

    async fn read_file(&self, path: &str) -> Result<Vec<u8>, RemoteError> {
        let size = self.file(path).await?.ok_or(RemoteError::NotFound)?.len();
        if size > MAX_READ {
            return Err(other("too_big"));
        }
        let mut file = limit(self.session.open(self.full(path))).await?.map_err(sftp_error)?;
        let mut out = Vec::new();
        let mut buffer = vec![0; CHUNK];
        loop {
            let n = limit(file.read(&mut buffer)).await?.map_err(|_| other("lost"))?;
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buffer[..n]);
            if out.len() as u64 > MAX_READ {
                return Err(other("too_big"));
            }
        }
        if (out.len() as u64) < size {
            return Err(other("lost"));
        }
        Ok(out)
    }

    /// Sube `bytes` a un archivo nuevo y comprueba que llegó entero. Devuelve `false` si no se le
    /// pudieron dar los permisos `mode`.
    async fn upload(&self, temp: &str, bytes: &[u8], mode: Option<u32>) -> Result<bool, RemoteError> {
        let mut attrs = FileAttributes::empty();
        attrs.permissions = mode.map(|m| m & 0o7777);
        let flags = OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::WRITE;
        let mut file = limit(self.session.open_with_flags_and_attributes(self.full(temp), flags, attrs.clone())).await?.map_err(sftp_error)?;
        for chunk in bytes.chunks(CHUNK) {
            limit(file.write_all(chunk)).await?.map_err(|_| other("upload"))?;
        }
        limit(file.shutdown()).await?.map_err(|_| other("upload"))?;
        let written = limit(self.session.symlink_metadata(self.full(temp))).await?.map_err(sftp_error)?;
        if written.len() != bytes.len() as u64 {
            return Err(other("upload"));
        }
        // La máscara del servidor puede haber quitado permisos que el anterior tenía.
        let Some(mode) = attrs.permissions else { return Ok(true) };
        let set = limit(self.session.set_metadata(self.full(temp), attrs)).await?.is_ok();
        Ok(set || written.permissions.is_some_and(|m| m & 0o7777 == mode))
    }
}

/// Para `swap_in`: las rutas llegan relativas.
struct Files<'a>(&'a Sftp);

impl Swap for Files<'_> {
    fn rename(&mut self, from: &str, to: &str) -> Result<(), RemoteError> {
        let sftp = self.0;
        sftp.runtime.block_on(async { limit(sftp.session.rename(sftp.full(from), sftp.full(to))).await?.map_err(sftp_error) })
    }
    fn exists(&mut self, path: &str) -> Result<bool, RemoteError> {
        let sftp = self.0;
        sftp.runtime.block_on(async { Ok(limit(sftp.lstat(path)).await??.is_some()) })
    }
    fn delete(&mut self, path: &str) -> Result<(), RemoteError> {
        let sftp = self.0;
        sftp.runtime.block_on(async { limit(sftp.session.remove_file(sftp.full(path))).await?.map_err(sftp_error) })
    }
}

impl Remote for Sftp {
    fn list(&mut self, dir: &str) -> Result<Vec<Entry>, RemoteError> {
        self.runtime.block_on(self.list_dir(dir))
    }

    fn read(&mut self, path: &str) -> Result<Vec<u8>, RemoteError> {
        self.runtime.block_on(self.read_file(path))
    }

    fn write(&mut self, path: &str, bytes: &[u8]) -> Result<(), RemoteError> {
        self.notes.clear();
        let (temp, backup) = side_names(path);
        let (replaced, lost_mode) = self.runtime.block_on(async {
            let mode = self.file(path).await?.and_then(|a| a.permissions);
            let kept = match self.upload(&temp, bytes, mode).await {
                Ok(kept) => kept,
                Err(e) => {
                    let _ = limit(self.session.remove_file(self.full(&temp))).await;
                    return Err(e);
                }
            };
            // Con `posix-rename@openssh.com` el cambio es de una sola vez.
            let replaced = matches!(limit(self.session.posix_rename(self.full(&temp), self.full(path))).await, Ok(Ok(true)));
            Ok((replaced, mode.filter(|_| !kept)))
        })?;
        if !replaced {
            swap_in(&mut Files(self), &temp, path, &backup)?;
        }
        self.notes.extend(lost_mode.map(|m| mode_note(m & 0o7777)));
        Ok(())
    }

    fn notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notes)
    }

    fn mkdir(&mut self, path: &str) -> Result<(), RemoteError> {
        self.runtime.block_on(async {
            segments(path)?;
            self.check_dirs(split_parent(path).0).await?;
            match self.lstat(path).await? {
                Some(a) if a.file_type() == FileType::Dir => Ok(()),
                Some(_) => Err(RemoteError::Other(t!("tool.connections.error.not_a_dir", path = path))),
                None => limit(self.session.create_dir(self.full(path))).await?.map_err(sftp_error),
            }
        })
    }

    fn remove_file(&mut self, path: &str) -> Result<(), RemoteError> {
        self.runtime.block_on(async {
            self.file(path).await?.ok_or(RemoteError::NotFound)?;
            limit(self.session.remove_file(self.full(path))).await?.map_err(sftp_error)
        })
    }
}
