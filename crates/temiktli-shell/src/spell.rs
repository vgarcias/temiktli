//! El corrector ortográfico, en el código y en el lienzo (Fase 37). No tiene ventana propia.
//!
//! Los diccionarios son de Hunspell (`es.aff` + `es.dic`…): los de `dictionaries/` en la carpeta de
//! datos y, en Linux, los del sistema. No se descarga ni se incrusta ninguno. Un hilo propio los
//! carga y comprueba las palabras; las vistas dicen cuáles hay a la vista (`assets/spellwords.js`).
//!
//! La vista de código y los menús mandan `Tool`. El lienzo (una página ajena) no: Rust le pide sus
//! palabras y le devuelve las mal escritas, y lo único que puede pedir él es abrir las sugerencias
//! de una (`SpellPick`); añadir al diccionario se pulsa en el menú, que es de Temiktli.

use crate::*;
use encoding_rs::Encoding;
use serde_json::{Value, json};
use spellbook::Dictionary;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::Read as _;
use std::sync::mpsc::Sender;

pub(crate) const TOOL: &str = "spell";

/// Los diccionarios de verdad no llegan a una décima parte: más es un archivo equivocado.
const MAX_AFF: u64 = 8 << 20;
const MAX_DIC: u64 = 48 << 20;
/// Lo más que se comprueba de una vez.
const MAX_WORDS: usize = 50_000;
const MAX_WORD: usize = 100;
const SUGGESTIONS: usize = 8;

/// Dónde se buscan los diccionarios; el primero es el del usuario.
pub(crate) fn dictionary_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = config::data_dir().map(|d| d.join("dictionaries")).into_iter().collect();
    if cfg!(target_os = "linux") {
        dirs.extend(["/usr/share/hunspell", "/usr/share/myspell", "/usr/share/myspell/dicts"].map(PathBuf::from));
    }
    dirs
}

/// Los diccionarios que hay, para la ventana Preferencias. En las pruebas no se mira el disco del
/// usuario.
pub(crate) fn window_info() -> Value {
    let dirs = if cfg!(test) { Vec::new() } else { dictionary_dirs() };
    let codes: Vec<String> = available(&dirs).into_keys().collect();
    json!({ "codes": codes, "dir": dirs.first().map(|d| d.display().to_string()).unwrap_or_default() })
}

/// `es-MX` y `es_mx` son el mismo idioma.
fn normal(code: &str) -> String {
    code.trim().to_ascii_lowercase().replace('-', "_")
}

/// Las parejas `.aff` + `.dic` de `dirs`, por código. Manda la primera carpeta que lo tenga.
pub(crate) fn available(dirs: &[PathBuf]) -> BTreeMap<String, (PathBuf, PathBuf)> {
    let mut found = BTreeMap::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for path in entries.flatten().map(|e| e.path()) {
            if path.extension().is_none_or(|e| !e.eq_ignore_ascii_case("aff")) {
                continue;
            }
            let dic = path.with_extension("dic");
            let Some(code) = path.file_stem().and_then(|s| s.to_str()) else { continue };
            if dic.is_file() {
                found.entry(code.to_string()).or_insert((path.clone(), dic));
            }
        }
    }
    found
}

/// El diccionario para `lang`: el mismo, el del idioma sin región, el de su país principal o el
/// primero del idioma.
pub(crate) fn pick<'a>(codes: impl Iterator<Item = &'a String>, lang: &str) -> Option<&'a String> {
    let want = normal(lang);
    let base = want.split('_').next().unwrap_or_default().to_string();
    if base.len() < 2 || base == "und" || base == "zxx" {
        return None;
    }
    let main = match base.as_str() {
        "en" => "en_us".to_string(),
        other => format!("{other}_{other}"),
    };
    let same: Vec<(String, &String)> = codes.map(|c| (normal(c), c)).filter(|(n, _)| n.split('_').next() == Some(&base)).collect();
    [want, base.clone(), main]
        .iter()
        .find_map(|w| same.iter().find(|(n, _)| n == w))
        .or_else(|| same.first())
        .map(|(_, c)| *c)
}

