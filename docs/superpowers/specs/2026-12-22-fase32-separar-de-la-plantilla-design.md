# Fase 32 — Separar una página de su plantilla

**Para qué:** que una página creada desde una plantilla pueda editarse entera y deje de ponerse al día
con ella. Es también el primer paso para cambiarla de plantilla.

**Qué hace:** Edición → Separar de la plantilla quita las marcas `Instance…` de la página y nada más.
- Solo está activa si la página sale de una plantilla (`InstanceBegin template="…"`).
- Queda sin guardar; un solo Deshacer devuelve las marcas y el bloqueo. No pide confirmación.
- Los elementos de biblioteca conservan sus marcas: siguen bloqueados y al día con su `.lbi`.
- Las entradas de las repetibles quedan como HTML normal; los valores de los parámetros se pierden.
- Funciona con marcas que no cuadran y con una plantilla que ya no existe.
- Si la pestaña activa es de texto y es una página HTML, se separa esa y no la del lienzo.
- No está en las páginas de servidor.

**Alternativas:** quitar solo las marcas del texto (elegida: lo demás queda como está escrito) o
reconstruir la página sin plantilla (podría cambiar el formato y no valdría con marcas rotas).

**Detalle:** una marca que ocupaba una línea deja esa línea vacía; quitarla podría cambiar un `<pre>`.

**Fuera:** aplicar una plantilla a una página existente. Necesita su propio diseño (a qué región va
cada parte y qué hacer con lo que no encaja).
