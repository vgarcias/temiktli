//! Mensajes entre los webviews (lienzo y panel) y Rust.

use crate::css::RuleView;
use crate::lint::ReviewCounts;
use crate::richedit::RichNode;
use crate::table::TableOp;
use serde::{Deserialize, Serialize};

pub type NodeId = u64;

/// JS → Rust. Lo envían tanto el lienzo como el panel.
#[derive(Serialize, Deserialize, Debug)]
#[serde(tag = "type")]
pub enum FromWebview {
    /// Un mensaje del lienzo con la versión de la carga que lo mandó (`v` en su JSON). No es un
    /// mensaje más: lo envuelve quien lo recibe.
    #[serde(skip)]
    FromCanvas { v: u32, msg: Box<FromWebview> },
    /// Botón derecho en el lienzo sobre una palabra marcada por el corrector: la `nth` (desde 0)
    /// igual dentro del elemento `id`, con su punto en la vista. Solo pide abrir el menú de
    /// sugerencias: no añade palabras ni cambia preferencias.
    SpellPick { id: NodeId, word: String, lang: String, nth: u32, x: f64, y: f64 },
    /// Un webview terminó de cargar y pide el estado actual.
    Ready,
    /// La página del lienzo terminó de cargar (lo avisa el propio webview, no un script de la
    /// página): el lienzo recién cargado no tiene las marcas de bloqueo y hay que reenviárselas. `v`, la versión de esa carga.
    CanvasLoaded {
        #[serde(default)]
        v: u32,
    },
    /// El lienzo no pudo cambiar el cuerpo del documento (`__tk.swap`): hay que recargarlo.
    CanvasSwapFailed,
    /// La vista de los menús terminó de cargar: ya puede mostrar la pantalla de inicio, si toca.
    /// (`Ready` no dice qué vista lo envía, y la primera en llegar puede ser otra.)
    MenusReady,
    /// `at`: la etiqueta y la posición estructural (`Document::node_at_key`) de lo elegido en el
    /// lienzo, para encontrarlo si la página se recargó mientras tanto y `id` ya no vale.
    Select {
        id: NodeId,
        #[serde(default)]
        at: Option<(String, Vec<usize>)>,
    },
    /// Ir al elemento de un aviso de Revisión: como `Select`, y además muestra la sección DOM del
    /// panel si Preferencias la ocultó (un clic en el lienzo no lo hace).
    GoToElement { id: NodeId },
    /// Ir a la línea `line` (desde 1) de la página en la vista de código: un aviso de Revisión que
    /// no tiene elemento, como un cierre de más.
    GoToLine { line: usize },
    EditText { id: NodeId, text: String },
    /// Lo escrito en los bloques seguidos `from`, con su formato (`richedit`). `keep`: se sigue
    /// escribiendo en ellos (se guardó a mitad).
    EditRich {
        from: Vec<NodeId>,
        blocks: Vec<RichNode>,
        #[serde(default)]
        keep: bool,
    },
    /// Se quiso escribir en `id` y el lienzo no puede: hay que decir por qué.
    WriteRefused { id: NodeId },
    SetAttr { id: NodeId, name: String, value: Option<String> },
    /// Inserta un elemento nuevo relativo a la selección.
    Insert { tag: String },
    /// Borra el elemento seleccionado.
    Delete,
    Undo,
    Redo,
    Open,
    Save,
    SaveAs,
    /// Archivo → Guardar todo (Ctrl+Alt+S): todas las pestañas con cambios.
    SaveAll,
    /// Arrastrando un elemento: ¿se puede soltar `id` en `place` ("before", "after" o "inside")
    /// de `target`? Rust responde con `InsertMark` (dónde caería) y `DropState`.
    DragOver { id: NodeId, target: NodeId, place: String },
    /// Se soltó `id` en `place` de `target`: se mueve si las reglas de anidación lo permiten.
    MoveElement { id: NodeId, target: NodeId, place: String },
    /// Terminó el arrastre (suelte o cancelación): se restaura el cursor de inserción.
    DragEnd,
    /// La sección DOM del panel se abre (`true`) o se pliega. Abierta, el estado lleva el árbol
    /// del documento (`PanelState::outline`) cada vez que cambia.
    SetDomOpen { open: bool },
    /// Desde el árbol DOM: `action` (`"duplicate"`, `"wrap"`, `"unwrap"` o `"delete"`) sobre `id`.
    TreeAction { id: NodeId, action: String },
    /// Formato en Propiedades: `id` (un `p`, `h1`…`h6` o `pre`) pasa a ser `tag`.
    Retag { id: NodeId, tag: String },
    /// «+ Fila» en Propiedades: una fila vacía más en la tabla de `id` (tabla, fila o celda).
    AddRow { id: NodeId },
    /// Edición → Tabla, sobre la celda seleccionada.
    TableOp { op: TableOp },
    /// Arrastrando en el árbol DOM: como `DragOver`, pero responde al panel
    /// (`__panel.dropState({ok, why})`) y no toca el lienzo. Soltar es `MoveElement`.
    TreeDragOver { id: NodeId, target: NodeId, place: String },
    /// Historial: deshace o rehace hasta que queden `done` pasos hechos (0 = el documento tal
    /// como se abrió).
    HistoryGoTo { done: usize },
    /// Cierra el documento actual (pregunta por cambios sin guardar) y deja uno en blanco.
    CloseDocument,
    /// Archivo → Revertir al disco: descarta los cambios del documento y vuelve a leer su
    /// archivo. No se puede deshacer: el historial del documento queda vacío.
    Revert,
    /// Archivo → Convertir a UTF-8: cambia la codificación del archivo de la pestaña activa y la que
    /// declara. Se escribe al guardar; el historial de ese archivo queda vacío.
    ConvertToUtf8,
    /// Archivo → Abrir la carpeta de copias: enseña, en el explorador de archivos del sistema,
    /// dónde guarda Temiktli el original de cada archivo antes de sobrescribirlo por primera vez.
    OpenBackups,
    /// Archivo → Mudar las copias .bak del sitio: lleva a la carpeta de copias las `.bak` que
    /// quedaron junto a los archivos del sitio (las de antes de que las copias salieran de él).
    MoveBackups,
    /// Archivo → Propiedades de página: el menú pide el título y la fuente y colores de la página
    /// (contesta `window.__popup.pageProps`).
    PagePropsRequest,
    /// Propiedades de página → Aplicar: solo lo que se cambió (`title: None` y cada `None` de
    /// `style` = no tocar; `Some("")` = quitar).
    SetPageProps { title: Option<String>, style: crate::css::PageStyle },
    /// Etiquetas → Tabla desde CSV: pide un archivo CSV o TSV y lo inserta como `<table>` donde
    /// iría una tabla nueva.
    InsertCsvTable,
    /// Edición → Exportar tabla a CSV: guarda el texto de la tabla seleccionada (o de la que
    /// contiene la selección) en un archivo CSV.
    ExportTableCsv,
    /// Archivo → Vista previa en el navegador (F12): guarda como Ctrl+S y, si se guardó, abre el
    /// documento con el navegador predeterminado.
    PreviewInBrowser,
    /// La tecla de una sección del panel (las teclas, en `shortcuts.json`):
    /// enciende el panel, vuelve a mostrar la sección si Preferencias la ocultó, la despliega y
    /// le da el foco. Nunca la pliega.
    ShowSection { section: String },
    /// F4: muestra u oculta el panel lateral (`prefs.show_panel`).
    TogglePanel,
    /// F5: vuelve a leer los archivos del sitio y recarga el lienzo desde el documento en memoria.
    RefreshView,
    /// La tecla de un menú: abre `help`, `snippets`, `search` o `review` de la barra.
    OpenMenuByKey { name: String },
    /// Edición → Externalizar JavaScript: pasa el texto del `<script>` seleccionado a un `.js`
    /// del sitio (pestaña sin guardar) y deja el `<script>` con `src` y vacío.
    ExternalizeScript,
    /// Archivo → Nuevo: sustituye el documento por la maqueta `layout` (`blank`, `basic`,
    /// `sidebar` o `landing`), tras preguntar por los cambios sin guardar.
    NewDocument { layout: String },
    /// Abre el archivo reciente número `index` de la lista enviada en `PanelState::recent`.
    OpenRecent { index: usize },
    /// Del lienzo, mientras se escribe en el elemento `id` y antes de dar el texto por hecho: solo
    /// para la copia de recuperación.
    EditDraft { id: NodeId, text: String },
    /// Como `EditDraft`, con el formato de lo escrito. Sin bloques: se dejó como estaba.
    EditRichDraft { from: Vec<NodeId>, blocks: Vec<RichNode> },
    /// Vacía la lista de archivos recientes.
    ClearRecent,
    /// Ancho del lienzo en píxeles lógicos para probar diseño responsivo; `None` = todo el espacio.
    SetViewport { width: Option<u32> },
    /// Esquema de color que ve la página (`prefers-color-scheme`): "system", "light" o "dark".
    SetTheme { theme: String },
    /// Idioma de la interfaz elegido en el menú: "system" o un código de `i18n::LANGUAGES`.
    /// Se guarda en la configuración y se aplica al reiniciar.
    SetLanguage { lang: String },
    /// Cambia (`Some`) o quita (`None`) una declaración de una regla de un `<style>`.
    SetDecl { style: NodeId, rule: usize, name: String, value: Option<String> },
    /// Desde la vista de código: el usuario escribió este HTML completo en la pestaña `tab`
    /// (`TabId::encode`). Si ya no es la activa (llegó tarde, tras cambiar de pestaña), se ignora.
    SetSource { html: String, tab: String },
    /// De la vista de código, mientras se escribe sin parar en la pestaña `tab` y antes de aplicarlo:
    /// solo para la copia de recuperación.
    CodeDraft { text: String, tab: String },
    /// Muestra u oculta la vista de código.
    SetCodeView { open: bool },
    /// Disposición del lienzo y la vista de código: "below", "side", "code" o "canvas".
    SetLayout { layout: String },
    /// Abre otro documento HTML del sitio (ruta relativa a la carpeta del documento).
    OpenPath { path: String },
    /// Abre un archivo de texto del sitio como pestaña de la vista de código: una hoja de
    /// estilo o cualquier otro tipo que el editor trate (el nombre viene de cuando solo eran `.css`).
    OpenCss { path: String },
    /// Un archivo de la barra de enlazados de la página activa (ruta absoluta, la que mandó el
    /// shell): se abre como pestaña o, si ya lo está, se activa.
    OpenLinked { path: String },
    /// Activa la pestaña `tab` de la fila (`TabId::encode`): una página o un archivo.
    ActivateTab { tab: String },
    /// Cierra la pestaña `tab` de la fila (solo si no tiene cambios sin guardar).
    CloseTab { tab: String },
    /// El botón `+` de la fila: el diálogo Nuevo.
    NewTab,
    /// Ctrl+Tab (`step` 1) o Ctrl+Mayús+Tab (`step` -1): la pestaña siguiente o la anterior de la
    /// fila, de forma circular.
    CycleTab { step: i32 },
    /// Ctrl+W: cierra la pestaña activa.
    CloseActiveTab,
    /// Desde la vista de código: el usuario editó el archivo de la pestaña `tab` (`TabId::encode`).
    /// Si ya no es la activa, se ignora (como `SetSource`).
    SetFileText { tab: String, text: String },
    /// El lienzo cargado con la versión `v` (la de su URL) se desplazó a `y` (px CSS).
    CanvasScroll { v: u32, y: f64 },
    /// La vista de código informa de su desplazamiento y su cursor en la pestaña `tab`: `view` es
    /// opaco para Rust y se le devuelve al volver a esa página.
    CodeView { tab: String, view: String },
    /// Cambia (`Some`) o quita (`None`) una declaración de una regla de un `.css` externo.
    SetFileDecl { path: String, rule: usize, name: String, value: Option<String> },
    /// Añade `<link rel="stylesheet">` al `<head>` del documento.
    LinkCss { path: String },
    /// Inserta una imagen del sitio (`<img src alt>`) relativa a la selección.
    InsertImage { path: String },
    /// Crea un archivo nuevo en la carpeta del sitio, de uno de los tipos que el editor abre, y
    /// lo abre: una página como documento y lo demás en su pestaña.
    NewFile { path: String },
    /// Envía a la Papelera un archivo o carpeta del sitio (tras confirmarlo en un diálogo).
    DeletePath { path: String },
    /// Renombra un archivo o carpeta del sitio; `new_name` es solo el nombre, sin carpetas.
    RenamePath { path: String, new_name: String },
    /// Vuelve a leer la carpeta del sitio.
    RefreshFiles,
    /// Se volvió a la ventana: comprueba si otro programa cambió los archivos abiertos.
    CheckDisk,
    /// El menú Buscar pide el texto de los archivos editables del sitio para buscar en ellos o,
    /// con `open`, el de las pestañas abiertas (sean del sitio que sean).
    SearchSite {
        #[serde(default)]
        open: bool,
        /// Filtros por tipo de archivo y por etiqueta.
        #[serde(default)]
        filter: Option<crate::tagsearch::SearchFilter>,
    },
    /// Interno: el resultado de una búsqueda con filtros, analizado en otro hilo.
    #[serde(skip)]
    SiteSearched { run: u64, json: String },
    /// Copia el elemento seleccionado (con su contenido) al portapapeles del editor.
    Copy,
    /// Pega lo copiado justo después del elemento seleccionado.
    Paste,
    /// Ctrl+V (o Ctrl+Mayús+V, `plain`) en la página, con lo que hay en el portapapeles del sistema:
    /// pega lo copiado en Temiktli o, si no hay nada, `html` (lo copiado con formato, si lo hay) convertido
    /// en HTML limpio. Sin formato, o si es `plain`, el texto en párrafos.
    PasteText {
        text: String,
        plain: bool,
        #[serde(default)]
        html: Option<String>,
    },
    /// La barra de herramientas abre un menú desplegable (`insert`, `view`, `search` o
    /// `review`) bajo el botón cuyo borde izquierdo está en `x` (píxeles lógicos).
    OpenMenu { name: String, x: f64 },
    /// Cierra el menú desplegable. `refocus` (lo manda Esc) pide devolver el foco del teclado al
    /// botón de la barra que lo abrió; un clic en otra parte no lo pide: el foco ya está donde se pulsó.
    CloseMenu {
        #[serde(default)]
        refocus: bool,
    },
    /// El menú desplegable mide lo que necesita (píxeles lógicos): se ajusta la ventana.
    MenuSize { width: f64, height: f64 },
    /// Desde Propiedades: sustituye el interior del elemento por este HTML.
    SetInner { id: NodeId, html: String },
    /// El panel pide revisar el documento (validación y accesibilidad).
    Review,
    /// Guarda el elemento seleccionado como snippet propio con este nombre.
    SaveSnippet { name: String },
    /// Inserta una pieza según dónde esté el usuario (en el cursor de la vista de código o en el
    /// lienzo). `id` es el de una pieza del catálogo o de los fragmentos de serie, o `user:<n>`
    /// para el fragmento propio número `n`; `today` es la fecha local (`YYYY-MM-DD`) de quien lo
    /// manda, para las piezas que la llevan.
    InsertPiece { id: String, today: String },
    /// Una vista recibió el foco: `"canvas"` o `"code"`. Decide dónde va la próxima pieza.
    Focus { view: String },
    /// Marca (`on`) o desmarca la pieza `id` del panel Insertar como favorita (`tag.<t>` para
    /// las etiquetas de Comunes). Rust lo guarda en `config.json` y responde con `__panel.catalog(…)`.
    SetFavorite { id: String, on: bool },
    /// Categoría elegida en el panel Insertar: `"common"`, un grupo del catálogo o `"favorites"`.
    SetInsertCategory { category: String },
    /// Borra el snippet propio número `index` (el `n` de su `user:<n>`).
    DeleteSnippet { index: usize },
    /// Guarda un fragmento propio desde el editor del menú: el número `index` (el `n` de su
    /// `user:<n>`) si se edita, `None` si es nuevo. `after` no vacío = envuelve la selección.
    /// Rust responde con `__popup.snippetSaved(clave)` o, si no vale, `__popup.snippetError(aviso)`.
    SaveUserSnippet { index: Option<usize>, name: String, description: String, folder: String, before: String, after: String },
    /// El menú abre el editor de fragmentos: sin `index` («Nuevo fragmento») pide la selección
    /// actual (la del código o el HTML del elemento del lienzo); con él, el fragmento propio
    /// entero para editarlo. Rust responde con `__popup.snippetDraft(…)`.
    SnippetDraft {
        #[serde(default)]
        index: Option<usize>,
    },
    /// Respuesta de la vista de código a `__code.selectedText()`: el texto seleccionado.
    DraftText { text: String },
    /// La vista de código insertó la pieza `name` pedida con `__code.insertPiece`.
    PieceInserted { name: String },
    /// Limpia el HTML del elemento seleccionado (o de todo el cuerpo si no hay selección):
    /// restos de Word, atributos de estilo, etiquetas vacías y formato semántico.
    CleanHtml,
    /// Indenta todo el HTML del documento con tabulaciones (una acción que se puede deshacer).
    IndentHtml,
    /// Reduce todo el HTML del documento: sin comentarios ni espacios sobrantes (se puede deshacer).
    MinifyHtml,
    /// Activa o desactiva la revisión automática al guardar.
    SetAutoReview { on: bool },
    /// Desde la ventana Preferencias: el conjunto entero de preferencias. Rust lo pasa por
    /// `Prefs::from_value`, así que un valor malo vuelve a su valor por defecto.
    SetPrefs { prefs: serde_json::Value },
    /// Vuelve las preferencias a sus valores por defecto.
    ResetPrefs,
    /// Acerca (`step` > 0), aleja (`step` < 0) o devuelve a 100 % (`step` = 0) el zoom del lienzo.
    ZoomCanvas { step: i32 },
    /// Vista → Código primero: el código va antes que el lienzo (arriba o a la izquierda).
    SetCodeFirst { on: bool },
    /// La tecla de una casilla del menú Vista: la preferencia `name` (`code_first`, `show_invisibles`)
    /// pasa a lo contrario.
    TogglePref { name: String },
    /// Preferencias → General: escribe `languages/<code>.json` con los textos del idioma activo,
    /// listo para traducir (no sobrescribe un archivo que exista).
    CreateLanguageTemplate { code: String, name: String },
    /// Preferencias → General: abre la carpeta de idiomas (la crea si falta).
    OpenLanguagesFolder,
    /// Abre la ventana Preferencias.
    OpenPreferences,
    /// Abre la ventana de una herramienta (`tools::TOOLS`) o la trae al frente.
    OpenTool { tool: String },
    CloseTool { tool: String },
    /// Un mensaje de la ventana de una herramienta: lo entiende el archivo de cada una.
    Tool { tool: String, msg: serde_json::Value },
    /// Lo que devuelve el hilo de trabajo de una herramienta. Nunca llega de una página.
    #[serde(skip)]
    ToolDone { tool: String, run: u64, msg: serde_json::Value },
    /// La ventana Preferencias se cerró.
    ClosePreferences,
    /// Lo que la vista de código guardaba antes en `localStorage`; solo se usa si `Prefs` aún
    /// no lo tiene.
    LegacyPrefs {
        #[serde(default)]
        wrap: Option<bool>,
        #[serde(default)]
        auto_review: Option<bool>,
    },
    /// Aplica el arreglo de un clic del aviso número `index` de la última revisión.
    FixIssue { index: usize },
    /// Respuesta del lienzo a la comprobación de contraste: los textos que no llegan al
    /// mínimo, cuántos se comprobaron y cuántos no se pudieron (fondo con imagen, etc.).
    Contrast { items: Vec<ContrastItem>, checked: usize, skipped: usize },
    /// Desde la vista de código: el cursor está en esta posición (unidades UTF-16) del HTML
    /// mostrado. Solo se envía cuando el texto coincide con el del documento.
    CursorAt { offset: usize },
    /// Desde la vista de código, al pulsar Tab: ¿hay una abreviatura (`ul>li*3`) justo antes
    /// del cursor? `before` es el texto hasta el cursor y `unit`, la sangría de un nivel. Rust
    /// responde con `__code.expansion(…)`, o con `null` para sangrar como siempre.
    ExpandAbbreviation { before: String, unit: String },
    /// Desde la vista de código: un comando no se pudo hacer y hay que decirlo en la barra de
    /// estado. `notice` dice cuál: `"comment_nested"` (lo que se quería comentar ya contiene un
    /// comentario) o `"comment_mixed"` (mezcla HTML con parte de un bloque de CSS o de JS).
    CodeNotice { notice: String },
    /// Desde el menú Edición → Código: ejecutar en la vista de código el comando `name`
    /// ("comment", "duplicate", "upper", "lower", "goto", "parent", "child" o "balance") sobre
    /// lo que haya seleccionado allí.
    CodeCommand { name: String },
    /// El panel pide los recursos del sitio; Rust responde con `__panel.assets(…)` (o `null`
    /// si el documento aún no tiene carpeta).
    ListAssets,
    /// Estilos: `true` muestra todas las reglas de la página (diseñador de CSS), `false`
    /// solo las que afectan al elemento seleccionado.
    SetStylesMode { all: bool },
    /// Añade la regla vacía `selector` a la hoja (`file` si es un `.css`; si no, el `<style>`
    /// `style`), dentro de `context` (p. ej. `@media print`) si se da.
    AddRule { style: NodeId, file: Option<String>, selector: String, context: Option<String> },
    /// Quita la regla número `rule` de esa hoja.
    RemoveRule { style: NodeId, file: Option<String>, rule: usize },
    /// Cambia el selector de la regla número `rule` de esa hoja.
    SetSelector { style: NodeId, file: Option<String>, rule: usize, selector: String },
    /// Crea un `<style>` vacío al final del `<head>`.
    AddStyleBlock,
    /// Inserta un `<video>` o `<audio>` con el archivo del sitio `path`.
    InsertMedia { path: String },
    /// Se empieza a arrastrar del panel el archivo del sitio `path`; `None`: se ha soltado.
    DragFile { path: Option<String> },
    /// Archivos → Insertar en el código: el archivo `path`, en el cursor.
    InsertFileAtCursor { path: String },
    /// La vista de código pregunta qué escribir para el archivo `path` en `at` (UTF-16) de su pestaña
    /// `tab`, que es un sitio `context` (`dropfile.js`).
    FilePiece { path: String, context: String, at: usize, tab: String },
    /// Añade `<script src>` con el archivo del sitio `path` antes de `</body>`.
    AddScript { path: String },
    /// Convierte el documento en una plantilla `.dwt` (Rust pregunta dónde guardarla).
    SaveAsTemplate,
    /// Crea una página nueva desde una plantilla del sitio (Rust pregunta cuál y dónde).
    NewFromTemplate,
    /// Marca el elemento seleccionado de la plantilla abierta como región editable `name`.
    MakeRegion { name: String },
    /// El menú abre el formulario de aplicar una plantilla: Rust responde con
    /// `__popup.applyTemplate([{path, regions, error}])`.
    ApplyTemplateRequest,
    /// Qué se perdería con esa plantilla y esa región. Responde `__popup.applyLost(…)`.
    ApplyTemplateCheck { path: String, region: String },
    /// Aplica a la página la plantilla `path`, con su contenido en la región `region`.
    ApplyTemplate { path: String, region: String },
    /// Quita de la página las marcas de su plantilla: pasa a ser una página corriente.
    DetachTemplate,
    /// Inserta donde está el usuario una copia del elemento de biblioteca `path` (`Library/pie.lbi`).
    InsertLibraryItem { path: String },
    /// Abre el original de la copia en la que está la selección.
    OpenLibraryItem,
    /// Convierte la copia en la que está la selección en HTML corriente.
    DetachLibraryItem,
    /// Guarda lo seleccionado como el elemento de biblioteca `name` y deja en su lugar una copia.
    CreateLibraryItem { name: String },
    /// Comprueba los enlaces de todas las páginas y hojas de la carpeta del sitio: enlaces a
    /// archivos que no existen y páginas a las que nadie enlaza. Rust responde con
    /// `__popup.links(…)` (o `null` si el documento aún no tiene carpeta).
    CheckLinks,
    /// Revisa las páginas y plantillas de la carpeta del documento (sin el contraste); se
    /// responde con `__popup.siteReview(…)` (o `null` si el documento aún no tiene carpeta).
    ReviewSite,
    /// El resultado de `ReviewSite`, ya en JSON, que llega del hilo que lo calcula. `run` dice
    /// de qué petición es: solo vale la última. No lo puede mandar un webview.
    #[serde(skip)]
    SiteReviewed { run: u64, json: String },
    /// Interno, como `SiteReviewed`: el informe de `CheckLinks`.
    #[serde(skip)]
    LinksChecked { run: u64, json: String },
    /// Interno, como `SiteReviewed`: los recursos de `ListAssets`.
    #[serde(skip)]
    AssetsListed { run: u64, json: String },
    /// Aplica un reemplazo calculado en el panel sobre varios archivos. `count` es el total
    /// de coincidencias (para confirmarlo con el usuario).
    ReplaceInSite { count: usize, files: Vec<SiteEdit> },
    /// Abre `path` (.html o .css) y selecciona `len` caracteres desde la línea y columna
    /// dadas (ambas desde 0, en unidades de UTF-16 como las de JavaScript). Con `tab` (el
    /// resultado de buscar en las pestañas) es esa pestaña, y `path` solo su nombre.
    GoTo {
        path: String,
        line: usize,
        col: usize,
        len: usize,
        #[serde(default)]
        tab: Option<String>,
    },
    /// Respuesta del lienzo: qué reglas (en el orden enviado) afectan al elemento `id`.
    Matches { id: NodeId, rules: Vec<bool> },
}

