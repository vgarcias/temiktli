//! El tema de la aplicación (`ui_theme`) y el color de acento de las vistas propias. Nada de esto
//! llega a la página del usuario en el lienzo.

use temiktli_core::prefs::Prefs;

/// El `--bg` de cada tema en `theme.css`: contra él se mide el acento.
const LIGHT_BG: &str = "#f1ebda";
const DARK_BG: &str = "#0c1a2e";

pub struct AccentColors {
    pub light: String,
    pub on_light: String,
    pub dark: String,
    pub on_dark: String,
    pub adjusted: bool,
}

fn parse(hex: &str) -> Option<[f64; 3]> {
    let ok = hex.len() == 7 && hex.starts_with('#') && hex[1..].bytes().all(|b| b.is_ascii_hexdigit());
    let n = u32::from_str_radix(hex.get(1..)?, 16).ok().filter(|_| ok)?;
    Some([(n >> 16) & 255, (n >> 8) & 255, n & 255].map(|c| c as f64 / 255.0))
}

/// El contraste entre dos colores `#rrggbb`.
#[cfg(test)]
pub fn ratio(a: &str, b: &str) -> Option<f64> {
    Some(contrast(parse(a)?, parse(b)?))
}

fn to_hex(rgb: [f64; 3]) -> String {
    let [r, g, b] = rgb.map(|c| (c * 255.0).round().clamp(0.0, 255.0) as u32);
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Luminancia relativa y contraste, según WCAG 2.x.
fn luminance(rgb: [f64; 3]) -> f64 {
    let [r, g, b] = rgb.map(|c| if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn contrast(a: [f64; 3], b: [f64; 3]) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

fn to_hsl([r, g, b]: [f64; 3]) -> (f64, f64, f64) {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    let d = max - min;
    if d == 0.0 {
        return (0.0, 0.0, l);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h * 60.0, s, l)
}

fn from_hsl(h: f64, s: f64, l: f64) -> [f64; 3] {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [r + m, g + m, b + m]
}

/// El texto que va sobre el acento: blanco o negro, el que más contraste dé.
fn on(accent: [f64; 3]) -> &'static str {
    if contrast(accent, [1.0; 3]) >= contrast(accent, [0.0; 3]) { "#ffffff" } else { "#000000" }
}

/// El color tal como se entrega: redondeado a 8 bits por canal. El contraste se mide sobre este.
fn quantize(rgb: [f64; 3]) -> [f64; 3] {
    parse(&to_hex(rgb)).unwrap_or(rgb)
}

/// Mueve la luminosidad de `rgb` (sin cambiar el tono) en pasos del 2 % hacia `dir` hasta que lea
/// contra `bg` (4,5) con su texto encima. Si ya lee, no lo toca.
fn reading(rgb: [f64; 3], bg: [f64; 3], dir: f64) -> [f64; 3] {
    let ok = |c: [f64; 3]| contrast(c, bg) >= 4.5 && contrast(c, parse(on(c)).unwrap_or([1.0; 3])) >= 4.5;
    let mut c = quantize(rgb);
    if ok(c) {
        return c;
    }
    let (h, s, mut l) = to_hsl(rgb);
    while !ok(c) && (0.0..=1.0).contains(&(l + dir * 0.02)) {
        l += dir * 0.02;
        c = quantize(from_hsl(h, s, l));
    }
    c
}

/// Los colores del acento `hex` (`#rrggbb`) para cada tema: cada uno con contraste >= 4,5 contra el
/// `--bg` de su tema (claro y oscuro, los de `theme.css`) y su texto encima >= 4,5. La corrección
/// baja la luminosidad en el tema claro y la sube en el oscuro. Un texto que no es `#rrggbb` se
/// trata como el azul de serie.
///
/// `adjusted` es solo si el color de partida se perdía en un tema (contraste menor de 3 contra su
/// fondo): que el azul de serie, de 3,2 sobre el fondo oscuro, se aclare un poco allí no es un
/// aviso, es el par claro/oscuro de siempre.
pub fn accent_colors(hex: &str) -> AccentColors {
    let rgb = parse(hex).unwrap_or([9.0 / 255.0, 104.0 / 255.0, 198.0 / 255.0]);
    let (light_bg, dark_bg) = (parse(LIGHT_BG).unwrap(), parse(DARK_BG).unwrap());
    let (light, dark) = (reading(rgb, light_bg, -1.0), reading(rgb, dark_bg, 1.0));
    AccentColors {
        light: to_hex(light),
        on_light: on(light).into(),
        dark: to_hex(dark),
        on_dark: on(dark).into(),
        adjusted: contrast(rgb, light_bg) < 3.0 || contrast(rgb, dark_bg) < 3.0,
    }
}

/// El JS que pone el tema, el acento y los colores del código (`codecolors`) en una vista: `data-theme` en `<html>` (con "system" se quita,
/// y manda el sistema) y, si hay acento, las cuatro variables que usa `theme.css`.
pub fn theme_js(prefs: &Prefs) -> String {
    let theme = match prefs.ui_theme.as_str() {
        t @ ("light" | "dark") => format!("r.dataset.theme='{t}';"),
        _ => "r.removeAttribute('data-theme');".to_string(),
    };
    let accent = match prefs.accent.as_deref().filter(|a| parse(a).is_some()) {
        Some(a) => {
            let c = accent_colors(a);
            [("--accent-l", c.light), ("--on-accent-l", c.on_light), ("--accent-d", c.dark), ("--on-accent-d", c.on_dark)]
                .map(|(name, v)| format!("r.style.setProperty('{name}','{v}');"))
                .concat()
        }
        None => "['accent-l','on-accent-l','accent-d','on-accent-d'].forEach(function(n){r.style.removeProperty('--'+n)});".to_string(),
    };
    format!("(function(){{var r=document.documentElement;{theme}{accent}{}}})();", crate::codecolors::css_js(prefs))
}

/// El acento que ve el lienzo: solo el color de la selección, el del tema claro (la página del usuario
/// no sigue el tema de la aplicación). `None` si no se eligió acento.
fn canvas_accent(prefs: &Prefs) -> Option<String> {
    prefs.accent.as_deref().filter(|a| parse(a).is_some()).map(|a| accent_colors(a).light)
}

/// Lo que hay que poner antes de `editor-inject.js` para que el lienzo nazca con el acento.
pub fn canvas_accent_init(prefs: &Prefs) -> String {
    canvas_accent(prefs).map(|c| format!("window.__tkAccent='{c}';")).unwrap_or_default()
}

/// El JS que cambia el acento del lienzo ya cargado (o lo quita).
pub fn canvas_accent_js(prefs: &Prefs) -> String {
    let arg = canvas_accent(prefs).map_or("null".to_string(), |c| format!("'{c}'"));
    format!("window.__tk && window.__tk.setAccent({arg})")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(hex: &str) -> [f64; 3] {
        let n = u32::from_str_radix(&hex[1..], 16).unwrap();
        [(n >> 16) & 255, (n >> 8) & 255, n & 255].map(|c| c as f64 / 255.0)
    }

    fn luminance(hex: &str) -> f64 {
        let [r, g, b] = rgb(hex).map(|c| if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    fn contrast(a: &str, b: &str) -> f64 {
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn accent_is_corrected_until_it_reads() {
        let y = accent_colors("#ffff00");
        assert!(y.adjusted);
        assert!(contrast(&y.light, "#ffffff") >= 4.5, "{}", y.light);
        // Contra el fondo de cada tema y con su texto encima.
        for hex in ["#ffff00", "#000080", "#ff00ff", "#808080", "#00ff00", "#123456", "#ffffff", "#000000"] {
            let c = accent_colors(hex);
            assert!(contrast(&c.light, super::LIGHT_BG) >= 4.5, "{hex}: {} sobre el fondo claro", c.light);
            assert!(contrast(&c.dark, super::DARK_BG) >= 4.5, "{hex}: {} sobre el fondo oscuro", c.dark);
            assert!(contrast(&c.on_light, &c.light) >= 4.5, "{hex}: texto sobre {}", c.light);
            assert!(contrast(&c.on_dark, &c.dark) >= 4.5, "{hex}: texto sobre {}", c.dark);
        }
        let ok = accent_colors("#0968c6");
        assert!(!ok.adjusted);
        assert_eq!(ok.light, "#0968c6");
        // Mayúsculas de entrada: el resultado sale siempre en minúsculas.
        assert_eq!(accent_colors("#0968C6").light, "#0968c6");
    }

    #[test]
    fn every_delivered_hex_reads_on_its_background() {
        // Rejilla RGB en pasos de 17: se mide el hex que se entrega, no el color intermedio.
        let mut worst = (f64::MAX, String::new());
        for r in (0..=255).step_by(17) {
            for g in (0..=255).step_by(17) {
                for b in (0..=255).step_by(17) {
                    let hex = format!("#{r:02x}{g:02x}{b:02x}");
                    let c = accent_colors(&hex);
                    for (got, bg, on) in [(&c.light, super::LIGHT_BG, &c.on_light), (&c.dark, super::DARK_BG, &c.on_dark)] {
                        let (a, t) = (contrast(got, bg), contrast(on, got));
                        let low = a.min(t);
                        if low < worst.0 {
                            worst = (low, format!("{hex} -> {got} (fondo {bg}, texto {on})"));
                        }
                    }
                }
            }
        }
        assert!(worst.0 >= 4.5, "contraste {:.3}: {}", worst.0, worst.1);
        // El peor caso que dio la revisión.
        assert!(contrast(&accent_colors("#b9b96e").light, super::LIGHT_BG) >= 4.5);
    }

    #[test]
    fn the_canvas_gets_only_the_accent() {
        let mut p = Prefs { ui_theme: "dark".into(), ..Prefs::default() };
        assert_eq!(canvas_accent_init(&p), "", "sin acento, el lienzo sigue como hoy");
        assert!(canvas_accent_js(&p).contains("setAccent(null)"));
        p.accent = Some("#ffff00".into());
        let (init, js) = (canvas_accent_init(&p), canvas_accent_js(&p));
        // Exactamente el acento, sin nada del tema de la aplicación.
        let hex = init.strip_prefix("window.__tkAccent='#").and_then(|r| r.strip_suffix("';")).unwrap_or("");
        assert!(hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()), "{init}");
        assert_ne!(init, "window.__tkAccent='#ffff00';");
        assert!(!js.contains("theme"), "el tema de la aplicación no llega al lienzo");
        assert!(js.contains("setAccent('#"));
    }

    #[test]
    fn theme_js_sets_or_clears_the_attribute() {
        let mut p = Prefs { ui_theme: "dark".into(), ..Prefs::default() };
        assert!(theme_js(&p).contains("dataset.theme='dark'"));
        p.ui_theme = "light".into();
        assert!(theme_js(&p).contains("dataset.theme='light'"));
        p.ui_theme = "system".into();
        assert!(theme_js(&p).contains("removeAttribute('data-theme')"));
        assert!(!theme_js(&p).contains("--accent-l"));
        p.accent = Some("#ffff00".into());
        let js = theme_js(&p);
        for var in ["--accent-l", "--on-accent-l", "--accent-d", "--on-accent-d"] {
            assert!(js.contains(var), "{var}");
        }
        assert!(!js.contains("'--accent-l','#ffff00'"), "el amarillo no se usa tal cual en el tema claro");
        // Quitar el acento limpia las variables.
        p.accent = None;
        assert!(theme_js(&p).contains("removeProperty"));
    }
}
