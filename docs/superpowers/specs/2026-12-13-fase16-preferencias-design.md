# Fase 16 — Preferencias (diseño)

Fecha: 2026-12-13. Último grupo de las funciones de Zahualli que faltan (§3.4 de
`docs/fusion-paridad.md`): Página y tablas (Fase 12) → Insertar (Fase 13) → Paneles (Fase 14) →
**Preferencias**. La Fase 15 (páginas de servidor) se adelantó por una petición externa.

## Intención

El usuario pidió **las 25 opciones de Zahualli** (`D:\crafts\Zahualli\app\src\settings.rs:25-122`).
Hoy Temiktli solo deja elegir el idioma (Vista → Idioma). El tema sigue al de Windows, y la vista de
código tiene valores fijos: tabulación de 2, letra de 13 px y el ajuste de línea en una casilla que
vive en el `localStorage` del webview. No hay ningún lugar donde elegir preferencias.

Para que pueda usarse antes, el trabajo se reparte en **dos fases**, por decisión del usuario:

- **Fase 16 (este documento):** la ventana Preferencias y las opciones que ya existen en todo o en
  parte en Temiktli.
- **Fase 17 (otro diseño):** lo que hay que construir desde cero, es decir, la escala de la
  interfaz, el zoom del lienzo y el orden de la vista dividida (lienzo o código primero), y además
  los paquetes de idioma externos.

Regla del proyecto: ningún texto de la interfaz nombra productos de terceros.

## Decisiones del usuario

- **Las 25 opciones de Zahualli**, repartidas en dos fases (16 y 17).
- **Una ventana Preferencias.** Se descartaron las casillas en los menús y la combinación de ventana
  y casillas.
- **Forma A: la lista de secciones a la izquierda y el contenido a la derecha.** Se descartaron las
  pestañas arriba y una sola lista con buscador. El boceto aprobado está en
  `.superpowers/brainstorm/1135-1797184777/content/preferencias-forma.html`.
- El usuario aprobó el reparto de opciones por secciones que sigue.

## Enfoques considerados (cómo llegan las preferencias a cada vista)

1. **Rust es el dueño de las preferencias** — *elegido.* Viven en `config.json`, junto a lo que ya
   guarda `config.rs`. La ventana manda cada cambio a Rust, que lo valida y lo guarda. Después Rust
   lo empuja a las vistas afectadas (vista de código, panel, barra, lienzo y menú). Es una sola
   fuente, la misma que ya usan el idioma y los recientes, y sobrevive a reinstalar o al modo
   portable.
2. **Cada webview lee su `localStorage`**, como hoy la casilla de ajuste de línea. Se descarta:
   cada webview tiene su propio almacén, nada sincroniza las vistas y en modo portable los datos no
   viajan con el programa.
3. **Recargar todas las vistas tras cada cambio.** Se descarta: pierde la selección, el desplazamiento
   y el texto que se está escribiendo.

Cuatro decisiones son mías y el usuario puede cambiarlas:

- **Ventana propia.** Es una ventana del sistema con su propio webview, no un recuadro dentro de la
  principal, para no tapar lo que se edita. Su ciclo de vida:
  - Es la segunda ventana del bucle de tao, hija de la principal.
  - No es modal: se sigue editando con ella abierta.
  - Solo hay una: abrirla otra vez la trae al frente.
  - Se cierra con su ✕, con Esc o al cerrar la principal.
  - Ctrl+, funciona desde cualquier webview, por el mismo camino que los demás atajos globales.
  - Sus mensajes van al mismo `handle` que los demás.
  - Rust le empuja el estado de las preferencias cuando cambian desde otro sitio, por ejemplo desde
    el divisor o la casilla `autorev`.
- **Se abre desde Archivo → Preferencias… y con Ctrl+,**.
- **Cada cambio se aplica y se guarda al momento.** No hay botón Aceptar. Al pie hay un botón
  «Restablecer valores por defecto», que pide confirmación.
- **El idioma** se mueve aquí desde Vista → Idioma, que desaparece de ese menú. Sigue aplicándose
  al reiniciar, con el mismo aviso que hoy, y reutiliza `set_language` y sus claves
  (`status.language_saved` y `status.language_no_storage`). Las claves que solo usaba el submenú se
  quitan. Las pruebas y los e2e que cambian el idioma desde el menú se reescriben contra la ventana
  Preferencias.

## Las secciones y sus opciones

Cada opción lleva su valor por defecto, que es lo que Temiktli hace hoy salvo que se diga otra cosa.

### General

| Opción | Valores | Por defecto |
|---|---|---|
| Idioma | Como el sistema o uno de `i18n::LANGUAGES` | Como el sistema |
| Tema | Como el sistema / Claro / Oscuro | Como el sistema |
| Color de acento | Selector de color, con «Restablecer» | El de `theme.css` (`#0968c6` en claro, `#6fb0f5` en oscuro) |
| Fin de línea de los archivos nuevos | CRLF / LF / CR | CRLF en Windows y LF en los demás |
| Revisar la página al guardar | casilla | Activada (como hoy) |

