//! La ventana «Comparar»: dos textos lado a lado (Fase 37).
//!
//! Cada lado sale de una pestaña (lo que se escribiría al guardarla), de un archivo del disco
//! (guardado, copia del original o del sitio) o de un texto dado (`show_diff`). Lo que hay en el
//! disco se lee y todo se compara en un hilo (`tool_work`); la página solo pinta.

use crate::tabs::TabId;
use crate::*;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use temiktli_core::diff::{self, Cell, Kind, Options, Seg};

/// Cada lado, como mucho: más no se compara.
const MAX_BYTES: u64 = 5 * 1024 * 1024;
/// Líneas de cada lado, como mucho (5 MB de líneas casi vacías serían millones de filas).
const MAX_LINES: usize = 200_000;
/// De una línea más larga que esto solo se mandan los alrededores de sus cambios.
const LINE_LIMIT: usize = 2000;
/// Plazo para comparar: pasado, el resultado es aproximado.
const TIME: Duration = Duration::from_secs(3);

/// Un lado de la comparación: cómo se llama y su texto.
#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub(crate) struct DiffSide {
    pub title: String,
    pub text: String,
}

/// De dónde sale un lado.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Source {
    Tab(TabId),
    Saved(PathBuf),
    Copy(PathBuf),
    Site(PathBuf, String),
    /// Un texto que no está en ningún sitio: su número, su nombre y él. Llega con `show_diff`, o es
    /// lo último que se tomó de una pestaña que se cerró.
    Given(usize, String, Arc<str>),
}

impl Source {
    fn id(&self) -> String {
        match self {
            Source::Tab(tab) => format!("t:{}", tab.encode()),
            Source::Saved(p) => format!("d:{}", p.display()),
            Source::Copy(p) => format!("c:{}", p.display()),
            Source::Site(_, rel) => format!("s:{rel}"),
            Source::Given(n, ..) => format!("g:{n}"),
        }
    }
}

struct Choice {
    group: &'static str,
    label: String,
    source: Source,
}

/// El texto de una pestaña comparada, para saber si después cambió.
enum Stamp {
    Page(u32),
    File(String),
}

/// Lo que enseña la ventana «Comparar».
#[derive(Default)]
pub(crate) struct Compare {
    sides: Option<[Source; 2]>,
    opts: Options,
    /// De cada pestaña comparada, su nombre y el texto que se tomó: lo que queda si se cierra.
    taken: [(String, Arc<str>); 2],
    /// Cómo estaba cada pestaña comparada cuando se tomó su texto.
    stamps: [Option<Stamp>; 2],
    stale: [Option<String>; 2],
    run: u64,
    busy: bool,
    result: Option<Value>,
    /// Las pestañas y archivos ofrecidos la última vez.
    listed: (Vec<TabId>, usize),
}

/// Lo que el hilo tiene que leer para un lado.
enum Input {
    Text(Arc<str>),
    /// El archivo y el nombre con el que se decide su codificación.
    File(PathBuf, String),
    InSite(PathBuf, String),
}

fn load(input: &Input, title: &str) -> Result<Arc<str>, String> {
    let too_big = || t!("tool.diff.too_big", name = title);
    let unreadable = |error: String| t!("tool.diff.unreadable", name = title, error = error);
    let (path, name) = match input {
        Input::Text(text) if text.len() as u64 > MAX_BYTES => return Err(too_big()),
        Input::Text(text) if text.contains('\0') => return Err(t!("tool.diff.binary", name = title)),
        Input::Text(text) => return Ok(text.clone()),
        Input::File(path, name) => (path.clone(), name.clone()),
        Input::InSite(root, rel) => match site::resolve_in_root(root, rel) {
            Some(path) => (path, rel.clone()),
            None => return Err(unreadable(t("tool.diff.gone"))),
        },
    };
    let meta = std::fs::metadata(&path).map_err(|e| unreadable(e.to_string()))?;
    if meta.len() > MAX_BYTES {
        return Err(too_big());
    }
    let bytes = std::fs::read(&path).map_err(|e| unreadable(e.to_string()))?;
    match encoding::decode(&name, &bytes) {
        Some((text, _)) if !text.contains('\0') => Ok(text.into()),
        _ => Err(t!("tool.diff.binary", name = title)),
    }
}

