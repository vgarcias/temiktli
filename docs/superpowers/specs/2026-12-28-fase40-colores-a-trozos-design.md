# Fase 40 — Colores sin parones en páginas muy grandes: diseño

## Intención
La fase 39 devuelve el plegado y la pareja de etiquetas a las páginas de más de 3 millones de caracteres
(incidencia 2), pero en ellas la vista se para entre 1 y 1,7 segundos cada vez que se deja de escribir: se
recalculan los colores del archivo entero. Ese parón tiene que desaparecer sin que cambien los colores.

## Cómo es hoy
- Al teclear, `codewin.js` (`patch`) pone colores provisionales a las líneas tocadas.
- A los 250 ms de parar, `readWindow` (`code.html`) colorea el texto entero y lo reparte por líneas, de una vez.
- Al abrir la página o cambiar de pestaña también se colorea entera antes de enseñar nada.

Medido en la aplicación (compilación de depuración), con una página inventada:

| | 3,5 M | 5 M |
|---|---|---|
| Colorear entero y repartir por líneas, en cada pausa | 1–1,2 s | 1,4–1,6 s |
| Cada tecla: ejecutarla | 160–360 ms | 230–470 ms |
| De eso, el cuadro de texto del sistema por sí solo | 61–90 ms | 95–155 ms |
| De eso, buscar sugerencias (`analyze`) | 35 ms | 50 ms |
| El cuadro por sí solo, hasta que se ve la letra | 150–203 ms | 201–273 ms |

## Qué se nota
- Al dejar de escribir ya no hay parón: solo se vuelve a colorear lo que ha cambiado.
- Una página enorme se abre antes. Si se salta a una zona aún sin leer, se ve sin colores hasta que llegan.
- Si un cambio afecta a todo lo que sigue (abrir un comentario sin cerrarlo), los colores de lo que sigue
  cambian poco a poco, sin parar la vista.
- Los colores finales son los mismos que hoy.

**Lo que no cambia:** cada letra seguirá tardando en verse. Es sobre todo el propio cuadro de texto con tantos
caracteres, y eso no se arregla sin sustituirlo por otro editor.

## Enfoques
- **A. Colorear entero, a trozos:** no para la vista, pero repite todo el trabajo (1–1,5 s) en cada pausa, y al
  escribir seguido el final del archivo podría no llegar nunca.
- **B. Colorear solo lo que cambia, a trozos (recomendado):** fuera de una etiqueta, el lector de páginas no
  recuerda nada de lo anterior. Se puede retomar en una línea así antes del cambio y parar en la primera de
  después en que ya estaba igual. En un prototipo, un cambio costó de 1 a 5 ms, también con 20 millones.
- **C. Colorear solo lo que se ve:** lo más barato, pero sin leer lo anterior no se sabe si se está dentro de un
  comentario o de un script: los colores podrían ser falsos.

El prototipo de B dio las mismas líneas que el coloreador de hoy en las pruebas al azar, salvo marcas vacías que
no se ven.

## Cómo se hace
1. **Puntos de partida** (`highlight.js`). El lector de páginas puede empezar en una posición y avisa de cada
   principio de línea que cae fuera de etiquetas, comentarios, estilos, scripts y bloques de servidor. Colorear
   de una vez sigue siendo el mismo lector, de principio a fin: no hay dos.
2. **Colores por líneas** (`codewin.js`). Junto a los de cada línea se guarda cuáles son punto de partida. Una
   función da los colores nuevos a partir de los anteriores y del cambio, por pasos y pudiendo dejarse a medias.
3. **Quién lo mueve** (`code.html`). En la pausa de siempre (250 ms), en trozos de unos 8 ms. Si se escribe, se
   deja. Lo que quedó sin revisar se recuerda y se incluye en la siguiente. Al teclear siguen los provisionales.
4. **Al abrir o cambiar de pestaña,** lo mismo desde el principio, y se pinta según llega.
5. **Un tramo indivisible:** un estilo, un script o un comentario se colorea entero de una vez, como hoy. Uno
   de varios megabytes seguiría parando la vista cuando se escribe dentro.

Vale para HTML, páginas de servidor, PHP y XML. Las hojas de estilo y los scripts sueltos no pasan de 1 MB en
pestaña y siguen como están.

## Listo cuando
- Con miles de cambios al azar, seguidos y dejando lecturas a medias, los colores finales de cada línea son los
  del coloreador de hoy (sin contar marcas vacías), en HTML, servidor, PHP y XML.
- En la aplicación, con 3,5 y 5 millones, la pausa tras escribir no para la vista más de 100 ms por los colores,
  medido igual y en el mismo equipo; abrir la página no tarda más que hoy.
- Abrir y cerrar un comentario al principio de esa página deja bien los colores del final.
- Pasan todas las pruebas de siempre; las de JavaScript, con Node 24 y Node 26.

## Restricciones
Ninguna biblioteca nueva. Aquí solo se prueba en Windows; en macOS y Linux, lo que cubra la CI.

## No entra
- Sustituir el cuadro de texto por otro editor.
- Abaratar `analyze`, que lee todo lo anterior al cursor en cada tecla. Sería lo siguiente, si se quiere.
- El fallo del lienzo de la misma incidencia: se espera el ejemplo de su autor.