/// Un texto cuyo contraste con su fondo no llega al mínimo, medido en el lienzo.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ContrastItem {
    pub id: NodeId,
    pub ratio: f64,
    pub fg: String,
    pub bg: String,
    /// Texto grande (≥ 24 px, o ≥ 18,66 px en negrita): el mínimo es 3:1 en vez de 4,5:1.
    pub large: bool,
}

/// Texto nuevo de un archivo del sitio. `from_len` (en unidades UTF-16) es el largo del texto
/// sobre el que se calculó: si el archivo cambió desde entonces, no se aplica. Con `tab` es el de
/// esa pestaña abierta, y `path` solo su nombre.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SiteEdit {
    pub path: String,
    pub from_len: usize,
    pub text: String,
    #[serde(default)]
    pub tab: Option<String>,
    /// Huella de ese texto (`tagsearch::text_hash`): si no coincide, cambió y no se aplica.
    #[serde(default)]
    pub from_hash: Option<u32>,
}

/// Rust → lienzo.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "type")]
pub enum Patch {
    Highlight { id: Option<NodeId> },
    /// Dónde caería el próximo elemento: dentro de `parent`, antes del hijo número `index`
    /// (mismo criterio que `Insert`). `None` = no hay un sitio claro y no se dibuja nada.
    InsertMark { parent: Option<NodeId>, index: usize },
    /// Respuesta a `DragOver`: `ok` si se puede soltar ahí; si no, `why` dice por qué.
    DropState { ok: bool, why: Option<String> },
    SetAttr { id: NodeId, name: String, value: Option<String> },
    SetText { id: NodeId, text: String },
    Insert { parent: NodeId, index: usize, html: String },
    Remove { id: NodeId },
    /// El documento cambió por completo: hay que recargar el lienzo.
    Reload,
}

