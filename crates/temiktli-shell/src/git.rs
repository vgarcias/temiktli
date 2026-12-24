//! La ventana «Git», con el Git instalado en el equipo (Fase 37).
//!
//! **Qué puede ejecutar un repositorio ajeno.** Abrirlo y mirar su estado, nada suyo: se apaga
//! `core.fsmonitor`, los hooks, los filtros y hooks que defina su propia configuración, y las
//! diferencias se sacan con `cat-file`, sin diff externo ni textconv. Las órdenes que escriben se
//! niegan si la configuración del repositorio trae órdenes propias que habría que ejecutar (filtros,
//! `core.sshCommand`, ayudantes de credenciales…): saltárselas guardaría otra cosa (un filtro de
//! cifrado) y ejecutarlas sería fiarse de la carpeta. Los filtros y ayudantes de la configuración
//! del usuario valen, y los de Git LFS tal como los escribe su instalador. Los hooks de **commit y
//! de envío** corren, pero los que vienen con la carpeta se enseñan antes y hay que aceptarlos
//! (`programs`); los demás (cambiar de rama, integrar, índice), no corren nunca. En un repositorio
//! anidado no se entra, y la configuración se relee tras cada orden: puede depender de la rama.
//!
//! El ejecutable se busca solo en el `PATH` (entradas absolutas y fuera del sitio), nunca en la
//! carpeta actual. Sin intérprete de órdenes; las rutas van tras `--` y se toman al pie de la letra.
//! Ningún envío se fuerza y nada se descarta en bloque.

use crate::fileops::{SystemTrash, Trash};
use crate::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::ffi::OsString;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const QUERY: Duration = Duration::from_secs(60);
/// Commit (con sus hooks), red y lo que escribe archivos: cortarlo dejaría la carpeta a medias.
const LONG: Duration = Duration::from_secs(600);
/// De cada salida, como mucho.
const MAX_OUTPUT: usize = 32 << 20;
/// Archivos que se mandan a la ventana.
const MAX_FILES: usize = 2000;
const MAX_MESSAGE: usize = 20_000;
const MAX_BLOB: u64 = 5 * 1024 * 1024;

#[cfg(windows)]
const NOWHERE: &str = "NUL";
#[cfg(not(windows))]
const NOWHERE: &str = "/dev/null";

#[derive(Debug)]
enum Fail {
    Cancelled,
    Timeout,
    /// Explicado con nuestras palabras.
    Say(String),
    /// Lo que dijo Git, sin secretos.
    Git(String),
}

impl Fail {
    fn text(&self) -> String {
        match self {
            Fail::Cancelled => t("tool.git.cancelled"),
            Fail::Timeout => t("tool.git.timeout"),
            Fail::Say(s) => s.clone(),
            Fail::Git(s) => t!("tool.git.failed", error = s),
        }
    }
}

fn say(key: &str) -> Fail {
    Fail::Say(t(key))
}

// ---------- Secretos ----------

