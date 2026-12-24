//! La ventana «Git», con el Git instalado en el equipo (Fase 37).

use crate::*;
use serde_json::Value;

impl App {
    pub(crate) fn git_msg(&mut self, _msg: Value) {}

    pub(crate) fn git_done(&mut self, _run: u64, _msg: Value) {}
}
