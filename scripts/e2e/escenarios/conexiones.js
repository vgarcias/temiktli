// La ventana «Conexiones» contra un SFTP de verdad (el de las pruebas de Rust, con `cargo test`) y un
// FTPS con un certificado que no es de confianza: huella nueva y cambiada, contraseñas que no se
// escriben en ningún sitio, cambio de servidor y borrado. La app usa un almacén solo en memoria.
const fs = require('fs');
const net = require('net');
const path = require('path');
const tls = require('tls');
const { spawn } = require('child_process');

const REPO = path.join(__dirname, '..', '..', '..');
const FIXTURES = path.join(REPO, 'crates', 'temiktli-shell', 'src', 'transport', 'fixtures');
const PASSWORD = 's3creta-Ñ-de-prueba';
const SFTP_PORT = 9621;
const FTPS_PORT = 9622;

// Arranca el servidor de las pruebas y espera a que diga su huella.
function sftp(root, otherKey, port = SFTP_PORT) {
  const child = spawn('cargo', ['test', '-q', '-p', 'temiktli-shell', 'servidor_sftp_de_e2e', '--', '--ignored', '--nocapture'], {
    cwd: REPO,
    env: { ...process.env, TEMIKTLI_E2E_SFTP: `${port};${root};${otherKey ? 1 : 0}` },
  });
  let out = '';
  child.stdout.on('data', (d) => { out += d; });
  child.stderr.on('data', (d) => { out += d; });
  const done = new Promise((resolve) => child.on('exit', resolve));
  const wait = async (re) => {
    for (let i = 0; i < 1200; i++) {
      const found = out.match(re);
      if (found) return found;
      if (child.exitCode !== null) break;
      await new Promise((r) => setTimeout(r, 500));
    }
    throw new Error('el servidor de prueba no contestó: ' + out.slice(-800));
  };
  return {
    fingerprint: async () => (await wait(/LISTO (SHA256:\S+)/))[1],
    attempts: async () => { out = out.replace(/INTENTOS \d+/g, ''); child.stdin.write('\n'); return Number((await wait(/INTENTOS (\d+)/))[1]); },
    stop: async () => { child.stdin.end(); await done; },
  };
}

// Un FTPS que solo llega a negociar TLS; apunta todo lo que recibe.
function ftps() {
  const seen = [];
  const context = tls.createSecureContext({
    cert: fs.readFileSync(path.join(FIXTURES, 'servidor_tls.pem')),
    key: fs.readFileSync(path.join(FIXTURES, 'servidor_tls.key')),
  });
  const server = net.createServer((socket) => {
    socket.on('error', () => {});
    socket.write('220 listo\r\n');
    socket.once('data', (d) => {
      seen.push(String(d).trim());
      socket.write('234 sigue\r\n');
      const secure = new tls.TLSSocket(socket, { isServer: true, secureContext: context });
      secure.on('error', () => {});
      secure.on('data', (x) => seen.push(String(x).trim()));
    });
  });
  return new Promise((resolve) => server.listen(FTPS_PORT, '127.0.0.1', () => resolve({ seen, stop: () => server.close() })));
}

