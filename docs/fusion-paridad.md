# Fusión Temiktli + Zahualli: paridad de funciones

Rama: `main` (la de la fusión, `fusion`, ya se integró). Base: Temiktli (`crates/temiktli-core`, `crates/temiktli-shell`). Origen de
funciones: Zahualli (`app/`, solo lectura).

**Método.** Leído del código real de ambos repos (no de palabras clave). Los módulos
`css.rs`, `html.rs`, `doc.rs`, `data.rs` y `settings.rs` de Zahualli y sus equivalentes en
Temiktli se leyeron completos; las interfaces (`main.rs` + `assets/*` de Temiktli,
`app.rs` + `ui_*.rs` + `preview.rs` de Zahualli) se inventariaron función por función y los
puntos que afectan al plan se verificaron a mano (se citan con `archivo:línea`).

**Excluido por regla.** No se copia nada de `app/MECHANICS.md`, `app/mechanics.json`,
`capture/` ni `craft.json` de Zahualli. Tampoco `investigation.cany/`. Ningún texto
importado debe nombrar productos de terceros; las cadenas de Zahualli que lo hagan se
reescriben.

**Leyenda de estado**

| Estado | Significado |
|---|---|
| ✅ Temiktli | Ya existe en Temiktli; se conserva su versión. |
| 🔁 Fase N | Falta en Temiktli; se migra en la fase indicada del plan. |
| ➕ Completar | Existe en Temiktli pero más limitado; se amplía con la idea de Zahualli. |
| ❓ Sin fase | Existe solo en Zahualli y el plan no le asignaba fase. Ya no queda ninguna (§3.4). |
| ⛔ No migrar | Zahualli lo tiene pero no aporta (equivalente mejor en Temiktli, o es un stub). |

---

## 1. Tabla de paridad

### 1.1 Documentos y archivos

