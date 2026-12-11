# Fase 14 — Paneles: DOM e Historial (diseño)

Fecha: 2026-12-11. Tercer grupo de las funciones de Zahualli que faltan (§3.4 de
`docs/fusion-paridad.md`). Orden acordado: Página y tablas (Fase 12) → Insertar (Fase 13) →
**Paneles** → Preferencias.

## Intención

Paridad con Zahualli en los dos paneles que faltan (§1.7 de la paridad): un **árbol DOM** del
documento y un **Historial** del deshacer por el que se puede volver a cualquier paso. Hoy Temiktli
solo tiene las migas de pan de Propiedades y una pila de deshacer sin panel. Regla del proyecto:
ningún texto de la interfaz nombra productos de terceros.

Origen en Zahualli (`D:\crafts\Zahualli\app\src\ui_panels.rs`): árbol `837-941` (clic selecciona;
menú contextual Seleccionar, Duplicar, Envolver con `<div>`, Quitar etiqueta conservando el
contenido, Eliminar; se abre solo hasta la selección), historial `945-987` («● Documento abierto»,
pasos hechos, el actual marcado, pasos rehacibles atenuados; clic = deshacer/rehacer hasta ahí).

## Enfoques considerados

1. **El core genera el árbol y el shell lo envía entero** — *elegido.* Un resumen del documento
   (id, etiqueta, hijos, trozo de texto) viaja al panel tras cada cambio, como ya viaja
   `PanelState`. Simple y nunca se desincroniza; coste: reenviar el árbol entero, trivial en
   páginas normales.
2. **Enviar solo las diferencias.** Más eficiente en páginas enormes, mucho más complejo y propenso
   a desincronizarse. Descartado.
3. **Que el lienzo pase su DOM al panel.** Descartado: el DOM del navegador está corregido y no
   lleva los ids del core, que son los que usan los comandos.

Decisiones del usuario en la conversación:

- **Nombres de los pasos: concretos (A).** Cada operación registra su propio nombre en lugar del
  genérico «Editar código» (se descartaron dejarlos como están y nombrar solo los frecuentes).
- **Acciones del árbol: las de Zahualli y arrastrar para mover (B).** Se descartaron «solo las de
  Zahualli» y «solo seleccionar».

## Objetivos

### 1. Sección DOM del panel

- Nueva sección plegable **DOM** en el panel, con el mismo estilo que las demás (cabecera
  `sec-toggle`, estado plegado recordado como las otras).
- Árbol de los elementos del documento desde `html`, con sangría y triángulo para abrir/cerrar
  cada nodo. Etiqueta de cada elemento: `tag#id.clase` (la primera clase, como las migas; el `id`
  si lo tiene). Los nodos de texto no vacíos se muestran como una línea atenuada con el texto
  recortado (unos 40 caracteres) entre comillas; no se seleccionan.
- Abiertos por defecto los tres primeros niveles; además se abren siempre los antepasados del
  elemento seleccionado, para que se vea, y este se desplaza a la vista si hace falta. Lo que el
  usuario abre o cierra a mano se respeta mientras el nodo exista.
- `script`, `style` y `title` se muestran sin hijos (como Zahualli).
- **Clic** en un elemento = seleccionarlo (lienzo, Propiedades y Estilos, como un clic en las
  migas). El seleccionado se resalta.
- **Menú contextual** (clic derecho o tecla de menú / Mayús+F10): Seleccionar, Duplicar, Envolver
  con `<div>`, Quitar etiqueta (conservar el contenido), Eliminar. Las que no aplican (p. ej.
  Eliminar o Quitar etiqueta en `html`, `head`, `body`) aparecen desactivadas.
- **Arrastrar** un elemento sobre otro para moverlo antes, después o dentro, con la misma regla de
  anidado válido que el lienzo (`DragOver` → `DropState`, `MoveElement`): durante el arrastre se ve
  dónde caería y si se permite; soltar donde no se permite no hace nada y lo explica.
- Teclado: el árbol es accesible (`role="tree"` / `treeitem`, flechas arriba/abajo para moverse,
  derecha/izquierda para abrir/cerrar, Intro para seleccionar).
