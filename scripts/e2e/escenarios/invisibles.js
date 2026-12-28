// Vista → Caracteres invisibles: las marcas, que no muevan nada, con ajuste, pliegues y archivos largos.
const fs = require('fs');
const path = require('path');

module.exports = {
  nombre: 'invisibles',
  async run(site, { APP, APP_DIR, close, codeCaret, launch, ok, openMenu, until }) {
    console.log('\n● Caracteres invisibles (invisibles.html)');
    const head = '<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>I</title>\n</head>\n<body>\n';
    const file = path.join(site, 'invisibles.html');
    const text = head + '<div>\n\t<p>uno  dos\u00a0tres\u200b</p>\n\t<p>' + 'palabra larga '.repeat(40) + '</p>\n</div>\n</body>\n</html>\n';
    fs.writeFileSync(file, text);
    fs.writeFileSync(path.join(site, 'invisibles-largo.html'), head + Array.from({ length: 1500 }, (_, i) => `  <p>\tlínea ${i}</p>`).join('\n') + '\n</body>\n</html>\n');
    fs.rmSync(path.join(APP_DIR, 'data'), { recursive: true, force: true });
    const s = await launch(APP, file, site);
    const post = (msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
    const n = (sel) => s.code.$$eval('#ivc ' + sel, (e) => e.length);
    // La capa mide lo mismo que la de colores, y su última marca de línea cae donde acaba esa línea.
    const same = () => s.code.evaluate(() => {
      const a = document.getElementById('hlc').getBoundingClientRect(), b = document.getElementById('ivc').getBoundingClientRect();
      return ['top', 'left', 'width', 'height'].every((k) => Math.abs(a[k] - b[k]) < 0.6) && a.height > 0;
    });
    const toggle = async () => { await openMenu(s, 'view'); await s.popup.click('#invisibles-toggle'); };
    try {
      await until(() => s.code.$('#hlc .c-tag'));
      ok('de fábrica no se ven', (await n('i')) === 0);
      await toggle();
      ok('Vista → Caracteres invisibles los enseña', !!(await until(async () => (await n('.n')) > 5, 4000)));
      ok('…espacios, tabulaciones, espacio duro y ancho cero', (await n('.s')) > 40 && (await n('.t')) === 2 && (await n('.x')) === 1 && (await n('.z')) === 1);
      ok('…sin mover nada', await same());
      ok('…ni cambiar el archivo', (await s.code.$eval('#src', (t) => t.value)) === text && fs.readFileSync(file, 'utf8') === text);
      await openMenu(s, 'view');
      ok('…y el menú lo marca', (await s.popup.getAttribute('#invisibles-toggle', 'aria-checked')) === 'true');
      await s.popup.keyboard.press('Escape');
      await s.code.evaluate(() => document.getElementById('wrap').click());
      await until(() => s.code.evaluate(() => document.body.classList.contains('wrap')), 3000);
      ok('con ajuste de línea, igual', !!(await until(same, 3000)));

      // Escribir y plegar.
      await s.code.focus('#src');
      await codeCaret(s, '</p>\n\t<p>palabra');
      await s.code.keyboard.type('\u00a0');
      ok('al escribir se pone al día', !!(await until(async () => (await n('.x')) === 2, 3000)), String(await n('.x')));
      await s.code.keyboard.press('Control+z');
      await until(async () => (await n('.x')) === 1, 3000);
      const lines = await n('.n');
      await codeCaret(s, '<div>', 2);
      await s.code.keyboard.press('Alt+ArrowLeft');
      ok('una línea plegada no lleva marca de final', !!(await until(async () => (await n('.n')) === lines - 3, 3000)), `${lines} → ${await n('.n')}`);
      ok('…y todo sigue en su sitio', await same());
      await s.code.keyboard.press('Alt+ArrowRight');

      // Archivo largo.
      await post({ type: 'OpenPath', path: 'invisibles-largo.html' });
      ok('archivo largo: solo lo que se ve', !!(await until(async () => { const k = await n('.t'); return k > 20 && k < 400; }, 6000)), String(await n('.t')));
      ok('…en su sitio', !!(await until(same, 3000)));
      await s.code.evaluate(() => { document.getElementById('src').scrollTop = 15000; });
      ok('…también al desplazarse', !!(await until(async () => (await same()) && (await s.code.$eval('#ivc', (e) => /línea.7\d\d/.test(e.textContent))), 4000)));
      await toggle();
      ok('y se quitan', !!(await until(async () => (await n('i')) === 0, 4000)));
    } finally { await close(s); }
  },
};
