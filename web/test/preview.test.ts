// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import { Preview } from '../src/preview/preview';
import { packBlocks, type RenderResult } from '../src/protocol';

const result = (prefix: number, suffix: number, htmls: string[], lineDelta = 0, firstLine = 0): RenderResult => ({
  type: 'result',
  seq: 1,
  tabId: 1,
  prefix,
  suffix,
  lineDelta,
  blocks: packBlocks(htmls.map((html, i) => ({ html, line: firstLine + i * 2, endLine: firstLine + i * 2 + 1 }))),
  lineCount: 100,
  headings: null,
  workerMs: 0,
});
const apply = (p: Preview, r: RenderResult) => {
  let done = false;
  p.apply(r, () => (done = true));
  expect(done).toBe(true);
};
const blocks = (p: Preview) => Array.from(p.root.querySelectorAll('.md-block'));
const texts = (p: Preview) => blocks(p).map((e) => e.textContent);

describe('Preview', () => {
  it('applies patches and keeps untouched block elements', () => {
    const p = new Preview(document.createElement('div'));
    apply(p, result(0, 0, ['<p>a</p>', '<p>b</p>', '<p>c</p>']));
    expect(texts(p)).toEqual(['a', 'b', 'c']);
    const [a, , c] = blocks(p);

    apply(p, result(1, 1, ['<p>B</p>', '<p>new</p>'], 2, 2));
    expect(texts(p)).toEqual(['a', 'B', 'new', 'c']);
    expect(blocks(p)[0]).toBe(a);
    expect(blocks(p)[3]).toBe(c);
    expect([0, 1, 2, 3].map((i) => p.lineOf(i))).toEqual([0, 2, 4, 6]);

    apply(p, result(1, 1, [], -4));
    expect(texts(p)).toEqual(['a', 'c']);
    expect(p.lineOf(1)).toBe(2);
    p.clear();
    expect(p.blockCount).toBe(0);
  });

  it('measures blocks inside a section from the preview, not from the section', () => {
    // Current Chromium makes a content-visibility section the offset parent of its blocks. Fake that layout:
    // block 0 at 0 directly in the root, blocks 1 and 2 inside a section at 100 (offsets 0 and 50 within it).
    const p = new Preview(document.createElement('div'));
    apply(p, result(0, 0, ['<p>a</p>', '<p>b</p>', '<p>c</p>']));
    const [a, b, c] = blocks(p) as HTMLElement[];
    const section = document.createElement('div');
    p.root.append(section);
    section.append(b!, c!);
    const layout = (el: HTMLElement, parent: HTMLElement, top: number, height: number) => {
      Object.defineProperty(el, 'offsetParent', { get: () => parent });
      Object.defineProperty(el, 'offsetTop', { get: () => top });
      Object.defineProperty(el, 'offsetHeight', { get: () => height });
    };
    layout(a!, p.root, 0, 100);
    layout(section, p.root, 100, 100);
    layout(b!, section, 0, 50);
    layout(c!, section, 50, 50);
    expect([a, b, c].map((e) => p.blockTop(e!))).toEqual([0, 100, 150]);
    expect(p.blocksBetween(120, 130)).toEqual([1, 2]);
    expect(p.blocksBetween(160, 170)).toEqual([2, 3]);
    expect(p.topForLine(2)).toBe(100);
    expect(p.lineForTop(150)).toBe(4);
  });

  it('removes scripts and event handlers', () => {
    const p = new Preview(document.createElement('div'));
    apply(p, result(0, 0, ['<p onclick="x()">a<script>alert(1)</script></p>']));
    expect(p.root.querySelector('script')).toBeNull();
    expect(p.root.querySelector('[onclick]')).toBeNull();
  });

  it('keeps one wrapper per block even with unbalanced raw HTML', () => {
    const p = new Preview(document.createElement('div'));
    apply(p, result(0, 0, ['<div><b>open', '<p>next</p>', '</div><p>tail</p>']));
    expect(p.blockCount).toBe(3);
    expect(blocks(p).length).toBe(3);
    expect(blocks(p)[1]!.textContent).toBe('next');
  });

  it('applies large patches in slices and edits inside sections', async () => {
    const p = new Preview(document.createElement('div'));
    const many = Array.from({ length: 1000 }, (_, i) => `<p>${i}</p>`);
    await new Promise<void>((done) => p.apply(result(0, 0, many), done));
    expect(p.blockCount).toBe(1000);
    expect(texts(p)).toEqual(many.map((_, i) => String(i)));
    expect(p.root.querySelectorAll('.md-section').length).toBeGreaterThan(1);

    apply(p, result(500, 499, ['<p>x</p>', '<p>y</p>'], 2, 1000));
    expect(texts(p).slice(499, 503)).toEqual(['499', 'x', 'y', '501']);
    expect(p.lineOf(502)).toBe(1004);

    // Removing every block also removes the emptied section wrappers.
    apply(p, result(0, 0, []));
    expect(p.root.childNodes.length).toBe(0);
  });

  it('showNotice replaces the document with a notice and clear removes it', () => {
    const p = new Preview(document.createElement('div'));
    apply(p, result(0, 0, ['<p>a</p>', '<p>b</p>']));
    p.showNotice('too large');
    expect(blocks(p)).toEqual([]);
    expect(p.blockCount).toBe(0);
    expect(p.root.querySelector('.preview-notice')?.textContent).toBe('too large');
    apply(p, result(0, 0, ['<p>c</p>']));
    expect(texts(p)).toEqual(['c']);
    expect(p.root.querySelector('.preview-notice')).toBeNull();
  });

  it('looks relative images up again when the document moves to another folder', () => {
    const p = new Preview(document.createElement('div'));
    const base = 'https://doc.rustmd/1/';
    const src = () => p.root.querySelector('img')!.getAttribute('src');
    apply(p, result(0, 0, ['<p><img src="img/a.png"></p>']));
    expect(src()).toBeNull(); // untitled: nothing to resolve against
    p.setBaseUrl(base);
    expect(src()).toBe(`${base}img/a.png`);
    // The base is the same for every folder: only a new address makes the browser ask again.
    p.setBaseUrl(base);
    expect(src()).toBe(`${base}img/a.png?folder=1`);
    p.setBaseUrl(base);
    expect(src()).toBe(`${base}img/a.png?folder=2`);
  });

  it('abandons a sliced apply when cleared', async () => {
    const p = new Preview(document.createElement('div'));
    let done = false;
    p.apply(
      result(
        0,
        0,
        Array.from({ length: 200000 }, () => '<p>a</p>'),
      ),
      () => (done = true),
    );
    p.clear();
    await new Promise((r) => setTimeout(r, 30));
    expect(done).toBe(false);
    expect(p.blockCount).toBe(0);
  });
});

describe('タスクリストのチェックボックス', () => {
  const box = (checked = false) =>
    `<ul><li class="task-list-item"><input class="task-list-item-checkbox"${checked ? ' checked=""' : ''} type="checkbox"> t</li></ul>`;

  it('チェックボックスのとき、ブロックの行範囲と何番目かを返す', () => {
    const p = new Preview(document.createElement('div'));
    apply(p, result(0, 0, ['<p>a</p>', box() + box(true)]));
    const second = p.root.querySelectorAll<HTMLElement>('input.task-list-item-checkbox')[1]!;
    expect(p.taskAt(second)).toEqual({ from: 2, to: 100, nth: 1 });
  });

  it('チェックボックスではない要素のとき、null を返す', () => {
    const p = new Preview(document.createElement('div'));
    apply(p, result(0, 0, ['<p>a</p>']));
    expect(p.taskAt(p.root.querySelector('p')!)).toBeNull();
  });
});