fn line_count(text: &str) -> usize {
    let b = text.as_bytes();
    (0..b.len()).filter(|&i| b[i] == b'\n' || (b[i] == b'\r' && b.get(i + 1) != Some(&b'\n'))).count() + 1
}

fn eol_name(text: &str, cell: &Cell) -> String {
    match &text[cell.end..cell.line.end] {
        "\r\n" => "CRLF".into(),
        "\n" => "LF".into(),
        "\r" => "CR".into(),
        _ => t("tool.diff.eol_none"),
    }
}

/// `[número de línea, trozos, fin de línea]`; sin línea en ese lado, el número es 0. Sin nada
/// marcado, de una línea larga se enseña lo que hay por `at`, donde cambia la del otro lado.
fn cell_json(text: &str, cell: Option<&Cell>, at: Option<usize>, number: &mut usize, eol: bool) -> Value {
    let Some(c) = cell else { return json!([0, [], ""]) };
    *number += 1;
    let line = &text[c.line.start..c.end];
    let mut marks: Vec<_> = c.marks.iter().map(|m| m.start - c.line.start..m.end - c.line.start).collect();
    if let (true, Some(at)) = (marks.is_empty(), at) {
        let mut at = at.min(line.len());
        while !line.is_char_boundary(at) {
            at -= 1;
        }
        marks.push(at..at);
    }
    let segs: Vec<Value> = diff::segments(line, &marks, LINE_LIMIT)
        .into_iter()
        .map(|(seg, part)| json!([match seg { Seg::Plain => 0, Seg::Mark => 1, Seg::Cut => 2 }, part]))
        .collect();
    json!([*number, segs, if eol { eol_name(text, c) } else { String::new() }])
}

/// Compara lo que dan las dos entradas y lo deja como lo pinta la página.
fn build(inputs: [Input; 2], titles: [String; 2], opts: Options) -> Value {
    let mut texts = Vec::new();
    for (input, title) in inputs.iter().zip(&titles) {
        match load(input, title).and_then(|text| {
            if line_count(&text) > MAX_LINES { Err(t!("tool.diff.too_many_lines", name = title)) } else { Ok(text) }
        }) {
            Ok(text) => texts.push(text),
            Err(e) => return json!({ "type": "result", "titles": titles, "error": e, "rows": [], "blocks": [], "summary": "" }),
        }
    }
    let (a, b) = (&*texts[0], &*texts[1]);
    let result = diff::compare(a, b, opts, TIME);
    let (mut left, mut right) = (0, 0);
    let mut rows = Vec::with_capacity(result.rows.len());
    let mut blocks: Vec<[usize; 2]> = Vec::new();
    let mut count = [0usize; 4];
    let mut was_equal = true;
    for (i, row) in result.rows.iter().enumerate() {
        let kind = row.kind as usize;
        count[kind] += 1;
        if row.kind != Kind::Equal {
            match blocks.last_mut() {
                Some(block) if !was_equal => block[1] = i,
                _ => blocks.push([i, i]),
            }
        }
        was_equal = row.kind == Kind::Equal;
        // El fin de línea solo se dice cuando es lo que distingue a las dos líneas.
        let eol = row.kind == Kind::Changed
            && !opts.ignore_eol
            && matches!((&row.left, &row.right), (Some(l), Some(r)) if a[l.end..l.line.end] != b[r.end..r.line.end]);
        let at = |cell: &Option<Cell>| cell.as_ref().and_then(|c| c.marks.first().map(|m| m.start - c.line.start));
        let (l, r) = (cell_json(a, row.left.as_ref(), at(&row.right), &mut left, eol), cell_json(b, row.right.as_ref(), at(&row.left), &mut right, eol));
        rows.push(json!([kind, l, r]));
    }
    let mut summary = if a == b {
        t("tool.diff.identical")
    } else if blocks.is_empty() {
        t("tool.diff.equal_ignoring")
    } else {
        t!("tool.diff.summary", blocks = blocks.len(), changed = count[Kind::Changed as usize], removed = count[Kind::Removed as usize], added = count[Kind::Added as usize])
    };
    if result.approximate {
        summary = format!("{summary} {}", t("tool.diff.approximate"));
    }
    json!({ "type": "result", "titles": titles, "error": "", "summary": summary, "rows": rows, "blocks": blocks })
}

