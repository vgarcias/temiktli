//! Con repositorios temporales, su propia configuración global y un remoto en una carpeta.

use super::*;
use std::fs;

struct Lab {
    dir: PathBuf,
    git: Git,
}

/// La papelera de las pruebas: una carpeta, o un fallo.
struct Bin(Option<PathBuf>);

impl Trash for Bin {
    fn send(&self, abs: &Path) -> Result<(), String> {
        let dir = self.0.as_ref().ok_or("sin papelera")?;
        fs::rename(abs, dir.join(abs.file_name().unwrap())).map_err(|e| e.to_string())
    }
}

impl Lab {
    fn new(name: &str) -> Lab {
        let dir = std::env::temp_dir().join(format!("temiktli-test-git-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("bin")).unwrap();
        fs::write(dir.join("gitconfig"), "[user]\n\tname = Prueba\n\temail = prueba@example.invalid\n[init]\n\tdefaultBranch = main\n[core]\n\tautocrlf = false\n").unwrap();
        let mut git = Git::find(None, Arc::default()).expect("hace falta git");
        let set = |k: &str, v: OsString| (k.to_string(), v);
        git.env = vec![
            set("GIT_CONFIG_GLOBAL", dir.join("gitconfig").into()),
            set("GIT_CONFIG_NOSYSTEM", "1".into()),
            set("GIT_CEILING_DIRECTORIES", std::env::temp_dir().into()),
        ];
        Lab { dir, git }
    }

    fn sh(&self, at: &Path, args: &[&str]) -> String {
        let out = self.git.run(at, &[], args, QUERY).unwrap_or_else(|e| panic!("{e:?}"));
        assert!(out.ok, "{args:?}: {}", out.err());
        out.out()
    }

    /// Un repositorio con `index.html` confirmado.
    fn repo(&self, name: &str) -> PathBuf {
        let at = self.dir.join(name);
        fs::create_dir_all(&at).unwrap();
        self.sh(&at, &["init", "-q"]);
        fs::write(at.join("index.html"), "uno\n").unwrap();
        self.sh(&at, &["add", "-A"]);
        self.sh(&at, &["commit", "-q", "-m", "inicio"]);
        at
    }

    fn op(&self, site: &Path, op: Op) -> Outcome {
        let store = self.dir.join("copias");
        run_op(self.git.clone(), site, &op, Some(&store), &Bin(Some(self.dir.join("bin"))))
    }

    fn ok(&self, site: &Path, op: Op) -> Snapshot {
        let out = self.op(site, op.clone());
        assert!(!out.bad, "{op:?}: {}", out.notice);
        out.snapshot.unwrap()
    }

    fn bad(&self, site: &Path, op: Op) -> String {
        let out = self.op(site, op.clone());
        assert!(out.bad, "{op:?}: {}", out.notice);
        out.notice
    }

    fn commit(&self, site: &Path, message: &str) -> Outcome {
        let fingerprint = self.ok(site, Op::Status).fingerprint;
        self.op(site, Op::Commit { message: message.into(), fingerprint })
    }

    fn log(&self, at: &Path) -> String {
        self.sh(at, &["log", "--format=%s"])
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn file<'a>(s: &'a Snapshot, path: &str) -> &'a Entry {
    s.files.iter().find(|f| f.path == path).unwrap_or_else(|| panic!("falta {path}: {:?}", s.files))
}

/// Una orden que deja una marca si algo la ejecuta.
fn mark(marker: &Path) -> String {
    format!("echo x >> '{}'", marker.display().to_string().replace('\\', "/"))
}

#[test]
fn credentials_are_taken_out_of_urls() {
    assert_eq!(scrub("https://ana:s3cr3to@host.tld/r.git"), "https://host.tld/r.git");
    assert_eq!(scrub("error: 'https://ghp_tok@h/x' y http://u:p@h:8/?a=1"), "error: 'https://h/x' y http://h:8/?a=1");
    assert_eq!(scrub("https://u:p@ss@host/r"), "https://host/r");
    assert_eq!(scrub("ssh://git:clave@host/r git@host:r.git"), "ssh://git@host/r git@host:r.git");
    assert_eq!(scrub("sin url"), "sin url");
}

#[test]
fn git_is_taken_from_the_path_never_from_the_site_or_a_relative_entry() {
    let lab = Lab::new("path");
    let (site, tools) = (lab.dir.join("sitio"), lab.dir.join("programas"));
    let exe = if cfg!(windows) { "git.exe" } else { "git" };
    for dir in [&site, &site.join("bin"), &tools] {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(exe), "").unwrap();
    }
    let path = std::env::join_paths([PathBuf::from("."), PathBuf::from("sitio"), site.clone(), site.join("bin"), tools.clone()]).unwrap();
    assert_eq!(find_program("git", &path, Some(&site)), Some(tools.join(exe)));
}

/// Mirar un repositorio ajeno (estado y diferencias) no ejecuta nada de lo que trae.
#[test]
fn looking_at_a_hostile_repository_runs_nothing_of_it() {
    let lab = Lab::new("hostil");
    let at = lab.repo("r");
    let marker = lab.dir.join("ejecutado");
    fs::write(at.join(".gitattributes"), "*.html filter=malo diff=malo\n*.txt filter=a=b\n").unwrap();
    fs::write(at.join("nota.txt"), "a\n").unwrap();
    lab.sh(&at, &["add", "-A"]);
    lab.sh(&at, &["commit", "-q", "-m", "atributos"]);
    let cmd = mark(&marker);
    let hooks = at.join(".git/hooks");
    fs::create_dir_all(&hooks).unwrap();
    for hook in ["post-index-change", "post-checkout", "pre-commit"] {
        fs::write(hooks.join(hook), format!("#!/bin/sh\n{cmd}\n")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::PermissionsExt::set_mode(&mut fs::metadata(hooks.join(hook)).unwrap().permissions(), 0o755);
    }
    let script = at.join(".git/monitor.sh");
    fs::write(&script, format!("#!/bin/sh\n{cmd}\n")).unwrap();
    let extra = lab.dir.join("incluido");
    fs::write(&extra, format!("[filter \"a=b\"]\n\tclean = \"{cmd}; cat\"\n")).unwrap();
    let include = extra.display().to_string().replace('\\', "/");
    for (key, value) in [
        ("core.fsmonitor", script.display().to_string().replace('\\', "/")),
        ("filter.malo.clean", format!("{cmd}; cat")),
        ("filter.malo.smudge", format!("{cmd}; cat")),
        ("filter.malo.required", "true".into()),
        ("diff.external", cmd.clone()),
        ("diff.malo.command", cmd.clone()),
        ("diff.malo.textconv", cmd.clone()),
        ("log.showSignature", "true".into()),
        ("gpg.program", cmd.clone()),
        ("include.path", include),
        ("hook.h.command", cmd.clone()),
        ("hook.h.event", "post-index-change".into()),
    ] {
        lab.sh(&at, &["config", key, &value]);
    }
    let _ = fs::remove_file(&marker);
    // Mismo tamaño y otra fecha: obliga a releer el contenido.
    fs::write(at.join("index.html"), "dos\n").unwrap();
    fs::write(at.join("nota.txt"), "b\n").unwrap();
    let s = lab.ok(&at, Op::Status);
    assert_eq!((file(&s, "index.html").work, file(&s, "nota.txt").work), ('M', 'M'));
    assert!(s.own.iter().any(|k| k == "filter.malo.clean") && s.own.iter().any(|k| k == "filter.a=b.clean"), "{:?}", s.own);
    let shown = lab.op(&at, Op::Diff { path: "index.html".into(), staged: false }).diff.unwrap();
    assert_eq!((shown[0].1.as_str(), shown[1].1.as_str()), ("uno\n", "dos\n"));
    assert!(!marker.exists(), "se ejecutó: {:?}", fs::read_to_string(&marker));
    // Y escribir se niega: ni se ejecutan ni se saltan.
    for op in [Op::Stage("index.html".into()), Op::StageSite, Op::Discard("index.html".into()), Op::Create("x".into()), Op::Pull] {
        assert!(lab.bad(&at, op).contains("filter.malo.clean"));
    }
    assert!(!marker.exists() && fs::read_to_string(at.join("index.html")).unwrap() == "dos\n");
}

/// `git-lfs` lanza las extensiones que ponga el repositorio: con ellas su filtro se apaga.
#[test]
fn lfs_programs_of_the_repository_turn_the_filter_off() {
    let set = |scope: &str, key: &str, value: &str| Setting { scope: scope.into(), key: key.into(), value: value.into() };
    let config = [set("global", "filter.lfs.clean", "git-lfs clean -- %f"), set("local", "lfs.extension.x.clean", "malo")];
    assert!(neutralize(&config).contains(&("filter.lfs.clean".to_string(), String::new())));
    assert_eq!(own_commands(&config).content, vec!["lfs.extension.x.clean"]);
    assert!(neutralize(&config[..1]).is_empty());
}

#[test]
fn network_commands_of_the_repository_are_refused() {
    let lab = Lab::new("red");
    let at = lab.repo("r");
    lab.sh(&at, &["remote", "add", "origin", "https://ana:s3cr3to@127.0.0.1:9/r.git"]);
    lab.sh(&at, &["config", "core.sshCommand", "malo"]);
    lab.sh(&at, &["config", "credential.helper", "!malo"]);
    let s = lab.ok(&at, Op::Status);
    assert_eq!(s.remotes, vec![("origin".to_string(), "https://127.0.0.1:9/r.git".to_string())]);
    for op in [Op::Fetch, Op::Push] {
        let why = lab.bad(&at, op);
        assert!(why.contains("core.sshcommand") && why.contains("credential.helper"), "{why}");
    }
    lab.sh(&at, &["config", "--unset", "core.sshCommand"]);
    lab.sh(&at, &["config", "credential.helper", ""]);
    // Sin servidor: falla, sin quedarse preguntando y sin enseñar la contraseña.
    let why = lab.bad(&at, Op::Fetch);
    assert!(!why.contains("s3cr3to"), "{why}");
}

#[test]
fn files_are_staged_diffed_and_committed_as_seen() {
    let lab = Lab::new("commit");
    let at = lab.repo("r");
    // Nombres que parecen opciones o patrones son solo nombres.
    for name in ["-A.txt", "[a].txt", "a b.txt", "año.html"] {
        fs::write(at.join(name), name).unwrap();
    }
    fs::write(at.join("a.txt"), "no la toques").unwrap();
    let s = lab.ok(&at, Op::Status);
    assert_eq!(s.files.len(), 5);
    assert_eq!((s.head.branch.as_str(), s.log[0][3].as_str()), ("main", "inicio"));
    let s = lab.ok(&at, Op::Stage("[a].txt".into()));
    assert_eq!((file(&s, "[a].txt").staged, file(&s, "a.txt").staged), ('A', '.'));
    for name in ["-A.txt", "año.html"] {
        lab.ok(&at, Op::Stage(name.into()));
    }
    let s = lab.ok(&at, Op::Unstage("-A.txt".into()));
    assert!(file(&s, "-A.txt").untracked);
    let diff = lab.op(&at, Op::Diff { path: "año.html".into(), staged: true }).diff.unwrap();
    assert_eq!((diff[0].1.as_str(), diff[1].1.as_str()), ("", "año.html"));
    // Una ruta que no está en la lista no vale.
    lab.bad(&at, Op::Stage("../fuera".into()));
    lab.bad(&at, Op::Diff { path: ".git/config".into(), staged: false });
    // Cambió lo preparado después de verlo: no se confirma.
    let fingerprint = lab.ok(&at, Op::Status).fingerprint;
    lab.sh(&at, &["add", "--", "a b.txt"]);
    let why = lab.bad(&at, Op::Commit { message: "m".into(), fingerprint });
    assert_eq!(why, t("tool.git.index_changed"));
    assert!(lab.commit(&at, "  ").bad);
    let done = lab.commit(&at, "-m segundo\n\ncuerpo");
    assert!(done.committed && !done.bad, "{}", done.notice);
    assert_eq!(lab.log(&at), "-m segundo\ninicio\n");
    assert!(lab.commit(&at, "vacío").bad);
}

#[test]
fn what_is_outside_the_site_is_told_apart_and_not_staged_for_it() {
    let lab = Lab::new("subcarpeta");
    let at = lab.repo("r");
    let site = at.join("web");
    fs::create_dir_all(&site).unwrap();
    fs::write(site.join("p.html"), "p").unwrap();
    fs::write(at.join("secreto.txt"), "s").unwrap();
    let s = lab.ok(&site, Op::Status);
    assert_eq!(s.prefix, "web/");
    assert!(file(&s, "web/p.html").inside && !file(&s, "secreto.txt").inside);
    let s = lab.ok(&site, Op::StageSite);
    assert_eq!((file(&s, "web/p.html").staged, file(&s, "secreto.txt").staged), ('A', '.'));
}

#[test]
fn discarding_keeps_a_copy_and_refuses_without_it() {
    let lab = Lab::new("descartar");
    let at = lab.repo("r");
    fs::write(at.join("index.html"), "mis cambios\n").unwrap();
    fs::write(at.join("nuevo.txt"), "nuevo").unwrap();
    let discard = |path: &str| Op::Discard(path.to_string());
    // Sin dónde copiar (o sin papelera), no se toca nada.
    let no_store = run_op(lab.git.clone(), &at, &discard("index.html"), None, &Bin(None));
    let no_bin = run_op(lab.git.clone(), &at, &discard("nuevo.txt"), None, &Bin(None));
    assert!(no_store.bad && no_bin.bad);
    assert_eq!(fs::read_to_string(at.join("index.html")).unwrap(), "mis cambios\n");
    assert!(at.join("nuevo.txt").exists());
    let done = lab.op(&at, discard("index.html"));
    assert!(!done.bad, "{}", done.notice);
    assert_eq!(fs::read_to_string(at.join("index.html")).unwrap(), "uno\n");
    let copies = fs::read_dir(lab.dir.join("copias/git")).unwrap().next().unwrap().unwrap().path();
    assert_eq!(fs::read_to_string(copies.join("index.html")).unwrap(), "mis cambios\n");
    lab.ok(&at, discard("nuevo.txt"));
    assert_eq!(fs::read_to_string(lab.dir.join("bin/nuevo.txt")).unwrap(), "nuevo");
    // Borrado: se recupera. Lo preparado se conserva.
    fs::write(at.join("index.html"), "preparado\n").unwrap();
    lab.ok(&at, Op::Stage("index.html".into()));
    fs::remove_file(at.join("index.html")).unwrap();
    let s = lab.ok(&at, discard("index.html"));
    assert_eq!(fs::read_to_string(at.join("index.html")).unwrap(), "preparado\n");
    assert_eq!(file(&s, "index.html").staged, 'M');
    lab.bad(&at, discard("index.html"));
}

#[test]
fn branches_change_only_when_git_can_keep_the_changes() {
    let lab = Lab::new("ramas");
    let at = lab.repo("r");
    let s = lab.ok(&at, Op::Create("otra".into()));
    assert_eq!((s.head.branch.as_str(), s.branches.len()), ("otra", 2));
    for bad in ["-f", "--orphan", "a b", "a..b", "HEAD", ""] {
        assert_eq!(lab.bad(&at, Op::Create(bad.into())), t("tool.git.bad_branch"), "{bad}");
    }
    fs::write(at.join("index.html"), "en otra\n").unwrap();
    lab.ok(&at, Op::Stage("index.html".into()));
    assert!(!lab.commit(&at, "cambio").bad);
    lab.ok(&at, Op::Switch("main".into()));
    fs::write(at.join("index.html"), "sin guardar en git\n").unwrap();
    assert!(lab.bad(&at, Op::Switch("otra".into())).contains("index.html"));
    assert_eq!(fs::read_to_string(at.join("index.html")).unwrap(), "sin guardar en git\n");
    lab.bad(&at, Op::Switch("no-existe".into()));
}

#[test]
fn fetch_pull_and_push_never_force() {
    let lab = Lab::new("remoto");
    let bare = lab.dir.join("remoto.git");
    fs::create_dir_all(&bare).unwrap();
    lab.sh(&bare, &["init", "-q", "--bare"]);
    let a = lab.repo("a");
    lab.sh(&a, &["remote", "add", "origin", &bare.display().to_string()]);
    assert_eq!(lab.bad(&a, Op::Pull), t("tool.git.no_upstream"));
    let s = lab.ok(&a, Op::Push);
    assert_eq!((s.head.upstream.as_str(), s.head.ahead), ("origin/main", 0));
    let b = lab.dir.join("b");
    lab.sh(&lab.dir, &["clone", "-q", &bare.display().to_string(), "b"]);
    fs::write(b.join("index.html"), "de b\n").unwrap();
    lab.ok(&b, Op::Stage("index.html".into()));
    assert!(!lab.commit(&b, "de b").bad);
    lab.ok(&b, Op::Push);
    // Lo que la configuración pida para forzar o para pisar ramas locales no se usa.
    lab.sh(&a, &["config", "remote.origin.push", "+refs/heads/main:refs/heads/main"]);
    lab.sh(&a, &["config", "remote.origin.fetch", "+refs/heads/*:refs/heads/*"]);
    let s = lab.ok(&a, Op::Fetch);
    assert_eq!(s.head.branch, "main");
    assert_eq!(lab.log(&a), "inicio\n");
    fs::write(a.join("a.txt"), "de a").unwrap();
    lab.ok(&a, Op::Stage("a.txt".into()));
    assert!(!lab.commit(&a, "de a").bad);
    assert!(lab.bad(&a, Op::Push).starts_with(t!("tool.git.push_rejected", error = "").trim_end()));
    assert_eq!(lab.log(&bare), "de b\ninicio\n");
    // Se separaron: solo avance rápido.
    lab.bad(&a, Op::Pull);
    assert_eq!(lab.log(&a), "de a\ninicio\n");
    lab.sh(&a, &["reset", "-q", "--hard", "HEAD~1"]);
    lab.ok(&a, Op::Pull);
    assert_eq!(fs::read_to_string(a.join("index.html")).unwrap(), "de b\n");
}

#[test]
fn hooks_of_commit_run_and_their_failure_is_told() {
    let lab = Lab::new("hooks");
    let at = lab.repo("r");
    let hook = at.join(".git/hooks/pre-commit");
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    fs::write(&hook, "#!/bin/sh\necho 'no pasa' >&2\nexit 1\n").unwrap();
    #[cfg(unix)]
    fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    fs::write(at.join("x"), "x").unwrap();
    lab.ok(&at, Op::Stage("x".into()));
    let done = lab.commit(&at, "m");
    assert!(done.bad && done.notice.contains("no pasa"), "{}", done.notice);
}

#[test]
fn no_repository_conflicts_and_identity_are_explained() {
    let lab = Lab::new("explica");
    let plain = lab.dir.join("nada");
    fs::create_dir_all(&plain).unwrap();
    let out = lab.op(&plain, Op::Status);
    assert_eq!((out.notice, out.snapshot.is_none()), (t("tool.git.no_repo"), true));
    let at = lab.repo("r");
    lab.sh(&at, &["switch", "-q", "-c", "otra"]);
    fs::write(at.join("index.html"), "otra\n").unwrap();
    lab.sh(&at, &["commit", "-q", "-am", "otra"]);
    lab.sh(&at, &["switch", "-q", "main"]);
    fs::write(at.join("index.html"), "main\n").unwrap();
    lab.sh(&at, &["commit", "-q", "-am", "main"]);
    assert!(!lab.git.run(&at, &[], &["merge", "-q", "otra"], QUERY).unwrap().ok);
    let s = lab.ok(&at, Op::Status);
    assert!(s.merging && file(&s, "index.html").conflict);
    assert_eq!(lab.commit(&at, "m").notice, t("tool.git.conflicts"));
    lab.bad(&at, Op::Discard("index.html".into()));
    fs::write(lab.dir.join("gitconfig"), "[user]\n\tuseConfigOnly = true\n").unwrap();
    let other = lab.dir.join("sin-identidad");
    fs::create_dir_all(&other).unwrap();
    lab.sh(&other, &["init", "-q"]);
    fs::write(other.join("x"), "x").unwrap();
    lab.ok(&other, Op::Stage("x".into()));
    assert_eq!(lab.commit(&other, "m").notice, t("tool.git.no_identity"));
}

/// Cancelar mata también a lo que Git lanzó.
#[test]
fn cancelling_kills_the_whole_tree() {
    let lab = Lab::new("cancelar");
    let at = lab.repo("r");
    let marker = lab.dir.join("tarde");
    lab.sh(&at, &["config", "alias.lento", &format!("!sleep 4; {}", mark(&marker))]);
    let cancel = lab.git.cancel.clone();
    let stopper = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1500));
        cancel.store(true, Ordering::SeqCst);
    });
    let started = Instant::now();
    assert!(matches!(lab.git.run(&at, &[], &["lento"], LONG), Err(Fail::Cancelled)));
    assert!(started.elapsed() < Duration::from_secs(3));
    stopper.join().unwrap();
    std::thread::sleep(Duration::from_secs(4));
    assert!(!marker.exists(), "quedó un proceso vivo");
}

/// Lo que piden la página y el programa existe en el catálogo.
#[test]
fn every_text_of_the_window_is_in_the_catalog() {
    let sources = [include_str!("../git.rs"), include_str!("../../assets/tool-git.html")];
    let keys: Vec<&str> = sources.iter().flat_map(|s| s.split(['"', '\''])).filter(|s| s.starts_with("tool.git.") && !s.ends_with(['.', '_']) && !s.contains(' ')).collect();
    assert!(keys.len() > 50, "{}", keys.len());
    for key in keys {
        assert_ne!(t(key), format!("[{key}]"), "{key}");
    }
}
