//! Las ventanas de herramienta (comparar, publicar, conexiones, Git): una por herramienta, propias
//! y no modales, como Preferencias. Aquí solo está lo común; cada herramienta vive en su archivo.
//!
//! La página manda `Tool { tool, msg }` (`toolSend` en `tool.js`) y su archivo lo atiende en
//! `<herramienta>_msg`. El trabajo lento va en un hilo (`tool_work`), que contesta con
//! `ToolDone`: llega a `<herramienta>_done`. Lo que se enseña se manda con `push_tool`.

use crate::*;
use serde_json::Value;

pub(crate) const DIFF: &str = "diff";
pub(crate) const REMOTE: &str = "remote";
pub(crate) const CONNECTIONS: &str = "connections";
pub(crate) const GIT: &str = "git";

const TOOL_CSS: &str = include_str!("../assets/tool.css");
const TOOL_JS: &str = include_str!("../assets/tool.js");
const DIFFVIEW_JS: &str = include_str!("../assets/diffview.js");

/// Cada herramienta y su página.
pub(crate) const TOOLS: [(&str, &str); 4] = [
    (DIFF, include_str!("../assets/tool-diff.html")),
    (REMOTE, include_str!("../assets/tool-remote.html")),
    (CONNECTIONS, include_str!("../assets/tool-connections.html")),
    (GIT, include_str!("../assets/tool-git.html")),
];

const TOOL_LOGICAL: (f64, f64) = (900.0, 600.0);
const TOOL_MIN_LOGICAL: (f64, f64) = (520.0, 320.0);

/// Una ventana abierta. El webview se suelta antes que su ventana: el orden de los campos importa.
pub(crate) struct ToolView {
    pub name: &'static str,
    pub view: WebView,
    pub window: Window,
}

/// El nombre fijo de la herramienta, si existe.
pub(crate) fn tool_name(name: &str) -> Option<&'static str> {
    TOOLS.iter().find(|(n, _)| *n == name).map(|(n, _)| *n)
}

pub(crate) fn tool_page(name: &str, prefs: &Prefs) -> String {
    let src = TOOLS.iter().find(|(n, _)| *n == name).map_or("", |(_, src)| src);
    with_i18n(src, prefs).replacen("/*TOOL_CSS*/", TOOL_CSS, 1).replacen("/*TOOL_JS*/", TOOL_JS, 1).replacen("/*DIFFVIEW_JS*/", DIFFVIEW_JS, 1)
}

impl App {
    /// Pide abrir la ventana de `tool` (o traerla al frente). Se abre al acabar el mensaje actual.
    pub(crate) fn open_tool(&mut self, tool: &str) {
        self.close_menu();
        if let Some(name) = tool_name(tool)
            && !self.want_tools.contains(&name)
        {
            self.want_tools.push(name);
        }
    }

    pub(crate) fn close_tool(&mut self, tool: &str) {
        self.tools.retain(|t| t.name != tool);
    }

    /// Manda `data` a la ventana de `tool`, si está abierta (`window.__tool.update`).
    pub(crate) fn push_tool(&self, tool: &str, data: &Value) {
        if let Some(t) = self.tools.iter().find(|t| t.name == tool) {
            eval(&t.view, &format!("window.__tool && window.__tool.update({data})"));
        }
    }

    /// Hace `work` en un hilo; su resultado llega a `tool_done` con el mismo `run`, para poder
    /// descartar una respuesta que ya no interesa.
    pub(crate) fn tool_work(&self, tool: &'static str, run: u64, work: impl FnOnce() -> Value + Send + 'static) -> std::io::Result<()> {
        let proxy = self.proxy.clone();
        std::thread::Builder::new().stack_size(16 << 20).spawn(move || {
            let _ = proxy.send_event(FromWebview::ToolDone { tool: tool.to_string(), run, msg: work() });
        })?;
        Ok(())
    }

    pub(crate) fn tool_msg(&mut self, tool: &str, msg: Value) {
        match tool {
            DIFF => self.diff_msg(msg),
            REMOTE => self.remote_msg(msg),
            CONNECTIONS => self.connections_msg(msg),
            GIT => self.git_msg(msg),
            // La lista de trabajo por recuperar no tiene ventana: es un menú.
            recovery::TOOL => self.recovery_msg(msg),
            sass::TOOL => self.sass_msg(msg),
            spell::TOOL => self.spell_msg(msg),
            _ => {}
        }
    }

