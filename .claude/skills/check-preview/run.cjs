// Headless preview checks. Usage: node run.cjs [scenario...]
const { chromium } = require('playwright');
const http = require('http'), fs = require('fs'), path = require('path');

const ROOT = path.resolve(__dirname, '../../..');
const DIST = path.join(ROOT, 'web/dist');
const FIX = path.join(ROOT, 'tests/fixtures');
const LOG = path.join(ROOT, 'build/logs');
const SHOT = process.env.SHOT === '1';
fs.mkdirSync(path.join(LOG, 'shots'), { recursive: true });

const MIME = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.woff2': 'font/woff2', '.svg': 'image/svg+xml' };
const server = http.createServer((q, r) => {
  // A stand-in for a document folder (https://doc.rustmd/<tab>/ in the app).
  if (q.url.startsWith('/__doc/')) {
    r.writeHead(200, { 'content-type': 'image/svg+xml' });
    return r.end('<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="20" height="10" fill="red"/></svg>');
  }
  const p = path.join(DIST, decodeURIComponent(new URL(q.url, 'http://x').pathname));
  if (!p.startsWith(DIST) || !fs.existsSync(p) || fs.statSync(p).isDirectory()) { r.writeHead(404); return r.end(); }
  r.writeHead(200, { 'content-type': MIME[path.extname(p)] || 'application/octet-stream' });
  fs.createReadStream(p).pipe(r);
});

const fixture = (n) => fs.readFileSync(path.join(FIX, n), 'utf8');
const bigDoc = (kb) => { let s = '', i = 0; while (s.length < kb * 1024) s += `## 節 ${++i}\n\n本文テキスト ${'あいうえお '.repeat(20)}\n\n- 項目 $x_${i}^2$\n\n`; return s; };

// Helpers available to scenarios.
const open = (page, text, tabId = 1) => page.evaluate(([text, tabId]) =>
  window.__host({ type: 'event', method: 'doc.open', params: { tabId, text, baseUrl: 'http://127.0.0.1/', cursor: 0, scroll: 0 } }), [text, tabId]);
const sent = (page, method) => page.evaluate((m) => window.__sent.filter((x) => x.method === m), method);
const waitSent = (page, method, n = 1, timeout = 10000) => page.waitForFunction(([m, n]) => window.__sent.filter((x) => x.method === m).length >= n, [method, n], { timeout });
let requestId = 1000;
const request = async (page, method, params) => {
  const id = ++requestId;
  await page.evaluate(([id, method, params]) => window.__host({ type: 'request', id, method, params }), [id, method, params]);
  await page.waitForFunction((id) => window.__sent.some((x) => x.type === 'response' && x.id === id), id, { timeout: 20000 });
  const res = await page.evaluate((id) => window.__sent.find((x) => x.type === 'response' && x.id === id), id);
  if (res.error) throw new Error(`${method}: ${res.error}`);
  return res.result;
};
const lastRenderMs = async (page) => { const s = await sent(page, 'render.done'); return s.length ? s[s.length - 1].params.renderMs : NaN; };

