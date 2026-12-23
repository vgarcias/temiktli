// Filtros de «Buscar en el sitio»: por tipo y por etiqueta, con vista previa y archivo por archivo.
const fs = require('fs');
const path = require('path');

module.exports = {
  nombre: 'filtros',
  async run(_, { APP, WORK, answerDialog, close, codeTabs, launch, ok, openMenu, sleep, until }) {
    console.log('\n● Filtros al buscar en el sitio (carpeta filtros/)');
    const root = path.join(WORK, 'filtros');
    fs.mkdirSync(path.join(root, 'css'), { recursive: true });
    const file = (rel) => path.join(root, rel);
    const w1252 = (t) => Buffer.from(t, 'latin1');
    const page = (body) => `<!DOCTYPE html>\r\n<html lang="es"><head><meta charset="iso-8859-1"><title>Año</title></head>\r\n<body>\r\n${body}\r\n</body></html>\r\n`;
    const files = {
      'uno.html': page('<!-- <a href="c">no</a> -->\r\n<div class="caja"><p>ZQ dentro, año</p></div>\r\n<p>ZQ fuera</p>\r\n<a  href=\'x.html\'>x</a> <A HREF=y.html REL="no">y</A>'),
      'dos.php': '<?php echo "<a href=no>"; // ZQ\r\n?>\r\n<div class="caja">ZQ <?php echo "ZQ"; ?></div>\r\n<a href="<?= $u ?>" rel="viejo">z</a>\r\n',
      'tres.html': page('<a href="t.html">t</a>'),
      'css/e.css': '/* ZQ */\r\n.caja { color: red }\r\n',
    };
    const reset = () => { for (const [rel, t] of Object.entries(files)) fs.writeFileSync(file(rel), w1252(t)); };
    reset();
    const read = (rel) => fs.readFileSync(file(rel));
    const same = (rel, t) => read(rel).equals(w1252(t));
    const s = await launch(APP, file('uno.html'), root);
    const status = () => s.toolbar.$eval('#status span', (e) => e.parentElement.title);
    const post = (msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
    const dirty = async () => (await codeTabs(s)).filter((t) => t.includes('●'));
    const found = () => s.popup.$$eval('#sresults .rf', (x) => x.map((e) => e.firstChild.textContent.trim()).sort().join(' '));
    const hits = () => s.popup.$$eval('#sresults .hit', (x) => x.length);
    const count = () => s.popup.textContent('#scount');
    const menu = async () => {
      if (await s.popup.$('#m-search:not([hidden])')) return;
      await sleep(500);
      await openMenu(s, 'search');
      await s.popup.waitForSelector('#m-search:not([hidden])');
    };
    const pick = (id, v) => s.popup.selectOption('#' + id, v);
    const fill = (id, v) => s.popup.fill('#' + id, v);
    const apply = async (button = '6') => {
      const answer = answerDialog(s.app.pid, { button });
      await s.popup.click('#sapply');
      return answer;
    };
    const saveAll = async (done) => {
      await post({ type: 'SaveAll' });
      await until(done, 6000);
      await until(async () => (await dirty()).length === 0, 4000);
    };
    try {
      await menu();
      await fill('sq', 'ZQ');
      await pick('stype', 'styles');
      ok('por tipo: solo las hojas de estilo', await until(async () => (await found()) === 'css/e.css', 6000), await found());
      await pick('stype', 'ext');
      await fill('sext', '.php, css');
      ok('…o las extensiones escritas', await until(async () => (await found()) === 'css/e.css dos.php', 6000), await found());

      // Dentro de una etiqueta: ni fuera de ella ni en los bloques de PHP.
      await pick('stype', 'all');
      await pick('stagmode', 'inside');
      await fill('stag', 'div');
      await pick('scond', 'value');
      await fill('sattr', 'class');
      await fill('sval', 'caja');
      ok('dentro de una etiqueta con un valor: una coincidencia en cada página',
        await until(async () => (await found()) === 'dos.php uno.html' && (await hits()) === 2, 6000), (await found()) + ' ' + (await hits()));
      await fill('sr', '<img src=x onerror=alert(1)>');
      await s.popup.click('#srall');
      const shown = await s.popup.textContent('#spreview');
      ok('la vista previa enseña el antes y el después, como texto', shown.includes('ZQ dentro') && shown.includes('<img src=x onerror=alert(1)> dentro') && !(await s.popup.$('#spreview img')), shown);
      if (process.env.FOTO) await s.popup.screenshot({ path: path.join(WORK, 'filtros.png') });
      await fill('sr', 'QZ');
      ok('cambiar el reemplazo descarta la vista previa', !(await s.popup.$('#sapply:visible')));
      await s.popup.click('#srall');
      await s.popup.locator('#spreview label', { hasText: 'dos.php' }).locator('input').uncheck();
      const a1 = await apply();
      const one = files['uno.html'].replace('ZQ dentro', 'QZ dentro');
      await until(async () => (await dirty()).length === 0 || (await status()).length > 0, 3000);
      await saveAll(() => same('uno.html', one));
      ok('solo se aplica al archivo marcado, y fuera de lo encontrado queda byte a byte', same('uno.html', one) && same('dos.php', files['dos.php']), a1 + ' · ' + (await status()));

      // La etiqueta misma: cambiar o poner un atributo.
      await menu();
      await pick('stagmode', 'tag');
      await fill('stag', 'a');
      await pick('scond', 'any');
      await pick('sop', 'set');
      await fill('sname', 'rel');
      await fill('snew', 'a "b" & <c');
      ok('la etiqueta misma: las de las tres páginas, sin las de comentarios ni PHP',
        await until(async () => (await found()) === 'dos.php tres.html uno.html' && (await hits()) === 4, 6000), (await found()) + ' ' + (await hits()));
      await s.popup.click('#srall');
      // Cambia en disco, sin cambiar de tamaño, entre la vista previa y aplicar.
      const moved = files['tres.html'].replace('>t</a>', '>T</a>');
      fs.writeFileSync(file('tres.html'), w1252(moved));
      const a2 = await apply();
      ok('lo que cambió desde la vista previa se salta y se dice', await until(async () => /cambi/i.test(await status()), 4000), a2 + ' · ' + (await status()));
      const v = 'a &quot;b&quot; &amp; &lt;c';
      const tagged = one.replace("<a  href='x.html'>", `<a  href='x.html' rel="${v}">`).replace('REL="no"', `REL="${v}"`);
      const php = files['dos.php'].replace('rel="viejo"', `rel="${v}"`);
      await saveAll(() => same('uno.html', tagged) && same('dos.php', php));
      ok('se pone o cambia el atributo sin tocar nada más', same('uno.html', tagged) && same('dos.php', php), read('uno.html').toString('latin1') + read('dos.php').toString('latin1'));
      ok('…y el que cambió por fuera sigue como quedó', same('tres.html', moved), read('tres.html').toString('latin1'));

      // Quitar, y el atributo con código de servidor.
      await menu();
      await pick('sop', 'remove');
      await fill('sname', 'href');
      ok('un atributo con código de servidor no se toca, y se dice', await until(async () => /servidor/.test(await count()), 6000), await count());

      // Sin filtros, como antes: sin vista previa.
      await pick('stagmode', '');
      await pick('stype', 'all');
      await fill('sq', 'QZ');
      await until(async () => (await found()) === 'uno.html', 6000);
      await fill('sr', 'ZQ');
      const answer = answerDialog(s.app.pid, { button: '7' });
      await s.popup.click('#srall');
      await answer;
      ok('sin filtros, «Reemplazar todo» pregunta directamente', await until(async () => /cancel/i.test(await status()), 4000), await status());
    } finally { await close(s); }
  },
};
