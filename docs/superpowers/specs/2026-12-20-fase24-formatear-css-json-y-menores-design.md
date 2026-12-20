# Fase 24: formatear CSS y JSON, y los menores de las fases 22 y 23

Estado: borrador del 2026-12-20, pendiente de aprobar; incluye las respuestas a la lectura del constructor.

## Por qué

Los sitios antiguos que se editan con Temiktli traen a menudo hojas comprimidas en una sola línea o
desordenadas, y `<style>` dentro de las páginas en el mismo estado. Hoy **Indentar código** y
**Reducir código** (menú Revisión) solo saben de HTML: con una pestaña `.css` o `.json` activa
reformatean la página de fondo, que no es lo que se espera, y el CSS de los `<style>` solo se
realinea. Además quedaron siete menores aplazados en las revisiones de las fases 22 y 23 que
conviene cerrar.

## Objetivos

1. **Indentar código** y **Reducir código** actúan sobre la **pestaña activa**: la página (HTML, como
   hoy), una hoja `.css`, `.less` o `.scss`, o un `.json`.
2. Al indentar o reducir una página, el CSS de sus `<style>` se formatea también, con el mismo
   formateador que las hojas.
3. El formateo **solo cambia espacios, saltos de línea y (al reducir) comentarios**. Cada pieza
   (selector, propiedad, valor, cadena, número, comentario que se conserva) queda escrita
   carácter a carácter como estaba.
4. Los menores aplazados (lista abajo) quedan resueltos.

## No objetivos

- Formatear JavaScript, XML, SVG, PHP, C#, VB, TXT o MD. Con esas pestañas activas las dos órdenes
  aparecen desactivadas, con una ayuda que lo explica.
- Formatear los atributos `style="…"`.
- Reordenar reglas o propiedades, unificar colores (`#ffffff` → `#fff`), quitar reglas repetidas o
  cualquier otra «optimización» que cambie el contenido.
- El desbordamiento de pila con miles de elementos anidados (aplazado: no es de estas fases y pide
  leer la página en un hilo con más pila; va como issue aparte).

## Antiformas (fallaría aunque «funcione»)

- Que una hoja reducida o indentada se vea distinta en el navegador (por ejemplo, quitar el espacio
  de `a :hover`, de `calc(1px + 2px)` o de `1px solid`).
- Que se pierdan los trucos de navegadores antiguos (`*zoom: 1`, `_height`, `filter: progid:…`,
  `\9`), que abundan en los sitios a los que va dirigida la función.
- Que un JSON cambie de valor (claves repetidas que desaparecen, números reescritos).
- Que una página de servidor o con PHP pierda o rompa su código dentro de `<style>`.

## Enfoques considerados

1. **Formateador propio en Rust, por piezas** (elegido por el usuario). Un lector trocea CSS y JSON
   en piezas y solo reescribe los espacios entre ellas. Vive junto al de HTML (`reformat.rs`) y sirve
   a pestañas y a `<style>`. Garantiza el objetivo 3.
2. *Librerías (`lightningcss`, `serde_json`)*. Descartado: reescriben el contenido (colores, orden,
   lo que no entienden; claves repetidas, números).
3. *Formatear en JavaScript en la vista de código*. Descartado: los `<style>` se formatean en Rust con
   el HTML, y habría dos formateadores de CSS que mantener iguales.

## Diseño

### Las órdenes

- Siguen en Revisión con su nombre de hoy. Su ayuda dice ahora «Reformatea la pestaña activa…».
- Página activa: como hoy (`reformat_html`), y además el CSS de los `<style>` (ver abajo).
- Pestaña `.css`, `.less`, `.scss` o `.json` activa: se reformatea su texto como un solo paso que se
  puede deshacer, igual que los demás cambios de texto en pestañas (`Step::Text` con su `TextEdit`
  y un nombre de paso propio: «Indentar CSS», «Reducir CSS», «Indentar JSON», «Reducir JSON»). La
  pestaña queda con cambios sin guardar; no se guarda sola.
- Otra pestaña activa: las dos entradas desactivadas, con la ayuda «Solo para HTML, CSS, LESS, SCSS y
  JSON».
- Si el texto no cambia: el aviso de hoy («ya estaba …»). Si cambia: el de hoy con los tamaños.
- El cursor de la vista de código queda en la misma pieza en la que estaba (o al principio, si estaba
  en un espacio que desaparece).
- Los fines de línea del archivo se conservan. En una página, si la mayoría son `\r\n`, el resultado
  usa `\r\n`, como hace `indent_html`. En una pestaña, el texto se guarda en memoria con `\n` y al
  guardar recibe los fines de línea del archivo, como hoy. La codificación y el BOM no se tocan: se
  trabaja sobre el texto.

### CSS (y LESS/SCSS)

**Piezas:** comentarios `/* … */` (y `//` hasta el fin de línea solo en LESS y SCSS: en CSS, `//` no es
comentario, p. ej. `url(//cdn.x/a.png)`), cadenas con su escape, `url(…)` sin comillas como una sola
pieza, `{`, `}`, `;`, `,`, `:` y el resto como palabras. Interpolaciones `#{…}` (SCSS) y `@{…}` (LESS)
son parte de la palabra en la que están.

