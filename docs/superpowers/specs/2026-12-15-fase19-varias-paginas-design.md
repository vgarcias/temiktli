# Fase 19 — Varias páginas abiertas en pestañas y barra de enlazados

Fecha: 2026-12-15. Rama: `main`. Base: `894bf5e`.

## Por qué

Es lo último de Zahualli que sigue sin fase (`docs/fusion-paridad.md` §1, filas «Varios documentos
abiertos en pestañas» y «Barra de archivos relacionados»). El uso que importa al usuario es **saltar
entre las páginas de un sitio mientras lo monta**. Hoy abrir otra página reemplaza la actual (pregunta
por guardar y pierde el deshacer y las pestañas de código), lo que hace ese salto lento y caro.

Éxito: con `index.html`, `contacto.html` y `main.css` abiertos, el usuario pasa de una página a otra
con un clic, encuentra cada una como la dejó (selección, desplazamiento, deshacer), y un cambio sin
guardar en `main.css` se ve en el lienzo de cualquiera de las dos.

## Objetivos

1. **Una sola fila de pestañas** (decisión del usuario, como Zahualli): páginas (`.html`, `.htm`,
   `.dwt`, `.aspx`/`.ascx`/`.master` — lo que hoy se abre como documento con lienzo) y archivos de
   código (CSS, JS y los demás tipos de la Fase 8) mezclados en la misma fila, en el orden en que se
   abrieron. Punto de «cambios sin guardar» y botón cerrar por pestaña; clic central cierra; botón
   `+` = Nueva página (el diálogo Nuevo de la Fase 6). Sin reordenar por arrastre (Zahualli tampoco).
2. **El lienzo muestra la página activa.** Si la pestaña activa es un archivo de código, el lienzo
   sigue con la última página activa, y el CSS sin guardar se ve al momento (como hoy).
3. **Los archivos de código son del sitio, no de una página**: un único búfer por archivo, compartido
   por todas las páginas abiertas. Un cambio en `main.css` se refleja en el lienzo de cualquier página
   que lo enlace.
4. **Cada página conserva su estado** al cambiar de pestaña: documento, selección, desplazamiento del
   lienzo y del código, historial de deshacer (y el panel Historial), bloqueo de plantilla, Revisión.
   Volver a una página la deja como estaba.
5. **Barra de enlazados** bajo la fila de pestañas: los `<link rel="stylesheet" href>` y
   `<script src>` **locales** de la página activa (sin `://`, `//`, `data:` ni vacíos), resueltos
   contra la carpeta de la página, sin duplicados, en orden de aparición. Clic = abrir en pestaña (o
   activarla si ya está). Los que no existen en disco, en rojo y sin acción. Sin enlazados, la barra
   no ocupa sitio.
6. **Abrir no reemplaza**: abrir una página (diálogo, recientes, Archivos, argumento) añade pestaña;
   si ya está abierta, la activa.
7. **Cerrar con cambios pregunta** «Guardar / No guardar / Cancelar» — páginas **y** archivos de
   código (hoy un CSS sucio no se cierra y solo avisa en la barra de estado; eso cambia).
8. **Salir** pregunta una vez por todo lo que esté sin guardar (como hoy `confirm_discard`, pero sobre
   todas las pestañas).
9. **Paneles** Archivos, DOM, Historial, Revisión y Estilos siguen a la página activa (Archivos muestra
   el sitio de la página activa).
10. **Sin pestañas**: al cerrar la última, pantalla de inicio (la de la Fase 6).
11. **Sesión**: al arrancar sin argumento se reabren las pestañas de la última sesión, con la misma
    activa; las que ya no existen en disco se omiten sin error (aviso en la barra de estado si falta
    alguna). **Con argumento** (doble clic o «Abrir con» desde el explorador; decisión del usuario):
    se reabren igualmente las pestañas de la sesión y ese archivo se añade (o se activa, si ya
    estaba) como pestaña activa.

## No objetivos

- Varios lienzos vivos a la vez, o ver dos páginas lado a lado.
- Reordenar pestañas, fijarlas, agruparlas o separarlas en ventanas.
- Restaurar al arrancar el texto sin guardar (solo se reabren los archivos del disco).
- Regiones opcionales/repetibles de plantillas (sigue «pendiente de decidir»).

## Anti-objetivos (fallaría aunque funcione)

- Que cambiar de pestaña pierda la selección, el desplazamiento o el deshacer de una página.
- Que un CSS editado desde una página no se vea en otra que lo enlaza, o que haya dos búferes del
  mismo archivo.
- Que se pueda perder un cambio sin guardar sin pregunta previa (cerrar pestaña, salir, abrir).
- Regresiones en lo existente: plantillas `.dwt`, páginas de servidor, Reemplazar en el sitio,
  deshacer desde el panel Estilos, zoom, escala, preferencias.

## Restricciones

- Rust + wry/tao; un solo webview de lienzo servido por el protocolo `tk` (`serve`, `Shared`).
- Textos nuevos en los 7 locales (`handoff/i18n-tools/add_keys.py`); ningún texto de UI ni el doc de
  paridad nombra productos de terceros.
- TDD para la lógica pura; e2e nuevo `pestañas` (nombre de escenario sin tilde si el runner lo exige)
  y los e2e existentes en verde.
- `RUSTFLAGS="-D warnings" cargo test --workspace` en verde.
- Trabajar en `main`, commits locales con prefijo `shell:`/`core:`/`docs:`.

## Enfoques considerados

