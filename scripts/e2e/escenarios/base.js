// Páginas con `<base>`: lo que se inserta, lo que sugiere Propiedades, la fila de enlazados y las reglas
// de estilo cuentan desde donde dice ella, no desde la carpeta de la página.
const fs = require('fs');
const path = require('path');

module.exports = {
  nombre: 'base',
  async run(site, { APP, close, codeText, launch, ok, until }) {
    console.log('\n● Páginas con <base> (p/base.html)');
    const w = (rel, text) => { fs.mkdirSync(path.dirname(path.join(site, rel)), { recursive: true }); fs.writeFileSync(path.join(site, rel), text); };
    w('t/css/b.css', '.b { color: rgb(1, 2, 3); }\n');
    w('js/s.js', '// s\n');
    w('media/v.mp4', '');
    w('p/base.html', '<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>B</title>\n<base href="/">\n<link rel="stylesheet" href="t/css/b.css">\n</head>\n<body>\n<p class="b">Hola</p>\n</body>\n</html>\n');
    // Donde está publicado el sitio, que aquí no es ninguna carpeta.
    for (const [name, href] of [['pub', '/misitio/'], ['dominio', 'https://www.misitio.example/']]) {
      w(`p/${name}.html`, `<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>B</title>\n<base href="${href}">\n<link rel="stylesheet" href="t/css/b.css">\n</head>\n<body>\n<p class="${name}">Hola</p>\n</body>\n</html>\n`);
    }
    // Desde una página de la raíz, para que el sitio sea la carpeta entera.
    const s = await launch(APP, path.join(site, 'about.html'), site);
    const post = (msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
    const has = (part) => until(async () => (await codeText(s)).includes(part), 4000);
    const found = async (attr) => ((await codeText(s)).match(new RegExp(attr + '="[^"]*"', 'g')) || []).join(' ');
    try {
      await until(() => s.canvas.$('a'));
      await post({ type: 'OpenPath', path: 'p/base.html' });
      await until(() => s.canvas.$('p.b'));
      const linked = () => s.toolbar.$$eval('#linkedfiles button', (bs) => bs.map((b) => b.textContent + (b.classList.contains('missing') ? '!' : '')).join());
      ok('la hoja enlazada desde la <base> sale como existente', await until(async () => (await linked()) === 't/css/b.css', 4000), await linked());

      await s.canvas.click('p.b');
      await post({ type: 'InsertImage', path: 'img/a.png' });
      ok('insertar una imagen la escribe desde la <base>', await has('src="img/a.png"'), await found('src'));
      ok('…y se ve en el lienzo', await until(() => s.canvas.evaluate(() => { const i = document.querySelector('img'); return !!i && i.naturalWidth > 0; }), 4000));
      const list = () => s.panel.$$eval('#dl-image option', (os) => os.map((o) => o.value).join());
      ok('Propiedades sugiere las rutas desde la <base>', await until(async () => (await list()).split(',').includes('img/a.png'), 4000), await list());
      await post({ type: 'InsertMedia', path: 'media/v.mp4' });
      ok('…un vídeo, igual', await has('src="media/v.mp4"'), await found('src'));
      await post({ type: 'AddScript', path: 'js/s.js' });
      ok('…un script, igual', await has('src="js/s.js"'), await found('src'));
      await post({ type: 'LinkCss', path: 'css/main.css' });
      ok('…y una hoja de estilo', await has('href="css/main.css"'), await found('href'));
      ok('la fila de enlazados los encuentra todos', await until(async () => (await linked()) === 't/css/b.css,css/main.css,js/s.js', 4000), await linked());
      await s.toolbar.click('#linkedfiles button:has-text("t/css/b.css")', { force: true });
      ok('…y abre el archivo que es', await until(async () => (await codeText(s)).startsWith('.b {'), 4000));
      for (const name of ['pub', 'dominio']) {
        await post({ type: 'OpenPath', path: `p/${name}.html` });
        await until(() => s.canvas.$(`p.${name}`));
        ok(`${name}: la hoja del sitio sale como existente`, await until(async () => (await linked()) === 't/css/b.css', 4000), await linked());
        await s.canvas.click(`p.${name}`);
        await post({ type: 'InsertImage', path: 'img/a.png' });
        ok('…y la imagen se escribe para el sitio publicado', await has('src="img/a.png"'), await found('src'));
      }
    } finally { await close(s); }
  },
};
