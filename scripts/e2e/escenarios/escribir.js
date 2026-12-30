// Escribir y dar formato en el lienzo, en una página normal y en una de servidor: solo cambia el bloque en
// que se escribe, y lo que no se toca queda como estaba escrito.
const fs = require('fs');
const path = require('path');

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

module.exports = {
  nombre: 'escribir',
  async run(site, { APP, APP_DIR, close, codeText, launch, ok, until }) {
    const BODY = `<h2 id=t>Titular</h2>
<P class=x id="p1">Uno <B>dos</B> tres &amp; cuatro</P>
<ul>
  <li>primero
  <li>segundo
</ul>
<table><tr><td>celda</td></tr></table>
<div id="caja"><p id="p2">dentro</p></div>
<p id="p3">con <input value="v"> campo</p>
<p id="p4">Final de la p&aacute;gina</p>
<a href="z.html" id="suelto">suelto</a>
<ul><li><a href="m.html" id="menu">Productos</a><ul><li>Uno</li></ul></li></ul>
<p id="largo">
    El acto es el
    lunes a las
    nueve&nbsp;
</p>
<p id="img"><span><a href="g.html"><img src="img/a.png" alt="g"></a> pie de foto</span></p>
`;
    const PAGES = {
      'escribir.html': ['<!DOCTYPE html>\n<html lang="es">\n<head>\n<title>E</title>\n</head>\n<body>\n', '</body>\n</html>\n'],
      'escribir.aspx': ['<%@ Page Language="C#" %>\n<html>\n<head>\n<title>E</title>\n</head>\n<body>\n<asp:Label ID="L" runat="server" Text=\'<%# Eval("n") %>\' />\n<p id="srv">Hoy <%= Hoy %> es</p>\n', '</body>\n</html>\n'],
    };
    for (const [name, [head, tail]] of Object.entries(PAGES)) {
      console.log(`\n● Escribir y dar formato en el lienzo (${name})`);
      fs.rmSync(path.join(APP_DIR, 'data'), { recursive: true, force: true });
      const file = path.join(site, name), src = head + BODY + tail;
      fs.writeFileSync(file, src);
      const s = await launch(APP, file, site);
      const c = s.canvas, kb = c.keyboard;
      const errors = [];
      c.on('pageerror', (e) => errors.push(e.message));
      const code = () => codeText(s);
      const status = () => s.toolbar.textContent('#status');
      const editing = () => c.evaluate(() => { const a = document.activeElement; return a && a.isContentEditable ? a.localName : null; });
      const blur = () => c.evaluate(() => document.activeElement.blur());
      const bar = (part) => c.locator('[data-tk-writebar]').locator(part);
      const press = (part) => bar(part).click();
      // Elige `text` dentro del bloque en que se escribe.
      const pick = (text) => c.evaluate((want) => {
        const walk = document.createTreeWalker(document.activeElement, NodeFilter.SHOW_TEXT);
        for (let n; (n = walk.nextNode());) {
          const i = n.data.indexOf(want);
          if (i >= 0) { getSelection().setBaseAndExtent(n, i, n, i + want.length); return true; }
        }
        return false;
      }, text);
      const open = async (sel) => { await c.dblclick(sel); return until(editing, 3000); };
      // El documento es el de partida con ese cambio, y nada más.
      const is = async (label, from, to) => {
        const want = src.replace(from, to);
        const good = await until(async () => (await code()) === want, 4000);
        ok(label, !!good && want !== src, good ? '' : await code());
      };
      const undo = async (label) => {
        await kb.press('Control+z');
        const back = await until(async () => (await code()) === src, 4000);
        if (label) ok(label, !!back, back ? '' : await code());
        else if (!back) ok('(vuelta al principio)', false, await code());
        await sleep(150);
      };
      const P1 = '<P class=x id="p1">Uno <B>dos</B> tres &amp; cuatro</P>';
      try {
        await until(() => c.$('#p1'));
        await sleep(500);
        await c.click('#p1');
        ok('al elegir un párrafo se dice cómo escribir en él', !!(await until(async () => /Doble clic o .* para escribir/.test(await status()), 3000)), await status());

        // Entrar, y salir sin cambiar nada.
        ok('doble clic en una negrita abre su párrafo', (await open('#p1 b')) === 'p');
        ok('…con la barra a la vista', await bar('[data-name=bold]').isVisible());
        ok('…y Negrita pulsada', (await bar('[data-name=bold]').getAttribute('aria-pressed')) === 'true');
        await blur();
        await sleep(400);
        ok('salir sin cambiar nada no toca la página', (await code()) === src && !(await c.$('[data-tk-writebar]')));
        await c.click('#p1');
        await sleep(200);
        await kb.press('Enter');
        ok('Intro con el párrafo elegido también lo abre', (await until(editing, 3000)) === 'p');
        await kb.type('!');
        await blur();
        await is('…con el cursor al final, y solo cambia eso', 'cuatro</P>', 'cuatro!</P>');
        await undo('un solo Ctrl+Z lo deshace');

        // Formato.
        await open('#p1');
        await pick('tres');
        await kb.press('Control+b');
        await blur();
        await is('Ctrl+B pone negrita sin tocar lo demás', 'tres', '<strong>tres</strong>');
        await undo();
        await open('#p1');
        await pick('dos');
        await press('[data-name=bold]');
        await blur();
        await is('el botón Negrita quita la que había', '<B>dos</B>', 'dos');
        await undo();
        await open('#p1');
        await kb.press('End');
        await kb.press('Control+i');
        await kb.type('ya');
        await kb.press('Control+i');
        await kb.type(' no');
        await blur();
        await is('sin nada elegido, Ctrl+I vale para lo que se escribe', 'cuatro</P>', 'cuatro<em>ya</em> no</P>');
        await undo();
        await open('#p1');
        await bar('select').selectOption('h3');
        await blur();
        await is('Formato lo pasa a título con sus atributos', P1, '<H3 class=x id="p1">Uno <B>dos</B> tres &amp; cuatro</H3>');
        await undo();
        await open('#p1');
        await kb.press('Control+a');
        await press('[data-name=clear]');
        await blur();
        await is('Quitar formato', '<B>dos</B>', 'dos');
        await undo();

        // Enlace.
        await open('#p1');
        ok('Enlace no se puede pulsar sin nada elegido', await bar('[data-name=link]').isDisabled());
        await pick('tres');
        await kb.press('Control+k');
        await bar('input').fill('javascript:alert(1)');
        await kb.press('Enter');
        ok('una dirección peligrosa se rechaza y se dice', await bar('.why').isVisible());
        await kb.press('Escape');
        ok('Esc en el campo solo cierra el campo', (await until(editing, 1000)) === 'p' && await bar('[data-name=bold]').isVisible());
        await kb.press('Control+k');
        await bar('input').fill('otra.html?a=1&b=2');
        await kb.press('Enter');
        await blur();
        await is('Ctrl+K enlaza lo elegido', 'tres', '<a href="otra.html?a=1&amp;b=2">tres</a>');
        await open('#p1 a');
        await press('[data-name=link]');
        ok('en un enlace, el campo trae su dirección', (await bar('input').inputValue()) === 'otra.html?a=1&b=2');
        await press('[data-name=unlink]');
        await blur();
        ok('…y se puede quitar', !!(await until(async () => (await code()) === src, 4000)), await code());
        await kb.press('Control+z');
        await until(async () => (await code()) !== src, 3000);
        await undo();

        // Intro y Retroceso.
        await open('#p1');
        await pick('tres');
        await kb.press('ArrowLeft');
        await kb.press('Enter');
        await kb.type('Y ');
        ok('Intro parte el párrafo y se sigue en el segundo', (await c.evaluate(() => document.activeElement.textContent)) === 'Y tres & cuatro');
        await blur();
        await is('…y en el código, dos párrafos con su clase', P1, '<P class=x id="p1">Uno <B>dos</B></P>\n<P class=x>Y tres &amp; cuatro</P>');
        await undo('…que se deshacen juntos');
        await open('#p1');
        await pick('tres');
        await kb.press('ArrowLeft');
        await kb.press('Enter');
        await kb.press('Backspace');
        ok('Retroceso al principio los vuelve a unir', (await c.$$('p.x')).length === 1);
        await kb.press('Home');
        await kb.press('Backspace');
        ok('…y no se come el bloque de antes', (await c.$('#t')) !== null && (await c.$$('p.x')).length === 1);
        await kb.press('Escape');
        await sleep(300);
        ok('Esc lo deja como estaba', (await code()) === src && (await c.textContent('#p1')) === 'Uno dos tres & cuatro');
        await open('#t');
        await kb.press('End');
        await kb.press('Enter');
        await kb.type('Entradilla');
        await blur();
        await is('Intro al final de un título da un párrafo', '<h2 id=t>Titular</h2>', '<h2 id=t>Titular</h2>\n<p>Entradilla</p>');
        await undo();
        await open('li');
        await kb.press('End');
        await kb.press('Enter');
        await kb.type('nuevo');
        await blur();
        const lista = await until(async () => /\n  <li>primero<\/li>\n  <li>nuevo<\/li>\n  <li>segundo\n<\/ul>/.test(await code()), 4000);
        ok('en una lista, otro elemento', !!lista, lista ? '' : await code());
        await undo();
        await open('td');
        await kb.press('End');
        await kb.press('Enter');
        await kb.type('dos');
        await blur();
        await is('en una celda, un salto de línea', 'celda', 'celda<br>dos');
        await undo();
        await open('#p1');
        await kb.press('End');
        await kb.press('Shift+Enter');
        await kb.type('x');
        await blur();
        await is('Mayús+Intro, un salto en el párrafo', 'cuatro</P>', 'cuatro<br>x</P>');
        await undo();

        // Deshacer mientras se escribe.
        await open('#p1');
        await kb.press('End');
        await kb.type('abc');
        await sleep(900);
        await kb.type('def');
        await kb.press('Control+z');
        ok('Ctrl+Z dentro deshace lo último escrito', /cuatroabc$/.test(await c.evaluate(() => document.activeElement.textContent)));
        await kb.press('Control+z');
        await kb.press('Control+z');
        ok('…y no pasa de donde se empezó', /cuatro$/.test(await c.evaluate(() => document.activeElement.textContent)) && (await editing()) === 'p');
        await kb.press('Control+y');
        await blur();
        await is('…y Ctrl+Y lo rehace', 'cuatro</P>', 'cuatroabc</P>');
        await undo();

        // Guardar a mitad.
        await open('#p1');
        await pick('tres');
        await kb.press('Control+b');
        await kb.press('ArrowRight');
        await kb.press('Control+s');
        const G1 = src.replace('tres', '<strong>tres</strong>');
        ok('Ctrl+S a mitad guarda', !!(await until(() => fs.readFileSync(file, 'utf8') === G1, 4000)), fs.readFileSync(file, 'utf8'));
        ok('…y se sigue escribiendo', (await editing()) === 'p' && await bar('[data-name=bold]').isVisible());
        await kb.press('End');
        await kb.type(' más');
        await pick('Uno');
        await kb.press('Control+i');
        await kb.press('Control+s');
        const G2 = G1.replace('Uno', '<em>Uno</em>').replace('cuatro</P>', 'cuatro más</P>');
        ok('…otra vez, con lo nuevo', !!(await until(() => fs.readFileSync(file, 'utf8') === G2, 4000)), fs.readFileSync(file, 'utf8'));
        await kb.press('End');
        await kb.type('zzz');
        await kb.press('Escape');
        await sleep(400);
        ok('…y Esc vuelve a lo guardado', (await code()) === G2 && (await c.textContent('#p1')) === 'Uno dos tres & cuatro más', await code());
        await kb.press('Control+z');
        ok('cada guardado es un paso', !!(await until(async () => (await code()) === G1, 4000)), await code());
        await undo();
        // Dos seguidos sin esperar, y lo que se teclea entre medias.
        await open('#p1');
        await kb.press('End');
        await kb.press('Enter');
        await kb.type('aa');
        await kb.press('Control+s');
        await kb.type('bb');
        await kb.press('Control+s');
        await kb.type('cc');
        await blur();
        await is('guardar sin parar de escribir no pierde nada', 'cuatro</P>', 'cuatro</P>\n<P class=x>aabbcc</P>');
        await until(() => fs.readFileSync(file, 'utf8').includes('aabb</P>'), 3000);
        ok('…y en el archivo queda lo que había al guardar', /aabb<\/P>/.test(fs.readFileSync(file, 'utf8')));
        for (let i = 0; i < 3 && (await code()) !== src; i++) { await kb.press('Control+z'); await sleep(400); }
        ok('…y se deshace hasta el principio', (await code()) === src, await code());

        // Tras guardar a mitad, lo que se quita también cuenta.
        const guardado = (text) => until(() => fs.readFileSync(file, 'utf8').includes(text), 4000);
        const vuelve = async (label) => {
          for (let i = 0; i < 4 && (await code()) !== src; i++) { await kb.press('Control+z'); await sleep(400); }
          ok(label, (await code()) === src, await code());
        };
        await open('#p4');
        await pick('Final');
        await kb.press('Control+b');
        await kb.press('Control+s');
        await guardado('<strong>Final</strong>');
        await sleep(200);
        await pick('Final');
        await kb.press('Control+b');
        await kb.press('End');
        await kb.type('!');
        await blur();
        await is('guardar con negrita y quitarla después', 'gina</p>', 'gina!</p>');
        await vuelve('…y se deshace');
        await open('#p4');
        await pick('de la');
        await kb.press('ArrowLeft');
        await kb.press('Enter');
        await kb.press('Control+s');
        await guardado('<p id="p4">Final</p>');
        await sleep(200);
        await kb.press('Backspace');
        await blur();
        await is('guardar partido y volver a unir no repite el texto', 'Final de la', 'Finalde la');
        await vuelve('…y se deshace');
        // Sin esperar a que vuelva lo guardado.
        await open('#p1');
        await kb.press('End');
        await kb.type('x');
        await c.evaluate(() => {
          const key = (k) => document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: k, code: 'Key' + k.toUpperCase(), ctrlKey: true, bubbles: true, cancelable: true }));
          key('s');
          const b = document.activeElement.querySelector('b').firstChild;
          getSelection().setBaseAndExtent(b, 0, b, b.length);
          key('b');
        });
        await sleep(500);
        await kb.press('End');
        await kb.type('y');
        await blur();
        await is('quitar una negrita con el guardado en camino no pierde nada', '<B>dos</B> tres &amp; cuatro', 'dos tres &amp; cuatroxy');
        await vuelve('…y se deshace');

        // Un párrafo escrito en varias líneas se ve igual, y el cursor va donde se pulsó.
        const box = () => c.$eval('#largo', (e) => e.getBoundingClientRect().height);
        const height = await box();
        const spot = await c.$eval('#largo', (e) => {
          const r = document.createRange(), i = e.firstChild.data.indexOf('lunes');
          r.setStart(e.firstChild, i); r.setEnd(e.firstChild, i + 1);
          const b = r.getBoundingClientRect(), p = e.getBoundingClientRect();
          return { x: b.left - p.left + 1, y: b.top - p.top + b.height / 2 };
        });
        await c.dblclick('#largo', { position: spot });
        await until(editing, 3000);
        ok('un párrafo en varias líneas de código no cambia de aspecto al abrirlo', (await box()) === height, `${height} → ${await box()}`);
        await kb.type('Q');
        await blur();
        await is('…y se escribe donde se pulsó', 'lunes', 'Qlunes');
        await undo();
        await open('#largo');
        await bar('select').selectOption('h2');
        await kb.press('Control+Enter');
        await is('pasarlo a título no toca sus espacios, y Ctrl+Intro termina', /<p id="largo">([^]*?)<\/p>/, '<h2 id="largo">$1</h2>');
        ok('…y ya no se escribe', !(await editing()) && !(await c.$eval('#largo', (e) => e.hasAttribute('style'))));
        await undo();

        // Lo que el navegador añade por su cuenta al reemplazar no llega al código.
        await open('#p1');
        await kb.press('Control+a');
        await kb.type('todo  nuevo ');
        await blur();
        ok('reemplazarlo todo deja solo texto', !!(await until(async () => /<P class=x id="p1">todo\s+nuevo\s*<\/P>/.test(await code()), 4000)) && !/&nbsp;<\/P>|\u00a0|<span style|<font/.test((await code()).split('id="p1"')[1].split('</P>')[0]), await code());
        await undo();
        await open('#p1');
        await pick('dos');
        await kb.type('DOS');
        await blur();
        const dos = await until(async () => /Uno (<(B|strong)>)?DOS(<\/(B|strong)>)? tres/.test(await code()), 4000);
        ok('…y sobre una negrita, sin añadidos', !!dos, dos ? '' : await code());
        await undo();

        // Con el teclado, en la lista de formatos.
        await open('#p1');
        await kb.press('Tab');
        for (let i = 0; i < 3; i++) await kb.press('ArrowDown');
        ok('las flechas recorren los formatos sin salir de la lista', (await bar('select').inputValue()) === 'h3' && await c.evaluate(() => document.querySelector('[data-tk-writebar]').shadowRoot.activeElement.localName === 'select'), await bar('select').inputValue());
        await kb.press('Escape');
        await kb.press('Escape');
        await sleep(200);

        // Pulsar en la barra donde no hay nada.
        await open('#p4');
        const hole = await bar('.bar').first().boundingBox();
        await c.mouse.click(hole.x + 2, hole.y + 2);
        const off = await bar('[data-name=clear]').boundingBox();
        await c.mouse.click(off.x + off.width / 2, off.y + off.height / 2);
        await sleep(200);
        ok('pulsar en el borde de la barra o en un botón apagado no termina', (await editing()) === 'p');
        await kb.press('Escape');

        // Un enlace al lado de otro.
        await c.dblclick('#img', { position: { x: 60, y: 10 } });
        await until(editing, 3000);
        await pick('pie de foto');
        await kb.press('Control+k');
        await bar('input').fill('y.html');
        await kb.press('Enter');
        await blur();
        await is('un enlace nuevo no envuelve al que ya había', 'pie de foto', '<a href="y.html">pie de foto</a>');
        await undo();

        // Lo de un menú con otra lista dentro.
        await c.dblclick('#menu');
        ok('el enlace de un menú con submenú se sigue pudiendo escribir', !!(await until(() => c.$eval('#menu', (e) => e.isContentEditable), 3000)));
        await kb.press('Escape');
        await sleep(200);

        // Pegar mientras se escribe: solo el texto.
        const paste = (text, html) => c.evaluate(([t, h]) => {
          const data = new DataTransfer();
          data.setData('text/plain', t);
          data.setData('text/html', h);
          document.activeElement.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }));
        }, [text, html]);
        await open('#p1');
        await kb.press('End');
        await paste(' A\r\nB\r\n\r\nC', '<b>A</b>');
        await blur();
        await is('pegar pone solo el texto, y la línea en blanco parte el párrafo', 'cuatro</P>', 'cuatro A<br>B</P>\n<P class=x>C</P>');
        await undo();
        await open('td');
        await kb.press('End');
        await paste('1\n\n2', '');
        await blur();
        await is('…en una celda, saltos', 'celda', 'celda1<br><br>2');
        await undo();

        // Clic en otro sitio, y doble clic en otro bloque.
        await open('#p1');
        await kb.press('End');
        await kb.press('Enter');
        await kb.type('Q');
        await c.click('#p4');
        ok('un clic en otro elemento acepta y lo elige', !!(await until(async () => (await code()).includes('<P class=x>Q</P>') && /^p/.test(await s.panel.$eval('#path .crumb.cur', (e) => e.textContent)) && (await c.$eval('#p4', (e) => !e.isContentEditable)), 4000)), await code());
        await undo();
        await open('#p1');
        await kb.press('End');
        await kb.press('Control+b');
        await kb.type('W');
        await c.dblclick('#p4');
        ok('doble clic en otro bloque pasa a él', !!(await until(async () => (await code()).includes('<strong>W</strong>') && c.$eval('#p4', (e) => e.isContentEditable), 4000)), await code());
        await kb.press('End');
        await kb.type('.');
        await blur();
        ok('…y lo que no se toca conserva sus entidades', !!(await until(async () => (await code()).includes('Final de la p&aacute;gina.</p>'), 4000)), await code());
        await kb.press('Control+z');
        await until(async () => !(await code()).includes('gina.'), 3000);
        await undo();

        // Otra orden a mitad: detrás de lo escrito.
        await open('#p1');
        await pick('tres');
        await kb.press('Control+b');
        await c.evaluate(() => { window.scrollTo(0, 0); });
        await kb.press('Tab');
        ok('Tab lleva a la barra', await c.evaluate(() => { const h = document.querySelector('[data-tk-writebar]'); return document.activeElement === h && !!h.shadowRoot.activeElement; }));
        await kb.press('Escape');
        ok('…y Esc vuelve al texto', (await editing()) === 'p');
        await kb.press('Escape');
        await sleep(200);

        // Donde no se escribe, se dice por qué.
        await c.dblclick('#p3', { position: { x: 4, y: 8 } });
        ok('un párrafo con un campo no se abre y dice por qué', !!(await until(async () => /campo, un botón/.test(await status()), 3000)) && !(await editing()), await status());
        await c.click('#p2');
        await until(() => s.panel.$('#path .crumb:has-text("div")'), 3000);
        await s.panel.click('#path .crumb:has-text("div")');
        await sleep(300);
        await c.focus('body').catch(() => {});
        await kb.press('Enter');
        ok('una caja con bloques, tampoco', !!(await until(async () => /otros bloques/.test(await status()), 3000)) && !(await editing()), await status());
        if (name.endsWith('.aspx')) {
          await c.dblclick('#srv');
          ok('un párrafo con código de servidor, tampoco', !!(await until(async () => /código de servidor/.test(await status()), 3000)) && !(await editing()), await status());
        }
        await open('#suelto');
        ok('un enlace suelto se escribe sin barra', !(await c.$('[data-tk-writebar]')) && (await c.$eval('#suelto', (e) => e.isContentEditable)));
        await kb.press('Escape');
        await sleep(300);
        ok('al final, la página es la de partida', (await code()) === src, await code());
        ok('sin errores en el lienzo', errors.length === 0, errors.join(' | '));
      } finally { await close(s); }
    }
  },
};
