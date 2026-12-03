# Fase 7 — Comandos de la vista de código — diseño

Fecha: 2026-12-03. Rama: `fusion`. Estado: pendiente de aprobación del usuario.

## Intención y porqué

La fusión de Temiktli y Zahualli debe conservar las funciones de los dos programas. En la tabla de
paridad (`docs/fusion-paridad.md` §1.5) quedan «sin fase» los comandos de edición de la vista de
código que solo tenía Zahualli. Esta fase los lleva a Temiktli: quien escribe HTML o CSS a mano
debe poder comentar, duplicar, saltar a una línea y moverse por la estructura sin salir del
teclado.

## Objetivos

1. Ocho comandos nuevos en la vista de código: comentar / descomentar, duplicar línea, a
   mayúsculas, a minúsculas, ir a línea, seleccionar etiqueta padre, seleccionar etiqueta hija y
   equilibrar llaves.
2. Resaltado automático de la etiqueta pareja.
3. Todos se encuentran en **Edición → Código ▸** y tienen atajo de teclado.
4. Las filas correspondientes de `docs/fusion-paridad.md` pasan a «✅ Hecho en la Fase 7».

## No objetivos

- Varios cursores, mover líneas arriba y abajo, plegar código.
- Preferencias: no hay forma de cambiar los atajos ni de apagar el resaltado de la pareja.
- Comentarios de otros lenguajes (PHP, JSON, XML…): Temiktli solo edita HTML y CSS.
- Que el lienzo cambie su selección cuando el código selecciona una etiqueta con Alt+↑ / Alt+↓.
- Cambiar lo que hacen Alt+flechas en el lienzo.

## Antiobjetivos (sería un fallo aunque «funcione»)

- Un comando que deje el documento roto: por ejemplo, un comentario dentro de otro.
- Un cambio de texto que no se pueda deshacer con Ctrl+Z, o que necesite varios Ctrl+Z.
- Un atajo que se dispare al escribir: en teclados español, alemán o polaco, AltGr (que el sistema
  entrega como Ctrl+Alt) escribe caracteres. Ningún atajo con Ctrl debe actuar si Alt también
  está pulsado, ni Alt+flecha si Ctrl está pulsado.
- Que el resaltado de la pareja haga lenta la escritura en documentos grandes.

## Comportamiento decidido por el usuario

Estas tres cosas las eligió el usuario el 2026-12-03, viendo un dibujo de cada una.

### Dónde están

Un submenú dentro de Edición, sin tocar la barra de menús:

```
Edición
  Copiar                Ctrl+C
  Pegar                 Ctrl+V
  ────────────────────────────
  Deshacer              Ctrl+Z
  Rehacer               Ctrl+Y
  ────────────────────────────
  Código              ▸   Comentar / descomentar        Ctrl+/
  ────────────────────    Duplicar línea                Ctrl+D
  Limpiar HTML            A mayúsculas                  Ctrl+Mayús+U
  Indentar HTML           A minúsculas                  Ctrl+U
  Minificar HTML          Ir a línea…                   Ctrl+G
  …                       Seleccionar etiqueta padre    Alt+↑
                          Seleccionar etiqueta hija     Alt+↓
                          Equilibrar llaves             Ctrl+M
```

### Atajos

Los de la tabla de arriba. Alt+↑ y Alt+↓ ya seleccionan el elemento padre y el hijo en el lienzo;
en el código hacen lo equivalente con el texto. Los atajos actúan solo con el foco en el cuadro
de código (como hoy Ctrl+F).

### Qué hace cada uno

- **Comentar / descomentar**: sin selección, la línea del cursor; con selección, todas las líneas
  que toca. En HTML, `<!-- … -->`; en CSS (pestañas `.css` y dentro de `<style>`), `/* … */`;
  dentro de `<script>`, `//` en cada línea. Si ya está comentado, lo descomenta.
- **Duplicar línea**: copia la línea del cursor, o las seleccionadas, justo debajo.
- **A mayúsculas / a minúsculas**: cambia lo seleccionado; sin selección, la palabra bajo el
  cursor.
- **Ir a línea…**: una barra como la de Buscar. Se escribe `120` o `120:8` (línea:columna); Enter
  salta y Esc cierra.
- **Seleccionar etiqueta padre**: selecciona el elemento que rodea al cursor, de `<div…>` a
  `</div>`; repetirlo sube un nivel. Solo en HTML.
- **Seleccionar etiqueta hija**: selecciona el primer elemento que hay dentro de lo seleccionado.
  Solo en HTML.
- **Equilibrar llaves**: selecciona lo que hay dentro del par `{}`, `()` o `[]` que rodea al
  cursor; repetirlo amplía al par siguiente.
- **Etiqueta pareja**: con el cursor en el nombre de una etiqueta, se marcan ella y su pareja con
  un fondo suave. Siempre activo.
