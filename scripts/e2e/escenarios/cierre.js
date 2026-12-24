// Lo que se cruza con cerrar la aplicación, bien o mal: las páginas que puso al día una plantilla, lo
// escrito y deshecho en el lienzo, y compilar lo que se guarda al salir.
const fs = require('fs');
const path = require('path');
const { spawn } = require('child_process');

module.exports = {
  nombre: 'cierre',
  async run(site, { APP, APP_DIR, answerDialog, close, codeTabs, codeText, launch, ok, sleep, until }) {
    console.log('\n● Cerrar con trabajo pendiente');
    const recovery = path.join(APP_DIR, 'data', 'recovery');
    const copies = () => (fs.existsSync(recovery)
      ? fs.readdirSync(recovery).flatMap((d) => fs.readdirSync(path.join(recovery, d)).filter((f) => f.endsWith('.json')))
      : []);
    const read = (rel) => fs.readFileSync(path.join(site, rel), 'utf8');
    const post = (s, msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
    const kill = async (s) => { await s.browser.close().catch(() => {}); s.app.kill(); s.closeErr(); await sleep(1200); };
    const listShown = (s) => s.popup.evaluate(() => !document.getElementById('m-recovery').hidden);
    const typeAfter = async (s, needle, text) => {
      await s.code.focus('#src');
      await s.code.evaluate((n) => { const ta = document.getElementById('src'); const at = ta.value.indexOf(n) + n.length; ta.setSelectionRange(at, at); }, needle);
      await s.code.keyboard.type(text);
    };

    // Una plantilla pone al día su página, que estaba cerrada; se mata el proceso.
    const before = read('index.html');
    let s = await launch(APP, path.join(site, 'Templates/base.dwt'), site);
    try {
      await until(async () => (await codeText(s)).includes('Pie común'));
      await typeAfter(s, 'Pie común', ' nuevo');
      await sleep(900);
      await s.code.keyboard.press('Control+s');
      ok('la plantilla deja index.html sin guardar', await until(async () => (await codeTabs(s)).some((t) => t.includes('index.html') && t.includes('●'))));
      await sleep(4500);
    } finally { await kill(s); }
    s = await launch(APP, null, site);
    try {
      ok('al volver sale la lista', await until(() => listShown(s), 8000));
      await s.popup.click('#recovery-restore');
      ok('se recupera la página puesta al día por la plantilla', await until(async () => (await codeTabs(s)).some((t) => t.includes('index.html') && t.includes('●')), 5000),
        await s.toolbar.textContent('#status'));
      await s.toolbar.click('#tabs .tab:has-text("index.html")');
      ok('…con el texto nuevo, sin escribir en el archivo', await until(async () => (await codeText(s)).includes('Pie común nuevo'), 4000) && read('index.html') === before);
      ok('…en una sola pestaña', (await codeTabs(s)).filter((t) => t.includes('index.html')).length === 1, (await codeTabs(s)).join());
    } finally { await close(s); }
    fs.rmSync(path.join(APP_DIR, 'data'), { recursive: true, force: true });

    // Escrito en el lienzo y devuelto a como estaba: no hay nada sin guardar.
    s = await launch(APP, path.join(site, 'orphan.html'), site);
    try {
      await until(() => s.canvas.$('p'));
      await s.canvas.dblclick('p');
      await s.canvas.keyboard.press('End');
      await s.canvas.keyboard.type('xy');
      await until(() => copies().length === 1, 6000);
      ok('lo que se está escribiendo se copia', copies().length === 1);
      await s.canvas.keyboard.press('Backspace');
      await s.canvas.keyboard.press('Backspace');
      await s.canvas.evaluate(() => document.activeElement.blur());
      ok('deshecho a mano, la copia se quita', await until(() => copies().length === 0, 5000), String(copies().length));
    } finally { await close(s); }

    // Escribiendo sin parar en el código: se copia lo escrito sin aplicarlo aún (en un archivo grande,
    // analizarlo a media escritura pararía el teclado).
    fs.writeFileSync(path.join(site, 'crlf.html'), read('orphan.html').replace(/>\s*</g, '>\r\n<'));
    for (const file of ['crlf.html', 'css/main.css']) {
      const name = file.split('/').pop();
      s = await launch(APP, path.join(site, 'crlf.html'), site);
      try {
        await until(() => s.canvas.$('p'));
        if (file !== 'crlf.html') await post(s, { type: 'OpenCss', path: file });
        await until(async () => (await codeText(s)) === read(file).replace(/\r\n/g, '\n'));
        const start = read(file).slice(0, 12);
        await typeAfter(s, start, ' ');
        const kept = () => (fs.existsSync(recovery) ? fs.readdirSync(recovery) : []).flatMap((d) => fs.readdirSync(path.join(recovery, d)).filter((f) => f.endsWith('.json')).map((f) => JSON.parse(fs.readFileSync(path.join(recovery, d, f), 'utf8'))));
        let seen = false, applied = false, copy = null;
        for (const end = Date.now() + 7000; Date.now() < end && !seen;) {
          await s.code.keyboard.type('z');
          await sleep(150);
          applied = applied || (await codeTabs(s)).some((t) => t.includes(name) && t.includes('●'));
          copy = kept().find((c) => c.name.endsWith(name) && c.text.includes('zzzz'));
          seen = !!copy;
        }
        ok(`${name}: escribiendo sin parar, se copia sin aplicarlo todavía`, seen && !applied, `copiado: ${seen}, aplicado: ${applied}`);
        ok('…con sus fines de línea', !!copy && copy.text.replace(/ z+/, '') === read(file), JSON.stringify(copy && copy.text.slice(0, 80)));
      } finally { await kill(s); }
      s = await launch(APP, null, site);
      try {
        await until(() => listShown(s), 8000);
        await s.popup.click('#recovery-restore');
        await until(async () => (await codeTabs(s)).some((t) => t.includes(name) && t.includes('●')), 5000);
        await s.toolbar.click(`#tabs .tab:has-text("${name}")`);
        ok('…y se recupera', await until(async () => (await codeText(s)).includes('zzzz'), 4000));
      } finally { await close(s); }
      fs.rmSync(path.join(APP_DIR, 'data'), { recursive: true, force: true });
    }

    // «Compilar al guardar» y guardar al salir: el CSS se escribe antes de cerrar.
    fs.writeFileSync(path.join(site, 'css/s.scss'), '.a { .b { color: red; } }\n');
    s = await launch(APP, path.join(site, 'normal.html'), site);
    const gone = new Promise((r) => s.app.once('exit', () => r(true)));
    try {
      await post(s, { type: 'SetPrefs', prefs: { compile_on_save: true } });
      await post(s, { type: 'OpenCss', path: 'css/s.scss' });
      await until(async () => (await codeText(s)).startsWith('.a {'));
      await typeAfter(s, 'color: red;', ' margin: 0;');
      await sleep(1000);
      spawn('powershell.exe', ['-NoProfile', '-Command', `(Get-Process -Id ${s.app.pid}).CloseMainWindow() | Out-Null`], { stdio: 'ignore' });
      await answerDialog(s.app.pid, { button: '6' });
      ok('guardar al salir cierra la aplicación', await Promise.race([gone, sleep(12000)]));
      const css = path.join(site, 'css/s.css');
      ok('…con el CSS ya compilado', fs.existsSync(css) && fs.readFileSync(css, 'utf8').includes('margin: 0'), fs.existsSync(css) ? 'sin el cambio' : 'no existe');
    } finally { await kill(s); }
  },
};
