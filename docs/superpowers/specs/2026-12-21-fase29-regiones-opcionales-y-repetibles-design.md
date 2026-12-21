# Fase 29 — Compatibilidad con regiones opcionales y repetibles de plantilla

Diseño aprobado por el usuario el 2026-12-21 (opción A, de A/B/C/D). Quinta y última de las mejoras
opcionales de la paridad con Zahualli (`docs/fusion-paridad.md`, fila «Regiones opcionales /
repetibles con lógica», ⏸ pendiente de decidir).

## Por qué
Temiktli inserta el marcado de regiones opcionales y repetibles (piezas `templates.optional`,
`templates.repeat`, `templates.editable_optional`, `templates.repeating_table` en `pieces.rs`), pero
`crates/temiktli-core/src/template.rs` solo entiende regiones editables («las opcionales y
repetibles no se interpretan»). Consecuencias hoy:
- Una página hecha por Dreamweaver con una región repetible repite el nombre de sus regiones
  editables en cada entrada: `regions()` lo da por error («dos regiones con el mismo nombre»), así
  que `locked_text` devuelve `None` y **la página queda sin bloqueo**; actualizarla desde su
  plantilla falla.
- Crear una página desde una plantilla con `TemplateBeginIf`/`TemplateBeginRepeat`/`TemplateParam`
  copia esas marcas de plantilla tal cual a la página (y `@@(…)@@` sin sustituir): una página
  rota en silencio.

El objetivo de la opción A es que esas páginas y plantillas funcionen igual que en Dreamweaver para
leer, bloquear, crear y actualizar, sin añadir todavía órdenes para editar parámetros ni entradas.

## El marcado (Dreamweaver)
```text
Plantilla:
  <!-- TemplateParam name="lateral" type="boolean" value="true" -->            (en el <head>)
  <!-- TemplateBeginIf cond="lateral" --> … <!-- TemplateEndIf -->
  <!-- TemplateBeginRepeat name="items" --> … editables … <!-- TemplateEndRepeat -->
  texto con @@(titulo)@@                                                        (parámetro de texto)
Página:
  <!-- InstanceParam name="lateral" type="boolean" value="false" -->
  (la región opcional aparece sin marcas si la condición es verdadera; no aparece si es falsa)
  <!-- InstanceBeginRepeat name="items" -->
    <!-- InstanceBeginRepeatEntry --> … <!-- InstanceBeginEditable name="x" -->…<!-- InstanceEndEditable --> … <!-- InstanceEndRepeatEntry -->
    <!-- InstanceBeginRepeatEntry --> … (otra entrada, mismos nombres) … <!-- InstanceEndRepeatEntry -->
  <!-- InstanceEndRepeat -->
  (cada @@(titulo)@@ sustituido por el valor del parámetro en la página)
```

## Metas
1. **Leer páginas** (`regions(text, Marks::Instance)`): una región editable puede estar dentro de
   una entrada de región repetible; el mismo nombre puede repetirse en entradas distintas (y solo
   así). Siguen siendo errores (traducidos): marcas sin cerrar o cierres sueltos (también de
   `InstanceBeginRepeat`/`RepeatEntry`), editables anidadas, nombres repetidos fuera de entradas
   distintas, una entrada fuera de una región repetible, repetibles anidadas.
2. **Bloqueo**: `locked_text` y `Document::template_locked` funcionan en esas páginas (fijo todo lo
   que no es contenido de una región editable, marcas de entrada incluidas). Consecuencia
   aceptada: añadir, quitar o mover entradas a mano en el código cuenta como cambiar lo fijado y
   se rechaza con el aviso de siempre (`status.template_locked`).
3. **Crear página** (`instance_from_template`):
   - cada `TemplateParam` pasa a ser `InstanceParam` con los mismos atributos (valor = el de la
     plantilla);
   - `TemplateBeginIf cond="P"` / `cond="!P"` (P booleano): con la condición verdadera queda su
     contenido sin las marcas `If`; falsa, se quita entero;
   - `TemplateBeginRepeat name="R"` → `InstanceBeginRepeat name="R"` con una entrada
     (`InstanceBeginRepeatEntry`…`InstanceEndRepeatEntry`) cuyo contenido es el de la plantilla,
     con sus editables pasados a marcas de página;
   - cada `@@(P)@@` se sustituye por el valor de P (en una región opcional, igual).
