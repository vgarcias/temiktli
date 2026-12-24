use super::*;

/// Un sitio temporal con esos archivos; devuelve su ruta real.
fn site(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("temiktli-sass-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sitio")).unwrap();
    for (rel, bytes) in files {
        let path = dir.join("sitio").join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    real(&dir.join("sitio")).unwrap()
}

fn code(c: &Compiled) -> &str {
    c.error.as_ref().map_or("", |f| &f.code)
}

#[test]
fn compiles_scss_and_sass_and_an_error_says_file_and_line() {
    let root = site(
        "basic",
        &[
            ("a.scss", b"$c: red;\n.a { .b { color: $c; } }\n"),
            ("b.sass", b"$c: blue\n.a\n  color: $c\n"),
            ("bad.scss", b"@import 'p';\n"),
            ("_p.scss", b".a {\n  color: $nope;\n}\n"),
        ],
    );
    assert_eq!(compile_sass(&root, &root.join("a.scss")).css.unwrap(), ".a .b {\n  color: red;\n}\n");
    assert_eq!(compile_sass(&root, &root.join("b.sass")).css.unwrap(), ".a {\n  color: blue;\n}\n");
    let bad = compile_sass(&root, &root.join("bad.scss"));
    let f = bad.error.unwrap();
    assert_eq!((f.code.as_str(), f.file.clone(), f.line), ("compile", root.join("_p.scss"), 2), "{f:?}");
    assert!(bad.css.is_none() && bad.reads.contains(&root.join("_p.scss")));
}

#[test]
fn nothing_outside_the_site_is_read() {
    let root = site("outside", &[("x.scss", b"")]);
    let secret = root.parent().unwrap().join("secret.scss");
    std::fs::write(&secret, ".secret { a: b }").unwrap();
    let absolute = secret.to_string_lossy().replace('\\', "/");
    for import in ["../secret", "../secret.scss", &absolute] {
        for rule in ["@import", "@use", "@forward"] {
            std::fs::write(root.join("x.scss"), format!("{rule} '{import}';\n")).unwrap();
            let c = compile_sass(&root, &root.join("x.scss"));
            assert!(c.css.is_none() && !c.reads.contains(&secret), "{rule} {import}: {c:?}");
            assert_eq!(code(&c), "outside", "{rule} {import}: {c:?}");
        }
    }
    // Por un enlace simbólico (donde el sistema deje crearlo).
    #[cfg(unix)]
    let linked = std::os::unix::fs::symlink(&secret, root.join("_l.scss")).is_ok();
    #[cfg(windows)]
    let linked = std::os::windows::fs::symlink_file(&secret, root.join("_l.scss")).is_ok();
    if linked {
        std::fs::write(root.join("x.scss"), "@import 'l';\n").unwrap();
        let c = compile_sass(&root, &root.join("x.scss"));
        assert!(c.css.is_none() && code(&c) == "outside", "{c:?}");
    }
}

#[test]
fn circular_imports_are_an_error() {
    let root = site("cycle", &[("a.scss", b"@import 'b';\n"), ("_b.scss", b"@import 'c';\n"), ("_c.scss", b"@import 'b';\n"), ("u.scss", b"@use 'v';\n"), ("_v.scss", b"@use 'w';\n"), ("_w.scss", b"@use 'v';\n")]);
    for sheet in ["a.scss", "u.scss"] {
        assert_eq!(code(&compile_sass(&root, &root.join(sheet))), "compile", "{sheet}");
    }
}

#[test]
fn a_windows_1252_sheet_compiles() {
    let root = site("latin", &[("a.scss", b"@import 'p';\n"), ("_p.scss", b".a { content: '\xf1'; }\n")]);
    let c = compile_sass(&root, &root.join("a.scss"));
    assert!(c.css.as_deref().is_some_and(|css| css.contains('\u{f1}')), "{c:?}");
}

