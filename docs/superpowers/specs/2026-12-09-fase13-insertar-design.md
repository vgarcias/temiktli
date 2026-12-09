# Fase 13 — Insertar (diseño)

Fecha: 2026-12-09. Segundo grupo de las funciones de Zahualli que faltan (§3.4 de
`docs/fusion-paridad.md`). Orden acordado: Página y tablas (Fase 12, hecha) → **Insertar** →
Paneles → Preferencias.

## Intención

El usuario quiere que Temiktli tenga **todas las funciones de inserción de Zahualli** (y, con
ellas, las de las herramientas clásicas de edición web): un catálogo grande de piezas listas para
insertar y una biblioteca de fragmentos con carpetas, propios incluidos. Hoy Temiktli inserta
etiquetas sueltas (menú Etiquetas y sección Insertar del panel) y cinco fragmentos HTML de serie,
siempre en el árbol de la página; no puede insertar CSS, JavaScript o PHP en el cursor del código.

Origen: `D:\crafts\Zahualli\app\src\data.rs` (`INSERT`: 127 elementos en 7 categorías;
`SNIPPETS`: 64 fragmentos en 9 carpetas; `SNIPPET_FOLDERS`), `app.rs:667-710` (`insert_code`,
envolver), `ui_panels.rs:351-545` (panel de fragmentos, panel Insertar, favoritos),
`ui_dialogs.rs:664-725` (diálogo Nuevo/Editar fragmento), `settings.rs:15` (`UserSnippet`). El
**contenido** se trae de ahí reescrito (textos traducidos, sin nombres de productos); el
**comportamiento** se diseña aquí sobre lo que ya tiene Temiktli.

## Enfoques considerados

1. **Según dónde estés** — *elegido por el usuario.* En la vista de código, todo se inserta como
   texto en el cursor de la pestaña activa (como Zahualli); en el lienzo, las piezas HTML van al
   árbol (como hoy en Temiktli) y las demás se desactivan. Conserva la inserción visual y gana la de
   código. Coste: dos caminos que probar.
2. **Siempre en el código.** Lo más fiel a Zahualli y lo más simple; pierde insertar donde está la
   selección del lienzo.
3. **Solo HTML, en el árbol.** Lo más barato; deja fuera unos 40 fragmentos (CSS, JS, PHP,
   preprocesador), contra el objetivo de tenerlo todo.

Dónde se ve, **elegido por el usuario**: el catálogo en la sección **Insertar del panel** con
selector de categoría y Favoritos; los fragmentos en el **menú Fragmentos**, con carpetas. (Se
descartó «solo menús», sin sitio cómodo para favoritos, y «panel y menús a la vez», el doble de
superficie.)

## Objetivos

### 1. Piezas: el modelo común

Catálogo y fragmentos son lo mismo por dentro: una **pieza** con

- `id` fijo (no traducido; p. ej. `form.email`, `snip.css.fixed_footer`),
- nombre y descripción traducidos,
- `before` y `after` (texto); `after` vacío = pieza de bloque, no vacío = pieza que **envuelve**,
- marcadores dentro del texto: `|` = dónde queda el cursor, `{sel}` = lo seleccionado,
  `{date}` = la fecha de hoy,
- **tipo**: `html` (se puede insertar en el árbol) o `code` (solo en el cursor del código: CSS, JS,
  PHP, preprocesador, entidades sueltas que no son elementos… ver §5).

Las piezas del catálogo de Zahualli usan `{sel}` dentro de `code`; al portarlas se parten en
`before` / `after` por `{sel}` (sin `{sel}` → bloque). Los fragmentos de Zahualli ya traen
`before`/`after`.

Un `|` o `{…}` literal dentro del contenido no puede chocar: el texto de serie se escribe sin ellos
fuera de los marcadores; los fragmentos del usuario **no** interpretan `|` (lo que escribe es lo
que se inserta; el cursor queda al final, o detrás de `{sel}` en los que envuelven). Así se evita el
fallo de Zahualli que convertía `¦` en `|` (§3.6 de la paridad).

### 2. Insertar en la vista de código

- La pieza se inserta en el cursor de la **pestaña activa** (documento, `.css`, `.js`, `.php`…),
  con el mecanismo de Emmet: Rust manda a la vista de código el texto ya resuelto y esta lo escribe
  con `insert()` (`code.html:358`), así que es **un paso del deshacer nativo** y luego viaja por el
  `flush` normal (`SetSource` / `SetFileText`).
- Con texto seleccionado: `before + selección + after`. Sin selección: `before + after`.
- El cursor queda en el `|` si lo hay; si no, al final de lo insertado (en las que envuelven, tras
  `after`).
- Todas las piezas se pueden insertar en cualquier pestaña (como Zahualli): un fragmento CSS en un
  `.html` puede ir dentro de un `<style>`.

### 3. Insertar en el lienzo

- Solo piezas `html`. Las `code` aparecen **desactivadas** con un título que explica que se
  insertan desde la vista de código.
