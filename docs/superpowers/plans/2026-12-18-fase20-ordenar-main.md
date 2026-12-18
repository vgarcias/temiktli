# Fase 20 — Páginas y guardado fuera de `main.rs`: plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** cerrar dos huecos en el manejo de páginas y llevar páginas y guardado a `pages.rs` y `saving.rs`, sin cambiar nada más.

**Architecture:** primero los dos arreglos, en `main.rs`. Después dos mudanzas puras: los módulos nuevos, hijos de la raíz, llevan su propio `impl App` y ven los campos privados de `App`, que sigue en `main.rs`. Los mensajes del lienzo viajan envueltos con la versión de su carga y `handle` decide con una función pura.

**Tech Stack:** Rust (tao/wry, serde), JavaScript del lienzo, Playwright por CDP para e2e.

**Spec:** `docs/superpowers/specs/2026-12-18-fase20-ordenar-main-design.md`

## Global Constraints

- No se añaden crates, funciones ni textos de interfaz.
- Un commit de mover no cambia lo que hace el código: solo difieren la visibilidad, los `use` y las cabeceras.
- `RUSTFLAGS="-D warnings" cargo test --workspace` verde en cada commit (base: 284/5/38/1/373). Ninguna prueba desaparece. Clippy no empeora.
- e2e: `cargo build` antes; nunca `diálogos`; nunca dos a la vez; `NODE_PATH="$(npm root -g)" E2E_ONLY=<nombre> node scripts/e2e/paridad.js target/debug/temiktli-shell.exe`.
- Rust en Bash: `export PATH="$HOME/.cargo/bin:$PATH"`. Commits locales, archivos por nombre, nunca `.agents/`, `skills-lock.json` ni `bash.exe.stackdump`. No subir.

## Review Focus

1. **Dos Ctrl+Z seguidos en el lienzo cuando el primero lo recarga:** deshacen dos pasos → Tarea 2, `canvas_message_fate` y e2e.
2. **Texto escrito en el lienzo y cambio inmediato de página:** queda en su página, con punto de cambios → Tarea 2, e2e.
3. **Ese mismo texto en algo que fija la plantilla, o en un elemento que ya no existe:** no cambia nada y no hay pánico → Tarea 2, `late_canvas_text_*`.
4. **La página del texto tardío se cerró entretanto:** se ignora → Tarea 2, e2e (la aplicación sigue respondiendo).
5. **Supr desde el lienzo de otra página:** no borra lo seleccionado en la actual → Tarea 2, `canvas_message_fate`.

---

### Task 1: `with_inactive_page` no puede cerrar el programa

**Files:**
- Modify: `crates/temiktli-shell/src/main.rs` (`App::with_inactive_page`, función nueva junto a `find_page`, `mod tests`)

**Interfaces:**
- Produces: `fn put_page_back(page: &mut Page, pages: &mut [Page], shown: PageId) -> bool`: intercambia `page` con la de id `shown`; `false`, sin tocar nada, si no está.

- [ ] **Step 1: Prueba en rojo**

```rust
#[test]
fn a_missing_canvas_page_is_reported_not_a_crash() {
    let page = |id| Page::new(id, Document::parse("<p>x</p>"), None, None, false, Eol::Lf);
    let (mut current, mut pages) = (page(2), vec![page(1), page(3)]);
    assert!(put_page_back(&mut current, &mut pages, 1));
    assert_eq!((current.id, pages[0].id, pages[1].id), (1, 2, 3));
    assert!(!put_page_back(&mut current, &mut pages, 9));
    assert_eq!((current.id, pages[0].id, pages[1].id), (1, 2, 3), "no se toca nada");
}
```

- [ ] **Step 2:** `cargo test -p temiktli-shell a_missing_canvas_page` → no compila: falta `put_page_back`.
- [ ] **Step 3:** Escribir `put_page_back` y usarla en `with_inactive_page` en lugar del `expect`. Si devuelve `false`: `eprintln!`, `debug_assert!(false, …)` y `self.enter_page()`. Se devuelve `Some(result)` en los dos casos.
- [ ] **Step 4:** El mismo comando → PASS. `cargo test -p temiktli-shell` → 374.
- [ ] **Step 5: Commit** `shell: trabajar en una página inactiva no puede cerrar el programa`

### Task 2: Los mensajes del lienzo dicen de qué carga vienen

**Files:**
- Modify: `crates/temiktli-core/src/protocol.rs` (variante nueva)
- Modify: `crates/temiktli-shell/assets/editor-inject.js` (`send`, `loadVersion`)
- Modify: `crates/temiktli-shell/src/main.rs` (`forward`, `handle`, `load_canvas`, `enter_page`, `Page`, `App`, `mod tests`)
- Test: `scripts/e2e/paridad.js` (`scenarioPick`)