#[test]
fn a_partial_rebuilds_the_sheets_that_use_it_through_other_partials() {
    let root = site(
        "partial",
        &[
            ("css/a.scss", b"@import 'mid';\n"),
            ("css/_mid.scss", b"@use 'low';\n"),
            ("css/_low.scss", b".low { a: b }\n"),
            ("b.sass", b"@import 'css/low'\n"),
            ("c.scss", b".c { a: b }\n"),
            ("d.less", b".d { a: b }\n"),
        ],
    );
    let compile = |p: &Path| compile_sass(&root, p);
    let got = targets(&root, &root.join("css").join("_low.scss"), &compile);
    let mut names: Vec<String> = got.iter().map(|t| shown(&root, &t.css)).collect();
    names.sort();
    assert_eq!(names, ["b.css", "css/a.css"]);
    // Una hoja que no es parcial solo se compila a sí misma.
    let own = targets(&root, &root.join("c.scss"), &compile);
    assert_eq!((own.len(), own[0].css.clone()), (1, root.join("c.css")));
}

/// Una hoja colgada que no usa el parcial no lo retrasa: ni se compila.
#[test]
fn saving_a_partial_leaves_unrelated_sheets_alone() {
    let root = site(
        "unrelated",
        &[
            ("a.scss", b"@use 'sub/mid';\n"),
            ("sub/_mid.scss", b"@forward \"../p\";\n"),
            ("_p.scss", b".p { a: b }\n"),
            ("e.sass", b"@import p\n"),
            ("f.scss", b"@use 'sass:meta';\n@include meta.load-css('p');\n"),
            ("loop.scss", b"@while true {}\n.p { a: b }\n"),
            ("other.scss", b"@import 'ap', 'p-2';\n"),
            ("g.scss", b"@use 'kit';\n"),
            ("kit/_index.scss", b".k { a: b }\n"),
        ],
    );
    let tried = std::cell::RefCell::new(Vec::new());
    let compile = |p: &Path| {
        tried.borrow_mut().push(shown(&root, p));
        if p.ends_with("loop.scss") { Compiled::default() } else { compile_sass(&root, p) }
    };
    let run = |saved: PathBuf| {
        tried.borrow_mut().clear();
        targets(&root, &saved, &compile);
        let mut names = tried.borrow().clone();
        names.sort();
        names
    };
    assert_eq!(run(root.join("_p.scss")), ["a.scss", "e.sass", "f.scss"]);
    assert_eq!(run(root.join("kit").join("_index.scss")), ["g.scss"]);
}

#[test]
fn two_sheets_for_the_same_css_write_none() {
    let root = site("conflict", &[("a.scss", b".a { x: y }\n"), ("a.sass", b".b\n  x: y\n")]);
    let got = targets(&root, &root.join("a.scss"), &|p| compile_sass(&root, p));
    assert!(got[0].compiled.css.is_none());
    assert_eq!(code(&got[0].compiled), "conflict");
    assert_eq!(got[0].compiled.error.as_ref().unwrap().detail, "a.scss, a.sass");
}

#[test]
fn the_last_save_wins() {
    let mut s = State::default();
    let css = Path::new("/s/a.css");
    let old = s.start(Path::new("/s/a.scss"));
    let new = s.start(Path::new("/s/a.scss"));
    assert!(!s.accept(css, old), "la vieja llega antes de la nueva: tampoco escribe");
    assert!(s.accept(css, new));
    assert!(!s.accept(css, old));
    // Con un parcial no se sabe de antemano: vale la más nueva de las que llegan.
    let p1 = s.start(Path::new("/s/_p.scss"));
    let p2 = s.start(Path::new("/s/_p.scss"));
    let other = Path::new("/s/b.css");
    assert!(s.accept(other, p2) && !s.accept(other, p1));
}