- Sin envolver: como los fragmentos de hoy, detrás del elemento seleccionado (o al final del
  `<body>`) con `paste_fragment` / `with_pasted`. Los marcadores `|` se quitan; `{date}` se
  resuelve.
- Envolviendo, con un elemento seleccionado: `before + <html exterior del elemento> + after`
  sustituye al elemento, en un paso del deshacer del documento. Si el resultado no se puede poner
  ahí (anidado no válido: el guardado reorganizaría la página) se avisa y no se toca nada. Sin
  elemento seleccionado, la pieza envolvente se inserta vacía (`before + after`).
- Las piezas que van en `<head>` (metas, `<link>` de favicon…) se insertan en el `<head>` aunque
  la selección esté en el cuerpo. (Zahualli solo daba la pista «Goes in <head>».)

### 4. «Dónde estás»

Cuenta la última vista que tuvo el foco entre **lienzo** y **código** (con el arreglo
Lienzo+código las dos están a la vista). En «Solo código» siempre es el código; en «Solo lienzo»,
el lienzo. El panel y los menús no cambian «dónde estás». Las piezas `code` se activan o
desactivan según esto.

### 5. El catálogo (panel Insertar)

La sección **Insertar** del panel gana un **selector de categoría** encima de la rejilla:

| Categoría | Contenido |
|---|---|
| **Comunes** (por defecto) | La rejilla actual de 8 + 16 etiquetas, sin cambios (sigue usando `Insert { tag }` y el anidado válido). |
| **HTML** | Los 48 elementos de Zahualli: bloques, encabezados, tabla, figura, listas, enlace, metas, script, vídeo, audio, canvas, embed, imagen de sustitución, iframe, regla, fecha, y los caracteres especiales (`&nbsp;`, comillas, rayas, monedas, ©, ®, ™). |
| **Formulario** | Los 29 controles, cada uno con su `<label>` cuando Zahualli lo trae. |
| **Plantillas** | Región editable (usa la orden que ya existe, **Edición → Región editable…**), opcional, repetible, editable opcional y tabla repetible. Las cuatro últimas solo insertan el marcado: Temiktli no tiene lógica para ellas (§1 de la paridad, igual que Zahualli). |
| **Rejilla** | Los 20 componentes de la biblioteca de rejilla responsiva (contenedor, fila, barra de navegación, tarjeta, alerta…). |
| **Widgets móviles** | Los 6 de la biblioteca de widgets para móviles. |
| **Widgets de interfaz** | Los 8 de la biblioteca de widgets de interfaz. |
| **PHP** | Las 11 piezas (variables, include, require, bloque, echo, if/else…). Todas `code`. |
| **Favoritos** | Las piezas marcadas con la estrella, de cualquier categoría. Vacía: una línea que explica cómo añadir. |

- Cada pieza es un botón de la rejilla con su nombre; el título dice la descripción (o la pista
  de Zahualli, p. ej. «Va en el `<head>`»). Una estrella en cada botón marca y desmarca favorito.
- Las etiquetas de **Comunes** también se pueden marcar: su id es `tag.<etiqueta>` (p. ej.
  `tag.div`); en Favoritos se insertan igual que en Comunes (`Insert { tag }`).
- La categoría elegida y los favoritos se guardan en `config.json` (`insert_category`,
  `favorites: Vec<String>` de ids). Un id que ya no existe se ignora al leer.
- Los nombres de las bibliotecas de terceros **no aparecen** en ningún texto (regla del proyecto):
  «Rejilla», «Widgets móviles», «Widgets de interfaz». Las clases y atributos que esas bibliotecas
  esperan (`class="row"`, `data-role="page"`) sí se conservan: son el contenido.
- Las piezas de esas bibliotecas no enlazan la biblioteca: funcionan si la página ya la carga
  (como en Zahualli).
- Las que en Zahualli tienen atajo (Ctrl+1…6, Ctrl+Alt+T/I, Ctrl+Shift+L) **no** traen atajos en
  esta fase: los atajos de teclado son del grupo Preferencias.

### 6. Los fragmentos (menú Fragmentos)

- **Carpetas**: las 9 de Zahualli con nombres genéricos (HTML, CSS, Efectos CSS, Animaciones y
  transiciones, JavaScript, PHP, Preprocesador, Diseño adaptable, Rejilla) más **Temiktli** con los
  5 de serie actuales, y las carpetas del usuario. Cada carpeta es un submenú (`wireSubmenus`).
- **Filtro** arriba del menú: escribe y la lista se aplana a las coincidencias de nombre o
  descripción, con su carpeta al lado.
- **Vista previa**: al pasar por un fragmento (o enfocarlo con el teclado) se ve su código
  (`before` + `after`, recortado) y su descripción en un recuadro del menú.
- Clic inserta, según «dónde estás» (§2–§4). Las piezas `code` desactivadas en el lienzo, como en
  el panel.
