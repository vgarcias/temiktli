//! Compilar Sass y Less (Fase 37).
//!
//! **Sass** (`.scss`, `.sass`) lo compila `grass` en **otro proceso**: Temiktli se llama a sí mismo
//! con `WORKER_ARG`. `grass` no se puede interrumpir y una recursión sin fin desborda la pila, que
//! en un hilo tumbaría el editor entero; en un proceso aparte, al pasar el plazo se mata y el
//! sistema recupera su memoria. **Less** lo compila el `lessc` instalado, si lo hay.
//!
//! Ninguno lee fuera del sitio. Un CSS solo se pisa sin preguntar si su contenido es, byte a byte,
//! el que Temiktli escribió la última vez (su huella, en `sass.json`).

use crate::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::ffi::{OsStr, OsString};
use std::io::{Read as _, Write as _};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// El primer argumento con el que Temiktli, en vez de abrir el editor, compila una hoja Sass.
pub(crate) const WORKER_ARG: &str = "--sass-worker";

/// El nombre con el que la orden y sus respuestas pasan por `tools.rs`.
pub(crate) const TOOL: &str = "sass";

/// Lo que puede tardar una hoja antes de darla por colgada.
const DEADLINE: Duration = Duration::from_secs(15);

/// Lo que se sabe de por qué no se compiló algo. `code` elige el texto (`status.sass_…`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct Failure {
    pub code: String,
    /// El archivo del problema (vacío si no lo hay) y su línea (0 si no se sabe).
    pub file: PathBuf,
    pub line: usize,
    pub detail: String,
}

impl Failure {
    fn new(code: &str, file: &Path) -> Failure {
        Failure { code: code.into(), file: file.to_path_buf(), line: 0, detail: String::new() }
    }

    fn at(mut self, line: usize) -> Failure {
        self.line = line;
        self
    }

    fn because(mut self, detail: impl Into<String>) -> Failure {
        self.detail = detail.into();
        self
    }
}

/// Una hoja compilada (o no) y los archivos que se leyeron para ello.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub(crate) struct Compiled {
    pub css: Option<String>,
    pub error: Option<Failure>,
    pub reads: Vec<PathBuf>,
}

impl Compiled {
    fn failed(error: Failure) -> Compiled {
        Compiled { error: Some(error), ..Compiled::default() }
    }
}

// ---------- Rutas ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    Sass,
    Less,
}

fn family(path: &Path) -> Option<Family> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "scss" | "sass" => Some(Family::Sass),
        "less" => Some(Family::Less),
        _ => None,
    }
}

fn is_partial(path: &Path) -> bool {
    path.file_name().is_some_and(|n| n.to_string_lossy().starts_with('_'))
}

/// La ruta canónica sin el prefijo `\\?\` de Windows.
pub(crate) fn real(path: &Path) -> std::io::Result<PathBuf> {
    std::fs::canonicalize(path).map(|p| recent::plain(&p))
}

/// `path` sin `.` ni `..`, sin mirar el disco.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// La ruta real de `path` si queda dentro de `root` (que ya es real). `Ok(None)`: no existe.
/// `Err`: cae fuera, escrito así (`../`, ruta absoluta) o por un enlace simbólico. Lo escrito se
/// mira antes de tocar el disco: ni siquiera se pregunta por un recurso de red ajeno.
fn inside(root: &Path, path: &Path) -> Result<Option<PathBuf>, ()> {
    let path = normalize(&recent::plain(path));
    if !path.starts_with(root) {
        return Err(());
    }
    match real(&path) {
        Ok(found) if found.starts_with(root) => Ok(Some(found)),
        Ok(_) => Err(()),
        Err(_) => Ok(None),
    }
}

// ---------- Sass ----------

/// El disco que ve `grass`: solo el sitio. Los archivos se leen como los leería el editor (un
/// Windows-1252 también vale) y se apunta cuáles se leyeron y qué se le negó.
#[derive(Debug)]
struct SiteFs {
    root: PathBuf,
    reads: RefCell<Vec<PathBuf>>,
    refused: RefCell<Option<Failure>>,
}

impl SiteFs {
    fn find(&self, path: &Path) -> Option<PathBuf> {
        match inside(&self.root, path) {
            Ok(found) => found,
            Err(()) => {
                // Solo interesa lo que de verdad se intentó alcanzar; lo que no está no se cuenta.
                if normalize(path).is_file() {
                    self.refused.borrow_mut().get_or_insert_with(|| Failure::new("outside", &normalize(path)));
                }
                None
            }
        }
    }
}

impl grass::Fs for SiteFs {
    fn is_dir(&self, path: &Path) -> bool {
        matches!(inside(&self.root, path), Ok(Some(p)) if p.is_dir())
    }

