//! Pruebas que activan un idioma distinto del inglés. Van en su propio binario porque el idioma
//! activo es global: en las pruebas unitarias del núcleo nada lo cambia, y las que leen textos en
//! inglés no corren el riesgo de ver otro. Aquí se turnan con un candado y cada una deja el
//! estado limpio (sin idiomas de archivo y en inglés).

use std::collections::BTreeSet;
use std::sync::{Mutex, MutexGuard};
use temiktli_core::i18n::{
    Dict, LANGUAGES, flat_json, is_available, language, language_names, register_external, resolve_language, set_language, t, tn,
    template,
};

static LOCK: Mutex<()> = Mutex::new(());

struct Exclusive(#[allow(dead_code)] MutexGuard<'static, ()>);

fn exclusive() -> Exclusive {
    let g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    register_external(&[]);
    set_language("en").unwrap();
    Exclusive(g)
}

impl Drop for Exclusive {
    fn drop(&mut self) {
        register_external(&[]);
        let _ = set_language("en");
    }
}

const EO: &str = r#"{"$meta":{"language":"eo","name":"Esperanto"},"menu":{"file":{"open":"Malfermi"}}}"#;

#[test]
fn tn_uses_few_in_polish_and_falls_back_to_other() {
    let _g = exclusive();
    set_language("pl").unwrap();
    assert_eq!(tn("units.file", 1), "1 plik");
    assert_eq!(tn("units.file", 3), "3 pliki");
    assert_eq!(tn("units.file", 22), "22 pliki");
    assert_eq!(tn("units.file", 5), "5 plików");
    assert_eq!(tn("units.file", 12), "12 plików");
    assert_eq!(tn("units.file", 0), "0 plików");
    // Sin `_few`, la forma `_other`: ni `[clave_few]` ni el inglés.
    assert_eq!(tn("units.unchecked", 3), "Nie udało się sprawdzić 3 plików");
    // Tras «nie udało się sprawdzić» el polaco pide genitivo («3 plików»), que `_few` no da: la
    // frase del diálogo de borrar pone el número tras dos puntos, válido para toda forma.
    for (n, files) in [(1, "1 plik"), (3, "3 pliki"), (5, "5 plików")] {
        let s = temiktli_core::i18n::tr("dialog.delete_unchecked", &[("files", &tn("units.file", n))]);
        assert!(s.contains(&format!("Nie sprawdzono: {files} ")), "{s}");
    }
    // Un idioma sin esa forma no usa una `_few` aunque la traiga.
    register_external(&[(
        "es.json",
        r#"{"$meta":{"language":"es","name":"Español"},"units":{"file_few":"MAL"}}"#,
    )]);
    set_language("es").unwrap();
    assert_eq!(tn("units.file", 3), "3 archivos");
}

#[test]
fn flat_json_cannot_close_or_open_things_inside_a_script() {
    let _g = exclusive();
    let hostile = r#"{"$meta":{"language":"eo","name":"Eo </script><!-- & >"},"menu":{"file":{"open":"</script><!--<script>a&b"}}}"#;
    register_external(&[("eo.json", hostile)]);
    set_language("eo").unwrap();
    let text = flat_json();
    for bad in ["</script", "<!--", "<", ">", "&"] {
        assert!(!text.contains(bad), "`{bad}` en el JSON pegado: {text}");
    }
    // Leído de nuevo, es el texto original.
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["menu.file.open"], "</script><!--<script>a&b");
    let langs = json["$languages"].as_array().unwrap();
    assert_eq!(langs.last().unwrap()["name"], "Eo </script><!-- & >");
}

#[test]
fn a_new_language_from_a_file_is_listed_and_falls_back_to_english() {
    let _g = exclusive();
    let report = register_external(&[("eo.json", EO)]);
    assert!(report.ignored.is_empty());
    assert!(is_available("eo"));
    let names = language_names();
    assert_eq!(names.len(), LANGUAGES.len() + 1);
    assert_eq!(names.last().unwrap(), &("eo".to_string(), "Esperanto".to_string()));
    set_language("eo").unwrap();
    assert_eq!(language(), "eo");
    assert_eq!(t("menu.file.open"), "Malfermi");
    assert_eq!(t("menu.file.save"), "Save");
}

