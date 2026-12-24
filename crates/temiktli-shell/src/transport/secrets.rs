//! Las contraseñas y frases de paso: en el almacén del sistema o, si no lo hay o el usuario no
//! quiso guardarlas, solo en memoria mientras dura la sesión.
//!
//! El almacén es sustituible. Las pruebas usan siempre uno en memoria, y también la aplicación
//! cuando la maneja la prueba de extremo a extremo (solo en compilaciones de depuración: en una
//! versión publicada no hay forma de cambiarlo desde fuera).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

pub(crate) trait Store: Send + Sync {
    fn get(&self, account: &str) -> Result<Option<String>, ()>;
    fn set(&self, account: &str, secret: &str) -> Result<(), ()>;
    fn delete(&self, account: &str) -> Result<(), ()>;
}

#[derive(Default)]
pub(crate) struct Memory(Mutex<HashMap<String, String>>);

impl Memory {
    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<String, String>> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }
}

impl Store for Memory {
    fn get(&self, account: &str) -> Result<Option<String>, ()> {
        Ok(self.map().get(account).cloned())
    }
    fn set(&self, account: &str, secret: &str) -> Result<(), ()> {
        self.map().insert(account.to_string(), secret.to_string());
        Ok(())
    }
    fn delete(&self, account: &str) -> Result<(), ()> {
        self.map().remove(account);
        Ok(())
    }
}

/// El almacén de contraseñas del sistema. Sus errores no se enseñan: podrían llevar el secreto.
struct System;

impl System {
    fn entry(account: &str) -> Result<keyring::Entry, ()> {
        keyring::Entry::new("Temiktli", account).map_err(|_| ())
    }
}

impl Store for System {
    fn get(&self, account: &str) -> Result<Option<String>, ()> {
        match Self::entry(account)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(()),
        }
    }
    fn set(&self, account: &str, secret: &str) -> Result<(), ()> {
        Self::entry(account)?.set_password(secret).map_err(|_| ())
    }
    fn delete(&self, account: &str) -> Result<(), ()> {
        match Self::entry(account)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(()),
        }
    }
}

static STORE: LazyLock<Box<dyn Store>> = LazyLock::new(|| {
    let driven = cfg!(test) || (cfg!(debug_assertions) && std::env::var_os("TEMIKTLI_DEVTOOLS_PORT").is_some());
    if driven { Box::new(Memory::default()) } else { Box::new(System) }
});
static SESSION: LazyLock<Memory> = LazyLock::new(Memory::default);

/// Dónde está guardado el secreto de una conexión.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kept {
    No,
    Session,
    Stored,
}

fn lookup_in(store: &dyn Store, session: &Memory, account: &str) -> Option<String> {
    session.get(account).ok().flatten().or_else(|| store.get(account).ok().flatten())
}

/// Guarda `secret`; con `remember`, en el almacén. Dice dónde quedó: si el almacén falla, en la
/// sesión.
fn keep_in(store: &dyn Store, session: &Memory, account: &str, secret: &str, remember: bool) -> Kept {
    if remember && store.set(account, secret).is_ok() {
        let _ = session.delete(account);
        return Kept::Stored;
    }
    let _ = store.delete(account);
    let _ = session.set(account, secret);
    Kept::Session
}

pub(crate) fn lookup(account: &str) -> Option<String> {
    lookup_in(STORE.as_ref(), &SESSION, account)
}

pub(crate) fn keep(account: &str, secret: &str, remember: bool) -> Kept {
    keep_in(STORE.as_ref(), &SESSION, account, secret, remember)
}

pub(crate) fn kept(account: &str) -> Kept {
    if SESSION.get(account).ok().flatten().is_some() {
        Kept::Session
    } else if STORE.get(account).ok().flatten().is_some() {
        Kept::Stored
    } else {
        Kept::No
    }
}

pub(crate) fn forget(account: &str) {
    let _ = SESSION.delete(account);
    let _ = STORE.delete(account);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un sistema sin almacén: todo falla.
    struct Broken;
    impl Store for Broken {
        fn get(&self, _: &str) -> Result<Option<String>, ()> {
            Err(())
        }
        fn set(&self, _: &str, _: &str) -> Result<(), ()> {
            Err(())
        }
        fn delete(&self, _: &str) -> Result<(), ()> {
            Err(())
        }
    }

    #[test]
    fn without_a_store_the_secret_lives_only_in_this_session() {
        let session = Memory::default();
        assert_eq!(keep_in(&Broken, &session, "a", "s3creto", true), Kept::Session);
        assert_eq!(lookup_in(&Broken, &session, "a").as_deref(), Some("s3creto"));
        assert_eq!(lookup_in(&Broken, &session, "b"), None);
    }

    #[test]
    fn not_remembering_removes_what_was_stored() {
        let (store, session) = (Memory::default(), Memory::default());
        assert_eq!(keep_in(&store, &session, "a", "uno", true), Kept::Stored);
        assert_eq!(keep_in(&store, &session, "a", "dos", false), Kept::Session);
        assert_eq!(store.get("a"), Ok(None));
        assert_eq!(lookup_in(&store, &session, "a").as_deref(), Some("dos"));
        assert_eq!(keep_in(&store, &session, "a", "tres", true), Kept::Stored);
        assert_eq!(session.get("a"), Ok(None));
    }
}