- Sin documento HTML abierto: una línea que lo explica.
- El árbol solo se calcula y envía mientras la sección DOM está abierta. *Propuesta del
  asistente:* el panel avisa al shell al abrir y al plegar la sección (mensaje nuevo, p. ej.
  `SetDomOpen { open }`) y el shell responde al abrir con el árbol en el mismo ciclo; al arrancar,
  el panel lo comunica con su estado inicial. Sin límite de nodos; se comprueba a mano y en e2e
  que escribir en el código no se nota más lento con una página de unos 2000 elementos.
- *Propuesta del asistente:* lo abierto o cerrado a mano se identifica por la **posición
  estructural** del nodo (la misma clave que conserva la selección tras una recarga,
  `structural_key`), no por el id, para que sobreviva a las recargas de `ReplaceDocument` y del
  Historial. Si un cambio desplaza hermanos, se acepta que el estado de algún nodo pase a otro.

### 2. Comandos nuevos del core

Tres comandos reversibles nuevos en `command.rs`, cada uno con su nombre de paso:

- **Duplicar elemento**: inserta una copia del elemento justo detrás de él y selecciona la copia.
  Los atributos `id` duplicados no se arreglan solos (la revisión ya avisa de ids repetidos).
- **Envolver con `<div>`**: sustituye el elemento por `<div>` con el elemento dentro. Si el
  resultado no es anidado válido ahí (p. ej. dentro de un `<p>`), se avisa y no se toca nada.
- **Quitar etiqueta**: sustituye el elemento por sus hijos. No se permite en `html`, `head` ni
  `body`; si los hijos no pueden quedar en el padre (anidado no válido), se avisa y no se toca
  nada.

Decisiones de detalle (*propuestas del asistente*):

- Selección tras la acción: Duplicar → la copia; Envolver → el `<div>` nuevo; Quitar etiqueta →
  el primer hijo elemento que suba, o el padre si no sube ninguno.
- Quitar etiqueta en un elemento vacío equivale a eliminarlo; con texto o comentarios mezclados,
  todo sube tal cual. En elementos vacíos por definición (`img`, `br`, `input`…) la orden aparece
  desactivada.
- La validez del anidado sale de la regla que ya usa el core para insertar y mover (`tags.rs`):
  para Envolver, que `div` pueda ir en el padre y el elemento dentro de `div`; para Quitar
  etiqueta, que cada hijo elemento pueda ir en el padre.

Los tres conservan el guardado fiel (`Preserved`): solo cambian el trozo del texto afectado.

### 3. Nombres de los pasos del deshacer

- Cada paso del deshacer lleva un nombre concreto y traducido. `ReplaceDocument` recibe el nombre
  de la operación que lo crea en lugar del fijo `command.edit_code`. Ejemplos (lista cerrada la
  decide el constructor recorriendo los ~20 usos de `ReplaceDocument::new` en `main.rs`):
  «Escribir en el código» (vista de código), «Limpiar HTML», «Sangrar HTML», «Minimizar HTML»,
  «Insertar pieza: {nombre}», «Insertar fragmento: {nombre}», «Corregir: {problema}», «Propiedades
  de la página», «Insertar tabla CSV», «Externalizar script», «Región editable», «Aplicar
  plantilla», «Reemplazar en el sitio», «Cambiar el HTML interior», «Pegar»…
- Los comandos que ya tienen nombre propio lo conservan, con más detalle cuando sea barato:
  «Cambiar atributo: {nombre}», «Insertar elemento: {etiqueta}», «Eliminar elemento: {etiqueta}»,
  «Mover elemento: {etiqueta}».
- Los pasos sobre hojas externas (`Step::Text`) guardan su nombre: «Cambiar {propiedad} en
  {archivo}», «Añadir regla en {archivo}», «Escribir en {archivo}», «Reemplazar en {archivo}»…
- Los nombres se guardan como clave + parámetros y se traducen al mostrarlos, para que cambiar de
  idioma no deje nombres en el idioma anterior. *Propuesta del asistente:* una estructura
  `StepName { key, args }` en el core que sustituye al `String` de `Command::label()`, de
  `History::undo/redo` y de `Step::Text`; el core no tiene usuarios externos, así que no hace falta
  compatibilidad con la firma actual.
- La barra de estado («Deshecho: …» / «Rehecho: …») usa los mismos nombres concretos.

### 4. Sección Historial del panel

- Nueva sección plegable **Historial**. Lista, de arriba abajo: «● Documento abierto», los pasos
  hechos (el último marcado como actual) y, atenuados, los que se pueden rehacer.