/// Un tramo de la ruta del elemento seleccionado (`div.hero`).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Crumb {
    pub id: NodeId,
    pub label: String,
}

/// Una línea del resumen plano del árbol (panel DOM): un elemento o un texto.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct OutlineItem {
    /// 0 en las líneas de texto.
    pub id: NodeId,
    /// `html` = 0.
    pub depth: usize,
    /// `div#main.hero`, `p`; en texto, el texto recortado y sin comillas.
    pub label: String,
    /// Línea de texto (no seleccionable).
    #[serde(default, skip_serializing_if = "is_false")]
    pub text: bool,
    /// `structural_key` del elemento; vacío en las líneas de texto. No viaja: el panel la saca de
    /// las profundidades (`domtree.js`), y en una página grande era la mitad del envío.
    #[serde(skip)]
    pub key: Vec<usize>,
    /// Tiene hijos que se muestran.
    #[serde(default, skip_serializing_if = "is_false")]
    pub kids: bool,
    /// No es `html`, `head` ni `body`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub can_delete: bool,
    /// `can_delete` y no es un elemento vacío ni de texto crudo.
    #[serde(default, skip_serializing_if = "is_false")]
    pub can_unwrap: bool,
    /// Se puede envolver con un `<div>` sin romper el anidado (ni `html`, `head`, `body`, ni lo
    /// que solo va en el `<head>` o dentro de una lista, tabla…).
    #[serde(default, skip_serializing_if = "is_false")]
    pub can_wrap: bool,
    /// Se puede duplicar: ni `html`, `head`, `body`, ni lo que es único en el `<head>`
    /// (`<title>`, `<base>`, `<meta charset>`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub can_duplicate: bool,
}

