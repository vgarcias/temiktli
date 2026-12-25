//! La ventana «Conexiones»: crear, cambiar, borrar y probar las conexiones del sitio abierto
//! (Fase 37). La página solo sabe si hay un secreto guardado, nunca cuál; y solo puede aceptar la
//! huella que el propio programa vio al probar.
//!
//! El almacén de contraseñas y la red van en un hilo (`tool_work`), que devuelve el estado entero.

use crate::transport::{self, Connection, Protocol, RemoteError, secrets};
use crate::*;
use serde_json::{Value, json};

#[derive(Default)]
pub(crate) struct State {
    run: u64,
    /// Hay algo en marcha: hasta que acabe no se admite otra cosa.
    busy: bool,
    /// La huella desconocida o distinta de la última prueba, y la conexión que la recibió.
    found: Option<(Connection, String)>,
}

/// Lo que hay que hacer en el almacén antes de contar cómo queda.
struct Secrets {
    forget: Option<String>,
    keep: Option<(String, String, bool)>,
}

/// Lo que viaja al hilo.
struct Job {
    connections: Vec<Connection>,
    selected: String,
    secrets: Secrets,
    test: Option<Connection>,
}

fn test(connection: &Connection) -> Value {
    let id = &connection.id;
    match transport::connect(connection).and_then(|mut remote| remote.list("").map(drop)) {
        Ok(()) => json!({ "id": id, "status": "ok" }),
        Err(RemoteError::Auth) => json!({ "id": id, "status": "auth" }),
        Err(RemoteError::HostKey { found, known }) => json!({ "id": id, "status": "hostkey", "found": found, "known": known }),
        Err(RemoteError::NotFound) => json!({ "id": id, "status": "error", "message": t("tool.connections.error.remote_missing") }),
        Err(RemoteError::TooMuch) => json!({ "id": id, "status": "error", "message": t("tool.connections.error.too_much") }),
        Err(RemoteError::Other(message)) => json!({ "id": id, "status": "error", "message": message }),
    }
}

fn run_job(job: Job, mut reply: Value) -> Value {
    if let Some(account) = &job.secrets.forget {
        secrets::forget(account);
    }
    if let Some((account, secret, remember)) = &job.secrets.keep {
        // Pedida al almacén y no está ahí: no lo hay.
        if secrets::keep(account, secret, *remember) == secrets::Kept::Session && *remember {
            reply["notice"] = json!(t("tool.connections.no_store"));
        }
    }
    if let Some(connection) = &job.test {
        reply["test"] = test(connection);
    }
    let list: Vec<Value> = job
        .connections
        .iter()
        .map(|c| {
            let secret = match secrets::kept(&c.account()) {
                secrets::Kept::No => "no",
                secrets::Kept::Session => "session",
                secrets::Kept::Stored => "stored",
            };
            json!({
                "id": c.id, "name": c.name, "protocol": c.protocol, "host": c.host, "port": c.port, "user": c.user,
                "key_file": c.key_file, "remote_dir": c.remote_dir, "fingerprint": c.fingerprint, "secret": secret,
            })
        })
        .collect();
    reply["connections"] = json!(list);
    reply["selected"] = json!(job.selected);
    reply
}

/// La conexión que describe el formulario.
fn from_form(msg: &Value) -> Result<Connection, String> {
    let text = |key: &str| msg[key].as_str().unwrap_or_default().trim().to_string();
    let protocol = if msg["protocol"] == "ftps" { Protocol::Ftps } else { Protocol::Sftp };
    let port = match text("port") {
        p if p.is_empty() => None,
        p => Some(p.parse::<u16>().ok().filter(|p| *p > 0).ok_or_else(|| t("tool.connections.error.port"))?),
    };
    let key_file = (protocol == Protocol::Sftp && msg["auth"] == "key").then(|| text("key_file"));
    if key_file.as_deref() == Some("") {
        return Err(t("tool.connections.error.key_missing"));
    }
    let mut connection = Connection {
        id: text("id"),
        name: text("name"),
        protocol,
        host: text("host"),
        port,
        user: text("user"),
        key_file,
        remote_dir: text("remote_dir"),
        ..Connection::default()
    };
    transport::check_connection(&connection)?;
    if connection.name.is_empty() {
        connection.name = connection.host.clone();
    }
    Ok(connection)
}

/// ¿Es el mismo servidor y la misma cuenta? Si no, la huella aceptada deja de valer.
fn same_target(a: &Connection, b: &Connection) -> bool {
    a.protocol == b.protocol && a.user == b.user && a.host.eq_ignore_ascii_case(&b.host) && a.port_or_default() == b.port_or_default()
}

