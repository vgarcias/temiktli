use super::*;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("temiktli-spell-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Un diccionario diminuto escrito aquí: `hola`, `mundo` y `año`, con el plural en `S`.
fn tiny(dir: &Path, code: &str, encoding: &str) {
    let aff = format!("SET {encoding}\nTRY aoeñhlmnud\nSFX S Y 1\nSFX S 0 s .\n");
    let dic = "3\nhola\nmundo/S\naño/S\n";
    let bytes = |s: &str| {
        if encoding == "UTF-8" { s.as_bytes().to_vec() } else { s.chars().map(|c| u8::try_from(u32::from(c)).unwrap()).collect() }
    };
    std::fs::write(dir.join(format!("{code}.aff")), bytes(&aff)).unwrap();
    std::fs::write(dir.join(format!("{code}.dic")), bytes(dic)).unwrap();
}

fn engine(dir: &Path) -> Engine {
    Engine::new(vec![dir.to_path_buf()], Some(dir.join("personal.txt")))
}

#[test]
fn the_dictionary_is_picked_by_language_and_region() {
    let codes: Vec<String> = ["de_DE", "en_GB", "en_US", "es_AR", "es_ES", "pt_BR"].map(String::from).to_vec();
    let of = |lang: &str| pick(codes.iter(), lang).map(String::as_str);
    assert_eq!(of("es"), Some("es_ES"));
    assert_eq!(of("es-AR"), Some("es_AR"));
    assert_eq!(of("es-MX"), Some("es_ES"));
    assert_eq!(of("en"), Some("en_US"));
    assert_eq!(of("EN-gb"), Some("en_GB"));
    assert_eq!(of("pt"), Some("pt_BR"));
    assert_eq!(of("fr"), None);
    assert_eq!(of("und"), None);
    assert_eq!(of(""), None);
}

#[test]
fn each_dictionary_is_read_with_the_encoding_of_its_set_line() {
    for encoding in ["UTF-8", "ISO8859-1", "ISO8859-15", "microsoft-cp1251"] {
        let dir = folder(encoding);
        tiny(&dir, "es", encoding);
        let mut e = engine(&dir);
        assert_eq!(e.check("es", "año"), Some(encoding != "microsoft-cp1251"), "{encoding}");
        assert_eq!(e.check("es", "hola"), Some(true), "{encoding}");
    }
    assert_eq!(charset(b"# x\nTRY a\n").unwrap().name(), "windows-1252");
    assert_eq!(charset(b"\xEF\xBB\xBFSET UTF-8\r\n").unwrap().name(), "UTF-8");
    assert_eq!(charset(b"SET ISCII-DEVANAGARI\n").unwrap_err().code, "encoding");
}

#[test]
fn checks_and_suggests_and_marks_nothing_without_a_dictionary() {
    let dir = folder("check");
    tiny(&dir, "es", "UTF-8");
    let mut e = engine(&dir);
    assert_eq!(e.check("es", "mundos"), Some(true));
    assert_eq!(e.check("es", "Hola"), Some(true));
    assert_eq!(e.check("es", "hoal"), Some(false));
    assert_eq!(e.check("fr", "hoal"), None);
    assert!(e.suggest("es", "hoal").contains(&"hola".to_string()));
    let reply = e.answer(json!({ "op": "check", "to": "code", "root": "es", "words": [["", "hoal"], ["", "hola"], ["fr", "zzz"]] }));
    assert_eq!(reply["bad"], json!([["", "hoal"]]));
    assert_eq!(reply["notes"][0]["code"], "no_language");
    // Ya se contó: no se repite.
    assert_eq!(e.answer(json!({ "op": "check", "words": [["fr", "zzz"]] }))["notes"], json!([]));
    // El idioma elegido manda sobre el de la página.
    let reply = e.answer(json!({ "op": "check", "prefer": "fr", "root": "es", "words": [["", "hoal"]] }));
    assert_eq!(reply["bad"], json!([]));
}

#[test]
fn added_words_go_to_their_own_file_and_ignored_ones_do_not() {
    let dir = folder("add");
    tiny(&dir, "es", "UTF-8");
    let mut e = engine(&dir);
    e.add("temiktli").unwrap();
    e.ignore("zzz");
    assert_eq!((e.check("es", "temiktli"), e.check("es", "Temiktli"), e.check("es", "zzz")), (Some(true), Some(true), Some(true)));
    e.add("dos palabras").unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("personal.txt")).unwrap(), "temiktli\n");
    let mut again = engine(&dir);
    assert_eq!((again.check("es", "temiktli"), again.check("es", "zzz")), (Some(true), Some(false)));
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3, "sin temporales");
}

