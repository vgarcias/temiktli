// Dónde cae en el código un archivo del panel y qué clase de sitio es. Lógica pura; se apoya en
// `codeOps` y `htmlComplete`. Lo que se escribe lo decide Rust (`dropfile.rs`).
'use strict';
(function (root) {
  const lib = () => (typeof module !== 'undefined' && !root.codeOps
    ? { ops: require('./codeops.js'), complete: require('./complete.js') }
    : { ops: root.codeOps, complete: root.htmlComplete });
  const inside = (text, pos, open, close) => {
    const at = text.lastIndexOf(open, pos - 1);
    return at >= 0 && at + open.length <= pos && !text.slice(at + open.length, pos).includes(close);
  };

  // `{ at, context }`: 'html' (texto de la página), 'attr' (el valor de un atributo), 'css' o 'script'
  // (solo la ruta: JavaScript, el servidor y lo demás). Dentro de una etiqueta, pero no de un valor, `at`
  // pasa detrás de ella. `mode` es el lenguaje de la pestaña.
  function place(text, pos, mode) {
    const { ops, complete } = lib();
    const here = (context, at = pos) => ({ at, context });
    if (mode === 'php' ? inside(text, pos, '<?', '?>') : mode === 'html' && inside(text, pos, '<%', '%>')) return here('script');
    const lang = mode === 'css' ? 'css' : mode === 'html' || mode === 'php' ? ops.languageAt(text, pos, 'html') : 'other';
    if (lang === 'css') {
      // Entre comillas o en un `url(` ya empezado va la ruta sola.
      const line = text.slice(text.lastIndexOf('\n', pos - 1) + 1, pos);
      const quoted = (line.replace(/\\./g, '').match(/"/g) || []).length % 2 || (line.replace(/\\./g, '').match(/'/g) || []).length % 2;
      return here(quoted || /url\(\s*[^)\s]*$/i.test(line) ? 'script' : 'css');
    }
    if (lang !== 'html') return here('script');
    const tag = ops.scan(text).tags.find((x) => x.start < pos && pos < x.end);
    if (!tag) return here('html');
    const kind = complete.analyze(text, pos).kind;
    return kind === 'quote' || kind === 'attrvalue' ? here('attr') : here('html', tag.end);
  }

  root.dropFile = { place, context: (text, pos, mode) => place(text, pos, mode).context };
  if (typeof module !== 'undefined') module.exports = root.dropFile;
})(typeof window !== 'undefined' ? window : globalThis);
