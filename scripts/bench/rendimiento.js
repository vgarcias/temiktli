// Medidas de rendimiento de la aplicación de verdad. Arranca una copia portable de Temiktli, la maneja por
// el puerto de depuración de WebView2 y apunta cuánto tarda cada cosa. No comprueba nada: compara.
//
// Uso: NODE_PATH=$(npm root -g) node scripts/bench/rendimiento.js <exe> <carpeta> [salida.json]
// El programa tiene que abrir el puerto de depuración (ver scripts/bench/README.md). BENCH_ONLY: partes
// separadas por comas (inicio, paginas, sitio, memoria). BENCH_PORT: el puerto (de serie, 9360).
const { chromium } = require('@playwright/test');
const { spawn, execFileSync } = require('child_process');
const fs = require('fs');
const path = require('path');

const [EXE, WORK] = [path.resolve(process.argv[2]), path.resolve(process.argv[3])];
const OUT = process.argv[4] && path.resolve(process.argv[4]);
const PORT = Number(process.env.BENCH_PORT || 9360);
const ONLY = (process.env.BENCH_ONLY || 'inicio,paginas,sitio,memoria').split(',');
// BENCH_FILES: las páginas que se miden.
const FILES = (process.env.BENCH_FILES || 'pequena.html,mediana.html,grande.html,grande.aspx').split(',');
const APP_DIR = path.join(WORK, 'app'), APP = path.join(APP_DIR, 'temiktli-shell.exe');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const results = {};
const median = (list) => { const s = [...list].sort((a, b) => a - b), m = s.length >> 1; return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2; };
// La mediana y el peor de las muestras.
function note(name, list, unit = 'ms') {
  const v = list.filter((x) => Number.isFinite(x));
  if (!v.length) { console.log(`  ${name}: sin datos`); return; }
  results[name] = { mediana: +median(v).toFixed(1), peor: +Math.max(...v).toFixed(1), n: v.length, unidad: unit };
  console.log(`  ${name.padEnd(58)} ${results[name].mediana} ${unit}  (peor ${results[name].peor}, n=${v.length})`);
}

// ---------- Sitio de prueba ----------
const row = (i) => `  <div class="noticia" id="n${i}">\n    <h3>Noticia ${i}</h3>\n    <p>Texto de la noticia <b>${i}</b> con <a href="n${i}.html">enlace</a>.</p>\n    <ul>\n      <li>Uno</li>\n      <li>Dos</li>\n    </ul>\n  </div>\n`;
function pageOf(size, first = '') {
  let body = '', i = 0;
  while (body.length < size) body += row(i++);
  return `${first}<!DOCTYPE html>\n<html lang="es">\n<head>\n<meta charset="utf-8">\n<title>Prueba</title>\n<link rel="stylesheet" href="css/main.css">\n</head>\n<body>\n<h1 id="t">Título</h1>\n${body}</body>\n</html>\n`;
}
const SIZES = { pequena: 5e3, mediana: 1e5, grande: 1e6 };
function makeSite(root, extra = 0) {
  fs.rmSync(root, { recursive: true, force: true });
  fs.mkdirSync(path.join(root, 'css'), { recursive: true });
  let css = '';
  for (let i = 0; i < 300; i++) css += `.c${i} { color: #336699; margin: ${i}px; }\n`;
  fs.writeFileSync(path.join(root, 'css/main.css'), css);
  for (const [name, size] of Object.entries(SIZES)) {
    fs.writeFileSync(path.join(root, name + '.html'), pageOf(size));
    fs.writeFileSync(path.join(root, name + '.aspx'), pageOf(size, '<%@ Page Language="C#" %>\n'));
  }
  for (let i = 0; i < extra; i++) {
    const dir = path.join(root, `s${i % 50}`);
    if (i < 50) fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(path.join(dir, `p${i}.html`), pageOf(2000));
  }
}

// ---------- La aplicación ----------
function makeApp() {
  fs.rmSync(APP_DIR, { recursive: true, force: true });
  fs.mkdirSync(APP_DIR, { recursive: true });
  fs.copyFileSync(EXE, APP);
  fs.writeFileSync(path.join(APP_DIR, 'portable.txt'), '');
}
const KIND = `(() => location.href.includes('__canvas') ? 'canvas' : document.getElementById('sec-styles') ? 'panel'
  : document.getElementById('m-file') ? 'popup' : document.getElementById('src') ? 'code' : document.querySelector('[data-menu]') ? 'toolbar' : null)()`;