- Es la pila **unificada** de Temiktli: incluye los pasos del documento y los de hojas externas,
  en el orden en que se hicieron.
- Clic en un paso = deshacer o rehacer hasta dejarlo como el actual; clic en «Documento abierto» =
  deshacer todo. Se hace como una serie de deshacer/rehacer normales, pero el lienzo, el código y
  el panel se refrescan **una vez** al final, y la selección se conserva como en un deshacer
  normal.
- Accesible con teclado (lista de botones o `listbox`; el actual con `aria-current`).
- La lista se vacía donde hoy se vacía la pila (abrir otro documento, Revertir…), y pierde los
  pasos que hoy se quitan de la pila (hojas borradas, renombradas o reemplazadas): la lista
  siempre es la pila real, sin pasos «no restaurables».
- *Propuesta del asistente:* si un paso no se puede aplicar durante el salto (p. ej. una hoja
  externa editada a mano después del paso: `restore_text` devuelve `false`), el salto **se
  detiene ahí**, el paso que falló **sigue en la pila** (hoy `undo` lo pierde tras el `pop`: se
  arregla también para el deshacer normal), la lista marca dónde quedó y la barra de estado lo
  explica.
- La sección se refresca con cada cambio, como el resto de `PanelState`.

### 5. Textos

Nombres de las secciones, del menú contextual, avisos nuevos y todos los nombres de paso en los 7
idiomas (`add_keys.py`); las claves que use `panel.html` escritas enteras (prueba
`webview_keys_exist_in_english`).

## No objetivos

- Poner Duplicar, Envolver y Quitar etiqueta en el menú Edición o en un menú contextual del lienzo
  (propuesta aparte, más adelante).
- Envolver con otra etiqueta que no sea `<div>`.
- Mostrar o editar comentarios, doctype o atributos en el árbol (los atributos siguen en
  Propiedades).
- Limitar el tamaño del historial o agrupar pasos (cada envío de la vista de código ya es un paso).
- Historial por pestaña de la vista de código (las pestañas de texto conservan su deshacer nativo).

## Anti-objetivos (sería un fracaso aunque funcionara)

- Que una acción del árbol rompa el guardado fiel o deje HTML mal anidado.
- Que el árbol muestre algo distinto del documento (ids viejos tras un cambio, nodos que ya no
  existen).
- Que saltar en el Historial deje el documento, una hoja externa o la vista de código
  desincronizados, o que deshaga pasos distintos de los que la lista muestra.
- Que el panel se vuelva lento al escribir en el código en páginas normales.
- Nombres de productos de terceros en cualquier texto.

## Restricciones

- Sin crates nuevos sin consultar.
- Commits pequeños en `main`, en español; TDD (rojo → verde) en lo que tenga lógica.
- e2e en Windows con Playwright según `scripts/e2e`: escenarios propios, sin tocar los de los
  demás; nunca «diálogos»; nunca dos a la vez.
- Verificación estándar del proyecto (pruebas, `-D warnings`, clippy sin subir de core 14 / shell 7
  / pruebas 8, pruebas JS, `check_scripts.js`).

## Pruebas que se esperan

- Core: el resumen del árbol (etiquetas, ids, texto recortado, `script/style/title` sin hijos);
  Duplicar, Envolver y Quitar etiqueta con deshacer/rehacer y guardado `Preserved`; los casos
  rechazados (anidado no válido, `html/head/body`) no tocan el documento.
- Shell: cada operación registra su nombre de paso; saltar en el Historial a un paso anterior y
  posterior (mezclando pasos del documento y de una hoja externa) deja el mismo estado que pulsar
  deshacer/rehacer ese número de veces.
- e2e: seleccionar desde el árbol; duplicar, envolver, quitar etiqueta y eliminar desde el menú
  contextual; arrastrar un elemento dentro de otro y un arrastre rechazado; saltar en el Historial
  y volver; los nombres de paso visibles.

## Qué queda al constructor

- Dónde va cada sección en el orden del panel (propuesta: DOM detrás de Propiedades, Historial al
  final) y si empiezan plegadas.
- La forma del resumen del árbol en el protocolo (dentro de `PanelState` o mensaje aparte) y cómo
  avisa el panel de que la sección DOM está abierta.
- La lista cerrada de nombres de paso y su redacción, siguiendo §3.
- Cómo se marca la zona de caída durante el arrastre en el árbol.
- Cómo se evitan los refrescos intermedios al saltar varios pasos.
