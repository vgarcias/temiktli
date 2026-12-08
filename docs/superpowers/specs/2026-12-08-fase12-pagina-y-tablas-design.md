# Fase 12 — Página y tablas (diseño)

Fecha: 2026-12-08. Primer grupo de las funciones de Zahualli que faltan (§3.4 de
`docs/fusion-paridad.md`). Orden acordado con el usuario: Página y tablas → Insertar → Paneles →
Preferencias.

## Intención

Traer a Temiktli cuatro funciones de Zahualli que trabajan sobre la página abierta: verla en el
navegador con su JavaScript funcionando, cambiar sus propiedades básicas (título, fuente, colores)
desde un formulario, pasar tablas de y a CSV, y sacar un script escrito en la página a su propio
archivo. Hoy no hay forma de hacer ninguna sin editar a mano, y la vista previa cubre algo que el
lienzo no puede: el lienzo no ejecuta scripts (`script-src 'none'`).

El código de Zahualli está fuera del repositorio y no se ha leído: el comportamiento se diseña
aquí, no se copia.

## Objetivos

### 1. Vista previa en el navegador

- Orden **Archivo → Vista previa en el navegador**, con el atajo **F12** en las cinco vistas
  (lienzo, panel, código, barra, menú), como ya se hace con Ctrl+S en cada una.
- Primero guarda, exactamente como Ctrl+S (`App::save(false)`): con la copia del original, y con el
  diálogo «Guardar como» si el documento nunca se guardó. **Decisión del usuario.**
- Si el guardado devuelve `false` (cancelado o fallido), no abre nada; el aviso del guardado queda.
- Si guardó, abre el archivo con el programa predeterminado del sistema para `.html` (el mismo
  mecanismo que «Abrir la carpeta de copias»: `explorer.exe` en Windows, `open`/`xdg-open` fuera).
  La barra dice «Abierta en el navegador» (o el error).
- Solo el documento: una pestaña `.css`/`.js` activa no cambia qué se abre.

### 2. Propiedades de página

- Orden **Archivo → Propiedades de página…**: un formulario dentro del menú (como el de región
  editable) con cinco campos, rellenos con lo que la página tiene ahora:
  - **Título**: el texto de `<title>`.
  - **Fuente**: lista de pilas comunes (sans-serif del sistema, serif, monoespaciada, Arial,
    Georgia, Verdana…) y la opción de escribir otra; vacía = sin fuente.
  - **Fondo**, **Texto**, **Enlaces**: selectores de color con la opción «ninguno».
- **Aplicar** escribe:
  - el título en `<title>` (si no hay, se crea en el `<head>` como lo crea Insertar);
  - la fuente, el fondo y el texto en una regla `body` (`font-family`, `background-color`, `color`)
    y el color de los enlaces en una regla `a` (`color`), **en la primera hoja `.css` enlazada** de
    la página; si no enlaza ninguna, en un `<style>` de la página (se crea si no hay). **Decisión del
    usuario.**
  - Se usa la primera regla con ese selector exacto fuera de cualquier `@media`; si no existe, se
    añade al final de la hoja.
  - Un campo vacío quita esa propiedad de la regla (la regla se queda aunque quede vacía).
- La hoja editada queda como pestaña sin guardar (el camino de Estilos: `edit_sheet`); el título es
  un cambio del documento. Ctrl+Z los deshace por separado.
- Sin carpeta de sitio (documento nunca guardado) no hay hoja enlazada que resolver: las reglas van
  al `<style>` de la página.

### 3. Tablas y CSV

**Insertar → Tabla desde CSV…**
- Diálogo de abrir con filtro `csv`, `tsv`, `txt`.
- El archivo se lee como UTF-8 (sin BOM). Si no es UTF-8 válido o pesa más de 1 MB, no se inserta
  nada y se avisa.
- Separador: tabulador si el archivo es `.tsv` o la primera línea tiene tabuladores; si no, `;` si la
  primera línea (fuera de comillas) tiene más `;` que `,`; si no, `,`.
- Formato CSV habitual (RFC 4180): campos entre comillas con el separador, saltos de línea y `""`
  dentro; fines de línea `\r\n` o `\n`; se ignoran las líneas vacías del final.
- La primera fila es la cabecera: `<thead><tr><th>…`; el resto, `<tbody><tr><td>…`. Las filas cortas
  se completan con celdas vacías hasta el número de columnas de la más larga. El texto se escapa.