| Enfoque | Qué cuesta | Decisión |
|---|---|---|
| A. `Vec<Page>` + índice activo; todos los usos pasan por `self.cur()` | ~300 sitios, muchos a reescribir por choques de préstamo (métodos que usan la página y otras partes de `App` a la vez) | Descartado |
| **B. Página activa aparte**: lo de una página se agrupa en `struct Page`; la activa vive en `self.page`, las demás en `pages: Vec<Page>` (inactivas); cambiar = `mem::swap` | ~300 renombrados mecánicos (`self.doc` → `self.page.doc`), sin choques; lo que recorre todas las páginas (salir, guardar todo, buscar en lo abierto, abrir una ya abierta) mira `self.page` y `pages` | **Elegido** (por Claude; el usuario lo aprobó) |
| C. Un webview de lienzo por página | Memoria, y servir CSS sin guardar a varios lienzos | Descartado: el salto entre páginas no lo necesita |

## Diseño decidido

- **`Page`** agrupa el estado por página (inventario del reconocimiento; el constructor lo confirma
  leyendo `struct App`, main.rs ~1198): `doc`, `history`, `selection`, `path`, `root`, `dirty`,
  `doc_version`, `doc_eol`, `doc_bom`, `locks`, `lock_told`, `review`, `code_text`, `code_dirty`,
  `span_index`, `inner_cache`, `pending_goto`, `outline_sent`, `names_sent`, `probed_rules`,
  `matched_rules`, desplazamientos guardados (lienzo y código) y su parte del deshacer.
- **Global en `App`**: `text_files` (búferes del sitio compartidos), preferencias, zoom, escala,
  tema, recientes, portapapeles, `viewport` (ancho de prueba), el lienzo y `Shared`.
- **Cambio de pestaña de página**: guardar desplazamientos de la saliente, `mem::swap`, `sync_shared`
  (incluye `canvas_dir` de la nueva), recargar el lienzo, restaurar selección y desplazamientos,
  reenviar paneles. Activar un archivo de código no cambia `self.page`.
- **Fila de pestañas**: la barra `#tabs` de `code.html` (hoy `{main, files, active}` con la principal
  no cerrable) pasa a una lista única de pestañas (páginas y archivos), todas cerrables. Ubicación
  visual: donde mejor sirva a «una sola fila sobre lienzo y código» — ver «Para el constructor».
- **Recientes**: cada página abierta cuenta como abierta (`remember_current` al abrirla); la sesión
  (lista de pestañas + activa) se guarda en `config.json` (o junto a los recientes) al cambiar.
- **Reemplazar en el sitio**: un `.html` abierto como página se edita en su `Page` (con deshacer);
  los no abiertos siguen como hoy (búferes sin guardar).

## Decisiones de Claude tras la revisión del constructor

- **Sitios distintos a la vez: se permiten.** Los búferes compartidos (`TextBuf`, `TextEdit`,
  `active_file`, overrides de `Shared`) se identifican por **ruta absoluta** (normalizada), no por
  `rel` respecto a `self.root`; `rel` queda solo para mostrar. Así `main.css` de dos sitios son dos
  pestañas, y el mismo archivo alcanzado desde dos páginas es una sola. Archivos y Reemplazar en el
  sitio usan la raíz de la página activa.
- **Los `.html` que toca Reemplazar en el sitio sin estar abiertos se abren como páginas** (pestaña
  de página inactiva, con los cambios sin guardar y deshacer), en vez de como búfer de texto. Así
  `text_files` nunca contiene páginas y no puede haber dos búferes del mismo archivo; «abrir una ya
  abierta» solo mira las páginas.
- **Guardar (Ctrl+S) guarda la pestaña activa** (página o archivo). Se añade **Guardar todo**
  (Archivo → Guardar todo, Ctrl+Alt+S) que guarda todas las páginas y archivos sucios. Al cerrar una
  pestaña, «Guardar» guarda esa pestaña; al salir, el diálogo nombra cuántas hay sin guardar y
  «Guardar» guarda todas.
- **Páginas sin ruta**: puede haber varias («Sin título 1», «Sin título 2»…, numeración por sesión).
  No entran en la sesión guardada. «Guardar como» sobre un archivo abierto en otra pestaña se rechaza
  con un aviso («ya está abierto en otra pestaña»). Un renombrado externo (fuera de Temiktli) de una
  página abierta queda como hoy, fuera de alcance.
- **«Sin pestañas» no usa `Option`**: `self.page` siempre existe; al cerrar la última pestaña queda
  una página en blanco **de relleno** (como el arranque actual con pantalla de inicio), marcada como
  tal: no se dibuja como pestaña, no cuenta para `any_dirty` ni para la sesión, y abrir cualquier
  página la sustituye. Editarla (escribir en el lienzo) la convierte en «Sin título N» real.

## Para el constructor (decide y anota)

- **Deshacer de archivos compartidos.** Hoy hay un registro único `undo_log` con `Step::Doc` y
  `Step::Text` (33 usos) y el panel Estilos se deshace desde el lienzo. Con búferes compartidos hay que
  elegir dónde vive el deshacer de un CSS. Restricción: que Ctrl+Z tras un cambio hecho desde el panel
  Estilos lo siga deshaciendo, y que no se pueda deshacer en una página un cambio de CSS sin que se
  vea en las demás.
- Dónde dibujar la fila de pestañas (en `code.html`, en la franja superior o en un webview propio) de
  modo que se vea también con la disposición «solo lienzo».
- Tope de pestañas o desplazamiento horizontal cuando no caben.
- Qué hacer si el archivo de una pestaña se borra o renombra desde Archivos (hoy los recientes ya lo
  siguen, Fase 6).
- Atajos Ctrl+Tab / Ctrl+Mayús+Tab y Ctrl+W.
