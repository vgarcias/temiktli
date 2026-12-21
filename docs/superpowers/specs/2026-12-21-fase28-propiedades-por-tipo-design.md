# Fase 28 — Propiedades con campos por tipo de elemento, Formato y «+ Fila»

Diseño aprobado por el usuario el 2026-12-21 (opción B). Cuarta de las mejoras opcionales de la
paridad con Zahualli (`docs/fusion-paridad.md`, fila «Propiedades / atributos»: «➕ campos por tipo
(opcional)»).

## Por qué
En Temiktli, la sección Propiedades del panel (`crates/temiktli-shell/assets/panel.html`,
`buildProps`) solo lista los atributos que el elemento ya tiene y una fila para añadir otro a mano:
para poner `target` a un enlace o `required` a un campo hay que saber el nombre del atributo.
Zahualli (`D:\crafts\Zahualli\app\src\ui_panels.rs`, `properties`, líneas 991-1250) muestra campos
según el tipo de elemento aunque el atributo no exista, con listas y casillas, y además cambia el
formato de un bloque (`p` ↔ `h1`…`h6` ↔ `pre`) y añade filas a una tabla. El objetivo es esa
paridad: editar los atributos habituales sin saber sus nombres.

## Metas
1. **Campos por tipo**, en Propiedades, entre la ruta del elemento y la lista de atributos:

   | Elemento | Campos (atributo: control) |
   |---|---|
   | `a` | `href`: texto con sugerencias de archivos del sitio · `target`: lista (`""`, `_blank`, `_self`, `_parent`, `_top`) · `title`: texto |
   | `img` | `src`: texto con sugerencias de imágenes del sitio · `alt`, `width`, `height`, `title`: texto |
   | `input`, `button`, `textarea`, `select` | `name`: texto · `type` (solo `input`): lista de 22 tipos (`text`, `email`, `password`, `url`, `tel`, `search`, `number`, `range`, `color`, `date`, `time`, `datetime-local`, `month`, `week`, `checkbox`, `radio`, `file`, `hidden`, `submit`, `reset`, `button`, `image`) · `value`, `placeholder`: texto · `required`, `disabled`: casillas |
   | `form` | `action`: texto con sugerencias de archivos · `method`: lista (`get`, `post`) |
   | `table` | `width`, `border`, `cellpadding`, `cellspacing`: texto · botón «+ Fila» |
   | `tr` | botón «+ Fila» |
   | `td`, `th` | `width`, `colspan`, `rowspan`, `bgcolor`: texto · botón «+ Fila» |
   | `video`, `audio` | `src` con sugerencias de archivos · `controls`, `autoplay`, `loop`, `muted`: casillas · `width`, `height`: texto |
   | `source`, `embed` | `src` con sugerencias · `width`, `height`: texto (y las casillas no) |
   | `iframe` | `src` con sugerencias · `width`, `height`: texto |
   | `link` | `href` con sugerencias de archivos |
   | `script` | `src` con sugerencias de archivos |
   | `meta` | `name`, `content`: texto |
   | cualquier otro | `title`, `style`: texto |

   En todos, además, `id` y `class` (ver meta 3), como en la cabecera de Zahualli.
2. **Escritura:** cada campo manda el `SetAttr` de hoy (`commitAttr`): un texto vacío quita el
   atributo (salvo `alt`, como ya hace `commitAttr`); una lista con `""` o con el valor por defecto
   del navegador sin atributo escrito (`type` = `text`, `method` = `get`) no escribe nada; una casilla
   marcada escribe el atributo booleano sin valor (`required=""`, como `SetAttr` con `""`) y
   desmarcada lo quita. El bloqueo de plantillas, deshacer y el aviso en la barra son los de `SetAttr`.
3. **Clases:** el campo `class` tiene sugerencias con las clases de la página (atributos `class` del
   documento) y las de sus hojas (`<style>` y `.css` enlazadas: selectores `.nombre`). Elegir una
   sugerencia la añade a las que ya hay o, si ya estaba, la quita (como el desplegable de Zahualli).
   Rust manda la lista en el estado del panel, ordenada y sin repetir.
4. **Sugerencias de archivos:** los campos de enlace y origen sugieren las rutas de los archivos del
   sitio relativas a la carpeta de la página (las de `FileEntry.path`, que ya lo son); los de `img`,
   solo imágenes (las extensiones que el panel Recursos trata como imágenes). Es una lista de
   sugerencias (`<datalist>`), no un diálogo: se puede escribir cualquier otra cosa.
