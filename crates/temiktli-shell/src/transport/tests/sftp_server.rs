//! Un servidor SSH con SFTP, lo justo para las pruebas, sobre una carpeta temporal.

use super::*;
use russh::keys;
use russh::server::{self, Auth, Msg, Session};
use russh::{Channel, ChannelId, MethodKind, MethodSet};
use russh_sftp::protocol::{Attrs, Data, File, FileAttributes, FileMode, Handle, Name, OpenFlags, Packet, SftpHandle, SftpString, Status, StatusCode, Version};
use std::borrow::Cow;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex};

const HOST_KEY: &str = include_str!("../fixtures/servidor");
const OTHER_HOST_KEY: &str = include_str!("../fixtures/servidor_otro");

#[derive(Default, Clone)]
struct Setup {
    root: PathBuf,
    posix_rename: bool,
    interactive_only: bool,
    /// Corta la conexión al pasar de tantos bytes subidos.
    cut_after: Option<u64>,
    /// Lo que hay en `largo`: cuántos archivos y lo que mide cada nombre.
    long: Option<(usize, usize)>,
    /// Crea los archivos con 644 y no deja cambiarlo; `index.html` tiene 755.
    refuse_chmod: bool,
}

/// Lo que se apunta para comprobarlo después.
#[derive(Default)]
struct Seen {
    attempts: AtomicUsize,
    algorithms: Mutex<Vec<String>>,
}

struct Server {
    port: u16,
    seen: Arc<Seen>,
    fingerprint: String,
}

fn client_keys() -> Vec<keys::PublicKey> {
    [
        (include_str!("../fixtures/cliente"), None),
        (include_str!("../fixtures/cliente_frase"), Some("frase de prueba")),
        (include_str!("../fixtures/cliente_rsa"), Some("frase de prueba")),
    ]
    .iter()
    .map(|(text, pass)| keys::decode_secret_key(text, *pass).unwrap().public_key().clone())
    .collect()
}

fn fixture(name: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/transport/fixtures").join(name).to_string_lossy().into_owned()
}

fn start(setup: Setup) -> Server {
    serve_on(setup, 0, HOST_KEY)
}

fn serve_on(setup: Setup, port: u16, host_key: &str) -> Server {
    let key = keys::decode_secret_key(host_key, None).unwrap();
    let fingerprint = key.public_key().fingerprint(keys::HashAlg::Sha256).to_string();
    let listener = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Seen::default());
    let counted = seen.clone();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async move {
            listener.set_nonblocking(true).unwrap();
            let listener = tokio::net::TcpListener::from_std(listener).unwrap();
            let mut config = server::Config::default();
            config.keys = vec![key];
            config.auth_rejection_time = Duration::from_millis(10);
            config.auth_rejection_time_initial = Some(Duration::ZERO);
            let config = Arc::new(config);
            loop {
                let Ok((stream, _)) = listener.accept().await else { break };
                let stream = stream.into_std().unwrap();
                let socket = Arc::new(stream.try_clone().unwrap());
                let stream = tokio::net::TcpStream::from_std(stream).unwrap();
                let ssh = Ssh { setup: setup.clone(), seen: counted.clone(), socket, channels: HashMap::new() };
                let config = config.clone();
                tokio::spawn(async move {
                    if let Ok(session) = server::run_stream(config, stream, ssh).await {
                        let _ = session.await;
                    }
                });
            }
        });
    });
    Server { port, seen, fingerprint }
}

struct Ssh {
    setup: Setup,
    seen: Arc<Seen>,
    socket: Arc<std::net::TcpStream>,
    channels: HashMap<ChannelId, Channel<Msg>>,
}

impl Ssh {
    fn reject_to(&self) -> Auth {
        let next = self.setup.interactive_only.then(|| MethodSet::from(&[MethodKind::KeyboardInteractive][..]));
        Auth::Reject { proceed_with_methods: next, partial_success: false }
    }
}