async function launch(files, cwd) {
  const t0 = Date.now();
  const app = spawn(APP, files, { env: { ...process.env, TEMIKTLI_DEVTOOLS_PORT: String(PORT), TEMIKTLI_LANG: 'es' }, cwd, stdio: 'ignore' });
  let browser;
  while (!browser) {
    if (Date.now() - t0 > 60000) { app.kill(); throw new Error('sin conexión'); }
    try { browser = await chromium.connectOverCDP('http://127.0.0.1:' + PORT); } catch (_) { await sleep(30); }
  }
  const v = {};
  while (Object.keys(v).length < 5) {
    if (Date.now() - t0 > 60000) { app.kill(); throw new Error('faltan vistas'); }
    for (const p of browser.contexts().flatMap((c) => c.pages())) {
      try { const k = await p.evaluate(KIND); if (k) v[k] = p; } catch (_) { /* cargando */ }
    }
    await sleep(20);
  }
  // Listo: la página está en la vista de código.
  if (files.length) while (!(await v.code.evaluate(() => document.getElementById('src').value.length > 100))) await sleep(20);
  const ready = Date.now() - t0;
  // Cada estado que llega al panel, con su hora: es lo último que hace la aplicación con cada mensaje.
  await v.panel.evaluate(() => {
    window.__seen = [];
    const update = window.__panel.update;
    window.__panel.update = (s) => { const a = performance.now(); update(s); window.__seen.push([a, performance.now() - a]); };
  });
  return { app, browser, ready, ...v };
}
async function close(s) {
  try { await s.browser.close(); } catch (_) { /* ya cerrado */ }
  s.app.kill();
  await sleep(700);
}
// Manda `msg` y da los milisegundos hasta que la aplicación contesta al panel, y lo que tarda el panel en pintarlo.
const ask = (s, msg, wait = 60000) => s.panel.evaluate(([m, limit]) => new Promise((done) => {
  window.__seen.length = 0;
  const t = performance.now();
  window.ipc.postMessage(JSON.stringify(m));
  (function look() {
    if (window.__seen.length) done([window.__seen[0][0] - t, window.__seen[0][1]]);
    else if (performance.now() - t > limit) done([NaN, NaN]); else setTimeout(look, 1);
  })();
}), [msg, wait]);
// Hasta que la aplicación deja de tener trabajo: contesta rápido dos veces seguidas.
async function calm(s) {
  await sleep(300);   // más que las pausas de la vista de código (250 ms)
  for (let quick = 0, i = 0; quick < 2 && i < 60; i++) { const [ms] = await ask(s, { type: 'DragEnd' }, 20000); quick = ms < 400 ? quick + 1 : 0; await sleep(20); }
}
async function times(s, n, make) {
  const took = [], paint = [];
  for (let i = 0; i < n; i++) { const [a, b] = await ask(s, make(i)); took.push(a); paint.push(b); await calm(s); }
  return [took, paint];
}

// ---------- Partes ----------
async function startup(site) {
  console.log('\nInicio');
  for (const name of ['pequena', 'grande']) {
    const files = [name + '.html'];
    const took = [];
    for (let i = 0; i < 5; i++) {
      fs.rmSync(path.join(APP_DIR, 'data', 'config.json'), { force: true });
      const s = await launch(files.map((f) => path.join(site, f)), site);
      if (i) took.push(s.ready);   // la primera crea el perfil del motor web
      await close(s);
    }
    note(`inicio con una página ${name}`, took);
  }
  // Con seis pestañas de la sesión anterior.
  let s = await launch([path.join(site, 'pequena.html')], site);
  for (const f of ['mediana.html', 'grande.html', 'mediana.aspx', 'grande.aspx', 'pequena.aspx']) { await ask(s, { type: 'OpenPath', path: f }); await calm(s); }
  await close(s);
  const took = [];
  for (let i = 0; i < 4; i++) { s = await launch([path.join(site, 'pequena.html')], site); took.push(s.ready); await close(s); }
  note('inicio reabriendo 6 pestañas', took);
}

