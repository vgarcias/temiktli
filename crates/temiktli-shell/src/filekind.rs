//! Qué es cada archivo del sitio para el editor, por su extensión: en qué lenguaje se muestra en
//! la vista de código y qué se puede hacer con él (abrirlo en una pestaña, crearlo desde
//! Archivos, buscar en él). Es el único sitio donde se dice: las vistas lo reciben de aquí en vez
//! de repetir la lista. No clasifica recursos para el panel Recursos: eso es `assets::kind_of`,
//! donde un `.svg` es una imagen y aquí es un texto.

// Las tareas de la Fase 8 van usando estas funciones una a una: se retira con la última.
#![allow(dead_code)]

use temiktli_core::template::TEMPLATE_EXT;

/// Lenguaje con el que la vista de código muestra un archivo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Html,
    Css,
    Js,
    Json,
    Xml,
    Text,
}

impl Lang {
    /// El nombre que entienden `code.html`, `codeops.js` y `popup.html`.
    pub fn code(self) -> &'static str {
        match self {
            Lang::Html => "html",
            Lang::Css => "css",
            Lang::Js => "js",
            Lang::Json => "json",
            Lang::Xml => "xml",
            Lang::Text => "text",
        }
    }
}

/// Cómo trata el editor un archivo de la tabla.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// Se abre como documento, con lienzo.
    Page,
    /// Hoja de estilo: se abre en una pestaña y el lienzo ve lo editado aunque no esté guardado.
    Sheet,
    /// Cualquier otro texto: se abre en una pestaña y el lienzo solo ve lo que hay en disco.
    Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileKind {
    pub lang: Lang,
    pub class: Class,
}

/// Un archivo de más de este tamaño no se abre en una pestaña si es de los de `size_capped`.
pub const MAX_TAB_BYTES: u64 = 1_000_000;

/// La tabla. El orden es el de la lista de tipos que se enseña al usuario (`creatable_list`).
const TABLE: &[(&[&str], Lang, Class)] = &[
    (&["html", "htm", TEMPLATE_EXT], Lang::Html, Class::Page),
    (&["css"], Lang::Css, Class::Sheet),
    (&["less", "scss"], Lang::Css, Class::Text),
    (&["js", "mjs"], Lang::Js, Class::Text),
    (&["json"], Lang::Json, Class::Text),
    (&["xml", "svg"], Lang::Xml, Class::Text),
    (&["php", "txt", "md"], Lang::Text, Class::Text),
];

/// La extensión del nombre del archivo, en minúsculas. Un nombre sin ella, o que empieza por
/// punto (`.htaccess`), no la tiene; la de una carpeta del camino no cuenta.
fn ext_of(rel: &str) -> Option<String> {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let (stem, ext) = name.rsplit_once('.')?;
    (!stem.is_empty() && !ext.is_empty()).then(|| ext.to_ascii_lowercase())
}

/// Qué es el archivo `rel` (ruta del sitio, con `/`), o `None` si el editor no lo trata.
pub fn of(rel: &str) -> Option<FileKind> {
    let ext = ext_of(rel)?;
    TABLE.iter().find(|(exts, _, _)| exts.contains(&ext.as_str())).map(|&(_, lang, class)| FileKind { lang, class })
}

/// El lenguaje de una pestaña abierta. Una que ya no está en la tabla (se renombró con ella
/// abierta) sigue abierta como texto plano.
pub fn tab_lang(rel: &str) -> Lang {
    of(rel).map_or(Lang::Text, |k| k.lang)
}

/// ¿Es una hoja de estilo? Solo ellas llegan al lienzo desde su pestaña.
pub fn is_sheet(rel: &str) -> bool {
    of(rel).is_some_and(|k| k.class == Class::Sheet)
}

/// ¿Se abre desde Archivos como pestaña de la vista de código? (Una página se abre como documento.)
pub fn opens_in_tab(rel: &str) -> bool {
    of(rel).is_some_and(|k| k.class != Class::Page)
}

/// ¿Entra en «Buscar en el sitio» y «Reemplazar en el sitio»?
pub fn searchable(rel: &str) -> bool {
    of(rel).is_some()
}

/// ¿Se puede crear desde Archivos? Todo lo de la tabla menos una plantilla, que nace con
/// «Guardar como plantilla».
pub fn creatable(rel: &str) -> bool {
    of(rel).is_some() && ext_of(rel).as_deref() != Some(TEMPLATE_EXT)
}