4. **Actualizar página** (`update_instance`):
   - los valores de parámetro son los de los `InstanceParam` de la página para los que siguen en la
     plantilla; los parámetros nuevos toman el valor de la plantilla; se reescriben los
     `InstanceParam` con esos valores;
   - las condiciones y `@@(P)@@` se evalúan con esos valores;
   - cada región repetible que la página tenía conserva su número de entradas, y cada región
     editable de cada entrada conserva su contenido (por posición de entrada y nombre); una
     repetible nueva entra con una entrada;
   - las regiones editables fuera de repetibles se conservan por nombre, como hoy;
   - `Updated::dropped` añade, además de las regiones con contenido que ya no existen, las
     repetibles que ya no existen y tenían contenido (con su nombre), y las editables de las
     regiones opcionales que pasan a ocultarse no cuentan como perdidas si el parámetro no cambió.
5. **Lo no admitido se rechaza, nunca se adivina**: una condición que no sea `P` o `!P` con P un
   parámetro booleano declarado, `TemplateBeginMultipleIf`/`TemplateBeginIfClause`, un `@@(…)@@`
   que no sea un nombre de parámetro declarado, o `TemplateExpr`, hacen que crear y actualizar
   devuelvan `Err` con un mensaje traducido que cita la expresión. Esto vale para la plantilla;
   la página existente sigue leyéndose y bloqueándose (meta 1).
6. **Convertir en plantilla** (`make_template`) una página con `InstanceParam` o `InstanceBeginRepeat`:
   `Err` traducido que pide abrir su plantilla (no se pueden reconstruir las marcas opcionales).
7. **Plantillas** (`regions(text, Marks::Template)`): validan también `TemplateBeginIf`/`EndIf` y
   `TemplateBeginRepeat`/`EndRepeat` (bien cerradas; editables dentro permitidas; las editables
   siguen con nombre único en la plantilla).
8. **Textos** nuevos en los 7 idiomas (`template.*`): expresión no admitida, entrada fuera de una
   repetible, repetible sin cerrar, `If` sin cerrar, convertir en plantilla una página con
   repetibles o parámetros.

## No metas
- Diálogo «Propiedades de plantilla» para cambiar parámetros (opción B) y órdenes para añadir,
  quitar o mover entradas (opción C).
- Atributos editables (`TemplateBeginEditable` en atributos vía `@@(…)@@` de tipo texto se
  sustituyen, pero no hay interfaz para cambiarlos).
- Expresiones de Dreamweaver más allá de `P` y `!P`.
- Plantillas anidadas (una plantilla hecha desde otra).

## Anti-metas
- Romper en silencio una página: cualquier marcado no entendido rechaza la operación con su
  mensaje, sin escribir nada.
- Cambiar el texto de una página de plantilla sin opcionales/repetibles: crear y actualizar dan
  exactamente lo mismo que hoy (las pruebas actuales de `template.rs` no cambian).
- Perder entradas o contenido de una página al actualizarla.

## Restricciones
- Todo en texto, sin leer archivos (`template.rs`); el shell no cambia salvo, si hace falta, para
  mostrar los avisos nuevos (ya muestra el `Err` de estas funciones en la barra).
- `Region` conserva `name`, `content`, `outer`; si hace falta saber la entrada, se añade un campo
  (p. ej. `entry: Option<(String, usize)>` = nombre de la repetible e índice de entrada) y se
  actualizan sus usos (`source.rs::template_locked`, pruebas).
- Marcas tolerantes como hoy: espacios, comillas simples.

## Enfoques
- **Elegido:** ampliar `template.rs` (escáner de marcas, `regions`, creación y actualización) sobre
  el texto, como el resto del módulo: el bloqueo, la creación y la actualización en el shell ya
  pasan por esas funciones.
- Descartado: copiar Zahualli (no interpreta nada).
- Alcance: A (compatibilidad) frente a B (+ opcionales editables), C (+ repetibles editables) y D
  (cerrarla). Elegido A por el usuario: evita el daño real (páginas sin bloqueo, páginas rotas) y
  deja B y C para después sin rehacer nada.

## Decisiones de detalle (tomadas por Claude tras la revisión del constructor; el usuario puede corregirlas)

1. **Cuándo se interpretan las expresiones.** `@@(…)@@` y las condiciones solo se interpretan si la
   plantilla tiene algún `TemplateParam`, `TemplateBeginIf` o `TemplateBeginRepeat`; si no, crear y
   actualizar dan exactamente lo de hoy (un `@@(x)@@` literal se copia tal cual). Si se interpretan,
   se sustituyen en todo el texto de la plantilla, contenido por defecto de las editables incluido,
   como Dreamweaver.
