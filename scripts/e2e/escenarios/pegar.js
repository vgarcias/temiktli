// Pegar en la página, con un elemento elegido, texto de otro programa. La tecla y el portapapeles son
// fabricados: el de quien ejecuta las pruebas ni se lee ni se toca.
const fs = require('fs');
const path = require('path');

module.exports = {
  nombre: 'pegar',
  async run(site, { APP, APP_DIR, close, codeText, launch, ok, until }) {
    console.log('\n● Pegar texto en la página (pegar.html)');
    fs.writeFileSync(path.join(site, 'pegar.html'), '<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>P</title>\n</head>\n<body>\n<h1>Uno</h1>\n<h2>Dos <em>tres</em></h2>\n<ul><li>punto</li></ul>\n<table><tbody><tr><td>celda</td></tr></tbody></table>\n</body>\n</html>\n');
    fs.rmSync(path.join(APP_DIR, 'data'), { recursive: true, force: true });
    const s = await launch(APP, path.join(site, 'pegar.html'), site);
    const status = () => s.toolbar.textContent('#status');
    const has = (part) => until(async () => (await codeText(s)).includes(part), 4000);
    // `text` null: el sistema no tiene nada que dar y no llega ningún `paste`.
    const paste = (text, shiftKey = false) => s.canvas.evaluate(([value, shift]) => {
      const key = new KeyboardEvent('keydown', { key: shift ? 'V' : 'v', code: 'KeyV', ctrlKey: true, shiftKey: shift, bubbles: true, cancelable: true });
      document.body.dispatchEvent(key);
      if (value === null) return key.defaultPrevented;
      const data = new DataTransfer();
      data.setData('text/plain', value);
      // Con Mayús puede llegar dos veces: cuenta una.
      for (let i = 0; i < (shift ? 2 : 1); i++) document.body.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }));
      return key.defaultPrevented;
    }, [text, shiftKey]);
    try {
      await until(() => s.canvas.$('h1'));
      await s.canvas.click('h1');
      const before = await codeText(s);
      await paste('  \r\n ');
      ok('solo blancos: nada que pegar', !!(await until(async () => /Nada que pegar/.test(await status()), 3000)), await status());
      await paste('a < b\r\nsigue\r\n\r\notro');
      ok('Ctrl+V sin nada copiado pega el texto en párrafos', await has('<h1>Uno</h1><p>a &lt; b<br>sigue</p>\n<p>otro</p>'), await codeText(s));
      ok('…se ve en la página', !!(await until(() => s.canvas.evaluate(() => document.querySelectorAll('p').length === 2), 3000)));
      await s.canvas.keyboard.press('Control+z');
      ok('…y se deshace de una vez', !!(await until(async () => (await codeText(s)) === before, 3000)));

      await s.canvas.click('h2', { position: { x: 5, y: 10 } });
      await s.canvas.keyboard.press('Control+c');
      await until(async () => /opiado/.test(await status()), 3000);
      await s.canvas.click('h1');
      await paste('de fuera');
      ok('con un elemento copiado, Ctrl+V pega el elemento', await has('<h1>Uno</h1><h2>Dos <em>tres</em></h2>') && !(await codeText(s)).includes('de fuera'), await codeText(s));
      await s.canvas.keyboard.press('Control+z');
      await until(async () => (await codeText(s)) === before, 3000);
      await s.canvas.click('h1');
      await paste(null);
      ok('…también si el sistema no tiene nada', await has('<h1>Uno</h1><h2>Dos <em>tres</em></h2>'));
      await s.canvas.keyboard.press('Control+z');
      await until(async () => (await codeText(s)) === before, 3000);
      await s.canvas.click('h1');
      await paste('de fuera', true);
      ok('…y Ctrl+Mayús+V, el texto, una vez', await has('<h1>Uno</h1><p>de fuera</p>\n<h2>'), await codeText(s));
      await s.canvas.keyboard.press('Control+z');
      await until(async () => (await codeText(s)) === before, 3000);

      for (const [sel, name] of [['li', 'una lista'], ['td', 'una tabla'], ['h2 em', 'un título']]) {
        await s.canvas.click(sel);
        await paste('x', true);
        ok(`en ${name} avisa y no cambia nada`, !!(await until(async () => /párrafo suelto/.test(await status()), 3000)) && (await codeText(s)) === before, await status());
        await s.canvas.click('h1');
        await paste(' ', true);
        await until(async () => /Nada/.test(await status()), 3000);
      }

      // Al editar un texto, pegar sigue siendo del texto.
      await s.canvas.dblclick('h1');
      await until(() => s.canvas.evaluate(() => document.querySelector('h1').isContentEditable), 3000);
      await s.canvas.keyboard.press('End');
      await paste(' y más', true);
      await s.canvas.keyboard.press('Enter');
      ok('editando un texto, va dentro de él y sin párrafos', !(await codeText(s)).includes('<p>'), await codeText(s));
    } finally { await close(s); }
  },
};