5. **La lista de atributos** de debajo no repite los atributos que ya tienen campo arriba.
6. **Formato** (solo para `p`, `h1`…`h6`, `pre`): lista que cambia la etiqueta. Conserva los
   atributos, el contenido y el texto del código tal cual (solo cambian los dos nombres de etiqueta);
   es un paso de deshacer («Formato: p → h2»); el elemento sigue seleccionado.
   Núcleo: `Document::with_retagged(&self, html: &str, target: NodeId, tag: &str) -> Result<String, String>`
   en `source.rs`, que rechaza (con mensaje traducido) una etiqueta de origen o destino fuera de esa
   lista, un elemento sin etiqueta de cierre localizable y un resultado que no reparsee con los
   mismos elementos (p. ej. `pre` → `p` con un `<div>` dentro), igual que `with_wrapped`.
7. **«+ Fila»** (en `table`, `tr`, `td`, `th`): añade una fila vacía detrás de la fila de
   referencia: la fila seleccionada o la de la celda seleccionada; con la tabla seleccionada, la
   última fila de su último cuerpo (`tbody`, o la tabla si no tiene). Tantas celdas `<td></td>` como
   columnas ocupa la fila de referencia (sumando `colspan`). Si la referencia está en un `thead`, la
   fila nueva va al principio del primer `tbody` (o detrás del `thead` si no hay) y con `td`. Lleva
   la sangría de la línea de la fila de referencia; una tabla escrita en una sola línea recibe la
   fila en la misma línea. Es un paso de deshacer («Añadir fila»); queda seleccionada la fila nueva.
   Núcleo: `Document::with_row_added(&self, html: &str, target: NodeId) -> Result<(String, Vec<usize>), String>`
   en `source.rs`: el HTML nuevo y la clave estructural de la fila nueva (para `restore_selection`).
   Rechaza una tabla sin filas y un resultado que no reparsee como se espera.
8. **Mensajes nuevos** (`FromWebview`): `Retag { id: NodeId, tag: String }` y `AddRow { id: NodeId }`.
   El shell los aplica como `tree_action` aplica `wrap`: `server_refuses` primero, luego
   `replace_from_tree(core_result, StepName, key)`; el bloqueo de plantillas es el de
   `ReplaceDocument` (cambios fuera de las regiones se rechazan).
9. **Páginas de servidor** (`doc.is_server()`): Formato y «+ Fila» no se muestran (como Envolver,
   que `server_refuses` rechaza); los campos sí, porque `SetAttr` ya funciona en ellas.
10. **Textos** en los 7 idiomas (`locales/*.json`): etiquetas de los campos, las opciones con nombre
    (Formato: «Párrafo», «Encabezado 1»…«Encabezado 6», «Preformateado»; destino «(ninguno)»), los
    pasos de deshacer y los mensajes de rechazo.

## No metas
- Un diálogo nativo para buscar archivos (la lista de sugerencias lo sustituye).
- Botones Negrita, Cursiva y Lista (Temiktli los tiene en Insertar) y «Propiedades de página» (está
  en Archivo).
- Validar valores (un `width` de texto libre se escribe tal cual).
- Formato para otras etiquetas (`div`, `blockquote`…), quitar filas, añadir columnas.

## Anti-metas (sería un fracaso aunque funcione)
- Que un campo reescriba un atributo que el usuario no tocó (p. ej. normalizar `method="POST"` a
  `post` al pintar).
- Que Formato o «+ Fila» cambien el formato del resto del código.
- Que se pierda lo que se está escribiendo en un campo cuando llega un estado nuevo (hoy
  `syncProps` lo evita; los campos nuevos tienen que hacer lo mismo).

## Restricciones
- El panel reconstruye Propiedades solo cuando cambia la firma (`renderProps`, `lastSig`); si no,
  `syncProps` actualiza valores sin quitar el foco. Los campos por tipo entran en ese esquema.
- `SelectionInfo` (`protocol.rs`) ya trae `tag` y `attrs`; las clases van en el estado del panel,
  no en `SelectionInfo` (son de la página, no del elemento).
- Las pruebas de claves de idioma exigen las mismas claves en los 7 idiomas y que toda clave usada
  en los webviews exista.

## Enfoques
- **Elegido:** reescritura del código fuente en el núcleo (`with_retagged`, `with_row_added`) y
  `replace_from_tree` en el shell, como Envolver y Quitar etiqueta: conserva el formato y hereda
  deshacer, selección y bloqueo de plantillas.
- Descartado: reconstruir el elemento desde el árbol (pierde el formato del código, contra la
  regla del proyecto de cambiar solo lo editado).
- Descartado: cortar y pegar texto como Zahualli (`replace_range` sin validar): no comprueba el
  anidado ni el reparseo.
- Alcance (decisión del usuario): B = campos por tipo + clases + Formato + «+ Fila», frente a A
  (sin Formato ni «+ Fila»).

## Decisiones de detalle (tomadas por Claude tras la revisión del constructor; el usuario puede corregirlas)

1. **Cierres opcionales.** Formato exige las dos etiquetas en el código: un `<p>` sin `</p>` se
   rechaza con un mensaje propio («añade `</p>` en el código para cambiar su formato»), porque
   cambiarlo podría mover dónde acaba. «+ Fila» también exige `</tr>` en la fila de referencia; la
   fila nueva se escribe siempre con `</tr>` y `</td>`.