**Indentar** (tabulaciones, como el HTML):
- cada declaración en su línea, con `propiedad: valor;` (un espacio tras los dos puntos, ninguno antes);
- `selector {` en una línea; si la lista de selectores tiene comas, cada selector en su línea;
- `}` en su propia línea, al nivel de su `{`; reglas anidadas (`@media`, `@supports`, LESS/SCSS)
  un nivel más;
- una línea en blanco entre reglas del nivel superior;
- los comentarios se conservan: el que iba en su propia línea, en su propia línea; el que iba detrás
  de una declaración en la misma línea, sigue detrás;
- dentro de un valor, los espacios se reducen a uno; lo demás del valor no se toca;
- se añade el `;` que falte en la última declaración antes de `}`.

**Reducir:**
- se quitan los comentarios, salvo los `/*! … */` (licencias), que se conservan;
- los espacios se reducen a uno, y se quitan junto a `{ } ; ,` y junto a `:` dentro de una
  declaración; junto a `>`, `+` y `~` solo en los selectores, nunca en los valores (`calc`);
- se quita el último `;` antes de `}`;
- el resultado es una sola línea.

**Texto que no se entiende** (llaves sin cerrar o de más, una cadena o un comentario sin cerrar): no
se formatea nada; la barra dice «No se pudo indentar: la llave de la línea N no se cierra» (o lo que
corresponda). Nunca se formatea a medias.

### JSON

- **Indentar:** una tabulación por nivel, un elemento por línea, `"clave": valor`; `{}` y `[]` vacíos
  quedan así. Números, cadenas, `true`, `false` y `null` se copian tal cual (sin convertirlos).
- **Reducir:** sin ningún espacio fuera de las cadenas.
- **JSON no válido** (una coma de más, una comilla sin cerrar, comentarios): no se formatea; la barra
  dice qué y en qué línea.
- Claves repetidas: se conservan las dos, en su orden.

### `<style>` dentro de una página

- `indent_html` formatea el contenido de cada `<style>` con el indentado de CSS, un nivel por debajo
  de la etiqueta; `minify_html` lo reduce.
- Se deja como hoy (solo realineado al indentar, intacto al reducir) si:
  - el `<style>` lleva código de servidor (`<%`) o PHP (`<?`);
  - tiene un `type` que no es `text/css`;
  - su CSS no se entiende (ver arriba). En ese caso el resto de la página sí se formatea, y la barra
    lo dice: «Código indentado. Un `<style>` de la línea N se dejó como estaba: …».

### Menores de las fases 22 y 23

1. **Orden de los avisos de contraste con cambios sin guardar.** Hoy `add_contrast` usa
   `written_at` (posiciones del último texto guardado). Se usan las posiciones de la propia revisión
   (las del texto con el que se revisó), que `Review` devuelve para cada elemento. Los elementos
   nuevos tienen posición y no saltan al principio.
2. **Un arreglo de un clic en una página con cambios vuelve a leer todo el texto.** La revisión
   reutiliza el texto y el mapa de la última lectura si son de la misma versión del documento (por
   ejemplo, el `code_text` vigente) en lugar de regenerarlos. Meta: con 800 KB, un arreglo no pasa de
   lo que cuesta hoy `review(None)` más el propio arreglo.
3. **Mensajes que exageran.** Para lo que el navegador deja donde está pese a ser HTML no válido
   (`<input type="hidden">` dentro de una tabla; `<link>`, `<meta>`, `<script>`, `<style>`,
   `<base>`, `<noscript>` o `<template>` entre `</head>` y `<body>` o tras `</body>`), el aviso dice:
   «`<tag>` de la línea N está donde HTML no lo permite, aunque el navegador lo acepta.» (clave nueva
   en los 7 idiomas).
4. **Convertir a UTF-8 con cambios que obligan a reformatear** no repite el aviso de que el archivo
   se reformateó por completo: se repite, igual que al guardar.
5. **Un `<meta charset>` dentro de un `<script>` o de un comentario de servidor** se tomaba como
   declaración de la codificación. Solo cuentan los `<meta>` que son etiquetas de la página: fuera de
   `<script>`, `<style>`, comentarios HTML y bloques de servidor o PHP.
6. **Dos comentarios de documentación en la función equivocada** (`server.rs`: `has_statements` /
   `is_server_comment`; `source.rs`: `text()` / `has_own_tag`): se colocan bien.

## Pruebas que se esperan

- **Formateador CSS/JSON:**
  - tablas de casos;
  - invariante con miles de hojas generadas: el texto sin espacios ni comentarios es el mismo antes y
    después;
  - indentar dos veces da lo mismo que una;
  - reducir lo indentado da lo mismo que reducir el original;
  - en JSON, `serde_json` lee lo mismo antes y después.
- **Casos de sitios antiguos** (los trucos de las antiformas) y de LESS/SCSS (anidado, `//`,
  `#{}`, `@{}`, mixins).
