//! Los archivos abiertos frente al disco: qué se leyó de cada uno y si otro programa lo cambió.

use super::*;
use std::hash::{DefaultHasher, Hasher};
use std::io::ErrorKind;
use std::time::SystemTime;

/// La huella de un archivo: con la fecha y el tamaño se ve deprisa si pudo cambiar; con el
/// contenido, si de verdad cambió.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DiskMark {
    modified: Option<SystemTime>,
    len: u64,
    hash: u64,
}

impl DiskMark {
    /// La de `path`, recién leído o escrito con `bytes`.
    pub(crate) fn of(path: &Path, bytes: &[u8]) -> DiskMark {
        DiskMark::dated(modified(path), bytes)
    }

    fn dated(modified: Option<SystemTime>, bytes: &[u8]) -> DiskMark {
        let mut hasher = DefaultHasher::new();
        hasher.write(bytes);
        DiskMark { modified, len: bytes.len() as u64, hash: hasher.finish() }
    }

    /// ¿Es el mismo contenido, aunque la fecha sea otra?
    pub(crate) fn same_content(&self, other: &DiskMark) -> bool {
        self.len == other.len && self.hash == other.hash
    }
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Los bytes de `path` y su huella. La fecha se toma antes de leer: si el archivo cambia entre
/// medias, la próxima comprobación lo ve.
fn read_bytes(path: &Path) -> std::io::Result<(Vec<u8>, DiskMark)> {
    let date = modified(path);
    let bytes = std::fs::read(path)?;
    let mark = DiskMark::dated(date, &bytes);
    Ok((bytes, mark))
}

/// Como `encoding::read`, con la huella de los mismos bytes.
pub(crate) fn read(path: &Path) -> std::io::Result<(Option<(String, FileEncoding)>, DiskMark)> {
    let (bytes, mark) = read_bytes(path)?;
    Ok((encoding::decode(&path.to_string_lossy(), &bytes), mark))
}

/// Lo que una pestaña sabe de su archivo.
#[derive(Clone, Debug, Default)]
pub(crate) struct DiskState {
    /// Lo último que se leyó o se escribió. `None`: el archivo no existe.
    pub(crate) known: Option<DiskMark>,
    /// La versión de otro programa por la que ya se preguntó, sin que se aceptara ni se
    /// descartara: no se vuelve a preguntar por ella hasta que se guarde.
    pub(crate) asked: Option<DiskMark>,
}

/// Qué le pasó a un archivo desde la última vez que se leyó o se escribió.
#[derive(Debug)]
pub(crate) enum DiskChange {
    Same,
    Changed(DiskMark),
    Gone,
    /// No se pudo mirar: el motivo.
    Unreadable(String),
}

impl DiskState {
    /// Compara `path` con lo que se sabe de él. `deep`: también el contenido cuando la fecha y el
    /// tamaño coinciden (antes de guardar).
    pub(crate) fn check(&mut self, path: &Path, deep: bool) -> DiskChange {
        let missing = |known: &Option<DiskMark>| if known.is_some() { DiskChange::Gone } else { DiskChange::Same };
        let meta = match std::fs::metadata(path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == ErrorKind::NotFound => return missing(&self.known),
            Err(e) => return DiskChange::Unreadable(e.to_string()),
        };
        let looks_same = |k: &DiskMark| k.modified.is_some() && k.modified == meta.modified().ok() && k.len == meta.len();
        if !deep && self.known.as_ref().is_some_and(looks_same) {
            return DiskChange::Same;
        }
        match read_bytes(path) {
            Ok((_, mark)) if self.known.as_ref().is_some_and(|k| k.same_content(&mark)) => {
                self.known = Some(mark);
                DiskChange::Same
            }
            Ok((_, mark)) => DiskChange::Changed(mark),
            Err(e) if e.kind() == ErrorKind::NotFound => missing(&self.known),
            Err(e) => DiskChange::Unreadable(e.to_string()),
        }
    }

    /// ¿Se preguntó ya por la versión `mark`?
    pub(crate) fn is_asked(&self, mark: &DiskMark) -> bool {
        self.asked.as_ref().is_some_and(|a| a.same_content(mark))
    }