    fn is_file(&self, path: &Path) -> bool {
        self.find(path).is_some_and(|p| p.is_file())
    }

    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        let denied = || std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        let found = self.find(path).ok_or_else(denied)?;
        self.reads.borrow_mut().push(found.clone());
        let bytes = std::fs::read(&found)?;
        match encoding::decode(&found.to_string_lossy(), &bytes) {
            Some((text, _)) => Ok(text.into_bytes()),
            None => {
                self.refused.borrow_mut().get_or_insert_with(|| Failure::new("encoding", &found));
                Err(denied())
            }
        }
    }

    fn canonicalize(&self, path: &Path) -> std::io::Result<PathBuf> {
        real(path)
    }
}

/// Compila en este proceso la hoja `entry` del sitio `root`. Puede no volver (`@while`) o desbordar
/// la pila: solo se llama desde el proceso aparte (`worker`) y desde las pruebas.
pub(crate) fn compile_sass(root: &Path, entry: &Path) -> Compiled {
    let fs = SiteFs { root: root.to_path_buf(), reads: RefCell::default(), refused: RefCell::default() };
    let result = grass::from_path(entry, &grass::Options::default().fs(&fs).quiet(true));
    let reads = fs.reads.into_inner();
    let refused = fs.refused.into_inner();
    match result {
        Ok(css) => match refused {
            Some(f) => Compiled { css: None, error: Some(f), reads },
            None => Compiled { css: Some(css), error: None, reads },
        },
        Err(e) => {
            let error = refused.unwrap_or_else(|| match e.kind() {
                grass::ErrorKind::ParseError { message, loc, .. } => Failure::new("compile", Path::new(loc.file.name()))
                    .at(loc.begin.line + 1)
                    .because(message),
                other => Failure::new("compile", entry).because(format!("{other:?}")),
            });
            Compiled { css: None, error: Some(error), reads }
        }
    }
}

/// El proceso aparte: `temiktli-shell --sass-worker <sitio> <hoja>`. Escribe un `Compiled` en JSON.
pub(crate) fn worker(args: impl Iterator<Item = OsString>) -> i32 {
    let args: Vec<PathBuf> = args.map(PathBuf::from).collect();
    let [root, entry] = args.as_slice() else { return 2 };
    let (root, entry) = (root.clone(), entry.clone());
    let (tx, rx) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new().stack_size(64 << 20).spawn(move || {
        let _ = tx.send(compile_sass(&root, &entry));
    });
    // Si quien lo lanzó ya no está para matarlo, se va solo.
    let (Ok(_), Ok(done)) = (spawned, rx.recv_timeout(DEADLINE + Duration::from_secs(5))) else { return 3 };
    let json = serde_json::to_vec(&done).expect("json");
    if std::io::stdout().write_all(&json).is_err() { 4 } else { 0 }
}

fn run_sass(exe: &Path, root: &Path, entry: &Path) -> Compiled {
    let mut cmd = Command::new(exe);
    cmd.arg(WORKER_ARG).arg(root).arg(entry);
    match run_program(cmd, None, DEADLINE) {
        Ok(out) if out.ok => serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|_| Compiled::failed(Failure::new("crashed", entry))),
        Ok(_) => Compiled::failed(Failure::new("crashed", entry)),
        Err(e) => Compiled::failed(run_failure(e, entry)),
    }
}

// ---------- Programas ----------

pub(crate) struct Output {
    ok: bool,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

#[derive(Debug)]
pub(crate) enum RunError {
    Timeout,
    Start(String),
}

fn run_failure(e: RunError, entry: &Path) -> Failure {
    match e {
        RunError::Timeout => Failure::new("timeout", entry),
        RunError::Start(why) => Failure::new("io", entry).because(why),
    }
}

/// Ejecuta `cmd` sin consola, le da `input` y espera como mucho `deadline`; si se pasa, lo mata.
fn run_program(mut cmd: Command, input: Option<Vec<u8>>, deadline: Duration) -> Result<Output, RunError> {
    cmd.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| RunError::Start(e.to_string()))?;
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        std::thread::spawn(move || {
            let _ = stdin.write_all(&input);
        });
    }
    // Se lee mientras corre (un tubo lleno lo pararía) y sin esperar a los hilos: si quedara un
    // nieto con el tubo abierto, no se acabaría nunca.
    let drain = |pipe: Option<Box<dyn std::io::Read + Send>>| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut all = Vec::new();
            if let Some(pipe) = pipe {
                let _ = pipe.take(32 << 20).read_to_end(&mut all);
            }
            let _ = tx.send(all);
        });
        rx
    };
    let out = drain(child.stdout.take().map(|p| Box::new(p) as Box<dyn std::io::Read + Send>));
    let err = drain(child.stderr.take().map(|p| Box::new(p) as Box<dyn std::io::Read + Send>));
    let end = std::time::Instant::now() + deadline;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let left = |rx: std::sync::mpsc::Receiver<Vec<u8>>| rx.recv_timeout(Duration::from_secs(2)).unwrap_or_default();
                return Ok(Output { ok: status.success(), stdout: left(out), stderr: left(err) });
            }
            Ok(None) if std::time::Instant::now() < end => std::thread::sleep(Duration::from_millis(15)),
            other => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(other.map_or_else(|e| RunError::Start(e.to_string()), |_| RunError::Timeout));
            }
        }
    }
}

