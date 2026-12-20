# Fase 23: anchos de vista, color para PHP y etiquetas mal cerradas — diseño

Estado: pendiente de aprobación. Lo marcado **[decisión mía]** no lo pidió el usuario.

## Para qué

Cerrar las tres mejoras opcionales de la paridad que más sirven en sitios antiguos: probar la página en
dos anchos más, leer un `.php` con color y enterarse de las etiquetas que el navegador repara en silencio.

## 1. Anchos de vista 414 y 1280

- Vista → Ancho ofrece 375, 414, 768, 1024, 1280 y Completo. `VIEWPORT_PRESETS` pasa a tener los cinco.
- Nombres: «Móvil» 375, «Móvil grande» 414, «Tableta» 768, «Escritorio» 1024, «Escritorio ancho» 1280.
- **[decisión mía]** La barra conserva sus cuatro botones, porque con la ventana mínima y la escala al
  160 % no sobra sitio. Con 414 se marca el de móvil y con 1280 el de escritorio, y su ayuda dice el
  ancho real. Pulsarlos sigue poniendo 375 y 1024.

## 2. Color para PHP

- Un `.php` se lee como HTML (con su CSS y su JavaScript) y, dentro de `<?php … ?>`, `<?= … ?>` y
  `<? … ?>`, como PHP: comentarios `//`, `#` y `/* */`, cadenas, heredoc y nowdoc, variables, números y
  palabras clave. `<?xml` no abre PHP.
- Un bloque puede estar también dentro de un valor entre comillas, de un `<style>` o de un `<script>`.
- `?>` cierra el bloque también dentro de un comentario de línea, pero no dentro de una cadena ni de
  `/* */`. Sin cerrar, el bloque llega al final del archivo.
- Se mantiene la invariante de `highlight.js`: el texto visible es exactamente el de entrada.
- `filekind.rs` gana `Lang::Php`. Guardado, codificación (sin BOM al convertir), búsqueda y límites, igual
  que hoy.
- **[decisión mía]** Solo color. Un `.php` sigue abriéndose en una pestaña de código, sin lienzo, sin
  sugerencias y sin Ctrl+/.

## 3. Etiquetas mal cerradas en Revisión

Dos reglas nuevas, de validación y gravedad «aviso»:

| Regla | Cuándo | Al pulsarla |
|---|---|---|
| `unclosed-tag` | Un elemento cuyo cierre no está escrito, si HTML no permite omitirlo | Elige el elemento, como los demás avisos |
| `stray-end-tag` | Un cierre que no corresponde a nada abierto | Lleva a su línea en la vista de código |

- El mensaje dice la etiqueta y la línea: «`<div>` de la línea 12 no se cierra».
- No se avisa de los cierres que HTML permite omitir (`p`, `li`, `dt`, `dd`, `tr`, `td`, `th`, `thead`,
  `tbody`, `tfoot`, `colgroup`, `caption`, `option`, `optgroup`, `rb`, `rt`, `rtc`, `rp`, `html`, `head`,
  `body`) ni de los elementos vacíos (`br`, `img`…).
- Etiquetas cruzadas (`<b><i></b></i>`): un solo aviso por etiqueta, no uno por cada reparación.
- Se examina el texto actual de la página, con los cambios sin guardar.
- **[decisión mía]** Sin arreglo de un clic: dónde va un cierre lo sabe quien escribió la página.
- **[decisión mía]** En una página de servidor no se aplican si es un fragmento (`.ascx`, página de
  contenido) o si tiene bloques `<% … %>` con instrucciones: un `if` puede abrir una etiqueta en cada
  rama y el aviso sería falso. Los bloques `<%= %>`, `<%# %>`, `<%@ %>` y `<%-- --%>` no lo impiden.

## Formas de hacer la parte 3

1. **Comparar las etiquetas localizadas con el árbol (la propuesta).** `spanparse.rs` ya da la posición de
   cada etiqueta y qué elemento creó, con el analizador estándar. Cuesta otro análisis por revisión.
2. Los errores de html5ever: salen gratis, pero en inglés, sin posición y con mucho ruido.
3. El lector de `reformat.rs`: más rápido, pero su idea de los cierres omitidos es aproximada y daría
   avisos falsos.

## Lo que no entra

Formato de CSS y JSON, campos según el elemento en Propiedades, lectores propios de LESS y SCSS, buscar en
una carpeta elegida, y regiones opcionales y repetibles en plantillas.

## Cómo se sabe que está bien

- Pruebas de Rust para las dos reglas: cierres omitidos, cruzadas, SVG, páginas de servidor y texto raro.
- Una página correcta y las cuatro maquetas de Nuevo siguen sin avisos.
- Pruebas de `highlight.js` para PHP, incluida la invariante del texto y un archivo enorme sin cierre.
- En la aplicación real: los dos anchos, un `.php` con color y los dos avisos, que llevan a su sitio.
- La revisión de una página de 800 KB tarda como mucho el doble que hoy.
- Textos nuevos en los 7 idiomas.