    pub(crate) fn tool_done(&mut self, tool: &str, run: u64, msg: Value) {
        match tool {
            DIFF => self.diff_done(run, msg),
            REMOTE => self.remote_done(run, msg),
            CONNECTIONS => self.connections_done(run, msg),
            GIT => self.git_done(run, msg),
            sass::TOOL => self.sass_done(run, msg),
            spell::TOOL => self.spell_done(run, msg),
            _ => {}
        }
    }

    /// Se acaba de guardar `path` (página, hoja o cualquier pestaña): lo que haya que hacer después.
    pub(crate) fn after_saved(&mut self, path: &Path) {
        self.diff_saved(path);
        self.sass_saved(path);
        self.git_saved();
    }
}

/// Abre las ventanas pedidas con `open_tool`, o las trae al frente.
pub(crate) fn show_tools(app: &mut App, main: &Window, target: &EventLoopWindowTarget<FromWebview>, proxy: &EventLoopProxy<FromWebview>) {
    for name in std::mem::take(&mut app.want_tools) {
        if let Some(open) = app.tools.iter().find(|t| t.name == name) {
            open.window.set_minimized(false);
            open.window.set_focus();
            let _ = open.view.focus();
            continue;
        }
        match build_tool(app, name, main, target, proxy) {
            Ok(tool) => app.tools.push(tool),
            Err(e) => {
                app.status = t!("status.tool_window_failed", error = e);
                app.status_seq += 1;
                app.push_state();
            }
        }
    }
}

fn build_tool(app: &App, name: &'static str, main: &Window, target: &EventLoopWindowTarget<FromWebview>, proxy: &EventLoopProxy<FromWebview>) -> Result<ToolView, String> {
    let (outer, at) = (main.outer_size(), main.outer_position().unwrap_or_default());
    let (size, min, (x, y)) =
        window_placement(TOOL_LOGICAL, TOOL_MIN_LOGICAL, app.prefs.ui_factor(), main.scale_factor(), ((at.x, at.y), (outer.width, outer.height)), monitor_work_area(main));
    let builder = WindowBuilder::new()
        .with_title(t(&format!("tool.{name}.title")))
        .with_window_icon(window_icon())
        .with_inner_size(size)
        .with_min_inner_size(min)
        .with_theme(window_theme(&app.prefs))
        .with_position(tao::dpi::PhysicalPosition::new(x, y));
    #[cfg(windows)]
    let builder = {
        use tao::platform::windows::{WindowBuilderExtWindows, WindowExtWindows};
        builder.with_owner_window(main.hwnd())
    };
    let window = builder.build(target).map_err(|e| e.to_string())?;
    let proxy = proxy.clone();
    let view = webview_builder()
        .with_html(tool_page(name, &app.prefs))
        .with_ipc_handler(move |req| forward(&proxy, req.body()))
        .build(&window)
        .map_err(|e| e.to_string())?;
    let _ = view.zoom(app.prefs.ui_factor());
    Ok(ToolView { name, view, window })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_page_is_whole_and_uses_the_shared_colors_and_texts() {
        for (name, src) in TOOLS {
            let page = tool_page(name, &Prefs::default());
            for mark in ["/*I18N_JS*/", "/*THEME_CSS*/", "/*TOOL_CSS*/", "/*TOOL_JS*/"] {
                assert!(src.contains(mark) && !page.contains(mark), "{name}: {mark}");
            }
            assert!(src.contains(&format!("data-tool=\"{name}\"")) && !src.contains(":root"), "{name}");
            assert_ne!(t(&format!("tool.{name}.title")), format!("tool.{name}.title"));
        }
        assert_eq!((tool_name("diff"), tool_name("otra")), (Some(DIFF), None));
    }

    /// La página que se edita es ajena: no puede mandar órdenes a las herramientas.
    #[test]
    fn the_canvas_cannot_command_the_tools() {
        for body in [
            r#"{"type":"Tool","tool":"diff","msg":{"op":"push"},"v":1}"#,
            r#"{"type":"Tool","tool":"diff","msg":{}}"#,
            r#"{"type":"Tool","tool":"sass","msg":{"op":"compile"},"v":1}"#,
            r#"{"type":"Tool","tool":"git","msg":{"op":"push"},"v":1}"#,
            r#"{"type":"Tool","tool":"remote","msg":{"op":"sync"},"v":1}"#,
            r#"{"type":"Tool","tool":"connections","msg":{"op":"save"},"v":1}"#,
            r#"{"type":"OpenTool","tool":"diff","v":1}"#,
            r#"{"type":"CloseTool","tool":"diff"}"#,
        ] {
            assert!(canvas_message(body).is_err(), "{body}");
        }
    }
}