fn is_false(b: &bool) -> bool {
    !b
}

/// Lo que cambia en el árbol que tiene el panel: `items` sustituye a todo menos las `from` primeras
/// líneas y las `tail` últimas, y a los ids de estas se les suma `shift` (al escribir una etiqueta
/// en el código, los de detrás se corren todos).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct OutlineEdit {
    pub from: usize,
    pub tail: usize,
    pub shift: i64,
    pub items: Vec<OutlineItem>,
}

/// Lo que se recuerda de cada línea del último árbol enviado: un resumen de lo que enseña y su id.
pub type OutlineSent = Vec<(u64, NodeId)>;

impl OutlineEdit {
    /// Lo que hay que mandar para pasar de `sent` a `items`, y deja en `sent` lo de ahora. `None` si
    /// el panel ya lo tiene. Con `sent` vacío va entero.
    pub fn between(sent: &mut OutlineSent, mut items: Vec<OutlineItem>) -> Option<OutlineEdit> {
        use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
        let look = BuildHasherDefault::<DefaultHasher>::default();
        let now: OutlineSent = items
            .iter()
            .map(|i| (look.hash_one((i.depth, &i.label, i.text, i.kids, i.can_delete, i.can_unwrap, i.can_wrap, i.can_duplicate)), i.id))
            .collect();
        let from = sent.iter().zip(&now).take_while(|(a, b)| a == b).count();
        let mut shift = None;
        let tail = sent[from..]
            .iter()
            .rev()
            .zip(now[from..].iter().rev())
            .take_while(|(a, b)| {
                let by = b.1 as i64 - a.1 as i64;
                // Las líneas de texto no tienen id que correr.
                a.0 == b.0 && if a.1 == 0 || b.1 == 0 { a.1 == b.1 } else { *shift.get_or_insert(by) == by }
            })
            .count();
        let same = from == sent.len() && from == now.len();
        items.truncate(now.len() - tail);
        items.drain(..from);
        *sent = now;
        (!same).then_some(OutlineEdit { from, tail, shift: shift.unwrap_or(0), items })
    }
}