async function pages(site) {
  for (const file of FILES) {
    console.log('\n' + file);
    const s = await launch([path.join(site, 'pequena.aspx')], site);
    try {
      await calm(s);
      const [open] = await ask(s, { type: 'OpenPath', path: file });
      note(`${file}: abrir`, [open]);
      await calm(s);
      const ids = await s.canvas.evaluate(() => [...document.querySelectorAll('h3')].slice(0, 12).map((e) => +e.getAttribute('data-tk-id')));
      const N = 5;
      await ask(s, { type: 'Select', id: ids[0] });
      await calm(s);
      note(`${file}: seleccionar en el lienzo`, (await times(s, N, (i) => ({ type: 'Select', id: ids[i % ids.length] })))[0]);
      note(`${file}: cambiar un atributo`, (await times(s, N, (i) => ({ type: 'SetAttr', id: ids[0], name: 'title', value: 'v' + i })))[0]);
      note(`${file}: deshacer`, (await times(s, N, () => ({ type: 'Undo' })))[0]);
      // Lo escrito en el código, al aplicarse (0,6 s después de parar).
      const applied = [];
      const caret = () => s.code.evaluate(() => { const ta = document.getElementById('src'); ta.focus(); const at = ta.value.indexOf('Noticia 2<') + 9; ta.setSelectionRange(at, at); });
      for (let i = 0; i < N; i++) {
        await caret();
        await s.panel.evaluate(() => { window.__seen.length = 0; });
        const sent = await s.code.evaluate(() => new Promise((done) => {
          const post = window.ipc.postMessage;
          const real = post.bind(window.ipc);
          document.execCommand('insertText', false, 'a');
          const ta = document.getElementById('src'), t = performance.now();
          ta.blur();   // al dejar el cuadro se manda ya
          real('{"type":"DragEnd"}');
          done(performance.timeOrigin + t);
        }));
        // La primera respuesta posterior: puede quedar por llegar alguna de lo de antes.
        const got = await s.panel.evaluate((from) => new Promise((done) => { (function look() { const hit = window.__seen.find((x) => performance.timeOrigin + x[0] > from); if (hit) done(performance.timeOrigin + hit[0]); else setTimeout(look, 2); })(); }), sent);
        applied.push(got - sent);
        await calm(s);
      }
      note(`${file}: aplicar lo escrito en el código`, applied);
      // Teclear seguido, con una tecla cada 60 ms: lo que ocupa cada una y el peor parón de la vista.
      await caret();
      const keys = await s.code.evaluate(async () => {
        const took = [];
        let worst = 0, last = performance.now(), on = true;
        const tick = () => { const now = performance.now(); worst = Math.max(worst, now - last); last = now; if (on) setTimeout(tick, 0); };
        tick();
        for (let i = 0; i < 25; i++) {
          const a = performance.now();
          document.execCommand('insertText', false, 'z');
          took.push(performance.now() - a);
          await new Promise((r) => setTimeout(r, 60));
        }
        await new Promise((r) => setTimeout(r, 450));
        on = false;
        return { took, worst };
      });
      note(`${file}: cada tecla en el código`, keys.took);
      note(`${file}: peor parón al teclear`, [keys.worst]);
      await calm(s);
      // La lista de sugerencias: escribir «<d» al final de la página.
      const hint = await s.code.evaluate(async () => {
        const ta = document.getElementById('src'), took = [];
        for (let i = 0; i < 9; i++) {
          const at = ta.value.lastIndexOf('</body>');
          const a = performance.now();
          window.htmlComplete.suggest(window.htmlComplete.analyze(ta.value.slice(0, at) + '<d' + i, at + 2, {}), false);
          took.push(performance.now() - a);
        }
        return took;
      });
      note(`${file}: calcular las sugerencias al final`, hint);
      const find = await s.code.evaluate(async () => {
        const took = [];
        document.getElementById('findbar').hidden = false;
        const q = document.getElementById('fq');
        for (const w of ['No', 'Not', 'Noti', 'Notic', 'noticia']) { q.value = w; const a = performance.now(); q.dispatchEvent(new Event('input')); took.push(performance.now() - a); await new Promise((r) => setTimeout(r, 60)); }
        q.value = ''; q.dispatchEvent(new Event('input'));
        document.getElementById('findbar').hidden = true;
        return took;
      });
      note(`${file}: buscar en el archivo`, find);
      await calm(s);
      await caret();
      // Ir a otra pestaña y volver.
      let tabs = [];
      while (tabs.length < 2) { await sleep(50); tabs = await s.toolbar.$$eval('#tabs .tab', (ts) => ts.map((t) => t.dataset.tab)); }
      await ask(s, { type: 'ActivateTab', tab: tabs[0] }); await calm(s);
      const back = [];
      for (let i = 0; i < 4; i++) {
        back.push((await ask(s, { type: 'ActivateTab', tab: tabs[1] }))[0]); await calm(s);
        await ask(s, { type: 'ActivateTab', tab: tabs[0] }); await calm(s);
      }
      note(`${file}: volver a su pestaña`, back);
    } finally { await close(s); }
  }
}

