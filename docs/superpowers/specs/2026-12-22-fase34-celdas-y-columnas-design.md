# Fase 34 — Filas, columnas y celdas combinadas: diseño

## Para qué

Hoy una tabla solo se cambia con «+ Fila» (Propiedades) y escribiendo `colspan` y `rowspan` a mano. Insertar o quitar una columna obliga a tocar cada fila en el código, y con celdas combinadas es fácil descuadrar la tabla.

## Qué hace

Submenú **Edición → Tabla**, sobre la celda (`td` o `th`) seleccionada o la más cercana que contiene la selección. En tablas anidadas, la de dentro.

| Orden | Resultado |
|---|---|
| Insertar fila encima / debajo | Una `<tr>` en la misma sección, con una celda por cada columna que no ocupa ya una celda que baja de otra fila. Las que cruzan la línea crecen (`rowspan` + 1). |
| Insertar columna a la izquierda / a la derecha | Una celda por fila. Las que cruzan la línea crecen (`colspan` + 1). Una fila que no llega a esa columna no se toca. |
| Quitar fila | Quita la fila de la celda (la primera, si ocupa varias). Las que la cruzan encogen; las que empiezan en ella y siguen pasan a la fila siguiente con su contenido. Una sección que se queda sin filas se quita. |
| Quitar columna | Igual con la columna de la celda (la primera, si ocupa varias): las que ocupan varias encogen y conservan su contenido. |
| Combinar con la de la derecha / la de abajo | Una sola celda con el contenido de las dos. |
| Dividir celda | Quita `colspan` y `rowspan`: el contenido queda en la primera y los demás huecos nacen con celdas vacías. |

- **Celdas nuevas:** `<th>` si la fila está en `thead` o solo tiene `<th>`; si no, `<td>`. Sin atributos. Al dividir, la misma etiqueta que la celda dividida.
- **Contenido al combinar:** si una está vacía (espacios, `&nbsp;` o un `<br>`), queda el de la otra. Si no, uno detrás de otro, con un `<br>` en medio salvo que en la unión ya haya un bloque (`<p>`, `<ul>`…).
- **Atributos al combinar:** quedan los de la primera. Si la segunda tenía otros (`class`, `id`, `style`…), la barra de estado los nombra.
- **`<colgroup>`:** al insertar o quitar una columna se ajusta el `<col>` o el `span` que la describe. Si describe menos columnas, no se toca.
- **Selección:** al insertar, la celda nueva de la misma fila o columna; al combinar o dividir, la primera; al quitar, la que ocupa su sitio o la anterior.
- **«+ Fila»** usa el mismo cálculo y deja de añadir celdas de más bajo un `rowspan`. Lo demás no cambia.
- **Deshacer:** un paso por orden, con su nombre. Solo se reescriben las etiquetas y celdas afectadas. Una celda o fila nueva va en su línea y con la sangría de su vecina si esta está en la suya.

## Cuándo no se hace

El submenú se apaga sin una celda, en una página de servidor o con la celda bloqueada por una plantilla o un elemento de biblioteca. Cada orden se apaga si la cuadrícula no la permite:
- combinar sin vecina, con otra sección o si las dos no forman un rectángulo;
- quitar la única fila o columna de la tabla;
- dividir una celda que ocupa un solo hueco.

Al ejecutarla, además, se explica en la barra y no se cambia nada si:
- falta escrita la etiqueta de cierre de una celda o fila que hay que tocar;
- la tabla está descuadrada: dos celdas ocupan el mismo hueco;
- el resultado, releído, no da los elementos esperados.

`rowspan="0"` («hasta el final de la sección») cuenta como tal y no se reescribe al insertar ni quitar filas. Un `rowspan` que se sale de su sección cuenta hasta el final de ella.

## Enfoques

1. **Combinar con la vecina, repitiendo (elegido):** no cambia la selección, que hoy es de un elemento en el lienzo, Propiedades y el código. Un bloque grande pide varios pasos.
2. **Seleccionar varias celdas:** más directo para bloques, pero obliga a cambiar la selección en las tres vistas. Puede venir después: usaría el mismo cálculo.

La tabla se cambia sobre el texto, como «+ Fila» y Formato, y no moviendo nodos: así se conserva el formato de lo que no se toca.

## Fuera

Dividir en más celdas de las que había, mover u ordenar filas y columnas, cambiar anchos arrastrando, convertir texto en tabla y las páginas de servidor.
