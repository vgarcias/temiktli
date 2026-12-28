// Un archivo del panel, al código: arrastrado (con los eventos de cada vista, sin ratón) y desde el menú
// contextual; dónde cae, qué escribe, con `<base>`, en una hoja, con ajuste y en una zona bloqueada.
const fs = require('fs');
const path = require('path');

module.exports = {
  nombre: 'soltar',
  async run(site, { APP, APP_DIR, close, codeCaret, codeText, launch, ok, until }) {
    console.log('\n● Un archivo del panel, al código (p/soltar.html)');
    const w = (rel, text) => { fs.mkdirSync(path.dirname(path.join(site, rel)), { recursive: true }); fs.writeFileSync(path.join(site, rel), text); };
    const page = (head, body) => `<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>S</title>\n${head}</head>\n<body>\n${body}\n</body>\n</html>\n`;
    w('p/soltar.html', page('<style>\nb { color: red }\n</style>\n', '<p class="uno">Hola mundo</p>\n<p>' + 'palabra larga '.repeat(40) + 'FIN</p>'));
    w('p/con-base.html', page('<base href="/">\n', '<p class="dos">Hola</p>'));
    w('p/de-plantilla.html', page('', '<!-- InstanceBegin template="/Templates/x.dwt" codeOutsideHTMLIsLocked="false" --><h1>Fijo</h1>\n<!-- InstanceBeginEditable name="c" --><p>Libre</p><!-- InstanceEndEditable -->\n<!-- InstanceEnd -->'));
    w('j/s.js', '// s\n');
    w('m/v.mp4', '');
    w('css/main.css', 'body { color: #333; }\n.x { background: ; }\n');
    w('about.html', page('', '<p>Quiénes</p>'));
    fs.rmSync(path.join(APP_DIR, 'data'), { recursive: true, force: true });
    const s = await launch(APP, path.join(site, 'about.html'), site);
    const post = (msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
    const SEEN = { 'p/soltar.html': 'class="uno"', 'p/con-base.html': '<base', 'p/de-plantilla.html': 'InstanceBegin ' };
    const status = () => s.toolbar.textContent('#status');
    const has = (part) => until(async () => (await codeText(s)).includes(part), 4000);
    const open = async (rel, sel) => { await post({ type: 'OpenPath', path: rel }); await until(() => s.canvas.$(sel).catch(() => null), 5000); await until(async () => (await codeText(s)).includes(SEEN[rel]), 4000); };
    // Arrastra la fila de `rel` y la suelta en el código sobre `needle` (en su carácter `offset`).
    const start = (rel) => s.panel.evaluate((p) => {
      const row = [...document.querySelectorAll('#files .f')].find((r) => r.dataset.path === p);
      if (!row || !row.draggable) return null;
      const dt = new DataTransfer();
      row.dispatchEvent(new DragEvent('dragstart', { dataTransfer: dt, bubbles: true }));
      return dt.getData('text/plain');
    }, rel);
    const end = (rel) => s.panel.evaluate((p) => [...document.querySelectorAll('#files .f')].find((r) => r.dataset.path === p).dispatchEvent(new DragEvent('dragend', { bubbles: true })), rel);
    const over = (needle, offset, types) => s.code.evaluate(([n, o, list]) => {
      const ta = document.getElementById('src'), pos = ta.value.indexOf(n) + o;
      // Dónde está ese carácter en la pantalla: el mismo sitio en la capa de colores.
      const walk = document.createTreeWalker(document.getElementById('hlc'), NodeFilter.SHOW_TEXT);
      let left = pos, node;
      while ((node = walk.nextNode()) && node.length < left) left -= node.length;
      const r = document.createRange();
      r.setStart(node, left); r.setEnd(node, left);
      const box = r.getBoundingClientRect();
      const at = { clientX: box.left + 1, clientY: box.top + box.height / 2, bubbles: true, cancelable: true };
      const out = {};
      for (const type of list) {
        const e = new DragEvent(type, Object.assign({ dataTransfer: new DataTransfer() }, at));
        ta.dispatchEvent(e);
        out[type] = e.defaultPrevented;
      }
      const m = document.getElementById('dropmark'), b = m.getBoundingClientRect();
      return Object.assign(out, { mark: !m.hidden, near: Math.abs(b.left - box.left) < 3 && Math.abs(b.top + b.height / 2 - at.clientY) < 6 });
    }, [needle, offset, types]);
    const drag = async (rel, needle, offset = 0) => {
      await start(rel);
      await until(async () => (await over(needle, offset, ['dragover'])).dragover, 2000);
      const got = await over(needle, offset, ['dragover', 'drop']);
      await end(rel);
      return got;
    };
    try {
      await until(() => s.canvas.$('p'));
      await until(() => s.panel.$('#files .f[data-path="p/soltar.html"]'), 5000);
      await open('p/soltar.html', 'p.uno');
      const before = await codeText(s);

      ok('sin arrastrar nada del panel, el código no se mete', !(await over('Hola', 0, ['dragover'])).dragover);
      ok('una carpeta no se arrastra', (await start('img')) === null);
      ok('la fila se arrastra con su ruta', (await start('img/a.png')) === 'img/a.png');
      let got = null;
      ok('una marca enseña dónde caerá', !!(await until(async () => (got = await over('mundo', 0, ['dragover'])).mark, 2000)) && got.near, JSON.stringify(got));
      await end('img/a.png');
      ok('…y se va si se suelta fuera', !!(await until(() => s.code.$eval('#dropmark', (m) => m.hidden), 2000)));

      await drag('img/a.png', 'mundo');
      ok('una imagen en el texto', await has('Hola <img src="../img/a.png" alt="a">mundo'), await codeText(s));
      ok('…y se ve en el lienzo', !!(await until(() => s.canvas.evaluate(() => { const i = document.querySelector('img'); return !!i && i.naturalWidth > 0; }), 4000)));
      ok('…y se dice', !!(await until(async () => /img\/a\.png/.test(await status()), 2000)), await status());
      await s.code.keyboard.press('Control+z');
      ok('un solo paso de deshacer', !!(await until(async () => (await codeText(s)) === before, 3000)));

      await drag('m/v.mp4', 'mundo');
      ok('un vídeo', await has('Hola <video src="../m/v.mp4" controls></video>mundo'));
      await s.code.keyboard.press('Control+z');
      await until(async () => (await codeText(s)) === before, 3000);
      await drag('about.html', '"uno"', 2);
      ok('en el valor de un atributo, la ruta', await has('class="u../about.htmlno"'));
      await s.code.keyboard.press('Control+z');
      await until(async () => (await codeText(s)) === before, 3000);
      await drag('about.html', 'class="uno"', 2);
      ok('dentro de una etiqueta, detrás de ella', await has('<p class="uno"><a href="../about.html">about</a>Hola'));
      await s.code.keyboard.press('Control+z');
      await until(async () => (await codeText(s)) === before, 3000);
      await drag('css/main.css', 'b { color');
      ok('una hoja en un <style>', await has('@import url("../css/main.css");b { color'));
      await s.code.keyboard.press('Control+z');
      await until(async () => (await codeText(s)) === before, 3000);

      // Con ajuste de línea, en una fila de más abajo.
      await s.code.evaluate(() => document.getElementById('wrap').click());
      await until(() => s.code.evaluate(() => document.body.classList.contains('wrap')), 3000);
      await drag('j/s.js', 'FIN');
      ok('con ajuste de línea, en su sitio', await has('larga <script src="../j/s.js"></script>FIN'), (await codeText(s)).slice(-160));
      await s.code.keyboard.press('Control+z');
      await until(async () => (await codeText(s)) === before, 3000);
      await s.code.evaluate(() => document.getElementById('wrap').click());

      // Menú contextual, sin sustituir lo seleccionado.
      await codeCaret(s, 'Hola mundo');
      await s.code.evaluate(() => { const ta = document.getElementById('src'), a = ta.value.indexOf('Hola'); ta.setSelectionRange(a, a + 4); });
      await s.panel.evaluate(() => { const r = document.querySelector('#files .f[data-path="css/main.css"]'); r.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 40, clientY: 40 })); });
      await s.panel.click('#ctx-insert');
      ok('Insertar en el código: detrás de lo seleccionado', await has('Hola<link rel="stylesheet" href="../css/main.css"> mundo'), await codeText(s));
      await s.panel.evaluate(() => { const r = document.querySelector('#files .f[data-path="css"]'); r.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 40, clientY: 40 })); });
      ok('…y una carpeta no lo ofrece', await s.panel.$eval('#ctx-insert', (b) => b.hidden));
      await s.panel.keyboard.press('Escape');

      // Con el código oculto y sin la página de ahora.
      await post({ type: 'SetLayout', layout: 'canvas' });
      await post({ type: 'OpenPath', path: 'p/con-base.html' });
      await until(() => s.canvas.$('p.dos').catch(() => null), 5000);
      await post({ type: 'InsertFileAtCursor', path: 'j/s.js' });
      ok('Insertar en el código con el código oculto', await has('<script src="j/s.js"></script>'), await codeText(s));
      await s.code.keyboard.press('Control+z');

      await open('p/con-base.html', 'p.dos');
      await drag('img/a.png', 'Hola');
      ok('con <base>, desde donde dice ella', await has('<img src="img/a.png" alt="a">Hola'));

      // En una hoja, desde su carpeta.
      await post({ type: 'OpenCss', path: 'css/main.css' });
      await until(async () => (await codeText(s)).startsWith('body {'), 4000);
      await drag('img/a.png', '; }\n', 0).catch(() => {});
      ok('en una hoja, url() desde su carpeta', await has('url("../img/a.png")'), await codeText(s));

      // Una parte que fija la plantilla.
      await open('p/de-plantilla.html', 'h1');
      const fixed = await codeText(s);
      await drag('img/a.png', 'Fijo');
      ok('en una parte bloqueada no se escribe, y avisa', !!(await until(async () => /plantilla/.test(await status()), 3000)) && (await codeText(s)) === fixed, await status());
      await drag('img/a.png', 'Libre');
      ok('…y en una editable sí', await has('<img src="../img/a.png" alt="a">Libre'));
    } finally { await close(s); }
  },
};