const scenarios = {
  async basic(page) {
    await open(page, fixture('basic.md')); await page.waitForSelector('.preview table', { state: 'attached' });
    for (const sel of ['pre code.hljs .hljs-keyword', 'blockquote.alert-note', '.footnotes', 'input.task-list-item-checkbox', 'h2[id]']) {
      if (!(await page.locator(`.preview ${sel}`).count())) throw new Error(`missing ${sel}`);
    }
    return {};
  },
  async copy(page) {
    // Copy button over code blocks: shown on hover in the block's top right corner, copies the code, never
    // part of the preview content (export) and hidden in print.
    await open(page, fixture('basic.md')); await page.waitForSelector('.preview pre code.hljs', { state: 'attached' });
    const pre = page.locator('.preview pre').first();
    await pre.scrollIntoViewIfNeeded(); await pre.hover();
    const button = page.locator('#preview > .code-copy');
    await button.waitFor({ state: 'visible', timeout: 3000 });
    const [b, p] = [await button.boundingBox(), await pre.boundingBox()];
    if (!b || !p || b.x < p.x || b.x + b.width > p.x + p.width || b.y < p.y || b.y + b.height > p.y + p.height) throw new Error(`button outside the block: ${JSON.stringify({ b, p })}`);
    // On top of the block (not covered by the pane it belongs to).
    const hit = await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.className ?? '', [b.x + b.width / 2, b.y + b.height / 2]);
    if (hit !== 'code-copy') throw new Error(`button covered by ${JSON.stringify(hit)} ${JSON.stringify({ b, p })}`);
    // The runner shoots copy.png after the scenario (the mouse has left by then): this one shows the button.
    if (SHOT) await page.screenshot({ path: path.join(LOG, 'shots', 'copy-hover.png') });
    const origin = new URL(page.url()).origin;
    await page.context().grantPermissions(['clipboard-read', 'clipboard-write'], { origin });
    await button.click();
    await page.waitForFunction(() => document.querySelector('#preview > .code-copy')?.dataset.state === 'copied', null, { timeout: 3000 });
    const [copied, expected] = await page.evaluate(async () => [await navigator.clipboard.readText(), document.querySelector('.preview pre').textContent.replace(/\n$/, '')]);
    if (copied !== expected) throw new Error(`clipboard: ${JSON.stringify(copied.slice(0, 80))}`);
    if (await page.locator('.preview .code-copy').count()) throw new Error('button inside the preview content');
    const { html } = await request(page, 'export.getHtml', { tabId: 1 });
    if (html.includes('code-copy')) throw new Error('export contains the copy button');
    await page.emulateMedia({ media: 'print' });
    const printed = await button.evaluate((el) => getComputedStyle(el).display);
    await page.emulateMedia({ media: 'screen' });
    if (printed !== 'none') throw new Error(`copy button in print: display ${printed}`);
    await page.mouse.move(1, 1);
    await button.waitFor({ state: 'hidden', timeout: 3000 });
    return {};
  },
  async math(page) {
    await open(page, fixture('math.md')); await page.waitForSelector('.preview .katex', { state: 'attached' });
    const n = await page.locator('.preview .katex').count(); const err = await page.locator('.preview .math-error').count();
    if (n < 2 || err < 1) throw new Error(`katex=${n} error=${err}`); return { katex: n };
  },
  async mermaid(page) {
    // Both diagrams: they are drawn one after another, and a late second one would count as drawn again.
    await open(page, fixture('mermaid.md')); await page.waitForFunction(() => document.querySelectorAll('.preview .mermaid svg').length === 2, null, { timeout: 15000 });
    const before = await page.evaluate(() => window.__mermaidRenders ?? -1);
    await page.locator('.cm-content').press('End'); await page.keyboard.type(' x'); await page.waitForTimeout(300);
    const after = await page.evaluate(() => window.__mermaidRenders ?? -1);
    if (before >= 0 && after !== before) throw new Error(`mermaid re-rendered (${before}->${after})`);
    // Labels stay inside their boxes (a wrong font measurement makes the boxes too narrow), and `.mermaid` is
    // only our element around each diagram: the export counts the diagrams by it.
    const classes = 'classDiagram\n  class DocumentRepository {\n    +String documentIdentifier\n    +saveDocument(path) bool\n  }\n  class 文書の保存 {\n    +上書き保存する()\n  }\n  DocumentRepository <|-- 文書の保存';
    await open(page, '```mermaid\n' + classes + '\n```\n', 2);
    await page.waitForSelector('.preview:not([hidden]) .mermaid svg g.node text', { state: 'attached', timeout: 15000 });
    const { count, labels, outside } = await page.evaluate(() => {
      const root = document.querySelector('.preview:not([hidden])');
      const outside = []; let labels = 0;
      for (const node of root.querySelectorAll('.mermaid svg g.node')) {
        const shapes = [...node.querySelectorAll('rect, path, polygon')].map((e) => e.getBoundingClientRect()).filter((b) => b.width > 0);
        const left = Math.min(...shapes.map((b) => b.left)), right = Math.max(...shapes.map((b) => b.right));
        for (const text of node.querySelectorAll('text')) {
          const b = text.getBoundingClientRect(); if (!b.width) continue;
          labels++; if (b.left < left - 1 || b.right > right + 1) outside.push(text.textContent.trim());
        }
      }
      return { count: root.querySelectorAll('.mermaid').length, labels, outside };
    });
    if (count !== 1) throw new Error(`.mermaid elements=${count}, expected 1`);
    if (labels < 5 || outside.length) throw new Error(`labels=${labels}, outside their box: ${JSON.stringify(outside)}`);
    return { labels };
  },
  async outline(page) {
    await open(page, fixture('basic.md')); await waitSent(page, 'outline.changed');
    const items = (await sent(page, 'outline.changed')).pop().params.items;
    const exp = (fixture('basic.md').match(/^#{1,6} /gm) || []).length;
    if (items.length !== exp) throw new Error(`headings ${items.length} != ${exp}`); return { headings: items.length };
  },
  async maxChars(page) {
    // Longer than [Preview] MaxChars: a notice instead of the preview, headings still reach the sidebar, no export.
    const ev = (method, params) => page.evaluate((m) => window.__host(m), { type: 'event', method, params });
    await ev('config.apply', { preview: { maxChars: 1000 } });
    const text = bigDoc(5);
    await open(page, text); await waitSent(page, 'outline.changed');
    if (!(await page.locator('.preview .preview-notice').count())) throw new Error('no notice');
    if (await page.locator('.preview .md-block').count()) throw new Error('preview rendered');
    const items = (await sent(page, 'outline.changed')).pop().params.items;
    const exp = (text.match(/^## /gm) || []).length;
    if (items.length !== exp) throw new Error(`headings ${items.length} != ${exp}`);
    let refused = false;
    try { await request(page, 'export.getHtml', { tabId: 1 }); } catch { refused = true; }
    if (!refused) throw new Error('export not refused');
    await ev('config.apply', { preview: { maxChars: 0 } });
    await page.waitForSelector('.preview .md-block', { state: 'attached' });
    if (await page.locator('.preview .preview-notice').count()) throw new Error('notice left');
    return { headings: items.length };
  },
  async find(page) {
    // Find in the preview: Ctrl+F in the preview opens its own box (the editor keeps CodeMirror's panel), counts
    // matches outside math, steps with Enter, marks matches without touching the DOM, never reaches export.
    await open(page, '# A\n\napple one\n\n- apple two\n\n| x |\n|---|\n| apple three |\n\n$apple$\n');
    await page.waitForSelector('.preview table', { state: 'attached' });
    await page.locator('.preview p').first().click();
    await page.keyboard.press('Control+f');
    const box = page.locator('#preview > .preview-find');
    await box.waitFor({ state: 'visible', timeout: 3000 });
    if (await page.locator('.cm-search').count()) throw new Error('editor search panel opened');
    if (!(await page.evaluate(() => document.activeElement?.classList.contains('preview-find-input')))) throw new Error('find box not focused');
    await page.keyboard.type('APPLE');
    const count = page.locator('.preview-find-count');
    await page.waitForFunction(() => document.querySelector('.preview-find-count')?.textContent === '1 / 3', null, { timeout: 3000 });
    await page.keyboard.press('Enter');
    await page.waitForFunction(() => document.querySelector('.preview-find-count')?.textContent === '2 / 3', null, { timeout: 3000 });
    const marks = await page.evaluate(() => [CSS.highlights.get('rustmd-find')?.size ?? 0, CSS.highlights.get('rustmd-find-current')?.size ?? 0, [...(CSS.highlights.get('rustmd-find-current') ?? [])].map(String)[0]]);
    if (marks[0] !== 2 || marks[1] !== 1 || marks[2] !== 'apple') throw new Error(`highlights ${JSON.stringify(marks)}`);
    const { html } = await request(page, 'export.getHtml', { tabId: 1 });
    if (html.includes('preview-find')) throw new Error('export contains the find box');
    await page.keyboard.press('Escape');
    await box.waitFor({ state: 'hidden', timeout: 3000 });
    if (await page.evaluate(() => CSS.highlights.size)) throw new Error('highlights left after closing');
    // The keyboard goes back to the preview it searched: arrow keys scroll it, Ctrl+F opens the box again.
    const focused = await page.evaluate(() => document.activeElement === document.querySelector('.preview:not([hidden])'));
    if (!focused) throw new Error(`focus after Escape: ${await page.evaluate(() => document.activeElement?.className ?? 'none')}`);
    await page.keyboard.press('Control+f');
    await box.waitFor({ state: 'visible', timeout: 3000 });
    await page.keyboard.press('Escape');
    await box.waitFor({ state: 'hidden', timeout: 3000 });
    // In the editor, Ctrl+F is CodeMirror's search panel as before.
    await page.locator('.cm-content').click();
    await page.keyboard.press('Control+f');
    await page.waitForSelector('.cm-search', { timeout: 3000 });
    if (await box.isVisible()) throw new Error('preview find box opened from the editor');
    // A large document: a match in a sleeping section is counted, woken and scrolled to.
    await open(page, bigDoc(400), 2);
    await page.waitForFunction(() => window.__sent.filter((x) => x.method === 'render.done' && x.params.tabId === 2).length > 0, null, { timeout: 20000 });
    await page.locator('.preview:not([hidden]) p').first().click();
    await page.keyboard.press('Control+f');
    await page.keyboard.type('節 2000');
    await page.waitForFunction(() => document.querySelector('.preview-find-count')?.textContent === '1 / 1', null, { timeout: 10000 });
    const seen = await page.evaluate(() => {
      const pane = document.querySelector('.preview:not([hidden])');
      const r = [...CSS.highlights.get('rustmd-find-current')][0].getBoundingClientRect(), p = pane.getBoundingClientRect();
      return { inView: r.top >= p.top && r.bottom <= p.bottom, sleeping: pane.querySelectorAll('.md-sleep').length };
    });
    if (!seen.inView || seen.sleeping === 0) throw new Error(`large: ${JSON.stringify(seen)}`);
    if (SHOT) await page.screenshot({ path: path.join(LOG, 'shots', 'find-large.png') });
    return { sleeping: seen.sleeping, counted: (await count.textContent()) ?? '' };
  },
  async sync(page) {
    // The editor places itself when its first frame is drawn (late on a cold start), so scroll only after that.
    const drawn = () => page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(r, 200)))));
    const scrollHalf = () => page.evaluate(() => { const ed = document.querySelector('.cm-scroller'); ed.scrollTop = (ed.scrollHeight - ed.clientHeight) / 2; });
    const previewRatio = () => page.evaluate(() => { const pv = document.querySelector('.preview:not([hidden])'); return pv.scrollTop / (pv.scrollHeight - pv.clientHeight); });
    const check = (name, ratio) => { if (!(Math.abs(ratio - 0.5) <= 0.05)) throw new Error(`${name}: preview ratio ${ratio.toFixed(3)}`); return +ratio.toFixed(3); };
    await open(page, bigDoc(50)); await waitSent(page, 'render.done'); await drawn();
    await scrollHalf(); await page.waitForTimeout(300);
    const ratio = check('scroll', await previewRatio());
    // Scrolled while the preview is still empty: it goes to the editor's position once it is rendered.
    await page.evaluate(() => window.__holdRender()); await open(page, bigDoc(50), 2); await drawn();
    await scrollHalf(); await page.waitForTimeout(300);
    if ((await sent(page, 'render.done')).length !== 1) throw new Error('the render was not held back');
    await page.evaluate(() => window.__releaseRender()); await waitSent(page, 'render.done', 2); await page.waitForTimeout(300);
    const lateRatio = check('scroll before the first render', await previewRatio());
    // Rendered while another tab is shown (a hidden preview cannot be scrolled): it goes to the line it was opened at
    // when it is shown again, also with scroll sync off.
    const ev = (method, params) => page.evaluate((m) => window.__host(m), { type: 'event', method, params });
    await ev('config.apply', { preview: { syncScroll: false } }); await page.evaluate(() => window.__holdRender());
    await ev('doc.open', { tabId: 3, text: bigDoc(50), baseUrl: 'http://127.0.0.1/', cursor: 0, scroll: 300 }); await drawn();
    await ev('doc.activate', { tabId: 1 }); await page.evaluate(() => window.__releaseRender()); await waitSent(page, 'render.done', 3);
    await ev('doc.activate', { tabId: 3 }); await page.waitForTimeout(300);
    const hiddenRatio = await previewRatio(); const expected = 300 / bigDoc(50).split('\n').length;
    if (!(Math.abs(hiddenRatio - expected) <= 0.05)) throw new Error(`rendered in the background: preview ratio ${hiddenRatio.toFixed(3)}, expected about ${expected.toFixed(3)}`);
    return { ratio, lateRatio, hiddenRatio: +hiddenRatio.toFixed(3) };
  },
  async typing(page) {
    await open(page, bigDoc(100)); await waitSent(page, 'render.done');
    await page.locator('.cm-content').click(); await page.waitForTimeout(300);
    const n = (await sent(page, 'render.done')).length;
    await page.keyboard.type('a');
    await waitSent(page, 'render.done', n + 1); const ms = await lastRenderMs(page);
    if (ms > 100) throw new Error(`renderMs ${ms} > 100`); return { renderMs: ms };
  },
  async tabs(page) {
    // Two tabs keep separate text, preview and dirty state; settings and commands reach the editor.
    const host = (m) => page.evaluate((m) => window.__host(m), m);
    const ev = (method, params) => host({ type: 'event', method, params });
    await ev('config.apply', { editor: { fontSize: 18, lineNumbers: false, tabSize: 2 }, preview: { syncScroll: true, maxWidth: 0 }, view: { mode: 'Split', splitRatio: 0.4 } });
    await open(page, '# one\n\nfirst', 1); await open(page, '# two\n\nsecond', 2);
    await page.waitForFunction(() => window.__sent.filter((x) => x.method === 'render.done').length >= 2);
    const visible = () => page.evaluate(() => [...document.querySelectorAll('.preview')].filter((p) => !p.hidden).map((p) => p.querySelector('h1')?.textContent));
    if (String(await visible()) !== 'two') throw new Error(`visible after open: ${await visible()}`);
    if (await page.locator('.cm-gutters').count()) throw new Error('lineNumbers=false not applied');
    await page.locator('.cm-content').click(); await page.keyboard.press('Control+End'); await page.keyboard.type('!');
    await ev('editor.command', { name: 'Bold' }); await page.keyboard.type('b');
    await ev('doc.activate', { tabId: 1 });
    if (String(await visible()) !== 'one') throw new Error(`visible after activate: ${await visible()}`);
    const edText = await page.locator('.cm-content').innerText();
    if (!edText.includes('first') || edText.includes('second')) throw new Error(`editor shows: ${edText}`);
    for (const [id, want] of [[1, '# one\n\nfirst'], [2, '# two\n\nsecond!**b**']]) {
      await host({ type: 'request', id: 100 + id, method: 'doc.getText', params: { tabId: id } });
      await page.waitForFunction((i) => window.__sent.some((x) => x.type === 'response' && x.id === i), 100 + id);
      const got = await page.evaluate((i) => window.__sent.find((x) => x.type === 'response' && x.id === i).result.text, 100 + id);
      if (got !== want) throw new Error(`tab ${id} text: ${JSON.stringify(got)}`);
    }
    const dirty = (await sent(page, 'doc.changed')).map((x) => `${x.params.tabId}:${x.params.dirty}`).join(',');
    if (dirty !== '2:true') throw new Error(`doc.changed: ${dirty}`);
    await ev('view.setMode', { mode: 'PreviewOnly' });
    if (await page.locator('#editor').isVisible()) throw new Error('editor visible in PreviewOnly');
    await ev('view.setMode', { mode: 'Split' });
    await ev('doc.close', { tabId: 1 }); await ev('doc.activate', { tabId: 2 });
    if (String(await visible()) !== 'two' || (await page.locator('.preview').count()) !== 1) throw new Error('close failed');
    await page.waitForFunction(() => window.__sent.filter((x) => x.method === 'status.update').pop()?.params.tabId === 2, null, { timeout: 2000 }).catch(() => {});
    const st = (await sent(page, 'status.update')).pop();
    if (!st || st.params.tabId !== 2 || st.params.line !== 3) throw new Error(`status: ${JSON.stringify(st && st.params)}`);
    return {};
  },
  async focus(page) {
    // Switching the view never leaves the keyboard in the pane it hides (or on the page itself): typing goes on in
    // the pane that is shown, and tab switches in PreviewOnly give the keyboard to the preview, not the hidden editor.
    const ev = (method, params) => page.evaluate((m) => window.__host(m), { type: 'event', method, params });
    const where = () => page.evaluate(() => {
      const a = document.activeElement;
      if (!a || a === document.body) return 'body';
      if (document.getElementById('editor').contains(a)) return a.closest('.cm-search') ? 'editor-search' : 'editor';
      if (a.classList.contains('preview-find-input')) return 'preview-find';
      return a.classList.contains('preview') && !a.hidden ? 'preview' : `other:${a.tagName}.${a.className}`;
    });
    const expect = async (want, step) => { const got = await where(); if (got !== want) throw new Error(`${step}: keyboard in ${got}, want ${want}`); };
    const text = () => request(page, 'doc.getText', { tabId: 1 }).then((r) => r.text);
    await open(page, '# A\n\napple\n', 1); await page.waitForSelector('.preview h1', { state: 'attached' });
    // Preview in use (plain click), then EditorOnly: typing reaches the editor without a click.
    await page.locator('.preview p').first().click(); await expect('preview', 'preview clicked');
    await ev('view.setMode', { mode: 'EditorOnly' }); await expect('editor', 'preview -> EditorOnly');
    await page.keyboard.type('x');
    if (!(await text()).includes('x')) throw new Error(`typing after EditorOnly: ${JSON.stringify(await text())}`);
    // Same with the preview's find box open.
    await ev('view.setMode', { mode: 'Split' });
    await page.locator('.preview p').first().click(); await page.keyboard.press('Control+f'); await expect('preview-find', 'find opened');
    await ev('view.setMode', { mode: 'EditorOnly' }); await expect('editor', 'find box -> EditorOnly');
    await page.keyboard.type('y');
    if (!(await text()).includes('y')) throw new Error(`typing after EditorOnly (find): ${JSON.stringify(await text())}`);
    // Editor (and its search panel) in use, then PreviewOnly: the shown preview gets the keyboard.
    await ev('view.setMode', { mode: 'Split' }); await page.locator('.cm-content').click();
    await ev('view.setMode', { mode: 'PreviewOnly' }); await expect('preview', 'editor -> PreviewOnly');
    await ev('view.setMode', { mode: 'Split' }); await page.locator('.cm-content').click(); await page.keyboard.press('Control+f');
    await expect('editor-search', 'editor search opened');
    await ev('view.setMode', { mode: 'PreviewOnly' }); await expect('preview', 'editor search -> PreviewOnly');
    // Opening, switching to and jumping in a tab while only the preview shows.
    await open(page, '# B\n\nbanana\n', 2); await expect('preview', 'doc.open in PreviewOnly');
    await ev('doc.activate', { tabId: 1 }); await expect('preview', 'doc.activate in PreviewOnly');
    await ev('outline.jump', { tabId: 1, line: 0 }); await expect('preview', 'outline.jump in PreviewOnly');
    // Back to a split view: nothing is hidden, the preview keeps the keyboard; EditorOnly moves it to the editor.
    await ev('view.setMode', { mode: 'SplitVertical' }); await expect('preview', 'PreviewOnly -> SplitVertical');
    await ev('view.setMode', { mode: 'EditorOnly' }); await expect('editor', 'SplitVertical -> EditorOnly');
    return {};
  },
  async drop(page) {
    // Dropped files are reported to the host (with the File objects) instead of being inserted by the editor.
    await open(page, 'text');
    await page.evaluate(() => {
      const dt = new DataTransfer(); dt.items.add(new File(['x'], 'pic.png', { type: 'image/png' }));
      const el = document.querySelector('.cm-content'); const r = el.getBoundingClientRect();
      for (const type of ['dragover', 'drop']) el.dispatchEvent(new DragEvent(type, { dataTransfer: dt, bubbles: true, cancelable: true, clientX: r.left + 5, clientY: r.top + 5 }));
    });
    await waitSent(page, 'drop.files');
    const d = (await sent(page, 'drop.files'))[0];
    if (d.__objects !== 1 || d.params.names[0] !== 'pic.png' || !d.params.onEditor) throw new Error(JSON.stringify(d));
    await page.evaluate(() => window.__host({ type: 'event', method: 'editor.insert', params: { tabId: 1, text: '[pic](pic.png)' } }));
    const text = await page.locator('.cm-content').innerText();
    if (!text.startsWith('[pic](pic.png)text')) throw new Error(`editor: ${text}`);
    return {};
  },
  async paste(page) {
    // A URL pasted over selected text becomes a link (design doc 6.10); other text pastes as it is.
    await open(page, 'See the docs here.');
    const pasteText = (text) => page.evaluate((text) => {
      const dt = new DataTransfer(); dt.setData('text/plain', text);
      document.querySelector('.cm-content').dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }));
    }, text);
    const select = async (from, length) => {
      await page.locator('.cm-content').click(); await page.keyboard.press('Control+Home');
      for (let i = 0; i < from; i++) await page.keyboard.press('ArrowRight');
      for (let i = 0; i < length; i++) await page.keyboard.press('Shift+ArrowRight');
    };
    const text = () => page.locator('.cm-content').innerText();
    await select(4, 8); await pasteText(' https://example.com/docs\n');
    if ((await text()) !== 'See [the docs](https://example.com/docs) here.') throw new Error(`link: ${await text()}`);
    await page.locator('.preview a[href="https://example.com/docs"]').waitFor({ state: 'attached', timeout: 5000 });
    // Typing goes on after the link; one undo brings the selected text back.
    await page.keyboard.type('!');
    if ((await text()) !== 'See [the docs](https://example.com/docs)! here.') throw new Error(`cursor: ${await text()}`);
    await page.keyboard.press('Control+z'); await page.keyboard.press('Control+z');
    if ((await text()) !== 'See the docs here.') throw new Error(`undo: ${await text()}`);
    // Not a URL: the selection is replaced as usual.
    await select(4, 8); await pasteText('the guide');
    if ((await text()) !== 'See the guide here.') throw new Error(`text: ${await text()}`);
    if ((await sent(page, 'paste.image')).length) throw new Error('paste.image sent for text');
    return {};
  },
  async links(page) {
    // Paths of files next to the document (design doc 6.10): completion inside a link target (fs.list) and a
    // wavy mark on links whose file is missing (fs.exists). The mock answers in place of the host.
    const answer = (method, reply) => page.evaluate(([method, reply]) => {
      for (const x of window.__sent) {
        if (x.type !== 'request' || x.method !== method || x.answered) continue;
        x.answered = true;
        const result = method === 'fs.exists' ? { exists: x.params.paths.map((p) => reply.includes(p)) } : { entries: reply[x.params.dir] ?? null };
        window.__host({ type: 'response', id: x.id, result });
      }
    }, [method, reply]);
    const asked = (method, n) => page.waitForFunction(([m, n]) => window.__sent.filter((x) => x.type === 'request' && x.method === m).length >= n, [method, n], { timeout: 5000 });
    const lastParams = (method) => page.evaluate((m) => window.__sent.filter((x) => x.method === m).pop().params, method);
    const existing = ['pic.png', 'images/shot 1.png'];
    // The document folder is the test server's /__doc/ (every image there answers), so the preview loads nothing that fails.
    await page.evaluate(() => window.__host({ type: 'event', method: 'doc.open', params: { tabId: 1, text: '![ok](pic.png) [gone](none.md) [web](https://example.com)\n\n', baseUrl: `${location.origin}/__doc/`, cursor: 0, scroll: 0 } }));
    await asked('fs.exists', 1);
    const first = await lastParams('fs.exists');
    if (first.tabId !== 1 || JSON.stringify(first.paths) !== '["pic.png","none.md"]') throw new Error(`exists: ${JSON.stringify(first)}`);
    await answer('fs.exists', existing);
    await page.waitForSelector('.cm-missing-link', { timeout: 5000 });
    const marks = await page.$$eval('.cm-missing-link', (e) => e.map((x) => x.textContent));
    if (JSON.stringify(marks) !== '["none.md"]') throw new Error(`marks: ${JSON.stringify(marks)}`);
    const style = await page.$eval('.cm-missing-link', (e) => getComputedStyle(e).textDecorationStyle);
    if (style !== 'wavy') throw new Error(`mark style: ${style}`);

    await page.locator('.cm-content').click(); await page.keyboard.press('Control+End');
    await page.keyboard.type('![](');
    await asked('fs.list', 1);
    const tree = { '': [{ name: 'images', dir: true }, { name: 'notes.md', dir: false }, { name: 'pic.png', dir: false }], images: [{ name: 'shot 1.png', dir: false }] };
    await answer('fs.list', tree);
    const items = page.locator('.cm-tooltip-autocomplete li');
    await items.first().waitFor({ timeout: 5000 });
    const shown = await items.allInnerTexts();
    if (shown.join('|') !== 'images/|pic.png') throw new Error(`options: ${shown.join('|')}`);
    // CodeMirror ignores Enter for a moment after the list opens (interactionDelay, 75 ms): a fast machine gets there first.
    await page.waitForTimeout(150);
    await page.keyboard.press('Enter');
    await asked('fs.list', 2);
    if ((await lastParams('fs.list')).dir !== 'images') throw new Error('folder not listed after picking it');
    await answer('fs.list', tree);
    await page.waitForFunction(() => document.querySelector('.cm-tooltip-autocomplete li')?.textContent === 'shot 1.png', null, { timeout: 5000 });
    await page.waitForTimeout(150);
    await page.keyboard.press('Enter');
    const line = await page.evaluate(() => [...document.querySelectorAll('.cm-line')].pop().textContent);
    if (!line.startsWith('![](images/shot%201.png')) throw new Error(`inserted: ${line}`);
    // The new link is checked too, and it exists: still a single mark.
    await page.keyboard.type(')');
    await page.waitForFunction(() => window.__sent.some((x) => x.method === 'fs.exists' && x.params.paths.includes('images/shot 1.png')), null, { timeout: 5000 });
    await answer('fs.exists', existing);
    await page.waitForTimeout(100);
    if ((await page.locator('.cm-missing-link').count()) !== 1) throw new Error('existing file marked');
    return {};
  },
  async theme(page) {
    // Dark palette reaches editor, preview and Mermaid (diagrams re-render with the dark theme).
    await open(page, fixture('mermaid.md')); await page.waitForSelector('.preview .mermaid svg', { state: 'attached', timeout: 15000 });
    const before = await page.evaluate(() => window.__mermaidRenders);
    await page.evaluate(() => window.__host({ type: 'event', method: 'config.apply', params: { theme: { dark: true, colors: { PreviewBackground: '#101010', EditorBackground: '#202020' }, css: '.preview h1 { letter-spacing: 3px; }' } } }));
    const st = await page.evaluate(() => ({
      pv: getComputedStyle(document.querySelector('.preview:not([hidden])')).backgroundColor,
      ed: getComputedStyle(document.querySelector('.cm-editor')).backgroundColor,
      h1: getComputedStyle(document.querySelector('.preview h1')).letterSpacing,
    }));
    if (st.pv !== 'rgb(16, 16, 16)' || st.ed !== 'rgb(32, 32, 32)' || st.h1 !== '3px') throw new Error(JSON.stringify(st));
    await page.waitForFunction((n) => window.__mermaidRenders >= n + 2 && document.querySelectorAll('.preview .mermaid[data-theme="dark"] svg').length === 2, before, { timeout: 15000 });
    return {};
  },
  async jump(page) {
    // outline.jump moves editor and preview; moving the cursor reports the current heading.
    await open(page, bigDoc(50)); await waitSent(page, 'outline.changed');
    const items = (await sent(page, 'outline.changed')).pop().params.items; const target = items[100];
    await page.evaluate((line) => window.__host({ type: 'event', method: 'outline.jump', params: { tabId: 1, line } }), target.line);
    await page.waitForFunction((i) => window.__sent.filter((x) => x.method === 'outline.current').pop()?.params.index === i, 100, { timeout: 3000 });
    const r = await page.evaluate((text) => {
      const pv = document.querySelector('.preview:not([hidden])');
      const h = [...pv.querySelectorAll('h2')].find((e) => e.textContent === text);
      const ed = document.querySelector('.cm-scroller');
      return { preview: Math.round(h.getBoundingClientRect().top - pv.getBoundingClientRect().top), editorTop: ed.scrollTop };
    }, target.text);
    if (Math.abs(r.preview) > 40 || r.editorTop <= 0) throw new Error(JSON.stringify(r));
    // A jump while one pane is hidden by the view mode: that pane shows the heading (and the editor its cursor)
    // once it is shown again, with scroll sync on and off, so typing never lands off screen.
    const ev = (method, params) => page.evaluate(([method, params]) => window.__host({ type: 'event', method, params }), [method, params]);
    const where = (text) => page.evaluate((text) => {
      const pv = document.querySelector('.preview:not([hidden])');
      const h = [...pv.querySelectorAll('h2')].find((e) => e.textContent === text);
      const sc = document.querySelector('.cm-scroller').getBoundingClientRect();
      const cursor = document.querySelector('.cm-cursor')?.getBoundingClientRect();
      const line = [...document.querySelectorAll('.cm-line')].find((e) => e.textContent === `## ${text}`)?.getBoundingClientRect();
      return {
        preview: Math.round(h.getBoundingClientRect().top - pv.getBoundingClientRect().top),
        editor: line ? Math.round(line.top - sc.top) : null,
        // A line put at the very top can sit a pixel or two above it, depending on the font's line height.
        cursorShown: !!cursor && cursor.top >= sc.top - 3 && cursor.bottom <= sc.bottom + 3,
      };
    }, text);
    const cases = [];
    for (const syncScroll of [true, false]) {
      await ev('config.apply', { preview: { syncScroll } });
      for (const [hide, index] of [['PreviewOnly', syncScroll ? 20 : 60], ['EditorOnly', syncScroll ? 180 : 140]]) {
        await ev('view.setMode', { mode: 'Split' }); await page.waitForTimeout(150);
        await ev('view.setMode', { mode: hide }); await page.waitForTimeout(150);
        await ev('outline.jump', { tabId: 1, line: items[index].line }); await page.waitForTimeout(150);
        if (hide === 'EditorOnly') {
          // The shown editor itself puts the heading at the top (scroll sync must not move it meanwhile).
          const e = await where(items[index].text);
          if (e.editor === null || Math.abs(e.editor) > 40 || !e.cursorShown) throw new Error(JSON.stringify({ syncScroll, hide, before: 'Split', ...e }));
        }
        await ev('view.setMode', { mode: 'Split' }); await page.waitForTimeout(400);
        const w = await where(items[index].text);
        cases.push({ syncScroll, hide, ...w });
        // Only the pane that was hidden is checked: the other one stays put while its width changes.
        const bad = hide === 'PreviewOnly' ? w.editor === null || Math.abs(w.editor) > 40 || !w.cursorShown : Math.abs(w.preview) > 40;
        if (bad) throw new Error(JSON.stringify(cases));
      }
    }
    await ev('config.apply', { preview: { syncScroll: true } });
    // A link to a heading of another document: the host sends the jump right behind doc.open, before the render.
    await open(page, bigDoc(50), 2);
    await ev('link.jump', { tabId: 2, fragment: encodeURIComponent('節-101') });
    await page.waitForFunction(() => { const c = window.__sent.filter((x) => x.method === 'outline.current').pop()?.params; return c?.tabId === 2 && c.index === 100; }, null, { timeout: 5000 });
    await page.waitForTimeout(400);
    const l = await where('節 101');
    if (Math.abs(l.preview) > 40 || !l.cursorShown) throw new Error(`link.jump: ${JSON.stringify(l)}`);
    return {};
  },
  async session(page) {
    // Restore: cursor, top line (editor and preview) and the unsaved flag come from doc.open; doc.reload keeps the
    // cursor and clears the flag; session.get reports positions (and text where asked).
    const ev = (method, params) => page.evaluate(([method, params]) => window.__host({ type: 'event', method, params }), [method, params]);
    const doc = bigDoc(50);
    await ev('doc.open', { tabId: 1, text: doc, baseUrl: '', cursor: 10, scroll: 120 });
    await ev('doc.open', { tabId: 2, text: 'untitled body', baseUrl: '', cursor: 4, dirty: true, activate: false });
    await waitSent(page, 'render.done', 1);
    await page.waitForTimeout(300);
    const pos = await request(page, 'session.get', { withText: [2] });
    const t1 = pos.tabs.find((t) => t.tabId === 1), t2 = pos.tabs.find((t) => t.tabId === 2);
    if (!t1 || Math.abs(t1.scroll - 120) > 1 || t1.cursor !== 10) throw new Error(`tab1 ${JSON.stringify(t1)}`);
    if (!t2 || t2.text !== 'untitled body' || t2.cursor !== 4 || t2.text === undefined || t1.text !== undefined) throw new Error(`tab2 ${JSON.stringify(t2)}`);
    // Line 120 of bigDoc is inside section 21 (6 lines per section): its heading is near the top of the preview.
    const pv = await page.evaluate(() => {
      const p = document.querySelector('.preview:not([hidden])');
      const h = [...p.querySelectorAll('h2')].find((e) => e.getBoundingClientRect().bottom > p.getBoundingClientRect().top + 1);
      return { top: p.scrollTop, heading: h ? h.textContent : '' };
    });
    if (pv.top <= 0 || !/^節 2[01]$/.test(pv.heading)) throw new Error(`preview ${JSON.stringify(pv)}`);
    // A tab opened in the background is rendered only once it is shown (design doc 6.4).
    const rendered2 = async () => (await sent(page, 'render.done')).filter((x) => x.params.tabId === 2).length;
    if (await rendered2()) throw new Error('background tab rendered before it was shown');
    // Untitled restored as dirty: editing back to the same text is still "dirty"; reload makes it clean.
    await ev('doc.activate', { tabId: 2 });
    await page.waitForFunction(() => window.__sent.some((x) => x.method === 'render.done' && x.params.tabId === 2), null, { timeout: 5000 });
    await ev('doc.reload', { tabId: 2, text: 'untitled BODY\nmore' });
    await page.waitForFunction(() => window.__sent.some((x) => x.method === 'doc.changed' && x.params.tabId === 2 && x.params.dirty === false), null, { timeout: 2000 });
    const text = await request(page, 'doc.getText', { tabId: 2 });
    if (text.text !== 'untitled BODY\nmore') throw new Error(`reload text ${JSON.stringify(text.text)}`);
    const p2 = (await request(page, 'session.get', {})).tabs.find((t) => t.tabId === 2);
    if (p2.cursor !== 4 || p2.text !== undefined) throw new Error(`after reload ${JSON.stringify(p2)}`);
    // Reloading a background tab re-renders it.
    const n = (await sent(page, 'render.done')).filter((x) => x.params.tabId === 1).length;
    await ev('doc.reload', { tabId: 1, text: '# changed\n\n' + doc });
    await page.waitForFunction((n) => window.__sent.filter((x) => x.method === 'render.done' && x.params.tabId === 1).length > n, n, { timeout: 5000 });
    return { scroll: t1.scroll, previewHeading: pv.heading };
  },
  async focusmode(page) {
    // Focus mode (design doc 6.12): every line but the cursor's block is dimmed, and the cursor line stays in the
    // vertical middle while typing and moving by key (also at the end of the document), but not after a click.
    const ev = (method, params) => page.evaluate(([method, params]) => window.__host({ type: 'event', method, params }), [method, params]);
    await open(page, bigDoc(50)); await waitSent(page, 'render.done', 1);
    await ev('view.setMode', { mode: 'EditorOnly' });
    await ev('config.apply', { editor: { focusMode: true } });
    const state = () => page.evaluate(() => {
      const sc = document.querySelector('.cm-scroller').getBoundingClientRect();
      const cursor = document.querySelector('.cm-cursor-primary, .cm-cursor')?.getBoundingClientRect();
      const lines = [...document.querySelectorAll('.cm-line')];
      const bright = lines.filter((l) => getComputedStyle(l).opacity === '1' && !l.classList.contains('cm-focus-dim')).map((l) => l.textContent);
      const dimmed = lines.filter((l) => l.classList.contains('cm-focus-dim')).length;
      const cursorLine = lines.find((l) => { const r = l.getBoundingClientRect(); return cursor && r.top <= cursor.top + 2 && r.bottom >= cursor.bottom - 2; });
      return {
        offset: cursor ? Math.round((cursor.top + cursor.bottom) / 2 - (sc.top + sc.bottom) / 2) : null,
        cursorDim: cursorLine ? cursorLine.classList.contains('cm-focus-dim') : null,
        bright, dimmed, lineHeight: cursor ? cursor.height : 0,
      };
    });
    const near = (s) => s.offset !== null && Math.abs(s.offset) <= Math.max(s.lineHeight, 24);
    // Place the cursor in a paragraph by clicking: the click itself does not move the view to the middle.
    // The last paragraph line that is fully on screen (how many fit depends on the font's line height); clicking one
    // below the window would make Playwright scroll it into view first.
    const paragraphs = page.locator('.cm-line', { hasText: '本文テキスト' });
    const height = await page.evaluate(() => document.querySelector('.cm-scroller').getBoundingClientRect().bottom);
    let target = paragraphs.first();
    for (let i = 6; i > 0; i--) {
      const box = await paragraphs.nth(i).boundingBox();
      if (box && box.y + box.height < height - 10) { target = paragraphs.nth(i); break; }
    }
    const before = await target.boundingBox();
    await target.click({ position: { x: 30, y: 5 } }); await page.waitForTimeout(200);
    const after = await target.boundingBox();
    if (Math.abs(after.y - before.y) > 2) throw new Error(`click scrolled ${before.y} -> ${after.y}`);
    let s = await state();
    if (s.cursorDim !== false || s.dimmed === 0) throw new Error(`dim ${JSON.stringify(s)}`);
    if (s.bright.length < 1 || !s.bright.every((t) => t.startsWith('本文テキスト') || t === '')) throw new Error(`bright ${JSON.stringify(s.bright)}`);
    // Moving and typing bring the cursor line to the middle.
    for (let i = 0; i < 12; i++) await page.keyboard.press('ArrowDown');
    await page.waitForTimeout(200);
    s = await state();
    if (!near(s) || s.cursorDim) throw new Error(`after keys ${JSON.stringify({ ...s, bright: undefined })}`);
    await page.keyboard.type('abc'); await page.keyboard.press('Enter'); await page.keyboard.type('def');
    await page.waitForTimeout(200);
    s = await state();
    if (!near(s)) throw new Error(`after typing ${JSON.stringify({ ...s, bright: undefined })}`);
    // The last line can come to the middle too (space below the document).
    await page.keyboard.press('Control+End'); await page.waitForTimeout(300);
    s = await state();
    if (!near(s)) throw new Error(`at end ${JSON.stringify({ ...s, bright: undefined })}`);
    if (SHOT) await page.screenshot({ path: path.join(LOG, 'shots', 'focusmode.png') });
    // Off again: nothing dimmed.
    await ev('config.apply', { editor: { focusMode: false } }); await page.waitForTimeout(100);
    s = await state();
    if (s.dimmed !== 0) throw new Error(`still dimmed ${s.dimmed}`);
    return {};
  },
  async palette(page) {
    // Command palette (design doc 6.11): palette.open shows the host's list over both panes, typing filters it,
    // Enter sends palette.run and gives the keyboard back to the editor that had it.
    const ev = (method, params) => page.evaluate(([method, params]) => window.__host({ type: 'event', method, params }), [method, params]);
    await open(page, '# Title\n\ntext'); await waitSent(page, 'render.done');
    await page.locator('.cm-content').click();
    const items = [
      { id: 40003, name: 'FileSave', title: '保存', category: 'ファイル', keys: ['Ctrl+S'] },
      { id: 40115, name: 'ToggleLineNumbers', title: '行番号', category: '表示', keys: [], checked: true },
      { id: 40011, name: 'FileReload', title: '再読込', category: 'ファイル', keys: [], disabled: true },
      { id: 40060, name: 'Bold', title: '太字', category: '挿入', keys: ['Ctrl+B'] },
    ];
    await ev('palette.open', { items });
    const box = page.locator('.palette');
    await box.waitFor({ state: 'visible', timeout: 3000 });
    if (!(await page.evaluate(() => document.activeElement?.classList.contains('palette-input')))) throw new Error('input not focused');
    // On top of both panes.
    const b = await box.boundingBox();
    const hit = await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.closest('.palette') !== null, [b.x + b.width / 2, b.y + 10]);
    if (!hit) throw new Error('palette covered');
    await page.keyboard.type('gyou');
    let rows = await page.locator('.palette-item').count();
    if (rows !== 0 || !(await page.locator('.palette-empty').isVisible())) throw new Error(`no-match ${rows}`);
    await page.locator('.palette-input').fill('bold');
    rows = await page.locator('.palette-item').count();
    if (rows !== 1) throw new Error(`filter ${rows}`);
    if (SHOT) await page.screenshot({ path: path.join(LOG, 'shots', 'palette-filter.png') });
    await page.keyboard.press('Enter');
    const run = (await sent(page, 'palette.run')).pop();
    if (!run || run.params.id !== 40060) throw new Error(`run ${JSON.stringify(run)}`);
    if (await box.isVisible()) throw new Error('still open');
    if (!(await page.evaluate(() => document.activeElement?.classList.contains('cm-content')))) throw new Error('focus not back in the editor');
    // Again: the command just run comes first; Esc closes without running.
    await ev('palette.open', { items });
    const first = await page.locator('.palette-item').first().getAttribute('data-name');
    if (first !== 'Bold') throw new Error(`recent first ${first}`);
    await page.keyboard.press('Escape');
    if ((await sent(page, 'palette.run')).length !== 1 || (await box.isVisible())) throw new Error('escape');
    return {};
  },
  async toc(page) {
    // [TOC] and emoji (design doc 6.7): the list is built in the page from the headings, its links scroll the
    // preview, it follows heading edits and is part of the export.
    const ev = (method, params) => page.evaluate(([method, params]) => window.__host({ type: 'event', method, params }), [method, params]);
    const text = '# 目次 :tada:\n\n[TOC]\n\n' + bigDoc(20);
    await open(page, text); await waitSent(page, 'outline.changed');
    await page.waitForSelector('.preview nav.md-toc a', { state: 'attached' });
    const exp = (text.match(/^#{1,6} /gm) || []).length;
    const links = await page.evaluate(() => [...document.querySelectorAll('.preview:not([hidden]) nav.md-toc a')].map((a) => [a.getAttribute('href'), a.textContent]));
    if (links.length !== exp) throw new Error(`links ${links.length} != ${exp}`);
    if (links[0][0] !== '#' + encodeURIComponent('目次-tada') || links[0][1] !== '目次 🎉') throw new Error(`first ${JSON.stringify(links[0])}`);
    const h1 = await page.evaluate(() => document.querySelector('.preview:not([hidden]) h1')?.textContent);
    if (h1 !== '目次 🎉') throw new Error(`h1 ${h1}`);
    // The sections are nested under the h1.
    if ((await page.locator('.preview nav.md-toc > ul > li > ul > li').count()) !== exp - 1) throw new Error('nesting');
    await page.locator('.preview nav.md-toc a', { hasText: /^節 30$/ }).click();
    await page.waitForFunction(() => {
      const p = document.querySelector('.preview:not([hidden])');
      const h = [...p.querySelectorAll('h2')].find((e) => e.textContent === '節 30');
      return h && Math.abs(h.getBoundingClientRect().top - p.getBoundingClientRect().top) < 40;
    }, null, { timeout: 3000 });
    // A new heading reaches the list.
    await ev('doc.reload', { tabId: 1, text: text + '## 追加の節\n' });
    await page.waitForFunction(() => [...document.querySelectorAll('.preview:not([hidden]) nav.md-toc a')].some((a) => a.textContent === '追加の節'), null, { timeout: 5000 });
    const html = (await request(page, 'export.getHtml', { tabId: 1 })).html;
    if (!/<nav class="md-toc"><ul><li><a href="#/.test(html) || !html.includes('追加の節')) throw new Error('export');
    if (SHOT) await page.screenshot({ path: path.join(LOG, 'shots', 'toc.png') });
    return { links: links.length + 1 };
  },
  async zoom(page) {
    // Per-pane zoom: config.apply sets it, ZoomIn acts on the pane used last, the host is told, exports are unaffected.
    const ev = (method, params) => page.evaluate(([method, params]) => window.__host({ type: 'event', method, params }), [method, params]);
    await open(page, '# Title\n\ntext  with\ttab'); await waitSent(page, 'render.done');
    await ev('config.apply', { editor: { fontSize: 10, showWhitespace: true }, preview: { fontSize: 20 }, view: { zoom: { editor: 150, preview: 100 } } });
    const size = () => page.evaluate(() => ({
      ed: getComputedStyle(document.querySelector('.cm-scroller')).fontSize,
      pv: getComputedStyle(document.querySelector('.preview:not([hidden])')).fontSize,
      ws: document.querySelectorAll('.cm-highlightSpace, .cm-highlightTab').length,
    }));
    let s = await size();
    if (s.ed !== '15px' || s.pv !== '20px' || s.ws === 0) throw new Error(`config ${JSON.stringify(s)}`);
    await page.locator('.preview:not([hidden]) h1').click();
    await ev('editor.command', { name: 'ZoomIn' });
    s = await size();
    const z = (await sent(page, 'view.zoomChanged')).pop();
    if (s.pv !== '22px' || s.ed !== '15px' || !z || z.params.preview !== 110 || z.params.editor !== 150) throw new Error(`zoom in ${JSON.stringify({ s, z })}`);
    await page.locator('.cm-content').click();
    await ev('editor.command', { name: 'ZoomReset' });
    s = await size();
    if (s.ed !== '10px' || s.pv !== '22px') throw new Error(`reset ${JSON.stringify(s)}`);
    const { html } = await request(page, 'export.getHtml', { tabId: 1 });
    if (html.includes('--preview-zoom') || !html.includes('--preview-font-size:20px')) throw new Error('export carries the zoom');
    return {};
  },
  async export(page) {
    // Stand-alone HTML: math and diagrams rendered everywhere, fonts and images embedded, print rules.
    const origin = new URL(page.url()).origin;
    const text = fixture('math.md') + '\n<!-- pagebreak -->\n\n![pic](pic.svg)\n\n' + fixture('mermaid.md');
    await page.evaluate(([text, base]) => window.__host({ type: 'event', method: 'doc.open', params: { tabId: 1, text, baseUrl: base } }), [text, origin + '/__doc/']);
    await page.waitForSelector('.preview img[src$="/__doc/pic.svg"]', { state: 'attached' });
    const light = { dark: false, colors: { PreviewBackground: '#ffffff', PreviewForeground: '#111111' } };
    const { html } = await request(page, 'export.getHtml', { tabId: 1, title: 'T <x>', theme: light, images: 'embed', fonts: 'embed', page: { size: 'A4 portrait', margin: '15mm' } });
    const need = ['<title>T &lt;x&gt;</title>', 'class="katex', '<svg', 'data:image/svg+xml', 'data:font/woff2', 'class="page-break"', '@page{size:A4 portrait;margin:15mm}', '--preview-bg:#ffffff'];
    for (const n of need) if (!html.includes(n)) throw new Error(`export lacks ${n}`);
    if (/md-pending|md-busy|data-src=/.test(html.slice(html.indexOf('<main')))) throw new Error('export body contains app internals');
    const rel = (await request(page, 'export.getHtml', { tabId: 1, images: 'relative', fonts: 'cdn' })).html;
    if (!rel.includes('src="pic.svg"') || !rel.includes('cdn.jsdelivr.net/npm/katex@')) throw new Error('relative/cdn export');
    // Fragment of the selection only.
    await page.locator('.cm-content').click(); await page.keyboard.press('Control+Home'); await page.keyboard.press('Shift+ArrowDown');
    const frag = await request(page, 'export.getHtml', { tabId: 1, fragment: true });
    if (!frag.html.startsWith('<h1') || frag.html.includes('katex') || frag.text !== '# 数式\n') throw new Error(`fragment: ${JSON.stringify(frag).slice(0, 200)}`);
    // The exported page renders on its own without errors.
    const out = await page.context().browser().newPage(); const errors = [];
    out.on('console', (m) => m.type() === 'error' && errors.push(m.text())); out.on('pageerror', (e) => errors.push(String(e)));
    await out.setContent(html, { waitUntil: 'load' });
    const ok = await out.evaluate(() => [document.querySelectorAll('.katex').length, document.querySelectorAll('.mermaid svg').length, getComputedStyle(document.body).backgroundColor]);
    if (SHOT) await out.screenshot({ path: path.join(LOG, 'shots', 'export-doc.png'), fullPage: true });
    await out.close();
    if (errors.length || ok[0] < 2 || ok[1] !== 2 || ok[2] !== 'rgb(255, 255, 255)') throw new Error(`exported page: ${JSON.stringify(ok)} ${errors[0] ?? ''}`);
    return { kb: Math.round(html.length / 1024) };
  },
  async large(page) {
    // Design target (6.4): a 10MB document is editable within 3s. The preview may finish later, but must not
    // block input while it fills in. The text is generated inside the page so Playwright transfer time is not measured.
    const r = await page.evaluate(async (kb) => {
      let s = '', i = 0; while (s.length < kb * 1024) s += `## 節 ${++i}\n\n本文テキスト ${'あいうえお '.repeat(20)}\n\n- 項目 $x_${i}^2$\n\n`;
      const frame = () => new Promise((r) => requestAnimationFrame(() => setTimeout(r, 0)));
      // Measures the full render pipeline, so the [Preview] MaxChars limit (which would stop it) is off.
      window.__host({ type: 'event', method: 'config.apply', params: { preview: { maxChars: 0 } } });
      await frame();
      const n = window.__sent.length, t0 = performance.now();
      window.__host({ type: 'event', method: 'doc.open', params: { tabId: 1, text: s, baseUrl: 'http://127.0.0.1/', cursor: 0, scroll: 0 } });
      await frame();
      if (!document.querySelector('.cm-content').textContent.includes('節 1')) throw new Error('editor is empty');
      const openMs = Math.round(performance.now() - t0);
      let stallMs = 0, last = performance.now();
      while (!window.__sent.slice(n).some((x) => x.method === 'render.done')) {
        if (performance.now() - t0 > 30000) throw new Error('timeout'); await new Promise((r) => setTimeout(r, 5));
        const now = performance.now(); stallMs = Math.max(stallMs, now - last); last = now;
      }
      return { openMs, previewMs: Math.round(performance.now() - t0), stallMs: Math.round(stallMs) };
    }, 10 * 1024);
    if (r.openMs > 3000) throw new Error(`open ${r.openMs}ms > 3000`);
    if (r.previewMs > 10000) throw new Error(`preview ${r.previewMs}ms > 10000`);
    if (r.stallMs > 500) throw new Error(`main thread stalled ${r.stallMs}ms while the preview was filling in`);
    return r;
  },
};

(async () => {
  const want = process.argv.slice(2); const names = want.length ? want : Object.keys(scenarios);
  await new Promise((r) => server.listen(0, '127.0.0.1', r)); const url = `http://127.0.0.1:${server.address().port}/index.html`;
  const prevFile = path.join(LOG, 'preview-metrics.json');
  const prev = fs.existsSync(prevFile) ? JSON.parse(fs.readFileSync(prevFile, 'utf8')) : {}; const metrics = {};
  let failed = 0;
  for (const name of names) {
    if (!scenarios[name]) { console.log(`?    ${name} (unknown scenario)`); failed++; continue; }
    // A fresh browser per scenario: timings must not include garbage left behind by earlier scenarios.
    const browser = await chromium.launch();
    const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
    const errors = []; page.on('console', (m) => m.type() === 'error' && errors.push(m.text())); page.on('pageerror', (e) => errors.push(String(e)));
    page.setDefaultTimeout(10000);
    page.on('response', (r) => r.status() >= 400 && errors.push(`HTTP ${r.status()} ${r.url()}`));
    await page.addInitScript({ path: path.join(__dirname, 'mock-bridge.js') });
    try {
      await page.goto(url); await page.waitForFunction(() => window.__sent.some((x) => x.method === 'app.ready'), null, { timeout: 10000 });
      const r = await scenarios[name](page);
      if (errors.length) throw new Error(`console errors: ${errors.slice(0, 3).join(' | ')}`);
      metrics[name] = r; const d = Object.entries(r).map(([k, v]) => {
        const p = prev[name]?.[k]; const warn = typeof v === 'number' && /Ms$/.test(k) && p && v > p * 1.2 ? ' WARN(+20%)' : '';
        return `${k}=${v}${p !== undefined ? `(前回${p})` : ''}${warn}`; }).join(' ');
      console.log(`OK   ${name} ${d}`);
    } catch (e) { failed++; console.log(`FAIL ${name}: ${String(e.message).split('\n')[0]}`); }
    if (SHOT) await page.screenshot({ path: path.join(LOG, 'shots', `${name}.png`) });
    await browser.close();
  }
  fs.writeFileSync(prevFile, JSON.stringify({ ...prev, ...metrics }, null, 1));
  server.close(); process.exit(failed ? 1 : 0);
})();