- **Fragmentos propios**, con el editor de Zahualli dentro del menú (como el formulario de
  Propiedades, sin ventana aparte):
  - campos: nombre, descripción, carpeta (lista de las existentes o una nueva; vacía = «Mis
    fragmentos»), tipo **Insertar** / **Envolver la selección**, código (o «antes» y «después»);
  - **Nuevo fragmento** abre el editor con la selección actual como código (la del código si estás
    en el código; el HTML exterior del elemento si estás en el lienzo);
  - **Guardar la selección como fragmento** (lo de hoy) sigue, como atajo de «Nuevo» con solo el
    nombre;
  - **Editar** y **Borrar** (con la confirmación de dos pulsaciones de hoy) en cada fragmento
    propio;
  - un fragmento propio es `html` si su texto parsea como fragmento con elementos
    (`fragment_elements > 0`) y `code` si no.
- `snippets.json` gana campos opcionales (`description`, `folder`, `after`); `html` se mantiene
  como nombre del campo de `before` para que los archivos de hoy se lean igual (`#[serde(default)]`).
  Límites de hoy (200 fragmentos, 100 KB, 60 caracteres de nombre) también para descripción
  (200 caracteres) y carpeta (60).

### 7. Textos

- Nombres, descripciones, carpetas y categorías en los 7 idiomas (`add_keys.py`).
- El **texto visible** de las piezas HTML (p. ej. «Título de la tarjeta», «Opción 1», «Inicio»)
  también se traduce, como los 5 fragmentos de serie de hoy (bloque `content`). El **código** (CSS,
  JS, PHP, nombres de clases, `id`, `name`) no se traduce; sus comentarios, si los hay, sí.
- El párrafo de texto de relleno (*lorem ipsum*) se queda en latín en todos los idiomas.
- `{date}` se resuelve con la fecha local en el formato corto del idioma activo.
- Las URL de ejemplo de las piezas usan `example.com`, reservado para ejemplos (como Zahualli).

## No objetivos

- Lógica de regiones opcionales y repetibles (insertar el marcado sí).
- Enlazar automáticamente las bibliotecas de terceros que piden algunas piezas.
- Atajos de teclado configurables (grupo Preferencias).
- Paquetes de idioma externos para las piezas (grupo Preferencias).
- Arrastrar piezas del panel al lienzo.
- Fragmentos por sitio (siguen siendo del usuario, en la carpeta de datos).

## Anti-objetivos (sería un fracaso aunque funcionara)

- Que una pieza insertada en el lienzo haga que el guardado reorganice la página (pase de
  `Preserved` a reformateado) o pierda el guardado fiel.
- Que insertar en el código se salte el deshacer o deje el código y el documento desincronizados.
- Que un `snippets.json` de hoy deje de leerse o pierda fragmentos.
- Nombres de productos de terceros en cualquier texto de la interfaz.
- Que los favoritos se pierdan al cambiar de idioma.

## Restricciones

- Sin crates nuevos sin consultar (sin `regex`).
- Textos nuevos en los 7 `locales/*.json` con `add_keys.py`; las claves que use `popup.html` /
  `panel.html` escritas enteras (la prueba `webview_keys_exist_in_english`).
- Commits pequeños en `main`; TDD (rojo → verde) en lo que tenga lógica.
- e2e en Windows con Playwright: escenarios nuevos propios, sin tocar las cuentas de los demás.

## Pruebas que se esperan

- Cada pieza `html` de serie (catálogo y fragmentos) se inserta en el árbol de una página de
  prueba y el resultado se guarda en modo `Preserved`. **No** se les exige pasar la revisión de
  accesibilidad (muchas llevan `src=""` o `href="#"` a propósito); sí a los 5 de serie de hoy, como
  ya se prueba.
- Ids únicos; cada nombre, descripción y carpeta existe en los 7 idiomas; ningún texto contiene
  los nombres de las bibliotecas de terceros (lista fija en la prueba).
- La resolución de marcadores (`|`, `{sel}`, `{date}`, partir por `{sel}`) como función pura.
- Lectura de un `snippets.json` antiguo y de uno nuevo; favoritos con un id desconocido.
- e2e: insertar una pieza `code` en una pestaña `.css` en el cursor y deshacer; envolver una
  selección de texto en el código; envolver un elemento en el lienzo; pieza `code` desactivada en
  el lienzo; favorito que sobrevive al reinicio; crear, editar y borrar un fragmento propio con
  carpeta.

## Qué queda al constructor

- La forma exacta de la rejilla con estrella y del selector de categoría (lista desplegable o
  pestañas), dentro del estilo del panel.
- Dónde viven las piezas en el código (un módulo `pieces.rs` en el shell o datos en el core) y si
  el catálogo se manda a las WebViews como JSON incrustado (como `/*TAGS_JSON*/`) o por mensaje.
- El tamaño del recorte de la vista previa.
- Qué piezas del catálogo HTML son `head` (metas, viewport, favicon) — lista cerrada en el código.
- Cómo se informa a Rust del foco de cada vista para «dónde estás».
