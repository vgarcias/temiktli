//! El corrector ortográfico, en el código y en el lienzo (Fase 37). No tiene ventana propia.

use crate::*;
use serde_json::Value;

pub(crate) const TOOL: &str = "spell";

impl App {
    pub(crate) fn spell_msg(&mut self, _msg: Value) {}

    pub(crate) fn spell_done(&mut self, _run: u64, _msg: Value) {}
}
