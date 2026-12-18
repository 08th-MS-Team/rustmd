// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { exportBody } from '../src/export/export';
import { Preview } from '../src/preview/preview';
import { packBlocks, type RenderResult } from '../src/protocol';

// Large enough for lazily laid-out sections (LAZY_BLOCKS = 4000 in preview.ts).
const COUNT = 4100;

const bigResult = (): RenderResult => ({
  type: 'result',
  seq: 1,
  tabId: 1,
  prefix: 0,
  suffix: 0,
  lineDelta: 0,
  blocks: packBlocks(
    Array.from({ length: COUNT }, (_, i) => ({
      html: i === 1 ? '<h2 id="midashi-2">見出し</h2>' : `<p>本文 ${i}</p>`,
      line: i * 2,
      endLine: i * 2 + 1,
    })),
  ),
  lineCount: COUNT * 2,
  headings: null,
  workerMs: 0,
});

// The preview pane is always in the page (sections are only measured while connected).
const newPreview = () => new Preview(document.body.appendChild(document.createElement('div')));
const applyAll = (p: Preview, r: RenderResult) => new Promise<void>((resolve) => p.apply(r, resolve));

beforeEach(() => {
  // jsdom has no layout: give elements a height so a section can be measured before sleeping.
  vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockReturnValue(20);
});

afterEach(() => {
  vi.restoreAllMocks();
  document.body.replaceChildren();
});

describe('Preview の休眠', () => {
  it('大きな文書のセクションを休眠させたとき、セクションの高さを保ったままブロックの中身を外す', async () => {
    const p = newPreview();
    await applyAll(p, bigResult());
    const section = p.root.querySelector<HTMLElement>('.md-lazy')!;
    const block = section.querySelector<HTMLElement>('.md-block')!;

    p.sleepSection(section);

    expect(p.isSleeping(block)).toBe(true);
    expect(block.childNodes.length).toBe(0);
    expect(section.style.height).toBe('20px');
    expect(p.blockCount).toBe(COUNT);
  });

  it('休眠中のブロックを書き出すとき、元の HTML から中身を作り直す', async () => {
    const p = newPreview();
    await applyAll(p, bigResult());
    const section = p.root.querySelector<HTMLElement>('.md-lazy')!;
    const block = section.querySelector<HTMLElement>('.md-block')!;
    p.sleepSection(section);

    const content = p.contentOf(block);

    expect(content.textContent).toBe('本文 0');
    expect(p.isSleeping(block)).toBe(true);
  });

  it('セクションが画面に近づいたとき、休眠中のブロックの中身を戻す', async () => {
    const p = newPreview();
    await applyAll(p, bigResult());
    const section = p.root.querySelector<HTMLElement>('.md-lazy')!;
    const block = section.querySelector<HTMLElement>('.md-block')!;
    p.sleepSection(section);

    p.wakeSection(section);

    expect(p.isSleeping(block)).toBe(false);
    expect(block.textContent).toBe('本文 0');
    expect(section.style.height).toBe('');
    expect(section.style.containIntrinsicSize).toBe('auto 20px');
  });

  it('休眠中のブロックにある見出しへリンクで飛ぶとき、そのブロックを起こして要素を返す', async () => {
    const p = newPreview();
    await applyAll(p, bigResult());
    p.sleepSection(p.root.querySelector<HTMLElement>('.md-lazy')!);

    const target = p.elementById('midashi-2');

    expect(target?.textContent).toBe('見出し');
  });

  it('非表示のタブのとき、高さを測れないので休眠させない', async () => {
    const p = newPreview();
    await applyAll(p, bigResult());
    p.root.hidden = true;
    const section = p.root.querySelector<HTMLElement>('.md-lazy')!;

    p.sleepSection(section);

    expect(p.isSleeping(section.querySelector<HTMLElement>('.md-block')!)).toBe(false);
  });

  it('書き出しでは、休眠中のブロックも含めて全文を出す', async () => {
    const p = newPreview();
    await applyAll(p, bigResult());
    const section = p.root.querySelector<HTMLElement>('.md-lazy')!;
    p.sleepSection(section);
    const html = await exportBody(p);
    expect(html).toContain('本文 0');
    expect(html).toContain(`本文 ${COUNT - 1}`);
    expect(html.match(/<p>/g)?.length).toBe(COUNT - 1);
  });

  it('アンカーの移動先を探すとき、id を本文に含むだけのブロックは起こさない', async () => {
    const p = newPreview();
    const r = bigResult();
    const blocks = Array.from({ length: COUNT }, (_, i) => ({
      html: i === COUNT - 1 ? '<h2 id="two">two</h2>' : `<p>two ${i}</p>`,
      line: i * 2,
      endLine: i * 2 + 1,
    }));
    await applyAll(p, { ...r, blocks: packBlocks(blocks) });
    for (const section of Array.from(p.root.querySelectorAll<HTMLElement>('.md-lazy'))) p.sleepSection(section);
    const target = p.elementById('two');
    expect(target?.tagName).toBe('H2');
    let awake = 0;
    for (let i = 0; i < COUNT; i++) if (!p.isSleeping(p.blockAt(i)!)) awake++;
    expect(awake).toBeLessThan(10);
  });
});
