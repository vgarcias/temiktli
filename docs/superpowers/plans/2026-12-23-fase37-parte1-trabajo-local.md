# Fase 37, parte 1 — Trabajo local, con cuatro agentes en paralelo

**Objetivo:** recuperar el trabajo tras un cierre inesperado (F03), comparar textos (F18), filtros al buscar en el sitio (F04) y
compilar Sass y Less (F22). Nada de esta parte usa la red. La [parte 2](2026-12-23-fase37-parte2-publicar-git-corrector.md) empieza
cuando esta esté integrada y revisada.

**Decisión del usuario (2026-12-23):** se reabre lo que `docs/fusion-paridad.md` §1.8 y §6.2 daban por «No migrar»: SFTP,
sincronización, Git completo, corrector y Sass/Less. Bibliotecas aprobadas: `russh`, `russh-sftp` (con `tokio`), `suppaftp`,
`keyring`, `grass`, `spellbook` y `similar`. Git y Less usan el programa instalado.

## Paso 0. Base común (coordinador)

- `tools.rs`: ventanas de herramienta. `open_tool(nombre)`, `push_tool(nombre, &json)` y `tool_work(nombre, run, || json)`; cada
  herramienta se atiende en `<herramienta>_msg(Value)` y `<herramienta>_done(run, Value)`. Páginas `assets/tool-*.html` con
  `tool.css` y `tool.js`. El lienzo no puede mandar estos mensajes. No añadir variantes a `FromWebview` si basta con `Tool`.
- `App::show_diff(DiffSide, DiffSide)` en `compare.rs` y `App::after_saved(&Path)` tras cada guardado correcto.
- `scripts/e2e/escenarios/*.js`: un archivo por escenario nuevo; no hace falta tocar `paridad.js`.
- Pasar a la parte 2 lo que aquí quedaría vacío: las ventanas Publicar, Conexiones y Git, `transport.rs`, `publish.rs`, `git.rs`, sus
  textos y menús, y las bibliotecas que solo usa ella. En esta parte se quedan `similar` y `grass`.

## Reglas comunes a las dos partes

1. Cada agente trabaja solo en su copia de trabajo; el directorio principal es de solo lectura para él. Commits locales en su
   rama. No sube nada, ni toca etiquetas, versiones o incidencias.
2. Una prueba que falla antes de cada función o corrección. Al acabar: `cargo test --workspace`, clippy sin avisos nuevos, los
   `assets/*.test.js` y su escenario e2e.
3. `CARGO_BUILD_JOBS=4`. Órdenes largas, en segundo plano.
4. Como mucho dos pruebas e2e a la vez en todo el equipo, por turnos (`target/e2e-turno-1` y `-2`: `mkdir` antes, `rmdir` después,
   también si falla). Cada tarea usa sus puertos. Sin pulsaciones globales. Cada agente para solo los procesos que arrancó y no borra
   carpetas: anota en el informe lo que sobre.
5. Textos en los siete `locales/*.json`, con las mismas claves. Ninguno nombra productos de terceros; se admiten Git, Sass y Less.
6. Nada bloquea la ventana: disco del sitio entero, red y programas externos van en un hilo. Una respuesta que ya no toca se descarta.
7. Las pruebas usan carpetas temporales y `127.0.0.1`: nunca servidores reales, el almacén de contraseñas, la configuración de Git ni
   los datos de Temiktli del usuario. Ningún secreto en registros, avisos, `config.json`, argumentos ni commits.
8. Solo las bibliotecas aprobadas (y las raíces de certificados que FTPS necesite). No instalar programas ni descargar datos.
9. No tocar `docs/fusion-paridad.md` ni los README: el informe trae el texto propuesto.
10. Informe de menos de 350 palabras: commits, qué hace, pruebas con números, decisiones, lo no probado y los límites.

## Tareas

### 1. Recuperar el trabajo (F03) — `recovery.rs`, puertos 9610–9614

- A los pocos segundos de un cambio, guardar lo no guardado (páginas, con o sin nombre, y archivos en pestañas) en
  `data_dir()/recovery/<instancia>/`: ruta, sitio, codificación, fin de línea, marca del archivo en disco y texto. Escritura atómica
  y fuera del hilo de la ventana.
- Lo guardado, o cerrado descartándolo, se quita. Una salida normal borra lo suyo. Dos Temiktli abiertos no se estorban.
- Al arrancar, si quedó algo de una instancia que ya no vive: lista con nombre y hora para recuperar o descartar (con confirmación).
- Recuperar deja las pestañas con cambios sin guardar y nunca escribe en el archivo; si el archivo cambió después, se dice. Un fallo
  al recuperar no borra la copia.
- **Aceptación:** matar el proceso y recuperar lo escrito hasta los últimos 5 segundos, también en una página sin nombre y en
  Windows-1252.

### 2. Comparar (F18) — `diff.rs`, `compare.rs`, `tool-diff.html`, puertos 9615–9619

- `temiktli_core::diff`, sobre `similar`: filas alineadas (igual, cambiada, quitada, añadida) con el trozo cambiado dentro de la línea;
  opción de no contar espacios ni fines de línea.
- Ventana lado a lado, solo lectura. A cada lado: una pestaña, un archivo del sitio, lo guardado de la activa o su copia del
  original. Diferencia anterior y siguiente, resumen, y aviso cuando son idénticos.
- Pintar solo lo visible. Si pasa de 5 MB o es binario, se dice.
- Mantener la firma de `show_diff`: la usan Publicar y Git en la parte 2.
- **Aceptación:** rehacer cada lado con sus filas da el texto original, en miles de casos al azar.

### 3. Filtros al buscar en el sitio (F04) — menú Buscar y `fileops.rs`, puertos 9635–9639

- Tipo de archivo: páginas, estilos, scripts, todos o extensiones escritas.
- En páginas, por etiqueta: dentro de una etiqueta, con o sin un atributo, o con un valor; y buscar la etiqueta misma, para poner,
  cambiar o quitar un atributo.
- Antes de reemplazar: lista con el antes y el después, y casilla por archivo. Se aplica como ahora: pestañas sin guardar y un paso
  de deshacer por página.
- No tocar zonas bloqueadas ni bloques de servidor.
- **Aceptación:** fuera de lo encontrado, el archivo queda idéntico byte a byte. Sin filtros, todo funciona como hoy.

### 4. Sass y Less (F22) — `sass.rs`, puertos 9640–9644

- `grass` para `.scss` y `.sass`; `lessc`, si está instalado, para `.less`; si no, se explica.
- Orden «Compilar» sobre la pestaña activa y preferencia «Compilar al guardar», apagada de serie. `a.scss` da `a.css` al lado; un
  parcial (`_x.scss`) compila las hojas que lo usan.
- No pisar sin preguntar un CSS que no generó Temiktli, y conservar antes el original. No leer archivos de fuera del sitio.
- Un error dice archivo y línea y deja el CSS anterior. Si el CSS está abierto se recarga; con cambios sin guardar, se avisa y no se pisa.
- **Aceptación:** ningún CSS escrito a mano se pierde, ni con error, ni con el archivo abierto, ni al compilar un parcial.

## Integración y cierre (coordinador)

1. Leer cada diff e integrar en este orden: comparar, recuperar, buscar, Sass.
2. Batería completa: Rust, clippy, JavaScript y aplicación real, con los escenarios que dependen del foco al final.
3. Revisión independiente centrada en la pérdida de datos. Una pasada de correcciones, cada una con su prueba.
4. Documentación, informe al usuario y preguntar antes de subir. La parte 2 no empieza sin su visto bueno.
