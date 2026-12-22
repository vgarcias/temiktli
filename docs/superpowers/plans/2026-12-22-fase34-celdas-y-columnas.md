# Fase 34 — Filas, columnas y celdas combinadas: plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Edición → Tabla: insertar y quitar filas y columnas, combinar con la vecina y dividir, sin descuadrar la tabla ni tocar el resto del código.

**Architecture:** `table.rs`, en el core, calcula la cuadrícula de una tabla (qué celda ocupa cada hueco, por secciones) y, con ella, las ediciones de texto de cada orden. El shell las ejecuta con `replace_from_tree`, como «+ Fila».

**Tech Stack:** Rust (`temiktli-core`, `temiktli-shell`), JS de `popup.html`, e2e con `scripts/e2e/paridad.js`.

**Spec:** `docs/superpowers/specs/2026-12-22-fase34-celdas-y-columnas-design.md`

## Global Constraints

- `export PATH="/c/Users/v_gar/.cargo/bin:$PATH"`. `cargo clippy --workspace --all-targets` sin avisos. Sin dependencias nuevas.
- Comentarios, textos y commits en español. Claves nuevas en los 7 `locales/*.json`. Ningún texto de la aplicación ni de los README nombra productos de terceros.
- No confirmar `.agents/`, `bash.exe.stackdump` ni `skills-lock.json`. No subir nada sin preguntar.
- Los e2e con diálogos o foco van solos; los demás, en dos tandas a la vez. Nunca pulsaciones globales.

## Review Focus

- Una celda con `rowspan` y `colspan` a la vez, cruzada por la fila o columna que se inserta o se quita: su contenido no se pierde y la tabla sigue cuadrada. → Tareas 1 y 2.
- Filas con menos celdas que otras, y `rowspan="0"` o que se sale de su sección. → Tarea 1.
- Tabla dentro de una celda de otra: solo cambia la de dentro. → Tarea 1.
- Celdas sin `</td>` escrito: se explica y no cambia nada. → Tarea 2.
- Combinar celdas con `id`, `class` o contenido en las dos: nada se pierde sin decirlo. → Tarea 2.

---

### Task 1: La cuadrícula, filas y columnas (`table.rs`)

**Files:** Create `crates/temiktli-core/src/table.rs` (con pruebas); Modify `lib.rs`, `source.rs` (`with_row_added`), `locales/*.json`

**Interfaces — Produces:**

```rust
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum TableOp { RowAbove, RowBelow, ColumnLeft, ColumnRight, DeleteRow, DeleteColumn, MergeRight, MergeDown, Split }
pub struct TableEdit { pub html: String, pub key: Vec<usize>, pub lost: Vec<String> } // `lost`: atributos de la celda absorbida
impl Document {
    /// Las órdenes que la cuadrícula permite sobre la celda que contiene `target`. Vacío sin celda.
    pub fn table_ops(&self, target: NodeId) -> Vec<TableOp>
    pub fn with_table_op(&self, html: &str, target: NodeId, op: TableOp) -> Result<TableEdit, String>
}
```

- [ ] **Step 1: pruebas que fallan** (texto exacto de salida)
  - `a_row_is_inserted_in_its_section`: encima y debajo; bajo un `rowspan="2"` que cruza la línea, este pasa a 3 y la fila lleva una celda menos; en `thead` nacen `<th>`; sangría conservada.
  - `a_column_is_inserted_in_every_row`: a los dos lados; un `colspan="2"` cruzado pasa a 3; una fila corta no se toca; tabla en una línea.
  - `a_row_is_deleted_without_losing_what_goes_on`: el `rowspan` que cruza encoge; el que empieza en ella baja a la fila siguiente, en su columna, con su contenido; con `rowspan="1"` el atributo se quita; la única fila de `thead` se lleva la sección.
  - `a_column_is_deleted_without_losing_wide_cells`: el `colspan` encoge y conserva el contenido.
  - `colgroup_follows_the_columns`: `<col>` sueltos, `<col span="2">` y `<colgroup span="3">`; con menos columnas descritas, intacto.
  - `odd_spans_are_understood`: `rowspan="0"`, fuera de sección, `colspan="abc"`; dos celdas en el mismo hueco → error.
  - `a_nested_table_changes_alone`.
  - `table_ops_follow_the_grid`: tabla de una celda, esquinas, celda combinada, frontera `thead`/`tbody`, un `<p>`.
  - En `source.rs`, `row_added_under_a_rowspan_has_the_missing_cells`.
