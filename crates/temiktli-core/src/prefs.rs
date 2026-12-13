//! Preferencias del usuario (la ventana «Preferencias»). Se guardan dentro de `config.json` y
//! se leen campo a campo: un valor ausente, de otro tipo o fuera de rango vuelve a su valor por
//! defecto sin tocar los demás, y nunca hace perder el resto de la configuración. Con
//! `Prefs::default()` Temiktli se comporta como antes de que existieran las preferencias.
//! El idioma no está aquí: sigue en `Config.language`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Las secciones del panel, en su orden; `Prefs::hidden_sections` es un subconjunto.
pub const SECTIONS: [&str; 7] = ["props", "dom", "styles", "insert", "assets", "files", "history"];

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
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            ui_theme: "system".into(),
            accent: None,
            new_file_eol: None,
            review_on_save: None,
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

fn choice(v: &Value, name: &str, allowed: &[&str], default: &str) -> String {
    v.get(name).and_then(Value::as_str).filter(|s| allowed.contains(s)).unwrap_or(default).to_string()
}

fn ratio(v: &Value, name: &str, default: f64) -> f64 {
    v.get(name).and_then(Value::as_f64).filter(|n| (0.15..=0.75).contains(n)).unwrap_or(default)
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
        }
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
}
