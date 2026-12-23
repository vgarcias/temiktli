# Fase 36 — Terminar los pendientes con agentes en paralelo

**Objetivo:** cerrar lo que queda antes de publicar la próxima versión. Base: `fbde6b7`.

**Reparto:** siete agentes a la vez, cada uno en su worktree y con commits propios. El coordinador
integra en `main` (cherry-pick), pasa la batería completa y encarga una revisión final independiente.

## Reglas para todos los agentes

- Leer y buscar con Read y Grep; Bash, solo para ejecutar. Trabajar únicamente dentro del worktree propio.
- Prohibido: `git push`, publicar, etiquetar, tocar incidencias de GitHub, instalar herramientas, `rm -rf` (ni
  rodearlo de otra forma), parar procesos que no haya arrancado uno mismo, enviar pulsaciones globales (`SendKeys`).
- Comentarios, textos y commits en español. Ningún texto de la aplicación ni de los README nombra productos de terceros.
- Prueba primero: verla fallar por el motivo esperado, arreglar la causa y verla pasar. Cambios mínimos, sin refactorizar.
- Un texto nuevo va en los 7 `crates/temiktli-shell/locales/*.json`, junto a sus claves hermanas.
- No editar `docs/fusion-paridad.md` ni los README: el agente propone el texto en su informe y lo escribe el coordinador.
- Commits pequeños que terminan con `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`. No confirmar archivos ajenos.
- Entorno: `export PATH="/c/Users/v_gar/.cargo/bin:$PATH" CARGO_BUILD_JOBS=4 NODE_PATH="$(npm root -g)"`.
- Antes de entregar: `cargo test --workspace`, `cargo clippy --workspace --all-targets` sin avisos,
  `for f in crates/temiktli-shell/assets/*.test.js scripts/e2e/*.test.js; do node "$f"; done`.
- Aplicación real (leer antes `scripts/e2e/README.md`): compilar con `cargo build` y correr solo los escenarios propios con
  `E2E_ONLY=<lista> E2E_PORT=<puerto> node scripts/e2e/paridad.js target/debug/temiktli-shell.exe <carpeta en target/>`.
  Como mucho dos tandas a la vez en el equipo: antes hay que tomar un turno con
  `mkdir D:/crafts/Temiktli/target/e2e-turno-1` (o `-2`); si los dos existen, esperar y reintentar. Soltarlo con `rmdir`
  al acabar, también si falla. No correr `subcarpeta`, `escala`, `disco` ni `diálogos`: dependen del foco y los pasa el coordinador.
- Si algo exige una decisión de producto o no se puede hacer, no inventar: dejarlo sin tocar y decirlo.
- Informe final (menos de 400 palabras): rama y commits, qué cambió, pruebas corridas con su resultado literal, decisiones
  tomadas, y lo que queda sin hacer o sin comprobar.

## Tareas

### 1. Rendimiento al aplicar el cambio en páginas enormes — puertos 9520–9529
Al dejar de escribir en la vista de código, una página de 37 000 etiquetas (399 KB) tarda 2,5–3,8 s en responder del todo
y una de 99 000 (1 MB), 5–9 s; mientras, los menús esperan. Medir con `D:/crafts/Temiktli/target/i2/medir.js` (leerlo; no
modificar esa carpeta, copiarlo) y compilación optimizada con `CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true cargo build --release`.
Primero el perfil: qué parte es análisis, mapa del código, envío al lienzo, paneles. Luego atacar la causa dominante sin
cambiar el resultado. Entregar tabla antes/después. Archivos: `source.rs`, `dom.rs`, `lib.rs`, la ruta de edición de `main.rs` y el lienzo.

### 2. Revisar todo el sitio — puertos 9530–9539
Orden nueva junto a la de comprobar los enlaces del sitio, con el mismo formato de resultados y el mismo modo de abrirlos.
- Pasa `lint::review` a todas las páginas que recorre la comprobación de enlaces, incluidas las plantillas; en las abiertas
  con cambios usa el texto sin guardar. Lee cada archivo en su codificación.
- Resultados agrupados por página, con recuento; al pulsar uno se abre la página en esa línea. Las páginas sin avisos solo se cuentan.
- No incluye el contraste, que necesita el lienzo, y lo dice. Un archivo que no se puede leer se nombra; no detiene el resto.
- No modifica nada y no deja la ventana parada en un sitio de cientos de páginas.
- Escenario e2e propio, `revisar-sitio`. Archivos: `fileops.rs`, `main.rs` (menú y resultados), `panel.html`, locales.

