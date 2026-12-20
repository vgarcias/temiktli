# Fase 22 — Archivos que no son UTF-8 — diseño

Fecha: 2026-12-20. Rama: `main`. Estado: aprobado por el usuario el 2026-12-20 (enfoque, los cinco
puntos del comportamiento y la dependencia `encoding_rs`). Lo marcado **[decisión mía]** se añadió
al escribirlo.

## Intención

Quien mantiene un sitio antiguo (sobre todo `.aspx` en Windows-1252) debe poder abrir, editar y
guardar sus archivos sin estropear las tildes ni el sitio publicado. Hoy Temiktli los rechaza, y las
funciones del sitio (buscar, renombrar, enlaces, plantillas, Recursos) se los saltan.

## Enfoques

- **Conservar la codificación de cada archivo, con `encoding_rs`. Elegido.**
- Convertir todo a UTF-8 al guardar: más simple, pero rompe el sitio si el servidor o `web.config`
  fijan otra codificación.
- Tablas propias: evita la dependencia, pero solo cubre Windows-1252.

## Comportamiento

1. **Detectar**, en este orden:
   1. BOM: UTF-8, UTF-16 LE o UTF-16 BE.
   2. Si los bytes son UTF-8 válido con algún carácter no ASCII: UTF-8, declare lo que declare.
   3. La declarada: `<meta charset>` o `<meta http-equiv>` en los primeros 1024 bytes, `@charset` al
      principio de una hoja, `encoding` de `<?xml … ?>`.
   4. Solo ASCII y sin declarar: UTF-8. Lo demás: Windows-1252.
   - **[decisión mía]** Una página de servidor solo con ASCII sigue siendo UTF-8 aunque su `<meta>`
     diga otra cosa: en ASP.NET ese `<meta>` habla de la respuesta, no del archivo.
   - **[decisión mía]** Solo se abre si volver a codificar el texto da los mismos bytes. Si no, o si
     hay bytes nulos sin BOM (binario), se rechaza con un aviso, como hoy.
2. **Guardar en la misma codificación.** Lo que no se edita queda byte a byte igual. La barra de
   estado enseña la codificación si no es UTF-8.
3. **Un carácter que no cabe** (un emoji en Windows-1252): no se escribe nada, ni la copia del
   original. El aviso dice el carácter, su línea y la codificación, y la pestaña sigue con cambios.
4. **Archivo → Convertir a UTF-8**, para la pestaña activa; desactivada si ya es UTF-8. Cambia la
   codificación y la declaración del texto, y deja la pestaña con cambios: no escribe hasta guardar.
   - **[decisión mía]** No se puede deshacer (vacía el historial de ese archivo, como Revertir);
     «Revertir al disco» recupera la página mientras no se haya guardado.
   - **[decisión mía]** Se convierten con BOM los `.aspx`, `.ascx`, `.master`, `.cs` y `.vb` (sin él,
     ASP.NET puede leerlos con otra codificación) y, desde la revisión final, las páginas, hojas y
     scripts que no declaran UTF-8 donde mira el navegador, que los leería con otra.
5. **Todo el sitio con la misma regla:** buscar, reemplazar, renombrar con «actualizar enlaces»,
   comprobar enlaces, plantillas, Recursos, Estilos y lo que el lienzo carga del sitio.
6. **[decisión mía]** Si al guardar el texto declara una codificación distinta de la del archivo
   (cambiar el `<meta>` a mano), se guarda en la del archivo y se avisa, nombrando las dos.

## No objetivos

Elegir a mano la codificación de un archivo, convertir un sitio entero, convertir a algo que no sea
UTF-8, leer `web.config`, importar CSV en otras codificaciones.

## Sería un fallo

- Cambiar un solo byte de lo no editado, o escribir `?` o `&#…;` en lugar de un carácter.
- Que un archivo UTF-8 de hoy se abra o se guarde de otra manera (salvo el solo-ASCII que declara otra
  codificación, que hoy se guarda mal).