/// Quita las credenciales escritas en las URL que haya en `text`.
fn scrub(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("://") {
        let scheme = rest[..i].rsplit(|c: char| !(c.is_ascii_alphanumeric() || "+-.".contains(c))).next().unwrap_or("");
        let after = &rest[i + 3..];
        let end = after.find(|c: char| c.is_whitespace() || "/'\"?#".contains(c)).unwrap_or(after.len());
        out.push_str(&rest[..i + 3]);
        match after[..end].rfind('@') {
            // En ssh el usuario no es un secreto; la contraseña sí.
            Some(at) if scheme.to_ascii_lowercase().contains("ssh") => {
                let user = after[..at].split(':').next().unwrap_or("");
                out.push_str(user);
                out.push_str(&after[at..end]);
            }
            Some(at) => out.push_str(&after[at + 1..end]),
            None => out.push_str(&after[..end]),
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

fn tail(text: &str) -> String {
    let clean = scrub(text.trim());
    let count = clean.chars().count();
    if count <= 800 { clean } else { format!("…{}", clean.chars().skip(count - 800).collect::<String>()) }
}

// ---------- El programa ----------

/// `git` en las entradas absolutas de `path`, salvo las de dentro de `avoid` (el sitio).
fn find_program(name: &str, path: &std::ffi::OsStr, avoid: Option<&Path>) -> Option<PathBuf> {
    let avoid = avoid.and_then(|p| std::fs::canonicalize(p).ok());
    std::env::split_paths(path)
        .filter(|dir| dir.is_absolute())
        .filter(|dir| match (&avoid, std::fs::canonicalize(dir)) {
            (Some(avoid), Ok(dir)) => !dir.starts_with(avoid),
            _ => true,
        })
        .map(|dir| dir.join(if cfg!(windows) { format!("{name}.exe") } else { name.to_string() }))
        .find(|p| p.is_file())
}

#[derive(Clone)]
struct Git {
    exe: PathBuf,
    /// Variables que se añaden (las pruebas ponen así su configuración).
    env: Vec<(String, OsString)>,
    cancel: Arc<AtomicBool>,
}

struct Output {
    ok: bool,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl Output {
    fn out(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }
    fn err(&self) -> String {
        let text = String::from_utf8_lossy(&self.stderr);
        if text.trim().is_empty() { tail(&self.out()) } else { tail(&text) }
    }
    fn checked(self) -> Result<Output, Fail> {
        if self.ok { Ok(self) } else { Err(Fail::Git(self.err())) }
    }
}

#[cfg(windows)]
fn no_console(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
}
#[cfg(not(windows))]
fn no_console(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0); // para poder matar también a los hijos
}

/// Mata a `child` y a todo lo que haya lanzado.
fn kill_tree(child: &mut Child) {
    #[cfg(windows)]
    let mut killer = {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let mut c = Command::new(PathBuf::from(root).join("System32").join("taskkill.exe"));
        c.args(["/T", "/F", "/PID", &child.id().to_string()]);
        c
    };
    #[cfg(not(windows))]
    let mut killer = {
        let mut c = Command::new("/bin/kill");
        c.args(["-KILL", "--", &format!("-{}", child.id())]);
        c
    };
    no_console(&mut killer);
    let _ = killer.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    let _ = child.kill();
    let _ = child.wait();
}

/// Lee un tubo mientras el programa corre; lo leído queda aunque un nieto lo deje abierto.
fn drain(pipe: Option<impl Read + Send + 'static>) -> (Arc<Mutex<Vec<u8>>>, std::sync::mpsc::Receiver<()>) {
    let all = Arc::new(Mutex::new(Vec::new()));
    let (tx, rx) = std::sync::mpsc::channel();
    let into = all.clone();
    std::thread::spawn(move || {
        if let Some(mut pipe) = pipe {
            let mut chunk = [0u8; 8192];
            while let Ok(n @ 1..) = pipe.read(&mut chunk) {
                let mut all = into.lock().expect("salida");
                let room = MAX_OUTPUT.saturating_sub(all.len());
                all.extend_from_slice(&chunk[..n.min(room)]);
            }
        }
        let _ = tx.send(());
    });
    (all, rx)
}

impl Git {
    fn find(site: Option<&Path>, cancel: Arc<AtomicBool>) -> Result<Git, Fail> {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let exe = find_program("git", &path, site).ok_or_else(|| say("tool.git.no_git"))?;
        Ok(Git { exe, env: Vec::new(), cancel })
    }

    /// Ejecuta `git args` en `dir` con `config` por encima de la de los archivos.
    fn run(&self, dir: &Path, config: &[(String, String)], args: &[&str], deadline: Duration) -> Result<Output, Fail> {
        if self.cancel.load(Ordering::SeqCst) {
            return Err(Fail::Cancelled);
        }
        let mut cmd = Command::new(&self.exe);
        cmd.args(["--no-pager", "--literal-pathspecs"]).args(args).current_dir(dir);
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_COMMON_DIR", "GIT_OBJECT_DIRECTORY", "GIT_NAMESPACE", "GIT_EXTERNAL_DIFF", "GIT_CONFIG_PARAMETERS", "GIT_CONFIG"] {
            cmd.env_remove(name);
        }
        cmd.env("GIT_TERMINAL_PROMPT", "0").env("GIT_OPTIONAL_LOCKS", "0").env("NoDefaultCurrentDirectoryInExePath", "1");
        // Sin consola que leer, ssh se quedaría esperando la frase de paso: que la pida con el
        // ayudante gráfico, si el usuario tiene uno, o que falle.
        if std::env::var_os("SSH_ASKPASS_REQUIRE").is_none() {
            cmd.env("SSH_ASKPASS_REQUIRE", "force");
        }
        // Por variables y no con `-c`, que no admite un nombre de filtro con «=».
        let before: usize = std::env::var("GIT_CONFIG_COUNT").ok().and_then(|n| n.parse().ok()).unwrap_or(0);
        for (i, (key, value)) in config.iter().enumerate() {
            cmd.env(format!("GIT_CONFIG_KEY_{}", before + i), key).env(format!("GIT_CONFIG_VALUE_{}", before + i), value);
        }
        cmd.env("GIT_CONFIG_COUNT", (before + config.len()).to_string());
        cmd.envs(self.env.iter().map(|(k, v)| (k, v)));
        no_console(&mut cmd);
        let mut child = cmd.spawn().map_err(|e| Fail::Git(e.to_string()))?;
        let (out, out_done) = drain(child.stdout.take());
        let (err, err_done) = drain(child.stderr.take());
        let end = Instant::now() + deadline;
        let ok = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status.success(),
                Err(e) => {
                    kill_tree(&mut child);
                    return Err(Fail::Git(e.to_string()));
                }
                Ok(None) if self.cancel.load(Ordering::SeqCst) => {
                    kill_tree(&mut child);
                    return Err(Fail::Cancelled);
                }
                Ok(None) if Instant::now() >= end => {
                    kill_tree(&mut child);
                    return Err(Fail::Timeout);
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            }
        };
        let _ = out_done.recv_timeout(Duration::from_secs(2));
        let _ = err_done.recv_timeout(Duration::from_secs(2));
        let take = |all: Arc<Mutex<Vec<u8>>>| std::mem::take(&mut *all.lock().expect("salida"));
        let (stdout, stderr) = (take(out), take(err));
        if stdout.len() >= MAX_OUTPUT {
            return Err(say("tool.git.too_big"));
        }
        Ok(Output { ok, stdout, stderr })
    }
}

// ---------- El repositorio ----------

/// Lo que ninguna orden hace, diga lo que diga el repositorio.
fn base_config() -> Vec<(String, String)> {
    [
        ("core.fsmonitor", "false"),
        ("core.quotePath", "false"),
        ("safe.bareRepository", "explicit"),
        ("protocol.ext.allow", "never"),
        ("submodule.recurse", "false"),
        ("diff.ignoreSubmodules", "dirty"),
        ("fetch.recurseSubmodules", "false"),
        ("push.recurseSubmodules", "no"),
        ("log.showSignature", "false"),
        ("gc.auto", "0"),
        ("maintenance.auto", "false"),
    ]
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .to_vec()
}

struct Setting {
    scope: String,
    key: String,
    value: String,
}

impl Setting {
    /// Escrita en el propio repositorio (también lo que este incluya).
    fn local(&self) -> bool {
        matches!(self.scope.as_str(), "local" | "worktree")
    }
}

/// La salida de `git config -z --show-scope --list`.
fn parse_config(out: &[u8]) -> Vec<Setting> {
    let mut parts = out.split(|b| *b == 0);
    let mut all = Vec::new();
    while let (Some(scope), Some(entry)) = (parts.next(), parts.next()) {
        let entry = String::from_utf8_lossy(entry).into_owned();
        let (key, value) = entry.split_once('\n').unwrap_or((entry.as_str(), "true"));
        all.push(Setting { scope: String::from_utf8_lossy(scope).into_owned(), key: key.to_string(), value: value.to_string() });
    }
    all
}

/// Lo que escribe `git lfs install`: se busca en el `PATH`, como el que pone en la global.
fn standard_lfs(key: &str, value: &str) -> bool {
    matches!(
        (key, value),
        ("filter.lfs.clean", "git-lfs clean -- %f")
            | ("filter.lfs.smudge", "git-lfs smudge -- %f")
            | ("filter.lfs.process", "git-lfs filter-process")
            | ("filter.lfs.required", _)
    )
}

/// Programas que `git-lfs` lanzaría desde dentro de su filtro.
fn lfs_program(key: &str) -> bool {
    let last = key.rsplit('.').next().unwrap_or("");
    (key.starts_with("lfs.extension.") && matches!(last, "clean" | "smudge")) || (key.starts_with("lfs.customtransfer.") && last == "path")
}

/// Qué órdenes propias trae la configuración del repositorio, por lo que estorban.
#[derive(Default)]
struct Own {
    /// Filtros y hooks: tocan el contenido.
    content: Vec<String>,
    /// Firma.
    sign: Vec<String>,
    /// Red: ssh, credenciales, programas del remoto.
    network: Vec<String>,
}

fn own_commands(config: &[Setting]) -> Own {
    let mut own = Own::default();
    for s in config.iter().filter(|s| s.local()) {
        let (key, value) = (s.key.as_str(), s.value.as_str());
        let last = key.rsplit('.').next().unwrap_or("");
        let section = key.split('.').next().unwrap_or("");
        let plain_helper = value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        let list = match (section, last) {
            _ if value.is_empty() => continue,
            ("filter", "clean" | "smudge" | "process") if !standard_lfs(key, value) => &mut own.content,
            _ if lfs_program(key) => &mut own.content,
            ("hook", "command") => &mut own.content,
            ("gpg", "program") | ("gpg", "defaultkeycommand") => &mut own.sign,
            ("core", "sshcommand" | "askpass" | "gitproxy" | "alternaterefscommand") => &mut own.network,
            ("remote", "uploadpack" | "receivepack" | "vcs") => &mut own.network,
            // `store` guardaría la contraseña en un archivo sin cifrar.
            ("credential", "helper") if !plain_helper || value == "store" => &mut own.network,
            // Por aquí se podría leer lo que se manda al servidor.
            ("http", "sslverify") if !matches!(value.to_ascii_lowercase().as_str(), "true" | "yes" | "on" | "1") => &mut own.network,
            ("http", "proxy" | "sslcainfo" | "sslcapath" | "proxysslcainfo" | "curloptresolve" | "cookiefile" | "savecookies") => &mut own.network,
            ("remote", "proxy") => &mut own.network,
            _ => continue,
        };
        list.push(key.to_string());
    }
    own
}

/// La configuración que anula los filtros y hooks que ponga el repositorio: vale la del usuario
/// para ese nombre o, si no hay, nada.
fn neutralize(config: &[Setting]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    // Con programas propios para LFS, su filtro no se ejecuta aunque sea el del usuario.
    if config.iter().any(|s| s.local() && lfs_program(&s.key)) {
        for (key, value) in [("clean", ""), ("smudge", ""), ("process", ""), ("required", "false")] {
            out.push((format!("filter.lfs.{key}"), value.to_string()));
        }
    }
    for s in config.iter().filter(|s| s.local()) {
        let section = s.key.split('.').next().unwrap_or("");
        let Some((stem, last)) = s.key.rsplit_once('.') else { continue };
        if section == "hook" {
            out.push((format!("{stem}.enabled"), "false".to_string()));
        }
        if section != "filter" || standard_lfs(&s.key, &s.value) || !matches!(last, "clean" | "smudge" | "process" | "required") {
            continue;
        }
        let users = config.iter().rev().find(|o| !o.local() && o.scope != "command" && o.key == s.key);
        let none = if last == "required" { "false" } else { "" };
        out.push((s.key.clone(), users.map_or(none, |o| o.value.as_str()).to_string()));
    }
    out
}

struct Repo {
    git: Git,
    top: PathBuf,
    gitdir: PathBuf,
    /// Dónde está el sitio dentro del repositorio: `""` o `carpeta/`.
    prefix: String,
    config: Vec<Setting>,
    safe: Vec<(String, String)>,
}

impl Repo {
    fn open(git: Git, site: &Path) -> Result<Repo, Fail> {
        let base = base_config();
        let version = git.run(site, &base, &["version"], QUERY)?.checked()?.out();
        let mut numbers = version.split_whitespace().nth(2).unwrap_or("").split('.').map(|n| n.parse::<u32>().unwrap_or(0));
        // Antes de 2.31 no se puede anular la configuración por variables.
        if (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0)) < (2, 31) {
            return Err(say("tool.git.old_git"));
        }
        let found = git.run(site, &base, &["rev-parse", "--show-toplevel", "--absolute-git-dir", "--show-prefix"], QUERY)?;
        if !found.ok {
            let why = found.err();
            return Err(if why.contains("not a git repository") || why.contains("work tree") { say("tool.git.no_repo") } else { Fail::Git(why) });
        }
        let text = found.out();
        let mut lines = text.split('\n');
        let (top, gitdir) = (PathBuf::from(lines.next().unwrap_or("")), PathBuf::from(lines.next().unwrap_or("")));
        let prefix = lines.next().unwrap_or("").to_string();
        // `core.worktree` puede mandar la copia de trabajo a otro sitio.
        let canonical = |p: &Path| std::fs::canonicalize(p).map_err(|e| Fail::Git(e.to_string()));
        if !canonical(site)?.starts_with(canonical(&top)?) {
            return Err(say("tool.git.elsewhere"));
        }
        Repo { git, top, gitdir, prefix, config: Vec::new(), safe: Vec::new() }.reread()
    }

    /// Con la configuración de ahora: la que vale en una rama puede no valer en otra.
    fn reread(mut self) -> Result<Repo, Fail> {
        let mut safe = base_config();
        self.config = parse_config(&self.git.run(&self.top, &safe, &["config", "-z", "--show-scope", "--list"], QUERY)?.checked()?.stdout);
        safe.extend(neutralize(&self.config));
        self.safe = safe;
        Ok(self)
    }

    /// Los repositorios anidados que ya están en el índice.
    fn gitlinks(&self) -> Result<Vec<String>, Fail> {
        let out = self.run(&["ls-files", "-s", "-z"], QUERY)?.checked()?.out();
        Ok(out.split('\0').filter(|r| r.starts_with("160000 ")).filter_map(|r| r.split_once('\t')).map(|(_, p)| p.to_string()).collect())
    }

    /// Una orden sin hooks.
    fn run(&self, args: &[&str], deadline: Duration) -> Result<Output, Fail> {
        let mut config = self.safe.clone();
        config.push(("core.hooksPath".into(), NOWHERE.into()));
        self.git.run(&self.top, &config, args, deadline)
    }

    /// Commit y envío: con los hooks del usuario.
    fn run_hooked(&self, args: &[&str], extra: &[(String, String)]) -> Result<Output, Fail> {
        let mut config = base_config();
        config.extend_from_slice(extra);
        self.git.run(&self.top, &config, args, LONG)
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.config.iter().rev().find(|s| s.key == key).map(|s| s.value.as_str())
    }

    /// Se niega si habría que ejecutar (o saltarse) órdenes que trae el repositorio.
    fn allow(&self, content: bool, sign: bool, network: bool) -> Result<(), Fail> {
        let own = own_commands(&self.config);
        let mut found = Vec::new();
        for (wanted, list) in [(content, own.content), (sign, own.sign), (network, own.network)] {
            if wanted {
                found.extend(list);
            }
        }
        if found.is_empty() { Ok(()) } else { Err(Fail::Say(t!("tool.git.own_commands", keys = found.join(", ")))) }
    }

    fn remotes(&self) -> Result<Vec<String>, Fail> {
        Ok(self.run(&["remote"], QUERY)?.checked()?.out().lines().filter(|r| !r.starts_with('-')).map(str::to_string).collect())
    }

    /// La huella de lo preparado: el índice y sobre qué commit.
    fn fingerprint(&self) -> Result<String, Fail> {
        use std::hash::{Hash, Hasher};
        let index = self.run(&["ls-files", "-s", "-z"], QUERY)?.checked()?.stdout;
        let head = self.run(&["rev-parse", "-q", "--verify", "HEAD"], QUERY)?.stdout;
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (index, head, self.gitdir.join("MERGE_HEAD").is_file()).hash(&mut h);
        Ok(format!("{:x}", h.finish()))
    }
}