- **Dónde**: en el HTML del documento y en las pestañas CSS. Lo que no aplica sale desactivado en
  el menú, y con la vista de código oculta se desactiva el submenú entero. Todo cambio de texto se
  deshace con Ctrl+Z.

## Enfoques

Se consideraron tres formas de construirlo. El usuario dejó la elección al autor.

- **A. Módulo propio de la vista de código (elegido).** Un archivo `codeops.js` con funciones
  puras (texto + selección → cambio + selección nueva) y pruebas con node, como ya son `find.js`,
  `complete.js` y `highlight.js`. La vista aplica el cambio por `insert()`, la vía de siempre, y
  por eso Ctrl+Z funciona. Es instantáneo y se prueba sin abrir ventanas. Coste: hace falta un
  lector de etiquetas tolerante en JS.
- **B. La lógica en Rust**, como la expansión de abreviaturas con Tab. Tendría el analizador de
  HTML real, pero cada orden sería una ida y vuelta, y la pareja se recalcula en cada movimiento
  del cursor: habría que enviar el documento entero cada vez y descartar respuestas atrasadas.
- **C. Mixto**: texto en la vista, etiquetas en Rust. Dos sitios para lógica parecida, y el árbol
  de Rust puede no coincidir con lo que se está escribiendo (cambios aún sin enviar).

## Cómo funciona hoy lo que se toca

- `crates/temiktli-shell/assets/code.html`: un `<textarea id="src">` con una capa de colores
  (`#hl`) y otra de marcas (`#mk`, la usa Buscar y la marca del elemento elegido en el lienzo).
  Los cambios de texto pasan por `insert()` (`execCommand('insertText')`), que conserva el
  deshacer nativo; `indentLines` es el ejemplo a seguir para actuar sobre líneas enteras.
  `activePath` es `null` en el HTML del documento y la ruta en una pestaña CSS.
- Los módulos de lógica (`find.js`, `complete.js`, `highlight.js`) se incrustan en la página con
  marcadores (`/*FIND_JS*/`…) en `code_page()` de `main.rs`, y cada uno tiene su `*.test.js`.
- Los menús están en `popup.html`; una opción con `data-msg="X"` manda `{type: "X"}` a Rust
  (`FromWebview`, en `temiktli-core/src/protocol.rs`). Rust habla con la vista de código por
  `window.__code.*`. El estado que recibe el menú ya dice si la vista de código está visible
  (`code_open`) y qué pestaña está activa (`active_file`).
- La lista de atajos de la ayuda está en `popup.html` (grupo `menu.help.code`).

## Restricciones

- Solo la rama `fusion`; commits pequeños en español (`shell: …`, `core: …`, `docs: …`); sin push.
- Todo texto nuevo de la interfaz, en los 7 idiomas (`crates/temiktli-shell/locales/`), con claves
  enteras. Sin nombres de productos de terceros.
- Sin avisos nuevos de clippy (base: core 14, shell 7, 8 en pruebas) y compilación limpia con
  `-D warnings`.
- La e2e usa la copia portable; el escenario «diálogos» no se ejecuta sin permiso del usuario.
- Los atajos se muestran con `keys()` (en macOS, ⌘ en vez de Ctrl), como los demás.

## Suposiciones del autor (a revisar)

Lo que sigue no lo decidió el usuario: es el criterio del autor para lo que el resumen aprobado
no detalla. El código de Zahualli no está en este repo, así que no es una copia de su
comportamiento.

1. **Líneas que toca una selección**: como en `indentLines`: si la selección acaba justo al
   principio de una línea, esa línea no cuenta.
2. **Lenguaje de un punto**: pestaña CSS → CSS. En el HTML: dentro de `<style>…</style>` → CSS;
   dentro de `<script>…</script>` → JS; lo demás → HTML. Para comentar manda el lenguaje del
   primer carácter no blanco del tramo.
3. **Comentar en HTML y CSS**: un solo comentario que envuelve el tramo, desde el primer carácter
   no blanco de la primera línea hasta el último de la última (`<!-- ` … ` -->`, con un espacio
   dentro). Si el tramo ya es exactamente un comentario, se quitan las marcas y ese espacio. Sin
   selección y con el cursor dentro de un comentario (aunque ocupe varias líneas), se descomenta
   ese comentario entero. En cualquier otro caso en que el tramo contenga un comentario o un trozo
   de uno, no se cambia nada y se avisa en la barra de estado: un comentario no puede contener
   otro. Un tramo en blanco no hace nada.
4. **Comentar en `<script>`**: si todas las líneas no vacías empiezan por `//`, se quita (con un
   espacio detrás, si lo hay); si no, se añade `// ` a todas las no vacías, alineado a la sangría
   menor.
5. **Duplicar**: la copia va debajo y el cursor (o la selección) queda en la copia, en la misma
   posición relativa. Funciona en la última línea aunque no acabe en salto.