async function bigSite() {
  console.log('\nSitio de 5000 páginas');
  const site = path.join(WORK, 'sitio-grande');
  makeSite(site, 5000);
  const took = [];
  let s;
  for (let i = 0; i < 4; i++) {
    if (s) await close(s);
    s = await launch([path.join(site, 'pequena.html')], site);
    took.push(s.ready);
  }
  note('sitio grande: inicio', took);
  try {
    await calm(s);
    const [a, p] = await times(s, 7, () => ({ type: 'RefreshFiles' }));
    note('sitio grande: releer el árbol', a);
    note('sitio grande: pintar el árbol en el panel', p);
    // De lo que recorre el sitio, cuánto deja de atender la ventana y cuánto tarda el resultado.
    for (const [name, msg, view, fn, n] of [
      ['buscar en el sitio', { type: 'SearchSite', open: false, filter: null }, s.popup, ['__popup', 'searchData'], 5],
      ['comprobar enlaces', { type: 'CheckLinks' }, s.popup, ['__popup', 'links'], 3],
      ['recursos', { type: 'ListAssets' }, s.panel, ['__panel', 'assets'], 3],
    ]) {
      await view.evaluate(([o, f]) => {
        window.__got = 0;
        const real = window[o][f];
        window[o][f] = function (...a) { real.apply(this, a); window.__got = performance.timeOrigin + performance.now(); };
      }, fn);
      const stop = [], whole = [];
      for (let i = 0; i < n; i++) {
        await view.evaluate(() => { window.__got = 0; });
        const from = await s.panel.evaluate(() => performance.timeOrigin + performance.now());
        stop.push((await ask(s, msg))[0]);
        whole.push(await view.evaluate(() => new Promise((done) => { (function look() { if (window.__got) done(window.__got); else setTimeout(look, 2); })(); })) - from);
        await calm(s);
      }
      note(`sitio grande: ${name}, ventana parada`, stop);
      note(`sitio grande: ${name}, resultado`, whole);
    }
  } finally { await close(s); }
}

// Memoria privada y tiempo de procesador del programa y de sus vistas.
function usage(pid) {
  const ps = `$all = Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId; $ids = @(${pid}); do { $n = $ids.Count; $ids += @($all | ? { $ids -contains $_.ParentProcessId -and $ids -notcontains $_.ProcessId } | % { $_.ProcessId }) } while ($ids.Count -gt $n); $m = 0; $c = 0; foreach ($i in $ids) { $q = Get-Process -Id $i -ErrorAction SilentlyContinue; if ($q) { $m += $q.PrivateMemorySize64; $c += $q.TotalProcessorTime.TotalMilliseconds } }; $r = Get-Process -Id ${pid}; "$m $c $($r.PrivateMemorySize64)"`;
  const [mem, cpu, own] = execFileSync('powershell.exe', ['-NoProfile', '-Command', ps]).toString().trim().split(' ').map((x) => Number(x.replace(',', '.')));
  return { mem: mem / 1048576, cpu, own: own / 1048576 };
}
async function memory(site) {
  console.log('\nMemoria y procesador');
  for (const file of FILES.filter((f) => f.endsWith('.html'))) {
    const s = await launch([path.join(site, file)], site);
    try {
      await calm(s);
      await sleep(4000);
      const a = usage(s.app.pid);
      await sleep(10000);
      const b = usage(s.app.pid);
      note(`${file}: memoria en reposo, todo`, [b.mem], 'MB');
      note(`${file}: memoria en reposo, el programa`, [b.own], 'MB');
      note(`${file}: procesador en reposo (10 s)`, [b.cpu - a.cpu], 'ms');
      const id = await s.canvas.evaluate(() => +document.querySelector('h3').getAttribute('data-tk-id'));
      const src = await s.code.evaluate(() => document.getElementById('src').value);
      const tab = await s.toolbar.$eval('#tabs .tab', (t) => t.dataset.tab);
      const rounds = 40;
      const c0 = usage(s.app.pid).cpu;
      for (let i = 0; i < rounds; i++) await ask(s, i % 4 ? { type: 'SetAttr', id: 999999, name: 'x', value: 'y' } : { type: 'SetSource', tab, html: src.replace('Noticia 1<', `Noticia 1 ${i}<`) });
      await calm(s);
      await sleep(3000);
      const c = usage(s.app.pid);
      note(`${file}: el programa tras 10 cambios desde el código`, [c.own], 'MB');
      note(`${file}: procesador de esos cambios`, [c.cpu - c0], 'ms');
    } finally { await close(s); }
  }
}

(async () => {
  fs.mkdirSync(WORK, { recursive: true });
  makeApp();
  const site = path.join(WORK, 'sitio');
  makeSite(site);
  if (ONLY.includes('inicio')) await startup(site);
  if (ONLY.includes('paginas')) await pages(site);
  if (ONLY.includes('sitio')) await bigSite();
  if (ONLY.includes('memoria')) await memory(site);
  if (OUT) fs.writeFileSync(OUT, JSON.stringify(results, null, 1) + '\n');
  process.exit(0);
})().catch((e) => { console.error(e); process.exit(1); });
