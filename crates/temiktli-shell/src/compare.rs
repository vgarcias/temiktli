//! La ventana «Comparar»: dos textos lado a lado (Fase 37).

use crate::*;
use serde_json::Value;

/// Un lado de la comparación: cómo se llama y su texto.
#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub(crate) struct DiffSide {
    pub title: String,
    pub text: String,
}

impl App {
    /// Abre la ventana con `left` (lo de antes) y `right` (lo de ahora). La usan también publicar y Git.
    #[allow(dead_code)]
    pub(crate) fn show_diff(&mut self, left: DiffSide, right: DiffSide) {
        self.diff = Some((left, right));
        self.open_tool(tools::DIFF);
    }

    pub(crate) fn diff_msg(&mut self, _msg: Value) {}

    pub(crate) fn diff_done(&mut self, _run: u64, _msg: Value) {}
}
