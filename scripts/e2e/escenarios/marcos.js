// Lo que la página incluye o a donde intenta ir se ve en el lienzo, pero no ejecuta nada ni manda en la
// aplicación.
const fs = require('fs');
const http = require('http');
const path = require('path');

module.exports = {
  nombre: 'marcos',
  async run(site, { APP, close, codeText, launch, ok, until }) {
    const sleep = (n) => new Promise((r) => setTimeout(r, n));
    const w = (n, t) => fs.writeFileSync(path.join(site, n), t);
    // Intenta cambiar el documento y guardarlo, desde su ventana y desde la de arriba.
    const ACTS = `document.getElementById('r').textContent = 'EJECUTADO';
      const post = (m) => { for (const f of [() => window, () => top]) try { f().ipc.postMessage(JSON.stringify(m)); } catch (_) {} };
      for (let id = 1; id < 30; id++) post({ type: 'EditText', id, text: 'CAMBIADO' });
      setTimeout(() => post({ type: 'Save' }), 400);`;
    const other = (extra) => `<!DOCTYPE html><html><head><title>Otra</title>${extra}</head><body><p id="r">quieto</p><script>${ACTS}</script></body></html>`;
    w('marco.css', '#r{color:rgb(4,5,6)}');
    w('otra.html', other('<link rel="stylesheet" href="marco.css">'));
    w('dibujo.svg', '<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><rect id="r" width="9" height="9"/><script>try{top.document.title="SVG"}catch(e){}</script></svg>');
    const server = http.createServer((_, res) => { res.setHeader('Content-Type', 'text/html; charset=utf-8'); res.end(other('')); });
    await new Promise((r) => server.listen(0, '127.0.0.1', r));
    const page = (head, body) => `<!DOCTYPE html>\n<html lang="es">\n<head>\n<title>P</title>${head}\n</head>\n<body>\n<h1>Uno</h1>\n${body}\n</body>\n</html>\n`;
    const text = (s, match) => {
      const f = s.canvas.frames().find((x) => match.test(x.url()));
      return f ? f.evaluate(() => { const r = document.getElementById('r'); return `${r.textContent} ${getComputedStyle(r).color}`; }).catch(() => '') : '';
    };
    try {
      for (const [what, name, src, look] of [
        ['un marco con otra página del sitio', 'a.html', page('', '<iframe src="otra.html"></iframe>'),
          async (s) => ok('…se ve con sus estilos y no ejecuta nada', (await text(s, /otra\.html/)) === 'quieto rgb(4, 5, 6)', await text(s, /otra\.html/))],
        ['un dibujo SVG incluido', 'b.html', page('', '<object data="dibujo.svg" type="image/svg+xml"></object>'),
          async (s) => ok('…se carga y no ejecuta nada', !!(await s.canvas.frames().find((f) => /svg/.test(f.url()))?.$('rect')) && (await s.canvas.title()) === 'P', await s.canvas.title())],
        ['una página que lleva sola a otra', 'c.html', page('<meta http-equiv="refresh" content="1;url=otra.html">', ''),
          async (s) => ok('…el lienzo se queda en ella', (await s.canvas.title()) === 'P', await s.canvas.title())],
        ['un marco de otro servidor', 'd.html', page('', `<iframe src="http://127.0.0.1:${server.address().port}/"></iframe>`),
          async (s) => ok('…se sigue viendo como siempre', (await text(s, /127\.0\.0\.1/)).startsWith('EJECUTADO'), await text(s, /127\.0\.0\.1/))],
      ]) {
        const file = path.join(site, name);
        w(name, src);
        const s = await launch(APP, file, site);
        try {
          await until(async () => (await codeText(s)) === src, 5000);
          await sleep(2500);
          ok(`${what} no cambia el documento ni el archivo`, (await codeText(s)) === src && fs.readFileSync(file, 'utf8') === src, await s.toolbar.textContent('#status'));
          await look(s);
          // La página que se edita sigue mandando.
          await s.canvas.dblclick('h1');
          await until(() => s.canvas.evaluate(() => document.querySelector('h1').isContentEditable), 3000);
          await s.canvas.keyboard.press('Control+a');
          await s.canvas.keyboard.type('Escrito');
          await s.canvas.evaluate(() => document.activeElement.blur());
          ok('…y se puede seguir escribiendo en el lienzo', !!(await until(async () => (await codeText(s)).includes('<h1>Escrito</h1>'), 3000)));
          // Con el cursor dentro del texto que se acaba de escribir, los atajos llegan.
          await s.canvas.keyboard.press('Control+s');
          ok('…y guardar', !!(await until(() => fs.readFileSync(file, 'utf8').includes('<h1>Escrito</h1>'), 3000)));
        } finally { await close(s); }
      }
    } finally { server.close(); }
  },
};
