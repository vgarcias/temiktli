# Prueba de extremo a extremo

`paridad.js` arranca Temiktli de verdad y lo controla como una persona, con
[Playwright](https://playwright.dev). Comprueba las funciones del editor:
- Emmet;
- enlaces rotos;
- búsqueda y reemplazo en el sitio;
- recursos;
- diseñador de CSS;
- plantillas con regiones editables, separar una página de la suya (`separar`) y aplicar una a una página existente (`aplicar`);
- páginas de subcarpetas que usan recursos de fuera de su carpeta, y localizar el documento en el árbol;
- archivos recientes, reabrir las pestañas de la última sesión al arrancar y pantalla de inicio;
- varias páginas abiertas a la vez: la fila de pestañas, la barra de enlazados, Guardar todo y la sesión;
- Archivo → Nuevo con maquetas y Archivo → Revertir al disco;
- los cambios que otro programa hace en los archivos abiertos (`disco`; `focus.ps1` sale de la ventana y vuelve);
- filas, columnas y celdas combinadas (`celdas`);
- plegar bloques en la vista de código (`plegar`);
- un archivo de miles de líneas en la vista de código: solo se pinta lo que se ve (`largo`);
- una página de más de 3 millones de caracteres: plegar, la pareja de cada etiqueta, deshacer tras plegar, los colores al parar de escribir y el
  aviso por encima del tope (`muy-grande`; el tope se baja desde la prueba);
- elementos de biblioteca (`biblioteca`): crear, bloquear, insertar, actualizar y separar;
- comandos de la vista de código, con sus atajos y desde Edición → Código;
- otros tipos de archivo en pestañas (`.js`, `.json`, `.svg`, `.txt`…): abrirlos desde Archivos, su
  color, los comandos según el lenguaje, crearlos, buscarlos y lo que llega al lienzo;
- la copia del original de cada archivo, fuera del sitio, y la orden de Archivo que muda las `.bak`
  de antes;
- una página con fines de línea de Windows: el cursor, la marca, guardar, editar y buscar desde la
  vista de código sin perderlos;
- tablas y CSV, Propiedades de página, Externalizar JavaScript y la vista previa en el navegador
  (lo que no pasa por un diálogo nativo ni abre otro programa);
- insertar piezas según dónde se esté: en el cursor de la vista de código o en el lienzo;
- Revisión de las etiquetas mal cerradas: los avisos con su línea, ir a ellos y la nota de los fragmentos;
  los anchos de prueba de 414 y 1280; un `.php` en Windows-1252 con su color;
- archivos que no son UTF-8 (Windows-1252 y UTF-16): abrirlos, guardarlos en su codificación, lo que no
  cabe en ella, convertirlos a UTF-8 y buscar en ellos; «Reemplazar en el sitio» con
  ellos (`reemplazar-codificación`): cada uno se guarda en la suya y lo que no cabe no se escribe;
- Indentar y Reducir en pestañas de CSS y JSON (deshacer de un paso, un JSON roto que no cambia y dice
  su línea, los dos desactivados con un `.js`) y el CSS de un `<style>` con su `<!-- -->`;
- Revisión → Revisar todo el sitio (`revisar-sitio`): los avisos de cada página y plantilla, con sus
  cambios sin guardar y en su codificación, y abrirlos en su línea;
- modo portable.

Cada escenario empieza con un sitio de prueba nuevo, en una carpeta temporal fuera del repo. Todos
usan una **copia portable** del programa (con `portable.txt` a su lado), así que los archivos
recientes, los snippets y las copias de los originales de la prueba se guardan junto a esa copia
(en `data\`) y nunca en tu carpeta de datos.

No forma parte de la CI: necesita Windows, una compilación de depuración y Playwright instalado
aparte.

## Requisitos

- Windows con WebView2.
- Node.js y Playwright instalado de forma global: `npm i -g @playwright/test`. Los navegadores de
  Playwright no hacen falta, porque la prueba se conecta a las WebView2 de la app.
- PowerShell, para responder a los diálogos nativos de Windows (ver abajo).

## Uso

Desde la raíz del repo:

```
cargo build -p temiktli-shell
NODE_PATH="$(npm root -g)" node scripts/e2e/paridad.js target/debug/temiktli-shell.exe
```

Un segundo argumento opcional fija la carpeta de trabajo. Si no se da, se usa
`%TEMP%\temiktli-e2e`. Durante la prueba se abren y cierran varias ventanas de Temiktli: conviene
no usar el teclado mientras tanto, porque alguna puede ponerse delante y recibir lo tecleado. Al final
se imprime cuántas comprobaciones pasaron, y el código de salida es 1 si alguna falló.

Para ejecutar solo algunos escenarios, `E2E_ONLY` con sus nombres separados por comas: `disco`, `biblioteca`, `página`,
`plantilla`, `subcarpeta`, `bloqueo`, `plantilla-logica`, `diálogos`, `portable`, `recientes`, `revertir`, `código`,
`tipos`, `copias`, `fines`, `tablas`, `propiedades`, `propiedades-tipo`, `externalizar`, `vista`, `insertar`,
`arbol-dom`, `arbol-arrastre`, `historial`, `servidor`, `preferencias`, `teclas`, `zoom`, `escala`, `pestañas`, `selección`, `contraste`, `buscar`, `codificación`, `reemplazar-codificación`, `etiquetas`, `formatear`, `anidado`, `revisar-sitio` y los de `escenarios/` (un archivo por escenario, que `paridad.js` carga solo): `herramientas`, `comparar`, `recuperar`, `filtros`, `sass`, `git`, `conexiones`, `corrector`, `publicar`, `publicar-sftp`, `cierre`, `grande`, `muy-grande`, `base`, `atajos`, `colores`, `invisibles`, `soltar`, `pegar`, `sin-recargar`, `marcos` y `escribir` (p. ej. `E2E_ONLY=subcarpeta`). Para ejecutar varias tandas a la vez, cada una con su carpeta de trabajo (el segundo argumento) y su puerto en `E2E_PORT` (de serie, 9333). `recientes` arranca la aplicación varias
veces, también sin archivo. `tipos` añade al sitio de prueba un `.js`, un `.svg`, un `.json`, un
`.txt`, uno binario, uno de más de 1 MB y dos con fines de línea de Windows; no cubre
«Reemplazar en el sitio» ni renombrar con «actualizar enlaces», que pasan por diálogos nativos.
`copias` deja en el sitio varias `.bak` de antes y comprueba dónde quedan los originales (en
`data\backups` de la copia portable, con la ruta completa de cada archivo), qué muda la orden de
Archivo (con su segunda pulsación, que nombra la carpeta), que sin número sale igual activa, y que
la barra de estado avisa cuando la copia de una pestaña se queda junto al archivo; no pulsa «Abrir la carpeta de copias», que abriría el explorador
de archivos. `fines` abre
una página con `\r\n` (con una etiqueta partida en dos líneas y un emoji); no cubre «Reemplazar en
el sitio» sobre ella, por el mismo diálogo nativo.
`conexiones` y `publicar-sftp` arrancan con `cargo test` el servidor SFTP de las pruebas de Rust, en `127.0.0.1`
(puertos 9621 a 9623), y guardan las contraseñas solo en memoria: nunca en el almacén del sistema. `publicar` usa una
carpeta como servidor (`TEMIKTLI_REMOTE_DIR`, solo en compilaciones de depuración). `git` crea sus repositorios en la
carpeta de trabajo.
`soltar` y `pegar` fabrican los eventos dentro de cada vista: no mueven el ratón ni leen el portapapeles, así que no
cubren el arrastre real de una vista a otra ni el pegado real.
`tablas`, `externalizar` y `vista` solo miran cuándo está activa cada orden: insertar o exportar un
CSV y externalizar pasan por un diálogo nativo, y la vista previa abriría el navegador. `vista`
mira además que la franja avise («1024 px → …») con ancho 1024, zoom 150 % y la disposición al lado, y
que no avise con ancho 375 y zoom 100 %. `propiedades`
rellena y aplica el formulario y guarda con Guardar todo (Ctrl+Alt+S: Ctrl+S solo guarda la pestaña activa).
`propiedades-tipo` usa los campos por tipo de Propiedades (destino, texto alternativo, método, la casilla
Obligatorio, «Clases…», Formato y «+ Fila») y comprueba el código tras cada uno; para ver que lo escrito
en un campo no se pierde con un estado nuevo, manda `Save` por mensaje (no mueve el foco, al revés que F5).
`plantilla-logica` abre una página de una plantilla con un parámetro, una región opcional y una repetible
(dos entradas): cambiar el número de una entrada o el parámetro en el código se rechaza, editar una entrada
se acepta, y al guardar la plantilla la página conserva sus entradas, su parámetro y su contenido.
`insertar` pide las piezas por mensaje (`InsertPiece`, con una fecha fija), como lo hace el panel
Insertar: un fragmento de CSS al final de una hoja abierta (y Ctrl+Z en el código), un enlace que
envuelve el texto seleccionado en el código del documento, una sección que envuelve el párrafo
seleccionado en el lienzo (y un solo Ctrl+Z), unas palabras clave que van al `<head>` con la
selección en el cuerpo, y una pieza de PHP que en el lienzo solo avisa. Después usa el panel: elige la categoría Formulario, ve
las piezas de PHP desactivadas con el foco en el lienzo, marca estrellas (con el ratón y con el
teclado, que conserva el foco al redibujar) y comprueba `config.json` de la copia portable; reinicia
y ve Favoritos y la categoría recordados, inserta desde Favoritos en el cursor del código y crea una
región editable desde Plantillas en un `.dwt`. Luego recorre el menú
Snippets: la carpeta «Efectos CSS» como submenú, el filtro y la vista previa, y un fragmento
propio que envuelve (nuevo, insertado sobre una selección del código, cambiado de carpeta y
borrado con sus dos pulsaciones), comprobando cada paso en `data\snippets.json` de la copia portable.
Al final, en el editor, Ctrl+S guarda el fragmento sin cerrar el menú; un clic fuera cierra el menú
sin perder lo escrito (al reabrirlo el editor vuelve igual), y Cancelar sí lo descarta.
`arbol-dom` usa el panel DOM: elegir una fila, su menú (Duplicar, Envolver con `<div>`, Quitar
etiqueta, Eliminar, lo desactivado en `body`, Mayús+F10), un árbol más alto que su caja que se
desplaza solo y una orden rechazada en una página de plantilla. `arbol-arrastre` arrastra filas con
el ratón (a otra lista, y a un `p`, que se prohíbe). `historial` nombra tres pasos (del documento y
de una hoja externa), salta entre ellos con un elemento seleccionado, se para si la hoja se editó a
mano y mide cuánto tarda en verse en el árbol cada envío desde el código en una página de ~2000
elementos (lo imprime en la línea «medida»).
`servidor` escribe en el sitio un `Default.aspx` (con BOM y fines de línea de Windows, con una
directiva, un bloque `<%= … %>`, un control `asp:Label` y una imagen `~/img/a.png`), un
`Noticias.aspx` (página de contenido con dos regiones) y un `App_Code/Util.cs`. Comprueba que el
lienzo no dibuja el código, que editar el `<h1>` y guardar deja el archivo igual salvo ese texto
(bytes completos), que el párrafo con código no se edita, que borrarlo avisa y se deshace, que
Buscar en el sitio entra en el `.aspx`, que Limpiar HTML no está disponible y que un `<%` sin
cerrar escrito en el código bloquea el diseño (se ve, no se edita) hasta que se quita. En la página
de contenido, insertar sin selección avisa y con el `<h1>` de la región seleccionado inserta dentro
de ella; el `.cs` se abre en pestaña con color y Ctrl+/ le pone `//`.
`preferencias` abre la ventana Preferencias con Ctrl+, desde la vista de código, cambia opciones
como lo haría quien la usa y comprueba que la vista de código las obedece: `tab_size`, `use_tabs`,
`code_font_size`, `line_numbers` y `close_tags`, y las llaves con su valor por defecto. Después prueba
que ocultar una sección o las siete se refleja en el panel; que Vista → Panel lateral oculta el panel
y lo refleja la ventana; que ocultar Snippets deja la barra alcanzable con Tab; que Insertar desde un
menú muestra su sección oculta (también con el panel apagado, sin encenderlo); el tema oscuro, sin
que cambie el lienzo; la vista Al lado con el divisor al 60 %, que sobrevive a un reinicio; Restablecer;
las sugerencias con letra 18; y que el mensaje de migración de «revisar al guardar» llega a
`config.json`.
`zoom` pulsa Ctrl con `+` y `0` desde el lienzo y desde la vista de código (la letra de esta no cambia),
comprueba que al 150 % un clic en un `<p>` lo selecciona (el recuadro coincide con el elemento) y que la
barra de estado muestra el porcentaje (solo mira el número). Después, de 100: Ctrl con el `+` del teclado
numérico sube a 110; tres pasos de Ctrl + rueda sobre el lienzo (separados 120 ms) suben a 140, y
`config.json` aún guarda 110 justo después del último paso y 140 a los 800 ms (se escribe al pararse);
Vista → Zoom → Alejar, con clics, baja a 130. Por último, Vista → Código primero pasa el código arriba
y se recuerda al reiniciar, y en «al lado» a la izquierda. `preferencias` también prueba la escala (la barra crece), los idiomas de
archivo (la plantilla `languages/eo.json`, su aparición en el selector y, tras reiniciar, que traduce la
barra) y que Restablecer devuelve escala, zoom y «Código primero».
`escala` escribe `ui_scale` 160 en `config.json` antes de arrancar, fija la ventana en su tamaño mínimo
(760 × 480 por 1,6, con `resize.ps1`, que sale con 1 si `SetWindowPos` falla: el sistema solo respeta
el mínimo al arrastrar el borde) y mira que en la barra, en cada menú de primer nivel y en el panel
ningún control quede fuera de su vista y que no haya desbordamiento horizontal. Una lista que se
desplaza cuenta por su zona a lo alto, pero a lo ancho cada control tiene que caber en lo que se ve de
ella. Después abre con el teclado el submenú más largo de Etiquetas: su borde inferior, en píxeles
físicos, no pasa del alto de la ventana; al desplazar la lista sigue a su opción sin subir de 0; y con
un alto disponible de 120 px (`__popup.room`) se queda dentro y se desplaza hasta la última opción.
Son 28 comprobaciones.
`pestañas` abre `index.html` y `contacto.html` y comprueba que cada página conserva su selección y su
desplazamiento al volver a ella; la barra de enlazados (la hoja y el script que enlaza la página, el que
falta en rojo y sin acción); que un cambio de una hoja hecho desde otra página se ve al volver; Ctrl+Tab y
Ctrl+Mayús+Tab (circulares) y Ctrl+W; el clic central; Ctrl+S, que guarda solo la pestaña activa, y
Guardar todo (Ctrl+Alt+S); y el botón `+` con su «Sin título 1». No pulsa «Guardar / No guardar /
Cancelar» (diálogo nativo). Después, la parte de la sesión: `config.json` de la copia portable guarda las
pestañas con archivo (no las páginas sin guardar), cada página con la raíz del sitio, y la activa; al
arrancar sin argumento se reabren las mismas pestañas con la misma activa; un archivo de la sesión que
falta se omite y se avisa de cuántos son; el archivo pasado por argumento se añade como pestaña activa, y
si ya estaba en la sesión no se duplica. Son 52 comprobaciones; la sesión de la prueba vive en el `data\`
de la copia portable, nunca en la carpeta de datos del usuario.
`código` pulsa los atajos de la vista de código; las teclas llegan por el canal de depuración, así
que no prueba que el teclado real las entregue: eso se comprueba a mano.

## Cómo funciona

- **Conexión:** en las compilaciones de depuración, la variable `TEMIKTLI_DEVTOOLS_PORT` hace que
  WebView2 abra un puerto de depuración remota. La prueba usa el 9333 y se conecta con
  `chromium.connectOverCDP`. La versión publicada nunca abre ese puerto.
- **Las cinco vistas** de la app (lienzo, panel, código, barra y menús) se reconocen por su
  contenido.
- **Diálogos nativos:** abrir, guardar y confirmar no son páginas web. `dialog.ps1` los contesta
  con UI Automation de Windows:
  - en los de archivo pone la ruta en el cuadro del nombre y pulsa Abrir o Guardar;
  - en las confirmaciones pulsa el botón pedido (6 = Sí);
  - todo con mensajes a ese diálogo, nunca con pulsaciones globales (`SendKeys`): si el diálogo no está
    delante, las recibiría otro programa del escritorio.
- **Esc en la vista de código:** prepara la salida del editor con el Tab siguiente, así que la
  prueba no pulsa Esc antes de comprobar Emmet.

Si una ejecución se interrumpe y queda alguna ventana abierta:
`Get-Process temiktli-shell | Stop-Process` (PowerShell).