**Interfaces:**
- Produces:
  - `FromWebview::FromCanvas { v: u32, msg: Box<FromWebview> }` con `#[serde(skip)]`: solo la crea Rust.
  - `fn canvas_message(body: &str) -> Result<FromWebview, serde_json::Error>`: con `v` numérico en el JSON, el mensaje envuelto; sin él, tal cual.
  - `enum CanvasFate { Handle, LateText, Drop }` y `fn canvas_message_fate(msg: &FromWebview, v: u32, current: u32, since: u32) -> CanvasFate`.
  - `fn apply_late_text(page: &mut Page, id: NodeId, text: &str) -> Option<String>`: como `apply_late_source`, con `SetText` y `Guard::Design`; `Some` es el motivo por el que no se aplicó.
  - `Page.canvas_load: u32`, la versión de su última carga; `App.canvas_since: u32`, la de la primera carga desde que la página actual llegó al lienzo.

- [ ] **Step 1: Pruebas unitarias en rojo**

```rust
#[test]
fn a_message_from_an_old_canvas_never_reaches_another_page() {
    use CanvasFate::{Drop, Handle, LateText};
    // La página actual llegó al lienzo en la carga 5 y va por la 7.
    let fate = |m: &FromWebview, v| canvas_message_fate(m, v, 7, 5);
    let select = FromWebview::Select { id: 3 };
    let text = FromWebview::EditText { id: 3, text: "x".into() };
    assert_eq!((fate(&select, 7), fate(&select, 6), fate(&select, 4)), (Handle, Drop, Drop));
    assert_eq!((fate(&text, 7), fate(&text, 6), fate(&text, 4)), (Handle, Drop, LateText));
    for m in [FromWebview::Undo, FromWebview::Redo, FromWebview::Delete, FromWebview::Copy, FromWebview::Paste] {
        assert_eq!((fate(&m, 7), fate(&m, 6), fate(&m, 4)), (Handle, Handle, Drop), "{m:?}");
    }
    for m in [FromWebview::Save, FromWebview::CloseActiveTab, FromWebview::ZoomCanvas { step: 1 }] {
        assert_eq!((fate(&m, 6), fate(&m, 4)), (Handle, Handle), "{m:?}");
    }
}

#[test]
fn canvas_messages_carry_their_load() {
    let m = canvas_message(r#"{"type":"Select","id":7,"v":4}"#).unwrap();
    assert!(matches!(m, FromWebview::FromCanvas { v: 4, msg } if matches!(*msg, FromWebview::Select { id: 7 })));
    assert!(matches!(canvas_message(r#"{"type":"Undo"}"#).unwrap(), FromWebview::Undo));
    assert!(serde_json::from_str::<FromWebview>(r#"{"type":"FromCanvas","v":1,"msg":{"type":"Undo"}}"#).is_err());
}

#[test]
fn late_canvas_text_goes_to_its_page_unless_it_cannot() {
    let mut page = Page::new(3, Document::parse("<p>uno</p>"), None, None, false, Eol::Lf);
    let p = page.doc.outline().into_iter().find(|i| !i.text && page.doc.tag(i.id).as_deref() == Some("p")).unwrap().id;
    assert_eq!(apply_late_text(&mut page, p, "dos"), None);
    assert!(page.doc.to_saved_html().html.contains("<p>dos</p>") && page.dirty && page.undo_log.len() == 1);
    assert_eq!(apply_late_text(&mut page, p, "dos"), None);
    assert_eq!(page.undo_log.len(), 1, "el mismo texto no es un cambio");
    let _ = apply_late_text(&mut page, 99_999, "x");
    assert_eq!(page.undo_log.len(), 1, "un elemento que no existe no cambia nada");
}

#[test]
fn late_canvas_text_respects_the_template() {
    let mut page = Page::new(5, Document::parse(INSTANCE), Some(PathBuf::from("a.html")), None, false, Eol::Lf);
    let before = page.doc.to_saved_html().html;
    let title = page.doc.outline().into_iter().find(|i| !i.text && page.doc.tag(i.id).as_deref() == Some("title")).unwrap().id;
    assert_eq!(apply_late_text(&mut page, title, "otro"), Some(t("status.template_locked")));
    assert_eq!(page.doc.to_saved_html().html, before);
}
```

- [ ] **Step 2: e2e en rojo**, al final de `scenarioPick`. El mensaje tardío se envía desde el lienzo nuevo con el `v` anterior: es lo mismo que llega cuando el viejo lo manda tarde.

```js
const load = () => s.canvas.evaluate(() => Number(/[?&]v=(\d+)/.exec(location.search)[1]));
const late = (m) => s.canvas.evaluate((x) => window.ipc.postMessage(JSON.stringify(x)), m);
// En foto.html: v = load(), id = data-tk-id de p.nota. Pasar a otra.html y elegir h2.
ok('un clic del lienzo anterior no cambia lo elegido', …);      // late Select {id, v}: la miga sigue en h2#dos
ok('Supr del lienzo anterior no borra en esta página', …);      // late Delete {v}: h2 sigue en el código
ok('el texto del lienzo anterior queda en su página', …);       // late EditText {id, text:'Tardío', v}: otra.html igual; al volver, foto.html tiene 'Tardío' y ●
ok('dos Ctrl+Z seguidos deshacen dos pasos', …);                // dos inserciones por código; late Undo {v} dos veces, la segunda con el v de antes de la primera
ok('si su página ya no está abierta, no pasa nada', …);         // cerrar otra.html sin cambios y enviar EditText con su v; la barra sigue respondiendo
```