#[test]
fn a_damaged_or_huge_dictionary_is_explained() {
    let dir = folder("broken");
    std::fs::write(dir.join("es.aff"), "SET UTF-8\n").unwrap();
    std::fs::write(dir.join("es.dic"), "esto no es un diccionario\n").unwrap();
    let mut e = engine(&dir);
    let reply = e.answer(json!({ "op": "check", "words": [["es", "hoal"]] }));
    assert_eq!((&reply["bad"], &reply["notes"][0]["code"]), (&json!([]), &json!("damaged")));
    std::fs::write(dir.join("es.dic"), b"1\n\xff\xfe\n").unwrap();
    assert_eq!(load(&dir.join("es.aff"), &dir.join("es.dic")).err().unwrap().code, "damaged");
    let big = std::fs::File::create(dir.join("es.aff")).unwrap();
    big.set_len(MAX_AFF + 1).unwrap();
    assert_eq!(load(&dir.join("es.aff"), &dir.join("es.dic")).err().unwrap().code, "too_big");
}

#[test]
fn a_fix_only_replaces_its_range() {
    assert_eq!(splice_utf16("a😀 mal\r\nfin", 4, 7, "bien").as_deref(), Some("a😀 bien\r\nfin"));
    assert_eq!(splice_utf16("mal", 0, 3, "bien").as_deref(), Some("bien"));
    assert_eq!(splice_utf16("mal", 0, 4, "bien"), None);
    let js = fix_js("<p>\"mal\"</p>", [0, 12], "mal", 0, "</script>");
    assert!(js.contains(r#"["<p>\"mal\"</p>",0,12,"mal",0,"</script>"]"#), "{js}");
}

/// La página que se edita es ajena: puede pedir el menú de una palabra, nada más.
#[test]
fn the_canvas_can_only_ask_for_the_menu() {
    for body in [r#"{"type":"Tool","tool":"spell","msg":{"op":"add","word":"x"},"v":1}"#, r#"{"type":"Tool","tool":"spell","msg":{"op":"pick_add"}}"#] {
        assert!(canvas_message(body).is_err(), "{body}");
    }
    let pick = r#"{"type":"SpellPick","id":3,"word":"mal","lang":"","nth":0,"x":1.5,"y":2,"v":4}"#;
    assert!(matches!(canvas_message(pick), Ok(FromWebview::FromCanvas { v: 4, .. })));
}

/// Una página larga son miles de palabras: la carpeta se mira una vez por petición, no por palabra.
#[test]
fn the_folder_is_read_once_per_request() {
    let dir = folder("una-vez");
    tiny(&dir, "es", "UTF-8");
    let mut e = engine(&dir);
    assert_eq!(e.check("es", "hola"), Some(true));
    std::fs::remove_file(dir.join("es.aff")).unwrap();
    assert_eq!(e.check("es", "holaa"), Some(false));
    let ask = || json!({ "op": "check", "prefer": "", "fallback": "es", "words": [["", "holaa"]] });
    assert_eq!(e.answer(ask())["bad"], json!([]), "en la siguiente petición ya no está");
    tiny(&dir, "es", "UTF-8");
    assert_eq!(e.answer(ask())["bad"], json!([["", "holaa"]]), "y si vuelve, se ve");
}
