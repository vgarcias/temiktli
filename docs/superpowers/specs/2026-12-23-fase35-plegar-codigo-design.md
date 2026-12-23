# Fase 35 — Plegar bloques en la vista de código: diseño

## Intención
En una página larga, ocultar los bloques que no se están tocando para ver el resto junto. Plegar es solo
una forma de mirar: el texto del documento no cambia, y nunca se pierde ni se guarda a medias.

## Qué se pliega
- HTML (también de servidor) y XML: elementos y comentarios. CSS, JS y JSON: bloques entre `{}` y `[]`.
  Los bloques de dentro de un `<style>` o un `<script>` no; el elemento entero sí.
- Un bloque se pliega si tiene al menos tres líneas. Quedan a la vista la primera y la última; se ocultan
  las de en medio. Con la de cierre a la vista, los colores y las etiquetas siguen cuadrando.
- Si dos bloques empiezan en la misma línea, el de fuera. C#, Visual Basic, PHP y texto: no hay plegado.
- Por encima de `PAIR_LIMIT` (300 000 caracteres) no se ofrece: buscar los bloques costaría demasiado.

## Cómo se usa
- Una flecha junto al número de línea: `▾` plegable, `▸` plegado. Sin números de línea no hay flechas.
- Tras la primera línea de un bloque plegado, una marca `⋯` que lo despliega al pulsarla. Está pintada
  encima: no forma parte del texto.
- Edición → Código: Plegar, Desplegar, Plegar todo, Desplegar todo. Plegar actúa sobre el bloque más
  pequeño que contiene el cursor. Alt+← pliega y Alt+→ despliega; en macOS no, porque mueven por palabras.
- «Plegar todo» pliega los bloques de fuera, sin contar `html`, `head` y `body`.

## Comportamiento
| Situación | Qué pasa |
|---|---|
| Escribir en una línea visible | Los bloques siguen plegados. Los números son los reales. |
| Una edición que tocaría lo oculto (borrar o pegar sobre él, unir la primera línea con la última, Intro al final de la primera) | Esa pulsación solo despliega el bloque; hay que repetirla para hacer el cambio. |
| Comentar, duplicar, sangrar… con un bloque plegado en las líneas afectadas | Se despliega y se hace la orden sobre el texto entero. |
| Copiar | Copia también lo oculto. Cortar cuenta como edición. |
| Buscar | Cuenta también lo oculto; al llegar a una coincidencia oculta, se despliega. Reemplazar todo despliega todo. |
| Ir a línea, resultado de Revisión o de búsqueda, elegir en el lienzo | Despliega los bloques que ocultan el sitio. |
| La página cambia desde fuera (lienzo, deshacer, recarga) | Siguen plegados los bloques que el cambio no toca. |
| Cambiar de pestaña | Se conserva lo plegado; al cerrarla se olvida. No se guarda en el archivo ni en las preferencias. |

## Enfoques
- **El cuadro muestra lo visible y `fold.js` guarda el texto entero (elegido).** Mantiene el editor.
- **Un editor hecho (CodeMirror):** dependencia grande; obliga a rehacer colores, sugerencias, búsqueda y pruebas.
- **Plegar solo para leer:** sin riesgo, pero se despliega al escribir.

## Cómo funciona
Un bloque plegado es `{ at, hidden }`: `at` es dónde acaba la primera línea en el texto visible (justo antes
de su salto) y `hidden`, lo oculto, que empieza por salto. El texto entero es el visible con cada `hidden`
puesto en su `at`. Tras cada edición se compara el texto visible con el anterior: lo cambiado mueve los `at`
que van detrás. Red de seguridad: si aun así desaparece el salto de un bloque plegado (dictado, IME), su texto
se conserva y se despliega todo. Lo que sale de la vista hacia Rust es siempre el texto entero.

## Deshacer
Comprobado en la aplicación: plegar o desplegar cambia el valor del cuadro y vacía su deshacer propio, y el de
la aplicación no registra lo escrito en un CSS o un JS. Por eso la vista lleva el suyo (decisión del usuario):
apunta cada cambio del texto entero, por pestaña, y se hace cargo de Ctrl+Z y Ctrl+Y desde el primer pliegue de
esa pestaña. Sin plegar nada, sigue el del cuadro. Un cambio desde fuera (lienzo, recarga) lo vacía, como hoy.

## No entra
Plegar una selección cualquiera, recordar lo plegado entre sesiones, niveles («plegar nivel 2»).
