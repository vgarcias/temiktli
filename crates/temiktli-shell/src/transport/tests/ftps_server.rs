//! Un servidor FTPS explícito, lo justo para las pruebas, sobre una carpeta temporal.

use super::*;
use crate::transport::ftps::TEST_ROOT;
use std::collections::HashMap;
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
    /// Lo que contesta al listar `largo`, en vez de lo que hay.
    long: Option<String>,
    /// Manda `long` poco a poco, una línea cada vez.
    drip: bool,
    /// Los permisos de cada archivo; los que no están tienen 644.
    modes: Arc<Mutex<HashMap<PathBuf, u32>>>,
    /// No dice los permisos en `MLSD`.
    hide_modes: bool,
    refuse_chmod: bool,
    /// Empieza a contestar a `LIST -a` y al final dice que no.
    late_refusal: bool,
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
                let refused = setup.late_refusal && arg == "-a";
                let (stream, _) = data.accept().unwrap();
                let mut data = StreamOwned::new(ServerConnection::new(config.clone()).unwrap(), stream);
                // Como los de verdad cuando se les cierra el canal a medias.
                let mut cut = false;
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
                    let long = setup.long.as_ref().filter(|_| verb != "RETR" && target.ends_with("largo"));
                    if let Some(long) = long.filter(|_| setup.drip) {
                        cut = true;
                        for line in long.split_inclusive('\n') {
                            if data.write_all(line.as_bytes()).and_then(|()| data.flush()).is_err() {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(100));
                        }
                    }
                    let bytes = match verb {
                        _ if refused => Vec::new(),
                        _ if setup.drip && long.is_some() => Vec::new(),
                        _ if long.is_some() => long.unwrap().clone().into_bytes(),
                        "RETR" => std::fs::read(&target).unwrap(),
                        _ => listing(&setup, &target, verb == "MLSD", arg == "-a").into_bytes(),
                    };
                    let _ = data.write_all(&bytes);
                }
                data.conn.send_close_notify();
                let _ = data.flush();
                drop(data);
                reply(&mut control, if refused { "550 -a no está" } else if cut { "426 cortado" } else { "226 hecho" });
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
                if ok {
                    let mut modes = setup.modes.lock().unwrap();
                    let mode = modes.remove(&rename_from).unwrap_or(0o644);
                    modes.insert(to, mode);
                }
                reply(&mut control, if ok { "250 vale" } else { "550 ya está" });
            }
            "DELE" => {
                let ok = std::fs::remove_file(at(arg)).is_ok();
                reply(&mut control, if ok { "250 vale" } else { "550 no está" });
            }
            "SITE" => {
                let words: Vec<&str> = arg.splitn(3, ' ').collect();
                assert_eq!(words[0], "CHMOD");
                let file = at(words[2]);
                if setup.refuse_chmod || !file.is_file() {
                    reply(&mut control, "504 no");
                } else {
                    setup.modes.lock().unwrap().insert(file, u32::from_str_radix(words[1], 8).unwrap());
                    reply(&mut control, "200 vale");
                }
            }
            "MKD" => {
                let ok = std::fs::create_dir(at(arg)).is_ok();
                reply(&mut control, if ok { "257 hecha" } else { "550 no" });
            }
            _ => reply(&mut control, "502 no"),
        }
    }
}

