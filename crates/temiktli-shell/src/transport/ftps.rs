//! FTPS explícito (`AUTH TLS`), sobre `suppaftp`. El certificado y el nombre del servidor se
//! verifican siempre y el canal de datos va también cifrado: no hay forma de saltárselo.

use super::*;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::str::FromStr;
use std::sync::Arc;
use std::time::Instant;
use suppaftp::rustls::{self, ClientConfig, RootCertStore};
use suppaftp::{FtpError, Mode, RustlsConnector, RustlsFtpStream, Status};

#[cfg(test)]
thread_local! {
    /// La autoridad de prueba. No existe fuera de las pruebas.
    pub(super) static TEST_ROOT: std::cell::RefCell<Option<rustls::pki_types::CertificateDer<'static>>> = const { std::cell::RefCell::new(None) };
}

fn other(key: &str) -> RemoteError {
    RemoteError::Other(t(&format!("tool.connections.error.{key}")))
}

fn code(error: &FtpError) -> Option<u32> {
    match error {
        FtpError::UnexpectedResponse(r) => Some(r.status.code()),
        _ => None,
    }
}

/// Un error ya redactado. No se copia el texto del servidor: es ajeno y podría repetir lo enviado.
fn ftp_error(error: FtpError) -> RemoteError {
    let certificate = match &error {
        FtpError::ConnectionError(e) => {
            matches!(e.get_ref().and_then(|i| i.downcast_ref::<rustls::Error>()), Some(rustls::Error::InvalidCertificate(_)))
        }
        _ => false,
    };
    if certificate {
        return other("certificate");
    }
    match &error {
        FtpError::UnexpectedResponse(r) => RemoteError::Other(t!("tool.connections.error.refused", code = r.status.code())),
        FtpError::ConnectionError(e) if matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock) => other("timeout"),
        FtpError::SecureError(_) => other("tls"),
        _ => other("lost"),
    }
}

// `ring` va sin intercambio de claves poscuántico; es el que ya traen las bibliotecas aprobadas.
#[allow(deprecated)]
fn tls_config() -> Result<Arc<ClientConfig>, RemoteError> {
    let mut roots = RootCertStore::empty();
    #[cfg(not(test))]
    roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
    #[cfg(test)]
    TEST_ROOT.with_borrow(|root| roots.add_parsable_certificates(root.clone()));
    let builder = ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()));
    let config = builder.with_safe_default_protocol_versions().map_err(|_| other("tls"))?.with_root_certificates(roots).with_no_client_auth();
    Ok(Arc::new(config))
}

fn timed(stream: TcpStream) -> std::io::Result<TcpStream> {
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    Ok(stream)
}

