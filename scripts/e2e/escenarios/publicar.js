// La ventana «Publicar» contra un «servidor» que es una carpeta (`TEMIKTLI_REMOTE_DIR`, solo en
// compilaciones de depuración): comparar, sincronizar lo marcado, conflictos y borrados sin marcar,
// las preguntas, lo que cambia a mitad y las pestañas abiertas.
const fs = require('fs');
const path = require('path');

module.exports = {
  nombre: 'publicar',
  async run(site, { APP, WORK, answerDialog, close, codeCaret, launch, ok, openMenu, sleep, toolPage, until }) {
    console.log('\n● Publicar');
    const remote = path.join(WORK, 'remoto');
    fs.rmSync(remote, { recursive: true, force: true });
    fs.mkdirSync(path.join(remote, 'img'), { recursive: true });
    const put = (root, rel, text) => { fs.mkdirSync(path.dirname(path.join(root, rel)), { recursive: true }); fs.writeFileSync(path.join(root, rel), text); };
    const read = (root, rel) => { try { return fs.readFileSync(path.join(root, rel), 'utf8'); } catch (_) { return null; } };
    put(site, 'distinto.txt', 'aquí');
    put(remote, 'distinto.txt', 'en el servidor, otra cosa');
    put(remote, 'del-servidor.txt', 'bajado');
    put(remote, 'sobra.txt', 'sobra allí');
    put(site, 'nodo/node_modules/x.js', 'no se sube');

    process.env.TEMIKTLI_REMOTE_DIR = remote;
    let s;
    try {
      s = await launch(APP, path.join(site, 'normal.html'), site);
    } finally { delete process.env.TEMIKTLI_REMOTE_DIR; }
    try {
      await sleep(500);
      await openMenu(s, 'file');
      await s.popup.click('#m-file [data-tool="remote"]');
      const page = await until(() => toolPage(s, 'remote'));
      const errors = [];
      page.on('pageerror', (e) => errors.push(e.message));
      const row = (rel) => `tr[data-path="${rel}"]`;
      const box = (rel) => `${row(rel)} input[type="checkbox"]`;
      const has = (rel) => page.$(row(rel)).then((x) => !!x);
      const report = () => page.textContent('#report');
      const compare = async () => {
        const before = await page.getAttribute('body', 'data-plan');
        await page.click('#compare');
        return until(async () => {
          const now = await page.getAttribute('body', 'data-plan');
          return !!now && now !== before && !(await page.isVisible('#cancel'));
        }, 15000);
      };

      ok('publicar: sin comparar no hay nada que sincronizar', await until(async () => page.isDisabled('#sync')));
      ok('publicar: compara', await compare(), await page.textContent('#note'));
      ok('publicar: lo nuevo de aquí viene marcado para subir', await page.isChecked(box('normal.html')));
      ok('publicar: lo que solo está en el servidor, para bajar', await page.isChecked(box('del-servidor.txt')));
      ok('publicar: un conflicto no se marca solo', !(await page.isChecked(box('distinto.txt'))) && await page.isDisabled(box('distinto.txt')));
      ok('publicar: node_modules no sale', !(await has('nodo/node_modules/x.js')));

      await page.click(`${row('distinto.txt')} button`);
      const diff = await until(() => toolPage(s, 'diff'), 10000);
      ok('publicar: «Ver diferencias» abre Comparar', diff && await until(async () => /Diferencias: 1\./.test(await diff.textContent('#summary'))));
      await diff.keyboard.press('Escape').catch(() => {});

      // Sobra allí: borrar, siempre aparte y preguntando.
      await page.uncheck(box('del-servidor.txt'));
      await page.selectOption(`${row('sobra.txt')} select`, 'del_remote');
      ok('publicar: elegir borrar no marca la fila', !(await page.isChecked(box('sobra.txt'))));
      await page.check(box('sobra.txt'));
      let answer = answerDialog(s.app.pid, { button: '2' });
      await page.click('#sync');
      await answer;
      await sleep(600);
      ok('publicar: sin aceptar no se hace nada', fs.existsSync(path.join(remote, 'sobra.txt')) && !fs.existsSync(path.join(remote, 'normal.html')));

      // Algo cambia en el servidor después de comparar: no se pisa.
      put(remote, 'normal.html', 'lo subió otra persona');
      answer = answerDialog(s.app.pid, { button: '1' });
      await page.click('#sync');
      const said = await answer;
      ok('publicar: al terminar hay resumen', await until(async () => /Publicar: hechos/.test(await report()), 15000), said);
      ok('publicar: borrado el elegido', !fs.existsSync(path.join(remote, 'sobra.txt')));
      ok('publicar: lo que cambió no se pisa y se dice',
        read(remote, 'normal.html') === 'lo subió otra persona' && /normal\.html — Cambió en el servidor/.test(await report()), await report());
      ok('publicar: lo demás se sube', read(remote, 'css/main.css') === read(site, 'css/main.css'));
      ok('publicar: lo desmarcado no se baja', !fs.existsSync(path.join(site, 'del-servidor.txt')));

      ok('publicar: sin avisos, no hay lista de avisos', !(await page.$('#report_notes')));

      // Segunda vuelta: bajar sobre la pestaña abierta.
      await compare();
      await page.selectOption(`${row('normal.html')} select`, 'down');
      put(remote, 'normal.html', '<!DOCTYPE html>\n<html><head><title>t</title></head><body><h1>Del servidor</h1></body></html>\n');
      await compare();
      await page.selectOption(`${row('normal.html')} select`, 'down');
      await page.click('#sync');
      ok('publicar: baja', await until(async () => (read(site, 'normal.html') || '').includes('Del servidor'), 15000), await report());
      ok('publicar: y la pestaña sin cambios se recarga',
        await until(async () => (await s.code.inputValue('#src')).includes('Del servidor')));

      // Con cambios sin guardar: al subir se avisa; al bajar no se pisa.
      await s.code.focus('#src');
      await codeCaret(s, 'Del servidor');
      await s.code.keyboard.type('sin guardar ');
      await sleep(500);
      put(remote, 'normal.html', read(site, 'normal.html') + '<!-- otra -->\n');
      await compare();
      await page.selectOption(`${row('normal.html')} select`, 'down');
      for (const rel of ['distinto.txt']) await page.selectOption(`${row(rel)} select`, 'up');
      const before = read(site, 'normal.html');
      put(remote, '.sin-permisos', '');
      await page.click('#sync');
      ok('publicar: no pisa una pestaña con cambios', await until(async () => /normal\.html — Está abierto con cambios/.test(await report()), 15000), await report());
      ok('publicar: el archivo y la pestaña siguen igual',
        read(site, 'normal.html') === before && (await s.code.inputValue('#src')).includes('sin guardar'));
      ok('publicar: el conflicto elegido se sube', read(remote, 'distinto.txt') === 'aquí');
      ok('publicar: y se avisa de que no conserva los permisos',
        /distinto\.txt — El servidor no deja conservar los permisos.*755/.test(await page.textContent('#report_notes').catch(() => '')), await report());
      fs.rmSync(path.join(remote, '.sin-permisos'));

      await compare();
      await page.selectOption(`${row('normal.html')} select`, 'up');
      answer = answerDialog(s.app.pid, { button: '2' });
      await page.click('#sync');
      await answer;
      await sleep(600);
      ok('publicar: avisa antes de subir con cambios sin guardar', (read(remote, 'normal.html') || '').includes('otra'));

      await page.check('#templates');
      ok('publicar: cambiar las exclusiones descarta el plan', await until(async () => page.isDisabled('#sync') && /vuelve a comparar/.test(await page.textContent('#note'))));
      await compare();
      ok('publicar: sin las plantillas', !(await has('Templates/base.dwt')));

      put(remote, '.sin-acceso', '');
      await page.click('#compare');
      ok('publicar: sin acceso, lo explica y ofrece Conexiones',
        await until(async () => /usuario o la contraseña/.test(await page.textContent('#note')) && await page.isVisible('#fix')));
      await page.click('#fix');
      ok('publicar: el botón abre Conexiones', !!(await until(() => toolPage(s, 'connections'))));

      const shots = path.join(WORK, 'publicar');
      fs.mkdirSync(shots, { recursive: true });
      fs.rmSync(path.join(remote, '.sin-acceso'));
      await compare();
      for (const scheme of ['light', 'dark']) {
        await page.emulateMedia({ colorScheme: scheme });
        await sleep(300);
        await page.screenshot({ path: path.join(shots, scheme + '.png') });
      }
      ok('publicar: sin errores en la página', errors.length === 0, errors.join(' | '));
    } finally { await close(s); }
  },
};
