# Fase 24: formatear CSS y JSON, y menores de las fases 22 y 23 — plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Indentar y Reducir actúan sobre la pestaña activa (HTML, CSS/LESS/SCSS, JSON) y sobre los `<style>` de las páginas sin cambiar más que espacios y comentarios; y se cierran los menores de las fases 22 y 23.

**Architecture:** Dos formateadores nuevos en `temiktli-core` que trocean el texto en piezas y solo reescriben lo que hay entre ellas (`fmtcss.rs`, `fmtjson.rs`). `reformat.rs` los usa para los `<style>` y devuelve qué bloques dejó como estaban. El shell elige formateador según la pestaña activa y escribe por `commit_text`. Los menores tocan `lint.rs`, `tagcheck.rs`, `source.rs`, `encoding.rs` y `saving.rs`/`main.rs`.

**Tech Stack:** Rust 2024 (core y shell), JavaScript de las vistas (popup), Playwright para el e2e.

**Spec:** `docs/superpowers/specs/2026-12-20-fase24-formatear-css-json-y-menores-design.md`

## Global Constraints

- El formateo solo cambia espacios, saltos de línea y (al reducir) comentarios; cada pieza queda escrita carácter a carácter. Se conservan los `/*! … */` al reducir.
- Texto que no se entiende: no se formatea nada, y la barra dice qué y en qué línea.
- Indentar usa tabulaciones. Un `.json` indentado: una tabulación por nivel.
- Textos nuevos en los 7 idiomas (`de en es fr it pl pt`), con los mismos marcadores.
- Una hoja de 1 MB se indenta o reduce en menos de 1 s (publicación), en el hilo de la interfaz.
- `cargo clippy --workspace --all-targets -- -D warnings` limpio al cerrar cada tarea que toque Rust.

## Review Focus

1. Una hoja de un sitio antiguo con `*zoom:1`, `_height`, `filter:progid:DXImageTransform.Microsoft.Alpha(opacity=50)`, `\9` y `a :hover` se ve igual tras reducirla.
2. Un `<style>` con `<!--`/`-->` alrededor del CSS conserva el envoltorio y queda formateado.
3. Deshacer tras indentar una pestaña `.css` con cambios sin guardar devuelve exactamente su texto anterior.
4. Un `.scss` con `//` en una línea con `url(//cdn…)` no se rompe al reducir.
5. Un arreglo de un clic en una página grande con cambios no lee la página dos veces.

---

### Task 1: formateador de CSS (`fmtcss.rs`)

**Files:** Create `crates/temiktli-core/src/fmtcss.rs`; modify `crates/temiktli-core/src/lib.rs`.

**Interfaces:**
- Produces:
  - `pub enum CssFlavor { Css, Less, Scss }`, with `CssFlavor::of(path: &str) -> CssFlavor` by extension;
  - `pub struct FormatError { pub line: usize, pub problem: FormatProblem }`;
  - `pub enum FormatProblem { UnclosedBrace, ExtraBrace, UnclosedString, UnclosedComment, Unexpected(char), TrailingComma, Empty }` (the last three are for JSON);
  - `pub fn indent_css(src: &str, flavor: CssFlavor, level: usize) -> Result<String, FormatError>`. `level` is the starting indentation, used by `<style>`. The result uses `\n`.
  - `pub fn minify_css(src: &str, flavor: CssFlavor) -> Result<String, FormatError>`.

- [ ] **Step 1: pruebas que fallan** en `fmtcss.rs`:
  - `indents_one_declaration_per_line`: `a{color:red;margin:0}` → `"a {\n\tcolor: red;\n\tmargin: 0;\n}\n"`.
  - `selector_lists_one_per_line_but_not_inside_parens`: `a,b:not(c, d){x:y}` → `"a,\nb:not(c, d) {\n\tx: y;\n}\n"`.
  - `nested_rules_go_one_level_deeper`: `@media (min-width:100px){a{b:c}}`.
  - `comments_keep_their_place`: a comment on its own line stays there; one after a declaration stays after it.
  - `old_browser_hacks_survive`: the Review Focus 1 sheet, both ways.
  - `minify_keeps_needed_spaces`: `a :hover`, `calc(1px + 2px)`, `1px solid`, `a > b` → `a>b`, `[a="b c"]`; keeps `/*! lic */`.
  - `less_and_scss`: nesting, `//` comments (also next to `url(//cdn…)`), `#{$x}`, `@{x}`, `.mixin();`.
  - `broken_css_is_refused_with_its_line`: missing `}`, an extra `}`, a string and a comment left open.
  - `formatting_changes_only_spaces`: 2000 generated sheets (xorshift seed `0x2026_1224`). For each:
    - the pieces without spaces or comments are equal before and after;
    - `indent(indent(x)) == indent(x)`;
    - `minify(indent(x)) == minify(x)`.
