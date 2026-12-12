# Fase 15 — Páginas de servidor (ASP.NET) y código C# / VB — diseño

Fecha: 2026-12-12. Rama: `main`. Estado: aprobado por el usuario el 2026-12-12.

Origen: la incidencia n.º 1 del repositorio, de un usuario externo. No es paridad con Zahualli:
se adelanta a la fase Preferencias por decisión del usuario (2026-12-12).

## Intención y porqué

Quien pide la función mantiene el contenido (noticias, titulares, descripciones, imágenes y
enlaces) de sitios ASP.NET cuyo código llevan otros. Necesita abrir una página `.aspx`, cambiar su
HTML en la vista de diseño o en la de código y guardarla **sin ejecutar la aplicación y sin tocar
nada del código de servidor**. Hoy Temiktli no abre esos archivos.

El objetivo de fondo del proyecto es cubrir lo que hace un editor visual clásico de páginas, y este
es el primer caso pedido por alguien de fuera.

## Objetivos

1. `.aspx`, `.ascx` y `.master` se abren como **páginas**: lienzo y vista de código, desde el panel
   Archivos, Archivo → Abrir, Recientes y los resultados de «Buscar en el sitio».
2. Su HTML normal se edita en el lienzo, en Propiedades y en el árbol DOM como el de una página
   `.html`.
3. El código de servidor **se conserva letra por letra** al guardar, y desde el diseño no se puede
   cambiar: solo desde la vista de código.
4. En el diseño, el código de servidor **no se ve** (decisión del usuario).
5. `.cs` y `.vb` se abren como pestañas de la vista de código, con color de sintaxis propio.
6. Los cinco tipos entran en «Buscar en el sitio» y «Reemplazar en el sitio».
7. `docs/fusion-paridad.md`, `README.md`, `README.es.md` y `scripts/e2e/README.md` quedan al día.

## No objetivos

- Dibujar los controles de servidor como se verían en el navegador: un `<asp:Image>` no enseña su
  imagen ni un `<asp:Label Text="…">` su texto.
- Componer una página de contenido con su página maestra. La página de contenido se ve sola, sin
  el diseño ni las hojas de estilo de su `.master`.
- Mostrar, seleccionar o mover el código de servidor en el lienzo o en el árbol DOM.
- Editar desde el diseño los atributos de un control de servidor, o el texto suelto que va
  directamente dentro de uno (`<asp:HyperLink …>Leer más</asp:HyperLink>`): se hace en el código.
- Color de sintaxis del C# o el VB que hay **dentro** de un bloque `<% … %>`, y sugerencias
  (autocompletado) para controles de servidor, C# o VB.
- Crear archivos de los cinco tipos desde el panel Archivos.
- `.php` y otros lenguajes de servidor en la vista de diseño. El mecanismo no debe impedirlo
  después, pero esta fase no lo hace ni lo prueba.
- Enlaces escritos en atributos propios de los controles (`ImageUrl`, `NavigateUrl`,
  `MasterPageFile`, `CodeFile`, `Src` de una directiva…): ni se comprueban ni se reescriben al
  renombrar. Renombrar un `.aspx` tampoco renombra su `.aspx.cs` ni corrige su directiva.
- Adivinar la raíz de la aplicación (por ejemplo buscando `web.config`): la raíz del sitio se
  decide como hoy.
- Otras codificaciones que UTF-8: un archivo que no lo sea se rechaza con el aviso que ya existe.
- Plantillas `.dwt` hechas con páginas de servidor, y piezas del panel Insertar para ASP.NET.

## Antiobjetivos (sería un fallo aunque «funcione»)

- **Reescribir entera una página de servidor.** Hoy, cuando el guardado que conserva el texto no
  se puede verificar, Temiktli escribe el árbol normalizado. En una página de servidor eso la
  destruye: pasa las etiquetas a minúsculas, mueve los controles y convierte `<%# … %>` en
  `&lt;%# … %&gt;`. Comprobado: una tabla con un `<asp:Repeater>` dentro cae hoy en ese caso aun
  sin editarla.
