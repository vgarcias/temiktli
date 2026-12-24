// La ventana «Git»: estado, preparar, diferencias, commit, enviar, traer e integrar con un remoto en
// una carpeta, ramas y descartar. Todo en una carpeta temporal del sistema y con una configuración
// de Git propia: nunca el repositorio de Temiktli ni la configuración del usuario.
const { execFileSync } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');

module.exports = {
  nombre: 'git',
  async run(_site, { APP, WORK, answerDialog, close, codeCaret, codeText, launch, ok, openMenu, sleep, toolPage, until }) {
    console.log('\n● Git');
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'temiktli-e2e-git-'));
    const config = path.join(dir, 'gitconfig');
    fs.writeFileSync(config, '[user]\n\tname = Prueba\n\temail = prueba@example.invalid\n[init]\n\tdefaultBranch = main\n[core]\n\tautocrlf = false\n');
    const before = { ...process.env };
    Object.assign(process.env, { GIT_CONFIG_GLOBAL: config, GIT_CONFIG_NOSYSTEM: '1', GIT_CEILING_DIRECTORIES: os.tmpdir() });
    const git = (at, ...args) => execFileSync('git', args, { cwd: at, encoding: 'utf8' });
    const read = (p) => fs.readFileSync(p, 'utf8');
    const html = (text) => `<!DOCTYPE html>\n<html lang="es">\n<head><meta charset="utf-8"><title>G</title></head>\n<body>\n<p>${text}</p>\n</body>\n</html>\n`;

    const bare = path.join(dir, 'remoto.git');
    const repo = path.join(dir, 'proyecto');
    const site = path.join(repo, 'web');
    const other = path.join(dir, 'otro');
    fs.mkdirSync(site, { recursive: true });
    git(dir, 'init', '-q', '--bare', bare);
    git(repo, 'init', '-q');
    fs.writeFileSync(path.join(site, 'index.html'), html('uno'));
    fs.writeFileSync(path.join(repo, 'fuera.txt'), 'fuera\n');
    git(repo, 'add', '-A');
    git(repo, 'commit', '-q', '-m', 'inicio');
    git(repo, 'remote', 'add', 'origin', bare);
    git(repo, 'push', '-q', '-u', 'origin', 'main');
    // Un repositorio que intenta ejecutar algo al mirarlo.
    const marker = path.join(dir, 'ejecutado');
    git(repo, 'config', 'core.fsmonitor', `echo x >> '${marker.replace(/\\/g, '/')}'`);

    let s;
    try {
      s = await launch(APP, path.join(site, 'index.html'), site);
      await sleep(500);
      await openMenu(s, 'file');
      await s.popup.click('#m-file [data-tool="git"]');
      const page = await until(() => toolPage(s, 'git'));
      const errors = [];
      page.on('pageerror', (e) => errors.push(e.message));
      const text = (sel) => page.textContent(sel);
      const shows = (sel, re, ms = 15000) => until(async () => re.test(await text(sel)), ms);
      const row = (group, name) => page.locator(`ul[data-group="${group}"] li.file`, { hasText: name });
      const idle = () => until(async () => !(await page.isVisible('#cancel')), 15000);

      ok('git: dice qué repositorio es y que el sitio es una subcarpeta', await shows('#where', /proyecto.*web\//), await text('#where'));
      ok('git: rama y rama remota', (await text('#branch')) === 'main' && /origin\/main: 0 por enviar/.test(await text('#sync')), await text('#sync'));
      ok('git: sin cambios', /No hay cambios/.test(await text('#files')), await text('#files'));
      ok('git: mirar un repositorio ajeno no ejecuta nada suyo', !fs.existsSync(marker));

      // Guardar en el editor refresca la lista.
      fs.writeFileSync(path.join(repo, 'fuera.txt'), 'fuera cambiado\n');
      await s.code.focus('#src');
      await codeCaret(s, 'uno');
      await s.code.keyboard.type('dos ');
      await s.code.keyboard.press('Control+s');
      ok('git: al guardar sale en la lista', await until(async () => (await row('changes', 'web/index.html').count()) === 1, 15000), await text('#files'));
      ok('git: lo de fuera del sitio va marcado', /fuera del sitio/.test(await row('changes', 'fuera.txt').textContent()));

      await row('changes', 'web/index.html').locator('[data-op="diff"]').click();
      const diff = await until(() => toolPage(s, 'diff'), 15000);
      ok('git: las diferencias, en «Comparar»', diff && await until(async () => /Diferencias: 1\./.test(await diff.textContent('#summary'))), diff ? await diff.textContent('#summary') : 'sin ventana');
      if (diff) {
        await diff.focus('#view');
        await diff.keyboard.press('Escape').catch(() => {});
        await until(async () => !(await toolPage(s, 'diff')));
      }

      await idle();
      await page.click('#stage-site');
      ok('git: preparar lo del sitio no prepara lo de fuera', await until(async () => (await row('staged', 'web/index.html').count()) === 1, 15000)
        && (await row('staged', 'fuera.txt').count()) === 0, await text('#files'));
      await page.fill('#message', 'segundo');
      await page.click('#commit');
      ok('git: commit, y sale en el historial', await shows('#log', /segundo/) && git(repo, 'log', '-1', '--format=%s') === 'segundo\n', await text('#notice'));
      ok('git: y vacía el mensaje', await until(async () => (await page.inputValue('#message')) === ''));

      await idle();
      let shown = answerDialog(s.app.pid, { button: '2' });
      await page.click('#push');
      const programs = await shown;
      await sleep(500);
      ok('git: enviar a una carpeta avisa antes de lo que se ejecutará, y sin aceptar no envía',
        !/segundo/.test(git(bare, 'log', '-1', '--format=%s', 'main')), programs);
      shown = answerDialog(s.app.pid, { button: '1' });
      await page.click('#push');
      await shown;
      ok('git: enviar', await shows('#notice', /Enviado a origin\/main/) && /segundo/.test(git(bare, 'log', '-1', '--format=%s', 'main')), await text('#notice'));

      git(dir, 'clone', '-q', bare, other);
      fs.writeFileSync(path.join(other, 'web', 'index.html'), html('desde otro equipo'));
      git(other, 'commit', '-q', '-am', 'de fuera');
      git(other, 'push', '-q');
      await idle();
      await page.click('#fetch');
      ok('git: traer dice lo que falta por integrar', await shows('#sync', /1 por integrar/), await text('#sync'));
      await idle();
      await page.click('#pull');
      ok('git: integrar recarga la pestaña', await until(async () => (await codeText(s)).includes('desde otro equipo'), 15000), await text('#notice'));

      await idle();
      await page.fill('#new', 'prueba');
      await page.click('#create');
      ok('git: crear rama y cambiar a ella', await shows('#branch', /^prueba$/), await text('#notice'));

      fs.writeFileSync(path.join(site, 'index.html'), html('sin querer'));
      await idle();
      await page.click('#refresh');
      await until(async () => (await row('changes', 'web/index.html').count()) === 1, 15000);
      await idle();
      const answer = answerDialog(s.app.pid, { button: '1' });
      await row('changes', 'web/index.html').locator('[data-op="discard"]').click();
      const said = await answer;
      ok('git: descartar pregunta y deja copia', await shows('#notice', /La copia está en/) && read(path.join(site, 'index.html')).includes('desde otro equipo'), `${said} · ${await text('#notice')}`);
      const copy = /La copia está en (.+)$/.exec((await text('#notice')).trim());
      ok('git: la copia tiene lo descartado', !!copy && read(copy[1]).includes('sin querer'));

      const shots = path.join(WORK, 'git');
      fs.mkdirSync(shots, { recursive: true });
      fs.writeFileSync(path.join(site, 'nuevo.html'), html('nuevo'));
      await page.click('#refresh');
      await until(async () => (await row('changes', 'web/nuevo.html').count()) === 1, 15000);
      for (const scheme of ['light', 'dark']) {
        await page.emulateMedia({ colorScheme: scheme });
        await sleep(300);
        await page.screenshot({ path: path.join(shots, scheme + '.png') });
      }
      ok('git: nada del repositorio se ha ejecutado', !fs.existsSync(marker));
      ok('git: sin errores en la página', errors.length === 0, errors.join(' | '));
    } finally {
      if (s) await close(s);
      for (const key of ['GIT_CONFIG_GLOBAL', 'GIT_CONFIG_NOSYSTEM', 'GIT_CEILING_DIRECTORIES']) {
        if (before[key] === undefined) delete process.env[key]; else process.env[key] = before[key];
      }
      try { fs.rmSync(dir, { recursive: true, force: true }); } catch (_) { /* queda en la carpeta temporal */ }
    }
  },
};
