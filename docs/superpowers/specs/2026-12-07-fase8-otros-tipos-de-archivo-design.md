# Fase 8 — Otros tipos de archivo en pestañas — diseño

Fecha: 2026-12-07. Rama: `fusion`. Estado: aprobado por el usuario el 2026-12-07.

## Intención y porqué

La fusión de Temiktli y Zahualli debe conservar las funciones de los dos programas. En la tabla de
paridad (`docs/fusion-paridad.md` §1.1) sigue «sin fase» la fila «Editar otros tipos (JS, PHP,
JSON, XML, SVG, LESS/SCSS, TXT)». Hoy un sitio real tiene scripts y datos que Temiktli no deja
abrir: en el panel Archivos salen desactivados. Quien trabaja un sitio debe poder abrir, editar y
guardar su `.js` igual que su `.css`, sin salir del programa.

La fase además prepara la de «herramientas de página»: «Externalizar JS» crea un `.js`, y no tiene
sentido crearlo si luego no se puede abrir.

## Objetivos

1. Los archivos de texto del sitio de los tipos de la tabla de abajo se abren como pestañas de la
   vista de código, se editan y se guardan, igual que hoy una hoja de estilo.
2. Cada pestaña tiene el color de sintaxis y los comandos de la Fase 7 que le corresponden por su
   lenguaje.
3. Esos tipos se pueden crear desde el panel Archivos.
4. «Buscar en el sitio» y «Reemplazar en el sitio» los incluyen.
5. Las filas correspondientes de `docs/fusion-paridad.md` (§1.1, §1.2, §1.5, §1.6 y §3.4) quedan
   al día.

## No objetivos

- Varios documentos HTML con lienzo: el documento sigue siendo uno. Una página `.html` se sigue
  abriendo como documento, no como pestaña de texto.
- Archivos de fuera del sitio abierto, y abrir estos tipos con **Archivo → Abrir**.
- Lectores de sintaxis propios para PHP, LESS y SCSS (decidido por el usuario: ver abajo).
- Dar formato a CSS o JSON, validar JSON y sugerencias (autocompletado) propias de los tipos nuevos.
- Que el lienzo refleje lo editado en una pestaña que no es una hoja de estilo antes de guardar.
- Reescribir, al renombrar, las rutas escritas dentro de un `.js` o un `.json`, y comprobar enlaces
  dentro de ellos.
- Otras codificaciones que UTF-8.
- Abrir scripts desde el panel Recursos y la «barra de archivos relacionados» de Zahualli.
- Cualquier tipo que no esté en la tabla: la lista es cerrada.

## Antiobjetivos (sería un fallo aunque «funcione»)

- Una regresión en las hojas de estilo: el panel Estilos, el lienzo que ve la hoja sin guardar y el
  deshacer de los cambios de hoja deben seguir exactamente como están.
- Que una pestaña de un tipo nuevo se sirva al lienzo como si fuera una hoja. Hoy `serve` devuelve
  cualquier pestaña abierta con `text/css`: un `.svg` abierto dejaría de verse como imagen.
- Que los archivos nuevos dejen fuera de «Buscar en el sitio» páginas u hojas que hoy entran, por
  agotar el presupuesto total de lectura.
- Abrir un archivo enorme (un script minificado de varios megas) y que la vista de código se
  cuelgue.
- Sugerencias de HTML, cierre automático de etiquetas o Emmet actuando al escribir en un `.js`.
- Un tipo que se abre pero no se puede crear o buscar (o al revés) porque dos listas se
  desajustaron.
- Perder cambios: cerrar una pestaña con cambios, salir o abrir otro documento se comportan con
  los tipos nuevos igual que hoy con las hojas.

## Comportamiento decidido por el usuario

El usuario eligió estas tres cosas el 2026-12-07.

- **Tema de la fase**: otros tipos de archivo en pestañas de código, ampliando las que ya existen
  para `.css`. Sin varios documentos HTML.
- **Alcance del color**: «todos abren, color aproximado». PHP, LESS y SCSS se abren y se editan
  ya; LESS y SCSS usan el color de CSS y PHP se ve sin color. Sus lectores propios quedan para
  cuando se echen en falta.
- **Enfoque**: el A (abajo).

## Tabla de tipos