impl server::Handler for Ssh {
    type Error = russh::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        self.seen.attempts.fetch_add(1, Ordering::SeqCst);
        let ok = !self.setup.interactive_only && user == "ana" && password == PASSWORD;
        Ok(if ok { Auth::Accept } else { self.reject_to() })
    }

    async fn auth_keyboard_interactive<'a>(&'a mut self, user: &str, _: &str, response: Option<server::Response<'a>>) -> Result<Auth, Self::Error> {
        self.seen.attempts.fetch_add(1, Ordering::SeqCst);
        match response {
            None => Ok(Auth::Partial { name: "".into(), instructions: "".into(), prompts: Cow::Borrowed(&[(Cow::Borrowed("Password: "), false)]) }),
            Some(mut answers) => {
                let ok = user == "ana" && answers.next().is_some_and(|a| a.as_ref() == PASSWORD.as_bytes());
                Ok(if ok { Auth::Accept } else { self.reject_to() })
            }
        }
    }

    async fn auth_publickey(&mut self, user: &str, key: server::VerifiedPublicKey<'_>) -> Result<Auth, Self::Error> {
        self.seen.attempts.fetch_add(1, Ordering::SeqCst);
        self.seen.algorithms.lock().unwrap().push(key.algorithm.to_string());
        let ok = user == "ana" && client_keys().iter().any(|k| k.key_data() == key.public_key.key_data());
        Ok(if ok { Auth::Accept } else { Auth::reject() })
    }

    async fn channel_open_session(&mut self, channel: Channel<Msg>, reply: server::ChannelOpenHandle, _: &mut Session) -> Result<(), Self::Error> {
        self.channels.insert(channel.id(), channel);
        reply.accept().await;
        Ok(())
    }

    async fn subsystem_request(&mut self, id: ChannelId, name: &str, session: &mut Session) -> Result<(), Self::Error> {
        let Some(channel) = self.channels.remove(&id).filter(|_| name == "sftp") else {
            return session.channel_failure(id);
        };
        session.channel_success(id)?;
        let sftp = Sftpd { setup: self.setup.clone(), socket: self.socket.clone(), handles: HashMap::new(), next: 0, uploaded: 0 };
        russh_sftp::server::run(channel.into_stream(), sftp).await;
        Ok(())
    }
}

enum Open {
    File(std::fs::File),
    Dir(Vec<File>),
}

struct Sftpd {
    setup: Setup,
    socket: Arc<std::net::TcpStream>,
    handles: HashMap<String, (PathBuf, Open)>,
    next: u32,
    uploaded: u64,
}

fn ok(id: u32) -> Status {
    Status { id, status_code: StatusCode::Ok, error_message: "Ok".into(), language_tag: "en".into() }
}

fn attrs_of(path: &Path) -> Result<FileAttributes, StatusCode> {
    let meta = std::fs::metadata(path).map_err(|_| StatusCode::NoSuchFile)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let kind = match () {
        _ if name.starts_with("enlace") => FileMode::LNK,
        _ if name.starts_with("especial") => FileMode::FIFO,
        _ if meta.is_dir() => FileMode::DIR,
        _ => FileMode::REG,
    };
    let mut attrs = FileAttributes::empty();
    attrs.size = Some(meta.len());
    attrs.permissions = Some(kind.bits() | 0o644);
    attrs.mtime = Some(1_767_323_045);
    attrs.atime = Some(1_767_323_045);
    Ok(attrs)
}

impl Sftpd {
    fn at(&self, path: &SftpString) -> PathBuf {
        assert!(!path.split('/').any(|s| s == ".."), "salió una ruta con ..: {path}");
        self.setup.root.join(path.trim_start_matches('/'))
    }

    fn handle(&mut self, id: u32, path: PathBuf, open: Open) -> Handle {
        self.next += 1;
        let name = self.next.to_string();
        self.handles.insert(name.clone(), (path, open));
        Handle { id, handle: name.into_bytes().into() }
    }

    fn move_file(&self, id: u32, from: &SftpString, to: &SftpString, replace: bool) -> Result<Status, StatusCode> {
        let (from, to) = (self.at(from), self.at(to));
        if !replace && to.exists() {
            return Err(StatusCode::Failure);
        }
        std::fs::rename(from, to).map_err(|_| StatusCode::Failure)?;
        Ok(ok(id))
    }
}

fn name_of(handle: &SftpHandle) -> String {
    String::from_utf8_lossy(AsRef::<[u8]>::as_ref(handle)).into_owned()
}

impl russh_sftp::server::Handler for Sftpd {
    type Error = StatusCode;

    fn unimplemented(&self) -> Self::Error {
        StatusCode::OpUnsupported
    }

    async fn init(&mut self, _: u32, _: HashMap<String, String>) -> Result<Version, Self::Error> {
        let mut version = Version::new();
        if self.setup.posix_rename {
            version.extensions.insert("posix-rename@openssh.com".into(), "1".into());
        }
        Ok(version)
    }