- Que un bloque o una etiqueta de servidor cambie, se duplique o desaparezca sin que el usuario lo
  haya pedido con una orden que lo implica (borrar o duplicar el elemento que lo contiene).
- Que una edición del diseño deje la página sin poder compilarse en el servidor por algo que el
  usuario no puede ver (contenido fuera de las regiones de una página de contenido).
- Que el relleno interno con el que se tapa el código aparezca en cualquier parte de la interfaz o
  en un archivo.
- Quitar la marca de orden de bytes (BOM) de un archivo que la tenía: sin ella el servidor puede
  leer mal las tildes.
- Cualquier cambio en cómo se abren, se editan o se guardan las páginas `.html`, `.htm` y `.dwt`.
- Un texto de la interfaz que nombre un producto de terceros: se dice «página de servidor» y
  «código de servidor».

## Decisiones del usuario (2026-12-12)

- **Cuándo**: ahora, como Fase 15, antes de Preferencias.
- **El código de servidor en el diseño**: oculto. Se descartaron las marcas pequeñas y las marcas
  con interruptor en el menú Ver.
- **Enfoque**: el A (abajo).

## Enfoques

- **A. Tapar el código de servidor con marcas del mismo largo (elegido).** Antes de analizar la
  página, cada bloque `<% … %>` y cada etiqueta de servidor se tapa con una marca inerte que ocupa
  exactamente los mismos bytes. Fuera de una etiqueta la marca es un comentario, que el analizador
  de HTML acepta en cualquier sitio: antes del doctype, dentro de una tabla, en el `<head>`. El
  texto original se guarda aparte y es el que se escribe al guardar. Como nada cambia de posición,
  el cursor del código y la selección del lienzo siguen cuadrando sin traducir posiciones. Un
  comentario no se dibuja, así que «oculto» sale del propio mecanismo. Probado con el núcleo
  actual tapando a mano: página completa con directiva, bucle dentro de una tabla, bloque dentro
  de un párrafo y bloque dentro de un atributo se conservan también después de editar.
  Coste: los controles no existen en el árbol, con los límites de «No objetivos».
- **B. Convertir el código en elementos marcador.** Cada bloque y cada control sería un elemento
  del árbol. Los largos cambian y habría que traducir cada posición entre el código y el núcleo;
  además el analizador expulsa de las tablas los elementos que no conoce, justo el caso del
  repetidor. Su ventaja, ver y mover las marcas, no se usa con «oculto».
- **C. No tocar el análisis, solo proteger.** Bloquear los textos con `<%` y rechazar el guardado
  normalizado. Lo más barato, pero el diseño queda mal: con la directiva delante, el contenido del
  `<head>` cae en el `<body>` y la página pasa a modo de compatibilidad; un `<asp:Label … />` se
  traga lo que le sigue; y las páginas con un repetidor en una tabla no se podrían editar.

## Comportamiento

### 1. Tipos de archivo

| Extensiones | Se trata como | Vista de código | Ctrl+/ | Crear en Archivos | Buscar en el sitio |
|---|---|---|---|---|---|
| `.aspx` `.ascx` `.master` | página de servidor (documento con lienzo) | HTML, con los bloques `<% … %>` en un color propio | `<!-- … -->`, como en HTML | no | sí |
| `.cs` | texto (pestaña) | C# | `//` en cada línea | no | sí |
| `.vb` | texto (pestaña) | VB | `'` en cada línea | no | sí |

- En una página de servidor, el cierre automático de etiquetas, Emmet con Tab, las sugerencias de
  HTML y los comandos de etiquetas funcionan como en `.html`.
- En `.cs` y `.vb`: Ctrl+M, duplicar línea, mayúsculas y minúsculas, ir a línea, buscar y el
  cierre de comillas y llaves, como en las demás pestañas; sin sugerencias, sin cierre de etiquetas
  y sin Emmet. Tienen el límite de 1 MB de las pestañas de texto.
- El tratamiento de servidor depende **solo de la extensión** del documento. Una página `.html`
  que contenga `<%` sigue exactamente como hoy. Al «Guardar como» con otra extensión, el documento
  pasa a tratarse según la nueva.
