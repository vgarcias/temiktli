//! Los atajos de teclado. La tabla de órdenes (`shortcuts.json`) es el único sitio donde están
//! escritas las teclas: de ella salen las de fábrica, los menús, la Ayuda y la ventana Preferencias.
//! Aquí se decide qué combinaciones valen y cuáles manda el usuario; reconocerlas es cosa de
//! `keymap.js`, igual en todas las vistas.
//!
//! Una combinación se escribe siempre `Ctrl+Alt+Shift+Tecla`, en ese orden. En macOS, `Ctrl` es Cmd.

use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// La tabla, tal como la reciben las vistas.
pub const TABLE: &str = include_str!("shortcuts.json");

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// Con el foco en cualquier vista.
    General,
    /// Solo con el foco en la vista de código.
    Code,
    /// Solo mientras se escribe en un bloque del lienzo.
    Write,
}

/// Dónde vale una tecla fija.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum FixedScope {
    All,
    Page,
    Code,
    Files,
}

#[derive(Deserialize, Debug)]
pub struct Order {
    pub id: String,
    pub scope: Scope,
    /// La tecla de fábrica; vacía si no tiene.
    pub key: String,
    /// Clave de su texto y, si solo se entiende con él, la del menú donde está.
    pub label: String,
    #[serde(rename = "in")]
    pub within: Option<String>,
    /// El mensaje para Rust. Las de código y las de escribir no lo llevan: las hace su vista por su `id`.
    pub msg: Option<Value>,
    /// En macOS nace sin tecla (Opción+← y → mueven allí el cursor por palabras).
    #[serde(default)]
    pub nomac: bool,
}

#[derive(Deserialize, Debug)]
struct Fixed {
    scope: FixedScope,
    keys: Vec<String>,
    // Solo lo mira la prueba que comprueba que el texto existe: quien lo enseña son las vistas.
    #[cfg_attr(not(test), allow(dead_code))]
    label: String,
}

#[derive(Deserialize, Debug)]
pub struct Table {
    pub orders: Vec<Order>,
    fixed: Vec<Fixed>,
}

pub fn table() -> &'static Table {
    static PARSED: LazyLock<Table> = LazyLock::new(|| serde_json::from_str(TABLE).expect("shortcuts.json"));
    &PARSED
}

/// ¿Vale `combo` como atajo? Lleva Ctrl o Alt, o es una tecla F; no es del sistema ni de las que
/// mueven el cursor o borran al escribir. Las fijas se miran aparte: dependen de dónde vale la orden.
pub fn allowed(combo: &str, mac: bool) -> bool {
    let mut key = combo;
    let mut mods = [false; 3];
    for (on, name) in mods.iter_mut().zip(["Ctrl+", "Alt+", "Shift+"]) {
        if let Some(rest) = key.strip_prefix(name) {
            *on = true;
            key = rest;
        }
    }
    let [ctrl, alt, shift] = mods;
    if let Some(n) = key.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()) {
        // F10 abre el menú de la ventana; con Mayús, el contextual. Alt+F4 la cierra.
        return key == format!("F{n}") && (1..=24).contains(&n) && n != 10 && !(alt && n == 4);
    }
    if !ctrl && !alt {
        return false;
    }
    match key {
        "Tab" => ctrl && !alt,
        "Space" => ctrl,
        "Up" | "Down" | "Left" | "Right" | "Home" | "End" | "PageUp" | "PageDown" => alt,
        _ => {
            let mut chars = key.chars();
            let (Some(c), None) = (chars.next(), chars.next()) else { return false };
            // Las letras, en mayúscula; `º` y `ª` no la tienen y valen como están.
            if c.is_whitespace() || c.is_control() || !c.to_uppercase().eq([c]) {
                return false;
            }
            // Un signo se guarda por lo que escribe: el Mayús que haga falta para escribirlo no cuenta.
            let sign = !c.is_alphabetic();
            !(sign && shift) && !(mac && ctrl && !alt && c == 'Q')
        }
    }
}

/// ¿La tecla `combo` es una de las fijas donde vale una orden de ámbito `scope`?
fn is_fixed(combo: &str, scope: Scope) -> bool {
    table().fixed.iter().any(|f| {
        let shared = match scope {
            Scope::General => true,
            Scope::Code => matches!(f.scope, FixedScope::All | FixedScope::Code),
            Scope::Write => matches!(f.scope, FixedScope::All | FixedScope::Page),
        };
        shared && f.keys.iter().any(|k| k == combo)
    })
}