- Se inserta donde se insertaría cualquier elemento (la misma regla que Insertar), como fragmento
  (el camino de los snippets, `paste_fragment`). Queda seleccionada. Un archivo sin filas avisa y no
  inserta nada.

**Edición → Exportar tabla a CSV…**
- Activa cuando la selección es una `<table>` o está dentro de una (se sube hasta la tabla).
- Diálogo de guardar con filtro `csv`, nombre propuesto `<página>-tabla.csv` junto a la página.
- Una fila por `<tr>` de la tabla (de `thead`, `tbody`, `tfoot` en orden del documento, sin las de
  tablas anidadas); una columna por celda (`th`/`td`), con su texto (el de todos sus descendientes,
  espacios colapsados). `colspan`/`rowspan` no se expanden.
- Escritura: UTF-8 **con BOM** (para que Excel lea los acentos), separador `,`, fin de línea `\r\n`,
  comillas en los campos que tienen `,`, `"`, saltos de línea o espacios al principio o al final.
- Si el archivo elegido existe, se guarda antes su original (`backups::keep_original`); si eso
  falla, no se escribe.

### 4. Externalizar JavaScript

- Orden **Edición → Externalizar JavaScript…**, activa cuando la selección es un `<script>` sin
  `src` y con texto.
- Diálogo de guardar dentro de la carpeta del sitio, nombre propuesto `js/<nombre de la página>.js`
  (la carpeta `js` se crea al guardar si no existe). Un destino fuera del sitio se rechaza con un
  aviso (el `src` tiene que poder ser relativo).
- El texto del script pasa a ese archivo, que se abre como **pestaña sin guardar** (como una hoja
  editada desde Estilos); si el archivo ya existe, su contenido se sustituye en la pestaña (y al
  guardar se hace la copia de su original, como cualquier pestaña).
- El `<script>` de la página se queda en su sitio con `src="<ruta relativa a la página>"` y sin
  texto; sus demás atributos (`type`, `defer`…) se conservan.
- Ctrl+S escribe la página y la pestaña; Ctrl+Z deshace el cambio de la página (la pestaña es otro
  paso de deshacer, como en Estilos).
- Sin carpeta de sitio (documento nunca guardado): no se puede; se avisa de que primero hay que
  guardar la página.

## No objetivos

- Servir la página desde Temiktli (un servidor local) o mostrar en el navegador cambios sin guardar.
- Elegir el navegador; recargar sola una vista previa ya abierta.
- Editar tablas (añadir o quitar filas y columnas), o insertar una tabla vacía de N×M.
- Leer CSV en codificaciones que no sean UTF-8; exportar con `;`.
- Externalizar `<style>` a una hoja (Zahualli no lo tiene en la lista) o varios scripts a la vez.

## Antiobjetivos (sería un fallo aunque «funcione»)

- Abrir en el navegador algo distinto de lo que se acaba de guardar, o abrirlo cuando el guardado
  falló.
- Sobrescribir un archivo existente (un `.csv` exportado, un `.js` externalizado) sin copia de su
  original.
- Que un CSV con comillas, separadores o saltos de línea dentro de un campo produzca celdas
  partidas, o que su texto entre como HTML.
- Que Propiedades de página toque reglas que no son la suya (otra regla `body` dentro de un
  `@media`, o reglas con selectores como `body.home`).
- Perder el código del script: tras externalizar, el texto está en la pestaña antes de quitarse de
  la página.

## Enfoques

- **Vista previa** — guardar y abrir el archivo (elegido por el usuario) frente a servir el sitio en
  un puerto local con la página en memoria (más trabajo, un servidor más) o abrir lo del disco sin
  guardar (no enseña lo último).
- **Propiedades** — reglas en la hoja enlazada (elegido por el usuario) frente a un `<style>` de la
  página (solo esa página) o `style=` en `<body>` (no colorea enlaces).
- **CSV al insertar** — fragmento HTML por el camino de los snippets (elegido) frente a construir el
  árbol con `InsertElement` (no existe un comando que cree una tabla con contenido).
- **Externalizar** — pestaña sin guardar (elegido: la convención de las plantillas y de Reemplazar
  en el sitio, y se deshace) frente a escribir el `.js` al momento (no se deshace).

## Restricciones