| Extensiones | Se trata como | Color | Ctrl+/ | Etiquetas (Alt+↑, Alt+↓, pareja) | Sugerencias |
|---|---|---|---|---|---|
| `.js` `.mjs` | JavaScript | el de `<script>` | `//` en cada línea | no | no |
| `.json` | JSON | el de JavaScript | avisa: no admite comentarios | no | no |
| `.xml` `.svg` | XML | el de HTML | `<!-- … -->` | sí | no |
| `.less` `.scss` | CSS | el de CSS | `/* … */` | no | las de CSS |
| `.php` `.txt` `.md` | texto plano | ninguno | avisa: sin comentarios | no | no |

`.css` y el documento HTML siguen como hoy. Ctrl+M (equilibrar llaves), duplicar línea, mayúsculas
y minúsculas, ir a línea, buscar y reemplazar en la pestaña, el ajuste de línea y el cierre
automático de comillas y llaves funcionan en todas.

## Enfoques

Se consideraron tres formas de construirlo. El usuario eligió la A.

- **A. Una tabla de tipos de archivo en Rust (elegido).** Un único sitio que dice, para cada
  extensión, qué lenguaje es, si se crea desde Archivos y si entra en Buscar. La lista de pestañas
  de texto que ya existe (`css_files`) se generaliza, y Rust le dice a cada vista qué es cada
  archivo en vez de que cada vista lo deduzca de la extensión. Añadir un tipo después es una línea.
  Coste: un primer commit mecánico que renombra «css» a «archivo de texto» en unas 55 líneas de
  `main.rs`.
- **B. Ampliar cada comprobación donde está.** Ensanchar las ocho comprobaciones de `.css` de
  `main.rs` y las listas de `panel.html` y `site.rs`. Es el cambio más pequeño, pero la lista de
  tipos queda repetida en tres sitios y dos lenguajes, y se desajusta con el tiempo.
- **C. Una segunda lista de pestañas** solo para los tipos nuevos. No toca el código de CSS, pero
  duplica activar, cerrar, guardar y seguir renombrados y borrados.

## Cómo funciona hoy lo que se toca

- `crates/temiktli-shell/src/main.rs`:
  - `App.css_files: Vec<CssBuf>` son las pestañas de texto: hojas `.css` y los `.html` que no son
    el documento (los deja «Reemplazar en el sitio» o una plantilla al guardarse). Cada una guarda
    su ruta relativa al sitio, su texto y lo último guardado. `active_file` es la pestaña activa
    (`None` = el documento).
  - `load_buffer` carga una pestaña: rechaza lo que no sea `.css` o página con `status.css_only`,
    exige UTF-8 y quita la marca de orden de bytes. `open_css` la carga y la activa.
  - `push_code` envía a la vista de código el texto de la pestaña activa y su lenguaje (`'css'` o
    `'html'`); `push_tabs`, la lista de pestañas.
  - `set_file_text` recibe lo escrito en una pestaña y pide al lienzo recargar sus hojas. Lo
    mismo hacen `commit_css` (reemplazar en el sitio, plantillas, panel Estilos), `restore_css`
    (deshacer y rehacer) y el final de renombrar. `sync_overrides` copia el texto de **todas** las
    pestañas a `Shared.overrides`, y `serve` las devuelve al lienzo con `text/css`.
  - `save_css_files` guarda con Ctrl+S todas las pestañas con cambios, cada una con su `.bak`.
    `close_css` no cierra una pestaña con cambios: avisa.
  - `go_to` (ir a un resultado de búsqueda) tiene tres caminos: un `.css` se abre en pestaña; un
    `.html` que ya tiene pestaña, se activa esa pestaña; cualquier otra cosa se intenta abrir como
    documento.
  - `replace_in_site` y `search_site` solo admiten `.css` y páginas. `search_site` recorre
    `site_files` en el orden del árbol, con 1 MB por archivo leído del disco y 8 MB en total; el
    texto de una pestaña abierta entra sin el límite por archivo. Solo ve lo que lista el panel
    (`list_site`: hasta 4 niveles y 800 entradas, sin archivos ocultos, `node_modules` ni
    `target`).
  - `new_file` crea el archivo y lo abre: pestaña si es `.css`, documento si no.
  - Borrar y renombrar desde Archivos ya mantienen las pestañas al día (`css_files.retain`,
    `open_files_follow_a_rename`). Al renombrar con «actualizar enlaces», el texto de **cada**
    pestaña abierta se reajusta en memoria como si fuera CSS (`relink::retarget` con `Kind::Css`),
    también el de una pestaña `.html`; en disco solo se tocan páginas y hojas (`relink::kind_of`).
  - Otros recorridos de todas las pestañas (`check_links`, `list_assets`,
    `update_template_pages`) filtran después por extensión.
