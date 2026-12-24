// Las ventanas de herramienta: se abren desde Archivo, hay una de cada y se cierran con Esc.
const path = require('path');

module.exports = {
  nombre: 'herramientas',
  async run(site, { APP, close, launch, ok, openMenu, sleep, toolPage, until }) {
    console.log('\n● Ventanas de herramienta');
    const s = await launch(APP, path.join(site, 'index.html'), site);
    try {
      for (const tool of ['remote', 'connections', 'git', 'diff']) {
        const open = async () => { await sleep(500); await openMenu(s, 'file'); await s.popup.click(`#m-file [data-tool="${tool}"]`); };
        await open();
        const page = await until(() => toolPage(s, tool));
        ok(`${tool}: el menú abre su ventana, con su título`, page && !(await page.title()).startsWith('['), page ? await page.title() : 'sin ventana');
        if (!page) continue;
        await open();
        const all = s.browser.contexts().flatMap((c) => c.pages());
        const same = (await Promise.all(all.map((p) => p.evaluate((t) => document.body.dataset.tool === t, tool).catch(() => false)))).filter(Boolean);
        ok(`${tool}: pedirla otra vez no abre otra`, same.length === 1, String(same.length));
        await page.keyboard.press('Escape').catch(() => {}); // la ventana puede cerrarse antes de soltar la tecla
        ok(`${tool}: Esc la cierra`, await until(async () => !(await toolPage(s, tool))));
      }
    } finally { await close(s); }
  },
};
