# Fase 39 — Plegar y resaltar etiquetas en archivos muy grandes: diseño

## Intención
En la incidencia 2, el `.aspx` de un colegio pasa de 3 millones de caracteres y crece con cada noticia. Al pasar
ese tope, el plegado y el resaltado de la pareja de una etiqueta se apagan sin decir nada. Tienen que funcionar
en un archivo así sin quitarle contenido, y sin que escribir en él sea más lento que hoy.

## Cómo es hoy
- `codeops.js` (`PAIR_LIMIT`, 3 000 000): por encima no se leen las etiquetas. La lectura va entera y de una vez.
- `fold.js` (`diff`): cada tecla compara el texto viejo y el nuevo carácter a carácter, tres veces.
- `code.html` (`syncDoc`): por encima del tope se vacía el historial propio de deshacer mientras no haya pliegues.
- Solo afecta a páginas: los demás archivos no se abren en pestaña si pasan de 1 MB.

Medido en Node con una página inventada; dentro de la aplicación, sin medir:

| | 3 M | 5 M | 10 M | 20 M |
|---|---|---|---|---|
| Leer etiquetas y bloques de una vez | 179 ms | 212 ms | 391 ms | 742 ms |
| Prototipo a trozos: el trozo más largo | 8 ms | 8 ms | 12 ms | 14 ms |
| Cada tecla, sin pliegues (sin contar pintar) | 44 ms | 75 ms | 128 ms | — |

El prototipo encontró tantos bloques como el lector actual, pero no trataba los comentarios.

## Qué se nota
- Las flechas de plegar y la pareja de etiquetas funcionan hasta 20 millones de caracteres.
- Al dejar de escribir aparecen un momento después, como ahora, sin parar el teclado mientras se leen.
- Deshacer sigue funcionando después de plegar, también en estos archivos.
- Por encima de 20 millones no hay ni flechas ni parejas, y la barra de estado lo dice una vez al abrir la
  pestaña: «⚠ Archivo demasiado grande: sin plegado ni pareja de etiquetas». En los siete idiomas.
- En los archivos de menos de 3 millones, todo da el mismo resultado que hoy.

## Cómo se hace
1. **Un lector que puede parar y seguir** (`codeops.js`). El de hoy se reescribe para avanzar por pasos. Leer de
   una vez es dar todos los pasos seguidos: hay un solo lector, no dos que puedan discrepar. Emparejar etiquetas
   y sacar las líneas de cada bloque (`fold.js`) también van por pasos.
2. **Quién lo mueve** (`code.html`). Trozos de unos 8 ms, cediendo el paso entre uno y otro. Si cambia el texto o
   la pestaña, la lectura se abandona y empieza otra tras la pausa de siempre.
3. **Una lectura para las dos cosas.** Se lee el texto entero, y de ahí salen las flechas y la pareja. Hoy, con
   algo plegado, se leen el texto entero y el visible. Si la pareja está oculta en un pliegue, no se marca.
4. **Si se pide plegar antes de que acabe** (clic en una flecha, orden de plegar, plegar todo), se termina de una
   vez: es una acción pedida y puede esperar ese momento. Con la lectura hecha, se usa sin repetirla.
5. **Comparar por tramos en cada tecla.** `diff` salta de 4096 en 4096 lo que no ha cambiado, como ya hace el
   corrector, que pasa a usar la misma función. Se conserva la regla del cursor entre caracteres iguales.
6. **Deshacer.** El historial se guarda hasta el tope nuevo. Se conservan sus límites de 5000 pasos y 8 millones
   de caracteres.
7. **Memoria.** Solo se guarda la última lectura. Con 20 millones, texto y lectura ocuparon unos 155 MB.

## Enfoques
- **A. Subir el número:** un cambio mínimo, pero con 5 millones para la vista unos 210 ms en cada pausa, y va a más.
- **B. Leer a trozos (elegido por el usuario):** no para la vista; obliga a reescribir el lector.
- **C. Leer en otro hilo:** libera la vista, pero no está comprobado que las vistas lo admitan en los tres
  sistemas, y duplica la carga del código.

## Medir antes de construir
Dentro de la aplicación, con una página de 3,5 y otra de 5 millones: cuánto se para la vista al teclear y al
dejar de escribir, y qué parte es de leer, de comparar y de colorear. **Los colores del archivo entero se
recalculan de una vez en cada pausa, y este diseño no lo cambia.** Si resulta que es lo que más pesa, se dice al
usuario con las cifras antes de ampliar el trabajo.

También se mide deshacer con el historial del propio cuadro (`follow`), que puede copiar el texto muchas veces si
no encuentra el paso. Si pesa, se le pone un límite de caracteres revisados.

## Listo cuando
- El lector por pasos da lo mismo que el actual con los ejemplos de las pruebas y con textos al azar, parando en
  cualquier paso: etiquetas, comentarios, estilos, scripts, bloques y parejas.
- La comparación por tramos da lo mismo que la actual con textos al azar, también alrededor de los 4096.
- En la aplicación, con un `.aspx` de más de 3 millones: hay flechas y pareja, se pliega y se despliega sin
  perder nada, y deshacer funciona después de plegar.
- En esa página, teclear no se para más que antes del cambio, medido igual y en el mismo equipo.
- Pasado el tope, sale el aviso, una sola vez por pestaña.
- Pasan todas las pruebas de siempre; las de JavaScript, con Node 24 y con Node 26, el de la CI.

## Restricciones
Ninguna biblioteca nueva. Aquí solo se prueba en Windows; en macOS y Linux, lo que cubra la CI.

## No entra
- Colorear a trozos (salvo que lo digan las medidas y el usuario lo apruebe).
- El fallo del lienzo de la misma incidencia: se espera el ejemplo de su autor.
- Abrir en pestaña archivos de más de 1 MB que no sean páginas.