/// Por qué no se pudo usar un diccionario: `code` elige el texto (`status.spell_…`).
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Problem {
    pub code: &'static str,
    pub detail: String,
}

/// La codificación que declara la línea `SET` del `.aff`; sin ella, ISO8859-1 (como Hunspell).
fn charset(aff: &[u8]) -> Result<&'static Encoding, Problem> {
    let aff = aff.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(aff);
    let label = aff
        .split(|&b| b == b'\n')
        .filter_map(|line| line.trim_ascii_start().strip_prefix(b"SET"))
        .filter(|rest| rest.first().is_some_and(u8::is_ascii_whitespace))
        .map(|rest| String::from_utf8_lossy(rest.trim_ascii()).to_ascii_lowercase())
        .next()
        .unwrap_or_else(|| "iso8859-1".into());
    let known = match label.as_str() {
        "microsoft-cp1251" => "windows-1251",
        "tis620-2533" | "tis-620" => "windows-874",
        other => other,
    };
    Encoding::for_label(known.as_bytes()).ok_or(Problem { code: "encoding", detail: label })
}

fn read_capped(path: &Path, max: u64) -> Result<Vec<u8>, Problem> {
    let io = |e: std::io::Error| Problem { code: "unreadable", detail: e.to_string() };
    let mut bytes = Vec::new();
    std::fs::File::open(path).map_err(io)?.take(max + 1).read_to_end(&mut bytes).map_err(io)?;
    if bytes.len() as u64 > max {
        return Err(Problem { code: "too_big", detail: String::new() });
    }
    Ok(bytes)
}

pub(crate) fn load(aff: &Path, dic: &Path) -> Result<Dictionary, Problem> {
    let (aff, dic) = (read_capped(aff, MAX_AFF)?, read_capped(dic, MAX_DIC)?);
    let encoding = charset(&aff)?;
    let text = |bytes: &[u8]| {
        let (text, bad) = encoding.decode_with_bom_removal(bytes);
        if bad { Err(Problem { code: "damaged", detail: encoding.name().into() }) } else { Ok(text.into_owned()) }
    };
    let (aff, dic) = (text(&aff)?, text(&dic)?);
    // Un archivo que no es un diccionario no debe tumbar el hilo, se rompa como se rompa.
    std::panic::catch_unwind(|| Dictionary::new(&aff, &dic).map_err(|e| Problem { code: "damaged", detail: e.to_string() }))
        .unwrap_or_else(|_| Err(Problem { code: "damaged", detail: String::new() }))
}

/// Lo que vive en el hilo del corrector.
pub(crate) struct Engine {
    dirs: Vec<PathBuf>,
    /// Los diccionarios que hay en `dirs`: se miran una vez por petición.
    found: Option<BTreeMap<String, (PathBuf, PathBuf)>>,
    loaded: HashMap<String, Option<Dictionary>>,
    personal_path: Option<PathBuf>,
    personal: BTreeSet<String>,
    ignored: HashSet<String>,
    /// Lo que falta por contar en la barra de estado, y lo ya contado.
    notes: Vec<Value>,
    told: HashSet<String>,
}