module.exports = {
  sftp,
  PASSWORD,
  nombre: 'conexiones',
  async run(site, { APP, APP_DIR, WORK, close, launch, ok, openMenu, sleep, toolPage, until }) {
    console.log('\n● Conexiones');
    const remote = path.join(WORK, 'conexiones-servidor');
    fs.mkdirSync(path.join(remote, 'web'), { recursive: true });
    fs.writeFileSync(path.join(remote, 'web', 'index.html'), '<p>remoto</p>');
    const config = () => fs.readFileSync(path.join(APP_DIR, 'data', 'config.json'), 'utf8');
    const connections = () => JSON.parse(config()).connections || [];
    let server = sftp(remote, false);
    const secure = await ftps();
    let s;
    try {
      const fingerprint = await server.fingerprint();
      s = await launch(APP, path.join(site, 'normal.html'), site);
      await sleep(500);
      await openMenu(s, 'file');
      await s.popup.click('#m-file [data-tool="connections"]');
      const page = await until(() => toolPage(s, 'connections'));
      const errors = [];
      page.on('pageerror', (e) => errors.push(e.message));
      const notice = () => page.textContent('#notice');
      const says = (re, ms = 30000) => until(async () => re.test(await notice()), ms);
      const keyBox = () => page.textContent('#key');

      await page.click('#new');
      await page.fill('#name', 'Mi <b>servidor</b>');
      await page.fill('#host', '127.0.0.1');
      await page.fill('#port', String(SFTP_PORT));
      await page.fill('#user', 'ana');
      await page.fill('#secret', PASSWORD);
      await page.fill('#remote_dir', 'web');
      await page.click('#test');
      ok('conexiones: la primera vez enseña la huella', await until(async () => (await keyBox()).includes(fingerprint), 30000), await keyBox());
      ok('conexiones: sin mandar nada al servidor', (await server.attempts()) === 0);
      ok('conexiones: sin guardar la huella antes de aceptarla', !connections()[0].fingerprint);
      ok('conexiones: el nombre se pinta como texto', (await page.$$('#list b')).length === 0 && (await page.textContent('#list')).includes('<b>'));
      const shots = path.join(WORK, 'conexiones');
      fs.mkdirSync(shots, { recursive: true });
      await page.screenshot({ path: path.join(shots, 'huella.png') });

      await page.click('#accept');
      ok('conexiones: aceptada, conecta', await says(/Conexión correcta/), await notice());
      ok('conexiones: guarda la huella y no la contraseña', connections()[0].fingerprint === fingerprint && !config().includes(PASSWORD), config());
      ok('conexiones: la página no recibe la contraseña', (await page.inputValue('#secret')) === '' && /dejar vacío/.test(await page.getAttribute('#secret', 'placeholder')));
      ok('conexiones: ni está en la página', !(await page.content()).includes(PASSWORD));

      await page.fill('#secret', 'mala');
      await page.click('#test');
      ok('conexiones: una contraseña mala se dice', await says(/No se pudo entrar/), await notice());
      await page.fill('#secret', PASSWORD);
      await page.click('#test');
      ok('conexiones: y la buena vuelve a entrar', await says(/Conexión correcta/), await notice());

      // El servidor cambia de clave.
      await server.stop();
      server = sftp(remote, true);
      const changed = await server.fingerprint();
      await page.click('#test');
      ok('conexiones: la huella cambiada se avisa', await until(async () => /ha cambiado/.test(await keyBox()) && (await keyBox()).includes(changed), 30000), await keyBox());
      ok('conexiones: enseña la guardada y la recibida', (await keyBox()).includes(fingerprint));
      ok('conexiones: no se manda nada', (await server.attempts()) === 0);
      for (const scheme of ['light', 'dark']) {
        await page.emulateMedia({ colorScheme: scheme });
        await sleep(300);
        await page.screenshot({ path: path.join(shots, scheme + '.png') });
      }
      await page.click('#accept');
      await sleep(500);
      ok('conexiones: sustituirla pide otra pulsación', connections()[0].fingerprint === fingerprint && /otra vez/.test(await page.textContent('#accept')));
      await page.click('#accept');
      ok('conexiones: sustituida, conecta', await says(/Conexión correcta/), await notice());
      ok('conexiones: queda la nueva', connections()[0].fingerprint === changed);

      // Cambiar de cuenta: ni la huella ni la contraseña valen.
      await page.fill('#user', 'eva');
      await page.click('#save');
      ok('conexiones: al cambiar de usuario se dice', await says(/ya no valen/), await notice());
      ok('conexiones: sin huella ni contraseña guardadas', !connections()[0].fingerprint && (await page.getAttribute('#secret', 'placeholder')) === '' && (await page.isHidden('#forget')));

      // FTPS con un certificado que nadie de confianza firma.
      await page.selectOption('#protocol', 'ftps');
      await page.fill('#port', String(FTPS_PORT));
      await page.fill('#secret', PASSWORD);
      ok('conexiones: FTPS no ofrece clave privada', await page.isHidden('#key_file'));
      await page.click('#test');
      ok('conexiones: un certificado no válido se rechaza', await says(/certificado/), await notice());
      ok('conexiones: antes de mandar usuario o contraseña', secure.seen.includes('AUTH TLS') && !secure.seen.join(' ').match(/USER|PASS/), secure.seen.join(' | '));

      await page.fill('#host', 'otro@sitio');
      await page.click('#save');
      ok('conexiones: un servidor mal escrito no se guarda', (await says(/no vale/)) && connections()[0].host === '127.0.0.1', await notice());

      await page.click('#delete');
      ok('conexiones: borrar pide otra pulsación', connections().length === 1);
      await page.click('#delete');
      ok('conexiones: y entonces borra', await until(() => connections().length === 0));

      ok('conexiones: sin errores en la página', errors.length === 0, errors.join(' | '));
      await page.focus('#new');
      await page.keyboard.press('Escape').catch(() => {});
      ok('conexiones: Esc la cierra', await until(async () => !(await toolPage(s, 'connections'))));
    } finally {
      if (s) await close(s);
      secure.stop();
      await server.stop();
    }
  },
};