    async fn open(&mut self, id: u32, filename: SftpString, flags: OpenFlags, _: FileAttributes) -> Result<Handle, Self::Error> {
        let path = self.at(&filename);
        let file = std::fs::OpenOptions::new()
            .read(flags.contains(OpenFlags::READ))
            .write(flags.contains(OpenFlags::WRITE))
            .create_new(flags.contains(OpenFlags::CREATE))
            .open(&path)
            .map_err(|_| StatusCode::NoSuchFile)?;
        Ok(self.handle(id, path, Open::File(file)))
    }

    async fn close(&mut self, id: u32, handle: SftpHandle) -> Result<Status, Self::Error> {
        self.handles.remove(&name_of(&handle));
        Ok(ok(id))
    }

    async fn read(&mut self, id: u32, handle: SftpHandle, offset: u64, len: u32) -> Result<Data, Self::Error> {
        let Some((_, Open::File(file))) = self.handles.get_mut(&name_of(&handle)) else { return Err(StatusCode::Failure) };
        let mut data = vec![0; len as usize];
        file.seek(SeekFrom::Start(offset)).map_err(|_| StatusCode::Failure)?;
        let n = file.read(&mut data).map_err(|_| StatusCode::Failure)?;
        if n == 0 {
            return Err(StatusCode::Eof);
        }
        data.truncate(n);
        Ok(Data { id, data })
    }

    async fn write(&mut self, id: u32, handle: SftpHandle, offset: u64, data: Vec<u8>) -> Result<Status, Self::Error> {
        self.uploaded += data.len() as u64;
        if self.setup.cut_after.is_some_and(|cut| self.uploaded > cut) {
            let _ = self.socket.shutdown(std::net::Shutdown::Both);
            return Err(StatusCode::ConnectionLost);
        }
        let Some((_, Open::File(file))) = self.handles.get_mut(&name_of(&handle)) else { return Err(StatusCode::Failure) };
        file.seek(SeekFrom::Start(offset)).map_err(|_| StatusCode::Failure)?;
        file.write_all(&data).map_err(|_| StatusCode::Failure)?;
        Ok(ok(id))
    }

    async fn lstat(&mut self, id: u32, path: SftpString) -> Result<Attrs, Self::Error> {
        let mut attrs = attrs_of(&self.at(&path))?;
        if self.setup.refuse_chmod && path.ends_with("/index.html") {
            attrs.permissions = Some(FileMode::REG.bits() | 0o755);
        }
        Ok(Attrs { id, attrs })
    }

    async fn stat(&mut self, id: u32, path: SftpString) -> Result<Attrs, Self::Error> {
        Ok(Attrs { id, attrs: attrs_of(&self.at(&path))? })
    }

    async fn setstat(&mut self, id: u32, _: SftpString, _: FileAttributes) -> Result<Status, Self::Error> {
        if self.setup.refuse_chmod {
            return Err(StatusCode::PermissionDenied);
        }
        Ok(ok(id))
    }

    async fn opendir(&mut self, id: u32, path: SftpString) -> Result<Handle, Self::Error> {
        let path = self.at(&path);
        let entries = std::fs::read_dir(&path).map_err(|_| StatusCode::NoSuchFile)?;
        let mut files: Vec<File> = entries
            .flatten()
            .map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                File { longname: String::new(), attrs: attrs_of(&e.path()).unwrap(), filename: name }
            })
            .collect();
        if let Some((count, width)) = self.setup.long.filter(|_| path.ends_with("largo")) {
            let attrs = attrs_of(&self.setup.root.join("web/index.html")).unwrap();
            files = (0..count).map(|i| File { longname: String::new(), attrs: attrs.clone(), filename: format!("{i:0width$}") }).collect();
        }
        // Nombres que un servidor no debería dar: no salen en la lista.
        for name in ["..", "../fuera", "a\\b", "a\nb"] {
            files.push(File { longname: String::new(), attrs: FileAttributes::dummy(), filename: name.to_string() });
        }
        Ok(self.handle(id, path, Open::Dir(files)))
    }

    async fn readdir(&mut self, id: u32, handle: SftpHandle) -> Result<Name, Self::Error> {
        let Some((_, Open::Dir(files))) = self.handles.get_mut(&name_of(&handle)) else { return Err(StatusCode::Failure) };
        // Por partes, como hacen los de verdad.
        let some: Vec<File> = files.drain(..files.len().min(500)).collect();
        if some.is_empty() { Err(StatusCode::Eof) } else { Ok(Name { id, files: some }) }
    }

    async fn remove(&mut self, id: u32, filename: SftpString) -> Result<Status, Self::Error> {
        std::fs::remove_file(self.at(&filename)).map_err(|_| StatusCode::NoSuchFile)?;
        Ok(ok(id))
    }

    async fn mkdir(&mut self, id: u32, path: SftpString, _: FileAttributes) -> Result<Status, Self::Error> {
        std::fs::create_dir(self.at(&path)).map_err(|_| StatusCode::Failure)?;
        Ok(ok(id))
    }

    async fn rename(&mut self, id: u32, old: SftpString, new: SftpString) -> Result<Status, Self::Error> {
        self.move_file(id, &old, &new, false)
    }

    async fn extended(&mut self, id: u32, request: String, data: Vec<u8>) -> Result<Packet, Self::Error> {
        if request != "posix-rename@openssh.com" || !self.setup.posix_rename {
            return Err(StatusCode::OpUnsupported);
        }
        let mut rest = data.as_slice();
        let mut text = || {
            let (len, tail) = rest.split_at(4);
            let (value, tail) = tail.split_at(u32::from_be_bytes(len.try_into().unwrap()) as usize);
            rest = tail;
            String::from_utf8(value.to_vec()).unwrap()
        };
        let (from, to) = (text(), text());
        self.move_file(id, &from, &to, true).map(Packet::Status)
    }
}