/// Rust → panel: elemento seleccionado.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SelectionInfo {
    pub id: NodeId,
    pub tag: String,
    /// Ruta estilo Dreamweaver: `html > body > div.hero > h1`.
    pub path: String,
    /// La misma ruta paso a paso, de `html` al elemento, para poder seleccionar cada tramo.
    pub crumbs: Vec<Crumb>,
    /// Atributos editables, sin el marcador interno del editor.
    pub attrs: Vec<(String, String)>,
    /// `Some` solo si el elemento contiene únicamente texto.
    pub text: Option<String>,
    /// El interior en HTML, para elementos con elementos dentro (donde `text` es `None`).
    pub inner_html: Option<String>,
    /// Tiene interior editable pero es demasiado grande para ofrecerlo aquí.
    pub inner_large: bool,
    pub can_delete: bool,
}

/// Entrada de la carpeta del sitio. `path` es relativa a la carpeta del documento y usa `/`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct FileEntry {
    pub path: String,
    pub is_dir: bool,
    /// Se abre como texto en una pestaña de la vista de código (una hoja de estilo, un `.js`,
    /// un `.svg`…): lo decide quien hace el listado, para que el panel no repita la lista de tipos.
    #[serde(default)]
    pub tab: bool,
    /// Se abre como documento, con lienzo (`.html`, `.dwt`, una página de servidor…): lo decide
    /// quien hace el listado, como `tab`.
    #[serde(default)]
    pub page: bool,
}