// ---------- Less ----------

/// Cómo se llama a `lessc`: el programa y lo que va delante de sus argumentos.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Lessc {
    program: PathBuf,
    args: Vec<OsString>,
}

/// Busca `lessc` en las carpetas de `path_var` (las relativas no: dependerían de dónde se esté). En
/// Windows, el `lessc.cmd` que instala npm no se ejecuta si se puede evitar: se llama a `node` con
/// el programa al que ese archivo llama.
pub(crate) fn find_lessc(path_var: &OsStr) -> Option<Lessc> {
    let dirs: Vec<PathBuf> = std::env::split_paths(path_var).filter(|d| d.is_absolute()).collect();
    let names: &[&str] = if cfg!(windows) { &["lessc.exe", "lessc.cmd", "lessc.bat"] } else { &["lessc"] };
    let found = dirs.iter().flat_map(|d| names.iter().map(move |n| d.join(n))).find(|p| p.is_file())?;
    if cfg!(windows) && found.extension().is_some_and(|e| !e.eq_ignore_ascii_case("exe")) {
        let dir = found.parent()?;
        let script = dir.join("node_modules").join("less").join("bin").join("lessc");
        let node = std::iter::once(dir).chain(dirs.iter().map(PathBuf::as_path)).map(|d| d.join("node.exe")).find(|p| p.is_file());
        if let Some(node) = node.filter(|_| script.is_file()) {
            return Some(Lessc { program: node, args: vec![script.into_os_string()] });
        }
    }
    Some(Lessc { program: found, args: Vec::new() })
}

/// Lo que en un `.less` hace que `lessc` lea (o ejecute) otro archivo.
#[derive(Debug, PartialEq, Eq)]
enum Reach {
    /// `@import`, con sus opciones y la ruta si está escrita tal cual.
    Import { options: String, target: Option<String>, line: usize },
    /// `data-uri`, `image-size`…: el archivo, si está escrito tal cual.
    File { target: Option<String>, line: usize },
    /// `@plugin`: ejecuta código.
    Plugin { line: usize },
}

/// Recorre `text` saltando comentarios y cadenas. Ante la duda, mira de más.
fn less_reaches(text: &str) -> Vec<Reach> {
    let c: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    let (mut i, mut line) = (0, 1);
    let starts = |i: usize, word: &str| {
        word.chars().enumerate().all(|(k, w)| c.get(i + k).is_some_and(|x| x.eq_ignore_ascii_case(&w)))
    };
    let word_before = |i: usize| i > 0 && (c[i - 1].is_alphanumeric() || c[i - 1] == '-' || c[i - 1] == '_');
    while i < c.len() {
        match c[i] {
            '\n' => {
                line += 1;
                i += 1;
            }
            '\\' => i += 2,
            '"' | '\'' => i = after_string(&c, i),
            '/' if c.get(i + 1) == Some(&'*') => {
                let end = (i + 2..c.len()).find(|&k| c[k] == '*' && c.get(k + 1) == Some(&'/')).map_or(c.len(), |k| k + 2);
                line += c[i..end].iter().filter(|&&x| x == '\n').count();
                i = end;
            }
            // Solo al principio o tras un separador: en `http://…` no es un comentario.
            '/' if c.get(i + 1) == Some(&'/') && (i == 0 || c[i - 1].is_whitespace() || ";{}".contains(c[i - 1])) => {
                i = (i..c.len()).find(|&k| c[k] == '\n').unwrap_or(c.len());
            }
            // Pegado a otra cosa puede serlo o no: que tampoco abra un `/*`.
            '/' if c.get(i + 1) == Some(&'/') => i += 2,
            '@' if starts(i + 1, "plugin") => {
                found.push(Reach::Plugin { line });
                i += 7;
            }
            '@' if starts(i + 1, "import") => {
                let mut k = skip_blank(&c, i + 7);
                let mut options = String::new();
                if c.get(k) == Some(&'(') {
                    let end = (k..c.len()).find(|&e| c[e] == ')').unwrap_or(c.len());
                    options = c[k + 1..end].iter().collect::<String>().to_ascii_lowercase();
                    k = skip_blank(&c, end + 1);
                }
                if starts(k, "url(") {
                    k = skip_blank(&c, k + 4);
                    let end = (k..c.len()).find(|&e| c[e] == ')').unwrap_or(c.len());
                    let inner: String = c[k.min(end)..end].iter().collect();
                    let inner = inner.trim().trim_matches(['"', '\'']);
                    found.push(Reach::Import { options, target: literal(inner), line });
                    i = end.max(i + 1);
                } else if matches!(c.get(k), Some('"' | '\'')) {
                    let end = after_string(&c, k);
                    let closed = end > k + 1 && c[end - 1] == c[k];
                    let inner: String = c[k + 1..if closed { end - 1 } else { end }].iter().collect();
                    found.push(Reach::Import { options, target: literal(&inner).filter(|_| closed), line });
                    i = end;
                } else {
                    found.push(Reach::Import { options, target: None, line });
                    i = k.max(i + 7);
                }
            }
            _ if !word_before(i) && starts(i, "url(") => {
                // Entero: lo de dentro (`//host`, un `;`) no es ni comentario ni código.
                let k = skip_blank(&c, i + 4);
                i = if matches!(c.get(k), Some('"' | '\'')) { k } else { (k..c.len()).find(|&e| c[e] == ')' || c[e] == '\n').unwrap_or(c.len()) };
            }
            _ => {
                let call = ["data-uri(", "image-size(", "image-width(", "image-height("];
                match call.iter().find(|name| !word_before(i) && starts(i, name)) {
                    Some(name) => {
                        let from = i + name.len();
                        let end = (from..c.len()).find(|&e| c[e] == ')').unwrap_or(c.len());
                        let args: String = c[from..end].iter().collect();
                        let last = args.rsplit(',').next().unwrap_or("").trim();
                        let quoted = last.len() >= 2
                            && (last.starts_with('"') && last.ends_with('"') || last.starts_with('\'') && last.ends_with('\''));
                        let target = if quoted { literal(&last[1..last.len() - 1]) } else { None };
                        found.push(Reach::File { target, line });
                        i = from;
                    }
                    None => i += 1,
                }
            }
        }
    }
    found
}

