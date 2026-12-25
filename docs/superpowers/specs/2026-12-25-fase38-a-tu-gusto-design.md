# Fase 38 — Atajos y colores a tu gusto, arrastrar al código, pegar texto e invisibles: diseño

## Intención
Quien llega de otro editor trae sus teclas y sus colores en la memoria, y hoy en Temiktli son fijos. De paso
se cubren tres huecos pequeños de la edición diaria. Quien no toque nada debe notar todo igual que antes.

Cinco partes independientes. Cada una se puede entregar sola, y se construyen en este orden: atajos, colores,
invisibles, arrastrar, pegar texto.

## 1. Atajos configurables
### Qué se ve
Una sección nueva en Preferencias, «Atajos»:

```
Buscar: [ guardar            ]                     [Restablecer todos]
GENERAL
  Guardar                          Ctrl+S                    [Cambiar]
  Guardar como…                    Ctrl+Mayús+S              [Cambiar]
  Publicar…                        —                         [Cambiar]
CÓDIGO
  Duplicar línea                   Ctrl+K  (era Ctrl+D)      [Cambiar] [↺]
FIJOS
  Copiar                           Ctrl+C
```

- **Cambiar** espera una combinación. Esc cancela; Retroceso o Supr deja la orden sin atajo.
- Si está ocupada: «Ctrl+D ya es de Duplicar línea», con **Usarla aquí** (la otra orden queda sin atajo) y **Cancelar**.
- `↺` vuelve al de fábrica. Si ese ya lo usa otra orden, pregunta lo mismo.
- El cambio vale al momento en todas las vistas abiertas. Menús y Ayuda muestran siempre la tecla real.
- El buscador encuentra por el nombre de la orden y por la combinación.

### Qué se puede cambiar
| Ámbito | Órdenes |
|---|---|
| General | Las que hoy tienen tecla: abrir, guardar, guardar como, guardar todo, vista previa, preferencias, cerrar pestaña, pestaña siguiente y anterior, ampliar, reducir y zoom normal, actualizar, mostrar u ocultar el panel, sus secciones, ayuda y fragmentos |
| Código | Buscar, reemplazar, coincidencia siguiente y anterior, sugerencias, comentar, duplicar, mayúsculas, minúsculas, ir a línea, etiqueta de fuera y de dentro, seleccionar el bloque, plegar y desplegar |
| Sin tecla de fábrica | **Archivo:** nueva página, nueva desde plantilla, guardar como plantilla, publicar, conexiones, Git, comparar, compilar, abrir la carpeta de copias. **Edición:** limpiar, sangrar y reducir HTML, las nueve órdenes de tabla, exportar la tabla. **Código:** plegar todo, desplegar todo. **Vista:** las cuatro disposiciones, código primero, los tres temas, caracteres invisibles. **Menús:** Revisión y Buscar en el sitio |

La lista es cerrada. No entran las órdenes que piden confirmar o rellenar algo dentro del propio menú, ni las que
se usan una vez por página (pasar a UTF-8, separar de la plantilla, llevar un script a un archivo, elementos de
biblioteca, anchos de vista), ni descartar los cambios: una tecla suelta no debe poder perder trabajo.

### Teclas fijas
Copiar, cortar, pegar, pegar solo texto (Ctrl+Mayús+V), deshacer, rehacer, seleccionar todo, Tab, Mayús+Tab,
Intro, Esc, Supr, Retroceso, las flechas solas o con Mayús, Alt+flechas en la página (eligen y mueven
elementos), F2 en Archivos, y las teclas de las ventanas de herramientas. Alt+F4 y, en macOS, Cmd+Q son del sistema.

### Reglas
- Una combinación lleva Ctrl o Alt, o es una tecla F. Una letra sola o con Mayús no se admite: se escribe con ella.
- En macOS, Cmd hace de Ctrl, como hoy. Se guarda siempre `Ctrl`, y se muestra lo de cada sistema.
- Se mira el carácter, no la posición de la tecla, para que valga en cualquier distribución. Lo que AltGr
  escribe (`@`, `[`, `{`…) nunca es un atajo.
- Dos órdenes chocan si comparten ámbito o si una es General. Una de Código y una fija de la página, no.
- Una orden de Código solo actúa con el foco en el código. Elegida en el menú, como hoy.
- Una combinación sin orden no llega al navegador interno: F5, Ctrl+R, F7, Ctrl+W, Ctrl+F, Ctrl+P y similares
  nunca recargan, cierran ni imprimen la vista. Hoy solo se evita en parte (Ctrl+P no se atiende en ninguna
  vista principal): hay que bloquearlas en todas, sin tocar las fijas.
