# Fase 9 — Guardado seguro — diseño

Fecha: 2026-12-07. Rama: `fusion`. Estado: aprobado por el usuario el 2026-12-07; el supuesto 6
se afinó al escribir el plan (qué pasa si la carpeta de copias no puede recibir una copia).

## Intención y porqué

Guardar no debe exponer ni estropear nada. La revisión de la Fase 8 dejó dos cosas abiertas:

1. **Las copias `.bak` viven dentro del sitio.** Antes de sobrescribir un archivo por primera vez,
   Temiktli deja a su lado una copia del original (`index.html.bak`). El panel Archivos no las
   muestra, así que quien sube la carpeta tal cual las sube sin verlas. Con las páginas era
   inofensivo; desde la Fase 8 también se editan `.php`, y un `config.php.bak` se entrega como
   texto, con su código y sus credenciales.
2. **Una página con fines de línea de Windows se estropea desde la vista de código.** El cuadro de
   texto de la vista convierte `\r\n` en `\n`. En una página con `\r\n`: (a) el cursor del código
   nunca selecciona el elemento en el lienzo, porque la vista cree que su texto no es el del
   documento; (b) Ctrl+S dentro de la vista de código, o la primera edición ahí, devuelve la página
   entera con `\n` y se guarda sin sus `\r\n`. La Fase 8 lo arregló para las pestañas; el documento
   sigue igual. El núcleo no tiene el problema: al insertar desde el lienzo ya usa el fin de línea
   del archivo (`pretty::detect_eol`, `reformat::uses_crlf`).

## Objetivos

1. La copia del original de cada archivo se guarda fuera de la carpeta del sitio, en la carpeta de
   datos de Temiktli.
2. Se puede llegar a esas copias desde el programa (abrir su carpeta).
3. Una orden muda fuera del sitio las `.bak` que ya hay dentro, cuando el usuario la pide.
4. Una página con `\r\n` se puede ver, recorrer y editar en la vista de código sin perder sus fines
   de línea, y el cursor del código selecciona el elemento en el lienzo.
5. `README.md`, `docs/fusion-paridad.md` y `scripts/e2e/README.md` quedan al día.

## No objetivos

- Historial de copias (una por día, versiones): sigue habiendo una copia por archivo, el original.
- Restaurar una copia desde el programa: se abre la carpeta y se copia a mano.
- Limpiar o caducar copias: no se borran solas.
- Que la copia siga al archivo cuando se renombra, se mueve o se borra desde Archivos.
- Mostrar las `.bak` en el panel Archivos: siguen ocultas.
- Cambiar cómo se guarda una página que no pasa por la vista de código: se sigue guardando como
  hoy (formato original conservado, byte a byte donde no se editó).
- Elegir el fin de línea de un archivo, o convertirlo a propósito.
- Los menores aplazados de la Fase 8.

## Antiobjetivos (sería un fallo aunque «funcione»)

- Sobrescribir un archivo que existía sin que quede copia de su original en algún sitio.
- Pisar una copia que ya existe con contenido más nuevo: la copia es siempre el original.
- Dejar una `.bak` nueva dentro del sitio, salvo el caso de reserva del supuesto 6.
- Mudar o borrar una `.bak` que no es de un archivo que Temiktli edita (`datos.sql.bak`).
- Perder una copia al mudarla: el origen solo se borra cuando la copia de destino está escrita.
- Que la prueba de extremo a extremo escriba en la carpeta de datos real del usuario, o abra
  ventanas del explorador de archivos.
- Cualquier cambio en una página con `\n` (casi todas las creadas con Temiktli): ni un `\r` añadido,
  ni un comportamiento distinto.
- Que una página con `\r\n` que no se toca en el código deje de guardarse como hoy.
- Una regresión en las pestañas de la Fase 8 (sus fines de línea, su guardado, su búsqueda).

## Comportamiento decidido por el usuario

El usuario eligió esto el 2026-12-07.

- **Copias fuera del sitio**, para todos los tipos (páginas, hojas y los demás), no solo `.php`.
- **Alcance de la fase**: las copias y los fines de línea del documento, juntos.
- **Copias que ya están dentro de los sitios**: una orden que las muda cuando el usuario la pide.
  Nada se mueve solo.
- **Enfoque**: el A (abajo): una copia por archivo, y los fines de línea del documento se
  convierten solo en la frontera con la vista de código.