- Una página de servidor que no es el documento puede quedar como pestaña de texto (tras
  «Reemplazar en el sitio»), igual que hoy un `.html`.

### 2. Qué es código de servidor

- **Bloques**: todo lo que va de `<%` a su `%>`, en cualquier variante (`<%@ … %>`, `<%= … %>`,
  `<%: … %>`, `<%# … %>`, `<%$ … %>`, `<% … %>` y el comentario `<%-- … --%>`), esté donde esté:
  entre elementos, dentro del valor de un atributo, entre los atributos de una etiqueta o dentro
  de `<script>`, `<style>`, `<title>` o `<textarea>`. Un bloque es indivisible: lo que tenga
  dentro (comillas, `>`, etiquetas HTML) no cuenta.
- **Etiquetas de servidor**: cada etiqueta de apertura, de cierre o cerrada en sí misma cuyo
  nombre lleva prefijo (`asp:`, `uc1:`, `cc1:`…), y las etiquetas sin prefijo que no son HTML y van
  dentro de un control (`ItemTemplate`, `HeaderTemplate`, `ContentTemplate`, `Columns`…). Cada
  etiqueta se tapa por separado: **el HTML que hay entre la apertura y el cierre de un control es
  HTML normal** y se edita.
- **No lo son**: los elementos HTML, también los obsoletos y los que llevan `runat="server"`
  (`<form runat="server">`, `<img runat="server" …>`: son elementos normales); los elementos
  personalizados con guion; y lo que hay dentro de `<svg>` y `<math>`.

### 3. Vista de diseño

- El código de servidor no se dibuja ni deja texto suelto: una directiva ya no aparece arriba de
  la página.
- Con el código tapado, una página completa conserva su doctype y su `<head>`, y una tabla con un
  bucle o un repetidor conserva sus filas donde están.
- Un atributo cuyo valor lleva código de servidor no hace que el lienzo pida una dirección sin
  sentido ni muestre el relleno.
- Las direcciones que empiezan por `~/` (`src`, `href` y las de las hojas de estilo) se resuelven
  en el lienzo desde la raíz del sitio. El archivo no se toca.
- El árbol DOM, las migas, Propiedades y Estilos nunca muestran el relleno: donde un valor lleva
  código, se ve el código original.

### 4. Guardar

- Abrir y guardar sin editar deja el archivo **idéntico byte a byte**, con su BOM y sus fines de
  línea.
- Tras una edición, solo cambia lo editado. Cada bloque y cada etiqueta de servidor que había
  sigue en el archivo, una vez, letra por letra y en el mismo orden relativo; salvo lo que la
  propia orden implica: borrar un elemento se lleva el código que contiene, duplicarlo o pegarlo
  lo repite, y moverlo lo lleva consigo.
- Una página de servidor **nunca** se guarda normalizada:
  - Una edición del diseño cuyo resultado no se pueda guardar conservando el texto se deshace en
    el acto, con un aviso que manda a la vista de código.
  - Si al abrir (o tras escribir en el código) el análisis no cuadra con el texto, el diseño queda
    bloqueado (se ve, no se edita) con un aviso, y la página se sigue editando en el código.
    Guardar escribe el texto del código tal cual.
- La copia del original antes de la primera sobrescritura funciona como hoy.

### 5. Ediciones desde el diseño

- **Texto con código.** Un elemento cuyo texto propio lleva un bloque («Hoy es `<%= … %>`.») no se
  edita en línea en el lienzo. Vale para cualquier elemento y cualquier panel: el `<title>` desde
  Propiedades de página, un `<style>` desde Estilos, un `<script>` con «Externalizar JavaScript».
  Se avisa y no cambia nada.
- **Atributos con código.** Propiedades enseña el valor original y no deja cambiarlo; tampoco deja
  escribir `<%` en un valor. En los dos casos, un aviso manda al código. Los demás atributos del
  mismo elemento se editan con normalidad.
- **Interior en HTML** (Propiedades): enseña y acepta el código de servidor tal cual, porque es
  texto fuente.