| Función | Temiktli | Zahualli | Estado |
|---|---|---|---|
| Abrir / Guardar / Guardar como (HTML) | Sí (`pages.rs::open_page`, `saving.rs::save_tab`) | Sí | ✅ Temiktli |
| Guardado que conserva el formato | Sí: parchea el texto original y verifica (`source.rs`, `Document::to_saved_html`). Desde la Fase 9, una página con `\r\n` los conserva también editada desde la vista de código o reemplazada desde Buscar (`eol.rs`) | Guarda el búfer tal cual, pero normaliza fin de línea a CRLF y decodifica con pérdida (`doc.rs:70`, `settings.rs:95`) | ✅ Temiktli |
| Copia del original antes de la primera sobrescritura | Sí, fuera del sitio: en `backups`, dentro de la carpeta de datos, con la ruta completa del archivo (`backups.rs`). **Archivo** abre esa carpeta y muda allí las `.bak` que quedaron junto a los archivos | No | ✅ Temiktli (fuera del sitio desde la Fase 9; antes, una `.bak` junto al archivo) |
| Aviso de cambios sin guardar | Sí, incluido documento sin nombre | Sí, pero omite documentos sin nombre al salir | ✅ Temiktli (desde la Fase 19, por pestaña: al cerrar una con cambios pregunta Guardar / No guardar / Cancelar, y al salir hace una sola pregunta por todo lo pendiente) |
| Varios documentos abiertos en pestañas | Sí: una sola fila de pestañas en la franja superior con las páginas y los archivos de código, en orden de apertura, con punto de cambios y botón de cerrar (el clic central también cierra). Cada página conserva su documento, selección, desplazamiento, deshacer, bloqueo de plantilla y revisión; el lienzo muestra la página activa. **Archivo → Guardar todo** (Ctrl+Alt+S) guarda todas las pestañas con cambios; Ctrl+S guarda la activa; Ctrl+Tab, Ctrl+Mayús+Tab y Ctrl+W recorren y cierran pestañas; el botón `+` abre el diálogo Nuevo. «Reemplazar en el sitio» abre como páginas las que cambia. Las páginas sin guardar son «Sin título N» | Sí (`ui_main.rs:776-834`) | ✅ Hecho en la Fase 19 (`tabs.rs`; e2e `pestañas`) |
| Editar otros tipos (JS, PHP, JSON, XML, SVG, LESS/SCSS, TXT, C#, VB) | Sí, en pestañas de la vista de código: `.js .mjs .json .xml .svg .less .scss .php .txt .md .cs .vb`, además de `.css` y las páginas (`filekind.rs`) | Sí, 12 tipos (`data.rs:282`) | ✅ Hecho en la Fase 8 (`.cs` y `.vb` se añadieron en la Fase 15). Solo archivos del sitio y de hasta 1 MB (las hojas y las páginas, sin tope). Color aproximado: JS y JSON con su lector, XML y SVG como marcado, LESS y SCSS como CSS, C# y VB con su lector, PHP con el HTML de alrededor (Fase 23), TXT y MD sin color. Solo las hojas `.css` llegan al lienzo desde su pestaña; un `.svg` abierto se sigue sirviendo del disco, como imagen |
| Páginas de servidor (.aspx, .ascx, .master) | Sí: se abren como páginas, con lienzo y vista de código, desde Archivos, Abrir, Recientes y Buscar en el sitio. El código de servidor (bloques `<% … %>` y etiquetas con prefijo, como `asp:`) no se dibuja y se conserva letra por letra al guardar, con su BOM y sus fines de línea; desde el diseño no se puede cambiar, solo desde la vista de código. Una página de contenido solo se edita dentro de sus regiones (`server.rs`, `source.rs`) | No (petición externa, incidencia n.º 1) | ✅ Hecha en la Fase 15, fuera de la paridad. Límites: los controles no se dibujan ni salen en el árbol; una página de contenido se ve sin su página maestra; Limpiar, Indentar, Reducir, plantillas y vista previa en el navegador no se ofrecen; sin color ni sugerencias para el C# o el VB de dentro de un bloque; no se crean desde Archivos |
| Diálogo Nuevo con maquetas iniciales (5) | No: página en blanco | Sí (`data.rs:314-334`) | ✅ Hecho en la Fase 6: **Archivo → Nuevo** y la pantalla de inicio ofrecen cuatro maquetas (en blanco, básica, dos columnas y portada), con el texto de ejemplo siempre en inglés y `lang="en"` en las cuatro, también la página en blanco (`starters.rs`). La que dependía de un framework CSS externo no se portó |
| Pantalla de inicio con recientes | No | Sí (`ui_main.rs:711-772`) | ✅ Hecho en la Fase 6; desde la Fase 19, al arrancar se reabren las pestañas de la última sesión (ver la fila de la sesión, más abajo) y, si no hay nada que reabrir, aparece la pantalla de inicio (recientes, Nuevo y Abrir), que se cierra con Esc |
| Archivos recientes | No | Sí, 12 (`settings.rs:237`) | ✅ Hecho en la Fase 6: 12, en **Archivo → Recientes** (con «Vaciar lista») y en la pantalla de inicio. Cada uno guarda la raíz de su sitio y la restaura al reabrirlo (`recent.rs`, en `config.json`) |
| Revertir al disco | No | Sí (`app.rs:653`) | ✅ Hecho en la Fase 6: **Archivo → Revertir al disco** vuelve a leer el documento (solo él: las hojas abiertas no se tocan), vacía su historial y pregunta antes si hay cambios sin guardar |
| Barra de archivos relacionados (CSS/JS enlazados) | Sí: bajo las pestañas, una fila con las hojas `<link rel="stylesheet">` y los `<script src>` locales de la página activa (resueltos contra su carpeta, sin duplicados: el mismo archivo escrito de dos maneras sale una vez, en orden); un clic abre o activa su pestaña; los que no existen, o están fuera de la carpeta del sitio, salen en rojo y sin acción. Sin enlazados, la fila no ocupa sitio | Sí (`app.rs:1070`) | ✅ Hecho en la Fase 19 (e2e `pestañas`) |
| Sesión: reabrir las pestañas al arrancar | Sí: `config.json` guarda las pestañas con archivo (no las páginas sin guardar), cada pestaña con la raíz de su sitio (un archivo de código, la de una página abierta que lo contiene o su carpeta: se reabre aunque no quede ninguna página delante), y cuál estaba activa; se actualiza al abrir, cerrar o activar una pestaña. Al arrancar se reabren en su orden con la misma activa, se omiten (con aviso) los archivos que ya no existen y un archivo pasado como argumento se añade como pestaña activa, sin duplicarla | No | ✅ Hecho en la Fase 19, fuera de la paridad (e2e `pestañas`) |
| Vincular hoja de estilo | Sí (`main.rs::link_css`, botón Link en Archivos) | Sí | ✅ Temiktli |
| Importar CSV/TSV como tabla; exportar tabla a CSV | Sí: **Etiquetas → Tabla desde CSV…** (UTF-8, separador `,` `;` o tabulador, primera fila como cabecera) y **Edición → Exportar tabla a CSV…** (UTF-8 con BOM, con copia del original si el archivo existe) (`csv.rs`) | Sí (`ui_main.rs:572, 591`) | ✅ Hecho en la Fase 12 |
| Propiedades de página (título, fuente, colores) | Sí: **Archivo → Propiedades de página…**, un formulario en el menú; la fuente y los colores van a las reglas `body` y `a` de la primera hoja `.css` del sitio enlazada (si no hay, a un `<style>`), y solo se escribe lo que se cambió | Sí (`app.rs:1169-1198`) | ✅ Hecho en la Fase 12 |
| Externalizar JavaScript | Sí: **Edición → Externalizar JavaScript…** pasa el código de un `<script>` a un `.js` del sitio (pestaña sin guardar) y deja el `<script>` con `src`, con sus demás atributos | Sí (`ui_main.rs:519`) | ✅ Hecho en la Fase 12 |
| Vista previa en navegador externo | Sí: **Archivo → Vista previa en el navegador** (F12) guarda como Ctrl+S y abre la página con el navegador predeterminado; no en plantillas | Sí, F12 (`app.rs:1033`) | ✅ Hecho en la Fase 12 |

### 1.2 Sitios

| Función | Temiktli | Zahualli | Estado |
|---|---|---|---|
| Concepto de sitio | Implícito: carpeta del documento abierto (`main.rs::site_layout`) | Explícito: nombre + carpeta raíz guardados (`settings.rs:9`) | ✅ Temiktli (decidido: sitio implícito, §3.7) |
| Gestor de sitios (nuevo, editar, quitar, cambiar) | No | Sí (`ui_dialogs.rs:425, 464`) | ⛔ No migrar (decidido: sitio implícito) |
| Árbol de archivos del sitio | Sí, prof. ≤4, ≤800 entradas (`site.rs::list_site`) | Sí, perezoso, ≤20 000 | ✅ Temiktli |
| Nuevo archivo / carpeta | Sí: los tipos de la tabla de `filekind.rs` menos `.dwt` (`site::new_file_target`); nacen vacíos, salvo las páginas, las hojas y los `.svg` | Sí, cualquier tipo | ✅ Temiktli (tipos ampliados en la Fase 8) |
| Renombrar con reescritura de enlaces | Sí, en disco y búferes (`relink.rs`, `fileops.rs::plan_rename` y `apply_rename`) | Renombra sin tocar enlaces | ✅ Temiktli |
| Borrar a la papelera con análisis de impacto | Sí (`fileops.rs::impact` y `delete_to_trash`) | Borra con confirmación simple | ✅ Temiktli |
| Insertar imagen / enlace desde Archivos | Imagen sí (`main.rs::insert_image`) | Enlace a cualquier archivo, según tipo | ✅ Completado (Fase 3): el panel Recursos inserta imágenes, vídeo/audio y scripts y vincula hojas |
| Localizar archivo actual en el árbol | No | Sí (`ui_main.rs:364`) | ✅ Hecho en la Fase 6: botón en la cabecera de Archivos; despliega las carpetas del documento y destaca su fila |

### 1.3 Plantillas con regiones editables

| Función | Temiktli | Zahualli | Estado |
|---|---|---|---|
| Guardar como plantilla (`Templates/*.dwt`) | No (verificado: sin `TemplateBegin`/`InstanceBegin`) | Sí (`app.rs:1200-1232`) | ✅ Migrado: Archivo → Guardar como plantilla (cuerpo, título y hueco en `<head>` editables; enlaces reescritos) |
| Insertar región editable / opcional / repetible | No | Inserta el marcado (`data.rs:117-121`) | ✅ Editable: Edición → Región editable…; las opcionales y repetibles se insertan como piezas de Insertar → Plantillas y se entienden (fila de abajo) |
| Nueva página desde plantilla | No | Sí (`tools.rs:276`) | ✅ Migrado: Archivo → Nueva página desde plantilla (enlaces reescritos con `relink::rebase`) |
| Actualizar páginas al guardar la plantilla | No | Sí, escribe en disco sin deshacer (`tools.rs:311`, `app.rs:586`) | ✅ Migrado: al guardar la plantilla, las páginas quedan como pestañas sin guardar y deshacibles; avisa del contenido que se perdería |
| Bloqueo de lo no editable en las instancias | No | **No** (no hay código que lo imponga) | ✅ Hecho en la Fase 5: las órdenes que cambian algo fuera de las regiones se deshacen y se explica por qué (también lo escrito en la vista de código); el lienzo no ofrece editar ni arrastrar lo bloqueado. Guardar como plantilla sí puede cambiar las marcas |
| Regiones opcionales / repetibles con lógica | No | **No**: solo editables (`tools.rs:276-308`) | ✅ Compatibilidad (Fase 29): parámetros, `TemplateBeginIf cond="p"`/`"!p"`, repetibles con sus entradas, `@@(p)@@` y `@@(_index)@@` al crear y actualizar; las páginas de Dreamweaver se leen y se bloquean. Sin editor de parámetros ni de entradas; otras expresiones se rechazan nombrándolas |

### 1.4 Edición visual (lienzo)

| Función | Temiktli | Zahualli | Estado |
|---|---|---|---|
| Renderizado | WebView real (wry) | Renderizador propio en egui, subconjunto de CSS (`preview.rs`) | ✅ Temiktli |
| Seleccionar elemento con clic | Sí (`editor-inject.js`, `pick`) | Sí | ✅ Temiktli. Su etiqueta se marca en la vista de código, también con Buscar abierto; si hay un archivo activo (una hoja, un `.js`), se pasa a la pestaña de la página (e2e `selección`) |
| Editar texto en el lienzo | Sí, doble clic o Intro, con formato en los bloques (`richwrite.js`, `richedit.rs`; Fase 43) | No | ✅ Temiktli |
| Arrastrar para mover, con validación de anidado | Sí (`tags.rs`, `resolve_drop` y `accepts_child`) | No | ✅ Temiktli |
| Navegar y mover por teclado (Alt+flechas) | Sí | No | ✅ Temiktli |
| Copiar / pegar elementos | Sí, texto original (`Document::outer_source`). También lo copiado en otro programa, con formato o solo el texto (Fases 38 y 41, §6.2) | Pegar es un stub (`ui_main.rs:151`) | ✅ Temiktli |
| Anchos de vista (375/414/768/1024/1280/completo) | Sí | Sí (+414, 1280) | ✅ Hecho en la Fase 23: 414 y 1280 en Vista → Ancho de prueba; la barra sigue con cuatro botones (414 marca el de móvil y 1280 el de escritorio, y su ayuda dice el ancho real). El zoom 0,5–1,5 ya está (Fase 17); con un ancho de prueba, el marco mide ancho × escala × zoom y la página sigue viendo el ancho anunciado; si el marco no cabe en el lienzo, la franja de la barra lo avisa («1024 px → 341 px») |
| Disposición código/lienzo | 4 disposiciones, divisor 15–75 % (se guarda desde la Fase 16) | Código / dividida / en vivo, orientación y tamaño guardados | ✅ Temiktli (la disposición y el divisor se guardan desde la Fase 16) |

### 1.5 Vista de código

| Función | Temiktli | Zahualli | Estado |
|---|---|---|---|
| Resaltado de sintaxis | HTML, CSS, JS (embebido y en archivos `.js`), JSON, XML/SVG; LESS/SCSS con el lector de CSS; C# y VB (archivos `.cs` y `.vb`); los bloques `<% … %>` de una página de servidor, en un color propio; PHP con el HTML de alrededor; TXT y MD sin color (`highlight.js`) | + PHP, JSON, XML, LESS/SCSS | ✅ Temiktli (ampliado en la Fase 8; lector propio de PHP en la Fase 23: bloques también entre atributos, en valores, `<style>` y `<script>`, heredoc y nowdoc; los de LESS y SCSS, aplazados; C#, VB y los bloques de servidor, en la Fase 15) |
| Autocompletado | Sí (`complete.js`) | Sí (`app.rs:1488-1584`) | ✅ Temiktli |
| Cierre automático de etiquetas, comillas, llaves | Sí (`code.html`, `autoClose`) | Sí, configurable (modos 0/1/2) | ✅ Temiktli |
| **Expandir abreviatura con Tab** | **No** (verificado) | Sí (`emmet.rs`) | ✅ Migrado: core en Fase 1, Tab en la vista de código HTML en Fase 2 |
| Comentar / descomentar | No | Sí, según lenguaje (`app.rs:904`) | ✅ Hecho en la Fase 7: **Ctrl+/** y **Edición → Código**. En HTML y CSS, un solo comentario para las líneas elegidas; dentro de un `<script>`, `//` por línea. Lo que ya contiene un comentario, o mezcla HTML con parte de un `<style>` o un `<script>`, no se comenta: se avisa en la barra de estado (`codeops.js`) |
| Seleccionar padre / hijo, equilibrar llaves | Padre/hijo en lienzo (Alt+flechas) | En código (`app.rs:840-867`) | ✅ Hecho en la Fase 7: en el código, **Alt+↑** y **Alt+↓** seleccionan la etiqueta que rodea a la selección y la primera de dentro (solo en HTML), y **Ctrl+M** crece hasta el par de `()`, `[]` o `{}` que la rodea (en CSS y en JS, sin contar los de dentro de cadenas y comentarios; con el cursor en el HTML cuentan todos los del documento). En el lienzo, Alt+flechas siguen como estaban |
| Duplicar línea, cambiar mayúsculas, ir a línea | No | Sí | ✅ Hecho en la Fase 7: **Ctrl+D**, **Ctrl+Mayús+U** / **Ctrl+U** (la selección o la palabra del cursor) y **Ctrl+G**, que abre una barra donde se escribe `línea` o `línea:columna`. Cada cambio se deshace con un solo Ctrl+Z |
| Editor rápido de etiqueta (Ctrl+T) | Propiedades cubre atributos | Sí (`ui_dialogs.rs:560`) | ⛔ No migrar (equivalente) |
| Resaltar etiqueta pareja | No | Sí (`ui_main.rs:1114`) | ✅ Hecho en la Fase 7: con el cursor en el nombre de una etiqueta se recuadran ese nombre y el de su pareja. Las coincidencias de Buscar y la marca del elemento elegido en el lienzo tienen preferencia, y por encima de 20 000 000 de caracteres no se calcula (eran 300 000 hasta la 0.8.0 y 3 000 000 en la 0.8.1); en un archivo grande se lee a trozos, sin parar el teclado |
| Formatear fuente | Indentar/Reducir la pestaña activa: HTML (con el CSS de sus `<style>`), CSS, LESS, SCSS y JSON (`reformat.rs`, `fmtcss.rs`, `fmtjson.rs`) | HTML (espacios, ignora tabulaciones), CSS, JSON | ✅ Temiktli (CSS y JSON en la Fase 24: solo cambian los espacios y, al reducir, los comentarios, salvo `/*! */`; lo que no se entiende no se toca y la barra dice la línea) |

### 1.6 Buscar y reemplazar

| Función | Temiktli | Zahualli | Estado |
|---|---|---|---|
| En el documento (mayúsculas, palabra, regex) | Sí (`find.js`, `code.html` `runFind`) | Sí | ✅ Temiktli |
| **Buscar en los archivos del sitio** | **Sí** (`search_site` y `search_order` en `main.rs`): los tipos de la tabla de `filekind.rs`, 1 MB/archivo, 8 MB total; las páginas y las hojas se leen primero | Sí, más extensiones, también en carpeta elegida | ✅ Temiktli (extensiones ampliadas en la Fase 8; buscar y reemplazar) |
| **Reemplazar en los archivos del sitio** | **Parcial** antes de la Fase 2: CSS y el HTML abierto; los demás .html se omitían | Escribe en disco sin deshacer e ignora cambios sin guardar | ✅ Completado (Fase 2): los `.html` no abiertos quedan como pestañas sin guardar, deshacibles |
| Ámbito "documentos abiertos" | Sí: «Pestañas abiertas» en el menú Buscar, también las de otro sitio y las que no tienen archivo (`open_texts` en `main.rs`) | Sí | ✅ Hecho en la Fase 21 (e2e `buscar`) |

### 1.7 Paneles

| Función | Temiktli | Zahualli | Estado |
|---|---|---|---|
| Propiedades / atributos | Sí, con HTML interior editable (`panel.html`, sección `props`) | Sí, campos por tipo de elemento (a, img, form, table, media…) | ✅ Temiktli, con campos por tipo, «Clases…», Formato y «+ Fila» (Fase 28) |
| Estilos que aplican al elemento | Sí: reglas que casan, edición de declaraciones (`panel.html`, sección `styles`) | — | ✅ Temiktli |
| **CSS Designer** (fuentes, @media, selectores, propiedades por grupos) | Parcial: no crea reglas ni selectores, ni lista @media | Sí (`ui_panels.rs:564-833`) | ✅ Migrado: panel Estilos → «Todas las reglas» (hoja, @media, filtro, añadir/renombrar/quitar reglas, grupos, color); API `add_rule`/`remove_rule`/`set_selector` en el core |
| **Assets** (imágenes, colores, URL, multimedia, scripts) | **No** | Sí (`tools.rs:334-362`, `ui_panels.rs:272-347`) | ✅ Migrado: panel Recursos (+ fuentes y hojas; colores solo de valores CSS) |
| Insertar | 8 + 16 etiquetas; menú de 17 categorías con anidado válido (`tags.rs`) | ~120 elementos en 7 categorías, favoritos | ✅ Hecho en la Fase 13: el panel Insertar tiene Comunes (las etiquetas de siempre), los 7 grupos del catálogo (127 piezas: HTML, Formulario, Plantillas, Rejilla, Widgets móviles, Widgets de interfaz y PHP) y Favoritos, con estrella por pieza; recuerda la categoría y los favoritos en `config.json`. Una pieza va al cursor de la vista de código o al árbol del lienzo según la última vista con el foco (o la única visible): si envuelve, rodea la selección; las de `<head>` van al `<head>`; las de PHP solo se insertan en el código (en el lienzo avisan) |
| Snippets | 5 de serie + del usuario (`snippets.rs`) | ~64 de serie en 9 carpetas + del usuario, con envoltura antes/después | ✅ Hecho en la Fase 13: 69 de serie en 10 carpetas (HTML, CSS, Efectos CSS, Animaciones y transiciones, JavaScript, PHP, Preprocesador, Diseño adaptable, Rejilla y Temiktli) y los del usuario con carpeta, descripción y envoltura (antes/después). El menú Snippets tiene carpetas como submenús, filtro y vista previa; Nuevo y Editar abren un formulario dentro del menú. Un `snippets.json` anterior se lee igual |
| Árbol DOM | No (solo migas de pan) | Sí, con menú contextual (`ui_panels.rs:837-941`) | ✅ Hecho en la Fase 14: el panel DOM muestra el árbol del documento con `tag#id.clase` y líneas de texto recortadas; abre por defecto 3 niveles y siempre los antepasados de la selección. Clic o Intro selecciona el elemento. El menú contextual ofrece Seleccionar, Duplicar, Envolver con `<div>`, Quitar etiqueta (conserva el contenido) y Eliminar, con las que no aplican desactivadas. Un elemento se arrastra para moverlo antes, después o dentro de otro, con la misma regla de anidado válido que el lienzo. Se usa con teclado, y el árbol solo se envía con la sección abierta |
| Historial de deshacer navegable | No (pila de comandos sin panel) | Sí (`ui_panels.rs:945-987`) | ✅ Hecho en la Fase 14: el panel Historial muestra «● Documento abierto», los pasos hechos con el actual marcado y los que se pueden rehacer atenuados. Un clic en un paso vuelve a él y el lienzo se refresca una sola vez. Incluye los pasos del documento y los de hojas CSS externas; cada paso tiene un nombre concreto, que también se ve en la barra de estado. Si un paso no se puede aplicar, el salto se detiene y lo explica, y ese paso no se pierde de la pila |
| Panel de resultados | Revisión en menú emergente | Panel común (validación, enlaces, búsqueda) | ✅ Temiktli: menús Revisión y Buscar |

### 1.8 Herramientas

| Función | Temiktli | Zahualli | Estado |
|---|---|---|---|
| Revisión HTML + accesibilidad, con correcciones de un clic y contraste | Sí, amplia (`lint.rs`, `Document::lint` y `review`) | Validación básica (`tools.rs:22`) | ✅ Temiktli (la de Zahualli es un subconjunto). La Fase 23 añade las etiquetas que no se cierran, que sobran o que están fuera de sitio, con su línea, solo donde html5ever reparó la página (`tagcheck.rs`) |
| Limpiar HTML / restos de Word | Sí (`clean.rs`) | Sí (`tools.rs:215, 257`) | ✅ Temiktli; `clean_up_html` no aporta reglas nuevas (§3.8) |
| **Comprobar enlaces rotos en el sitio** | **No** (solo se cuentan en los diálogos de borrar/renombrar) | Sí + páginas huérfanas (`tools.rs:108`) | ✅ Migrado (Fase 2): Revisión → Comprobar enlaces, con páginas huérfanas, sobre `relink::scan/resolve` |
| Revisar automáticamente al guardar | Sí | Sí | ✅ Temiktli |
| Corrector ortográfico, FTP/Get/Put, Git, comparar con servidor | Sí (Fase 37, parte 2): `spell.rs`; `transport.rs`, `connections.rs` y `publish.rs`; `git.rs` | Stubs desactivados ("planned") | ✅ Hecho (reabierto el 2026-12-23 por decisión del usuario) |

### 1.9 Configuración, idiomas y sistema

| Función | Temiktli | Zahualli | Estado |
|---|---|---|---|
| Idioma de la interfaz | 7 idiomas, 1978 claves cada uno (1997 en polaco, por sus plurales); requiere reiniciar | en (fuente) + es (~814 cadenas) + paquetes JSON externos; en vivo | ✅ Temiktli |
| Paquetes de idioma externos del usuario | Sí: archivos `<datos>/languages/*.json` con el formato de `locales`; añaden un idioma o corrigen uno incluido | Sí (`i18n.rs:136`) | ✅ Fase 17 (formato propio, con claves; ver §3.4) |
| **Modo portable** | **No** (verificado) | Sí (`settings.rs:206-220`) | ✅ Migrado (Fase 2): `config::data_dir`, con `portable.txt`; desde la Fase 26, también si el nombre del exe contiene «portable» |
| Preferencias (tema, fuente de código, tabulación, fin de línea, ajuste…) | Idioma y ~25 preferencias (`Prefs`) | ~25 opciones (`settings.rs:25-122`) | ✅ Fase 16 (General, Código, CSS, Vista, Paneles); escala, zoom, orden de la vista dividida e idiomas externos: ✅ Fase 17 |
| Tema oscuro de la interfaz / color de acento | Tema del lienzo; interfaz con tema compartido | Oscuro/claro y acento | ✅ Fase 16 |
| Escala de la interfaz | Preferencias → General, de 80 a 160 % en pasos de 10; agranda barra, panel, vista de código, menús y Preferencias, y el tamaño mínimo de la ventana crece con ella (sin pasar de la pantalla) | Sí | ✅ Fase 17 |
| Zoom del lienzo | Preferencias → Vista (de 50 a 150 %), Vista → Zoom, Ctrl con `+`, `=`, `-` y `0` desde cualquier vista y Ctrl+rueda sobre el lienzo; el porcentaje sale en la barra de estado si no es 100 | Sí (0,5–1,5) | ✅ Fase 17 (no cambia el HTML ni el CSS de la página) |
| Orden de la vista dividida | «Código primero»: Preferencias → Vista y Vista → Código primero; el código va arriba o a la izquierda | Sí | ✅ Fase 17 |
| Barra de título que sigue al tema | Sí, en la ventana principal y en Preferencias | No aplica | ✅ Fase 17 |
| Atajos de teclado | Sí, lista en Ayuda | Más atajos (F-teclas para paneles, etc.) | ✅ Migrado (Fase 27): teclas F de Zahualli (F1, F4, F5, F8, Ctrl+F2, Ctrl+F3, Ctrl+F7, Mayús+F9, Mayús+F11, F12). Desde la Fase 38 se pueden cambiar, y todas las teclas salen de una sola tabla (`shortcuts.json`, `keymap.js`) |
| Deshacer / rehacer | Comandos sobre el DOM + log CSS (`command.rs`; `undo_log` y `redo_log` de cada página en `pages.rs`) | Instantáneas de texto completo, 500 pasos | ✅ Temiktli |
| CI y publicación | Sí (`.github/workflows/ci.yml`, `release.yml`) | Sí | ✅ Temiktli |

---

## 2. Diferencias de módulos: Zahualli frente al core de Temiktli

### 2.1 `css.rs`

| Aspecto | Zahualli `app/src/css.rs` (388 l.) | Temiktli `temiktli-core/src/css.rs` (535 l.) |
|---|---|---|
| Análisis | Escáner propio por bytes; quita comentarios sustituyéndolos por espacios | `cssparser` (tokenizador real), rangos exactos de cada declaración y valor |
| At-rules | `@media` (anida) y `@font-face` como regla; descarta el resto | `@media`, `@supports`, `@layer`, `@container` (anidan); salta el resto y el CSS nesting |
| Modelo | `Rule{selector, decls, media, body_start, body_end, sel_start}` + `Sheet{rules, medias}` (lista de @media únicas) | `CssRule{selector, context, block, decls}` con `CssDecl{range, value_range}` |
| Edición | `set_decl_in_body`: **reescribe el cuerpo entero** de la regla (pierde comentarios y formato) | `set_decl`: **parche puntual** del valor, añadido con la sangría vecina, borrado de línea limpio; valida nombre y valor |
| Coincidencia selector→elemento | Sí, propia (`selector_matches`, `specificity`) sobre su DOM | No en Rust: lo decide el navegador del lienzo (`el.matches`, `matchMedia`) |
| Evaluar `@media` por ancho | `media_applies(media, width)` (min/max-width, em×16) | Lo hace el navegador |
| Catálogo de propiedades | `PROPERTY_GROUPS` (Layout, Text, Border, Background, More) | No hay (el autocompletado JS tiene ~100 propiedades) |
| Crear/borrar reglas o selectores | Lo hace la UI con texto | No existe API |

**Conclusión para Fase 3 (CSS Designer):** se conserva el motor de Temiktli. De Zahualli se
rescatan *ideas*, no código: la lista de `@media` únicas (derivable de `CssRule.context`), el
catálogo `PROPERTY_GROUPS` y la necesidad de **API nuevas en el core**: añadir regla
(selector + contexto opcional), borrar regla, editar selector. La coincidencia y
especificidad las sigue resolviendo el navegador; no se porta `selector_matches`.

### 2.2 `html.rs`

| Aspecto | Zahualli `app/src/html.rs` (619 l.) | Temiktli |
|---|---|---|
| Parser | Propio, tolerante, con cierres implícitos simplificados y lista de errores | html5ever (estándar) + `spanparse.rs` para posiciones exactas de etiquetas |
| Posiciones en el texto | `start`, `end`, `open_end`, `close_start` por nodo | `SourceIndex` / `SourceMap` (`tag_range`, `outer_range`, `inner_range`, `element_at`) |
| Errores de anidado | `Dom.errors` (no cerrado, cierre sin apertura) | `lint.rs` trabaja sobre el DOM ya corregido; no detecta lo que el parser repara |
| Entidades | `decode_entities` con ~20 entidades | html5ever completo |
| Reconstruir etiqueta de apertura | `build_open_tag` (cambia comillas y escape) | `SetAttr` + guardado fiel |
| Reindentado | `format_source`: espacios siempre | `reformat.rs::indent_html` (tabulaciones) y `minify_html` |

**Conclusión:** nada que portar; Temiktli cubre todo con un motor más sólido. Único
candidato a idea: avisar de etiquetas **sin cerrar / cierres sueltos** en el texto original.
Hecho en la Fase 23, sobre `spanparse`.

### 2.3 `doc.rs`

| Aspecto | Zahualli `app/src/doc.rs` (245 l.) | Temiktli |
|---|---|---|
| Fuente de verdad | El texto | El árbol `RcDom` + `SourceMap` del original |
| Deshacer | Instantánea del texto completo por paso, 500 máx., agrupa "Typing"/"Properties" en <900 ms | `History` de `Command` reversibles + log combinado DOM/CSS en el shell |
| Fin de línea | Normaliza a `\n` al abrir y escribe el elegido en Preferencias (por defecto CRLF en Windows) | Detecta y respeta el del archivo (`eol.rs`): lo que no se toca se guarda byte a byte como estaba, aunque los fines estén mezclados, tanto en el documento como en las pestañas de código; lo que se escribe nuevo lleva el de la mayoría de líneas del archivo (o el de por defecto, si aún no existe) |
| Codificación | `from_utf8_lossy` (corrompe no-UTF-8) | Cada archivo se abre y se guarda en la suya, con su BOM si lo tenía (`encoding.rs`, Fase 22); rechaza lo binario y lo que no se puede reproducir byte a byte; **Archivo → Convertir a UTF-8** |
| Varios documentos | Sí (`id`, `untitled_name`, `is_template`) | Sí, en pestañas (Fase 19) |
| Utilidades | `char_to_byte`, `byte_to_char`, `line_start_byte`, `cursor_line_col` | Equivalentes en JS (`find.js::lineCol`) |

**Conclusión:** no se porta. Si se aprueba "varios documentos" (§1.1), se diseña sobre el
`Document` + `History` de Temiktli (uno por pestaña), no sobre este modelo.

### 2.4 `data.rs`

**Importante: `data.rs` no contiene lógica de sitios ni de plantillas.** Es solo contenido
estático:

- `INSERT`: ~120 elementos para insertar en 7 categorías (HTML, formularios, plantillas, tres
  de bibliotecas externas y PHP), como texto con `|` para el cursor y `{sel}` para la selección.
- `SNIPPETS`: ~64 fragmentos de serie en 9 carpetas, con `before`/`after` (envolver).
- `DOC_TYPES` y `blank_document`: 12 tipos de documento nuevo.
- `STARTERS`, `starter` y `sample_page`: maquetas iniciales.
- `HTML_TAGS`, `HTML_ATTRS`, `CSS_VALUES`: listas para el autocompletado.

**Dónde está realmente lo que el plan quería portar:**

| Lógica | Ubicación real en Zahualli |
|---|---|
| Modelo de sitio | `settings.rs:9` (`Site{name, root}`), `sites`, `current_site`, `site_root()` |
| Plantilla → instancia | `tools.rs:276` (`instance_from_template`) |
| Actualizar instancia conservando regiones | `tools.rs:294-308` (`editable_regions`, `update_instance`) |
| Actualizar todas las páginas del sitio | `tools.rs:311` (`update_pages_from_template`) |
| Guardar como plantilla (envolver body/head en regiones) | `app.rs:1200-1232` (`save_as_template`, mezclado con UI) |

Frente a Temiktli: Temiktli ya inserta etiquetas sobre el DOM con anidado válido
(`tags.rs::insertion_point`) y contenido por defecto (`Document::create_element`), y sus fragmentos
pasan por el guardado fiel. El catálogo de `data.rs` está pensado como texto con marcadores,
así que encaja como **fragmentos** de Temiktli, no como etiquetas.

### 2.5 `settings.rs`

| Aspecto | Zahualli `app/src/settings.rs` (258 l.) | Temiktli `temiktli-shell/src/config.rs` (62 l.) |
|---|---|---|
| Campos | ~35: idioma, tema, fuentes, tabulación, fin de línea, CSS, sugerencias, disposición, recientes, sitios, fragmentos, favoritos, paneles, acento | `language: Option<String>` y, desde la Fase 6, `recent: Vec<Recent>` (archivo y raíz de su sitio) |
| Carpeta de datos | `data_dir()`: portable si hay `portable.txt` junto al exe **o si el nombre del exe contiene "portable"**; si no, `<config>/ZahualliWebStudio` | `dirs::config_dir()/Temiktli/`, calculada en `snippets::storage_path()` |
| Archivos | Un solo `settings.json` (incluye fragmentos del usuario) | `config.json` + `snippets.json` (escritura atómica, archivo dañado → `.bad`) |
| Robustez | `unwrap_or_default` al cargar; errores de escritura ignorados | Igual al cargar; `save` devuelve `Result` |
| Pruebas | 1 (tamaño de división) | 2 (ida y vuelta, archivo dañado) |

**Conclusión para Fase 2 (modo portable):** se implementa en Temiktli centralizando la
carpeta de datos en `config.rs` (hoy vive en `snippets.rs`) y haciendo que `snippets.json` y
`config.json` la usen. Detección: `portable.txt` junto al ejecutable. La variante "el nombre
del exe contiene *portable*" se añadió en la Fase 26 (§3.3).

---

## 3. Hallazgos que cambian el plan (requieren tu decisión)

### 3.1 Fase 1, "Portar de data.rs la lógica de sitios y plantillas"
`data.rs` no la contiene (§2.4). Propuesta: portar desde `tools.rs` (plantillas) y
`settings.rs` (modelo de sitio) a un módulo nuevo del core, p. ej.
`temiktli-core/src/template.rs`, solo funciones puras sobre texto (sin acceso a disco), con
pruebas. El recorrido del sitio y la escritura quedan en el shell, que ya tiene `site.rs`.

También hay que decidir **qué es un sitio** en la fusión: hoy Temiktli usa la carpeta del
documento abierto. ¿Se añade una definición persistente (nombre + raíz, gestor de sitios)
como en Zahualli, o se mantiene el modelo implícito y las plantillas viven en
`<carpeta>/Templates/`?

### 3.2 Fase 2, "Buscar y reemplazar en archivos del sitio (hoy solo dentro de un documento)"
Ya existe en Temiktli (§1.6). Lo que falta de verdad:
- Reemplazar en `.html` del sitio que no son el documento abierto (entonces se omitían y se
  contaban como "sin abrir"; resuelto en la Fase 2: quedan como pestañas sin guardar).
- Más extensiones (JS, etc.) si se aprueba editar otros tipos.
- Opcional: buscar en una carpeta elegida.

Para los `.html` no abiertos hay dos enfoques: (a) escribir en disco tras confirmar, como
Zahualli (no se puede deshacer) o (b) mantenerlos en búferes sin guardar, como ya hace
Temiktli con los CSS. Necesita tu decisión.

### 3.3 Modo portable: ¿también por nombre del ejecutable?
Zahualli también activa el modo portable si el nombre del exe contiene "portable". Tu
especificación solo menciona `portable.txt`.

**Resuelto en la Fase 26:** sí. Basta con que el nombre del ejecutable (sin extensión y sin
distinguir mayúsculas) contenga «portable»; el nombre de su carpeta no cuenta.

### 3.4 Funciones de Zahualli sin fase en el plan
El objetivo dice "conservar todas las funcionalidades de ambos", pero las fases 1–3 no
cubren lo marcado ❓ en la tabla. Las principales:
- varios documentos en pestañas (hecho en la Fase 19) y edición de JS, PHP, JSON, etc. (hecha en la
  Fase 8: se abren, se crean, se buscan y se editan en pestañas de la vista de código, con los
  comandos de código según el lenguaje de cada una);
- diálogo Nuevo con maquetas, pantalla de inicio y recientes (hechos en la Fase 6, con Revertir al disco y localizar en el árbol);
- catálogo de inserción grande (rejilla, widgets, PHP, formularios) y los ~64 fragmentos (hechos
  en la Fase 13, «Insertar»);
- paneles DOM e Historial (hechos en la Fase 14, «Paneles»);
- importar y exportar CSV, Propiedades de página, Externalizar JS y vista previa en
  navegador (hechos en la Fase 12, «Página y tablas»);
- comandos de código (hechos en la Fase 7: comentar, duplicar línea, mayúsculas, ir a línea,
  etiqueta padre e hija, equilibrar llaves y resaltar la etiqueta pareja);
- preferencias y tema (hechos en la Fase 16; escala, zoom y orden de la vista dividida, en la
  Fase 17);
- paquetes de idioma externos (hechos en la Fase 17).

Orden acordado para lo que queda, por grupos: Página y tablas (hecho en la Fase 12) → Insertar
(el catálogo grande y los fragmentos; hecho en la Fase 13) → Paneles (DOM e Historial; hecho en
la Fase 14) → Preferencias (preferencias, tema y paquetes de idioma; las preferencias y el tema,
hechos en la Fase 16, y la escala, el zoom, el orden de la vista dividida y los idiomas de archivo,
en la Fase 17) → Varias páginas en pestañas (hecho en la Fase 19). El ámbito
«documentos abiertos» de la búsqueda se hizo en la Fase 21. No queda ninguna función sin fase.

La Fase 9 («guardado seguro») no porta nada de Zahualli: cierra dos pendientes de la revisión de
la Fase 8. La copia del original sale de la carpeta del sitio (un `config.php.bak` subido con el
sitio se entregaría como texto) y una página con fines de línea de Windows deja de perderlos al
pasar por la vista de código.

La Fase 10 cierra el último hueco de esa copia: renombrar con «actualizar enlaces» reescribía en
disco las páginas y hojas cerradas que enlazan a lo renombrado sin guardar su original. Ahora cada
una pasa antes por la copia, y la que no puede tenerla no se reescribe.

La Fase 11 cierra los menores que dejó la revisión de la Fase 9: la copia es atómica (un temporal
que se renombra) y solo un archivo `.bak` cuenta como copia; vaciar una página `\r\n` en el código y
pegar conserva su fin de línea; el aviso de la copia de reserva lleva `⚠`; abrir la carpeta de
copias lo dice; mudar dice por qué falló; y el explorador se lanza desde la carpeta del sistema.

La Fase 12 («Página y tablas») trae las cuatro órdenes de Zahualli que trabajan sobre la página
abierta: tablas desde y hacia CSV, Propiedades de página, Externalizar JavaScript y la vista previa
en el navegador (F12).

La Fase 13 («Insertar») trae el catálogo de inserción de Zahualli, reescrito sin nombrar productos
de terceros (127 piezas en 7 grupos y 69 fragmentos de serie en 10 carpetas, con los textos en los
7 idiomas), y lo pone donde se trabaja: el panel Insertar con categorías y favoritos, y el menú
Snippets con carpetas, filtro y vista previa. Una pieza se inserta en el cursor de la vista de
código o en el árbol del lienzo, según dónde esté el foco; los fragmentos propios ganan carpeta,
descripción y la opción de envolver la selección.

La Fase 14 («Paneles») trae los dos paneles de Zahualli que faltaban: el árbol DOM, con menú
contextual, arrastrar para mover y teclado, y el Historial, para volver a cualquier paso de
deshacer o rehacer, también en las hojas CSS externas.

La Fase 15 («Páginas de servidor») no viene de Zahualli ni de la paridad: nace de una petición
externa (la incidencia n.º 1 del repositorio) y se adelantó a Preferencias por decisión del
usuario. Abre `.aspx`, `.ascx` y `.master` como páginas, conservando su código de servidor al
guardar, y `.cs` y `.vb` como pestañas de código con color.

La Fase 16 («Preferencias») trae las preferencias y el tema de Zahualli en una ventana propia y no
modal. Se abre con Ctrl+, desde cualquier vista o con Archivo → Preferencias…, y tiene cinco
secciones: General, Código, CSS, Vista y Paneles. Cada cambio se aplica y se guarda al momento;
Restablecer pide confirmación (y no toca el idioma, que se aplica al reiniciar).
- **Tema**: Como el sistema, Claro u Oscuro. Solo cambia las vistas de la aplicación, nunca la
  página del usuario en el lienzo. El acento se corrige a 4,5:1 en cada tema, y se avisa si el color
  elegido queda por debajo de 3:1.
- **General**: el fin de línea de los archivos nuevos, por defecto el de la plataforma (CRLF solo
  en Windows; en los demás sistemas, LF), y la revisión al guardar. Al leer se detecta también CR.
- **Código**: letra de 9 a 24, tabulación, ajuste, números de línea, coloreado, etiqueta pareja,
  cierre de etiquetas, comillas, llaves (solo se salta el cierre que se insertó solo), sugerencias y
  abreviaturas. Las llaves automáticas vienen activadas, lo que cambia lo de antes.
- **CSS**: unidad y línea en blanco, solo donde Temiktli escribe sangría fija. Con la línea en blanco
  desactivada no se quita la que ya separa reglas de nivel superior; activada, también se añade
  dentro de `@media`.
- **Vista y Paneles**: la disposición y el divisor se recuerdan. Si se ocultan las 7 secciones, el
  panel desaparece. Insertar desde un menú muestra la sección Insertar si estaba oculta, pero nunca
  enciende el panel lateral si estaba apagado.
- Con los valores por defecto, Temiktli hace lo mismo que antes, salvo las llaves automáticas y el
  fin de línea de los archivos nuevos.
- Las opciones viejas guardadas en el almacenamiento del navegador nunca persistieron, porque las
  vistas tienen origen opaco: no hay datos que migrar.
- Escala, zoom del lienzo, orden de la vista dividida e idiomas externos: hechos en la Fase 17
  (más abajo).
- El acento elegido llega también a la marca del elemento elegido (`--sel-mark`) y a las etiquetas del
  código (`--c-tag`). Ir a un elemento desde un aviso de Revisión muestra la sección DOM si estaba
  oculta; un clic en el lienzo, no.

La Fase 17 («Escala, zoom e idiomas») trae lo que la Fase 16 dejó fuera, y la barra de título.
- **Escala de la interfaz** (Preferencias → General, de 80 a 160 %): agranda la barra, el panel, la
  vista de código, los menús y la ventana Preferencias, con el zoom de cada vista; el lienzo no. Se
  aplica al momento. El tamaño mínimo de la ventana crece con la escala, sin pasar de lo que cabe en
  la pantalla. Con el 160 % y la ventana mínima, el escenario e2e `escala` comprueba que ningún
  control queda fuera de su vista y que no hay desbordamiento horizontal. Sirvió para encontrar un
  fallo: las listas de Archivo y de Etiquetas dejaban opciones por debajo de la ventana, sin forma de
  alcanzarlas; ahora la lista se desplaza.
- **Zoom del lienzo** (de 50 a 150 %): Preferencias → Vista, Vista → Zoom, Ctrl con `+`, `=`, `-`
  y `0` desde cualquier vista, y Ctrl+rueda solo sobre el lienzo. Solo cambia la vista del lienzo:
  el HTML y el CSS de la página no se tocan, y sus reglas `@media` ven el ancho dividido por el
  zoom. Con un ancho de prueba (375, 768, 1024) es al revés: el marco mide ancho × escala × zoom
  (recortado a lo que cabe) y la página sigue viendo el ancho anunciado. La barra de estado muestra el porcentaje cuando no es 100. El e2e `zoom` comprueba que al
  150 % un clic selecciona el elemento pulsado.
- **Código primero** (Preferencias → Vista y Vista → Código primero): en «abajo», el código arriba;
  en «al lado», a la izquierda. El divisor sigue guardando la parte del código. Se arrastra con el
  ratón; no tiene teclado.
- **Idiomas de archivo**: `<datos>/languages/*.json` (en modo portable, `data/languages`), con el
  mismo formato que `locales`. Un archivo añade un idioma o corrige uno incluido; lo que le falta
  sale del idioma incluido y después del inglés. Un archivo con errores se ignora y se nombra en un
  aviso al arrancar; si dos tienen el mismo código gana el primero por orden alfabético, y el código
  «system» no vale. El idioma guardado se busca sin distinguir mayúsculas («ES» es «es»). Si ya no
  existe, se avisa al arrancar y no se reescribe la preferencia; el selector lo sigue mostrando (opción provisional) y elegir «Como el sistema» lo
  guarda (e2e `preferencias`). Preferencias → General tiene «Crear plantilla de idioma…» (escribe
  `languages/<código>.json` con los textos del idioma activo y no pisa un archivo que exista) y
  «Abrir carpeta de idiomas». Elegir un idioma se aplica al reiniciar.
- **Barra de título**: sigue al tema (como el sistema, claro u oscuro) en la ventana principal y en
  Preferencias.
- **A mano en Linux**, con el AppImage, porque los e2e corren en Windows: el zoom (Ctrl con `+`,
  `-`, `0` y Ctrl+rueda, y que un clic al 150 % seleccione el elemento pulsado), la escala al 160 %
  con la ventana mínima y que el tamaño mínimo no pase de la pantalla.
- **Pendientes menores** (de las revisiones de la fase; la Fase 18 arregló el resto):
  - sin carpeta de datos no hay idiomas externos (Preferencias lo dice junto a los botones);
  - varios monitores: el mínimo, el recolocado y el centrado de Preferencias usan el monitor de la
    ventana, pero no hay e2e posible; hay que comprobarlo a mano.
- La Fase 18 cerró los menores de la Fase 17. Los submenús ya no usan un tope fijo de 640 px: Rust
  dice a la vista de menús cuánto alto queda bajo la fila de menús, y un submenú más alto se queda
  dentro de la ventana y se desplaza. El e2e `escala` abre el submenú más largo de Etiquetas con el
  teclado y lo comprueba (28 comprobaciones).

La Fase 19 («Varias páginas») deja de abrir una sola página a la vez: una fila de pestañas junto a la
barra mezcla páginas y archivos de código, y debajo, una fila de archivos enlazados de la página activa.
- **Estado por página**: cada página conserva documento, selección, desplazamiento del lienzo y del
  código, deshacer, bloqueo de plantilla y revisión. Un archivo de código tiene un único búfer,
  identificado por su ruta absoluta (el mismo archivo por dos caminos es una pestaña); el lienzo
  muestra la última página activa mientras hay un archivo de código activo.
- **Deshacer entre páginas**: el paso de texto de una hoja hecho desde otra página no pisa lo que se
  escribió después; si ya no coincide, se descarta con un aviso.
- **Guardar y cerrar**: Ctrl+S guarda la pestaña activa y **Archivo → Guardar todo** (Ctrl+Alt+S) todas.
  Cerrar una pestaña con cambios pregunta «Guardar / No guardar / Cancelar»; al salir, una sola pregunta
  por todo lo pendiente (también las páginas «Sin título N»). Guardar todo empieza por las plantillas, y
  las páginas que ponen al día se guardan en la misma pasada. «Guardar como» sobre un archivo abierto en
  otra pestaña se rechaza con un aviso. Al cerrar la activa pasa a ser activa la vecina de la derecha (o la
  de la izquierda si era la última).
- **Sesión**: se guarda al abrir, cerrar o activar una pestaña, no con cada tecla, y se reabre al
  arrancar (§1.1). Las páginas sin título no entran; sin pestañas queda una página en blanco de relleno
  que no cuenta para los cambios ni para la sesión (si se guarda tal cual, recibe su pestaña).
- **Archivos y plantillas con varias páginas**: renombrar o borrar desde Archivos trata igual la página
  del lienzo y las inactivas: siguen a su ruta nueva o, si su archivo se fue a la Papelera, quedan
  abiertas como «Sin título N» con sus cambios (los diálogos las cuentan); «actualizar enlaces» no
  reescribe en disco ninguna página abierta, sino su documento, como un paso de su deshacer. Guardar
  una plantilla pone al día en memoria sus páginas abiertas, y «Nueva página desde plantilla» no
  escribe sobre un archivo abierto en otra pestaña. Los archivos de código abiertos de otro sitio no
  cuentan en estas órdenes, aunque tengan la misma ruta relativa.
- **Pendientes menores**: un renombrado hecho fuera de Temiktli de una página abierta queda como antes
  (fuera de alcance). «Guardar todo» guarda cada plantilla después de aquella con la que se hizo.

La Fase 20 ordena el código de la aplicación y cierra los huecos de la Fase 19 al cambiar de página.
- **Archivos**: `pages.rs` reúne las páginas abiertas, la fila de pestañas y la sesión; `saving.rs`, el
  guardado, las copias y las preguntas por cambios pendientes. `App` sigue en `main.rs`, con el reparto
  de mensajes, las plantillas, renombrar, Insertar y las preferencias.
- **Texto tecleado justo antes de cambiar de pestaña**: llega a su página o a su archivo, como un paso
  de deshacer, aunque ya no sean los activos. No se aplica si la página cambió después por otro camino.
  Lo tecleado en la página en blanco inicial justo antes de abrir otra la deja abierta como «Sin título N».
- **Mensajes del lienzo**: llevan la versión de su carga. Si la misma página se recargó, un clic
  elige lo que está en esa posición (si sigue siendo la misma etiqueta). De otra página se descartan los
  clics, deshacer, borrar, copiar y pegar, y el texto escrito va a la suya. Los arrastres de un lienzo
  anterior no se aplican.
- **Elegir en el lienzo** marca la etiqueta en el código también con Buscar abierto o con un archivo
  activo. Cada pestaña de la vista de código, página o archivo, recuerda su desplazamiento y su cursor.

La Fase 21 añade al menú Buscar el ámbito «Pestañas abiertas», junto a «Todo el sitio» (el de siempre y
el inicial; lo elegido se recuerda hasta cerrar la aplicación).
- **Qué entra**: todas las pestañas, con sus cambios sin guardar: también las de otro sitio (se
  nombran por su ruta completa) y las páginas «Sin título N». Cada resultado lleva su pestaña.
- **Reemplazar** pide la misma confirmación, no abre pestañas y se deshace igual que en el sitio; en el
  Historial sale como «Reemplazar en las pestañas abiertas».
- Al volver a abrir el menú se busca de nuevo, en los dos ámbitos: antes enseñaba los resultados de
  cuando se cerró.

La Fase 22 abre los archivos que no son UTF-8 (Windows-1252, UTF-16 y las demás codificaciones de la web)
y los guarda en la suya, byte a byte salvo lo editado.
- **Qué no cabe**: un carácter que no existe en la codificación del archivo no se guarda; el aviso dice
  cuál es y en qué línea. Las entidades (`&rarr;`) que no se tocan siguen escritas como estaban.
- **Archivo → Convertir a UTF-8** cambia también la declaración; si no hay ninguna, pone BOM a lo que lee
  el navegador. La barra de estado muestra la codificación cuando no es UTF-8.

### 3.5 Dependencia `regex`
`tools.rs` y la búsqueda de Zahualli usan el crate `regex`, que Temiktli no tiene. La
búsqueda de Temiktli usa el motor de regex de JavaScript en la WebView. Portar
`collect_assets` y `check_links` no lo necesita (se puede escribir sin regex o reutilizar
`relink::scan`). Propuesta: **no añadir `regex`** salvo que una fase lo exija; se consultará
antes.

### 3.6 Fallos de Zahualli que no deben migrarse
Detectados al leer el código; la migración los evita:
- `$` en el texto de reemplazo se interpreta como referencia de grupo aunque no esté en modo
  regex.
- Insertar un fragmento convierte cualquier `¦` del documento en `|`. Evitado en la Fase 13: las
  marcas (`|` y `{date}`) solo se interpretan en las piezas del catálogo y se resuelven
  antes de insertar; los fragmentos propios y los de serie se insertan tal cual (un `|` de código
  se queda como está), y el texto del documento no se toca.
- La carpeta `Templates` se busca con el nombre traducido ("Plantillas" en español), pero se
  guarda en `Templates/`.
- La actualización de plantillas y el reemplazo en sitio escriben en disco sin deshacer e
  ignoran los cambios sin guardar.
- Al salir no se avisa de documentos sin nombre con cambios.

---

### 3.7 Decisiones tomadas (tras la Fase 0)

- **Sitio implícito**: el sitio sigue siendo la carpeta del documento abierto; no hay gestor
  de sitios. Las plantillas viven en `<carpeta>/Templates/`.
- **Plantillas**: módulo puro `temiktli-core/src/template.rs` portado desde `tools.rs`.
- **Reemplazar en `.html` no abiertos**: se mantienen como búferes sin guardar (como los CSS).
- **Modo portable**: con `portable.txt` junto al ejecutable (y, desde la Fase 26, también si el
  nombre del ejecutable contiene «portable»).
- **`regex`**: no se añade (nada de la Fase 1 lo necesitó).
- **Funciones ❓ (§3.4)**: se traen por grupos, en el orden acordado en §3.4; la Fase 12 hizo el
  primero, la Fase 13 el segundo (Insertar) y la Fase 14 el tercero (Paneles); la Fase 16 hizo
  la parte de Preferencias y tema del cuarto, y la Fase 17 el resto (escala, zoom, orden de la vista
  dividida e idiomas de archivo).

### 3.8 Qué se hizo con cada parte de `tools.rs` (Fase 1)

| Parte de `tools.rs` | Destino | Motivo |
|---|---|---|
| `instance_from_template`, `update_instance`, `editable_regions` + `save_as_template` (`app.rs`) | `core/template.rs` | No existía. Ver mejoras abajo. |
| `collect_assets` | `core/assets.rs` (`kind_of`, `css_colors`, `external_urls`) | No existía. El recorrido del disco queda para el shell (Fase 3). |
| `update_pages_from_template` | Shell, Fase 3: `fileops::template_pages` + `App::update_template_pages` | Lee y escribe disco; la lógica pura ya está en `template.rs`. Hecho. |
| `check_links` | Shell, Fase 2 | El plan la apoya en `relink.rs`, que está en el shell. |
| `validate` | No se porta | `lint.rs` cubre más (§1.8). |
| `clean_up_html`, `clean_up_word` | No se porta | `clean.rs` ya quita etiquetas vacías, formatos repetidos y restos de Word; las líneas en blanco las resuelve `reformat.rs`. |
| `find_in_files`, `build_regex`, `find_all` | No se porta | Ya existe en `find.js` + `search_site` (§1.6). |
| `relative_url`, `normalize`, `site_files` | No se porta | Equivalentes en `relink.rs` y `site.rs`. |

**Mejoras respecto a Zahualli**, todas con pruebas:
- **Abreviaturas**:
  - atributos con comillas y espacios;
  - `^^` para subir dos niveles y `$$` para numerar con ceros;
  - no se activa dentro de etiquetas, comentarios, `<style>` ni `<script>`;
  - funciona justo después de una etiqueta (`<main>ul>li`);
  - solo acepta etiquetas conocidas o personalizadas, así que `hola.mundo` no se expande;
  - límite de 1000 elementos.
- **Plantillas**:
  - las marcas mal formadas se explican con un error traducido, en vez de ignorarse;
  - al actualizar se informa de las regiones cuyo contenido se perdería;
  - `make_template` hace editable también el `<title>` y deshace las marcas de una página creada desde otra plantilla;
  - el `$` del contenido no se interpreta.
- **Colores**: solo se recogen de valores CSS, así que selectores como `#add` no cuentan.

**Resuelto en la Fase 3:** los enlaces relativos de una plantilla se reescriben para cada página con `relink::rebase` (comparte el bucle de `relink::retarget`). Se reubica la plantilla en la carpeta de la página *antes* de `update_instance`, así el contenido propio de las regiones no se toca.

## 4. Seguimiento por fase

Las fases 5 a 13 y la 18 no tienen fila propia: lo que hizo cada una está en §1 y §3.4. Desde la 30 se
indica la versión que las publicó.

| Fase | Elemento | Estado |
|---|---|---|
| 0 | Rama `fusion`, este documento | Hecho |
| 1 | `emmet.rs` → `core/emmet.rs` (13 pruebas) | Hecho |
| 1 | `tools.rs` → core: `template.rs` (9 pruebas), `assets.rs` (5 pruebas) | Hecho (alcance en §3.8) |
| 1 | Lógica de sitios y plantillas sin egui | Hecho: plantillas en `template.rs`; sitios sin cambios (sitio implícito, §3.7) |
| 1 | Claves i18n nuevas en 7 idiomas | Hecho: grupo `template.*` (9 claves) |
| 2 | Modo portable (`portable.txt`) | Hecho (`config::data_dir`, 3 pruebas) |
| 2 | Expandir abreviatura con Tab | Hecho (mensaje `ExpandAbbreviation`; 1 prueba de posiciones UTF-16) |
| 2 | Buscar y reemplazar en el sitio: `.html` no abiertos como búferes | Hecho |
| 2 | Enlaces rotos sobre `relink.rs` | Hecho (`fileops::check_links`, 2 pruebas) |
| 3 | Plantillas (UI) | Hecho: abrir `.dwt` (raíz del sitio = carpeta de arriba de `Templates/`), guardar como plantilla, nueva página, región editable, actualizar páginas |
| 3 | Panel Assets | Hecho (panel Recursos) |
| 3 | CSS Designer (con API nuevas del core: añadir/borrar regla, editar selector) | Hecho (dentro del panel Estilos) |
| 4 | Paridad, CI, README | Hecho (ver §5) |
| 14 | Panel DOM: árbol del documento, menú contextual, arrastrar para mover, teclado | Hecho: el árbol solo se envía con la sección abierta; el movimiento usa la misma regla de anidado válido que el lienzo |
| 14 | Panel Historial: pasos hechos y por rehacer, salto a cualquier paso | Hecho: el lienzo se refresca una sola vez, incluye las hojas CSS externas y cada paso tiene nombre concreto |
| 14 | Textos nuevos en 7 idiomas | Hecho |
| 14 | Rendimiento con ~2000 elementos y la sección DOM abierta | Medido: cada envío desde el código tarda menos de 0,7 s (depuración) |
| 15 | Páginas de servidor `.aspx`, `.ascx`, `.master`: lienzo y código, código de servidor oculto y conservado al guardar, páginas de contenido por regiones | Hecho (petición externa; escenario e2e `servidor`) |
| 15 | `.cs` y `.vb` en pestañas con color de C# y VB; bloques `<% … %>` con color propio | Hecho |
| 16 | Ventana Preferencias (Ctrl+,): General, Código, CSS, Vista y Paneles; se aplica y se guarda al momento | Hecho (escenario e2e `preferencias`) |
| 16 | Tema Como el sistema / Claro / Oscuro y acento corregido a 4,5:1 | Hecho |
| 16 | Disposición y divisor guardados; paneles y secciones visibles | Hecho |
| 17 | Escala de la interfaz (80–160 %) con el tamaño mínimo de la ventana; barra de título según el tema | Hecho (escenario e2e `escala`, que arregló el desplazamiento de las listas de menú) |
| 17 | Zoom del lienzo (50–150 %): teclado, rueda, Vista → Zoom y porcentaje en la barra de estado | Hecho (escenario e2e `zoom`) |
| 17 | Código primero en la vista dividida | Hecho (Preferencias → Vista, Vista; e2e `zoom` y `preferencias`) |
| 17 | Idiomas de archivo en `languages/`, plantilla y carpeta | Hecho (e2e `preferencias`, 78 comprobaciones) |
| 17 | Comprobación a mano en Linux (zoom y escala con el AppImage) | Pendiente |
| 19 | Varias páginas abiertas: modelo de pestañas y sesión (`tabs.rs`), páginas con su estado propio, archivos de código por ruta absoluta | Hecho (escenario e2e `pestañas`) |
| 19 | Fila de pestañas en la franja (punto de cambios, cerrar, clic central, Ctrl+Tab, Ctrl+W, botón `+`) y barra de archivos enlazados | Hecho (e2e `pestañas`) |
| 19 | Guardar la pestaña activa (Ctrl+S), Guardar todo (Ctrl+Alt+S), pregunta al cerrar una pestaña y al salir; «Reemplazar en el sitio» abre las páginas que cambia | Hecho (e2e `pestañas`; las preguntas nativas, a mano) |
| 19 | Sesión: reabrir las pestañas al arrancar con la misma activa, omitir y avisar de las que faltan, argumento añadido como activo | Hecho (e2e `pestañas`, 61 comprobaciones) |
| 19 | Textos nuevos en 7 idiomas | Hecho |
| 20 | Páginas, pestañas y sesión en `pages.rs`; guardado, copias y cambios pendientes en `saving.rs` | Hecho (solo se movieron; mismas pruebas) |
| 20 | Lo que llega tarde (texto del código o del lienzo, clics, órdenes) no se aplica a otra página | Hecho (pruebas en `pages.rs`; e2e `selección`) |
| 21 | Buscar y reemplazar en las pestañas abiertas | Hecho (e2e `buscar`; el reemplazo, con su pregunta nativa, a mano) |
| 22 | Archivos que no son UTF-8: abrir, editar, guardar y convertir; todo el sitio lee cada archivo en su codificación | Hecho (escenario e2e `codificación`) |
| 22 | «Reemplazar en el sitio» con archivos que no son UTF-8 (pregunta nativa) | Hecho (Fase 36, e2e `reemplazar-codificación`: compara los bytes de antes y después) |
| 23 | Anchos de vista 414 y 1280 | Hecho (e2e `zoom`) |
| 23 | Color para PHP | Hecho (`highlight.test.js`; e2e `tipos`, con un `.php` en Windows-1252) |
| 23 | Etiquetas mal cerradas en Revisión, con su línea; nota en fragmentos y páginas con código de servidor | Hecho (pruebas de `tagcheck.rs` y `lint.rs`, 3000 páginas generadas y 62 025 reales; e2e `etiquetas`) |
| 24 | Indentar y Reducir en pestañas de CSS, LESS, SCSS y JSON, y en los `<style>` de las páginas | Hecho (pruebas de `fmtcss.rs` y `fmtjson.rs` con 2000 hojas y 1000 valores generados; e2e `formatear`) |
| 24 | Revisión: el contraste se ordena con el texto revisado; un arreglo lee la página una sola vez; «aunque el navegador lo acepta» | Hecho (pruebas de `main.rs` y `tagcheck.rs`) |
| 24 | Codificación: un `<meta>` dentro de código no es una declaración; convertir avisa si reescribe la página | Hecho (pruebas de `encoding.rs` y `main.rs`) |
| 25 | Formatear: más de 256 niveles anidados se rechazan con su línea en vez de cerrar la aplicación; `\ ` en un paréntesis; paréntesis de varias líneas (mapas de SCSS) reindentados; `--e: ` vacío | Hecho (pruebas de `fmtcss.rs` y `fmtjson.rs`, las de anidamiento con 1 MB de pila) |
| 25 | Una página de servidor abierta como pestaña no se formatea; los pasos se llaman «Indentar …» y «Reducir …» | Hecho (pruebas de `main.rs`) |
| 25 | Páginas con miles de elementos anidados: hasta 2048 niveles se editan (la ventana principal tiene 16 MB de pila en Windows, como los 8 MB de Linux y macOS); más hondas no se abren, con un aviso, en vez de cerrar la aplicación | Hecho (`tests/deep_nesting.rs`; e2e `anidado`) |
| 26 | Plural `_few` del polaco (números que acaban en 2-4, salvo 12-14) y modo portable por el nombre del ejecutable | Hecho (pruebas en `i18n.rs`, `tests/i18n_languages.rs`, `i18n.test.js` y `config.rs`) |
| 27 | Teclas F: secciones del panel (las enciende y despliega, nunca las pliega), F4 panel, F5 actualizar, F1 Ayuda, Mayús+F9 Snippets; una sola regla `fkeys.js` en lugar de los F12 repetidos | Hecho (pruebas de `main.rs`; e2e `teclas`). Desde la Fase 38, `keymap.js` sustituye a `fkeys.js` |
| 28 | Propiedades por tipo de elemento: campos con listas y casillas (enlace, imagen, formulario, tabla, celda, medios…), sugerencias de archivos del sitio, «Clases…» con las clases de la página, Formato (`p` ↔ `h1`…`h6` ↔ `pre`, `with_retagged`) y «+ Fila» (`with_row_added`), sin tocar el resto del código | Hecho (`propfields.test.js`, pruebas de `source.rs` y `main.rs`; e2e `propiedades-tipo`) |
| 29 | Regiones opcionales y repetibles (compatibilidad): leer y bloquear páginas con `InstanceParam` y entradas repetidas; crear y actualizar evaluando parámetros, condiciones `p`/`!p`, repetibles y `@@(p)@@`/`@@(_index)@@`, avisando del contenido que se perdería; lo no admitido se rechaza con la expresión | Hecho (pruebas de `template.rs`; e2e `plantilla-logica`) |
| 30 | Cambios en disco hechos por otro programa: se recarga lo que no tiene cambios propios y se pregunta por lo demás, al volver a la ventana, al activar una pestaña y antes de guardar | Hecho, 0.7.0 (`disk.rs`; e2e `disco`) |
| 31 | Elementos de biblioteca `.lbi`: insertar, crear, abrir, separar, bloquear las copias y poner al día las páginas al guardar | Hecho, 0.7.0 (`library.rs`; e2e `biblioteca`) |
| 32 | Separar una página de su plantilla | Hecho, 0.7.0 (`template::detach`; e2e `separar`) |
| 33 | Aplicar una plantilla a una página existente, nombrando antes lo que se pierde | Hecho, 0.7.0 (`apply.rs`; e2e `aplicar`) |
| 34 | Tablas: insertar y quitar filas y columnas, combinar y dividir celdas | Hecho, 0.7.0 (`table.rs`; e2e `celdas`) |
| 35 | Plegar bloques en la vista de código | Hecho, 0.7.0 (`fold.js`, `fold.test.js`; e2e `plegar`) |
| 36 | Revisión → Revisar todo el sitio | Hecho, 0.7.0 (`fileops::review_site`; e2e `revisar-sitio`) |
| 36 | Detalles pendientes de tablas, aplicar plantilla y vista de código; revisión de las traducciones (portugués, el de Brasil; alemán, con «Sie»); acciones de la CI sin Node.js 20 | Hecho, 0.7.0 (plan `2026-12-23-fase36-pendientes-en-paralelo.md`) |
| 37 | Trabajo local: recuperar lo no guardado tras un cierre inesperado, comparar archivos, filtros y etiquetas al buscar en el sitio, compilar Sass y Less | Hecho, 0.8.0 (e2e `recuperar`, `comparar`, `filtros` y `sass`). Less, probado solo con un `lessc` falso |
| 37 | Publicar por SFTP y FTPS, Git y corrector ortográfico | Hecho, 0.8.0 (e2e `conexiones`, `publicar`, `publicar-sftp`, `git` y `corrector`). Publicar, probado solo con servidores de prueba en el propio equipo |
| 38 | Atajos y colores del código configurables, caracteres invisibles, archivos del panel al código y pegar solo texto en la página | Hecho, 0.8.2 (e2e `atajos`, `colores`, `invisibles`, `soltar` y `pegar`) |
| 39 | Plegado y pareja de etiquetas en archivos de hasta 20 millones de caracteres, leyendo a trozos (incidencia n.º 2) | Hecho, 0.8.2 (`codeops.js`, `fold.js`; e2e `grande` y `muy-grande`) |
| 40 | Colores sin parones en páginas muy grandes: solo se vuelve a leer lo que cambia | Hecho, 0.8.2 (`codewin.js`, `codewin.test.js`; e2e `grande`) |
| 41 | Pegar en la página lo copiado en otro programa con títulos, formatos, listas y tablas (incidencia n.º 2) | Hecho, 0.8.2 (`richpaste.rs`; e2e `pegar`). Sin imágenes; sin probar con Word de verdad |
| 42 | Cambiar el documento del lienzo sin recargarlo, para no perder teclas tras deshacer, rehacer, pegar o escribir en el código | Hecho, 0.8.2 (e2e `sin-recargar` y `marcos`). Se sigue recargando si cambia algo fuera del `<body>` |
| 43 | Escribir y dar formato en el lienzo: negrita, cursiva, enlace, títulos y quitar formato, un bloque cada vez (incidencia n.º 2) | Hecho, 0.8.3 (`richwrite.js`, `richedit.rs`; e2e `escribir`). Límite: en una página con `shadowrootmode`, Ctrl+S guarda pero cierra la edición, y pueden perderse las teclas de ese instante |
| 44 | Rendimiento: páginas grandes, operaciones de todo el sitio sin parar la ventana, memoria del historial y carpetas que no se recorren | Hecho, 0.8.4 (medidas en §5.4; `scripts/bench`) |

**Por comprobar a mano** (a 2026-12-30):

- Linux: zoom y escala con el AppImage (Fase 17).
- macOS y Linux: escribir y dar formato en el lienzo (Fase 43).
- Windows: crear una página desde plantilla y guardar como plantilla, con sus ventanas nativas. El e2e
  `diálogos` no las encuentra en el equipo de desarrollo actual, tampoco con la 0.8.2.
- Arrastrar un archivo del panel al código con el ratón (Fase 38).
- Pegar desde Word (Fase 41), publicar en un servidor real y compilar con el `lessc` auténtico (Fase 37).

Tiempos de la Fase 23 (compilación de publicación, el mejor de 7, páginas de 50, 200 y 800 KB): `lint()`
21, 33 y 89 ms; `review(None)` —sin cambios sin guardar, con lo leído al abrir o guardar— 21, 32 y 87 ms;
`review(Some(texto))` —con cambios, que vuelve a leer el texto— 37, 103 y 376 ms. `Document::parse` pasó
de 20, 94 y 398 ms a 23, 98 y 409 ms (+3 %, por anotar dónde repara html5ever).

Tiempos de la Fase 24 (publicación, el mejor de 7; páginas con un `<style>` de 40 reglas): indentar una
página de 50, 200 y 800 KB pasa de 3,2–3,7, 15,6 y 65 ms a 3,5–4,2, 16,7 y 62 ms (lo que sube en las
pequeñas es ordenar su `<style>`, trabajo nuevo); reducir, de 2,2, 9,0 y 41 ms a 2,6, 10,4 y 36 ms. Una
hoja de 1 MB se indenta en 58–84 ms y se reduce en 43–63 ms. Un arreglo de Revisión en una página de
781 KB con cambios baja de 681 a 395 ms: la página se lee una vez, en el mapa que la vista de código
necesita de todos modos (revisar sin cambios, 125 ms; un mapa, 319 ms).

---

## 5. Verificación final (Fase 4)

### 5.1 Prueba de extremo a extremo

Temiktli compilado en depuración, controlado con Playwright por CDP (`TEMIKTLI_DEVTOOLS_PORT`,
solo en depuración). Los diálogos nativos (abrir, guardar y confirmar) se responden con UI
Automation de Windows. Cada escenario usa un sitio de prueba recién creado.

**Resultado: 41/41 comprobaciones correctas.** La prueba está en `scripts/e2e/` (cómo ejecutarla:
`scripts/e2e/README.md`). No entra en la CI: necesita Windows y Playwright.

| Escenario | Qué se comprueba |
|---|---|
| Página normal | selección en el lienzo · enlaces rotos, páginas huérfanas, plantilla no huérfana · buscar en el sitio (con `.dwt`) · expandir abreviatura con Tab · Recursos (pestañas, recuentos, colores, copiar, insertar imagen, añadir script) · diseñador CSS (reglas, marca del elemento, añadir, renombrar, declaración agrupada, quitar, `.css` con cambios) |
| Plantilla `.dwt` | el lienzo carga `../css` · Archivos muestra el sitio de arriba · región editable · imagen enlazada con `../` · al guardar: `index.html` en pestaña sin guardar, con la región nueva, su contenido y sus enlaces, y nada escrito en disco |
| Diálogos nativos | nueva página desde plantilla en `blog/` con enlaces reescritos · guardar como plantilla · reemplazar en el sitio con confirmación (los `.html` no abiertos quedan como pestañas sin guardar) |
| Portable | con `portable.txt`, `snippets.json` va a `data/` junto al ejecutable |

### 5.2 CI y publicación

- **CI (Windows, local):**
  - `RUSTFLAGS=-D warnings cargo build`: correcto.
  - `cargo test --workspace`: 288 pruebas (177 en el core y 111 en el shell), todas correctas.
  - Pruebas JS: 4/4.
- **Publicación (Windows, local):**
  - `scripts/check-version.sh v0.1.0-rc.2`: correcto (versión sin cambios).
  - `cargo build --release` con `-D warnings` y `cargo packager --formats nsis` (0.11.8): el instalador se genera.
  - El ejecutable de release arranca e **ignora** `TEMIKTLI_DEVTOOLS_PORT`.
- **macOS y Linux:** no se pudieron compilar aquí (necesitan WebKitGTK o macOS). El único código nuevo condicionado a una plataforma es `cfg(all(windows, debug_assertions))` en `webview_builder`; `devtools_port` solo se compila en Windows de depuración o en pruebas, así que no debería dejar avisos de código muerto. Se confirmará en la primera ejecución de la CI en GitHub.

### 5.3 Hallazgos

- **Corregido durante la verificación:** las plantillas `.dwt` aparecían como «páginas huérfanas» al comprobar enlaces.
- **Corregido en la Fase 5 (era anterior a la fusión):** una página de una subcarpeta (p. ej. `blog/nueva.html`) era su propio sitio, así que el lienzo no servía recursos de fuera (`../css/main.css`). Ahora la raíz del sitio se conserva mientras el documento abierto esté dentro de ella (`site_layout` con la raíz actual) y el lienzo se sirve en la carpeta del documento (`/blog/__canvas.html`). Límite: abrir `blog/x.html` directamente con el diálogo, sin pasar antes por el sitio, sigue tomando `blog/` como raíz.
- **Fase 6, sobre ese límite:** cada archivo reciente guarda la raíz de su sitio. Al reabrirlo —desde Archivo → Recientes, desde la pantalla de inicio, al arrancar, con Abrir o por argumento— la raíz se restaura si el archivo sigue dentro, así que una página de subcarpeta abierta una vez desde su sitio vuelve a ver sus recursos de arriba. Solo toma su carpeta como raíz la página que nunca se abrió desde su sitio, o que ya salió de los 12 recientes. Renombrar o borrar desde Archivos mantiene la lista al día: los recientes siguen al archivo (o a lo que hay en la carpeta) renombrado y lo enviado a la Papelera deja de ofrecerse.
- **Decidido en la Fase 29:** las regiones opcionales y repetibles se entienden por compatibilidad (crear,
  actualizar y bloquear como Dreamweaver), sin editor propio de parámetros ni de entradas.
- **Decidido en la Fase 30:** los cambios en disco se comprueban en momentos concretos, sin vigilar la
  carpeta. Fuera de alcance: fusionar versiones, mostrar diferencias y seguir archivos renombrados
  fuera. Si la aplicación arranca detrás de otra ventana, la primera vez que se pasa a ella no se
  comprueba; guardar sí pregunta.
- **Decidido en la Fase 31:** el formato de los elementos de biblioteca está descrito de memoria, sin
  contrastarlo con un sitio real. Fuera de alcance: un elemento dentro de otro, las páginas de servidor
  y seguir un `.lbi` renombrado (las páginas conservan la ruta antigua). Al insertar se lee el `.lbi`
  del disco, no los cambios sin guardar de su pestaña. No se ajustan los enlaces de un `<style>` que
  vaya dentro del elemento, ni se actualiza nada si el sitio se abrió desde una carpeta por encima de
  la que contiene `Library/`.

### 5.4 Rendimiento (Fase 44)

Medido con `scripts/bench` antes (0.8.3) y después, en el mismo equipo. «Grande» es una página de 1 MB;
«mediana», de 100 KB; el sitio tiene 5.000 páginas. Mediana de las medidas.

| Operación | Antes | Después |
| --- | --- | --- |
| Abrir la página grande (a solas) | 1.880–2.078 ms | 873–986 ms |
| Cambiar un atributo en la grande (a solas) | 1.712–1.813 ms | 246–291 ms |
| Deshacer en la grande (a solas) | 1.487–1.539 ms | 268–279 ms |
| Teclear al final de la grande (a solas) | 65–75 ms | 48–53 ms |
| Teclear al principio de la grande (a solas) | 29–31 ms | 31–32 ms |
| Cambiar un atributo en la mediana | 342 ms | 76 ms |
| Volver a la pestaña de la grande | 1.615 ms | 460 ms |
| Reabrir 6 pestañas al arrancar | 5.111 ms | 2.168 ms |
| Buscar en el sitio: ventana parada / resultado | 935 / 949 ms | 6 / 687 ms |
| Comprobar enlaces: ventana parada / resultado | 14,4 / 17,6 s | 3 ms / 12,8 s |
| Recursos del sitio: ventana parada / resultado | 891 / 888 ms | 3 / 655 ms |
| Memoria del programa tras 10 cambios desde el código, grande | 551 MB | 206 MB |

Las filas sin «a solas» se midieron con todas las partes a la vez, igual en las dos versiones.

Qué se cambió:

- **Panel DOM**: solo viaja el tramo del árbol que cambió (`OutlineEdit`) y solo se rehacen esas filas.
  Antes, cada cambio mandaba y pintaba el árbol entero (11,7 MB en la grande).
- **Texto para guardar**: se calcula una vez por cambio, no varias. La comprobación que lo reanaliza
  antes de darlo por bueno sigue igual.
- **Recorridos de la página**: se recuerdan entre cambios, y buscar su `<base>` ya no la reanaliza.
- **Sitio**: buscar, comprobar enlaces, reunir recursos y revisar van en otros hilos; si se pide otra
  vez, lo anterior se descarta.
- **Hojas de estilo**: las reglas se guardan por fecha y tamaño del archivo.
- **Historial**: los pasos antiguos se guardan como texto y se reanalizan al llegar a ellos.
- **Sesión**: al arrancar, al lienzo solo va la página que se ve.
- **Sugerencias**: el análisis del código sigue desde donde se quedó.
- **Carpetas que no se recorren**: se eligen en Preferencias (de serie, `node_modules` y `target`).

Probado y descartado por no dar una mejora medible: compartir el entorno del motor web entre las cinco
vistas, y compilar con LTO o una sola unidad de código (menos de un 10 % en analizar, dentro del ruido en
lo demás, y casi el doble de tiempo de compilación).

Lo que sigue costando: teclear en una página de 1 MB (casi todo es el campo de texto del motor web) y
crear las cinco vistas al arrancar (cerca de 1 s).

## 6. Inventario frente a Dreamweaver

El objetivo de fondo es tener las funciones de Zahualli y/o Dreamweaver, sin nombrar productos de
terceros en los textos de la aplicación. Las secciones 1 a 5 solo miden la paridad con Zahualli; esta
reúne lo que tiene Dreamweaver (versiones CC, de memoria: no hay especificación escrita) frente a lo
que tiene Temiktli, comprobado en el código el 2026-12-21 y puesto al día el 2026-12-30, con la 0.8.3.

De lo que faltaba quedan cinco funciones, todas opcionales y por decidir: plantillas anidadas (y exportar
sin marcas de plantilla), ver las inclusiones de servidor en el lienzo, dibujar mapas de imagen, la barra
de @media y el panel de transiciones CSS.

### 6.1 Ya cubierto

Plantillas con regiones editables, opcionales y repetibles (§1.3); panel Insertar y Snippets;
CSS Designer (Estilos → «Todas las reglas»); árbol DOM; Historial; Propiedades por tipo de elemento;
vista de código, lienzo y dividida, con anchos de prueba y zoom; abreviaturas, sugerencias y cierre
automático; comentar, seleccionar padre o hija, equilibrar llaves, ir a línea; buscar y reemplazar en
el documento, en las pestañas y en el sitio; comprobar enlaces y páginas huérfanas; limpiar HTML de
Word; indentar y reducir; archivos relacionados; teclas F; vista previa en el navegador (F12);
pestañas, recientes y sesión; propiedades de página; revisión de HTML y accesibilidad; números de
línea y ajuste de líneas.

### 6.2 Lo que faltaba el 2026-12-21

| Función de Dreamweaver | Temiktli hoy | Propuesta |
|---|---|---|
| Avisar si un archivo abierto cambió en disco fuera del editor, y ofrecer recargarlo | Sí (Fase 30): al volver a la ventana, al activar una pestaña y antes de guardar (`disk.rs`) | ✅ Hecho |
| Elementos de biblioteca (`Library/*.lbi`, `<!-- #BeginLibraryItem -->`): insertar, bloquear y actualizar las páginas que los usan | Sí (Fase 31): además, crearlos desde la selección, abrir el original y separar una copia (`library.rs`) | ✅ Hecho |
| Plantillas: separar una página de su plantilla | Sí (Fase 32): Edición → Separar de la plantilla (`template::detach`) | ✅ Hecho |
| Plantillas: aplicar una plantilla a una página existente | Sí (Fase 33): Archivo → Aplicar plantilla…, con todo el `<body>` a la región elegida y aviso de lo que se pierde (`apply.rs`). Sin repartir por bloques ni aplicar a varias páginas a la vez | ✅ Hecho |
| Plantillas anidadas (una plantilla hecha desde otra) y exportar el sitio sin marcas de plantilla | No | Opcional |
| Tablas: combinar y dividir celdas, insertar y quitar columnas | Sí (Fase 34): Edición → Tabla, sobre la celda seleccionada (`table.rs`). Se combina con la vecina, repitiendo; sin seleccionar varias celdas a la vez | ✅ Hecho |
| Plegar bloques en la vista de código | Sí (Fase 35): flechas junto a los números, Edición → Código y Alt+← / Alt+→ (`fold.js`). HTML, XML, CSS, JS y JSON; no en C#, VB ni PHP, ni los bloques de dentro de un `<style>` o un `<script>` | ✅ Hecho |
| Revisar todo el sitio (atributos `alt` que faltan, títulos vacíos, etiquetas vacías…) | Sí (Fase 36): Revisión → Revisar todo el sitio (`fileops::review_site`), en otro hilo: páginas y plantillas con los cambios sin guardar, agrupadas por página, y cada aviso abre su línea. Sin contraste ni elementos de biblioteca; lista hasta 1000 avisos | ✅ Hecho |
| Pegado especial: solo texto, o con estructura | Sí (Fases 38 y 41): en la página, sin nada copiado en Temiktli, Ctrl+V pega lo de otro programa con títulos, formatos, listas y tablas (`richpaste.rs`), y Ctrl+Mayús+V, solo el texto (`plaintext.rs`). Sin imágenes | ✅ Hecho |
| Escribir y dar formato en la página | Sí (Fase 43): en párrafos, títulos, elementos de lista, celdas y otros bloques de texto, con barra de negrita, cursiva, enlace, títulos y quitar formato (`richwrite.js`, `richedit.rs`). Un bloque cada vez; sin colores ni tipos de letra, ni en elementos con otra lista dentro | ✅ Hecho |
| Ver en el lienzo el contenido de las inclusiones de servidor (`<!--#include -->`, `include` de PHP) | No: el lienzo no las resuelve | Opcional |
| Mapas de imagen con zonas dibujadas sobre la imagen | `<map>` y `<area>` se insertan como piezas, sin dibujar | Opcional |
| Barra visual de @media sobre el lienzo | Estilos lista las @media; anchos de prueba fijos | Opcional |
| Panel de transiciones CSS | Las propiedades se editan a mano en Estilos | Opcional |
| Editor de atajos de teclado | Sí (Fase 38): Preferencias → Atajos (`shortcuts.rs`, `keymap.js`) | ✅ Hecho |
| Colores del código a elegir | Sí (Fase 38): tres temas y 14 colores, para claro y oscuro (`codecolors.rs`) | ✅ Hecho |
| Arrastrar un archivo del panel a la vista de código | Sí (Fase 38), o con Insertar en el código (`dropfile.rs`, `dropfile.js`). El arrastre real entre las dos vistas está por comprobar a mano | ✅ Hecho |
| Mostrar caracteres invisibles en el código | Sí (Fase 38): Vista → Caracteres invisibles (`invisibles.js`) | ✅ Hecho |
| Buscar una etiqueta con un atributo y actuar sobre ella (cambiar, quitar atributo, quitar etiqueta) | Sí (Fase 37): menú Buscar, con filtros por tipo de archivo y por etiqueta, y vista previa (`tagsearch.rs`, `sitesearch.rs`). Pone, cambia y quita atributos; no quita la etiqueta | ✅ Hecho |
| Recuperar lo no guardado tras un cierre inesperado | Sí (Fase 37): `recovery.rs`, en la carpeta `recovery` de los datos; al arrancar se recupera o se descarta todo junto | ✅ Hecho |
| Comparar dos archivos o versiones | Sí (Fase 37): Archivo → Comparar… (`diff.rs`, `compare.rs`), solo lectura | ✅ Hecho |
| Editar imágenes (recortar, cambiar tamaño, nitidez) | No | No migrar: necesita una biblioteca de imágenes y hay herramientas mejores |
| Comportamientos de JavaScript (abrir ventana, mostrar u ocultar, validar formulario) | La pieza «Imagen con cambio al pasar» | No migrar: JavaScript anticuado; las piezas y los snippets lo cubren |
| Grabar órdenes y repetirlas | No | No migrar |
| Compilar Sass o LESS | Sí (Fase 37): Archivo → Compilar Sass o Less, o al guardar (`sass.rs`). Sass, con una biblioteca y en un proceso aparte; Less, con el `lessc` instalado (probado solo con uno falso) | ✅ Hecho |
| Validar con el validador del W3C (en línea) | Revisión local | No migrar: envía las páginas a un servicio externo |
| Sitio remoto: SFTP y FTPS, sincronizar | Sí (Fase 37): Archivo → Conexiones… (`connections.rs`, `transport.rs`) y Archivo → Publicar… (`publish.rs`). Probado con servidores de prueba en el propio equipo, no con uno real | ✅ Hecho |
| Git | Sí (Fase 37): Archivo → Git… (`git.rs`), con el Git instalado. Sin clonar ni unir ramas que divergen | ✅ Hecho |
| Corrector ortográfico | Sí (Fase 37): `spell.rs`, con diccionarios Hunspell que pone el usuario; no se incluye ninguno por sus licencias | ✅ Hecho |
| Protección de archivos, notas de diseño, encubrimiento | No | ⛔ No migrar (decidido, §1.8) |
| Marcos de trabajo CSS y JavaScript de terceros, importar diseños de otras aplicaciones | No | ⛔ No migrar (regla de no nombrar productos de terceros) |
