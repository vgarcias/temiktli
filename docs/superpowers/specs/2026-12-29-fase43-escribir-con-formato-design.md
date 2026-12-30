# Fase 43 — Escribir y dar formato en el lienzo: diseño

## Intención
MayankMZK (incidencia #2) mantiene las noticias de una escuela: pega desde un procesador de textos y retoca el
resultado. Quiere hacerlo en la página, con negrita, cursiva y títulos, sin pasar por el código.

## Cómo es hoy
- Doble clic escribe en un elemento que solo tiene texto (`startEdit`, `isTextOnly`). Si tiene una negrita o un
  enlace, no pasa nada ni se avisa. Nada en la pantalla dice que se puede escribir.
- Intro termina, Esc cancela, Ctrl+S guarda sin dejar de escribir, y lo escrito se copia para recuperarlo.
- `EditText` manda el texto y Rust cambia el elemento (`SetText`). `with_inner_html` y `with_retagged` ya cambian un
  trozo del texto de la página sin tocar el resto.

## Enfoques
- **A. Por bloque (elegido por el usuario):** se edita un párrafo, título, elemento de lista o celda cada vez. Un clic
  sigue seleccionando y arrastrar sigue moviendo. Sin formato a varios párrafos a la vez.
- **B. Por zona:** el cursor recorre los bloques seguidos. Más casos delicados al unir bloques, listas y tablas.
- **C. Página entera editable:** lo más parecido a un procesador de textos, pero choca con seleccionar, arrastrar,
  Supr y Ctrl+V de hoy, y es donde más fácil resulta estropear código ajeno.

## Qué se nota
### Entrar
- Doble clic sobre el texto, o Intro con el elemento seleccionado, pone el cursor en su bloque. Con doble clic queda
  donde se pulsó; con Intro, al final.
- Son bloques `p`, `h1`–`h6`, `li`, `td`, `th`, `dt`, `dd`, `caption`, `figcaption`, `blockquote`, `address` y `div`, si dentro solo hay
  texto y elementos de línea (también imágenes y saltos). Doble clic en una negrita edita su párrafo.
- Lo demás que solo tiene texto (un botón, un enlace suelto, `pre`) se edita como hoy: sin barra, e Intro termina.
- Al seleccionar algo que se puede escribir, la barra de estado dice «Doble clic o Intro para escribir».
- Si no se puede, dice por qué: tiene otros bloques dentro, lo fija la plantilla o lleva código de servidor.

### La barra
```
        ┌───────────────────────────────┐
        │ Párrafo ▾ │ N  C │ Enlace │ ⌫ │
        └───────────────────────────────┘
  La escuela abre sus puertas el |lunes 8 de enero.
```
- Aparece encima del bloque mientras se escribe; debajo si arriba no cabe. No tapa el texto que se escribe.
- **Formato:** párrafo, títulos 1 a 6. Solo en `p` y `h1`–`h6`; en los demás bloques no sale.
- **Negrita** (Ctrl+B) y **cursiva** (Ctrl+I): ponen `<strong>` y `<em>`; quitan también `<b>` e `<i>`. El botón se ve pulsado si el
  cursor está dentro.
- **Enlace** (Ctrl+K): un campo en la propia barra con la dirección. Sobre un enlace, la cambia o lo quita. Sin nada
  seleccionado y fuera de un enlace, está desactivado.
- **Quitar formato:** de lo seleccionado, quita negrita, cursiva, subrayado, tachado, `font` y `span`. Los enlaces y las imágenes quedan.
- Se maneja con el teclado y tiene nombres para lectores de pantalla. Los tres atajos salen en Preferencias → Atajos y se
  pueden cambiar. Solo valen mientras se escribe en un bloque.

### Escribir
- **Intro** parte el párrafo en dos. Al final de un título, el siguiente es un párrafo; en una lista, otro elemento. En una
  celda y en los demás bloques, hace un salto de línea. El bloque nuevo repite la clase del párrafo o elemento de lista partido, no su `id`.
- **Mayús+Intro** es siempre un salto de línea (`<br>`).
- **Retroceso** al principio une el bloque con el anterior solo si se creó en esta misma edición.
- **Ctrl+Z y Ctrl+Y** deshacen y rehacen lo escrito y el formato mientras se edita. Al salir, todo es un solo paso del
  Historial, «Editar texto». Ctrl+S a mitad cierra un paso, como hoy: Esc y Ctrl+Z vuelven como mucho a lo guardado, y
  lo que siga es otro paso.
- **Pegar** mientras se escribe pone solo el texto, como hoy; las líneas en blanco separan párrafos donde Intro los crea, y
  en los demás bloques son saltos. Pegar con formato sigue siendo con el elemento seleccionado.
- **Salir:** un clic fuera acepta y Esc cancela todo lo de esta edición, como hoy. Con el campo de la dirección abierto, Esc
  solo cierra el campo.
- Un bloque que queda vacío se queda, vacío.

## Cómo queda el código
- Solo cambia el bloque editado; el resto del archivo, igual byte a byte.
- Dentro del bloque, lo que no se tocó se copia tal como estaba escrito: entidades, comillas, mayúsculas, atributos y
  comentarios. Poner una negrita en una palabra cambia solo esa palabra.
- Entrar y salir sin cambiar nada no crea ningún paso ni marca la página como modificada.
- Nunca se escriben estilos, clases ni atributos inventados por el navegador, ni `&nbsp;` que el usuario no haya puesto.
- Marcas repetidas o vacías (`<strong></strong>`) no se escriben si las creó la edición.

## Cómo se hace
1. **El lienzo edita y Rust escribe.** El lienzo manda el contenido del bloque (o de los bloques, si se partió) con los
   `data-tk-id` de lo que ya existía. Rust no confía en ese HTML: lo lee y escribe otro, con solo lo permitido.
2. **Lo conocido se copia del original por su número;** lo nuevo solo puede ser texto, `strong`, `em`, `a` con `href`, `br` y los
   bloques partidos. Cualquier otra cosa deja su texto.
   Un elemento de línea que ya existía se puede cortar en dos (Intro en medio de un enlace, quitar la negrita a una parte):
   las dos mitades llevan su etiqueta y sus atributos, y el `id` queda solo en la primera. Un número conocido puede
   llegar, por eso, más de una vez.
3. **Un solo cambio del documento,** con `ReplaceDocument` y las vigilancias de hoy (plantilla, biblioteca, servidor). Si se
   rechaza, el lienzo vuelve a lo que había y la barra de estado dice por qué.
4. **Guardar mientras se escribe** no quita el cursor ni la selección, igual que hoy.
5. **Texto que llega tarde** (cambio de pestaña) va a su página, y **la copia de recuperación** guarda también el formato.
6. La barra cuelga de `<html>`, aislada del estilo de la página, como el recuadro de selección.

## Protegido
- Un bloque con código de servidor dentro no se escribe en el lienzo: ahí ese código no se ve y se podría borrar sin
  saberlo. Se avisa y se edita en el código, como hoy.
- Cuenta como código de servidor `<% … %>`, un control (`<asp:…>`) y cualquier elemento con `runat="server"`, dentro del
  bloque o en su propia etiqueta.
- Tampoco se escribe en un bloque que lleve dentro un campo o botón de formulario, `script`, `style`, `svg`, `iframe`, vídeo, audio o
  una etiqueta personalizada. Se avisa igual.
- Una dirección de enlace con `javascript:` o con código de servidor no se acepta.

## Listo cuando
- En la aplicación, en `.html` y `.aspx`: negrita, cursiva, enlace, título, Intro, deshacer y guardar, con el resto igual byte a byte.
- Pruebas al azar: tras cualquier serie de órdenes, el archivo reparsea igual que lo que se veía en el lienzo, lo no tocado
  está igual, y solo salen las etiquetas permitidas.
- Ctrl+S a media palabra no pierde teclas, y un cierre inesperado recupera el texto con su formato.
- Los textos nuevos están en los 7 idiomas y pasan todas las pruebas de hoy.

## Restricciones
- Ninguna biblioteca nueva. Aquí solo se prueba en Windows; en macOS y Linux la CI compila y pasa las pruebas, pero no
  abre la aplicación.

## No entra
- Dar formato a varios bloques a la vez, ni unir bloques que ya existían.
- Elementos de lista con otra lista dentro, y crear listas o tablas al escribir.
- Pegar con formato dentro de un bloque, colores, tamaños y tipos de letra.
- Seleccionar varias celdas.

## Decidido al escribir el diseño
Sin preguntarlo al usuario; se puede cambiar al revisarlo: los tres atajos, lo que hace Intro en cada bloque, que Ctrl+S cierre
un paso, cómo se corta un elemento de línea y qué contenido impide escribir.
