// El corrector ortográfico: marca en el código y en el lienzo sin tocar lo guardado, y corrige
// desde los dos sitios. El diccionario es uno diminuto escrito aquí.
const fs = require('fs');
const path = require('path');

module.exports = {
  nombre: 'corrector',
  async run(site, { APP, APP_DIR, close, codeText, launch, ok, sleep, toolPage, until }) {
    console.log('\n● Corrector ortográfico');
    const data = path.join(APP_DIR, 'data');
    const dics = path.join(data, 'dictionaries');
    fs.mkdirSync(dics, { recursive: true });
    fs.writeFileSync(path.join(dics, 'es_ES.aff'), Buffer.from('SET ISO8859-1\nTRY aoesrnidlctumpbgvqhfzjxwkyñáéíóú\n', 'latin1'));
    const words = ['hola', 'mundo', 'texto', 'una', 'de', 'prueba', 'foto', 'página', 'con', 'mañana', 'el', 'la', 'fin', 'Cabecero'];
    fs.writeFileSync(path.join(dics, 'es_ES.dic'), Buffer.from(words.length + '\n' + words.join('\n') + '\n', 'latin1'));

    const PAGE = ['<!DOCTYPE html>', '<html lang="es">', '<head><meta charset="utf-8"><title>Prueba</title>',
      '<style>p { color: black; }</style></head>', '<body>',
      '<p id="uno">hola <b>mundo</b> texot de prueba</p>',
      '<p id="dos">ma&ntilde;ana una pruba <code>zzz</code> <span translate="no">qqq</span></p>',
      '<p lang="en">wrod</p>', '<img src="x.png" alt="fotto"> http://ejemplo.com/yyy a@b.com h2o', '</body>', '</html>', ''].join('\r\n');
    const file = path.join(site, 'ortografia.html');
    fs.writeFileSync(file, PAGE);
    const disk = () => fs.readFileSync(file, 'utf8');

    const s = await launch(APP, file, site);
    const post = (msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
    const inCode = () => s.code.$$eval('#spc mark.sp', (m) => m.map((x) => x.textContent).sort().join(' '));
    const inCanvas = () => s.canvas.evaluate(() => {
      const h = window.CSS && CSS.highlights && CSS.highlights.get('tk-spell');
      return h ? [...h].map((r) => r.toString()).sort().join(' ') : '';
    });
    const setSpell = async (on) => {
      await post({ type: 'OpenPreferences' });
      const prefs = await until(async () => {
        for (const p of s.browser.contexts().flatMap((c) => c.pages())) {
          if (await p.evaluate(() => !!document.getElementById('p-spell')).catch(() => false)) return p;
        }
        return null;
      }, 8000);
      await sleep(600);
      const codes = await prefs.$$eval('#p-spell_lang option', (o) => o.map((x) => x.value).join(','));
      await prefs.evaluate((v) => { const i = document.getElementById('p-spell'); i.checked = v; i.dispatchEvent(new Event('change', { bubbles: true })); }, on);
      await sleep(600);
      await post({ type: 'ClosePreferences' });
      await sleep(500);
      return codes;
    };
    // Botón derecho en el código sobre `word` (la primera vez que aparece).
    const codeRight = (word) => s.code.evaluate((w) => {
      const ta = document.getElementById('src');
      ta.focus();
      const at = ta.value.indexOf(w) + 1;
      ta.setSelectionRange(at, at);
      ta.dispatchEvent(new MouseEvent('contextmenu', { button: 2, clientX: 80, clientY: 80, bubbles: true, cancelable: true }));
    }, word);
    const codeMenu = () => until(() => s.code.$$eval('#spm:not([hidden]) button', (b) => b.length && b.map((x) => x.textContent)), 5000);
    // Botón derecho en el lienzo sobre la palabra marcada `word`.
    const canvasRight = async (word) => {
      const at = await s.canvas.evaluate((w) => {
        const r = [...CSS.highlights.get('tk-spell')].find((x) => x.toString() === w).getBoundingClientRect();
        return { x: r.x + r.width / 2, y: r.y + r.height / 2 };
      }, word);
      await s.canvas.mouse.click(at.x, at.y, { button: 'right' });
      return until(async () => {
        const list = await s.popup.$$eval('#m-spell:not([hidden]) #spell-list .item', (b) => b.map((x) => x.textContent));
        return list.length && list;
      }, 5000);
    };

    try {
      await until(() => s.canvas.$('#uno'));
      await sleep(1500);
      ok('apagado de serie: no marca nada', (await inCode()) === '' && (await inCanvas()) === '');

      const codes = await setSpell(true);
      ok('Preferencias enseña los diccionarios que hay', codes === ',es_ES', codes);
      const BAD = 'fotto pruba texot';
      ok('el código marca solo texto, alt y title', await until(async () => (await inCode()) === BAD, 6000), await inCode());
      ok('el lienzo marca las del texto', await until(async () => (await inCanvas()) === 'pruba texot', 6000), await inCanvas());
      ok('marcar no toca el DOM', (await s.canvas.$$eval('#uno *', (e) => e.length)) === 1);
      await s.code.focus('#src');
      await s.code.keyboard.press('Control+s');
      await sleep(800);
      ok('guardar con el corrector no cambia ni un byte', disk() === PAGE);

      // Desde el código: un solo paso de deshacer y el resto igual.
      const before = await codeText(s);
      await codeRight('texot');
      const menu = await codeMenu();
      ok('el menú del código sugiere', menu && menu.includes('texto'), JSON.stringify(menu));
      await s.code.click('#spm button:text-is("texto")');
      ok('corregir en el código cambia solo la palabra', await until(async () => (await codeText(s)) === before.replace('texot', 'texto'), 3000), await codeText(s));
      await sleep(900);
      await s.code.focus('#src');
      await s.code.keyboard.press('Control+z');
      ok('…y se deshace de una vez', await until(async () => (await codeText(s)) === before, 3000), await codeText(s));
      await sleep(1200);

      // Con el ratón de verdad, sobre el subrayado.
      await until(async () => (await inCode()) === BAD, 6000);
      const spot = await s.code.evaluate(() => {
        const r = [...document.querySelectorAll('#spc mark.sp')].find((m) => m.textContent === 'texot').getBoundingClientRect();
        return { x: r.x + r.width / 2, y: r.y + r.height / 2 };
      });
      await s.code.mouse.click(spot.x, spot.y, { button: 'right' });
      const real = await codeMenu();
      ok('el botón derecho sobre el subrayado abre sus sugerencias', real && real.includes('texto'), JSON.stringify(real));
      await s.code.keyboard.press('Escape');
      await s.canvas.screenshot({ path: path.join(APP_DIR, '..', 'lienzo.png') });
      await s.code.screenshot({ path: path.join(APP_DIR, '..', 'codigo.png') });

      // Desde el lienzo, con el archivo de CRLF y una entidad en el mismo párrafo.
      await until(async () => (await inCanvas()) === 'pruba texot', 6000);
      const list = await canvasRight('pruba');
      ok('el menú del lienzo sugiere', list && list.includes('prueba'), JSON.stringify(list));
      await s.popup.click('#spell-list .item:has-text("prueba")');
      ok('corregir en el lienzo se ve en el código', await until(async () => (await codeText(s)) === before.replace('pruba', 'prueba'), 5000), await codeText(s));
      await s.code.focus('#src');
      await s.code.keyboard.press('Control+s');
      ok('…y al guardar solo cambia esa palabra', await until(() => disk() === PAGE.replace('pruba', 'prueba'), 5000), JSON.stringify(disk()));
      await s.canvas.click('#uno');
      await s.canvas.keyboard.press('Control+z');
      ok('…en un paso de deshacer', await until(async () => (await codeText(s)) === before, 5000), await codeText(s));

      // Añadir al diccionario.
      await until(async () => (await inCode()) === BAD, 6000);
      await codeRight('fotto');
      await codeMenu();
      await s.code.click('#spm button:text-is("Añadir al diccionario")');
      ok('«Añadir al diccionario» quita la marca', await until(async () => (await inCode()) === 'pruba texot', 6000), await inCode());
      const personal = path.join(data, 'spell-personal.txt');
      ok('…y va a su archivo', fs.existsSync(personal) && fs.readFileSync(personal, 'utf8') === 'fotto\n');

      // Al escribir, la marca sigue a la palabra y la nueva se revisa al parar.
      await s.code.evaluate(() => {
        const ta = document.getElementById('src');
        ta.focus();
        const at = ta.value.indexOf('hola');
        ta.setSelectionRange(at, at);
      });
      await s.code.keyboard.type('qwe ', { delay: 30 });
      ok('lo recién escrito se revisa', await until(async () => (await inCode()) === 'pruba qwe texot', 6000), await inCode());

      await setSpell(false);
      ok('apagado, no queda ninguna marca', await until(async () => (await inCode()) === '' && (await inCanvas()) === '', 6000), (await inCode()) + '|' + (await inCanvas()));

      // Una zona fija de plantilla: se marca, pero corregir desde el lienzo se rechaza.
      await setSpell(true);
      await post({ type: 'OpenPath', path: 'index.html' });
      await until(() => s.canvas.$('h1'));
      const locked = await codeText(s);
      const marked = await until(async () => (await inCanvas()).includes('Cabecera'), 6000);
      if (marked) {
        await canvasRight('Cabecera');
        const first = await s.popup.$('#spell-list .item');
        const label = await first.textContent();
        if (label !== 'Añadir al diccionario') await first.click();
        await sleep(1500);
      }
      ok('lo que fija la plantilla no se corrige', marked && (await codeText(s)) === locked, await s.toolbar.textContent('#status'));
    } finally { await close(s); }
  },
};