- `crates/temiktli-shell/src/site.rs`: `NEW_FILE_EXTS` (`css`, `html`, `htm`), `is_page` y
  `new_file_template` (una hoja nueva nace con un comentario con su nombre; una página, con su
  esqueleto).
- `crates/temiktli-core/src/assets.rs`: `kind_of` ya clasifica por extensión, pero para el panel
  Recursos (allí un `.svg` es imagen y un `.js` es script). `protocol.rs`: `FileEntry { path,
  is_dir }`, `OpenCss`, y los mensajes `OpenCss`, `ActivateFile`, `CloseFile`, `SetFileText`.
- `crates/temiktli-shell/assets/panel.html` (panel Archivos): una fila se activa si es página,
  `.css` o imagen; el clic manda `OpenPath`, `OpenCss` o `InsertImage`. Lo demás sale desactivado
  con `panel.files.unsupported`. El menú contextual (`showMenu`) tiene Renombrar, Borrar y, en un
  `.css`, Vincular.
- `crates/temiktli-shell/assets/code.html`: `mode` vale `'html'` o `'css'` y decide el color
  (`paint`), las sugerencias (`complOpts`), el cierre de etiquetas, Emmet y qué comandos de
  `codeops.js` aplican. `activePath` es la ruta de la pestaña activa. Una pestaña `.html` que no
  es el documento trabaja en `'html'` y tiene hoy todo lo del HTML.
- `assets/highlight.js`: pone `highlightHtml` y `highlightCss` en `window` y exporta para node
  `{ highlight, highlightCss }`; el lector de JavaScript (`js`) existe pero solo se usa dentro de
  `<script>`. `assets/codeops.js`: `languageAt`, `toggleComment` y `balance` reciben `base`, y todo
  lo que no es `'css'` lo tratan como HTML; `scan` lee etiquetas y ya entiende `/>`.
- `assets/popup.html`: «Etiqueta padre» e «hija» se desactivan cuando `active_file` acaba en
  `.css`.

## Restricciones

- Solo la rama `fusion`; commits pequeños en español (`shell: …`, `core: …`, `docs: …`); sin push.
- Todo texto nuevo o cambiado de la interfaz, en los 7 idiomas (`crates/temiktli-shell/locales/`),
  con claves enteras. Sin nombres de productos de terceros.
- Punto de partida verificado en `02637a1`: `cargo test --workspace` 188 (core) + 143 (shell);
  compilación limpia con `-D warnings`; clippy en la base (core 14, shell 7, 8 en pruebas); cinco
  pruebas JS; e2e 135/135 sin «diálogos». Sin avisos nuevos.
- La e2e usa la copia portable; el escenario «diálogos» no se ejecuta sin permiso del usuario.
- Los `.js` de `assets/` se incrustan dentro de un `<script>` de la página: no pueden contener el
  literal de apertura de comentario HTML ni una etiqueta de cierre de script (en `codeops.js` van
  partidos). Una prueba de Rust cuenta los cierres de script de la página de código.

## Suposiciones del autor (a revisar)

Lo que sigue no lo decidió el usuario: es el criterio del autor para lo que las tres decisiones de
arriba no detallan. El código de Zahualli no está en este repo, así que no es una copia de su
comportamiento.

1. **Lista de tipos**: los de la tabla, cerrada. `.md` y `.mjs` los añade el autor; el resto sale
   de la fila de paridad. Lo que no está en la tabla sigue desactivado en Archivos.
2. **Abrir**: en Archivos, la fila de un tipo de la tabla se activa; el clic o Enter abre su
   pestaña y muestra la vista de código, como hoy un `.css`. Lleva el mismo punto de «sin guardar».
   Sin sitio (documento nunca guardado) no se abre nada: el aviso que ya existe.
3. **`.svg`**: el clic sigue insertándolo como imagen. Su menú contextual gana «Abrir en el
   código» (el menú ya se abre también con la tecla de menú y Mayús+F10).
4. **XML y SVG** usan el lector de HTML: dentro de un `<style>` es CSS y dentro de un `<script>`,
   JavaScript, para el color, para Ctrl+/ y para Ctrl+M. Límite aceptado: los nombres que en HTML
   son elementos vacíos (`link`, `meta`, `br`…) se leen como vacíos también aquí, así que un
   `<link>…</link>` no encuentra su pareja.
