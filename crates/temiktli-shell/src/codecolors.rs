//! Los colores del código: el tema elegido (`code-themes.json`) y los cambiados a mano en Preferencias.
//! Van en `--cl-…` (tema claro) y `--cd-…` (oscuro) de `<html>`; sin ellos manda `theme.css`.

use crate::accent;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::LazyLock;
use temiktli_core::prefs::{Prefs, CODE_KINDS};

/// Los temas, con el fondo y el texto sobre los que se ven. Lo lee también la ventana Preferencias.
pub const THEMES_JSON: &str = include_str!("../assets/code-themes.json");

type Side = BTreeMap<String, String>;

#[derive(Deserialize)]
struct Theme {
    light: Side,
    dark: Side,
}

#[derive(Deserialize)]
struct Themes {
    themes: BTreeMap<String, Theme>,
}

static THEMES: LazyLock<Themes> = LazyLock::new(|| serde_json::from_str(THEMES_JSON).expect("code-themes.json"));

/// Los colores del tema elegido, sin los cambiados a mano: `(claro, oscuro)`. En el de fábrica las
/// etiquetas llevan el acento, si se eligió uno.
pub fn base(prefs: &Prefs) -> (Side, Side) {
    let theme = THEMES.themes.get(&prefs.code_theme).unwrap_or(&THEMES.themes["default"]);
    let (mut light, mut dark) = (theme.light.clone(), theme.dark.clone());
    if prefs.code_theme == "default"
        && let Some(hex) = &prefs.accent
    {
        let c = accent::accent_colors(hex);
        light.insert("tag".into(), c.light);
        dark.insert("tag".into(), c.dark);
    }
    (light, dark)
}

/// El JS (con `r` = `<html>`) que pone los colores que no son los de `theme.css` y quita los demás.
pub fn css_js(prefs: &Prefs) -> String {
    let (light, dark) = base(prefs);
    let themed = prefs.code_theme != "default";
    let mut js = String::new();
    for (var, theme, own) in [("cl", &light, &prefs.code_colors.light), ("cd", &dark, &prefs.code_colors.dark)] {
        for kind in CODE_KINDS {
            match own.get(kind).or_else(|| theme.get(kind).filter(|_| themed)) {
                Some(c) => js.push_str(&format!("r.style.setProperty('--{var}-{kind}','{c}');")),
                None => js.push_str(&format!("r.style.removeProperty('--{var}-{kind}');")),
            }
        }
    }
    js
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn themes_read_on_their_background() {
        let v: serde_json::Value = serde_json::from_str(THEMES_JSON).unwrap();
        for (name, least) in [("default", 4.5), ("contrast", 7.0), ("soft", 4.5)] {
            let theme = &THEMES.themes[name];
            for (mode, side) in [("light", &theme.light), ("dark", &theme.dark)] {
                assert_eq!(side.len(), CODE_KINDS.len(), "{name} {mode}");
                for kind in CODE_KINDS {
                    let c = accent::ratio(&side[kind], v["field"][mode].as_str().unwrap()).unwrap();
                    assert!(c >= least, "{name} {mode} {kind}: {c:.2}");
                }
            }
        }
        assert!(temiktli_core::prefs::CODE_THEMES.iter().all(|t| THEMES.themes.contains_key(*t)));
    }

    #[test]
    fn the_default_theme_is_theme_css() {
        let css = include_str!("../assets/theme.css");
        let v: serde_json::Value = serde_json::from_str(THEMES_JSON).unwrap();
        let theme = &THEMES.themes["default"];
        for (var, side, times) in [("cl", &theme.light, 1), ("cd", &theme.dark, 2)] {
            for kind in CODE_KINDS {
                let accent = if var == "cl" { "--accent-l" } else { "--accent-d" };
                let value = if kind == "tag" { format!("var({accent}, {})", side[kind]) } else { side[kind].clone() };
                assert_eq!(css.matches(&format!("--c-{kind}: var(--{var}-{kind}, {value});")).count(), times, "{var} {kind}");
            }
        }
        for (mode, times) in [("light", 1), ("dark", 2)] {
            assert_eq!(css.matches(&format!("--field: {};", v["field"][mode].as_str().unwrap())).count(), times);
            assert_eq!(css.matches(&format!("--fg: {};", v["text"][mode].as_str().unwrap())).count(), times);
        }
    }

    #[test]
    fn own_colors_go_over_the_theme() {
        let js = css_js(&Prefs::default());
        assert!(!js.contains("setProperty") && js.matches("removeProperty").count() == 28, "de fábrica, theme.css");
        let mut p = Prefs { code_theme: "soft".into(), ..Prefs::default() };
        p.code_colors.dark.insert("comment".into(), "#667788".into());
        let js = css_js(&p);
        assert!(js.contains("'--cd-comment','#667788'") && !js.contains("removeProperty"));
        assert!(js.contains(&format!("'--cl-comment','{}'", THEMES.themes["soft"].light["comment"])));
        // El tema de la aplicación lo lleva a cada vista.
        assert!(accent::theme_js(&p).contains("'--cd-comment','#667788'"));
    }

    #[test]
    fn the_tags_follow_the_accent_only_in_the_default_theme() {
        let mut p = Prefs { accent: Some("#a3261a".into()), ..Prefs::default() };
        assert_eq!(base(&p).0["tag"], accent::accent_colors("#a3261a").light);
        p.code_theme = "contrast".into();
        assert_eq!(base(&p).0["tag"], THEMES.themes["contrast"].light["tag"]);
    }
}