- El zoom conserva sus variantes (`=` y teclado numérico) mientras tenga su tecla de fábrica.
- Una tecla mantenida repite solo el zoom, las coincidencias, cambiar de pestaña, duplicar y elegir etiqueta.
  Las demás actúan una vez por pulsación. Hoy se repiten todas, también guardar.
- Las órdenes Generales valen también al escribir en la página o en un campo del panel: primero se manda lo
  escrito y después se ejecutan. Hoy es así con las teclas F y las pestañas, pero Ctrl+S y Ctrl+O no hacen nada
  mientras se edita un texto en la página, y en el panel no mandan antes el campo. Se corrige.

### Cómo se guarda
En `Prefs`, `shortcuts`: solo lo que difiere de fábrica, `{ "duplicate": "Ctrl+K", "save_as": "" }` (vacío: sin
atajo). Una orden desconocida, una combinación no admitida o una repetida se ignoran sin tocar las demás.
Si una versión futura estrena una tecla que el usuario ya usa, gana la del usuario.

### Enfoques
- **A. Una tabla común de órdenes, editable (elegido por el usuario).** Un solo sitio para las teclas; es el más caro.
- **B. Solo añadir atajos a lo que no tiene:** más barato, pero no permite cambiar los actuales.
- **C. Juegos cerrados:** lo más barato, y no son a gusto de nadie en concreto.

La tabla (orden, ámbito, tecla de fábrica, texto y mensaje) vive en un único archivo que leen Rust y las vistas,
como ya se hace con `fkeys.js` y `zoom-key.js`, a los que sustituye. Los `<kbd>` del menú y la Ayuda se rellenan
desde ella; desaparecen las teclas escritas en `popup.html` y en los textos traducidos.

## 2. Colores del código
En Preferencias → Código:

```
Tema de colores:  [ Temiktli ▾ ]     Para:  (•) Claro  ( ) Oscuro
  Etiquetas     [■]        Atributos   [■]      | <p class="a">Hola</p>
  Valores       [■]        Comentarios [■] ⚠    | <!-- nota -->
  …                                             | color: #333;
⚠ Comentarios se lee mal sobre este fondo (2,9; se recomienda 4,5).
```

- Tres temas: **Temiktli** (los de hoy), **Contraste alto** (7 o más sobre el fondo) y **Suave** (4,5 o más).
  Un tema trae su juego claro y su juego oscuro.
- Los catorce tipos que ya colorea el código, cada uno con su color para claro y para oscuro. Cambiar uno se
  aplica sobre el tema elegido y añade `↺` a su lado. Cambiar de tema conserva los colores propios; «Restablecer
  colores» los quita.
- «Para» empieza en el tema que se está viendo. La vista previa usa el fondo de esa elección, y es un ejemplo fijo.
- El aviso de contraste informa y no corrige: es una elección del usuario.
- Las etiquetas siguen al color de acento mientras no se les ponga uno propio y el tema sea Temiktli.
- Con «Colorear el código» apagado, los controles se ven desactivados.
- Se guarda en `Prefs`: `code_theme` y `code_colors` (`{ "light": { "comment": "#667788" }, "dark": {} }`), solo lo cambiado.
- El fondo del código no se cambia. Los temas no se importan ni se exportan.

**Enfoques:** temas más cambios sueltos (elegido); solo temas (no llega a «a tu gusto»); solo colores sueltos
(catorce por dos decisiones para empezar).

## 3. Caracteres invisibles
- Opción «Mostrar caracteres invisibles» en Preferencias → Código y en el menú Vista. Apagada de fábrica.
- Espacio `·`, tabulación `→`, salto de línea `¶`, en gris tenue. El espacio duro (U+00A0) y los de ancho cero
  (U+200B, U+200C, U+200D, U+FEFF) se destacan con fondo, porque suelen ser un error al pegar.
- Se pinta encima: no cambia el texto, ni lo que se copia, ni dónde se parte la línea, ni la posición del cursor.
- Funciona con ajuste de línea, pliegues y archivos grandes, donde solo se pinta lo que está a la vista.
- El fin de línea no distingue CRLF de LF; eso ya se ve en otra parte.

**Enfoques:** marcas en una capa sobre el texto (elegido); sustituir los caracteres en la capa de colores es más
simple, pero mueve el texto si el símbolo no mide lo mismo.

