# Fase 20: páginas y guardado fuera de `main.rs`

Fecha: 2026-12-18. Parte de `main` en ec83706 (0.5.1 más dos commits locales).

## Para qué

`main.rs` tiene unas 10 800 líneas (6 850 de código y 4 000 de pruebas) y `App`, 225 métodos. Lo de
páginas, pestañas, sesión y guardado está en varias zonas alejadas. Las dos pérdidas de texto
arregladas el 2026-12-18 (`fdbde81`, `ec83706`) venían de ahí: lo que enviaba una parte lo descartaba
otra. Se junta cada tema en su archivo y se cierran los dos huecos que quedan en la misma zona.

## Objetivos, no objetivos y antiobjetivos

- **Objetivos:**
  - `pages.rs`: las páginas abiertas, la fila de pestañas y la sesión.
  - `saving.rs`: guardar, Guardar todo, las copias y las preguntas de cambios pendientes.
  - Un mensaje de un lienzo ya sustituido nunca se aplica a otra página.
  - Trabajar en una página inactiva no puede cerrar el programa.
- **No objetivos:**
  - Un componente propio dueño de las páginas (la opción B).
  - Sacar otros temas: `rename_path`, plantillas, Insertar, preferencias, `handle`.
  - Funciones nuevas ni textos nuevos.
- **Antiobjetivos:**
  - Que un commit de mover cambie también lo que hace el código.
  - Que se pierda texto escrito en el lienzo por descartar un mensaje tardío.

## Restricciones

- No se añaden crates.
- `RUSTFLAGS="-D warnings" cargo test --workspace` en verde en cada commit, con las mismas pruebas
  (373 en el shell) más las nuevas. Clippy no empeora.
- e2e: `cargo build` antes, nunca «diálogos» y nunca dos a la vez.
- `App` sigue definido en `main.rs`. Los módulos nuevos añaden su `impl App`: un módulo hijo ve los
  campos privados de su padre, así que los campos no se hacen públicos. Solo llevan `pub(crate)` los
  métodos que se usan desde fuera de su módulo.
- Las pruebas que leen `include_str!("main.rs")` miran preferencias, zoom y secciones, que no se
  mueven. Si alguna dejara de encontrar lo que busca, se apunta al archivo nuevo; no se borra.

## Enfoques

1. **Mover por temas (elegido).** El mismo código en otro archivo, y los arreglos en commits aparte.
   Riesgo bajo y fácil de revisar; `App` sigue siendo un objeto grande.
2. **Separar de verdad:** un componente dueño de páginas y archivos, que se prueba sin ventanas.
   Toca casi todo y el riesgo de romper algo es alto. Queda para cuando haya un motivo concreto.
3. **Primero 1 y después 2 por partes.** No se compromete ahora; la opción 1 no lo impide.

## Qué va en cada archivo

**`pages.rs`**
- Tipos: `Page`, `PageFate`, `Ran`, `Guard`.
- Edición sin vistas: `execute_guarded`, `apply_late_source`, `replace_page_text`,
  `replace_page_unlocked`, `retarget_page`, `find_page`, `code_edit_target`, `adopt_saved_filler`,
  `opened_page_text`.
- Pestañas: de `activate` a `sync_tab_row`, menos las preguntas de guardar (van a `saving.rs`).
- Páginas: de `all_pages` a `enter_page`, `page_mut`, `unbind_page`, `move_page`,
  `with_inactive_page` y `late_source`.
- Sesión: `session_now`, `save_session`, `restore_session` y sus funciones sueltas.

**`saving.rs`**
- `save_tab`, `save_page`, `target_taken`, `save_to`, `write_saved`, `save_file`, `save_tabs`,
  `save_all`, `save_all_noting`, `server_save_refused`.
- Cambios pendientes: `any_dirty`, `dirty_tabs`, `confirm_close_tab`, `confirm_discard`,
  `unsaved_prompt`, `unsaved_entry`, `next_to_save`, `saved_all_status`.
- Copias: `open_backups`, `move_backups`, `backup_store`, `kept_note`, `beside_note`.
- Disco: `write_page`, `write_buf`, `with_bom`, `save_as_target_is_free`, `proposed_file_name`.

Cada prueba va con lo que prueba. Si al mover algo resulta que pertenece a otro tema, se queda en
`main.rs` y se anota en el commit: la lista es una guía, no un contrato.

## Arreglo 1: mensajes de un lienzo anterior

Hoy solo `CanvasScroll` dice de qué carga del lienzo viene. Los demás llevan el número de un elemento,
que en otra página, o en la misma recargada, puede ser otro elemento.

- `send` de `editor-inject.js` añade a todos sus mensajes la versión de la carga (`v`), que ya conoce
  por su URL.
- El receptor del lienzo en Rust la lee y la entrega junto al mensaje. Los mensajes de las demás
  vistas no cambian.
- Si la versión no es la actual, depende de si esa carga era de **otra página** o de **la misma**,
  que se recargó después (deshacer, por ejemplo, puede recargar el lienzo):
  - **Los que nombran un elemento** (`Select`, `MoveElement`, `DragOver`, `Contrast`, `Matches`) y
    `DragEnd`: se descartan siempre. Excepción, tras la revisión final: un `Select` de la misma página lleva
    también la etiqueta y la posición de lo elegido, y se atiende si ahí sigue esa etiqueta. Si no,
    teclear en el código y hacer clic en seguida no elegía nada.
  - **`EditText`** (texto escrito en el lienzo): si es de otra página que sigue abierta, se aplica a
    ella, como un paso de su deshacer y respetando su plantilla; así no se pierde lo escrito. Si es
    de la misma página, se descarta: tras recargarse, el elemento ya es otro.
  - **Las órdenes sobre lo seleccionado** (`Undo`, `Redo`, `Delete`, `Copy`, `Paste`): se descartan si
    son de otra página. Si son de la misma, se atienden: dos Ctrl+Z seguidos deshacen dos pasos
    aunque el primero recargue el lienzo.
  - **Los demás** (foco, zoom, atajos de pestañas, guardar, abrir): siguen como hoy.
- Para ello cada página recuerda la versión de su última carga, y `App`, la de la primera desde que la
  página actual llegó al lienzo.

## Arreglo 2: `with_inactive_page`

Al terminar busca la página del lienzo con un `expect`. Si faltara, el programa se cerraría con el
trabajo sin guardar. Pasará a dejar en el lienzo la página en la que se estaba trabajando, con sus
vistas al día, y a escribir el problema en stderr. En pruebas, un `debug_assert` lo señala.

## Orden

1. Arreglo 2.
2. Arreglo 1, con su e2e en rojo primero: un `Select` y un `EditText` de la carga anterior, enviados
   después de cambiar de página.
3. Mover a `pages.rs`.
4. Mover a `saving.rs`.
5. Documentación y pasada completa de e2e.

Los arreglos van antes para que los commits de mover no contengan nada más. Cada mudanza se comprueba
comparando las líneas quitadas con las añadidas (`git diff --color-moved`): solo pueden diferir la
visibilidad, los `use` y las cabeceras.

## Cómo sabremos que está bien

- Los e2e de hoy (540) y los nuevos, en verde.
- Ninguna prueba unitaria desaparece.
- `main.rs` baja de 10 800 a unas 9 000 líneas o menos.

## A criterio de quien lo haga

El reparto fino de las funciones sueltas, los nombres internos y cómo viaja `v` hasta `handle`.
