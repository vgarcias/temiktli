// Prueba de paridad de extremo a extremo: arranca Temiktli (compilación de depuración) con el
// puerto de depuración de WebView2, lo controla con Playwright por CDP y comprueba las funciones
// migradas de Zahualli. Cada escenario usa un sitio de prueba recién creado.
//
// Solo Windows. Ver scripts/e2e/README.md.
// Uso: NODE_PATH=$(npm root -g) node scripts/e2e/paridad.js target/debug/temiktli-shell.exe [carpeta de trabajo]
const { chromium } = require('@playwright/test');
const { spawn } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');

const EXE = path.resolve(process.argv[2] || 'target/debug/temiktli-shell.exe');
// Fuera del repo: cada ejecución rehace aquí el sitio de prueba y la copia portable del programa.
const WORK = path.resolve(process.argv[3] || path.join(os.tmpdir(), 'temiktli-e2e'));
// E2E_PORT: otro puerto, para ejecutar varias tandas a la vez (cada una con su carpeta de trabajo).
const PORT = Number(process.env.E2E_PORT || 9333);
// Todos los escenarios usan una copia portable del programa (con `portable.txt` a su lado): sus
// datos (`config.json` con los recientes, `snippets.json`) quedan en `data/`, junto a la copia, y
// la prueba nunca escribe en la carpeta de datos del usuario.
const APP_DIR = path.join(WORK, 'portable');
const APP = path.join(APP_DIR, 'temiktli-shell.exe');
function makeApp() {
  fs.rmSync(APP_DIR, { recursive: true, force: true });
  fs.mkdirSync(APP_DIR, { recursive: true });
  fs.copyFileSync(EXE, APP);
  fs.writeFileSync(path.join(APP_DIR, 'portable.txt'), '');
}
const resetData = () => fs.rmSync(path.join(APP_DIR, 'data'), { recursive: true, force: true });
// Dónde guarda Temiktli la copia del original de `file` (un archivo que existe): en `data/backups`
// de la copia portable, repitiendo debajo su ruta completa (la unidad, como una carpeta más).
const copyOf = (file) => {
  const real = fs.realpathSync.native(file);
  return path.join(APP_DIR, 'data', 'backups', real[0].toUpperCase(), real.slice(3));
};
const results = [];
const ok = (name, cond, detail = '') => {
  results.push({ name, ok: !!cond, detail });
  console.log((cond ? '  ✔ ' : '  ✘ ') + name + (detail ? '  — ' + detail : ''));
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function until(fn, ms = 8000, step = 150) {
  const end = Date.now() + ms;
  let last;
  while (Date.now() < end) {
    try { last = await fn(); if (last) return last; } catch (_) { /* aún no */ }
    await sleep(step);
  }
  return last;
}

// PNG de 1×1 válido.
const PNG = Buffer.from('89504e470d0a1a0a0000000d4948445200000001000000010806000000' +
  '1f15c4890000000d49444154789c6360000002000154a24f5d0000000049454e44ae426082', 'hex');

function makeSite(root) {
  fs.rmSync(root, { recursive: true, force: true });
  const w = (rel, text) => { const p = path.join(root, rel); fs.mkdirSync(path.dirname(p), { recursive: true }); fs.writeFileSync(p, text); };
  w('Templates/base.dwt', `<!DOCTYPE html>
<html lang="es">
<head>
<meta charset="utf-8">
<!-- TemplateBeginEditable name="doctitle" --><title>Sitio</title><!-- TemplateEndEditable -->
<link rel="stylesheet" href="../css/main.css">
</head>
<body>
<h1 class="titulo">Cabecera</h1>
<!-- TemplateBeginEditable name="main" --><p>Texto de la plantilla</p><!-- TemplateEndEditable -->
<footer>Pie común</footer>
</body>
</html>
`);
  w('index.html', `<!DOCTYPE html>
<html lang="es"><!-- InstanceBegin template="/Templates/base.dwt" codeOutsideHTMLIsLocked="false" -->
<head>
<meta charset="utf-8">
<!-- InstanceBeginEditable name="doctitle" --><title>Inicio</title><!-- InstanceEndEditable -->
<link rel="stylesheet" href="css/main.css">
</head>
<body>
<h1 class="titulo">Cabecera</h1>
<!-- InstanceBeginEditable name="main" --><p>Contenido propio del inicio</p><a href="about.html">Acerca</a><img src="img/falta.png" alt="x"><!-- InstanceEndEditable -->
<footer>Pie común</footer>
</body>
<!-- InstanceEnd --></html>
`);
  // Como index.html pero sin plantilla: en ella todo es editable.
  w('normal.html', `<!DOCTYPE html>
<html lang="es">
<head>
<meta charset="utf-8">
<title>Normal</title>
<link rel="stylesheet" href="css/main.css">
</head>
<body>
<h1 class="titulo">Cabecera</h1>
<p>Contenido propio</p><a href="about.html">Acerca</a><img src="img/falta.png" alt="x">
<footer>Pie común</footer>
</body>
</html>
`);
  w('about.html', '<!DOCTYPE html><html lang="es"><head><meta charset="utf-8"><title>Acerca</title></head><body><a href="index.html">Inicio</a></body></html>\n');
  w('orphan.html', '<!DOCTYPE html><html lang="es"><head><meta charset="utf-8"><title>Sola</title></head><body><p>Nadie me enlaza</p></body></html>\n');
  w('css/main.css', '.titulo { color: #336699; }\n');
  w('js/app.js', '// app\n');
  w('blog/x.html', '<!DOCTYPE html><html lang="es"><head><meta charset="utf-8"><title>Entrada</title><link rel="stylesheet" href="../css/main.css"></head><body><h1 class="titulo">Entrada</h1></body></html>\n');
  w('media/intro.mp4', '');
  fs.mkdirSync(path.join(root, 'img'), { recursive: true });
  fs.writeFileSync(path.join(root, 'img/a.png'), PNG);
}

// `file = null` arranca sin argumento (se reabre el último documento, o la pantalla de inicio).
// `lang`: el idioma de TEMIKTLI_LANG ('' lo deja sin valor, y manda el de `config.json`).
async function launch(exe, file, cwd, lang = 'es') {
  // E2E_STDERR: archivo donde se vuelca el stderr de la app; su descriptor se cierra con la app.
  const errFd = process.env.E2E_STDERR ? fs.openSync(process.env.E2E_STDERR, 'a') : null;
  const closeErr = () => { if (errFd !== null) { try { fs.closeSync(errFd); } catch (_) { /* ya cerrado */ } } };
  const app = spawn(exe, file ? [file] : [], { env: { ...process.env, TEMIKTLI_DEVTOOLS_PORT: String(PORT), TEMIKTLI_LANG: lang }, cwd, stdio: ['ignore', 'ignore', errFd !== null ? errFd : 'ignore'] });
  let browser;
  for (let i = 0; i < 60 && !browser; i++) {
    try { browser = await chromium.connectOverCDP('http://127.0.0.1:' + PORT); } catch (_) { await sleep(500); }
  }
  if (!browser) { app.kill(); closeErr(); throw new Error('sin conexión CDP'); }
  // Las cinco WebView: se reconocen por su contenido.
  const views = await until(async () => {
    const out = {};
    for (const p of browser.contexts().flatMap((c) => c.pages())) {
      const kind = await p.evaluate(() => (location.href.includes('__canvas') ? 'canvas'
        : document.getElementById('sec-styles') ? 'panel' : document.getElementById('m-file') ? 'popup'
          : document.getElementById('src') ? 'code' : document.querySelector('[data-menu]') ? 'toolbar' : null));
      if (kind) out[kind] = p;
    }
    return Object.keys(out).length === 5 ? out : null;
  }, 15000);
  if (!views) { app.kill(); closeErr(); throw new Error('no aparecieron las cinco WebView'); }
  await sleep(600);
  return { app, browser, closeErr, ...views };
}

async function close(s) {
  try { await s.browser.close(); } catch (_) { /* ya cerrado */ }
  s.app.kill();
  s.closeErr();
  await sleep(1200);
}

// La página de una ventana de herramienta (`<body data-tool="…">`), o null si no está abierta.
const toolPage = async (s, tool) => {
  for (const p of s.browser.contexts().flatMap((c) => c.pages())) {
    try { if (await p.evaluate((t) => !!document.body && document.body.dataset.tool === t, tool)) return p; } catch (_) { /* se está cerrando */ }
  }
  return null;
};
// Los escenarios de `escenarios/`: cada archivo exporta `{ nombre, run }`, y `run` recibe el sitio de
// prueba recién hecho y las ayudas de este archivo.
const moreScenarios = (site) => {
  const h = { APP, APP_DIR, PNG, PORT, WORK, answerDialog, close, codeCaret, codeSelect, codeTabs, codeText, count, launch, ok, openMenu, showDocTab, showFileTab, sleep, toolPage, until };
  const dir = path.join(__dirname, 'escenarios');
  return fs.readdirSync(dir).filter((f) => f.endsWith('.js')).sort().map((f) => {
    const { nombre, run } = require(path.join(dir, f));
    return [nombre, () => run(site, h)];
  });
};
const openMenu = (s, name) => s.toolbar.click(`[data-menu="${name}"]`);
const codeText = (s) => s.code.$eval('#src', (t) => t.value);
// La fila de pestañas de páginas y archivos vive en la franja superior (toolbar.html).
const codeTabs = (s) => s.toolbar.$$eval('#tabs .tab', (ts) => ts.map((t) => t.textContent));
const showFileTab = (s, name) => s.toolbar.click(`#tabs .tab:has-text("${name}")`);
const showDocTab = (s) => s.toolbar.click('#tabs .tab[data-tab^="p:"]');
// En la vista de código: pone el cursor en `needle` (más `offset`), selecciona `needle` entero, y
// lee lo seleccionado.
const codeCaret = (s, needle, offset = 0) => s.code.evaluate(([n, o]) => {
  const ta = document.getElementById('src');
  const at = ta.value.indexOf(n) + o;
  ta.setSelectionRange(at, at);
}, [needle, offset]);
const codeSelect = (s, needle) => s.code.evaluate((n) => {
  const ta = document.getElementById('src');
  const at = ta.value.indexOf(n);
  ta.setSelectionRange(at, at + n.length);
}, needle);
const codePicked = (s) => s.code.$eval('#src', (t) => t.value.slice(t.selectionStart, t.selectionEnd));
const count = (text, part) => text.split(part).length - 1;

async function scenarioPage(root) {
  console.log('\n● Página normal (normal.html)');
  const s = await launch(APP, path.join(root, 'normal.html'), root);
  try {
    // Lienzo y selección.
    await s.canvas.click('h1');
    ok('seleccionar en el lienzo', await until(() => s.panel.evaluate(() => document.body.innerText.includes('h1'))));

    // Comprobar enlaces (Revisión → Enlaces del sitio).
    await openMenu(s, 'review');
    await s.popup.waitForSelector('#m-review:not([hidden])');
    await s.popup.click('#checklinks');
    const lsum = await until(async () => { const t = await s.popup.textContent('#lsummary'); return /\d/.test(t) && t; });
    const rows = await s.popup.$$eval('#llist .issue', (r) => r.map((x) => x.innerText.replace(/\s+/g, ' ')));
    ok('enlaces: detecta el enlace roto', rows.some((r) => r.includes('img/falta.png')), lsum);
    ok('enlaces: página huérfana', rows.some((r) => r.includes('orphan.html')));
    ok('enlaces: la plantilla no cuenta como huérfana', !rows.some((r) => r.includes('base.dwt')));
    await s.popup.keyboard.press('Escape');

    // Búsqueda en el sitio (sin reemplazar: la confirmación es un diálogo nativo).
    await openMenu(s, 'search');
    await s.popup.waitForSelector('#m-search:not([hidden])');
    await s.popup.fill('#sq', 'Cabecera');
    const files = await until(async () => {
      const f = await s.popup.$$eval('#sresults .rf', (x) => x.map((e) => e.textContent));
      return f.length >= 2 && f;
    });
    ok('buscar en el sitio: varios archivos, plantilla incluida', files && files.some((f) => f.includes('Templates/base.dwt')), (files || []).join(' | '));
    await s.popup.keyboard.press('Escape');

    // Emmet con Tab en la vista de código.
    await s.code.focus('#src');
    await s.code.evaluate(() => {
      const ta = document.getElementById('src');
      const at = ta.value.indexOf('<footer>');
      ta.setSelectionRange(at, at);
    });
    await s.code.keyboard.type('ul>li.item*2');
    // Sin Esc: en la vista de código, Esc prepara la salida del editor con el Tab siguiente.
    ok('Emmet: sin lista de sugerencias abierta', await s.code.$eval('#ac', (a) => a.hidden));
    await s.code.keyboard.press('Tab');
    const expanded = await until(async () => (await codeText(s)).includes('<ul>\n  <li class="item"></li>\n  <li class="item"></li>\n</ul>'));
    ok('Emmet: Tab expande ul>li.item*2', expanded);
    const plain = await codeText(s);
    ok('Emmet: deja el resto igual', plain.includes('<h1 class="titulo">Cabecera</h1>'));
    await s.code.keyboard.press('Control+Z');

    // Recursos.
    const assetsReady = await until(async () => (await s.panel.$$('#assets-tabs .atab')).length === 8);
    ok('Recursos: ocho pestañas', assetsReady);
    const tabs = await s.panel.$$eval('#assets-tabs .atab', (b) => b.map((x) => x.textContent));
    ok('Recursos: cuenta imágenes, multimedia y scripts', /1$/.test(tabs[0]) && /1$/.test(tabs[1]) && /1$/.test(tabs[2]), tabs.join(' · '));
    await s.panel.click('#assets-tabs .atab:nth-child(7)');
    const colors = await s.panel.$$eval('#assets-list .asset', (r) => r.map((x) => x.textContent));
    ok('Recursos: colores del CSS', colors.includes('#336699'), colors.join(' '));
    await s.panel.click('#assets-list .asset');
    ok('Recursos: un color se copia', /#336699/.test(await s.panel.textContent('#assets-note')));
    await s.panel.click('#assets-tabs .atab:nth-child(1)');
    await s.canvas.click('h1');
    await s.panel.click('#assets-list .asset');
    ok('Recursos: inserta la imagen', await until(() => s.canvas.$('img[src="img/a.png"]')));
    await s.panel.click('#assets-tabs .atab:nth-child(3)');
    await s.panel.click('#assets-list .asset');
    ok('Recursos: añade el script antes de </body>', await until(async () => /<script src="js\/app\.js"><\/script>\s*<\/body>/.test(await codeText(s))));

    // Diseñador de CSS.
    await s.canvas.click('h1');
    await s.panel.click('#smode-all');
    const sel = await until(async () => {
      const t = await s.panel.$$eval('#d-list .selbtn', (b) => b.map((x) => x.textContent));
      return t.length && t;
    });
    ok('Diseñador: muestra las reglas de la hoja', sel && sel.includes('.titulo'), (sel || []).join(' '));
    ok('Diseñador: marca la que afecta al elemento', await s.panel.$('#d-list .rule.matched'));
    await s.panel.fill('#d-newsel', '.nueva');
    await s.panel.click('#d-add');
    ok('Diseñador: añade una regla', await until(async () => (await s.panel.$$eval('#d-list .selbtn', (b) => b.map((x) => x.textContent))).includes('.nueva')));
    const btn = await s.panel.$('#d-list .selbtn >> text=".nueva"');
    await btn.click();
    await s.panel.fill('#d-list .selinput', '.renombrada');
    await s.panel.press('#d-list .selinput', 'Enter');
    ok('Diseñador: cambia el selector', await until(async () => (await s.panel.$$eval('#d-list .selbtn', (b) => b.map((x) => x.textContent))).includes('.renombrada')));
    const card = (await s.panel.$$('#d-list .rule')).at(-1);
    const n = await card.$('.newrow input[list="css-props"]');
    await n.fill('margin');
    const v = (await card.$$('.newrow input'))[1];
    await v.fill('0');
    await v.press('Enter');
    ok('Diseñador: añade una declaración agrupada', await until(async () => (await s.panel.$$eval('#d-list .pgroup', (g) => g.map((x) => x.textContent))).length > 0));
    const rm = async () => (await s.panel.$$('#d-list .rmrule')).at(-1);
    await (await rm()).click();
    await (await rm()).click();
    ok('Diseñador: quita la regla', await until(async () => !(await s.panel.$$eval('#d-list .selbtn', (b) => b.map((x) => x.textContent))).includes('.renombrada')));
    ok('Diseñador: el .css queda abierto con cambios', await until(async () => (await codeTabs(s)).some((x) => x.includes('main.css') && x.includes('●'))));
    await s.panel.click('#smode-el');
  } finally { await close(s); }
}

async function scenarioTemplate(root) {
  console.log('\n● Plantilla (Templates/base.dwt)');
  const s = await launch(APP, path.join(root, 'Templates/base.dwt'), root);
  try {
    const color = await until(() => s.canvas.$eval('h1', (h) => getComputedStyle(h).color).then((c) => c === 'rgb(51, 102, 153)' && c));
    ok('abre .dwt y el lienzo carga ../css/main.css', color, color || 'sin el color de la hoja');
    const tree = await until(async () => { const t = await s.panel.$$eval('#files .name', (n) => n.map((x) => x.textContent)); return t.length && t; });
    ok('Archivos muestra el sitio de arriba de Templates/', tree && tree.some((x) => x.includes('index.html')), (tree || []).join(' '));

    await s.canvas.click('footer');
    await openMenu(s, 'edit');
    await s.popup.waitForSelector('#m-edit:not([hidden])');
    await s.popup.click('#i-region');
    await s.popup.fill('#regionform input', 'pie');
    await s.popup.press('#regionform input', 'Enter');
    ok('Región editable creada', await until(async () => (await codeText(s)).includes('<!-- TemplateBeginEditable name="pie" --><footer>')));

    await s.canvas.click('h1');
    await s.panel.click('#assets-tabs .atab:nth-child(1)').catch(() => {});
    if (await until(async () => (await s.panel.$$('#assets-list .asset')).length)) {
      await s.panel.click('#assets-list .asset');
      ok('desde Templates/ la imagen se enlaza con ../', await until(async () => (await codeText(s)).includes('src="../img/a.png"')));
    }

    await s.code.focus('#src');
    await s.code.keyboard.press('Control+S');
    const tabs = await until(async () => { const t = await codeTabs(s); return t.some((x) => x.includes('index.html')) && t; });
    ok('al guardar la plantilla, index.html queda en una pestaña sin guardar', tabs && tabs.some((x) => x.includes('index.html') && x.includes('●')), (tabs || []).join(' | '));
    if (tabs) {
      await showFileTab(s, 'index.html');
      const page = await until(async () => { const t = await codeText(s); return t.includes('InstanceBeginEditable name="pie"') && t; });
      ok('la página recibe la región nueva', page);
      ok('la página conserva su contenido propio', page && page.includes('Contenido propio del inicio') && page.includes('<title>Inicio</title>'));
      ok('la página sigue enlazando css/main.css desde su carpeta', page && page.includes('href="css/main.css"'));
    }
    const disk = fs.readFileSync(path.join(root, 'Templates/base.dwt'), 'utf8');
    ok('la plantilla se guardó en disco con la región', disk.includes('TemplateBeginEditable name="pie"'));
    ok('…y la página aún no (pestaña sin guardar)', !fs.readFileSync(path.join(root, 'index.html'), 'utf8').includes('name="pie"'));
  } finally { await close(s); }
  await scenarioTemplateSaveAll(root);
}

// Guardar todo con una plantilla y una página suya abierta: la plantilla se guarda primero y la
// página, puesta al día por ella, en la misma pasada (al salir con «Sí» no hay una segunda).
async function scenarioTemplateSaveAll(root) {
  console.log('\n● Guardar todo con una plantilla y su página abierta');
  makeSite(root);
  resetData();
  const s = await launch(APP, path.join(root, 'index.html'), root);
  const disk = (rel) => fs.readFileSync(path.join(root, rel), 'utf8');
  const post = (msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
  const anyDirty = async () => (await codeTabs(s)).some((x) => x.includes('●'));
  const type = async (needle, text) => { await s.code.focus('#src'); await codeCaret(s, needle); await s.code.keyboard.type(text); };
  const saveAll = async () => { await s.toolbar.focus('#tabs .tab.active'); await s.toolbar.keyboard.press('Control+Alt+s'); };
  try {
    await until(async () => (await codeText(s)).includes('Contenido propio'));
    await post({ type: 'OpenPath', path: 'Templates/base.dwt' });
    await until(async () => (await codeText(s)).includes('TemplateBeginEditable'));
    await type('Pie común', 'Uno ');
    ok('la plantilla queda con cambios y su página no', await until(async () => { const t = await codeTabs(s); return t.some((x) => x.includes('base.dwt') && x.includes('●')) && t.some((x) => x.includes('index.html') && !x.includes('●')); }, 4000), (await codeTabs(s)).join(' | '));
    await saveAll();
    ok('Guardar todo escribe la plantilla', await until(() => disk('Templates/base.dwt').includes('Uno Pie común'), 5000));
    ok('…y también su página abierta, que no tenía cambios', await until(() => disk('index.html').includes('Uno Pie común'), 4000));
    ok('…y nada queda con cambios', await until(async () => !(await anyDirty()), 3000), (await codeTabs(s)).join(' | '));

    // La página también tenía cambios: con lo suyo y lo de la plantilla, en una pasada.
    await type('Pie común', 'Dos ');
    await until(anyDirty, 4000);
    await showFileTab(s, 'index.html');
    await until(async () => (await codeText(s)).includes('Contenido propio'));
    await type('Contenido propio', 'Mi ');
    await until(async () => (await codeTabs(s)).filter((x) => x.includes('●')).length === 2, 4000);
    await saveAll();
    ok('con cambios en las dos, la página se guarda con los suyos y los de la plantilla',
      await until(() => disk('index.html').includes('Mi Contenido propio') && disk('index.html').includes('Dos Pie común'), 5000), disk('index.html'));
    ok('…y nada queda con cambios', await until(async () => !(await anyDirty()), 3000), (await codeTabs(s)).join(' | '));

    // Una plantilla hecha con otra, activa (lo pendiente empieza por la página del lienzo): primero se guarda la madre.
    await s.toolbar.$$eval('#tabs .tab', (ts) => ts.map((t) => t.dataset.tab)).then(async (ids) => { for (const tab of ids) await post({ type: 'CloseTab', tab }); });
    await until(async () => !(await codeTabs(s)).length, 4000);
    fs.writeFileSync(path.join(root, 'Templates', 'hija.dwt'), disk('index.html').replace('Mi Contenido propio', '<!-- TemplateBeginEditable name="dentro" -->De la hija<!-- TemplateEndEditable -->').replace('href="css/', 'href="../css/'));
  } finally { await close(s); }

  resetData();
  const n = await launch(APP, path.join(root, 'Templates', 'hija.dwt'), root);
  const write = async (needle, text) => { await n.code.focus('#src'); await codeCaret(n, needle); await n.code.keyboard.type(text); };
  const dirty = async () => (await codeTabs(n)).filter((x) => x.includes('●')).length;
  try {
    await until(async () => (await codeText(n)).includes('De la hija'), 5000);
    await write('De la hija', 'Algo ');
    await until(async () => (await dirty()) === 1, 4000);
    await n.panel.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'OpenPath', path: 'Templates/base.dwt' })));
    await until(async () => (await codeText(n)).includes('Texto de la plantilla'), 4000);
    await write('Pie común', 'Tres ');
    ok('(las dos plantillas tienen cambios)', await until(async () => (await dirty()) === 2, 4000), (await codeTabs(n)).join(' | '));
    await showFileTab(n, 'hija.dwt');
    await until(async () => (await codeText(n)).includes('Algo De la hija'), 4000);
    await n.toolbar.focus('#tabs .tab.active');
    await n.toolbar.keyboard.press('Control+Alt+s');
    const child = () => disk('Templates/hija.dwt');
    ok('Guardar todo con una plantilla hecha con otra: la hija se guarda con lo suyo y lo de su madre',
      await until(() => child().includes('Algo De la hija') && child().includes('Tres '), 5000), child().slice(-220));
    ok('…y nada queda con cambios', await until(async () => (await dirty()) === 0, 3000), (await codeTabs(n)).join(' | ') + ' / ' + await n.toolbar.textContent('#status'));
  } finally { await close(n); }
}

// Una plantilla con un parámetro, una región opcional y una repetible, y una página suya con
// dos entradas, como las que hace Dreamweaver.
async function scenarioTemplateLogic(root) {
  console.log('\n● Plantilla con regiones opcionales y repetibles (lista.html)');
  const w = (rel, text) => fs.writeFileSync(path.join(root, rel), text);
  w('Templates/lista.dwt', `<!DOCTYPE html>
<html lang="es">
<head>
<meta charset="utf-8">
<!-- TemplateParam name="aviso" type="boolean" value="true" -->
<title>Lista</title>
</head>
<body>
<h1>Precios</h1>
<!-- TemplateBeginIf cond="aviso" --><p class="aviso">Precios con IVA</p><!-- TemplateEndIf -->
<table>
<!-- TemplateBeginRepeat name="filas" --><tr><td>@@(_index)@@</td><td><!-- TemplateBeginEditable name="producto" -->Producto<!-- TemplateEndEditable --></td></tr><!-- TemplateEndRepeat -->
</table>
</body>
</html>
`);
  const entry = (i, p) => `<!-- InstanceBeginRepeatEntry --><tr><td>${i}</td><td><!-- InstanceBeginEditable name="producto" -->${p}<!-- InstanceEndEditable --></td></tr><!-- InstanceEndRepeatEntry -->`;
  w('lista.html', `<!DOCTYPE html>
<html lang="es"><!-- InstanceBegin template="/Templates/lista.dwt" codeOutsideHTMLIsLocked="false" -->
<head>
<meta charset="utf-8">
<!-- InstanceParam name="aviso" type="boolean" value="false" -->
<title>Lista</title>
</head>
<body>
<h1>Precios</h1>

<table>
<!-- InstanceBeginRepeat name="filas" -->${entry(0, 'Café')}${entry(1, 'Té')}<!-- InstanceEndRepeat -->
</table>
</body>
<!-- InstanceEnd --></html>
`);
  resetData();
  const s = await launch(APP, path.join(root, 'lista.html'), root);
  const status = () => s.toolbar.textContent('#status');
  const select = (needle, len) => s.code.evaluate(([n, l]) => {
    const ta = document.getElementById('src');
    const at = ta.value.indexOf(n);
    ta.setSelectionRange(at, at + l);
  }, [needle, len]);
  try {
    ok('el lienzo muestra las dos entradas', await until(async () => (await s.canvas.$$('tr')).length === 2));
    await until(async () => (await codeText(s)).includes('Café'));
    await s.code.focus('#src');
    // Fuera de las regiones (el número de una entrada, fijado por la plantilla): se rechaza.
    await select('<td>1</td>', '<td>1</td>'.length);
    await s.code.keyboard.type('<td>9</td>');
    ok('código: cambiar el número de una entrada se rechaza y se repone',
      await until(async () => /fija la plantilla/.test(await status()) && (await codeText(s)).includes('<td>1</td>')), await status());
    // El parámetro también lo fija la plantilla.
    await select('value="false"', 'value="false"'.length);
    await s.code.keyboard.type('value="true"');
    ok('código: cambiar el parámetro a mano se rechaza',
      await until(async () => /fija la plantilla/.test(await status()) && (await codeText(s)).includes('value="false"')), await status());
    // Dentro de la región de la segunda entrada, sí.
    await select('Té', 'Té'.length);
    await s.code.keyboard.type('Mate');
    ok('código: editar la región de una entrada se acepta', await until(() => s.canvas.$('td >> text="Mate"')));

    // Guardar la plantilla con un cambio fijo: la página conserva sus entradas, su parámetro y lo suyo.
    await s.panel.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'OpenPath', path: 'Templates/lista.dwt' })));
    await until(async () => (await codeText(s)).includes('TemplateBeginRepeat'));
    await s.code.focus('#src');
    await codeCaret(s, 'Precios</h1>');
    await s.code.keyboard.type('Nuevos ');
    await s.code.keyboard.press('Control+S');
    ok('la plantilla se guarda', await until(() => fs.readFileSync(path.join(root, 'Templates/lista.dwt'), 'utf8').includes('Nuevos Precios'), 5000));
    await showFileTab(s, 'lista.html');
    // La plantilla también tiene ese texto: hasta que no se ve la página, no vale.
    const page = await until(async () => { const t = await codeText(s); return t.includes('InstanceBegin') && t.includes('Nuevos Precios') && t; }, 5000);
    ok('la página recibe el cambio de la plantilla', page, (await codeText(s)).slice(0, 300));
    ok('…y conserva sus dos entradas con su contenido', page && page.includes(entry(0, 'Café')) && page.includes(entry(1, 'Mate')), page);
    ok('…y su parámetro, con la región opcional oculta', page && page.includes('name="aviso" type="boolean" value="false"') && !page.includes('Precios con IVA'));
  } finally { await close(s); }
}

async function scenarioLocked(root) {
  console.log('\n● Página de plantilla: lo que fija la plantilla no se edita (index.html)');
  const s = await launch(APP, path.join(root, 'index.html'), root);
  const status = () => s.toolbar.textContent('#status');
  try {
    await until(() => s.canvas.$('footer'));
    // En la vista de código: escribir en el pie (fuera de las regiones) se rechaza y el código
    // vuelve al texto del documento.
    await until(async () => (await codeText(s)).includes('Pie común'));
    await s.code.focus('#src');
    await s.code.evaluate(() => {
      const ta = document.getElementById('src');
      const at = ta.value.indexOf('común');
      ta.setSelectionRange(at, at + 'común'.length);
    });
    await s.code.keyboard.type('cambiado');
    const refused = await until(async () => /fija la plantilla/.test(await status()) && (await codeText(s)).includes('Pie común'));
    ok('código: un cambio fuera de las regiones se rechaza y se repone', refused, await status());
    ok('código: el lienzo no cambia', await s.canvas.$eval('footer', (f) => f.textContent) === 'Pie común');
    // Un comando de código es una edición más: duplicar una línea que fija la plantilla se rechaza.
    const fixed = '<h1 class="titulo">Cabecera</h1>';
    await codeCaret(s, 'Cabecera');
    await s.code.keyboard.press('Control+D');
    const doubled = count(await codeText(s), fixed);
    const restored = await until(async () => count(await codeText(s), fixed) === 1);
    ok('código: duplicar una línea que fija la plantilla se rechaza y se repone', doubled === 2 && restored, doubled + ' → ' + count(await codeText(s), fixed));
    // Dentro de una región sí se puede.
    await s.code.evaluate(() => {
      const ta = document.getElementById('src');
      const at = ta.value.indexOf('Contenido propio');
      ta.setSelectionRange(at, at + 'Contenido'.length);
    });
    await s.code.keyboard.type('Texto');
    ok('código: un cambio dentro de una región se acepta', await until(() => s.canvas.$('p >> text="Texto propio del inicio"')));

    // Una etiqueta a medio escribir al final de una región no se rechaza ni se borra.
    await s.code.evaluate(() => {
      const ta = document.getElementById('src');
      const at = ta.value.indexOf('<!-- InstanceEndEditable -->', ta.value.indexOf('Texto propio'));
      ta.setSelectionRange(at, at);
    });
    await s.code.keyboard.type('<div');
    await sleep(1500);
    ok('código: una etiqueta a medio escribir en una región se conserva', (await codeText(s)).includes('<div<!-- InstanceEndEditable -->') && !/fija la plantilla/.test(await status()), await status());
    await s.code.keyboard.type(' class="nuevo">x</div>');
    ok('código: …y al terminarla llega al lienzo', await until(() => s.canvas.$('div.nuevo')));

    // Una orden rechazada no anuncia que funcionó: añadir un script va fuera de las regiones.
    await s.panel.click('#assets-tabs .atab:nth-child(3)');
    await until(async () => (await s.panel.$$('#assets-list .asset')).length);
    await s.panel.click('#assets-list .asset');
    ok('Recursos: añadir un script fuera de las regiones avisa del rechazo', await until(async () => /fija la plantilla/.test(await status())), await status());

    // Rechazar un borrado no quita las marcas del lienzo.
    await s.canvas.click('footer');
    await s.canvas.keyboard.press('Delete');
    await until(async () => /fija la plantilla/.test(await status()));
    await sleep(400);
    ok('lienzo: tras rechazar un borrado, lo fijado sigue marcado', await until(() => s.canvas.$('footer[data-tk-locked]')));

    // En el lienzo: doble clic en el pie no lo edita; en el párrafo de la región, sí.
    ok('lienzo: marca lo que fija la plantilla', await until(() => s.canvas.$('footer[data-tk-locked]')));
    await s.canvas.dblclick('footer');
    await sleep(300);
    ok('lienzo: doble clic en el pie no lo edita', !(await s.canvas.$eval('footer', (f) => f.isContentEditable)));
    ok('lienzo: avisa al seleccionarlo', await until(async () => /Fijado por la plantilla/.test(await status())), await status());
    await s.canvas.dblclick('main p, body > p');
    ok('lienzo: doble clic dentro de una región sí edita', await until(() => s.canvas.$eval('p', (p) => p.isContentEditable)));
    await s.canvas.keyboard.press('Escape');
  } finally { await close(s); }
}

// Separar una página de su plantilla: se edita entera, se deshace y la plantilla ya no la cambia.
async function scenarioDetach(root) {
  console.log('\n● Separar una página de su plantilla (index.html)');
  const page = path.join(root, 'index.html'), tpl = path.join(root, 'Templates', 'base.dwt');
  const read = (file) => fs.readFileSync(file, 'utf8');
  const before = read(page);
  fs.writeFileSync(path.join(root, 'gemela.html'), before);
  const s = await launch(APP, page, root);
  const status = () => s.toolbar.textContent('#status');
  const marks = async () => (await codeText(s)).includes('Instance');
  const editMenu = async () => {
    await sleep(500);   // un menú recién cerrado no se reabre al instante
    await openMenu(s, 'edit');
    await s.popup.waitForSelector('#m-edit:not([hidden])');
  };
  const detach = async () => {
    await editMenu();
    await s.popup.click('#i-tpl-detach');
  };
  try {
    ok('el pie está fijado', await until(() => s.canvas.$('footer[data-tk-locked]')));
    await until(marks);
    await detach();
    ok('separar quita las marcas', await until(async () => !(await marks())), await status());
    ok('…la barra nombra la plantilla', await until(async () => (await status()).includes('/Templates/base.dwt')), await status());
    ok('…el pie deja de estar fijado', await until(async () => (await s.canvas.$('footer')) && !(await s.canvas.$('[data-tk-locked]'))));
    await editMenu();
    ok('…la orden queda desactivada', await until(() => s.popup.$eval('#i-tpl-detach', (b) => b.disabled)));
    await s.popup.click('#i-undo');
    ok('deshacer devuelve las marcas y el bloqueo', await until(async () => (await marks()) && (await s.canvas.$('footer[data-tk-locked]'))));
    ok('…y nada se ha escrito en disco', read(page) === before);
    await detach();
    await until(async () => !(await marks()));
    await s.code.focus('#src');
    await codeCaret(s, 'Pie común');
    await s.code.keyboard.type('Mi ');
    ok('el pie se puede editar', await until(() => s.canvas.$eval('footer', (f) => f.textContent === 'Mi Pie común')), await status());
    await s.code.keyboard.press('Control+s');
    ok('…y se guarda sin marcas, con lo demás igual', await until(() => read(page) === before.replace(/<!-- Instance.*?-->/g, '').replace('Pie común', 'Mi Pie común')), read(page));

    // Guardar la plantilla ya no la toca.
    await s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), { type: 'OpenPath', path: 'Templates/base.dwt' });
    await until(async () => (await codeText(s)).includes('TemplateBeginEditable'));
    await s.code.focus('#src');
    await codeCaret(s, 'Pie común');
    await s.code.keyboard.type('Otro ');
    await until(() => s.canvas.$eval('footer', (f) => f.textContent.startsWith('Otro')));
    await s.code.keyboard.press('Control+s');
    await until(() => read(tpl).includes('Otro Pie común'));
    await sleep(500);
    ok('guardar la plantilla ya no cambia la página', read(tpl).includes('Otro Pie común') && !(await codeTabs(s)).some((x) => x.includes('index.html') && x.includes('●')), (await codeTabs(s)).join(' | '));

    // Otra página que estaba cerrada queda puesta al día en una pestaña de texto: se separa esa, no la
    // del lienzo.
    await showFileTab(s, 'gemela.html');
    ok('una página en una pestaña de texto recibe el cambio', await until(async () => (await codeText(s)).includes('Otro Pie común') && (await marks())), await status());
    await detach();
    ok('…y también se separa', await until(async () => !(await marks()) && (await codeText(s)).includes('Otro Pie común')), await status());
    await editMenu();
    await s.popup.click('#i-undo');
    ok('…y se deshace', await until(marks));
  } finally { await close(s); }
}

// Aplicar una plantilla a una página que ya existe: qué se pierde, dónde cae todo, deshacer, y que
// después se ponga al día con ella.
async function scenarioApply(root) {
  console.log('\n● Aplicar una plantilla a una página existente (normal.html, index.html y blog/x.html)');
  const read = (rel) => fs.readFileSync(path.join(root, rel), 'utf8');
  const write = (rel, text) => fs.writeFileSync(path.join(root, rel), text);
  write('normal.html', read('normal.html').replace('<body>', '<body class="mia">'));
  const base = read('Templates/base.dwt');
  write('Templates/dos.dwt', base.replace('name="main"', 'name="otra"').replace('Cabecera', 'Dos')
    .replace('<footer>', '<!-- TemplateBeginEditable name="final" --><p>Final</p><!-- TemplateEndEditable -->\n<footer>'));
  write('Templates/mala.dwt', '<p>x</p>');
  const before = read('normal.html');
  const s = await launch(APP, path.join(root, 'normal.html'), root);
  const status = () => s.toolbar.textContent('#status');
  const post = (msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
  const code = (re) => until(async () => re.test(await codeText(s)), 5000);
  const form = async () => {
    await sleep(500);   // un menú recién cerrado no se reabre al instante
    await openMenu(s, 'file');
    await s.popup.waitForSelector('#m-file:not([hidden])');
    await s.popup.click('#i-tpl-apply');
    await s.popup.waitForSelector('#applyform');
  };
  const ready = () => until(() => s.popup.$eval('#at-apply', (b) => !b.disabled), 5000);
  const lost = () => s.popup.textContent('#at-lost');
  try {
    await until(() => s.canvas.$('footer'));
    await form();
    const options = await s.popup.$$eval('#at-template option', (o) => o.map((x) => x.textContent + (x.disabled ? ' (no)' : '')));
    ok('el formulario lista las plantillas y desactiva la que no vale', options.length === 3 && options.filter((o) => o.endsWith('(no)')).length === 1 && options.some((o) => /mala/.test(o) && o.endsWith('(no)')), options.join(' | '));
    ok('…con el foco en la primera lista', await s.popup.evaluate(() => document.activeElement.id === 'at-template'));
    await ready();
    ok('…y nombra lo que se pierde', (await lost()).includes('class="mia"'), await lost());
    await s.popup.selectOption('#at-template', 'Templates/dos.dwt');
    ok('al cambiar de plantilla cambian las regiones', await until(async () => (await s.popup.$$eval('#at-region option', (o) => o.map((x) => x.value))).join() === 'otra,final'));
    await s.popup.selectOption('#at-template', 'Templates/base.dwt');
    await ready();
    await s.popup.click('#at-apply');
    ok('aplicar pone las marcas de la plantilla', await code(/InstanceBegin template="\/Templates\/base\.dwt"/), await status());
    ok('…y la barra repite lo perdido', await until(async () => (await status()).includes('Templates/base.dwt') && (await status()).includes('class="mia"')), await status());
    ok('…el contenido queda en su región, editable', await until(() => s.canvas.$$eval('p', (p) => p.some((x) => x.textContent === 'Contenido propio' && !x.hasAttribute('data-tk-locked')))));
    ok('…lo de la plantilla queda fijado', await until(async () => (await s.canvas.$$('footer[data-tk-locked]')).length === 1 && (await s.canvas.$$('footer')).length === 2));
    ok('…el título es el de la página y la hoja no se repite', /<title>Normal<\/title>/.test(await codeText(s)) && count(await codeText(s), 'css/main.css') === 1);
    ok('…y nada se escribe en disco', read('normal.html') === before);
    await sleep(500);
    await openMenu(s, 'edit');
    await s.popup.waitForSelector('#m-edit:not([hidden])');
    await s.popup.click('#i-undo');
    ok('un solo Deshacer la devuelve como estaba', await until(async () => (await codeText(s)) === before.replace(/\r\n/g, '\n')));

    // Con el teclado, y guardada, la plantilla la pone al día.
    await form();
    await ready();
    await s.popup.focus('#at-template');
    await s.popup.keyboard.press('ArrowDown');
    ok('con las flechas se elige la plantilla', await until(() => s.popup.$eval('#at-template', (x) => x.value === 'Templates/dos.dwt'), 3000), await s.popup.$eval('#at-template', (x) => x.value).catch(String));
    await s.popup.keyboard.press('ArrowUp');
    // Con el ratón: la lista desplegada no cierra el menú, y elegir con Intro no aplica.
    await s.popup.click('#at-template');
    await sleep(600);
    if (process.env.E2E_SHOT) await s.popup.screenshot({ path: process.env.E2E_SHOT });
    ok('desplegar la lista no cierra el menú', !!(await s.popup.$('#applyform')) && await s.popup.isVisible('#m-file'));
    await s.popup.keyboard.press('ArrowDown');
    await s.popup.keyboard.press('Enter');
    await sleep(600);
    ok('…e Intro en ella elige sin aplicar', !(await codeText(s)).includes('InstanceBegin') && !!(await s.popup.$('#applyform')) && await s.popup.$eval('#at-template', (x) => x.value === 'Templates/dos.dwt'));
    await s.popup.selectOption('#at-template', 'Templates/base.dwt');
    await ready();
    await s.popup.focus('#at-apply');
    await s.popup.keyboard.press('Enter');
    await code(/InstanceBegin template/);
    await s.code.focus('#src');
    await s.code.keyboard.press('Control+s');
    ok('Intro en Aplicar aplica, y se guarda', await until(() => read('normal.html').includes('InstanceBegin template="/Templates/base.dwt"')), await status());
    await post({ type: 'OpenPath', path: 'Templates/base.dwt' });
    await code(/TemplateBeginEditable/);
    await s.code.focus('#src');
    await codeCaret(s, 'Pie común');
    await s.code.keyboard.type('Otro ');
    await until(() => s.canvas.$eval('footer', (f) => f.textContent.startsWith('Otro')));
    await s.code.keyboard.press('Control+s');
    await until(() => read('Templates/base.dwt').includes('Otro Pie común'));
    ok('a una plantilla no se le aplica otra', await (async () => {
      await sleep(500);
      await openMenu(s, 'file');
      await s.popup.waitForSelector('#m-file:not([hidden])');
      const off = await until(() => s.popup.$eval('#i-tpl-apply', (b) => b.disabled));
      await s.popup.keyboard.press('Escape');
      return off;
    })());
    await showFileTab(s, 'normal.html');
    ok('guardar la plantilla la pone al día, con su contenido', await code(/Contenido propio[^]*<footer>Otro Pie común/), await status());

    // De una plantilla a otra: lo de la región que no existe va a la elegida.
    await post({ type: 'OpenPath', path: 'index.html' });
    await code(/Contenido propio del inicio/);
    await form();
    await s.popup.selectOption('#at-template', 'Templates/dos.dwt');
    await s.popup.selectOption('#at-region', 'final');
    await ready();
    await s.popup.click('#at-apply');
    ok('cambiar de plantilla lleva el contenido a la región elegida', await code(/name="final" --><p>Contenido propio del inicio<\/p>/), await status());
    ok('…y quita lo que fijaba la anterior', await until(async () => (await s.canvas.$$('footer')).length === 1 && (await s.canvas.$eval('h1', (h) => h.textContent)) === 'Dos'));

    // En una subcarpeta, los enlaces de la plantilla se ajustan.
    await post({ type: 'OpenPath', path: 'blog/x.html' });
    await until(async () => (await codeTabs(s)).some((x) => x.includes('x.html')));
    await sleep(400);
    await form();
    await ready();
    await s.popup.click('#at-apply');
    await code(/InstanceBegin template/);
    ok('en blog/ la hoja de la plantilla carga', await until(() => s.canvas.$eval('h1.titulo', (h) => getComputedStyle(h).color).then((c) => c === 'rgb(51, 102, 153)')), await status());

    // Con una hoja o un script delante no se actúa sobre la página del lienzo.
    write('js-delante.js', '// nada\n');
    for (const [file, text] of [['css/main.css', /\{/], ['js-delante.js', /nada/]]) {
      await post({ type: 'OpenCss', path: file });
      ok(`(${file} está delante)`, await code(text));
      await sleep(500);
      await openMenu(s, 'file');
      await s.popup.waitForSelector('#m-file:not([hidden])');
      ok(`con ${file} delante, Aplicar plantilla está desactivada`, !!(await until(() => s.popup.$eval('#i-tpl-apply', (b) => b.disabled), 3000)));
      await s.popup.keyboard.press('Escape');
    }
    // Con solo el lienzo a la vista, lo que hay delante es su página, aunque la pestaña activa sea otra.
    await post({ type: 'SetLayout', layout: 'canvas' });
    await form();
    await s.popup.selectOption('#at-template', 'Templates/dos.dwt');
    await ready();
    await s.popup.click('#at-apply');
    ok('con solo el lienzo a la vista se aplica a su página', await until(() => s.canvas.$eval('h1', (h) => h.textContent === 'Dos'), 5000), await status());
    await post({ type: 'SetLayout', layout: 'below' });
    ok('…y el archivo de la pestaña activa queda igual', await code(/^\/\/ nada\n$/), JSON.stringify(await codeText(s)));

    // Lo que hay que saber antes de aplicar: un <base> que mueve los enlaces, y texto suelto en el <head>.
    write('Templates/conbase.dwt', base.replace('<head>', '<head><base href="/">'));
    write('suelto.html', '<html><head><title>S</title>suelto</head><body><p>Suelto</p></body></html>');
    await post({ type: 'OpenPath', path: 'suelto.html' });
    await code(/suelto/);
    await sleep(400);
    await form();
    ok('el texto suelto en el <head> dice qué arreglar y no deja aplicar', await until(async () => /«suelto»[^]*<body>/.test(await lost())) && await s.popup.$eval('#at-apply', (b) => b.disabled), await lost());
    await s.popup.keyboard.press('Escape');
    await post({ type: 'OpenPath', path: 'about.html' });
    await code(/<body/);
    await sleep(400);
    await form();
    await s.popup.selectOption('#at-template', 'Templates/conbase.dwt');
    await ready();
    ok('un <base> de la plantilla se avisa antes de aplicar', await until(async () => (await lost()).includes('<base>')), await lost());
  } finally { await close(s); }
}

async function scenarioSubfolder(root) {
  console.log('\n● Página de una subcarpeta (blog/x.html)');
  const s = await launch(APP, path.join(root, 'about.html'), root);
  try {
    await until(() => s.canvas.$('a'));
    // Abrir desde el panel Archivos (lo mismo que envía un clic en el árbol).
    await s.panel.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'OpenPath', path: 'blog/x.html' })));
    const color = await until(() => s.canvas.$eval('h1', (h) => getComputedStyle(h).color).then((c) => c === 'rgb(51, 102, 153)' && c));
    ok('blog/x.html abierta desde el sitio carga ../css/main.css', color, color || 'sin el color de la hoja');
    const tree = await until(async () => { const t = await s.panel.$$eval('#files .name', (n) => n.map((x) => x.textContent)); return t.some((x) => x.includes('about.html')) && t; });
    ok('Archivos sigue mostrando la raíz del sitio', tree, (tree || []).join(' '));

    // Localizar el documento en el árbol: con su carpeta plegada no se ve hasta pulsar el botón.
    await s.panel.click('#files .f[data-path="blog"] .dir');
    ok('localizar: con blog/ plegada el documento no se ve en el árbol', await until(async () => !(await s.panel.$('#files .name.cur'))));
    ok('localizar: el botón está disponible', !(await s.panel.$eval('#locate', (b) => b.disabled)));
    await s.panel.click('#locate');
    const cur = await until(() => s.panel.$eval('#files .name.cur', (n) => n.offsetParent !== null && n.textContent));
    ok('localizar: despliega la carpeta y muestra el documento', cur === 'x.html', String(cur));
    ok('…y lo destaca un momento', await s.panel.$eval('#files .name.cur', (n) => n.closest('.f').classList.contains('flash')));
  } finally { await close(s); }
}

// Responde al próximo diálogo nativo de la app (ver dialog.ps1). Se lanza antes de la acción
// que lo abre y devuelve lo que contestó.
function answerDialog(pid, { pathValue = '', button = '1', timeout = 15 } = {}) {
  return new Promise((resolve) => {
    const ps = spawn('powershell.exe', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', path.join(__dirname, 'dialog.ps1'),
      '-ProcessId', String(pid), '-Path', pathValue, '-Button', button, '-TimeoutSec', String(timeout)], { stdio: ['ignore', 'pipe', 'pipe'] });
    let out = '';
    ps.stdout.on('data', (d) => { out += d; });
    ps.stderr.on('data', (d) => { out += d; });
    ps.on('close', () => resolve(out.trim()));
  });
}

async function scenarioDialogs(root) {
  console.log('\n● Diálogos nativos (plantillas y reemplazo en el sitio)');
  fs.mkdirSync(path.join(root, 'blog'), { recursive: true });
  const s = await launch(APP, path.join(root, 'index.html'), root);
  const pid = s.app.pid;
  try {
    // Nueva página desde plantilla, en una subcarpeta.
    await openMenu(s, 'file');
    await s.popup.waitForSelector('#m-file:not([hidden])');
    const pick = answerDialog(pid, { pathValue: path.join(root, 'Templates', 'base.dwt') });
    await s.popup.click('[data-msg="NewFromTemplate"]');
    const a1 = await pick;
    const save = answerDialog(pid, { pathValue: path.join(root, 'blog', 'nueva.html') });
    const a2 = await save;
    const newPage = path.join(root, 'blog', 'nueva.html');
    const created = await until(() => fs.existsSync(newPage) && fs.readFileSync(newPage, 'utf8'));
    ok('nueva página desde plantilla', created && created.includes('InstanceBegin template="/Templates/base.dwt"'), a1 + ' / ' + a2);
    ok('…con los enlaces reescritos para blog/', created && created.includes('href="../css/main.css"'));
    ok('…y se abre', await until(async () => (await codeText(s)).includes('href="../css/main.css"') && (await s.canvas.$('h1'))));
    // Hallazgo (no es de la fusión): con el sitio implícito, blog/nueva.html es su propio sitio y
    // ../css/main.css queda fuera, así que el lienzo no la sirve. Se registra aparte.
    const color = await s.canvas.$eval('h1', (h) => getComputedStyle(h).color);
    console.log('  ℹ hoja ../css/main.css en el lienzo de blog/nueva.html:', color === 'rgb(51, 102, 153)' ? 'cargada' : 'NO cargada (' + color + ')');

    // Guardar esa página como plantilla.
    await openMenu(s, 'file');
    await s.popup.waitForSelector('#m-file:not([hidden])');
    const tplPath = path.join(root, 'Templates', 'otra.dwt');
    const ans = answerDialog(pid, { pathValue: tplPath });
    await s.popup.click('[data-msg="SaveAsTemplate"]');
    const a3 = await ans;
    const tpl = await until(() => fs.existsSync(tplPath) && fs.readFileSync(tplPath, 'utf8'));
    ok('guardar como plantilla', tpl && tpl.includes('TemplateBeginEditable name="main"') && !tpl.includes('InstanceBegin'), a3);
    ok('…con los enlaces válidos desde Templates/', tpl && tpl.includes('href="../css/main.css"'));

    // Reemplazar en todo el sitio, confirmando.
    await openMenu(s, 'search');
    await s.popup.waitForSelector('#m-search:not([hidden])');
    await s.popup.fill('#sq', 'Pie común');
    await until(async () => (await s.popup.$$('#sresults .rf')).length >= 3);
    await s.popup.fill('#sr', 'Pie nuevo');
    const yes = answerDialog(pid, { button: '6' });
    await s.popup.click('#srall');
    const a4 = await yes;
    const tabs = await until(async () => { const t = await codeTabs(s); return t.filter((x) => x.includes('●')).length >= 3 && t; });
    ok('reemplazar en el sitio: las demás páginas quedan como pestañas sin guardar', tabs, a4 + ' · ' + (tabs || await codeTabs(s)).join(' | '));
    ok('…incluido normal.html, que no estaba abierto y se abre como página', tabs && tabs.some((x) => x.includes('normal.html') && x.includes('●')));
    // index.html sigue abierta (inactiva) desde el arranque: recibe el reemplazo en su página, pero
    // su pie lo fija su plantilla, así que no cambia; el aviso lo dice.
    ok('…pero no index.html, cuyo pie fija la plantilla: su pestaña sigue sin cambios',
      tabs && tabs.some((x) => x.includes('index.html') && !x.includes('●')) && /plantilla/.test(await s.toolbar.textContent('#status')),
      await s.toolbar.textContent('#status'));
    ok('…ni en disco', fs.readFileSync(path.join(root, 'index.html'), 'utf8').includes('Pie común'));
    ok('…y nada se escribe en disco hasta guardar', fs.readFileSync(path.join(root, 'normal.html'), 'utf8').includes('Pie común'));
    ok('…el documento abierto también cambia', (await codeText(s)).includes('Pie nuevo'));
  } finally { await close(s); }
}

async function scenarioPortable(site) {
  console.log('\n● Modo portable');
  const dir = APP_DIR;
  const s = await launch(APP, path.join(site, 'about.html'), dir);
  try {
    await s.canvas.click('a');
    await openMenu(s, 'snippets');
    await s.popup.waitForSelector('#m-snippets:not([hidden])');
    await s.popup.click('#snip-save');
    await s.popup.fill('.snipform input', 'Fragmento portable');
    await s.popup.press('.snipform input', 'Enter');
    const file = path.join(dir, 'data', 'snippets.json');
    ok('los fragmentos se guardan en data/ junto al programa', await until(() => fs.existsSync(file)), file);
  } finally { await close(s); }
}

async function scenarioRevert(root) {
  console.log('\n● Revertir al disco (normal.html)');
  const file = path.join(root, 'normal.html');
  const s = await launch(APP, file, root);
  const status = () => s.toolbar.textContent('#status');
  const revert = async () => {
    await sleep(500); // un menú recién cerrado ignora el clic en su botón durante 400 ms
    await openMenu(s, 'file');
    await s.toolbar.waitForSelector('[data-menu="file"][aria-expanded="true"]');
    await s.popup.click('[data-msg="Revert"]');
  };
  const canUndo = () => s.popup.$eval('#i-undo', (b) => !b.disabled);
  try {
    await until(() => s.canvas.$('h1'));
    // Un cambio ya guardado: hay historial que deshacer, pero nada pendiente (no habrá diálogo).
    await s.canvas.click('h1');
    await s.panel.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'Insert', tag: 'p' })));
    await until(canUndo);
    await s.code.focus('#src');
    await s.code.keyboard.press('Control+S');
    await until(async () => /Guardado/.test(await status()));
    ok('revertir: antes hay algo que deshacer', await canUndo());
    // Otro programa cambia el archivo.
    fs.writeFileSync(file, fs.readFileSync(file, 'utf8').replace('>Cabecera</h1>', '>Cambiado fuera</h1>'));
    await revert();
    ok('revertir: el lienzo muestra lo que hay en disco', await until(() => s.canvas.$('h1 >> text="Cambiado fuera"')));
    ok('…y la vista de código también', await until(async () => (await codeText(s)).includes('Cambiado fuera')));
    ok('…el historial queda vacío (no se puede deshacer)', await until(async () => !(await canUndo())));
    ok('…y se avisa', /vuelto a leer del disco/.test(await status()), await status());
    // El archivo ya no está: el documento se queda como estaba y se explica.
    fs.rmSync(file);
    await revert();
    ok('revertir sin el archivo en disco: avisa del fallo', await until(async () => /^⚠/.test((await status()).trim())), await status());
    ok('…y el documento sigue como estaba', await s.canvas.$('h1 >> text="Cambiado fuera"'));
  } finally { await close(s); }
}

// Deja la ventana de la app y vuelve a ella, como una persona (ver focus.ps1).
function leaveAndReturn(pid) {
  return new Promise((resolve) => {
    const ps = spawn('powershell.exe', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', path.join(__dirname, 'focus.ps1'), '-ProcessId', String(pid)], { stdio: ['ignore', 'pipe', 'pipe'] });
    let out = '';
    ps.stdout.on('data', (d) => { out += d; });
    ps.stderr.on('data', (d) => { out += d; });
    ps.on('close', () => resolve(out.trim()));
  });
}

async function scenarioDisk(root) {
  console.log('\n● Cambios en disco hechos por otro programa (normal.html y disco.css)');
  const file = path.join(root, 'normal.html');
  const sheet = path.join(root, 'disco.css');
  fs.writeFileSync(sheet, 'h1 { color: red }\n');
  const s = await launch(APP, file, root);
  const pid = s.app.pid;
  const status = () => s.toolbar.textContent('#status');
  const post = (msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
  const check = () => post({ type: 'CheckDisk' });
  const read = () => fs.readFileSync(file, 'utf8');
  // Otro programa cambia el titular del archivo.
  const outside = (text) => fs.writeFileSync(file, read().replace(/(<h1[^>]*>)[^<]*/, '$1' + text));
  const heading = (text) => until(async () => (await s.canvas.textContent('h1').catch(() => '')) === text, 5000);
  const says = (re) => until(async () => re.test(await status()), 5000);
  const pageDirty = () => s.toolbar.$eval('#tabs .tab[data-tab^="p:"]', (t) => t.classList.contains('dirty') || /[●•*]/.test(t.textContent));
  // Un cambio propio: un párrafo tras el titular.
  const mine = async () => {
    await s.canvas.click('h1');
    await post({ type: 'Insert', tag: 'p' });
    return until(pageDirty, 4000);
  };
  // Un diálogo que no debía salir haría fallar lo siguiente: se busca durante un momento.
  const noDialog = async () => /SIN DIALOGO/.test(await answerDialog(pid, { button: '7', timeout: 2 }));
  try {
    await heading('Cabecera');
    // La app recién lanzada por la prueba puede no estar delante: se le da el foco una vez antes.
    await leaveAndReturn(pid);
    // 1. Sin cambios propios, al volver de verdad a la ventana, con el foco en cada vista.
    for (const [name, focus] of [['lienzo', () => s.canvas.click('h1')], ['código', () => s.code.click('#src')], ['panel', () => s.panel.click('body', { position: { x: 3, y: 3 } })]]) {
      await focus();
      outside('Desde ' + name);
      const out = await leaveAndReturn(pid);
      ok('al volver a la ventana (foco en ' + name + ') la página se recarga', !!(await heading('Desde ' + name)), out + ' · ' + (await status()));
    }
    ok('…la vista de código también', !!(await until(async () => (await codeText(s)).includes('Desde panel'), 4000)));
    ok('…la barra lo dice', !!(await says(/Recargado del disco: normal\.html/)), await status());
    ok('…y sigue sin cambios', !(await pageDirty()));
    await post({ type: 'Undo' });
    ok('deshacer vuelve a lo anterior', !!(await heading('Desde código')));
    await post({ type: 'Redo' });
    await heading('Desde panel');
    await post({ type: 'Save' });
    await says(/Guardado/);

    // 2. Con cambios propios: «No» los conserva, y guardar ya no pregunta.
    ok('un cambio propio deja la página sin guardar', !!(await mine()));
    outside('Suyo 2');
    let answer = answerDialog(pid, { button: '7' });
    await check();
    answer = await answer; ok('con cambios propios, pregunta', /^OK/.test(answer), answer + ' · ' + (await status()));
    ok('…«No» conserva lo propio', !!(await says(/Se conserva lo tuyo: normal\.html/)) && !!(await heading('Desde panel')), await status());
    await post({ type: 'Save' });
    ok('…y guardar lo escribe sin volver a preguntar', !!(await until(() => read().includes('Desde panel'), 5000)), await status());

    // 3. «Sí» recarga, y deshacer recupera lo propio.
    await mine();
    const count = await s.canvas.$$eval('p', (p) => p.length);
    outside('Suyo 3');
    answer = answerDialog(pid, { button: '6' });
    await check();
    await answer;
    ok('«Sí» recarga la página', !!(await heading('Suyo 3')), await status());
    await post({ type: 'Undo' });
    ok('…y deshacer recupera lo propio', !!(await heading('Desde panel')) && (await s.canvas.$$eval('p', (p) => p.length)) === count);

    // 4. Guardar sin haberlo visto: pregunta. La página tiene cambios (el deshacer).
    outside('Suyo 4');
    answer = answerDialog(pid, { button: '2' });
    await post({ type: 'Save' });
    answer = await answer; ok('guardar sobre un archivo cambiado pregunta', /^OK/.test(answer), answer + ' · ' + (await status()));
    ok('…«Cancelar» no lo toca y lo dice', !!(await says(/no se sobrescribió/)) && read().includes('Suyo 4'), await status());
    ok('…y al volver a la ventana no pregunta otra vez por lo mismo', await noDialog());
    answer = answerDialog(pid, { button: '1' });
    await post({ type: 'Save' });
    await answer;
    ok('…«Aceptar» escribe lo propio', !!(await until(() => read().includes('Desde panel'), 5000)), await status());

    // Recargada sola, deshecho y guardar: lo del otro programa no se pierde sin preguntar.
    outside('Suyo 4b');
    await check();
    await heading('Suyo 4b');
    await post({ type: 'Undo' });
    await heading('Desde panel');
    answer = answerDialog(pid, { button: '2' });
    await post({ type: 'Save' });
    answer = await answer;
    ok('deshacer una recarga y guardar pregunta', /^OK Sobrescribir/.test(answer) && read().includes('Suyo 4b'), answer);
    answer = answerDialog(pid, { button: '1' });
    await post({ type: 'Save' });
    await answer;
    await until(() => read().includes('Desde panel'), 5000);

    // 5. Página y hoja a la vez: una sola pregunta.
    await post({ type: 'OpenCss', path: 'disco.css' });
    await until(async () => (await codeText(s)).includes('color: red'), 4000);
    await s.code.fill('#src', 'h1 { color: blue }\n');
    await sleep(800);
    await mine();
    outside('Suyo 5');
    fs.writeFileSync(sheet, 'h1 { color: green }\n');
    answer = answerDialog(pid, { button: '6' });
    await check();
    answer = await answer;
    ok('página y hoja con cambios: pregunta', /^OK/.test(answer), answer);
    ok('…y mientras pregunta no se puede escribir detrás', /ventana bloqueada/.test(answer), answer);
    ok('…recarga la página', !!(await heading('Suyo 5')), await s.canvas.textContent('h1'));
    await showFileTab(s, 'disco.css');
    ok('…y la hoja', !!(await until(async () => (await codeText(s)).includes('green'), 4000)), await codeText(s));
    ok('…y no pregunta dos veces', /normal\.html, disco\.css/.test(await status()) && await noDialog(), await status());

    // 6. Al activar la pestaña, solo ella.
    fs.writeFileSync(sheet, 'h1 { color: black }\n');
    await showDocTab(s);
    await sleep(500);
    await showFileTab(s, 'disco.css');
    ok('activar una pestaña comprueba su archivo', !!(await until(async () => (await codeText(s)).includes('black'), 4000)), await status());

    // 7. Borrado: queda sin guardar y guardar lo vuelve a crear.
    await showDocTab(s);
    const before = read();
    fs.rmSync(file);
    await check();
    ok('borrado fuera: avisa y queda sin guardar', !!(await says(/Ya no está en el disco.*normal\.html/)) && await pageDirty(), await status());
    fs.writeFileSync(file, before);
    await check();
    ok('…si vuelve igual, deja de estar sin guardar', !!(await until(async () => !(await pageDirty()), 4000)));
    fs.rmSync(file);
    await check();
    await says(/Ya no está en el disco/);
    await until(pageDirty, 4000);
    await post({ type: 'Save' });
    ok('…y guardar lo vuelve a crear', !!(await until(() => fs.existsSync(file) && read() === before, 5000)), await status());
  } finally { await close(s); }
}

// Elementos de biblioteca (Library/*.lbi): crear, bloquear, insertar, actualizar y separar.
async function scenarioLibrary(root) {
  console.log('\n● Elementos de biblioteca (normal.html y blog/x.html)');
  const normal = path.join(root, 'normal.html'), blog = path.join(root, 'blog', 'x.html'), item = path.join(root, 'Library', 'pie.lbi');
  const read = (file) => fs.readFileSync(file, 'utf8');
  const OPEN = '<!-- #BeginLibraryItem "/Library/pie.lbi" -->', CLOSE = '<!-- #EndLibraryItem -->';
  fs.writeFileSync(normal, read(normal).replace('<footer>Pie común</footer>', '<footer><p>Pie común</p><img src="img/a.png" alt="a"></footer>'));
  // Una página cerrada que ya lo usa, escrita con otras mayúsculas.
  const closed = path.join(root, 'cerrada.html');
  fs.writeFileSync(closed, `<!DOCTYPE html>\n<html lang="es"><head><title>C</title></head><body>${OPEN.replace('pie', 'Pie')}<p>viejo</p>${CLOSE}</body></html>\n`);
  const s = await launch(APP, normal, root);
  const status = () => s.toolbar.textContent('#status');
  const says = (re) => until(async () => re.test(await status()), 5000);
  const post = (msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
  const dirtyTabs = async () => (await codeTabs(s)).filter((x) => x.includes('●'));
  const edit = async (id) => { await openMenu(s, 'edit'); await until(() => s.popup.$eval(id, (b) => !b.disabled && b.offsetParent !== null)); await s.popup.click(id); };
  const shows = (text) => until(async () => (await codeText(s)).includes(text), 5000);
  try {
    await until(() => s.canvas.$('footer img'));
    // Crear desde la selección.
    await post({ type: 'Select', id: await s.canvas.$eval('footer', (f) => +f.dataset.tkId) });
    await edit('#i-lib-make');
    await s.popup.fill('#regionform input', 'pie');
    await s.popup.press('#regionform input', 'Enter');
    ok('crear: el archivo nace en Library/, con los enlaces vistos desde allí', await until(() => fs.existsSync(item) && read(item).includes('../img/a.png'), 5000), await status());
    ok('…sin tocar lo demás del elemento', fs.existsSync(item) && read(item).replace(/^<meta charset="utf-8">\r?\n/, '') === '<footer><p>Pie común</p><img src="../img/a.png" alt="a"></footer>', fs.existsSync(item) ? read(item) : '');
    ok('…y la página lleva su copia marcada', await shows(`${OPEN}<footer><p>Pie común</p><img src="img/a.png" alt="a"></footer>${CLOSE}`), await status());
    ok('…bloqueada en el lienzo', await until(() => s.canvas.$('footer[data-tk-locked] p[data-tk-locked]')));

    // Bloqueo.
    await s.canvas.click('footer p');
    ok('seleccionar algo de la copia dice de qué archivo viene', !!(await says(/🔒.*\/Library\/pie\.lbi/)), await status());
    await s.canvas.dblclick('footer p');
    await sleep(300);
    ok('…y el doble clic no lo edita', !(await s.canvas.$eval('footer p', (p) => p.isContentEditable)));
    await s.code.focus('#src');
    await codeCaret(s, 'Pie común');
    await s.code.keyboard.type('Z');
    ok('código: escribir dentro se rechaza, nombra el archivo y se repone', !!(await says(/⚠.*\/Library\/pie\.lbi/)) && !!(await shows('<p>Pie común</p>')), await status());
    await codeCaret(s, 'Contenido propio');
    await s.code.keyboard.type('Mi ');
    ok('código: fuera se escribe', await until(() => s.canvas.$('p >> text="Mi Contenido propio"')));

    // Insertar en una página de otra carpeta, desde Recursos.
    await post({ type: 'OpenPath', path: 'blog/x.html' });
    await until(() => s.canvas.$('h1 >> text="Entrada"'));
    await s.canvas.click('h1');
    await s.panel.click('#assets-refresh');
    await until(() => s.panel.$('#assets-tabs .atab:has-text("Biblioteca 1")'));
    await s.panel.click('#assets-tabs .atab:has-text("Biblioteca")');
    await s.panel.click('#assets-list .asset');
    ok('insertar: la copia llega con sus marcas y sus enlaces', await shows(`${OPEN}<footer><p>Pie común</p><img src="../img/a.png" alt="a"></footer>${CLOSE}`), await status());
    ok('…y el lienzo ve la imagen', await until(() => s.canvas.$eval('footer img', (i) => i.naturalWidth === 1)));

    // Abrir el original, cambiarlo y guardarlo.
    await s.canvas.click('footer p');
    await says(/🔒/);
    await edit('#i-lib-open');
    ok('Edición → Abrir el original', await until(async () => (await codeText(s)).includes('../img/a.png') && (await s.toolbar.textContent('#tabs .tab.active')).includes('pie.lbi'), 5000), await status());
    await until(() => s.canvas.$('footer img'));
    ok('…con su lienzo y sin bloqueo', !(await s.canvas.$('[data-tk-locked]')) && await until(() => s.canvas.$eval('footer img', (i) => i.naturalWidth === 1)));
    await s.code.focus('#src');
    await codeCaret(s, 'Pie común');
    await s.code.keyboard.type('Nuevo ');
    await until(async () => (await dirtyTabs()).some((x) => x.includes('pie.lbi')));
    await s.code.keyboard.press('Control+s');
    ok('guardarlo pone al día las tres páginas', !!(await says(/páginas puestas al día \(sin guardar\): 3/)), await status());
    ok('…abiertas y cerrada quedan sin guardar', await until(async () => { const d = await dirtyTabs(); return ['normal.html', 'x.html', 'cerrada.html'].every((n) => d.some((x) => x.includes(n))); }), (await codeTabs(s)).join(' | '));
    ok('…y en disco aún no cambian', !read(normal).includes('Nuevo') && read(closed).includes('viejo'));
    await s.toolbar.focus('#tabs .tab.active');
    await s.toolbar.keyboard.press('Control+Alt+s');
    ok('Guardar todo las escribe', await until(() => [normal, blog, closed].every((f) => read(f).includes('<p>Nuevo Pie común</p>')), 6000), await status());
    ok('…cada una con sus enlaces y la marca como estaba', read(normal).includes('src="img/a.png"') && read(blog).includes('src="../img/a.png"') && read(closed).includes('"/Library/Pie.lbi"') && read(closed).includes('src="img/a.png"'), read(closed));

    // Insertar en el propio original, sin nada seleccionado: sigue siendo un trozo de página.
    await showFileTab(s, 'pie.lbi');
    await until(() => s.canvas.$('footer img'));
    await post({ type: 'Select', id: null });
    await post({ type: 'Insert', tag: 'hr' });
    await until(() => s.canvas.$('hr'));
    await s.code.focus('#src');
    await s.code.keyboard.press('Control+s');
    ok('insertar algo en el original no lo convierte en una página entera', await until(() => read(item).includes('<hr>'), 4000) && !/<html|<body/.test(read(item)), read(item));

    // La página que estaba cerrada quedó como texto: allí la copia también está protegida, y se ve
    // lo que le pone Guardar todo aunque el cursor esté en ella.
    await showFileTab(s, 'cerrada.html');
    ok('la página cerrada recibe el cambio en su pestaña de texto', !!(await shows('<hr>')), await status());
    await s.code.focus('#src');
    await codeCaret(s, 'Nuevo Pie');
    await s.code.keyboard.type('Z');
    ok('…donde escribir dentro de la copia también se rechaza y se repone', !!(await says(/⚠.*\/Library\/Pie\.lbi/)) && !!(await until(async () => !(await codeText(s)).includes('ZNuevo'))), await status());
    await showFileTab(s, 'pie.lbi');
    await until(() => s.canvas.$('footer img'));
    await s.code.focus('#src');
    await codeCaret(s, 'Nuevo Pie');
    await s.code.keyboard.type('Muy ');
    await until(async () => (await dirtyTabs()).some((x) => x.includes('pie.lbi')));
    await showFileTab(s, 'cerrada.html');
    await until(async () => (await codeText(s)).includes('<title>C</title>'));
    await s.code.focus('#src');
    await codeCaret(s, '<title>');
    await s.code.keyboard.press('Control+Alt+s');
    ok('Guardar todo desde esa pestaña: el código muestra lo nuevo', !!(await shows('Muy Nuevo Pie')) && await until(() => [normal, blog, closed].every((f) => read(f).includes('Muy Nuevo Pie')), 6000), await status());

    // Separar, editar y deshacer.
    await showFileTab(s, 'normal.html');
    await until(() => s.canvas.$('p >> text="Mi Contenido propio"'));
    await until(() => s.canvas.$('footer p[data-tk-locked]'));
    await s.canvas.click('footer p');
    await says(/🔒/);
    await edit('#i-lib-detach');
    ok('separar quita las marcas y el bloqueo', await until(async () => !(await codeText(s)).includes('LibraryItem') && !(await s.canvas.$('[data-tk-locked]')), 5000), await status());
    await s.code.focus('#src');
    await codeCaret(s, 'Muy Nuevo Pie');
    await s.code.keyboard.type('Mío ');
    ok('…y ya se puede editar', await until(() => s.canvas.$('footer p >> text="Mío Muy Nuevo Pie común"')), await status());
    await post({ type: 'Undo' });
    await until(async () => !(await codeText(s)).includes('Mío'));
    for (let i = 0; i < 6 && !(await codeText(s)).includes('LibraryItem'); i++) { await post({ type: 'Undo' }); await sleep(400); }
    ok('…deshacer lo vuelve a bloquear', await until(() => s.canvas.$('footer p[data-tk-locked]')), await status());
  } finally { await close(s); }
}

async function scenarioRecent(site) {
  console.log('\n● Recientes y arranque');
  const config = path.join(APP_DIR, 'data', 'config.json');
  const readConfig = () => JSON.parse(fs.readFileSync(config, 'utf8'));
  const status = (s) => s.toolbar.textContent('#status');
  const recentItems = (s) => s.popup.$$eval('#sub-recent .item.recent', (b) => b.map((x) => x.innerText.replace(/\s+/g, ' ').trim()));
  const openRecentMenu = async (s) => {
    // El shell toma por «cerrar» un clic en el botón de un menú cerrado hace menos de 400 ms.
    await sleep(500);
    await openMenu(s, 'file');
    await s.toolbar.waitForSelector('[data-menu="file"][aria-expanded="true"]');
    await s.popup.waitForSelector('#m-file:not([hidden])');
    await s.popup.click('#m-file [data-sub="recent"]');
    await s.popup.waitForSelector('#sub-recent:not([hidden])');
    await sleep(300); // la ventana del menú crece para dar sitio al submenú
  };
  // Un idioma ya guardado: recordar archivos no debe borrarlo (la interfaz sigue en español por TEMIKTLI_LANG).
  fs.mkdirSync(path.dirname(config), { recursive: true });
  fs.writeFileSync(config, '{ "language": "fr" }');

  // Primera sesión: about.html y, desde el sitio, blog/x.html (así su raíz es el sitio y no blog/).
  let s = await launch(APP, path.join(site, 'about.html'), site);
  try {
    await until(() => s.canvas.$('a'));
    await s.panel.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'OpenPath', path: 'blog/x.html' })));
    await until(() => s.canvas.$('h1.titulo'));
    const cfg = await until(() => { const c = readConfig(); return c.recent && c.recent.length === 2 && c; });
    const recent = (cfg && cfg.recent) || [];
    ok('recientes: se guardan en config.json, el último abierto el primero',
      recent.length === 2 && /blog[\\/]x\.html$/.test(recent[0].path) && /about\.html$/.test(recent[1].path), JSON.stringify(recent));
    ok('recientes: cada uno guarda la raíz del sitio', recent.length === 2 && recent.every((r) => r.root && r.root.toLowerCase() === site.toLowerCase()), JSON.stringify(recent));
    ok('recientes: el idioma guardado sigue en config.json', cfg && cfg.language === 'fr');
  } finally { await close(s); }

  // Abierta por argumento, sin pasar por el sitio: recupera la raíz que tenía en Recientes.
  s = await launch(APP, path.join(site, 'blog', 'x.html'), site);
  try {
    const color = await until(() => s.canvas.$eval('h1', (h) => getComputedStyle(h).color).then((c) => c === 'rgb(51, 102, 153)' && c));
    ok('por argumento: una página ya conocida recupera la raíz de su sitio (carga ../css/main.css)', color, color || 'sin el color de la hoja');
    const first = (readConfig().recent || [])[0];
    ok('…y la raíz guardada no se estrecha', first && first.root && first.root.toLowerCase() === site.toLowerCase(), JSON.stringify(first));
  } finally { await close(s); }

  // Segunda sesión, sin argumento: se reabre la sesión (about.html y blog/x.html, activa) con la raíz del sitio.
  s = await launch(APP, null, site);
  try {
    const color = await until(() => s.canvas.$eval('h1', (h) => getComputedStyle(h).color).then((c) => c === 'rgb(51, 102, 153)' && c));
    ok('arranque: reabre la pestaña activa de la sesión con su raíz (carga ../css/main.css)', color, color || 'sin el color de la hoja');
    await openRecentMenu(s);
    const items = await recentItems(s);
    ok('Archivo → Recientes lista los dos, el abierto el primero', items.length === 2 && items[0].startsWith('x.html') && items[1].startsWith('about.html'), items.join(' | '));
    await s.popup.locator('#sub-recent .item.recent').nth(1).click();
    ok('recientes: elegir uno lo abre', await until(() => s.canvas.$('a[href="index.html"]')));

    // Un reciente cuyo archivo ya no existe: se avisa y se quita, sin cerrar lo abierto.
    fs.rmSync(path.join(site, 'blog', 'x.html'));
    await openRecentMenu(s);
    // Con la sesión, about.html ya estaba abierta y elegirla no la sube en la lista: se elige por nombre.
    await s.popup.locator('#sub-recent .item.recent', { hasText: 'x.html' }).click();
    ok('recientes: uno que ya no existe se avisa', await until(async () => /ya no existe/.test(await status(s))), await status(s));
    ok('…se quita de la lista', await until(() => readConfig().recent.length === 1), JSON.stringify(readConfig().recent));
    ok('…y el documento abierto sigue ahí', await s.canvas.$('a[href="index.html"]'));

    await openRecentMenu(s);
    await s.popup.click('#recent-clear');
    ok('recientes: «Vaciar lista» la vacía', await until(() => !readConfig().recent), JSON.stringify(readConfig()));
    ok('…y conserva el idioma', readConfig().language === 'fr');
    await openRecentMenu(s);
    ok('…y el submenú dice que no hay', /Sin archivos recientes/.test(await s.popup.textContent('#sub-recent')), await s.popup.textContent('#sub-recent'));
    await s.popup.keyboard.press('Escape');
  } finally { await close(s); }

  // Pantalla de inicio: sin argumento y sin sesión que reabrir. Los recientes (el último ya no
  // existe; el segundo sí) solo se ofrecen: no se abre ninguno solo.
  // Al cerrarse un menú, Rust oculta la vista y esta deja todos sus menús ocultos.
  const startShown = (s) => s.popup.evaluate(() => !document.getElementById('m-start').hidden);
  const startItems = (s) => s.popup.$$eval('#m-start .item.recent', (b) => b.map((x) => x.innerText.replace(/\s+/g, ' ').trim()));
  const seed = () => fs.writeFileSync(config, JSON.stringify({ recent: [
    { path: path.join(site, 'borrado.html'), root: site }, { path: path.join(site, 'orphan.html'), root: site }] }));
  // Renombrar el documento abierto desde Archivos: el reciente sigue al archivo y al arrancar se
  // reabre con su nombre nuevo (nadie enlaza a orphan.html, así que no hay diálogo).
  const renamed = path.join(site, 'suelta.html');
  s = await launch(APP, path.join(site, 'orphan.html'), site);
  try {
    await until(() => s.canvas.$('p >> text="Nadie me enlaza"'));
    await s.panel.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'RenamePath', path: 'orphan.html', new_name: 'suelta.html' })));
    ok('renombrar: el archivo cambia de nombre', await until(() => fs.existsSync(renamed) && !fs.existsSync(path.join(site, 'orphan.html'))));
    const paths = await until(() => { const r = (readConfig().recent || []).map((x) => x.path); return /suelta\.html$/.test(r[0] || '') && r; }, 3000);
    ok('renombrar: el reciente sigue al archivo', paths && !paths.some((p) => /orphan\.html$/.test(p)), JSON.stringify(readConfig().recent));
  } finally { await close(s); }
  s = await launch(APP, null, site);
  try {
    ok('…y al arrancar se reabre con su nombre nuevo', await until(() => s.canvas.$('p >> text="Nadie me enlaza"'), 4000));
    ok('…sin pantalla de inicio', !(await startShown(s)));
  } finally { await close(s); }
  if (fs.existsSync(renamed)) fs.renameSync(renamed, path.join(site, 'orphan.html'));

  seed();
  s = await launch(APP, null, site);
  try {
    ok('arranque: sin sesión, aunque haya recientes → pantalla de inicio', await until(() => startShown(s)));
    const items = await startItems(s);
    ok('pantalla de inicio: lista los recientes', items.length === 2 && items[0].startsWith('borrado.html') && items[1].startsWith('orphan.html'), items.join(' | '));
    ok('pantalla de inicio: debajo queda la página en blanco', /<body>\s*<\/body>/.test(await codeText(s)));
    // Como las maquetas: `lang="en"` aunque la interfaz esté en español.
    const blankLang = (/<html lang="([^"]*)">/.exec(await codeText(s)) || [])[1];
    ok('…y la página en blanco lleva lang="en", sea cual sea el idioma de la interfaz', blankLang === 'en', String(blankLang));
    ok('localizar: desactivado mientras el documento no esté guardado', await s.panel.$eval('#locate', (b) => b.disabled));
    await s.popup.keyboard.press('Escape');
    ok('pantalla de inicio: Esc la cierra', await until(async () => !(await startShown(s))));
    // La página en blanco se puede usar: nada queda bloqueado.
    await s.panel.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'Insert', tag: 'p' })));
    ok('…y la página en blanco se puede editar', await until(() => s.canvas.$('body > p')));
  } finally { await close(s); }

  seed();
  s = await launch(APP, null, site);
  try {
    await until(() => startShown(s));
    await s.popup.locator('#m-start .item.recent').nth(1).click();
    ok('pantalla de inicio: un clic en un reciente lo abre', await until(() => s.canvas.$('p >> text="Nadie me enlaza"')));
    ok('…y la pantalla se cierra', await until(async () => !(await startShown(s))));

    // Archivo → Nuevo → Básica (sin cambios pendientes: no hay diálogo).
    await sleep(500);
    await openMenu(s, 'file');
    await s.toolbar.waitForSelector('[data-menu="file"][aria-expanded="true"]');
    await s.popup.click('#m-file [data-sub="new"]');
    await s.popup.waitForSelector('#sub-new:not([hidden])');
    await sleep(300);
    const names = await s.popup.$$eval('#sub-new .item', (b) => b.map((x) => x.innerText.trim()));
    ok('Archivo → Nuevo ofrece las cuatro maquetas', names.length === 4 && names[0] === 'Página en blanco' && /^Básica/.test(names[1]), names.join(' | '));
    await s.popup.locator('#sub-new .item').nth(1).click();
    ok('Nuevo → Básica: el lienzo tiene la cabecera', await until(() => s.canvas.$('header h1')));
    ok('…el documento es nuevo, sin archivo y en inglés', /<html lang="en">/.test(await codeText(s)) && /<title>Untitled<\/title>/.test(await codeText(s)));
    ok('…y se avisa', /Documento nuevo: Básica/.test(await status(s)), await status(s));
  } finally { await close(s); }

  // «Nuevo» también está en la pantalla de inicio.
  seed();
  s = await launch(APP, null, site);
  try {
    await until(() => startShown(s));
    const names = await s.popup.$$eval('#m-start .item.starter', (b) => b.map((x) => x.innerText.trim()));
    ok('pantalla de inicio: ofrece las maquetas', names.length === 4 && names[3] === 'Portada', names.join(' | '));
    await s.popup.locator('#m-start .item.starter').nth(3).click();
    ok('pantalla de inicio: Portada crea la página', await until(async () => (await s.canvas.$$('section')).length === 3));
    ok('…y la pantalla se cierra', await until(async () => !(await startShown(s))));
  } finally { await close(s); }

  // Si no cabe en la ventana, la pantalla de inicio se desplaza: con la rueda se llega a «Abrir…».
  seed();
  s = await launch(APP, null, site);
  try {
    await until(() => startShown(s));
    await s.popup.setViewportSize({ width: 440, height: 180 });
    await s.popup.mouse.move(200, 90);
    await s.popup.mouse.wheel(0, 2000);
    const reached = await until(() => s.popup.evaluate(() => {
      const items = document.querySelectorAll('#m-start .item');
      const r = items[items.length - 1].getBoundingClientRect();
      return r.top >= 0 && r.bottom <= window.innerHeight;
    }), 3000);
    ok('pantalla de inicio: si no cabe en la ventana, se desplaza hasta «Abrir…»', reached);
    const bar = await s.popup.evaluate(() => { const m = document.getElementById('m-start'); return m.offsetWidth - m.clientWidth; });
    ok('…y la barra de desplazamiento cabe en el margen de la lista (no tapa las opciones)', bar <= 12, bar + ' px');
  } finally { await close(s); }
}

async function scenarioCode(root) {
  console.log('\n● Comandos de la vista de código (normal.html)');
  const s = await launch(APP, path.join(root, 'normal.html'), root);
  const status = () => s.toolbar.textContent('#status');
  const H1 = '<h1 class="titulo">Cabecera</h1>';
  const P = '<p>Contenido propio</p>';
  try {
    await until(async () => (await codeText(s)).includes(H1));
    await s.code.focus('#src');

    // Duplicar línea, y un solo Ctrl+Z para deshacerla.
    await codeCaret(s, 'Cabecera');
    await s.code.keyboard.press('Control+D');
    ok('Ctrl+D duplica la línea del cursor', count(await codeText(s), H1) === 2);
    await s.code.keyboard.press('Control+Z');
    ok('…y un solo Ctrl+Z la deshace', count(await codeText(s), H1) === 1);
    // Duplicar justo después de escribir (lo más habitual) es un paso de deshacer aparte, y lo
    // que se escribe a continuación, otro.
    const FOOT = '<footer>Pie común</footer>';
    await codeCaret(s, FOOT, FOOT.length);
    await s.code.keyboard.type('x');
    await s.code.keyboard.press('Control+D');
    const twice = count(await codeText(s), FOOT + 'x');
    await s.code.keyboard.press('Control+Z');
    ok('Ctrl+D justo después de escribir se deshace sin llevarse lo escrito', twice === 2 && count(await codeText(s), FOOT + 'x') === 1, twice + ' → ' + count(await codeText(s), FOOT + 'x'));
    await s.code.keyboard.press('Control+D');
    await s.code.keyboard.type('y');
    await s.code.keyboard.press('Control+Z');
    ok('…y lo escrito después de duplicar se deshace sin llevarse la copia', count(await codeText(s), FOOT + 'x') === 2 && !(await codeText(s)).includes('xy'), JSON.stringify((await codeText(s)).slice(-80)));
    await s.code.keyboard.press('Control+Z');
    await s.code.evaluate((f) => {
      const ta = document.getElementById('src');
      const at = ta.value.indexOf(f + 'x') + f.length;
      ta.setSelectionRange(at, at + 1);
    }, FOOT);
    await s.code.keyboard.press('Delete');
    ok('(lo escrito para la prueba se quita)', count(await codeText(s), FOOT) === 1 && !(await codeText(s)).includes(FOOT + 'x'));
    // Con Alt pulsado (AltGr es Ctrl+Alt) no es un atajo.
    await s.code.keyboard.press('Control+Alt+d');
    ok('Ctrl+Alt+D no hace nada: así se escriben caracteres con AltGr', count(await codeText(s), H1) === 1);

    // Comentar y descomentar.
    await codeCaret(s, 'Cabecera');
    await s.code.keyboard.press('Control+/');
    ok('Ctrl+/ comenta la línea', (await codeText(s)).includes('\n<!-- ' + H1 + ' -->\n'));
    await s.code.keyboard.press('Control+/');
    ok('…y otra vez la deja como estaba', (await codeText(s)).includes('\n' + H1 + '\n'));
    // Lo que ya lleva un comentario no se puede meter en otro.
    await s.code.keyboard.press('Control+/');
    await s.code.evaluate(() => {
      const ta = document.getElementById('src');
      ta.setSelectionRange(ta.value.indexOf('<!-- <h1'), ta.value.indexOf('<footer>') - 1);
    });
    const commented = await codeText(s);
    await s.code.keyboard.press('Control+/');
    const warned = await until(async () => /No se puede comentar/.test(await status()), 3000);
    ok('Ctrl+/ sobre algo que ya lleva un comentario avisa y no cambia nada', warned && (await codeText(s)) === commented, await status());
    await codeCaret(s, 'Cabecera');
    await s.code.keyboard.press('Control+/');
    ok('(el comentario de la prueba se quita)', (await codeText(s)).includes('\n' + H1 + '\n'));

    // Mayúsculas y minúsculas.
    await codeSelect(s, 'propio');
    await s.code.keyboard.press('Control+Shift+U');
    ok('Ctrl+Mayús+U pasa a mayúsculas y conserva la selección', (await codeText(s)).includes('Contenido PROPIO') && (await codePicked(s)) === 'PROPIO');
    await s.code.keyboard.press('Control+U');
    ok('Ctrl+U pasa a minúsculas', (await codeText(s)).includes(P) && (await codePicked(s)) === 'propio');

    // Ir a línea.
    await s.code.keyboard.press('Control+G');
    ok('Ctrl+G abre la barra con el foco en su campo', await s.code.evaluate(() => !!document.getElementById('gotobar') && !document.getElementById('gotobar').hidden && document.activeElement.id === 'gq'));
    const lines = (await codeText(s)).split('\n').length;
    ok('…que dice cuántas líneas hay', await s.code.evaluate(() => (document.getElementById('gcount') || {}).textContent) === '1–' + lines);
    await s.code.keyboard.type('3:2');
    await s.code.keyboard.press('Enter');
    const went = await s.code.evaluate(() => {
      const ta = document.getElementById('src'), bar = document.getElementById('gotobar');
      return { hidden: !!bar && bar.hidden, focus: document.activeElement === ta, at: ta.selectionStart, want: window.codeOps.gotoTarget(ta.value, '3:2') };
    });
    ok('Enter salta a la línea y columna y devuelve el foco al código', went.hidden && went.focus && went.at === went.want && went.at > 0, JSON.stringify(went));
    await s.code.keyboard.press('Control+G');
    await s.code.keyboard.press('Escape');
    const left = await s.code.evaluate(() => {
      const ta = document.getElementById('src'), bar = document.getElementById('gotobar');
      return { hidden: !!bar && bar.hidden, focus: document.activeElement === ta, at: ta.selectionStart };
    });
    ok('Esc cierra la barra sin mover el cursor', left.hidden && left.focus && left.at === went.at, JSON.stringify(left));
    // Buscar e Ir a línea no conviven: abrir una cierra la otra.
    await s.code.keyboard.press('Control+F');
    await s.code.keyboard.press('Control+G');
    ok('Ctrl+G con Buscar abierto lo cierra', await s.code.evaluate(() => document.getElementById('findbar').hidden && !!document.getElementById('gotobar') && !document.getElementById('gotobar').hidden));
    await s.code.keyboard.press('Control+F');
    ok('…y Ctrl+F cierra Ir a línea', await s.code.evaluate(() => !document.getElementById('findbar').hidden && !!document.getElementById('gotobar') && document.getElementById('gotobar').hidden));
    await s.code.keyboard.press('Escape');

    // La etiqueta pareja se resalta al poner el cursor en un nombre de etiqueta.
    const pairs = () => s.code.$$eval('#mkc mark.pair', (ms) => ms.map((m) => m.textContent));
    await codeCaret(s, '<h1 class', 2);
    await s.code.keyboard.press('ArrowRight');
    // (Se espera a la pareja de este cursor: la del anterior puede seguir pintada un instante.)
    const pair = await until(async () => { const p = await pairs(); return p.join() === 'h1,h1' && p; }, 3000);
    ok('el cursor en un nombre de etiqueta resalta la apertura y el cierre', !!pair, (pair || await pairs()).join());
    await codeCaret(s, 'Cabecera', 2);
    await s.code.keyboard.press('ArrowRight');
    ok('…y fuera de un nombre no hay nada resaltado', await until(async () => (await pairs()).length === 0, 3000));
    // Las coincidencias de Buscar mandan sobre la pareja.
    await codeCaret(s, '<h1 class', 2);
    await s.code.keyboard.press('ArrowRight');
    await until(async () => (await pairs()).length === 2, 3000);
    await s.code.keyboard.press('Control+F');
    await s.code.keyboard.type('Cabecera');
    const found = await until(() => s.code.$$eval('#mkc mark.cur, #mkc mark.m', (ms) => ms.length > 0), 3000);
    ok('con coincidencias de Buscar a la vista no se pinta la pareja', found && (await pairs()).length === 0);
    await s.code.keyboard.press('Escape');

    // Etiqueta padre e hija.
    await codeCaret(s, 'Contenido propio', 3);
    await s.code.keyboard.press('Alt+ArrowUp');
    ok('Alt+↑ selecciona la etiqueta que rodea al cursor', (await codePicked(s)) === P, await codePicked(s));
    await s.code.keyboard.press('Alt+ArrowUp');
    const body = await codePicked(s);
    ok('…y otra vez, la de fuera', body.startsWith('<body>') && body.endsWith('</body>'), body.slice(0, 20));
    await s.code.keyboard.press('Alt+ArrowDown');
    ok('Alt+↓ baja a la primera de dentro', (await codePicked(s)) === H1, await codePicked(s));
    // Con la lista de sugerencias abierta, mandan sobre las flechas de la lista.
    await codeCaret(s, '<footer>');
    await s.code.keyboard.type('<d');
    const listed = await until(() => s.code.$eval('#ac', (a) => !a.hidden), 3000);
    await s.code.keyboard.press('Alt+ArrowUp');
    const shut = await s.code.$eval('#ac', (a) => a.hidden);
    ok('Alt+↑ con la lista de sugerencias abierta la cierra y selecciona', listed && shut && (await codePicked(s)).length > 0, await codePicked(s));
    await codeSelect(s, '<d');
    await s.code.keyboard.press('Delete');

    // Edición → Código lanza los mismos comandos sobre la selección del código.
    const editMenu = async () => {
      await sleep(500);   // un menú recién cerrado no se reabre al instante
      await openMenu(s, 'edit');
      await s.popup.waitForSelector('#m-edit:not([hidden])');
    };
    await codeCaret(s, 'Cabecera');
    await editMenu();
    await s.popup.click('#i-code', { timeout: 3000 }).catch(() => {});
    const kbds = await s.popup.$$eval('#sub-code:not([hidden]) kbd', (ks) => ks.map((k) => k.textContent.trim()));
    ok('Edición → Código: diez comandos con su atajo', kbds.length === 10 && kbds.every(Boolean), kbds.join(' · '));
    ok('…con etiqueta padre e hija disponibles en un HTML', await s.popup.evaluate(() => ['c-parent', 'c-child'].every((id) => document.getElementById(id) && !document.getElementById(id).disabled)));
    await s.popup.click('#c-duplicate', { timeout: 3000 }).catch(() => {});
    ok('Edición → Código → Duplicar línea duplica la del cursor', await until(async () => count(await codeText(s), H1) === 2, 3000));
    ok('…el menú se cierra y el foco queda en el código', await until(() => s.popup.$eval('#m-edit', (m) => m.hidden), 3000) && await s.code.evaluate(() => document.activeElement.id === 'src'));
    await s.code.keyboard.press('Control+Z');
    ok('…y se deshace con Ctrl+Z', count(await codeText(s), H1) === 1);
    ok('Ayuda: los atajos de código están en la lista', await s.popup.evaluate(() => ['Duplicar línea', 'Equilibrar llaves', 'Ir a línea', 'Seleccionar etiqueta padre'].every((x) => document.getElementById('help-list').textContent.includes(x))));

    // Una hoja de estilo: llaves, comentario de CSS, y sin etiquetas que seleccionar.
    await s.panel.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'OpenCss', path: 'css/main.css' })));
    await until(async () => (await codeText(s)).startsWith('.titulo'));
    await s.code.focus('#src');
    await codeCaret(s, 'color');
    await s.code.keyboard.press('Control+M');
    ok('Ctrl+M selecciona lo de dentro de las llaves', (await codePicked(s)) === ' color: #336699; ', await codePicked(s));
    await s.code.keyboard.press('Control+M');
    ok('…y otra vez, también las llaves', (await codePicked(s)) === '{ color: #336699; }', await codePicked(s));
    await s.code.keyboard.press('Alt+ArrowUp');
    ok('Alt+↑ en una hoja de estilo no hace nada', (await codePicked(s)) === '{ color: #336699; }');
    await s.code.keyboard.press('Control+/');
    ok('Ctrl+/ en una hoja de estilo pone un comentario de CSS', (await codeText(s)).startsWith('/* .titulo { color: #336699; } */'));
    await s.code.keyboard.press('Control+/');
    ok('…y lo quita', (await codeText(s)).startsWith('.titulo { color: #336699; }'));
    // Un comentario vacío se quita sin dejar nada: un cambio que no escribe ningún texto.
    await s.code.evaluate(() => { const ta = document.getElementById('src'); ta.setSelectionRange(ta.value.length, ta.value.length); });
    await s.code.keyboard.type('/* */');
    await s.code.keyboard.press('Control+/');
    ok('Ctrl+/ sobre un comentario vacío lo quita entero', (await codeText(s)) === '.titulo { color: #336699; }\n', JSON.stringify(await codeText(s)));
    await s.code.keyboard.press('Control+Z');
    ok('…y Ctrl+Z lo devuelve', (await codeText(s)).endsWith('/* */'), JSON.stringify(await codeText(s)));

    // El menú sabe qué se puede hacer: sin etiquetas en una hoja de estilo, y nada sin código a la vista.
    await editMenu();
    ok('al reabrir Edición, el submenú Código vuelve a estar cerrado', await s.popup.evaluate(() => document.getElementById('sub-code').hidden && !document.getElementById('i-code').classList.contains('open')));
    ok('Edición → Código: con una hoja de estilo, etiqueta padre e hija están desactivadas', await until(() => s.popup.evaluate(() => {
      const off = (id) => !!document.getElementById(id) && document.getElementById(id).disabled;
      return off('c-parent') && off('c-child') && !off('c-balance') && !off('i-code');
    }), 3000));
    await s.popup.keyboard.press('Escape');
    await s.popup.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'SetLayout', layout: 'canvas' })));
    await editMenu();
    ok('Edición → Código: sin la vista de código a la vista, está desactivado', await until(() => s.popup.evaluate(() => !!document.getElementById('i-code') && document.getElementById('i-code').disabled), 3000));
    await s.popup.hover('#i-code', { timeout: 3000 }).catch(() => {});
    await sleep(300);
    ok('…y pasar el ratón por encima no abre el submenú', await s.popup.evaluate(() => !!document.getElementById('sub-code') && document.getElementById('sub-code').hidden));
    await s.popup.keyboard.press('Escape');
  } finally { await close(s); }
}

// Fase 8: los archivos de texto del sitio que no son páginas ni hojas se abren en pestañas.
async function scenarioTypes(root) {
  console.log('\n● Otros tipos de archivo en pestañas (normal.html)');
  const w = (rel, data) => { const p = path.join(root, rel); fs.mkdirSync(path.dirname(p), { recursive: true }); fs.writeFileSync(p, data); };
  const JS = '// app\nconst saludo = "hola-tipos";\n';
  const SVG = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><g><circle r="4"/></g></svg>\n';
  w('js/app.js', JS);
  w('img/logo.svg', SVG);
  w('notas.txt', 'apuntes: <b>esto no es html</b> &amp; "tampoco"\n');
  w('datos.json', '{"a": [1, "}"]}\n');
  w('binario.txt', Buffer.from([0x63, 0x00, 0x66, 0xe9]));   // ni UTF-8 ni texto
  w('grande.js', 'a'.repeat(1100000));
  // Dos archivos con los fines de línea de Windows: uno se abre y se guarda; el otro solo se busca.
  const WIN = '// uno\r\n// dos\r\nconst marca = "crlf-abierto";\r\n';
  w('js/win.js', WIN);
  w('js/cerrado.js', '// uno\r\n// dos\r\nconst otra = "crlf-cerrado";\r\n');
  // Un .php de un sitio antiguo, en Windows-1252, que declara su codificación con <meta>.
  const PHP = '<?php $titulo = "Año"; ?><html><head><meta charset="windows-1252"></head><body><h1 class="<?= $clase ?>">Canción</h1></body></html>\n';
  w('viejo.php', Buffer.from(PHP, 'latin1'));
  const s = await launch(APP, path.join(root, 'normal.html'), root);
  const status = () => s.toolbar.textContent('#status');
  const post = (msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
  const activeTab = () => s.toolbar.$eval('#tabs .tab.active', (t) => t.textContent).catch(() => '');
  const hasTab = async (name) => (await codeTabs(s)).some((x) => x.includes(name));
  // Abre `rel` en su pestaña (el mensaje que manda el panel Archivos) y espera a verla activa.
  const openTab = async (rel) => {
    await post({ type: 'OpenCss', path: rel });
    return !!(await until(async () => (await activeTab()).includes(rel.split('/').pop()), 4000));
  };
  // Escribe en la vista de código como lo hace el teclado (un `input`), sin los cierres automáticos:
  // `all` sustituye todo el texto; si no, se añade al final.
  const write = (text, all = false) => s.code.evaluate(([t, a]) => {
    const ta = document.getElementById('src');
    ta.focus();
    ta.setSelectionRange(a ? 0 : ta.value.length, ta.value.length);
    document.execCommand('insertText', false, t);
  }, [text, all]);
  const dirtyTab = (name) => until(async () => (await codeTabs(s)).some((x) => x.includes(name) && x.includes('●')), 4000);
  // El HTML de la capa de colores de la vista de código, una vez que muestra el texto que empieza por `start`.
  const hl = async (start) => {
    await until(async () => (await codeText(s)).startsWith(start), 3000);
    await until(() => s.code.$eval('#hlc', (c, st) => c.textContent.startsWith(st), start), 3000);
    return s.code.$eval('#hlc', (c) => c.innerHTML);
  };
  const has = (html, ...classes) => classes.every((c) => html.includes('class="' + c + '"'));
  // Los errores de JavaScript de la vista de código, por si un comando falla en silencio.
  const codeErrors = [];
  s.code.on('pageerror', (e) => codeErrors.push(String(e && e.message || e)));
  s.code.on('console', (m) => { if (m.type() === 'error') codeErrors.push(m.text()); });
  try {
    await until(() => s.canvas.$('h1'));

    // El panel Archivos: un .js del sitio se abre en una pestaña, igual que una hoja.
    const rowBtn = (rel) => '#files .f[data-path="' + rel + '"] .name';
    await until(() => s.panel.$(rowBtn('js/app.js')), 5000);
    const jsRow = await s.panel.$eval(rowBtn('js/app.js'), (b) => [b.disabled, b.title]).catch(() => []);
    ok('Archivos: la fila de un .js está activa y dice su ruta', jsRow[0] === false && jsRow[1] === 'js/app.js', JSON.stringify(jsRow));
    ok('…y la de un tipo de fuera de la tabla sigue desactivada', await s.panel.$eval(rowBtn('media/intro.mp4'), (b) => b.disabled).catch(() => false));
    await s.panel.click(rowBtn('js/app.js'), { timeout: 3000 }).catch(() => {});
    ok('un clic en la fila de un .js lo abre en una pestaña', await until(async () => (await activeTab()).includes('app.js'), 4000));
    ok('…con su texto', await until(async () => (await codeText(s)).startsWith('// app'), 3000));

    // Cada tipo, con el color de su lenguaje.
    let colors = await hl('// app');
    ok('un .js se colorea como JavaScript', has(colors, 'c-comment', 'c-kw', 'c-str') && !colors.includes('c-tag'), colors.slice(0, 200));
    // Los comandos de código siguen el lenguaje de la pestaña: en un .js, «//»; y nada de HTML.
    await s.code.focus('#src');
    await codeCaret(s, 'const saludo', 3);
    await s.code.keyboard.press('Control+/');
    ok('Ctrl+/ en un .js pone «//» delante de la línea', await until(async () => (await codeText(s)) === '// app\n// const saludo = "hola-tipos";\n', 3000), JSON.stringify(await codeText(s)));
    await s.code.keyboard.press('Control+Z');
    ok('…y Ctrl+Z la devuelve', await until(async () => (await codeText(s)) === JS, 3000), JSON.stringify(await codeText(s)));
    await codeCaret(s, JS, JS.length);
    await s.code.keyboard.type('<p>');
    ok('escribir una etiqueta en un .js no añade su cierre', (await codeText(s)) === JS + '<p>', JSON.stringify(await codeText(s)));
    await s.code.keyboard.type('<d');
    await sleep(400);
    ok('…ni abre la lista de sugerencias de HTML', (await codeText(s)) === JS + '<p><d' && await s.code.$eval('#ac', (a) => a.hidden));
    ok('Edición → Código: en un .js no hay etiqueta padre ni hija, pero sí comentar', await until(() => s.popup.evaluate(() => {
      const off = (id) => !!document.getElementById(id) && document.getElementById(id).disabled;
      return off('c-parent') && off('c-child') && !off('c-comment') && !off('c-balance');
    }), 3000));
    await write(JS, true);
    ok('(el .js queda como estaba)', await until(async () => (await codeText(s)) === JS && !(await codeTabs(s)).some((x) => x.includes('app.js') && x.includes('●')), 3000));

    ok('un .json se abre en una pestaña', await openTab('datos.json'));
    colors = await hl('{"a"');
    ok('…y se colorea (cadenas y números)', has(colors, 'c-str', 'c-num') && !colors.includes('c-tag'), colors.slice(0, 200));
    const JSON_TEXT = '{"a": [1, "}"]}\n';
    await s.code.focus('#src');
    await codeCaret(s, '"a"', 1);
    await s.code.keyboard.press('Control+/');
    ok('Ctrl+/ en un .json avisa de que no tiene comentarios', await until(async () => /no tiene comentarios/.test(await status()), 3000), await status());
    ok('…y no cambia nada', (await codeText(s)) === JSON_TEXT, JSON.stringify(await codeText(s)));
    await codeCaret(s, '1,');
    await s.code.keyboard.press('Control+M');
    ok('Ctrl+M en un .json selecciona lo de dentro de los corchetes', (await codePicked(s)) === '1, "}"', await codePicked(s));

    // Lo que no es de la tabla, lo que no es texto y lo enorme no se abren: se avisa.
    await post({ type: 'OpenCss', path: 'media/intro.mp4' });
    ok('un tipo de fuera de la tabla no se abre y se avisa', await until(async () => /tipo de archivo no compatible/.test(await status()), 3000) && !(await hasTab('intro.mp4')), await status());
    await post({ type: 'OpenCss', path: 'binario.txt' });
    ok('un .txt que no es texto no se abre y se avisa', await until(async () => /No se reconoce la codificación/.test(await status()), 3000) && !(await hasTab('binario.txt')), await status());
    await post({ type: 'OpenCss', path: 'grande.js' });
    ok('un .js de más de 1 MB no se abre y se avisa', await until(async () => /más de 1 MB/.test(await status()), 3000) && !(await hasTab('grande.js')), await status());

    // Texto plano: sin colores y sin comentarios.
    const TXT = 'apuntes: <b>esto no es html</b> &amp; "tampoco"\n';
    ok('un .txt se abre en una pestaña', await openTab('notas.txt'));
    colors = await hl('apuntes');
    ok('…sin colores, aunque su texto parezca HTML', !colors.includes('class="c-') && colors.includes('&lt;b&gt;'), colors.slice(0, 200));
    await s.code.focus('#src');
    await codeCaret(s, 'esto', 2);
    await s.code.keyboard.press('Control+/');
    ok('Ctrl+/ en un .txt avisa de que no tiene comentarios', await until(async () => /no tiene comentarios/.test(await status()), 3000), await status());
    ok('…y no cambia nada', (await codeText(s)) === TXT, JSON.stringify(await codeText(s)));

    ok('un .php en Windows-1252 se abre con sus tildes', await openTab('viejo.php') && await until(async () => (await codeText(s)) === PHP, 3000), JSON.stringify((await codeText(s)).slice(0, 80)));
    colors = await hl('<?php');
    ok('…con color de PHP: $titulo y $clase como variables', colors.includes('<span class="c-attr">$titulo</span>') && colors.includes('<span class="c-attr">$clase</span>') && has(colors, 'c-tag', 'c-server'), colors.slice(0, 300));

    // El lienzo solo ve desde su pestaña las hojas: un .svg abierto y sin guardar sigue llegándole
    // del disco, como imagen.
    await s.canvas.click('h1');
    await s.panel.click(rowBtn('img/logo.svg'), { timeout: 3000 }).catch(() => {});
    ok('Archivos: un clic en un .svg lo sigue insertando como imagen', await until(() => s.canvas.$('img[src="img/logo.svg"]'), 4000));
    ok('…sin abrirlo en una pestaña', !(await hasTab('logo.svg')));
    // «Abrir en el código» está en el menú contextual de lo que se abre en pestaña, y solo ahí.
    const ctxOpenHidden = () => s.panel.$eval('#ctx-open', (b) => b.hidden || document.getElementById('ctx').hidden).catch(() => null);
    await s.panel.click('#files .f[data-path="img/a.png"]', { button: 'right', timeout: 3000 }).catch(() => {});
    await until(() => s.panel.$eval('#ctx', (c) => !c.hidden), 3000);
    ok('Archivos: el menú de una imagen .png no ofrece «Abrir en el código»', (await s.panel.$eval('#ctx-open', (b) => b.hidden).catch(() => null)) === true);
    await s.panel.keyboard.press('Escape');
    await s.panel.click('#files .f[data-path="img/logo.svg"]', { button: 'right', timeout: 3000 }).catch(() => {});
    ok('…y el de un .svg sí', await until(async () => (await ctxOpenHidden()) === false, 3000));
    await s.panel.click('#ctx-open', { timeout: 3000 }).catch(() => {});
    ok('«Abrir en el código» abre el .svg en una pestaña', await until(async () => (await activeTab()).includes('logo.svg'), 4000));
    colors = await hl('<svg');
    ok('…y se colorea como marcado (etiquetas y atributos)', has(colors, 'c-tag', 'c-attr'), colors.slice(0, 200));
    // En un .svg hay etiquetas: padre, pareja y su entrada del menú; pero no es HTML (sin cierres automáticos).
    await s.code.focus('#src');
    await codeCaret(s, 'circle', 2);
    await s.code.keyboard.press('Alt+ArrowUp');
    ok('Alt+↑ en un .svg selecciona la etiqueta del cursor', (await codePicked(s)) === '<circle r="4"/>', await codePicked(s));
    await codeCaret(s, '<g>', 1);
    await s.code.keyboard.press('ArrowRight');
    const svgPairs = () => s.code.$$eval('#mkc mark.pair', (ms) => ms.map((m) => m.textContent).join());
    ok('…y el cursor en un nombre de etiqueta resalta su pareja', await until(async () => (await svgPairs()) === 'g,g', 3000), await svgPairs());
    ok('Edición → Código: en un .svg, etiqueta padre e hija están disponibles', await until(() => s.popup.evaluate(() => ['c-parent', 'c-child', 'c-comment'].every((id) => document.getElementById(id) && !document.getElementById(id).disabled)), 3000));
    await codeCaret(s, SVG, SVG.length);
    await s.code.keyboard.type('<a>');
    ok('escribir una etiqueta en un .svg no añade su cierre', (await codeText(s)) === SVG + '<a>', JSON.stringify((await codeText(s)).slice(-20)));
    await write('<!-- x -->');
    ok('…y lo escrito queda sin guardar', await dirtyTab('logo.svg'));
    const got = await s.canvas.evaluate(async () => {
      const r = await fetch('img/logo.svg', { cache: 'no-store' });
      return [r.headers.get('content-type') || '', await r.text()];
    }).catch((e) => ['', String(e)]);
    ok('el lienzo sigue recibiendo el .svg del disco, como imagen', got[0].startsWith('image/svg') && got[1] === SVG, JSON.stringify(got).slice(0, 160));

    // Las hojas, como siempre: el lienzo ve lo editado sin guardar.
    ok('una hoja .css se abre en su pestaña', await openTab('css/main.css'));
    await write('.titulo { color: rgb(1, 2, 3); }\n', true);
    ok('el lienzo ve la hoja editada sin guardar', await until(() => s.canvas.$eval('h1', (h) => getComputedStyle(h).color).then((c) => c === 'rgb(1, 2, 3)'), 5000));

    // Guardar: Ctrl+S guarda también las pestañas, cada una con la copia de su original (fuera
    // del sitio, en la carpeta de copias).
    ok('(vuelve a la pestaña del .js)', await openTab('js/app.js'));
    await write('// fin\n');
    await dirtyTab('app.js');
    await s.code.keyboard.press('Control+S');
    const jsFile = path.join(root, 'js/app.js');
    ok('Ctrl+S guarda el .js', await until(() => fs.readFileSync(jsFile, 'utf8') === JS + '// fin\n', 5000), JSON.stringify(fs.readFileSync(jsFile, 'utf8')));
    ok('…con su copia del original en la carpeta de copias', fs.existsSync(copyOf(jsFile)) && fs.readFileSync(copyOf(jsFile), 'utf8') === JS && !fs.existsSync(jsFile + '.bak'), copyOf(jsFile));

    // Los fines de línea de Windows se conservan: abrir y guardar no reescribe el archivo, y
    // editarlo los mantiene en todas sus líneas.
    const winFile = path.join(root, 'js/win.js');
    const winDirty = async () => (await codeTabs(s)).some((x) => x.includes('win.js') && x.includes('●'));
    ok('un .js con fines de línea de Windows se abre en su pestaña', await openTab('js/win.js') && !!(await until(async () => (await codeText(s)) === WIN.replace(/\r\n/g, '\n'), 3000)), JSON.stringify(await codeText(s)));
    // Otro aviso en la barra de estado, para ver llegar el de guardado.
    await post({ type: 'OpenCss', path: 'media/intro.mp4' });
    await until(async () => /tipo de archivo no compatible/.test(await status()), 3000);
    await s.code.focus('#src');
    await s.code.keyboard.press('Control+S');
    const savedAgain = await until(async () => /^Guardado/.test(await status()), 5000);
    ok('guardarlo sin tocarlo no lo reescribe ni lo marca con cambios', !!savedAgain && fs.readFileSync(winFile, 'utf8') === WIN && !fs.existsSync(copyOf(winFile)) && !fs.existsSync(winFile + '.bak') && !(await winDirty()), JSON.stringify([await status(), fs.readFileSync(winFile, 'utf8'), fs.existsSync(copyOf(winFile)), fs.existsSync(winFile + '.bak')]));
    await write('// fin\n');
    await dirtyTab('win.js');
    await s.code.keyboard.press('Control+S');
    ok('editarlo y guardar conserva sus fines de línea', await until(() => fs.readFileSync(winFile, 'utf8') === WIN + '// fin\r\n', 5000), JSON.stringify(fs.readFileSync(winFile, 'utf8')));
    ok('…y su copia guarda el original tal cual, en la carpeta de copias', fs.existsSync(copyOf(winFile)) && fs.readFileSync(copyOf(winFile), 'utf8') === WIN && !fs.existsSync(winFile + '.bak'), copyOf(winFile));

    // Buscar en el sitio también lee los tipos nuevos, y un resultado lleva a su pestaña.
    ok('(otra pestaña activa antes de buscar)', await openTab('notas.txt'));
    await openMenu(s, 'search');
    await s.popup.waitForSelector('#m-search:not([hidden])');
    const hint = await s.popup.$eval('#sq', (i) => i.placeholder);
    ok('Buscar en el sitio ya no dice que solo mira .html y .css', hint.length > 0 && !/\.css/.test(hint), hint);
    await s.popup.fill('#sq', 'hola-tipos');
    const found = await until(async () => {
      const f = await s.popup.$$eval('#sresults .rf', (x) => x.map((e) => e.textContent));
      return f.length >= 1 && f;
    }, 5000);
    const hitCount = (await s.popup.$$('#sresults .hit')).length;
    ok('Buscar en el sitio encuentra el texto en un .js', !!found && found.length === 1 && found[0].includes('js/app.js') && hitCount === 1, (found || []).join(' | ') + ' · ' + hitCount);
    await s.popup.click('#sresults .hit', { timeout: 3000 }).catch(() => {});
    ok('…y el resultado lleva a su pestaña, con el texto seleccionado', await until(async () => (await activeTab()).includes('app.js') && (await codePicked(s)) === 'hola-tipos', 4000), await codePicked(s));
    await s.popup.keyboard.press('Escape').catch(() => {});
    // En un archivo con fines de línea de Windows que no está abierto, el resultado cae justo en su
    // texto. Ir a un resultado cierra el menú, y reabrir uno recién cerrado se ignora durante 400 ms.
    await until(async () => !(await s.popup.$('#m-search:not([hidden])')), 3000);
    await sleep(600);
    await openMenu(s, 'search');
    await s.popup.waitForSelector('#m-search:not([hidden])', { timeout: 5000 });
    await s.popup.fill('#sq', 'crlf-cerrado');
    const foundWin = await until(async () => {
      const f = await s.popup.$$eval('#sresults .rf', (x) => x.map((e) => e.textContent));
      return f.length === 1 && f[0].includes('js/cerrado.js') && (await s.popup.$$('#sresults .hit')).length === 1;
    }, 5000);
    await s.popup.click('#sresults .hit', { timeout: 3000 }).catch(() => {});
    ok('un resultado en un archivo con fines de línea de Windows selecciona justo su texto', !!foundWin && !!(await until(async () => (await activeTab()).includes('cerrado.js') && (await codePicked(s)) === 'crlf-cerrado', 4000)), JSON.stringify([!!foundWin, await activeTab(), await codePicked(s)]));
    await s.popup.keyboard.press('Escape').catch(() => {});

    // Crear: Archivos crea los tipos de la tabla; nacen vacíos (menos un .svg) y abiertos en su pestaña.
    const made = (rel) => path.join(root, rel);
    await post({ type: 'NewFile', path: 'config.json' });
    ok('Archivos crea un .json vacío', await until(() => fs.existsSync(made('config.json')) && fs.statSync(made('config.json')).size === 0, 4000));
    ok('…y lo abre en su pestaña, sin texto', await until(async () => (await activeTab()).includes('config.json') && (await codeText(s)) === '', 4000), JSON.stringify(await codeText(s)));
    // Los comandos de código sobre un archivo vacío no rompen nada.
    await s.code.focus('#src');
    await s.code.keyboard.press('Control+M');
    await s.code.keyboard.press('Control+/');
    await until(async () => /no tiene comentarios/.test(await status()), 3000);
    await s.code.keyboard.press('Control+D');
    ok('los comandos de código en un archivo vacío no dan errores', await until(async () => (await codeText(s)) === '\n', 3000) && codeErrors.length === 0, JSON.stringify([await codeText(s), codeErrors]));
    await post({ type: 'NewFile', path: 'img/nuevo.svg' });
    ok('un .svg nuevo nace con su elemento raíz, abierto en su pestaña', await until(async () => (await activeTab()).includes('nuevo.svg') && (await codeText(s)) === '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">\n</svg>\n', 4000), JSON.stringify(await codeText(s)));
    await post({ type: 'NewFile', path: 'a.zip' });
    ok('un tipo que no se puede crear se rechaza diciendo cuáles sí', await until(async () => /\.json/.test(await status()) && /\.svg/.test(await status()), 3000) && !fs.existsSync(made('a.zip')), await status());
  } finally { await close(s); }
}

async function scenarioBackups(root) {
  console.log('\n● Copias fuera del sitio (normal.html)');
  const at = (rel) => path.join(root, rel);
  const w = (rel, data) => { fs.mkdirSync(path.dirname(at(rel)), { recursive: true }); fs.writeFileSync(at(rel), data); };
  const read = (file) => (fs.existsSync(file) ? fs.readFileSync(file, 'utf8') : null);
  const page = at('normal.html');
  const ORIG = fs.readFileSync(page, 'utf8');
  // Copias de antes de esta fase, junto a sus archivos: tres de archivos que Temiktli edita, y
  // cuatro que no son suyas (otros tipos, y lo que el sitio oculta).
  w('about.html.bak', 'copia vieja de about');
  w('css/main.css.bak', '.vieja {}\n');
  w('Templates/base.dwt.bak', 'plantilla vieja');
  w('datos.sql.bak', 'select 1;');
  w('img/a.png.bak', PNG);
  w('node_modules/x/a.js.bak', 'x');
  w('.oculto/b.html.bak', 'x');
  // Un archivo delicado, para el caso en que su copia no cabe en la carpeta de copias.
  const PHP = '<?php // secreto\n';
  w('datos/config.php', PHP);
  // Y otro para el caso en que su copia no cabe en ningún sitio.
  const KEY = '<?php // clave\n';
  w('llaves/clave.php', KEY);
  const s = await launch(APP, page, root);
  const status = () => s.toolbar.textContent('#status');
  const post = (msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
  const activeTab = () => s.toolbar.$eval('#tabs .tab.active', (t) => t.textContent).catch(() => '');
  const openTab = async (rel) => {
    await post({ type: 'OpenCss', path: rel });
    return !!(await until(async () => (await activeTab()).includes(rel.split('/').pop()), 4000));
  };
  // Añade `text` al final de lo que muestra la vista de código, como lo haría el teclado.
  const write = (text) => s.code.evaluate((t) => {
    const ta = document.getElementById('src');
    ta.focus();
    ta.setSelectionRange(ta.value.length, ta.value.length);
    document.execCommand('insertText', false, t);
  }, text);
  try {
    await until(async () => (await codeText(s)).includes('<h1'));

    // La página: su original va a la carpeta de copias, una sola vez.
    await write('<!-- uno -->\n');
    await s.code.keyboard.press('Control+S');
    ok('guardar una página deja su original en la carpeta de copias', await until(() => (read(page) || '').includes('<!-- uno -->') && read(copyOf(page)) === ORIG, 5000), JSON.stringify([copyOf(page), read(copyOf(page))]));
    ok('…y ninguna .bak a su lado', !fs.existsSync(page + '.bak'));
    ok('la barra de estado dice dónde quedó el original', await until(async () => /original en la carpeta de copias/.test(await status()), 4000), await status());
    await write('<!-- dos -->\n');
    await s.code.keyboard.press('Control+S');
    const second = await until(() => (read(page) || '').includes('<!-- dos -->'), 5000);
    ok('un segundo guardado no toca la copia', !!second && read(copyOf(page)) === ORIG && !/original en/.test(await status()), JSON.stringify([read(copyOf(page)), await status()]));

    // Una pestaña, igual.
    const js = at('js/app.js');
    ok('(abre el .js en su pestaña)', await openTab('js/app.js'));
    await write('// fin\n');
    await s.code.keyboard.press('Control+S');
    ok('una pestaña guarda su original en la carpeta de copias', await until(() => read(js) === '// app\n// fin\n' && read(copyOf(js)) === '// app\n', 5000) && !fs.existsSync(js + '.bak'), JSON.stringify([read(js), read(copyOf(js)), fs.existsSync(js + '.bak')]));

    // Un archivo que ya tenía su .bak al lado: su original es esa, no se hace otra copia.
    const css = at('css/main.css');
    ok('(abre la hoja en su pestaña)', await openTab('css/main.css'));
    await write('.nueva { color: red; }\n');
    await s.code.keyboard.press('Control+S');
    ok('un archivo con su .bak al lado no recibe otra copia', await until(() => (read(css) || '').includes('.nueva'), 5000) && !fs.existsSync(copyOf(css)) && read(css + '.bak') === '.vieja {}\n', JSON.stringify([read(css), fs.existsSync(copyOf(css)), read(css + '.bak')]));

    // Sin sitio para la copia (donde iría en la carpeta de copias, y a su lado, hay carpetas): no
    // se guarda, y la barra de estado lo dice.
    const key = at('llaves/clave.php');
    fs.mkdirSync(copyOf(key), { recursive: true });
    fs.mkdirSync(key + '.bak');
    ok('(abre el otro .php en su pestaña)', await openTab('llaves/clave.php'));
    await write('// x\n');
    await s.code.keyboard.press('Control+S');
    // Ctrl+S guarda solo la pestaña activa: el aviso es el suyo.
    const refused = await until(async () => /No se pudo guardar: llaves\/clave\.php/.test(await status()), 5000);
    ok('si no hay sitio para la copia, no se guarda y la barra lo dice', !!refused && read(key) === KEY, JSON.stringify([await status(), read(key)]));

    // Archivo → Mudar las copias .bak del sitio: las de antes pasan a la carpeta de copias.
    const moveItem = () => s.popup.$eval('#i-bak-move', (b) => ({ text: b.textContent.trim(), off: b.disabled })).catch(() => null);
    const openFile = async () => {
      await sleep(600);   // reabrir un menú recién cerrado se ignora durante 400 ms
      await openMenu(s, 'file');
      await s.popup.waitForSelector('#m-file:not([hidden])', { timeout: 5000 });
    };
    const fileClosed = () => until(async () => !(await s.popup.$('#m-file:not([hidden])')), 3000);
    await openFile();
    const offer = await until(async () => { const m = await moveItem(); return m && /\(3\)$/.test(m.text) && m; }, 3000);
    ok('Archivo ofrece mudar las .bak del sitio y dice cuántas', !!offer && !offer.off && !!(await s.popup.$('#i-bak-open')), JSON.stringify(await moveItem()));
    // Mudar pide una segunda pulsación, con la carpeta a la vista: se mudan las de todo lo que
    // cuelga de ella, y la carpeta de un documento suelto puede ser mucho más que un sitio.
    const OLD = ['about.html.bak', 'css/main.css.bak', 'Templates/base.dwt.bak'];
    const WHERE = path.join(path.basename(path.dirname(root)), path.basename(root));
    const armed = () => until(async () => { const m = await moveItem(); return m && m.text.includes(WHERE) && m; }, 3000);
    await s.popup.click('#i-bak-move', { timeout: 3000 }).catch(() => {});
    const asked = await armed();
    await sleep(500);
    ok('mudar pide una segunda pulsación y nombra la carpeta: la primera no mueve nada', !!asked && OLD.every((r) => fs.existsSync(at(r))) && !!(await s.popup.$('#m-file:not([hidden])')),
      JSON.stringify([await moveItem(), OLD.filter((r) => !fs.existsSync(at(r)))]));
    await s.popup.click('#i-bak-move', { timeout: 3000 }).catch(() => {});
    const moved = await until(async () => /3 copias \.bak mudadas/.test(await status()), 5000);
    ok('la orden las muda', !!moved && read(copyOf(at('about.html'))) === 'copia vieja de about' && read(copyOf(css)) === '.vieja {}\n' && read(copyOf(at('Templates/base.dwt'))) === 'plantilla vieja' && !OLD.some((r) => fs.existsSync(at(r))),
      JSON.stringify([await status(), read(copyOf(at('about.html'))), read(copyOf(css)), read(copyOf(at('Templates/base.dwt'))), OLD.filter((r) => fs.existsSync(at(r)))]));
    const KEPT = ['datos.sql.bak', 'img/a.png.bak', 'node_modules/x/a.js.bak', '.oculto/b.html.bak'];
    ok('…y deja las que no son de archivos que Temiktli edita', KEPT.every((r) => fs.existsSync(at(r))), KEPT.filter((r) => !fs.existsSync(at(r))).join(' '));
    await fileClosed();
    await openFile();
    const none = await until(async () => { const m = await moveItem(); return m && m.off && m; }, 3000);
    ok('sin .bak que mudar, la orden queda desactivada y sin número', !!none && !none.text.includes('('), JSON.stringify(await moveItem()));
    // Un sitio demasiado grande para contarlas al abrir el menú (Rust manda `null` en vez del
    // número): la orden se ofrece igual, sin número.
    await s.popup.evaluate(() => window.__popup.backups(null, 'X:\\enorme'));
    const unknown = await moveItem();
    ok('si no se pudieron contar, la orden se ofrece sin número', !!unknown && !unknown.off && !unknown.text.includes('('), JSON.stringify(unknown));
    await s.popup.keyboard.press('Escape').catch(() => {});
    await fileClosed();

    // Una .bak que aparece cuando su archivo ya tiene copia: se muda sin pisarla.
    fs.writeFileSync(page + '.bak', 'otra copia');
    await openFile();
    const one = await until(async () => { const m = await moveItem(); return m && /\(1\)$/.test(m.text) && m; }, 3000);
    await s.popup.click('#i-bak-move', { timeout: 3000 }).catch(() => {});
    await armed();
    await s.popup.click('#i-bak-move', { timeout: 3000 }).catch(() => {});
    const again = await until(async () => /1 copia \.bak mudada/.test(await status()), 5000);
    ok('una .bak cuyo destino ya existe se muda con otro nombre, sin pisar la copia', !!one && !!again && read(copyOf(page) + '.2') === 'otra copia' && read(copyOf(page)) === ORIG && !fs.existsSync(page + '.bak'),
      JSON.stringify([!!one, await status(), read(copyOf(page) + '.2'), read(copyOf(page)) === ORIG, fs.existsSync(page + '.bak')]));

    // La carpeta de copias no puede recibir la copia de una pestaña (donde iría su carpeta hay un
    // archivo): el original se queda junto al archivo, dentro del sitio, y la barra de estado lo dice.
    const php = at('datos/config.php');
    fs.writeFileSync(copyOf(at('datos')), 'estorbo');
    ok('(abre el .php en su pestaña)', await openTab('datos/config.php'));
    await write('// fin\n');
    await s.code.keyboard.press('Control+S');
    const beside = await until(async () => read(php) === PHP + '// fin\n' && /original en config\.php\.bak/.test(await status()), 5000);
    ok('si la copia de una pestaña se queda a su lado, la barra de estado lo dice', !!beside && read(php + '.bak') === PHP, JSON.stringify([await status(), read(php), read(php + '.bak')]));
  } finally { await close(s); }
}

async function scenarioPick(root) {
  console.log('\n● Lo elegido en el lienzo se marca en el código (foto.html y otra.html)');
  // Una imagen incrustada de más de 64 KiB: su etiqueta no debe impedir localizar las demás.
  const big = PNG.toString('base64') + 'A'.repeat(100000);
  const PAGE = `<!DOCTYPE html>\n<html lang="es">\n<head><meta charset="utf-8"><title>Foto</title></head>\n<body>\n<h1 class=titulo>Cabecera</h1>\n<img  width=40 height=40 alt="Foto" src="data:image/png;base64,${big}">\n<p class='nota'>Nota</p>\n</body>\n</html>\n`;
  const file = path.join(root, 'foto.html'), other = path.join(root, 'otra.html');
  fs.writeFileSync(file, PAGE);
  fs.writeFileSync(other, '<!DOCTYPE html>\n<html lang="es"><head><meta charset="utf-8"><title>Otra</title></head>\n<body><h2 id="dos">Otra</h2></body></html>\n');
  let s = await launch(APP, file, root);
  const marked = () => s.code.$$eval('#mkc.ext mark.cur', (ms) => ms.map((m) => m.textContent).join('')).catch(() => '');
  const picks = async (sel, tag) => {
    await until(() => s.canvas.$(sel), 5000);
    await s.canvas.click(sel, { timeout: 5000 });
    return until(async () => (await marked()) === tag, 4000);
  };
  try {
    await until(async () => (await codeText(s)) === PAGE, 5000);
    ok('con una imagen incrustada grande, la cabecera se marca', await picks('h1', '<h1 class=titulo>'), (await marked()).slice(0, 80));
    ok('…y el párrafo que va detrás de la imagen', await picks('p.nota', "<p class='nota'>"), (await marked()).slice(0, 80));
    await s.code.focus('#src');
    await codeCaret(s, '<h1', 3);
    await s.code.keyboard.press('ArrowRight');
    ok('…y el cursor del código elige en el lienzo', await until(async () => (await s.panel.$eval('#path .crumb.cur', (c) => c.textContent)) === 'h1.titulo', 4000));
    await codeCaret(s, '</body>');
    await s.code.evaluate(() => document.execCommand('insertText', false, '<hr>\n'));
    await s.code.keyboard.press('Control+S');
    const want = PAGE.replace('</body>', '<hr>\n</body>');
    ok('…y guardar una edición no reescribe el resto del archivo', await until(() => fs.readFileSync(file, 'utf8') === want, 5000), await s.toolbar.textContent('#status'));

    await s.panel.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'OpenPath', path: 'otra.html' })));
    ok('en la segunda página también se marca', await picks('h2', '<h2 id="dos">'), (await marked()).slice(0, 80));
    await s.toolbar.click('#tabs .tab:has-text("foto.html")');
    ok('…y al volver a la primera', await picks('h1', '<h1 class=titulo>'), (await marked()).slice(0, 80));
  } finally { await close(s); }

  s = await launch(APP, null, root);
  try {
    ok('tras recuperar la sesión se sigue marcando', await picks('h1', '<h1 class=titulo>'), (await marked()).slice(0, 80));

    // Con Buscar abierto y con resultados, lo recién elegido se ve; al seguir buscando, vuelven ellos.
    await s.code.focus('#src');
    await s.code.keyboard.press('Control+F');
    await s.code.fill('#fq', 'Nota');
    const hits = () => s.code.$$eval('#mkc:not(.ext) mark', (ms) => ms.length);
    ok('(Buscar marca sus resultados)', await until(async () => (await hits()) > 0, 3000));
    ok('con Buscar abierto, lo elegido en el lienzo se marca', await picks('h1', '<h1 class=titulo>'), (await marked()).slice(0, 80));
    await s.code.focus('#fq');
    await s.code.keyboard.press('Enter');
    ok('…y el resultado siguiente vuelve a marcar los resultados', await until(async () => (await hits()) > 0, 3000));
    await s.code.keyboard.press('Escape');

    // Con una hoja activa, elegir en el lienzo pasa a la pestaña de la página, sin perder lo
    // escrito en la hoja.
    await s.panel.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'OpenCss', path: 'css/main.css' })));
    await until(async () => (await codeText(s)).startsWith('.titulo'), 4000);
    await s.code.focus('#src');
    await s.code.keyboard.type('/* mío */');
    ok('con una hoja activa, elegir en el lienzo muestra la página y marca la etiqueta', await picks('p.nota', "<p class='nota'>"), (await marked()).slice(0, 80) + ' / ' + (await codeText(s)).slice(0, 40));
    ok('…su pestaña queda activa', await until(() => s.toolbar.$eval('#tabs .tab[aria-selected="true"], #tabs .tab.active, #tabs .tab.on', (t) => t.dataset.tab.startsWith('p:')), 3000));
    await showFileTab(s, 'main.css');
    ok('…y la hoja conserva lo escrito, sin guardar', await until(async () => (await codeText(s)).includes('/* mío */'), 4000) && (await codeTabs(s)).some((t) => t.includes('main.css') && t.includes('●')), (await codeTabs(s)).join(' | '));

    // La hoja y la página recuerdan cada una su sitio (desplazamiento y cursor).
    const sheet = Array.from({ length: 400 }, (_, i) => `.r${i} { color: red; }`).join('\n') + '\n';
    fs.writeFileSync(path.join(root, 'css', 'larga.css'), sheet);
    const spot = () => s.code.$eval('#src', (t) => [Math.round(t.scrollTop), t.selectionStart, t.selectionEnd]);
    const openSheet = () => s.panel.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'OpenCss', path: 'css/larga.css' })));
    await openSheet();
    await until(async () => (await codeText(s)) === sheet, 4000);
    ok('una hoja recién abierta empieza por arriba', (await spot())[0] === 0, JSON.stringify(await spot()));
    const at300 = sheet.indexOf('.r300 ');
    await s.code.$eval('#src', (t, at) => { t.focus(); t.setSelectionRange(at, at + 5); t.scrollTop = 5000; }, at300);
    const left = await spot();
    ok('elegir en el lienzo con la hoja desplazada marca la etiqueta', await picks('h1', '<h1 class=titulo>'), (await marked()).slice(0, 80));
    await showFileTab(s, 'larga.css');
    await until(async () => (await codeText(s)) === sheet, 4000);
    await sleep(300);
    ok('…y la hoja vuelve a su sitio, con su cursor', left[0] > 1000 && JSON.stringify(await spot()) === JSON.stringify(left), JSON.stringify([left, await spot()]));
    await showDocTab(s);
    await until(async () => (await codeText(s)).startsWith('<!DOCTYPE'), 4000);
    ok('…sin arrastrar su sitio a la página', (await spot())[0] < 1000, JSON.stringify(await spot()));

    // Elegir justo después de un cambio que aún no ha llegado al editor.
    await showDocTab(s);
    await until(async () => (await codeText(s)).startsWith('<!DOCTYPE'), 4000);
    await s.canvas.dblclick('p.nota');
    await s.canvas.keyboard.type('Z');
    ok('tras escribir en el lienzo, el clic siguiente se marca', await picks('h1', '<h1 class=titulo>'), (await marked()).slice(0, 80));

    // Lo tecleado en una página se conserva aunque se cambie de pestaña antes de que se envíe solo
    // (el mensaje sale del panel: la vista de código no pierde el foco, que también lo enviaría).
    const go = (tab) => s.panel.evaluate((t) => window.ipc.postMessage(JSON.stringify({ type: 'ActivateTab', tab: t })), tab);
    const tabId = async (name) => (await s.toolbar.$$eval('#tabs .tab', (ts) => ts.map((t) => [t.textContent, t.dataset.tab]))).find(([n]) => n.includes(name))[1];
    for (const [name, to, starts] of [['foto.html', 'otra.html', 'otra'], ['foto.html', 'main.css', 'hoja']]) {
      const note = `<!-- ${starts} -->`;
      await go(await tabId(name));
      await until(async () => (await codeText(s)).includes('<h1 class=titulo>'), 4000);
      await s.code.focus('#src');
      await codeCaret(s, '</body>');
      await s.code.evaluate((t) => { document.execCommand('insertText', false, t); }, note);
      await go(await tabId(to));
      await until(async () => !(await codeText(s)).includes('<h1 class=titulo>'), 4000);
      const other = await codeText(s);
      await go(await tabId(name));
      ok(`lo tecleado en la página se conserva al pasar en seguida a ${to}`, await until(async () => (await codeText(s)).includes(note + '</body>'), 4000) && !other.includes(note), (await codeTabs(s)).join(' | '));
    }
    ok('…y se deshace como un paso más', await (async () => {
      await s.panel.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'Undo' })));
      return until(async () => { const t = await codeText(s); return t.includes('<!-- otra -->') && !t.includes('<!-- hoja -->'); }, 4000);
    })());

    // Lo que un lienzo ya sustituido manda tarde lleva la versión de su carga (`v`): aquí sale del
    // lienzo nuevo con la `v` del anterior, que es lo mismo que le llega a la aplicación.
    const load = () => s.canvas.evaluate(() => Number((/[?&]v=(\d+)/.exec(location.search) || [])[1]));
    const late = (m) => s.canvas.evaluate((x) => window.ipc.postMessage(JSON.stringify(x)), m);
    const crumb = () => s.panel.$eval('#path .crumb.cur', (c) => c.textContent).catch(() => '');
    const idIn = (sel) => s.canvas.$eval(sel, (e) => Number(e.dataset.tkId));
    const foto = await tabId('foto.html'), otra = await tabId('otra.html');
    await until(() => s.canvas.$('p.nota'), 5000);
    await sleep(500);
    const oldV = await load(), note = await idIn('p.nota'), head = await idIn('h1');
    await go(otra);
    await until(() => s.canvas.$('h2'), 5000);
    await picks('h2', '<h2 id="dos">');
    const two = await codeText(s);
    await late({ type: 'Select', id: 1, v: oldV });
    await late({ type: 'Select', id: 3, v: oldV });
    await sleep(500);
    ok('un clic del lienzo anterior no cambia lo elegido', (await crumb()) === 'h2', await crumb());
    await late({ type: 'Delete', v: oldV });
    await sleep(500);
    ok('Supr del lienzo anterior no borra en esta página', (await codeText(s)) === two, (await codeText(s)).slice(-60));
    await late({ type: 'EditText', id: note, text: 'Tardío', v: oldV });
    await sleep(500);
    const same = (await codeText(s)) === two;
    await go(foto);
    ok('el texto del lienzo anterior queda en su página', await until(async () => (await codeText(s)).includes('>Tardío</p>'), 4000) && same, String(same));

    // Dos Ctrl+Z seguidos: el primero recarga el lienzo y el segundo sale aún del anterior.
    await until(() => s.canvas.$('p.nota'), 5000);
    for (const t of ['<!-- a1 -->', '<!-- a2 -->']) {
      await s.code.focus('#src');
      await codeCaret(s, '</body>');
      await s.code.evaluate((x) => { document.execCommand('insertText', false, x); }, t);
      await sleep(900);
    }
    const typed = (await codeText(s)).includes('<!-- a1 --><!-- a2 -->');
    await until(() => s.canvas.$('p.nota'), 5000);
    const v2 = await load();
    await s.canvas.evaluate((v) => { for (let i = 0; i < 2; i++) window.ipc.postMessage(JSON.stringify({ type: 'Undo', v })); }, v2);
    ok('dos Ctrl+Z seguidos deshacen dos pasos', typed && await until(async () => !/<!-- a[12] -->/.test(await codeText(s)), 4000), String(typed));

    // Un clic que sale del lienzo que la misma página acaba de recargar (los ids ya son otros): se
    // elige lo que está en esa posición, si sigue siendo la misma etiqueta.
    const at = (sel) => s.canvas.$eval(sel, (e) => {
      const key = [];
      for (let n = e; n; n = n.parentElement) key.unshift(n.parentElement ? [...n.parentElement.children].filter((c) => c.dataset.tkId).indexOf(n) : 0);
      return [e.localName, key];
    });
    await until(() => s.canvas.$('p.nota'), 5000);
    await sleep(400);
    await picks('p.nota', "<p class='nota'>");
    const place = await at('h1'), now = await load();
    await late({ type: 'Select', id: 999999, at: place, v: now - 1 });
    ok('un clic justo antes de recargarse la misma página elige ese elemento', await until(async () => (await marked()) === '<h1 class=titulo>', 3000), await marked());
    await late({ type: 'Select', id: 1, at: ['h5', place[1]], v: now - 1 });
    await sleep(400);
    ok('…y si ahí hay otra etiqueta, no elige nada', (await marked()) === '<h1 class=titulo>', await marked());
    // Lo mismo, de verdad: teclear en el código y hacer clic en seguida.
    await s.code.focus('#src');
    await codeCaret(s, '</body>');
    await s.code.evaluate(() => { document.execCommand('insertText', false, '<!-- ya -->'); document.getElementById('src').blur(); });
    await s.canvas.click('p.nota', { timeout: 5000 }).catch(() => {});
    ok('teclear en el código y hacer clic en seguida elige el elemento', await until(async () => (await marked()) === "<p class='nota'>", 3000), await marked());
    await late({ type: 'Undo', v: now });

    // La página de ese lienzo ya se cerró.
    await go(otra);
    await until(() => s.canvas.$('h2'), 5000);
    await sleep(500);
    const gone = await load();
    await s.panel.evaluate((t) => window.ipc.postMessage(JSON.stringify({ type: 'CloseTab', tab: t })), otra);
    await until(async () => !(await codeTabs(s)).some((t) => t.includes('otra.html')), 4000);
    await go(foto);
    await until(() => s.canvas.$('h1'), 5000);
    const before = await codeText(s);
    await late({ type: 'EditText', id: head, text: 'De nadie', v: gone });
    await sleep(500);
    ok('si su página ya no está abierta, no pasa nada', (await codeText(s)) === before && await picks('h1', '<h1 class=titulo>'), (await marked()).slice(0, 60));
  } finally { await close(s); }

  // La página en blanco del arranque no es una pestaña hasta que se edita: lo tecleado en ella justo
  // antes de abrir otra la convierte en «Sin título N», sin quitar del lienzo la que se abrió.
  resetData();
  fs.mkdirSync(path.join(APP_DIR, 'data'), { recursive: true });
  fs.writeFileSync(path.join(APP_DIR, 'data', 'config.json'), JSON.stringify({ recent: [{ path: other, root }] }));
  s = await launch(APP, null, root);
  try {
    await until(async () => (await codeText(s)).includes('</body>'), 5000);
    await s.popup.keyboard.press('Escape');
    await s.code.focus('#src');
    await codeCaret(s, '</body>');
    await s.code.evaluate(() => { document.execCommand('insertText', false, '<p>Recién</p>'); });
    await s.panel.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'OpenRecent', index: 0 })));
    ok('(se abre otra.html)', await until(async () => (await codeText(s)).includes('id="dos"'), 5000));
    const blank = await until(() => s.toolbar.$('#tabs .tab:has-text("Sin título")'), 4000);
    ok('lo tecleado en la página en blanco al abrir otra queda en una pestaña', !!blank, (await codeTabs(s)).join(' | '));
    ok('…y la que se abrió sigue en el lienzo', !!(await s.canvas.$('h2')) && (await codeText(s)).includes('id="dos"'));
    if (blank) await blank.click();
    ok('…con su texto', await until(async () => (await codeText(s)).includes('<p>Recién</p>'), 4000), (await codeText(s)).slice(-80));
  } finally { await close(s); }
}

// Buscar solo en las pestañas abiertas: también las «Sin título» y las de otro sitio, cada
// resultado con su pestaña. Reemplazar pide confirmación con un diálogo nativo: no se cubre aquí.
async function scenarioSearchTabs(root) {
  console.log('\n● Buscar en las pestañas abiertas (uno.html, dos.html, otro sitio)');
  const html = (body) => `<!DOCTYPE html>\n<html lang="es">\n<head><meta charset="utf-8"><title>T</title></head>\n<body>\n${body}\n</body>\n</html>\n`;
  const other = path.join(WORK, 'otro-buscar');
  fs.rmSync(other, { recursive: true, force: true });
  fs.mkdirSync(other, { recursive: true });
  for (const f of ['uno', 'dos', 'cerrada']) fs.writeFileSync(path.join(root, f + '.html'), html(`<p>Marca7 ${f}</p>`));
  fs.writeFileSync(path.join(root, 'css', 'marca.css'), '/* Marca7 hoja */\n');
  fs.writeFileSync(path.join(other, 'fuera.html'), html('<p>Marca7 fuera</p>'));
  fs.writeFileSync(path.join(other, 'cerrada2.html'), html('<p>Marca7 cerrada2</p>'));
  const post = (s, msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
  // Los archivos con resultados, sin su número de coincidencias.
  const found = (s) => s.popup.$$eval('#sresults .rf', (x) => x.map((e) => e.firstChild.textContent.trim().replace(/\\/g, '/')));
  const scope = (s) => s.popup.$$eval('#sscope [aria-pressed="true"]', (bs) => bs.map((b) => b.id).join());
  // La aplicación no reabre un menú que se acaba de cerrar (400 ms).
  const search = async (s) => { await sleep(500); await openMenu(s, 'search'); await s.popup.waitForSelector('#m-search:not([hidden])'); };
  const activeTab = (s) => s.toolbar.$eval('#tabs .tab[aria-selected="true"], #tabs .tab.active, #tabs .tab.on', (t) => t.textContent).catch(() => '');
  let s = await launch(APP, path.join(root, 'uno.html'), root);
  try {
    await until(() => s.canvas.$('p'));
    await post(s, { type: 'OpenPath', path: 'dos.html' });
    await until(async () => (await codeText(s)).includes('Marca7 dos'), 4000);
    await post(s, { type: 'OpenCss', path: 'css/marca.css' });
    ok('(tres pestañas abiertas)', await until(async () => (await codeTabs(s)).length === 3 && (await codeText(s)).includes('Marca7 hoja'), 4000), (await codeTabs(s)).join(' | '));
  } finally { await close(s); }

  // Con esa sesión, una página de otro sitio y otra sin guardar.
  s = await launch(APP, path.join(other, 'fuera.html'), other);
  try {
    await until(async () => (await codeText(s)).includes('Marca7 fuera'), 5000);
    await post(s, { type: 'NewDocument', layout: 'blank' });
    await until(async () => !(await codeText(s)).includes('Marca7'), 4000);
    await s.code.focus('#src');
    await codeCaret(s, '</body>');
    await s.code.evaluate(() => document.execCommand('insertText', false, '<p>Marca7 nueva</p>'));
    await until(async () => (await codeTabs(s)).some((t) => t.includes('Sin título') && t.includes('●')), 4000);
    await post(s, { type: 'ActivateTab', tab: await s.toolbar.$$eval('#tabs .tab', (ts) => ts.find((t) => t.textContent.includes('fuera.html')).dataset.tab) });
    await until(async () => (await codeText(s)).includes('Marca7 fuera'), 4000);

    await search(s);
    await s.popup.fill('#sq', 'Marca7');
    const site = await until(async () => { const f = await found(s); return f.length === 2 && f; }, 4000);
    ok('por defecto busca en el sitio de la página activa', site && site.includes('fuera.html') && site.includes('cerrada2.html'), (await found(s)).join(' | '));
    ok('…y el selector lo dice', (await scope(s)) === 's-site');

    await s.popup.click('#s-open', { timeout: 2000 });
    const open = await until(async () => { const f = await found(s); return f.length === 5 && f; }, 4000);
    const has = (end) => !!open && open.some((f) => f.endsWith(end));
    ok('«Pestañas abiertas» busca en las cinco, también en las de otro sitio y en la que no tiene archivo',
      has('/uno.html') && has('/dos.html') && has('/css/marca.css') && open.includes('fuera.html') && has('Sin título 1'), (await found(s)).join(' | '));
    ok('…y no en los archivos cerrados', !(await found(s)).some((f) => f.includes('cerrada')));

    // Cada resultado lleva a su pestaña, con la coincidencia seleccionada.
    const goTo = async (text) => { await s.popup.locator('#sresults .hit', { hasText: text }).click({ timeout: 3000 }); };
    await goTo('Marca7 nueva');
    ok('un resultado de la página sin guardar va a su pestaña', await until(async () => (await activeTab(s)).includes('Sin título') && (await codePicked(s)) === 'Marca7', 4000), await activeTab(s));
    await search(s);
    ok('al volver a abrir el menú se conserva el ámbito', (await scope(s)) === 's-open');
    await until(async () => (await found(s)).length === 5, 4000);
    await goTo('Marca7 uno');
    ok('…uno de una página de otro sitio, a la suya', await until(async () => (await activeTab(s)).includes('uno.html') && (await codePicked(s)) === 'Marca7', 4000), await activeTab(s));
    await search(s);
    await until(async () => (await found(s)).length === 5, 4000);
    await goTo('Marca7 hoja');
    ok('…y uno de una hoja, a la de la hoja', await until(async () => (await activeTab(s)).includes('marca.css') && (await codePicked(s)) === 'Marca7', 4000), await activeTab(s));

    // Lo buscado refleja lo que cambió desde que se cerró el menú.
    await post(s, { type: 'CloseTab', tab: await s.toolbar.$$eval('#tabs .tab', (ts) => ts.find((t) => t.textContent.includes('dos.html')).dataset.tab) });
    await until(async () => !(await codeTabs(s)).some((t) => t.includes('dos.html')), 4000);
    await search(s);
    ok('al reabrir el menú ya no sale una pestaña cerrada', await until(async () => { const f = await found(s); return f.length === 4 && !f.some((x) => x.endsWith('/dos.html')); }, 4000), (await found(s)).join(' | '));
    await s.popup.click('#s-site');
    ok('y «Todo el sitio» vuelve a buscar en el sitio', await until(async () => (await found(s)).some((f) => f === 'cerrada.html'), 4000), (await found(s)).join(' | '));
  } finally { await close(s); }
}

async function scenarioContrast(root) {
  console.log('\n● La revisión mide el contraste aunque el lienzo se esté recargando (gris.html)');
  const file = path.join(root, 'gris.html');
  fs.writeFileSync(file, '<html lang="es"><head><meta charset="utf-8"><title>Gris</title></head>\n<body><p style="color:#ccc;background:#fff">Casi no se lee</p></body></html>\n');
  const s = await launch(APP, file, root);
  const summary = () => s.popup.textContent('#rsummary');
  const measured = () => until(async () => { const t = await summary(); return /contraste/.test(t) && !/midiendo/.test(t); }, 5000);
  const rows = () => s.popup.$$eval('#rlist .issue', (r) => r.map((x) => x.textContent).join(' | '));
  try {
    await until(() => s.canvas.$('p'), 5000);
    await openMenu(s, 'review');
    await s.popup.waitForSelector('#m-review:not([hidden])');
    await s.popup.click('#review');
    ok('la revisión mide el contraste', !!(await measured()) && /contrast/.test(await rows()), await summary());
    // Añadir el doctype reemplaza el documento: el lienzo se recarga y se vuelve a revisar.
    await s.popup.click('#rlist .issue:has-text("doctype") .fix', { timeout: 3000 });
    await until(async () => /<!doctype/i.test(await codeText(s)), 4000);
    ok('…también tras un arreglo que recarga el lienzo', !!(await measured()) && /contrast/.test(await rows()), await summary());

    // Con un acento propio, la marca de lo elegido y las etiquetas del código lo siguen. Con el panel
    // DOM oculto, un clic en el lienzo no lo muestra, e ir a un elemento desde un aviso sí.
    const post = (msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
    const colors = () => s.code.evaluate(() => {
      const of = (css) => { const e = document.createElement('i'); e.style.cssText = css; document.body.append(e); const c = getComputedStyle(e); const r = [c.color, c.backgroundColor]; e.remove(); return r; };
      return { tag: of('color:var(--c-tag)')[0], accent: of('color:var(--accent)')[0], mark: of('background:var(--sel-mark)')[1], own: of('background:color-mix(in srgb, var(--accent) 26%, transparent)')[1], own2: of('background:color-mix(in srgb, var(--accent) 30%, transparent)')[1] };
    });
    const before = await colors();
    await post({ type: 'SetPrefs', prefs: { accent: '#b0125b', hidden_sections: ['dom'] } });
    const c = await until(async () => { const x = await colors(); return x.accent !== before.accent && x; }, 4000);
    ok('con un acento propio, las etiquetas del código llevan ese color', c && c.tag === c.accent, JSON.stringify(c));
    ok('…y la marca de lo elegido en el lienzo también', c && (c.mark === c.own || c.mark === c.own2), JSON.stringify(c));
    const domShown = () => s.panel.$eval('section[data-sec="dom"]', (e) => !e.hidden);
    await until(async () => !(await domShown()), 4000);
    await s.popup.keyboard.press('Escape');
    await s.canvas.click('p');
    await sleep(600);
    ok('con el panel DOM oculto, un clic en el lienzo no lo muestra', !(await domShown()));
    await openMenu(s, 'review');
    await s.popup.waitForSelector('#m-review:not([hidden])');
    await s.popup.click('#rlist .issue:has-text("contrast") .go', { timeout: 3000 });
    ok('…ir a un elemento desde un aviso de Revisión, sí', await until(domShown, 4000));
    ok('…y el árbol lo tiene elegido', await until(async () => (await s.panel.$$eval('#dom .n[aria-selected="true"] .lbl', (ns) => ns.map((x) => x.textContent).join())).startsWith('p'), 4000), (await s.panel.$$eval('#dom .n[aria-selected="true"]', (ns) => ns.map((x) => x.textContent).join('|'))));
  } finally { await close(s); }
}

// Revisión: las etiquetas mal cerradas, con su línea; la nota de los fragmentos.
async function scenarioTags(root) {
  console.log('\n● Etiquetas mal cerradas en Revisión (cierres.html)');
  const file = path.join(root, 'cierres.html');
  fs.writeFileSync(file, '<!DOCTYPE html>\r\n<html lang="es">\r\n<head><meta charset="utf-8"><title>Cierres</title></head>\r\n<body>\r\n<h1>Título ñandú</h1></div>\r\n<div class="clear"/>\r\n<p>Texto</p>\r\n</body>\r\n</html>\r\n');
  fs.writeFileSync(path.join(root, 'trozo.html'), '<div class="menu"><a href="index.html">Inicio</a></div>\n');
  const s = await launch(APP, file, root);
  const rows = () => s.popup.$$eval('#rlist .issue', (r) => r.map((x) => x.textContent).join(' | '));
  const summary = () => s.popup.textContent('#rsummary');
  // Abre Revisión aunque el menú se hubiera quedado abierto (`openMenu` lo cerraría).
  const reviewMenu = async () => {
    await s.popup.keyboard.press('Escape');
    await sleep(300);
    for (let i = 0; i < 2; i++) {
      await openMenu(s, 'review');
      if (await s.popup.waitForSelector('#m-review:not([hidden])', { timeout: 1500 }).catch(() => null)) return;
    }
    throw new Error('Revisión no se abre');
  };
  const review = async () => {
    await reviewMenu();
    await s.popup.click('#review');
    await until(async () => /contraste/.test(await summary()) && !/midiendo/.test(await summary()), 6000);
  };
  const caretLine = () => s.code.$eval('#src', (t) => t.value.slice(0, t.selectionStart).split('\n').length);
  try {
    await until(() => s.canvas.$('h1'), 5000);
    await review();
    const text = await rows();
    ok('Revisión: el <div/> que no se cierra, en la línea 6', /<div\/> de la línea 6 no se cierra/.test(text), text);
    ok('…y el </div> de más, en la línea 5', /<\/div> de la línea 5 sobra/.test(text), text);
    await s.popup.click('#rlist .issue:has-text("línea 6") .go', { timeout: 3000 });
    ok('ir al primero elige el div', await until(async () => (await currentCrumb(s)).startsWith('div'), 4000), await currentCrumb(s));
    await reviewMenu();
    await s.popup.click('#rlist .issue:has-text("línea 5") .go', { timeout: 3000 });
    ok('ir al otro lleva el cursor del código a la línea 5', await until(async () => (await caretLine()) === 5, 4000), String(await caretLine()));
    // Editar en el lienzo sin guardar: la revisión mira el texto de ahora.
    await s.canvas.dblclick('h1');
    await until(() => s.canvas.$eval('h1', (h) => h.isContentEditable));
    await s.canvas.keyboard.press('End');
    await s.canvas.keyboard.type(' bis');
    await s.canvas.click('p');
    await until(async () => (await codeTabs(s)).some((t) => t.includes('●')), 4000);
    await review();
    const after = await rows();
    ok('con cambios sin guardar, las líneas siguen bien', /línea 6 no se cierra/.test(after) && /línea 5 sobra/.test(after), after);
    await s.popup.keyboard.press('Escape');
  } finally { await close(s); }
  const f = await launch(APP, path.join(root, 'trozo.html'), root);
  try {
    await until(() => f.canvas.$('a'), 5000);
    await openMenu(f, 'review');
    await f.popup.waitForSelector('#m-review:not([hidden])');
    await f.popup.click('#review');
    ok('un trozo sin doctype ni <html>: Revisión dice que es un fragmento', await until(async () => /fragmento/.test(await f.popup.textContent('#rsummary')), 5000), await f.popup.textContent('#rsummary'));
  } finally { await close(f); }
}

async function scenarioEol(root) {
  console.log('\n● Una página con fines de línea de Windows (win.html)');
  // Una etiqueta partida en dos líneas, y letras que ocupan más de un byte (y el emoji, dos
  // unidades UTF-16) antes de lo que se va a tocar.
  const WINP = ['<!DOCTYPE html>', '<html lang="es">', '<head>', '<meta charset="utf-8">', '<title>Ventanas 😀</title>', '</head>', '<body>',
    '<h1 class="titulo">Cabecera</h1>', '<p', '  class="nota">Contenido — año</p>', '<footer class="pie">Pie</footer>', '</body>', '</html>', ''].join('\r\n');
  const VIEW = WINP.replace(/\r\n/g, '\n');
  const file = path.join(root, 'win.html');
  fs.writeFileSync(file, WINP);
  const s = await launch(APP, file, root);
  const status = () => s.toolbar.textContent('#status');
  const post = (msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
  const disk = () => fs.readFileSync(file, 'utf8');
  const mainDirty = async () => ((await codeTabs(s))[0] || '').includes('●');
  // El elemento seleccionado, como lo dice el panel (el último tramo de su ruta).
  const selected = () => s.panel.$eval('#path .crumb.cur', (c) => c.textContent).catch(() => '');
  // Lo que la vista de código marca como «el elemento elegido en el lienzo».
  const marked = () => s.code.$$eval('#mkc mark', (ms) => ms.map((m) => m.textContent).join(''));
  // Inserta `text` en el cursor de la vista de código, como lo haría el teclado.
  const insert = (text) => s.code.evaluate((t) => { document.getElementById('src').focus(); document.execCommand('insertText', false, t); }, text);
  // Ctrl+S en la vista de código. Antes pone otro aviso en la barra de estado, para ver llegar el de guardado.
  const save = async () => {
    await post({ type: 'OpenCss', path: 'media/intro.mp4' });
    await until(async () => /tipo de archivo no compatible/.test(await status()), 3000);
    await s.code.focus('#src');
    await s.code.keyboard.press('Control+S');
    return !!(await until(async () => /^Guardado/.test(await status()), 5000));
  };
  try {
    ok('la vista de código muestra la página', await until(async () => (await codeText(s)) === VIEW, 5000), JSON.stringify(await codeText(s)).slice(0, 120));

    // El cursor y la marca, antes de guardar nada: la página sigue con sus fines de línea.
    const before = await selected();
    await s.code.focus('#src');
    await codeCaret(s, '<footer', 3);
    await s.code.keyboard.press('ArrowRight');
    const picked = await until(async () => (await selected()) === 'footer.pie', 4000);
    ok('el cursor del código selecciona el elemento en el lienzo', before !== 'footer.pie' && !!picked, JSON.stringify([before, await selected()]));

    await s.canvas.click('p.nota');
    const TAG = '<p\n  class="nota">';
    ok('el elemento elegido en el lienzo se marca en el código sin un carácter de más', await until(async () => (await selected()) === 'p.nota' && (await marked()) === TAG, 4000), JSON.stringify([await selected(), await marked()]));

    const untouched = await save();
    ok('Ctrl+S en el código sin tocarla no cambia el archivo', untouched && disk() === WINP && !(await mainDirty()), JSON.stringify([await status(), disk() === WINP, disk().includes('\r\n'), await mainDirty()]));

    await s.code.focus('#src');
    await codeCaret(s, '<footer');
    await insert('<p>nuevo</p>\n');
    const edited = await save();
    const WANT = WINP.replace('<footer', '<p>nuevo</p>\r\n<footer');
    ok('editar en el código y guardar conserva \\r\\n en todas las líneas', edited && disk() === WANT, JSON.stringify([await status(), disk()]));

    await post({ type: 'Undo' });
    const undone = await until(async () => !(await codeText(s)).includes('nuevo'), 4000);
    const resaved = await save();
    ok('deshacer esa edición y guardar deja el archivo como estaba', !!undone && resaved && disk() === WINP, JSON.stringify([!!undone, await status(), disk()]));

    // Buscar en el sitio ve la página como la vista de código: un resultado que cruza un salto de
    // línea mide lo mismo en los dos sitios.
    await openMenu(s, 'search');
    await s.popup.waitForSelector('#m-search:not([hidden])', { timeout: 5000 });
    await s.popup.click('#sregex');
    await s.popup.fill('#sq', 'Ventanas 😀</title>\\s+</head>');
    const hit = await until(async () => {
      const f = await s.popup.$$eval('#sresults .rf', (x) => x.map((e) => e.textContent));
      return f.length === 1 && f[0].includes('win.html') && (await s.popup.$$('#sresults .hit')).length === 1;
    }, 5000);
    await s.popup.click('#sresults .hit', { timeout: 3000 }).catch(() => {});
    const HIT = 'Ventanas 😀</title>\n</head>';
    ok('un resultado de varias líneas en una página con \\r\\n selecciona justo su texto', !!hit && !!(await until(async () => (await codePicked(s)) === HIT, 4000)), JSON.stringify([!!hit, await codePicked(s)]));
    await s.popup.keyboard.press('Escape').catch(() => {});

    // Vaciar la página en el código, esperar a que el vacío llegue al documento, y pegar: el texto
    // nuevo recibe el fin de línea que la página tenía, no el de un documento sin saltos.
    await s.code.focus('#src');
    await s.code.keyboard.press('Control+A');
    await s.code.keyboard.press('Delete');
    await sleep(900);   // más que DELAY_MS (code.html): el vacío se envía solo
    await insert('<p>uno</p>\n<p>dos</p>\n');
    const pasted = await save();
    const d = disk();
    ok('vaciar la página y pegar conserva \\r\\n', pasted && d.includes('<p>dos</p>') && d.includes('\r\n') && !/[^\r]\n/.test(d), JSON.stringify([await status(), d]));

    // Otra página, de una sola línea (sin fin de línea propio): no hereda el \r\n de la anterior.
    const one = path.join(root, 'una-linea.html');
    fs.writeFileSync(one, '<p>una</p>');
    await post({ type: 'OpenPath', path: 'una-linea.html' });
    const opened = await until(async () => (await codeText(s)) === '<p>una</p>', 5000);
    await s.code.focus('#src');
    await s.code.evaluate(() => { const ta = document.getElementById('src'); ta.setSelectionRange(ta.value.length, ta.value.length); });
    await insert('\n<p>otra</p>');
    const savedOne = await until(async () => { await s.code.keyboard.press('Control+S'); return fs.readFileSync(one, 'utf8').includes('otra'); }, 5000);
    const o = fs.readFileSync(one, 'utf8');
    ok('otra página abierta después no hereda el \\r\\n de la anterior', !!opened && !!savedOne && !o.includes('\r'), JSON.stringify([!!opened, await status(), o]));
  } finally { await close(s); }
}

async function scenarioTables(root) {
  console.log('\n● Tablas y CSV (tablas.html)');
  const file = path.join(root, 'tablas.html');
  fs.writeFileSync(file, '<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>Tablas</title>\n</head>\n<body>\n<p class="intro">Texto</p>\n<table>\n<tr><td class="celda">c</td></tr>\n</table>\n</body>\n</html>\n');
  const s = await launch(APP, file, root);
  const exportOff = () => s.popup.evaluate(() => { const b = document.getElementById('i-export-csv'); return b ? b.disabled : null; });
  try {
    await until(() => s.canvas.$('td.celda'));
    ok('Tablas desde CSV: la orden está al final del menú de etiquetas', await s.popup.evaluate(() => { const b = document.getElementById('i-csv-table'); return !!b && /CSV/.test(b.textContent); }));
    await s.canvas.click('p.intro');
    ok('Exportar tabla a CSV: desactivada sin una tabla seleccionada', await until(async () => (await exportOff()) === true, 3000), String(await exportOff()));
    await s.canvas.click('td.celda');
    ok('…y activada con una celda de una tabla seleccionada', await until(async () => (await exportOff()) === false, 3000), String(await exportOff()));
  } finally { await close(s); }
}

// Edición → Tabla: insertar y quitar filas y columnas, combinar y dividir celdas.
async function scenarioFold(root) {
  console.log('\n● Plegar código (plegar.html y plegar.css)');
  const file = path.join(root, 'plegar.html'), sheet = path.join(root, 'plegar.css');
  const LIST = '<ul id="lista">\n  <li>uno</li>\n  <li class="dos">dos</li>\n</ul>';
  const TABLE = '<table id="t">\n  <tr>\n    <td class="c">celda</td>\n  </tr>\n</table>';
  const PAGE = `<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>Plegar</title>\n</head>\n<body>\n<p class="intro">Texto</p>\n${LIST}\n${TABLE}\n<p class="fin">Final</p>\n</body>\n</html>\n`;
  const CSS = '.uno {\n  color: red;\n}\n.dos {\n  color: blue;\n}\n';
  const PLAIN = 'a {\n' + 'x\n'.repeat(25) + '}\n';
  const FLIST = '<ul id="lista">\n</ul>', FTABLE = '<table id="t">\n</table>';
  fs.writeFileSync(file, PAGE);
  fs.writeFileSync(sheet, CSS);
  const s = await launch(APP, file, root);
  const shows = (want) => until(async () => (await codeText(s)) === want, 4000);
  const numbers = () => s.code.$eval('#gn', (g) => g.textContent.trim().split('\n').join());
  const key = (k) => s.code.keyboard.press(k);
  // Pulsa la flecha de la línea visible que empieza por `text`.
  const arrow = async (text) => {
    const at = await until(() => s.code.evaluate((n) => {
      const ga = document.getElementById('ga'), i = document.getElementById('src').value.split('\n').findIndex((l) => l.startsWith(n));
      if (!ga || i < 0 || !(ga.textContent.split('\n')[i] || '').trim()) return null;
      const h = parseFloat(getComputedStyle(ga).lineHeight), ta = document.getElementById('src');
      ta.scrollTop = Math.max(0, i * h - 60);
      ga.style.transform = 'translateY(' + -ta.scrollTop + 'px)';   // el aviso del desplazamiento llega después
      const r = ga.getBoundingClientRect();
      return { x: r.left + r.width / 2, y: r.top + i * h + h / 2 };
    }, text), 3000);
    if (at) await s.code.mouse.click(at.x, at.y);
    return !!at;
  };
  // Lo que de verdad hay: se guarda y se lee el archivo.
  const saved = async (f, want) => { await key('Control+S'); return until(() => fs.readFileSync(f, 'utf8') === want, 5000); };
  const setLayoutWrap = async (on) => { if ((await s.code.isChecked('#wrap')) !== on) await s.code.click('#wrap'); };
  try {
    await until(async () => (await codeText(s)) === PAGE);
    await s.code.focus('#src');
    await arrow('<ul');
    let now = PAGE.replace(LIST, FLIST);
    ok('Plegar: la flecha oculta las líneas de en medio', await shows(now), JSON.stringify(await codeText(s)));
    ok('…los números de línea son los reales', (await numbers()) === '1,2,3,4,5,6,7,8,9,12,13,14,15,16,17,18,19,20,21', await numbers());
    ok('…y queda una marca junto a la línea', (await s.code.$$('#fm button')).length === 1);
    await codeCaret(s, 'Texto', 5);
    await s.code.keyboard.type(' y más');
    let real = PAGE.replace('Texto', 'Texto y más');
    now = now.replace('Texto', 'Texto y más');
    ok('escribir en otra línea no despliega', await shows(now));
    ok('guardar escribe el texto completo', await saved(file, real), fs.readFileSync(file, 'utf8').slice(100));
    ok('…y el bloque sigue plegado', await shows(now));

    // Lo que tocaría lo oculto solo despliega.
    await codeCaret(s, '<ul id="lista">', 15);
    await key('Delete');
    ok('Supr al final de la primera línea solo despliega', await shows(real), JSON.stringify(await codeText(s)));
    await arrow('<ul');
    await shows(now);
    await codeCaret(s, '</ul>');
    await key('Backspace');
    ok('Retroceso al principio de la última, también', await shows(real), JSON.stringify(await codeText(s)));
    await arrow('<ul');
    await codeCaret(s, '<ul id="lista">', 15);
    await key('Enter');
    ok('Intro al final de la primera línea, también', await shows(real), JSON.stringify(await codeText(s)));
    await arrow('<ul');
    await codeSelect(s, FLIST);
    await s.code.keyboard.type('x');
    ok('escribir sobre una selección con lo oculto, también', await shows(real), JSON.stringify(await codeText(s)));
    ok('…y la selección pasa a incluirlo', (await codePicked(s)) === LIST, await codePicked(s));
    await arrow('<ul');
    await codeSelect(s, FLIST);
    const copied = await s.code.evaluate(() => {
      const d = new DataTransfer();
      const e = new ClipboardEvent('copy', { clipboardData: d, cancelable: true, bubbles: true });
      document.getElementById('src').dispatchEvent(e);
      return d.getData('text/plain').replace(/\r\n/g, '\n');
    });
    ok('copiar incluye lo oculto', copied === LIST, JSON.stringify(copied));

    // Buscar, ir a línea y el lienzo despliegan.
    await key('Control+F');
    await s.code.fill('#fq', 'dos</li>');
    ok('Buscar encuentra lo oculto y lo despliega', await shows(real) && (await codePicked(s)) === 'dos</li>', await codePicked(s));
    await key('Escape');
    await arrow('<ul');
    await shows(now);
    await key('Control+G');
    await s.code.fill('#gq', '11');
    await key('Enter');
    ok('Ir a línea despliega y llega', await shows(real) && await s.code.evaluate(() => { const t = document.getElementById('src'); return t.value.slice(t.selectionStart).trimStart().startsWith('<li class="dos"'); }));
    await arrow('<ul');
    await shows(now);
    await s.canvas.click('li.dos');
    ok('elegir en el lienzo un elemento oculto lo despliega', await shows(real));
    ok('…y lo marca', await until(() => s.code.$eval('#mkc', (m) => [...m.querySelectorAll('mark')].map((x) => x.textContent).join() === '<li class="dos">'), 3000), await s.code.$eval('#mkc', (m) => [...m.querySelectorAll('mark')].map((x) => x.textContent).join()));

    // Un cambio desde el lienzo conserva los demás pliegues.
    await arrow('<table');
    ok('plegar otro bloque', await shows(real.replace(TABLE, FTABLE)));
    await s.canvas.click('li.dos');
    await s.canvas.keyboard.press('Delete');
    ok('un cambio desde el lienzo conserva lo que no toca', await until(async () => { const t = await codeText(s); return !t.includes('class="dos"') && t.includes(FTABLE); }, 4000), JSON.stringify(await codeText(s)));

    // Teclas.
    await s.code.focus('#src');
    await key('Alt+ArrowRight');
    await codeCaret(s, 'celda');
    await codeCaret(s, '<table id="t">', 3);
    await key('Alt+ArrowRight');
    ok('Alt+→ despliega el de la línea del cursor', await until(async () => (await codeText(s)).includes(TABLE), 3000));
    await codeCaret(s, 'celda');
    await key('Alt+ArrowLeft');
    ok('Alt+← pliega el bloque del cursor', await until(async () => (await codeText(s)).includes('<table id="t">\n  <tr>\n  </tr>\n</table>'), 3000), JSON.stringify(await codeText(s)));
    await key('Alt+ArrowLeft');
    ok('…y otra vez, el de fuera', await until(async () => (await codeText(s)).includes(FTABLE), 3000), JSON.stringify(await codeText(s)));

    // Pestañas y una hoja de estilo, con su deshacer.
    const pageNow = await codeText(s);
    await s.panel.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'OpenCss', path: 'plegar.css' })));
    await shows(CSS);
    await s.code.focus('#src');
    await codeCaret(s, 'red', 3);
    await s.code.keyboard.type('A');
    await arrow('.dos');
    const cssA = CSS.replace('red', 'redA'), foldA = cssA.replace('  color: blue;\n', '');
    ok('en una hoja de estilo se pliega cada regla', await shows(foldA), JSON.stringify(await codeText(s)));
    await key('Control+Z');
    ok('Ctrl+Z tras plegar deshace lo escrito antes', await shows(foldA.replace('redA', 'red')), JSON.stringify(await codeText(s)));
    await key('Control+Y');
    ok('…y Ctrl+Y lo rehace', await shows(foldA), JSON.stringify(await codeText(s)));
    await codeCaret(s, 'redA', 4);
    await s.code.keyboard.type('B');
    await key('Control+Z');
    ok('…y también lo escrito después', await shows(foldA), JSON.stringify(await codeText(s)));
    ok('la hoja se guarda entera', await saved(sheet, cssA), JSON.stringify(fs.readFileSync(sheet, 'utf8')));
    await codeCaret(s, '.dos {\n}', 8);
    await key('Control+Backspace');
    ok('Ctrl+Retroceso tras el } de lo plegado solo despliega', await shows(cssA), JSON.stringify(await codeText(s)));
    for (const [k, col, name] of [['Backspace', 8, 'Retroceso tras'], ['Delete', 7, 'Supr justo antes de']]) {
      await arrow('.dos');
      await shows(foldA);
      await codeCaret(s, '.dos {\n}', col);
      await key(k);
      ok(`${name} la llave final de lo plegado solo despliega`, await shows(cssA), JSON.stringify(await codeText(s)));
      await key(k);
      ok('…y otra vez, lo borra', await shows(cssA.slice(0, -2) + '\n'), JSON.stringify(await codeText(s)));
      await key('Control+Z');
      await shows(cssA);
    }
    await arrow('.dos');
    await shows(foldA);
    await showFileTab(s, 'plegar.html').catch(() => showDocTab(s));
    ok('al volver a la página sigue plegado lo mismo', await shows(pageNow), JSON.stringify(await codeText(s)));
    await showFileTab(s, 'plegar.css');
    ok('…y al volver a la hoja, también', await shows(foldA), JSON.stringify(await codeText(s)));
    await s.code.focus('#src');
    await key('Control+W');
    await shows(pageNow);
    await s.panel.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'OpenCss', path: 'plegar.css' })));
    ok('una pestaña cerrada y vuelta a abrir empieza sin plegar', await shows(cssA), JSON.stringify(await codeText(s)));
    await showDocTab(s);
    await shows(pageNow);
    await s.code.focus('#src');
    await codeCaret(s, 'Final', 5);
    await s.code.keyboard.type('!');
    await key('Control+Z');
    ok('Ctrl+Z en la página con algo plegado', await shows(pageNow), JSON.stringify(await codeText(s)));
    await key('Control+Shift+Z');
    ok('…y rehacer', await shows(pageNow.replace('Final', 'Final!')), JSON.stringify(await codeText(s)));

    // El menú.
    const menu = async (id) => {
      await sleep(500);   // un menú recién cerrado no se reabre al instante
      await openMenu(s, 'edit');
      await s.popup.waitForSelector('#m-edit:not([hidden])');
      await s.popup.click('#i-code');
      if (id) await s.popup.click(`#sub-code:not([hidden]) #${id}`, { timeout: 3000 });
    };
    await menu('c-unfold-all');
    const whole = pageNow.replace(FTABLE, TABLE).replace('Final', 'Final!');
    ok('Edición → Código → Desplegar todo', await shows(whole), JSON.stringify(await codeText(s)));
    await menu('c-fold-all');
    ok('…y Plegar todo pliega los bloques de fuera', await shows(whole.replace(TABLE, FTABLE).replace('  <li>uno</li>\n', '')), JSON.stringify(await codeText(s)));
    fs.writeFileSync(path.join(root, 'plegar.txt'), PLAIN);
    await s.panel.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'OpenCss', path: 'plegar.txt' })));
    await shows(PLAIN);
    await menu();
    ok('…y en un archivo de texto están apagadas', await until(() => s.popup.evaluate(() => ['c-fold', 'c-unfold', 'c-fold-all', 'c-unfold-all'].every((id) => document.getElementById(id).disabled)), 3000));
    await s.popup.keyboard.press('Escape');
    await showDocTab(s);
    await until(async () => (await codeText(s)).includes('intro'));

    // Duplicar en un bloque plegado: se despliega y se hace.
    await s.code.focus('#src');
    await codeCaret(s, '<table id="t">', 3);
    await key('Control+D');
    ok('Duplicar en un bloque plegado lo despliega y duplica', await until(async () => { const t = await codeText(s); return count(t, '<table id="t">') === 2 && t.includes('celda'); }, 3000), JSON.stringify(await codeText(s)));
    await key('Control+Z');
    await arrow('<table');
    await until(async () => (await codeText(s)).includes(FTABLE));
    // Componer (IME) sobre lo plegado: esa edición no se puede cancelar, pero lo oculto no se pierde.
    await codeSelect(s, FTABLE);
    const cdp = await s.code.context().newCDPSession(s.code);
    await cdp.send('Input.imeSetComposition', { text: 'k', selectionStart: 1, selectionEnd: 1 });
    await cdp.send('Input.imeSetComposition', { text: 'ka', selectionStart: 2, selectionEnd: 2 });
    await cdp.send('Input.insertText', { text: 'か' });
    ok('componer con IME sobre lo plegado conserva lo oculto', await until(async () => { const t = await codeText(s); return count(t, 'か') === 1 && !t.includes('ka') && t.includes('か\n  <tr>\n    <td class="c">celda</td>\n  </tr>'); }, 3000), JSON.stringify(await codeText(s)));
    for (let i = 0; i < 4 && !(await codeText(s)).includes('<table id="t">'); i++) await key('Control+Z');
    await arrow('<table');
    ok('…y se deshace', await until(async () => (await codeText(s)).includes(FTABLE), 3000), JSON.stringify(await codeText(s)));

    // Con ajuste de línea, y la marca, que despliega.
    await setLayoutWrap(true);
    await showFileTab(s, 'plegar.txt');
    await until(async () => (await codeText(s)).startsWith('a {'));
    await showDocTab(s);
    ok('con ajuste de línea, al volver a la pestaña se pinta su texto', await until(() => s.code.evaluate(() => document.getElementById('src').value.includes('<table') && document.getElementById('hlc').textContent === document.getElementById('src').value + '\n'), 3000), (await s.code.$eval('#hlc', (h) => h.textContent)).slice(0, 40));
    ok('con ajuste de línea los números siguen siendo los reales', (await numbers()).split(',').includes('16') && !(await numbers()).split(',').includes('13'), await numbers());
    await s.code.click('#fm button >> nth=-1');
    ok('pulsar la marca despliega', await until(async () => (await codeText(s)).includes('<table id="t">\n  <tr>\n'), 3000), JSON.stringify(await codeText(s)));
    await setLayoutWrap(false);
  } finally { await close(s); }
}

async function scenarioCells(root) {
  console.log('\n● Filas, columnas y celdas combinadas (celdas.html e index.html)');
  const file = path.join(root, 'celdas.html');
  const TABLE = '<table>\n  <tr><td>a</td><td id="b">b</td></tr>\n  <tr><td>c</td><td>d</td></tr>\n</table>';
  fs.writeFileSync(file, `<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>Celdas</title>\n</head>\n<body>\n<p class="intro">Texto</p>\n${TABLE}\n</body>\n</html>\n`);
  const s = await launch(APP, file, root);
  const status = () => s.toolbar.textContent('#status');
  const table = async () => ((await codeText(s)).match(/<table>[^]*<\/table>/) || [''])[0];
  const is = (want) => until(async () => (await table()) === want, 5000);
  const pick = async (text) => {
    // Tras una orden el lienzo se recarga: la celda se vuelve a buscar hasta que se deja pulsar.
    const click = async () => {
      for (const td of await s.canvas.$$('td')) if ((await td.textContent()) === text) { await td.click({ timeout: 1000 }); return true; }
      return false;
    };
    if (!await until(() => click().catch(() => false), 6000)) throw new Error('sin la celda ' + text);
    await sleep(200);
  };
  const open = async () => {
    await sleep(500);   // un menú recién cerrado no se reabre al instante
    await openMenu(s, 'edit');
    await s.popup.waitForSelector('#m-edit:not([hidden])');
  };
  const run = async (op) => {
    await open();
    await until(() => s.popup.$eval('#i-table', (b) => !b.disabled), 3000);
    await s.popup.click('#i-table');
    await s.popup.click(`#sub-table:not([hidden]) [data-table="${op}"]`);
  };
  const undo = async () => { await open(); await s.popup.click('#i-undo'); };
  const offered = () => s.popup.$$eval('[data-table]', (b) => b.filter((x) => !x.disabled).map((x) => x.dataset.table).join());
  try {
    await until(() => s.canvas.$('#b'));
    await s.canvas.click('p.intro');
    ok('Tabla: apagada con un párrafo seleccionado', await until(() => s.popup.$eval('#i-table', (b) => b.disabled && !!b.title), 3000));
    // La pestaña de la selección no tapa la celda de encima: con la de abajo seleccionada, se pulsa.
    await pick('c');
    await s.canvas.click('td:has-text("a")', { timeout: 2000 }).catch(() => {});
    ok('con la celda de abajo seleccionada se puede pulsar la de encima', await until(async () => (await offered()).startsWith('RowAbove') && (await offered()).includes('MergeDown'), 3000), await offered());
    await pick('a');
    ok('…y con una celda ofrece lo que se puede hacer con ella', await until(async () => (await offered()) === 'RowAbove,RowBelow,ColumnLeft,ColumnRight,DeleteRow,DeleteColumn,MergeRight,MergeDown', 3000), await offered());
    await run('ColumnRight');
    ok('insertar una columna a la derecha', await is(TABLE.replace('a</td>', 'a</td><td></td>').replace('c</td>', 'c</td><td></td>')), await table());
    await run('DeleteColumn');
    ok('…queda seleccionada la nueva: quitar columna la quita', await is(TABLE), await table());
    await pick('a');
    await run('RowBelow');
    ok('insertar una fila debajo, en su línea', await is(TABLE.replace('  <tr><td>c', '  <tr><td></td><td></td></tr>\n  <tr><td>c')), await table());
    await run('DeleteRow');
    ok('…y quitarla', await is(TABLE), await table());
    await pick('a');
    await run('MergeRight');
    ok('combinar con la de la derecha junta el contenido', await is(TABLE.replace('<td>a</td><td id="b">b</td>', '<td colspan="2">a<br>b</td>')), await table());
    ok('…y la barra nombra el atributo que se pierde', await until(async () => (await status()).includes('id="b"'), 3000), await status());
    await undo();
    ok('…un Deshacer la devuelve', await is(TABLE), await table());
    await pick('b');
    // Con el teclado: del menú al submenú, y la última orden que se ofrece.
    await open();
    await until(() => s.popup.$eval('#i-table', (b) => !b.disabled), 3000);
    await s.popup.focus('#i-table');
    await s.popup.keyboard.press('ArrowRight');
    await s.popup.keyboard.press('End');
    ok('con el teclado se llega a las órdenes', await until(() => s.popup.evaluate(() => document.activeElement.dataset.table === 'MergeDown'), 3000), await s.popup.evaluate(() => document.activeElement.outerHTML.slice(0, 80)));
    await s.popup.keyboard.press('Enter');
    ok('…e Intro combina con la de abajo', await is(TABLE.replace('<td id="b">b</td>', '<td id="b" rowspan="2">b<br>d</td>').replace('<td>d</td>', '')), await table());
    await run('Split');
    ok('dividir devuelve las celdas', await is(TABLE.replace('b</td>', 'b<br>d</td>').replace('<td>d</td>', '<td></td>')), await table());
    ok('…y nada se escribe en disco', fs.readFileSync(file, 'utf8').includes(TABLE));
    // Lo que fija una plantilla no ofrece nada.
    const base = path.join(root, 'index.html');
    fs.writeFileSync(base, fs.readFileSync(base, 'utf8').replace('<footer>', '<table><tr><td class="fija">f</td></tr></table><footer>'));
    await s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), { type: 'OpenPath', path: 'index.html' });
    await until(() => s.canvas.$('td.fija'));
    await s.canvas.click('td.fija');
    ok('en una celda que fija la plantilla, Tabla está apagada', await until(() => s.popup.$eval('#i-table', (b) => b.disabled), 3000));

    // En tablas anidadas, la pestaña de la selección tampoco tapa las celdas de la de fuera.
    fs.writeFileSync(path.join(root, 'anidadas.html'), '<!DOCTYPE html>\n<html lang="es"><head><meta charset="utf-8"><title>A</title></head><body>\n<p>Aire</p>\n<table id="fuera"><tr><td id="alta">alta</td></tr><tr><td><table id="otra"><tr><td id="dentro">dentro</td></tr></table></td></tr></table>\n</body></html>\n');
    await s.panel.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'OpenPath', path: 'anidadas.html' })));
    await until(() => s.canvas.$('#dentro'), 8000);
    await s.canvas.click('#dentro');
    const tab = () => s.canvas.evaluate(() => {
      const box = [...document.querySelectorAll('[data-tk-overlay]')].find((x) => x.style.outline), l = box && box.querySelector('span');
      if (!l || box.style.display === 'none') return null;
      const r = l.getBoundingClientRect(), o = document.querySelector('#fuera').getBoundingClientRect();
      return { text: l.textContent, free: r.bottom <= o.top || r.top >= o.bottom, seen: r.top >= 0 && r.bottom <= innerHeight };
    });
    let at = null;
    ok('en una tabla anidada, la pestaña no tapa las celdas de fuera', await until(async () => { at = await tab(); return at && at.text.includes('dentro') && at.free && at.seen; }, 4000), JSON.stringify(at));
  } finally { await close(s); }
}

async function scenarioExternalize(root) {
  console.log('\n● Externalizar JavaScript (externo.html)');
  const file = path.join(root, 'externo.html');
  fs.writeFileSync(file, '<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>Externo</title>\n'
    + '<script src="js/ya.js"></script>\n<script>\nconst enLinea = 1;\n</script>\n</head>\n<body>\n<p class="intro">Hola</p>\n</body>\n</html>\n');
  const s = await launch(APP, file, root);
  const off = () => s.popup.evaluate(() => { const b = document.getElementById('i-externalize'); return b ? b.disabled : null; });
  // El cursor en la vista de código selecciona el elemento que lo contiene (lo dice al soltar una tecla de movimiento).
  const caretAt = async (needle) => {
    await s.code.focus('#src');
    await codeCaret(s, needle);
    await s.code.keyboard.press('ArrowRight');
  };
  try {
    await until(() => s.canvas.$('p.intro'));
    ok('Externalizar JavaScript: la orden está en Edición', await s.popup.evaluate(() => { const b = document.getElementById('i-externalize'); return !!b && /JavaScript/.test(b.textContent); }));
    await s.canvas.click('p.intro');
    ok('…desactivada con un párrafo seleccionado', await until(async () => (await off()) === true, 3000), String(await off()));
    await until(async () => (await codeText(s)).includes('enLinea'), 4000);
    await caretAt('const enLinea');
    ok('…activada con un <script> en línea seleccionado desde el código', await until(async () => (await off()) === false, 3000), String(await off()));
    await caretAt('src="js/ya.js"');
    ok('…y desactivada con un <script src> seleccionado', await until(async () => (await off()) === true, 3000), String(await off()));
  } finally { await close(s); }
}

// Vista previa: la orden no se pulsa (abriría el navegador); se mira que esté y cuándo se apaga.
async function scenarioPreview(root) {
  console.log('\n● Vista previa en el navegador (index.html y Templates/base.dwt)');
  const state = (s) => s.popup.evaluate(() => {
    const b = document.getElementById('i-preview');
    return b ? { off: b.disabled, text: b.textContent, inFile: !!b.closest('#m-file') } : null;
  });
  let s = await launch(APP, path.join(root, 'index.html'), root);
  try {
    await until(() => s.canvas.$('body'));
    await sleep(800);
    const page = await state(s);
    ok('Vista previa: la orden está en Archivo, con F12, y activa en una página',
      !!page && page.inFile && /navegador/.test(page.text) && /F12/.test(page.text) && page.off === false, JSON.stringify(page));
  } finally { await close(s); }
  s = await launch(APP, path.join(root, 'Templates/base.dwt'), root);
  try {
    await until(() => s.canvas.$('body'));
    const off = await until(async () => (await state(s))?.off === true, 4000);
    ok('…y desactivada con una plantilla abierta', !!off, JSON.stringify(await state(s)));
  } finally { await close(s); }
  await scenarioClip(root);
}

// Ancho de prueba que no cabe en el lienzo: la franja lo dice («1024 px → …») y lo calla si cabe.
async function scenarioClip(root) {
  console.log('\n● Ancho de prueba recortado (normal.html)');
  const s = await launch(APP, path.join(root, 'normal.html'), root);
  const tag = () => s.toolbar.evaluate(() => { const c = document.getElementById('cliptag'); return c.hidden ? '' : c.textContent; });
  const post = (msg) => s.popup.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
  try {
    await until(() => s.canvas.$('p'));
    // Al lado, con el zoom al 150 %: 1024 px × 1,5 no caben en medio lienzo.
    await post({ type: 'SetLayout', layout: 'side' });
    await s.canvas.click('h1');
    for (let i = 0; i < 5; i++) { await s.canvas.keyboard.press('Control+Equal'); await sleep(150); }
    await post({ type: 'SetViewport', width: 1024 });
    ok('ancho 1024 con zoom 150 al lado: la franja muestra el aviso', !!(await until(async () => /^1024 px/.test(await tag()), 4000)), await tag());
    ok('…y su descripción lo explica', (await s.toolbar.evaluate(() => document.getElementById('cliptag').title)).length > 10);
    // Con el aviso a la vista, los dos van a la derecha y el del ancho va antes que el del zoom.
    const edges = () => s.toolbar.evaluate(() => {
      const r = (id) => document.getElementById(id).getBoundingClientRect();
      const st = document.getElementById('status').getBoundingClientRect();
      return { statusRight: st.right, clip: r('cliptag'), zoom: r('zoomtag') };
    });
    const e1 = await edges();
    ok('con el aviso, los dos van a la derecha: el del ancho antes que el del zoom',
      e1.statusRight - e1.zoom.right <= 14 && e1.clip.right <= e1.zoom.left + 1 && e1.clip.width > 0, JSON.stringify(e1));
    // Sin recorte pero con zoom ≠ 100: la etiqueta del zoom sigue pegada al borde derecho de la franja.
    await post({ type: 'SetViewport', width: null });
    await until(async () => (await tag()) === '', 4000);
    const e2 = await edges();
    ok('zoom 150 sin aviso: la etiqueta del zoom está en el borde derecho de la franja',
      e2.zoom.width > 0 && e2.statusRight - e2.zoom.right <= 14, JSON.stringify(e2));
    // Ancho 375 y zoom 100: cabe, no hay aviso.
    await s.canvas.click('h1');
    await s.canvas.keyboard.press('Control+Digit0');
    await post({ type: 'SetViewport', width: 375 });
    ok('ancho 375 con zoom 100: no hay aviso', !!(await until(async () => (await tag()) === '', 4000)), await tag());
  } finally { await close(s); }
}

async function scenarioProps(root) {
  console.log('\n● Propiedades de página (props.html)');
  const file = path.join(root, 'props.html');
  const sheet = path.join(root, 'css', 'props.css');
  fs.mkdirSync(path.dirname(sheet), { recursive: true });
  const CSS = 'body {\n  color: #333;\n}\n';
  fs.writeFileSync(sheet, CSS);
  fs.writeFileSync(file, '<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>Props</title>\n'
    + '<link rel="stylesheet" href="https://ejemplo.invalid/x.css">\n<link rel="stylesheet" href="css/props.css">\n</head>\n<body>\n<p>Hola</p>\n</body>\n</html>\n');
  const s = await launch(APP, file, root);
  const status = () => s.toolbar.textContent('#status');
  const openProps = async () => {
    await sleep(500); // un menú recién cerrado ignora el clic en su botón durante 400 ms
    await openMenu(s, 'file');
    await s.popup.waitForSelector('#m-file:not([hidden])');
    await s.popup.click('#i-props');
    return !!(await s.popup.waitForSelector('#propsform', { timeout: 5000 }).catch(() => null));
  };
  const value = (id) => s.popup.$eval('#' + id, (i) => i.value).catch(() => null);
  const dirtyTabs = async () => (await codeTabs(s)).filter((x) => x.includes('●'));
  try {
    await until(() => s.canvas.$('p'));
    const shown = await openProps();
    const where = await s.popup.$eval('#propsform .where', (w) => w.textContent).catch(() => '');
    ok('Propiedades de página: el formulario trae el título y el color de la hoja del sitio',
      shown && (await value('pp-title')) === 'Props' && (await value('pp-text')) === '#333' && where.includes('css/props.css'),
      JSON.stringify([shown, await value('pp-title'), await value('pp-text'), where]));
    const lefts = await s.popup.$$eval('#propsform label', (ls) => ls.map((l) => Math.round(l.getBoundingClientRect().left)));
    ok('…cada campo en su fila: las cinco etiquetas quedan en la misma columna', lefts.length === 5 && new Set(lefts).size === 1, JSON.stringify(lefts));

    await s.popup.click('#pp-apply');
    const same = await until(async () => /nada que cambiar/.test(await status()), 4000);
    ok('…aplicar sin cambios no toca nada', !!same && (await dirtyTabs()).length === 0, JSON.stringify([await status(), await codeTabs(s)]));

    await openProps();
    await s.popup.fill('#pp-title', 'Nuevo título');
    await s.popup.fill('#pp-background', '#ffffff');
    await s.popup.click('#pp-apply');
    const applied = await until(async () => /aplicadas/.test(await status()), 4000);
    const titled = await until(async () => (await codeText(s)).includes('<title>Nuevo título</title>'), 4000);
    const tabs = await codeTabs(s);
    ok('…cambiar título y fondo: el título va al documento y la hoja queda sin guardar',
      !!applied && !!titled && tabs.some((x) => x.includes('props.css') && x.includes('●')), JSON.stringify([await status(), tabs]));

    await s.code.focus('#src');
    // Ctrl+S guarda solo la pestaña activa (la página): la hoja se guarda con Guardar todo.
    await s.code.keyboard.press('Control+Alt+S');
    const saved = await until(() => fs.readFileSync(sheet, 'utf8').includes('background-color'), 5000);
    const css = fs.readFileSync(sheet, 'utf8');
    ok('…Guardar todo escribe la hoja con el fondo y sin perder su color', !!saved && css.includes('background-color: #ffffff') && css.includes('color: #333')
      && fs.readFileSync(file, 'utf8').includes('<title>Nuevo título</title>'), JSON.stringify(css));

    await openProps();
    await s.popup.click('#pp-text-none', { timeout: 2000 }).catch(() => null);
    const emptied = (await value('pp-text')) === '';
    await s.popup.click('#pp-apply');
    await until(async () => /aplicadas/.test(await status()), 4000);
    await s.code.focus('#src');
    await s.code.keyboard.press('Control+Alt+S');
    const gone = await until(() => !fs.readFileSync(sheet, 'utf8').includes('#333'), 5000);
    const after = fs.readFileSync(sheet, 'utf8');
    ok('…«ninguno» vacía el color del texto y, al aplicar, sale de la regla, que conserva el fondo',
      emptied && !!gone && /body\s*\{/.test(after) && after.includes('background-color: #ffffff'), JSON.stringify([emptied, after]));
  } finally { await close(s); }

  // Una hoja enlazada que no está en disco: Propiedades no aplica nada, ni siquiera el título.
  const missing = path.join(root, 'props-falta.html');
  fs.writeFileSync(missing, '<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>Falta</title>\n'
    + '<link rel="stylesheet" href="css/no-existe.css">\n</head>\n<body>\n<p>Hola</p>\n</body>\n</html>\n');
  const m = await launch(APP, missing, root);
  try {
    await until(() => m.canvas.$('p'));
    await sleep(500);
    await openMenu(m, 'file');
    await m.popup.waitForSelector('#m-file:not([hidden])');
    await m.popup.click('#i-props');
    await m.popup.waitForSelector('#propsform', { timeout: 5000 });
    await m.popup.fill('#pp-title', 'Otro título');
    await m.popup.fill('#pp-background', '#ffffff');
    await m.popup.click('#pp-apply');
    const st = () => m.toolbar.textContent('#status');
    const warned = await until(async () => /no-existe\.css/.test(await st()), 4000);
    await sleep(300);
    const text = await codeText(m);
    const dirty = (await codeTabs(m)).filter((x) => x.includes('●'));
    ok('…con la hoja enlazada ausente avisa y no cambia el título ni ensucia el documento',
      !!warned && text.includes('<title>Falta</title>') && dirty.length === 0, JSON.stringify([await st(), dirty]));
  } finally { await close(m); }
}

// Propiedades con campos por tipo de elemento (Fase 28): listas, casillas, sugerencias de
// archivos, «Clases…», Formato y «+ Fila». Cada campo escribe en el código lo que se eligió y
// nada más.
async function scenarioPropsTypes(root) {
  console.log('\n● Propiedades por tipo (campos.html)');
  const file = path.join(root, 'campos.html');
  fs.writeFileSync(path.join(root, 'campos-destino.html'), '<!DOCTYPE html>\n<title>Destino</title>\n');
  fs.writeFileSync(file, '<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>Campos</title>\n'
    + '<style>.titulo { color: #333; }</style>\n</head>\n<body>\n<p>Intro</p>\n<a href="#">Ir</a>\n<img src="x.png">\n'
    + '<form method="POST"><input name="q"></form>\n<table>\n  <tr><td>a</td><td>b</td></tr>\n</table>\n<p class="abierto">Sin cierre\n</body>\n</html>\n');
  const s = await launch(APP, file, root);
  const field = (attr) => s.panel.locator(`#props [data-field="${attr}"]`);
  const pick = async (label) => {
    await until(() => domRow(s, label).count(), 5000);
    await domRow(s, label).locator('.lbl').click();
    return until(async () => (await currentCrumb(s)) === label && (await s.panel.$('#props [data-field="id"]')), 3000);
  };
  const code = () => codeText(s);
  try {
    await until(() => s.canvas.$('table'));
    // Enlace: Destino escribe target y «(ninguno)» lo quita; Enlace sugiere los archivos del sitio.
    await pick('a');
    await field('target').selectOption('_blank');
    const blank = await until(async () => (await code()).includes('<a href="#" target="_blank">Ir</a>'), 3000);
    ok('Campos por tipo: Destino de un enlace escribe target="_blank"', !!blank, JSON.stringify(await code()));
    await field('target').selectOption('');
    const none = await until(async () => (await code()).includes('<a href="#">Ir</a>'), 3000);
    ok('…«(ninguno)» lo quita', !!none, JSON.stringify(await code()));
    const listed = await s.panel.$$eval('#dl-all option', (os) => os.map((o) => o.value));
    ok('…Enlace sugiere los archivos del sitio', (await field('href').getAttribute('list')) === 'dl-all' && listed.includes('campos-destino.html'), JSON.stringify(listed.slice(0, 20)));

    // Imagen: lo escrito en un campo no se pierde si llega un estado nuevo; Intro lo aplica.
    await pick('img');
    await field('alt').click();
    await s.panel.keyboard.type('Logo');
    // Guardar manda un estado nuevo al panel sin tocar el foco.
    await s.panel.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'Save' })));
    await until(async () => !(await codeTabs(s)).some((x) => x.includes('●')) && /guard/i.test(await s.toolbar.textContent('#status')), 3000);
    await sleep(300);
    const kept = await field('alt').evaluate((i) => [i.value, document.activeElement === i]);
    ok('…lo que se escribe en Texto alternativo sigue ahí cuando llega un estado nuevo', kept[0] === 'Logo' && kept[1], JSON.stringify(kept));
    await s.panel.keyboard.press('Enter');
    const alt = await until(async () => (await code()).includes('<img src="x.png" alt="Logo">'), 3000);
    ok('…e Intro lo escribe en el código', !!alt, JSON.stringify(await code()));

    // Formulario: un método en mayúsculas se muestra tal cual y pintarlo no lo reescribe.
    await pick('form');
    const method = await field('method').evaluate((c) => [c.value, [...c.options].map((o) => o.value)]);
    await sleep(300);
    ok('…method="POST" se muestra como POST y el código no cambia', method[0] === 'POST' && method[1].join() === 'get,post,POST'
      && (await code()).includes('<form method="POST">'), JSON.stringify(method));

    // Campo: la casilla Obligatorio pone y quita required.
    await pick('input');
    await field('required').check();
    const req = await until(async () => /<input name="q" required(="")?>/.test(await code()), 3000);
    ok('…la casilla Obligatorio escribe required', !!req, JSON.stringify(await code()));
    await field('required').uncheck();
    const unreq = await until(async () => (await code()).includes('<input name="q">'), 3000);
    ok('…y desmarcada lo quita', !!unreq, JSON.stringify(await code()));

    // Clases…: elegir una clase de las hojas de la página la añade; otra vez, la quita.
    await pick('p');
    const offered = await until(async () => { const o = await s.panel.$$eval('#props select.classes option', (os) => os.map((x) => x.value)); return o.includes('titulo') && o; }, 3000);
    ok('…«Clases…» ofrece las clases de la hoja de la página', !!offered, JSON.stringify(offered));
    // Como un clic de verdad: la lista conserva el foco tras elegir.
    await s.panel.locator('#props select.classes').focus();
    await s.panel.locator('#props select.classes').selectOption('titulo');
    const added = await until(async () => (await code()).includes('<p class="titulo">Intro</p>'), 3000);
    ok('…elegir «titulo» la añade', !!added, JSON.stringify(await code()));
    const ticked = await until(async () => (await s.panel.$$eval('#props select.classes option', (os) => os.map((x) => x.textContent))).includes('✓ titulo'), 3000);
    ok('…y «Clases…» la marca con ✓ enseguida', !!ticked, JSON.stringify(await s.panel.$$eval('#props select.classes option', (os) => os.map((x) => x.textContent))));
    await s.panel.locator('#props select.classes').selectOption('titulo');
    const removed = await until(async () => (await code()).includes('<p>Intro</p>'), 3000);
    ok('…y elegirla otra vez la quita', !!removed, JSON.stringify(await code()));

    // Formato: p → h2 cambia la etiqueta en el lienzo y en el código; Ctrl+Z lo deshace.
    await s.panel.locator('#props select[data-format]').selectOption('h2');
    const h2 = await until(async () => (await code()).includes('<h2>Intro</h2>') && (await s.canvas.$('h2')), 3000);
    ok('Formato: Párrafo → Encabezado 2 cambia la etiqueta en el código y en el lienzo', !!h2, JSON.stringify(await code()));
    ok('…y el encabezado sigue seleccionado', await until(async () => (await currentCrumb(s)) === 'h2', 3000), await currentCrumb(s));
    await s.canvas.click('h2');
    await s.canvas.keyboard.press('Control+Z');
    const back = await until(async () => (await code()).includes('<p>Intro</p>') && !(await s.canvas.$('h2')), 3000);
    ok('…Ctrl+Z lo deshace', !!back, JSON.stringify(await code()));

    // Formato rechazado (un p sin </p>): el código no cambia y la lista vuelve a Párrafo.
    await pick('p.abierto');
    const before = await code();
    await s.panel.locator('#props select[data-format]').selectOption('h2');
    const refused = await until(async () => /<\/p>/.test(await s.toolbar.textContent('#status')), 3000);
    await sleep(300);
    const shown = await s.panel.$eval('#props select[data-format]', (f) => f.value);
    ok('Formato sobre un p sin </p>: avisa, no cambia el código y la lista vuelve a «Párrafo»', !!refused && (await code()) === before && shown === 'p',
      JSON.stringify([await s.toolbar.textContent('#status'), shown]));

    // «+ Fila» con una celda seleccionada: una fila vacía con las mismas columnas y su sangría.
    // La celda está plegada en el árbol: se elige en el lienzo.
    await s.canvas.click('td');
    await until(async () => (await currentCrumb(s)) === 'td' && (await s.panel.$('#props .add-row')), 3000);
    await s.panel.locator('#props .add-row').click();
    const row = await until(async () => (await code()).includes('  <tr><td>a</td><td>b</td></tr>\n  <tr><td></td><td></td></tr>\n</table>'), 3000);
    ok('«+ Fila»: añade tras la fila una vacía con sus dos columnas y su sangría', !!row, JSON.stringify(await code()));
    ok('…y la fila nueva queda seleccionada', await until(async () => (await currentCrumb(s)) === 'tr', 3000), await currentCrumb(s));
    await s.canvas.click('p');
    await s.canvas.keyboard.press('Control+Z');
    const one = await until(async () => !(await code()).includes('<tr><td></td>'), 3000);
    ok('…Ctrl+Z la quita', !!one, JSON.stringify(await code()));
  } finally { await close(s); }
}

// Insertar una pieza según dónde se esté: en el cursor de la vista de código (la pestaña activa)
// o en el lienzo (bloque, envolviendo la selección o en el <head>). Las piezas se piden por
// mensaje, como lo hará el panel Insertar.
async function scenarioInsert(root) {
  console.log('\n● Insertar piezas (insertar.html)');
  const file = path.join(root, 'insertar.html');
  const sheet = path.join(root, 'css', 'insertar.css');
  fs.mkdirSync(path.dirname(sheet), { recursive: true });
  fs.writeFileSync(sheet, 'body {\n  margin: 0;\n}\n');
  fs.writeFileSync(file, '<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>Insertar</title>\n'
    + '<link rel="stylesheet" href="css/insertar.css">\n</head>\n<body>\n<p class="intro">Hola</p>\n</body>\n</html>\n');
  const s = await launch(APP, file, root);
  const post = (msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
  const piece = (id) => post({ type: 'InsertPiece', id, today: '2026-12-09' });
  const status = () => s.toolbar.textContent('#status');
  const FOOTER = 'footer {\n  position: fixed;\n  left: 0;\n  bottom: 0;\n  width: 100%;\n}';
  try {
    await until(() => s.canvas.$('p.intro'));

    // 1. En la hoja de estilo, con el cursor al final: el fragmento va ahí y la pestaña queda sin guardar.
    await post({ type: 'OpenCss', path: 'css/insertar.css' });
    await until(async () => (await codeText(s)).startsWith('body {'), 4000);
    await s.code.focus('#src');
    await s.code.evaluate(() => { const ta = document.getElementById('src'); ta.setSelectionRange(ta.value.length, ta.value.length); });
    await piece('snip_css.fixed_footer');
    const inSheet = await until(async () => (await codeText(s)).endsWith(FOOTER)
      && (await codeTabs(s)).some((x) => x.includes('insertar.css') && x.includes('●')), 4000);
    ok('Insertar en el código: el fragmento va al cursor de la hoja activa y la deja sin guardar', !!inSheet,
      JSON.stringify([(await codeText(s)).slice(-60), await codeTabs(s)]));
    await s.code.keyboard.press('Control+Z');
    ok('…y un Ctrl+Z en el código lo quita', await until(async () => !(await codeText(s)).includes('footer {'), 3000),
      JSON.stringify((await codeText(s)).slice(-60)));

    // 2. En el documento, con «Hola» seleccionado: el enlace lo envuelve y el cursor queda en href.
    await showDocTab(s);
    await until(async () => (await codeText(s)).includes('<p class="intro">Hola</p>'), 4000);
    await s.code.focus('#src');
    await codeSelect(s, 'Hola');
    await piece('html.hyperlink');
    const linked = await until(async () => (await codeText(s)).includes('<p class="intro"><a href="">Hola</a></p>'), 4000);
    const caret = await s.code.$eval('#src', (t) => [t.selectionStart, t.selectionEnd, t.value.indexOf('<a href="') + 9]);
    ok('…con texto seleccionado, el enlace lo envuelve y el cursor queda dentro de href',
      !!linked && caret[0] === caret[2] && caret[1] === caret[2], JSON.stringify([await codeText(s), caret]));

    // 3. En el lienzo, con el párrafo seleccionado: la sección lo envuelve, y un Ctrl+Z lo deshace.
    await s.canvas.click('p.intro');
    await sleep(300);
    await piece('html.section');
    const wrapped = await until(() => s.canvas.$('section > p.intro'), 4000);
    ok('Insertar en el lienzo: una pieza que envuelve rodea el elemento seleccionado', !!wrapped
      && (await until(async () => /<section><p class="intro">[\s\S]*<\/p><\/section>/.test(await codeText(s)), 3000)),
    JSON.stringify(await codeText(s)));
    await s.canvas.click('p.intro');
    await s.canvas.keyboard.press('Control+Z');
    const unwrapped = await until(async () => !(await s.canvas.$('section')) && (await s.canvas.$('body > p.intro')), 4000);
    ok('…y un solo Ctrl+Z lo deshace', !!unwrapped, JSON.stringify(await codeText(s)));

    // 4. Una pieza del <head> va al <head> aunque la selección esté en el cuerpo.
    await s.canvas.click('p.intro');
    await sleep(300);
    await piece('html.keywords');
    const head = await until(async () => {
      const t = await codeText(s);
      const at = t.indexOf('<meta name="keywords" content="">');
      return at >= 0 && at < t.indexOf('</head>');
    }, 4000);
    ok('…las palabras clave van al <head> con la selección en el cuerpo', !!head, JSON.stringify(await codeText(s)));

    // 5. Una pieza de código no cambia nada en el lienzo y lo dice.
    const before = await codeText(s);
    await piece('php.echo');
    const warned = await until(async () => /vista de código/.test(await status()), 3000);
    await sleep(300);
    ok('…una pieza de PHP no cambia nada en el lienzo y avisa', !!warned && (await codeText(s)) === before && !(await codeText(s)).includes('<?php'),
      JSON.stringify(await status()));

    // 6. El panel Insertar: el selector de categoría cambia la rejilla.
    const cat = (c) => s.panel.selectOption('#insert-cat', c);
    const pieceBtn = (id) => `#insert-pieces button.pname[data-id="${id}"]`;
    await until(() => s.panel.$('#insert-cat option[value="form"]'), 4000);
    await cat('form');
    const email = await until(() => s.panel.$(pieceBtn('form.email')), 3000);
    ok('Panel Insertar: la categoría Formulario muestra el campo de correo',
      !!email && /correo/i.test(await email.textContent()), email ? await email.textContent() : 'sin botón');
    // 7. Con el foco en el lienzo, las piezas de código están desactivadas.
    await s.canvas.click('p.intro');
    await cat('php');
    const echoOff = await until(() => s.panel.$eval(pieceBtn('php.echo'), (b) => b.disabled), 3000);
    ok('…con el foco en el lienzo, php.echo está desactivado', !!echoOff);
    // 8. Estrellas: form.email (Formulario) y la etiqueta p (Comunes); se guardan en config.json.
    await cat('form');
    await s.panel.click('#insert-pieces .star[data-id="form.email"]');
    await cat('common');
    await s.panel.click('#insert .star[data-id="tag.p"]');
    const pressed = await until(() => s.panel.$eval('#insert .star[data-id="tag.p"]', (b) => b.getAttribute('aria-pressed') === 'true'), 3000);
    await cat('favorites');
    const config = path.join(APP_DIR, 'data', 'config.json');
    const saved = await until(() => {
      const c = JSON.parse(fs.readFileSync(config, 'utf8'));
      return c.insert_category === 'favorites' && (c.favorites || []).join() === 'form.email,tag.p' && c;
    }, 3000);
    ok('…las estrellas quedan marcadas y se guardan con la categoría en config.json', !!pressed && !!saved,
      fs.existsSync(config) ? fs.readFileSync(config, 'utf8') : 'sin config.json');
    // 8b. Con el teclado, el foco sobrevive al redibujo: la estrella pulsada (o su vecina si la
    // pieza desaparece de Favoritos) sigue con el foco. La marca `old` distingue el nodo de antes.
    const focused = () => s.panel.evaluate(() => {
      const a = document.activeElement;
      return a && !a.dataset.old && a.closest('#insert-pieces') ? a.className + ' ' + a.dataset.id + ' ' + a.getAttribute('aria-pressed') : '';
    });
    const pressStar = async (id) => {
      const sel = `#insert-pieces .star[data-id="${id}"]`;
      await s.panel.$eval(sel, (b) => { b.dataset.old = '1'; });
      await s.panel.focus(sel);
      await s.panel.keyboard.press('Space');
    };
    await cat('form');
    await pressStar('form.text');
    const kept = await until(async () => (await focused()) === 'star form.text true', 3000);
    ok('Teclado: marcar una estrella en Formulario deja el foco en esa estrella', !!kept, await focused());
    await cat('favorites');
    await pressStar('form.text');
    const moved = await until(async () => (await focused()) === 'star tag.p true', 3000);
    ok('…y desmarcar la última de Favoritos lleva el foco a la estrella anterior', !!moved, await focused());
  } finally { await close(s); }

  // 9. Tras reiniciar: la categoría elegida se recuerda y Favoritos muestra las dos.
  const r = await launch(APP, file, root);
  try {
    await until(() => r.canvas.$('p.intro'));
    const shown = await until(async () => (await r.panel.$eval('#insert-cat', (x) => x.value)) === 'favorites'
      && (await r.panel.$('#insert-pieces button.pname[data-id="form.email"]'))
      && (await r.panel.$('#insert-pieces button:not(.star)[data-id="tag.p"]')), 5000);
    ok('Tras reiniciar: se recuerda la categoría Favoritos y muestra las dos piezas', !!shown,
      await r.panel.$eval('#sec-insert', (x) => x.innerText.replace(/\s+/g, ' ')));
    // 10. Desde Favoritos, con el foco en el código: el control va al cursor.
    await r.code.focus('#src');
    await codeCaret(r, '</body>');
    await sleep(200);
    await r.panel.click('#insert-pieces button.pname[data-id="form.email"]');
    const inCode = await until(async () => (await codeText(r)).includes('<input type="email" name="email" id="email">'), 4000);
    ok('…y pulsar el correo desde Favoritos con el foco en el código lo inserta', !!inCode, JSON.stringify(await codeText(r)));
  } finally { await close(r); }

  // 11. En una plantilla, Plantillas → Región editable pide el nombre en el panel y crea la región.
  const t = await launch(APP, path.join(root, 'Templates', 'base.dwt'), root);
  try {
    await until(() => t.canvas.$('footer'));
    await t.panel.selectOption('#insert-cat', 'templates');
    const region = '#insert-pieces button.pname[data-id="templates.editable"]';
    const offFirst = await until(() => t.panel.$eval(region, (b) => b.disabled), 3000);
    await t.canvas.click('footer');
    const on = await until(() => t.panel.$eval(region, (b) => !b.disabled), 3000);
    ok('Región editable: desactivada sin selección y activa con un elemento seleccionado de la plantilla', !!offFirst && !!on);
    await t.panel.click(region);
    const input = await until(() => t.panel.$('#insert-region input'), 3000);
    if (input) {
      await input.fill('pie');
      await input.press('Enter');
    }
    const made = await until(async () => /<!-- TemplateBeginEditable name="pie" --><footer>Pie común<\/footer><!-- TemplateEndEditable -->/.test(await codeText(t)), 4000);
    ok('…pide el nombre en el panel y crea la región alrededor del elemento', !!made, JSON.stringify(await codeText(t)));
  } finally { await close(t); }

  // 12-17. El menú Snippets: carpetas como submenús, filtro, vista previa y fragmentos propios
  // (nuevo, insertar envolviendo, editar y borrar), que se guardan en data/snippets.json de la
  // copia portable (nunca en los del usuario).
  const m = await launch(APP, file, root);
  const store = path.join(APP_DIR, 'data', 'snippets.json');
  const stored = () => (fs.existsSync(store) ? JSON.parse(fs.readFileSync(store, 'utf8')) : null);
  const openSnippets = async () => {
    await sleep(500);   // un menú recién cerrado no se reabre con el mismo botón antes de 400 ms
    await openMenu(m, 'snippets');
    await m.popup.waitForSelector('#m-snippets:not([hidden])');
  };
  const entry = (name) => m.popup.$(`#snip-list .item.sub:has(.grow:text-is("${name}"))`);
  const shown = (sel) => m.popup.$eval(sel, (n) => !!n.offsetParent).catch(() => false);
  const focusedKey = () => m.popup.evaluate(() => {
    const a = document.activeElement;
    return a === document.body ? 'body' : (a.dataset.key || a.id || a.className);
  });
  try {
    await until(() => m.canvas.$('p.intro'));
    await m.canvas.click('p.intro');
    await sleep(300);
    await openSnippets();
    // 12. «Efectos CSS» es un submenú; al pasar por él se abre con la sombra dentro.
    const effects = await until(() => entry('Efectos CSS'), 3000);
    if (effects) await effects.hover();
    const sub = effects && await effects.getAttribute('data-sub');
    const opened = sub && await until(() => shown(`#sub-${sub} .item[data-key="snip_effects.box_shadow"]`), 3000);
    ok('Fragmentos: «Efectos CSS» es un submenú con sus fragmentos', !!opened && (await effects.getAttribute('aria-haspopup')) === 'menu');
    // 13. El filtro aplana la lista; la sombra (de código) está desactivada en el lienzo y su
    // vista previa enseña el código.
    await m.popup.fill('#snip-filter', 'sombra');
    const hits = await until(async () => {
      const names = await m.popup.$$eval('.snipresults .item .grow', (ns) => ns.map((n) => n.textContent));
      return names.includes('Sombra paralela') && names;
    }, 3000);
    ok('…escribir «sombra» en el filtro deja «Sombra paralela» y quita lo que no coincide',
      !!hits && !hits.includes('Esquinas redondeadas') && !(await m.popup.$('#snip-list > .item.sub')), JSON.stringify(hits));
    const shadow = '.snipresults .item[data-key="snip_effects.box_shadow"]';
    await m.popup.hover(shadow);
    const previewed = await until(async () => (await m.popup.textContent('#snip-preview pre')).includes('box-shadow'), 3000);
    const off = await m.popup.$eval(shadow, (b) => b.getAttribute('aria-disabled') === 'true' && b.classList.contains('disabled'));
    ok('…al pasar por ella la vista previa muestra box-shadow, y con el foco en el lienzo está desactivada', !!previewed && off,
      await m.popup.textContent('#snip-preview'));
    // 14. Nuevo fragmento: se abre con el HTML del elemento seleccionado en el lienzo.
    await m.popup.click('#snip-new');
    const form = await until(() => m.popup.$('#snipedit'), 3000);
    const draft = form ? await m.popup.$eval('#se-before', (x) => x.value) : '';
    ok('Nuevo fragmento: el editor se abre con el HTML del elemento seleccionado', draft === '<p class="intro">Hola</p>', JSON.stringify(draft));
    await m.popup.fill('#se-name', 'Aviso');
    await m.popup.fill('#se-folder', 'Propios');
    await m.popup.check('#se-kind-wrap');
    await m.popup.fill('#se-before', '<strong>');
    await m.popup.fill('#se-after', '</strong>');
    await m.popup.click('#se-save');
    const saved = await until(() => {
      const list = stored();
      return list && list.length === 1 && list[0].name === 'Aviso' && list[0].folder === 'Propios'
        && list[0].html === '<strong>' && list[0].after === '</strong>';
    }, 4000);
    const inFolder = await until(() => entry('Propios'), 3000);
    ok('…guardado con nombre «Aviso», carpeta «Propios» y tipo Envolver: aparece en su carpeta y en snippets.json',
      !!saved && !!inFolder && !(await m.popup.$('#snipedit')), JSON.stringify(stored()));
    ok('…y el foco queda en el fragmento guardado, no en la página', (await until(async () => (await focusedKey()) === 'user:0', 2000)) === true,
      await focusedKey());
    await m.popup.keyboard.press('Escape');
    await sleep(300);

    // 15. Con «Hola» seleccionado en el código, insertarlo lo envuelve.
    await m.code.focus('#src');
    await codeSelect(m, 'Hola');
    await sleep(300);
    await openSnippets();
    await (await until(() => entry('Propios'), 3000)).hover();
    await m.popup.click('.item[data-key="user:0"]');
    const wrappedCode = await until(async () => (await codeText(m)).includes('<p class="intro"><strong>Hola</strong></p>'), 4000);
    ok('…insertarlo con «Hola» seleccionado en el código da <strong>Hola</strong>', !!wrappedCode, JSON.stringify(await codeText(m)));

    // 16. Editarlo a la carpeta «Otra» lo cambia de carpeta.
    await openSnippets();
    await (await until(() => entry('Propios'), 3000)).hover();
    await m.popup.click('.snip:has(.item[data-key="user:0"]) .edit');
    const editing = await until(async () => (await m.popup.$('#snipedit')) && (await m.popup.$eval('#se-name', (x) => x.value)) === 'Aviso'
      && (await m.popup.$eval('#se-kind-wrap', (x) => x.checked)), 3000);
    await m.popup.fill('#se-folder', 'Otra');
    await m.popup.click('#se-save');
    const moved = await until(async () => {
      const list = stored();
      return list && list.length === 1 && list[0].folder === 'Otra' && (await entry('Otra')) && !(await entry('Propios'));
    }, 4000);
    ok('Editar: el editor trae el fragmento entero y cambiarlo a la carpeta «Otra» lo mueve', !!editing && !!moved, JSON.stringify(stored()));

    // 17. Borrarlo pide dos pulsaciones; tras borrar, el foco sigue en el menú.
    await (await entry('Otra')).hover();
    const del = '.snip:has(.item[data-key="user:0"]) .del';
    await m.popup.click(del);
    await sleep(300);
    const armed = (stored() || []).length === 1 && await m.popup.$eval(del, (b) => b.classList.contains('armed'));
    await m.popup.click(del);
    const gone = await until(async () => (stored() || [1]).length === 0 && !(await m.popup.$('.item[data-key="user:0"]')) && !(await entry('Otra')), 4000);
    const after = await focusedKey();
    ok('Borrar: la primera pulsación solo pide confirmar; la segunda lo quita del menú y de snippets.json, y el foco no cae a la página',
      !!armed && !!gone && after !== 'body', JSON.stringify([stored(), after]));

    // 18. En el editor, Ctrl+S guarda el fragmento (no el documento ni cierra el menú).
    await m.popup.click('#snip-new');
    await until(() => m.popup.$('#snipedit'), 3000);
    await m.popup.fill('#se-name', 'Atajo');
    await m.popup.fill('#se-before', '<em>atajo</em>');
    await m.popup.keyboard.press('Control+s');
    const viaKey = await until(() => {
      const list = stored();
      return list && list.length === 1 && list[0].name === 'Atajo' && list[0].html === '<em>atajo</em>';
    }, 4000);
    const stillOpen = await m.popup.$eval('#m-snippets', (n) => !n.hidden);
    ok('Editor: Ctrl+S guarda el fragmento en snippets.json y el menú sigue abierto',
      !!viaKey && stillOpen && !(await m.popup.$('#snipedit')), JSON.stringify([stored(), stillOpen]));

    // 19. Un clic fuera cierra el menú pero no tira lo escrito: al volver, el editor sigue igual.
    await m.popup.click('#snip-new');
    await until(() => m.popup.$('#snipedit'), 3000);
    await m.popup.fill('#se-name', 'Borrador');
    await m.popup.fill('#se-desc', 'A medias');
    await m.popup.fill('#se-folder', 'Notas');
    await m.popup.fill('#se-before', '<mark>');
    await m.popup.check('#se-kind-wrap');
    await m.popup.fill('#se-after', '</mark>');
    await m.canvas.click('p.intro');
    const shut = await until(() => m.popup.$eval('#m-snippets', (n) => n.hidden), 3000);
    await openSnippets();
    const kept = await until(async () => (await m.popup.$('#snipedit')) && await m.popup.evaluate(() => {
      const v = (id) => document.getElementById(id).value;
      return v('se-name') === 'Borrador' && v('se-desc') === 'A medias' && v('se-folder') === 'Notas'
        && v('se-before') === '<mark>' && v('se-after') === '</mark>' && document.getElementById('se-kind-wrap').checked
        && document.getElementById('snipedit').contains(document.activeElement);
    }), 3000);
    ok('…un clic fuera cierra el menú y, al reabrirlo, el editor vuelve con lo escrito y el foco dentro', !!shut && !!kept,
      await m.popup.evaluate(() => (document.getElementById('snipedit') ? 'editor: ' + document.getElementById('se-name').value : 'sin editor')));
    // Cancelar sí lo descarta: al reabrir, la lista.
    if (await m.popup.$('#se-cancel')) await m.popup.click('#se-cancel');
    await m.popup.keyboard.press('Escape');
    await until(() => m.popup.$eval('#m-snippets', (n) => n.hidden), 3000);
    await openSnippets();
    await sleep(300);
    ok('…y Cancelar lo descarta: al reabrir se ve la lista', !(await m.popup.$('#snipedit')) && (stored() || []).length === 1,
      JSON.stringify(stored()));
  } finally { await close(m); }
}

// El panel DOM: filas del árbol (`role="treeitem"`), su menú contextual (#ctx) y el arrastre.
// Una fila se busca por su etiqueta («p.uno», «ul#b»…) y, si se repite, por su orden.
const domRow = (s, label, nth = 0) => s.panel.locator(`#dom .n[data-index]:has(> .lbl:text-is("${label}"))`).nth(nth);
const domLabels = (s) => s.panel.$$eval('#dom .n', (ns) => ns.map((n) => n.querySelector('.lbl').textContent));
const domSelected = (s) => s.panel.$$eval('#dom .n[aria-selected="true"] .lbl', (ns) => ns.map((n) => n.textContent).join(','));
const currentCrumb = (s) => s.panel.$eval('#path .crumb.cur', (b) => b.textContent).catch(() => '');
// Abre el menú del árbol con clic derecho en la fila.
const domMenu = async (s, label, nth = 0) => {
  await domRow(s, label, nth).locator('.lbl').click({ button: 'right' });
  return s.panel.waitForSelector('#ctx:not([hidden])', { timeout: 3000 }).catch(() => null);
};
const domAction = async (s, label, nth, action) => {
  await domMenu(s, label, nth);
  await s.panel.click(`#ctx button[data-menu="dom"][data-action="${action}"]`);
};
// Cierra el menú y espera a que lo esté: quien enfoca otra fila enseguida no compite con el cierre.
const closeCtx = async (s) => {
  await s.panel.evaluate(() => document.body.dispatchEvent(new MouseEvent('mousedown', { bubbles: true })));
  await s.panel.waitForSelector('#ctx[hidden]', { state: 'attached', timeout: 3000 });
};
const histLabels = (s) => s.panel.$$eval('#history .h', (hs) => hs.map((h) => h.textContent));
// El paso actual (`aria-current="step"`) y cuáles van atenuados como rehacer.
const histMarks = (s) => s.panel.$$eval('#history .h', (hs) => hs.map((h) => (h.getAttribute('aria-current') === 'step' ? 'actual' : h.classList.contains('redo') ? 'rehacer' : 'hecho')));

async function scenarioDomTree(root) {
  console.log('\n● Panel DOM (arbol.html)');
  const file = path.join(root, 'arbol.html');
  fs.writeFileSync(file, '<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>Árbol</title>\n</head>\n<body>\n'
    + '<h1>Árbol</h1>\n<p class="uno">Primero</p>\n<p class="dos">Segundo</p>\n</body>\n</html>\n');
  let s = await launch(APP, file, root);
  const status = () => s.toolbar.textContent('#status');
  try {
    await until(() => s.canvas.$('p.dos'));
    const labels = await until(async () => { const l = await domLabels(s); return l.includes('p.uno') && l; }, 5000);
    const levels = await s.panel.$$eval('#dom .n[role="treeitem"]', (ns) => ns.slice(0, 2).map((n) => n.querySelector('.lbl').textContent + ':' + n.getAttribute('aria-level')));
    const textRow = await s.panel.$eval('#dom .n.txt', (n) => [n.getAttribute('role'), n.textContent, getComputedStyle(n).color !== getComputedStyle(document.querySelector('#dom .n[role="treeitem"]')).color]).catch(() => null);
    ok('DOM: el árbol muestra html, head, body y los elementos de la página', !!labels && labels[0] === 'html' && labels.includes('head') && labels.includes('body')
      && labels.includes('h1') && levels.join() === 'html:1,head:2', JSON.stringify([labels, levels]));
    ok('…las líneas de texto van atenuadas y no son filas que se elijan', !!textRow && textRow[0] === 'none' && textRow[1] === '“Árbol”' && textRow[2], JSON.stringify(textRow));

    // Clic en una fila: selecciona el elemento, como en el lienzo.
    await domRow(s, 'p.uno').locator('.lbl').click();
    const picked = await until(async () => (await currentCrumb(s)) === 'p.uno' && (await domSelected(s)) === 'p.uno', 3000);
    ok('…clic en p.uno: Propiedades muestra el p y la fila queda seleccionada', !!picked, JSON.stringify([await currentCrumb(s), await domSelected(s)]));

    // Duplicar.
    await domAction(s, 'p.uno', 0, 'duplicate');
    const twice = await until(async () => (await s.canvas.$$('p.uno')).length === 2 && /Duplicado: p/.test(await status()), 3000);
    ok('Menú del árbol: Duplicar deja dos p.uno en el lienzo y avisa «Duplicado»', !!twice,
      JSON.stringify([(await s.canvas.$$('p.uno')).length, await status()]));
    ok('…y la copia aparece en el árbol', await until(async () => (await domLabels(s)).filter((l) => l === 'p.uno').length === 2, 3000));

    // Envolver con <div> y quitar la etiqueta: vuelve el código de antes.
    const before = await codeText(s);
    await domAction(s, 'p.dos', 0, 'wrap');
    const wrapped = await until(async () => (await codeText(s)).includes('<div><p class="dos">'), 3000);
    ok('Envolver con <div>: el código contiene <div><p class="dos">', !!wrapped, JSON.stringify(await codeText(s)));
    ok('…y el div queda seleccionado', await until(async () => (await domSelected(s)) === 'div', 3000), await domSelected(s));
    await domAction(s, 'div', 0, 'unwrap');
    const restored = await until(async () => (await codeText(s)) === before, 3000);
    ok('Quitar etiqueta sobre ese div: vuelve el texto de antes', !!restored, JSON.stringify(await codeText(s)));

    // Eliminar.
    await domAction(s, 'p.dos', 0, 'delete');
    ok('Eliminar: p.dos desaparece del lienzo y del árbol', await until(async () => !(await s.canvas.$('p.dos')) && !(await domLabels(s)).includes('p.dos'), 3000));

    // html y body no se duplican, envuelven ni eliminan.
    const states = async (label) => {
      await domMenu(s, label);
      const st = await s.panel.$$eval('#ctx button[data-menu="dom"]', (bs) => bs.map((b) => b.dataset.action + (b.disabled ? ':no' : ':sí')).join(' '));
      aria = await s.panel.$$eval('#ctx button[data-menu="dom"]', (bs) => bs.every((b) => (b.getAttribute('aria-disabled') === 'true') === b.disabled));
      await closeCtx(s);
      return st;
    };
    let aria = false;
    const body = await states('body');
    ok('…y las desactivadas llevan aria-disabled="true" (las activas no)', aria);
    ok('body: Eliminar, Duplicar, Envolver y Quitar etiqueta desactivados; Seleccionar no', body === 'select:sí duplicate:no wrap:no unwrap:no delete:no', body);
    const h1 = await states('h1');
    ok('…en h1 están todas activas', h1 === 'select:sí duplicate:sí wrap:sí unwrap:sí delete:sí', h1);

    // Con el teclado: Mayús+F10 abre el menú con el foco en la primera orden; Esc lo cierra y vuelve a la fila.
    await domRow(s, 'h1').focus();
    await s.panel.keyboard.press('Shift+F10');
    const kbd = await until(() => s.panel.evaluate(() => !document.getElementById('ctx').hidden && document.activeElement.dataset.action), 2000);
    await s.panel.keyboard.press('Escape');
    const back = await until(() => s.panel.evaluate(() => document.getElementById('ctx').hidden
      && document.activeElement.closest('#dom .n') && document.activeElement.querySelector('.lbl').textContent), 2000);
    ok('Mayús+F10 abre el menú con el foco en Seleccionar; Esc lo cierra y devuelve el foco a la fila', kbd === 'select' && back === 'h1',
      JSON.stringify([kbd, back]));

    // El título es único y solo va en el <head>: ni se duplica ni se envuelve con un <div>.
    const title = await states('title');
    ok('…en title, Duplicar, Envolver y Quitar etiqueta desactivados; Eliminar no', title === 'select:sí duplicate:no wrap:no unwrap:no delete:sí', title);

    // Inicio y Fin: la primera y la última fila de elemento visible.
    const focused = () => s.panel.evaluate(() => document.activeElement.closest('#dom .n') && document.activeElement.querySelector('.lbl').textContent);
    const lastRow = await s.panel.$$eval('#dom .n[data-index]', (ns) => ns[ns.length - 1].querySelector('.lbl').textContent);
    await domRow(s, 'h1').focus();
    await s.panel.keyboard.press('End');
    const atEnd = await until(async () => (await focused()) === lastRow && lastRow, 2000);
    await s.panel.keyboard.press('Home');
    const atHome = await until(async () => (await focused()) === 'html' && 'html', 2000);
    ok('Árbol: Fin va a la última fila visible e Inicio a la primera', !!atEnd && !!atHome, JSON.stringify([atEnd, atHome, lastRow]));

    // Una línea de texto no abre el menú del navegador (el evento se cancela).
    const prevented = await s.panel.evaluate(() => {
      const ev = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
      document.querySelector('#dom .n.txt .lbl').dispatchEvent(ev);
      return ev.defaultPrevented;
    });
    ok('…clic derecho sobre una línea de texto: se cancela el menú del navegador', prevented);
  } finally { await close(s); }

  // Un árbol más alto que #dom (320 px): seleccionar en el lienzo el último elemento desplaza
  // solo el árbol, no el panel.
  const tall = path.join(root, 'largo.html');
  // Todos los p con una clase: el primero y el último ocupan lo mismo en Propiedades, así que
  // cambiar de uno a otro no mueve nada por encima del árbol.
  const many = Array.from({ length: 120 }, (_, i) => `<p class="${i ? 'l' : 'ini'}">Línea ${i + 1}</p>`).join('\n');
  fs.writeFileSync(tall, `<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>Largo</title>\n</head>\n<body>\n${many}\n<p class="fin">Fin</p>\n</body>\n</html>\n`);
  s = await launch(APP, tall, root);
  try {
    await until(() => s.canvas.$('p.fin'));
    await until(async () => (await domLabels(s)).includes('p.fin'), 5000);
    const scrolls = () => s.panel.evaluate(() => {
      const d = document.getElementById('dom'), m = document.querySelector('main');
      const row = d.querySelector('.n[aria-selected="true"]');
      const box = d.getBoundingClientRect();
      const inView = row ? row.getBoundingClientRect().bottom <= box.bottom + 1 && row.getBoundingClientRect().top >= box.top - 1 : false;
      return { dom: d.scrollTop, main: m.scrollTop, height: d.clientHeight, inView,
        domBottom: Math.round(box.bottom), mainTop: Math.round(m.getBoundingClientRect().top),
        files: Math.round(document.querySelector('section[data-sec="files"]').getBoundingClientRect().top) };
    });
    await s.canvas.click('p.ini');
    await until(async () => (await domSelected(s)) === 'p.ini', 3000);
    // `main` tiene que desbordar, y se deja con el árbol entero por encima de lo que se ve: si
    // revelar la fila arrastrara el panel, se notaría.
    const room = await s.panel.evaluate(() => {
      const m = document.querySelector('main'), d = document.getElementById('dom');
      const below = d.getBoundingClientRect().bottom - m.getBoundingClientRect().top + m.scrollTop;
      m.scrollTop = Math.min(m.scrollHeight - m.clientHeight, Math.ceil(below) + 10);
      return { scroll: m.scrollHeight, client: m.clientHeight, top: m.scrollTop };
    });
    const first = await scrolls();
    ok('Árbol largo: el panel desborda y queda desplazado con el árbol fuera de la vista', room.scroll > room.client && room.top > 0
      && first.domBottom <= first.mainTop && first.dom === 0, JSON.stringify([room, first]));
    await s.canvas.click('p.fin');
    const moved = await until(async () => (await domSelected(s)) === 'p.fin' && (await currentCrumb(s)) === 'p.fin' && (await scrolls()).dom > 0, 4000);
    const after = await scrolls();
    ok('Árbol largo: al elegir el último p en el lienzo, #dom se desplaza hasta su fila',
      !!moved && after.inView && after.height <= 320, JSON.stringify([first, after]));
    ok('…y el panel (main) no se mueve: mismo scrollTop y lo que se ve sigue en su sitio',
      after.main === first.main && after.files === first.files && after.domBottom <= after.mainTop, JSON.stringify([first, after]));
  } finally { await close(s); }

  // En una página de plantilla, una orden sobre lo fijado se rechaza y el árbol no cambia.
  s = await launch(APP, path.join(root, 'index.html'), root);
  try {
    await until(() => s.canvas.$('footer'));
    const tree = await until(async () => { const l = await domLabels(s); return l.includes('footer') && l; }, 5000);
    await domAction(s, 'footer', 0, 'delete');
    const refused = await until(async () => /fija la plantilla/.test(await s.toolbar.textContent('#status')), 3000);
    await sleep(400);
    const same = JSON.stringify(await domLabels(s)) === JSON.stringify(tree);
    ok('Plantilla: Eliminar sobre el pie avisa de la plantilla y el árbol queda igual', !!refused && same && !!(await s.canvas.$('footer')),
      JSON.stringify([await s.toolbar.textContent('#status'), await domLabels(s)]));
  } finally { await close(s); }
}

// Arrastrar en el árbol DOM con el ratón (Rust contesta con `dropState` mientras se arrastra).
async function scenarioDomDrag(root) {
  console.log('\n● Panel DOM: arrastrar (arrastre.html)');
  const file = path.join(root, 'arrastre.html');
  fs.writeFileSync(file, '<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>Arrastre</title>\n</head>\n<body>\n'
    + '<ul id="a"><li>Uno</li><li>Dos</li></ul>\n<ul id="b"><li>Tres</li></ul>\n<p id="c">Párrafo</p>\n</body>\n</html>\n');
  const s = await launch(APP, file, root);
  // Lleva la fila `from` sobre el centro de `to` («dentro»), espera la respuesta de Rust y suelta.
  // Se cuentan las respuestas de Rust (`dropState`) para esperar a la última en vez de dormir.
  // (`window.ipc` no se deja envolver, así que las preguntas no se cuentan: se espera a que las
  // respuestas dejen de llegar con la marca ya en la fila de destino.)
  await until(() => s.panel.evaluate(() => !!window.__panel), 5000);
  await s.panel.evaluate(() => {
    const real = window.__panel.dropState;
    window.__e2eDrops = 0;
    window.__panel.dropState = (r) => { window.__e2eDrops++; real(r); };
  });
  let seen = -1, still = 0;
  const answered = async () => {
    const n = await s.panel.evaluate(() => window.__e2eDrops);
    still = n > 0 && n === seen ? still + 1 : 0;
    seen = n;
    return still >= 3;   // tres lecturas seguidas (~300 ms) sin respuestas nuevas
  };
  const dragInside = async (from, to) => {
    await to.scrollIntoViewIfNeeded();
    const a = await from.boundingBox(), b = await to.boundingBox();
    await s.panel.mouse.move(a.x + a.width / 2, a.y + a.height / 2);
    await s.panel.mouse.down();
    await s.panel.mouse.move(a.x + a.width / 2, a.y + a.height / 2 + 4, { steps: 2 });
    await s.panel.mouse.move(b.x + b.width / 2, b.y + b.height / 2, { steps: 6 });
    // La marca ya en `to` y todas las preguntas contestadas: la última es la de `to`. Tras pasar
    // por filas prohibidas, el arrastre emulado no siempre manda `dragover` hasta otro
    // movimiento: se mueve un píxel a cada vuelta, sin salir del tercio central de la fila.
    seen = -1; still = 0;
    let nudge = 0;
    const settled = await until(async () => {
      nudge = 1 - nudge;
      await s.panel.mouse.move(b.x + b.width / 2 + nudge, b.y + b.height / 2);
      return (await to.evaluate((r) => r.classList.contains('drop-inside'))) && (await answered());
    }, 4000, 100);
    const mark = await to.evaluate((r) => ({ inside: r.classList.contains('drop-inside'), no: r.classList.contains('drop-no'), title: r.title }));
    mark.answered = !!settled;
    mark.replies = await s.panel.evaluate(() => window.__e2eDrops);
    await s.panel.mouse.up();
    return mark;
  };
  try {
    await until(() => s.canvas.$('#c'));
    await until(async () => (await domLabels(s)).includes('ul#b'), 5000);

    const into = await dragInside(domRow(s, 'li', 0), domRow(s, 'ul#b'));
    const movedCode = await until(async () => /<ul id="a"><li>Dos<\/li><\/ul>\s*<ul id="b"><li>Tres<\/li><li>Uno<\/li><\/ul>/.test(await codeText(s)), 4000);
    ok('Arrastrar el primer li dentro de ul#b: el código lo refleja', !!movedCode && into.answered && into.inside && !into.no,
      JSON.stringify([into, await codeText(s)]));
    ok('…y el árbol también', await until(() => s.panel.evaluate(() => {
      const rows = [...document.querySelectorAll('#dom .n .lbl')].map((n) => n.textContent);
      // Los li (nivel 3) empiezan cerrados: su texto no se ve.
      return rows.join(' ').includes('ul#a li ul#b li li p#c');
    }), 3000), JSON.stringify(await domLabels(s)));

    const before = await codeText(s);
    const bad = await dragInside(domRow(s, 'li', 0), domRow(s, 'p#c'));
    // Al soltar (`dragend`) se quitan las marcas; se pide el movimiento igual y Rust lo rechaza
    // con el motivo en la barra de estado.
    const cleared = await until(async () => !(await s.panel.$('#dom .n.drop-no, #dom .n.drop-inside')), 3000);
    const why = await until(async () => { const st = await s.toolbar.textContent('#status'); return /<li>/.test(st) && /vuelve a su sitio/.test(st) && st; }, 3000);
    await sleep(300);
    ok('Arrastrar un li dentro de un p: cursor prohibido (drop-no, con el motivo) y nada cambia',
      bad.answered && bad.inside && bad.no && /<li>/.test(bad.title) && (await codeText(s)) === before, JSON.stringify(bad));
    ok('…al soltar, la barra de estado explica el rechazo y el documento sigue igual', !!why && (await codeText(s)) === before,
      JSON.stringify([await s.toolbar.textContent('#status'), await codeText(s)]));
    ok('…al soltar, la fila no conserva la marca', !!cleared);
  } finally { await close(s); }
}

// El panel Historial: los pasos con nombre, saltar a cualquiera y lo que lo para.
async function scenarioHistory(root) {
  console.log('\n● Panel Historial (historial.html)');
  const file = path.join(root, 'historial.html');
  const sheet = path.join(root, 'css', 'hist.css');
  fs.mkdirSync(path.dirname(sheet), { recursive: true });
  const CSS = '.x {\n  color: #111111;\n}\n';
  fs.writeFileSync(sheet, CSS);
  fs.writeFileSync(file, '<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>Historial</title>\n'
    + '<link rel="stylesheet" href="css/hist.css">\n</head>\n<body>\n<h1 id="t">Título</h1>\n<p class="MsoNormal">Limpio</p>\n<p class="x">Texto</p>\n</body>\n</html>\n');
  let s = await launch(APP, file, root);
  const post = (msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
  const status = () => s.toolbar.textContent('#status');
  const color = () => s.canvas.$eval('p.x', (p) => getComputedStyle(p).color).catch(() => '');
  const sheetDirty = async () => (await codeTabs(s)).some((x) => x.includes('hist.css') && x.includes('●'));
  const goStep = async (i) => {
    await s.panel.click(`#history .h[data-done="${i}"]`);
    return until(async () => (await histMarks(s))[i] === 'actual', 4000);
  };
  const STEPS = ['● Documento abierto', 'Limpiar HTML', 'Cambiar color en css/hist.css', 'Escribir en el código'];
  try {
    await until(() => s.canvas.$('p.x'));
    const opened = await until(async () => { const t = await codeText(s); return t.includes('MsoNormal') && t; }, 4000);
    const start = await until(async () => { const h = await histLabels(s); return h.length === 1 && h; }, 3000);
    ok('Historial: al abrir, un solo paso «● Documento abierto», el actual', !!start && start[0] === STEPS[0]
      && (await histMarks(s)).join() === 'actual', JSON.stringify(start));

    // Tres cambios: Limpiar HTML (documento), una declaración de la hoja externa y escribir en el código.
    await post({ type: 'CleanHtml' });
    await until(async () => !(await codeText(s)).includes('MsoNormal'), 4000);
    await post({ type: 'SetFileDecl', path: 'css/hist.css', rule: 0, name: 'color', value: '#ff0000' });
    await until(async () => (await color()) === 'rgb(255, 0, 0)', 4000);
    await until(async () => (await codeText(s)).includes('<p>Limpio</p>'), 3000);
    await s.code.focus('#src');
    await codeCaret(s, 'Texto</p>', 'Texto'.length);
    await s.code.keyboard.type(' nuevo');
    await until(() => s.canvas.$('p.x >> text="Texto nuevo"'), 4000);
    const names = await until(async () => { const h = await histLabels(s); return h.length === 4 && h; }, 3000);
    ok('…tres cambios: la lista muestra sus nombres concretos', JSON.stringify(names) === JSON.stringify(STEPS), JSON.stringify(await histLabels(s)));
    ok('…el último es el actual y no hay nada que rehacer', (await histMarks(s)).join() === 'hecho,hecho,hecho,actual', (await histMarks(s)).join());

    // Clic en el paso 1 (Limpiar HTML): queda como actual y los dos de detrás, atenuados.
    const at1 = await goStep(1);
    ok('Clic en «Limpiar HTML»: ese paso queda actual y los siguientes como rehacer', !!at1
      && (await histMarks(s)).join() === 'hecho,actual,rehacer,rehacer', (await histMarks(s)).join());
    const code1 = await until(async () => { const t = await codeText(s); return !t.includes('Texto nuevo') && t; }, 3000);
    ok('…y el documento y la hoja quedan como tras ese paso', !!code1 && !code1.includes('MsoNormal')
      && (await until(async () => (await color()) === 'rgb(17, 17, 17)', 3000)), JSON.stringify([await color(), code1]));

    // Al principio: código y hoja como al abrir.
    const at0 = await goStep(0);
    const back0 = await until(async () => (await codeText(s)) === opened, 3000);
    ok('Clic en «Documento abierto»: el código vuelve al de abrir', !!at0 && !!back0, JSON.stringify(await codeText(s)));
    ok('…y la hoja también (color de antes, pestaña sin cambios)',
      !!(await until(async () => (await color()) === 'rgb(17, 17, 17)', 3000)) && !(await sheetDirty()),
      JSON.stringify([await color(), await codeTabs(s)]));
    ok('…todos los pasos quedan como rehacer', (await histMarks(s)).join() === 'actual,rehacer,rehacer,rehacer', (await histMarks(s)).join());

    // Al último: todo vuelve.
    const at3 = await goStep(3);
    const code3 = await until(async () => { const t = await codeText(s); return t.includes('Texto nuevo') && t; }, 3000);
    ok('Clic en el último: vuelven los tres cambios', !!at3 && !!code3 && !code3.includes('MsoNormal')
      && !!(await until(async () => (await color()) === 'rgb(255, 0, 0)', 3000)),
      JSON.stringify([await color(), code3]));
    ok('…y el aviso nombra el paso', /Historial: Escribir en el código/.test(await status()), await status());

    // Con un elemento seleccionado, saltar varios pasos del documento (una recarga) y volver: la
    // selección sigue en el mismo elemento y Propiedades lo muestra.
    await s.canvas.click('h1#t');
    await until(async () => (await domSelected(s)) === 'h1#t', 3000);
    // La selección ya era h1#t antes del salto: primero se espera a que el documento recargado
    // llegue (el código cambia) y solo entonces se mira la selección.
    const selected = async () => (await domSelected(s)) === 'h1#t' && (await currentCrumb(s)) === 'h1';
    await goStep(0);
    // El código y también el árbol del panel (que trae la selección en la misma actualización).
    const reloaded0 = await until(async () => (await codeText(s)) === opened && (await domLabels(s)).includes('p.MsoNormal'), 4000);
    const sel0 = reloaded0 && await until(selected, 3000);
    ok('Salto atrás con h1#t seleccionado: tras la recarga, la selección sigue en h1#t y Propiedades lo muestra', !!sel0,
      JSON.stringify([!!reloaded0, await domSelected(s), await currentCrumb(s)]));
    await goStep(3);
    const reloaded3 = await until(async () => (await codeText(s)).includes('Texto nuevo') && !(await domLabels(s)).includes('p.MsoNormal'), 4000);
    const sel3 = reloaded3 && await until(selected, 3000);
    ok('…y tras saltar adelante, también', !!sel3,
      JSON.stringify([!!reloaded3, await domSelected(s), await currentCrumb(s)]));

    // Editar la hoja a mano y saltar atrás: el paso de la hoja ya no coincide con su texto (no se
    // pisa lo escrito); el salto se para ahí y ese paso se descarta, con su aviso.
    await showFileTab(s, 'hist.css');
    await until(async () => (await codeText(s)).startsWith('.x {'), 4000);
    await s.code.focus('#src');
    await s.code.evaluate(() => { const ta = document.getElementById('src'); ta.setSelectionRange(ta.value.length, ta.value.length); });
    await s.code.keyboard.type('/* a mano */');
    await s.code.evaluate(() => document.getElementById('src').blur());   // envía lo escrito ya
    await until(sheetDirty, 3000);
    await sleep(300);
    await s.panel.click('#history .h[data-done="0"]');
    const stopped = await until(async () => /css\/hist\.css cambió después; ese paso ya no se puede deshacer/.test(await status()), 4000);
    ok('Editar la hoja a mano y saltar al principio: el salto se para con el aviso de la hoja', !!stopped, await status());
    ok('…en el paso de la hoja, que se descarta (deshecho solo «Escribir en el código»; lo escrito sigue)',
      (await histMarks(s)).join() === 'hecho,actual,rehacer' && !(await histLabels(s)).some((l) => /hist\.css/.test(l))
      && (await codeText(s)).includes('/* a mano */'), JSON.stringify([await histMarks(s), await histLabels(s), await codeText(s)]));

    // Con la sección plegada la lista no tiene tamaño y no se desplaza: llegan más pasos que no
    // caben, y al desplegar el paso actual queda a la vista.
    const toggle = 'section[data-sec="history"] .sec-toggle';
    await s.panel.click(toggle);
    await until(() => s.panel.evaluate(() => document.getElementById('sec-history').hidden), 2000);
    for (let i = 0; i < 16; i++) {
      await post({ type: 'SetFileDecl', path: 'css/hist.css', rule: 0, name: 'color', value: `#0000${(10 + i).toString(16)}` });
      await sleep(120);
    }
    await until(async () => (await histLabels(s)).length >= 18, 4000);
    await s.panel.click(toggle);
    const shown = await until(() => s.panel.evaluate(() => {
      const box = document.getElementById('history').getBoundingClientRect();
      const r = document.querySelector('#history .h[aria-current="step"]').getBoundingClientRect();
      return box.height > 0 && r.top >= box.top - 1 && r.bottom <= box.bottom + 1;
    }), 3000);
    ok('Historial plegado con más pasos de los que caben: al desplegar, el paso actual queda a la vista', !!shown,
      JSON.stringify(await s.panel.evaluate(() => [document.getElementById('history').scrollTop, document.getElementById('history').clientHeight, document.querySelectorAll('#history .h').length])));
  } finally { await close(s); }

  // Rendimiento: con ~2000 elementos y la sección DOM abierta, cada envío desde el código (lo
  // escrito llega a Rust al salir del cuadro) tarda menos de 1 s en verse en el árbol.
  const big = path.join(root, 'grande.html');
  const blocks = Array.from({ length: 400 }, (_, i) => `<div class="c"><h2>Bloque ${i}</h2><p>a <b>b</b> <i>c</i></p></div>`).join('\n');
  fs.writeFileSync(big, `<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>Grande</title>\n</head>\n<body>\n<p id="eco">E</p>\n${blocks}\n</body>\n</html>\n`);
  s = await launch(APP, big, root);
  try {
    await until(() => s.canvas.$('#eco'), 15000);
    const count = await s.canvas.$$eval('body *', (n) => n.length);
    await until(async () => (await domLabels(s)).includes('p#eco'), 10000);
    await until(async () => (await codeText(s)).includes('<p id="eco">E</p>'), 5000);
    const times = [];
    let typed = 'E';
    for (const ch of 'abcdefghijklmnopqrst') {
      await s.code.focus('#src');
      await s.code.evaluate(() => {
        const ta = document.getElementById('src');
        const at = ta.value.indexOf('</p>', ta.value.indexOf('id="eco"'));
        ta.setSelectionRange(at, at);
      });
      await s.code.keyboard.type(ch);
      typed += ch;
      const t0 = Date.now();
      await s.code.evaluate(() => document.getElementById('src').blur());
      const seen = await until(() => s.panel.$eval('#dom', (d, want) => d.textContent.includes(want), '“' + typed + '”'), 5000, 10);
      times.push(seen ? Date.now() - t0 : Infinity);
    }
    const sorted = [...times].sort((a, b) => a - b);
    const detail = `${count} elementos; máx ${sorted.at(-1)} ms, mediana ${sorted[10]} ms, mín ${sorted[0]} ms`;
    console.log('    medida: ' + detail + ' · ' + times.join(' '));
    ok('Rendimiento: con ~2000 elementos y el árbol abierto, cada uno de 20 envíos se ve en el árbol en menos de 1 s',
      count >= 2000 && sorted.at(-1) < 1000, detail);
  } finally { await close(s); }
}

// Fase 15: páginas de servidor (.aspx) y código de servidor (.cs). El código de servidor no se
// dibuja ni se ejecuta, y al guardar la página no se reescribe: solo cambia el texto editado.
async function scenarioServer(root) {
  console.log('\n● Páginas de servidor (Default.aspx, Noticias.aspx, App_Code/Util.cs)');
  const w = (rel, data) => { const p = path.join(root, rel); fs.mkdirSync(path.dirname(p), { recursive: true }); fs.writeFileSync(p, data); };
  // Con BOM y fines de línea de Windows: tienen que sobrevivir a guardar.
  const crlf = (text) => text.replace(/\n/g, '\r\n');
  const DEFAULT = crlf('<%@ Page Language="C#" AutoEventWireup="true" CodeFile="Default.aspx.cs" Inherits="_Default" %>\n'
    + '<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>Inicio</title>\n</head>\n<body>\n'
    + '<h1>Bienvenida</h1>\n<p>Hoy es <%= DateTime.Now.ToShortDateString() %></p>\n'
    + '<asp:Label ID="Mensaje" runat="server" Text="Hola desde el servidor" />\n'
    + '<img src="~/img/a.png" alt="logo">\n</body>\n</html>\n');
  const BOM = Buffer.from([0xef, 0xbb, 0xbf]);
  fs.writeFileSync(path.join(root, 'Default.aspx'), Buffer.concat([BOM, Buffer.from(DEFAULT, 'utf8')]));
  w('Noticias.aspx', '<%@ Page Language="C#" MasterPageFile="~/Site.master" %>\n'
    + '<asp:Content ID="Cabecera" ContentPlaceHolderID="head" runat="server">\n<h2>Aviso breve</h2>\n</asp:Content>\n'
    + '<asp:Content ID="Principal" ContentPlaceHolderID="main" runat="server">\n<h1>Titular del día</h1>\n<p>Primera noticia sin código</p>\n</asp:Content>\n');
  const UTIL = 'using System;\n\n// Utilidades del sitio\npublic static class Util\n{\n    public static string Saludo() { return "hola"; }\n}\n';
  w('App_Code/Util.cs', UTIL);

  const post = (s, msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
  const activeTab = (s) => s.toolbar.$eval('#tabs .tab.active', (t) => t.textContent).catch(() => '');
  const statusOf = (s) => s.toolbar.textContent('#status');
  // Espera a que la barra de estado contenga `part` (los avisos a veces se suman a otro con « · »).
  const said = (s, part, ms = 4000) => until(async () => (await statusOf(s)).includes(part), ms);
  const rowBtn = (rel) => '#files .f[data-path="' + rel + '"] .name';

  // --- Default.aspx ---
  let s = await launch(APP, path.join(root, 'Default.aspx'), root);
  try {
    await until(() => s.canvas.$('h1'), 10000);
    await until(async () => (await codeText(s)).includes('<h1>Bienvenida</h1>'), 5000);
    // 1. Archivos, y qué se dibuja.
    await until(() => s.panel.$(rowBtn('Default.aspx')), 5000);
    const row = await s.panel.$eval(rowBtn('Default.aspx'), (b) => [b.disabled, b.classList.contains('cur')]).catch(() => []);
    ok('Archivos: Default.aspx tiene la fila activa y es el documento actual', row[0] === false && row[1] === true, JSON.stringify(row));
    const shown = await s.canvas.evaluate(() => document.body.innerText);
    ok('El lienzo dibuja el marcado y ni una directiva, ni un bloque, ni un control de servidor',
      shown.includes('Bienvenida') && shown.includes('Hoy es') && !shown.includes('<%') && !shown.includes('Page Language') && !shown.includes('asp:')
      && !shown.includes('Hola desde el servidor'), JSON.stringify(shown));
    const loaded = await until(() => s.canvas.$eval('img', (i) => i.complete && i.naturalWidth > 0), 5000);
    ok('La imagen ~/img/a.png carga en el lienzo', !!loaded);

    // 2. Editar el <h1> y guardar: solo cambia ese texto, con su BOM y sus CRLF.
    await s.canvas.dblclick('h1');
    await until(() => s.canvas.$eval('h1', (h) => h.isContentEditable), 3000);
    await s.canvas.keyboard.press('Control+a');
    await s.canvas.keyboard.type('Hola mundo');
    await s.canvas.evaluate(() => document.activeElement.blur());
    await until(async () => (await codeText(s)).includes('<h1>Hola mundo</h1>'), 4000);
    await s.code.focus('#src');
    await s.code.keyboard.press('Control+S');
    const WANT = Buffer.concat([BOM, Buffer.from(DEFAULT.replace('<h1>Bienvenida</h1>', '<h1>Hola mundo</h1>'), 'utf8')]);
    const saved = await until(() => fs.readFileSync(path.join(root, 'Default.aspx')).equals(WANT), 5000);
    const disk = fs.readFileSync(path.join(root, 'Default.aspx'));
    ok('Editar el <h1> y guardar: el archivo es el original con solo ese texto cambiado (BOM y CRLF incluidos)', !!saved,
      JSON.stringify([disk.length, WANT.length, disk.slice(0, 3).toString('hex'), disk.toString('utf8').slice(0, 200)]));

    // 3. El párrafo con código no entra en edición.
    // Sin una pausa que adivine: el doble clic en el <h1> (que sí se edita) llega después del del
    // párrafo, así que cuando el <h1> ya es editable el del párrafo ya se procesó.
    await s.canvas.dblclick('p');
    await s.canvas.dblclick('h1');
    const h1Edits = await until(() => s.canvas.$eval('h1', (h) => h.isContentEditable), 3000);
    ok('Doble clic en el párrafo con <%= … %> no lo pone en edición', !!h1Edits && !(await s.canvas.$eval('p', (p) => p.isContentEditable)));
    await s.canvas.keyboard.press('Escape');

    // 4. Borrar el párrafo con código avisa, y deshacer lo repone exactamente.
    const before = await codeText(s);
    await s.canvas.click('p');
    await until(async () => (await currentCrumb(s)) === 'p', 3000);
    await s.canvas.keyboard.press('Delete');
    const gone = await until(async () => (await said(s, 'Llevaba código de servidor', 500)) && !(await s.canvas.$('p')), 4000);
    ok('Borrar el párrafo con código lo quita y avisa de que llevaba código de servidor', !!gone, await statusOf(s));
    ok('…y el código ya no lo contiene', !(await codeText(s)).includes('<%= DateTime'));
    await s.canvas.keyboard.press('Control+Z');
    const back = await until(async () => (await codeText(s)) === before, 4000);
    ok('Deshacer repone el párrafo y el texto del código vuelve a ser el de antes', !!back && !!(await until(() => s.canvas.$('p').catch(() => null))),
      JSON.stringify((await codeText(s)).slice(0, 300)));

    // 7. «Buscar en el sitio» entra en las páginas de servidor.
    await openMenu(s, 'search');
    await s.popup.waitForSelector('#m-search:not([hidden])');
    await s.popup.fill('#sq', 'Primera noticia');
    const hits = await until(async () => {
      const f = await s.popup.$$eval('#sresults .rf', (x) => x.map((e) => e.textContent));
      return f.some((x) => x.includes('Noticias.aspx')) && f;
    }, 5000);
    ok('Buscar en el sitio encuentra un texto de Noticias.aspx', !!hits, JSON.stringify(hits));
    await s.popup.keyboard.press('Escape');

    // 8. Limpiar HTML no está disponible aquí.
    await post(s, { type: 'CleanHtml' });
    const refused = await said(s, 'no está disponible en una página de servidor');
    ok('Limpiar HTML sobre Default.aspx avisa de que no está disponible', !!refused && (await codeText(s)) === before, await statusOf(s));

    // 9. Un «<%» sin cerrar bloquea el diseño; al quitarlo, vuelve.
    const typeAt = (needle, text) => s.code.evaluate(([n, t]) => {
      const ta = document.getElementById('src');
      ta.focus();
      const at = ta.value.indexOf(n);
      ta.setSelectionRange(at, at);
      document.execCommand('insertText', false, t);
      ta.blur();   // envía lo escrito ya
    }, [needle, text]);
    await typeAt('</body>', '<% ');
    const locked = await said(s, 'bloqueado porque su HTML', 6000);
    const tMark = Date.now();
    const marked = await until(() => s.canvas.$('h1[data-tk-locked]'), 4000);
    if (!marked) {
      // Diagnóstico: por qué no llegó la marca al lienzo.
      const dump = await s.canvas.evaluate(() => ({ locked: document.querySelectorAll('[data-tk-locked]').length, tk: !!window.__tk, href: location.href }));
      console.log('    diagnóstico: ' + JSON.stringify({ ...dump, ms: Date.now() - tMark, now: Date.now(), status: await statusOf(s) }));
    } else console.log('    marca tras ' + (Date.now() - tMark) + ' ms');
    // Seleccionar se puede (como con lo que fija una plantilla: se ve), pero no se edita.
    await s.canvas.click('h1');
    await until(async () => (await currentCrumb(s)) === 'h1', 3000);
    await s.canvas.dblclick('h1');
    await sleep(400);
    const editable = await s.canvas.$eval('h1', (h) => h.isContentEditable);
    const stuck = await codeText(s);
    // El aviso de bloqueo ya está en la barra desde antes: se cambia por otro (Limpiar HTML no está
    // disponible) para que volver a leer «bloqueado» solo pueda venir de esta orden Insert.
    await post(s, { type: 'CleanHtml' });
    await said(s, 'no está disponible en una página de servidor');
    await post(s, { type: 'Insert', tag: 'p' });
    await said(s, 'bloqueado porque su HTML', 3000);
    ok('Un «<%» sin cerrar deja el diseño bloqueado: avisa, el <h1> no se edita y una orden del diseño no cambia nada',
      !!locked && !!marked && !editable && (await codeText(s)) === stuck && (await statusOf(s)).includes('bloqueado porque su HTML'),
      JSON.stringify([await statusOf(s), editable, !!marked, await until(() => s.canvas.$('h1[data-tk-locked]').then(Boolean), 3000)]));
    await s.code.evaluate(() => {
      const ta = document.getElementById('src');
      ta.focus();
      const at = ta.value.indexOf('<% ');
      ta.setSelectionRange(at, at + 3);
      document.execCommand('insertText', false, '');
      ta.blur();
    });
    const freed = await until(async () => !(await s.canvas.$('h1[data-tk-locked]')), 6000);
    await s.canvas.dblclick('h1');
    const editsAgain = await until(() => s.canvas.$eval('h1', (h) => h.isContentEditable), 3000);
    await s.canvas.keyboard.press('Escape');
    ok('Al quitarlo desde la vista de código, el <h1> vuelve a poder editarse y el texto es el de antes', !!freed && !!editsAgain && (await codeText(s)) === before,
      JSON.stringify([!!freed, !!editsAgain, (await codeText(s)).slice(-40)]));
  } finally { await close(s); }

  // --- Noticias.aspx: página de contenido ---
  s = await launch(APP, path.join(root, 'Noticias.aspx'), root);
  try {
    await until(() => s.canvas.$('h1'), 10000);
    const text0 = await until(async () => { const t = await codeText(s); return t.includes('Titular del día') && t; }, 5000);
    // 5. Sin selección no se inserta nada; con el <h1> de la región seleccionado, se inserta dentro de ella.
    await post(s, { type: 'Insert', tag: 'p' });
    const outside = await said(s, 'todo el contenido va dentro de una región');
    ok('Noticias.aspx: insertar un <p> sin selección avisa de la región y no cambia el documento', !!outside && (await codeText(s)) === text0, await statusOf(s));
    await s.canvas.click('h1');
    await until(async () => (await currentCrumb(s)) === 'h1', 4000);
    await post(s, { type: 'Insert', tag: 'p' });
    const inserted = await until(async () => count(await codeText(s), '<p') === 2, 4000);
    const t1 = await codeText(s);
    const open = t1.indexOf('ID="Principal"'), close_ = t1.lastIndexOf('</asp:Content>');
    // El <p> nuevo es el que no es el que ya estaba (`<p>Primera noticia…`).
    const old = t1.indexOf('<p>Primera noticia');
    let fresh = -1;
    for (let i = t1.indexOf('<p'); i >= 0 && fresh < 0; i = t1.indexOf('<p', i + 1)) if (i !== old) fresh = i;
    ok('…y con el <h1> de la región seleccionado, el <p> se inserta dentro de esa región', !!inserted && fresh > t1.indexOf('</h1>') && fresh > open && fresh < close_
      && t1.slice(0, open) === text0.slice(0, open) && t1.slice(close_) === text0.slice(text0.lastIndexOf('</asp:Content>')), JSON.stringify(t1));

    // 6. Un .cs se abre en pestaña, con color, y Ctrl+/ comenta con «//».
    await post(s, { type: 'OpenCss', path: 'App_Code/Util.cs' });
    const tab = await until(async () => (await activeTab(s)).includes('Util.cs'), 4000);
    await until(async () => (await codeText(s)).startsWith('using System'), 4000);
    await until(() => s.code.$eval('#hlc', (c) => c.textContent.startsWith('using System')), 3000);
    const html = await s.code.$eval('#hlc', (c) => c.innerHTML);
    ok('Util.cs se abre en una pestaña y se colorea (palabra clave y comentario)', !!tab && html.includes('class="c-kw"') && html.includes('class="c-comment"'), html.slice(0, 240));
    await s.code.focus('#src');
    await codeCaret(s, 'public static string', 3);
    await s.code.keyboard.press('Control+/');
    const commented = await until(async () => /^\s*\/\/ ?public static string Saludo/m.test(await codeText(s)), 3000);
    ok('Ctrl+/ en un .cs antepone «//» a la línea', !!commented, JSON.stringify(await codeText(s)));
  } finally { await close(s); }
}

// Fase 16: la ventana Preferencias y la vista de código que la obedece (sección «Código»).
async function scenarioPreferences(root) {
  console.log('\n● Preferencias: la vista de código las obedece (normal.html)');
  let s = await launch(APP, path.join(root, 'normal.html'), root);
  const codeErrors = [];
  s.code.on('pageerror', (e) => codeErrors.push(String(e && e.message || e)));
  // La ventana Preferencias es una página más del navegador: se reconoce por su lista de secciones.
  const prefsPage = () => until(async () => {
    for (const p of s.browser.contexts().flatMap((c) => c.pages())) {
      if (await p.evaluate(() => !!document.getElementById('prefs-sections')).catch(() => false)) return p;
    }
    return null;
  }, 8000);
  // Cambia una opción como lo haría quien usa la ventana: el control y su evento `change`.
  const setPref = (page, key, value) => page.evaluate(([k, v]) => {
    const input = document.getElementById('p-' + k);
    if (input.type === 'checkbox') input.checked = v; else input.value = String(v);
    input.dispatchEvent(new Event('change', { bubbles: true }));
  }, [key, value]);
  const style = (prop) => s.code.evaluate((p) => getComputedStyle(document.getElementById('src'))[p], prop);
  // Pone el cursor al final del texto y pulsa una tecla; devuelve lo que se añadió.
  const atEnd = async (key) => {
    const before = await codeText(s);
    await s.code.evaluate(() => { const ta = document.getElementById('src'); ta.focus(); ta.setSelectionRange(ta.value.length, ta.value.length); });
    await s.code.keyboard.press(key);
    await until(async () => (await codeText(s)).length !== before.length, 2000);
    return (await codeText(s)).slice(before.length);
  };
  const clearCode = () => s.code.evaluate(() => {
    const ta = document.getElementById('src');
    // Asignar el valor vacía también el historial de deshacer: un Ctrl+Z posterior no recupera lo borrado.
    ta.focus(); ta.value = ''; ta.dispatchEvent(new Event('input'));
  });
  try {
    await until(() => s.canvas.$('h1'));
    // 1. Ctrl+, desde la vista de código abre la ventana.
    await s.code.focus('#src');
    await s.code.keyboard.press('Control+,');
    let pw = await prefsPage();
    ok('Ctrl+, en la vista de código abre la ventana Preferencias', !!pw);
    if (!pw) return;
    await pw.click('#tab-code');
    // 2. Tabulación de 4: Tab inserta cuatro espacios y el cuadro lo pinta igual.
    await setPref(pw, 'tab_size', 4);
    ok('tabulación 4: el cuadro de código usa tab-size 4', !!(await until(async () => (await style('tabSize')) === '4', 4000)), await style('tabSize'));
    const four = await atEnd('Tab');
    ok('tabulación 4: Tab inserta 4 espacios', four === '    ', JSON.stringify(four));
    // 3. Con tabuladores, Tab inserta \t.
    await setPref(pw, 'use_tabs', true);
    await sleep(600);
    const tab = await atEnd('Tab');
    ok('«usar tabuladores»: Tab inserta \\t', tab === '\t', JSON.stringify(tab));
    // 4. Letra de 18: el cursor del autocompletado cae donde está el texto (letra, alto de línea, \t).
    await setPref(pw, 'code_font_size', 18);
    ok('letra 18: el cuadro de código la usa', !!(await until(async () => (await style('fontSize')) === '18px', 4000)), await style('fontSize'));
    await s.code.evaluate(() => { const ta = document.getElementById('src'); ta.focus(); ta.setSelectionRange(ta.value.length, ta.value.length); });
    // La posición real del texto escrito (en la capa de colores), respecto del editor.
    const measure = () => s.code.evaluate(() => {
      const ed = document.querySelector('.editor').getBoundingClientRect();
      const walker = document.createTreeWalker(document.getElementById('hlc'), NodeFilter.SHOW_TEXT);
      let last = null;
      for (let n = walker.nextNode(); n; n = walker.nextNode()) if (n.textContent.trim()) last = n;
      const r = document.createRange();
      r.setStart(last, last.textContent.length); r.setEnd(last, last.textContent.length);
      r.setStart(last, Math.max(0, last.textContent.replace(/\n+$/, '').length - 1));
      r.setEnd(last, last.textContent.replace(/\n+$/, '').length);
      const box = r.getBoundingClientRect();
      const ac = document.getElementById('ac');
      return { textRight: box.right - ed.left, textMid: (box.top + box.bottom) / 2 - ed.top,
        acLeft: parseFloat(ac.style.left), acTop: parseFloat(ac.style.top), acH: ac.offsetHeight, lineH: Math.round(18 * 20 / 13), open: !ac.hidden };
    });
    // Bajo la línea del cursor (su borde inferior está media línea bajo el centro del texto) o, si no
    // cabe, encima: el borde inferior de la lista queda media línea sobre ese centro.
    const near = (w) => w.open && Math.abs(w.acLeft - w.textRight) < 4
      && (Math.abs(w.acTop - (w.textMid + w.lineH / 2)) < 4 || Math.abs(w.acTop + w.acH - (w.textMid - w.lineH / 2)) < 4);
    // La línea del cursor no se ve entera: al escribir, el código se desplaza y su `scroll` llega después
    // de abrirse la lista. Por eso se mide pasado un momento.
    await s.code.keyboard.type('<');
    await sleep(400);
    let where = await measure();
    ok('letra 18: si al escribir se desplaza el código, la lista sigue abierta y junto al cursor', near(where), JSON.stringify(where));
    await s.code.keyboard.type('d');
    await sleep(400);
    where = await measure();
    ok('letra 18: la lista de sugerencias queda junto al cursor, a menos de 4 px', near(where), JSON.stringify(where));
    await s.code.evaluate(() => { document.getElementById('src').scrollTop = 0; });
    ok('…y se cierra si el cursor deja de verse', await until(() => s.code.evaluate(() => document.getElementById('ac').hidden), 2000));
    await s.code.keyboard.press('Escape');
    // 5. Cambiar una opción no toca el texto ni la selección.
    await s.code.keyboard.type('abc');
    await s.code.evaluate(() => { const ta = document.getElementById('src'); ta.focus(); ta.setSelectionRange(3, 8); });
    const before = await s.code.evaluate(() => { const ta = document.getElementById('src'); return [ta.value, ta.selectionStart, ta.selectionEnd]; });
    await setPref(pw, 'tab_size', 3);
    await until(async () => (await style('tabSize')) === '3', 4000);
    await sleep(500);
    const after = await s.code.evaluate(() => { const ta = document.getElementById('src'); return [ta.value, ta.selectionStart, ta.selectionEnd]; });
    ok('cambiar la tabulación no cambia el texto ni la selección', before[0].includes('abc') && JSON.stringify(before) === JSON.stringify(after), JSON.stringify([before.slice(1), after.slice(1)]));
    // 6. Sin números de línea, la columna desaparece y el editor no deja hueco.
    await setPref(pw, 'line_numbers', false);
    const gone = await until(() => s.code.evaluate(() => {
      const g = document.querySelector('.gutter');
      return getComputedStyle(g).display === 'none' && document.querySelector('.editor').getBoundingClientRect().left < 1;
    }), 4000);
    ok('sin «números de línea» la columna se oculta y el editor ocupa su sitio', !!gone);
    // 7. Cerrar etiquetas al escribir «</».
    await setPref(pw, 'close_tags', 'slash');
    await sleep(600);
    await clearCode();
    await s.code.keyboard.type('<div>x</');
    ok('cerrar «al escribir </»: <div>x</ da <div>x</div>', !!(await until(async () => (await codeText(s)) === '<div>x</div>', 3000)), JSON.stringify(await codeText(s)));
    // 8. Llaves: `{` deja `{}` con el cursor dentro, y un Ctrl+Z lo quita todo.
    await clearCode();
    await s.code.keyboard.press('Shift+BracketLeft');
    const pair = await s.code.evaluate(() => { const ta = document.getElementById('src'); return [ta.value, ta.selectionStart]; });
    ok('llaves: «{» deja «{}» con el cursor dentro', pair[0] === '{}' && pair[1] === 1, JSON.stringify(pair));
    await s.code.keyboard.press('Control+Z');
    ok('…y un Ctrl+Z quita las dos', !!(await until(async () => (await codeText(s)) === '', 3000)), JSON.stringify(await codeText(s)));
    // Solo se salta el cierre que se insertó solo.
    await clearCode();
    await s.code.keyboard.type('()');
    const typed = await s.code.evaluate(() => { const ta = document.getElementById('src'); return [ta.value, ta.selectionStart]; });
    ok('llaves: «(» y luego «)» dan «()» con el cursor detrás', typed[0] === '()' && typed[1] === 2, JSON.stringify(typed));
    await clearCode();
    await s.code.keyboard.type('(a)');
    ok('llaves: «(a)» se escribe entero', (await codeText(s)) === '(a)', JSON.stringify(await codeText(s)));
    await s.code.evaluate(() => {
      const ta = document.getElementById('src');
      ta.value = 'f(g())'; ta.dispatchEvent(new Event('input')); ta.setSelectionRange(4, 4);
    });
    await sleep(300);
    await s.code.keyboard.type(')');
    ok('llaves: sin pareja automática pendiente, «)» se inserta', (await codeText(s)) === 'f(g()))', JSON.stringify(await codeText(s)));
    ok('la vista de código no dio errores de JavaScript', codeErrors.length === 0, JSON.stringify(codeErrors));

    // ---- Segunda mitad: paneles, tema, vista dividida, restablecer y migración ----
    const hideSection = (name, hidden) => pw.evaluate(([n, h]) => {
      const box = document.querySelector('[data-section-toggle="' + n + '"]');
      box.checked = !h;
      box.dispatchEvent(new Event('change', { bubbles: true }));
    }, [name, hidden]);
    const SECTIONS = ['props', 'dom', 'styles', 'insert', 'assets', 'files', 'history'];
    // El panel se ve si el lienzo mide lo que medía con él (sin panel, `boxes` le da 0 y el lienzo se lo queda).
    // (el lienzo gana el ancho del panel cuando este no está).
    const canvasW = () => s.canvas.evaluate(() => innerWidth);
    const withPanelW = await canvasW();
    const panelShown = async () => Math.abs((await canvasW()) - withPanelW) < 2;
    const panelInfo = async () => `lienzo ${await canvasW()} con panel ${withPanelW}`;
    const secHidden = (name) => s.panel.evaluate((n) => {
      const sec = document.querySelector('section[data-sec="' + n + '"]');
      return sec.hidden && sec.getBoundingClientRect().height === 0;
    }, name);
    // 1. Ocultar DOM.
    await hideSection('dom', true);
    ok('ocultar DOM: la sección desaparece del panel', !!(await until(() => secHidden('dom'), 4000)));
    ok('…y las demás siguen a la vista', await s.panel.evaluate(() => document.querySelector('section[data-sec="props"]').getBoundingClientRect().height > 0));
    await hideSection('dom', false);
    ok('volver a marcar DOM la devuelve', !!(await until(() => s.panel.evaluate(() => document.querySelector('section[data-sec="dom"]').getBoundingClientRect().height > 0), 4000)));
    // 2. Ocultar las siete: el panel entero se va, pero Vista → Panel lateral sigue marcada.
    // Una a una, esperando a que la ventana reciba el cambio (cada casilla parte de lo último que recibió).
    for (const n of SECTIONS) { await hideSection(n, true); await sleep(400); }
    ok('ocultar las siete secciones oculta el panel', !!(await until(async () => !(await panelShown()), 4000)), await panelInfo());
    await openMenu(s, 'view');
    await s.popup.waitForSelector('#m-view:not([hidden])');
    ok('…y Vista → Panel lateral sigue marcada', (await s.popup.getAttribute('#panel-toggle', 'aria-checked')) === 'true');
    await s.popup.keyboard.press('Escape');
    await sleep(600);
    await hideSection('props', false);
    ok('marcar de nuevo una sección devuelve el panel', !!(await until(panelShown, 4000)), await panelInfo());
    for (const n of SECTIONS) { await hideSection(n, false); await sleep(400); }
    // La casilla de Vista es la misma preferencia que la de la ventana.
    await openMenu(s, 'view');
    await s.popup.waitForSelector('#m-view:not([hidden])');
    await s.popup.click('#panel-toggle');
    ok('Vista → Panel lateral lo oculta', !!(await until(async () => !(await panelShown()), 4000)), await panelInfo());
    ok('…y la ventana Preferencias lo refleja', !!(await until(() => pw.evaluate(() => !document.getElementById('p-show_panel').checked), 4000)));
    await sleep(600); // el mismo menú no se reabre hasta 400 ms después de cerrarse
    await openMenu(s, 'view');
    await s.popup.waitForSelector('#m-view:not([hidden])');
    ok('…con la casilla sin marcar', (await s.popup.getAttribute('#panel-toggle', 'aria-checked')) === 'false');
    await s.popup.click('#panel-toggle');
    ok('y otra vez lo muestra', !!(await until(panelShown, 4000)), await panelInfo());
    // Snippets oculto: la barra sigue teniendo una parada de Tab visible, aunque Snippets fuera la última.
    await s.toolbar.focus('[data-menu="snippets"]');
    await setPref(pw, 'show_snippets', false);
    const stopOk = await until(() => s.toolbar.evaluate(() => {
      const sn = document.querySelector('[data-menu="snippets"]');
      const stops = [...document.querySelectorAll('[data-menu]')].filter((b) => b.tabIndex === 0);
      return sn.hidden && stops.length === 1 && !stops[0].hidden && document.activeElement === stops[0];
    }), 4000);
    ok('ocultar Snippets deja la barra alcanzable con Tab (y el foco pasa a otro menú)', !!stopOk);
    await setPref(pw, 'show_snippets', true);
    await sleep(400);
    // Insertar desde un menú vuelve a mostrar la sección Insertar si estaba oculta, y lo dice.
    await hideSection('insert', true);
    ok('ocultar Insertar: la sección se va', !!(await until(() => secHidden('insert'), 4000)));
    await sleep(600);
    await openMenu(s, 'tags');
    await s.popup.waitForSelector('#m-tags:not([hidden])');
    // Una etiqueta que no dé error (la primera del menú es <html>, que el documento ya tiene).
    const cat = await s.popup.evaluate(() => {
      const sub = [...document.querySelectorAll('#m-tags .sublist.tags')].find((x) => [...x.querySelectorAll('.item')].some((i) => i.textContent === 'p'));
      return sub.id.replace('sub-', '');
    });
    await s.popup.click(`#m-tags .item.sub[data-sub="${cat}"]`);
    await s.popup.click(`#sub-${cat} .item >> text="p"`);
    ok('insertar desde el menú Etiquetas muestra la sección oculta', !!(await until(() => s.panel.evaluate(() => document.querySelector('section[data-sec="insert"]').getBoundingClientRect().height > 0), 4000)));
    ok('…Preferencias lo refleja', !!(await until(() => pw.evaluate(() => document.querySelector('[data-section-toggle="insert"]').checked), 4000)));
    ok('…y la barra de estado lo dice', !!(await until(() => s.toolbar.evaluate(() => /oculta/.test(document.getElementById('status').textContent)), 4000)), await s.toolbar.evaluate(() => document.getElementById('status').textContent));
    await sleep(600);
    // Con el panel apagado, insertar desde un menú muestra la sección pero no enciende el panel.
    const cfgPath = path.join(APP_DIR, 'data', 'config.json');
    await pw.evaluate(() => { const b = document.getElementById('p-show_panel'); b.checked = false; b.dispatchEvent(new Event('change', { bubbles: true })); });
    await until(async () => !(await panelShown()), 4000);
    await hideSection('insert', true);
    await sleep(600);
    await openMenu(s, 'tags');
    await s.popup.waitForSelector('#m-tags:not([hidden])');
    await s.popup.click(`#m-tags .item.sub[data-sub="${cat}"]`);
    await s.popup.click(`#sub-${cat} .item >> text="p"`);
    const offCfg = await until(() => {
      const c = JSON.parse(fs.readFileSync(cfgPath, 'utf8')).prefs;
      return c && !c.hidden_sections.includes('insert') && c;
    }, 4000);
    ok('panel apagado: insertar muestra la sección…', !!offCfg);
    ok('…pero show_panel sigue en false y el panel sigue apagado', !!offCfg && offCfg.show_panel === false && !(await panelShown()), JSON.stringify(offCfg && offCfg.show_panel));
    await pw.evaluate(() => { const b = document.getElementById('p-show_panel'); b.checked = true; b.dispatchEvent(new Event('change', { bubbles: true })); });
    await until(panelShown, 4000);
    await sleep(600);
    // 3. Tema oscuro: las vistas de la aplicación lo siguen; la página del usuario no.
    const canvasDark = () => s.canvas.evaluate(() => matchMedia('(prefers-color-scheme: dark)').matches);
    const canvasBefore = await canvasDark();
    await setPref(pw, 'ui_theme', 'dark');
    ok('tema Oscuro: la barra lo usa', !!(await until(() => s.toolbar.evaluate(() => getComputedStyle(document.documentElement).colorScheme.includes('dark')), 4000)));
    ok('tema Oscuro: la página del lienzo no cambia', (await canvasDark()) === canvasBefore, String(canvasBefore));
    // 4. Vista Al lado y divisor al 60 %: sobreviven a un reinicio.
    await pw.evaluate(() => document.querySelector('#p-layout [data-value="side"]').click());
    await setPref(pw, 'split_side', 60);
    const config = path.join(APP_DIR, 'data', 'config.json');
    const stored = await until(() => {
      const c = JSON.parse(fs.readFileSync(config, 'utf8')).prefs;
      return c && c.layout === 'side' && Math.abs(c.split_side - 0.6) < 1e-9 && c;
    }, 4000);
    ok('al lado y divisor 60 %: config.json los guarda', !!stored, JSON.stringify(stored && [stored.layout, stored.split_side]));
    await close(s);
    s = await launch(APP, path.join(root, 'normal.html'), root);
    const dims = async () => ({
      canvas: await s.canvas.evaluate(() => [innerWidth, innerHeight]),
      code: await s.code.evaluate(() => [innerWidth, innerHeight]),
    });
    const d = await dims();
    ok('tras reiniciar, la vista sigue al lado', Math.abs(d.canvas[1] - d.code[1]) <= 1 && d.canvas[0] !== d.code[0], JSON.stringify(d));
    const share = d.code[0] / (d.canvas[0] + d.code[0]);
    ok('…con el código al 60 % del ancho', Math.abs(share - 0.6) < 0.02, share.toFixed(3));
    ok('…y config.json lleva split_side 0.6', JSON.parse(fs.readFileSync(config, 'utf8')).prefs.split_side === 0.6);
    ok('tras reiniciar, el tema oscuro sigue', await s.toolbar.evaluate(() => document.documentElement.dataset.theme === 'dark'));
    // 5. Restablecer.
    await s.code.focus('#src');
    await s.code.keyboard.press('Control+,');
    pw = await prefsPage();
    ok('Ctrl+, abre otra vez la ventana', !!pw);
    for (const n of ['dom', 'history']) { await hideSection(n, true); await sleep(400); }
    await pw.evaluate(() => { const b = document.getElementById('p-show_panel'); b.checked = false; b.dispatchEvent(new Event('change', { bubbles: true })); });
    await setPref(pw, 'tab_size', 4);
    await until(async () => !(await panelShown()), 4000);
    await pw.click('#prefs-reset');
    await pw.click('#prefs-reset-yes');
    ok('restablecer: el panel y las secciones vuelven', !!(await until(async () => (await panelShown())
      && await s.panel.evaluate(() => [...document.querySelectorAll('section[data-sec]')].every((x) => !x.hidden && x.getBoundingClientRect().height > 0)), 5000)), await panelInfo());
    ok('restablecer: la tabulación vuelve a 2', !!(await until(async () => (await style('tabSize')) === '2', 4000)), await style('tabSize'));
    ok('restablecer: el tema vuelve a «Como el sistema»', !!(await until(() => s.toolbar.evaluate(() => document.documentElement.dataset.theme === undefined), 4000)));
    const back = JSON.parse(fs.readFileSync(config, 'utf8')).prefs;
    ok('restablecer: config.json queda con los valores por defecto', back.tab_size === 2 && back.ui_theme === 'system' && back.layout === 'below' && back.show_panel === true && back.hidden_sections.length === 0, JSON.stringify(back));
    // 7. Idioma: cambiarlo con la ventana abierta no abre ningún diálogo (bloquearía la aplicación);
    // el aviso de reinicio sale junto al selector.
    await setPref(pw, 'lang', 'fr');
    ok('idioma: el aviso de reinicio sale junto al selector, sin diálogo', !!(await until(() => pw.evaluate(() => !document.getElementById('lang-saved').hidden && document.getElementById('lang-saved').textContent.length > 0), 4000)));
    ok('…y la aplicación sigue respondiendo', (await canvasW()) > 0);
    // Esc con el foco en el desplegable cerrado cierra la ventana; un número sin confirmar se guarda antes.
    await pw.click('#tab-code');
    await pw.click('#p-tab_size');
    await pw.keyboard.press('Control+A');
    await pw.keyboard.type('6');
    await pw.keyboard.press('Escape').catch(() => {});   // la ventana se cierra durante la pulsación
    ok('Esc cierra la ventana', !!(await until(async () => !(await prefsPage().catch(() => null)), 12000)));
    ok('…y el número tecleado sin confirmar se guardó', !!(await until(() => JSON.parse(fs.readFileSync(config, 'utf8')).prefs.tab_size === 6, 4000)));
    await s.code.focus('#src');
    await s.code.keyboard.press('Control+,');
    pw = await prefsPage();
    await pw.focus('#p-lang');
    await pw.keyboard.press('Escape').catch(() => {});   // la ventana se cierra durante la pulsación
    ok('Esc con el foco en un desplegable cerrado cierra la ventana', !!(await until(async () => !(await prefsPage().catch(() => null)), 12000)));
  } finally { await close(s); }

  // 6. Sin preferencias, lo que la vista guardaba en localStorage se migra una vez.
  console.log('\n● Preferencias: migración de «revisar al guardar» (tk-auto-review)');
  resetData();
  s = await launch(APP, path.join(root, 'normal.html'), root);
  try {
    // El menú es una página `with_html` (origen opaco): su `localStorage` da SecurityError y no se puede
    // sembrar. Lo que sí se puede probar es lo que el menú envía al arrancar si lo encuentra:
    // `LegacyPrefs { auto_review: false }`, sin preferencia guardada.
    ok('el menú no puede usar localStorage (origen opaco)', await s.popup.evaluate(() => { try { localStorage.getItem('x'); return false; } catch (_) { return true; } }));
    await s.popup.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'LegacyPrefs', auto_review: false })));

    const config = path.join(APP_DIR, 'data', 'config.json');
    const migrated = await until(() => {
      const c = JSON.parse(fs.readFileSync(config, 'utf8')).prefs;
      return c && c.review_on_save === false && c;
    }, 6000);
    ok('LegacyPrefs auto_review false sin preferencias: config.json lleva review_on_save false', !!migrated, JSON.stringify(migrated && migrated.review_on_save));
    ok('…y la casilla de Revisión sale sin marcar', !!(await until(() => s.popup.evaluate(() => !document.getElementById('autorev').checked), 4000)));
    // Marcarla guarda la preferencia (el menú ya no escribe en localStorage).
    await s.popup.evaluate(() => { const b = document.getElementById('autorev'); b.checked = true; b.dispatchEvent(new Event('change', { bubbles: true })); });
    ok('marcarla guarda review_on_save true', !!(await until(() => JSON.parse(fs.readFileSync(config, 'utf8')).prefs.review_on_save === true, 4000)));
  } finally { await close(s); }

  // 8. Fase 17: escala, idiomas de archivo y Restablecer.
  console.log('\n● Preferencias: escala, idiomas de archivo y Restablecer');
  resetData();
  const config = path.join(APP_DIR, 'data', 'config.json');
  const langDir = path.join(APP_DIR, 'data', 'languages');
  const stored = () => { try { return JSON.parse(fs.readFileSync(config, 'utf8')); } catch (_) { return {}; } };
  const prefsOf = () => stored().prefs || {};
  const status = () => s.toolbar.evaluate(() => document.getElementById('status').textContent);
  // Dónde empieza el lienzo, por CDP: debajo de la barra, así que crece con ella.
  const canvasTop = async () => (await (await s.canvas.context().newCDPSession(s.canvas)).send('Browser.getWindowForTarget')).bounds.top;
  const openPrefs = async () => {
    await s.code.focus('#src');
    await s.code.keyboard.press('Control+,');
    return prefsPage();
  };
  let pw;
  s = await launch(APP, path.join(root, 'normal.html'), root);
  try {
    await until(() => s.canvas.$('h1'));
    const top100 = await canvasTop();
    pw = await openPrefs();
    ok('Preferencias abre para la escala', !!pw);
    if (!pw) return;
    // 1. Escala 140: la barra crece y config.json la guarda.
    ok('el selector de escala empieza en 100 %', (await pw.evaluate(() => document.getElementById('p-ui_scale').value)) === '100');
    await setPref(pw, 'ui_scale', 140);
    ok('escala 140: config.json lleva ui_scale 140', !!(await until(() => prefsOf().ui_scale === 140, 4000)), JSON.stringify(prefsOf().ui_scale));
    const top140 = await until(async () => { const t = await canvasTop(); return t > top100 + 8 && t; }, 4000);
    ok('escala 140: la barra crece (el lienzo empieza más abajo)', !!top140, JSON.stringify([top100, await canvasTop()]));
    // 2. Plantilla de idioma: el diálogo está en la página, atrapa el foco y Esc lo cierra.
    ok('sin escribir nada no hay carpeta de idiomas', !fs.existsSync(langDir));
    await pw.click('#language-template');
    ok('el diálogo de la plantilla abre con el foco en el nombre', await pw.evaluate(() => !document.getElementById('prefs-template').hidden && document.activeElement.id === 'template-name'));
    await pw.keyboard.press('Shift+Tab');
    ok('Mayús+Tab da la vuelta dentro del diálogo', await pw.evaluate(() => document.activeElement.id === 'template-close'));
    await pw.keyboard.press('Tab');
    ok('Tab desde el último vuelve al primero', await pw.evaluate(() => document.activeElement.id === 'template-name'));
    await pw.keyboard.press('Escape');
    ok('Esc cierra el diálogo y el foco vuelve al botón', await pw.evaluate(() => document.getElementById('prefs-template').hidden && document.activeElement.id === 'language-template'));
    ok('…y la ventana sigue abierta', !!(await prefsPage()));
    await pw.click('#language-template');
    await pw.fill('#template-code', 'no vale!');
    await pw.fill('#template-name', 'Esperanto');
    await pw.click('#template-create');
    ok('un código que no vale lo dice y no escribe nada', !!(await until(() => pw.evaluate(() => /no vale!/.test(document.getElementById('template-notice').textContent)), 4000)) && !fs.existsSync(langDir));
    // Un nombre reservado de Windows tampoco vale.
    await pw.fill('#template-code', 'CON');
    await pw.click('#template-create');
    ok('el código CON da el aviso de código no válido y no escribe nada', !!(await until(() => pw.evaluate(() => /CON.*no es un código válido/.test(document.getElementById('template-notice').textContent) && document.getElementById('template-notice').classList.contains('bad')), 4000)) && !fs.existsSync(langDir));
    await pw.fill('#template-code', 'eo');
    await pw.click('#template-create');
    const eoFile = path.join(langDir, 'eo.json');
    // Se espera a que el archivo se lea entero (existir no basta: puede estar a medio escribir).
    const tpl = (await until(() => JSON.parse(fs.readFileSync(eoFile, 'utf8')), 4000)) || {};
    ok('«Crear plantilla» con Esperanto y eo escribe languages/eo.json', fs.existsSync(eoFile));
    ok('…con su código, su nombre y los textos del idioma activo (español)', tpl.$meta && tpl.$meta.language === 'eo' && tpl.$meta.name === 'Esperanto' && tpl.menu && tpl.menu.file && tpl.menu.file.open === 'Abrir…', JSON.stringify(tpl.$meta));
    ok('…y el diálogo lo dice y ofrece abrir la carpeta', !!(await until(() => pw.evaluate(() => /eo\.json/.test(document.getElementById('template-notice').textContent) && !document.getElementById('template-open').hidden), 4000)));
    await pw.click('#template-create');
    ok('repetirla dice que ya existe y no la cambia', !!(await until(() => pw.evaluate(() => /ya existe/.test(document.getElementById('template-notice').textContent)), 4000)));
    ok('…sin pintarlo de error y con «Abrir carpeta»', await pw.evaluate(() => !document.getElementById('template-notice').classList.contains('bad') && !document.getElementById('template-open').hidden));
    // 3. Con un texto traducido y reiniciando, Esperanto sale en el selector y, elegido, traduce la interfaz.
    tpl.menu.file.open = 'Malfermi';
    fs.writeFileSync(eoFile, JSON.stringify(tpl, null, 2));
    await close(s);
    s = await launch(APP, path.join(root, 'normal.html'), root);
    pw = await openPrefs();
    ok('tras reiniciar, «Esperanto» sale en el selector de idioma', !!(await until(() => pw.evaluate(() => [...document.querySelectorAll('#p-lang option')].some((o) => o.value === 'eo' && o.textContent === 'Esperanto')), 4000)));
    await setPref(pw, 'lang', 'eo');
    ok('elegirlo lo guarda en config.json', !!(await until(() => stored().language === 'eo', 4000)), JSON.stringify(stored().language));
    await close(s);
    s = await launch(APP, path.join(root, 'normal.html'), root, '');
    ok('al reiniciar con Esperanto, la barra dice «Malfermi»', !!(await until(() => s.popup.evaluate(() => document.body.textContent.includes('Malfermi')), 4000)));
    // 4. Un archivo roto no impide arrancar y el aviso lo nombra.
    await close(s);
    fs.writeFileSync(path.join(langDir, 'roto.json'), '{ esto no es json');
    s = await launch(APP, path.join(root, 'normal.html'), root, '');
    ok('con languages/roto.json inválido, el aviso de arranque lo nombra', !!(await until(async () => /roto\.json/.test(await status()), 4000)), await status());
    ok('…y Esperanto sigue funcionando', await s.popup.evaluate(() => document.body.textContent.includes('Malfermi')));
    // Un código guardado en mayúsculas (de una versión anterior) vale igual, y config.json no se toca.
    await close(s);
    const recase = (code) => fs.writeFileSync(config, JSON.stringify({ ...stored(), language: code }));
    recase('EO');
    s = await launch(APP, path.join(root, 'normal.html'), root, '');
    ok('con «EO» guardado, arranca en Esperanto', !!(await until(() => s.popup.evaluate(() => document.body.textContent.includes('Malfermi')), 4000)));
    ok('…sin avisar de que falte', /roto\.json/.test(await status()) && !/«EO»|“EO”/.test(await status()), await status());
    pw = await openPrefs();
    ok('…y el selector tiene elegido Esperanto', !!(await until(() => pw.evaluate(() => document.getElementById('p-lang').selectedOptions[0].textContent === 'Esperanto'), 4000)), await pw.evaluate(() => document.getElementById('p-lang').value));
    ok('…con config.json como estaba', stored().language === 'EO', JSON.stringify(stored().language));
    await close(s);
    recase('eo');
    s = await launch(APP, path.join(root, 'normal.html'), root, '');
    // El idioma guardado que falta: se arranca sin él, se avisa y config.json no se toca.
    await close(s);
    fs.rmSync(eoFile);
    // En inglés (TEMIKTLI_LANG manda sobre lo guardado): el aviso dice qué idioma se usa en su lugar.
    s = await launch(APP, path.join(root, 'normal.html'), root, 'en');
    ok('sin el archivo del idioma guardado, el aviso lo nombra y dice que se usa English', !!(await until(async () => /eo[»”].*English/.test(await status()), 4000)), await status());
    ok('…y config.json sigue guardando eo', stored().language === 'eo', JSON.stringify(stored().language));
    // 5. Restablecer devuelve la escala, el zoom y «Código primero» a los valores de serie.
    pw = await openPrefs();
    // Con el idioma guardado ausente, el selector lo muestra y deja volver a «Como el sistema».
    ok('con el idioma guardado ausente, el selector sigue en «eo» (opción provisional)', !!(await until(() => pw.evaluate(() => document.getElementById('p-lang').value === 'eo'), 4000)));
    await setPref(pw, 'lang', 'system');
    ok('…y elegir «Como el sistema» lo guarda', !!(await until(() => stored().language === 'system', 4000)), JSON.stringify(stored().language));
    await setPref(pw, 'ui_scale', 120);
    await setPref(pw, 'canvas_zoom', 130);
    await pw.click('#tab-view');
    await setPref(pw, 'code_first', true);
    ok('escala 120, zoom 130 y código primero se guardan', !!(await until(() => { const p = prefsOf(); return p.ui_scale === 120 && p.canvas_zoom === 130 && p.code_first === true; }, 4000)), JSON.stringify(prefsOf()));
    await pw.click('#prefs-reset');
    await pw.click('#prefs-reset-yes');
    ok('Restablecer devuelve escala 100, zoom 100 y código primero apagado', !!(await until(() => { const p = prefsOf(); return p.ui_scale === 100 && p.canvas_zoom === 100 && p.code_first === false; }, 4000)), JSON.stringify(prefsOf()));
    ok('…y la ventana lo refleja', !!(await until(() => pw.evaluate(() => document.getElementById('p-ui_scale').value === '100' && document.getElementById('p-canvas_zoom').value === '100' && !document.getElementById('p-code_first').checked), 4000)));
  } finally { await close(s); }
}

// Zoom del lienzo (teclado desde cualquier vista, franja de la barra) y Vista → Código primero.
async function scenarioFKeys(root) {
  console.log('\n● Teclas F de los paneles y órdenes (normal.html)');
  const config = path.join(APP_DIR, 'data', 'config.json');
  const stored = () => { try { return JSON.parse(fs.readFileSync(config, 'utf8')).prefs || {}; } catch (_) { return {}; } };
  // Empieza con el panel apagado y DOM oculta en Preferencias.
  resetData();
  fs.mkdirSync(path.dirname(config), { recursive: true });
  fs.writeFileSync(config, JSON.stringify({ prefs: { show_panel: false, hidden_sections: ['dom'] } }));
  const s = await launch(APP, path.join(root, 'normal.html'), root);
  const section = (name) => s.panel.evaluate((n) => {
    const sec = document.querySelector(`section[data-sec="${n}"]`);
    return { shown: !sec.hidden, open: !sec.querySelector('.sec-body').hidden, focused: document.activeElement === sec.querySelector('.sec-toggle') };
  }, name);
  const whole = (x) => x && x.shown && x.open && x.focused;
  try {
    await until(() => s.canvas.$('p'));
    const panelPrefs = () => JSON.stringify({ show_panel: stored().show_panel, hidden_sections: stored().hidden_sections });
    ok('al empezar: panel apagado y DOM oculta', stored().show_panel === false && (stored().hidden_sections || []).includes('dom'), panelPrefs());
    // 1. Ctrl+F7 desde el lienzo: enciende el panel, muestra DOM desplegada, con su árbol y el foco.
    await s.canvas.click('h1');
    await s.canvas.keyboard.press('Control+F7');
    ok('Ctrl+F7: el panel se enciende y DOM deja de estar oculta (se guarda)',
      !!(await until(() => stored().show_panel === true && !(stored().hidden_sections || []).includes('dom'), 4000)), panelPrefs());
    let dom = null;
    ok('…DOM visible, desplegada y con el foco', !!(await until(async () => whole(dom = await section('dom')), 4000)), JSON.stringify(dom));
    ok('…y con el árbol del documento', !!(await until(() => s.panel.evaluate(() => !document.getElementById('dom').hidden && document.getElementById('dom').childElementCount > 0), 4000)));
    // 2. F8 con el foco en un campo del panel (el de archivo nuevo): Archivos recibe el foco.
    await s.panel.focus('#newfile');
    await s.panel.keyboard.press('F8');
    let files = null;
    ok('F8 desde un campo del panel: Archivos con el foco', !!(await until(async () => whole(files = await section('files')), 4000)), JSON.stringify(files));
    // 3. Estilos plegada; Mayús+F11 desde la vista de código la despliega; otra vez, sigue desplegada.
    await s.panel.evaluate(() => { const b = document.querySelector('section[data-sec="styles"] .sec-toggle'); if (b.getAttribute('aria-expanded') === 'true') b.click(); });
    ok('Estilos plegada', !(await section('styles')).open);
    await s.code.focus('#src');
    await s.code.keyboard.press('Shift+F11');
    let styles = null;
    ok('Mayús+F11 desde la vista de código: Estilos desplegada y con el foco', !!(await until(async () => whole(styles = await section('styles')), 4000)), JSON.stringify(styles));
    await s.panel.keyboard.press('Shift+F11');
    await sleep(400);
    ok('…otra Mayús+F11 no la pliega', (await section('styles')).open);
    // 3b. F4 con el foco en el panel: se apaga y el foco vuelve al lienzo, que atiende el F4 siguiente.
    await s.panel.keyboard.press('F4');
    ok('F4 desde el panel: se apaga', !!(await until(() => stored().show_panel === false, 4000)), JSON.stringify(stored().show_panel));
    ok('…y el foco vuelve al lienzo', !!(await until(() => s.canvas.evaluate(() => document.hasFocus()), 4000)));
    await s.canvas.keyboard.press('F4');
    ok('…donde F4 lo vuelve a encender', !!(await until(() => stored().show_panel === true, 4000)), JSON.stringify(stored().show_panel));
    // 4. F4 dos veces: apaga y vuelve a encender el panel, y lo guarda.
    await s.canvas.click('h1');
    await s.canvas.keyboard.press('F4');
    ok('F4: el panel se apaga (se guarda)', !!(await until(() => stored().show_panel === false, 4000)), JSON.stringify(stored().show_panel));
    await s.canvas.keyboard.press('F4');
    ok('F4 otra vez: vuelve a encenderse', !!(await until(() => stored().show_panel === true, 4000)), JSON.stringify(stored().show_panel));
    // 5. F7 sola en el lienzo no abre nada: la ventana sigue atendiendo (F4 responde).
    await s.canvas.keyboard.press('F7');
    await sleep(300);
    await s.canvas.keyboard.press('F4');
    ok('F7 no bloquea nada: el F4 siguiente apaga el panel', !!(await until(() => stored().show_panel === false, 4000)), JSON.stringify(stored().show_panel));
    await s.canvas.keyboard.press('F4');
    await until(() => stored().show_panel === true, 4000);
    // 6. F1 abre Ayuda; Esc; Mayús+F9 abre Fragmentos.
    await s.canvas.keyboard.press('F1');
    ok('F1: menú Ayuda abierto', !!(await until(() => s.popup.$('#m-help:not([hidden])'), 4000)));
    await s.popup.keyboard.press('Escape');
    await sleep(300);
    await s.canvas.click('h1');
    await s.canvas.keyboard.press('Shift+F9');
    ok('Mayús+F9: menú Fragmentos abierto', !!(await until(() => s.popup.$('#m-snippets:not([hidden])'), 4000)));
    await s.popup.keyboard.press('Escape');
    await sleep(300);
    // 7. F5 con un cambio sin guardar: el lienzo se recarga, el cambio sigue y un archivo nuevo del
    // disco aparece en Archivos.
    await s.code.focus('#src');
    await codeCaret(s, '<footer>');
    await s.code.keyboard.type('<p>sin guardar</p>');
    await until(() => s.canvas.evaluate(() => document.body.innerText.includes('sin guardar')), 4000);
    fs.writeFileSync(path.join(root, 'nuevo-fuera.html'), '<!DOCTYPE html><title>n</title>\n');
    const load = () => s.canvas.evaluate(() => Number((/[?&]v=(\d+)/.exec(location.search) || [])[1]));
    const loadsBefore = await load();
    await s.code.keyboard.press('F5');
    ok('F5: el lienzo se recarga', !!(await until(async () => {
      try { return (await load()) > loadsBefore; } catch (_) { return false; }
    }, 6000)));
    ok('…el cambio sin guardar sigue en el lienzo y en el código',
      !!(await until(async () => (await s.canvas.evaluate(() => document.body.innerText.includes('sin guardar'))) && (await codeText(s)).includes('<p>sin guardar</p>'), 6000)));
    ok('…Archivos muestra el archivo creado fuera', !!(await until(() => s.panel.$('#files .f[data-path="nuevo-fuera.html"]'), 6000)));
    ok('…y la barra dice que se actualizó', !!(await until(async () => /Actualizado/.test(await s.toolbar.textContent('#status')), 4000)), await s.toolbar.textContent('#status'));
  } finally {
    await close(s);
    fs.rmSync(path.join(root, 'nuevo-fuera.html'), { force: true });
  }
}

async function scenarioZoom(root) {
  console.log('\n● Zoom del lienzo y Código primero (normal.html)');
  const config = path.join(APP_DIR, 'data', 'config.json');
  const stored = () => { try { return JSON.parse(fs.readFileSync(config, 'utf8')).prefs || {}; } catch (_) { return {}; } };
  let s = await launch(APP, path.join(root, 'normal.html'), root);
  const tag = () => s.toolbar.evaluate(() => { const z = document.getElementById('zoomtag'); return z.hidden ? '' : z.textContent; });
  try {
    await until(() => s.canvas.$('p'));
    // 1. Ctrl+`+` con el foco en el lienzo.
    await s.canvas.click('h1');
    await s.canvas.keyboard.press('Control+Equal');
    ok('Ctrl+`+` en el lienzo: canvas_zoom 110', !!(await until(() => stored().canvas_zoom === 110, 4000)), JSON.stringify(stored().canvas_zoom));
    // 2. Desde la vista de código: 120, y su letra no cambia (el zoom es solo del lienzo).
    await s.code.focus('#src');
    const font = () => s.code.evaluate(() => [getComputedStyle(document.getElementById('src')).fontSize, innerWidth]);
    const before = await font();
    await s.code.keyboard.press('Control+Equal');
    ok('Ctrl+`+` en la vista de código: canvas_zoom 120', !!(await until(() => stored().canvas_zoom === 120, 4000)), JSON.stringify(stored().canvas_zoom));
    ok('…y la letra y el ancho de la vista de código no cambian', JSON.stringify(await font()) === JSON.stringify(before), JSON.stringify([before, await font()]));
    // 3. Al 150 %, un clic en el centro de un <p> lo selecciona a él: el recuadro coincide con el elemento.
    for (const want of [130, 140, 150]) {
      await s.code.keyboard.press('Control+Equal');
      await until(() => stored().canvas_zoom === want, 4000);
    }
    ok('hasta 150 %', stored().canvas_zoom === 150, JSON.stringify(stored().canvas_zoom));
    await sleep(500);
    await s.canvas.click('p');
    const measure = () => s.canvas.evaluate(() => {
      const o = [...document.querySelectorAll('[data-tk-overlay]')].find((x) => x.style.outline);
      const p = document.querySelector('p');
      if (!o || o.style.display === 'none') return null;
      const a = o.getBoundingClientRect(), b = p.getBoundingClientRect();
      const d = Math.max(Math.abs(a.left - b.left), Math.abs(a.top - b.top), Math.abs(a.width - b.width), Math.abs(a.height - b.height));
      return d <= 3 ? 'coincide' : 'diferencia ' + d;
    });
    // El recuadro puede ser aún el de lo elegido antes: se espera a que llegue a su sitio.
    let overlay = null;
    await until(async () => { overlay = await measure(); return overlay === 'coincide'; }, 4000);
    ok('al 150 %, clic en el <p>: el recuadro coincide con el elemento', overlay === 'coincide', String(overlay));
    ok('…y el panel muestra un p seleccionado', !!(await until(() => s.panel.evaluate(() => /\bp\b/.test(document.body.innerText)), 4000)));
    // 4. La franja lo dice (el número; el espacio antes de `%` depende del idioma).
    ok('la franja de la barra muestra «150 %»', !!(await until(async () => /150\s?%/.test(await tag()), 4000)), await tag());
    // 5. Ctrl+0 vuelve a 100 y la franja deja de mostrarlo.
    await s.code.focus('#src');
    await s.code.keyboard.press('Control+Digit0');
    ok('Ctrl+0: canvas_zoom vuelve a 100', !!(await until(() => stored().canvas_zoom === 100, 4000)), JSON.stringify(stored().canvas_zoom));
    ok('…y la franja ya no lo muestra', !!(await until(async () => (await tag()) === '', 4000)), await tag());
    // 5b. El `+` del teclado numérico.
    await s.canvas.click('h1');
    await s.canvas.keyboard.press('Control+NumpadAdd');
    ok('Ctrl + `+` del teclado numérico: canvas_zoom 110', !!(await until(() => stored().canvas_zoom === 110, 4000)), JSON.stringify(stored().canvas_zoom));
    // 5c. Ctrl + rueda sobre el lienzo, tres pasos: se ve enseguida y `config.json` se escribe al pararse.
    const wheel = await s.canvas.context().newCDPSession(s.canvas);
    try {
      for (let i = 0; i < 3; i++) {
        if (i) await sleep(120);
        await wheel.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: 40, y: 40, deltaX: 0, deltaY: -120, modifiers: 2 });
      }
    } finally { await wheel.detach(); }
    const justAfter = stored().canvas_zoom;
    ok('Ctrl + rueda: justo después del último paso, config.json aún guarda 110', justAfter === 110, JSON.stringify(justAfter));
    await sleep(800);
    ok('…y a los 800 ms guarda 140', stored().canvas_zoom === 140, JSON.stringify(stored().canvas_zoom));
    ok('…y la franja muestra 140', /140\s?%/.test(await tag()), await tag());
    // 5d. Vista → Zoom → Alejar, con clics.
    await sleep(500);
    await openMenu(s, 'view');
    await s.popup.waitForSelector('#m-view:not([hidden])');
    await s.popup.click('#m-view [data-sub="zoom"]');
    await s.popup.waitForSelector('#sub-zoom:not([hidden])');
    await s.popup.click('#sub-zoom [data-step="-1"]');
    ok('Vista → Zoom → Alejar: canvas_zoom 130', !!(await until(() => stored().canvas_zoom === 130, 4000)), JSON.stringify(stored().canvas_zoom));
    // 6. Vista → Código primero: en «abajo» el código pasa arriba y se recuerda al reiniciar.
    // Dónde está cada vista en la ventana: la posición que le dio `boxes`, vía CDP (`screenY` no se
    // actualiza). La sesión se cierra cada vez.
    const bounds = async (page) => {
      const cdp = await page.context().newCDPSession(page);
      try { return (await cdp.send('Browser.getWindowForTarget')).bounds; } finally { await cdp.detach(); }
    };
    const top = async (page) => (await bounds(page)).top;
    const codeIsAbove = async () => (await top(s.code)) < (await top(s.canvas));
    ok('de serie, en «abajo» el código va debajo del lienzo', !(await codeIsAbove()), JSON.stringify([await top(s.code), await top(s.canvas)]));
    await sleep(500);
    await openMenu(s, 'view');
    await s.popup.waitForSelector('#m-view:not([hidden])');
    ok('Vista → Código primero empieza sin marcar', (await s.popup.getAttribute('#codefirst-toggle', 'aria-checked')) === 'false');
    await s.popup.click('#codefirst-toggle');
    ok('Vista → Código primero: el código pasa arriba', !!(await until(codeIsAbove, 4000)), JSON.stringify([await top(s.code), await top(s.canvas)]));
    ok('…y config.json guarda code_first', !!(await until(() => stored().code_first === true, 4000)));
    await close(s);
    s = await launch(APP, path.join(root, 'normal.html'), root);
    ok('al reiniciar, el código sigue arriba', !!(await until(codeIsAbove, 4000)), JSON.stringify([await top(s.code), await top(s.canvas)]));
    // 7. En «al lado», con «Código primero», el código queda a la izquierda del lienzo; sin él, a la derecha.
    const left = async (page) => (await bounds(page)).left;
    const codeIsLeft = async () => (await left(s.code)) < (await left(s.canvas));
    await s.popup.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'SetLayout', layout: 'side' })));
    ok('al lado con «Código primero»: el código va a la izquierda', !!(await until(codeIsLeft, 4000)), JSON.stringify([await left(s.code), await left(s.canvas)]));
    await openMenu(s, 'view');
    await s.popup.waitForSelector('#m-view:not([hidden])');
    await s.popup.click('#codefirst-toggle');
    ok('…y sin «Código primero», a la derecha', !!(await until(async () => !(await codeIsLeft()), 4000)), JSON.stringify([await left(s.code), await left(s.canvas)]));
    // Los anchos de 414 y 1280: en Vista, y en la barra marcan el botón de móvil o el de escritorio.
    const mobile = () => s.toolbar.$eval('#viewport [data-width="375"]', (b) => [b.getAttribute('aria-checked'), b.title]);
    const clip = () => s.toolbar.evaluate(() => { const c = document.getElementById('cliptag'); return c.hidden ? '' : c.textContent; });
    await s.popup.keyboard.press('Escape');
    await s.popup.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'SetLayout', layout: 'below' })));
    await sleep(400);
    await openMenu(s, 'view');
    await s.popup.waitForSelector('#m-view:not([hidden])');
    await s.popup.click('#m-view [data-sub="viewport"]');
    await s.popup.click('#sub-viewport [data-value="414"]');
    ok('Vista → Ancho de prueba → 414: el lienzo mide 414', !!(await until(async () => (await s.canvas.evaluate(() => innerWidth)) === 414, 4000)), String(await s.canvas.evaluate(() => innerWidth)));
    const m = await mobile();
    ok('…el botón de móvil queda marcado y su ayuda dice 414', m[0] === 'true' && /414 px/.test(m[1]), JSON.stringify(m));
    await s.popup.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'SetLayout', layout: 'side' })));
    await s.popup.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'SetViewport', width: 1280 })));
    ok('1280 al lado, donde no cabe: sale el aviso de recorte', !!(await until(async () => /^1280 px/.test(await clip()), 4000)), await clip());
    const desk = await s.toolbar.$eval('#viewport [data-width="1024"]', (b) => [b.getAttribute('aria-checked'), b.title]);
    ok('…y marca el botón de escritorio, con 1280 en su ayuda', desk[0] === 'true' && /1280 px/.test(desk[1]), JSON.stringify(desk));
    ok('…y el de móvil vuelve a decir 375', /375 px/.test((await mobile())[1]), JSON.stringify(await mobile()));
    await s.popup.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'SetViewport', width: null })));
  } finally { await close(s); }
}

// Escala al 160 % con la ventana en su tamaño mínimo: ni la barra, ni los menús, ni el panel se
// salen de su zona.
async function scenarioScale(root) {
  console.log('\n● Escala al 160 % con la ventana mínima (normal.html)');
  // La escala se deja escrita antes de arrancar: así la ventana nace con el mínimo ya ampliado.
  fs.mkdirSync(path.join(APP_DIR, 'data'), { recursive: true });
  fs.writeFileSync(path.join(APP_DIR, 'data', 'config.json'), JSON.stringify({ prefs: { ui_scale: 160 } }));
  const s = await launch(APP, path.join(root, 'normal.html'), root);
  // Los controles de una vista que quedan, en parte o del todo, fuera de ella (con 1 px de holgura).
  // A lo ancho, el control mismo. A lo alto, el control, salvo que viva en una zona que se desplaza
  // (lo de abajo se alcanza con la rueda o el teclado): entonces cuenta esa zona. Esa zona solo se
  // desplaza en vertical: a lo ancho, el control tiene que caber en lo que se ve de ella.
  const outside = (page, sel) => page.evaluate((q) => {
    const scroller = (e) => {
      for (let p = e.parentElement; p && p !== document.body && p !== document.documentElement; p = p.parentElement) {
        if (/(auto|scroll)/.test(getComputedStyle(p).overflowY) && p.scrollHeight > p.clientHeight + 1) return p;
      }
      return null;
    };
    return [...document.querySelectorAll(q)]
      .filter((e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0 && e.getClientRects().length; })
      .filter((e) => {
        const r = e.getBoundingClientRect(), z = scroller(e), v = z ? z.getBoundingClientRect() : r;
        const wide = z && r.right > v.left + z.clientLeft + z.clientWidth + 1;
        return r.left < -1 || r.right > innerWidth + 1 || wide || v.top < -1 || v.bottom > innerHeight + 1;
      })
      .map((e) => (e.id || e.dataset.menu || e.textContent.trim().slice(0, 20)) + ' ' + JSON.stringify(e.getBoundingClientRect().toJSON()) + ' en ' + innerWidth + 'x' + innerHeight);
  }, sel);
  try {
    await until(() => s.canvas.$('h1'));
    // 1. La ventana, en su tamaño mínimo (760 × 480 por la escala): `resize.ps1` lo fija exacto.
    const got = await new Promise((resolve) => {
      const ps = spawn('powershell.exe', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', path.join(__dirname, 'resize.ps1'), '-ProcessId', String(s.app.pid), '-LogicalWidth', String(760 * 1.6), '-LogicalHeight', String(480 * 1.6)], { stdio: ['ignore', 'pipe', 'pipe'] });
      let out = '';
      ps.stdout.on('data', (d) => { out += d; });
      ps.stderr.on('data', (d) => { out += d; });
      ps.on('close', (code) => resolve({ code, out: out.trim() }));
    });
    if (got.code !== 0) throw new Error('resize.ps1 no pudo fijar el tamaño de la ventana (código ' + got.code + '): ' + got.out);
    await sleep(800);
    // Con la escala al 160 % el mínimo es 760 × 480 lógicos por 1,6, y la barra los ve divididos por 1,6.
    const width = await until(async () => { const w = await s.toolbar.evaluate(() => innerWidth); return Math.abs(w - 760) <= 3 && w; }, 4000);
    ok('la ventana llega a su tamaño mínimo (la barra ve 760 px de ancho)', !!width, got.out + ' · ancho ' + (await s.toolbar.evaluate(() => innerWidth)));
    // 2. La barra: la fila de menús, el selector de ancho y la franja de avisos.
    const bar = await outside(s.toolbar, '#bar button, #status, #status span');
    ok('la barra no tiene controles fuera de su zona', bar.length === 0, bar.join(' | '));
    ok('…ni desbordamiento horizontal', await s.toolbar.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth && document.body.scrollWidth <= document.body.clientWidth));
    // 3. Cada menú abierto.
    for (const name of ['file', 'edit', 'search', 'tags', 'snippets', 'view', 'review', 'help']) {
      await openMenu(s, name);
      await s.popup.waitForSelector('#m-' + name + ':not([hidden])', { timeout: 4000 }).catch(() => {});
      await sleep(400);
      const bad = await outside(s.popup, '#m-' + name + ' button, #m-' + name + ' input, #m-' + name + ' select');
      ok('menú ' + name + ': ningún control fuera de su zona', bad.length === 0, bad.join(' | '));
      ok('menú ' + name + ': sin desbordamiento horizontal', await s.popup.evaluate((n) => { const m = document.getElementById('m-' + n), l = m.querySelector('.list') || m; return m.scrollWidth <= m.clientWidth + 1 && l.scrollWidth <= l.clientWidth + 1 && document.documentElement.scrollWidth <= document.documentElement.clientWidth; }, name));
      await s.popup.keyboard.press('Escape');
      await sleep(300);
      if (await s.popup.evaluate((n) => !document.getElementById('m-' + n).hidden, name)) { await openMenu(s, name); await sleep(300); }
    }
    // 3b. El submenú más largo de Etiquetas, abierto con el teclado: no baja de la ventana y, si no
    // cabe, se desplaza.
    await openMenu(s, 'tags');
    await s.popup.waitForSelector('#m-tags:not([hidden])', { timeout: 4000 }).catch(() => {});
    await sleep(300);
    // El submenú con más opciones y el camino hasta él: la posición de su opción en la lista (y en
    // el submenú de su categoría, si es un grupo).
    const longest = await s.popup.evaluate(() => {
      const menu = document.getElementById('m-tags');
      const opts = (box) => [...box.querySelectorAll(':scope > .item')].filter((n) => !n.disabled);
      let best = null;
      menu.querySelectorAll('.sublist').forEach((sub) => {
        const n = sub.querySelectorAll(':scope > .item').length;
        if (!best || n > best.n) best = { id: sub.id, n };
      });
      const path = [];
      for (let name = best.id.slice(4); name; name = (/^(t\d+)g\d+$/.exec(name) || [])[1]) {
        const item = menu.querySelector('.item.sub[data-sub="' + name + '"]');
        path.unshift(opts(item.parentElement).indexOf(item));
      }
      return { id: best.id, n: best.n, path };
    });
    await s.popup.keyboard.press('ArrowDown'); // la primera opción
    for (const [depth, index] of longest.path.entries()) {
      for (let i = 0; i < index; i++) await s.popup.keyboard.press('ArrowDown');
      await s.popup.keyboard.press('ArrowRight');
      if (depth < longest.path.length - 1) await sleep(100);
    }
    await sleep(400);
    const sub = await s.popup.evaluate((id) => {
      const e = document.getElementById(id), r = e.getBoundingClientRect();
      return { open: !e.hidden, focus: e.contains(document.activeElement), bottom: r.bottom, scroll: e.scrollHeight > e.clientHeight + 1, overflow: getComputedStyle(e).overflowY, wide: e.scrollWidth > e.clientWidth + 1 };
    }, longest.id);
    ok('Etiquetas: el submenú más largo (' + longest.id + ', ' + longest.n + ' opciones) se abre con el teclado', sub.open && sub.focus, JSON.stringify(sub));
    // De px CSS de la vista de menús a px físicos: la barra ve el ancho entero de la ventana. La
    // vista de menús empieza bajo la fila de menús (38 px CSS).
    const [physW, physH] = got.out.split(' ')[0].split('x').map(Number);
    const ratio = physW / (await s.toolbar.evaluate(() => innerWidth));
    ok('…su borde inferior no pasa del alto de la ventana', (38 + sub.bottom) * ratio <= physH + 1, ((38 + sub.bottom) * ratio).toFixed(1) + ' de ' + physH);
    ok('…si no cabe entero, se desplaza (y sin desbordar a lo ancho)', (!sub.scroll || sub.overflow === 'auto') && !sub.wide, JSON.stringify(sub));
    if (sub.scroll) {
      const moved = await s.popup.evaluate((id) => { const e = document.getElementById(id); e.scrollTop = e.scrollHeight; return e.scrollTop > 0; }, longest.id);
      ok('…y desplazándolo se llega a la última opción', moved);
    }
    const subBad = await outside(s.popup, '#' + longest.id + ' .item');
    ok('…ninguna de sus opciones queda fuera de su zona', subBad.length === 0, subBad.slice(0, 4).join(' | '));
    // Al desplazar la lista, el submenú sigue a su opción (y no sube por encima del menú).
    const subTop = () => s.popup.evaluate((id) => document.getElementById(id).offsetTop, longest.id);
    const top0 = await subTop();
    await s.popup.evaluate(() => { document.querySelector('#m-tags .list').scrollTop = 20; });
    await sleep(200);
    const top1 = await subTop();
    await s.popup.evaluate(() => { document.querySelector('#m-tags .list').scrollTop = 0; });
    await sleep(200);
    ok('…y al desplazar la lista sigue a su opción, sin subir de 0', top1 === Math.max(0, top0 - 20) && (await subTop()) === top0, [top0, top1].join(' → '));
    // Con menos alto del que necesita (como al encoger la ventana con el menú abierto), el submenú
    // se queda dentro y se desplaza; con el alto de verdad, vuelve a estar entero.
    const short = await s.popup.evaluate((id) => {
      window.__popup.room(120);
      const e = document.getElementById(id), r = e.getBoundingClientRect();
      const res = { bottom: r.bottom, top: r.top, overflow: getComputedStyle(e).overflowY, scroll: e.scrollHeight > e.clientHeight + 1, wide: e.scrollWidth > e.clientWidth + 1 };
      e.scrollTop = e.scrollHeight;
      const items = e.querySelectorAll(':scope > .item'), last = items[items.length - 1].getBoundingClientRect();
      res.lastVisible = e.scrollTop > 0 && last.bottom <= r.bottom + 1;
      return res;
    }, longest.id);
    ok('…con 120 px de alto, cabe en ellos y se desplaza hasta la última opción', short.top >= 0 && short.bottom <= 120 && short.overflow === 'auto' && short.scroll && short.lastVisible && !short.wide, JSON.stringify(short));
    const back = await s.popup.evaluate((args) => {
      window.__popup.room(args.room);
      const e = document.getElementById(args.id);
      return !e.classList.contains('tall') && e.scrollHeight <= e.clientHeight + 1;
    }, { id: longest.id, room: physH / ratio - 38 });
    ok('…y con el alto de la ventana vuelve a verse entero', back);
    await s.popup.keyboard.press('Escape');
    await sleep(300);
    // 4. El panel: sin desbordamiento horizontal y sus controles dentro.
    const panel = await outside(s.panel, 'button, input, select, summary');
    ok('el panel no tiene controles fuera de su zona', panel.length === 0, panel.slice(0, 6).join(' | '));
    ok('…ni desbordamiento horizontal', await s.panel.evaluate(() => { const m = document.querySelector('main'); return m.scrollWidth <= m.clientWidth && document.documentElement.scrollWidth <= document.documentElement.clientWidth; }));
  } finally { await close(s); }
}

// La fila de pestañas de páginas y archivos de la franja superior: abrir varias páginas, volver a
// una con su selección y su desplazamiento, un cambio de hoja hecho desde otra página, Ctrl+Tab, el
// clic central y el botón +.
async function scenarioTabs(root) {
  console.log('\n● Fila de pestañas (index.html, contacto.html)');
  fs.writeFileSync(path.join(root, 'index.html'), '<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>Inicio</title>\n'
    + '<link rel="stylesheet" href="css/main.css">\n<script src="js/falta.js"></script>\n<link rel="stylesheet" href="./css/main.css">\n</head>\n<body>\n<h1 class="titulo">Inicio</h1>\n<p id="fin">Texto</p>\n'
    + '<div style="height:3000px"></div>\n<p id="pie">Pie</p>\n</body>\n</html>\n');
  fs.writeFileSync(path.join(root, 'contacto.html'), '<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>Contacto</title>\n'
    + '<link rel="stylesheet" href="css/main.css">\n</head>\n<body>\n<h2>Contacto</h2>\n</body>\n</html>\n');
  const s = await launch(APP, path.join(root, 'index.html'), root);
  const post = (msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
  const titleColor = () => s.canvas.$eval('h1.titulo', (h) => getComputedStyle(h).color).catch(() => '');
  const scrollY = () => s.canvas.evaluate(() => Math.round(window.scrollY)).catch(() => -1);
  const names = async () => (await codeTabs(s)).map((t) => t.replace(/[●×]/g, ''));
  try {
    await until(() => s.canvas.$('p#fin'));
    ok('al abrir index.html hay una pestaña de página', (await names()).join() === 'index.html', (await names()).join());
    ok('…y la fila ya no está en la vista de código', !(await s.code.$('#tabs')));

    // La fila de enlazados: la hoja y el script que la página enlaza; el que no existe, en rojo. La
    // hoja también está enlazada como ./css/main.css: es el mismo archivo y sale una sola vez.
    const linkedNames = () => s.toolbar.$$eval('#linkedfiles button', (bs) => bs.map((b) => b.textContent)).catch(() => []);
    ok('la fila de enlazados lista css/main.css y js/falta.js (./css/main.css, repetida, no sale dos veces)', await until(async () => (await linkedNames()).join() === 'css/main.css,js/falta.js', 4000), (await linkedNames()).join());
    const rowBox = () => s.toolbar.evaluate(() => {
      const r = (id) => document.getElementById(id).getBoundingClientRect();
      return { row: r('linked').height, tabsBottom: r('tabrow').bottom, rowTop: r('linked').top, statusTop: r('status').top, statusH: r('status').height, view: window.innerHeight };
    });
    const box = await rowBox();
    ok('…la fila mide 24 px, bajo las pestañas, y la franja de avisos sigue entera', box.row === 24 && Math.abs(box.rowTop - box.tabsBottom) <= 1 && box.statusH >= 22 && box.statusTop + box.statusH <= box.view + 1, JSON.stringify(box));
    ok('…el archivo que no existe va en rojo y el que existe no', await s.toolbar.evaluate(() => {
      const [a, b] = [...document.querySelectorAll('#linkedfiles button')];
      const red = getComputedStyle(document.documentElement).getPropertyValue('--danger').trim();
      return !a.classList.contains('missing') && b.classList.contains('missing') && getComputedStyle(b).color !== getComputedStyle(a).color && red !== '';
    }));
    await s.toolbar.click('#linkedfiles button.missing', { force: true });
    await sleep(500);
    ok('clic en el que falta: no hace nada (sigue una sola pestaña)', (await names()).join() === 'index.html', (await names()).join());

    // Abrir contacto.html desde Archivos: segunda pestaña de página, y el lienzo la muestra.
    await post({ type: 'OpenPath', path: 'contacto.html' });
    await until(() => s.canvas.$('h2'));
    ok('abrir contacto.html desde Archivos: dos pestañas de página', (await names()).join() === 'index.html,contacto.html', (await names()).join());
    ok('…la activa es contacto.html', (await s.toolbar.$eval('#tabs .tab.active', (t) => t.textContent)).includes('contacto.html'));

    // Selección y desplazamiento de index.html: se conservan al ir a contacto.html y volver.
    await showFileTab(s, 'index.html');
    await until(() => s.canvas.$('p#fin'));
    await s.canvas.click('p#fin');
    ok('seleccionar un elemento en index.html', await until(async () => (await domSelected(s)) === 'p#fin'), await domSelected(s));
    await s.canvas.evaluate(() => window.scrollTo(0, 500));
    await until(async () => (await scrollY()) === 500, 3000);
    await sleep(500);   // el lienzo informa de su desplazamiento
    await showFileTab(s, 'contacto.html');
    await until(() => s.canvas.$('h2'));
    ok('contacto.html no hereda la selección de index.html', (await domSelected(s)) !== 'p#fin', await domSelected(s));
    await showFileTab(s, 'index.html');
    await until(() => s.canvas.$('p#fin'));
    ok('al volver a index.html la selección sigue', await until(async () => (await domSelected(s)) === 'p#fin', 4000), await domSelected(s));
    ok('…y el lienzo recupera su desplazamiento', await until(async () => Math.abs((await scrollY()) - 500) <= 2, 4000), String(await scrollY()));

    // Renombrar desde Archivos una página abierta inactiva (nadie la enlaza: sin diálogo): su pestaña
    // pasa al nombre nuevo y su ruta también (al guardarla no se recrearía el archivo viejo).
    const tabTitle = (n) => s.toolbar.$$eval('#tabs .tab', (ts, n) => (ts.find((t) => t.textContent.includes(n)) || {}).title || '', n);
    await post({ type: 'RenamePath', path: 'contacto.html', new_name: 'contact.html' });
    ok('renombrar contacto.html (inactiva) desde Archivos: su pestaña pasa a contact.html',
      await until(async () => (await names()).join() === 'index.html,contact.html' && fs.existsSync(path.join(root, 'contact.html')), 4000), (await names()).join());
    ok('…con la ruta nueva', /[\\/]contact\.html/.test(await tabTitle('contact.html')), await tabTitle('contact.html'));
    await post({ type: 'RenamePath', path: 'contact.html', new_name: 'contacto.html' });
    ok('…y de vuelta a contacto.html', await until(async () => (await names()).join() === 'index.html,contacto.html' && /[\\/]contacto\.html/.test(await tabTitle('contacto.html')), 4000), (await names()).join());

    // Abrir una hoja y cambiar un color estando en contacto.html: index.html lo muestra al volver.
    await s.toolbar.click('#linkedfiles button:has-text("css/main.css")');
    await until(async () => (await names()).includes('main.css'));
    ok('clic en css/main.css de la fila de enlazados: abrir css/main.css añade una pestaña de archivo tras las páginas', (await names()).join() === 'index.html,contacto.html,main.css', (await names()).join());
    await showFileTab(s, 'contacto.html');
    await until(() => s.canvas.$('h2'));
    await post({ type: 'SetFileDecl', path: 'css/main.css', rule: 0, name: 'color', value: '#ff0000' });
    await until(async () => (await codeTabs(s)).some((x) => x.includes('main.css') && x.includes('●')), 4000);
    ok('el cambio de la hoja deja su pestaña con el punto de cambios', (await codeTabs(s)).some((x) => x.includes('main.css') && x.includes('●')));
    await showFileTab(s, 'index.html');
    ok('index.html muestra el color nuevo de la hoja al volver', await until(async () => (await titleColor()) === 'rgb(255, 0, 0)', 4000), await titleColor());

    // Ctrl+Tab recorre la fila (circular) y Ctrl+Mayús+Tab al revés.
    const active = () => s.toolbar.$eval('#tabs .tab.active', (t) => t.textContent.replace(/[●×]/g, '')).catch(() => '');
    await s.toolbar.focus('#tabs .tab.active');
    await s.toolbar.keyboard.press('Control+Tab');
    ok('Ctrl+Tab pasa a la pestaña siguiente', await until(async () => (await active()) === 'contacto.html', 3000), await active());
    await s.toolbar.keyboard.press('Control+Tab');
    ok('…y a la siguiente (la hoja)', await until(async () => (await active()) === 'main.css', 3000), await active());
    await s.toolbar.keyboard.press('Control+Tab');
    ok('…y tras la última vuelve a la primera', await until(async () => (await active()) === 'index.html', 3000), await active());
    await s.toolbar.keyboard.press('Control+Shift+Tab');
    ok('Ctrl+Mayús+Tab va a la anterior (circular)', await until(async () => (await active()) === 'main.css', 3000), await active());

    // El clic central cierra una pestaña sin cambios (contacto.html).
    await s.toolbar.click('#tabs .tab:has-text("contacto.html")', { button: 'middle' });
    ok('el clic central cierra la pestaña', await until(async () => (await names()).join() === 'index.html,main.css', 3000), (await names()).join());

    // Cerrar una pestaña con cambios abre la pregunta nativa Guardar / No guardar / Cancelar, que
    // aquí no se puede contestar: lo que sigue solo cierra pestañas sin cambios.
    const dirtyTab = async (n) => (await codeTabs(s)).some((x) => x.includes(n) && x.includes('●'));
    const statusText = () => s.toolbar.textContent('#status');
    const indexFile = path.join(root, 'index.html');
    const cssFile = path.join(root, 'css', 'main.css');

    // Ctrl+Tab con un texto a medio escribir en el lienzo: primero llega la edición, luego el cambio
    // de pestaña; la página queda con cambios y no se pierde lo escrito.
    await showFileTab(s, 'index.html');
    await until(async () => (await active()) === 'index.html', 3000);
    await s.canvas.dblclick('h1.titulo');
    await s.canvas.keyboard.press('Control+a');
    await s.canvas.keyboard.type('Nuevo');
    await s.canvas.keyboard.press('Control+Tab');
    ok('Ctrl+Tab con un texto a medio escribir: pasa a la hoja y la página queda con cambios',
      await until(async () => (await active()) === 'main.css' && (await dirtyTab('index.html')), 4000), (await codeTabs(s)).join(' | '));
    await showFileTab(s, 'index.html');
    ok('…y lo escrito llegó al documento', await until(async () => (await codeText(s)).includes('Nuevo'), 3000));

    // Clic en la hoja enlazada con su pestaña ya abierta: la activa, sin duplicarla.
    await s.toolbar.click('#linkedfiles button:has-text("css/main.css")');
    ok('clic en una hoja enlazada ya abierta: activa su pestaña sin duplicarla', await until(async () => (await active()) === 'main.css' && (await names()).join() === 'index.html,main.css', 3000), (await names()).join() + ' / ' + await active());
    ok('…y la fila sigue con la página activa (el código no la cambia)', (await linkedNames()).join() === 'css/main.css,js/falta.js', (await linkedNames()).join());

    // Ctrl+S guarda la pestaña activa, y solo ella: la hoja, no la página.
    await s.toolbar.focus('#tabs .tab.active');
    await s.toolbar.keyboard.press('Control+s');
    ok('Ctrl+S con la hoja activa la guarda', await until(() => fs.readFileSync(cssFile, 'utf8').includes('#ff0000'), 4000), fs.readFileSync(cssFile, 'utf8'));
    ok('…y solo la hoja: su punto se va, y la página sigue con cambios y sin escribir',
      await until(async () => !(await dirtyTab('main.css')), 3000) && await dirtyTab('index.html') && !fs.readFileSync(indexFile, 'utf8').includes('Nuevo'),
      (await codeTabs(s)).join(' | '));
    ok('…y el aviso nombra la hoja', /main\.css/.test(await statusText()), await statusText());

    // Ctrl+W con la hoja ya guardada: se cierra sin preguntar.
    await s.toolbar.keyboard.press('Control+w');
    ok('Ctrl+W con la hoja guardada la cierra sin preguntar', await until(async () => (await names()).join() === 'index.html', 3000), (await names()).join());

    // Guardar todo (Ctrl+Alt+S): la página y la hoja, que vuelve a tener cambios desde el panel.
    await post({ type: 'SetFileDecl', path: 'css/main.css', rule: 0, name: 'color', value: '#00ff00' });
    ok('(la hoja vuelve a tener cambios)', await until(() => dirtyTab('main.css'), 4000), (await codeTabs(s)).join(' | '));
    await s.toolbar.focus('#tabs .tab.active');
    await s.toolbar.keyboard.press('Control+Alt+s');
    ok('Guardar todo (Ctrl+Alt+S) escribe la página y la hoja',
      await until(() => fs.readFileSync(indexFile, 'utf8').includes('Nuevo') && fs.readFileSync(cssFile, 'utf8').includes('#00ff00'), 5000),
      JSON.stringify([fs.readFileSync(indexFile, 'utf8').includes('Nuevo'), fs.readFileSync(cssFile, 'utf8')]));
    ok('…y no queda ninguna pestaña con cambios', await until(async () => !(await codeTabs(s)).some((x) => x.includes('●')), 3000), (await codeTabs(s)).join(' | '));
    ok('…con el aviso de cuántos archivos guardó', await until(async () => /Guardado todo: 2/.test(await statusText()), 3000), await statusText());
    await s.toolbar.keyboard.press('Control+Alt+s');
    ok('Guardar todo sin nada pendiente lo dice (no «0 archivos»)', await until(async () => /Nada que guardar/.test(await statusText()), 3000), await statusText());
    ok('Archivo tiene Guardar todo, tras Guardar como, con su atajo', await s.popup.evaluate(() => {
      const b = document.querySelector('#m-file [data-msg="SaveAll"]');
      return !!b && b.previousElementSibling.dataset.msg === 'SaveAs' && b.querySelector('kbd').textContent === 'Ctrl+Alt+S';
    }));

    // El botón + abre el diálogo Nuevo; elegir una maqueta añade «Sin título 1».
    await s.toolbar.click('#newtab');
    ok('el botón + abre el diálogo Nuevo', await until(() => s.popup.evaluate(() => !document.getElementById('m-start').hidden), 3000));
    await s.popup.locator('#m-start .item.starter').nth(0).click();
    ok('…y la maqueta elegida es una página «Sin título 1» en la fila', await until(async () => (await names()).includes('Sin título 1'), 4000), (await names()).join());
    ok('una página sin enlazados no deja la fila: oculta y la franja vuelve a su alto', await until(async () => (await s.toolbar.evaluate(() => document.getElementById('linked').hidden && document.getElementById('linked').getBoundingClientRect().height === 0)), 3000));
    ok('…y al volver a index.html la fila reaparece', await (async () => { await showFileTab(s, 'index.html'); return until(async () => (await linkedNames()).join() === 'css/main.css,js/falta.js', 3000); })());
    await showFileTab(s, 'Sin título 1');
    ok('…con «Sin guardar todavía» de descripción', (await s.toolbar.$$eval('#tabs .tab', (ts) => ts.some((t) => t.textContent.includes('Sin título 1') && t.title.startsWith('Sin guardar todavía')))));
  } finally { await close(s); }
  await scenarioTabsSession(root);
}

// La sesión: las pestañas con archivo se guardan en config.json con cada cambio de la fila y se
// reabren al arrancar con la misma activa; las páginas sin guardar no entran; un archivo que ya no
// existe se omite con aviso; el argumento se añade como pestaña activa. Sigue a `scenarioTabs`: la
// copia portable guarda su config.json en `data/` (no toca la del usuario) y su sesión de la parte
// anterior (index.html y «Sin título 1») ya está escrita.
async function scenarioTabsSession(root) {
  console.log('\n● Sesión de pestañas');
  const config = path.join(APP_DIR, 'data', 'config.json');
  const session = () => { try { return JSON.parse(fs.readFileSync(config, 'utf8')).session || { tabs: [] }; } catch (_) { return { tabs: [] }; } };
  const base = (p) => path.basename(p.path);
  const summary = () => session().tabs.map(base).join() + ' / ' + session().active;
  const first = session();
  ok('la sesión guardada no incluye las páginas sin guardar («Sin título 1»)', first.tabs.map(base).join() === 'index.html,main.css' && first.active === 1, summary());
  const sameRoot = (t) => !!t.root && t.root.toLowerCase() === root.toLowerCase();
  ok('…cada pestaña guarda la raíz del sitio (la página y también la hoja)', first.tabs.length === 2 && sameRoot(first.tabs[0]) && sameRoot(first.tabs[1]), JSON.stringify(first.tabs));

  // Arrancar sin argumento reabre index.html y la hoja; se abre contacto.html (tras la hoja) y queda activa.
  let s = await launch(APP, null, root);
  const names = async () => (await codeTabs(s)).map((t) => t.replace(/[●×]/g, ''));
  const active = () => s.toolbar.$eval('#tabs .tab.active', (t) => t.textContent.replace(/[●×]/g, '')).catch(() => '');
  const status = () => s.toolbar.textContent('#status');
  try {
    ok('sin argumento se reabren las pestañas de la sesión (index.html y la hoja)', await until(async () => (await names()).join() === 'index.html,main.css', 6000), (await names()).join());
    ok('…sin pantalla de inicio', await s.popup.evaluate(() => document.getElementById('m-start').hidden));
    await s.panel.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'OpenPath', path: 'contacto.html' })));
    await until(() => s.canvas.$('h2'));
    await until(async () => (await active()) === 'contacto.html');
    ok('la sesión se guarda al cambiar la fila: las tres con archivo y la activa (contacto.html)',
      await until(() => summary() === 'index.html,main.css,contacto.html / 2', 4000), summary());
  } finally { await close(s); }

  // Arrancar de nuevo: mismas pestañas y misma activa.
  s = await launch(APP, null, root);
  const names2 = async () => (await codeTabs(s)).map((t) => t.replace(/[●×]/g, ''));
  const active2 = () => s.toolbar.$eval('#tabs .tab.active', (t) => t.textContent.replace(/[●×]/g, '')).catch(() => '');
  try {
    ok('al arrancar se reabren las mismas pestañas, en su orden', await until(async () => (await names2()).join() === 'index.html,main.css,contacto.html', 6000), (await names2()).join());
    ok('…con la misma activa (contacto.html)', await until(async () => (await active2()) === 'contacto.html', 3000), await active2());
    ok('…y el lienzo muestra esa página', await until(() => s.canvas.$('h2'), 4000));
    ok('…la hoja reabierta es la del sitio (con su contenido)', await (async () => {
      await s.toolbar.click('#tabs .tab:has-text("main.css")');
      return until(async () => (await codeText(s)).includes('.titulo'), 3000);
    })());
  } finally { await close(s); }

  // Un archivo de la sesión que ya no existe se omite y se avisa; el argumento se añade como activo.
  const moved = path.join(root, 'contacto-movido.html');
  fs.renameSync(path.join(root, 'contacto.html'), moved);
  s = await launch(APP, path.join(root, 'about.html'), root);
  const names3 = async () => (await codeTabs(s)).map((t) => t.replace(/[●×]/g, ''));
  try {
    ok('un archivo de la sesión que falta se omite y el argumento se añade', await until(async () => (await names3()).join() === 'index.html,main.css,about.html', 6000), (await names3()).join());
    ok('…el argumento queda activo', await until(async () => (await s.toolbar.$eval('#tabs .tab.active', (t) => t.textContent)).includes('about.html'), 3000));
    ok('…y se avisa de cuántos faltaban (en singular)', await until(async () => /No se encontró 1 archivo de la última sesión/.test(await status()), 3000), await status());
    ok('…la sesión guardada ya no los menciona', await until(() => summary() === 'index.html,main.css,about.html / 2', 4000), summary());
  } finally {
    await close(s);
    fs.renameSync(moved, path.join(root, 'contacto.html'));
  }

  // El argumento que ya está en la sesión no duplica su pestaña: solo la activa.
  s = await launch(APP, path.join(root, 'index.html'), root);
  try {
    ok('el argumento ya abierto en la sesión no se duplica y queda activo',
      await until(async () => (await codeTabs(s)).map((t) => t.replace(/[●×]/g, '')).join() === 'index.html,main.css,about.html'
        && (await s.toolbar.$eval('#tabs .tab.active', (t) => t.textContent)).includes('index.html'), 6000),
      (await codeTabs(s)).join());
    // Se cierra index.html: la sesión empieza por la hoja, que no tiene página del lienzo delante.
    await s.toolbar.click('#tabs .tab:has-text("index.html")', { button: 'middle' });
    ok('(sin index.html, la sesión empieza por la hoja)', await until(() => session().tabs.map(base).join() === 'main.css,about.html', 4000), summary());
    ok('…y la hoja guarda la raíz del sitio', sameRoot(session().tabs[0]), JSON.stringify(session().tabs));
  } finally { await close(s); }

  // Arrancar con la hoja la primera: se reabre con la raíz guardada aunque aún no haya página.
  s = await launch(APP, null, root);
  const names4 = async () => (await codeTabs(s)).map((t) => t.replace(/[●×]/g, ''));
  try {
    ok('una hoja primera en la sesión se reabre (con su raíz), y la página detrás', await until(async () => (await names4()).join() === 'main.css,about.html', 6000), (await names4()).join() + ' / ' + await s.toolbar.textContent('#status'));
    ok('…sin aviso de que no se pudo abrir', !/No se pudo abrir/.test(await s.toolbar.textContent('#status')), await s.toolbar.textContent('#status'));
    ok('…y es la hoja del sitio (con su contenido)', await (async () => {
      await s.toolbar.click('#tabs .tab:has-text("main.css")');
      return until(async () => (await codeText(s)).includes('.titulo'), 3000);
    })());
  } finally { await close(s); }

  // La hoja del sitio sigue abierta con una página de otro sitio en el lienzo, que tiene una hoja
  // con la misma ruta: renombrar la de ese sitio no reapunta la pestaña (al guardarla la pisaría).
  const other = path.join(WORK, 'otro-sitio');
  fs.rmSync(other, { recursive: true, force: true });
  fs.mkdirSync(path.join(other, 'css'), { recursive: true });
  fs.writeFileSync(path.join(other, 'pagina.html'), '<!DOCTYPE html>\n<html lang="es"><head><meta charset="utf-8"><title>Otro</title></head><body><h3>Otro</h3></body></html>\n');
  fs.writeFileSync(path.join(other, 'css', 'main.css'), '.otro {}\n');
  s = await launch(APP, path.join(other, 'pagina.html'), other);
  const sheet = () => s.toolbar.$$eval('#tabs .tab', (ts) => ts.filter((t) => t.textContent.includes('.css')).map((t) => t.textContent.replace(/[●×]/g, '') + ' ' + t.title).join(' | '));
  try {
    await until(() => s.canvas.$('h3'));
    const before = await sheet();
    await s.panel.evaluate(() => window.ipc.postMessage(JSON.stringify({ type: 'RenamePath', path: 'css/main.css', new_name: 'nueva.css' })));
    ok('renombrar css/main.css en otro sitio lo cambia en el disco', await until(() => fs.existsSync(path.join(other, 'css', 'nueva.css')), 4000), await s.toolbar.textContent('#status'));
    await sleep(500);
    ok('…y la hoja abierta del primer sitio sigue siendo la suya', before.startsWith('main.css') && (await sheet()) === before, before + ' → ' + await sheet());
  } finally { await close(s); }
}

// Fase 22: los archivos que no son UTF-8 se abren y se guardan en su codificación.
async function scenarioEncoding(root) {
  console.log('\n● Archivos que no son UTF-8 (vieja.html)');
  const file = (rel) => path.join(root, rel);
  // Windows-1252: Latin-1 más «€» (0x80), que Node no escribe.
  const w1252 = (text) => Buffer.from(text.replace(/€/g, '\x80'), 'latin1');
  const utf16 = (text) => Buffer.from('\ufeff' + text, 'utf16le');
  const page = (cs, body) => `<!DOCTYPE html>\r\n<html lang="es"><head><meta charset="${cs}"><title>Año</title><link rel="stylesheet" href="css/vieja.css"></head>\r\n<body><h1>Niño</h1><p id="x">${body}</p></body></html>\r\n`;
  const HTML = page('iso-8859-1', 'café 5 €');
  const ASPX = '<%@ Page Language="C#" %>\r\n<html><head><title>T</title></head><body><h1>Señal</h1><p id="x">mañana 5 €</p></body></html>\r\n';
  const CSS = '/* año */\r\n#x::after { content: "»"; }\r\n';
  const WIDE = page('utf-16', 'ancha ñ 😀');
  fs.writeFileSync(file('vieja.html'), w1252(HTML));
  fs.writeFileSync(file('Vieja.aspx'), w1252(ASPX));
  fs.writeFileSync(file('css/vieja.css'), w1252(CSS));
  fs.writeFileSync(file('ancha.html'), utf16(WIDE));
  const s = await launch(APP, file('vieja.html'), root);
  const lf = (text) => text.replace(/\r\n/g, '\n');
  const status = () => s.toolbar.$eval('#status span', (e) => e.parentElement.title);
  const tag = () => s.toolbar.$eval('#enctag', (e) => (e.hidden ? '' : e.textContent));
  const post = (msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
  const shows = (text) => until(async () => (await codeText(s)) === lf(text), 5000);
  const type = async (before, text) => { await s.code.focus('#src'); await codeCaret(s, before); await s.code.evaluate((t) => document.execCommand('insertText', false, t), text); };
  const dirty = (name) => until(async () => (await codeTabs(s)).some((t) => t.includes(name) && t.includes('●')), 4000);
  const save = () => s.code.keyboard.press('Control+S');
  const onDisk = (rel, bytes) => until(() => fs.readFileSync(file(rel)).equals(bytes), 5000);
  const inCanvas = (text) => until(async () => (await s.canvas.textContent('#x')) === text, 5000);
  const convert = async () => { await sleep(500); await openMenu(s, 'file'); await s.popup.waitForSelector('#m-file:not([hidden])'); await s.popup.click('#i-utf8', { timeout: 3000 }); };
  try {
    ok('una página en Windows-1252 se abre con sus tildes y su «€»', await shows(HTML), JSON.stringify((await codeText(s)).slice(0, 200)));
    ok('…también en el lienzo', await inCanvas('café 5 €'));
    ok('…y su hoja en Windows-1252 se pinta bien', await until(() => s.canvas.$eval('#x', (e) => getComputedStyle(e, '::after').content === '"»"'), 4000));
    ok('…sin cambios por abrirla, y la barra dice su codificación', !(await codeTabs(s)).some((t) => t.includes('●')) && await until(async () => (await tag()) === 'windows-1252', 3000), await tag());

    // Editar y guardar: los demás bytes, iguales.
    await type('café', 'ñandú ');
    await dirty('vieja.html');
    await save();
    let now = HTML.replace('café', 'ñandú café');
    ok('al guardarla, solo cambia lo escrito y sigue en Windows-1252', await onDisk('vieja.html', w1252(now)), await status());

    // Lo que no cabe no se guarda.
    await type('café', '😀');
    await dirty('vieja.html');
    await save();
    ok('un emoji no se guarda: el aviso dice cuál y en qué línea', await until(async () => /😀.*línea 3.*windows-1252/.test(await status()), 4000), await status());
    ok('…el archivo queda intacto y la pestaña, con cambios', fs.readFileSync(file('vieja.html')).equals(w1252(now)) && await dirty('vieja.html'));

    // Convertir: no escribe hasta guardar, y entonces el emoji cabe.
    await convert();
    now = now.replace('café', '😀café').replace('iso-8859-1', 'utf-8');
    ok('Convertir a UTF-8 cambia la declaración y quita la etiqueta de la barra', await shows(now) && await until(async () => (await tag()) === '', 3000), await status());
    ok('…sin escribir nada todavía', fs.readFileSync(file('vieja.html')).includes(Buffer.from('iso-8859-1')) && await dirty('vieja.html'));
    ok('…y el lienzo sigue igual', await inCanvas('ñandú 😀café 5 €'));
    await s.code.focus('#src');
    await save();
    ok('…y al guardar queda en UTF-8', await onDisk('vieja.html', Buffer.from(now)), await status());
    await sleep(500);
    await openMenu(s, 'file');
    ok('en un archivo UTF-8 la orden está desactivada', await until(() => s.popup.$eval('#i-utf8', (b) => b.disabled), 3000));
    await s.popup.keyboard.press('Escape');

    // Una página de servidor.
    await post({ type: 'OpenPath', path: 'Vieja.aspx' });
    ok('un .aspx en Windows-1252 se abre', await shows(ASPX) && await inCanvas('mañana 5 €'), await status());
    await type('mañana', 'qué ');
    await dirty('Vieja.aspx');
    await save();
    ok('…y al guardarlo solo cambia lo escrito', await onDisk('Vieja.aspx', w1252(ASPX.replace('mañana', 'qué mañana'))), await status());

    // Una hoja, en su pestaña.
    await post({ type: 'OpenCss', path: 'css/vieja.css' });
    ok('una hoja en Windows-1252 se abre', await shows(CSS), await status());
    await type('año', 'otro ');
    await dirty('vieja.css');
    await save();
    ok('…y al guardarla sigue en Windows-1252', await onDisk('css/vieja.css', w1252(CSS.replace('año', 'otro año'))), await status());
    await convert();
    ok('convertir una hoja sin declaración la deja con cambios', await dirty('vieja.css'), await status());
    await s.code.focus('#src');
    await save();
    ok('…y al guardar queda en UTF-8 con BOM, porque no declara nada', await onDisk('css/vieja.css', Buffer.from('\ufeff' + CSS.replace('año', 'otro año'))), await status());

    // UTF-16.
    await post({ type: 'OpenPath', path: 'ancha.html' });
    ok('una página en UTF-16 se abre', await shows(WIDE) && await inCanvas('ancha ñ 😀') && await until(async () => (await tag()) === 'UTF-16LE', 3000), await tag());
    await type('ancha', 'más ');
    await dirty('ancha.html');
    await save();
    ok('…y se guarda en UTF-16, con su BOM', await onDisk('ancha.html', utf16(WIDE.replace('ancha', 'más ancha'))), await status());

    // Guardar todo dice qué archivos declaran una codificación que no es la suya.
    for (const n of ['contra1.html', 'contra2.html']) {
      fs.writeFileSync(file(n), w1252(page('iso-8859-1', 'año')));
      await post({ type: 'OpenPath', path: n });
      await shows(page('iso-8859-1', 'año'));
      await until(async () => (await s.toolbar.$eval('#tabs .tab.active', (t) => t.textContent)).includes(n), 4000);
      await s.code.focus('#src');
      await s.code.evaluate(() => { const ta = document.getElementById('src'); const at = ta.value.indexOf('iso-8859-1'); ta.setSelectionRange(at, at + 10); document.execCommand('insertText', false, 'utf-8'); });
      await dirty(n);
    }
    await post({ type: 'SaveAll' });
    ok('Guardar todo nombra los archivos que declaran otra codificación', await until(async () => /⚠(?=.*contra1\.html)(?=.*contra2\.html)/.test(await status()), 4000), await status());
    ok('…que siguen en la suya', fs.readFileSync(file('contra2.html')).equals(w1252(page('utf-8', 'año'))));

    // Editar en el lienzo un texto con entidades: las que no se tocan siguen escritas igual.
    const ENT = page('iso-8859-1', 'caf&eacute; &rarr; x');
    fs.writeFileSync(file('entidad.html'), w1252(ENT));
    await post({ type: 'OpenPath', path: 'entidad.html' });
    await shows(ENT);
    await inCanvas('café → x');
    await s.canvas.dblclick('#x');
    await until(() => s.canvas.$eval('#x', (p) => p.isContentEditable), 3000);
    await s.canvas.keyboard.press('End');
    await s.canvas.keyboard.type('yz');
    await s.canvas.evaluate(() => document.activeElement.blur());
    await dirty('entidad.html');
    await s.code.focus('#src');
    await save();
    ok('editar en el lienzo un texto con &rarr; lo deja como entidad y se guarda en Windows-1252', await onDisk('entidad.html', w1252(ENT.replace('&rarr; x', '&rarr; xyz'))), await status());

    // Buscar en el sitio: también en archivos cerrados que no son UTF-8.
    fs.writeFileSync(file('cerrada.html'), w1252(page('iso-8859-1', 'pingüino')));
    await post({ type: 'RefreshFiles' });
    await sleep(500);
    await openMenu(s, 'search');
    await s.popup.waitForSelector('#m-search:not([hidden])');
    await s.popup.fill('#sq', 'pingüino');
    ok('Buscar en el sitio encuentra texto en un archivo cerrado en Windows-1252',
      await until(async () => (await s.popup.$$eval('#sresults .rf', (x) => x.map((e) => e.textContent).join())).includes('cerrada.html'), 5000), await s.popup.textContent('#sresults'));
  } finally { await close(s); }
}

// «Reemplazar en el sitio» con archivos que no son UTF-8: cada uno se guarda en la suya y, si algo no
// cabe en ella, queda como estaba en disco. Se comparan los bytes de antes y después.
async function scenarioReplaceEncoding(root) {
  console.log('\n● Reemplazar en el sitio con Windows-1252 y UTF-16 (vieja.html)');
  const file = (rel) => path.join(root, rel);
  const w1252 = (text) => Buffer.from(text.replace(/€/g, '\x80'), 'latin1');
  const le = (text) => Buffer.from('\ufeff' + text, 'utf16le');
  const be = (text) => le(text).swap16();
  const page = (cs) => `<!DOCTYPE html>\r\n<html lang="es"><head><meta charset="${cs}"><title>Año</title></head>\r\n<body><h1>Niño</h1><p>café ZQMARCA 5 €</p></body></html>\r\n`;
  // [archivo, cómo se escribe, texto]
  const files = [
    ['vieja.html', w1252, page('iso-8859-1')],
    ['cerrada1252.html', w1252, page('iso-8859-1')],
    ['Vieja.aspx', w1252, '<%@ Page Language="C#" %>\r\n<html><head><title>T</title></head><body><h1>Señal</h1><p>ZQMARCA 5 €</p></body></html>\r\n'],
    ['css/vieja.css', w1252, '/* año ZQMARCA */\r\n#x::after { content: "»"; }\r\n'],
    ['ancha.html', le, page('utf-16')],
    ['js/ancha.js', be, '// señal ZQMARCA\r\nvar a = 1;\r\n'],
  ];
  for (const [rel, enc, text] of files) fs.writeFileSync(file(rel), enc(text));
  // Sin la marca: no se toca.
  const untouched = w1252(page('iso-8859-1').replace('ZQMARCA', 'otra'));
  fs.writeFileSync(file('otra.html'), untouched);
  const s = await launch(APP, file('vieja.html'), root);
  const status = () => s.toolbar.$eval('#status span', (e) => e.parentElement.title);
  const post = (msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
  const dirtyTabs = async () => (await codeTabs(s)).filter((t) => t.includes('●'));
  const differing = (expected) => files.filter(([rel, enc, text]) => !fs.readFileSync(file(rel)).equals(enc(expected(enc, text)))).map(([rel]) => rel);
  // Busca `from`, pide reemplazarlo por `to` y contesta la pregunta nativa (6 = Sí, 7 = No).
  const replaceAll = async (from, to, button) => {
    if (await s.popup.$('#m-search:not([hidden])')) await s.popup.keyboard.press('Escape');
    await sleep(500);
    await openMenu(s, 'search');
    await s.popup.waitForSelector('#m-search:not([hidden])');
    await s.popup.fill('#sq', '');
    await s.popup.fill('#sq', from);
    const found = await until(async () => (await s.popup.$$('#sresults .rf')).length === files.length, 6000);
    await s.popup.fill('#sr', to);
    const answer = answerDialog(s.app.pid, { button });
    await s.popup.click('#srall');
    return { found, answer: await answer };
  };
  try {
    await until(async () => (await codeText(s)).includes('ZQMARCA'), 5000);
    const no = await replaceAll('ZQMARCA', 'x', '7');
    ok('la búsqueda encuentra el texto en los seis archivos, también en UTF-16', no.found, await s.popup.textContent('#sresults'));
    ok('contestando No no cambia nada', await until(async () => /cancel/i.test(await status()), 4000) && (await dirtyTabs()).length === 0, no.answer + ' · ' + await status());

    // Lo que cabe: cada archivo en su codificación, con solo eso cambiado.
    const first = (_, text) => text.replace('ZQMARCA', 'año €');
    const yes = await replaceAll('ZQMARCA', 'año €', '6');
    await until(async () => (await dirtyTabs()).length === files.length, 6000);
    ok('contestando Sí los seis quedan con cambios, sin escribir nada', (await dirtyTabs()).length === files.length && differing((_, t) => t).length === 0, yes.answer + ' · ' + (await dirtyTabs()).join(' | '));
    await post({ type: 'SaveAll' });
    await until(() => differing(first).length === 0, 6000);
    ok('al guardar todo, cada uno sigue en su codificación y solo cambia lo reemplazado', differing(first).length === 0, differing(first).join(', ') || await status());
    await until(async () => (await dirtyTabs()).length === 0, 4000);

    // Lo que no cabe en Windows-1252: los de UTF-16 se guardan; los demás quedan intactos.
    const second = (enc, text) => (enc === w1252 ? first(enc, text) : text.replace('ZQMARCA', '😀 →'));
    const wide = await replaceAll('año €', '😀 →', '6');
    await until(async () => (await dirtyTabs()).length === files.length, 6000);
    await post({ type: 'SaveAll' });
    await until(async () => (await dirtyTabs()).length === 4 && differing(second).length === 0, 6000);
    ok('con un emoji, los UTF-16 se guardan y los Windows-1252 quedan intactos en disco', differing(second).length === 0, wide.answer + ' · ' + differing(second).join(', '));
    const left = await dirtyTabs();
    const names = ['vieja.html', 'cerrada1252.html', 'Vieja.aspx', 'vieja.css'];
    ok('…que siguen con cambios', left.length === 4 && names.every((n) => left.some((t) => t.includes(n))), left.join(' | '));
    const said = await status();
    ok('…y el aviso nombra cada uno, el carácter y su codificación', names.every((n) => said.includes(n)) && said.includes('😀') && said.includes('windows-1252'), said);
    ok('un archivo sin coincidencias no se toca', fs.readFileSync(file('otra.html')).equals(untouched));
  } finally { await close(s); }
}

async function scenarioFormat(root) {
  console.log('\n● Indentar y Reducir en pestañas de CSS y JSON, y en los <style> (normal.html)');
  const w = (rel, data) => { const p = path.join(root, rel); fs.mkdirSync(path.dirname(p), { recursive: true }); fs.writeFileSync(p, data); };
  const CSS = 'a{color:red;margin:0 auto}b>i,u{x:1}\n';
  w('css/apretada.css', CSS);
  w('datos.json', '{\n  "a": [1, 2.50],\n  "b": null\n}\n');
  w('roto.json', '[1,\n2,\n]\n');
  w('js/app.js', 'var a=1;\n');
  w('estilo.html', '<!DOCTYPE html>\n<html lang="es">\n<head><meta charset="utf-8"><title>E</title><style><!--\nh1{color:red}p{margin:0}\n--></style></head>\n<body><h1>Hola</h1><p>x</p></body>\n</html>\n');
  const s = await launch(APP, path.join(root, 'normal.html'), root);
  const status = () => s.toolbar.textContent('#status');
  const post = (msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
  const activeTab = () => s.toolbar.$eval('#tabs .tab.active', (t) => t.textContent).catch(() => '');
  const openTab = async (rel) => {
    await post({ type: 'OpenCss', path: rel });
    return !!(await until(async () => (await activeTab()).includes(rel.split('/').pop()), 4000));
  };
  const showsText = (want) => until(async () => (await codeText(s)) === want, 4000);
  try {
    await until(() => s.canvas.$('body'), 5000);
    ok('(abre la hoja apretada)', await openTab('css/apretada.css') && await showsText(CSS));
    await codeCaret(s, 'margin', 2);
    await post({ type: 'IndentHtml' });
    const INDENTED = 'a {\n\tcolor: red;\n\tmargin: 0 auto;\n}\n\nb>i,\nu {\n\tx: 1;\n}\n';
    ok('Indentar ordena la hoja de la pestaña, una declaración por línea', await showsText(INDENTED), JSON.stringify(await codeText(s)));
    const afterCaret = await s.code.$eval('#src', (t) => t.value.slice(t.selectionStart, t.selectionStart + 6));
    ok('el cursor sigue en la misma pieza', afterCaret === 'rgin: ', JSON.stringify(afterCaret));
    ok('…y la pestaña queda con cambios', !!(await until(async () => (await codeTabs(s)).some((t) => t.includes('apretada') && t.includes('●')), 3000)));
    await post({ type: 'Undo' });
    ok('Deshacer la deja como estaba, de un paso', await showsText(CSS), JSON.stringify(await codeText(s)));

    ok('(abre el .json)', await openTab('datos.json'));
    await post({ type: 'MinifyHtml' });
    ok('Reducir deja el JSON en una línea, con cada valor tal cual', await showsText('{"a":[1,2.50],"b":null}'), JSON.stringify(await codeText(s)));

    ok('(abre el .json roto)', await openTab('roto.json'));
    await post({ type: 'IndentHtml' });
    ok('un JSON roto no cambia y la barra dice la línea', await until(async () => /línea 3/.test(await status()), 3000) && (await codeText(s)) === '[1,\n2,\n]\n', await status());

    ok('(abre el .js)', await openTab('js/app.js'));
    await openMenu(s, 'review');
    await s.popup.waitForSelector('#m-review:not([hidden])');
    const off = await s.popup.$eval('#indenthtml', (b) => b.disabled) && await s.popup.$eval('#minifyhtml', (b) => b.disabled);
    ok('con un .js activo, Indentar y Reducir están desactivados', off);
    ok('…y su ayuda dice para qué sirven', /HTML, CSS, LESS, SCSS y JSON/.test(await s.popup.$eval('#indenthtml', (b) => b.title)));
    await s.popup.keyboard.press('Escape');

    await post({ type: 'OpenPath', path: 'estilo.html' });
    await until(async () => (await s.canvas.textContent('h1').catch(() => '')) === 'Hola', 5000);
    await s.toolbar.click('#tabs .tab:has-text("estilo.html")');
    await until(async () => (await codeText(s)).includes('<style>'), 4000);
    await post({ type: 'IndentHtml' });
    const want = '\t\t<style>\n\t\t\t<!--\n\t\t\th1 {\n\t\t\t\tcolor: red;\n\t\t\t}\n\n\t\t\tp {\n\t\t\t\tmargin: 0;\n\t\t\t}\n\t\t\t-->\n\t\t</style>';
    ok('Indentar una página ordena el CSS de su <style> y guarda el <!-- -->', await until(async () => (await codeText(s)).includes(want), 4000), JSON.stringify(await codeText(s)));
  } finally { await close(s); }
}

async function scenarioDeep(root) {
  console.log('\n● Páginas con miles de elementos anidados (hondo.html y abismo.html)');
  const nest = (n) => `<!DOCTYPE html>\n<html lang="es"><head><meta charset="utf-8"><title>H</title></head><body>${'<div>'.repeat(n)}fondo${'</div>'.repeat(n)}</body></html>\n`;
  fs.writeFileSync(path.join(root, 'hondo.html'), nest(2000));
  fs.writeFileSync(path.join(root, 'abismo.html'), nest(3000));
  const s = await launch(APP, path.join(root, 'hondo.html'), root);
  const status = () => s.toolbar.textContent('#status');
  const post = (msg) => s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), msg);
  try {
    ok('una página de 2000 niveles se abre y el lienzo la muestra', !!(await until(async () => (await s.canvas.textContent('body').catch(() => '')).includes('fondo'), 15000)));
    await openMenu(s, 'review');
    await s.popup.waitForSelector('#m-review:not([hidden])');
    await s.popup.click('#review');
    ok('…se puede revisar', !!(await until(async () => { const t = (await s.popup.textContent('#rsummary').catch(() => '')).trim(); return t !== '' && !/Revisando|midiendo/.test(t); }, 20000)), await s.popup.textContent('#rsummary').catch(() => ''));
    await s.popup.keyboard.press('Escape');
    await post({ type: 'IndentHtml' });
    ok('…e indentar', !!(await until(async () => /\n\t{40}<div>/.test(await codeText(s)), 15000)), await status());
    await post({ type: 'OpenPath', path: 'abismo.html' });
    ok('una de 3000 no se abre y la barra lo dice', !!(await until(async () => /anida más de 2048/.test(await status()), 15000)), await status());
    ok('…y la aplicación sigue respondiendo, con la otra abierta', (await s.toolbar.$$eval('#tabs .tab', (t) => t.map((x) => x.textContent).join('|'))).includes('hondo'));
  } finally { await close(s); }
}

// Un archivo de miles de líneas: la vista de código solo pinta las que se ven, y teclear no la para.
async function scenarioLong(root) {
  console.log('\n● Archivo largo en la vista de código (largo.aspx)');
  const N = 5000;
  const row = (i) => `<tr><td>${i}</td><td><b class="n${i}">a</b></td></tr>`;
  const SRC = '<%@ Page Language="C#" %>\n<!DOCTYPE html>\n<html>\n<head><meta charset="utf-8"><title>L</title></head>\n<body>\n<table>\n'
    + Array.from({ length: N }, (_, i) => row(i)).join('\n') + '\n</table>\n</body>\n</html>\n';
  fs.writeFileSync(path.join(root, 'largo.aspx'), SRC);
  fs.writeFileSync(path.join(root, 'nota.txt'), 'corto\n');
  const s = await launch(APP, path.join(root, 'largo.aspx'), root);
  // Lo pintado: qué líneas son, si su texto es el del cuadro y si están a su altura (sin ajuste de línea).
  const look = () => s.code.evaluate(() => {
    const $ = (id) => document.getElementById(id), ta = $('src'), hl = $('hlc');
    const nums = $('gn').textContent.trim().split(/\s+/).map(Number), all = ta.value.split('\n');
    const shown = hl.textContent.replace(/\n$/, '').split('\n'), box = ta.getBoundingClientRect(), r = hl.getBoundingClientRect(), g = $('gn').getBoundingClientRect();
    const wrap = document.body.classList.contains('wrap');
    return {
      first: nums[0], count: shown.length,
      text: shown.every((l, i) => l === all[nums[0] - 1 + i]) && nums.length === shown.length,
      place: Math.abs(r.top - g.top) < 1.5 && (wrap || Math.abs(r.top - box.top - 8 - ((nums[0] - 1) * 20 - ta.scrollTop)) < 1.5),
      covers: r.top <= box.top + 9 && (r.bottom >= box.bottom || nums[nums.length - 1] >= all.length - 1),
    };
  });
  const good = async (name, extra = () => true) => {
    const last = {};
    const done = await until(async () => { Object.assign(last, await look()); return last.text && last.place && last.covers && last.count < 400 && extra(last); }, 5000);
    ok(name, !!done, JSON.stringify(last));
  };
  const scroll = (y) => s.code.evaluate((t) => { document.getElementById('src').scrollTop = t; }, y);
  const cls = (needle) => s.code.evaluate((n) => { const e = [...document.querySelectorAll('#hlc span')].find((x) => x.textContent.includes(n)); return e ? e.className : ''; }, needle);
  const type = async (needle, text) => { await s.code.focus('#src'); await codeCaret(s, needle); await s.code.keyboard.type(text); };
  try {
    await until(async () => (await codeText(s)).includes('n4999'), 30000);
    await good('al abrir se pintan solo las líneas a la vista');
    await scroll(3000 * 20);
    await good('al desplazarse se pintan las nuevas, con su número y a su altura', (l) => l.first > 2800 && l.first < 3001);
    await scroll(1e9);
    await good('…y hasta el final', (l) => l.first > 4500);
    await scroll(2000 * 20);
    await good('…y al volver hacia arriba', (l) => l.first > 1800 && l.first < 2001);

    // Teclear: ni una tecla para el editor.
    await s.code.focus('#src');
    await codeCaret(s, '<td>2005</td>');
    const worst = await s.code.evaluate(async () => {
      let max = 0;
      for (let i = 0; i < 5; i++) {
        const t = performance.now();
        document.execCommand('insertText', false, 'z');
        await new Promise((r) => requestAnimationFrame(() => setTimeout(r, 0)));
        max = Math.max(max, performance.now() - t);
      }
      return Math.round(max);
    });
    ok('una tecla no para el editor ni medio segundo', worst < 500, worst + ' ms');
    await good('lo tecleado se ve');
    // Desplazarse un poco (sin salir de lo pintado) antes de que se relean los colores.
    await scroll(2000 * 20);
    await good('(a la vista otra vez)', (l) => l.first > 1800 && l.first < 2001);
    await s.code.evaluate(() => { document.execCommand('insertText', false, 'z'); setTimeout(() => { document.getElementById('src').scrollTop += 600; }, 60); });
    await sleep(900);
    await good('desplazarse justo después de teclear no descoloca los colores');
    await type('<td>2006</td>', '\n\n');
    await good('una línea nueva mueve los números y lo de debajo');
    await type('<tr><td>2008', '<!-- ');
    ok('abrir un comentario cambia el color de lo que sigue', await until(async () => (await cls('n2010')).includes('c-comment'), 4000), await cls('n2010'));
    await s.code.keyboard.type('-->');
    ok('…y cerrarlo lo devuelve', await until(async () => !(await cls('n2010')).includes('c-comment') && (await cls('n2010')) !== '', 4000), await cls('n2010'));

    // Intro con el cursor fuera de la vista lleva a él.
    await s.code.focus('#src');
    await codeCaret(s, '<td>3000</td>');
    await scroll(0);
    await s.code.keyboard.press('Enter');
    const caretSeen = () => s.code.evaluate(() => {
      const ta = document.getElementById('src'), line = ta.value.slice(0, ta.selectionStart).split('\n').length;
      const y = 8 + (line - 1) * 20 - ta.scrollTop;
      return { line, y, seen: y >= 0 && y + 20 <= ta.clientHeight };
    });
    ok('Intro con el cursor fuera de la vista vuelve a él', await until(async () => (await caretSeen()).seen, 3000), JSON.stringify(await caretSeen()));
    await s.code.keyboard.press('Control+Z');

    // Buscar: la coincidencia, marcada y a la vista aunque esté lejos.
    await s.code.keyboard.press('Control+F');
    await s.code.fill('#fq', 'class="n4500"');
    ok('Buscar lleva a una línea lejana y la marca', await until(() => s.code.evaluate(() => {
      const m = document.querySelector('#mkc mark.cur'), ta = document.getElementById('src').getBoundingClientRect();
      if (!m || m.textContent !== 'class="n4500"') return false;
      const r = m.getBoundingClientRect(), span = [...document.querySelectorAll('#hlc span')].find((x) => x.textContent.includes('n4500')).getBoundingClientRect();
      return r.top > ta.top && r.bottom < ta.bottom && Math.abs(r.top - span.top) < 3;
    }), 4000));
    await s.code.press('#fq', 'Escape');
    await good('…con sus líneas pintadas', (l) => l.first > 4300 && l.first < 4508);

    // Plegar y desplegar por la flecha, con la columna empezada más abajo.
    await scroll(0);
    const arrow = (line) => s.code.evaluate((n) => { const g = document.getElementById('ga'); g.dispatchEvent(new MouseEvent('click', { bubbles: true, clientY: document.getElementById('src').getBoundingClientRect().top + 8 + (n - 1) * 20 + 10 - document.getElementById('src').scrollTop })); }, line);
    ok('(el archivo es de los que se pueden plegar)', (await codeText(s)).length < 300000);
    {
      await until(() => s.code.$eval('#ga', (g) => g.textContent.split('\n')[5] === '▾'), 4000);
      await arrow(6);
      ok('plegar la tabla con su flecha deja un archivo corto, bien pintado', await until(async () => (await codeText(s)).split('\n').length < 20 && s.code.evaluate(() => document.getElementById('hlc').textContent === document.getElementById('src').value + '\n'), 5000));
      await arrow(6);
      ok('…y desplegarla lo devuelve', await until(async () => (await codeText(s)).includes('n4999'), 5000));
      await good('…con solo lo visible pintado');
    }

    // Con ajuste de línea cada una mide lo suyo.
    await type('<td>12</td>', '<i>' + 'palabra '.repeat(60) + '</i>');
    await s.code.click('#wrap');
    await until(() => s.code.evaluate(() => document.body.classList.contains('wrap')), 4000);
    await good('con ajuste de línea, arriba');
    await scroll(1000 * 20);
    await good('…y desplazado', (l) => l.first > 700 && l.first < 1001);
    const level = () => s.code.evaluate(() => { const m = document.getElementById('mirror'), g = document.getElementById('gn'), hl = document.getElementById('hlc'); return Math.abs(hl.getBoundingClientRect().height - g.getBoundingClientRect().height) < 25 && m.children.length === document.getElementById('src').value.split('\n').length; });
    ok('…con los números junto a sus líneas', await level());
    await type('<td>1010</td>', 'otra '.repeat(60));
    await good('…y al alargar una línea');
    ok('…que empuja a las de debajo', await level());
    await s.code.click('#wrap');
    await good('al quitarlo, como antes');

    // Se guarda entero.
    const want = (await codeText(s));
    await s.code.focus('#src');
    await s.code.keyboard.press('Control+S');
    ok('guardar escribe el archivo entero', await until(() => fs.readFileSync(path.join(root, 'largo.aspx'), 'utf8') === want, 15000));

    // La marca del elemento elegido en el lienzo no se queda al pasar a otra pestaña.
    const marks = () => s.code.$$eval('#mkc mark', (m) => m.length);
    await s.canvas.click('b.n1');
    ok('el elemento elegido en el lienzo queda marcado en el código', await until(marks, 4000), String(await marks()));
    await s.panel.click('#files .f[data-path="nota.txt"] .name');
    await until(async () => (await codeText(s)) === 'corto\n', 5000);
    ok('al cambiar de pestaña no queda la marca de la anterior', await until(async () => (await marks()) === 0, 2000), String(await marks()));
  } finally { await close(s); }
}

async function scenarioReviewSite(root) {
  console.log('\n● Revisar todo el sitio');
  const w = (rel, text) => { const p = path.join(root, rel); fs.mkdirSync(path.dirname(p), { recursive: true }); fs.writeFileSync(p, text); };
  const page = (body, charset = 'utf-8') => `<!DOCTYPE html>\r\n<html lang="es">\r\n<head><meta charset="${charset}"><meta name="viewport" content="width=device-width, initial-scale=1"><title>P</title></head>\r\n<body><main><h1>P</h1>\r\n${body}\r\n</main></body>\r\n</html>\r\n`;
  w('sinalt.html', page('<p>uno</p>\r\n<img src="img/a.png">'));
  w('limpia.html', page('<p>bien</p>'));
  w('latin.html', Buffer.from(page('<p id="año">x</p><p id="año">y</p>', 'windows-1252'), 'latin1'));
  w('enorme.html', 'x'.repeat(2000001));
  w('Library/pie.lbi', '<img src="../img/a.png">\n');
  // Un sitio de cientos de páginas.
  for (let i = 0; i < 300; i++) w(`muchas/p${i}.html`, page('<p>bien</p>'.repeat(200)));
  const files = () => ['sinalt.html', 'latin.html', 'normal.html', 'Templates/base.dwt'].map((f) => fs.readFileSync(path.join(root, f)).toString('base64')).join();
  const before = files();
  const s = await launch(APP, path.join(root, 'normal.html'), root);
  const groups = () => s.popup.$$eval('#llist .sitepage', (g) => g.map((x) => x.textContent));
  const rows = () => s.popup.$$eval('#llist .issue', (r) => r.map((x) => x.innerText.replace(/\s+/g, ' ')));
  const summary = () => s.popup.textContent('#lsummary');
  try {
    await until(() => s.canvas.$('h1'), 5000);
    // Un cambio sin guardar en la página abierta: una imagen sin texto alternativo.
    await s.code.evaluate(() => {
      const ta = document.getElementById('src');
      const at = ta.value.indexOf('<footer>');
      ta.focus();
      ta.setSelectionRange(at, at);
    });
    await s.code.keyboard.insertText('<img src="img/sin-guardar.png">');
    await until(() => s.canvas.$('img[src="img/sin-guardar.png"]'), 5000);
    await openMenu(s, 'review');
    await s.popup.waitForSelector('#m-review:not([hidden])');
    const start = Date.now();
    await s.popup.click('#checksite');
    // Mientras revisa, la ventana atiende: cerrar el menú y elegir en el lienzo pasan por ella.
    await s.popup.keyboard.press('Escape');
    await s.canvas.click('h1');
    const picked = await until(async () => (await currentCrumb(s)).startsWith('h1'), 4000, 50);
    ok('la ventana sigue respondiendo mientras revisa', picked && /Revisando/.test(await summary()), await summary());
    // Si el menú aún contaba como abierto, el primer clic lo cierra.
    for (let i = 0; i < 2; i++) {
      await openMenu(s, 'review');
      if (await s.popup.waitForSelector('#m-review:not([hidden])', { timeout: 1500 }).catch(() => null)) break;
    }
    const done = await until(async () => (await groups()).length > 0, 30000, 50);
    console.log(`  medida: revisar el sitio (${Date.now() - start} ms)`);
    const g = await groups();
    const r = await rows();
    const sum = await summary();
    ok('agrupa por página, con recuento', done && g.some((x) => /^sinalt\.html — 1 error/.test(x)), g.join(' | '));
    ok('incluye las plantillas y no los elementos de biblioteca', g.some((x) => x.startsWith('Templates/base.dwt')) && !g.some((x) => x.includes('pie.lbi')), g.join(' | '));
    ok('usa el texto sin guardar de la página abierta', r.some((x) => /\balt\b.*normal\.html:\d/.test(x)), r.join(' | '));
    ok('lee cada archivo en su codificación', r.some((x) => x.includes('año') && x.includes('latin.html')), r.join(' | '));
    ok('nombra el archivo que no se puede leer', sum.includes('enorme.html'), sum);
    ok('las páginas sin avisos solo se cuentan', /\d+ páginas sin avisos/.test(sum) && !g.some((x) => x.includes('limpia.html') || x.includes('muchas/')), sum);
    ok('dice que el contraste no se incluye', sum.includes('contraste'), sum);
    ok('no modifica nada', files() === before);
    await s.popup.click('#llist .issue:has-text("sinalt.html:6") .go', { timeout: 3000 });
    const at = () => s.code.$eval('#src', (t) => [t.value.slice(0, t.selectionStart).split('\n').length, t.value.slice(t.selectionStart, t.selectionStart + 4)].join(' '));
    ok('al pulsar un aviso se abre la página en su línea', await until(async () => (await at()) === '6 <img', 5000), await at());

    // Con un documento de fuera de la carpeta, sus avisos ya no valen: abrirían archivos que no son.
    ok('los avisos siguen mientras no se cambia de sitio', (await rows()).length > 0);
    await s.panel.evaluate((m) => window.ipc.postMessage(JSON.stringify(m)), { type: 'NewDocument', layout: 'blank' });
    ok('al salir del sitio se quitan sus avisos', await until(async () => (await rows()).length === 0 && (await summary()) === '', 5000), await summary());
  } finally { await close(s); }
}

(async () => {
  fs.mkdirSync(WORK, { recursive: true });
  makeApp();
  const site = path.join(WORK, 'sitio');
  for (const [name, run] of [['página', () => scenarioPage(site)], ['plantilla', () => scenarioTemplate(site)], ['separar', () => scenarioDetach(site)], ['aplicar', () => scenarioApply(site)], ['celdas', () => scenarioCells(site)], ['subcarpeta', () => scenarioSubfolder(site)], ['bloqueo', () => scenarioLocked(site)], ['plantilla-logica', () => scenarioTemplateLogic(site)], ['diálogos', () => scenarioDialogs(site)], ['portable', () => scenarioPortable(site)], ['recientes', () => scenarioRecent(site)], ['revertir', () => scenarioRevert(site)], ['disco', () => scenarioDisk(site)], ['biblioteca', () => scenarioLibrary(site)], ['código', () => scenarioCode(site)], ['tipos', () => scenarioTypes(site)], ['copias', () => scenarioBackups(site)], ['fines', () => scenarioEol(site)], ['tablas', () => scenarioTables(site)], ['propiedades', () => scenarioProps(site)], ['propiedades-tipo', () => scenarioPropsTypes(site)], ['externalizar', () => scenarioExternalize(site)], ['vista', () => scenarioPreview(site)], ['insertar', () => scenarioInsert(site)], ['arbol-dom', () => scenarioDomTree(site)], ['arbol-arrastre', () => scenarioDomDrag(site)], ['historial', () => scenarioHistory(site)], ['servidor', () => scenarioServer(site)], ['preferencias', () => scenarioPreferences(site)], ['teclas', () => scenarioFKeys(site)], ['zoom', () => scenarioZoom(site)], ['escala', () => scenarioScale(site)], ['pestañas', () => scenarioTabs(site)], ['selección', () => scenarioPick(site)], ['contraste', () => scenarioContrast(site)], ['buscar', () => scenarioSearchTabs(site)], ['codificación', () => scenarioEncoding(site)], ['reemplazar-codificación', () => scenarioReplaceEncoding(site)], ['etiquetas', () => scenarioTags(site)], ['formatear', () => scenarioFormat(site)], ['anidado', () => scenarioDeep(site)], ['plegar', () => scenarioFold(site)], ['largo', () => scenarioLong(site)], ['revisar-sitio', () => scenarioReviewSite(site)], ...moreScenarios(site)]) {
    // E2E_ONLY=subcarpeta (o varios separados por comas) ejecuta solo esos escenarios.
    if (process.env.E2E_ONLY && !process.env.E2E_ONLY.split(',').includes(name)) continue;
    makeSite(site);
    resetData();
    try { await run(); } catch (e) { ok('escenario ' + name + ' sin errores', false, e.message.split('\n')[0]); }
  }
  const bad = results.filter((r) => !r.ok);
  console.log(`\n${results.length - bad.length}/${results.length} comprobaciones correctas`);
  process.exit(bad.length ? 1 : 0);
})();