fn listing(setup: &Setup, dir: &Path, mlsd: bool, all: bool) -> String {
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
        let mode = setup.modes.lock().unwrap().get(&e.path()).copied().unwrap_or(0o644);
        if mlsd {
            let kind = match () {
                _ if link => "OS.unix=slink:x",
                _ if special => "OS.unix=chr-1/2",
                _ if meta.is_dir() => "dir",
                _ => "file",
            };
            let mode = if setup.hide_modes { String::new() } else { format!("UNIX.mode=0{mode:o};") };
            out.push_str(&format!("Type={kind};Size={};{mode}Modify=20260102030405; {name}\r\n", meta.len()));
        } else {
            let kind = match () {
                _ if link => 'l',
                _ if special => 'p',
                _ if meta.is_dir() => 'd',
                _ => '-',
            };
            let shown = if link { format!("{name} -> x") } else { name };
            let rwx: String = (0..9).map(|i| if mode & (0o400 >> i) == 0 { '-' } else { ['r', 'w', 'x'][i % 3] }).collect();
            out.push_str(&format!("{kind}{rwx}    1 ana      ana  {:>10} Jan 02  2026 {shown}\r\n", meta.len()));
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

/// Si el servidor nunca acabara, esto llenaría la memoria: se corta y se dice.
#[test]
fn a_listing_that_is_too_long_is_cut_and_reported() {
    for mlsd in [true, false] {
        let line = |i: usize| if mlsd { format!("type=file;size=1; a{i}\r\n") } else { format!("-rw-r--r-- 1 ana ana 1 Jan 02 2026 a{i}\r\n") };
        let at_most: String = (0..MAX_ENTRIES).map(line).collect();
        let many: String = (0..=MAX_ENTRIES).map(line).collect();
        let endless_line = format!("type=file;size=1; {}", "a".repeat(3 * MAX_LISTING));
        for (long, expected) in [(at_most, Ok(MAX_ENTRIES)), (many, Err(RemoteError::TooMuch)), (endless_line, Err(RemoteError::TooMuch))] {
            let root = site("ftps-largo");
            std::fs::create_dir(root.join("web/largo")).unwrap();
            let server = start(Setup { root, mlsd, long: Some(long), ..Default::default() });
            let mut remote = connect(&ready(&server)).unwrap();
            assert_eq!(remote.list("sub").map(|l| l.len()), Ok(1));
            let found = remote.list("largo").map(|l| l.len());
            assert_eq!(found, expected, "mlsd={mlsd}");
        }
    }
}

#[test]
fn a_listing_that_drips_forever_is_given_up_once() {
    for mlsd in [true, false] {
        let root = site("ftps-gota");
        std::fs::create_dir(root.join("web/largo")).unwrap();
        let line = |i: usize| if mlsd { format!("type=file;size=1; a{i}\r\n") } else { format!("-rw-r--r-- 1 ana ana 1 Jan 02 2026 a{i}\r\n") };
        let server = start(Setup { root, mlsd, long: Some((0..60).map(line).collect()), drip: true, ..Default::default() });
        let mut remote = connect(&ready(&server)).unwrap();
        assert_eq!(remote.list("").map(|l| l.len()), Ok(4));
        server.log.lock().unwrap().clear();
        assert_eq!(remote.list("largo"), Err(RemoteError::Other(t("tool.connections.error.timeout"))), "mlsd={mlsd}");
        let log = server.log.lock().unwrap();
        assert_eq!(log.iter().filter(|l| l.starts_with("LIST")).count(), usize::from(!mlsd), "{log:?}");
    }
}

#[test]
fn the_permissions_are_kept_with_spaces_in_the_name() {
    let root = site("ftps-permisos-espacios");
    let setup = Setup { root: root.clone(), mlsd: true, ..Default::default() };
    let modes = setup.modes.clone();
    let path = root.join("web/sub/con espacios.txt");
    modes.lock().unwrap().insert(path.clone(), 0o600);
    let server = start(setup);
    let mut remote = connect(&ready(&server)).unwrap();
    remote.write("sub/con espacios.txt", b"nuevo").unwrap();
    assert_eq!((modes.lock().unwrap().get(&path), remote.notes().len()), (Some(&0o600), 0));
}

#[test]
fn the_replaced_file_keeps_its_permissions_over_ftps() {
    for (mlsd, rename_over) in [(true, true), (false, false)] {
        let root = site("ftps-permisos");
        let server_setup = Setup { root: root.clone(), mlsd, rename_over, ..Default::default() };
        let modes = server_setup.modes.clone();
        modes.lock().unwrap().insert(root.join("web/index.html"), 0o755);
        let server = start(server_setup);
        let mut remote = connect(&ready(&server)).unwrap();
        remote.write("index.html", b"nuevo").unwrap();
        remote.write("de-nuevas.html", b"x").unwrap();
        assert_eq!(modes.lock().unwrap().get(&root.join("web/index.html")), Some(&0o755), "mlsd={mlsd}");
        assert_eq!(remote.notes(), Vec::<String>::new());
        // Antes de ponerlo en su sitio, no después; y uno que no estaba se deja como lo cree el servidor.
        let log = server.log.lock().unwrap();
        let sent: Vec<&String> = log.iter().filter(|l| l.starts_with("SITE")).collect();
        assert!(sent.len() == 1 && sent[0].starts_with("SITE CHMOD 755 web/.index.html.temiktli-") && sent[0].ends_with(".tmp"), "{sent:?}");
    }
}

#[test]
fn a_server_that_refuses_the_permissions_still_gets_the_file_and_it_is_told() {
    for mlsd in [true, false] {
        let root = site("ftps-sin-permisos");
        let setup = Setup { root: root.clone(), mlsd, rename_over: true, refuse_chmod: true, ..Default::default() };
        setup.modes.lock().unwrap().insert(root.join("web/index.html"), 0o755);
        let server = start(setup);
        let mut remote = connect(&ready(&server)).unwrap();
        remote.write("index.html", b"nuevo").unwrap();
        assert_eq!(std::fs::read(root.join("web/index.html")).unwrap(), b"nuevo");
        assert_eq!(remote.notes(), [t!("tool.remote.note_mode", mode = "755")], "mlsd={mlsd}");
        assert_eq!(remote.notes(), Vec::<String>::new());
        // Si de todos modos quedan iguales, no hay nada que contar.
        remote.write(".htaccess", b"y").unwrap();
        assert_eq!(remote.notes(), Vec::<String>::new());
    }
}

#[test]
fn without_known_permissions_none_are_set() {
    let root = site("ftps-permisos-ocultos");
    let server = start(Setup { root, mlsd: true, hide_modes: true, ..Default::default() });
    let mut remote = connect(&ready(&server)).unwrap();
    remote.write("index.html", b"nuevo").unwrap();
    assert_eq!(remote.notes(), Vec::<String>::new());
    assert!(!server.log.lock().unwrap().iter().any(|l| l.starts_with("SITE")));
}

#[test]
fn a_server_that_refuses_the_option_only_at_the_end_is_asked_again_without_it() {
    let server = start(Setup { root: site("ftps-sin-a"), late_refusal: true, ..Default::default() });
    let mut remote = connect(&ready(&server)).unwrap();
    let mut names: Vec<String> = remote.list("").unwrap().into_iter().map(|e| e.path).collect();
    names.sort();
    assert_eq!(names, ["index.html", "sub"]);
}
