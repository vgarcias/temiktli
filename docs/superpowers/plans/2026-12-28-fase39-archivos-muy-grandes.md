# Fase 39 — Archivos muy grandes: plan

> **Para quien lo ejecute:** superpowers:executing-plans, tarea a tarea.

**Objetivo:** flechas de plegar, pareja de etiquetas y deshacer tras plegar en páginas de hasta 20 millones de caracteres, sin parar la vista al leerlas.

**Cómo:** el lector de `codeops.js` y los bloques de `fold.js` pasan a ser generadores; de una vez es agotarlos. `code.html` los mueve en trozos de 8 ms. `diff` salta por tramos.

**Diseño:** `docs/superpowers/specs/2026-12-28-fase39-archivos-muy-grandes-design.md`

## Medido en la aplicación antes de empezar (compilación de depuración, máximos en ms)
| | 3,5 M | 5 M |
|---|---|---|
| Colorear entero en cada pausa | 820 | 1020–1350 |
| Repartir los colores por líneas | 170–290 | 260–300 |
| Comparar en cada tecla (`edit`, dos veces) | 24–45 | 37–47 |
| Leer bloques de una vez, con el tope subido | 190–260 | 280–365 |
| `follow` al deshacer, con el tope subido | 28 | 33 |
| Cada tecla, en total | 170–240 | 240–510 |

Lo que más pesa es colorear. No se cambia aquí: se dice al usuario con estas cifras.

## Restricciones
- Ninguna biblioteca nueva. Textos nuevos en los 7 idiomas. Commits en español, solo en local.
- Por debajo de 3 millones, los mismos resultados que hoy.
- Pruebas de JavaScript con Node 24 y con Node 26.

## A qué atender
- Cambiar de pestaña a media lectura: ni flechas ni pareja de la otra pestaña.
- Escribir a media lectura: se abandona, y la siguiente es del texto nuevo.
- Plegar a media lectura: se pliega el bloque del texto actual.
- Una comilla sin cerrar en un archivo enorme: se lee sin pararse y da lo mismo que hoy.
- Cursor en una etiqueta cuya pareja está oculta: ninguna marca, y vuelve al desplegar.

### Tarea 1: lector por pasos (`codeops.js`, `codeops.test.js`)
**Produce:** `codeOps.scanSteps(text)`: generador que cede cada 500 etiquetas y devuelve lo mismo que `scan(text)`, con `elements` ya puesto; al acabar queda como última lectura. `PAIR_LIMIT = 20000000`.
- [ ] Pruebas: con ejemplos y con 3000 textos al azar (semilla fija; piezas con comentarios, comillas, `style`, `script`, cierres sueltos), `scanSteps` agotado, y dos lecturas intercaladas, dan lo mismo que el lector de antes, copiado en la prueba. `matchingTag` con más de 3 millones encuentra la pareja; con más de 20 millones, `null`.
- [ ] Verlas fallar, implementar (`scan` agota el generador), verlas pasar, commit.

### Tarea 2: bloques por pasos y comparación por tramos (`fold.js`, `fold.test.js`)
**Usa:** `scanSteps`. **Produce:** `codeFold.blockSteps(text, mode)`: generador que devuelve lo de `blocks`; `blocks` lo agota y recuerda la última lista (texto y lenguaje). `diff` salta tramos de 4096. `follow` revisa como mucho 1500 millones de caracteres.
- [ ] Pruebas: `blockSteps` igual que los bloques de antes con textos al azar; `diff` igual que el de antes, copiado en la prueba, con cursor y sin él, alrededor de 4096 y 8192; `blocks` con más de 3 millones no sale vacío.
- [ ] Verlas fallar, implementar, verlas pasar, commit.

### Tarea 3: la vista (`code.html`, `main.rs`, `locales/*.json`)
**Usa:** `blockSteps`, `matchingTag`, `diff`. **Produce:** aviso `too_big` → `status.code_too_big`.
- [ ] Prueba de Rust: `code_notice_key("too_big")` y su texto con «⚠».
- [ ] `readBlocks` avanza en trozos de 8 ms, el primero en el acto, y al acabar pone flechas y pareja; `blocksNow()` termina lo empezado, y lo usan el clic, `fold` y «Plegar todo»; el cambio de pestaña vacía la lista; la pareja se busca en `whole` y se pasa a lo visible; el corrector usa `F.diff`; aviso una vez por pestaña, olvidado al cerrarla.
- [ ] Commit.

### Tarea 4: en la aplicación (`escenarios/muy-grande.js`, `scripts/e2e/README.md`)
- [ ] Con un `.aspx` de más de 3 millones: pareja, flechas, plegar y desplegar igual, deshacer tras plegar, cambiar de pestaña a media lectura, y el aviso una sola vez (con el tope bajado desde la prueba).
- [ ] Medir lo mismo que antes con la compilación de antes y la nueva; quitar el escenario de medir.
- [ ] Todas las pruebas: Rust, clippy, JavaScript con los dos Node y los escenarios de la vista de código. Documentación y commit.