### 3. Detalles de tablas — puertos 9540–9549
1. Atributos pegados o repetidos: mensaje que diga qué arreglar. 2. «+ Fila» en una cabecera con celdas altas añade celdas de menos.
3. Con filas de distinto largo, quitar una fila puede mover una celda alta de columna. 4. Más de 1000 columnas combinadas: decir
el motivo real. 5. El aviso de atributos perdidos no escapa las comillas. 6. La etiqueta azul de la selección tapa la celda de
encima en filas bajas. Archivos: `table.rs`, su parte de `main.rs`, el lienzo (solo la etiqueta), locales.

### 4. Detalles de aplicar plantilla — puertos 9550–9559
1. Un segundo `<body>` escrito por error se queda dentro del contenido. 2. Avisar si un `<base>` en la página o en la plantilla
cambia adónde apuntan los enlaces de la otra. 3. Con texto suelto en el `<head>` no se aplica: el mensaje debe decir qué arreglar.
4. La lista de regiones usa los parámetros por defecto y puede ofrecer una que luego da error. 5. Con una pestaña CSS o JS delante,
la orden actúa sobre la página del lienzo: debe desactivarse o decirlo. 6. En las pestañas de texto no se comprueba el exceso de
niveles anidados. Archivos: `apply.rs`, `template.rs`, su parte de `main.rs`, `popup.html` (su formulario), locales.

### 5. Revisión independiente de la vista de código — puertos 9560–9569
Revisar con ojos nuevos `git diff 3a21e72 fbde6b7` (pintar solo las líneas visibles) buscando sobre todo texto o colores que no
correspondan al código real, desajustes entre capas, ajuste de línea, plegado, IME, búsqueda y cambio de pestaña. Corregir lo que
se demuestre con una prueba que falla. Además: Intro con el cursor fuera de la vista debe volver a él; Ctrl+Retroceso tras el `}`
de un bloque plegado en CSS debe solo desplegar, como las demás teclas. Archivos: `code.html`, `codewin.js`, `fold.js` y sus pruebas.

### 6. Revisión de las traducciones — sin puertos
Comparar `de`, `fr`, `it`, `pl` y `pt` con `es` y `en`: errores, términos incoherentes entre claves, marcadores `{…}`, plurales,
teclas de acceso y textos demasiado largos para un menú. Cambiar solo valores claramente mejorables; nunca claves ni su orden.
Es una revisión de otro modelo, no de un hablante nativo: el informe debe decirlo y listar las dudas.

### 7. CI y reemplazo en archivos que no son UTF-8 — puertos 9570–9579
1. Pasar todas las acciones que usan Node.js 20 a su versión estable vigente en `ci.yml`, `release.yml` y `appimage.yml`, fijadas por
SHA con la etiqueta en el comentario, y `node-version` a la LTS vigente. Leer las notas de cambios incompatibles, sobre todo de
`upload-artifact` y `download-artifact`. 2. Comprobar en la aplicación «Reemplazar en el sitio» con archivos Windows-1252 y UTF-16
con y sin caracteres que no caben, contestando la pregunta nativa con `dialog.ps1`; dejarlo como escenario e2e `reemplazar-codificación`
y corregir los fallos que aparezcan. Archivos: `.github/workflows/`, `scripts/e2e/`, `encoding.rs` y `saving.rs` si hace falta.

## Integración (coordinador)

1. Leer cada diff antes de traerlo. Orden: 7, 6, 3, 4, 5, 1, 2; los conflictos se resuelven conservando ambos cambios.
2. Batería completa: Rust, clippy, JavaScript y aplicación real, con los escenarios que dependen del foco al final.
3. Revisión independiente de `fbde6b7..HEAD`, una pasada de correcciones con su prueba y batería otra vez.
4. Actualizar `docs/fusion-paridad.md` y los README. Preguntar antes de subir.

## Fuera de este plan

Prueba a mano en macOS y Linux (aquí no hay ninguno de los dos), publicar la versión y responder a la incidencia #2 (necesitan el
visto bueno del usuario), y las funciones marcadas «Opcional» en `docs/fusion-paridad.md`.