impl Engine {
    pub(crate) fn new(dirs: Vec<PathBuf>, personal_path: Option<PathBuf>) -> Engine {
        let personal = personal_path
            .as_deref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|t| t.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect())
            .unwrap_or_default();
        Engine { dirs, found: None, loaded: HashMap::new(), personal_path, personal, ignored: HashSet::new(), notes: Vec::new(), told: HashSet::new() }
    }

    fn note(&mut self, key: String, note: Value) {
        if self.told.insert(key) {
            self.notes.push(note);
        }
    }

    fn dictionary(&mut self, lang: &str) -> Option<&Dictionary> {
        let found = self.found.get_or_insert_with(|| available(&self.dirs));
        let picked = pick(found.keys(), lang).map(|code| (code.clone(), found[code].clone()));
        let Some((code, (aff, dic))) = picked else {
            let lang = normal(lang);
            if lang.len() >= 2 && lang != "und" && lang != "zxx" {
                self.note(format!("missing:{lang}"), json!({ "code": "no_language", "lang": lang }));
            }
            return None;
        };
        if !self.loaded.contains_key(&code) {
            let dictionary = match load(&aff, &dic) {
                Ok(d) => Some(d),
                Err(p) => {
                    self.note(format!("broken:{code}"), json!({ "code": p.code, "lang": code, "detail": p.detail }));
                    None
                }
            };
            self.loaded.insert(code.clone(), dictionary);
        }
        self.loaded[&code].as_ref()
    }

    /// ¿Está bien escrita? `None`: no hay diccionario de ese idioma, y no se marca.
    pub(crate) fn check(&mut self, lang: &str, word: &str) -> Option<bool> {
        let lower = word.to_lowercase();
        let own = self.personal.contains(word) || self.personal.contains(&lower) || self.ignored.contains(word);
        let dictionary = self.dictionary(lang)?;
        let plain = word.replace('’', "'");
        Some(
            own || dictionary.check(word)
                || dictionary.check(&plain)
                // Abreviaturas que el diccionario guarda con su punto («etc.»).
                || dictionary.check(&format!("{plain}.")),
        )
    }

    pub(crate) fn suggest(&mut self, lang: &str, word: &str) -> Vec<String> {
        let mut out = Vec::new();
        if word.len() <= MAX_WORD
            && let Some(dictionary) = self.dictionary(lang)
        {
            dictionary.suggest(word, &mut out);
            out.truncate(SUGGESTIONS);
        }
        out
    }

    pub(crate) fn ignore(&mut self, word: &str) {
        self.ignored.insert(word.to_string());
    }

    /// «Añadir al diccionario»: al archivo personal, entero o nada.
    pub(crate) fn add(&mut self, word: &str) -> Result<(), String> {
        if word.is_empty() || word.len() > MAX_WORD || word.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Ok(());
        }
        let path = self.personal_path.clone().ok_or_else(|| t("status.spell_no_storage"))?;
        // Se relee: otro Temiktli abierto pudo añadir las suyas.
        match std::fs::read_to_string(&path) {
            Ok(text) => self.personal.extend(text.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
        self.personal.insert(word.to_string());
        let text: String = self.personal.iter().map(|w| format!("{w}\n")).collect();
        let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
        path.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&tmp, text))
            .and_then(|()| std::fs::rename(&tmp, &path))
            .map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                e.to_string()
            })
    }

    /// Atiende una petición (`op`) y devuelve la respuesta para `spell_done`.
    pub(crate) fn answer(&mut self, request: Value) -> Value {
        self.found = None;
        let text = |name: &str| request[name].as_str().unwrap_or_default();
        // El idioma de lo que no dice el suyo: el elegido, el de la página o el de la interfaz.
        let base = [text("prefer"), text("root"), text("fallback")].into_iter().find(|l| !l.is_empty()).unwrap_or_default().to_string();
        let of = |lang: &str| if lang.is_empty() { base.clone() } else { lang.to_string() };
        let mut reply = request.clone();
        match text("op") {
            "check" => {
                let words = request["words"].as_array().map(Vec::as_slice).unwrap_or_default();
                let bad: Vec<Value> = words
                    .iter()
                    .take(MAX_WORDS)
                    .filter(|pair| {
                        let (Some(lang), Some(word)) = (pair[0].as_str(), pair[1].as_str()) else { return false };
                        !word.is_empty() && word.len() <= MAX_WORD && self.check(&of(lang), word) == Some(false)
                    })
                    .cloned()
                    .collect();
                reply["bad"] = Value::Array(bad);
            }
            "suggest" => reply["list"] = json!(self.suggest(&of(text("lang")), text("word"))),
            "add" => {
                if let Err(e) = self.add(text("word")) {
                    self.notes.push(json!({ "code": "add_failed", "detail": e }));
                }
                reply = json!({ "to": "all" });
            }
            "ignore" => {
                self.ignore(text("word"));
                reply = json!({ "to": "all" });
            }
            // Cambiaron las preferencias: se vuelve a mirar la carpeta y lo que falle se cuenta otra vez.
            "reload" => {
                self.loaded.clear();
                self.told.clear();
                reply = json!({ "to": "all" });
            }
            _ => {}
        }
        reply["notes"] = Value::Array(std::mem::take(&mut self.notes));
        reply
    }
}