/// La posición tras la cadena que empieza en `i`; una sin cerrar acaba con su línea.
fn after_string(c: &[char], i: usize) -> usize {
    let mut k = i + 1;
    while k < c.len() && c[k] != '\n' {
        if c[k] == '\\' {
            k += 2;
            continue;
        }
        if c[k] == c[i] {
            return k + 1;
        }
        k += 1;
    }
    k.min(c.len())
}

fn skip_blank(c: &[char], mut i: usize) -> usize {
    while c.get(i).is_some_and(|x| x.is_whitespace()) {
        i += 1;
    }
    i
}

/// Una ruta escrita tal cual: sin variables interpoladas ni escapes.
fn literal(s: &str) -> Option<String> {
    (!s.is_empty() && !s.contains("@{") && !s.contains("${") && !s.contains('\\')).then(|| s.to_string())
}

/// Sigue lo que `lessc` leería al compilar `entry`; devuelve esos archivos (también los leídos
/// antes de un problema, en `Compiled::reads`). Lo que no se puede comprobar, se rechaza.
pub(crate) fn scan_less(root: &Path, entry: &Path) -> Compiled {
    let mut reads = vec![entry.to_path_buf()];
    let mut next = 0;
    let mut error = None;
    while next < reads.len() && error.is_none() {
        let file = reads[next].clone();
        next += 1;
        let text = match std::fs::read(&file) {
            Ok(bytes) => match encoding::decode(&file.to_string_lossy(), &bytes) {
                // La hoja se le da ya en UTF-8; lo importado lo lee `lessc` tal cual.
                Some((text, _)) if next == 1 || std::str::from_utf8(&bytes).is_ok() => text,
                _ => {
                    error = Some(Failure::new("encoding", &file));
                    break;
                }
            },
            Err(e) => {
                error = Some(Failure::new("io", &file).because(e.to_string()));
                break;
            }
        };
        for reach in less_reaches(&text) {
            let fail = |code: &str, line: usize| Failure::new(code, &file).at(line);
            let (target, line, follow) = match reach {
                Reach::Plugin { line } => {
                    error = Some(fail("plugin", line));
                    break;
                }
                Reach::File { target, line } => (target.map(|t| t.split(['#', '?']).next().unwrap_or("").to_string()), line, false),
                Reach::Import { options, target, line } => {
                    let has = |o: &str| options.split(',').any(|x| x.trim() == o);
                    let css = has("css")
                        || !has("less") && !has("inline") && target.as_deref().is_some_and(|t| t.to_ascii_lowercase().ends_with(".css"));
                    if css {
                        continue;
                    }
                    let target = target.map(|t| {
                        let bare = Path::new(&t).extension().is_none();
                        if bare { format!("{t}.less") } else { t }
                    });
                    (target, line, !has("inline"))
                }
            };
            let Some(target) = target else {
                error = Some(fail("dynamic", line));
                break;
            };
            let path = file.parent().unwrap_or(root).join(&target);
            if target.contains("://") {
                error = Some(fail("outside", line).because(target));
                break;
            }
            match inside(root, &path) {
                Ok(Some(found)) if found.is_file() => {
                    if follow && !reads.contains(&found) {
                        reads.push(found);
                    }
                }
                Ok(_) => {
                    // No se deja que `lessc` lo busque por su cuenta (también mira en `node_modules`).
                    error = Some(fail("missing", line).because(target));
                    break;
                }
                Err(()) => {
                    error = Some(fail("outside", line).because(target));
                    break;
                }
            }
        }
    }
    Compiled { css: None, error, reads }
}