impl App {
    /// Abre la ventana con `left` (lo de antes) y `right` (lo de ahora). La usan también publicar y Git.
    #[allow(dead_code)]
    pub(crate) fn show_diff(&mut self, left: DiffSide, right: DiffSide) {
        let given = |n, side: DiffSide| Source::Given(n, side.title, side.text.into());
        self.diff.sides = Some([given(0, left), given(1, right)]);
        self.open_tool(tools::DIFF);
        self.diff_compute();
    }

    pub(crate) fn diff_msg(&mut self, msg: Value) {
        let side = |key: &str| match msg[key].as_str() {
            Some("left") => Some(0),
            Some("right") => Some(1),
            _ => None,
        };
        match msg["op"].as_str() {
            Some("ready") => {
                if self.diff.sides.is_none() {
                    self.diff.sides = Some(self.diff_defaults());
                    self.diff_compute();
                } else {
                    self.diff_push_state();
                    self.diff_push_result();
                }
            }
            Some("pick") => {
                let id = msg["id"].as_str().unwrap_or_default();
                // Solo vale lo que se ofreció: la página no manda rutas.
                let picked = self.diff_choices().into_iter().find(|c| c.source.id() == id);
                if let (Some(n), Some(choice), Some(sides)) = (side("side"), picked, self.diff.sides.as_mut()) {
                    sides[n] = choice.source;
                    self.diff_compute();
                }
            }
            Some("options") => {
                self.diff.opts = Options { ignore_space: msg["space"] == true, ignore_eol: msg["eol"] == true };
                self.diff_compute();
            }
            Some("refresh") => self.diff_compute(),
            _ => {}
        }
    }

    pub(crate) fn diff_done(&mut self, run: u64, msg: Value) {
        if run != self.diff.run {
            return;
        }
        self.diff.busy = false;
        self.diff.result = Some(msg);
        self.diff_push_state();
        self.diff_push_result();
    }

    /// Tras cada mensaje: sin ventana se olvida todo; con ella, se avisa de la pestaña comparada
    /// que cambió o se cerró.
    pub(crate) fn diff_watch(&mut self) {
        if !self.tools.iter().any(|t| t.name == tools::DIFF) && !self.want_tools.contains(&tools::DIFF) {
            if self.diff.sides.is_some() {
                // `run` sigue: la respuesta de un hilo que aún trabaja no vale para la próxima vez.
                self.diff = Compare { run: self.diff.run + 1, ..Compare::default() };
            }
            return;
        }
        let Some(sides) = self.diff.sides.clone() else { return };
        let mut push = false;
        for (n, source) in sides.iter().enumerate() {
            let Source::Tab(tab) = source else { continue };
            let (title, text) = self.diff.taken[n].clone();
            let changed = self.diff_changed(tab, self.diff.stamps[n].as_ref());
            let stale = match changed {
                None => Some(t!("tool.diff.stale_closed", name = title)),
                Some(changed) => changed.then(|| t!("tool.diff.stale_changed", name = title)),
            };
            // Cerrada: queda lo último que se tomó de ella, como un texto más.
            if changed.is_none()
                && let Some(sides) = self.diff.sides.as_mut()
            {
                sides[n] = Source::Given(n + 2, title, text);
            }
            if stale.is_some() && stale != self.diff.stale[n] {
                self.diff.stale[n] = stale;
                push = true;
            }
        }
        if push || self.diff.listed != (self.tabs.order().to_vec(), self.site_files.len()) {
            self.diff_push_state();
        }
    }