fn dial(host: &str, port: u16) -> Result<TcpStream, RemoteError> {
    let failed = |error: std::io::Error| RemoteError::Other(t!("tool.connections.error.connect", error = error));
    let mut last = std::io::Error::from(std::io::ErrorKind::NotFound);
    for address in (host, port).to_socket_addrs().map_err(failed)? {
        match TcpStream::connect_timeout(&address, CONNECT_TIMEOUT).and_then(timed) {
            Ok(stream) => return Ok(stream),
            Err(e) => last = e,
        }
    }
    Err(failed(last))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    File,
    Dir,
    /// Enlace o archivo especial: no se sigue ni se enseña.
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Item {
    name: String,
    kind: Kind,
    size: u64,
    mtime: Option<i64>,
    /// Los permisos de Unix, si el servidor los dice.
    mode: Option<u32>,
}

/// `20260102030405[.123]`, en UTC.
fn mlsd_time(text: &str) -> Option<i64> {
    let digits = text.split('.').next()?;
    if digits.len() != 14 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n = |range: std::ops::Range<usize>| digits[range].parse::<u32>().ok();
    Some(epoch(i64::from(n(0..4)?), n(4..6)?, n(6..8)?, n(8..10)?, n(10..12)?, n(12..14)?))
}

/// Una línea de `MLSD` (RFC 3659): `dato=valor;…; nombre`.
fn mlsd_line(line: &str) -> Result<Option<Item>, RemoteError> {
    let (facts, name) = line.split_once(' ').ok_or_else(|| other("listing"))?;
    let mut item = Item { name: name.to_string(), kind: Kind::Other, size: 0, mtime: None, mode: None };
    for fact in facts.split(';') {
        let Some((key, value)) = fact.split_once('=') else { continue };
        match key.to_ascii_lowercase().as_str() {
            "type" => {
                item.kind = match value.to_ascii_lowercase().as_str() {
                    "file" => Kind::File,
                    "dir" => Kind::Dir,
                    "cdir" | "pdir" => return Ok(None),
                    _ => Kind::Other,
                }
            }
            "size" => item.size = value.parse().unwrap_or(0),
            "modify" => item.mtime = mlsd_time(value),
            "unix.mode" => item.mode = u32::from_str_radix(value, 8).ok().map(|m| m & 0o7777),
            _ => {}
        }
    }
    Ok(Some(item))
}

/// Los permisos de `-rwxr-sr-x`; `None` si no lo es.
fn rwx(line: &str) -> Option<u32> {
    let letters = line.as_bytes().get(1..10)?;
    letters.iter().enumerate().try_fold(0, |mode, (i, letter)| {
        let bit = 0o400 >> i;
        let special = 0o4000 >> (i / 3);
        match (i % 3, letter) {
            (_, b'-') => Some(mode),
            (0, b'r') | (1, b'w') | (2, b'x') => Some(mode | bit),
            (2, b's' | b't') => Some(mode | bit | special),
            (2, b'S' | b'T') => Some(mode | special),
            _ => None,
        }
    })
}

/// Una línea de `LIST`, como las de Unix o las de Windows. Su fecha no vale: no dice la zona.
fn list_line(line: &str) -> Result<Option<Item>, RemoteError> {
    // La suma de bloques que encabeza el listado se lee como un nombre.
    if line.strip_prefix("total ").is_some_and(|n| n.trim().bytes().all(|b| b.is_ascii_digit())) {
        return Ok(None);
    }
    // Un archivo especial (`prw-r--r--`) no lo entiende la biblioteca: se lee como uno normal.
    let special = line.starts_with(['b', 'c', 'p', 's']) && line.get(1..10).is_some_and(|m| m.bytes().all(|b| b"rwxsStT-".contains(&b)));
    let line = if special { format!("-{}", &line[1..]) } else { line.to_string() };
    let file = suppaftp::list::File::from_str(&line).map_err(|_| other("listing"))?;
    // Lo que no entiende, la biblioteca lo da entero como nombre.
    if file.name() == line {
        return Err(other("listing"));
    }
    let kind = if file.is_symlink() {
        Kind::Other
    } else if file.is_directory() {
        Kind::Dir
    } else if file.is_file() && !special {
        Kind::File
    } else {
        Kind::Other
    };
    Ok(Some(Item { name: file.name().to_string(), kind, size: file.size() as u64, mtime: None, mode: rwx(&line) }))
}

/// Todas las líneas de un listado. Una que no se entiende lo invalida entero: saltarla haría creer
/// que ese archivo no está en el servidor.
fn items(text: &str, parse: Parse) -> Result<Vec<Item>, RemoteError> {
    let mut out = Vec::new();
    for (i, line) in text.lines().filter(|l| !l.trim().is_empty()).enumerate() {
        // Las que no son archivos (`total 8`, `cdir`, `pdir`) son como mucho dos.
        if i >= MAX_ENTRIES + 2 {
            return Err(RemoteError::TooMuch);
        }
        out.extend(parse(line)?);
    }
    if out.len() > MAX_ENTRIES { Err(RemoteError::TooMuch) } else { Ok(out) }
}

type Parse = fn(&str) -> Result<Option<Item>, RemoteError>;

/// Lee un listado entero, hasta donde se admite.
fn read_listing(data: &mut impl Read) -> Result<String, RemoteError> {
    let started = Instant::now();
    let mut out = Vec::new();
    let mut buffer = [0; 16 * 1024];
    loop {
        match data.read(&mut buffer) {
            Ok(0) => return Ok(String::from_utf8_lossy(&out).into_owned()),
            Ok(n) => out.extend_from_slice(&buffer[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(ftp_error(FtpError::ConnectionError(e))),
        }
        if out.len() > MAX_LISTING {
            return Err(RemoteError::TooMuch);
        }
        if started.elapsed() > LIST_TIMEOUT {
            return Err(other("timeout"));
        }
    }
}

/// Lo ya listado, para no volver a preguntar al comprobar cada ruta. Si crece demasiado, se olvida.
#[derive(Default)]
struct Listings {
    dirs: HashMap<String, Vec<Item>>,
    weight: usize,
}

impl Listings {
    fn clear(&mut self) {
        *self = Listings::default();
    }

    fn keep(&mut self, dir: &str, items: Vec<Item>) {
        let weight = dir.len() + items.iter().map(|i| i.name.len() + size_of::<Item>()).sum::<usize>();
        if self.weight + weight > MAX_LISTING {
            self.clear();
        }
        self.weight += weight;
        self.dirs.insert(dir.to_string(), items);
    }
}

pub(super) struct Ftps {
    ftp: RustlsFtpStream,
    base: String,
    /// La carpeta a la que se entra al conectar: adonde se vuelve tras listar con `LIST`.
    home: String,
    mlsd: bool,
    listings: Listings,
    /// Lo que hay que contar de lo último que se escribió.
    notes: Vec<String>,
}

impl Ftps {
    pub(super) fn connect(to: &Connection, secret: Option<&str>) -> Result<Ftps, RemoteError> {
        let config = tls_config()?;
        let control = dial(&to.host, to.port_or_default())?;
        let v6 = control.peer_addr().is_ok_and(|a| a.is_ipv6());
        let mut ftp = RustlsFtpStream::connect_with_stream(control).map_err(ftp_error)?.passive_stream_builder(|address| {
            TcpStream::connect_timeout(&address, CONNECT_TIMEOUT).and_then(timed).map_err(FtpError::ConnectionError)
        });
        // La conexión de datos va al mismo servidor, diga lo que diga su respuesta.
        ftp.set_passive_nat_workaround(true);
        ftp.set_mode(if v6 { Mode::ExtendedPassive } else { Mode::Passive });
        let mut ftp = ftp.into_secure(RustlsConnector::from(config), &to.host).map_err(ftp_error)?;
        let password = secret.ok_or(RemoteError::Auth)?;
        if password.chars().any(|c| c == '\r' || c == '\n' || c == '\0') {
            return Err(RemoteError::Auth);
        }
        ftp.login(to.user.as_str(), password).map_err(|e| match code(&e) {
            Some(430 | 530) => RemoteError::Auth,
            _ => ftp_error(e),
        })?;
        ftp.transfer_type(suppaftp::types::FileType::Binary).map_err(ftp_error)?;
        let home = ftp.pwd().map_err(ftp_error)?;
        Ok(Ftps { ftp, base: to.remote_dir.clone(), home, mlsd: true, listings: Listings::default(), notes: Vec::new() })
    }

    fn full(&self, rel: &str) -> String {
        match join(&self.base, rel) {
            // Que un nombre que empieza por `-` no se lea como una opción.
            full if full.starts_with('-') => format!("./{full}"),
            full => full,
        }
    }

    fn list_error(error: FtpError) -> RemoteError {
        if code(&error) == Some(550) { RemoteError::NotFound } else { ftp_error(error) }
    }

    /// Una orden que contesta con un listado. El primer error es el de la orden, que puede llegar al
    /// final; el segundo, el de lo que manda.
    fn listing(&mut self, command: &str, parse: Parse) -> Result<Result<Vec<Item>, RemoteError>, FtpError> {
        let (_, mut data) = self.ftp.custom_data_command(command, &[Status::AboutToSend, Status::AlreadyOpen])?;
        let text = read_listing(&mut data);
        let finished = data.finish();
        match text {
            // Lo cortamos nosotros: lo que conteste a eso el servidor no es el motivo.
            Err(e) if e == RemoteError::TooMuch || e == other("timeout") => Ok(Err(e)),
            // Si el servidor dice que no, eso explica también que cortara lo que mandaba.
            text => finished.map(|()| text.and_then(|text| items(&text, parse))),
        }
    }

    /// Lo que hay en `dir`, todo, enlaces incluidos; se vuelve a preguntar.
    fn fetch(&mut self, dir: &str) -> Result<Vec<Item>, RemoteError> {
        let full = self.full(dir);
        let mut items = None;
        if self.mlsd {
            let command = if full.is_empty() { "MLSD".to_string() } else { format!("MLSD {full}") };
            match self.listing(&command, mlsd_line) {
                Ok(found) => items = Some(found?),
                Err(e) if matches!(code(&e), Some(500 | 501 | 502 | 504)) => self.mlsd = false,
                Err(e) => return Err(Self::list_error(e)),
            }
        }
        let mut items = match items {
            Some(items) => items,
            None => self.fetch_list(&full)?,
        };
        items.retain(|i| ok_name(&i.name));
        self.listings.keep(dir, items.clone());
        Ok(items)
    }

    /// Para servidores sin `MLSD`: se entra en la carpeta (así no importan los espacios ni los
    /// comodines de su nombre), se lista y se vuelve.
    fn fetch_list(&mut self, full: &str) -> Result<Vec<Item>, RemoteError> {
        if !full.is_empty() {
            self.ftp.cwd(full).map_err(Self::list_error)?;
        }
        // Con `-a` salen también los que empiezan por punto; no todos lo entienden.
        let found = match self.listing("LIST -a", list_line) {
            Err(e) if code(&e).is_some() => self.listing("LIST", list_line),
            other => other,
        };
        if !full.is_empty() {
            self.ftp.cwd(&self.home).map_err(ftp_error)?;
        }
        found.map_err(Self::list_error)?
    }

    fn cached(&mut self, dir: &str) -> Result<&[Item], RemoteError> {
        if !self.listings.dirs.contains_key(dir) {
            self.fetch(dir)?;
        }
        Ok(self.listings.dirs.get(dir).map_or(&[], Vec::as_slice))
    }

    /// Cada carpeta de `dir` es una carpeta de verdad, no un enlace que saque de la del sitio.
    fn check_dirs(&mut self, dir: &str) -> Result<(), RemoteError> {
        if dir.is_empty() {
            return Ok(());
        }
        let mut at = String::new();
        for part in segments(dir)? {
            if !self.cached(&at)?.iter().any(|i| i.name == part && i.kind == Kind::Dir) {
                return Err(RemoteError::NotFound);
            }
            at = join(&at, part);
        }
        Ok(())
    }

    /// Lo que hay ahora en `path`, con sus carpetas comprobadas.
    fn find(&mut self, path: &str) -> Result<Option<Item>, RemoteError> {
        segments(path)?;
        let (dir, name) = split_parent(path);
        self.check_dirs(dir)?;
        Ok(self.fetch(dir)?.into_iter().find(|i| i.name == name))
    }

    fn file(&mut self, path: &str) -> Result<Option<Item>, RemoteError> {
        match self.find(path)? {
            Some(i) if i.kind != Kind::File => Err(RemoteError::Other(t!("tool.connections.error.not_a_file", path = path))),
            found => Ok(found),
        }
    }

    fn upload(&mut self, temp: &str, bytes: &[u8]) -> Result<(), RemoteError> {
        let full = self.full(temp);
        let mut data = self.ftp.put_with_stream(&full).map_err(ftp_error)?;
        // `flush` hace la negociación TLS aunque no haya nada que mandar.
        data.write_all(bytes).and_then(|()| data.flush()).map_err(|_| other("upload"))?;
        data.finish().map_err(|_| other("upload"))?;
        let size = match self.ftp.size(&full) {
            Ok(size) => Some(size as u64),
            Err(_) => self.find(temp)?.map(|i| i.size),
        };
        if size != Some(bytes.len() as u64) { Err(other("upload")) } else { Ok(()) }
    }

    /// Da a `temp` los permisos del archivo que va a sustituir. Que el servidor no lo permita no
    /// impide subirlo: devuelve `false` si han quedado otros.
    fn set_mode(&mut self, temp: &str, mode: u32) -> Result<bool, RemoteError> {
        let command = format!("SITE CHMOD {mode:03o} {}", self.full(temp));
        match self.ftp.custom_command(command, &[Status::CommandOk, Status::RequestedFileActionOk]) {
            Ok(_) => Ok(true),
            Err(e) if code(&e).is_some() => Ok(self.find(temp)?.is_some_and(|i| i.mode == Some(mode))),
            Err(e) => Err(ftp_error(e)),
        }
    }
}

impl Swap for Ftps {
    fn rename(&mut self, from: &str, to: &str) -> Result<(), RemoteError> {
        self.listings.clear();
        let (from, to) = (self.full(from), self.full(to));
        self.ftp.rename(&from, &to).map_err(ftp_error)
    }
    fn exists(&mut self, path: &str) -> Result<bool, RemoteError> {
        Ok(self.find(path)?.is_some())
    }
    fn delete(&mut self, path: &str) -> Result<(), RemoteError> {
        self.listings.clear();
        let full = self.full(path);
        self.ftp.rm(&full).map_err(ftp_error)
    }
}

impl Remote for Ftps {
    fn list(&mut self, dir: &str) -> Result<Vec<Entry>, RemoteError> {
        self.check_dirs(dir)?;
        let items = self.fetch(dir)?;
        let mut out = Vec::with_capacity(items.len());
        for item in items {
            let (is_dir, path) = match item.kind {
                Kind::Dir => (true, join(dir, &item.name)),
                Kind::File => (false, join(dir, &item.name)),
                Kind::Other => continue,
            };
            let mut mtime = item.mtime;
            if mtime.is_none() && !self.mlsd && !is_dir {
                let full = self.full(&path);
                mtime = self.ftp.mdtm(&full).ok().map(|d| {
                    epoch(i64::from(d.year()), d.month() as u32, d.day() as u32, d.hour() as u32, d.minute() as u32, d.second() as u32)
                });
            }
            out.push(Entry { path, dir: is_dir, size: if is_dir { 0 } else { item.size }, mtime });
        }
        Ok(out)
    }

    fn read(&mut self, path: &str) -> Result<Vec<u8>, RemoteError> {
        let listed = self.file(path)?.ok_or(RemoteError::NotFound)?.size;
        if listed > MAX_READ {
            return Err(other("too_big"));
        }
        let full = self.full(path);
        let size = self.ftp.size(&full).ok().map(|s| s as u64);
        let mut data = self.ftp.retr_as_stream(&full).map_err(ftp_error)?;
        let mut out = Vec::new();
        let read = (&mut data).take(MAX_READ + 1).read_to_end(&mut out);
        let finished = data.finish();
        if out.len() as u64 > MAX_READ {
            return Err(other("too_big"));
        }
        // Algunos servidores cierran sin despedir TLS: vale solo si ha llegado todo.
        let whole = match (&read, size) {
            (Ok(_), Some(size)) => out.len() as u64 >= size,
            (Ok(_), None) => true,
            (Err(e), Some(size)) => e.kind() == std::io::ErrorKind::UnexpectedEof && out.len() as u64 == size,
            (Err(_), None) => false,
        };
        finished.map_err(ftp_error)?;
        if whole { Ok(out) } else { Err(other("lost")) }
    }

    fn write(&mut self, path: &str, bytes: &[u8]) -> Result<(), RemoteError> {
        self.notes.clear();
        let mode = self.file(path)?.and_then(|i| i.mode);
        let (temp, backup) = side_names(path);
        self.listings.clear();
        let ready = self.upload(&temp, bytes).and_then(|()| mode.map_or(Ok(true), |mode| self.set_mode(&temp, mode)));
        let kept = match ready {
            Ok(kept) => kept,
            Err(e) => {
                let _ = self.delete(&temp);
                return Err(e);
            }
        };
        swap_in(self, &temp, path, &backup)?;
        self.notes.extend(mode.filter(|_| !kept).map(mode_note));
        Ok(())
    }

    fn notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notes)
    }

    fn mkdir(&mut self, path: &str) -> Result<(), RemoteError> {
        match self.find(path)? {
            Some(i) if i.kind == Kind::Dir => Ok(()),
            Some(_) => Err(RemoteError::Other(t!("tool.connections.error.not_a_dir", path = path))),
            None => {
                self.listings.clear();
                let full = self.full(path);
                self.ftp.mkdir(&full).map_err(ftp_error)
            }
        }
    }

    fn remove_file(&mut self, path: &str) -> Result<(), RemoteError> {
        self.file(path)?.ok_or(RemoteError::NotFound)?;
        self.delete(path)
    }
}

impl Drop for Ftps {
    fn drop(&mut self) {
        let _ = self.ftp.quit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_that_is_not_understood_invalidates_the_whole_listing() {
        let lines = |all: &[&str]| all.join("\r\n");
        let good = "-rw-r--r-- 1 ana ana 12 Jan 02 10:00 a b.html";
        let names = |r: Result<Vec<Item>, RemoteError>| r.map(|v| v.into_iter().map(|i| i.name).collect::<Vec<_>>());
        assert_eq!(names(items(&lines(&["total 8", good, ""]), list_line)), Ok(vec!["a b.html".to_string()]));
        let pipe = items(&lines(&["prw-r--r-- 1 ana ana 0 Jan 02 10:00 tubo"]), list_line).unwrap();
        assert_eq!((pipe[0].name.as_str(), pipe[0].kind), ("tubo", Kind::Other));
        assert_eq!(names(items(&lines(&[good, "algo raro.html"]), list_line)), Err(other("listing")));
        assert_eq!(names(items(&lines(&["type=cdir; .", "type=file;size=3; x.css"]), mlsd_line)), Ok(vec!["x.css".to_string()]));
        assert_eq!(names(items(&lines(&["type=file;size=3; x.css", "roto"]), mlsd_line)), Err(other("listing")));
    }

    #[test]
    fn the_permissions_are_read_from_both_kinds_of_listing() {
        for (letters, mode) in [("-rw-r--r--", 0o644), ("-rwxr-xr-x", 0o755), ("-rwsr-S--T", 0o7740), ("-rw-------+", 0o600)] {
            assert_eq!(rwx(letters), Some(mode), "{letters}");
        }
        assert_eq!((rwx("01-02-26  10:00AM"), rwx("-rw")), (None, None));
        let mode = |line| mlsd_line(line).unwrap().unwrap().mode;
        assert_eq!(mode("type=file;UNIX.mode=0640; a"), Some(0o640));
        assert_eq!((mode("type=file; a"), mode("type=file;UNIX.mode=rw; a")), (None, None));
    }

    #[test]
    fn what_was_listed_is_forgotten_before_it_grows_too_much() {
        let item = |len| Item { name: "a".repeat(len), kind: Kind::File, size: 0, mtime: None, mode: None };
        let mut kept = Listings::default();
        kept.keep("a", vec![item(MAX_LISTING / 2)]);
        kept.keep("b", vec![item(10)]);
        assert_eq!(kept.dirs.len(), 2);
        kept.keep("c", vec![item(MAX_LISTING / 2)]);
        assert_eq!(kept.dirs.keys().collect::<Vec<_>>(), ["c"]);
    }
}