2. **`@@(_index)@@`** dentro de una repetible se admite: el índice de la entrada empezando en 0, como
   en Dreamweaver, recalculado al actualizar. Fuera de una repetible es una expresión no admitida.
   `_document`, `_repeat` y cualquier otra expresión siguen rechazándose (meta 5).
3. **Valores sustituidos:** literales, sin escapar (como Dreamweaver). Valen todos los tipos de
   `TemplateParam` (`text`, `number`, `color`, `URL`, `boolean`); se escribe su `value`.
4. **Booleanos:** `true`/`false` sin distinguir mayúsculas; cualquier otro valor en un parámetro
   usado en una condición es `Err` (expresión no admitida, citando el parámetro). Si el tipo de un
   parámetro cambió en la plantilla, la página toma el valor de la plantilla. Un parámetro declarado
   dos veces es `Err`.
5. **`InstanceParam`:** se escriben donde estaba su `TemplateParam` (al crear y al actualizar), con
   los atributos de la plantilla y el `value` de la página; los que la plantilla ya no tiene
   desaparecen sin aviso (no son contenido). Un `TemplateParam` dentro de una región editable es `Err`.
6. **`dropped` y opcionales:** una editable con contenido no vacío en la página que deja de
   aparecer al actualizar (porque su opcional pasa a falsa) va a `dropped` con su nombre. Una
   opcional que aparece toma el contenido de la plantilla. (Sustituye a la última frase de la meta 4.)
7. **`dropped` y repetibles:** un aviso por repetible, con su nombre, si desaparece o si alguna de sus
   editables deja de existir, cuando alguna entrada tenía esa editable con contenido. Una editable
   que pasa de fuera a dentro de una repetible (o al revés) no se conserva: va a `dropped` si tenía
   contenido. «Con contenido» = no vacío tras quitar espacios.
8. **Nombres y anidamiento:** el mismo nombre de editable solo puede repetirse entre entradas de la
   misma repetible; dos repetibles no comparten nombres de editables; dos repetibles con el mismo
   nombre son `Err`. Entradas con distinto conjunto de editables se aceptan al leer. Se permiten
   `If` dentro de `Repeat`, `Repeat` dentro de `If` e `If` dentro de `If`; no repetibles anidadas,
   ni una editable que contenga un `If` o una `Repeat`, ni marcas cruzadas (`Err`).
9. **`wrap_in_region`:** envolver un trozo que cruza una marca `If`/`Repeat` o que contiene una
   pasa a ser `Err` con el mensaje de marcas cruzadas; con prueba. El shell no cambia.
10. **`make_template`:** `Err` si la página tiene cualquier marca `InstanceParam`,
    `InstanceBeginRepeat` o `InstanceBeginRepeatEntry`, sea o no página de plantilla.
11. **Bloqueo:** se acepta lo dicho en la meta 2: las entradas, los `InstanceParam` y el texto
    sustituido quedan fijos (añadir una fila a mano se rechaza con el aviso de siempre; las órdenes
    para ello son la opción C). En `template_locked`, un elemento que contiene marcas de entrada
    pero no es editable (la `<tr>` de una entrada) queda bloqueado, igual que hoy cualquier elemento
    que no está dentro de una editable.
12. **`cond`:** `P` o `!P`, con espacios alrededor tolerados (`! P`); `P == true` y el resto, no
    admitidas. `TemplateBeginMultipleIf`/`TemplateBeginIfClause`: `Err` que cita la marca; se rechaza
    la operación entera.
13. **Shell:** sin cambios; cada página que falla al actualizar lo dice como hoy, y crear una página
    muestra el `Err` en la barra.
14. **Claves nuevas** (`template.*`): `unsupported_expr` ({expr}), `entry_outside_repeat`,
    `unclosed_repeat` ({name}), `unclosed_if`, `crossed_marks`, `nested_repeat` ({name}),
    `duplicate_repeat` ({name}), `duplicate_param` ({name}), `param_in_region` ({name}),
    `instance_has_logic`. Una entrada mal formada (sin cerrar, vacía de marcas) usa
    `entry_outside_repeat` o `unclosed_repeat`; un cierre suelto, `end_without_begin` (ya existe).

## Para el constructor
- La estructura interna (árbol de marcas o pasadas sucesivas) y los nombres de funciones privadas.
- El formato exacto en que se reescriben los `InstanceParam` (mismo orden y atributos que la
  plantilla, `value` con el valor de la página).
- Un e2e nuevo o ampliar `plantilla`/`bloqueo` en `scripts/e2e/paridad.js` con una plantilla con una
  opcional (parámetro falso en una página) y una repetible con dos entradas.