    /// Se guardó `path`: si se comparaba con lo que había en él, ya no es lo que hay.
    pub(crate) fn diff_saved(&mut self, path: &Path) {
        let Some(sides) = self.diff.sides.clone() else { return };
        let key = site::file_key(path);
        for (n, source) in sides.iter().enumerate() {
            if let Source::Saved(p) = source
                && site::file_key(p) == key
            {
                let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                self.diff.stale[n] = Some(t!("tool.diff.stale_changed", name = name));
                self.diff_push_state();
            }
        }
    }

    fn diff_stamp(&self, tab: &TabId) -> Option<Stamp> {
        match tab {
            TabId::Page(id) => self.all_pages().find(|p| p.id == *id && !p.filler).map(|p| Stamp::Page(p.doc_version)),
            TabId::File(key) => self.find_buf(key).map(|i| Stamp::File(self.text_files[i].text.clone())),
        }
    }

    /// Si la pestaña ya no es como `stamp`; `None` si se cerró. Sin copiar su texto: se mira tras
    /// cada mensaje.
    fn diff_changed(&self, tab: &TabId, stamp: Option<&Stamp>) -> Option<bool> {
        match tab {
            TabId::Page(id) => self.all_pages().find(|p| p.id == *id && !p.filler).map(|p| !matches!(stamp, Some(Stamp::Page(v)) if *v == p.doc_version)),
            TabId::File(key) => self.find_buf(key).map(|i| !matches!(stamp, Some(Stamp::File(t)) if *t == self.text_files[i].text)),
        }
    }

    /// El texto de una pestaña tal como se escribiría al guardarla.
    fn diff_tab_text(&self, tab: &TabId) -> Option<String> {
        match tab {
            TabId::Page(id) => self.all_pages().find(|p| p.id == *id).map(|p| p.doc.to_saved_html().html),
            TabId::File(key) => self.find_buf(key).map(|i| {
                let c = &self.text_files[i];
                eol::tab_to_disk(&c.raw, &c.saved, &c.text, c.eol)
            }),
        }
    }

    /// El archivo de la pestaña activa, si lo tiene.
    fn diff_active_path(&self) -> Option<PathBuf> {
        match &self.active_file {
            Some(key) => self.find_buf(key).map(|i| self.text_files[i].abs.clone()),
            None => self.page.path.clone(),
        }
        .filter(|p| p.is_file())
    }

    /// Todo lo que se puede elegir en cada lado.
    fn diff_choices(&self) -> Vec<Choice> {
        let mut out = Vec::new();
        for source in self.diff.sides.iter().flatten() {
            if let Source::Given(_, title, _) = source {
                out.push(Choice { group: "given", label: title.clone(), source: source.clone() });
            }
        }
        for tab in self.tabs.order() {
            if let Some((name, dirty)) = self.tab_state(tab) {
                let label = if dirty { format!("{name} •") } else { name };
                out.push(Choice { group: "tabs", label, source: Source::Tab(tab.clone()) });
            }
        }
        let mut on_disk: Vec<PathBuf> = self.diff_active_path().into_iter().collect();
        // Lo elegido antes sigue ofrecido aunque ahora esté activa otra pestaña.
        for source in self.diff.sides.iter().flatten() {
            if let Source::Saved(p) | Source::Copy(p) = source
                && !on_disk.contains(p)
            {
                on_disk.push(p.clone());
            }
        }
        for path in on_disk {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            out.push(Choice { group: "disk", label: t!("tool.diff.saved", name = name), source: Source::Saved(path.clone()) });
            if backups::original(saving::backup_store().as_deref(), &path).is_some() {
                out.push(Choice { group: "disk", label: t!("tool.diff.copy", name = name), source: Source::Copy(path) });
            }
        }
        if let Some(root) = self.site_root() {
            for f in self.site_files.iter().filter(|f| !f.is_dir && filekind::of(&f.path).is_some()) {
                out.push(Choice { group: "site", label: f.path.clone(), source: Source::Site(root.clone(), f.path.clone()) });
            }
        }
        out
    }