/// Compila `entry` con `lessc`. La hoja va por la entrada estándar y se trabaja en su carpeta: así
/// ningún nombre de archivo pasa por los argumentos (ni, con un `.cmd`, por el intérprete).
pub(crate) fn run_lessc(lessc: Option<&Lessc>, root: &Path, entry: &Path, deadline: Duration) -> Compiled {
    let mut out = scan_less(root, entry);
    if out.error.is_some() {
        return out;
    }
    let Some(lessc) = lessc else {
        out.error = Some(Failure::new("no_lessc", entry));
        return out;
    };
    let text = std::fs::read(entry).ok().and_then(|b| encoding::decode(&entry.to_string_lossy(), &b));
    let Some((text, _)) = text else {
        out.error = Some(Failure::new("encoding", entry));
        return out;
    };
    let mut cmd = Command::new(&lessc.program);
    cmd.args(&lessc.args).args(["--no-color", "--no-js", "-"]).current_dir(entry.parent().unwrap_or(root));
    // Un `.cmd` de reserva no debe buscar `node` en la carpeta del sitio.
    cmd.env("NoDefaultCurrentDirectoryInExePath", "1");
    match run_program(cmd, Some(text.into_bytes()), deadline) {
        Ok(done) if done.ok => match String::from_utf8(done.stdout) {
            Ok(css) => out.css = Some(css),
            Err(_) => out.error = Some(Failure::new("encoding", entry)),
        },
        Ok(done) => out.error = Some(less_error(&String::from_utf8_lossy(&done.stderr), entry)),
        Err(e) => out.error = Some(run_failure(e, entry)),
    }
    out
}

/// De «ParseError: Unrecognised input in - on line 2, column 1:», el archivo, la línea y el motivo.
/// El aviso de que `--no-js` ya no hace falta no cuenta.
fn less_error(stderr: &str, entry: &Path) -> Failure {
    let first = stderr.lines().map(str::trim).find(|l| !l.is_empty() && !l.contains("--no-js")).unwrap_or("");
    let parsed = first.rsplit_once(" on line ").and_then(|(head, tail)| {
        let (what, file) = head.rsplit_once(" in ")?;
        let line: usize = tail.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?;
        let file = if file == "-" { entry.to_path_buf() } else { PathBuf::from(file) };
        Some(Failure::new("compile", &file).at(line).because(what))
    });
    parsed.unwrap_or_else(|| Failure::new("compile", entry).because(first))
}

// ---------- Qué se compila ----------

/// El resultado para un CSS: de qué hoja sale y lo que dio.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub(crate) struct Target {
    pub source: PathBuf,
    pub css: PathBuf,
    pub compiled: Compiled,
}

/// Las hojas que darían el mismo `.css` que `source` (ella incluida).
fn rivals(source: &Path) -> Vec<PathBuf> {
    ["scss", "sass", "less"].iter().map(|ext| source.with_extension(ext)).filter(|p| p.is_file()).collect()
}

/// Las hojas de `sources` que por lo que tienen escrito pueden llegar a `saved`: nombran su archivo,
/// o el de otra que llega. Es un filtro, para no compilar (ni esperar) las que no tienen que ver;
/// quien decide es lo que se lee al compilarlas. Las que cargan con `load-css`, cuyo nombre puede
/// armarse, entran siempre que haya una ruta variable.
fn users(sources: &[PathBuf], saved: &Path) -> Vec<PathBuf> {
    let texts: Vec<String> = sources
        .iter()
        .map(|p| std::fs::read(p).map(|b| String::from_utf8_lossy(&b).to_lowercase()).unwrap_or_default())
        .collect();
    let mut wanted = vec![saved.to_path_buf()];
    let mut found = Vec::new();
    let mut next = 0;
    while next < wanted.len() {
        let name = import_name(&wanted[next]);
        next += 1;
        for (path, text) in sources.iter().zip(&texts) {
            if !wanted.contains(path) && (names(text, &name) || text.contains("load-css($")) {
                wanted.push(path.clone());
                found.push(path.clone());
            }
        }
    }
    found
}

/// Cómo se nombra `path` al importarlo: sin `_` ni extensión; un índice, por su carpeta.
fn import_name(path: &Path) -> String {
    let stem = |p: &Path| p.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    let name = stem(path);
    let name = name.strip_prefix('_').unwrap_or(&name);
    let name = name.strip_suffix(".import").unwrap_or(name);
    match (name, path.parent()) {
        ("index", Some(dir)) => dir.file_name().map(|d| d.to_string_lossy().to_lowercase()).unwrap_or_default(),
        _ => name.to_string(),
    }
}