- **Borrar, cortar, duplicar o pegar un elemento que contiene código de servidor** se permite, con
  un aviso en la barra de estado que lo dice (no se ve en el diseño, y una copia puede repetir
  identificadores). Mover no avisa.
- **Órdenes que no se ofrecen en una página de servidor** (avisan y no hacen nada): Limpiar HTML,
  Indentar HTML, Reducir HTML, Guardar como plantilla, Marcar región editable y Vista previa en el
  navegador (necesita un servidor).
- **Sin `<head>` o `<body>` escritos en el archivo** (página de contenido, control): las órdenes
  que escriben en el `<head>` (Propiedades de página, vincular una hoja, añadir un `<style>`) y
  «Añadir script» avisan y no hacen nada.

### 6. Páginas de contenido

Una página de contenido es una página de servidor que no tiene `<html>` escrito y tiene al menos
una etiqueta `<asp:Content>` de apertura que no está dentro de otro control. El servidor no admite
nada fuera de esas regiones, y en el diseño no se ven.

- **Desde el diseño no cambia nada de lo que queda fuera de las regiones.** Se comprueba sobre el
  texto: el texto de fuera de las regiones, sin contar el espacio en blanco, debe ser el mismo
  antes y después de la orden. Si no, la orden se deshace con un aviso que lo explica. Así una
  página que ya tenía algo fuera (ya inválida) se puede seguir editando por dentro.
- No se añade lógica de posiciones: insertar, pegar y soltar caen donde caerían hoy, y si ese
  sitio queda fuera de una región, se rechaza. Con nada seleccionado suele pasar: el aviso dice
  que hay que seleccionar antes un elemento del contenido. Límite aceptado: una región vacía solo
  se rellena desde el código.

### 7. Sitio

- **`~/`** se entiende como la raíz del sitio también al comprobar enlaces, en Recursos, al
  calcular a quién afecta borrar o renombrar, y al «actualizar enlaces» tras renombrar. Un enlace
  reescrito conserva su forma `~/`. Sin raíz (documento nunca guardado) no se resuelve, como hoy
  cualquier otro recurso.
- Las marcas de plantilla (`InstanceBegin`…) que hubiera dentro de una página de servidor son
  comentarios corrientes: no bloquean nada, y guardar una plantilla `.dwt` no actualiza páginas
  de servidor.
- Un `href` o `src` cuyo valor lleva código de servidor se ignora: ni roto ni reescrito.
- Las páginas de servidor cuentan como páginas al leer enlaces (se revisan sus `href` y `src`, y se
  actualizan al renombrar), pero **nunca se listan como huérfanas**: se llega a ellas desde código.
- Reemplazar en el sitio: una página de servidor no abierta queda como pestaña sin guardar y
  deshacible, como hoy un `.html`. Es texto: no pasa por el análisis.

### 8. Revisión

- En una página de servidor sin `<html>` propio no se dan los avisos de documento: doctype,
  idioma, título, codificación, viewport, falta de `<h1>` y falta de `<main>`.
- Un elemento que contiene código de servidor nunca se da por vacío ni por «sin nombre» (un
  `<h1><%: Title %></h1>`, un enlace cuyo texto es un bloque).
- Los arreglos de un clic pasan por las reglas de los apartados 4 a 6.

### 9. Marca de orden de bytes

En los cinco tipos, si el archivo tenía BOM se vuelve a escribir al guardar, y si no la tenía no se
añade. Los demás tipos siguen como hoy.

## Cómo funciona hoy lo que se toca

- `crates/temiktli-core`:
  - `dom.rs`: `Document::parse` analiza con html5ever (`parse_plain`) y construye el mapa de la
    fuente (`SourceMap::build`). `to_canvas_html` serializa el árbol para el lienzo.
  - `spanparse.rs`: vuelve a pasar el texto por el tokenizador para saber dónde está cada etiqueta.
  - `source.rs`: `to_saved_html` parchea el texto original donde cambió el árbol, reanaliza el
    resultado y, si no equivale, devuelve `SaveMode::Normalized`. `reparses_unchanged`,
    `with_pasted`, `with_wrapped_in_div`, `with_unwrapped`, `source_index` y `template_locked`
    trabajan sobre el texto.
  - `command.rs`: `ReplaceDocument` crea un documento a partir de texto (vista de código,
    Historial, órdenes de texto).
  - `lint.rs` (avisos y arreglos), `reformat.rs` (`indent_html`, `minify_html`), `clean.rs`.
