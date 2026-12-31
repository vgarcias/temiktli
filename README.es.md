[English](README.md) · **Español**

# Temiktli

Editor visual de HTML y CSS para escritorio (Windows, macOS y Linux). Código abierto bajo licencia MIT.

<img src="logo.jpg" width="260">


## Descargar

Los instaladores están en [Releases](https://github.com/vgarcias/temiktli/releases). Elige el de tu sistema; las instrucciones de cada uno están justo debajo.

> Los instaladores **no están firmados**. Tu sistema mostrará un aviso la primera vez; es normal en proyectos de código abierto sin certificado de pago.

### Windows
1. Descarga [`Temiktli-<versión>-windows-x64-setup.exe`](https://github.com/vgarcias/temiktli/releases/download/v0.8.3/Temiktli-0.8.3-windows-x64-setup.exe) y ábrelo. 
2. SmartScreen dirá «Windows protegió su PC»: pulsa **Más información** → **Ejecutar de todas formas**.
3. Windows 11 ya incluye WebView2. En Windows 10 sin él, instala el [runtime de WebView2](https://developer.microsoft.com/microsoft-edge/webview2/).

### macOS
1. Descarga el `.dmg` de tu Mac (`arm64` para Apple Silicon, `x64` para Intel) y arrastra Temiktli a **Aplicaciones**.
2. La primera vez, **clic derecho → Abrir**.
3. Si macOS dice que la aplicación está «dañada» o no se puede verificar:

   ```
   xattr -cr /Applications/Temiktli.app
   ```

### Linux
- Debian, Ubuntu y derivadas: `sudo apt install ./Temiktli-<versión>-linux-x64.deb`.
- Otras distribuciones (si el AppImage está en la release): `chmod +x Temiktli-<versión>-linux-x64.AppImage && ./Temiktli-<versión>-linux-x64.AppImage`. Necesita WebKitGTK 4.1 instalado.

### Verificar la descarga
Descarga también `SHA256SUMS.txt` y ejecuta `sha256sum -c SHA256SUMS.txt --ignore-missing` (en macOS, `shasum -a 256 -c SHA256SUMS.txt`).

## Captura de pantalla

<img src="temiktli-01.png" width="400">

## Qué puedes hacer

- **Editar sobre la página**: seleccionar, escribir, arrastrar y anidar elementos con la vista de la página real, y el código a la vista. Al guardar se conserva tu formato: solo cambia lo que editaste, y una página con fines de línea de Windows los mantiene, también si la editas en la vista de código. Una página que los tiene mezclados queda con el de la mayoría si la editas en el código o reemplazas en ella. **Vista → Ancho de prueba** muestra la página a 375, 414, 768, 1024 o 1280 px; la barra tiene un botón para móvil, tableta y escritorio.
- **Vista de código** con colores, sugerencias, cierre de etiquetas y **abreviaturas con Tab** (`ul>li.item*3`, `nav>a{Inicio}*2`, `.tarjeta`). En **Edición → Código** y con atajos: comentar y descomentar (Ctrl+/), duplicar línea (Ctrl+D), pasar a mayúsculas o minúsculas (Ctrl+Mayús+U, Ctrl+U), ir a una línea (Ctrl+G), seleccionar la etiqueta padre o hija (Alt+↑, Alt+↓) y equilibrar llaves (Ctrl+M). Los bloques de HTML, CSS, JavaScript y JSON se **pliegan** con la flecha junto al número de línea, o con Alt+← y Alt+→ (en un Mac, desde el menú); lo oculto siempre se conserva y se guarda. Con el cursor en el nombre de una etiqueta se resalta su pareja.
- **Varias páginas a la vez**: una sola fila de pestañas reúne tus páginas y los demás archivos que abres (hojas, scripts…), en el orden en que los abriste. Cada página conserva su selección, su desplazamiento, su historial de deshacer, el bloqueo de su plantilla y su revisión; el lienzo muestra la página activa y, mientras la pestaña de una hoja está activa, sigue mostrando la última página. Un punto marca la pestaña con cambios sin guardar; cada pestaña tiene su botón de cerrar, y el clic central también la cierra. El botón **+** abre el diálogo Nuevo, Ctrl+Tab y Ctrl+Mayús+Tab recorren las pestañas y Ctrl+W cierra la activa. Bajo las pestañas, una fila de **archivos enlazados** lista las hojas y los scripts que enlaza la página activa, y un clic los abre (los que no existen salen en rojo). Ctrl+S guarda la pestaña activa; **Archivo → Guardar todo** (Ctrl+Alt+S) las guarda todas. Cerrar una pestaña, o el programa, con cambios sin guardar pregunta antes: una sola pregunta por todo lo pendiente.
- **Otros archivos del sitio en pestañas**: además de las hojas `.css`, se abren, se editan y se crean `.js`, `.mjs`, `.json`, `.xml`, `.svg`, `.less`, `.scss`, `.sass`, `.php`, `.txt` y `.md`, cada uno con los colores y los comandos de su lenguaje (un `.php` se ve con colores de HTML y de PHP, también los bloques dentro de atributos, `<style>` y `<script>`). En **Archivos**, un clic los abre; un `.svg` se inserta como imagen con el clic y se abre como texto con **Abrir en el código** (clic derecho). Al guardar se conservan los fines de línea de cada archivo.
- **Archivos que no son UTF-8**: los de sitios antiguos (Windows-1252, ISO-8859-1, UTF-16 y las demás codificaciones de la web) se abren y se guardan en la suya, y la barra de estado la dice. Se usa la que declara el archivo; sin ella, Windows-1252. Si escribes algo que no existe en esa codificación, como un emoji, el archivo no se guarda y un aviso dice qué carácter es y en qué línea. **Archivo → Convertir a UTF-8** cambia la codificación y la declaración del archivo; se escribe al guardar.
- **Páginas de servidor ASP.NET** (`.aspx`, `.ascx`, `.master`): se abren como páginas, con el lienzo y la vista de código, desde Archivos, Abrir, Recientes y los resultados de la búsqueda en el sitio. Su HTML (texto, imágenes, enlaces) se edita en el lienzo, en Propiedades y en el panel DOM, y guardar no reescribe la página: las directivas, los bloques `<% … %>`, los controles de servidor, el BOM y los fines de línea quedan exactamente como estaban, y solo cambia lo que editaste. El código de servidor no se dibuja ni se ejecuta, y solo se cambia en la vista de código o en el cuadro «Contenido (HTML)» de Propiedades, que lo muestra y lo acepta tal cual. Los archivos `.cs` y `.vb` se abren en pestañas, con colores propios. Límites: los controles de servidor no aparecen en el lienzo ni en el árbol DOM, y el texto que va dentro de un control se edita en el código; una página de contenido se ve sin el diseño ni las hojas de estilo de su página maestra, y desde el diseño solo se cambia lo que está dentro de sus regiones; Limpiar, Indentar y Reducir HTML, las plantillas y la vista previa en el navegador no se ofrecen en estas páginas.
- **Estilos**: las reglas que afectan al elemento elegido o **todas las reglas** de cada hoja, por `@media`. Puedes añadir, renombrar y quitar reglas y editar sus propiedades, agrupadas y con selector de color.
- **Recursos del sitio**: imágenes, vídeo y audio, scripts, hojas, fuentes, colores y direcciones. Un clic los inserta o los copia.
- **Plantillas** (`Templates/*.dwt`) con **regiones editables**: guarda una página como plantilla, crea páginas nuevas a partir de ella y, al guardar la plantilla, sus páginas se actualizan conservando su contenido propio. Quedan como pestañas sin guardar para que las revises. **Edición → Separar de la plantilla** convierte una página en una corriente, y **Archivo → Aplicar plantilla…** pasa una página existente a una plantilla: eliges la región que recibe su contenido y, antes de aplicar, te dice lo que no tiene sitio en ella. También entiende las **regiones opcionales y repetibles** y los parámetros de plantilla: las páginas nuevas evalúan `cond="p"`/`"!p"` y `@@(p)@@`/`@@(_index)@@`, al actualizar cada página conserva el valor de sus parámetros y sus entradas, y esas entradas y parámetros quedan fijados como el resto de la plantilla. Temiktli no tiene editor de parámetros ni de entradas (hay que cambiarlos con otro editor), y rechaza las plantillas con otras expresiones, nombrándolas.
- **Tablas** (**Edición → Tabla**, con una celda seleccionada): inserta y quita filas y columnas, combina una celda con la de su derecha o la de abajo y vuelve a dividirla. Tiene en cuenta las celdas que ya ocupan varias filas o columnas, y solo se reescriben las celdas afectadas. Para combinar un bloque mayor, repite la orden. No está en páginas de servidor.
- **Elementos de biblioteca** (`Library/*.lbi`): trozos de HTML que comparten varias páginas, como un pie o un menú. Crea uno desde el elemento seleccionado (menú Edición) e insértalo desde Recursos → Biblioteca. Sus copias quedan bloqueadas en las páginas; al guardar el original, las páginas y plantillas que lo usan se ponen al día y quedan sin guardar para que las revises. **Separar** convierte una copia en HTML normal.
- **La página entera**: **Archivo → Vista previa en el navegador** (F12) guarda como Ctrl+S y abre la página en tu navegador predeterminado, donde sus scripts funcionan. **Archivo → Propiedades de página…** cambia el título y, en las reglas `body` y `a` de la primera hoja del sitio que enlaza la página (o de un `<style>` si no enlaza ninguna), la fuente y los colores de fondo, texto y enlaces; solo se escribe lo que cambias. **Edición → Externalizar JavaScript…** pasa el código del `<script>` seleccionado a un archivo `.js` del sitio (una pestaña sin guardar) y deja el `<script>` enlazado a él.
- **Tablas y CSV**: **Insertar etiquetas → Tabla desde CSV…** inserta un archivo CSV o TSV en UTF-8 (separado por comas, puntos y coma o tabuladores) como tabla, con la primera fila de cabecera. **Edición → Exportar tabla a CSV…** guarda la tabla seleccionada como CSV en UTF-8, legible por las hojas de cálculo.
- **Insertar**: la sección Insertar del panel ofrece las etiquetas de siempre (Comunes), un catálogo de 127 piezas hechas en siete grupos (HTML, Formulario, Plantillas, Rejilla, Widgets móviles, Widgets de interfaz y PHP) y Favoritos, que se marcan con una estrella; recuerda la categoría y tus favoritos. Una pieza va donde estás trabajando: en el cursor de la vista de código o en el árbol de la página del lienzo, según cuál de las dos usaste en último lugar. La que envuelve (un enlace, una sección) rodea lo que tienes seleccionado, y las que van en el `<head>` se colocan allí. Las de PHP solo se insertan en la vista de código; en el lienzo lo avisan.
- **Snippets**: 69 de serie en 10 carpetas (HTML, CSS, Efectos CSS, Animaciones y transiciones, JavaScript, PHP, Preprocesador, Diseño adaptable, Rejilla y Temiktli) y los tuyos, con carpeta, descripción y la opción de envolver la selección. El menú **Snippets** muestra las carpetas como submenús, filtra por nombre o descripción y enseña una vista previa del código de cada uno; **Nuevo snippet…** y **Editar** abren un formulario en el propio menú.
- **DOM**: la sección DOM del panel muestra el árbol del documento como `tag#id.clase`, con las líneas de texto recortadas. Abre por defecto tres niveles y siempre los antepasados de la selección. Un clic o Intro selecciona el elemento. Su menú contextual ofrece Seleccionar, Duplicar, Envolver con `<div>`, Quitar etiqueta (conserva el contenido) y Eliminar, con las que no aplican desactivadas: no se duplica lo que debe ser único en el `<head>` (`title`, `base`, `meta charset`), y Envolver y Quitar etiqueta respetan el anidado válido (no sacan un `<title>` del `<head>` ni dejan `<li>` sueltos). Arrastra un elemento para moverlo antes, después o dentro de otro, con la misma regla de anidado válido y de bloqueo de plantilla que el lienzo; si no se puede soltar, la barra de estado explica por qué. También se maneja con el teclado.
- **Historial**: la sección Historial del panel lista «Documento abierto», los pasos hechos (el actual marcado) y los que se pueden rehacer, atenuados. Un clic en un paso vuelve a él; el lienzo se refresca una sola vez. Incluye los pasos del documento y los de las hojas CSS externas, cada uno con un nombre concreto que también se ve en la barra de estado. Si un paso no se puede aplicar, el salto se detiene y lo explica, y ese paso no se pierde de la pila.
- **Preferencias** (Ctrl+,): una ventana propia, abierta junto a tu trabajo, con seis secciones (General, Código, CSS, Vista, Paneles y Atajos). Cada cambio se aplica y se guarda al momento. Elige el tema de la aplicación (como el sistema, claro u oscuro; nunca cambia tu página) y el color de acento, el fin de línea de los archivos nuevos, la vista de código (tamaño de letra, tabulación, ajuste, números de línea, colores, cierre de etiquetas, comillas, llaves, sugerencias y abreviaturas), el estilo del CSS, la disposición (con la opción de poner el código primero) y qué secciones del panel se ven. En General eliges qué carpetas no se recorren al leer el sitio (de serie, `node_modules` y `target`). También elige la escala de la interfaz (del 80 al 160 %) y el zoom del lienzo (del 50 al 150 %, también con Ctrl y `+`, `-` o `0`, o con Ctrl y la rueda sobre el lienzo); el zoom nunca toca tu página.
- **Propiedades por tipo de elemento**: además de su lista de atributos, Propiedades muestra los campos habituales del elemento seleccionado: enlace y destino en un enlace, origen, texto alternativo y tamaño en una imagen, nombre, tipo, obligatorio y desactivado en los campos de formulario, método en un formulario, ancho y borde en una tabla, columnas y filas que ocupa en una celda, controles y reproducción automática en vídeo y audio… Los campos de enlace y origen sugieren los archivos del sitio, y **Clases…**, junto al campo de clase, añade o quita una clase de las que usa la página o sus hojas de estilo. **Formato** convierte un párrafo en encabezado o en texto preformateado y al revés, y **+ Fila** añade a una tabla una fila vacía con las mismas columnas. Solo se reescribe el atributo o las etiquetas que cambias; Formato y + Fila son un paso de deshacer cada uno, y no se ofrecen en las páginas de servidor.
- **Teclas F**: F8 Archivos, Ctrl+F2 Insertar, Ctrl+F3 Propiedades, Ctrl+F7 DOM y Mayús+F11 Estilos llevan a esa sección del panel (encendiendo el panel y mostrando la sección si estaba oculta), F4 oculta o muestra el panel, F5 vuelve a leer los archivos del sitio y recarga el lienzo (los cambios sin guardar se quedan), F1 abre Ayuda, Mayús+F9 abre Snippets y F12 abre la vista previa en el navegador. Valen desde cualquier vista; **Ayuda** las lista.
- **Atajos a tu gusto**: en **Preferencias → Atajos** buscas una orden, pulsas **Cambiar** y luego la combinación nueva. Si ya es de otra orden, te dice cuál y puedes quedártela. También pueden tener tecla órdenes que de serie no la tienen, como publicar o Git. Los menús y Ayuda enseñan siempre la tecla real. Copiar, pegar, deshacer, Tab, Esc y las flechas son fijas.
- **El código a tu gusto**: en **Preferencias → Código** eliges un tema de colores (Temiktli, Contraste alto o Suave) y cambias cualquiera de sus colores, por separado para el tema claro y el oscuro, con una muestra y un aviso si uno se lee mal. **Vista → Caracteres invisibles** marca espacios, tabulaciones y saltos de línea, y destaca los espacios duros y los caracteres sin anchura; el archivo no cambia.
- **Archivos al código**: arrastra un archivo desde Archivos o Recursos hasta la vista de código, o usa **Insertar en el código** en su menú contextual. Según dónde caiga, escribe su etiqueta, un `url(…)` o solo la ruta, en un paso de deshacer.
- **Pegar documentos en la página**: con un elemento seleccionado y nada copiado en Temiktli, Ctrl+V pega detrás de él lo copiado de otro programa como HTML limpio: títulos, negritas y cursivas, enlaces, listas con niveles y tablas con celdas combinadas, también en páginas de servidor. Tipos de letra, colores y tamaños se quedan fuera para que mande el estilo de tu sitio, y las imágenes no se pegan: la barra de estado dice cuántas faltan. Ctrl+Mayús+V pega siempre solo el texto.
- **Escribir y dar formato en la página**: haz doble clic en un párrafo, un título, un elemento de lista o una celda, o selecciónalo y pulsa Intro, y escribe en él aunque ya tenga negritas o enlaces. Una barra pequeña lo convierte en párrafo o en título y pone o quita negrita (Ctrl+B), cursiva (Ctrl+I), enlaces (Ctrl+K) y formato. Intro empieza otro párrafo u otro elemento de lista, y en una celda, otra línea. Un clic fuera o Ctrl+Intro acepta, Esc cancela y Ctrl+S guarda sin dejar de escribir. En el archivo solo cambia el bloque que editas. Los que llevan código de servidor, campos de formulario, scripts o vídeo se editan en la vista de código, y la barra de estado dice por qué. No se puede dar formato a varios párrafos a la vez.
- **Buscar y reemplazar** en la página o en todo el sitio (páginas, hojas y los demás archivos de texto que se abren en pestañas). Lo reemplazado en otros archivos queda sin guardar y se puede deshacer; las páginas que cambia se abren como pestañas. También puedes filtrar por tipo de archivo o, en las páginas, por etiqueta y atributo: buscar solo dentro de una etiqueta, o buscar la etiqueta misma para poner, cambiar o quitar un atributo. Con filtros, ves el antes y el después de cada archivo y eliges cuáles cambian.
- **Comparar** (Archivo → Comparar…): dos textos lado a lado, solo lectura, con lo que cambió dentro de cada línea marcado: pestañas abiertas, lo guardado en el disco, la copia del original o cualquier archivo del sitio.
- **Publicar** (Archivo → Publicar…): compara el sitio con tu servidor, por SFTP o FTPS, y enseña qué cambió en cada lado antes de tocar nada. Solo se sube, se baja o se borra lo que marques; los conflictos y los borrados nunca vienen marcados, y lo que cambió después de comparar se salta. Al bajar un archivo se guarda antes una copia del tuyo.
- **Conexiones** (Archivo → Conexiones…): uno o varios servidores por sitio. La huella del servidor se enseña la primera vez y se comprueba siempre. Las contraseñas van al almacén del sistema, nunca a un archivo.
- **Git** (Archivo → Git…): cambios, preparar, commits, ramas, historial, traer, integrar y enviar, con el Git instalado en tu equipo (2.31 o posterior). Nunca fuerza un envío, y descartar guarda antes una copia. Clonar y unir ramas que divergen se dejan para la terminal.
- **Corrector ortográfico** (Preferencias, apagado de serie): subraya las palabras mal escritas en el código y en la página, con sugerencias. No incluye diccionarios: copia un par de Hunspell (`.aff` y `.dic`) en la carpeta `dictionaries`, que se abre desde Preferencias.
- **Sass y Less**: Archivo → Compilar Sass o Less convierte la pestaña `.scss`, `.sass` o `.less` activa en el `.css` de al lado; también puede hacerse cada vez que guardas (Preferencias, apagado de serie). Less necesita tener instalado `lessc`. Una hoja que no generó Temiktli nunca se sobrescribe sin preguntar.
- **Revisión**: validación y accesibilidad con arreglos de un clic, **etiquetas que no se cierran, que sobran o que están donde HTML no las permite** (cada una con su línea: al pulsarla se elige el elemento o el cursor del código va allí), y **comprobación de enlaces rotos** y de páginas a las que nadie enlaza. No se comprueban las etiquetas de un fragmento (un `.ascx`, una página de contenido, un `.html` sin doctype ni `<html>`) ni las de una página de servidor con código que puede abrirlas o cerrarlas; Revisión lo dice. **Revisar todo el sitio** pasa las mismas comprobaciones a todas las páginas y plantillas de una vez, agrupadas por página y con los cambios sin guardar; al pulsar un aviso se abre en su línea. El contraste solo se mide documento a documento.
- **Indentar y Reducir** (menú Revisión) actúan sobre la pestaña activa: una página HTML (también el CSS de sus `<style>`), una hoja CSS, LESS o SCSS, o un JSON. Solo cambian los espacios y los saltos de línea y, al reducir, los comentarios (los `/*! … */` se quedan); cada valor queda escrito como estaba. Si el texto no se entiende (una llave sin cerrar, una coma de más en un JSON), no se toca y la barra de estado dice en qué línea. Se deshace de un paso.
- **Archivos**: crear, renombrar (reescribiendo los enlaces que apuntan al archivo) y enviar a la Papelera. Un botón localiza en el árbol la página activa.
- **Empezar y retomar**: **Archivo → Nuevo** ofrece una página en blanco y tres maquetas (básica, dos columnas y portada). **Archivo → Recientes** recuerda los últimos 12 archivos con la carpeta de su sitio, y al arrancar se reabren las pestañas de la última sesión, con la misma activa (los archivos que ya no existen se omiten, con un aviso; un archivo pasado por la línea de órdenes se añade como pestaña activa). Si no hay nada que reabrir, una pantalla de inicio ofrece recientes, Nuevo y Abrir. **Archivo → Revertir al disco** descarta los cambios del documento y lo vuelve a leer.
- **Cambios de otros programas**: al volver a la ventana, o al cambiar de pestaña, Temiktli comprueba si otro programa cambió los archivos abiertos. Una pestaña sin cambios pendientes se recarga (Deshacer recupera el texto anterior); una con cambios pregunta si recargarla o conservar lo tuyo. Guardar nunca pisa la versión de otro sin preguntar antes.
- **Recuperar tu trabajo**: si Temiktli se cierra de forma inesperada, la próxima vez ofrece lo que no estaba guardado, hasta los últimos segundos. Vuelve como pestañas con cambios sin guardar; tus archivos no se tocan hasta que guardes.
- **Copia del original, fuera del sitio**: la primera vez que Temiktli va a sobrescribir un archivo (una página, una hoja o cualquier otro que edite) guarda antes su original en la carpeta de copias, no junto al archivo: así no se sube nada de más con el sitio. **Archivo → Abrir la carpeta de copias** la enseña. Ver [Copias de los originales](#copias-de-los-originales).

## Tus datos

Temiktli guarda tus snippets (`snippets.json`), tu configuración (`config.json`: idioma, archivos recientes y los favoritos y la última categoría del panel Insertar) las copias de los originales (carpeta `backups`) y, mientras haya cambios sin guardar, una copia de ellos (carpeta `recovery`) aquí, junto con lo último que publicaste (`publish.json`), tus diccionarios (`dictionaries`) y las palabras que añadiste (`spell-personal.txt`). Las contraseñas no se guardan aquí. Se conservan al actualizar o desinstalar:

| Sistema | Carpeta |
|---|---|
| Windows | `%APPDATA%\Temiktli` |
| macOS | `~/Library/Application Support/Temiktli` |
| Linux | `$XDG_CONFIG_HOME/Temiktli` o `~/.config/Temiktli` |

### Modo portable

Para llevar Temiktli y tus datos juntos (por ejemplo, en una memoria USB), crea un archivo vacío llamado `portable.txt` junto al ejecutable, o cambia el nombre del ejecutable para que contenga «portable» (por ejemplo, `Temiktli-portable.exe`). Mientras sea así, Temiktli guarda `snippets.json`, `config.json` y la carpeta `backups` en una carpeta `data` al lado del programa, en lugar de en la carpeta del sistema.

### Copias de los originales

Antes de sobrescribir un archivo por primera vez, Temiktli guarda su original, byte a byte, en la carpeta `backups` de sus datos, repitiendo debajo la ruta completa del archivo: el original de `D:\sitio\css\main.css` queda en `backups\D\sitio\css\main.css`. Hay una copia por archivo —la de antes del primer guardado— y los guardados siguientes no la tocan. Para recuperarla, cópiala de vuelta a su sitio.

- **Archivo → Abrir la carpeta de copias** abre la carpeta de copias del sitio en el que estás.
- **Archivo → Mudar las copias .bak del sitio** lleva allí las `.bak` que versiones anteriores dejaron junto a los archivos del sitio; el menú dice cuántas quedan (en una carpeta muy grande, la orden sale sin número). Pide una segunda pulsación que nombra la carpeta: se mudan las de esa carpeta y todas sus subcarpetas. Solo mueve las de archivos que Temiktli edita (`index.html.bak`, `config.php.bak`), no un `datos.sql.bak`. Mientras un archivo conserve su `.bak` al lado, esa sigue siendo su copia y no se hace otra. Si su archivo ya tiene copia en la carpeta de copias, la mudada no la pisa: queda al lado con `.2` (o `.3`…) al final del nombre.
- La carpeta de copias puede contener archivos delicados (el original de un `.php` con contraseñas). No forma parte de ningún sitio, y Temiktli no la vacía: bórrala tú cuando ya no la necesites.
- Si la carpeta de copias no puede recibir una copia (sin permiso, por ejemplo), Temiktli la deja junto al archivo como `.bak` y lo dice en la barra de estado.
- Renombrar en **Archivos** con «actualizar enlaces» también guarda el original de cada página u hoja cerrada que reescribe. Si no puede hacer la copia en ningún sitio, ese archivo no se reescribe y la barra de estado lo dice.

## Actualizar

Descarga el instalador de la versión nueva e instálalo encima. No hay actualización automática.

## Idiomas

La interfaz está en inglés, español, francés, portugués, alemán, italiano y polaco. Usa el idioma del sistema; se cambia en **Preferencias → General** (al reiniciar). También se puede elegir al arrancar con `--lang es` o con la variable de entorno `TEMIKTLI_LANG`.

Se puede añadir un idioma, o corregir uno de estos, con un archivo JSON en la carpeta `languages` de la carpeta de datos de Temiktli (la carpeta `data` junto al programa en modo portable), con el mismo formato que los archivos de `crates/temiktli-shell/locales`. Las claves que falten salen del idioma incluido y después del inglés. Un archivo con errores se ignora y se nombra en un aviso al arrancar. **Preferencias → General** tiene **Crear plantilla de idioma…** (escribe un archivo listo para traducir) y **Abrir carpeta de idiomas**.

## Compilar desde el código

Necesitas [Rust](https://rustup.rs). En Linux, además: `libwebkit2gtk-4.1-dev` y `libgtk-3-dev`.

```
cargo run -p temiktli-shell --release
cargo test --workspace
```

Para generar un instalador local: `cargo install cargo-packager --locked`, y desde `crates/temiktli-shell`: `cargo packager --release`.

Para probar la interfaz con herramientas automáticas (Windows): en una compilación de depuración (`cargo build`), la variable `TEMIKTLI_DEVTOOLS_PORT=9222` abre ese puerto de depuración remota de WebView2, al que se puede conectar Playwright con `connectOverCDP`. La versión publicada nunca lo abre.

## Solicitar cambios

Este repositorio no acepta pull requests. Cualquier cambio, corrección o mejora debe solicitarse mediante un *issue*: [Abrir un issue](https://github.com/vgarcias/temiktli/issues/new).

## Licencia

[MIT](LICENSE)