## Parte 1: copias fuera del sitio

### La carpeta de copias

`backups`, dentro de la carpeta de datos de Temiktli (`config::data_dir()`): `%APPDATA%\Temiktli`
en Windows, `data` junto al ejecutable en modo portable, y sus equivalentes en macOS y Linux.

La copia de un archivo repite su ruta completa debajo de `backups`, con el nombre del archivo tal
cual (sin `.bak`):

| Archivo | Copia |
|---|---|
| `D:\sitio\css\main.css` | `backups\D\sitio\css\main.css` |
| `\\servidor\recurso\sitio\a.html` | `backups\UNC\servidor\recurso\sitio\a.html` |
| `/home/ana/sitio/a.html` | `backups/home/ana/sitio/a.html` |

La ruta del archivo se resuelve antes de traducirla (`canonicalize`), para que el documento y las
pestañas de un mismo sitio caigan en la misma carpeta aunque el sitio se haya abierto por una ruta
corta o por un acceso. Las rutas resueltas de Windows (`\\?\D:\…`, `\\?\UNC\…`) dan la misma copia
que su forma normal. La letra de unidad va en mayúscula.

### Cuándo se hace la copia

Antes de sobrescribir un archivo (los tres sitios que hoy llaman a `backup_original`: guardar el
documento, guardar las pestañas y «nueva página desde plantilla» cuando pisa un archivo):

1. Si el archivo no existe todavía, no hay nada que copiar.
2. Si ya hay copia suya en la carpeta de copias, no se hace otra.
3. Si tiene una `.bak` al lado (de antes de esta fase), no se hace otra: su original es esa, y se
   muda con la orden de abajo.
4. Si no, se copia byte a byte a la carpeta de copias, creando las carpetas que falten.

Si la carpeta de copias no puede recibir la copia, se hace al lado del archivo (supuesto 6). Si
tampoco se puede ahí, no se guarda (como hoy) y se avisa con el motivo.

### Lo que ve el usuario

La barra de estado, tras un guardado que hizo copia, dice «· original en la carpeta de copias» en
lugar de «· original en index.html.bak».

El menú Archivo gana un grupo con dos entradas, tras «Revertir al disco»:

```
Archivo
  Nuevo                              ▸
  Abrir…                        Ctrl+O
  Recientes                          ▸
  Guardar                       Ctrl+S
  Guardar como…           Ctrl+Mayús+S
  Revertir al disco
  ────────────────────────────────────
  Abrir la carpeta de copias
  Mudar las copias .bak del sitio (3)
  ────────────────────────────────────
  Nueva página desde plantilla…
  Guardar como plantilla…
  ────────────────────────────────────
  Cerrar
```

- **Abrir la carpeta de copias** abre, en el explorador de archivos del sistema, la carpeta de
  copias del sitio abierto (la que repite la ruta de su raíz). Si ese sitio aún no tiene copias,
  abre `backups`; si tampoco existe, la barra de estado dice que todavía no hay copias.
- **Mudar las copias .bak del sitio (N)** mueve a la carpeta de copias las `.bak` del sitio y dice
  en la barra de estado cuántas movió. N es el número de las que movería, contado al abrir el menú
  Archivo; con N = 0, o sin sitio, la entrada está desactivada y sin número.

### Qué `.bak` se mudan

Las que están dentro de la raíz del sitio abierto y cuyo nombre, quitado el `.bak` final (sin
distinguir mayúsculas), es de un tipo que Temiktli edita según la tabla de `filekind.rs`:
`index.html.bak`, `css/main.css.bak`, `js/app.js.bak`, `config.php.bak`. No se tocan
`datos.sql.bak`, `foto.png.bak` ni `algo.bak`. Da igual que el archivo original siga existiendo.

Se recorre el sitio entero como lo hace «Comprobar enlaces» (`fileops::walk_all`): sin lo oculto,
sin enlaces simbólicos y sin `node_modules` ni `target`.

El destino de cada una es la copia de su archivo (`…\css\main.css`). Si ese destino ya existe, no
se pisa: se muda como `main.css.2`, `main.css.3`… (el primero libre). Se mueve con un renombrado;
si no se puede (otra unidad), se copia y, solo con la copia escrita, se borra el origen. La que no
se pueda mudar se queda donde está y se cuenta aparte en el aviso.

## Parte 2: fines de línea del documento

