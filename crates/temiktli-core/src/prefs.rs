//! Preferencias del usuario (la ventana «Preferencias»). Se guardan dentro de `config.json` y
//! se leen campo a campo: un valor ausente, de otro tipo o fuera de rango vuelve a su valor por
//! defecto sin tocar los demás, y nunca hace perder el resto de la configuración. Con
//! `Prefs::default()` Temiktli se comporta como antes de que existieran las preferencias.
//! El idioma no está aquí: sigue en `Config.language`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Las carpetas que de serie no se recorren al leer el sitio (`Prefs::skip_dirs`).
pub const SKIP_DIRS: [&str; 2] = ["node_modules", "target"];

/// Las secciones del panel, en su orden; `Prefs::hidden_sections` es un subconjunto.
pub const SECTIONS: [&str; 7] = ["props", "dom", "styles", "insert", "assets", "files", "history"];

/// Lo que se colorea en el código, cada cosa con su color.
pub const CODE_KINDS: [&str; 14] =
    ["tag", "attr", "str", "comment", "doctype", "ent", "punct", "prop", "sel", "num", "at", "fn", "kw", "server"];
/// Los temas de colores del código; el primero es el de fábrica.
pub const CODE_THEMES: [&str; 3] = ["default", "contrast", "soft"];

/// Los colores del código cambiados a mano: clase (`CODE_KINDS`) → `#rrggbb`, para cada tema de la
/// aplicación. Solo los que se cambiaron.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct CodeColors {
    pub light: BTreeMap<String, String>,
    pub dark: BTreeMap<String, String>,
}

impl CodeColors {
    fn from_value(v: &Value) -> CodeColors {
        let side = |name: &str| {
            let of = |k: &&str| Some((k.to_string(), v.get(name)?.get(*k)?.as_str().filter(|c| is_hex_color(c))?.to_string()));
            CODE_KINDS.iter().filter_map(of).collect()
        };
        CodeColors { light: side("light"), dark: side("dark") }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Prefs {
    /// `"system"`, `"light"` o `"dark"`: el tema de la aplicación (no el de la página del usuario).
    pub ui_theme: String,
    /// `#rrggbb`; `None` = el de `theme.css`.
    pub accent: Option<String>,
    /// Fin de línea de los archivos nuevos: `"crlf"`, `"lf"` o `"cr"`; `None` = el del sistema.
    pub new_file_eol: Option<String>,
    /// `None` = sin migrar (vale `true`).
    pub review_on_save: Option<bool>,
    /// Compilar Sass y Less cada vez que se guarda una hoja.
    pub compile_on_save: bool,
    /// El corrector ortográfico, en el código y en el lienzo.
    pub spell: bool,
    /// El idioma del corrector (`"es"`, `"en_US"`…); vacío: el de la página.
    pub spell_lang: String,
    pub code_font_size: u8,
    pub tab_size: u8,
    pub use_tabs: bool,
    /// `None` = sin migrar (vale `false`).
    pub wrap: Option<bool>,
    pub line_numbers: bool,
    pub coloring: bool,
    pub match_tags: bool,
    /// `"never"`, `"slash"` o `"open"`.
    pub close_tags: String,
    pub auto_quotes: bool,
    pub auto_braces: bool,
    pub hints: bool,
    pub abbreviations: bool,
    pub css_use_tabs: bool,
    pub css_indent: u8,
    pub css_blank_line: bool,
    /// `"below"`, `"side"`, `"code"` o `"canvas"`.
    pub layout: String,
    pub split_below: f64,
    pub split_side: f64,
    pub show_panel: bool,
    /// Subconjunto de `SECTIONS`, sin repetir.
    pub hidden_sections: Vec<String>,
    pub show_snippets: bool,
    /// Escala de la interfaz en %, de 80 a 160 en pasos de 10.
    pub ui_scale: u16,
    /// Zoom del lienzo en %, de 50 a 150 en pasos de 10.
    pub canvas_zoom: u16,
    /// En la vista dividida, el código va antes que el lienzo (arriba o a la izquierda).
    pub code_first: bool,
    /// Los atajos que no son los de fábrica: orden → combinación (`""`: sin atajo). Ver `shortcuts`.
    pub shortcuts: BTreeMap<String, String>,
    /// Uno de `CODE_THEMES`.
    pub code_theme: String,
    pub code_colors: CodeColors,
    /// Ver los espacios, las tabulaciones y los finales de línea del código.
    pub show_invisibles: bool,
    /// Las carpetas que no se recorren al leer el sitio, estén donde estén: nombres sueltos.
    pub skip_dirs: Vec<String>,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            ui_theme: "system".into(),
            accent: None,
            new_file_eol: None,
            review_on_save: None,
            compile_on_save: false,
            spell: false,
            spell_lang: String::new(),
            code_font_size: 13,
            tab_size: 2,
            use_tabs: false,
            wrap: None,
            line_numbers: true,
            coloring: true,
            match_tags: true,
            close_tags: "open".into(),
            auto_quotes: true,
            auto_braces: true,
            hints: true,
            abbreviations: true,
            css_use_tabs: false,
            css_indent: 2,
            css_blank_line: false,
            layout: "below".into(),
            split_below: 0.38,
            split_side: 0.45,
            show_panel: true,
            hidden_sections: Vec::new(),
            show_snippets: true,
            ui_scale: 100,
            canvas_zoom: 100,
            code_first: false,
            shortcuts: BTreeMap::new(),
            code_theme: "default".into(),
            code_colors: CodeColors::default(),
            show_invisibles: false,
            skip_dirs: SKIP_DIRS.map(String::from).to_vec(),
        }
    }
}