fn new_id() -> String {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    format!("{nanos:x}-{:x}", std::process::id())
}

impl App {
    fn connections_say(&self, text: String) {
        self.push_tool(tools::CONNECTIONS, &json!({ "type": "notice", "notice": text }));
    }

    /// Cambia las conexiones de `config.json` con `change`; devuelve las del sitio `site`.
    fn connections_write(&self, site: &Path, change: impl FnOnce(&mut Vec<Connection>)) -> Result<Vec<Connection>, String> {
        let path = self.config_path.clone().ok_or_else(|| t("tool.connections.no_storage"))?;
        let mut cfg = config::load(&path);
        change(&mut cfg.connections);
        config::save(&path, &cfg).map_err(|e| t!("tool.connections.save_failed", error = e))?;
        Ok(transport::connections_in(&path, site))
    }

    fn connections_start(&mut self, job: Job, reply: Value) {
        self.connections.run += 1;
        self.connections.busy = true;
        let testing = job.test.as_ref().map(|c| c.id.clone());
        self.push_tool(tools::CONNECTIONS, &json!({ "type": "busy", "testing": testing.is_some() }));
        if let Err(e) = self.tool_work(tools::CONNECTIONS, self.connections.run, move || run_job(job, reply)) {
            self.connections.busy = false;
            self.connections_say(e.to_string());
        }
    }

    pub(crate) fn connections_msg(&mut self, msg: Value) {
        let op = msg["op"].as_str().unwrap_or_default();
        if op == "ready" {
            self.connections.busy = false;
        }
        if self.connections.busy {
            return;
        }
        if op == "browse" {
            if let Some(file) = FileDialog::new().set_title(t("tool.connections.key_file")).pick_file() {
                self.push_tool(tools::CONNECTIONS, &json!({ "type": "key_file", "path": file.to_string_lossy() }));
            }
            return;
        }
        let Some(site) = self.site_root() else {
            self.push_tool(tools::CONNECTIONS, &json!({ "type": "nosite", "notice": t("tool.connections.no_site") }));
            return;
        };
        let site_name = site.to_string_lossy().into_owned();
        let mine = self.config_path.as_deref().map(|p| transport::connections_in(p, &site)).unwrap_or_default();
        let selected = msg["id"].as_str().unwrap_or_default().to_string();
        let old = mine.iter().find(|c| c.id == selected).cloned();
        let none = Secrets { forget: None, keep: None };
        let state = |connections: Vec<Connection>, selected: String| Job { connections, selected, secrets: Secrets { forget: None, keep: None }, test: None };
        let mut reply = json!({ "type": "state", "site": site_name, "notice": "" });
        // Lo que viene de un formulario de otro sitio no se guarda en este.
        if op != "ready" && msg["site"].as_str() != Some(&site_name) {
            reply["notice"] = json!(t("tool.connections.site_changed"));
            return self.connections_start(state(mine, String::new()), reply);
        }
        match op {
            "ready" => {
                let first = mine.first().map(|c| c.id.clone()).unwrap_or_default();
                self.connections_start(state(mine, first), reply);
            }
            "save" => {
                let mut new = match from_form(&msg) {
                    Ok(new) => new,
                    Err(e) => return self.connections_say(e),
                };
                new.site = site_name.clone();
                match &old {
                    Some(old) => {
                        new.fingerprint = old.fingerprint.clone().filter(|_| same_target(old, &new));
                        if !same_target(old, &new) && old.fingerprint.is_some() {
                            reply["notice"] = json!(t("tool.connections.target_changed"));
                        }
                    }
                    None => new.id = new_id(),
                }
                let saved = self.connections_write(&site, |all| match all.iter_mut().find(|c| c.id == new.id) {
                    Some(c) => *c = new.clone(),
                    None => all.push(new.clone()),
                });
                let saved = match saved {
                    Ok(saved) => saved,
                    Err(e) => return self.connections_say(e),
                };
                let account = new.account();
                let secret = msg["secret"].as_str().unwrap_or_default().to_string();
                let secrets = Secrets {
                    // El de antes no se manda a otro sitio: se borra.
                    forget: old.map(|c| c.account()).filter(|a| *a != account),
                    keep: (!secret.is_empty()).then(|| (account, secret, msg["remember"] == true)),
                };
                let test = (msg["test"] == true).then(|| new.clone());
                self.connections.found = None;
                self.connections_start(Job { connections: saved, selected: new.id, secrets, test }, reply);
            }
            "delete" => {
                let Some(old) = old else { return };
                match self.connections_write(&site, |all| all.retain(|c| c.id != old.id)) {
                    Ok(left) => {
                        let first = left.first().map(|c| c.id.clone()).unwrap_or_default();
                        let job = Job { secrets: Secrets { forget: Some(old.account()), ..none }, ..state(left, first) };
                        self.connections_start(job, reply);
                    }
                    Err(e) => self.connections_say(e),
                }
            }
            "forget" => {
                let Some(old) = old else { return };
                let job = Job { secrets: Secrets { forget: Some(old.account()), ..none }, ..state(mine, selected) };
                self.connections_start(job, reply);
            }
            // La primera huella se acepta; cambiar la guardada es otra orden.
            "accept" | "replace" => {
                let Some(old) = old else { return };
                let shown = msg["fingerprint"].as_str().unwrap_or_default();
                let seen = self.connections.found.as_ref().is_some_and(|(c, found)| *c == old && found == shown);
                if !seen || old.fingerprint.is_some() != (op == "replace") {
                    return;
                }
                let mut new = old.clone();
                new.fingerprint = Some(shown.to_string());
                match self.connections_write(&site, |all| {
                    if let Some(c) = all.iter_mut().find(|c| c.id == new.id) {
                        *c = new.clone();
                    }
                }) {
                    Ok(saved) => {
                        self.connections.found = None;
                        self.connections_start(Job { test: Some(new), ..state(saved, selected) }, reply);
                    }
                    Err(e) => self.connections_say(e),
                }
            }
            _ => {}
        }
    }

