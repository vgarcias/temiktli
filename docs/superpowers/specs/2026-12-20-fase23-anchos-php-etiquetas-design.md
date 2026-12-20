# Fase 23: anchos de vista, color para PHP y etiquetas mal cerradas — diseño

Estado: pendiente de aprobación. Segunda versión, tras la revisión independiente del 2026-12-20. Lo
marcado **[decisión mía]** no lo pidió el usuario.

## Para qué

Cerrar las tres mejoras opcionales de la paridad que más sirven en sitios antiguos: probar la página en
dos anchos más, leer un `.php` con color y enterarse de las etiquetas que el navegador repara en silencio.

## 1. Anchos de vista 414 y 1280

- Vista → Ancho de prueba ofrece 375, 414, 768, 1024, 1280 y Completo.
- Nombres: «Móvil» 375, «Móvil grande» 414, «Tableta» 768, «Escritorio» 1024, «Escritorio ancho» 1280.
- **[decisión mía]** La barra conserva sus cuatro botones, porque con la ventana mínima y la escala al
  160 % no sobra sitio. Con 414 se marca el de móvil y con 1280 el de escritorio, y su ayuda pasa a decir
  «Móvil grande (414 px)» o «Escritorio ancho (1280 px)». Pulsarlos sigue poniendo 375 y 1024.
- El lienzo recorta, no encoge: si 1280 no cabe, se ve lo que cabe y la barra lo avisa, como hoy con 1024.
  En un portátil habrá que bajar el zoom u ocultar el panel para verlo entero.
- Sitios que cambian: `VIEWPORT_PRESETS`, la prueba de los `data-value` (`main.rs`), la lista de
  `popup.html`, `showViewport` y las ayudas de `toolbar.html`, los 7 idiomas y el e2e.

## 2. Color para PHP

- Un `.php` se lee como HTML (con su CSS y su JavaScript) y, dentro de `<?php … ?>` (sin distinguir
  mayúsculas), `<?= … ?>` y `<? … ?>`, como PHP. `<?xml` no abre PHP.
- Un bloque puede estar en los mismos sitios que hoy `<% %>` en una página de servidor: en el contenido,
  entre atributos (`<body <?php body_class(); ?>>`), como valor con o sin comillas, y dentro de `<style>`
  y `<script>`. Se busca antes que `<!…>` y `<?…>`, que hoy acaban en el primer `>`.
- Dentro: comentarios `//`, `#` y `/* */` (`#[` es un atributo, no un comentario), cadenas, heredoc y
  nowdoc (su cierre puede llevar sangría), variables, números y palabras clave.
- `?>` cierra el bloque también dentro de `//` y `#`, pero no en una cadena, un heredoc, un nowdoc ni
  `/* */`. Sin cerrar, el bloque llega al final del archivo.
- Invariante de `highlight.js`: el texto visible es exactamente el de entrada.
- **[decisión mía]** Las variables usan el color de los atributos; no se añade ninguno a los temas.
- **[decisión mía]** Solo color. Un `.php` sigue en una pestaña de código, sin lienzo, sin sugerencias y
  sin Ctrl+/.
- `filekind.rs` gana `Lang::Php`. Todo lo demás, igual que hoy; en particular `encoding.rs` sigue leyendo
  el `<meta charset>` de un `.php` (hoy depende de `Lang::Text`) y no le pone BOM al convertir.

## 3. Etiquetas mal cerradas en Revisión

### Qué se avisa

El analizador estándar (html5ever) señala cada etiqueta en la que tuvo que reparar la estructura, como
haría el navegador. **Solo hay aviso donde señaló una reparación.** Emparejar las etiquetas con el árbol
sirve para explicarla, nunca para decidir si la hay. Gravedad «aviso», categoría de validación:

| Regla | Mensaje |
|---|---|
| `unclosed-tag` | «`<div>` de la línea 12 no se cierra» |
| `stray-end-tag` | «`</div>` de la línea 30 sobra: no hay ningún `<div>` abierto» |
| `misplaced-tag` | «`<div>` de la línea 8 está donde HTML no lo permite; el navegador lo recoloca o lo ignora» |

- `misplaced-tag` es también la salida cuando la causa no se puede atribuir con seguridad: dice dónde está
  el problema sin culpar a otra etiqueta.
- No cuentan los errores de escritura de caracteres ni los del doctype, que ya tiene su regla.
- Un cierre no se empareja con una apertura al otro lado de un `td`, `th`, `caption`, `table` o
  `template`. Si el elemento que se daría por «sin cerrar» recibe contenido después, es `misplaced-tag`.
