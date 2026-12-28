// Preferencias → Atajos: buscar, cambiar, quitar, conflictos y volver a los de fábrica; que valgan al
// momento en todas las vistas y se vean en los menús; y las tres mejoras del teclado (guardar mientras
// se escribe, nada llega al navegador interno, una tecla mantenida no repite Guardar).
const fs = require('fs');
const path = require('path');

module.exports = {
  nombre: 'atajos',
  async run(site, { APP, APP_DIR, close, codeCaret, codeText, launch, ok, openMenu, until }) {
    console.log('\n● Atajos (atajos.html)');
    const file = path.join(site, 'atajos.html');
    fs.writeFileSync(file, '<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>A</title>\n</head>\n<body>\n<h1>Hola</h1>\n<p>uno</p>\n</body>\n</html>\n');
    const config = path.join(APP_DIR, 'data', 'config.json');
    fs.rmSync(path.join(APP_DIR, 'data'), { recursive: true, force: true });
    const stored = () => { try { return JSON.parse(fs.readFileSync(config, 'utf8')).prefs.shortcuts || {}; } catch (_) { return {}; } };
    const same = (want) => until(() => JSON.stringify(stored()) === JSON.stringify(want), 4000);
    const s = await launch(APP, file, site);
    const post = (msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
    const prefsPage = () => until(async () => {
      for (const p of s.browser.contexts().flatMap((c) => c.pages())) {
        try { if (await p.evaluate(() => !!document.getElementById('sc-list'))) return p; } catch (_) { /* se está cerrando */ }
      }
      return null;
    }, 8000);
    const count = async (text) => (await codeText(s)).split(text).length - 1;
    try {
      await until(() => s.canvas.$('h1'));

      // Guardar mientras se escribe un texto en la página.
      await s.canvas.dblclick('h1');
      await until(() => s.canvas.evaluate(() => document.querySelector('h1').isContentEditable), 3000);
      await s.canvas.keyboard.press('End');
      await s.canvas.keyboard.type(' mundo');
      await s.canvas.keyboard.press('Control+s');
      ok('Ctrl+S mientras se escribe en la página guarda lo escrito', !!(await until(() => fs.readFileSync(file, 'utf8').includes('<h1>Hola mundo</h1>'), 4000)), fs.readFileSync(file, 'utf8'));

      // …y se sigue escribiendo donde se estaba, sin que Retroceso toque el elemento.
      await s.canvas.keyboard.type(' yy');
      await s.canvas.keyboard.press('Backspace');
      ok('…y se sigue escribiendo en el mismo sitio', (await s.canvas.evaluate(() => { const h = document.querySelector('h1'); return !!h && h.isContentEditable && h.textContent; })) === 'Hola mundo y');
      await s.canvas.keyboard.press('Control+s');
      ok('…y otra vez Ctrl+S', !!(await until(() => fs.readFileSync(file, 'utf8').includes('<h1>Hola mundo y</h1>'), 4000)), fs.readFileSync(file, 'utf8'));
      await s.canvas.keyboard.press('Escape');
      ok('…y Esc deja lo guardado', !!(await until(() => s.canvas.evaluate(() => { const h = document.querySelector('h1'); return !!h && !h.isContentEditable && h.textContent === 'Hola mundo y'; }), 3000)));

      // Y en un campo del panel.
      await s.canvas.click('p');
      const field = await until(() => s.panel.$('#props input[type="text"], #props input:not([type])'), 4000);
      ok('Propiedades tiene un campo de texto', !!field);
      const swallowed = async (view, key, code, extra = {}) => view.evaluate(([k, c, x]) => {
        const e = new KeyboardEvent('keydown', Object.assign({ key: k, code: c, ctrlKey: true, bubbles: true, cancelable: true }, x));
        (document.activeElement || document.body).dispatchEvent(e);
        return e.defaultPrevented;
      }, [key, code, extra]);
      for (const name of ['canvas', 'panel', 'popup', 'code', 'toolbar']) {
        const got = [await swallowed(s[name], 'p', 'KeyP'), await swallowed(s[name], 'r', 'KeyR'), await swallowed(s[name], 'c', 'KeyC')];
        ok(`${name}: Ctrl+P y Ctrl+R no llegan al navegador; Ctrl+C no se toca`, got[0] && got[1] && (name === 'canvas' || !got[2]), JSON.stringify(got));
      }

      // Preferencias → Atajos.
      await post({ type: 'OpenPreferences' });
      const pw = await prefsPage();
      ok('la ventana Preferencias se abre', !!pw);
      await pw.click('#tab-shortcuts');
      const row = (id) => `#sc-list [data-id="${id}"]`;
      const key = (id) => pw.textContent(`${row(id)} kbd`);
      const shown = () => pw.$$eval('#sc-list [data-id]', (rs) => rs.map((r) => r.dataset.id).join());
      ok('la lista trae las órdenes con su tecla', (await key('save')) === 'Ctrl+S' && (await key('duplicate')) === 'Ctrl+D' && (await key('publish')) === '—');
      await pw.fill('#sc-search', 'duplicar linea');
      ok('buscar por nombre, sin tildes', (await shown()) === 'duplicate', await shown());
      await pw.fill('#sc-search', 'ctrl+mayús+s');
      ok('…y por la combinación', (await shown()) === 'save_as', await shown());
      await pw.fill('#sc-search', 'zzz');
      ok('…y si no hay nada, lo dice', (await pw.textContent('#sc-list')).includes('Ningún atajo'));
      await pw.fill('#sc-search', '');

      const change = async (id, combo) => { await pw.click(`${row(id)} [data-part="change"]`); await pw.keyboard.press(combo); };
      await change('duplicate', 'Control+k');
      ok('cambiar Duplicar línea a Ctrl+K', !!(await same({ duplicate: 'Ctrl+K' })), JSON.stringify(stored()));
      ok('…la lista lo enseña con la de antes', !!(await until(async () => (await key('duplicate')) === 'Ctrl+K' && (await pw.textContent(row('duplicate'))).includes('(era Ctrl+D)'), 3000)), await pw.textContent(row('duplicate')));
      ok('…y el foco sigue en su botón', await pw.evaluate(() => document.activeElement.closest('[data-id]')?.dataset.id === 'duplicate'));
      await s.code.focus('#src');
      await codeCaret(s, '<p>uno');
      await s.code.keyboard.press('Control+k');
      ok('Ctrl+K duplica la línea', !!(await until(async () => (await count('<p>uno</p>')) === 2, 3000)), await codeText(s));
      await s.code.keyboard.press('Control+d');
      ok('…y Ctrl+D ya no', (await count('<p>uno</p>')) === 2);
      await openMenu(s, 'edit');
      ok('el menú enseña la tecla nueva', (await s.popup.textContent('#c-duplicate kbd')) === 'Ctrl+K');
      ok('…y la Ayuda', await s.popup.$$eval('#help-list .keyrow', (rs) => rs.some((r) => /Duplicar línea/.test(r.textContent) && r.querySelector('kbd').textContent === 'Ctrl+K')));
      await s.popup.keyboard.press('Escape');

      // Conflictos.
      await change('lower', 'Control+s');
      ok('una tecla ocupada dice de quién es', (await pw.textContent(row('lower'))).includes('Ctrl+S ya es de «Guardar»'), await pw.textContent(row('lower')));
      await pw.keyboard.press('Escape');
      ok('Esc la deja como estaba y no cierra la ventana', !(await pw.textContent(row('lower'))).includes('ya es de') && JSON.stringify(stored()) === '{"duplicate":"Ctrl+K"}');
      await change('publish', 'Control+s');
      await pw.click(`${row('publish')} [data-part="use"]`);
      ok('«Usarla aquí» se la quita a Guardar', !!(await same({ duplicate: 'Ctrl+K', publish: 'Ctrl+S', save: '' })), JSON.stringify(stored()));
      ok('…y la lista lo dice', !!(await until(async () => (await key('save')) === '—' && (await key('publish')) === 'Ctrl+S', 3000)));
      await openMenu(s, 'file');
      ok('…y el menú Archivo', !(await s.popup.$('[data-order="save"] kbd')) && (await s.popup.textContent('[data-order="publish"] kbd')) === 'Ctrl+S');
      await s.popup.keyboard.press('Escape');
      await pw.click(`${row('save')} [data-part="reset"]`);
      ok('volver a la de fábrica pregunta si ya es de otra', (await pw.textContent(row('save'))).includes('ya es de «Publicar»'), await pw.textContent(row('save')));
      await pw.click(`${row('save')} [data-part="use"]`);
      ok('…y se la devuelve', !!(await same({ duplicate: 'Ctrl+K', publish: '' })) || !!(await same({ duplicate: 'Ctrl+K' })), JSON.stringify(stored()));

      // Lo que no vale.
      await change('lower', 'Control+c');
      ok('una tecla fija no se puede dar', (await pw.textContent(row('lower'))).includes('es una tecla fija (Copiar)'), await pw.textContent(row('lower')));
      await pw.keyboard.press('k');
      ok('ni una letra sola', (await pw.textContent(row('lower'))).includes('no se puede usar'), await pw.textContent(row('lower')));
      await pw.keyboard.press('Backspace');
      ok('Retroceso la deja sin atajo', !!(await until(() => stored().lower === '', 4000)), JSON.stringify(stored()));

      // Una orden que no tenía tecla, desde el lienzo; y sigue valiendo tras recargarlo.
      await change('layout_code', 'Alt+F6');
      await until(() => stored().layout_code === 'Alt+F6', 4000);
      await change('layout_below', 'Control+Shift+F6');
      await until(() => stored().layout_below === 'Ctrl+Shift+F6', 4000);
      await s.canvas.click('h1');
      await s.canvas.keyboard.press('F5');
      await until(() => s.canvas.$('h1'), 4000);
      await new Promise((r) => setTimeout(r, 500));
      await s.canvas.keyboard.press('Alt+F6');
      const layout = () => { try { return JSON.parse(fs.readFileSync(config, 'utf8')).prefs.layout; } catch (_) { return null; } };
      ok('una orden sin tecla de fábrica, con la suya, desde el lienzo recargado', !!(await until(() => layout() === 'code', 4000)), String(layout()));
      await s.code.focus('#src');
      await s.code.keyboard.press('Control+Shift+F6');
      ok('…y otra desde el código', !!(await until(() => layout() === 'below', 4000)), String(layout()));

      await pw.click('#sc-reset');
      await pw.click('#sc-reset-yes');
      ok('Restablecer todos', !!(await same({})) && !!(await until(async () => (await key('duplicate')) === 'Ctrl+D', 3000)), JSON.stringify(stored()));
      await pw.keyboard.press('Escape').catch(() => {});   // la ventana se cierra con la tecla
    } finally { await close(s); }
  },
};
