// Una página de servidor de más de 3 millones de caracteres (incidencia 2): se pliega, se resalta la
// pareja de cada etiqueta y se deshace después de plegar. La lectura va a trozos: aquí también se corta.
const fs = require('fs');
const path = require('path');

module.exports = {
  nombre: 'muy-grande',
  async run(site, { APP, close, codeCaret, codeText, launch, ok, sleep, until }) {
    console.log('\n● Una página de más de 3 millones de caracteres');
    const row = (i) => `<tr id="f${i}">\n  <td><asp:Label ID="l${i}" runat="server" Text='<%# Eval("n") %>' /></td>\n  <td><b>x${i}</b> texto</td>\n</tr>`;
    const src = '<%@ Page Language="C#" %>\n<html>\n<body>\n<form id="form1" runat="server">\n<asp:Panel ID="p1" runat="server">\n<table>\n'
      + Array.from({ length: 26000 }, (_, i) => row(i)).join('\n') + '\n</table>\n</asp:Panel>\n</form>\n</body>\n</html>\n';
    fs.writeFileSync(path.join(site, 'n.aspx'), src);
    ok('la página pasa de 3 millones', src.length > 3000000, `${src.length}`);
    const s = await launch(APP, path.join(site, 'n.aspx'), site);
    try {
      await until(async () => (await codeText(s)).length === src.length, 60000);
      const line = src.slice(0, src.indexOf('<asp:Panel')).split('\n').length;
      const pairs = () => s.code.$$eval('#mkc mark.pair', (ms) => ms.map((m) => m.textContent).join());
      const arrow = (n) => s.code.$eval('#ga', (g, i) => g.textContent.split('\n')[i - 1], n);
      const clickArrow = (n) => s.code.evaluate((i) => {
        const ta = document.getElementById('src'), top = ta.getBoundingClientRect().top;
        document.getElementById('ga').dispatchEvent(new MouseEvent('click', { bubbles: true, clientY: top + 8 + (i - 1) * 20 + 10 - ta.scrollTop }));
      }, n);
      const goTo = async (needle, offset) => { await s.code.focus('#src'); await codeCaret(s, needle, offset); await s.code.keyboard.press('ArrowRight'); };

      ok('hay flechas para plegar', await until(async () => (await arrow(line)) === '▾', 8000));
      await goTo('<b>x5</b>', 1);
      ok('se resaltan la etiqueta y su pareja', await until(async () => (await pairs()) === 'b,b', 5000), `«${await pairs()}»`);
      await goTo('<asp:Panel', 2);
      ok('…también la que acaba miles de líneas después', await until(async () => (await pairs()) === 'asp:Panel', 5000), `«${await pairs()}»`);

      // Un cambio, y plegar enseguida, sin esperar a que se lea el texto nuevo.
      await goTo('<body>', 5);
      const typed = src.replace('<body>', '<body>\nz');
      await s.code.evaluate(() => { document.execCommand('insertText', false, '\n'); document.execCommand('insertText', false, 'z'); });
      await clickArrow(line + 1);
      const folded = await codeText(s);
      ok('se pliega sin esperar a la lectura', folded.includes('<asp:Panel') && folded.includes('</asp:Panel>') && !folded.includes('x10<'), `${folded.length}`);
      // Con el bloque plegado, sus dos etiquetas se ven y son pareja; la de fuera, también.
      await goTo('<asp:Panel', 2);
      ok('con el bloque plegado se resaltan sus dos etiquetas', await until(async () => (await pairs()) === 'asp:Panel,asp:Panel', 5000), `«${await pairs()}»`);
      await s.code.keyboard.press('Control+z');
      ok('deshacer quita lo escrito antes de plegar', await until(async () => { const t = await codeText(s); return t.includes('<body>\n<form') || t.includes('<body>\n\n<form'); }, 5000));
      if ((await codeText(s)).includes('<body>\n\n<form')) await s.code.keyboard.press('Control+z');
      await until(async () => (await codeText(s)).includes('<body>\n<form'), 5000);
      ok('…y sigue plegado', !(await codeText(s)).includes('x10<'));
      await s.code.click('#fm button');
      ok('desplegarlo lo devuelve igual', await until(async () => (await codeText(s)) === src, 5000));
      for (let i = 0; i < 2 && (await codeText(s)) !== typed; i++) await s.code.keyboard.press('Control+y');
      ok('…y rehacer lo vuelve a poner', await until(async () => (await codeText(s)) === typed, 5000));
      await s.code.keyboard.press('Control+z');
      if ((await codeText(s)) !== src) await s.code.keyboard.press('Control+z');
      await until(async () => (await codeText(s)) === src, 5000);
      await sleep(1500);

      // Al dejar de escribir solo se vuelve a colorear lo que cambia: la vista no se para.
      const stall = await s.code.evaluate(async () => {
        const ta = document.getElementById('src'), at = ta.value.indexOf('</b>', ta.value.length / 2);
        ta.focus(); ta.setSelectionRange(at, at);
        document.execCommand('insertText', false, 'z');
        await new Promise((r) => requestAnimationFrame(() => setTimeout(r, 0)));
        let max = 0, last = performance.now(), on = true;
        const tick = () => { const now = performance.now(); max = Math.max(max, now - last); last = now; if (on) setTimeout(tick, 0); };
        tick();
        await new Promise((r) => setTimeout(r, 2000));
        on = false;
        return Math.round(max);
      });
      ok('la pausa tras escribir no para la vista', stall < 400, `${stall} ms`);
      // Un comentario sin cerrar al principio cambia los colores del final; al cerrarlo, vuelven.
      const tail = () => s.code.evaluate(() => { document.getElementById('src').scrollTop = 1e9; return document.getElementById('hlc').innerHTML.slice(-200); });
      await tail(); await sleep(300);
      const colors = await tail();
      const put = (text) => s.code.evaluate((text) => {
        const ta = document.getElementById('src'), at = ta.value.indexOf('<body>');
        ta.setSelectionRange(at, at);
        document.execCommand('insertText', false, text);
      }, text);
      await put('<!--');
      ok('abrir un comentario al principio cambia los colores del final', await until(async () => (await tail()).includes('c-comment'), 10000));
      await put('-->');
      ok('…y cerrarlo los devuelve', await until(async () => (await tail()) === colors, 10000));

      // Otra pestaña llega con la lectura a medias: las flechas son las suyas.
      const other = '<p>\n<b>\n1\n</b>\n</p>';
      const seen = await s.code.evaluate(async ({ big, other }) => {
        const col = () => document.getElementById('ga').textContent.trimEnd().split('\n').join('');
        window.__code.set(big + ' ', true, 'html', true, 'p:9001');
        const half = col();
        window.__code.set(other, true, 'html', false, 'p:9002');
        await new Promise((r) => setTimeout(r, 1500));
        return { half, after: col() };
      }, { big: src, other });
      ok('cambiar de pestaña a media lectura la deja', seen.half === '' && seen.after === '▾▾', JSON.stringify(seen));
    } finally { await close(s); }

    // Pasado el tope (bajado aquí para no abrir 20 millones), el aviso sale una vez por pestaña.
    const w = await launch(APP, path.join(site, 'index.html'), site);
    try {
      const status = () => w.toolbar.textContent('#status');
      const open = (tab) => w.code.evaluate((tab) => {
        window.codeOps.PAIR_LIMIT = 10;
        window.__code.set('<p>\n<b>\n1\n</b>\n</p>', true, 'html', false, tab);
        return document.getElementById('ga').textContent.trim();
      }, tab);
      const other = () => w.code.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'CodeNotice', notice: 'comment_mixed' })));
      const big = async () => /demasiado grande/.test(await status());
      await sleep(1000);
      ok('por encima del tope no hay flechas', (await open('p:9003')) === '');
      ok('…y se avisa', await until(big, 4000), await status());
      await other();
      await until(async () => !(await big()), 4000);
      ok('…otra pestaña también avisa', (await open('p:9004')) === '' && await until(big, 4000), await status());
      await other();
      await until(async () => !(await big()), 4000);
      await open('p:9003');
      await sleep(700);
      ok('…y al volver a la primera ya no', !(await big()), await status());
    } finally { await close(w); }
  },
};