#[test]
fn a_file_corrects_a_builtin_language_and_the_rest_stays_builtin() {
    let _g = exclusive();
    let es = r#"{"$meta":{"language":"es","name":"Español (mío)"},"menu":{"file":{"open":"Abrir ya"}}}"#;
    register_external(&[("es.json", es)]);
    set_language("es").unwrap();
    assert_eq!(t("menu.file.open"), "Abrir ya");
    let builtin = Dict::parse(LANGUAGES[1].1).unwrap();
    assert_eq!(t("menu.file.save"), builtin.get("menu.file.save").unwrap());
    let names = language_names();
    assert_eq!(names.len(), LANGUAGES.len());
    assert_eq!(names.iter().filter(|(c, _)| c == "es").count(), 1);
    assert_eq!(names[1], ("es".to_string(), "Español (mío)".to_string()));
}

#[test]
fn codes_ignore_case_and_files_sort_without_case() {
    let _g = exclusive();
    let es_upper = r#"{"$meta":{"language":"ES"},"menu":{"file":{"open":"Abrir ya"}}}"#;
    let eo_a = r#"{"$meta":{"language":"eo","name":"A"}}"#;
    let eo_b = r#"{"$meta":{"language":"EO","name":"B"}}"#;
    // `a.json` va antes que `B.json` sin distinguir mayúsculas: gana `eo` de `a.json`.
    let report = register_external(&[("B.json", eo_b), ("a.json", eo_a), ("ES.json", es_upper)]);
    assert_eq!(report.ignored, vec!["B.json".to_string()]);
    let names = language_names();
    assert_eq!(names.iter().filter(|(c, _)| c.eq_ignore_ascii_case("es")).count(), 1);
    assert_eq!(names.iter().find(|(c, _)| c == "eo").unwrap().1, "A");
    set_language("es").unwrap();
    assert_eq!(t("menu.file.open"), "Abrir ya");
}

#[test]
fn a_saved_code_is_found_whatever_its_case() {
    let _g = exclusive();
    register_external(&[("eo.json", r#"{"$meta":{"language":"eo","name":"Esperanto"}}"#), ("x.json", r#"{"$meta":{"language":"Nah-MX","name":"Nahuatl"}}"#)]);
    for (saved, code) in [("ES", "es"), ("EO", "eo"), ("nah-mx", "Nah-MX"), ("es", "es")] {
        assert!(is_available(saved), "{saved}");
        assert_eq!(resolve_language(None, None, Some(saved), None), code);
        set_language(saved).unwrap();
        assert_eq!(language(), code, "{saved}");
    }
    assert!(!is_available("xx"));
    assert_eq!(resolve_language(None, None, Some("xx"), Some("pl")), "pl");
}

#[test]
fn the_template_has_every_key() {
    let _g = exclusive();
    let text = template("eo", "Esperanto");
    let d = Dict::parse(&text).expect("plantilla válida");
    assert_eq!(d.code(), "eo");
    assert_eq!(d.name(), "Esperanto");
    assert!(text.contains("\n  \"menu\""), "sangría de 2 espacios");
    let en = Dict::parse(LANGUAGES[0].1).unwrap();
    let expected: BTreeSet<&str> = en.keys().collect();
    let got: BTreeSet<&str> = d.keys().collect();
    assert_eq!(got, expected);
    // Con otro idioma activo, el texto es el suyo.
    set_language("es").unwrap();
    let d = Dict::parse(&template("eo", "Esperanto")).unwrap();
    assert_eq!(d.get("menu.file.open"), Some("Abrir…"));
    assert_eq!(d.keys().collect::<BTreeSet<_>>(), expected);
}