5. **JSON** se pinta con el lector de JavaScript (cadenas, números, `true`, `false`, `null`).
6. **LESS y SCSS** son CSS a todos los efectos: color, Ctrl+/ con `/* … */`, Ctrl+M y las
   sugerencias de CSS. Límite aceptado: los comentarios `//` no se reconocen, así que una comilla
   suelta dentro de uno descoloca el color hasta la siguiente.
7. **PHP, TXT y MD** son texto plano: sin color, Ctrl+/ avisa y Ctrl+M cuenta todos los signos.
8. **Ctrl+/ donde no aplica** (JSON y texto plano): no cambia nada y avisa en la barra de estado,
   con un texto nuevo. En el menú, «Comentar / descomentar» sigue activo.
9. **Menú Edición → Código**: «Etiqueta padre» e «hija» se activan solo cuando la pestaña activa
   tiene etiquetas: el documento, una pestaña `.html` (como hoy), XML y SVG. Hoy se desactivan solo
   con un `.css`.
10. **Solo en HTML, como hoy** (el documento y las pestañas `.html`): cierre automático de
    etiquetas, Emmet con Tab y sugerencias de HTML. No en XML ni SVG. Las pestañas `.html` no
    cambian en nada.
11. **Crear**: el campo «nuevo» de Archivos acepta las extensiones de la tabla. Un archivo de un
    tipo nuevo nace vacío, salvo un `.svg`, que nace con su elemento raíz
    (`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">` y su cierre) para que sea una
    imagen válida. Recién creado se abre en su pestaña, también el `.svg`. Las hojas y las páginas
    nuevas siguen naciendo como hoy. Los textos de ayuda y de error del campo, que hoy nombran
    «.css, .html o .htm», se reescriben.
12. **Guardar y cerrar**: como hoy las hojas. Ctrl+S guarda el documento y todas las pestañas con
    cambios, con `.bak` antes de la primera sobrescritura; una pestaña con cambios no se cierra.
    Los fines de línea se conservan. La marca de orden de bytes se quita al abrir y no se repone
    (igual que hoy en `.css`).
13. **Tamaño**: un archivo de un tipo nuevo de más de 1 MB no se abre en pestaña; se avisa. Las
    hojas `.css` siguen sin límite, para no cambiar el panel Estilos.
14. **Buscar en el sitio**: incluye los tipos nuevos con los límites de hoy. Las páginas y las
    hojas se leen primero y los tipos nuevos después, de modo que si se agota el total lo que se
    omite son estos. Ese orden es nuevo: hoy se lee en el orden del árbol. Ir a un resultado abre
    su pestaña en la línea.
15. **Reemplazar en el sitio**: los archivos de tipos nuevos quedan como pestañas sin guardar y
    deshacibles, igual que hoy las hojas y los `.html` no abiertos.
16. **Lienzo**: una pestaña que no es hoja de estilo nunca se sirve al lienzo (ve el archivo del
    disco), y un cambio en ella (escribir, reemplazar, deshacer o rehacer) no le pide recargar
    estilos.
17. **Renombrar y borrar**: las pestañas siguen al archivo como hoy. El tipo de una pestaña sale
    siempre de su nombre actual: tras renombrar `datos.txt` a `datos.json` cambia de color. Si el
    nombre nuevo no está en la tabla, la pestaña sigue abierta como texto plano.
18. **Renombrar con «actualizar enlaces»**: el texto de una pestaña de un tipo nuevo no se
    reescribe, abierta o cerrada (es el no objetivo de arriba, y así coincide con lo que se hace
    en disco). Cada pestaña se reajusta según lo que es: una hoja como CSS y una pestaña `.html`
    como HTML. Esto último corrige de paso un fallo anterior a la fase: hoy una pestaña `.html`
    abierta se reajusta como CSS, así que sus `href` y `src` no siguen al renombrado.
19. **Plantillas**: el bloqueo de la Fase 5 afecta solo al documento; las pestañas no cambian.
20. **Mensajes que hoy dicen «.css y .html»** (`status.css_only`, `site.only_css_html`,
    `panel.files.new_title` y el ejemplo del campo): se reescriben para los tipos nuevos, en los
    siete idiomas.

## Para quien lo construya

