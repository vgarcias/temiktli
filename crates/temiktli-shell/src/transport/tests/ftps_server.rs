//! Un servidor FTPS explícito, lo justo para las pruebas, sobre una carpeta temporal.

use super::*;
use crate::transport::ftps::TEST_ROOT;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use suppaftp::rustls::pki_types::pem::PemObject;
use suppaftp::rustls::pki_types::{CertificateDer, PrivateKeyDer};
use suppaftp::rustls::{self, ServerConfig, ServerConnection, StreamOwned};

#[derive(Default, Clone)]
struct Setup {
    root: PathBuf,
    mlsd: bool,
    rename_over: bool,
    refuse_tls: bool,
    other_name: bool,
    /// Corta las dos conexiones al pasar de tantos bytes subidos.
    cut_after: Option<usize>,
}

struct Server {
    port: u16,
    /// Las órdenes recibidas; las de antes de cifrar, con `claro:` delante.
    log: Arc<Mutex<Vec<String>>>,
}

#[allow(deprecated)]
fn tls(other_name: bool) -> Arc<ServerConfig> {
    let (cert, key) = if other_name {
        (include_str!("../fixtures/otro_nombre.pem"), include_str!("../fixtures/otro_nombre.key"))
    } else {
        (include_str!("../fixtures/servidor_tls.pem"), include_str!("../fixtures/servidor_tls.key"))
    };
    let certs = vec![CertificateDer::from_pem_slice(cert.as_bytes()).unwrap()];
    let key = PrivateKeyDer::from_pem_slice(key.as_bytes()).unwrap();
    let builder = ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()));
    Arc::new(builder.with_safe_default_protocol_versions().unwrap().with_no_client_auth().with_single_cert(certs, key).unwrap())
}

fn trust() {
    TEST_ROOT.set(Some(CertificateDer::from_pem_slice(include_bytes!("../fixtures/ca.pem")).unwrap()));
}

fn start(setup: Setup) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let log = Arc::new(Mutex::new(Vec::new()));
    let kept = log.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (setup, log) = (setup.clone(), kept.clone());
            std::thread::spawn(move || serve(stream, setup, log));
        }
    });
    Server { port, log }
}

fn line(stream: &mut impl Read) -> Option<String> {
    let mut out = Vec::new();
    let mut byte = [0];
    loop {
        if stream.read(&mut byte).ok()? == 0 {
            return None;
        }
        match byte[0] {
            b'\n' => return Some(String::from_utf8_lossy(&out).trim_end_matches('\r').to_string()),
            b => out.push(b),
        }
    }
}

fn reply(stream: &mut impl Write, text: &str) {
    let _ = stream.write_all(format!("{text}\r\n").as_bytes()).and_then(|()| stream.flush());
}

