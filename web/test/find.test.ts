// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { FindBar } from '../src/preview/find-bar';
import { blockText, findAll, PreviewFind, rangeIn, type FindState } from '../src/preview/find';
import { Preview } from '../src/preview/preview';
import { findLabels } from '../src/i18n';
import { packBlocks, type RenderResult } from '../src/protocol';

const result = (htmls: string[], seq = 1): RenderResult => ({
  type: 'result',
  seq,
  tabId: 1,
  prefix: 0,
  suffix: 0,
  lineDelta: 0,
  blocks: packBlocks(htmls.map((html, i) => ({ html, line: i * 2, endLine: i * 2 + 1 }))),
  lineCount: htmls.length * 2,
  headings: null,
  workerMs: 0,
});

const newPreview = () => new Preview(document.body.appendChild(document.createElement('div')));
const applyAll = (p: Preview, r: RenderResult) => new Promise<void>((resolve) => p.apply(r, resolve));

/** A PreviewFind on `p` whose slices run synchronously, and the states it reported. */
function setup(p: Preview) {
  const states: FindState[] = [];
  const find = new PreviewFind({ preview: () => p, onChange: (s) => states.push(s), defer: (fn) => fn() });
  return { find, states };
}

afterEach(() => {
  vi.restoreAllMocks();
  document.body.replaceChildren();
});

describe('blockText', () => {
  it('インラインの要素をまたいだ文字列はつながり、段落・セルが違えば区切る', () => {
    const div = document.createElement('div');
    div.innerHTML = '<p>foo <strong>bar</strong></p><table><tr><td>a</td><td>b</td></tr></table>';

    const t = blockText(div);

    expect(t.text).toBe('foo bar\na\nb');
  });

  it('数式・図・スクリプトの中は探さない', () => {
    const div = document.createElement('div');
    div.innerHTML = '<p>x <span class="math">x^2</span> y</p><div class="mermaid"><svg><text>A</text></svg></div>';

    expect(blockText(div).text).toBe('x  y');
  });
});

describe('findAll', () => {
  it('既定では大文字と小文字を区別せず、記号は文字どおりに探す', () => {
    expect(findAll('Foo foo FOO', 'foo', false)).toEqual([
      [0, 3],
      [4, 7],
      [8, 11],
    ]);
    expect(findAll('Foo foo FOO', 'foo', true)).toEqual([[4, 7]]);
    expect(findAll('a.b axb (c)', 'a.b', false)).toEqual([[0, 3]]);
    expect(findAll('f(x) (c)', '(c)', false)).toEqual([[5, 8]]);
  });

  it('空の検索語では何も返さない', () => {
    expect(findAll('abc', '', false)).toEqual([]);
  });
});

describe('rangeIn', () => {
  it('テキストノードをまたぐ一致を 1 つの範囲にする', () => {
    const div = document.createElement('div');
    div.innerHTML = '<p>hello <em>wor</em>ld</p>';
    const t = blockText(div);
    const [[s, e]] = findAll(t.text, 'o world', false) as [[number, number]];

    expect(rangeIn(t, s, e).toString()).toBe('o world');
  });
});

describe('PreviewFind', () => {
  it('検索すると件数と現在位置を知らせ、次へ・前へは端で折り返す', async () => {
    const p = newPreview();
    await applyAll(p, result(['<p>apple</p>', '<p>banana apple</p>', '<p>cherry</p>', '<p>Apple pie</p>']));
    const { find, states } = setup(p);

    await find.search('apple');
    expect(states.at(-1)).toEqual({ query: 'apple', current: 1, total: 3 });

    await find.step(1);
    await find.step(1);
    expect(find.state().current).toBe(3);
    await find.step(1);
    expect(find.state().current).toBe(1);
    await find.step(-1);
    expect(find.state().current).toBe(3);
  });

  it('大文字と小文字を区別すると件数が変わり、一致しない語では 0 件になる', async () => {
    const p = newPreview();
    await applyAll(p, result(['<p>apple</p>', '<p>Apple</p>']));
    const { find } = setup(p);

    await find.search('Apple', true);
    expect(find.state()).toEqual({ query: 'Apple', current: 1, total: 1 });

    await find.search('durian');
    expect(find.state()).toEqual({ query: 'durian', current: 0, total: 0 });
  });

  it('プレビューを描き直したとき、現在の一致を同じ行の近くに保つ', async () => {
    const p = newPreview();
    await applyAll(p, result(['<p>x</p>', '<p>x</p>', '<p>x</p>']));
    const { find } = setup(p);
    await find.search('x');
    await find.step(1);
    expect(find.state().current).toBe(2);

    // The block at that line (2) no longer matches: the next match after it becomes current.
    await applyAll(p, result(['<p>x</p>', '<p>y</p>', '<p>x</p>', '<p>x</p>'], 2));
    await find.refresh();

    expect(find.state()).toEqual({ query: 'x', current: 2, total: 3 });
    expect(p.blockAt(2)!.textContent).toBe('x');
  });

  it('閉じると検索語を消し、件数を知らせない', async () => {
    const p = newPreview();
    await applyAll(p, result(['<p>x</p>']));
    const { find } = setup(p);
    await find.search('x');

    find.close();

    expect(find.state()).toEqual({ query: '', current: 0, total: 0 });
  });
});