    /// Al abrir desde el menú: lo guardado de la pestaña activa frente a ella; sin archivo, otra
    /// pestaña frente a ella.
    fn diff_defaults(&self) -> [Source; 2] {
        let active = self.active_tab_id();
        let left = match self.diff_active_path() {
            Some(path) => Source::Saved(path),
            None => Source::Tab(self.tabs.order().iter().find(|t| **t != active).unwrap_or(&active).clone()),
        };
        [left, Source::Tab(active)]
    }

    /// Toma el texto de cada lado y lo compara en un hilo.
    fn diff_compute(&mut self) {
        let Some(sides) = self.diff.sides.clone() else { return };
        let choices = self.diff_choices();
        let mut titles: [String; 2] = Default::default();
        let mut inputs = Vec::new();
        for (n, source) in sides.iter().enumerate() {
            let label = choices.iter().find(|c| c.source == *source).map(|c| c.label.trim_end_matches(" •").to_string());
            titles[n] = label.unwrap_or_default();
            self.diff.stale[n] = None;
            self.diff.stamps[n] = None;
            inputs.push(match source {
                Source::Tab(tab) => {
                    let text: Arc<str> = self.diff_tab_text(tab).unwrap_or_default().into();
                    self.diff.stamps[n] = self.diff_stamp(tab);
                    self.diff.taken[n] = (titles[n].clone(), text.clone());
                    // Una página de servidor cuyos cambios no se pueden pasar a su texto (tampoco
                    // se guardaría) se compara como estaba: se dice.
                    if let TabId::Page(id) = tab
                        && self.all_pages().any(|p| p.id == *id && p.doc.is_server() && matches!(p.doc.to_saved_html().mode, SaveMode::Normalized(_)))
                    {
                        self.diff.stale[n] = Some(t!("tool.diff.not_transferable", name = titles[n]));
                    }
                    Input::Text(text)
                }
                Source::Given(.., text) => Input::Text(text.clone()),
                Source::Saved(path) => Input::File(path.clone(), path.to_string_lossy().into_owned()),
                // Sin copia, el hilo dirá que no está.
                Source::Copy(path) => {
                    let copy = backups::original(saving::backup_store().as_deref(), path).unwrap_or_default();
                    Input::File(copy, path.to_string_lossy().into_owned())
                }
                Source::Site(root, rel) => Input::InSite(root.clone(), rel.clone()),
            });
        }
        let Ok(inputs) = <[Input; 2]>::try_from(inputs) else { return };
        self.diff.run += 1;
        self.diff.busy = true;
        let (run, opts) = (self.diff.run, self.diff.opts);
        self.diff_push_state();
        if let Err(e) = self.tool_work(tools::DIFF, run, move || build(inputs, titles, opts)) {
            let error = t!("status.tool_window_failed", error = e);
            self.diff_done(run, json!({ "type": "result", "titles": ["", ""], "error": error, "rows": [], "blocks": [], "summary": "" }));
        }
    }

    fn diff_push_state(&mut self) {
        let Some(sides) = &self.diff.sides else { return };
        let choices: Vec<Value> = self.diff_choices().iter().map(|c| json!([c.source.id(), c.group, c.label])).collect();
        let stale: Vec<&str> = self.diff.stale.iter().flatten().map(String::as_str).collect();
        let state = json!({
            "type": "state", "choices": choices, "left": sides[0].id(), "right": sides[1].id(),
            "space": self.diff.opts.ignore_space, "eol": self.diff.opts.ignore_eol,
            "busy": self.diff.busy, "stale": stale.join(" "),
        });
        self.diff.listed = (self.tabs.order().to_vec(), self.site_files.len());
        self.push_tool(tools::DIFF, &state);
    }