// ---------- La ventana principal ----------

/// La palabra del lienzo cuyo menú está abierto.
struct Pick {
    id: NodeId,
    word: String,
    lang: String,
    nth: u32,
    page: PageId,
    version: u32,
    list: Vec<String>,
}

#[derive(Default)]
pub(crate) struct State {
    worker: Option<Sender<Value>>,
    /// La preferencia y el idioma con los que se hizo lo que se ve.
    applied: (bool, String),
    /// De qué carga, página y versión del documento son las palabras pedidas al lienzo.
    seen: Option<(u32, PageId, u32)>,
    run: u64,
    pick: Option<Pick>,
    /// El `lang` de la página, como lo dijo el lienzo.
    root: String,
    /// Dónde sale el menú de sugerencias, en píxeles de la ventana.
    pub(crate) at: (i32, i32),
}

/// El nombre del menú de sugerencias en la vista de menús.
pub(crate) const MENU: &str = "spell";

fn note_text(note: &Value) -> String {
    let field = |name: &str| note[name].as_str().unwrap_or_default().to_string();
    let dir = dictionary_dirs().first().map(|d| d.display().to_string()).unwrap_or_default();
    t!(&format!("status.spell_{}", field("code")), lang = field("lang"), detail = field("detail"), path = dir)
}

/// El JS que reescribe una palabra en `source`: usa el mismo lector que las marcas.
fn fix_js(source: &str, [from, to]: [usize; 2], word: &str, nth: u32, next: &str) -> String {
    let args = json!([source, from, to, word, nth, next]);
    format!("window.__spellFix ? window.__spellFix(...{args}) : null")
}

/// `source` con lo que hay entre las posiciones de JS `start` y `end` sustituido por `text`.
fn splice_utf16(source: &str, start: usize, end: usize, text: &str) -> Option<String> {
    let mut units = 0;
    let (mut from, mut to) = (None, None);
    for (byte, ch) in source.char_indices().chain(std::iter::once((source.len(), '\0'))) {
        if units == start {
            from = Some(byte);
        }
        if units == end {
            to = Some(byte);
            break;
        }
        units += ch.len_utf16();
    }
    let (from, to) = (from?, to?);
    Some(format!("{}{text}{}", &source[..from], &source[to..]))
}

impl App {
    fn spell_send(&mut self, mut request: Value) {
        request["prefer"] = json!(self.prefs.spell_lang);
        request["fallback"] = json!(i18n::language());
        if let Some(worker) = self.spell_worker() {
            let _ = worker.send(request);
        }
    }

    /// El hilo del corrector, que se crea la primera vez que hace falta.
    fn spell_worker(&mut self) -> Option<Sender<Value>> {
        if self.spell.worker.is_none() {
            let (tx, rx) = std::sync::mpsc::channel::<Value>();
            let proxy = self.proxy.clone();
            let personal = config::data_dir().map(|d| d.join("spell-personal.txt"));
            let work = move || {
                let mut engine = Engine::new(dictionary_dirs(), personal);
                while let Ok(request) = rx.recv() {
                    let msg = engine.answer(request);
                    let run = msg["run"].as_u64().unwrap_or_default();
                    if proxy.send_event(FromWebview::ToolDone { tool: TOOL.into(), run, msg }).is_err() {
                        break;
                    }
                }
            };
            match std::thread::Builder::new().stack_size(16 << 20).spawn(work) {
                Ok(_) => self.spell.worker = Some(tx),
                Err(e) => self.status = format!("⚠ {e}"),
            }
        }
        self.spell.worker.clone()
    }