// ---------- Los programas de la carpeta ----------

/// Lo que ejecutaría una orden y viene con la carpeta: qué enseñar y la huella de lo enseñado.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
struct Programs {
    list: Vec<String>,
    /// Vacía si no hay ninguno.
    key: String,
}

/// ¿Es `url` una carpeta, y no un servidor?
fn is_folder(url: &str) -> bool {
    match url.split_once(':') {
        Some((scheme, rest)) if rest.starts_with("//") => scheme.eq_ignore_ascii_case("file"),
        // `servidor:ruta`, salvo la letra de una unidad.
        Some((host, _)) => host.len() == 1 || host.contains(['/', '\\']),
        None => true,
    }
}

/// Los hooks de la carpeta que correrían al confirmar o al enviar. Al enviar a otra carpeta corren
/// también los de allí. Los que el usuario tiene en su propia configuración no se cuentan.
fn programs(repo: &Repo, push: bool) -> Result<Programs, Fail> {
    use std::hash::{Hash, Hasher};
    let mut list = Vec::new();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let users = repo.config.iter().rev().find(|s| s.key == "core.hookspath");
    if !users.is_some_and(|s| !s.local() && (s.value.starts_with('~') || Path::new(&s.value).is_absolute())) {
        let dir = repo.git.run(&repo.top, &base_config(), &["rev-parse", "--git-path", "hooks"], QUERY)?.checked()?.out();
        let dir = repo.top.join(dir.trim_end_matches('\n'));
        let names: &[&str] = if push {
            &["pre-push", "reference-transaction"]
        } else {
            &["pre-commit", "prepare-commit-msg", "commit-msg", "post-commit", "post-index-change", "reference-transaction"]
        };
        for path in names.iter().flat_map(|n| [dir.join(n), dir.join(format!("{n}.exe"))]) {
            if path.symlink_metadata().is_ok() {
                list.push(path.display().to_string());
                (path.to_string_lossy(), std::fs::read(&path).ok()).hash(&mut h);
            }
        }
    }
    if push && let Ok((_, remote, _, _)) = push_target(repo) {
        let urls = repo.run(&["remote", "get-url", "--push", "--all", "--", &remote], QUERY)?.checked()?.out();
        for url in urls.lines().filter(|u| is_folder(u)) {
            list.push(scrub(url));
            url.hash(&mut h);
        }
    }
    let key = if list.is_empty() { String::new() } else { format!("{:x}", h.finish()) };
    Ok(Programs { list, key })
}