    fn diff_push_result(&self) {
        if let Some(result) = &self.diff.result {
            self.push_tool(tools::DIFF, result);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(t: &str) -> Input {
        Input::Text(t.into())
    }

    fn run(a: Input, b: Input, opts: Options) -> Value {
        build([a, b], ["a".into(), "b".into()], opts)
    }

    #[test]
    fn the_result_numbers_the_lines_and_groups_the_differences() {
        let v = run(text("uno\ndos\ntres\ncuatro\n"), text("uno\nDOS\nTRES\ncuatro\ncinco\n"), Options::default());
        assert_eq!(v["blocks"], json!([[1, 2], [4, 4]]));
        assert_eq!(v["rows"][4], json!([3, [0, [], ""], [5, [[0, "cinco"]], ""]]));
        assert_eq!(v["rows"][1][1], json!([2, [[1, "dos"]], ""]));
        assert_eq!(v["summary"], t!("tool.diff.summary", blocks = 2, changed = 2, removed = 0, added = 1));
    }

    /// En una línea larga, el lado que no tiene nada marcado (algo añadido en el otro) enseña el
    /// mismo sitio, no su principio.
    #[test]
    fn both_sides_of_a_long_line_show_the_same_place() {
        let (start, end) = ("a ".repeat(5000), "z ".repeat(5000));
        let v = run(text(&format!("{start}AQUÍ {end}")), text(&format!("{start}AQUÍ NUEVO {end}")), Options::default());
        for side in [1, 2] {
            let segs = v["rows"][0][side][1].as_array().unwrap();
            assert_eq!(segs[0], json!([2, ""]), "{side}");
            assert!(segs.iter().any(|s| s[1].as_str().unwrap().contains("AQUÍ")), "{side}");
        }
    }

    #[test]
    fn identical_texts_and_line_endings_are_told() {
        assert_eq!(run(text("a\n"), text("a\n"), Options::default())["summary"], t("tool.diff.identical"));
        let v = run(text("a\r\nb"), text("a\nb\n"), Options::default());
        assert_eq!((v["rows"][0][1][2].as_str(), v["rows"][0][2][2].as_str()), (Some("CRLF"), Some("LF")));
        assert_eq!(v["rows"][1][1][2], t("tool.diff.eol_none"));
        let loose = run(text("a\r\n"), text("a"), Options { ignore_eol: true, ..Options::default() });
        assert_eq!(loose["summary"], t("tool.diff.equal_ignoring"));
    }

    #[test]
    fn what_cannot_be_compared_is_said() {
        let dir = std::env::temp_dir().join(format!("temiktli-test-diff-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (bin, big, latin) = (dir.join("a.png"), dir.join("big.txt"), dir.join("l.html"));
        std::fs::write(&bin, [0x89, b'P', 0, 1, 2]).unwrap();
        std::fs::write(&big, vec![b'a'; MAX_BYTES as usize + 1]).unwrap();
        std::fs::write(&latin, b"<p>a\xf1o</p>").unwrap();
        let file = |p: &Path| Input::File(p.to_path_buf(), p.to_string_lossy().into_owned());
        let error = |input: Input| run(text("x"), input, Options::default())["error"].clone();
        assert_eq!(error(file(&bin)), t!("tool.diff.binary", name = "b"));
        assert_eq!(error(file(&big)), t!("tool.diff.too_big", name = "b"));
        assert_eq!(error(text(&"a".repeat(MAX_BYTES as usize + 1))), t!("tool.diff.too_big", name = "b"));
        assert_eq!(error(text("a\0b")), t!("tool.diff.binary", name = "b"));
        assert_eq!(error(text(&"\n".repeat(MAX_LINES + 1))), t!("tool.diff.too_many_lines", name = "b"));
        assert!(error(file(&dir.join("no"))).as_str().unwrap().contains('b'));
        assert!(error(Input::InSite(dir.clone(), "../fuera".into())) != "");
        // Un Windows-1252 se lee con sus letras.
        assert_eq!(run(text("<p>año</p>"), file(&latin), Options::default())["summary"], t("tool.diff.identical"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Lo que pide la página existe en el catálogo (las pruebas generales no miran `tool.`).
    #[test]
    fn every_text_of_the_window_is_in_the_catalog() {
        let sources = [include_str!("compare.rs"), include_str!("../assets/tool-diff.html")];
        let keys: Vec<&str> = sources.iter().flat_map(|s| s.split(['"', '\''])).filter(|s| s.starts_with("tool.diff.") && !s.ends_with(['.', '_']) && !s.contains(' ')).collect();
        assert!(keys.len() > 20);
        for key in keys {
            assert_ne!(t(key), format!("[{key}]"), "{key}");
        }
    }
}
