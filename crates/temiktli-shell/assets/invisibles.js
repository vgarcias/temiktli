// Los caracteres que no se ven: espacios, tabulaciones, finales de línea y los que se cuelan al copiar de
// otros programas. Da el HTML de una capa igual al texto, con cada uno en su elemento; las marcas las
// dibuja la hoja de estilos de code.html sin ocupar sitio. Lógica pura.
'use strict';
(function (root) {
  const escapeHtml = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  // Lo que acaba en dibujo, de los dos últimos caracteres. Con `^.?`: sin nada delante, algún motor
  // (V8 14.6) no encuentra los dibujos con `[…]$`.
  const PICTURE = /^.?[\p{Extended_Pictographic}\p{Emoji_Modifier}\ufe0f]$/su;

  // `skip`: los finales de línea sin marca (los de un pliegue, que ya llevan la suya).
  function html(text, skip = new Set()) {
    const re = / +|[\t\n\u00a0\u200b-\u200d\ufeff]/g;
    let out = '', from = 0, m;
    while ((m = re.exec(text))) {
      const c = m[0], at = m.index;
      let kind = { '\t': 't', '\n': 'n', '\u00a0': 'x' }[c] || (c[0] === ' ' ? 's' : 'z');
      if (c === '\n' && skip.has(at)) kind = '';
      // El que une dos dibujos en uno (👩‍💻) no sobra; y separarlos los partiría.
      if (c === '\u200d' && PICTURE.test(text.slice(Math.max(0, at - 2), at)) && /^\p{Extended_Pictographic}/u.test(text.slice(at + 1, at + 3))) kind = '';
      if (!kind) continue;
      out += escapeHtml(text.slice(from, at)) + (kind === 'n' ? '<i class="n"></i>\n' : `<i class="${kind}">${c}</i>`);
      from = at + c.length;
    }
    return out + escapeHtml(text.slice(from));
  }

  root.invisibles = { html };
  if (typeof module !== 'undefined') module.exports = root.invisibles;
})(typeof window !== 'undefined' ? window : globalThis);