    /// Lo que manda la vista de código, el menú de sugerencias o Preferencias (el lienzo no puede).
    pub(crate) fn spell_msg(&mut self, msg: Value) {
        let op = msg["op"].as_str().unwrap_or_default();
        match op {
            "check" | "suggest" if self.prefs.spell => {
                let mut request = msg.clone();
                request["to"] = json!("code");
                self.spell_send(request);
            }
            "add" | "ignore" => self.spell_send(json!({ "op": op, "word": msg["word"] })),
            "folder" => {
                let Some(dir) = dictionary_dirs().into_iter().next() else { return };
                if let Err(e) = std::fs::create_dir_all(&dir).and_then(|()| backups::open_folder(&dir)) {
                    self.status = format!("⚠ {e}");
                    self.status_seq += 1;
                }
            }
            "pick_fix" => {
                let index = msg["index"].as_u64().unwrap_or(u64::MAX) as usize;
                self.close_menu();
                self.spell_fix(index);
            }
            "pick_add" | "pick_ignore" => {
                self.close_menu();
                if let Some(pick) = self.spell.pick.take() {
                    let op = op.trim_start_matches("pick_");
                    self.spell_send(json!({ "op": op, "word": pick.word }));
                }
            }
            _ => {}
        }
    }

    pub(crate) fn spell_done(&mut self, run: u64, msg: Value) {
        if let Some(note) = msg["notes"].as_array().and_then(|n| n.last()) {
            self.status = format!("⚠ {}", note_text(note));
            self.status_seq += 1;
        }
        match msg["to"].as_str().unwrap_or_default() {
            "code" if self.prefs.spell => eval(&self.code, &format!("window.__code && window.__code.spell({msg})")),
            "canvas" if self.prefs.spell && run == u64::from(self.load_version) => {
                self.spell.root = msg["root"].as_str().unwrap_or_default().to_string();
                eval(&self.canvas, &format!("window.__tk && window.__tk.spellMarks({})", msg["bad"]));
            }
            "all" => self.spell_reset(),
            "pick" => self.spell_menu(msg),
            "fix" => self.spell_apply(run, msg),
            _ => {}
        }
    }

    /// Lo que las vistas tienen marcado ya no vale: se vuelve a preguntar.
    fn spell_reset(&mut self) {
        self.spell.seen = None;
        eval(&self.code, "window.__code && window.__code.spellReset()");
    }

    /// Tras cada mensaje: si cambió la preferencia o lo que muestra el lienzo, se vuelve a mirar.
    pub(crate) fn spell_sync(&mut self) {
        let now = (self.prefs.spell, self.prefs.spell_lang.clone());
        if self.spell.applied != now {
            let was_on = std::mem::replace(&mut self.spell.applied, now).0;
            eval(&self.canvas, &format!("window.__tk && window.__tk.spellSet({})", self.prefs.spell));
            self.spell.pick = None;
            if self.prefs.spell || was_on {
                self.spell_send(json!({ "op": "reload" }));
                self.spell_reset();
            }
            if self.prefs.spell && !was_on && available(&dictionary_dirs()).is_empty() {
                self.status = format!("⚠ {}", note_text(&json!({ "code": "no_dictionaries" })));
                self.status_seq += 1;
            }
        }
        if !self.prefs.spell {
            return;
        }
        let key = (self.load_version, self.page.id, self.page.doc_version);
        if self.spell.seen != Some(key) {
            self.spell.seen = Some(key);
            self.spell_canvas();
        }
    }

    /// El lienzo acaba de cargar: no sabe nada del corrector.
    pub(crate) fn spell_loaded(&mut self) {
        eval(&self.canvas, &format!("window.__tk && window.__tk.spellSet({})", self.prefs.spell));
        self.spell.seen = None;
    }

    /// Pide al lienzo las palabras que tiene a la vista. La respuesta es de una página ajena: solo
    /// sirve para comprobarlas.
    pub(crate) fn spell_canvas(&mut self) {
        if !self.prefs.spell {
            return;
        }
        let Some(worker) = self.spell_worker() else { return };
        let request = json!({ "op": "check", "to": "canvas", "run": self.load_version, "prefer": self.prefs.spell_lang, "fallback": i18n::language() });
        let _ = self.canvas.evaluate_script_with_callback("window.__tk ? window.__tk.spellWords() : null", move |found| {
            if found.len() > 4 << 20 {
                return;
            }
            let Ok(found) = serde_json::from_str::<Value>(&found) else { return };
            if !found["words"].is_array() {
                return;
            }
            let mut request = request.clone();
            request["root"] = json!(found["root"].as_str().unwrap_or_default().chars().take(20).collect::<String>());
            request["words"] = found["words"].clone();
            let _ = worker.send(request);
        });
    }