- [ ] **Step 2:** `cargo test -p temiktli-core --lib fmtcss` → fails (no module).
- [ ] **Step 3: implement.** Use the selector/declaration/value rule from point 6 of "Decisiones tomadas tras la lectura del constructor" in the spec. `( … )` and `[ … ]` are each one piece; inside them, runs of spaces become one. Export from `lib.rs`.
- [ ] **Step 4:** `cargo test -p temiktli-core` → passes. Measure with a 1 MB sheet in a `#[ignore]` test run with `--release`: under 1 s.
- [ ] **Step 5: commit** `core: formateador de CSS, LESS y SCSS que solo toca los espacios`.

### Task 2: formateador de JSON (`fmtjson.rs`)

**Files:** Create `crates/temiktli-core/src/fmtjson.rs`; modify `lib.rs`.

**Interfaces:**
- Consumes `FormatError` and `FormatProblem` from Task 1.
- Produces `pub fn indent_json(src: &str) -> Result<String, FormatError>` and `pub fn minify_json(src: &str) -> Result<String, FormatError>`.

- [ ] **Step 1: pruebas que fallan:**
  - `indents_with_tabs_and_keeps_tokens`: `{"a":[1,2.50,{}],"b":null}`. Numbers stay as written (`2.50`); `{}` stays.
  - `duplicate_keys_stay`.
  - `invalid_json_is_refused_with_its_line`: trailing comma, unclosed string, comment, bare word.
  - `same_value_before_and_after`: 1000 generated values; `serde_json::from_str` gives the same value, and indent is idempotent.
- [ ] **Step 2:** run → fails.
- [ ] **Step 3: implement.**
- [ ] **Step 4:** `cargo test -p temiktli-core` → passes.
- [ ] **Step 5: commit** `core: formateador de JSON que conserva cada valor tal cual`.

### Task 3: los `<style>` de las páginas

**Files:** Modify `crates/temiktli-core/src/reformat.rs`, `lib.rs`, and `crates/temiktli-shell/src/main.rs` (only the two calls, to compile).

**Interfaces:**
- Produces:
  - `pub struct Reformatted { pub text: String, pub skipped: Vec<SkippedStyle> }`;
  - `pub struct SkippedStyle { pub line: usize, pub why: SkipWhy }`;
  - `pub enum SkipWhy { ServerCode, Broken(FormatError) }` (a non-CSS `type` is not CSS and is not reported);
  - `indent_html(&str) -> Reformatted` and `minify_html(&str) -> Reformatted`.

- [ ] **Step 1: pruebas que fallan:**
  - `style_css_is_indented_one_level_below_its_tag`.
  - `style_is_minified_into_one_line`. This replaces `minify_never_touches_pre_textarea_script_and_style`, which keeps `pre`, `textarea` and `script`.
  - `comment_and_cdata_wrappers_are_kept`.
  - `server_code_and_broken_css_are_left_alone_and_reported` (`<%`, `<?php`, missing `}`), each with its line.
  - `only_css_types_are_formatted`: no `type`, `type=""`, `TYPE="Text/CSS "` yes; `type="text/less"` no.
  - The existing tests (`minify_and_indent_roundtrip_to_the_same_page`, …) keep passing on `.text`.
- [ ] **Step 2:** run → fails.
- [ ] **Step 3: implement.** Use spec decisions 1 to 4.
- [ ] **Step 4:** `cargo test --workspace` → passes.
- [ ] **Step 5: commit** `core: indentar y reducir una página ordena también el CSS de sus <style>`.

### Task 4: las órdenes sobre la pestaña activa

**Files:** Modify `crates/temiktli-shell/src/main.rs` (`reformat_html` → `reformat`, `IndentHtml`/`MinifyHtml`), `assets/popup.html`, and `locales/*.json`.

**Interfaces:**
- Consumes Tasks 1 to 3, plus `commit_text(i, new, StepName)`, `active_lang` and `CssFlavor::of`.
- New keys:
  - `step.indent_css`, `step.minify_css`, `step.indent_json`, `step.minify_json`;
  - `status.format_failed` (`{what}`, `{line}`);
  - `status.style_skipped` (`{line}`, `{why}`, `{more}`);
  - `menu.review.format_unavailable`;
  - one text per `FormatProblem`.
  - `menu.review.indent_title` and `minify_title` now say "the active tab".

- [ ] **Step 1: pruebas que fallan** in `main.rs`:
  - `formatting_a_css_tab_is_one_undoable_step`: the tab text changes, `undo_log` ends in `Step::Text` with `step.indent_css`, and undo restores it exactly.
  - `broken_json_changes_nothing_and_says_where`.
  - `a_skipped_style_is_named_in_the_status`.
  - `the_review_menu_turns_formatting_off_for_other_tabs`: the popup disables `#indenthtml`/`#minifyhtml` when `active_lang` is not `html`, `css` or `json`.