/// Ningún CSS escrito a mano se pierde.
#[test]
fn a_css_that_temiktli_did_not_write_is_not_overwritten_without_asking() {
    let root = site("own", &[("a.css", b"/* a mano */\n")]);
    let data = root.parent().unwrap().join("datos");
    let ledger = Ledger::new(Some(data.join("sass.json")));
    let store = data.join("backups");
    let css = root.join("a.css");
    let write = |bytes: &[u8], ask: bool| write_css(&root, &css, bytes, &ledger, Some(&store), ask).unwrap();
    let kept = || {
        fn walk(dir: &Path, out: &mut Vec<Vec<u8>>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                if e.path().is_dir() { walk(&e.path(), out) } else { out.push(std::fs::read(e.path()).unwrap()) }
            }
        }
        let mut out = Vec::new();
        walk(&store, &mut out);
        out
    };
    assert_eq!(write(b"uno\n", false), Written::Foreign);
    assert_eq!(std::fs::read(&css).unwrap(), b"/* a mano */\n");
    assert_eq!(write(b"uno\n", true), Written::Done);
    assert!(kept().contains(&b"/* a mano */\n".to_vec()));
    // Lo que escribió Temiktli se rehace sin preguntar.
    assert_eq!(write(b"dos\n", false), Written::Done);
    assert_eq!(write(b"dos\n", false), Written::Same);
    // Tocado a mano después: se pregunta otra vez, y esa versión también se conserva.
    std::fs::write(&css, "dos\n/* mio */\n").unwrap();
    assert_eq!(write(b"tres\n", false), Written::Foreign);
    assert_eq!(write(b"tres\n", true), Written::Done);
    assert!(kept().contains(&b"dos\n/* mio */\n".to_vec()) && kept().contains(&b"/* a mano */\n".to_vec()));
    // Uno nuevo se escribe sin más.
    assert_eq!(write_css(&root, &root.join("n.css"), b"x", &ledger, Some(&store), false).unwrap(), Written::Done);
    // Y uno que es un enlace a fuera del sitio, no.
    let out = root.parent().unwrap().join("fuera.css");
    std::fs::write(&out, "fuera").unwrap();
    #[cfg(unix)]
    let linked = std::os::unix::fs::symlink(&out, root.join("l.css")).is_ok();
    #[cfg(windows)]
    let linked = std::os::windows::fs::symlink_file(&out, root.join("l.css")).is_ok();
    if linked {
        assert!(write_css(&root, &root.join("l.css"), b"x", &ledger, Some(&store), true).is_err());
        assert_eq!(std::fs::read(&out).unwrap(), b"fuera");
    }
}