/// ¿Aparece `name` en `text` como último tramo de una ruta escrita?
fn names(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let before = before.map(|c| if c == '_' { text[..at - 1].chars().next_back().unwrap_or(' ') } else { c });
        let after = text[at + name.len()..].chars().next();
        before.is_none_or(|c| "\"'/ \t,(".contains(c)) && after.is_none_or(|c| "\"'./ \t\r\n,;)".contains(c))
    })
}

/// Los CSS que hay que rehacer al guardar `saved` en el sitio `root` (las dos rutas, reales): el
/// suyo o, si es un parcial, los de las hojas que lo leen (directamente o a través de otros).
pub(crate) fn targets(root: &Path, saved: &Path, compile: &dyn Fn(&Path) -> Compiled) -> Vec<Target> {
    let Some(kind) = family(saved) else { return Vec::new() };
    let one = |source: PathBuf| {
        let css = source.with_extension("css");
        let all = rivals(&source);
        let compiled = if all.len() > 1 {
            let names: Vec<String> = all.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).collect();
            // Se compila igual, para saber si lee el parcial guardado.
            let mut c = compile(&source);
            c.css = None;
            c.error = Some(Failure::new("conflict", &source).because(names.join(", ")));
            c
        } else {
            compile(&source)
        };
        Target { source, css, compiled }
    };
    if !is_partial(saved) {
        return vec![one(saved.to_path_buf())];
    }
    let mut all = Vec::new();
    fileops::walk_all(root, "", &mut all);
    let sources: Vec<PathBuf> = all
        .into_iter()
        .filter(|(_, is_dir)| !is_dir)
        .map(|(rel, _)| root.join(rel))
        .filter(|p| family(p) == Some(kind))
        .filter_map(|p| real(&p).ok())
        .collect();
    users(&sources, saved)
        .into_iter()
        .filter(|p| !is_partial(p))
        .map(one)
        .filter(|t| t.compiled.reads.iter().any(|r| r == saved))
        .collect()
}

// ---------- Escribir el CSS ----------

/// La huella de lo escrito (FNV-1a y tamaño): la misma en cualquier versión de Temiktli.
pub(crate) fn fingerprint(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    format!("{}-{hash:016x}", bytes.len())
}

/// Lo que Temiktli escribió en cada CSS (`sass.json`, en su carpeta de datos).
pub(crate) struct Ledger(Option<PathBuf>);

impl Ledger {
    pub(crate) fn new(path: Option<PathBuf>) -> Ledger {
        Ledger(path)
    }

