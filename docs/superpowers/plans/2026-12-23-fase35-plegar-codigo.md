# Fase 35 — Plegar código: plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Pasos con `- [ ]`.

**Goal:** plegar y desplegar bloques en la vista de código sin que el texto entero corra riesgo.
**Architecture:** `fold.js`, puro y con sus pruebas, guarda lo oculto y traduce posiciones; `code.html` pide el texto entero al módulo en todo lo que no sea pintar o escribir.
**Tech Stack:** JS sin dependencias, Rust (menú y mensajes), e2e con Playwright.
**Spec:** `docs/superpowers/specs/2026-12-23-fase35-plegar-codigo-design.md`

## Global Constraints
- Lo que se envía a Rust es siempre el texto entero. Nada plegado llega al archivo ni a las preferencias.
- Textos en los 7 idiomas. Sin nombres de productos de terceros en la aplicación ni en los README.
- En las pruebas, nunca pulsaciones globales. Un commit local por tarea; no subir.

## Review Focus
- Ediciones que tocan el borde de un bloque plegado: Supr al final de la primera línea, Retroceso al principio de la última, Ctrl+Supr, pegar, arrastrar texto, IME.
- Cambiar de pestaña o guardar con lo escrito sin enviar y bloques plegados.
- Un cambio desde el lienzo mientras hay bloques plegados: ni se pierde ni se duplica nada.
- Ctrl+Z tras plegar, en una página y en un CSS.
- Páginas con bloques de servidor, `\r`, etiquetas sin cerrar o miles de líneas.

### Task 1: Comprobar el deshacer
**Files:** ninguno del producto; un guion en `target/f35/`.
- [ ] **Step 1:** en la aplicación real, en `#src`: escribir, asignar `value` y ver si `document.queryCommandEnabled('undo')` da `false`; escribir otra vez y ver que da `true`, y `false` tras deshacerlo.
- [ ] **Step 2:** con una página y con un CSS delante: escribir, esperar al envío, mandar `Undo` y ver qué texto cambia.
- [ ] **Step 3:** anotar el resultado en el libro. Si alguna de las dos cosas no vale, **parar y preguntar al usuario**.

### Task 2: `fold.js`
**Files:** Create `crates/temiktli-shell/assets/fold.js`, `fold.test.js`; Modify `codeops.js` (exporta `elements`, `scan` y un recorrido de llaves).
**Produces** (`window.codeFold`), sobre un estado inmutable `{ visible, folds: [{ at, hidden }] }`:
- `blocks(text, mode) -> [{ first, last }]` (líneas desde 0, ordenados; `[]` si el lenguaje no se pliega).
- `create(text)`, `full(state)`, `fold(state, first, last)`, `unfoldAt(state, at)`, `unfoldAll(state)`.
- `toFull(state, pos)`, `toVisible(state, pos)` (`null` si está oculta), `reveal(state, from, to)`.
- `edit(state, newVisible) -> state` (con la red de seguridad), `touches(state, from, to) -> [at]`.
- `rebase(state, newFull) -> state`: conserva los pliegues fuera de lo cambiado.
- `lineNumbers(state) -> [n]`: el número real de cada línea visible.
- Deshacer (texto entero): `history()`, `record(h, before, after, caret, selBefore, selAfter, now)`, `undo(h, text)` y `redo(h, text)` → `{ text, sel, at } | null` (juntan lo tecleado seguido), `follow(h, before, after)` (el deshacer del cuadro, mientras manda él).
- [ ] **Step 1: pruebas que fallan**, una por función, y estas: `blocks` en HTML (anidados, `<br>`, comentario, `<style>`, `<% %>`, sin cerrar), CSS, JS (llaves en cadenas, comentarios y plantillas) y JSON; bloque de dos líneas → no; plegar uno que contiene otro plegado y desplegarlo conserva el de dentro.
- [ ] **Step 2: prueba aleatoria** con semilla fija: 20 000 pasos de plegar, desplegar, editar y `rebase`; tras cada uno, `full(state)` es igual al texto llevado aparte, y `toVisible(toFull(p)) === p`.
- [ ] **Step 3:** ver que fallan, implementar, ver que pasan. Commit `código: módulo para plegar bloques`.

### Task 3: La vista de código
**Files:** Modify `assets/code.html`, `src/main.rs` (`FOLD_JS`, `CODE_COMMANDS`: `fold`, `unfold`, `fold_all`, `unfold_all`; prueba de los bloques `<script>`), `scripts/e2e/paridad.js` (escenario `plegar`).
**Consumes:** todo lo de la tarea 2.
- [ ] **Step 1: escenario `plegar` que falla:** plegar con la flecha oculta las líneas de en medio y los números saltan; escribir en otra línea, guardar, y el archivo tiene todo; Supr al final de la primera línea solo despliega; copiar incluye lo oculto; Buscar e Ir a línea despliegan; elegir en el lienzo un elemento oculto lo despliega; un cambio desde el lienzo conserva otro bloque plegado; cambiar de pestaña y volver conserva lo plegado; Ctrl+Z y Ctrl+Y tras plegar recuperan lo escrito antes y después, en la página y en un CSS; Alt+← y Alt+→; con ajuste de línea; en un CSS.
- [ ] **Step 2:** implementar. Con el texto entero: `flush`, `applied`, `set`, `show`, `goto`, `lineCount`, `CursorAt`, Buscar, `balance`/`parent`/`child`, `selectedText`. Con el visible: pintar, sugerencias, pareja, sangría, abreviaturas. Las ediciones propias (`applyEdit`, `editText`, `indentLines`, `insertPiece`, `accept`) miran antes `touches`; las del usuario, en `beforeinput`.
- [ ] **Step 3:** las flechas, en su propia columna; los bloques se buscan 150 ms después de la última edición.
- [ ] **Step 4:** `plegar,código,preferencias,buscar,teclas,pestañas,disco` en verde. Commit `código: plegar y desplegar bloques`.

### Task 4: Menú, documentación y revisión
**Files:** Modify `assets/popup.html`, `locales/*.json`, `README.md`, `README.es.md`, `docs/fusion-paridad.md`, `scripts/e2e/README.md`.
- [ ] **Step 1:** las cuatro órdenes en Edición → Código, apagadas donde no se pliega; su comprobación en `plegar`.
- [ ] **Step 2:** documentación. Commit `código: menú y documentación de plegar`.
- [ ] **Step 3:** Rust, clippy, JS y la batería e2e completa.
- [ ] **Step 4:** revisión independiente desde `77a44c6`, una pasada de correcciones con su prueba, y preguntar antes de subir.