- **Tema forzado:** se aplica con `data-theme="light|dark"` en las vistas de la aplicación: barra,
  panel, vista de código, menú y Preferencias. `theme.css` deja de depender solo de
  `prefers-color-scheme` cuando hay un tema elegido. **No toca la página que se edita.** El lienzo
  es un webview que muestra la página del usuario con su propio CSS, y ni el tema ni el acento
  cambian su aspecto ni su `prefers-color-scheme`. Lo único que sigue al tema en el lienzo es
  `editor-inject.js`, que dibuja el recuadro de selección y las marcas.
- **Acento:** se elige un solo color y **se guarda tal como se eligió**. Al aplicarlo se calculan:
  - la variante para el tema contrario;
  - el texto sobre el acento (`--on-accent`);
  - si hace falta, una luminosidad corregida para cada tema, de modo que el acento contra el fondo
    de la ventana (`--bg` de ese tema) y el texto sobre el acento lleguen al contraste WCAG AA
    (4,5:1).

  Si hubo corrección, la ventana muestra junto al selector «ajustado para que se lea» y los dos
  colores que se usan. Criterio del aviso: se avisa si el color elegido queda por debajo de 3:1
  contra el fondo de cualquiera de los dos temas; la corrección, en cambio, se aplica siempre hasta llegar a 4,5:1. La función de cálculo es pura y se prueba en node.
- **Fin de línea:** solo afecta a los archivos nuevos. Los que ya existen conservan el suyo, como
  hace `eol.rs` desde la Fase 15.
- **Revisar al guardar:** ya existe (`auto_review`, `review_after_save()` tras escribir el disco,
  con la casilla `autorev` del menú Revisión, activada por defecto), pero no se guarda. Esta fase la
  guarda. La casilla del menú y la de Preferencias leen y escriben la misma preferencia, y el
  comportamiento al guardar no cambia.

### Código

| Opción | Valores | Por defecto |
|---|---|---|
| Tamaño de letra | 9–24 px | 13 |
| Tamaño de la tabulación | 1–8 | 2 |
| Usar tabuladores en lugar de espacios | casilla | Desactivada |
| Ajustar líneas largas | casilla | El valor que hoy guarda `tk-wrap-code`, o desactivada |
| Números de línea | casilla | Activada |
| Coloreado | casilla | Activada |
| Resaltar la etiqueta pareja | casilla | Activada |
| Cerrar etiquetas | Nunca / Al escribir `</` / Tras el `>` de apertura | Tras el `>` de apertura |
| Comillas automáticas | casilla | Activada |
| Llaves automáticas | casilla | Activada |
| Sugerencias | casilla | Activadas |
| Expandir abreviaturas con Tab | casilla | Activada |

- **El alto de línea** crece con la letra (unos 20/13 de ella). El número de línea, la capa de color
  y la medición de posiciones usan ese mismo valor, no los 20 px fijos de hoy.
- **La tabulación** gobierna a la vez el `tab-size` del cuadro, lo que inserta Tab, la sangría de
  Intro, la de `{|}` y la de los comandos de código que sangran.
- **Cerrar etiquetas:** hoy solo existe el modo «tras `>`». Esta fase añade «al escribir `</`»,
  que completa el nombre de la etiqueta abierta más cercana, y «Nunca».
- **Llaves automáticas:** hoy solo existe la expansión de `{|}` al pulsar Intro. Esta fase añade el
  cierre automático de `{`, `[` y `(` al teclearlos, igual que hoy `pairQuote` hace con las
  comillas.
- **Cierres automáticos:** las llaves y el cierre de etiquetas se comportan como hoy `pairQuote`:
  - un solo Ctrl+Z deshace lo tecleado y su cierre;
  - no actúan mientras hay una composición de texto en curso (IME).
- **Ajustar líneas largas:** la casilla que hay hoy en la vista de código lee y escribe esta
  preferencia. En `Prefs` la preferencia es un `Option<bool>`, y `None` quiere decir «aún sin
  migrar». Mientras sea `None`, la vista de código, en su `Ready`, manda una vez el valor de
  `tk-wrap-code` (o falso si no lo hay). Rust lo guarda y desde entonces solo cuenta lo guardado. La
  vista deja de usar el `localStorage`.

### CSS

| Opción | Valores | Por defecto |
|---|---|---|
| Sangrar con tabuladores | casilla | Desactivada |
| Tamaño de la sangría | 1–8 | 2 |
| Línea en blanco entre reglas | casilla | Desactivada |

Afectan solo al CSS que **escribe** Temiktli: reglas nuevas del diseñador CSS, Externalizar e
Insertar. Nunca reformatean el CSS que ya existe. Hoy esa sangría es de 2 espacios fijos.

### Vista

