# Fase 31 — Elementos de biblioteca (diseño)

Aprobado el 2026-12-22.

## Intención
Los sitios hechos con Dreamweaver comparten trozos de HTML (un pie, un menú) guardados en `Library/*.lbi`.
Cada página lleva una copia entre marcas:

```html
<!-- #BeginLibraryItem "/Library/pie.lbi" --><footer>…</footer><!-- #EndLibraryItem -->
```

Temiktli debe entenderlos: no dejar cambiar la copia por error y poner al día las páginas al cambiar el
original. El formato está descrito de memoria, sin especificación ni un sitio real con que contrastarlo.

## Enfoques
- **Módulo propio, `library.rs`, junto a `template.rs` (elegido):** comparte el ajuste de enlaces, la
  búsqueda de páginas y el bloqueo. Una página puede tener varios elementos y además una plantilla.
- **Ampliar `template.rs`:** menos archivos, pero mezcla reglas opuestas: una plantilla bloquea todo salvo
  las regiones; un elemento bloquea solo su trozo. Descartado.

## Comportamiento

| Acción | Qué pasa |
|---|---|
| Abrir una página que los usa | El trozo se ve, bloqueado. Cambiarlo se rechaza con un aviso que nombra el archivo. |
| Editar el elemento | El `.lbi` se abre como una página más, con lienzo y código. |
| Guardar el `.lbi` | Las páginas y plantillas que lo usan se ponen al día y quedan sin guardar. Se puede deshacer. |
| Insertar | Desde Recursos → Biblioteca, donde iría una pieza, con los enlaces ajustados a la página. |
| Abrir el original | Desde Edición, con algo del elemento seleccionado. |
| Separar | Quita las marcas: esa copia pasa a ser HTML normal. Un paso de deshacer. |
| Crear desde la selección | Pide un nombre, crea `Library/<nombre>.lbi` y rodea lo seleccionado con las marcas. |

### Reglas del bloqueo
- Un elemento entero se puede borrar o mover con lo que lo contiene. Lo que se rechaza es cambiar lo que
  hay entre sus marcas.
- En la vista de código, borrar las marcas equivale a separar. Escribir unas marcas a medias no bloquea nada.
- Los espacios en blanco no cuentan como cambio, igual que en las plantillas.
- Dentro de lo que fija una plantilla manda la plantilla; dentro de una región editable, el elemento.

### Actualización
- La ruta de las marcas se compara sin distinguir mayúsculas y se deja como estaba escrita.
- Un `<meta charset>` (o su forma `http-equiv`) al principio del `.lbi` es del archivo, no del contenido:
  no pasa a las páginas.
- «Guardar todo» guarda primero los elementos, luego las plantillas y luego las páginas.

### Crear
- Nunca pisa un archivo que ya existe. El `.lbi` lleva la codificación de la página.
- Deshacer en la página quita las marcas; el archivo creado se queda.

## Límites
- Las páginas de servidor quedan fuera, como con las plantillas.
- No se admite un elemento dentro de otro.
- Renombrar o mover un `.lbi` no cambia las marcas de las páginas (hoy pasa igual con las plantillas):
  dejan de ponerse al día.
- Un elemento usado en 100 páginas deja 100 pestañas sin guardar.
- Ningún texto de la aplicación nombra productos de terceros.