- `crates/temiktli-shell/src`:
  - `filekind.rs`: la tabla de tipos (`TABLE`, `Lang`, `Class`) y sus listas derivadas. Sus
    pruebas dan por hecho que todo lo de la tabla menos `.dwt` se puede crear.
  - `site.rs`: `is_page` (`html`, `htm`, `dwt`). `relink.rs`: `kind_of`, `scan_html`, `resolve`,
    `retarget`. `fileops.rs`: `check_links` (rotos y huérfanas), `site_assets`, `impact`,
    `relink_site`.
  - `main.rs`: `read_page` quita el BOM y `save_to` escribe `to_saved_html().html` sin reponerlo;
    `save_status` dice si el guardado fue normalizado; `open_path` rechaza lo que no es página
    (`status.html_only`); `serve` da al lienzo `canvas_html` y los archivos del sitio; `mime_for`;
    los filtros de los diálogos Abrir y Guardar (`"HTML", &["html", "htm", …]`); `push_locks` /
    `is_locked` / `drop_check` (bloqueo de plantilla, que el lienzo pinta con `data-tk-locked`);
    `reformat_html`, `clean_html`, `fix_issue`; `eol.rs` (`from_disk` quita el BOM de las
    pestañas).
- `crates/temiktli-shell/assets`:
  - `editor-inject.js`: la edición en línea solo empieza si todos los hijos del elemento son nodos
    de texto (`isTextOnly`) y no está bloqueado. Un comentario entre el texto ya la impide.
  - `highlight.js`: lectores propios de HTML, CSS y JS; `<%` cae hoy como texto y, dentro de un
    valor entre comillas, una comilla interior descoloca el color.
  - `code.html`, `codeops.js`, `popup.html`: reciben el lenguaje de la pestaña activa desde Rust
    (`active_lang`); el documento es siempre `html`.

## Restricciones

- Rama `main`; commits pequeños en español (`core: …`, `shell: …`, `docs: …`, `e2e: …`); sin subir
  ni publicar sin que el usuario lo pida.
- Todo texto nuevo de la interfaz en los 7 idiomas (`crates/temiktli-shell/locales/`), con claves
  enteras y sin nombres de productos de terceros.
- Punto de partida (`2c793b4`): `cargo test --workspace` con 231 pruebas en el core y 242 en el
  shell; compilación limpia con `-D warnings`; clippy sin pasar de core 14, shell 7 y 8 en pruebas;
  6 pruebas JS; e2e en verde sin el escenario «diálogos».
- Los `.js` de `assets/` se incrustan en un `<script>` de la página: no pueden contener el literal
  de apertura de comentario HTML ni una etiqueta de cierre de script.
- El texto tapado no sale del núcleo: todo lo que el núcleo entrega como texto del documento
  (guardar, vista de código, búsquedas, enlaces) es el texto con su código original.

## Suposiciones del autor (a revisar)

No las decidió el usuario; son el criterio del autor para lo que sus tres decisiones no detallan.

1. Los tres tipos de página se tratan igual; no se distingue `.master` de `.aspx`.
2. Todas las etiquetas de servidor se tapan, también las de los controles con contenido
   (`<asp:Content>`, `<asp:Panel>`): así nada cambia de sitio dentro de tablas y listas. Por eso
   los controles no salen en el árbol DOM.
3. Ninguno de los cinco tipos se crea desde Archivos: los crea quien programa el sitio, con su
   código asociado.
4. Los avisos al borrar, duplicar o pegar un elemento con código dentro (apartado 5) compensan que
   no se vea.
5. La regla de las páginas de contenido (apartado 6), incluido que insertar sin nada seleccionado
   se rechace en vez de buscar una región.
