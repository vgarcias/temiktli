# Fase 41 — Pegar en la página con formato y tablas: diseño

## Intención
El autor de la incidencia 2 recibe las noticias de su colegio en documentos de Word y quiere pegarlas en la
página ya convertidas en HTML, con sus tablas, y retocar solo un poco. Hoy Ctrl+V en el lienzo pega solo texto.

## Cómo es hoy
- El lienzo manda el texto del portapapeles (`PasteText`), y `plaintext.rs` lo convierte en párrafos.
- Se pega detrás del elemento elegido (`with_pasted`), en un paso de deshacer. En una página de servidor también,
  y lo demás del archivo queda idéntico: comprobado con 3,5 millones de caracteres (unos 2 s en leer y comprobar).
- `clean.rs` limpia restos de Word, pero deja las listas como párrafos con «·» o «1.», los anchos fijos de las
  tablas y las imágenes que apuntan a archivos temporales.

## Qué se nota
- **Ctrl+V** con un elemento elegido pega lo copiado en otro programa con su formato. Un solo paso de deshacer.
- **Ctrl+Mayús+V** sigue pegando solo texto. Con un elemento copiado en Temiktli, Ctrl+V pega ese, como hoy.
- Si lo copiado no trae formato, se pega como texto, igual que ahora.
- La barra de estado dice que se ha pegado y, si las había, cuántas imágenes faltan.
- Al escribir dentro de un texto y en la vista de código no cambia nada: ahí se pega solo texto.

### Qué se conserva
| En el documento | En la página |
|---|---|
| Títulos | `h1`…`h6`, con su nivel. El estilo Título de Word, `h1` |
| Párrafos y saltos | `p` y `br`. Los párrafos vacíos se quitan |
| Negrita, cursiva, subrayado, tachado, sub y superíndice | `strong`, `em`, `u`, `s`, `sub`, `sup`, también si vienen como estilo |
| Enlaces | `a`, si llevan a `http`, `https`, `mailto`, `tel` o a un sitio relativo |
| Listas con viñetas o números, con niveles | `ul` y `ol` anidados. Si la numeración no empieza en 1, `start` |
| Tablas | `table`, `tbody`, `tr`, `td`, con `colspan` y `rowspan`. Las filas marcadas como cabecera, `thead` y `th` |
| Centrado, a la derecha o justificado | `style="text-align:…"` en el párrafo o la celda |
| Anchos de columna | porcentajes, en la primera fila sin celdas combinadas, si se conocen todos |

### Qué se quita
Tipos de letra, tamaños, colores, márgenes, bordes, clases e identificadores: manda el diseño de la web. También
imágenes, comentarios, y todo lo que no esté en la tabla, del que queda su texto. De scripts y estilos no queda nada.
Tampoco de los comentarios de revisión ni de lo borrado con control de cambios: el autor no los quería publicar.

## Enfoques
- **A. El limpiador actual y pegar:** muy poco trabajo, con los fallos de arriba.
- **B. Un convertidor propio (elegido por el usuario):** lee lo copiado y escribe de nuevo solo lo permitido.
- **C. Que pegue el navegador:** conserva más aspecto, pero llena la página de estilos y cambia según el sistema.

## Cómo se hace
1. **El convertidor** (`richpaste.rs`, en `temiktli-core`). Recibe el HTML del portapapeles, lo lee con el lector que
   ya usa el programa y escribe otro desde cero con la lista de arriba. Lo que no conoce no pasa: no hay nada que
   olvidar quitar. Devuelve el fragmento, cuántos elementos tiene y cuántas imágenes había.
2. **Listas de Word.** Vienen como párrafos con `mso-list` (lista y nivel) y la viñeta o el número escritos dentro.
   Con eso se arma la lista: número o letra, `ol`; lo demás, `ul`. El signo se quita.
3. **Celdas.** Una celda con un solo párrafo lleva el texto sin `p`; con varios, los conserva. Las tablas dentro de
   otra tabla se conservan.
4. **Escrito para leerlo:** un bloque, una fila o un elemento de lista por línea, con sangría de dos espacios.
5. **El lienzo** (`editor-inject.js`) manda también el HTML. `PasteText` gana `html`, que puede faltar.
6. **Dónde se puede.** Las comprobaciones de hoy, sin cambios: donde no cabe un párrafo, en una parte fijada por la
   plantilla o con el diseño bloqueado, se avisa y no se pega nada.
7. **Límites.** Más de 5 millones de caracteres de HTML se pegan como texto. Un anidado muy hondo se aplana, y uno de miles de niveles
   se pega como texto: leerlo llevaría minutos.

## Listo cuando
- Hay pruebas con muestras al estilo de Word, de LibreOffice, de Google Docs y de una página web: títulos, listas de
  varios niveles, tablas con celdas combinadas, formatos como estilo, imágenes y párrafos vacíos.
- Con entradas al azar y hostiles (scripts, `onclick`, `javascript:`, etiquetas sin cerrar) solo salen etiquetas y
  atributos permitidos, y el texto no se pierde.
- En la aplicación, en `.html` y en `.aspx` dentro de un `asp:Content`: se pega, se ve, se deshace de una vez y el
  resto del archivo queda byte a byte igual. Ctrl+Mayús+V y lo copiado en Temiktli siguen como hoy.
- Alguien lo prueba con un documento real de Word antes de publicarlo.

## Restricciones
- Ninguna biblioteca nueva. Textos nuevos en los siete idiomas, sin nombrar productos de terceros.
- En las pruebas el portapapeles es fabricado: el del usuario ni se lee ni se cambia.
- Aquí no hay Word para probar. En macOS y Linux no se sabe si la vista entrega el formato: si no, se pega texto.

## No entra
- Escribir en elementos con formato dentro, y negrita o cursiva al escribir en el lienzo: lo siguiente.
- Editar tablas en páginas de servidor y ajustar anchos con el ratón.
- Imágenes, dibujos y ecuaciones. Las notas al pie quedan como texto normal, al final.
- El menú Pegar, que desde ahí no puede leer el portapapeles.