    fn read(&self) -> BTreeMap<String, String> {
        let text = self.0.as_deref().and_then(|p| std::fs::read_to_string(p).ok());
        text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    fn get(&self, css: &Path) -> Option<String> {
        self.read().remove(&*site::file_key(css).to_string_lossy())
    }

    fn set(&self, css: &Path, bytes: &[u8]) {
        let Some(path) = &self.0 else { return };
        let mut all = self.read();
        all.insert(site::file_key(css).to_string_lossy().into_owned(), fingerprint(bytes));
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // Si no se puede apuntar, la próxima vez se preguntará.
        let _ = write_whole(path, serde_json::to_string_pretty(&all).expect("json").as_bytes());
    }
}

/// Escribe `bytes` en `path` entero o nada: a un temporal y, completo, se renombra.
pub(crate) fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".temiktli-tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, path)).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Guarda lo que hay ahora en `css` antes de pisarlo: como el original y, si ese archivo ya tenía
/// copia (de antes), en otra con la huella en el nombre.
pub(crate) fn preserve(store: Option<&Path>, css: &Path, current: &[u8]) -> Result<(), String> {
    if backups::keep_original(store, css)?.is_some() {
        return Ok(());
    }
    let suffix = format!(".{}.bak", fingerprint(current));
    let with_suffix = |p: &Path| {
        let mut name = p.as_os_str().to_os_string();
        name.push(&suffix);
        PathBuf::from(name)
    };
    let stored = store.and_then(|s| backups::mirror(s, &std::fs::canonicalize(css).ok()?)).map(|p| with_suffix(&p));
    if let Some(dest) = stored {
        let made = dest.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok());
        if made && write_whole(&dest, current).is_ok() {
            return Ok(());
        }
    }
    write_whole(&with_suffix(css), current).map_err(|e| e.to_string())
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Written {
    Done,
    /// Ya tenía justo eso.
    Same,
    /// No es lo que Temiktli escribió: hay que preguntar antes.
    Foreign,
}

/// Escribe `bytes` en `css`, dentro de `root`. Sin `overwrite`, un CSS que no sea el que Temiktli
/// escribió no se toca; con él, se conserva antes.
pub(crate) fn write_css(
    root: &Path,
    css: &Path,
    bytes: &[u8],
    ledger: &Ledger,
    store: Option<&Path>,
    overwrite: bool,
) -> Result<Written, Failure> {
    let io = |e: String| Failure::new("io", css).because(e);
    // Un `.css` que es un enlace a fuera del sitio no se sigue.
    let dest = match inside(root, css) {
        Err(()) => return Err(Failure::new("outside", css)),
        Ok(Some(found)) => found,
        Ok(None) if css.symlink_metadata().is_ok() => return Err(Failure::new("outside", css)),
        Ok(None) => css.to_path_buf(),
    };
    let current = match std::fs::read(&dest) {
        Ok(current) => Some(current),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(io(e.to_string())),
    };
    if let Some(current) = &current {
        if current == bytes {
            ledger.set(&dest, bytes);
            return Ok(Written::Same);
        }
        if ledger.get(&dest) != Some(fingerprint(current)) {
            if !overwrite {
                return Ok(Written::Foreign);
            }
            preserve(store, &dest, current).map_err(|e| Failure::new("backup", css).because(e))?;
        }
    }
    write_whole(&dest, bytes).map_err(|e| io(e.to_string()))?;
    ledger.set(&dest, bytes);
    Ok(Written::Done)
}

// ---------- La ventana principal ----------

/// Lo que la aplicación recuerda de las compilaciones en marcha.
#[derive(Default)]
pub(crate) struct State {
    run: u64,
    /// Por CSS, la compilación más nueva pedida o aplicada: una anterior que llegue tarde no escribe.
    latest: HashMap<PathBuf, u64>,
    /// Cuántas quedan por terminar.
    active: usize,
    /// Se quiso salir con alguna en marcha: se sale al acabar.
    leaving: bool,
}

impl State {
    /// Empieza una compilación de `saved`.
    fn start(&mut self, saved: &Path) -> u64 {
        self.run += 1;
        if !is_partial(saved) {
            self.latest.insert(site::file_key(&saved.with_extension("css")), self.run);
        }
        self.run
    }

    /// Al salir: ¿hay que esperar a lo que se está compilando? Pedirlo otra vez no espera más.
    pub(crate) fn hold_exit(&mut self) -> bool {
        let hold = self.active > 0 && !self.leaving;
        self.leaving = hold;
        hold
    }

    pub(crate) fn busy(&self) -> bool {
        self.active > 0
    }

    /// ¿Se estaba esperando para salir y ya acabó todo?
    pub(crate) fn take_exit(&mut self) -> bool {
        self.active == 0 && std::mem::take(&mut self.leaving)
    }

    /// ¿Sigue valiendo el resultado de la compilación `run` para `css`?
    fn accept(&mut self, css: &Path, run: u64) -> bool {
        let latest = self.latest.entry(site::file_key(css)).or_insert(run);
        let ok = run >= *latest;
        *latest = run.max(*latest);
        ok
    }
}

/// Lo que devuelve el hilo.
#[derive(Serialize, Deserialize)]
struct Report {
    root: PathBuf,
    saved: PathBuf,
    targets: Vec<Target>,
}

fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

fn shown(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).display().to_string().replace('\\', "/")
}

fn describe(root: &Path, f: &Failure) -> String {
    let mut file = shown(root, &f.file);
    if f.line > 0 {
        file = format!("{file}:{}", f.line);
    }
    t!(&format!("status.sass_{}", f.code), file = file, detail = f.detail)
}

impl App {
    pub(crate) fn sass_saved(&mut self, path: &Path) {
        if self.prefs.compile_on_save {
            self.sass_start(path);
        }
    }

    /// Archivo → Compilar: la pestaña activa, guardada antes si tiene cambios.
    pub(crate) fn sass_msg(&mut self, msg: Value) {
        if msg["op"] != "compile" {
            return;
        }
        let active = self.active_file.clone().and_then(|key| self.find_buf(&key));
        let Some((key, path, dirty)) = active
            .map(|i| &self.text_files[i])
            .filter(|b| family(&b.abs).is_some())
            .map(|b| (b.key.clone(), b.abs.clone(), b.dirty()))
        else {
            self.status = t("status.sass_no_source");
            return;
        };
        if dirty && !self.save_file(&key) {
            return;
        }
        // Guardar ya la compila si está puesto «Compilar al guardar».
        if !(dirty && self.prefs.compile_on_save) {
            self.sass_start(&path);
        }
    }

    /// El sitio de `saved`: el de la página activa o el de otra abierta; si no, su carpeta.
    fn sass_root(&self, saved: &Path) -> Option<PathBuf> {
        let others = self.all_pages().filter_map(|p| site_layout(p.path.as_deref(), p.root.as_deref()).0);
        self.site_root()
            .into_iter()
            .chain(others)
            .filter_map(|r| real(&r).ok())
            .find(|r| saved.starts_with(r))
            .or_else(|| saved.parent().map(Path::to_path_buf))
    }