- **Primer commit, mecánico y sin cambio de comportamiento**: renombrar en `main.rs` lo que hoy se
  llama «css» pero ya es «archivo de texto» (`CssBuf`, `css_files`, `css_index`, `open_css`,
  `close_css`, `save_css_files`…). Lo que es de verdad de hojas de estilo conserva su nombre.
  Renombrar o no los mensajes del protocolo (`OpenCss`, `css_open`) queda a tu criterio; si se
  renombran, también en `panel.html`, `popup.html`, `code.html` y la e2e.
- **La tabla**: un único sitio en Rust que da, para una ruta, su tipo, y para cada tipo: el
  lenguaje de la vista de código, si se crea desde Archivos y si entra en Buscar. Dónde vive (un
  módulo nuevo del shell, `site.rs` o el core) queda a tu criterio; no la mezcles con
  `assets::kind_of`, que clasifica para Recursos. Las vistas no repiten la lista: Rust les dice
  qué filas se abren en pestaña (por ejemplo, un campo en `FileEntry`) y el lenguaje de la pestaña
  activa (para `code.html` ya viaja en `push_code`; `popup.html` lo necesita para el menú).
- **Sitios de `main.rs` que hoy miran la extensión**: `load_buffer`, `go_to`, `push_code`,
  `replace_in_site`, `search_site` y `new_file`.
- **Sitios que hoy tratan toda pestaña como hoja y deben distinguir**: `serve` /
  `sync_overrides` (al lienzo solo hojas); las llamadas a `refresh_canvas_css` de
  `set_file_text`, `commit_css` y `restore_css` (solo si la pestaña es una hoja); y el bucle de
  renombrar que reajusta enlaces (por `relink::kind_of` de cada pestaña; lo que no reconoce no se
  toca). Comprueba que `check_links`, `list_assets` y `update_template_pages` siguen filtrando
  bien con los tipos nuevos en la lista.
- **Lenguajes de la vista**: hoy son `'html'` y `'css'`. Enumera los nuevos de forma explícita
  (JavaScript, JSON, XML, texto plano) en `paint`, `complOpts`, `toggleComment`, `balance` y el
  menú. Cuidado: `codeops.js` trata como HTML todo `base` que no sea `'css'`, así que un texto
  plano sin caso propio recibiría comentarios de HTML en silencio. Una pestaña `.html` sigue
  siendo `'html'`.
- **Vista de código**: `highlight.js` exporta el lector de JavaScript suelto y hace falta una
  salida sin color (escapando el texto); en `code.html`, revisar una por una las condiciones
  `mode === 'html'` y `mode === 'css'` (color, sugerencias, cierre de etiquetas, Emmet, comandos,
  etiqueta pareja).
- **Aviso nuevo de Ctrl+/**: por la misma vía que los avisos de comentar de la Fase 7
  (`CodeNotice`).
- **Pruebas**:
  - Rust: la tabla (cada extensión, mayúsculas, y que abrir, crear y buscar no se desajusten);
    `load_buffer` con un tipo nuevo, con uno fuera de la tabla y con uno de más de 1 MB; que
    `serve` no devuelva una pestaña `.svg` como hoja; el orden de lectura de la búsqueda;
    `new_file_target` y `new_file_template` con los tipos nuevos; y renombrar con «actualizar
    enlaces» con una pestaña `.js` abierta (no cambia) y una `.html` abierta (sus `href` siguen).
  - node: `highlight.test.js` (JS suelto, JSON, sin color) y `codeops.test.js` (comentar,
    equilibrar y etiquetas en cada lenguaje nuevo, y el aviso donde no aplica).
  - e2e: un escenario nuevo que abra un `.js` desde Archivos, compruebe su color, comente con
    Ctrl+/, guarde y vea el `.bak`; cree un `.json`; busque en el sitio y salte a un resultado
    dentro del `.js`; abra un `.svg` desde el menú contextual y compruebe que el lienzo sigue
    mostrándolo como imagen; y compruebe que al editar una hoja `.css` el lienzo sigue viéndola
    sin guardar.
  - Las pruebas de claves de `i18n.rs`.
- **Al cerrar la fase**: `docs/fusion-paridad.md` (§1.1 «Editar otros tipos», §1.2 «Nuevo archivo»,
  §1.5 «Resaltado de sintaxis», §1.6 «Buscar en los archivos del sitio» y §3.4), `README.md` y
  `scripts/e2e/README.md`.
- **A tu criterio**: nombres de tipos, funciones y claves; la forma de los mensajes; el texto
  exacto de los avisos; y cómo se reparte el trabajo en tareas.
