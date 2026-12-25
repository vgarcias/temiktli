// Páginas de servidor de alrededor de 1 MB: se pliegan, se resalta la pareja de cada etiqueta y teclear
// no se para (lo pedido en la incidencia 2).
const fs = require('fs');
const path = require('path');

module.exports = {
  nombre: 'grande',
  async run(site, { APP, close, codeCaret, codeText, launch, ok, sleep, until }) {
    console.log('\n● Páginas de servidor grandes');
    const row = (i) => `<tr id="f${i}">\n  <td><asp:Label ID="l${i}" runat="server" Text='<%# Eval("n") %>' /></td>\n  <td><b>x${i}</b> texto</td>\n</tr>`;
    const body = '<form id="form1" runat="server">\n<% if (a < b) { %>\n<asp:Panel ID="p1" runat="server">\n<table>\n'
      + Array.from({ length: 8000 }, (_, i) => row(i)).join('\n') + '\n</table>\n</asp:Panel>\n<% } %>\n</form>\n';
    const files = [
      ['g.aspx', '<%@ Page Language="C#" %>\n<html>\n<body>\n' + body + '</body>\n</html>\n'],
      ['g.ascx', '<%@ Control Language="C#" %>\n' + body],
      ['g.master', '<%@ Master Language="C#" %>\n<html>\n<body>\n' + body + '</body>\n</html>\n'],
    ];
    for (const [name, src] of files) {
      fs.writeFileSync(path.join(site, name), src);
      const s = await launch(APP, path.join(site, name), site);
      try {
        await until(async () => (await codeText(s)).includes('x7999'), 30000);
        const size = `${Math.round(src.length / 1000)} mil caracteres`;
        const line = src.slice(0, src.indexOf('<asp:Panel')).split('\n').length;
        const pairs = () => s.code.$$eval('#mkc mark.pair', (ms) => ms.map((m) => m.textContent).join());

        // Con una tecla, como quien edita: pone el cursor a la vista.
        const goTo = async (needle, offset) => { await s.code.focus('#src'); await codeCaret(s, needle, offset); await s.code.keyboard.press('ArrowRight'); };
        await goTo('<b>x5</b>', 1);
        ok(`${name}: se resaltan la etiqueta y su pareja`, await until(async () => (await pairs()) === 'b,b', 4000), `${size} · «${await pairs()}»`);
        await goTo('<tr id="f3"', 1);
        ok('…también en líneas distintas', await until(async () => (await pairs()) === 'tr,tr', 4000), `«${await pairs()}»`);
        // La pareja de esta queda a miles de líneas: se ve su nombre aquí y, al ir al final, allí.
        await goTo('<asp:Panel', 2);
        ok('…y con la pareja lejos, la de aquí', await until(async () => (await pairs()) === 'asp:Panel', 4000), `«${await pairs()}»`);
        await s.code.evaluate(() => { document.getElementById('src').scrollTop = 1e9; });
        ok('…y al desplazarse, la de allí', await until(async () => (await pairs()) === 'asp:Panel' && s.code.evaluate(() => {
          const m = document.querySelector('#mkc mark.pair').getBoundingClientRect(), box = document.getElementById('src').getBoundingClientRect();
          return m.top > box.top && m.bottom < box.bottom;
        }), 4000), `«${await pairs()}»`);
        await s.code.evaluate(() => { document.getElementById('src').scrollTop = 0; });

        ok('…hay flechas para plegar', await until(() => s.code.$eval('#ga', (g, n) => g.textContent.split('\n')[n - 1] === '▾', line), 4000));
        await s.code.evaluate((n) => {
          const ta = document.getElementById('src'), top = ta.getBoundingClientRect().top;
          document.getElementById('ga').dispatchEvent(new MouseEvent('click', { bubbles: true, clientY: top + 8 + (n - 1) * 20 + 10 - ta.scrollTop }));
        }, line);
        ok('…plegar <asp:Panel> esconde su contenido', await until(async () => {
          const t = await codeText(s);
          return t.includes('<asp:Panel') && t.includes('</asp:Panel>') && !t.includes('x10<');
        }, 5000));
        await s.code.click('#fm button');
        ok('…y desplegarlo lo devuelve igual', await until(async () => (await codeText(s)) === src, 5000));

        // Cada tecla, con la pausa que hace saltar la lectura de bloques y de parejas.
        await codeCaret(s, 'x4000</b>');
        const worst = await s.code.evaluate(async () => {
          let max = 0, last = performance.now(), on = true;
          const tick = () => { const now = performance.now(); max = Math.max(max, now - last); last = now; if (on) setTimeout(tick, 0); };
          tick();
          for (let i = 0; i < 6; i++) { document.execCommand('insertText', false, 'z'); await new Promise((r) => setTimeout(r, 200)); }
          on = false;
          return Math.round(max);
        });
        ok('…y teclear no se para ni medio segundo', worst < 500, `${worst} ms`);
        await sleep(300);
      } finally { await close(s); }
    }
  },
};