    /// Compila en un hilo lo que dependa de `path`.
    fn sass_start(&mut self, path: &Path) {
        if family(path).is_none() {
            return;
        }
        let Ok(saved) = real(path) else { return };
        let Some(root) = self.sass_root(&saved) else { return };
        let run = self.sass.start(&saved);
        let exe = std::env::current_exe();
        let work = move || {
            let lessc = find_lessc(&std::env::var_os("PATH").unwrap_or_default());
            let compile = |entry: &Path| match (family(entry), &exe) {
                (Some(Family::Less), _) => run_lessc(lessc.as_ref(), &root, entry, DEADLINE),
                (_, Ok(exe)) => run_sass(exe, &root, entry),
                (_, Err(e)) => Compiled::failed(Failure::new("io", entry).because(e.to_string())),
            };
            let targets = targets(&root, &saved, &compile);
            serde_json::to_value(Report { root: root.clone(), saved: saved.clone(), targets }).expect("json")
        };
        match self.tool_work(TOOL, run, work) {
            Ok(()) => self.sass.active += 1,
            Err(e) => self.status = format!("⚠ {e}"),
        }
    }

    /// Escribe lo compilado: pregunta antes de pisar un CSS ajeno y no toca uno abierto con cambios.
    pub(crate) fn sass_done(&mut self, run: u64, msg: Value) {
        self.sass.active = self.sass.active.saturating_sub(1);
        let Ok(Report { root, saved, targets }) = serde_json::from_value(msg) else { return };
        if targets.is_empty() {
            self.status = t!("status.sass_unused", file = name_of(&saved));
            return;
        }
        let ledger = Ledger::new(config::data_dir().map(|d| d.join("sass.json")));
        let store = saving::backup_store();
        let (mut done, mut problems, mut ask) = (Vec::new(), Vec::new(), Vec::new());
        for Target { source, css, compiled } in targets {
            if !self.sass.accept(&css, run) {
                continue;
            }
            let Some(text) = compiled.css else {
                if let Some(f) = compiled.error {
                    problems.push(describe(&root, &f));
                }
                continue;
            };
            let name = shown(&root, &css);
            if self.find_buf(&site::file_key(&css)).is_some_and(|i| self.text_files[i].dirty()) {
                problems.push(t!("status.sass_dirty", file = name));
                continue;
            }
            // Con el fin de línea de la hoja.
            let crlf = std::fs::read(&source).is_ok_and(|b| b.windows(2).any(|w| w == b"\r\n"));
            let bytes = if crlf { text.replace("\r\n", "\n").replace('\n', "\r\n") } else { text }.into_bytes();
            match write_css(&root, &css, &bytes, &ledger, store.as_deref(), false) {
                Ok(Written::Foreign) => ask.push((css, name, bytes)),
                Ok(written) => done.push((css, name, written)),
                Err(f) => problems.push(describe(&root, &f)),
            }
        }
        if !ask.is_empty() {
            let list = ask.iter().map(|(_, name, _)| name.as_str()).collect::<Vec<_>>().join("\n");
            let answer = MessageDialog::new()
                .set_parent(&*self.window)
                .set_level(MessageLevel::Warning)
                .set_title(t("dialog.sass_overwrite_title"))
                .set_description(t!("dialog.sass_overwrite_text", list = list))
                .set_buttons(MessageButtons::YesNo)
                .show();
            for (css, name, bytes) in ask {
                if answer != MessageDialogResult::Yes {
                    problems.push(t!("status.sass_kept", file = name));
                    continue;
                }
                match write_css(&root, &css, &bytes, &ledger, store.as_deref(), true) {
                    Ok(written) => done.push((css, name, written)),
                    Err(f) => problems.push(describe(&root, &f)),
                }
            }
        }
        for (css, _, written) in &done {
            let tab = tabs::TabId::File(site::file_key(css));
            if *written == Written::Done
                && let Err(why) = self.reload_tab(&tab)
            {
                problems.push(why);
            }
        }
        if done.iter().any(|(_, _, w)| *w == Written::Done) {
            self.refresh_files();
            self.refresh_canvas_css();
        }
        let mut status = Vec::new();
        if !done.is_empty() {
            let list = done.iter().map(|(_, name, _)| name.as_str()).collect::<Vec<_>>().join(", ");
            status.push(t!("status.sass_compiled", list = list));
        }
        if !problems.is_empty() {
            status.push(format!("⚠ {}", problems.join(" · ")));
            // Con un problema no se sale: hay que poder leerlo.
            self.sass.leaving = false;
        }
        if !status.is_empty() {
            self.status = status.join(" · ");
            self.status_seq += 1;
        }
    }
}

#[cfg(test)]
mod tests;