    pub(crate) fn connections_done(&mut self, run: u64, msg: Value) {
        if run != self.connections.run {
            return;
        }
        self.connections.busy = false;
        let test = &msg["test"];
        if test["status"] == "hostkey"
            && let (Some(found), Some(site)) = (test["found"].as_str(), self.site_root())
        {
            let mine = self.config_path.as_deref().map(|p| transport::connections_in(p, &site)).unwrap_or_default();
            self.connections.found = mine.into_iter().find(|c| test["id"] == c.id.as_str()).map(|c| (c, found.to_string()));
        }
        self.push_tool(tools::CONNECTIONS, &msg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form() -> Value {
        json!({ "id": "", "name": " ", "protocol": "sftp", "host": " ejemplo.org ", "port": "", "user": "ana", "auth": "password", "key_file": "olvidada", "remote_dir": "web" })
    }

    #[test]
    fn the_form_gives_a_connection_or_says_what_is_wrong() {
        let c = from_form(&form()).unwrap();
        assert_eq!((c.name.as_str(), c.host.as_str(), c.port, c.key_file), ("ejemplo.org", "ejemplo.org", None, None));
        for (key, value) in [("port", "0"), ("port", "70000"), ("port", "x"), ("host", ""), ("user", ""), ("remote_dir", "..")] {
            let mut bad = form();
            bad[key] = json!(value);
            assert!(from_form(&bad).is_err(), "{key}={value}");
        }
        let mut keyed = form();
        (keyed["auth"], keyed["key_file"]) = (json!("key"), json!(""));
        assert!(from_form(&keyed).is_err());
        keyed["protocol"] = json!("ftps");
        assert_eq!(from_form(&keyed).unwrap().key_file, None, "FTPS no entra con clave");
    }

    #[test]
    fn the_fingerprint_only_holds_for_the_same_server_and_account() {
        let base = from_form(&form()).unwrap();
        assert!(same_target(&base, &Connection { host: "EJEMPLO.org".into(), port: Some(22), name: "otra".into(), remote_dir: "x".into(), ..base.clone() }));
        for changed in [
            Connection { host: "otro.org".into(), ..base.clone() },
            Connection { port: Some(2222), ..base.clone() },
            Connection { user: "eva".into(), ..base.clone() },
            Connection { protocol: Protocol::Ftps, ..base.clone() },
        ] {
            assert!(!same_target(&base, &changed), "{changed:?}");
        }
    }

    #[test]
    fn what_goes_to_the_page_says_only_whether_there_is_a_secret() {
        let c = Connection { id: "pagina".into(), ..from_form(&form()).unwrap() };
        for (remember, kept) in [(true, "stored"), (false, "session")] {
            let secrets = Secrets { forget: None, keep: Some((c.account(), "no-debe-salir".into(), remember)) };
            let reply = run_job(Job { connections: vec![c.clone()], selected: c.id.clone(), secrets, test: None }, json!({}));
            assert_eq!(reply["connections"][0]["secret"], kept);
            assert!(!reply.to_string().contains("no-debe-salir"), "{reply}");
        }
        let secrets = Secrets { forget: Some(c.account()), keep: None };
        let reply = run_job(Job { connections: vec![c.clone()], selected: c.id.clone(), secrets, test: None }, json!({}));
        assert_eq!(reply["connections"][0]["secret"], "no");
    }
}
