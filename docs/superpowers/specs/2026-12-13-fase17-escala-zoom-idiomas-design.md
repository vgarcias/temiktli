# Fase 17: escala, zoom del lienzo, orden de la vista dividida, idiomas como archivo y barra de título

## Por qué

La Fase 16 llevó a Preferencias las opciones de Zahualli que Temiktli ya tenía o casi tenía, y
dejó para esta fase las que hay que construir desde cero (spec de la Fase 16, líneas 18-20 y 232).
El objetivo es el mismo: que quien venga de Zahualli encuentre sus opciones. Se añade una cosa que
quedó pendiente en la revisión final de la Fase 16: con el tema forzado, la barra de título del
sistema no lo sigue.

## Objetivos

1. **Escala de la interfaz.** Agranda o achica toda la interfaz propia de Temiktli.
2. **Zoom del lienzo.** Acerca o aleja la página que se edita, sin tocarla.
3. **Código primero.** Elige si en la vista dividida va primero (arriba o a la izquierda) el lienzo
   o el código.
4. **Idiomas como archivo.** Añade idiomas nuevos, o corrige o completa uno de los 7 incluidos,
   con archivos JSON en una carpeta de datos.
5. **Barra de título.** Sigue al tema de la aplicación.

## No objetivos

- No se cambian los 7 idiomas incluidos ni su formato.
- No hay editor de traducciones dentro de Temiktli: se traduce el archivo con cualquier editor de
  texto (o con el propio Temiktli).
- No se descargan idiomas de internet.
- El zoom no es una vista previa de dispositivos (anchos de móvil o tableta): eso sería otra fase.

## Lo que sería un fracaso aunque funcione

- Con los valores de serie, algo se ve o se comporta distinto que hoy.
- El zoom cambia el HTML o el CSS de la página del usuario.
- Un archivo de idioma roto impide arrancar o deja la interfaz con claves `[menu.x]` a la vista.
- Con la escala al 160 % un texto de la barra, del panel o de los menús queda cortado o un control
  queda fuera de su zona.

## Restricciones

- Sin crates nuevos. wry 0.57 ya ofrece el zoom por webview (`WebView::zoom`) y tao 0.37 el tema de
  la ventana (`Window::set_theme`).
- Las preferencias nuevas viven en `Prefs` (núcleo), se leen con la misma tolerancia campo a campo
  (`from_value`) y se guardan y reparten como las de la Fase 16 (`set_prefs` → `save_prefs` →
  `push_prefs`).
- Textos nuevos en los 7 idiomas. Ningún texto nombra productos de terceros.
- El JS y los `<script>` de los assets no llevan el inicio de comentario HTML ni el cierre de script.
- Todo funciona con el teclado.

## Enfoques

Hay un solo camino sensato para cada parte; los descartados no encajan:

- **Escala y zoom con el zoom propio de cada webview** (`WebView::zoom`). Descartados:
  - aplicar `zoom` o `transform` de CSS a la página del usuario: la tocaría y rompería el mapeo de
    coordenadas del editor;
  - reescalar cada hoja de estilos de la interfaz con una variable: habría que tocar cada medida
    de cinco vistas y el resultado sería peor que el zoom nativo.
- **Idiomas como archivos con el mismo formato que los incluidos** (`locales/*.json`, claves con
  puntos, `$meta.language` y `$meta.name`). Descartado el formato de Zahualli (`{name, code,
  strings}` con frases en inglés como clave): Temiktli usa claves, y un solo formato permite copiar
  un idioma incluido como punto de partida.

## Las opciones

| Opción | Dónde | Valores | De serie |
|---|---|---|---|
| Escala de la interfaz | Preferencias → General | 80–160 %, pasos de 10 | 100 % |
| Zoom del lienzo | Preferencias → Vista, Vista → Zoom, teclado, rueda | 50–150 %, pasos de 10 | 100 % |
| Código primero | Preferencias → Vista y Vista → Código primero (casilla) | sí / no | no |
| Idioma | Preferencias → General (el selector de la Fase 16) | incluidos + archivos | como hoy |

Campos nuevos de `Prefs` (nombres propuestos): `ui_scale: u16` (porcentaje), `canvas_zoom: u16`
(porcentaje), `code_first: bool`. Fuera de rango se lleva al límite; un valor que no es número se
queda en el de serie.

### Qué vista recibe cada factor (lista cerrada)

- **Escala:** barra (con la barra de estado), panel, vista de código, menú emergente (`popup`, los
  menús desplegables de la barra y la pantalla de inicio) y ventana Preferencias.