| Opción | Valores | Por defecto |
|---|---|---|
| Vista dividida | Debajo / Al lado | Debajo |
| Tamaño del lienzo, con la vista debajo | 15–75 % | 38 % |
| Tamaño del lienzo, con la vista al lado | 15–75 % | 45 % |

- La disposición (`Arrangement`) y el divisor (`Fractions`) existen, pero no se guardan. Esta fase
  los guarda en `config.json`, también cuando se cambian desde la barra o arrastrando el divisor.
  Se guardan los dos números, como ya hace `Fractions`. La ventana muestra los dos y siempre
  coincide con lo último que se eligió. En «solo código» o «solo lienzo» se conservan sin cambios.
- «Solo código» y «solo lienzo» siguen siendo modos de la barra. Si se cierra el programa en uno de
  ellos, al abrirlo vuelve a ese modo.

### Paneles

| Opción | Valores | Por defecto |
|---|---|---|
| Mostrar el panel lateral | casilla | Activada |
| Propiedades, DOM, Estilos, Insertar, Recursos, Archivos, Historial | una casilla por sección | Activadas |
| Mostrar el menú Snippets | casilla | Activada |

- **Sin panel lateral:** el lienzo y el código ocupan su ancho. El webview del panel sigue
  existiendo con ancho 0 y oculto, y `boxes()` recibe el ancho del panel como dato en lugar de la
  constante `PANEL_WIDTH_LOGICAL`. Las pruebas de `boxes()` cubren los dos casos.
  - **Para volver a mostrarlo** hay dos caminos: la ventana Preferencias y una casilla nueva
    «Panel lateral» en el menú Vista. Esa casilla es la misma preferencia.
- **Una sección oculta** desaparece del panel. Ocultar no es lo mismo que plegar, que sigue
  funcionando igual.
  - Si una sección tenía el foco, el foco pasa a la siguiente sección visible.
  - Las secciones no tienen otro estado «activo».
  - Si se ocultan las siete, el panel entero se oculta, como si no hubiera panel lateral, y la
    casilla «Mostrar el panel lateral» sigue marcada. Al volver a marcar una sección, el panel
    reaparece.
  - Lo que hoy lleva a una sección, como Seleccionar en el árbol o Insertar desde un menú, la vuelve
    a mostrar si está oculta y lo dice en la barra de estado.
- **Snippets** es un menú de la barra, no una sección del panel. La casilla oculta su botón.

## Guardado y arranque

- **`Config` gana un campo `prefs: Prefs`** con `#[serde(default)]`. Un `config.json` antiguo se lee
  con todos los valores por defecto, y un valor fuera de rango se sustituye por su valor por
  defecto.
- **Escritura:** la de siempre, leer, cambiar una parte y escribir, para no pisar los recientes ni
  los favoritos.
- **Al arrancar:** Rust lee las preferencias antes de crear las vistas y las pasa en la carga
  inicial, para que no se vea un parpadeo del tema o de la letra.
- **Sin carpeta de datos** (`storage_path()` es `None`): los cambios se aplican durante la sesión y
  la ventana avisa de que no se guardarán, con la misma idea que `status.language_no_storage`.

## Accesibilidad

- La lista de secciones es un `tablist` vertical, que se recorre con las flechas.
- Cada control tiene su etiqueta.
- La ventana se cierra con Esc.
- Todo funciona con el teclado.
- Los textos existen en los 7 idiomas.

## Pruebas

- **Rust:**
  - `Prefs` hace el viaje de ida y vuelta, y un archivo antiguo y valores fuera de rango dan los
    valores por defecto;
  - la disposición y el divisor guardados se recuperan al arrancar;
  - el fin de línea de un archivo nuevo sale de la preferencia;
  - el CSS escrito respeta la sangría elegida.
- **JS (node):**
  - la tabulación y el modo de cierre en la lógica de la vista de código;
  - el cálculo de contraste del acento.
- **e2e, un escenario nuevo «preferencias»:**
  - abrir la ventana con Ctrl+,;
  - cambiar la tabulación y comprobar que Tab inserta lo elegido;
  - ocultar números de línea y una sección del panel;
  - tema oscuro forzado;
  - reiniciar y comprobar que todo se conserva;
  - restablecer los valores por defecto.
- **Escenarios existentes que deben seguir verdes:** código, vista, página, insertar.

## No objetivos

- Lo que va a la Fase 17: la escala de la interfaz, el zoom del lienzo, el lienzo o el código
  primero, y los paquetes de idioma externos.
- Cambiar el idioma sin reiniciar.
- Atajos de teclado configurables.
- Exportar o importar las preferencias.

## Queda al criterio de quien lo construya

- El aspecto exacto de los controles, siguiendo `theme.css` y el boceto A.
- El tamaño de la ventana.
- Cómo viajan los mensajes, con un mensaje `SetPref { key, value }` o uno por opción.
- Qué vista necesita cada preferencia.
