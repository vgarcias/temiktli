// Preferencias → Código → Colores: temas, colores propios para claro y oscuro, aviso de lectura y vuelta atrás.
const fs = require('fs');
const path = require('path');

module.exports = {
  nombre: 'colores',
  async run(site, { APP, APP_DIR, close, launch, ok, until }) {
    console.log('\n● Colores del código (colores.html)');
    const file = path.join(site, 'colores.html');
    fs.writeFileSync(file, '<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>C</title>\n</head>\n<body>\n<!-- nota -->\n<p>uno</p>\n</body>\n</html>\n');
    const config = path.join(APP_DIR, 'data', 'config.json');
    fs.rmSync(path.dirname(config), { recursive: true, force: true });
    fs.mkdirSync(path.dirname(config), { recursive: true });
    fs.writeFileSync(config, JSON.stringify({ prefs: { ui_theme: 'light' } }));
    const stored = () => { try { return JSON.parse(fs.readFileSync(config, 'utf8')).prefs; } catch (_) { return {}; } };
    const s = await launch(APP, file, site);
    const post = (msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
    const rgb = (hex) => 'rgb(' + [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)).join(', ') + ')';
    const color = (kind) => s.code.evaluate((k) => getComputedStyle(document.querySelector('#hlc .c-' + k)).color, kind);
    const shows = (kind, hex) => until(async () => (await color(kind)) === rgb(hex), 4000);
    try {
      await until(() => s.code.$('#hlc .c-comment'));
      ok('de fábrica, los de siempre', (await color('comment')) === rgb('#566b5c') && (await color('tag')) === rgb('#0968c6'), await color('comment'));
      await post({ type: 'OpenPreferences' });
      const pw = await until(async () => {
        for (const p of s.browser.contexts().flatMap((c) => c.pages())) if (await p.evaluate(() => !!document.getElementById('color-rows')).catch(() => false)) return p;
        return null;
      }, 8000);
      await pw.click('#tab-code');
      const pick = (kind, hex) => pw.evaluate(([k, h]) => { const i = document.getElementById('color-' + k); i.value = h; i.dispatchEvent(new Event('change', { bubbles: true })); }, [kind, hex]);
      const row = (kind) => pw.evaluate((k) => { const r = document.getElementById('color-' + k).closest('.color'); return { reset: !r.querySelector('.btn').hidden, note: r.querySelector('.hint').textContent, value: r.querySelector('input').value }; }, kind);
      ok('empieza en el tema que se ve', await pw.getAttribute('#color-side [data-value="light"]', 'aria-checked') === 'true');
      ok('catorce colores', (await pw.$$('#color-rows .color')).length === 14);
      await pick('comment', '#123456');
      ok('un color propio se ve en el código', !!(await shows('comment', '#123456')), await color('comment'));
      ok('…y se guarda solo ese', JSON.stringify(stored().code_colors) === '{"light":{"comment":"#123456"},"dark":{}}', JSON.stringify(stored().code_colors));
      ok('…con su ↺ y en la muestra', (await row('comment')).reset && (await pw.$eval('#color-sample', (p) => p.innerHTML)).includes(rgb('#123456')));
      await pick('attr', '#e0e0e0');
      ok('uno que se lee mal avisa, y se respeta', /contraste 1,\d/.test((await row('attr')).note) && !!(await shows('attr', '#e0e0e0')), JSON.stringify(await row('attr')));

      // El oscuro lleva los suyos.
      await pw.click('#color-side [data-value="dark"]');
      ok('en Oscuro, los del oscuro', (await row('comment')).value === '#8696b0' && !(await row('comment')).reset, JSON.stringify(await row('comment')));
      await pick('comment', '#abcdef');
      await until(() => ((stored().code_colors || {}).dark || {}).comment === '#abcdef', 4000);
      ok('…y no cambia el claro', (await color('comment')) === rgb('#123456'));
      await pw.click('#tab-general');
      await pw.selectOption('#p-ui_theme', 'dark');
      ok('con la aplicación en oscuro se ve el oscuro', !!(await shows('comment', '#abcdef')), await color('comment'));
      await pw.selectOption('#p-ui_theme', 'light');
      await shows('comment', '#123456');

      // Temas.
      await pw.click('#tab-code');
      await pw.selectOption('#p-code_theme', 'contrast');
      ok('otro tema cambia los demás', !!(await shows('tag', '#004994')), await color('tag'));
      ok('…y conserva el propio', (await color('comment')) === rgb('#123456'));
      await pw.click('#color-side [data-value="light"]');
      await pw.click('#color-comment >> xpath=.. >> .btn');
      ok('↺ vuelve al del tema', !!(await until(async () => !((stored().code_colors || {}).light || {}).comment, 4000)) && !!(await shows('comment', '#475c4d')), await color('comment'));
      await pw.click('#colors-reset');
      ok('Restablecer colores quita los propios', !!(await until(() => JSON.stringify(stored().code_colors) === '{"light":{},"dark":{}}', 4000)), JSON.stringify(stored().code_colors));
      await pw.selectOption('#p-code_theme', 'default');
      ok('…y el tema Temiktli deja los de siempre', !!(await shows('comment', '#566b5c')) && !!(await shows('tag', '#0968c6')));
      await pw.uncheck('#p-coloring');
      ok('sin colorear, los controles se desactivan', await until(() => pw.$eval('#colors', (f) => f.disabled), 3000));
      await pw.keyboard.press('Escape').catch(() => {});
    } finally { await close(s); }
  },
};