6. Las órdenes que no se ofrecen en páginas de servidor (apartado 5). Limpiar, Indentar y Reducir
   podrían admitirse más adelante si se demuestra que conservan el código.
7. `~/` como raíz del sitio, y que las páginas de servidor no se listen como huérfanas.
8. Los ajustes de la Revisión (apartado 8).
9. Conservar el BOM en los cinco tipos. Motivo: en ASP.NET clásico, un `.aspx` en UTF-8 sin BOM se
   lee con la codificación del sistema salvo que `web.config` diga otra cosa.
10. Ctrl+/ en una página de servidor comenta con `<!-- … -->`, como en HTML, aunque el servidor
    sigue ejecutando el código que quede dentro.
11. Nombres: «página de servidor» y «código de servidor» en la interfaz.
12. Un archivo que ya contiene el carácter de control usado como relleno se edita solo en el
    código (diseño bloqueado).
13. Las marcas de plantilla dentro de una página de servidor no tienen efecto.

## Para quien lo construya

- **Núcleo.** Un módulo nuevo que, dado el texto de una página de servidor, devuelve el texto
  tapado (mismo largo en bytes, mismos saltos de línea) y dónde está cada trozo tapado. El
  documento sabe si es de servidor y todo reanálisis interno (verificación del guardado,
  `ReplaceDocument`, órdenes de texto) usa el mismo tratamiento. Cómo vuelve el original al
  guardar queda a tu criterio; la prueba hecha copiaba del texto original los tramos conservados
  (mismas posiciones) y solo necesita el original de cada marca donde el árbol se reserializa.
  El relleno probado fue el carácter de control U+001A dentro de `<!…>` (comentario «falso», válido
  desde 3 bytes); html5ever lo conserva en comentarios y en valores de atributo.
- **Reglas del tapado** (criterio del autor):
  - Toda función del núcleo recibe y devuelve texto **original**. El tapado se hace solo justo
    antes de dar el texto al analizador; como los largos coinciden, un rango calculado sobre el
    texto tapado vale tal cual sobre el original. Vale también para `with_pasted`,
    `with_wrapped_in_div`, `with_unwrapped`, `source_index` y `reparses_unchanged`.
  - Una marca se reconoce por su posición (la lista que da el módulo), no por su contenido.
  - Si el archivo ya contiene el carácter de relleno, no se tapa nada: el diseño queda bloqueado
    y la página se edita en el código.
- **Nunca normalizado** (criterio del autor):
  - El documento de servidor conserva siempre su texto, aunque el mapa de la fuente no se pueda
    construir (hoy, sin mapa, `to_saved_html` solo sabe normalizar).
  - Lo escrito en la vista de código nunca se rechaza. Si con ese texto el mapa no se construye,
    o el documento sin editar no devuelve el mismo texto, el diseño queda bloqueado y Guardar
    escribe el texto tal cual. Reutiliza el bloqueo de plantilla para pintarlo.
  - Tras cada orden del diseño sobre un documento de servidor, el shell comprueba que
    `to_saved_html` sigue siendo `Preserved` (ya lo calcula una vez por versión en `push_locks`)
    y que se cumple la regla de las páginas de contenido; si no, deshace la orden y avisa. Es un
    único punto en el shell, no un resultado nuevo en cada orden del núcleo.
- **Páginas de contenido.** El módulo de tapado debe decir, de cada trozo, si es un bloque o una
  etiqueta de servidor y, en ese caso, su nombre y si abre, cierra o se cierra sola: con eso se
  emparejan las regiones sobre el texto.
- **Plantillas.** `template_locked` no devuelve nada en un documento de servidor, y lo que busca
  las páginas hechas con una plantilla (`fileops.rs`, hoy con `site::is_page`) no debe incluir
  páginas de servidor.