#[test]
fn a_program_that_does_not_end_is_killed() {
    let mut cmd = Command::new(if cfg!(windows) { "ping" } else { "sleep" });
    cmd.args(if cfg!(windows) { &["-n", "30", "127.0.0.1"][..] } else { &["30"][..] });
    let start = std::time::Instant::now();
    assert!(matches!(run_program(cmd, None, Duration::from_millis(200)), Err(RunError::Timeout)));
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[test]
fn less_imports_are_followed_and_nothing_outside_or_executable_is_let_through() {
    let root = site(
        "scan",
        &[
            ("a.less", b"// @import '../comentado';\n/* @plugin 'x'; */\n@import 'mid';\n@import url(\"http://x.test/f.css\");\n@import (css) '../../t';\na { b: url(//cdn.test/i.png); }\n"),
            ("mid.less", b"@import (reference) 'sub/_low.less';\n"),
            ("sub/_low.less", b".l { i: data-uri('image/png', 'i.png'); }\n"),
            ("sub/i.png", b"png"),
        ],
    );
    let ok = scan_less(&root, &root.join("a.less"));
    assert_eq!(ok.error, None);
    assert_eq!(ok.reads, [root.join("a.less"), root.join("mid.less"), root.join("sub").join("_low.less")]);
    std::fs::write(root.parent().unwrap().join("secret.less"), "@s: 1;").unwrap();
    for (text, want) in [
        ("@import '../secret';", "outside"),
        ("@IMPORT (inline) url(../secret.less);", "outside"),
        ("@import (less) '../secret.css';", "outside"),
        ("a { b: url(//x.test/y) } @import '../secret';", "outside"),
        ("a { color: red//*\n }\n@import '../secret';\n// */", "outside"),
        ("@u: 'http://x'; @import '../secret';", "outside"),
        ("@import 'http://x.test/a.less';", "outside"),
        ("@import '@{dir}/a';", "dynamic"),
        ("@import @name;", "dynamic"),
        ("a { b: data-uri('../secret.less'); }", "outside"),
        ("a { b: Image-Size(@f); }", "dynamic"),
        ("@import 'bootstrap/less/mixins';", "missing"),
        ("@plugin 'mine';", "plugin"),
    ] {
        std::fs::write(root.join("x.less"), text).unwrap();
        assert_eq!(code(&scan_less(&root, &root.join("x.less"))), want, "{text}");
    }
}

#[test]
fn lessc_is_found_and_npm_shims_run_node_without_an_interpreter() {
    let root = site("find", &[("bin/node_modules/less/bin/lessc", b""), ("bin/node.exe", b""), ("bin/lessc.cmd", b""), ("bin/lessc", b""), ("otro/x", b"")]);
    let path = std::env::join_paths([Path::new("relativa"), &root.join("otro"), &root.join("bin")]).unwrap();
    let got = find_lessc(&path).unwrap();
    if cfg!(windows) {
        assert_eq!(got.program, root.join("bin").join("node.exe"));
        assert_eq!(got.args, [root.join("bin").join("node_modules").join("less").join("bin").join("lessc").into_os_string()]);
    } else {
        assert_eq!(got.program, root.join("bin").join("lessc"));
    }
    assert_eq!(find_lessc(&std::env::join_paths([root.join("otro")]).unwrap()), None);
}

/// Un `lessc` de mentira: devuelve lo que le llega o falla como el de verdad.
fn fake_lessc(dir: &Path, fail: bool) -> Lessc {
    std::fs::create_dir_all(dir).unwrap();
    if cfg!(windows) {
        let path = dir.join("lessc.cmd");
        let body = if fail { "@echo ParseError: Unrecognised input in - on line 2, column 1: 1>&2\r\n@exit /b 1\r\n" } else { "@findstr \"^\"\r\n" };
        std::fs::write(&path, body).unwrap();
        Lessc { program: path, args: Vec::new() }
    } else {
        let script = if fail { "echo 'ParseError: Unrecognised input in - on line 2, column 1:' >&2; exit 1" } else { "cat" };
        Lessc { program: "/bin/sh".into(), args: vec!["-c".into(), script.into(), "lessc".into()] }
    }
}

#[test]
fn lessc_gets_the_sheet_on_stdin_whatever_its_name() {
    let root = site("run", &[("a & b (1) %PATH%/x ^ ; y.less", b".a { b: c; }\n")]);
    let entry = root.join("a & b (1) %PATH%").join("x ^ ; y.less");
    let ten = Duration::from_secs(10);
    let good = fake_lessc(&root.parent().unwrap().join("bin & co"), false);
    let c = run_lessc(Some(&good), &root, &entry, ten);
    assert_eq!(c.css.as_deref().map(str::trim_end), Some(".a { b: c; }"), "{c:?}");
    let bad = fake_lessc(&root.parent().unwrap().join("mal"), true);
    let f = run_lessc(Some(&bad), &root, &entry, ten).error.unwrap();
    assert_eq!((f.code.as_str(), f.file, f.line, f.detail.as_str()), ("compile", entry.clone(), 2, "ParseError: Unrecognised input"));
    assert_eq!(code(&run_lessc(None, &root, &entry, ten)), "no_lessc");
}

#[test]
fn leaving_waits_for_what_is_compiling_but_only_once() {
    let mut s = State::default();
    assert!(!s.hold_exit(), "nada en marcha: se sale");
    s.active = 1;
    assert!(s.hold_exit());
    assert!(!s.take_exit(), "aún compila");
    assert!(!s.hold_exit(), "pedirlo otra vez sale ya");
    assert!(s.hold_exit());
    s.active = 0;
    assert!(s.take_exit() && !s.take_exit());
}