/// Una conexión ya aceptada y con la contraseña escrita.
fn ready(server: &Server) -> Connection {
    let c = Connection { fingerprint: Some(server.fingerprint.clone()), remote_dir: "web".into(), ..connection(Protocol::Sftp, server.port) };
    secrets::keep(&c.account(), PASSWORD, false);
    c
}

fn error_of(c: &Connection) -> RemoteError {
    match connect(c) {
        Ok(_) => panic!("conectó"),
        Err(e) => e,
    }
}

#[test]
fn an_unknown_or_changed_server_key_is_reported_and_nothing_is_sent() {
    let server = start(Setup { root: site("huella"), ..Default::default() });
    let mut c = ready(&server);
    c.fingerprint = None;
    assert_eq!(error_of(&c), RemoteError::HostKey { found: server.fingerprint.clone(), known: None });
    assert!(server.fingerprint.starts_with("SHA256:"));
    let old = keys::decode_secret_key(OTHER_HOST_KEY, None).unwrap().public_key().fingerprint(keys::HashAlg::Sha256).to_string();
    c.fingerprint = Some(old.clone());
    assert_eq!(error_of(&c), RemoteError::HostKey { found: server.fingerprint.clone(), known: Some(old) });
    assert_eq!(server.seen.attempts.load(Ordering::SeqCst), 0, "se mandaron credenciales");
}

#[test]
fn a_bad_or_missing_password_is_an_auth_error_that_does_not_carry_it() {
    let server = start(Setup { root: site("mala"), ..Default::default() });
    let c = ready(&server);
    secrets::keep(&c.account(), "otra-s3creta", false);
    assert_eq!(error_of(&c), RemoteError::Auth);
    secrets::forget(&c.account());
    assert_eq!(error_of(&c), RemoteError::Auth);
}

#[test]
fn files_are_listed_read_written_and_removed_inside_the_site_folder() {
    for posix_rename in [true, false] {
        let root = site("ordenes");
        let server = start(Setup { root: root.clone(), posix_rename, ..Default::default() });
        let mut remote = connect(&ready(&server)).unwrap();
        exercise(remote.as_mut(), &root);
    }
}

#[test]
fn a_server_that_only_asks_for_the_password_as_a_question_also_works() {
    let server = start(Setup { root: site("pregunta"), interactive_only: true, ..Default::default() });
    let c = ready(&server);
    assert!(connect(&c).is_ok());
    secrets::keep(&c.account(), "mala", false);
    assert_eq!(error_of(&c), RemoteError::Auth);
}