- **Avisos nuevos previstos** (lista orientativa, unas diez claves en los 7 idiomas): diseño
  bloqueado porque el análisis no cuadra; orden deshecha porque no se podía guardar conservando
  el texto; texto con código de servidor; atributo con código de servidor y `<%` en un valor;
  elemento borrado, duplicado o pegado que contenía código de servidor; orden no disponible en
  una página de servidor; página sin `<head>` o `<body>` propios; contenido fuera de una región;
  y los textos que hoy nombran «.html» (`status.html_only`, filtros de diálogo). Sin revisión
  nativa, como el resto de las traducciones.
- **Sitios que miran la extensión**: `filekind::TABLE` y sus pruebas, `site::is_page`,
  `relink::kind_of`, `open_path`, los filtros de los diálogos, `go_to`, `search_site`.
  `scan_html` debe saltarse los bloques, también dentro de una etiqueta.
- **Vista de código.** Cómo sabe que el documento es de servidor (un lenguaje nuevo o una marca
  junto a `html`) queda a tu criterio; revisa una por una las condiciones `mode === 'html'`. Dos
  lectores nuevos en `highlight.js`: C# (comentarios `//` y `/* */`, cadenas normales, `@"…"` y
  `$"…"`, caracteres, números, palabras clave, líneas `#…`) y VB (comentarios `'` y `REM`, cadenas
  con `""`, palabras clave sin distinguir mayúsculas, números, líneas `#…`). En HTML de servidor,
  un bloque se pinta entero con su color, también dentro de un valor entre comillas, y
  `<%-- … --%>` como comentario.
- **Pruebas mínimas.**
  - Core, tapar: cada variante de bloque; bloque dentro de un valor con comillas interiores, entre
    atributos, y en `script`, `style`, `title`; `<%-- … --%>` con etiquetas dentro; bloque sin
    cerrar; etiquetas con prefijo (apertura, cierre, cerrada en sí misma, con `>` dentro de un
    valor y con un bloque dentro de un valor entre comillas simples); etiquetas de plantilla
    dentro de un control; lo que no se tapa (HTML obsoleto, con guion, dentro de `<svg>`);
    siempre mismo largo y mismos saltos de línea.
  - Core, ida y vuelta, con un conjunto de páginas de ejemplo (página completa, página de
    contenido, maestra, control `.ascx` en VB, repetidor dentro de una tabla, bucle dentro de una
    tabla, rejilla con columnas, bloques en atributos): sin editar, idéntico; tras editar un
    texto, un atributo, insertar, mover, borrar y duplicar, lo dicho en el apartado 4.
  - Core: con entradas hostiles tratadas como página de servidor, nunca sale un guardado
    normalizado; una `.html` con `<%` da el mismo resultado que antes de la fase.
  - Shell: la tabla y sus listas; abrir y guardar con y sin BOM; `~/` en `serve`, en enlaces rotos
    y al renombrar; páginas de servidor fuera de las huérfanas; la regla de las páginas de
    contenido; cada aviso y cada orden que no se ofrece; la Revisión del apartado 8.
  - node: `highlight.test.js` (C#, VB y bloques en HTML) y `codeops.test.js` (Ctrl+/ en C# y VB).
  - e2e, un escenario nuevo: abrir un `.aspx` desde Archivos y ver que el lienzo no enseña código;
    editar un titular en el lienzo, guardar y comprobar que el archivo solo cambia ahí; abrir una
    página de contenido e intentar insertar fuera de una región; abrir un `.cs`, ver su color y
    comentar con Ctrl+/; encontrar un texto de un `.aspx` con «Buscar en el sitio». Nunca
    «diálogos».
  - Las pruebas de claves de `i18n.rs`.
- **Al cerrar la fase**: `docs/fusion-paridad.md` (filas de tipos de archivo, de resaltado y una
  nota de que la fase nace de una petición externa), `README.md`, `README.es.md` y
  `scripts/e2e/README.md`. Proponer al usuario una respuesta para la incidencia n.º 1 con lo que
  hace y sus límites; no publicarla sin su permiso.
- **A tu criterio**: nombres de tipos, funciones y claves; el texto exacto de los avisos; la regla
  precisa para reconocer una etiqueta de servidor sin prefijo, siempre que cumpla los casos de
  prueba; y el reparto en tareas.
