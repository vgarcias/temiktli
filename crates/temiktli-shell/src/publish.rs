//! La ventana «Publicar»: comparar el sitio con el servidor, revisar y sincronizar (Fase 37).

use crate::*;
use serde_json::Value;

impl App {
    pub(crate) fn remote_msg(&mut self, _msg: Value) {}

    pub(crate) fn remote_done(&mut self, _run: u64, _msg: Value) {}
}
