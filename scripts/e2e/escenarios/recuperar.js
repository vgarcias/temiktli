// Recuperar el trabajo (F03): se mata el proceso con cambios sin guardar y al volver se recuperan.
const fs = require('fs');
const path = require('path');
const { spawn } = require('child_process');

const latin1 = (text) => Buffer.from(text, 'latin1');
const LATIN = '<!DOCTYPE html>\r\n<html lang="es">\r\n<head>\r\n<meta charset="windows-1252">\r\n<title>Eñe</title>\r\n</head>\r\n<body>\r\n<p id="p">año</p>\r\n</body>\r\n</html>\r\n';

module.exports = {
  nombre: 'recuperar',
  async run(site, { APP, APP_DIR, answerDialog, close, codeText, codeTabs, launch, ok, sleep, until }) {
    console.log('\n● Recuperar el trabajo');
    const recovery = path.join(APP_DIR, 'data', 'recovery');
    const copies = () => fs.existsSync(recovery)
      ? fs.readdirSync(recovery).flatMap((d) => fs.readdirSync(path.join(recovery, d)).filter((f) => f.endsWith('.json'))
        .map((f) => JSON.parse(fs.readFileSync(path.join(recovery, d, f), 'utf8'))))
      : [];
    const read = (rel) => fs.readFileSync(path.join(site, rel));
    const write = (rel, bytes) => fs.writeFileSync(path.join(site, rel), bytes);
    write('lat.html', latin1(LATIN));
    const original = Object.fromEntries(['normal.html', 'lat.html', 'css/main.css'].map((f) => [f, read(f)]));

    const post = (s, msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
    const names = async (s) => (await codeTabs(s)).map((t) => t.replace(/[●×]/g, ''));
    const dirty = async (s) => (await codeTabs(s)).filter((t) => t.includes('●')).map((t) => t.replace(/[●×]/g, ''));
    const listShown = (s) => s.popup.evaluate(() => !document.getElementById('m-recovery').hidden);
    const rows = (s) => s.popup.$$eval('#recovery-list .recovery-row', (r) => r.map((x) => x.innerText.replace(/\s+/g, ' ')));
    // Escribe al final de la vista de código, con el teclado de esa página (no el del sistema).
    const typeAt = async (s, needle, text) => {
      await s.code.focus('#src');
      await s.code.evaluate((n) => { const ta = document.getElementById('src'); const at = ta.value.indexOf(n) + n.length; ta.setSelectionRange(at, at); }, needle);
      await s.code.keyboard.type(text);
    };
    const openPath = async (s, file, marker) => {
      await post(s, { type: 'OpenPath', path: file });
      await until(async () => (await codeText(s)).includes(marker));
    };
    const kill = async (s) => { await s.browser.close().catch(() => {}); s.app.kill(); s.closeErr(); await sleep(1200); };
    // La salida normal: se cierra la ventana de este proceso (por su PID) y se descarta lo pendiente.
    const quit = async (s) => {
      const gone = new Promise((r) => s.app.once('exit', r));
      spawn('powershell.exe', ['-NoProfile', '-Command', `(Get-Process -Id ${s.app.pid}).CloseMainWindow() | Out-Null`], { stdio: 'ignore' });
      await answerDialog(s.app.pid, { button: '7' });
      await Promise.race([gone, sleep(8000)]);
      await s.browser.close().catch(() => {});
      s.closeErr();
    };

    let s = await launch(APP, path.join(site, 'normal.html'), site);
    try {
      ok('sin nada que recuperar no sale la lista', !(await listShown(s)));
      await until(async () => (await codeText(s)).includes('Contenido propio'));
      await typeAt(s, 'Contenido propio', ' tecleado');
      await post(s, { type: 'OpenCss', path: 'css/main.css' });
      await until(async () => (await codeText(s)).startsWith('.titulo'));
      await typeAt(s, '#336699; }', '\n.nueva { color: red; }');
      await post(s, { type: 'NewDocument', layout: 'basic' });
      await until(async () => (await names(s)).length === 3);
      await until(async () => (await codeText(s)).includes('<body>'));
      await typeAt(s, '<body>', '\n<p>sin nombre</p>');
      await sleep(1200);
      // Una página sin nombre no tiene sitio: se vuelve a normal.html para abrir lat.html.
      await s.toolbar.click('#tabs .tab:has-text("normal.html")');
      await until(async () => (await codeText(s)).includes('Contenido propio'));
      await openPath(s, 'lat.html', '<p id="p">');
      // En el lienzo y sin salir del párrafo: aún no es un cambio de la página.
      await until(() => s.canvas.$('#p'));
      await s.canvas.dblclick('#p');
      await s.canvas.keyboard.press('Control+a');
      await s.canvas.keyboard.type('pingüino ñandú');
      await sleep(5000);
      const kept = copies();
      ok('a los 5 s hay copia de las cuatro pestañas', kept.length === 4, kept.map((c) => c.name).join());
      ok('…el archivo no se escribe', Object.entries(original).every(([f, b]) => read(f).equals(b)));
    } finally { await kill(s); }

    // Otro programa cambia la hoja después.
    write('css/main.css', '.titulo { color: #000; }\n');
    original['css/main.css'] = read('css/main.css');

    s = await launch(APP, null, site);
    try {
      ok('al volver sale la lista', await until(() => listShown(s), 8000));
      const list = await rows(s);
      ok('…con los cuatro nombres y su hora', list.length === 4 && ['normal.html', 'main.css', 'lat.html'].every((n) => list.some((r) => r.includes(n))) && list.every((r) => /\d{1,2}:\d{2}/.test(r)), list.join(' | '));
      await s.popup.keyboard.press('Escape');
      await sleep(2500);
      ok('cerrar la lista sin decidir conserva las copias', copies().length === 4 && !(await listShown(s)));
    } finally { await kill(s); }

    s = await launch(APP, null, site);
    try {
      ok('…y la próxima vez vuelve a salir', await until(() => listShown(s), 8000));
      await s.popup.click('#recovery-restore');
      await until(async () => (await dirty(s)).length === 4);
      ok('recuperar deja las cuatro pestañas con cambios sin guardar', (await dirty(s)).length === 4, (await codeTabs(s)).join());
      const status = await s.toolbar.textContent('#status');
      ok('…y dice que la hoja cambió después', status.includes('main.css'), status);
      ok('…sin escribir en ningún archivo', Object.entries(original).every(([f, b]) => read(f).equals(b)));
      const show = async (name, marker) => {
        await s.toolbar.click(`#tabs .tab:has-text("${name}")`);
        return !!(await until(async () => (await codeText(s)).includes(marker), 4000));
      };
      ok('vuelve lo tecleado en la página', await show('normal.html', 'Contenido propio tecleado'));
      ok('…y en la hoja', await show('main.css', '.nueva { color: red; }'));
      ok('…y en la página sin nombre', await show('1', '<p>sin nombre</p>'));
      ok('…y lo escrito en el lienzo sin salir del párrafo, en windows-1252', await show('lat.html', 'pingüino ñandú'), await codeText(s));
      await post(s, { type: 'Save' });
      const wanted = latin1(LATIN.replace('año', 'pingüino ñandú'));
      ok('guardada, la página sigue en windows-1252 con sus fines de línea', await until(() => read('lat.html').equals(wanted), 5000), read('lat.html').toString('latin1'));
      await sleep(2500);
      ok('lo guardado se quita de las copias', copies().every((c) => c.name !== 'lat.html') && copies().length === 3, copies().map((c) => c.name).join());
      await quit(s);
      ok('una salida normal borra lo suyo', copies().length === 0, copies().map((c) => c.name).join());
    } finally { s.app.kill(); await sleep(800); }

    // Dos abiertos a la vez no se ofrecen lo del otro; descartar pide confirmación.
    s = await launch(APP, path.join(site, 'normal.html'), site);
    try {
      await until(async () => (await codeText(s)).includes('Contenido propio'));
      await typeAt(s, 'Contenido propio', ' otra vez');
      await sleep(4000);
    } finally { await kill(s); }
    s = await launch(APP, null, site);
    try {
      ok('lista tras el segundo corte', await until(() => listShown(s), 8000));
      await s.popup.click('#recovery-discard');
      await sleep(600);
      ok('descartar pide una segunda pulsación', copies().length === 1 && await listShown(s));
      await s.popup.click('#recovery-discard');
      ok('…y entonces borra las copias', await until(() => copies().length === 0, 4000), String(copies().length));
    } finally { await close(s); }
  },
};