- [ ] **Step 2:** run → fails.
- [ ] **Step 3: implement.**
  - The caret in the tab goes to the start of the piece it was on: a value that `code.html` already knows how to restore.
  - Status messages follow the existing `reformat_done` and `reformat_nothing`.
- [ ] **Step 4:** `cargo test --workspace` and `node` on `assets/*.test.js` → pass; clippy clean.
- [ ] **Step 5: commit** `shell: Indentar y Reducir trabajan sobre la pestaña activa: HTML, CSS y JSON`.

### Task 5: menores de Revisión (1, 2, 3 y 6)

**Files:** Modify `crates/temiktli-core/src/lint.rs`, `source.rs`, `tagcheck.rs`, `server.rs`, `crates/temiktli-shell/src/main.rs`, and `locales/*.json`.

**Interfaces:**
- `Review` gains `pub positions: HashMap<NodeId, usize>`: where each element's start tag begins in the text it was reviewed against.
- `add_contrast(issues, &positions, items)`.
- `SourceIndex` keeps its `SourceMap`.
- `Document::review_indexed(&self, ix: &SourceIndex) -> Review` reviews with an existing index.
- `Hint::Tolerated` and key `lint.misplaced_tolerated`.

- [ ] **Step 1: pruebas que fallan:**
  - `contrast_follows_the_reviewed_text_when_dirty` (shell): lengthen an `<h1>` by 500 characters; the contrast of the `<p>` after a stray `</div>` sorts after it.
  - `review_with_the_code_index_reads_the_page_once` (shell): with `code_text` current, the review reuses `page.span_index` and does not build another. Count it with a test counter in `source.rs` (`#[cfg(test)]`).
  - `tolerated_tags_say_the_browser_accepts_them` (tagcheck): `<table><input type=hidden>…`, `</head><link …><body>`, `</body><script>`.
  - Doc-comment fixes need no test.
- [ ] **Step 2:** run → fails.
- [ ] **Step 3: implement.**
  - `review_page` uses the code-view index (`source_index()`, cached by version and length) when the page is dirty, refreshing `code_text` first if it is stale.
  - The fix ends up reading the page only once, in the index that the code view needs anyway.
- [ ] **Step 4:** `cargo test --workspace` → passes; clippy clean. Measure a fix at 800 KB on a dirty page (release, throwaway program): no more than `review(None)` plus one index read.
- [ ] **Step 5: commit** `Revisión: el contraste sigue el texto revisado, un arreglo no lee dos veces la página y lo que el navegador acepta se dice así`.

### Task 6: menores de codificación (4 y 5)

**Files:** Modify `crates/temiktli-shell/src/encoding.rs`, and `saving.rs` or `main.rs` (wherever the conversion lives).

- [ ] **Step 1: pruebas que fallan:**
  - `meta_inside_script_style_or_server_code_is_not_a_declaration`: `<script>"<meta charset=x>"</script>`, `<% '<meta charset=x>' %>`, `<?php echo '<meta charset=x>'; ?>`, `<textarea>`. A `<meta>` in `<noscript>` still counts.
  - `converting_with_a_full_reformat_says_so`: converting a page whose edits force a full reformat leaves the same notice as saving does.
- [ ] **Step 2:** run → fails.
- [ ] **Step 3: implement.**
- [ ] **Step 4:** `cargo test --workspace` → passes.
- [ ] **Step 5: commit** `codificación: un <meta> dentro de código no es una declaración, y convertir avisa del reformateo`.

### Task 7: e2e, tiempos y documentos

**Files:** Modify `scripts/e2e/paridad.js`, `scripts/e2e/README.md`, `README.md`, `README.es.md`, and `docs/fusion-paridad.md`.

- [ ] **Step 1: e2e.** New scenario `formatear`:
  - Indentar on a compressed `.css` tab, then Deshacer;
  - Reducir on a `.json`;
  - a broken `.json`: the bar says the line;
  - a `.js` tab: the two entries are disabled;
  - a page with a compressed `<style>` inside `<!-- -->`: Indentar leaves it ordered and keeps the wrapper.
- [ ] **Step 2: run** `formatear`. Then run every scenario except `diálogos`, in three simultaneous batches (`E2E_PORT`). Expected: everything passes.
- [ ] **Step 3: timings** (release, outside the repo):
  - a 1 MB sheet;
  - `indent_html` on 50/200/800 KB pages before and after: no more than 10 % slower;
  - the fix from Task 5.
- [ ] **Step 4: documents.**
  - Parity doc: the "Formatear fuente" row, the Fase 24 tracking rows and the timings; remove the minors listed as pending in the Fase 22 paragraph.
  - Both READMEs.
  - The e2e README: the new scenario.
- [ ] **Step 5: commit** `e2e y docs: formatear CSS y JSON`.