/// Una hoja de estilo de la página para el panel: un `<style>` (`style`) o un `.css` del
/// sitio (`file`, ruta del sitio; `style` es 0).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct StyleSource {
    pub style: NodeId,
    pub file: Option<String>,
}

/// Un archivo abierto como pestaña de la vista de código (el nombre viene de cuando solo eran `.css`).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct OpenCss {
    pub path: String,
    pub dirty: bool,
}

/// Rust → panel: estado completo. Se reenvía entero tras cada acción.
#[derive(Serialize, Deserialize, Debug, Default, Clone, PartialEq)]
pub struct PanelState {
    pub selection: Option<SelectionInfo>,
    pub can_undo: bool,
    pub can_redo: bool,
    /// Hay un elemento copiado que se puede pegar.
    pub can_paste: bool,
    /// La selección es una tabla o está dentro de una: se puede exportar a CSV.
    pub can_export_table: bool,
    /// Edición → Tabla: lo que se puede hacer con la celda seleccionada. Vacío: nada, o no hay celda.
    pub table_ops: Vec<TableOp>,
    /// La selección es un `<script>` sin `src` y con texto: se puede externalizar.
    pub can_externalize: bool,
    /// A la página activa se le puede aplicar una plantilla.
    pub can_apply_template: bool,
    /// La ruta de la plantilla de la que sale la página activa (`/Templates/base.dwt`).
    pub page_template: Option<String>,
    /// La ruta del elemento de biblioteca del que viene la selección (`/Library/pie.lbi`).
    pub library_item: Option<String>,
    /// Con la selección se puede crear un elemento de biblioteca.
    pub can_make_library: bool,
    /// Resultado de la última revisión, mientras siga vigente (el documento no ha cambiado).
    pub review: Option<ReviewCounts>,
    pub dirty: bool,
    pub file_name: String,
    /// Ruta del documento dentro del sitio (`index.html`, `Templates/base.dwt`).
    pub doc_path: String,
    /// Desde dónde se escriben sus enlaces: `doc_path` o la carpeta de su `<base>` (vacía, la raíz).
    pub links_from: String,
    /// Mensaje breve para la barra de estado (errores, avisos).
    pub status: String,
    /// Gravedad del aviso (`none`, `info`, `warning` o `error`): las vistas no la adivinan mirando el texto.
    pub status_kind: String,
    /// Cuenta los avisos: sube cada vez que una orden deja uno, aunque el texto sea el mismo que
    /// el anterior (guardar dos veces seguidas), para que la vista lo vuelva a señalar.
    pub status_seq: u64,
    pub viewport: Option<u32>,
    pub theme: String,
    /// Idioma configurado para marcarlo en el menú: "system" o un código de idioma.
    pub language: String,
    /// Reglas CSS que afectan al elemento seleccionado, en orden de aparición.
    pub rules: Vec<RuleView>,
    /// El panel Estilos muestra todas las reglas de la página, no solo las del elemento.
    pub styles_all: bool,
    /// Con `styles_all`: todas las reglas de la página y sus hojas (también las vacías).
    pub all_rules: Vec<RuleView>,
    pub style_sources: Vec<StyleSource>,
    pub code_open: bool,
    /// Disposición del lienzo y la vista de código: "below", "side", "code" o "canvas".
    pub layout: String,
    /// Contenido de la carpeta del sitio; `None` si no cambió desde el último envío.
    pub files: Option<Vec<FileEntry>>,
    /// Las clases de la página (de sus elementos y de sus hojas), ordenadas y sin repetir, para
    /// Propiedades; `None` si no cambiaron desde el último envío.
    #[serde(default)]
    pub classes: Option<Vec<String>>,
    /// El documento tiene ruta en disco, así que hay carpeta que mostrar.
    pub has_folder: bool,
    pub css_open: Vec<OpenCss>,
    /// Pestaña activa de la vista de código (`None` = el documento HTML).
    pub active_file: Option<String>,
    /// Lenguaje de la pestaña activa (`html`, `css`, `js`, `json`, `xml`, `cs`, `vb` o `text`; el documento es
    /// `html`): las vistas no lo adivinan mirando cómo acaba el nombre del archivo.
    pub active_lang: String,
    /// Codificación del archivo de la pestaña activa (`windows-1252`…); `None` si es UTF-8.
    pub encoding: Option<String>,
    /// El documento es una página de servidor (`.aspx`, `.ascx`, `.master`).
    pub server_page: bool,
    /// Archivos recientes (ruta completa), el último abierto el primero. `OpenRecent` los
    /// nombra por su posición aquí.
    pub recent: Vec<String>,
    /// Dónde irá la próxima pieza que se inserte: `"canvas"` o `"code"`.
    pub insert_where: String,
    /// Resumen del árbol del documento para la sección DOM: `Some` solo con la sección abierta y
    /// si cambió desde el último envío (`None` = el panel conserva el que tiene).
    pub outline: Option<OutlineEdit>,
    /// Nombres (traducidos) de los pasos que se pueden deshacer, del más antiguo al último.
    /// `None` si no cambiaron desde el último envío (el panel conserva los que tiene); viaja
    /// siempre junto con `redo_names`.
    pub undo_names: Option<Vec<String>>,
    /// Nombres de los pasos que se pueden rehacer, el próximo a rehacer primero (`None` como
    /// `undo_names`).
    pub redo_names: Option<Vec<String>>,
    /// Las preferencias del usuario (ventana Preferencias).
    pub prefs: crate::prefs::Prefs,
}
