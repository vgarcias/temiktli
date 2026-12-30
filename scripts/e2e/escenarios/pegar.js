// Pegar en la página, con un elemento elegido, texto de otro programa. La tecla y el portapapeles son
// fabricados: el de quien ejecuta las pruebas ni se lee ni se toca.
const fs = require('fs');
const path = require('path');

const RICH = `<html><head><style>p.MsoNormal{mso-style-parent:""}</style></head><body><!--StartFragment--><h2><span style='font-size:16pt'>Noticia<o:p></o:p></span></h2>
<p class=MsoNormal align=center style='text-align:center'><b>Clase A</b> &lt;% x %&gt;<o:p></o:p></p>
<p class=MsoListParagraph style='mso-list:l0 level1 lfo1'><![if !supportLists]><span style='mso-list:Ignore'>·<span>&nbsp; </span></span><![endif]>uno</p>
<p class=MsoListParagraph style='mso-list:l0 level2 lfo1'><![if !supportLists]><span style='mso-list:Ignore'>o<span>&nbsp; </span></span><![endif]>dos</p>
<table class=MsoTableGrid border=1><tr><td colspan=2 style='width:200pt'><p align=center style='text-align:center'>Final</p></td></tr><tr><td width=50><p>1</p></td><td width=150><p>2</p></td></tr></table>
<p class=MsoNormal><img src="file:///C:/a.png"></p><!--EndFragment--></body></html>`;
const CLEAN = `<h2>Noticia</h2>
<p style="text-align:center"><strong>Clase A</strong> &lt;% x %&gt;</p>
<ul>
  <li>uno
    <ul>
      <li>dos</li>
    </ul>
  </li>
</ul>
<table>
  <tbody>
    <tr><td colspan="2" style="text-align:center">Final</td></tr>
    <tr><td style="width:25%">1</td><td style="width:75%">2</td></tr>
  </tbody>
</table>`;