2. **Control de clases.** Un campo de texto `class` (escritura libre, como hoy) y al lado un
   desplegable «Clases…» (`<select>`) con las clases conocidas, cada una marcada si el elemento la
   tiene; elegir una la añade o la quita y vuelve a «Clases…». Clase de una hoja = cada `.nombre` que
   aparezca en un selector, también dentro de `@media` y con pseudoclases (`.a:hover` → `a`,
   `.a.b` → `a` y `b`); las hojas que no se pueden leer no cuentan; solo las de esta página
   (`<style>` y `.css` enlazadas), no las de otras páginas.
3. **Listas con un valor que no está en ellas** (`method="POST"`, `type="TEXT"`): se muestran con una
   opción más, el valor literal, seleccionada; pintar nunca escribe. Elegir una opción escribe ese
   valor tal cual (elegir `get` con `method="post"` escribe `method="get"`), salvo la opción vacía
   «(ninguno)» de `target`, que quita el atributo. Sin atributo, la lista muestra el valor por defecto
   (`text`, `get`, «(ninguno)») sin escribir nada.
4. **«(ninguno)»** es solo la opción vacía de `target`; Formato tiene exactamente sus 8 etiquetas.
5. **Formularios:** `input`: name, type, value, placeholder, required, disabled. `button`: name,
   type (lista `submit`, `reset`, `button`), value, disabled. `textarea`: name, placeholder,
   required, disabled (su texto ya está en «Texto»). `select`: name, required, disabled.
6. **«+ Fila», casos:** la referencia es la fila seleccionada, la de la celda seleccionada o, con la
   tabla seleccionada, la última fila de su último `tbody` (sin contar `thead` ni `tfoot`; si las
   filas están sueltas bajo `<table>` en el código, la última de ellas). Referencia en `tfoot` o en
   `thead`: la fila nueva va al principio del primer `tbody` o, si no lo hay escrito, justo antes del
   `tfoot` o justo después del `thead`, siempre con `td`. Las celdas: tantas como columnas ocupa la
   fila de referencia sumando `colspan`; los `rowspan` de filas anteriores no se descuentan. Una fila
   de referencia solo de `th` dentro de un cuerpo da `td`. `caption` y `colgroup` no cuentan como
   filas. Sangría: la de la línea de la fila de referencia tal cual (tabuladores o espacios); el
   salto de línea, el que usa el documento (`\r\n` si la página lo usa). La clave devuelta es la de
   la fila nueva tal como la crea el parser (con el `tbody` implícito si lo hay).
7. **Mayúsculas:** la etiqueta nueva se escribe en minúsculas si la original lo estaba y en
   mayúsculas si estaba toda en mayúsculas; los atributos no se tocan.
8. **Plantillas:** los campos se pintan igual en un elemento bloqueado; al confirmar, el aviso es el
   de hoy (`SetAttr` rechazado). Formato y «+ Fila» los valida `ReplaceDocument` como Envolver: si
   algo cae fuera de una región editable, se rechaza con su aviso.
9. **`id` y `class`** se muestran siempre, en todos los elementos salvo `html`, `head` y `body`, y
   no se repiten en la lista de debajo aunque estén vacíos. `style` sigue en «cualquier otro» como en
   Zahualli.
10. **Archivos sugeridos:** los que el panel ya recibe en `s.files` (el último listado que llegó);
    sin carpeta (página sin guardar) no hay sugerencias; como mucho 2000 rutas; sin carpetas, solo
    archivos. `img`: imágenes; `video`, `audio`, `source`: vídeo y audio (las extensiones de
    Recursos); los demás: todos.
11. **Repintado:** la firma de `renderProps` añade la etiqueta y los nombres de los campos por tipo;
    los valores se sincronizan por nombre de atributo, no por posición; las listas de clases y de
    archivos se actualizan sin reconstruir (sustituyendo sus `<option>`). Una casilla con el foco
    también se actualiza (no se está escribiendo en ella).
12. **Claves nuevas de mensajes:** `command.cannot_retag`, `command.retag_needs_end_tag`,
    `command.cannot_add_row`, `command.row_needs_end_tag`; pasos `step.retag` (con `from` y `to`) y
    `step.add_row`.
13. **Cuándo se escribe:** como los campos de hoy, en el evento `change` (al salir del campo o con
    Intro); las listas y casillas, al cambiar.

## Para el constructor
- Cómo organizar la tabla de campos en el JS (una tabla de datos por etiqueta es lo natural, con su
  prueba de node).
- El nombre de los pasos de deshacer y de las claves de idioma, siguiendo `step.*` y `command.*`.
- Dónde calcular las clases en Rust (el módulo `css` ya lee las hojas de la página para Estilos).