El documento se queda en memoria como está (con sus `\r\n`). Se convierte solo donde su texto cruza
hacia la vista de código o hacia el menú Buscar, y de vuelta:

1. **Hacia la vista de código**: recibe el texto del documento con `\n` en cada línea (su «texto de
   vista»). Así lo que la vista tiene es exactamente lo que se le mandó.
2. **De vuelta** (`SetSource`): si lo que llega es igual al texto de vista, no hay cambio. Si es
   distinto, se le pone el fin de línea del documento antes de reemplazarlo. El fin de línea del
   documento es `\r\n` si es el de la mayoría de sus saltos de línea en ese momento (la misma regla
   que las pestañas); si no, `\n`.
3. **Posiciones que van y vienen**: la posición del cursor que manda la vista (`CursorAt`) se
   traduce al texto del documento. Marcar en el código el elemento elegido en el lienzo e ir a un
   resultado de búsqueda siguen yendo por línea y columna; su longitud se mide sobre el texto de
   vista (sin contar los `\r`).
4. **Buscar y Reemplazar en el sitio**: el documento va al menú Buscar como texto de vista. Al
   reemplazar en el documento, la longitud se compara con el texto de vista y el texto reemplazado
   recibe el fin de línea del documento antes de aplicarse.

Consecuencias:

- Una página con `\r\n` abierta y guardada desde la vista de código sin tocarla no cambia.
- Editada en el código, conserva `\r\n` en todas sus líneas, también en las nuevas.
- El cursor del código selecciona el elemento en el lienzo.
- Una página con `\n` no nota nada: su texto de vista es su texto.

## Enfoques considerados

**Copias**

- **A (elegido): repetir la ruta del archivo bajo `backups`, una copia por archivo.** Se puede
  recorrer a mano, no necesita índice y conserva el sentido de hoy: la copia es el original.
- Una carpeta por sitio con nombre calculado (un resumen de su ruta) y un índice: evita rutas
  largas, pero las copias dejan de poder encontrarse a mano.
- Historial por día: más red de seguridad, más disco y una política de caducidad que nadie ha
  pedido. Descartado por el usuario.
- No hacer copia de los `.php`: quita la red justo donde un error duele más. Descartado por el
  usuario.

**Fines de línea del documento**

- **A (elegido): convertir en la frontera.** No toca el guardado ni el núcleo; una página que no se
  edita en el código se sigue guardando byte a byte.
- B: guardar el documento en memoria con `\n` y reponer el fin de línea al escribir, como las
  pestañas. Una sola regla, pero toca el guardado de todas las páginas, se salta lo que el núcleo
  ya hace bien y dejaría uniforme con cualquier guardado una página con fines mezclados.

## Supuestos

Los marcados «(mío)» son decisiones de quien escribe el diseño, no del usuario.

1. (mío) El nombre de la carpeta es `backups` y las copias no llevan `.bak`: para restaurar se
   copia el archivo de vuelta tal cual.
2. (mío) Una copia que ya existe nunca se pisa, tampoco al mudar: la mudada toma un sufijo
   numérico.
3. (mío) Un archivo con `.bak` al lado no genera copia nueva al guardarlo (regla 3 de «Cuándo se
   hace la copia»): así no hay nunca dos «originales» de un archivo en el flujo normal.
4. (mío) La orden de mudar no borra nada y dice a dónde fueron. No se puede deshacer con Ctrl+Z.
   Afinado tras la revisión: la raíz puede ser la carpeta de un documento suelto (`Documentos`),
   y se llevaría las `.bak` de otros programas. Por eso pide una segunda pulsación dentro del
   menú, que nombra la carpeta (como el borrado de snippets; no un diálogo nativo). Se desarma
   sola a los 6 s o al abrir otro menú.
5. (mío) N se cuenta al abrir el menú Archivo y tras mudar, no en cada guardado: recorrer un sitio
   grande entero en cada guardado sería caro. Afinado tras la revisión: al abrir el menú se cuenta
   con límite (5 000 entradas y 200 ms, sin hilos); si no da tiempo, la orden se ofrece sin número
   y activa.
6. (mío) Caso de reserva: sin carpeta de datos (el sistema no da una), con una ruta que no se
   sabe traducir, o cuando la carpeta de copias no puede recibir la copia (sin permiso, ruta
   demasiado larga, un nombre que choca con una carpeta), la copia se hace al lado del archivo
   como hasta ahora (`.bak`) y la barra de estado lo dice con el texto de hoy. Siempre hay copia,
   y un fallo de la carpeta de copias no impide guardar el trabajo.
