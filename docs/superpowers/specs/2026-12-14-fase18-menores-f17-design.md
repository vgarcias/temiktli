# Fase 18: los menores diferidos de la Fase 17

Fecha: 2026-12-14. Parte de `main` en 383b844 (v0.4.0).

## Para qué

Cerrar todos los menores que quedaron abiertos en la Fase 17 antes de empezar una fase nueva. Son los
25 diferidos de `final-review.md`, más N1 y N2 de `final-rereview.md`. Los detalles de cada hallazgo
están en `.superpowers/sdd/2026-12-13-fase17-escala-zoom-idiomas/` (`task-N-review.md`,
`task-3-rereview-1.md`, `final-review.md`, `final-rereview.md`).

## Objetivos, no objetivos y antiobjetivos

- **Objetivos:** cada hallazgo de la lista de abajo queda arreglado, o bien probado, documentado o
  descartado con un motivo escrito.
- **No objetivos:**
  - El divisor con teclado (accesibilidad), que es su propio tema.
  - Las comprobaciones a mano en Linux.
  - Funciones nuevas.
- **Antiobjetivos:**
  - Que cambie algo con los valores de serie (escala 100, zoom 100, un monitor).
  - Que se rompa un e2e que hoy pasa.
  - Textos con nombres de productos de terceros.

## Restricciones

- Los textos nuevos van en los 7 locales con `handoff/i18n-tools/add_keys.py`.
- No se añaden crates.
- Ningún asset lleva el inicio de comentario HTML ni el cierre de script dentro de un script.
- Las reglas del e2e siguen igual: hacer `cargo build` antes, nunca «diálogos» y nunca dos e2e a la
  vez.
- `RUSTFLAGS="-D warnings" cargo test --workspace` sigue en verde, y clippy no empeora (14/6/7).

## Enfoques

1. **Una fase pequeña, como la F16 y la F17 (elegido).** Spec corta, plan de unas 6 tareas por zona
   y un subagente por tarea, con revisión por tarea y revisión final. Es más lento, pero los
   arreglos de ventanas y de teclado se revisan por separado.
2. **Arreglos directos en commits por zona**, sin revisión independiente. Es más rápido y menos
   seguro.
3. **Varias fases:** se descartó, porque son detalles sueltos.

## Decisiones

- **N1 (el ancho de prueba no cabe):** aviso en la barra de estado, junto a «Zoom: N %», con la
  forma «768 px → 600 px». El segundo número es el ancho en px CSS que ve la página de verdad. Solo
  se muestra cuando hay recorte. Va en los 7 locales.
- **Submenús al 160 %:** se quita `MAX_BOTTOM = 640` y se usa el alto disponible de verdad, en px
  CSS de la vista del menú. Un submenú nunca pasa del borde inferior de la ventana principal. Si no
  cabe entero, se desplaza dentro de sí mismo.
- **Varios monitores** (T3 N1–N3 y N2 final): el mínimo, el recolocado (`fit_window_to_screen`) y el
  centrado de Preferencias usan el área útil del monitor en el que está la ventana, no la del
  principal. Además, Preferencias se recorta a esa área antes de colocarla.
- **Atajos de zoom** (T4 M2): se decide por `e.key`. `e.code` solo se usa cuando `key` no es un
  carácter imprimible (por ejemplo, una tecla muerta o un nombre de tecla). Así, en español, Ctrl+'
  deja de alejar y Ctrl+Mayús+0 deja de acercar.
- **Rueda** (T4 M7): el zoom se aplica en cada paso. `config.json` se guarda una sola vez, cuando
  la rueda lleva un rato quieta (~400 ms) o al salir.
- **Aviso de idioma ausente:** nombra el idioma que se usa de verdad
  («…«eo»; se usa English.»), con el nombre que da `language_names()`.

## La lista

**Tarea 1 (`prefs.rs`)**
- T1-M1: el comentario de `percent` dice que los extremos deben ser múltiplos de 10.
- T1-M2: `step_zoom` vuelve a la rejilla de 10 aunque el valor se haya asignado a mano.
- T1-M3: pruebas de `percent` con un negativo, un decimal, `null` y 125 → 130, y de `step_zoom`
  desde 100 con +1 y con −1.

**Tarea 2 (`i18n.rs`)**
- T2-M2: una sola implementación de `ACTIVE` (`RwLock`). Las pruebas que cambian el idioma se
  serializan con el candado de pruebas que ya existe.
- T2-M3: un comentario explica que un `en.json` externo no corrige `FALLBACK`.
- T2-M4: los códigos se comparan sin distinguir mayúsculas («ES» repite a «es» y gana el primero), y
  los archivos se ordenan sin distinguir mayúsculas.