// ---------- El estado ----------

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
struct Entry {
    path: String,
    /// Preparado (respecto al último commit) y sin preparar; `.` si no hay cambio.
    staged: char,
    work: char,
    head: String,
    index: String,
    conflict: bool,
    untracked: bool,
    /// Dentro del sitio.
    inside: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct Head {
    branch: String,
    detached: bool,
    upstream: String,
    ahead: u32,
    behind: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct Snapshot {
    top: String,
    prefix: String,
    head: Head,
    files: Vec<Entry>,
    /// Los que no caben en la lista.
    more: usize,
    branches: Vec<String>,
    /// Nombre y URL sin credenciales.
    remotes: Vec<(String, String)>,
    /// Commit, autor, fecha y asunto.
    log: Vec<[String; 4]>,
    fingerprint: String,
    merging: bool,
    /// Órdenes propias del repositorio que impiden escribir.
    own: Vec<String>,
    commit_programs: Programs,
    push_programs: Programs,
}

fn parse_status(out: &[u8], prefix: &str) -> (Head, Vec<Entry>) {
    let mut head = Head::default();
    let mut files = Vec::new();
    for record in out.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let record = String::from_utf8_lossy(record);
        let entry = |path: &str| Entry { path: path.to_string(), inside: path.starts_with(prefix), staged: '.', work: '.', ..Entry::default() };
        if let Some(header) = record.strip_prefix("# branch.") {
            match header.split_once(' ') {
                Some(("head", "(detached)")) => head.detached = true,
                Some(("head", name)) => head.branch = name.to_string(),
                Some(("upstream", name)) => head.upstream = name.to_string(),
                Some(("ab", ab)) => {
                    let mut n = ab.split(' ').map(|n| n.trim_start_matches(['+', '-']).parse().unwrap_or(0));
                    (head.ahead, head.behind) = (n.next().unwrap_or(0), n.next().unwrap_or(0));
                }
                _ => {}
            }
        } else if let Some(path) = record.strip_prefix("? ") {
            files.push(Entry { untracked: true, work: '?', ..entry(path) });
        } else if record.starts_with("1 ") {
            let f: Vec<&str> = record.splitn(9, ' ').collect();
            if let [_, xy, _, _, _, _, head_id, index_id, path] = f[..] {
                let mut xy = xy.chars();
                let (staged, work) = (xy.next().unwrap_or('.'), xy.next().unwrap_or('.'));
                files.push(Entry { staged, work, head: head_id.into(), index: index_id.into(), ..entry(path) });
            }
        } else if record.starts_with("u ") {
            let f: Vec<&str> = record.splitn(11, ' ').collect();
            if let [_, _, _, _, _, _, _, _, ours, _, path] = f[..] {
                files.push(Entry { conflict: true, work: 'U', head: ours.into(), ..entry(path) });
            }
        }
    }
    (head, files)
}

fn status(repo: &Repo) -> Result<(Head, Vec<Entry>), Fail> {
    let out = repo.run(&["status", "--porcelain=v2", "-z", "--branch", "--untracked-files=all", "--no-renames", "--ignore-submodules=dirty"], QUERY)?.checked()?;
    Ok(parse_status(&out.stdout, &repo.prefix))
}

fn snapshot(repo: &Repo) -> Result<Snapshot, Fail> {
    let (head, mut files) = status(repo)?;
    // Lo preparado y los conflictos no se quedan fuera de la lista: es lo que se confirma.
    files.sort_by_key(|f| (!f.conflict, f.staged == '.'));
    let keep = files.iter().filter(|f| f.conflict || f.staged != '.').count().max(MAX_FILES);
    let more = files.len().saturating_sub(keep);
    files.truncate(keep);
    let branches = repo.run(&["for-each-ref", "--format=%(refname)", "refs/heads/"], QUERY)?.checked()?.out();
    let branches = branches.lines().filter_map(|l| l.strip_prefix("refs/heads/")).map(str::to_string).collect();
    let remotes = repo.remotes()?.into_iter().map(|name| {
        let url = repo.get(&format!("remote.{name}.url")).unwrap_or("").to_string();
        (name, scrub(&url))
    });
    let remotes = remotes.collect();
    // Sin commits todavía, `log` falla: no hay historial.
    let log = repo.run(&["log", "-n", "50", "-z", "--no-show-signature", "--date=short", "--format=%h%x1f%an%x1f%ad%x1f%s"], QUERY)?;
    let log = if log.ok { log.out() } else { String::new() };
    let log = log
        .split('\0')
        .filter_map(|r| {
            let mut f = r.splitn(4, '\x1f').map(str::to_string);
            Some([f.next()?, f.next()?, f.next()?, f.next()?])
        })
        .collect();
    let own = own_commands(&repo.config);
    Ok(Snapshot {
        top: repo.top.display().to_string(),
        prefix: repo.prefix.clone(),
        head,
        files,
        more,
        branches,
        remotes,
        log,
        fingerprint: repo.fingerprint()?,
        merging: repo.gitdir.join("MERGE_HEAD").is_file(),
        own: [own.content, own.sign, own.network].concat(),
        commit_programs: programs(repo, false)?,
        push_programs: programs(repo, true)?,
    })
}

// ---------- Las órdenes ----------

#[derive(Debug, Clone, PartialEq)]
enum Op {
    Status,
    Diff { path: String, staged: bool },
    Stage(String),
    /// Todo lo del sitio, y solo eso.
    StageSite,
    Unstage(String),
    Discard(String),
    Commit { message: String, fingerprint: String, accepted: String },
    Switch(String),
    Create(String),
    Fetch,
    Pull,
    /// `accepted`: la huella de los programas que se enseñaron (`Programs::key`).
    Push { accepted: String },
}

impl Op {
    fn writes(&self) -> bool {
        !matches!(self, Op::Status | Op::Diff { .. })
    }
    /// Puede haber cambiado archivos del disco.
    fn reloads(&self) -> bool {
        matches!(self, Op::Discard(_) | Op::Switch(_) | Op::Create(_) | Op::Pull | Op::Commit { .. })
    }
}

#[derive(Serialize, Deserialize, Debug, Default)]
struct Outcome {
    notice: String,
    bad: bool,
    /// Sin él, no hay repositorio que enseñar.
    snapshot: Option<Snapshot>,
    /// Los dos lados que se enseñan en «Comparar»: título y texto.
    diff: Option<[(String, String); 2]>,
    committed: bool,
}

/// El archivo `path` tal como está en la lista de ahora: la página no manda rutas propias.
fn listed(repo: &Repo, path: &str) -> Result<Entry, Fail> {
    status(repo)?.1.into_iter().find(|f| f.path == path).ok_or_else(|| say("tool.git.changed"))
}

/// Dónde está en el disco, sin salir del repositorio por un enlace.
fn on_disk(repo: &Repo, rel: &str) -> Result<PathBuf, Fail> {
    let abs = repo.top.join(rel);
    let inside = || {
        let top = std::fs::canonicalize(&repo.top).ok()?;
        // La carpeta puede haberse borrado entera: vale la primera que exista.
        let parent = abs.ancestors().skip(1).find(|p| p.exists())?;
        Some(std::fs::canonicalize(parent).ok()?.starts_with(top))
    };
    let plain = Path::new(rel).components().all(|c| matches!(c, std::path::Component::Normal(_)));
    if plain && inside() == Some(true) { Ok(abs) } else { Err(say("tool.git.changed")) }
}

/// Lo que hay en el disco, como texto: de un enlace, adónde apunta.
fn work_bytes(repo: &Repo, rel: &str) -> Result<Vec<u8>, Fail> {
    let abs = on_disk(repo, rel)?;
    let Ok(meta) = std::fs::symlink_metadata(&abs) else { return Ok(Vec::new()) };
    if meta.is_symlink() {
        return Ok(std::fs::read_link(&abs).map(|p| p.display().to_string().into_bytes()).unwrap_or_default());
    }
    if meta.len() > MAX_BLOB {
        return Err(Fail::Say(t!("tool.diff.too_big", name = rel)));
    }
    std::fs::read(&abs).map_err(|e| Fail::Say(e.to_string()))
}

/// Un archivo de Git como lo escribiría en el disco (con sus fines de línea).
fn blob(repo: &Repo, id: &str, path: &str) -> Result<Vec<u8>, Fail> {
    if id.is_empty() || id.bytes().all(|b| b == b'0') {
        return Ok(Vec::new());
    }
    let size = repo.run(&["cat-file", "-s", id], QUERY)?.checked()?.out();
    if size.trim().parse::<u64>().map_or(true, |n| n > MAX_BLOB) {
        return Err(Fail::Say(t!("tool.diff.too_big", name = path)));
    }
    Ok(repo.run(&["cat-file", "--filters", &format!("--path={path}"), id], QUERY)?.checked()?.stdout)
}

fn sides(repo: &Repo, path: &str, staged: bool) -> Result<[(String, String); 2], Fail> {
    let entry = listed(repo, path)?;
    let text = |bytes: Vec<u8>| match encoding::decode(path, &bytes) {
        Some((text, _)) => text,
        None => String::from("\0"), // «Comparar» dirá que no es texto
    };
    let title = |key: &str| format!("{path} — {}", t(key));
    Ok(if staged {
        [
            (title("tool.git.side_head"), text(blob(repo, &entry.head, path)?)),
            (title("tool.git.side_index"), text(blob(repo, &entry.index, path)?)),
        ]
    } else {
        let (key, before) = if entry.conflict {
            ("tool.git.side_head", blob(repo, &entry.head, path)?)
        } else {
            ("tool.git.side_index", blob(repo, &entry.index, path)?)
        };
        [(title(key), text(before)), (title("tool.git.side_disk"), text(work_bytes(repo, path)?))]
    })
}

/// Copia de `rel` en `store`, comprobada, antes de descartar sus cambios.
fn keep_copy(store: Option<&Path>, abs: &Path, rel: &str) -> Result<PathBuf, Fail> {
    let failed = |e: String| Fail::Say(t!("tool.git.no_copy", error = e));
    let store = store.ok_or_else(|| failed(t("tool.git.no_store")))?;
    let when = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let dest = backups::free_dest(&store.join("git").join(when.to_string()).join(Path::new(rel).components().collect::<PathBuf>()));
    let copy = || -> std::io::Result<()> {
        std::fs::create_dir_all(dest.parent().unwrap_or(store))?;
        let bytes = std::fs::read(abs)?;
        std::fs::write(&dest, &bytes)?;
        if std::fs::read(&dest)? != bytes {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        Ok(())
    };
    copy().map_err(|e| failed(e.to_string()))?;
    Ok(dest)
}

fn discard(repo: &Repo, path: &str, store: Option<&Path>, trash: &dyn Trash) -> Result<String, Fail> {
    repo.allow(true, false, false)?;
    let entry = listed(repo, path)?;
    if entry.conflict || entry.work == '.' {
        return Err(say("tool.git.changed"));
    }
    let abs = on_disk(repo, path)?;
    let meta = std::fs::symlink_metadata(&abs).ok();
    if meta.as_ref().is_some_and(|m| m.is_symlink() || m.is_dir()) {
        return Err(say("tool.git.not_a_file"));
    }
    if entry.untracked {
        trash.send(&abs).map_err(Fail::Say)?;
        return Ok(t!("tool.git.trashed", file = path));
    }
    let copy = if meta.is_some() { Some(keep_copy(store, &abs, path)?) } else { None };
    repo.run(&["checkout", "-q", "--", path], LONG)?.checked()?;
    Ok(match copy {
        Some(copy) => t!("tool.git.discarded", file = path, copy = copy.display()),
        None => t!("tool.git.restored", file = path),
    })
}

fn branch_name(repo: &Repo, name: &str) -> Result<(), Fail> {
    if name.starts_with('-') || !repo.run(&["check-ref-format", &format!("refs/heads/{name}")], QUERY)?.ok || name == "HEAD" {
        return Err(say("tool.git.bad_branch"));
    }
    Ok(())
}

/// La rama, su remoto y la rama de allí.
fn upstream(repo: &Repo) -> Result<(String, Option<(String, String)>), Fail> {
    let branch = repo.run(&["symbolic-ref", "-q", "--short", "HEAD"], QUERY)?;
    if !branch.ok {
        return Err(say("tool.git.detached"));
    }
    let branch = branch.out().trim_end_matches('\n').to_string();
    let remote = repo.get(&format!("branch.{branch}.remote"));
    let merge = repo.get(&format!("branch.{branch}.merge")).and_then(|m| m.strip_prefix("refs/heads/"));
    let found = match (remote, merge) {
        (Some(r), Some(m)) if repo.remotes()?.iter().any(|n| n == r) => Some((r.to_string(), m.to_string())),
        _ => None,
    };
    Ok((branch, found))
}

/// El remoto al que ir cuando la rama no tiene: `origin` o el único.
fn default_remote(remotes: &[String]) -> Option<&str> {
    remotes.iter().find(|r| *r == "origin").or_else(|| if remotes.len() == 1 { remotes.first() } else { None }).map(String::as_str)
}

/// La rama, el remoto y la rama de allí a la que se enviaría, y si es la primera vez.
fn push_target(repo: &Repo) -> Result<(String, String, String, bool), Fail> {
    let (branch, up) = upstream(repo)?;
    let new = up.is_none();
    let (remote, there) = match up {
        Some(up) => up,
        None => {
            let remotes = repo.remotes()?;
            (default_remote(&remotes).ok_or_else(|| say("tool.git.no_remote"))?.to_string(), branch.clone())
        }
    };
    Ok((branch, remote, there, new))
}

fn fetch(repo: &Repo, remote: &str) -> Result<(), Fail> {
    // La referencia va escrita y `--refmap=` apaga las del repositorio, que podrían pisar ramas.
    let spec = format!("+refs/heads/*:refs/remotes/{remote}/*");
    repo.run(&["fetch", "--no-recurse-submodules", "--refmap=", "--", remote, &spec], LONG)?.checked()?;
    Ok(())
}

fn perform(repo: &Repo, op: &Op, store: Option<&Path>, trash: &dyn Trash, out: &mut Outcome) -> Result<String, Fail> {
    Ok(match op {
        Op::Status => String::new(),
        Op::Diff { path, staged } => {
            out.diff = Some(sides(repo, path, *staged)?);
            String::new()
        }
        Op::Stage(path) => {
            repo.allow(true, false, false)?;
            listed(repo, path)?;
            if path.ends_with('/') || repo.gitlinks()?.contains(path) || repo.top.join(path).join(".git").exists() {
                return Err(say("tool.git.nested"));
            }
            repo.run(&["add", "-A", "--", path], QUERY)?.checked()?;
            t!("tool.git.staged_file", file = path)
        }
        Op::StageSite => {
            repo.allow(true, false, false)?;
            let files = status(repo)?.1;
            if files.iter().any(|f| f.inside && f.conflict) {
                return Err(say("tool.git.conflicts"));
            }
            // Los repositorios anidados se saltan: prepararlos los miraría con su configuración.
            let mut nested = repo.gitlinks()?;
            nested.extend(files.iter().filter(|f| f.untracked).filter_map(|f| f.path.strip_suffix('/')).map(str::to_string));
            if nested.iter().any(|p| p.contains(char::REPLACEMENT_CHARACTER)) {
                return Err(say("tool.git.nested"));
            }
            let under = if repo.prefix.is_empty() { ".".to_string() } else { format!(":(literal){}", repo.prefix) };
            let skip: Vec<String> = nested.iter().map(|p| format!(":(exclude,literal){p}")).collect();
            let mut args = vec!["--no-literal-pathspecs", "add", "-A", "--", &under];
            args.extend(skip.iter().map(String::as_str));
            repo.run(&args, QUERY)?.checked()?;
            t("tool.git.staged_site")
        }
        Op::Unstage(path) => {
            listed(repo, path)?;
            repo.run(&["reset", "-q", "--", path], QUERY)?.checked()?;
            t!("tool.git.unstaged_file", file = path)
        }
        Op::Discard(path) => discard(repo, path, store, trash)?,
        Op::Commit { message, fingerprint, accepted } => {
            repo.allow(true, true, false)?;
            if message.trim().is_empty() || message.len() > MAX_MESSAGE || message.contains('\0') {
                return Err(say("tool.git.need_message"));
            }
            let (_, files) = status(repo)?;
            if files.iter().any(|f| f.conflict) {
                return Err(say("tool.git.conflicts"));
            }
            if repo.fingerprint()? != *fingerprint {
                return Err(say("tool.git.index_changed"));
            }
            if !files.iter().any(|f| f.staged != '.') && !repo.gitdir.join("MERGE_HEAD").is_file() {
                return Err(say("tool.git.nothing_staged"));
            }
            if !repo.run(&["var", "GIT_AUTHOR_IDENT"], QUERY)?.ok || !repo.run(&["var", "GIT_COMMITTER_IDENT"], QUERY)?.ok {
                return Err(say("tool.git.no_identity"));
            }
            if programs(repo, false)?.key != *accepted {
                return Err(say("tool.git.changed"));
            }
            repo.run_hooked(&["commit", "-q", "-m", message], &[])?.checked()?;
            out.committed = true;
            t("tool.git.committed")
        }
        Op::Switch(name) => {
            repo.allow(true, false, false)?;
            branch_name(repo, name)?;
            if !repo.run(&["rev-parse", "-q", "--verify", &format!("refs/heads/{name}")], QUERY)?.ok {
                return Err(say("tool.git.changed"));
            }
            let done = repo.run(&["switch", "-q", "--no-guess", "--no-overwrite-ignore", name], LONG)?;
            if !done.ok {
                return Err(Fail::Say(t!("tool.git.switch_refused", error = done.err())));
            }
            t!("tool.git.switched", branch = name)
        }
        Op::Create(name) => {
            repo.allow(true, false, false)?;
            branch_name(repo, name)?;
            repo.run(&["switch", "-q", "-c", name], LONG)?.checked()?;
            t!("tool.git.created", branch = name)
        }
        Op::Fetch => {
            repo.allow(false, false, true)?;
            let remotes = repo.remotes()?;
            let tracked = upstream(repo).ok().and_then(|(_, up)| up).map(|(r, _)| r);
            let remote = tracked.as_deref().or_else(|| default_remote(&remotes)).ok_or_else(|| say("tool.git.no_remote"))?;
            fetch(repo, remote)?;
            t!("tool.git.fetched", remote = remote)
        }
        Op::Pull => {
            repo.allow(true, true, true)?;
            let (_, up) = upstream(repo)?;
            let (remote, branch) = up.ok_or_else(|| say("tool.git.no_upstream"))?;
            fetch(repo, &remote)?;
            let there = format!("refs/remotes/{remote}/{branch}");
            if !repo.run(&["rev-parse", "-q", "--verify", &there], QUERY)?.ok {
                return Err(say("tool.git.upstream_gone"));
            }
            if status(repo)?.1.iter().any(|f| f.conflict) {
                return Err(say("tool.git.conflicts"));
            }
            let done = repo.run(&["merge", "-q", "--ff-only", "--no-autostash", "--no-overwrite-ignore", &there], LONG)?;
            if !done.ok {
                return Err(Fail::Say(t!("tool.git.pull_refused", error = done.err())));
            }
            t("tool.git.pulled")
        }
        Op::Push { accepted } => {
            repo.allow(true, true, true)?;
            let (branch, remote, there, new) = push_target(repo)?;
            if programs(repo, true)?.key != *accepted {
                return Err(say("tool.git.changed"));
            }
            // Con la referencia escrita y sin «+», nada de la configuración puede forzar el envío.
            let spec = format!("refs/heads/{branch}:refs/heads/{there}");
            let mut args = vec!["push"];
            if new {
                args.push("--set-upstream");
            }
            args.extend(["--", &remote, &spec]);
            let done = repo.run_hooked(&args, &[(format!("remote.{remote}.mirror"), "false".into())])?;
            if !done.ok {
                let why = done.err();
                let key = if why.contains("[rejected]") { "tool.git.push_rejected" } else { "tool.git.push_failed" };
                return Err(Fail::Say(t!(key, error = why)));
            }
            t!("tool.git.pushed", remote = remote, branch = there)
        }
    })
}

/// Una orden entera: lo que hace y cómo queda el repositorio. Se ejecuta en un hilo.
fn run_op(git: Git, site: &Path, op: &Op, store: Option<&Path>, trash: &dyn Trash) -> Outcome {
    let mut out = Outcome::default();
    let repo = match Repo::open(git, site) {
        Ok(repo) => repo,
        Err(e) => return Outcome { notice: e.text(), bad: true, ..out },
    };
    match perform(&repo, op, store, trash, &mut out) {
        Ok(notice) => out.notice = notice,
        Err(e) => {
            out.notice = e.text();
            out.bad = true;
            // Cortado a mitad, puede quedar el candado del índice.
            let lock = repo.gitdir.join("index.lock");
            if op.writes() && lock.exists() {
                out.notice = format!("{} {}", out.notice, t!("tool.git.lock", file = lock.display()));
            }
        }
    }
    // Aunque se cancele la orden, el estado se vuelve a mirar.
    let repo = Repo { git: Git { cancel: Arc::default(), ..repo.git.clone() }, ..repo };
    match repo.reread().and_then(|repo| snapshot(&repo)) {
        Ok(s) => out.snapshot = Some(s),
        Err(e) => {
            out.notice = e.text();
            out.bad = true;
        }
    }
    out
}

// ---------- La ventana ----------

struct Job {
    run: u64,
    op: Op,
    cancel: Arc<AtomicBool>,
}

#[derive(Default)]
pub(crate) struct State {
    run: u64,
    job: Option<Job>,
    /// El sitio de lo que se enseña (o se está pidiendo).
    site: Option<PathBuf>,
    snapshot: Option<Snapshot>,
    /// Los programas de carpetas aceptados en esta sesión, por su huella.
    accepted: std::collections::HashSet<String>,
    notice: String,
    bad: bool,
    /// Se acaba de confirmar: la página vacía el mensaje.
    committed: bool,
}

impl State {
    fn writing(&self) -> bool {
        self.job.as_ref().is_some_and(|j| j.op.writes())
    }
}

impl App {
    pub(crate) fn git_msg(&mut self, msg: Value) {
        let text = |key: &str| msg[key].as_str().unwrap_or_default().to_string();
        let op = match msg["op"].as_str() {
            Some("ready" | "refresh") => Op::Status,
            Some("diff") => Op::Diff { path: text("path"), staged: msg["staged"] == true },
            Some("stage") => Op::Stage(text("path")),
            Some("stage_site") => Op::StageSite,
            Some("unstage") => Op::Unstage(text("path")),
            Some("discard") => Op::Discard(text("path")),
            Some("commit") => {
                let Some(s) = &self.git.snapshot else { return };
                Op::Commit { message: text("message"), fingerprint: s.fingerprint.clone(), accepted: s.commit_programs.key.clone() }
            }
            Some("switch") => Op::Switch(text("branch")),
            Some("create") => Op::Create(text("branch")),
            Some("fetch") => Op::Fetch,
            Some("pull") => Op::Pull,
            Some("push") => {
                let Some(s) = &self.git.snapshot else { return };
                Op::Push { accepted: s.push_programs.key.clone() }
            }
            Some("cancel") => {
                if let Some(job) = &self.git.job {
                    job.cancel.store(true, Ordering::SeqCst);
                }
                return;
            }
            _ => return,
        };
        if msg["op"] == "ready" && !self.git.writing() {
            self.git.notice.clear();
        }
        // Una orden que escribe no se solapa con nada que escriba.
        if self.git.writing() {
            self.git_push();
            return;
        }
        if op != Op::Status && self.git.site != self.site_root() {
            self.git_start(Op::Status);
            return;
        }
        if op.writes() && !self.git_confirm(&op) {
            return;
        }
        self.git_start(op);
    }

    /// Lo que se pregunta antes de una orden; `false` si no se sigue.
    fn git_confirm(&mut self, op: &Op) -> bool {
        let Some(s) = &self.git.snapshot else { return false };
        let dirty: Vec<String> = self.dirty_tabs().iter().filter_map(|t| self.tab_state(t)).map(|(n, _)| n).collect();
        let text = match op {
            Op::Discard(path) => {
                let Some(f) = s.files.iter().find(|f| f.path == *path) else { return false };
                let key = if f.untracked { "tool.git.ask_trash" } else { "tool.git.ask_discard" };
                let mut text = t!(key, file = path);
                if !dirty.is_empty() {
                    text = format!("{text}\n\n{}", t!("tool.git.ask_unsaved", list = dirty.join("\n")));
                }
                Some(text)
            }
            Op::Switch(_) | Op::Create(_) | Op::Pull if !dirty.is_empty() => Some(t!("tool.git.ask_unsaved", list = dirty.join("\n"))),
            Op::Commit { .. } => {
                let outside: Vec<&str> = s.files.iter().filter(|f| !f.inside && f.staged != '.').map(|f| f.path.as_str()).collect();
                let mut list = outside.iter().take(15).copied().collect::<Vec<_>>().join("\n");
                if outside.len() > 15 {
                    list.push_str("\n…");
                }
                (!outside.is_empty()).then(|| t!("tool.git.ask_outside", count = outside.len(), list = list))
            }
            Op::Push { .. } if s.head.upstream.is_empty() => {
                let names: Vec<String> = s.remotes.iter().map(|(n, _)| n.clone()).collect();
                default_remote(&names).map(|r| t!("tool.git.ask_publish", branch = s.head.branch, remote = r))
            }
            _ => None,
        };
        let none = Programs::default();
        let programs = match op {
            Op::Commit { .. } => &s.commit_programs,
            Op::Push { .. } => &s.push_programs,
            _ => &none,
        }
        .clone();
        let ask = !programs.list.is_empty() && !self.git.accepted.contains(&programs.key);
        if ask && !self.git_ask(t!("tool.git.ask_programs", list = programs.list.join("\n"))) {
            return false;
        }
        if ask {
            self.git.accepted.insert(programs.key);
        }
        text.is_none_or(|text| self.git_ask(text))
    }

    fn git_ask(&self, text: String) -> bool {
        // Con la ventana principal como dueña, como las demás preguntas del programa.
        MessageDialog::new()
            .set_parent(&*self.window)
            .set_level(MessageLevel::Warning)
            .set_title(t("tool.git.title"))
            .set_description(text)
            .set_buttons(MessageButtons::OkCancel)
            .show()
            == MessageDialogResult::Ok
    }

    fn git_start(&mut self, op: Op) {
        // Una consulta en marcha se abandona: su respuesta ya no tiene número.
        if let Some(job) = self.git.job.take() {
            job.cancel.store(true, Ordering::SeqCst);
        }
        let site = self.site_root();
        if self.git.site != site {
            self.git.snapshot = None;
        }
        self.git.site = site.clone();
        self.git.run += 1;
        self.git.committed = false;
        let Some(site) = site else {
            (self.git.notice, self.git.bad, self.git.snapshot) = (t("tool.git.no_site"), true, None);
            self.git_push();
            return;
        };
        let run = self.git.run;
        let cancel = Arc::new(AtomicBool::new(false));
        self.git.job = Some(Job { run, op: op.clone(), cancel: cancel.clone() });
        if op != Op::Status {
            self.git.notice.clear();
        }
        self.git_push();
        let started = self.tool_work(tools::GIT, run, move || {
            let out = match Git::find(Some(&site), cancel) {
                Ok(git) => run_op(git, &site, &op, saving::backup_store().as_deref(), &SystemTrash),
                Err(e) => Outcome { notice: e.text(), bad: true, ..Outcome::default() },
            };
            serde_json::to_value(out).unwrap_or_default()
        });
        if let Err(e) = started {
            self.git.job = None;
            (self.git.notice, self.git.bad) = (t!("status.tool_window_failed", error = e), true);
            self.git_push();
        }
    }

    pub(crate) fn git_done(&mut self, run: u64, msg: Value) {
        if self.git.job.as_ref().is_none_or(|j| j.run != run) {
            return;
        }
        let Some(job) = self.git.job.take() else { return };
        // Aunque ya se mire otro sitio, lo escrito en el disco se revisa.
        if job.op.reloads() {
            self.check_disk(None);
            self.refresh_files();
        }
        if self.git.site != self.site_root() {
            self.git_start(Op::Status);
            return;
        }
        let out: Outcome = serde_json::from_value(msg).unwrap_or_default();
        // Una consulta de estado no borra lo que se dijo de la última orden.
        if job.op != Op::Status || out.bad || self.git.snapshot.is_none() {
            (self.git.notice, self.git.bad) = (out.notice, out.bad);
        }
        self.git.snapshot = out.snapshot;
        self.git.committed = out.committed;
        self.git_push();
        if let Some([left, right]) = out.diff {
            let side = |(title, text)| compare::DiffSide { title, text };
            self.show_diff(side(left), side(right));
        }
    }

    /// Tras cada mensaje: si la ventana está y cambió el sitio, se mira el nuevo.
    pub(crate) fn git_watch(&mut self) {
        let open = self.tools.iter().any(|t| t.name == tools::GIT);
        if open && !self.git.writing() && self.git.site != self.site_root() {
            self.git.notice.clear();
            self.git_start(Op::Status);
        }
    }

    /// Se guardó algo: el estado cambió.
    pub(crate) fn git_saved(&mut self) {
        if self.tools.iter().any(|t| t.name == tools::GIT) && self.git.job.is_none() {
            self.git_start(Op::Status);
        }
    }

    fn git_push(&mut self) {
        let busy = self.git.job.as_ref().map(|j| if j.op.writes() { "write" } else { "read" });
        let state = json!({
            "notice": self.git.notice, "bad": self.git.bad, "busy": busy.unwrap_or(""),
            "repo": self.git.snapshot, "committed": std::mem::take(&mut self.git.committed),
        });
        self.push_tool(tools::GIT, &state);
    }
}

#[cfg(test)]
mod tests;