7. (mío) Abrir la carpeta usa el programa del sistema (`explorer`, `open`, `xdg-open`) con
   `std::process::Command`. Sin dependencias nuevas.
8. (mío) En modo portable las copias viajan con el programa (`data\backups`), y la letra de unidad
   puede cambiar de un equipo a otro: en ese caso se hace una copia nueva bajo la letra nueva.
9. (mío) La carpeta de copias puede contener archivos delicados (un `.php` con credenciales): queda
   en el perfil del usuario, fuera de cualquier sitio. El README lo dice.
10. (mío) Un documento con fines de línea mezclados que se edita en el código se guarda entero con
    el de la mayoría (hoy se guarda entero con `\n`). Si no se edita en el código, no cambia.
11. (mío) Un `\r` suelto en el documento cuenta como salto de línea en la vista; al volver, toma el
    fin de línea del documento.
12. (mío) Un documento nuevo, sin archivo, sigue naciendo con `\n`.
13. (mío) Los textos nuevos van en los siete idiomas. `status.saved_backup` cambia de texto; el de
    hoy se conserva con otra clave para el caso de reserva.
14. (mío) Las pestañas no cambian: ya guardan `\n` en memoria (Fase 8). Se permite llevar `Eol`,
    `lf`, `from_disk` y `to_disk` a un módulo propio para compartirlos con la frontera del
    documento.

## Qué queda a quien lo construya

- Nombres de funciones, de mensajes del protocolo y de claves de texto; en qué módulo vive cada
  cosa (se sugiere uno nuevo para las copias, sin dependencias de `App`).
- Cómo llega N al menú (un campo del estado, o un mensaje propio al abrir el menú).
- Los textos exactos de los avisos nuevos y sus traducciones.
- Evitar conversiones inútiles en documentos sin `\r`.

## Restricciones

- Solo la rama `fusion`; commits pequeños en español.
- Textos nuevos en los siete `locales/*.json`, con `handoff/i18n-tools/add_keys.py` y
  `set_keys.py`. Sin nombres de productos de terceros.
- Sin dependencias nuevas.
- Los `.js` de `assets/` van incrustados en un bloque de script: sin literal de apertura de
  comentario HTML ni etiqueta de cierre de script.
- La e2e usa su copia portable: las copias de la prueba caen en `data\backups` junto a esa copia.
  No se ejecuta el escenario «diálogos» sin permiso. La e2e no pulsa «Abrir la carpeta de copias».
- `App` no se puede construir en pruebas: la lógica va en funciones puras con prueba, y lo que
  depende de la interfaz, a la e2e.

## Cómo se comprueba

**Pruebas automáticas**

- Rust, funciones puras: la traducción de rutas (unidad, UNC, formas resueltas, Unix, mayúscula de
  la unidad); la regla de cuándo se copia (archivo nuevo, copia existente, `.bak` al lado, caso de
  reserva), sobre carpetas temporales; qué `.bak` se mudan y cuáles no; el destino libre al mudar;
  mudar con copia y borrado; la carpeta que se abre; el texto de vista, la vuelta al fin de línea
  del documento y la traducción de la posición del cursor.
- e2e: guardar una página y una pestaña deja la copia en `data\backups` y ninguna `.bak` en el
  sitio; un segundo guardado no cambia la copia; un archivo con `.bak` al lado no genera otra; el
  menú muestra N y la orden muda las `.bak` de tipos editables y deja las demás; una página con
  `\r\n`: Ctrl+S en el código sin tocarla no cambia el archivo, el cursor en el código selecciona
  el elemento en el lienzo, editar en el código y guardar conserva `\r\n` en todas las líneas, y
  una página con `\n` sigue igual.

**Comprobación manual del usuario al cierre**

- Guardar una página y una hoja de un sitio real: la copia está en la carpeta de copias y no hay
  `.bak` nueva en el sitio.
- «Abrir la carpeta de copias» abre el explorador en la carpeta de ese sitio.
- «Mudar las copias .bak del sitio» en un sitio que las tenga.
- Una página con fines de línea de Windows: el cursor del código selecciona el elemento; editar una
  línea en el código y guardar cambia solo esa línea.