describe('PreviewFind と休眠中のブロック', () => {
  const COUNT = 4100;
  beforeEach(() => {
    vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockReturnValue(20);
  });

  it('休眠中のブロックも Worker の HTML から数え、そこへ移るときに起こす', async () => {
    const p = newPreview();
    const htmls = Array.from({ length: COUNT }, (_, i) =>
      i === 3000 ? '<p>needle &amp; thread</p>' : `<p>本文 ${i}</p>`,
    );
    await applyAll(p, result(htmls));
    const block = p.blockAt(3000)!;
    p.sleepSection(block.closest<HTMLElement>('.md-lazy')!);
    expect(p.isSleeping(block)).toBe(true);
    const { find } = setup(p);

    await find.search('needle & thread');

    expect(find.state()).toEqual({ query: 'needle & thread', current: 1, total: 1 });
    expect(p.isSleeping(block)).toBe(false);
    expect(block.textContent).toBe('needle & thread');
  });
});

describe('FindBar', () => {
  const labels = () => findLabels('ja');

  it('開くと選択した語で探し、Enter で次へ、Esc で閉じる', async () => {
    const host = document.body.appendChild(document.createElement('div'));
    const p = new Preview(host.appendChild(document.createElement('div')));
    await applyAll(p, result(['<p>go</p>', '<p>go go</p>']));
    const find = new PreviewFind({ preview: () => p, onChange: (s) => bar.update(s), defer: (fn) => fn() });
    const bar = new FindBar(host, find, labels);
    const input = host.querySelector<HTMLInputElement>('.preview-find-input')!;
    const count = host.querySelector('.preview-find-count')!;

    bar.open('go');
    await vi.waitFor(() => expect(count.textContent).toBe('1 / 3'));
    expect(document.activeElement).toBe(input);

    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await vi.waitFor(() => expect(count.textContent).toBe('2 / 3'));
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', shiftKey: true, bubbles: true }));
    await vi.waitFor(() => expect(count.textContent).toBe('1 / 3'));

    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    expect(bar.isOpen).toBe(false);
    expect(find.query).toBe('');
  });

  it('Esc や × で閉じるとキーボードをプレビューへ返し、入力欄にいなければ動かさない', async () => {
    const host = document.body.appendChild(document.createElement('div'));
    const pane = host.appendChild(document.createElement('div'));
    pane.tabIndex = -1;
    const p = new Preview(pane);
    await applyAll(p, result(['<p>go</p>']));
    const find = new PreviewFind({ preview: () => p, onChange: (s) => bar.update(s), defer: (fn) => fn() });
    const returnFocus = vi.fn(() => pane.focus());
    const bar = new FindBar(host, find, labels, returnFocus);
    const input = host.querySelector<HTMLInputElement>('.preview-find-input')!;

    bar.open('go');
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    expect(returnFocus).toHaveBeenCalledTimes(1);
    expect(document.activeElement).toBe(pane);

    bar.open();
    host.querySelector<HTMLButtonElement>('.preview-find-close')!.click();
    expect(returnFocus).toHaveBeenCalledTimes(2);

    // Closed from elsewhere (the focus is already in the editor, say): the focus stays where it is.
    const other = document.body.appendChild(document.createElement('input'));
    bar.open();
    other.focus();
    bar.close();
    expect(returnFocus).toHaveBeenCalledTimes(2);
    expect(document.activeElement).toBe(other);
  });

  it('一致がないときは「一致なし」と出し、英語ではラベルも英語になる', async () => {
    const host = document.body.appendChild(document.createElement('div'));
    const p = new Preview(host.appendChild(document.createElement('div')));
    await applyAll(p, result(['<p>a</p>']));
    let language: 'ja' | 'en' = 'ja';
    const find = new PreviewFind({ preview: () => p, onChange: (s) => bar.update(s), defer: (fn) => fn() });
    const bar = new FindBar(host, find, () => findLabels(language));

    bar.open('zzz');
    await vi.waitFor(() => expect(host.querySelector('.preview-find-count')!.textContent).toBe('一致なし'));
    language = 'en';
    bar.applyLabels();

    expect(host.querySelector<HTMLInputElement>('.preview-find-input')!.placeholder).toBe('Find in preview');
    expect(host.querySelector('.preview-find')!.classList.contains('preview-find-none')).toBe(true);
  });
});

describe('PreviewFind after the document got shorter', () => {
  it('does not fail when the found block is gone by the time the search ends', async () => {
    const p = newPreview();
    await applyAll(p, result(['<p>pear</p>', '<p>pear</p>', '<p>apple</p>']));
    const slices: (() => void)[] = [];
    const find = new PreviewFind({ preview: () => p, onChange: () => {}, defer: (fn) => void slices.push(fn) });
    const searching = find.search('apple');
    // The document shrinks to one block while the search still runs in slices.
    await applyAll(p, result(['<p>pear</p>'], 2));
    for (let i = 0; i < 100 && slices.length > 0; i++) slices.shift()!();
    await expect(searching).resolves.toBeUndefined();
  });
});