6. **Mayúsculas / minúsculas**: «palabra» es una serie de letras, cifras o `_`. La selección se
   conserva sobre el texto cambiado. Sin palabra bajo el cursor, no hace nada.
7. **Ir a línea**: la barra va en el mismo sitio que la de Buscar y abrir una cierra la otra.
   Muestra cuántas líneas hay. Un número fuera de rango va a la primera o a la última línea; la
   columna, al final de la línea si se pasa. Un texto que no es un número no hace nada. Al saltar,
   la línea queda a la vista y el foco vuelve al código.
8. **Lector de etiquetas**: salta comentarios, `<!DOCTYPE>`, el contenido de `<script>` y
   `<style>`, y los `>` dentro de valores entre comillas. Una etiqueta de cierre cierra la
   apertura más cercana con su nombre; una apertura que nunca se cierra (`<p>`, `<li>` sin cierre)
   y las etiquetas vacías (`<br>`, `<img>`) son elementos que ocupan solo su etiqueta.
9. **Etiqueta padre**: el elemento más pequeño que contiene la selección entera y no es igual a
   ella (con el cursor dentro de una etiqueta de apertura o de cierre, ese mismo elemento). Si no
   hay ninguno, no hace nada.
10. **Etiqueta hija**: el primer elemento que empieza dentro de la selección y es más pequeño que
    ella; sin selección, el primer hijo del elemento que rodea al cursor. Si no hay, no hace nada.
11. **Equilibrar llaves**: busca dentro del bloque del cursor (la hoja CSS, el contenido del
    `<style>` o `<script>`, o el HTML entero) y no cuenta las llaves que están en cadenas entre
    comillas ni en comentarios. Primera pulsación: lo de dentro del par; si eso ya está
    seleccionado, el par con sus llaves; después, el par siguiente hacia fuera.
12. **Etiqueta pareja**: se marca el nombre de las dos etiquetas (no la etiqueta entera), con el
    cursor sin selección dentro del nombre de una de ellas. Va en la capa de marcas; si Buscar
    está mostrando coincidencias, mandan las de Buscar. Una etiqueta sin pareja no marca nada. Se
    recalcula con un pequeño retardo al mover el cursor o escribir.
13. **Desde el menú**: Rust cierra el menú, devuelve el foco al cuadro de código y ejecuta el
    comando sobre su cursor o selección. «Etiqueta padre» e «hija» salen desactivados con una
    pestaña CSS activa.
14. **macOS**: Opción+↑ / Opción+↓ mueven el cursor por párrafos en los cuadros de texto; en la
    vista de código pasan a seleccionar etiquetas. Se acepta por coherencia con el lienzo.
15. **Páginas de plantilla**: un comando que cambie texto fuera de las regiones editables se
    rechaza como cualquier otra edición (Fase 5). No hay trato especial.
16. **Con la lista de sugerencias abierta**: hoy ↑ y ↓ se mueven por ella sin mirar si Alt está
    pulsado. Alt+↑ y Alt+↓ cierran la lista y seleccionan la etiqueta: gana el comando.

## Para quien lo construya

- La lógica va en `crates/temiktli-shell/assets/codeops.js` (funciones puras, sin DOM) con
  `codeops.test.js`; se incrusta en `code.html` con un marcador nuevo, y la prueba de Rust que
  comprueba los marcadores debe incluirlo. `code.html` solo cablea teclas, barra y capa de marcas.
- Un mensaje nuevo del menú a Rust (por ejemplo `CodeCommand { name }`) y una entrada en
  `window.__code` para ejecutarlo. El nombre exacto y la forma quedan a tu criterio.
- Cada cambio de texto debe ser una sola llamada a `insert()` sobre un tramo seleccionado, para
  que se deshaga de una vez.
- La marca de la pareja necesita su propio estilo: `find.marksHtml` hoy pinta una lista de tramos
  con uno «actual». Ampliarla o pintar la pareja aparte queda a tu criterio.
- Pruebas: las de node para cada función (incluidos los casos límite de las suposiciones 1 a 12);
  un escenario e2e nuevo que pulse los atajos reales en el cuadro de código, lance al menos un
  comando desde el menú y compruebe que Ctrl+Z deshace; y las pruebas de claves de `i18n.rs`.
  Comprueba en la e2e que el navegador incrustado no se queda con Ctrl+G, Ctrl+U, Ctrl+D ni
  Ctrl+M.
- Al cerrar la fase: filas de `docs/fusion-paridad.md` §1.5, `README.md`, la lista de atajos de
  la ayuda y `scripts/e2e/README.md`.
- A tu criterio: nombres de funciones y claves, el retardo y el límite de tamaño del resaltado de
  la pareja, el aspecto exacto de la barra de «Ir a línea» y el color de la marca (con los
  colores de `theme.css`).
