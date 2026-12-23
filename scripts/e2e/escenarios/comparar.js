// La ventana «Comparar»: lo guardado frente a la pestaña, la copia del original, archivos del sitio,
// avisos cuando lo comparado cambia o se cierra, y solo lo visible pintado.
const fs = require('fs');
const path = require('path');

module.exports = {
  nombre: 'comparar',
  async run(site, { APP, WORK, close, codeCaret, launch, ok, openMenu, sleep, toolPage, until }) {
    console.log('\n● Comparar');
    const lines = Array.from({ length: 6000 }, (_, i) => `línea ${i}`);
    const changed = lines.slice();
    changed[10] = 'línea diez';
    changed[5900] = 'línea casi al final';
    fs.writeFileSync(path.join(site, 'uno.txt'), lines.join('\n'));
    fs.writeFileSync(path.join(site, 'dos.txt'), changed.join('\r\n') + '\r\n');
    const mini = '<i>x</i>'.repeat(120000);
    fs.writeFileSync(path.join(site, 'mini.html'), mini);
    fs.writeFileSync(path.join(site, 'mini2.html'), mini.slice(0, 500000) + '<b>cambio</b>' + mini.slice(500000));
    fs.writeFileSync(path.join(site, 'enorme.css'), 'a{}\n'.repeat(1400000));
    fs.writeFileSync(path.join(site, 'bin.txt'), Buffer.from([1, 0, 2, 0]));

    const s = await launch(APP, path.join(site, 'normal.html'), site);
    try {
      await sleep(500);
      await openMenu(s, 'file');
      await s.popup.click('#m-file [data-tool="diff"]');
      const page = await until(() => toolPage(s, 'diff'));
      const errors = [];
      page.on('pageerror', (e) => errors.push(e.message));
      const summary = () => page.textContent('#summary');
      const notice = () => page.textContent('#notice');
      const says = (re, ms) => until(async () => re.test(await summary()), ms);
      const pick = (side, value) => page.selectOption('#' + side, value);

      ok('comparar: al abrir, lo guardado frente a la pestaña, idénticos', await says(/idénticos/), await summary());

      await s.code.focus('#src');
      await codeCaret(s, 'Contenido propio');
      await s.code.keyboard.type('<img src=x onerror=alert(1)> ');
      ok('comparar: avisa de que la pestaña cambió', await until(async () => /cambió/.test(await notice())), await notice());
      ok('comparar: sin actualizar, sigue lo de antes', /idénticos/.test(await summary()));
      await page.click('#refresh');
      ok('comparar: al actualizar salen las diferencias', await says(/Diferencias: 1\./), await summary());
      const marked = await page.$$eval('mark', (m) => m.map((x) => x.textContent).join('|'));
      ok('comparar: marca el trozo añadido, como texto', marked.includes('onerror') && (await page.$$('#view img')).length === 0, marked);
      ok('comparar: el signo acompaña al color', (await page.$$eval('.sign.changed', (x) => x.map((e) => e.textContent))).includes('~'));

      await page.focus('#view');
      await page.keyboard.press('F7');
      ok('comparar: F7 dice la diferencia', await until(async () => /Diferencia 1 de 1\..*Derecha/.test(await notice())), await notice());

      // Guardar: lo guardado deja de ser lo que se veía; la copia del original aparece.
      await s.code.focus('#src');
      await s.code.keyboard.press('Control+s');
      ok('comparar: avisa al guardar', await until(async () => /cambió/.test(await notice())), await notice());
      const copy = await until(async () => {
        const all = await page.$$eval('#left option', (o) => o.map((e) => e.value));
        return all.find((v) => v.startsWith('c:'));
      });
      await page.click('#refresh');
      ok('comparar: guardado, otra vez idénticos', await says(/idénticos/), await summary());
      ok('comparar: ofrece la copia del original', !!copy);
      if (copy) {
        await pick('left', copy);
        ok('comparar: la copia del original frente a la pestaña', await says(/Diferencias: 1\./), await summary());
      }

      // Archivos del sitio: fin de línea, miles de líneas y solo lo visible.
      await pick('left', 's:uno.txt');
      await pick('right', 's:dos.txt');
      ok('comparar: CRLF frente a LF cuenta en todas las líneas', await says(/cambiadas: 6000/), await summary());
      await page.check('#eol');
      ok('comparar: sin contar fines de línea, solo las dos cambiadas', await says(/Diferencias: 2\. Líneas cambiadas: 2,/), await summary());
      const painted = await page.$$eval('.row', (r) => r.length);
      ok('comparar: solo pinta lo visible', painted > 10 && painted < 200 && (await page.getAttribute('#view', 'aria-rowcount')) === '6000', String(painted));
      await page.focus('#view');
      await page.keyboard.press('F7');
      await page.keyboard.press('F7');
      ok('comparar: la segunda diferencia queda a la vista', await until(async () => (await page.textContent('#rows')).includes('casi al final')), await notice());
      await page.keyboard.press('Shift+F7');
      ok('comparar: y vuelve a la primera', await until(async () => (await page.textContent('#rows')).includes('línea diez')));

      const shots = path.join(WORK, 'comparar');
      fs.mkdirSync(shots, { recursive: true });
      for (const scheme of ['light', 'dark']) {
        await page.emulateMedia({ colorScheme: scheme });
        await sleep(300);
        await page.screenshot({ path: path.join(shots, scheme + '.png') });
      }
      await page.uncheck('#eol');

      // Una línea de casi 1 MB.
      await pick('left', 's:mini.html');
      const started = Date.now();
      await pick('right', 's:mini2.html');
      const found = await until(async () => (await page.$$eval('mark', (m) => m.map((x) => x.textContent).join(''))).includes('cambio'), 15000);
      ok('comparar: línea minificada de 1 MB, con el cambio marcado', found, `${Date.now() - started} ms · ${await summary()}`);
      const seen = await page.evaluate(() => {
        const m = [...document.querySelectorAll('mark')].pop();
        const r = m && m.getBoundingClientRect();
        return !!r && r.left >= 0 && r.right <= innerWidth && document.getElementById('rows').textContent.length < 10000;
      });
      ok('comparar: a la vista y sin pintar el megabyte entero', seen);
      await page.screenshot({ path: path.join(shots, 'minificada.png') });

      await pick('right', 's:enorme.css');
      ok('comparar: más de 5 MB se dice', await says(/5 MB/), await summary());
      await pick('right', 's:bin.txt');
      ok('comparar: un binario se dice', await says(/no es un archivo de texto/), await summary());

      // Cerrar la pestaña comparada.
      await pick('left', 's:normal.html');
      const tab = await page.$$eval('#right option', (o) => o.map((e) => e.value).find((v) => v.startsWith('t:p:')));
      await pick('right', tab);
      ok('comparar: el archivo del sitio y su pestaña, idénticos', await says(/idénticos/), await summary());
      await s.toolbar.click('#tabs .tab .x');
      ok('comparar: avisa de que la pestaña se cerró', await until(async () => /se cerró/.test(await notice())), await notice());
      await page.click('#refresh');
      ok('comparar: y sigue comparando lo que tenía', await says(/idénticos/), await summary());

      ok('comparar: sin errores en la página', errors.length === 0, errors.join(' | '));
      await page.focus('#view');
      await page.keyboard.press('Escape').catch(() => {}); // la ventana puede cerrarse antes de soltar la tecla
      ok('comparar: Esc la cierra', await until(async () => !(await toolPage(s, 'diff'))));
    } finally { await close(s); }
  },
};