**Tarea 3 (ventanas)**
- T3-M2: los comentarios de `Layout` y de `boxes` mencionan «Código primero».
- T3-M3 y T3-M4: la prueba `the_smallest_window_fits_at_160` pierde el bucle de un elemento. Se
  refuerza comprobando que la fila de menús cabe en la barra al 160 % (ancho mínimo ≥ lo que pide
  la fila), no solo que las zonas son positivas.
- T3-M5: al cerrar Preferencias se olvida su `WindowId` en la clave de `sync_windows`, para que la
  principal no se vuelva a sincronizar.
- T3-N1, N2 y N3: varios monitores; ver Decisiones.
- T3-N4: pruebas puras del recorte por pantalla, con el monitor en el que está la ventana.

**Tarea 4 (zoom y atajos)**
- T4-M1: `zoomKey` vive en un solo sitio (el script que ya se inyecta en todas las vistas). La
  prueba por texto pasa a comprobar que cada vista lo usa.
- T4-M2: ver Decisiones.
- T4-M3: en la vista de código, el atajo funciona con el foco en cualquier parte de la vista
  (buscar, reemplazar, ir a línea, pestañas).
- T4-M4: en el menú, el atajo envía `ZoomCanvas` sin cerrar el editor de fragmentos.
- T4-M5: `fitStatus` se vuelve a ejecutar cuando `#zoomtag` aparece o desaparece (y con el aviso
  nuevo de N1).
- T4-M6: el destello `.fresh` solo anima el aviso (`span:first-child`).
- T4-M7: ver Decisiones.
- T4-M8: en inglés, «Zoom: 150%», sin espacio. El e2e comprueba solo el número.
- T4-M9: el e2e prueba también el `+` real (NumpadAdd), Ctrl+rueda y Vista → Zoom.
- T4-M10: las sesiones CDP del e2e se cierran (`detach`).

**Tarea 5 (Preferencias e idiomas)**
- T5-M3: un texto propio para «no se pudo abrir la carpeta».
- T5-M4: «ya existe» no sale en rojo y ofrece «Abrir carpeta».
- T5-M5: se rechazan los nombres de dispositivo de Windows (`CON`, `PRN`, `AUX`, `NUL`,
  `COM1`–`COM9`, `LPT1`–`LPT9`, sin distinguir mayúsculas) como código de plantilla y de archivo.
- T5-M6: `languages_dir` se calcula una vez (o se deduce de `config_path`), no en cada
  `push_prefs`.
- T5-M7: el comentario `///` vuelve encima de `prefs_window_json`, y se quita
  `#prefs-template[hidden]`.

**Tarea 6 (menús y e2e)**
- T6-M1: en `showSub`, `top` nunca es negativo, y el submenú se recoloca al desplazar la lista
  (escucha de `scroll`).
- T6-M2: `.list` lleva `overflow-x: hidden` explícito, y se revisa que nada con sombra o foco quede
  recortado.
- T6-M3: el criterio `outside` del e2e comprueba también que cada control quepa en el ancho de su
  zona, aunque la zona se desplace en vertical.
- T6-M4: estilo (`&& document`), y `resize.ps1` comprueba lo que devuelve `SetWindowPos`; el e2e
  comprueba el código de salida.
- `MAX_BOTTOM`: ver Decisiones.

**Re-revisión final**
- N1: ver Decisiones.
- N2: ver Decisiones (Preferencias recortada al área del monitor).

**Fuera de las revisiones, pero acordado**
- El aviso de idioma ausente nombra el idioma; ver Decisiones.

## Pruebas

- Pruebas Rust puras para: `percent` y `step_zoom`, los códigos (mayúsculas y dispositivos), el
  recorte por monitor, la colocación de Preferencias y el texto del aviso de recorte.
- e2e:
  - `zoom`: el `+` real, la rueda, Vista → Zoom, «150» sin depender del espacio, y que el guardado
    de la rueda ocurre una sola vez.
  - `escala`: un submenú largo al 160 % con la ventana mínima no pasa de la ventana.
  - `preferencias`: «ya existe» sin rojo y con «Abrir carpeta», y `CON` rechazado.
  - `vista`: con un ancho de prueba que no cabe, el aviso «→» aparece; con uno que cabe, no.
- Varios monitores: no hay e2e posible. Queda la prueba pura y la comprobación a mano.

## Para quien construya

- El reparto exacto en tareas, el orden y los nombres de funciones y claves.
- Cómo pasa Rust a la vista del menú el alto disponible.
- Si un hallazgo resulta no reproducirse o ya está arreglado en `main`, se anota en el registro con
  el motivo y no se toca.