    /// Lo que hay en el disco es ya lo que se sabe: se leyó, se escribió o se decidió sobre ello.
    pub(crate) fn settle(&mut self, mark: Option<DiskMark>) {
        self.known = mark;
        self.asked = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File};

    fn file(name: &str, bytes: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tk-disk-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    fn known(path: &Path) -> DiskState {
        let mut state = DiskState::default();
        state.settle(Some(DiskMark::of(path, &fs::read(path).unwrap())));
        state
    }

    fn set_date(path: &Path, date: SystemTime) {
        File::options().write(true).open(path).unwrap().set_modified(date).unwrap();
    }

    fn date(path: &Path) -> SystemTime {
        fs::metadata(path).unwrap().modified().unwrap()
    }

    #[test]
    fn our_own_write_is_not_a_change() {
        let path = file("propia.css", b"uno");
        let mut state = known(&path);
        assert!(matches!(state.check(&path, false), DiskChange::Same));
        assert!(matches!(state.check(&path, true), DiskChange::Same));
    }

    #[test]
    fn a_new_date_with_the_same_bytes_is_not_a_change() {
        let path = file("fecha.css", b"uno");
        let mut state = known(&path);
        let later = date(&path) + Duration::from_secs(60);
        set_date(&path, later);
        assert!(matches!(state.check(&path, false), DiskChange::Same));
        assert_eq!(state.known.unwrap().modified, Some(later), "la próxima vez basta con la fecha");
    }

    #[test]
    fn other_content_is_a_change() {
        let path = file("otro.css", b"uno");
        let mut state = known(&path);
        fs::write(&path, b"otro").unwrap();
        let DiskChange::Changed(mark) = state.check(&path, false) else { panic!("no se vio el cambio") };
        assert!(mark.same_content(&DiskMark::of(&path, b"otro")));
        // Sin resolverlo, sigue cambiado.
        assert!(matches!(state.check(&path, false), DiskChange::Changed(_)));
    }

    #[test]
    fn same_size_and_date_is_only_seen_in_depth() {
        let path = file("igual.css", b"uno");
        let mut state = known(&path);
        let before = date(&path);
        fs::write(&path, b"dos").unwrap();
        set_date(&path, before);
        assert!(matches!(state.check(&path, false), DiskChange::Same));
        assert!(matches!(state.check(&path, true), DiskChange::Changed(_)));
    }

    #[test]
    fn a_missing_file_is_gone_once() {
        let path = file("borrado.css", b"uno");
        let mut state = known(&path);
        fs::remove_file(&path).unwrap();
        assert!(matches!(state.check(&path, false), DiskChange::Gone));
        state.settle(None);
        assert!(matches!(state.check(&path, false), DiskChange::Same));
        fs::write(&path, b"uno").unwrap();
        assert!(matches!(state.check(&path, false), DiskChange::Changed(_)));
    }

    #[test]
    fn a_folder_in_its_place_is_unreadable() {
        let path = file("carpeta.css", b"uno");
        let mut state = known(&path);
        fs::remove_file(&path).unwrap();
        fs::create_dir_all(&path).unwrap();
        assert!(matches!(state.check(&path, true), DiskChange::Unreadable(_)));
        fs::remove_dir(&path).unwrap();
    }

    #[test]
    fn a_version_already_asked_about_is_remembered() {
        let path = file("preguntado.css", b"uno");
        let (one, two) = (DiskMark::of(&path, b"uno"), DiskMark::of(&path, b"dos"));
        let mut state = DiskState { known: None, asked: Some(one.clone()) };
        assert!(state.is_asked(&one) && !state.is_asked(&two));
        state.settle(Some(two));
        assert!(!state.is_asked(&one), "resuelto, no queda nada preguntado");
    }

    #[test]
    fn reading_gives_the_mark_of_what_was_read() {
        let path = file("leido.css", b"/* ni\xf1o */");
        let (read, mark) = read(&path).unwrap();
        assert_eq!(read.unwrap().0, "/* niño */");
        assert_eq!(mark, DiskMark::of(&path, b"/* ni\xf1o */"));
    }
}