#[test]
fn ed25519_and_rsa_sha2_keys_with_and_without_passphrase() {
    let server = start(Setup { root: site("claves"), ..Default::default() });
    for (file, passphrase) in [("cliente", None), ("cliente_frase", Some("frase de prueba")), ("cliente_rsa", Some("frase de prueba"))] {
        let c = Connection { key_file: Some(fixture(file)), ..ready(&server) };
        secrets::forget(&c.account());
        if let Some(passphrase) = passphrase {
            assert_eq!(error_of(&c), RemoteError::Auth, "{file} sin frase");
            secrets::keep(&c.account(), "mala", false);
            assert_eq!(error_of(&c), RemoteError::Auth, "{file} con mala frase");
            secrets::keep(&c.account(), passphrase, false);
        }
        assert!(connect(&c).is_ok(), "{file}");
    }
    let algorithms = server.seen.algorithms.lock().unwrap().join(",");
    assert!(algorithms.contains("rsa-sha2-") && !algorithms.split(',').any(|a| a == "ssh-rsa"), "{algorithms}");
    let missing = Connection { key_file: Some(fixture("no-esta")), ..ready(&server) };
    assert!(matches!(error_of(&missing), RemoteError::Other(_)));
}

#[test]
fn a_connection_cut_while_uploading_keeps_the_previous_file() {
    let root = site("corte");
    let server = start(Setup { root: root.clone(), posix_rename: true, cut_after: Some(100_000), ..Default::default() });
    let mut remote = connect(&ready(&server)).unwrap();
    let result = remote.write("index.html", &vec![7; 1_000_000]);
    assert!(matches!(result, Err(RemoteError::Other(_))), "{result:?}");
    assert_eq!(std::fs::read(root.join("web/index.html")).unwrap(), b"viejo");
}

#[test]
fn nobody_listening_is_a_plain_error() {
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    assert!(matches!(error_of(&connection(Protocol::Sftp, port)), RemoteError::Other(_)));
}

/// No es una prueba: es el servidor que arranca `scripts/e2e/escenarios/conexiones.js`. Atiende hasta
/// que se le cierra la entrada estándar. `TEMIKTLI_E2E_SFTP` = `puerto;carpeta;otra clave (0|1)`.
#[test]
#[ignore]
fn servidor_sftp_de_e2e() {
    let Ok(spec) = std::env::var("TEMIKTLI_E2E_SFTP") else { return };
    let parts: Vec<&str> = spec.split(';').collect();
    let setup = Setup { root: parts[1].into(), posix_rename: true, ..Default::default() };
    let key = if parts[2] == "1" { OTHER_HOST_KEY } else { HOST_KEY };
    let server = serve_on(setup, parts[0].parse().unwrap(), key);
    println!("LISTO {}", server.fingerprint);
    let mut line = String::new();
    while std::io::stdin().read_line(&mut line).is_ok_and(|n| n > 0) {
        println!("INTENTOS {}", server.seen.attempts.load(Ordering::SeqCst));
        line.clear();
    }
}

#[test]
fn a_site_is_published_over_sftp_from_end_to_end() {
    for posix_rename in [true, false] {
        let root = site("publicar-sftp");
        let server = start(Setup { root: root.clone(), posix_rename, ..Default::default() });
        publish(connect(&ready(&server)).unwrap().as_mut(), &root);
    }
}

/// Lo mismo que por FTPS: un servidor que no acabara nunca llenaría la memoria.
#[test]
fn a_listing_that_is_too_long_is_cut_and_reported_over_sftp() {
    // Los cuatro nombres que no valen, que manda siempre, también cuentan.
    let cases = [((MAX_ENTRIES - 4, 8), Ok(MAX_ENTRIES - 4)), ((MAX_ENTRIES, 8), Err(RemoteError::TooMuch)), ((MAX_ENTRIES - 100, 250), Err(RemoteError::TooMuch))];
    for (long, expected) in cases {
        let root = site("sftp-largo");
        std::fs::create_dir(root.join("web/largo")).unwrap();
        let server = start(Setup { root, long: Some(long), ..Default::default() });
        let mut remote = connect(&ready(&server)).unwrap();
        assert_eq!(remote.list("sub").map(|l| l.len()), Ok(1));
        assert_eq!(remote.list("largo").map(|l| l.len()), expected, "{long:?}");
    }
}

#[test]
fn permissions_that_cannot_be_kept_are_told_over_sftp() {
    let root = site("sftp-sin-permisos");
    let server = start(Setup { root: root.clone(), posix_rename: true, refuse_chmod: true, ..Default::default() });
    let mut remote = connect(&ready(&server)).unwrap();
    remote.write("index.html", b"nuevo").unwrap();
    assert_eq!(std::fs::read(root.join("web/index.html")).unwrap(), b"nuevo");
    assert_eq!(remote.notes(), [t!("tool.remote.note_mode", mode = "755")]);
    remote.write(".htaccess", b"y").unwrap();
    assert_eq!(remote.notes(), Vec::<String>::new());
}
