// Compilar Sass y Less: al guardar y desde Archivo, sin pisar un CSS escrito a mano. `lessc` es uno
// de mentira (devuelve lo que le llega), en una carpeta temporal puesta delante en el PATH.
const fs = require('fs');
const os = require('os');
const path = require('path');

module.exports = {
  nombre: 'sass',
  async run(site, { APP, answerDialog, close, codeTabs, codeText, launch, ok, openMenu, sleep, until }) {
    console.log('\n● Compilar Sass y Less');
    const bin = fs.mkdtempSync(path.join(os.tmpdir(), 'temiktli-lessc-'));
    if (process.platform === 'win32') fs.writeFileSync(path.join(bin, 'lessc.cmd'), '@findstr "^"\r\n');
    else fs.writeFileSync(path.join(bin, 'lessc'), '#!/bin/sh\ncat\n', { mode: 0o755 });
    const w = (rel, data) => { const p = path.join(site, rel); fs.mkdirSync(path.dirname(p), { recursive: true }); fs.writeFileSync(p, data); };
    const r = (rel) => { try { return fs.readFileSync(path.join(site, rel), 'utf8'); } catch (_) { return null; } };
    const HAND = '/* escrito a mano */\n';
    const PART = '.a {\n  color: red;\n}\n';
    w('estilos/a.scss', "@import 'medio';\n");
    w('estilos/_medio.scss', "@import 'p';\n");
    w('estilos/_p.scss', PART);
    w('estilos/a.css', HAND);
    w('estilos/bucle.scss', '@while true {}\n');
    w('estilos/hondo.scss', '@function f($n) { @return f($n + 1); }\n.a { b: f(0); }\n');
    w('estilos/l.less', '.l { a: b; }\n');
    w('estilos/fuera.scss', "@import '../../fuera';\n");
    fs.writeFileSync(path.join(site, '..', 'fuera.scss'), '.secreto { a: b }\n');

    const oldPath = process.env.PATH;
    process.env.PATH = bin + path.delimiter + oldPath;
    let s;
    try { s = await launch(APP, path.join(site, 'index.html'), site); } finally { process.env.PATH = oldPath; }
    const status = () => s.toolbar.textContent('#status');
    const says = (re, ms = 8000) => until(async () => re.test(await status()), ms);
    const post = (msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
    const openTab = async (rel) => {
      await post({ type: 'OpenCss', path: rel });
      const name = rel.split('/').pop();
      await until(async () => (await s.toolbar.$eval('#tabs .tab.active', (t) => t.textContent)).includes(name), 4000);
      await until(async () => (await codeText(s)) === r(rel), 3000);
    };
    // Sustituye todo el texto de la pestaña y la guarda.
    const write = async (text) => {
      await s.code.evaluate((t) => {
        const ta = document.getElementById('src');
        ta.focus();
        ta.setSelectionRange(0, ta.value.length);
        document.execCommand('insertText', false, t);
      }, text);
      await sleep(400);
    };
    const save = () => s.code.keyboard.press('Control+s');
    const compile = async () => { await sleep(600); await openMenu(s, 'file'); await s.popup.click('#m-file [data-compile]', { timeout: 5000 }); };
    try {
      await until(() => s.canvas.$('h1'));

      // Apagada de serie: guardar no compila.
      await openTab('estilos/_p.scss');
      await write(PART + '\n');
      await save();
      await sleep(2000);
      ok('de serie, guardar no compila', r('estilos/a.css') === HAND);

      await post({ type: 'OpenPreferences' });
      const prefs = await until(async () => {
        for (const p of s.browser.contexts().flatMap((c) => c.pages())) {
          if (await p.evaluate(() => !!document.getElementById('p-compile_on_save')).catch(() => false)) return p;
        }
        return null;
      }, 8000);
      await until(() => prefs.evaluate(() => !document.getElementById('p-compile_on_save').checked));
      await prefs.evaluate(() => { const i = document.getElementById('p-compile_on_save'); i.checked = true; i.dispatchEvent(new Event('change', { bubbles: true })); });
      await sleep(800);
      await post({ type: 'ClosePreferences' });
      await sleep(500);

      // Un parcial (a través de otro) rehace la hoja que lo usa, preguntando por el CSS a mano.
      let asked = answerDialog(s.app.pid, { button: '7' });
      await write(PART);
      await save();
      let got = await asked;
      ok('un CSS escrito a mano no se pisa sin preguntar', /^OK .*CSS/.test(got), got);
      ok('…y con «No» queda igual', (await says(/se deja como estaba/)) && r('estilos/a.css') === HAND, await status());

      asked = answerDialog(s.app.pid, { button: '6' });
      await write(PART + '\n');
      await save();
      got = await asked;
      ok('con «Sí» se compila', await until(() => r('estilos/a.css') === PART, 5000), got + ' ' + JSON.stringify(r('estilos/a.css')));
      const data = path.join(path.dirname(APP), 'data');
      const copies = (dir) => (fs.existsSync(dir) ? fs.readdirSync(dir, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? copies(path.join(dir, e.name)) : [path.join(dir, e.name)])) : []);
      ok('…y antes se conservó el original', copies(path.join(data, 'backups')).some((f) => fs.readFileSync(f, 'utf8') === HAND), data);

      // Lo que escribió Temiktli se rehace sin preguntar, y la pestaña abierta se recarga.
      await openTab('estilos/a.css');
      await openTab('estilos/_p.scss');
      const BLUE = PART.replace('red', 'blue');
      await write(BLUE);
      await save();
      ok('el CSS propio se rehace sin preguntar', (await until(() => r('estilos/a.css') === BLUE, 8000)) && (await says(/Compilado: estilos\/a\.css/)), await status());
      await openTab('estilos/a.css');
      ok('…y su pestaña se recargó', await until(async () => (await codeText(s)) === BLUE, 3000), await codeText(s));

      // Con cambios sin guardar en la pestaña del CSS, no se toca.
      await write('/* a medias */\n');
      await openTab('estilos/_p.scss').catch(() => {});
      await write(PART);
      await save();
      ok('un CSS abierto con cambios no se pisa', (await says(/sin guardar/)) && r('estilos/a.css') === BLUE, await status());
      await s.toolbar.click('#tabs .tab:has-text("a.css")');
      ok('…y conserva lo escrito', await until(async () => (await codeText(s)) === '/* a medias */\n', 3000), await codeText(s));
      await write(BLUE);

      // Un error dice archivo y línea y deja el CSS anterior.
      await openTab('estilos/_p.scss');
      await write('.a {\n  color: $no;\n}\n');
      await save();
      ok('un error dice archivo y línea', await says(/estilos\/_p\.scss:2/), await status());
      ok('…y deja el CSS anterior', r('estilos/a.css') === BLUE);

      // Desde el menú, con lo que no acaba, se desborda o sale del sitio.
      await openTab('estilos/fuera.scss');
      await compile();
      ok('no se lee fuera del sitio', (await says(/fuera del sitio/)) && r('estilos/fuera.css') === null, await status());
      await openTab('estilos/hondo.scss');
      await compile();
      ok('una recursión sin fin no tumba el editor', (await says(/hondo\.scss: la compilación/, 25000)) && r('estilos/hondo.css') === null, await status());
      await openTab('estilos/bucle.scss');
      await compile();
      await sleep(1000);
      await openTab('estilos/l.less');
      ok('mientras compila, la ventana responde', (await codeTabs(s)).some((x) => x.includes('l.less')));
      ok('un @while sin fin se detiene', (await says(/bucle\.scss: la compilación tardaba demasiado/, 30000)) && r('estilos/bucle.css') === null, await status());

      // Less, con el lessc del PATH (el de mentira).
      await compile();
      ok('Less se compila con lessc', await until(() => (r('estilos/l.css') || '').replace(/\r/g, '').trim() === '.l { a: b; }', 8000), JSON.stringify(r('estilos/l.css')) + ' ' + (await status()));
    } finally { await close(s); }
  },
};