## 4. Llevar un archivo del panel al código
- Se arrastra una fila de Archivos, o de Recursos si es un archivo del sitio (imágenes, audio y vídeo, scripts,
  estilos y fuentes), hasta el código. Una marca enseña dónde caerá. Los elementos de biblioteca, los colores y
  las direcciones de fuera no se arrastran.
- En Archivos, el menú contextual de la fila ofrece lo mismo, «Insertar en el código», en el cursor. Sirve sin ratón, y es
  la salida si el arrastre entre vistas no funciona en algún sistema.

| Dónde cae | Imagen o medio | `.css` | `.js` | Página | Otro |
|---|---|---|---|---|---|
| HTML, texto | `<img>`, `<audio>` o `<video>`, como los que ya inserta el panel | `<link rel="stylesheet">` | `<script src>` | `<a href>` con el nombre del archivo sin extensión | `<a href>` igual |
| HTML, dentro del valor de un atributo | la ruta | la ruta | la ruta | la ruta | la ruta |
| CSS o `<style>` | `url("…")` si es imagen; si no, la ruta | `@import url("…");` | la ruta | la ruta | `url("…")` si es una fuente; si no, la ruta |
| JS, `<script>` y demás | la ruta | la ruta | la ruta | la ruta | la ruta |

- La ruta la calcula Rust igual que al insertar una imagen desde el panel, también con `<base>`; en una hoja CSS,
  desde la carpeta de la hoja. Sin carpeta de sitio, el mismo aviso que hoy.
- Un solo paso de deshacer. No sustituye lo seleccionado. En una zona bloqueada por la plantilla, no se inserta y avisa.
- Las carpetas no se arrastran. Va un archivo cada vez. Arrastrar desde fuera de Temiktli no entra.

**Enfoques:** arrastre del sistema entre las dos vistas (elegido); imitarlo siguiendo el ratón desde Rust, solo si
la prueba falla; solo menú, si falla también lo anterior.

## 5. Pegar texto de otro programa en la página
Al editar un texto ya se pega sin formato. Falta el caso de tener un elemento elegido, que hoy dice «Nada que pegar».

- **Ctrl+V:** si hay un elemento copiado en Temiktli, lo pega, como hoy. Si no, pega el texto del sistema.
- **Ctrl+Mayús+V:** siempre el texto del sistema, aunque haya un elemento copiado.
- Una línea en blanco separa párrafos: cada uno es un `<p>`. Un salto suelto dentro de un párrafo es `<br>`. Si
  no hay ninguna línea en blanco, cada línea es un `<p>`. `<`, `>` y `&` se escapan; se quitan los espacios de los extremos.
- Van detrás del elemento elegido, o al final si es el cuerpo, en un solo paso de deshacer. Donde un `<p>` no es
  válido (una fila de tabla, una lista), se aplican la comprobación y el aviso de pegar elementos.
- El menú Pegar sigue pegando solo elementos: desde ahí no se puede leer el portapapeles sin pedir permiso al usuario.
- Imágenes del portapapeles y formato no entran.

**Enfoques:** el evento de pegar de la propia vista (elegido), sin bibliotecas nuevas; leer el portapapeles desde
Rust serviría también para el menú, a cambio de una dependencia más.

## Restricciones
- Ninguna biblioteca nueva. Textos nuevos en los siete idiomas. Ningún texto nombra productos de terceros.
- Todo se maneja con teclado y se entiende sin distinguir colores.
- Aquí solo se prueba en Windows. La CI compila y corre las pruebas en macOS y Linux, pero arrastrar y pegar no
  se pueden dar por probados allí; el menú contextual cubre el arrastre.

## Comprobar antes de construir
1. En la aplicación real, que el arrastre del panel llega al código con su dato y la posición de caída.
2. Que la página recibe el evento de pegar con Ctrl+V y Ctrl+Mayús+V sin tener nada editable.
Si alguna falla, se dice al usuario antes de cambiar de enfoque.

## Listo cuando
- Con las preferencias de fábrica, todas las teclas y todos los colores son los de la 0.8.1, salvo las
  tres mejoras dichas arriba: bloqueo del navegador, repetición y guardar mientras se escribe.
- Ninguna tecla queda escrita fuera de la tabla, y una prueba lo vigila.
- Pasan las pruebas de siempre y la batería en la aplicación real, con escenarios nuevos para las cinco partes.

## No entra
Secuencias de dos pasos (Ctrl+K Ctrl+C), varias teclas para una orden, juegos de atajos de otros editores,
importar o exportar atajos y temas, atajos propios para fragmentos.