// Cada cambio del documento recarga el lienzo, y una tecla que llega mientras tanto se pierde: se espera a
// que la misma página siga ahí un momento después.
async function quiet(s) {
  for (let i = 0; i < 20; i++) {
    await s.canvas.evaluate(() => { window.__quiet = 1; }).catch(() => {});
    await new Promise((r) => setTimeout(r, 300));
    if (await s.canvas.evaluate(() => window.__quiet === 1 && document.readyState === 'complete').catch(() => false)) return;
  }
}
const press = async (s, key) => { await quiet(s); await s.canvas.keyboard.press(key); };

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
    const paste = async (text, shiftKey = false, html = null) => (await quiet(s), s.canvas.evaluate(([value, shift, rich]) => {
      const key = new KeyboardEvent('keydown', { key: shift ? 'V' : 'v', code: 'KeyV', ctrlKey: true, shiftKey: shift, bubbles: true, cancelable: true });
      document.body.dispatchEvent(key);
      if (value === null) return key.defaultPrevented;
      const data = new DataTransfer();
      data.setData('text/plain', value);
      if (rich !== null) data.setData('text/html', rich);
      // Con Mayús puede llegar dos veces: cuenta una.
      for (let i = 0; i < (shift ? 2 : 1); i++) document.body.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }));
      return key.defaultPrevented;
    }, [text, shiftKey, html]));
    try {
      await until(() => s.canvas.$('h1'));
      await s.canvas.click('h1');
      const before = await codeText(s);
      await paste('  \r\n ');
      ok('solo blancos: nada que pegar', !!(await until(async () => /Nada que pegar/.test(await status()), 3000)), await status());
      await paste('a < b\r\nsigue\r\n\r\notro');
      ok('Ctrl+V sin nada copiado pega el texto en párrafos', await has('<h1>Uno</h1><p>a &lt; b<br>sigue</p>\n<p>otro</p>'), await codeText(s));
      ok('…se ve en la página', !!(await until(() => s.canvas.evaluate(() => document.querySelectorAll('p').length === 2), 3000)));
      await press(s, 'Control+z');
      ok('…y se deshace de una vez', !!(await until(async () => (await codeText(s)) === before, 3000)));

      await s.canvas.click('h2', { position: { x: 5, y: 10 } });
      await s.canvas.keyboard.press('Control+c');
      await until(async () => /opiado/.test(await status()), 3000);
      await s.canvas.click('h1');
      await paste('de fuera');
      ok('con un elemento copiado, Ctrl+V pega el elemento', await has('<h1>Uno</h1><h2>Dos <em>tres</em></h2>') && !(await codeText(s)).includes('de fuera'), await codeText(s));
      await press(s, 'Control+z');
      await until(async () => (await codeText(s)) === before, 3000);
      await s.canvas.click('h1');
      await paste(null);
      ok('…también si el sistema no tiene nada', await has('<h1>Uno</h1><h2>Dos <em>tres</em></h2>'));
      await press(s, 'Control+z');
      await until(async () => (await codeText(s)) === before, 3000);
      await s.canvas.click('h1');
      await paste('de fuera', true);
      ok('…y Ctrl+Mayús+V, el texto, una vez', await has('<h1>Uno</h1><p>de fuera</p>\n<h2>'), await codeText(s));
      await press(s, 'Control+z');
      await until(async () => (await codeText(s)) === before, 3000);

      for (const [sel, name] of [['li', 'una lista'], ['td', 'una tabla'], ['h2 em', 'un título']]) {
        await s.canvas.click(sel);
        await paste('x', true);
        ok(`en ${name} avisa y no cambia nada`, !!(await until(async () => /párrafo suelto/.test(await status()), 3000)) && (await codeText(s)) === before, await status());
        await s.canvas.click('h1');
        await paste(' ', true);
        await until(async () => /Nada/.test(await status()), 3000);
      }

      // Con formato: lo que deja un procesador de textos. Lo copiado en Temiktli sigue yendo antes.
      await s.canvas.click('h1');
      await paste('x', false, RICH);
      ok('con un elemento copiado en Temiktli, va ese y no el formato', await has('<h1>Uno</h1><h2>Dos') && !(await codeText(s)).includes('Noticia'), await codeText(s));
      await press(s, 'Control+z');
      await until(async () => (await codeText(s)) === before, 3000);
      await s.canvas.click('h1');
      await paste('solo texto', true, RICH);
      ok('Ctrl+Mayús+V deja fuera el formato', await has('<h1>Uno</h1><p>solo texto</p>\n<h2>'), await codeText(s));
      await press(s, 'Control+z');
      await until(async () => (await codeText(s)) === before, 3000);

      // Al editar un texto, pegar sigue siendo del texto.
      await s.canvas.dblclick('h1');
      await until(() => s.canvas.evaluate(() => document.querySelector('h1').isContentEditable), 3000);
      await s.canvas.keyboard.press('End');
      await paste(' y más', false, '<table><tr><td>no</td></tr></table>');
      await s.canvas.evaluate(() => document.activeElement.blur());
      await has('<h1>Uno y más</h1>');
      ok('editando un texto, va dentro de él y sin formato', (await codeText(s)).includes('<h1>Uno y más</h1>') && !/<p>|<td>no/.test(await codeText(s)), await codeText(s));
    } finally { await close(s); }

    // Sin nada copiado en Temiktli, en una página normal y en una de servidor: se guarda y lo demás no cambia.
    const PAGES = {
      'rico.html': '<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>R</title>\n</head>\n<body>\n<h1>Uno</h1>\n<UL><li>punto</UL>\n</body>\n</html>\n',
      'rico.aspx': '<%@ Page Language="C#" MasterPageFile="~/S.master" %>\r\n<asp:Content ID="C1" ContentPlaceHolderID="M" runat="server">\r\n<h1>Uno</h1>\r\n<asp:Label ID="L" runat="server" Text=\'<%# Eval("n") %>\' />\r\n<TABLE border=1><tr><td>a</td></tr></TABLE>\r\n</asp:Content>\r\n',
    };
    for (const [name, src] of Object.entries(PAGES)) {
      const file = path.join(site, name);
      fs.writeFileSync(file, src);
      const s = await launch(APP, file, site);
      const status = () => s.toolbar.textContent('#status');
      const paste = async (text, html) => (await quiet(s), s.canvas.evaluate(([value, rich]) => {
        document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'v', code: 'KeyV', ctrlKey: true, bubbles: true, cancelable: true }));
        const data = new DataTransfer();
        data.setData('text/plain', value);
        data.setData('text/html', rich);
        document.body.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }));
      }, [text, html]));
      try {
        await until(() => s.canvas.$('h1'));
        await s.canvas.click('h1');
        const before = await codeText(s);
        await paste('', '<img src="file:///C:/a.png">');
        ok(`${name}: solo imágenes, lo dice y no cambia nada`, !!(await until(async () => /solo tiene imágenes/.test(await status()), 3000)) && (await codeText(s)) === before, await status());
        await paste('Noticia', RICH);
        ok(`${name}: pega el formato, la lista y la tabla`, !!(await until(async () => (await codeText(s)).includes('<h1>Uno</h1>' + CLEAN), 5000)), await codeText(s));
        ok('…dice que falta una imagen', /Falta 1 imagen/.test(await status()), await status());
        ok('…se ve en la página', !!(await until(() => s.canvas.evaluate(() => document.querySelectorAll('ul ul li').length === 1 && document.querySelector('td[colspan="2"]') && getComputedStyle(document.querySelector('td[colspan="2"]')).textAlign === 'center'), 4000)));
        await press(s, 'Control+z');
        ok('…se deshace de una vez', !!(await until(async () => (await codeText(s)) === before, 4000)));
        await press(s, 'Control+y');
        ok('…se rehace', !!(await until(async () => (await codeText(s)).includes('Noticia'), 4000)), await status());
        await press(s, 'Control+s');
        const eol = src.includes('\r\n') ? '\r\n' : '\n';
        const want = src.replace('<h1>Uno</h1>', () => '<h1>Uno</h1>' + CLEAN.replace(/\n/g, eol));
        ok('…y al guardar, el resto queda igual', !!(await until(() => fs.readFileSync(file, 'utf8') === want, 5000)), JSON.stringify(fs.readFileSync(file, 'utf8')));
      } finally { await close(s); }
    }
  },
};