/// Los atajos del usuario que valen: fuera quedan, cada uno por su cuenta, las órdenes que no
/// existen, las combinaciones no admitidas o fijas, las repetidas y las que ya son las de fábrica.
pub fn sanitize(v: &Value) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    for (id, combo) in v.as_object().into_iter().flatten() {
        let (Some(order), Some(combo)) = (table().orders.iter().find(|o| o.id == *id), combo.as_str()) else { continue };
        let factory = order.key == combo && !(order.nomac && cfg!(target_os = "macos"));
        let taken = !combo.is_empty() && out.values().any(|k| k == combo);
        let valid = combo.is_empty() || allowed(combo, cfg!(target_os = "macos")) && !is_fixed(combo, order.scope);
        if valid && !taken && !factory {
            out.insert(id.clone(), combo.to_string());
        }
    }
    out
}

/// La tecla de cada orden (`""`: sin atajo): la del usuario y, si no la cambió, la de fábrica,
/// salvo que el usuario se la haya dado a otra.
pub fn effective(user: &BTreeMap<String, String>, mac: bool) -> BTreeMap<String, String> {
    let key = |o: &Order| match user.get(&o.id) {
        Some(k) => k.clone(),
        None if (mac && o.nomac) || user.values().any(|k| *k == o.key) => String::new(),
        None => o.key.clone(),
    };
    table().orders.iter().map(|o| (o.id.clone(), key(o))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn user(v: Value) -> BTreeMap<String, String> {
        sanitize(&v)
    }

    #[test]
    fn defaults_do_not_collide() {
        for mac in [false, true] {
            let keys = effective(&BTreeMap::new(), mac);
            assert_eq!(keys.len(), table().orders.len(), "ids repetidos");
            for o in &table().orders {
                let key = if mac && o.nomac { "" } else { o.key.as_str() };
                assert_eq!(keys[&o.id], key, "{} (mac: {mac})", o.id);
                assert!(o.key.is_empty() || allowed(&o.key, mac), "{}: {}", o.id, o.key);
            }
        }
    }

    #[test]
    fn every_label_exists_and_only_general_orders_have_a_message() {
        let texts = crate::i18n::flat_json();
        let texts: BTreeMap<String, Value> = serde_json::from_str(&texts).unwrap();
        for o in &table().orders {
            assert!(texts.contains_key(&o.label), "{}", o.label);
            assert!(o.within.as_ref().is_none_or(|l| texts.contains_key(l)), "{:?}", o.within);
            assert_eq!(o.msg.is_some(), o.scope == Scope::General, "{}", o.id);
        }
        for f in &table().fixed {
            assert!(texts.contains_key(&f.label), "{}", f.label);
        }
    }

    #[test]
    fn cases_are_judged_alike() {
        let cases: Vec<(String, bool)> = serde_json::from_str(include_str!("shortcut-cases.json")).unwrap();
        for (combo, want) in cases {
            assert_eq!(allowed(&combo, false), want, "{combo}");
        }
        assert!(allowed("Ctrl+Q", false) && !allowed("Ctrl+Q", true), "Cmd+Q es del sistema");
    }

    #[test]
    fn bad_entries_are_ignored_alone() {
        let got = user(json!({
            "duplicate": "Ctrl+K", "nope": "Ctrl+1", "save": "S", "open": "Ctrl+C", "lower": "Ctrl+K",
            "upper": 3, "goto": "Ctrl+G", "help": "", "find": "Alt+Up", "publish": "Alt+Up"
        }));
        let want = [("duplicate", "Ctrl+K"), ("find", "Alt+Up"), ("help", "")];
        assert_eq!(got, want.map(|(a, b)| (a.to_string(), b.to_string())).into());
        for bad in [json!(5), json!("x"), json!(null), json!([1])] {
            assert!(user(bad).is_empty());
        }
    }

    #[test]
    fn the_users_key_wins_over_a_default() {
        let keys = effective(&user(json!({ "duplicate": "Ctrl+S" })), false);
        assert_eq!((keys["duplicate"].as_str(), keys["save"].as_str()), ("Ctrl+S", ""));
        // La tecla que se suelta queda libre para otra orden, y volver a la de fábrica no se guarda.
        let keys = effective(&user(json!({ "duplicate": "Ctrl+K", "lower": "Ctrl+D" })), false);
        assert_eq!((keys["duplicate"].as_str(), keys["lower"].as_str()), ("Ctrl+K", "Ctrl+D"));
        assert!(user(json!({ "duplicate": "Ctrl+D" })).is_empty());
    }

    #[test]
    fn prefs_carry_the_shortcuts() {
        let p = crate::prefs::Prefs::from_value(&json!({ "tab_size": 4, "shortcuts": { "save": "x", "duplicate": "Ctrl+K" } }));
        assert_eq!(p.tab_size, 4);
        assert_eq!(p.shortcuts.len(), 1);
        assert!(crate::prefs::Prefs::default().shortcuts.is_empty());
    }
}
