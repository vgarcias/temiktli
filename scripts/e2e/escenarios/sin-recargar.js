// Un cambio del documento entero (deshacer, rehacer, pegar, escribir en el código) pone el cuerpo nuevo sin
// recargar el lienzo: ninguna tecla se pierde, y queda igual que recién cargado.
const fs = require('fs');
const path = require('path');

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

module.exports = {
  nombre: 'sin-recargar',
  async run(site, { APP, APP_DIR, close, codeText, launch, ok, until }) {
    console.log('\n● Cambiar el documento sin recargar el lienzo (cuerpo.html, cuerpo.aspx)');
    fs.rmSync(path.join(APP_DIR, 'data'), { recursive: true, force: true });
    fs.writeFileSync(path.join(site, 'cuerpo.css'), 'h1 { color: rgb(1, 2, 3) }\nbody.k p { margin: 3px }\n');
    const rows = '<div class="a"><p class="q">texto <b>x</b></p></div>\n';
    const BODY = `<h1>Uno</h1>
<noscript><p>sin script</p></noscript><template><p>molde</p></template>
<svg width="20" height="20" viewBox="0 0 20 20"><circle cx="10" cy="10" r="8" fill="red"></circle></svg>
<table><tr><td>a<td>b</table><form action="x"><input value="v"><select><option>1<option selected>2</select><textarea>
 t</textarea></form><pre>

 dos</pre>
<img src="no.png" onerror="document.title='malo'"><script>document.title = 'malo';</script>
`;
    const PAGES = {
      'cuerpo.html': `<!DOCTYPE html>\n<html lang="es">\n<head>\n<title>R</title>\n<link rel="stylesheet" href="cuerpo.css">\n</head>\n<body class="k" onclick="document.title='malo'">\n${BODY}</body>\n</html>\n`,
      'cuerpo.aspx': `<%@ Page Language="C#" %>\n<html>\n<head>\n<title>R</title>\n</head>\n<body class="k">\n${BODY}<asp:Label ID="L" runat="server" Text='<%# Eval("n") %>' />\n</body>\n</html>\n`,
      'cuerpo-grande.html': `<!DOCTYPE html>\n<html lang="es">\n<head>\n<title>R</title>\n</head>\n<body>\n<h1>Uno</h1>\n${rows.repeat(1500)}</body>\n</html>\n`,
    };
    for (const [name, src] of Object.entries(PAGES)) {
      const file = path.join(site, name);
      fs.writeFileSync(file, src);
      const s = await launch(APP, file, site);
      const big = name.includes('grande');
      const has = (part, ms = 6000) => until(async () => (await codeText(s)).includes(part), ms);
      const mark = () => s.canvas.evaluate(() => { window.__same = 1; });
      const same = () => s.canvas.evaluate(() => window.__same === 1).catch(() => false);
      const paste = (text) => s.canvas.evaluate((value) => {
        document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'v', code: 'KeyV', ctrlKey: true, bubbles: true, cancelable: true }));
        const data = new DataTransfer();
        data.setData('text/plain', value);
        document.body.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }));
      }, text);
      // Dos atajos separados `ms`, sin esperar a que la página atienda el primero. Con Ctrl mantenido: si
      // cada uno lo pulsara y soltara, solapados, la segunda letra podría llegar sin él.
      const both = async (a, ms, b) => {
        await s.canvas.keyboard.down('Control');
        const first = s.canvas.keyboard.press(a).catch(() => {});
        await sleep(ms);
        await s.canvas.keyboard.press(b).catch(() => {});
        await first;
        await s.canvas.keyboard.up('Control');
      };
      // Elementos, atributos, textos y estilos calculados. Los números y lo que añade el editor, no.
      const picture = () => s.canvas.evaluate(() => {
        const out = [];
        const walk = (n) => {
          if (n.nodeType !== 1) { out.push(n.nodeType + ':' + n.data); return; }
          if (n.hasAttribute('data-tk-overlay') || /^tk-/.test(n.id)) return;
          const cs = getComputedStyle(n);
          out.push(n.namespaceURI + n.nodeName + [...n.attributes].map((a) => a.name + '=' + a.value).sort().join() + '|' + ['color', 'display', 'margin', 'width', 'font', 'backgroundColor'].map((k) => cs[k]).join());
          n.childNodes.forEach(walk);
          if (n.content) n.content.childNodes.forEach(walk);
        };
        walk(document.documentElement);
        return out.join('\n');
      });
      try {
        await until(() => s.canvas.$('h1'));
        await sleep(500);
        await s.canvas.click('h1');
        await mark();
        await paste('hola');
        ok(`${name}: pegar no recarga el lienzo`, !!(await has('<p>hola</p>')) && !!(await until(() => s.canvas.evaluate(() => [...document.querySelectorAll('p')].some((p) => p.textContent === 'hola')), 4000)) && await same());

        // Rehacer y guardar, pulsados en cualquier momento tras deshacer.
        const waits = big ? [0, 60, 150, 300, 450] : [0, 10, 20, 25, 30, 35, 40, 50, 60, 80, 120, 200, 400];
        const lost = [];
        for (const ms of waits) {
          await both('z', ms, 'y');
          await sleep(big ? 900 : 350);
          const redone = await has('<p>hola</p>', 2500);
          if (!redone) { lost.push(`Ctrl+Y a los ${ms} ms`); await s.canvas.keyboard.press('Control+y'); await has('<p>hola</p>'); }
        }
        ok('…ningún Ctrl+Y se pierde tras deshacer', lost.length === 0, lost.join(', '));
        if (!big) {
          lost.length = 0;
          for (const ms of waits) {
            fs.writeFileSync(file, fs.readFileSync(file));
            const there = (await codeText(s)).includes('<p>hola</p>');
            await both(there ? 'z' : 'y', ms, 's');
            if (!(await until(() => fs.readFileSync(file, 'utf8').includes('<p>hola</p>') !== there, 2500))) { lost.push(`Ctrl+S a los ${ms} ms`); await s.canvas.keyboard.press('Control+s'); await sleep(500); }
            await sleep(200);
          }
          ok('…ni ningún Ctrl+S', lost.length === 0, lost.join(', '));
          if (!(await codeText(s)).includes('<p>hola</p>')) { await s.canvas.keyboard.press('Control+y'); await has('<p>hola</p>'); }
        }
        ok('…y el lienzo sigue siendo el mismo', await same());

        await s.canvas.click('h1');
        const now = await picture();
        await s.canvas.keyboard.press('F5');
        await until(async () => !(await same()) && !!(await s.canvas.$('h1').catch(() => null)), 6000);
        await sleep(600);
        const fresh = await picture();
        const at = now.split('\n').findIndex((l, i) => l !== fresh.split('\n')[i]);
        ok('…igual que recién recargado', now === fresh, at < 0 ? '' : `${now.split('\n')[at]} ≠ ${fresh.split('\n')[at]}`);
        ok('…sin ejecutar nada de la página', (await s.canvas.title()) === 'R', await s.canvas.title());

        if (big) {
          await s.canvas.evaluate(() => window.scrollTo(0, 5000));
          await sleep(300);
          await mark();
          await s.canvas.keyboard.press('Control+z');
          await until(async () => !(await codeText(s)).includes('<p>hola</p>'), 6000);
          await sleep(500);
          const y = await s.canvas.evaluate(() => window.scrollY);
          ok('…y no se mueve de sitio', y === 5000 && await same(), String(y));
          continue;
        }

        // Lo elegido y los clics siguen valiendo con el cuerpo nuevo.
        await mark();
        await s.canvas.click('h1');
        await s.canvas.keyboard.press('Control+z');
        await until(async () => !(await codeText(s)).includes('<p>hola</p>'), 4000);
        await s.canvas.click('pre');
        ok('…se puede elegir en él', !!(await until(() => s.panel.$eval('#path .crumb.cur', (c) => /^pre/.test(c.textContent)).catch(() => false), 3000)));
        await s.canvas.click('h1');
        await paste('otra');
        ok('…y volver a pegar', !!(await has('<h1>Uno</h1><p>otra</p>')) && await same(), await codeText(s));

        // La página se recarga sola (un `meta refresh`) después de un cambio: lo que se escriba en ella vale.
        await s.canvas.evaluate(() => { location.reload(); }).catch(() => {});
        await until(async () => !(await same()) && !!(await s.canvas.$('h1').catch(() => null)), 5000);
        await sleep(500);
        await s.canvas.dblclick('h1');
        await until(() => s.canvas.evaluate(() => document.querySelector('h1').isContentEditable), 3000);
        await s.canvas.keyboard.press('Control+a');
        await s.canvas.keyboard.type('Escrito');
        await s.canvas.evaluate(() => document.activeElement.blur());
        ok('…tras recargarse sola, lo escrito en el lienzo llega al documento', !!(await has('<h1>Escrito</h1>', 3000)), await codeText(s));
        // Intenta irse sola a otra página del sitio: se queda en la que se edita, y los cambios se ven en ella.
        fs.writeFileSync(path.join(site, 'ajena.html'), '<!DOCTYPE html><title>Ajena</title><style>h1{color:rgb(7,7,7)}</style><h1>Ajena</h1>');
        await s.canvas.evaluate(() => { location.href = 'ajena.html'; }).catch(() => {});
        await sleep(600);
        ok('…no se va sola a otra página', await s.canvas.evaluate(() => document.title === 'R').catch(() => false));
        // El texto y, el que cambia el documento entero, el pegado.
        for (let i = 0; i < 2; i++) await s.panel.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'Undo' })));
        ok('…y los cambios se siguen viendo en la suya', !!(await until(() => s.canvas.evaluate(() => document.title === 'R' && document.querySelector('h1').textContent === 'Uno' && getComputedStyle(document.querySelector('h1')).color !== 'rgb(7, 7, 7)').catch(() => false), 5000)));
        await sleep(400);
        await mark();

        // Escribiendo en el código, igual; en la cabecera, se recarga.
        const type = async (before, text) => {
          await s.code.evaluate(([b, t]) => {
            const a = document.querySelector('#src');
            a.focus();
            const i = a.value.indexOf(b);
            a.setSelectionRange(i, i);
            document.execCommand('insertText', false, t);
          }, [before, text]);
        };
        await type('</body>', '<h3>nuevo</h3>');
        ok('…escribir en el código no lo recarga', !!(await until(() => s.canvas.$('h3'), 5000)) && await same());
        await type('</head>', '<style>h3{color:rgb(9,9,9)}</style>');
        ok('…y en la cabecera sí, y se ve', !!(await until(() => s.canvas.evaluate(() => { const h = document.querySelector('h3'); return h && getComputedStyle(h).color === 'rgb(9, 9, 9)'; }).catch(() => false), 5000)) && !(await same()));
      } finally { await close(s); }
    }
  },
};