Run: `E2E_ONLY=selección` → fallan las tres primeras; las dos últimas pueden pasar ya (son de guardia).

- [ ] **Step 3: Rust.** `canvas_message`, `canvas_message_fate` y `apply_late_text` con las firmas de arriba. `load_canvas` anota `self.page.canvas_load`; `enter_page`, tras cargar, `self.canvas_since`. El receptor IPC del lienzo usa `canvas_message`; los demás siguen con `forward`. `handle` desenvuelve `FromCanvas` antes de nada: `Handle` sigue con el mensaje interior; `Drop` vuelve; `LateText` busca en `self.pages` la de `canvas_load == v`, aplica `apply_late_text`, muestra el motivo si lo hay y termina con `push_tabs` y `push_state`.
- [ ] **Step 4: JavaScript.** `loadVersion` sube al principio del script y `send` añade `v: loadVersion` si el mensaje no lo lleva.
- [ ] **Step 5:** `cargo test --workspace` → 378 en el shell. `E2E_ONLY=selección,historial,pestañas,arbol-arrastre,zoom` → todo verde.
- [ ] **Step 6: Commit** `shell: un mensaje de un lienzo anterior no se aplica a otra página`

### Task 3: `pages.rs`

**Files:**
- Create: `crates/temiktli-shell/src/pages.rs`
- Modify: `crates/temiktli-shell/src/main.rs`

**Interfaces:**
- Produces: `mod pages;` y `use pages::*;` en `main.rs`; `use super::*;` en `pages.rs`. `Page` y sus campos son `pub(crate)`, porque el padre no ve lo privado de un hijo. Los métodos y funciones usados desde fuera del módulo, también.

- [ ] **Step 1:** Anotar la base: `cargo test -p temiktli-shell -- --list | sed 's/.*:://' | sort > <scratchpad>/pruebas-antes.txt`.
- [ ] **Step 2:** Mover lo que la spec lista para `pages.rs`, más `put_page_back`, `canvas_message_fate`, `CanvasFate` y `apply_late_text`, con sus comentarios y en el mismo orden. Las pruebas que solo tocan eso pasan a su `mod tests`; `INSTANCE` y lo que compartan se queda en `main.rs` como `pub(crate)` y se usa con `crate::tests::…`.
- [ ] **Step 3: Comprobar que solo se movió.** Sin diferencias salvo `use`, `mod`, `impl App {` y cabeceras:

```bash
norm() { sed -E 's/^[+-]//; s/pub\((crate|super)\) //g; s/^ +//; s/crate::tests:://g' | grep -v '^$' | sort; }
git add -N crates/temiktli-shell/src/pages.rs
diff <(git diff -U0 | grep '^-[^-]' | norm) <(git diff -U0 | grep '^+[^+]' | norm)
```

- [ ] **Step 4:** Repetir la lista de pruebas del Step 1 → idéntica. `RUSTFLAGS="-D warnings" cargo test --workspace` verde; clippy sin avisos nuevos. `E2E_ONLY=pestañas,selección,recientes` verde.
- [ ] **Step 5: Commit** `shell: páginas, pestañas y sesión pasan a pages.rs (solo se mueven)`

### Task 4: `saving.rs`

**Files:**
- Create: `crates/temiktli-shell/src/saving.rs`
- Modify: `crates/temiktli-shell/src/main.rs`

**Interfaces:**
- Consumes: `pages.rs` (Tarea 3). Produces: `mod saving;` y `use saving::*;`, con las mismas reglas de visibilidad.

- [ ] **Step 1:** Mover lo que la spec lista para `saving.rs`, con sus pruebas.
- [ ] **Step 2:** Las dos comprobaciones de la Tarea 3 (Steps 3 y 4) con `saving.rs`. e2e: `E2E_ONLY=copias,fines,plantilla,revertir,servidor,pestañas`.
- [ ] **Step 3: Commit** `shell: guardar, copias y cambios pendientes pasan a saving.rs (solo se mueven)`

### Task 5: Cierre

**Files:**
- Modify: `docs/fusion-paridad.md` (apartado de la Fase 20 y fila en la tabla de fases)

- [ ] **Step 1:** Escribir qué cambió: los dos archivos nuevos, los dos arreglos y lo que queda en `main.rs`.
- [ ] **Step 2:** Suite completa, pruebas de JavaScript y todos los e2e salvo `diálogos`. `wc -l crates/temiktli-shell/src/main.rs` → unas 9 000 o menos; si es más, se dice, no se fuerza.
- [ ] **Step 3: Commit** `docs: Fase 20 en la paridad`