fn boolean(v: &Value, name: &str, default: bool) -> bool {
    v.get(name).and_then(Value::as_bool).unwrap_or(default)
}

fn opt_boolean(v: &Value, name: &str) -> Option<bool> {
    v.get(name).and_then(Value::as_bool)
}

fn small(v: &Value, name: &str, range: std::ops::RangeInclusive<u8>, default: u8) -> u8 {
    v.get(name)
        .and_then(Value::as_u64)
        .and_then(|n| u8::try_from(n).ok())
        .filter(|n| range.contains(n))
        .unwrap_or(default)
}

/// Un porcentaje: lo lleva al límite del rango y lo redondea a 10; si no es un número, `default`.
/// El redondeo a 10 da múltiplos de 10 solo si los extremos de `range` lo son.
fn percent(v: &Value, name: &str, range: std::ops::RangeInclusive<u16>, default: u16) -> u16 {
    let Some(n) = v.get(name).and_then(Value::as_f64).filter(|n| n.is_finite()) else {
        return default;
    };
    let rounded = ((n / 10.0).round() * 10.0).clamp(*range.start() as f64, *range.end() as f64);
    rounded as u16
}

fn choice(v: &Value, name: &str, allowed: &[&str], default: &str) -> String {
    v.get(name).and_then(Value::as_str).filter(|s| allowed.contains(s)).unwrap_or(default).to_string()
}

fn ratio(v: &Value, name: &str, default: f64) -> f64 {
    v.get(name).and_then(Value::as_f64).filter(|n| (0.15..=0.75).contains(n)).unwrap_or(default)
}

/// Los nombres de carpeta válidos de `list`, sin repetir: ni rutas ni lo que el sistema no admite.
fn folder_names(list: &[Value]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in list.iter().filter_map(Value::as_str).map(str::trim) {
        let good = !name.is_empty() && name.len() <= 100 && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) && !name.contains(char::is_control);
        if good && out.len() < 100 && !out.iter().any(|o| o == name) {
            out.push(name.to_string());
        }
    }
    out
}

/// `#rrggbb`, comprobado a mano.
fn is_hex_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