/// ¿Tiene límite de tamaño para abrirse en una pestaña (`MAX_TAB_BYTES`)? Las hojas y las
/// páginas no: ya se abrían sin él.
pub fn size_capped(rel: &str) -> bool {
    of(rel).is_some_and(|k| k.class == Class::Text)
}

/// Las extensiones que se pueden crear, para decírselas al usuario: `.html, .htm, .css, …`.
pub fn creatable_list() -> String {
    let exts = TABLE.iter().flat_map(|(exts, _, _)| exts.iter()).filter(|e| **e != TEMPLATE_EXT);
    exts.map(|e| format!(".{e}")).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::site;

    /// Lo que debe decir la tabla, escrito aparte de ella.
    const EXPECTED: &[(&str, Lang, Class)] = &[
        ("html", Lang::Html, Class::Page),
        ("htm", Lang::Html, Class::Page),
        ("dwt", Lang::Html, Class::Page),
        ("css", Lang::Css, Class::Sheet),
        ("less", Lang::Css, Class::Text),
        ("scss", Lang::Css, Class::Text),
        ("js", Lang::Js, Class::Text),
        ("mjs", Lang::Js, Class::Text),
        ("json", Lang::Json, Class::Text),
        ("xml", Lang::Xml, Class::Text),
        ("svg", Lang::Xml, Class::Text),
        ("php", Lang::Text, Class::Text),
        ("txt", Lang::Text, Class::Text),
        ("md", Lang::Text, Class::Text),
    ];

    #[test]
    fn the_table_names_each_type() {
        for &(ext, lang, class) in EXPECTED {
            assert_eq!(of(&format!("x.{ext}")), Some(FileKind { lang, class }), "{ext}");
        }
        assert_eq!(of("img/logo.svg"), Some(FileKind { lang: Lang::Xml, class: Class::Text }));
        assert_eq!(of("Templates/base.dwt"), Some(FileKind { lang: Lang::Html, class: Class::Page }));
        let codes: Vec<&str> =
            [Lang::Html, Lang::Css, Lang::Js, Lang::Json, Lang::Xml, Lang::Text].iter().map(|l| l.code()).collect();
        assert_eq!(codes, ["html", "css", "js", "json", "xml", "text"]);
    }

    #[test]
    fn odd_names() {
        assert_eq!(of("APP.JS").map(|k| k.lang), Some(Lang::Js));
        assert_eq!(of("datos.min.json").map(|k| k.lang), Some(Lang::Json));
        assert_eq!(of("v1.js/app.mjs").map(|k| k.lang), Some(Lang::Js));
        // Sin extensión, oculto, o con la extensión solo en la carpeta: no es de la tabla.
        for name in [".htaccess", "README", "v1.js/README", "", "foto.png", "js/.json", "a.", "a.js/"] {
            assert_eq!(of(name), None, "{name:?}");
        }
    }

    #[test]
    fn the_lists_never_drift() {
        for &(ext, _, class) in EXPECTED {
            let rel = format!("carpeta/x.{ext}");
            assert!(searchable(&rel), "{ext} debe entrar en Buscar");
            assert_eq!(creatable(&rel), ext != "dwt", "crear {ext}");
            assert_eq!(opens_in_tab(&rel), class != Class::Page, "pestaña {ext}");
            assert_eq!(is_sheet(&rel), ext == "css", "hoja {ext}");
            assert_eq!(size_capped(&rel), class == Class::Text, "límite {ext}");
            assert_eq!(site::is_page(&rel), class == Class::Page, "página {ext}");
        }
        // Lo que no está en la tabla no entra en ninguna lista.
        for rel in ["foto.png", "video.mp4", "README", ".htaccess"] {
            assert!(!searchable(rel) && !creatable(rel) && !opens_in_tab(rel) && !is_sheet(rel) && !size_capped(rel), "{rel}");
        }
        assert_eq!(MAX_TAB_BYTES, 1_000_000);
    }

    #[test]
    fn a_tab_outside_the_table_is_plain_text() {
        assert_eq!(tab_lang("datos.bin"), Lang::Text);
        assert_eq!(tab_lang("README"), Lang::Text);
        assert_eq!(tab_lang("a.scss"), Lang::Css);
        assert_eq!(tab_lang("otra.html"), Lang::Html);
    }

    #[test]
    fn the_creatable_list_follows_the_table() {
        assert_eq!(creatable_list(), ".html, .htm, .css, .less, .scss, .js, .mjs, .json, .xml, .svg, .php, .txt, .md");
    }
}