- [ ] **Step 2:** `cargo test -p temiktli-core table::` → fallan.
- [ ] **Step 3: implementar** la cuadrícula por secciones siguiendo el orden de colocación de HTML, y las seis órdenes de filas y columnas. Las ediciones se aplican de atrás hacia delante. Al acabar: `reparses_unchanged` con el número de elementos esperado y, releída, una cuadrícula sin huecos dobles y del tamaño previsto; si no, `Err`. `MergeRight`, `MergeDown` y `Split` devuelven `Err` hasta la tarea 2. `with_row_added` cuenta las columnas con la cuadrícula; sus pruebas de hoy no cambian.
- [ ] **Step 4:** `cargo test --workspace` y clippy → en verde. **Step 5: commit** `tablas: insertar y quitar filas y columnas`

### Task 2: Combinar y dividir

**Files:** Modify `table.rs`, `locales/*.json`. **Consumes:** la cuadrícula de la tarea 1.

- [ ] **Step 1: pruebas que fallan**
  - `merging_joins_content_and_spans`: a la derecha y abajo; una vacía; texto con texto (`<br>`); bloque con bloque; `colspan` 2 + 1 = 3.
  - `merging_names_the_attributes_it_drops`: `class` e `id` de la segunda en `lost`; iguales a los de la primera, no.
  - `merging_needs_a_rectangle`: alturas distintas, sin vecina, otra sección → `Err`, y no salen en `table_ops`.
  - `splitting_gives_back_every_cell`: `colspan`, `rowspan` y los dos; las de filas de abajo caen en su columna; combinar y dividir devuelve la misma cuadrícula.
  - `cells_without_end_tag_are_refused`: las nueve órdenes, con el nombre de la etiqueta que falta cuando hay que tocarla.
  - `every_op_keeps_the_grid_square`: las nueve órdenes sobre cada celda de varias tablas con combinaciones: o `Err`, o una tabla sin huecos dobles con todos los textos de partida, salvo los de la fila o columna quitada.
- [ ] **Step 2:** fallan. **Step 3: implementar.** **Step 4:** suite y clippy en verde. **Step 5: commit** `tablas: combinar y dividir celdas`

### Task 3: El submenú

**Files:** Modify `protocol.rs`, `crates/temiktli-shell/src/main.rs`, `assets/popup.html`, `locales/*.json`, `scripts/e2e/paridad.js`

**Produces:** `FromWebview::TableOp { op: TableOp }`, `PanelState.table_ops: Vec<TableOp>` (vacío en páginas de servidor y celdas bloqueadas).

- [ ] **Step 1: pruebas que fallan.** En `main.rs`: el menú tiene una opción por cada `TableOp`; una celda fijada por la plantilla no ofrece ninguna; una orden es un paso y `undo` devuelve el texto exacto. En e2e, escenario `celdas`: submenú apagado con un párrafo; insertar columna y fila, combinar, dividir, quitar, deshacer; abrir y elegir con el teclado; la selección queda en la celda prevista.
- [ ] **Step 2:** fallan. **Step 3: implementar** con `replace_from_tree`; si `lost` no está vacío, la barra lo nombra. **Step 4:** suite, clippy, JS y e2e `celdas,tablas,propiedades-tipo`. **Step 5: commit** `tablas: submenú de filas, columnas y celdas`

### Task 4: Documentación y comprobación completa

**Files:** Modify `README.md`, `README.es.md`, `docs/fusion-paridad.md`, `scripts/e2e/README.md`

- [ ] **Step 1:** documentar las órdenes y sus límites. **Step 2:** Rust, clippy, JS y la batería e2e completa. **Step 3: commit** `tablas: documentación de filas, columnas y celdas`
- [ ] **Step 4:** revisión independiente de todo el cambio, una pasada de correcciones con su prueba, y preguntar antes de subir.