fn serve(mut plain: TcpStream, setup: Setup, log: Arc<Mutex<Vec<String>>>) {
    reply(&mut plain, "220 listo");
    loop {
        let Some(command) = line(&mut plain) else { return };
        log.lock().unwrap().push(format!("claro:{command}"));
        if command == "AUTH TLS" && !setup.refuse_tls {
            reply(&mut plain, "234 sigue");
            break;
        }
        reply(&mut plain, "502 no");
    }
    let socket = plain.try_clone().unwrap();
    let config = tls(setup.other_name);
    let mut control = StreamOwned::new(ServerConnection::new(config.clone()).unwrap(), plain);
    let mut cwd = String::new();
    let mut listener: Option<TcpListener> = None;
    let mut rename_from = PathBuf::new();
    let mut logged = false;
    loop {
        let Some(command) = line(&mut control) else { return };
        log.lock().unwrap().push(command.clone());
        let (verb, arg) = command.split_once(' ').unwrap_or((&command, ""));
        // La ruta dentro de la carpeta del servidor, desde la carpeta actual.
        let at = |name: &str| {
            assert!(!name.split('/').any(|s| s == ".."), "salió una ruta con ..: {name}");
            let rel = if let Some(rest) = name.strip_prefix('/') { rest.to_string() } else { super::join(&cwd, name) };
            setup.root.join(rel.trim_start_matches("./"))
        };
        match verb {
            "PBSZ" | "PROT" | "TYPE" => reply(&mut control, "200 vale"),
            "USER" => reply(&mut control, "331 contraseña"),
            "PASS" => {
                logged = arg == PASSWORD;
                reply(&mut control, if logged { "230 dentro" } else { "530 no, y la tuya era esa" });
            }
            "QUIT" => return reply(&mut control, "221 adiós"),
            _ if !logged => reply(&mut control, "530 antes entra"),
            "PWD" => reply(&mut control, &format!("257 \"/{cwd}\"")),
            "CWD" => {
                if at(arg).is_dir() {
                    cwd = if let Some(rest) = arg.strip_prefix('/') { rest.to_string() } else { super::join(&cwd, arg) };
                    reply(&mut control, "250 vale");
                } else {
                    reply(&mut control, "550 no está");
                }
            }
            "PASV" => {
                let data = TcpListener::bind("127.0.0.1:0").unwrap();
                let p = data.local_addr().unwrap().port();
                listener = Some(data);
                // Una dirección falsa: el programa debe usar la del canal de órdenes.
                reply(&mut control, &format!("227 Entering Passive Mode (10,255,255,1,{},{})", p / 256, p % 256));
            }
            "MLSD" | "LIST" | "RETR" | "STOR" => {
                if verb == "MLSD" && !setup.mlsd {
                    reply(&mut control, "500 no");
                    continue;
                }
                let target = at(if verb == "LIST" { "" } else { arg });
                let missing = match verb {
                    "RETR" => !target.is_file(),
                    "STOR" => !target.parent().unwrap().is_dir(),
                    _ => !target.is_dir(),
                };
                let Some(data) = listener.take() else { return };
                if missing {
                    reply(&mut control, "550 no está");
                    continue;
                }
                reply(&mut control, "150 voy");
                let (stream, _) = data.accept().unwrap();
                let mut data = StreamOwned::new(ServerConnection::new(config.clone()).unwrap(), stream);
                if verb == "STOR" {
                    let mut file = std::fs::File::create(&target).unwrap();
                    let mut buffer = [0; 4096];
                    let mut total = 0;
                    loop {
                        let n = match data.read(&mut buffer) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => n,
                        };
                        total += n;
                        if setup.cut_after.is_some_and(|cut| total > cut) {
                            let _ = data.sock.shutdown(std::net::Shutdown::Both);
                            let _ = socket.shutdown(std::net::Shutdown::Both);
                            return;
                        }
                        file.write_all(&buffer[..n]).unwrap();
                    }
                } else {
                    let bytes = match verb {
                        "RETR" => std::fs::read(&target).unwrap(),
                        _ => listing(&target, verb == "MLSD", arg == "-a").into_bytes(),
                    };
                    let _ = data.write_all(&bytes);
                }
                data.conn.send_close_notify();
                let _ = data.flush();
                drop(data);
                reply(&mut control, "226 hecho");
            }
            "SIZE" => match std::fs::metadata(at(arg)) {
                Ok(m) if m.is_file() => reply(&mut control, &format!("213 {}", m.len())),
                _ => reply(&mut control, "550 no está"),
            },
            "MDTM" => reply(&mut control, "213 20260102030405"),
            "RNFR" => {
                rename_from = at(arg);
                reply(&mut control, if rename_from.exists() { "350 sigue" } else { "550 no está" });
            }
            "RNTO" => {
                let to = at(arg);
                let ok = (setup.rename_over || !to.exists()) && std::fs::rename(&rename_from, &to).is_ok();
                reply(&mut control, if ok { "250 vale" } else { "550 ya está" });
            }
            "DELE" => {
                let ok = std::fs::remove_file(at(arg)).is_ok();
                reply(&mut control, if ok { "250 vale" } else { "550 no está" });
            }
            "MKD" => {
                let ok = std::fs::create_dir(at(arg)).is_ok();
                reply(&mut control, if ok { "257 hecha" } else { "550 no" });
            }
            _ => reply(&mut control, "502 no"),
        }
    }
}

fn listing(dir: &Path, mlsd: bool, all: bool) -> String {
    let mut out = String::new();
    if mlsd {
        out.push_str("type=cdir; .\r\ntype=pdir; ..\r\ntype=file;size=1; ../fuera\r\n");
    } else {
        out.push_str("total 8\r\n");
    }
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let meta = e.metadata().unwrap();
        // Como hacen algunos: sin `-a`, los que empiezan por punto no salen.
        if !mlsd && !all && name.starts_with('.') {
            continue;
        }
        let link = name.starts_with("enlace");
        let special = name.starts_with("especial");
        if mlsd {
            let kind = match () {
                _ if link => "OS.unix=slink:x",
                _ if special => "OS.unix=chr-1/2",
                _ if meta.is_dir() => "dir",
                _ => "file",
            };
            out.push_str(&format!("Type={kind};Size={};Modify=20260102030405; {name}\r\n", meta.len()));
        } else {
            let kind = match () {
                _ if link => 'l',
                _ if special => 'p',
                _ if meta.is_dir() => 'd',
                _ => '-',
            };
            let shown = if link { format!("{name} -> x") } else { name };
            out.push_str(&format!("{kind}rw-r--r--    1 ana      ana  {:>10} Jan 02  2026 {shown}\r\n", meta.len()));
        }
    }
    out
}