- **Páginas:**
  - `<style>` normal, con `<%`, con `<?php`, con `type` raro y con CSS roto;
  - el resto de la página se formatea igual que hoy.
- **Menores:** una prueba por cada uno que falle antes.
- **e2e:**
  - indentar y reducir en una pestaña `.css` y en una `.json`, y deshacer;
  - las órdenes desactivadas con una pestaña `.js`;
  - una página con `<style>` comprimido.

## Tiempos

Con una hoja de 1 MB, indentar y reducir tardan menos de 1 s en compilación de publicación;
`indent_html` con `<style>` no tarda más de un 10 % más que hoy en páginas sin `<style>` grandes.

## Decisiones tomadas tras la lectura del constructor

Todas son decisiones mías (de Claude), no del usuario, salvo donde se indica.

1. **`<style>` al reducir una página:** su CSS queda en una sola línea, `<style>a{b:c}</style>`. La
   prueba de hoy que exige que `minify_html` no toque `<style>` cambia a esa expectativa.
2. **`<!-- -->` o `<![CDATA[ ]]>` envolviendo el CSS de un `<style>`** (truco de los sitios antiguos):
   - se reconoce el envoltorio cuando es lo primero y lo último del contenido, sin contar espacios;
   - se formatea el CSS de dentro y se vuelve a poner el envoltorio, cada marca en su línea al
     indentar y pegada al CSS al reducir;
   - un `<!--` que no envuelve todo el contenido cuenta como CSS que no se entiende, y ese `<style>`
     se deja como estaba.
3. **Qué `<style>` son CSS:**
   - los que no tienen `type`, o lo tienen vacío o igual a `text/css`, sin distinguir mayúsculas y
     sin contar espacios;
   - `media` y los demás atributos no cuentan;
   - uno vacío o solo con espacios queda vacío.
4. **Avisos de los `<style>` que se dejan como estaban:**
   - `indent_html` y `minify_html` devuelven el texto y la lista de los `<style>` saltados, cada uno
     con su línea y su motivo;
   - las dos órdenes avisan igual;
   - con varios, la barra nombra el primero y dice cuántos más hay;
   - las demás llamadas, como el guardado y las pruebas, se adaptan a la firma nueva.
5. **Texto de una pestaña:**
   - se lee el texto actual de su búfer, con sus cambios sin guardar, y se escribe por el mismo
     camino que ya usan los cambios de texto en pestañas (`main.rs` ~2437: `Step::Text` con
     `TextEdit`);
   - la codificación y el BOM son del búfer y se aplican al guardar, como hoy;
   - una pestaña que no se pudo leer no existe como búfer, así que no hay caso nuevo.
6. **Selector, declaración o valor en CSS** (la regla del núcleo):
   - dentro de un bloque, lo que va desde el último `{`, `}` o `;` hasta el siguiente es una
     declaración si termina en `;` o `}`, y un selector o regla anidada si termina en `{`;
   - en una declaración, el primer `:` separa propiedad y valor, y los demás `:` del valor (por
     ejemplo, `progid:`) son parte del valor;
   - fuera de un bloque, todo es selector o regla `@`;
   - los paréntesis y los corchetes (`:not(a, b)`, `[a="b c"]`, `(min-width:100px)`) son una sola
     pieza, cuyo interior solo reduce sus espacios a uno, sin quitarlos;
   - la coma de una lista de selectores solo cuenta fuera de paréntesis.
7. **Menor 2:**
   - la versión es `doc_version`;
   - la página guarda el texto y el mapa de su última lectura junto con la `doc_version` con que se
     hicieron;
   - se reutilizan solo si la versión coincide; cualquier cambio del documento, un arreglo de un clic
     incluido, la sube y los invalida;
   - la prueba: revisar, arreglar y volver a revisar da las mismas posiciones que revisar desde cero.
8. **Menor 5:**
   - se reutiliza lo que ya hay: el escáner de `encoding.rs` (`metas`) ya salta los comentarios HTML;
   - se le enseña a saltar el contenido de `<script>`, `<style>` y `<textarea>`, los bloques `<% … %>`
     y los `<? … ?>`;
   - los `<meta>` en `<noscript>` o `<template>` siguen contando, porque son etiquetas de la página;
   - `{{ }}` no es código de servidor en este proyecto.
9. **Menor 3:** se añade una sola clave de mensaje.
   - Se distingue con una pista nueva en `tagcheck.rs` (`Hint::Tolerated`), igual que las pistas que
     ya hay (`SlashDoesNotClose`, `BrEndTag`).
   - La regla sigue siendo `misplaced-tag`.
10. **Tiempo:** el formateo corre en el hilo de la interfaz, como `reformat_html` hoy.
    - Una hoja de 1 MB puede bloquear hasta 1 s, y se acepta.
    - Si las medidas dan más, se ajusta el formateador; no se pasa a otro hilo.

## Lo que queda al constructor

- La forma exacta del lector de piezas y cómo comparte código con el coloreador de CSS (que está en
  JavaScript: no se comparte, es solo el patrón).
- Los textos exactos de los avisos de error, siguiendo el estilo de los que hay.
- Cómo devuelve `Review` las posiciones por elemento (menor 1).
