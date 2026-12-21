# Fase 29 — Regiones opcionales y repetibles (compatibilidad): plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** que `template.rs` lea, bloquee, cree y actualice páginas con regiones opcionales, repetibles y parámetros de plantilla como Dreamweaver, rechazando lo que no entiende.

**Architecture:** el escáner de marcas de `template.rs` reconoce las marcas nuevas; `regions()` valida la estructura con una pila y devuelve las editables con su entrada; crear y actualizar pasan por un árbol de la plantilla que se pinta con los valores de los parámetros, el número de entradas y el contenido de la página. Sin cambios en el shell.

**Tech Stack:** Rust (`temiktli-core`), e2e (`scripts/e2e/paridad.js`).

**Spec:** `docs/superpowers/specs/2026-12-21-fase29-regiones-opcionales-y-repetibles-design.md` (metas 1-8 y «Decisiones de detalle» 1-14, vinculantes).

## Global Constraints

- `export PATH="/c/Users/v_gar/.cargo/bin:$PATH"`; `cargo build` sin warnings.
- Las pruebas actuales de `template.rs` no cambian (anti-meta: sin lógica, el texto resultante es el de hoy).
- Claves nuevas `template.*` en los 7 idiomas: `unsupported_expr` ({expr}), `entry_outside_repeat`, `unclosed_repeat` ({name}), `unclosed_if`, `crossed_marks`, `nested_repeat` ({name}), `duplicate_repeat` ({name}), `duplicate_param` ({name}), `param_in_region` ({name}), `instance_has_logic`.
- Marcas de página que se escriben: `<!-- InstanceParam name="N" type="T" value="V" -->`, `<!-- InstanceBeginRepeat name="R" -->`, `<!-- InstanceBeginRepeatEntry -->`, `<!-- InstanceEndRepeatEntry -->`, `<!-- InstanceEndRepeat -->`.

## Review Focus

- Una página de Dreamweaver con una repetible de dos entradas (mismos nombres): bloqueada; editar dentro de una entrada se acepta; duplicar la entrada en el código se rechaza. → prueba Tarea 1.
- Actualizar esa página tras cambiar el texto fijo de la plantilla: siguen las dos entradas con su contenido y el parámetro de la página. → prueba Tarea 2.
- Plantilla sin lógica con un `@@(x)@@` literal: crear da exactamente lo de hoy. → prueba Tarea 2.
- `TemplateBeginMultipleIf`: crear y actualizar devuelven `Err` y no escriben nada. → prueba Tarea 2.
- `@@(_index)@@` en una repetible de dos entradas: 0 y 1. → prueba Tarea 2.

---

### Task 1: Leer y bloquear (marcas, `regions`, `wrap_in_region`, `make_template`)

**Files:** Modify `crates/temiktli-core/src/template.rs`; `crates/temiktli-shell/locales/*.json`.

**Interfaces — Produces:** `Region { name, content, outer, entry: Option<(String, usize)> }` (repetible e índice de entrada; en plantilla, índice 0); `regions()` con las reglas de las metas 1 y 7 y las decisiones 8 y 9; `make_template` con la decisión 10.

- [ ] **Step 1: pruebas que fallan:** página DW con repetible de dos entradas → dos regiones `x` con `entry` 0 y 1, `locked_text` `Some`, editar dentro no cambia lo fijado y duplicar una entrada sí; errores: entrada fuera de repetible, repetible sin cerrar, `If` sin cerrar, editable que contiene un `If`, repetibles anidadas, dos repetibles con el mismo nombre, mismo nombre de editable en dos repetibles, `TemplateParam` dentro de una editable, parámetro repetido; `wrap_in_region` que cruza un `If` → `crossed_marks`; `make_template` sobre una página con `InstanceBeginRepeat` → `instance_has_logic`; `Document::template_locked` sobre la página DW bloquea la `<tr>` de la entrada y no la editable.
- [ ] **Step 2:** fallan. **Step 3:** implementar. **Step 4:** `cargo test -p temiktli-core` verde.
- [ ] **Step 5: commit** `plantillas: leer y bloquear páginas con regiones repetibles y parámetros`.

### Task 2: Crear y actualizar

**Files:** Modify `crates/temiktli-core/src/template.rs`.

**Interfaces — Consumes:** Task 1. **Produces:** `instance_from_template` y `update_instance` con las metas 3-5 y las decisiones 1-7, 12.

- [ ] **Step 1: pruebas que fallan:** crear desde plantilla con parámetro booleano `true`/`false`, `cond="!P"`, repetible (una entrada), `@@(titulo)@@` y `@@(_index)@@`; plantilla sin lógica con `@@(x)@@` literal igual que hoy; actualizar conserva parámetros de la página, número de entradas y su contenido, toma valores nuevos de parámetros nuevos, tipo cambiado → valor de la plantilla; `dropped` con editable de opcional que se oculta, repetible que desaparece (una vez), editable que pasa dentro de una repetible; no admitidos (`MultipleIf`, `P == true`, `@@(_document)@@`, `_index` fuera de repetible, booleano con valor `1`) → `Err` `unsupported_expr` con la expresión.
- [ ] **Step 2:** fallan. **Step 3:** implementar. **Step 4:** verde.
- [ ] **Step 5: commit** `plantillas: crear y actualizar páginas con regiones opcionales, repetibles y parámetros`.

### Task 3: e2e y documentación

**Files:** Modify `scripts/e2e/paridad.js` (escenario `plantilla-logica`), `scripts/e2e/README.md`, `docs/fusion-paridad.md` (filas 72, 76, §5.3 y fase 29), `README.md`, `README.es.md`.

- [ ] **Step 1:** e2e: plantilla con parámetro, opcional y repetible en `Templates/`; Nueva página desde plantilla → el código tiene `InstanceParam`, una entrada y sin `TemplateBeginIf`; una página DW con dos entradas abierta: escribir fuera de las regiones en el código se rechaza con el aviso de bloqueo; guardar la plantilla con un cambio fijo → la página conserva sus dos entradas.
- [ ] **Step 2:** `E2E_ONLY=plantilla-logica,plantilla,bloqueo` verde. **Step 3:** documentación. **Step 4: commit** `plantillas: e2e y documentación de regiones opcionales y repetibles`.