    /// Botón derecho en el lienzo sobre una palabra marcada: se piden sus sugerencias.
    pub(crate) fn spell_pick(&mut self, id: NodeId, word: String, lang: String, nth: u32, x: f64, y: f64) {
        if !self.prefs.spell || word.len() > MAX_WORD || lang.len() > 20 || self.page.doc.tag(id).is_none() || !x.is_finite() || !y.is_finite() {
            return;
        }
        let size = self.window.inner_size();
        let z = boxes((size.width, size.height), self.window.scale_factor(), &self.shape());
        let px = self.window.scale_factor() * self.prefs.zoom_factor();
        let inside = |v: f64, max: u32| (v * px).clamp(0.0, f64::from(max)) as i32;
        self.spell.at = (z.canvas.0 + inside(x, z.canvas.2), z.canvas.1 + inside(y, z.canvas.3));
        let root = self.spell.root.clone();
        self.spell.pick =
            Some(Pick { id, word: word.clone(), lang: lang.clone(), nth, page: self.page.id, version: self.page.doc_version, list: Vec::new() });
        self.spell_send(json!({ "op": "suggest", "to": "pick", "word": word, "lang": lang, "root": root }));
    }

    fn spell_menu(&mut self, msg: Value) {
        let Some(pick) = self.spell.pick.as_mut().filter(|p| msg["word"] == p.word.as_str() && msg["lang"] == p.lang.as_str()) else { return };
        pick.list = msg["list"].as_array().into_iter().flatten().filter_map(|s| s.as_str().map(str::to_string)).collect();
        let data = json!({ "word": pick.word, "list": pick.list });
        eval(&self.popup, &format!("window.__popup && window.__popup.spell({data})"));
        self.close_menu();
        self.menu_closed = None;
        self.open_menu(MENU.to_string(), 0.0);
    }

    /// La sugerencia `index` en lugar de la palabra elegida: se localiza en el código de la página.
    fn spell_fix(&mut self, index: usize) {
        let Some(pick) = &self.spell.pick else { return };
        if pick.page != self.page.id || pick.version != self.page.doc_version || self.active_file.is_some() {
            return;
        }
        let Some(next) = pick.list.get(index) else { return };
        let source = self.page.doc.to_saved_html().html;
        let Some(tag) = self.page.doc.source_index(&source).and_then(|ix| ix.outer_range(pick.id)) else {
            self.status = t("status.spell_stale");
            return;
        };
        let units = |at: usize| source[..at].encode_utf16().count();
        let js = fix_js(&source, [units(tag.start), units(tag.end)], &pick.word, pick.nth, next);
        self.spell.run += 1;
        let (run, proxy) = (self.spell.run, self.proxy.clone());
        let _ = self.code.evaluate_script_with_callback(&js, move |found| {
            let found = serde_json::from_str::<Value>(&found).unwrap_or(Value::Null);
            let _ = proxy.send_event(FromWebview::ToolDone { tool: TOOL.into(), run, msg: json!({ "to": "fix", "found": found }) });
        });
    }

    /// Aplica la corrección como un paso del deshacer; el resto del archivo no cambia.
    fn spell_apply(&mut self, run: u64, msg: Value) {
        let Some(pick) = self.spell.pick.take() else { return };
        if run != self.spell.run || pick.page != self.page.id || pick.version != self.page.doc_version {
            return;
        }
        let found = &msg["found"];
        let before = self.page.doc.to_saved_html().html;
        let after = found["start"]
            .as_u64()
            .zip(found["end"].as_u64())
            .zip(found["text"].as_str())
            .and_then(|((a, b), text)| splice_utf16(&before, a as usize, b as usize, text));
        let Some(after) = after else {
            self.status = t("status.spell_stale");
            return;
        };
        let step = ReplaceDocument::new(&after, self.page.doc.dialect()).named(StepName::new("step.spell_fix"));
        if self.run_guarded(Box::new(step), Guard::Typed).is_some() {
            self.page.code_force = true;
        } else if let Err(why) = guard_locked(&before, &after) {
            self.status = why;
        }
    }
}

#[cfg(test)]
mod tests;
