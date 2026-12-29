# Fase 42 — Cambiar el documento del lienzo sin recargarlo: diseño

## Intención
Deshacer, rehacer, pegar o escribir en el código recarga el lienzo entero. Una tecla pulsada en ese instante se
pierde sin aviso. Si es Ctrl+S, alguien puede cerrar creyendo que ha guardado.

## Cómo es hoy
- Un cambio que rehace el documento da `Patch::Reload`, y `load_canvas` navega a otra dirección con una versión nueva (`v`).
- La página vieja deja de responder y la nueva tarda unas decenas de milisegundos en recibir teclas. Lo que manda
  la vieja antes de morir sí se atiende (`canvas_message_fate`): el hueco está entre las dos.
- Medido en Windows, en la aplicación, con teclas simuladas sin parar durante 8 cambios:

| | Página pequeña | 3.000 bloques |
|---|---|---|
| Recargando | 8 perdidas de 211 | 26 perdidas de 187 |
| Cambiando solo el cuerpo | 0 de 121 | 0 de 120 |

- Es anterior a la fase 41: con la versión previa se perdían 5 Ctrl+Y de 12 pulsados justo tras deshacer.

## Qué se nota
- Tras deshacer, rehacer, pegar o escribir en el código, ninguna tecla del lienzo se pierde.
- El lienzo no parpadea ni se mueve de sitio, y se actualiza antes en páginas grandes.
- Lo demás, igual: la selección, las marcas, el corrector y las páginas se ven como hoy.

### Cuándo se sigue recargando
- Al abrir otra página, cambiar de pestaña, revertir o convertir la codificación, y con F5.
- Si cambia algo fuera del cuerpo: el tipo de documento, `<html>` o la cabecera, con sus hojas de estilo.
- Si el lienzo aún está cargando, o si el cambio sin recargar falla.

En esos casos el hueco sigue.

## Enfoques
- **A. Cambiar el cuerpo sin recargar (elegido por el usuario):** elimina el hueco donde más se nota.
- **B. Leer los atajos desde Windows:** no depende del lienzo, pero solo sirve en Windows.
- **C. Pasar el foco a otra vista durante la recarga:** el foco salta y quedan huecos menores.

## Cómo se hace
1. **Rust decide.** Compara el HTML que tiene el lienzo con el nuevo. Si lo de fuera del `<body>` es idéntico y el
   lienzo ya terminó de cargar, pide el cambio; si no, recarga. La página se sirve por la misma dirección que hoy.
2. **El lienzo cambia el cuerpo.** Pide el HTML nuevo, lo lee aparte y sustituye el `<body>` de una vez, con sus
   atributos. Repone el desplazamiento. El recuadro de selección, las guías y las marcas cuelgan de `<html>`, así que siguen.
3. **La versión cambia con el cuerpo,** en el mismo instante. Los números de los elementos solo valen en su versión:
   un clic hecho antes se trata como el de un lienzo sustituido, con la regla de hoy.
4. **Las órdenes de Rust esperan.** Lo que llegue para el documento nuevo mientras se está pidiendo se aplica después,
   en orden. Si llegan dos cambios seguidos, vale el último.
5. **Lo que estaba a medias se cierra:** un arrastre se cancela. Un texto en edición se trata como hoy al recargar.
   Un pegado que espera al portapapeles sigue.
6. **`<noscript>`** se deja como texto, que es como lo tiene hoy el lienzo: leído aparte, su contenido contaría como elementos.
7. **Si algo falla** (la página lo prohíbe con su propia política, o no hay respuesta), el lienzo recarga a la versión nueva.
8. **Al acabar avisa,** y Rust repone lo que hoy repone al cargar: bloqueos de plantilla, corrector y contraste pendiente.

La seguridad no cambia: los scripts de la página siguen sin ejecutarse, tampoco los del cuerpo nuevo.

## Listo cuando
- Ctrl+Y y Ctrl+S pulsados en cualquier momento tras un cambio llegan siempre: en la aplicación, con esperas de 0 a
  400 ms, en una página pequeña y en una grande. La misma prueba falla con la versión de antes.
- Tras cada cambio sin recargar, el lienzo es igual que recién recargado: mismos elementos, atributos y estilos
  calculados. También con `<noscript>`, `<template>`, SVG, tablas, formularios y páginas de servidor.
- Un script o un `onclick` del cuerpo nuevo no se ejecuta.
- Selección, desplazamiento, bloqueos, corrector, guías, arrastre y zoom siguen bien después de un cambio.
- Cambiar la cabecera recarga, y dos cambios seguidos acaban en el último.
- Pasan todas las pruebas de hoy, incluida la de los dos Ctrl+Z seguidos.

## Lo que hay que comprobar antes de construir
Que cambiar el cuerpo de verdad, con un documento distinto cada vez, se comporta como en la medida: esa se hizo
volviendo a poner el mismo documento. Si no, se dice al usuario antes de seguir.

## Restricciones
- Ninguna biblioteca nueva ni textos nuevos en la interfaz.
- Las teclas de las pruebas van solo a la ventana de la prueba: nada global.
- Aquí solo se prueba en Windows. En macOS y Linux la CI compila y pasa las pruebas, pero no abre la aplicación.

## No entra
- El hueco al abrir otra página, cambiar de pestaña o recargar con F5.
- Cambiar solo los elementos distintos, en vez del cuerpo entero.
- Escribir en elementos con formato dentro del lienzo.