impl Prefs {
    /// Cada campo válido de `v` se toma; uno ausente, de otro tipo o fuera de rango queda por
    /// defecto. Un `v` que ni es un objeto da `Prefs::default()`.
    pub fn from_value(v: &Value) -> Prefs {
        let d = Prefs::default();
        let mut hidden: Vec<String> = Vec::new();
        if let Some(list) = v.get("hidden_sections").and_then(Value::as_array) {
            for s in list.iter().filter_map(Value::as_str) {
                if SECTIONS.contains(&s) && !hidden.iter().any(|h| h == s) {
                    hidden.push(s.to_string());
                }
            }
        }
        Prefs {
            ui_theme: choice(v, "ui_theme", &["system", "light", "dark"], &d.ui_theme),
            accent: v.get("accent").and_then(Value::as_str).filter(|s| is_hex_color(s)).map(str::to_string),
            new_file_eol: v
                .get("new_file_eol")
                .and_then(Value::as_str)
                .filter(|s| ["crlf", "lf", "cr"].contains(s))
                .map(str::to_string),
            review_on_save: opt_boolean(v, "review_on_save"),
            compile_on_save: boolean(v, "compile_on_save", d.compile_on_save),
            spell: boolean(v, "spell", d.spell),
            spell_lang: v
                .get("spell_lang")
                .and_then(Value::as_str)
                .filter(|s| s.len() <= 20 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'))
                .unwrap_or_default()
                .to_string(),
            code_font_size: small(v, "code_font_size", 9..=24, d.code_font_size),
            tab_size: small(v, "tab_size", 1..=8, d.tab_size),
            use_tabs: boolean(v, "use_tabs", d.use_tabs),
            wrap: opt_boolean(v, "wrap"),
            line_numbers: boolean(v, "line_numbers", d.line_numbers),
            coloring: boolean(v, "coloring", d.coloring),
            match_tags: boolean(v, "match_tags", d.match_tags),
            close_tags: choice(v, "close_tags", &["never", "slash", "open"], &d.close_tags),
            auto_quotes: boolean(v, "auto_quotes", d.auto_quotes),
            auto_braces: boolean(v, "auto_braces", d.auto_braces),
            hints: boolean(v, "hints", d.hints),
            abbreviations: boolean(v, "abbreviations", d.abbreviations),
            css_use_tabs: boolean(v, "css_use_tabs", d.css_use_tabs),
            css_indent: small(v, "css_indent", 1..=8, d.css_indent),
            css_blank_line: boolean(v, "css_blank_line", d.css_blank_line),
            layout: choice(v, "layout", &["below", "side", "code", "canvas"], &d.layout),
            split_below: ratio(v, "split_below", d.split_below),
            split_side: ratio(v, "split_side", d.split_side),
            show_panel: boolean(v, "show_panel", d.show_panel),
            hidden_sections: hidden,
            show_snippets: boolean(v, "show_snippets", d.show_snippets),
            ui_scale: percent(v, "ui_scale", 80..=160, d.ui_scale),
            canvas_zoom: percent(v, "canvas_zoom", 50..=150, d.canvas_zoom),
            code_first: boolean(v, "code_first", d.code_first),
            shortcuts: v.get("shortcuts").map(crate::shortcuts::sanitize).unwrap_or_default(),
            code_theme: choice(v, "code_theme", &CODE_THEMES, &d.code_theme),
            code_colors: v.get("code_colors").map(CodeColors::from_value).unwrap_or_default(),
            show_invisibles: boolean(v, "show_invisibles", d.show_invisibles),
            skip_dirs: v.get("skip_dirs").and_then(Value::as_array).map_or(d.skip_dirs, |list| folder_names(list)),
        }
    }

    /// La escala de la interfaz como factor (1.0 = 100 %).
    pub fn ui_factor(&self) -> f64 {
        self.ui_scale as f64 / 100.0
    }

    /// El zoom del lienzo como factor (1.0 = 100 %).
    pub fn zoom_factor(&self) -> f64 {
        self.canvas_zoom as f64 / 100.0
    }

    /// +1 sube al siguiente múltiplo de 10 por encima, -1 baja al anterior por debajo y 0 lo
    /// devuelve a 100; nunca sale de 50..=150.
    pub fn step_zoom(&mut self, step: i32) {
        let z = self.canvas_zoom as i32;
        self.canvas_zoom = match step.signum() {
            0 => 100,
            1 => (z / 10 + 1) * 10,
            _ => ((z + 9) / 10 - 1) * 10,
        }
        .clamp(50, 150) as u16;
    }

    /// La sangría de código: `"\t"` o `tab_size` espacios.
    pub fn indent_unit(&self) -> String {
        if self.use_tabs { "\t".to_string() } else { " ".repeat(self.tab_size as usize) }
    }

    /// La sangría del CSS que escribe Temiktli: `"\t"` o `css_indent` espacios.
    pub fn css_unit(&self) -> String {
        if self.css_use_tabs { "\t".to_string() } else { " ".repeat(self.css_indent as usize) }
    }

    pub fn review_on_save(&self) -> bool {
        self.review_on_save.unwrap_or(true)
    }

    pub fn wrap(&self) -> bool {
        self.wrap.unwrap_or(false)
    }
}

/// Para `#[serde(deserialize_with)]`: lee cualquier JSON y lo pasa por `Prefs::from_value`.
pub fn lenient<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Prefs, D::Error> {
    Ok(Prefs::from_value(&Value::deserialize(d)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn defaults_are_todays_behaviour() {
        let p = Prefs::default();
        assert_eq!(p.tab_size, 2);
        assert_eq!(p.code_font_size, 13);
        assert_eq!(p.close_tags, "open");
        assert!(p.review_on_save());
        assert!(!p.wrap());
        assert_eq!(p.layout, "below");
        assert_eq!(p.split_below, 0.38);
        assert_eq!(p.split_side, 0.45);
        assert!(p.hidden_sections.is_empty());
        assert_eq!(p.indent_unit(), "  ");
        assert_eq!(p.css_unit(), "  ");
    }

    #[test]
    fn a_bad_field_falls_back_alone() {
        let p = Prefs::from_value(&json!({
            "tab_size": "x", "use_tabs": true, "layout": "diagonal", "split_below": 3,
            "css_indent": 0, "code_font_size": 30, "hidden_sections": ["dom", "dom", "nope"],
            "accent": "rojo"
        }));
        assert_eq!(p.tab_size, 2);
        assert!(p.use_tabs);
        assert_eq!(p.layout, "below");
        assert_eq!(p.split_below, 0.38);
        assert_eq!(p.css_indent, 2);
        assert_eq!(p.code_font_size, 13);
        assert_eq!(p.hidden_sections, ["dom"]);
        assert_eq!(p.accent, None);
    }

    #[test]
    fn scale_and_zoom_are_clamped_and_rounded() {
        let p = Prefs::from_value(&json!({"ui_scale": 300, "canvas_zoom": 10}));
        assert_eq!((p.ui_scale, p.canvas_zoom), (160, 50));
        assert_eq!(Prefs::from_value(&json!({"ui_scale": 124})).ui_scale, 120);
        assert_eq!(Prefs::from_value(&json!({"ui_scale": "x"})).ui_scale, 100);
        assert_eq!(Prefs::default().ui_factor(), 1.0);
        assert_eq!(Prefs { canvas_zoom: 150, ..Prefs::default() }.zoom_factor(), 1.5);
    }

    #[test]
    fn step_zoom_moves_by_ten_and_stops_at_the_limits() {
        let mut p = Prefs { canvas_zoom: 140, ..Prefs::default() };
        p.step_zoom(1);
        assert_eq!(p.canvas_zoom, 150);
        p.step_zoom(1);
        assert_eq!(p.canvas_zoom, 150);
        p.canvas_zoom = 50;
        p.step_zoom(-1);
        assert_eq!(p.canvas_zoom, 50);
        p.step_zoom(0);
        assert_eq!(p.canvas_zoom, 100);
    }

    #[test]
    fn percent_edges() {
        let v = |x: serde_json::Value| json!({ "z": x });
        assert_eq!(percent(&v((-30).into()), "z", 50..=150, 100), 50);
        assert_eq!(percent(&v(104.9.into()), "z", 50..=150, 100), 100);
        assert_eq!(percent(&v(serde_json::Value::Null), "z", 50..=150, 100), 100);
        assert_eq!(percent(&v(125.into()), "z", 50..=150, 100), 130);
    }

    #[test]
    fn step_zoom_from_the_middle_and_off_the_grid() {
        let mut p = Prefs::default();
        p.step_zoom(1);
        assert_eq!(p.canvas_zoom, 110);
        p.canvas_zoom = 100;
        p.step_zoom(-1);
        assert_eq!(p.canvas_zoom, 90);
        p.canvas_zoom = 55;
        p.step_zoom(1);
        assert_eq!(p.canvas_zoom, 60);
        p.canvas_zoom = 55;
        p.step_zoom(-1);
        assert_eq!(p.canvas_zoom, 50);
        p.canvas_zoom = 145;
        p.step_zoom(1);
        assert_eq!(p.canvas_zoom, 150);
    }

    #[test]
    fn code_first_defaults_to_false() {
        assert!(!Prefs::default().code_first);
        assert!(Prefs::from_value(&json!({"code_first": true})).code_first);
        assert!(!Prefs::from_value(&json!({"code_first": "si"})).code_first);
    }

    #[test]
    fn use_tabs_gives_a_tab_unit() {
        let p = Prefs::from_value(&json!({"use_tabs": true, "css_use_tabs": true}));
        assert_eq!(p.indent_unit(), "\t");
        assert_eq!(p.css_unit(), "\t");
        let p = Prefs::from_value(&json!({"tab_size": 4, "css_indent": 3}));
        assert_eq!(p.indent_unit(), "    ");
        assert_eq!(p.css_unit(), "   ");
    }

    #[test]
    fn valid_values_are_taken_and_a_non_object_is_the_default() {
        let p = Prefs::from_value(&json!({
            "ui_theme": "dark", "accent": "#A1b2C3", "new_file_eol": "lf", "review_on_save": false,
            "wrap": true, "close_tags": "slash", "split_side": 0.5, "show_panel": false,
            "hidden_sections": ["files", "history"]
        }));
        assert_eq!(p.ui_theme, "dark");
        assert_eq!(p.accent.as_deref(), Some("#A1b2C3"));
        assert_eq!(p.new_file_eol.as_deref(), Some("lf"));
        assert!(!p.review_on_save());
        assert!(p.wrap());
        assert_eq!(p.close_tags, "slash");
        assert_eq!(p.split_side, 0.5);
        assert!(!p.show_panel);
        assert_eq!(p.hidden_sections, ["files", "history"]);
        for bad in [json!(5), json!("x"), json!(null), json!([1])] {
            assert_eq!(Prefs::from_value(&bad), Prefs::default());
        }
        assert_eq!(Prefs::from_value(&json!({"accent": "#12345"})).accent, None);
        assert_eq!(Prefs::from_value(&json!({"accent": "#12345g"})).accent, None);
        assert_eq!(Prefs::from_value(&json!({"new_file_eol": "xx"})).new_file_eol, None);
    }

    #[test]
    fn skipped_folders_are_plain_names() {
        assert_eq!(Prefs::default().skip_dirs, ["node_modules", "target"]);
        assert_eq!(Prefs::from_value(&json!({"skip_dirs": "vendor"})).skip_dirs, ["node_modules", "target"]);
        let p = Prefs::from_value(&json!({"skip_dirs": [" vendor ", "dist", "a/b", "", "vendor", 3, "c*"]}));
        assert_eq!(p.skip_dirs, ["vendor", "dist"]);
        assert!(Prefs::from_value(&json!({"skip_dirs": []})).skip_dirs.is_empty(), "ninguna");
    }

    #[test]
    fn bad_colors_are_ignored_alone() {
        let p = Prefs::from_value(&serde_json::json!({
            "code_theme": "soft",
            "code_colors": { "light": { "tag": "#112233", "attr": "rojo", "otro": "#112233", "str": 5 }, "dark": [] },
        }));
        assert_eq!(p.code_theme, "soft");
        assert_eq!(p.code_colors.light, BTreeMap::from([("tag".to_string(), "#112233".to_string())]));
        assert!(p.code_colors.dark.is_empty());
        let p = Prefs::from_value(&serde_json::json!({ "code_theme": "neon", "code_colors": 3, "wrap": true }));
        assert_eq!((p.code_theme.as_str(), &p.code_colors, p.wrap), ("default", &CodeColors::default(), Some(true)));
    }
}