- **Zoom:** solo el webview del lienzo. Lo que dibuja `editor-inject.js` dentro de él (recuadro,
  guías de soltar, fantasma de arrastre) sigue al zoom sin más.
- Hoy el zoom nativo de los webviews (Ctrl + rueda del navegador) está apagado (wry no lo activa) y
  sigue apagado: el único zoom es el de Temiktli.

### 1. Escala de la interfaz

- Se aplica con `WebView::zoom(escala)` a las vistas de la lista de arriba. El lienzo no: tiene su
  propio zoom.
- El tamaño mínimo de la ventana principal (hoy 760 × 480) y el de Preferencias (hoy 560 × 400)
  crecen con la escala. *(Decisión del diseño: es lo que garantiza que nada quede fuera de su zona;
  el panel no se estrecha.)*
- El mínimo se recorta a la pantalla: es `min(base × escala, pantalla − marco de la ventana)`. En
  pantallas pequeñas la garantía del 160 % cede ante la pantalla. *(Decisión al construir, Tarea 3.)*
- Las medidas que Rust fija en píxeles lógicos para esas vistas se multiplican por la escala: el
  alto de la barra, el ancho del panel lateral (`PANEL_WIDTH_LOGICAL`), el tamaño y la posición del
  menú emergente (`popup_px`), y todo lo que dependa de ellos en `boxes`, `fraction_at` y el
  divisor. La barra de estado, si su alto lo fija Rust, también.
- Se aplica al momento, sin reiniciar. La ventana Preferencias también cambia de tamaño mínimo en
  proporción.
- Con la escala al 160 % en la ventana mínima de hoy, ningún control queda fuera de su zona (lo
  comprueba un e2e).

### 2. Zoom del lienzo

- Se aplica con `WebView::zoom(zoom)` solo al lienzo. Es el zoom de un navegador: el HTML y el CSS
  del usuario no cambian; sus reglas `@media` ven el ancho dividido por el zoom. *(Con un ancho de
  prueba —375, 768, 1024— el marco del lienzo mide ancho × escala × zoom, recortado al espacio
  disponible, y la página sigue viendo el ancho anunciado; el zoom solo agranda o achica el marco.)*
- Atajos: Ctrl + `+` (y Ctrl + `=`), Ctrl + `-` y Ctrl + `0` (vuelve al 100 %) acercan o alejan el
  lienzo desde cualquier vista, como Ctrl + , abre Preferencias desde cualquiera; hoy ninguna vista
  los usa. Ctrl + rueda, solo sobre el lienzo. Los mismos están en Vista → Zoom (Acercar, Alejar,
  Tamaño real). En la vista de código, Ctrl + rueda no hace nada, como hoy.
  *(Decisión del diseño.)*
- La barra de estado muestra el porcentaje cuando no es 100 %.
- Se recuerda al reiniciar.
- **Coordenadas.** *(Corregido al planificar.)* El lienzo no manda posiciones a Rust: el
  recuadro, las guías y el arrastre viven dentro de su página y siguen al zoom solos, y los
  mensajes de arrastre llevan identificadores de nodo, no píxeles. La única posición que cruza de
  una vista a otra es la `x` con la que la barra abre un menú (`OpenMenu`), y esa depende de la
  escala, no del zoom: `popup_px` la multiplica por la escala. El e2e comprueba que con zoom 150 %
  un clic sobre un elemento lo selecciona a él (el recuadro coincide con el elemento). Se verifica
  en Windows (donde corren los e2e); en Linux, a mano con el AppImage.

### 3. Código primero

- Con la casilla marcada, en «abajo» el código va arriba y el lienzo debajo; en «al lado», el
  código a la izquierda y el lienzo a la derecha. «Solo lienzo» y «solo código» no cambian.
- El divisor sigue guardando la parte del código (`split_below`, `split_side`), así que su tamaño se
  conserva al cambiar el orden.
- El rótulo del divisor («Tamaño de la vista de código») no cambia. El divisor se mueve solo con el
  ratón.
  *(Corregido al construir: el divisor no tiene teclado, ni antes ni ahora; su alternativa con
  teclado son los campos de Preferencias → Vista.)*

### 4. Idiomas como archivo

- **Carpeta:** `languages` dentro de la carpeta de datos de Temiktli (la de `config.json`; en modo
  portátil, la de `data/`). Sin carpeta de datos no hay idiomas externos, y Preferencias lo dice
  junto a los botones.