- Sin dependencias nuevas de crates (no `csv`, no `open`/`webbrowser`).
- Textos nuevos de interfaz en los siete idiomas (`add_keys.py`).
- Las pruebas de Rust sobre lógica pura (leer y escribir CSV, construir la tabla, elegir la regla,
  la ruta relativa del `src`) viven en el core o en módulos del shell sin ventanas.
- La e2e no puede contestar diálogos nativos sin el escenario «diálogos»: lo que pasa por un
  diálogo se prueba con pruebas de Rust de la lógica y comprobación manual; lo que no (el
  formulario de Propiedades, el estado de las órdenes) entra en la e2e.

## Decisiones tras la comprobación del constructor (llamadas mías)

Un lector nuevo leyó el diseño contra el código; nada de lo que preguntó cambia lo que el usuario
pidió, así que lo decidí yo:

- **Dónde va la tabla del CSV**: donde iría `<table>` con Insertar (`insertion_point("table")`:
  dentro del contenedor seleccionado). Hoy `with_pasted` solo pega *después* de un elemento: hace
  falta en el core una variante que pegue un fragmento en `(padre, índice)` con la misma
  comprobación de elementos.
- **Propiedades solo escribe lo que cambió**: Aplicar toca solo los campos que el usuario modificó.
  Un color de la página que no es `#rrggbb` (`var(--fg)`, `rgb(…)`, `red`) se muestra como texto
  junto al selector y no se reescribe si no se toca. Así abrir y aplicar sin cambios no cambia nada.
- **Con qué se rellena el formulario**: con la regla que se va a editar (la de la hoja de destino,
  fuera de toda regla `@…`), no con la cascada; un mensaje nuevo pide esos valores al abrirlo.
- **Selector exacto**: `body` y `a` comparados sin espacios ni mayúsculas, fuera de cualquier
  `@media`/`@supports`/`@layer`/`@container`.
- **Si la primera hoja enlazada no sirve**: se saltan las externas (`http…`) y las que no son `.css`
  del sitio; se usa la primera hoja local. Si esa no se puede cargar (no existe, no es UTF-8), se
  avisa y no se escribe nada (no se cae en silencio al `<style>`). Con varios `<style>` y ninguna
  hoja, el primero.
- **Pasos de deshacer**: Propiedades es un paso del documento (título) más, como mucho, un paso de
  la hoja (todas las declaraciones juntas). Externalizar cambia `src` y vacía el texto en un solo
  paso.
- **El `.js` nuevo**: hoy una pestaña solo se abre sobre un archivo que existe. Se añade una pestaña
  para un archivo nuevo (texto guardado vacío, sucia desde el principio) y guardar una pestaña crea
  las carpetas que falten.
- **El `<title>` nuevo** se crea con el texto del formulario, no con el texto provisional de
  Insertar.
- **El aviso de la vista previa** se añade detrás del del guardado («… · abierta en el navegador»),
  para no tapar sus avisos (copia al lado, ⚠ reformateado). Si una pestaña falla al guardar, el
  guardado devuelve `false` y no se abre nada: se queda así.
- **Plantillas `.dwt`**: la vista previa se desactiva (el sistema no las abre con un navegador).
- **Páginas hechas con plantilla**: si el `<title>`, el `<head>` o el `<script>` están fuera de una
  región editable, el cambio se rechaza con el aviso de siempre.
- **Scripts grandes**: Externalizar se activa según el nodo (un `<script>` sin `src` con texto), no
  según el texto que el panel recibe (que puede venir recortado).
- **F12 en compilaciones de depuración**: el visor web puede abrir sus herramientas con F12; cada vista
  la captura y cancela. Si en depuración aún así se abren, no importa (la versión publicada no las
  tiene).
- **Error al abrir**: solo se puede informar de que no se pudo lanzar el programa; si el sistema
  no tiene navegador para `.html`, lo dice el propio sistema.
- **PHP**: un `.php` es una pestaña de texto, no un documento: la vista previa no le aplica (se quita
  del no objetivo).

## Lo que queda al constructor

- Los nombres de los mensajes nuevos de `FromWebview` y de las claves de i18n.
- El módulo de CSV (core o shell) y el de la ruta relativa (reutilizar `relink` si sirve).
- La lista exacta de pilas de fuentes.
- Cómo se activa o desactiva cada orden en el menú (`refreshCommands` ya lo hace con el estado).
