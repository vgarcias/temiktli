// De Conexiones a Publicar contra un SFTP de verdad (el de las pruebas de Rust): crear la conexión,
// aceptar la huella, comparar, sincronizar y volver a comparar sin diferencias.
const fs = require('fs');
const path = require('path');
const { sftp, PASSWORD } = require('./conexiones.js');

const PORT = 9623;

module.exports = {
  nombre: 'publicar-sftp',
  async run(site, { APP, WORK, close, launch, ok, openMenu, sleep, toolPage, until }) {
    console.log('\n● Publicar por SFTP');
    const root = path.join(WORK, 'publicar-sftp-servidor');
    const web = path.join(root, 'web');
    fs.rmSync(root, { recursive: true, force: true });
    fs.mkdirSync(web, { recursive: true });
    fs.writeFileSync(path.join(web, 'del-servidor.txt'), 'bajado por SFTP');
    fs.writeFileSync(path.join(web, '.normal.html.temiktli-1a2b.tmp'), 'subida cortada');
    const server = sftp(root, false, PORT);
    let s;
    try {
      await server.fingerprint();
      s = await launch(APP, path.join(site, 'normal.html'), site);
      await sleep(500);
      await openMenu(s, 'file');
      await s.popup.click('#m-file [data-tool="connections"]');
      const conn = await until(() => toolPage(s, 'connections'));
      await conn.click('#new');
      for (const [id, value] of [['name', 'Pruebas'], ['host', '127.0.0.1'], ['port', String(PORT)], ['user', 'ana'], ['secret', PASSWORD], ['remote_dir', 'web']]) {
        await conn.fill('#' + id, value);
      }
      await conn.click('#test');
      await until(() => conn.isVisible('#accept'), 30000);
      await conn.click('#accept');
      ok('publicar-sftp: la conexión entra', await until(async () => /Conexión correcta/.test(await conn.textContent('#notice')), 30000), await conn.textContent('#notice'));

      await openMenu(s, 'file');
      await s.popup.click('#m-file [data-tool="remote"]');
      const page = await until(() => toolPage(s, 'remote'));
      const compare = async () => {
        const before = await page.getAttribute('body', 'data-plan');
        await page.click('#compare');
        return until(async () => {
          const now = await page.getAttribute('body', 'data-plan');
          return !!now && now !== before && !(await page.isVisible('#cancel'));
        }, 30000);
      };
      const row = (rel) => page.$(`tr[data-path="${rel}"]`);
      ok('publicar-sftp: compara', await compare(), await page.textContent('#note'));
      ok('publicar-sftp: lo que dejó una subida cortada no sale', !(await row('.normal.html.temiktli-1a2b.tmp')) && !!(await row('del-servidor.txt')));
      await page.click('#sync');
      ok('publicar-sftp: sincroniza sin fallos', await until(async () => /Publicar: hechos/.test(await page.textContent('#report')), 60000), await page.textContent('#report'));
      const same = (rel) => fs.existsSync(path.join(web, rel)) && fs.readFileSync(path.join(web, rel)).equals(fs.readFileSync(path.join(site, rel)));
      ok('publicar-sftp: lo de aquí está en el servidor, byte a byte', same('normal.html') && same('css/main.css'));
      ok('publicar-sftp: lo del servidor está aquí', same('del-servidor.txt'));
      await compare();
      ok('publicar-sftp: después no queda nada marcado', await until(() => page.isDisabled('#sync')), await page.textContent('#report'));
      const left = [];
      const walk = (dir) => { for (const e of fs.readdirSync(dir, { withFileTypes: true })) { if (e.isDirectory()) walk(path.join(dir, e.name)); else if (/temiktli-/.test(e.name)) left.push(e.name); } };
      walk(web);
      ok('publicar-sftp: no deja temporales nuevos', left.length === 1, left.join(' | '));
    } finally {
      if (s) await close(s);
      await server.stop();
    }
  },
};