- **Formato:** el de `crates/temiktli-shell/locales/*.json`: objeto anidado, claves con puntos al
  aplanarlo, `$meta.language` (código) y `$meta.name` (nombre en su lengua). Se acepta UTF-8 con o
  sin BOM.
- **Cuándo se leen:** al arrancar. Elegir un idioma de archivo se aplica al reiniciar, como hoy.
- **Idioma nuevo** (código que no está entre los 7): sus textos; lo que le falte, del inglés.
- **Idioma incluido corregido** (mismo código que uno de los 7): sus textos sustituyen a los de
  serie; lo que le falte, del idioma incluido, y lo que falte a este, del inglés.
- **Listas** (todas las claves cuyo valor es una lista, como `lint.vague_link_words`; `all_lists`
  las une entre idiomas porque miran el contenido de la página): las de los archivos se suman a la
  unión, sea cual sea el idioma activo.
- **Errores:** un archivo que no es JSON, que no tiene `$meta.language`, que tiene un valor que no
  es texto ni lista de textos, o cuyo código no es un código razonable (letras, números y guiones,
  hasta 20) se ignora entero. Dos archivos con el mismo código: gana el primero por orden
  alfabético del nombre de archivo, y el otro se ignora. Al arrancar se da **un solo aviso** en la
  barra de estado que nombra todos los archivos ignorados.
- **El idioma elegido ya no existe** (su archivo se borró o se rompió): se arranca como si no
  hubiera idioma guardado (idioma del sistema, o inglés), sin reescribir la preferencia, y el aviso
  de arranque lo dice. Si el archivo vuelve, el idioma vuelve.
- **El selector de idioma** (Preferencias → General) lista los 7 incluidos y después los de la
  carpeta que añaden un código nuevo. Un idioma incluido corregido sale una sola vez, con el nombre
  de su archivo si lo trae.
- **Botones en Preferencias → General**, junto al selector:
  - «Crear plantilla de idioma…»: pide el nombre del idioma (en su lengua) y su código, y escribe
    `languages/<código>.json` con todas las claves y los textos del idioma activo de la interfaz,
    listo para traducir. No sobrescribe un archivo que exista: lo dice y no hace nada. Después
    ofrece abrir la carpeta.
  - «Abrir carpeta de idiomas»: abre la carpeta en el explorador del sistema (la crea si falta).
- El diálogo de la plantilla es parte de la página de Preferencias (como la confirmación de
  Restablecer), no un diálogo del sistema.

### 5. Barra de título

- `Window::set_theme` en la ventana principal y en la de Preferencias: `None` con «Como el sistema»,
  `Some(Light)` o `Some(Dark)` con el tema forzado. Se aplica al arrancar y en cada cambio.

## Accesibilidad

- El zoom y la escala tienen control con teclado (los controles numéricos de Preferencias y los
  atajos) y no solo con la rueda.
- Los botones nuevos tienen rótulo; el diálogo de la plantilla atrapa el foco, Esc lo cierra y
  vuelve al botón.
- Con la escala al 160 % el orden de Tab no cambia.

## Pruebas

- Núcleo: lectura tolerante de los campos nuevos; carga de idiomas de archivo (nuevo, corrección
  de un incluido, archivo roto, código repetido, BOM, listas); la plantilla lleva todas las claves.
- Shell, funciones puras: `boxes` con la escala y con `code_first` en las 4 disposiciones;
  `popup_px` con la escala.
- e2e (un escenario nuevo o la ampliación de `preferencias`): escala 160 % sin controles fuera de
  su zona; zoom 150 % con Ctrl + `+`, el porcentaje en la barra de estado, un clic que selecciona
  el elemento pulsado y Ctrl + `0`; código primero en «abajo» y «al lado»; un idioma de archivo que aparece
  en el selector y, tras reiniciar, traduce la barra; la plantilla escrita en la carpeta; el tema
  oscuro llega a la barra de título (si se puede leer por CDP o por la API de la ventana; si no,
  prueba unitaria de la elección del tema).
- Con los valores de serie, los e2e existentes pasan sin cambios.

## Lo que queda al constructor

- Los nombres exactos de los campos y las claves de idioma nuevas.
- Dónde exactamente se aplica cada multiplicación por la escala, siempre que se cumpla «ningún
  control fuera de su zona» y que los menús cuelguen de su botón.
- Cómo se abre la carpeta en el explorador del sistema en cada plataforma, sin crates nuevos.
- La documentación: paridad (filas de escala, zoom, orden, idiomas externos), README del e2e y
  README.