- Los cierres que HTML permite omitir no son reparaciones, así que no hace falta una lista de ellos.

### Casos con el resultado exacto

| Texto | Avisos |
|---|---|
| `<div><span>x</div>` | `<span>` no se cierra |
| `<div>` sin cerrar hasta el final | `<div>` no se cierra |
| `<div class="clear"/>` sin `</div>` | `<div>` no se cierra, y explica que `/>` no cierra un `<div>` |
| `<b><i>x</b>y</i>` | Uno: `<i>` no se cierra |
| `<p>a<div>b</div></p>` | `</p>` sobra, y explica que `<div>` ya cerró el párrafo |
| `</br>` | `</br>` no existe: el navegador lo lee como `<br>` |
| `<table><tr><td>x</div></td></tr></table>` | `</div>` sobra, y nada sobre la tabla |
| `<table><tr>…</tr><div>x</div></table>` | `<div>` está donde HTML no lo permite |
| `<template>`, `<frameset>`, SVG, MathML, `<ul><li>a<li>b</ul>`, página sin `<html>` escrito | Ninguno |

### Cómo se enseña

- `Issue` gana la línea y la posición en el texto revisado. Un aviso con elemento lo elige; uno sin
  elemento (los cierres de más) abre el código en su línea.
- Los avisos de la misma gravedad van por orden de aparición en el archivo.
- **[decisión mía]** Más de 20 avisos de la misma regla y etiqueta se resumen en el último: «y 212 más».
- **[decisión mía]** Sin arreglo de un clic: dónde va un cierre lo sabe quien escribió la página.

### Cuándo no se mira

- Fragmentos: `.ascx`, páginas de contenido y **[decisión mía]** un `.html` sin `<!DOCTYPE>` ni `<html>`,
  como una cabecera o un pie que se incluyen desde otra página.
- Páginas de servidor con algún bloque de instrucciones: un `if` puede abrir una etiqueta en cada rama.
  No cuentan como instrucciones `<%= %>`, `<%: %>`, `<%# %>`, `<%$ %>`, `<%@ %>`, `<%-- --%>` ni `<%%>`.
- En los dos casos Revisión lo dice en una línea, para que no parezca que la página está bien.

### De dónde salen

Las reparaciones se anotan al localizar las etiquetas (`spanparse.rs`), un análisis que ya se hace al
abrir y al guardar. Milisegundos, en compilación de publicación:

| Paso | 50 KB | 200 KB | 800 KB |
|---|---|---|---|
| Revisión de hoy | 21 | 32–45 | 86–101 |
| Escribir el texto actual (`to_saved_html`) | 10 | 54 | 239 |
| Localizar etiquetas (`source_index`) | 16–20 | 66–78 | 274–336 |

- Tras guardar, o sin cambios pendientes, no se añade ningún análisis.
- Con cambios sin guardar se pagan una vez los dos pasos, alrededor de medio segundo en 800 KB, y solo al
  pulsar Revisar.

## Formas descartadas para la parte 3

- **El lector de Indentar busca sospechosas y el exacto confirma.** Medido con 5739 páginas con un error
  inyectado: dio por buenas 712 cuyo error confirma el análisis exacto (1 de cada 8), sobre todo las de
  `<div/>`. Para que no se escape nada habría que escribir un segundo analizador de HTML.
- **Solo el lector de Indentar.** Lo mismo, y con avisos falsos.
- **Solo emparejar etiquetas con el árbol.** Da avisos falsos en páginas correctas con `<template>`.

## Lo que no entra

Formato de CSS y JSON, campos según el elemento en Propiedades, lectores propios de LESS y SCSS, buscar en
una carpeta elegida, y regiones opcionales y repetibles. Tampoco dos hallazgos de la revisión, que quedan
apuntados: `parse_spans` puede ir al doble de rápido si recibe el texto a trozos, y el código de un
elemento con `<template>` dentro se localiza cortado.

## Cómo se sabe que está bien

- Páginas correctas sin ningún aviso nuevo: las cuatro maquetas de Nuevo y la última fila de los casos.
- Páginas con errores inyectados: nunca un aviso donde el analizador no señaló una reparación, y siempre
  alguno donde la señaló (salvo los resumidos).
- Cada fila de la tabla de casos es una prueba.
- Pruebas de `highlight.js` para PHP, incluidas la invariante y un archivo enorme sin cierre.
- En la aplicación real: los dos anchos, un `.php` con color y los avisos, que llevan a su sitio.
- Revisar tras guardar una página de 800 KB tarda lo mismo que hoy, con un margen del 10 %.
- Textos nuevos en los 7 idiomas.