fn ready(server: &Server) -> Connection {
    let c = Connection { remote_dir: "web".into(), ..connection(Protocol::Ftps, server.port) };
    secrets::keep(&c.account(), PASSWORD, false);
    trust();
    c
}

fn error_of(c: &Connection) -> RemoteError {
    match connect(c) {
        Ok(_) => panic!("conectó"),
        Err(e) => e,
    }
}

fn nothing_secret(server: &Server) {
    let log = server.log.lock().unwrap();
    assert!(!log.iter().any(|l| l.contains("USER") || l.contains("PASS")), "{log:?}");
}

#[test]
fn files_are_listed_read_written_and_removed_over_tls_with_and_without_mlsd() {
    for (mlsd, rename_over) in [(true, true), (false, false)] {
        let root = site("ftps");
        let server = start(Setup { root: root.clone(), mlsd, rename_over, ..Default::default() });
        let mut remote = connect(&ready(&server)).unwrap();
        exercise(remote.as_mut(), &root);
        let log = server.log.lock().unwrap();
        assert_eq!(log[0], "claro:AUTH TLS");
        assert_eq!(log.iter().filter(|l| l.starts_with("claro:")).count(), 1);
        assert!(log.iter().any(|l| l == "PROT P"));
    }
}

#[test]
fn a_certificate_from_an_unknown_authority_or_for_another_name_is_refused_before_logging_in() {
    for other_name in [false, true] {
        let server = start(Setup { root: site("certificado"), other_name, ..Default::default() });
        let c = ready(&server);
        if !other_name {
            // Confiar en otra cosa que no es la autoridad que firmó el del servidor.
            TEST_ROOT.set(Some(CertificateDer::from_pem_slice(include_bytes!("../fixtures/otro_nombre.pem")).unwrap()));
        }
        let error = error_of(&c);
        assert_eq!(error, RemoteError::Other(t("tool.connections.error.certificate")), "other_name={other_name}");
        nothing_secret(&server);
    }
}

#[test]
fn a_server_without_tls_gets_neither_user_nor_password() {
    let server = start(Setup { root: site("sin-tls"), refuse_tls: true, ..Default::default() });
    assert!(matches!(error_of(&ready(&server)), RemoteError::Other(_)));
    nothing_secret(&server);
}

#[test]
fn a_bad_missing_or_injected_password_is_an_auth_error() {
    let server = start(Setup { root: site("ftps-mala"), ..Default::default() });
    let c = ready(&server);
    for password in ["mala", "x\r\nDELE web/index.html"] {
        secrets::keep(&c.account(), password, false);
        assert_eq!(error_of(&c), RemoteError::Auth);
    }
    secrets::forget(&c.account());
    assert_eq!(error_of(&c), RemoteError::Auth);
    assert!(!server.log.lock().unwrap().iter().any(|l| l.starts_with("DELE")));
}

#[test]
fn a_connection_cut_while_uploading_keeps_the_previous_file_over_tls() {
    let root = site("ftps-corte");
    let server = start(Setup { root: root.clone(), mlsd: true, rename_over: true, cut_after: Some(100_000), ..Default::default() });
    let mut remote = connect(&ready(&server)).unwrap();
    let result = remote.write("index.html", &vec![7; 1_000_000]);
    assert!(matches!(result, Err(RemoteError::Other(_))), "{result:?}");
    assert_eq!(std::fs::read(root.join("web/index.html")).unwrap(), b"viejo");
}

#[test]
fn a_site_is_published_over_ftps_from_end_to_end() {
    for (mlsd, rename_over) in [(true, true), (false, false)] {
        let root = site("publicar-ftps");
        let server = start(Setup { root: root.clone(), mlsd, rename_over, ..Default::default() });
        publish(connect(&ready(&server)).unwrap().as_mut(), &root);
    }
}
