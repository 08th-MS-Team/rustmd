// @vitest-environment jsdom
import { CompletionContext, type CompletionResult } from '@codemirror/autocomplete';
import { ensureSyntaxTree } from '@codemirror/language';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import {
  type DirEntry,
  docFilesFacet,
  DocFiles,
  type DocFilesHost,
  docLinks,
  docPathSource,
  encodeName,
  linkPath,
  refreshLinks,
} from '../src/editor/doc-links';
import { markdownWithLinkPaste } from '../src/editor/paste-link';

beforeAll(() => {
  const rect = () => ({ x: 0, y: 0, top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0, toJSON: () => ({}) });
  Range.prototype.getClientRects = () => Object.assign([], { item: () => null }) as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = rect;
});

/** A host with a fake folder tree; records the requests. */
function fakeHost(tree: Record<string, DirEntry[]>, existing: string[], tab: number | null = 1) {
  const calls = { list: [] as string[], exists: [] as string[][] };
  const host: DocFilesHost = {
    folderTab: () => tab,
    list: (_tab, dir) => {
      calls.list.push(dir);
      return Promise.resolve(tree[dir] ?? null);
    },
    exists: (_tab, paths) => {
      calls.exists.push(paths);
      return Promise.resolve(paths.map((p) => existing.includes(p)));
    },
  };
  return { host, calls };
}

const TREE: Record<string, DirEntry[]> = {
  '': [
    { name: 'images', dir: true },
    { name: 'a b.md', dir: false },
    { name: 'logo.png', dir: false },
  ],
  images: [
    { name: 'shot.png', dir: false },
    { name: 'note.txt', dir: false },
  ],
};

async function complete(text: string, files: DocFiles | null): Promise<CompletionResult | null> {
  const pos = text.indexOf('|');
  const state = EditorState.create({
    doc: text.replace('|', ''),
    extensions: [markdownWithLinkPaste(), docFilesFacet.of(files)],
  });
  ensureSyntaxTree(state, state.doc.length);
  return (await docPathSource(new CompletionContext(state, pos, false))) as CompletionResult | null;
}
const labels = (r: CompletionResult | null) => r?.options.map((o) => o.label) ?? [];

describe('リンク先のパス', () => {
  it('相対パスのとき、デコードして / でつないだパスを返す', () => {
    expect(linkPath('images/a%20b.png')).toBe('images/a b.png');
    expect(linkPath('<images/a b.png>')).toBe('images/a b.png');
    expect(linkPath('./docs/../画像/図.png?v=1#top')).toBe('画像/図.png');
    expect(linkPath('../other.md#見出し')).toBe('../other.md');
    expect(linkPath('a\\(1\\).png')).toBe('a(1).png');
  });

  it('URL・アンカー・絶対パスのとき、null を返す', () => {
    for (const raw of [
      'https://example.com/a.png',
      'mailto:a@b',
      'C:/x.png',
      '#top',
      '/abs.png',
      '',
      '%E0%A4%A',
      'a|b.png',
    ])
      expect(linkPath(raw), raw).toBeNull();
  });

  it('ファイル名は、ドロップしたときと同じ規則で % エンコードする', () => {
    expect(encodeName('a b(1).png')).toBe('a%20b%281%29.png');
    expect(encodeName('図 1.png')).toBe('図%201.png');
  });
});

describe('パスの補完', () => {
  it('](の後のとき、文書のフォルダの中身を出し、フォルダは / 付きで先に出す', async () => {
    const { host, calls } = fakeHost(TREE, []);
    const r = await complete('[資料](|)', new DocFiles(host));
    expect(labels(r)).toEqual(['images/', 'a%20b.md', 'logo.png']);
    expect(r?.options[1]?.displayLabel).toBe('a b.md');
    expect(r?.from).toBe(5);
    expect(calls.list).toEqual(['']);
  });

  it('画像のときはフォルダと画像だけを出し、/ の後はそのフォルダを出す', async () => {
    const { host, calls } = fakeHost(TREE, []);
    const files = new DocFiles(host);
    expect(labels(await complete('![](|', files))).toEqual(['images/', 'logo.png']);
    const r = await complete('![図](images/sh|', files);
    expect(labels(r)).toEqual(['shot.png']);
    expect(r?.from).toBe('![図](images/'.length);
    expect(calls.list).toEqual(['', 'images']);
  });

  it('参照定義の後でも出す', async () => {
    const { host } = fakeHost(TREE, []);
    expect(labels(await complete('[logo]: im|', new DocFiles(host)))).toContain('images/');
  });

  it('URL・アンカー・..・コードの中・未保存の文書では出さない', async () => {
    const { host, calls } = fakeHost(TREE, []);
    const files = new DocFiles(host);
    expect(await complete('[a](https:|', files)).toBeNull();
    expect(await complete('[a](#|', files)).toBeNull();
    expect(await complete('[a](../|', files)).toBeNull();
    expect(await complete('`[a](|`', files)).toBeNull();
    expect(await complete('```\n[a](|\n```', files)).toBeNull();
    expect(await complete('[^1]: Se|', files)).toBeNull();
    expect(await complete('[a](|', null)).toBeNull();
    expect(await complete('[a](|', new DocFiles(fakeHost(TREE, [], null).host))).toBeNull();
    expect(calls.list).toEqual([]);
  });

  it('同じフォルダの一覧はしばらく使い回し、忘れたら聞き直す', async () => {
    const { host, calls } = fakeHost(TREE, []);
    const files = new DocFiles(host);
    await files.list(1, '');
    await files.list(1, '');
    expect(calls.list).toEqual(['']);
    files.invalidate(1);
    await files.list(1, '');
    expect(calls.list).toEqual(['', '']);
  });

  it('ホストが答えないとき、待ち続けずに何も出さない', async () => {
    vi.useFakeTimers();
    try {
      const files = new DocFiles({
        folderTab: () => 1,
        list: () => new Promise(() => {}),
        exists: () => new Promise(() => {}),
      });
      const p = files.list(1, '');
      const q = files.check(1, ['a.png']);
      await vi.advanceTimersByTimeAsync(3000);
      expect(await p).toBeNull();
      expect(await q).toBe(true);
      // Not asked again and again: the unknown answer is kept.
      expect(files.exists(1, 'a.png')).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });
});

describe('切れたリンクの印', () => {
  let view: EditorView | null = null;
  afterEach(() => {
    view?.destroy();
    view = null;
  });

  const show = (doc: string, files: DocFiles) => {
    view = new EditorView({
      state: EditorState.create({ doc, extensions: [markdownWithLinkPaste(), docLinks(files)] }),
      parent: document.body,
    });
    return view;
  };
  const marked = (v: EditorView) => [...v.dom.querySelectorAll('.cm-missing-link')].map((e) => e.textContent);

  it('見つからないファイルへのリンクと画像に印を付け、URL・アンカー・コードには付けない', async () => {
    vi.useFakeTimers();
    try {
      const { host, calls } = fakeHost(TREE, ['logo.png', '../up.md']);
      const doc = [
        '![ok](logo.png) ![ng](images/none.png)',
        '[up](../up.md) [gone](gone.md#x) [web](https://example.com) [top](#top)',
        '`[code](code.md)`',
        '',
        '[ref]: missing.pdf',
      ].join('\n');
      const v = show(doc, new DocFiles(host));
      expect(marked(v)).toEqual([]);
      await vi.advanceTimersByTimeAsync(300);
      expect(calls.exists).toEqual([['logo.png', 'images/none.png', '../up.md', 'gone.md', 'missing.pdf']]);
      expect(marked(v)).toEqual(['images/none.png', 'gone.md#x', 'missing.pdf']);
      expect(v.dom.querySelector('.cm-missing-link')?.getAttribute('title')).toBe('File not found');

      // Typing does not ask again for what is known.
      v.dispatch({ changes: { from: 0, insert: 'x' } });
      await vi.advanceTimersByTimeAsync(300);
      expect(calls.exists).toHaveLength(1);
    } finally {
      vi.useRealTimers();
    }
  });

  it('答えを忘れたら聞き直し、ファイルができていれば印を外す', async () => {
    vi.useFakeTimers();
    try {
      const existing: string[] = [];
      const { host, calls } = fakeHost(TREE, existing);
      const files = new DocFiles(host);
      const v = show('![](new.png)', files);
      await vi.advanceTimersByTimeAsync(300);
      expect(marked(v)).toEqual(['new.png']);
      existing.push('new.png');
      files.invalidate(1);
      v.dispatch({ effects: refreshLinks.of(null) });
      await vi.advanceTimersByTimeAsync(300);
      expect(calls.exists).toHaveLength(2);
      expect(marked(v)).toEqual([]);
    } finally {
      vi.useRealTimers();
    }
  });

  it('問い合わせ中にほかのタブの答えを忘れても、このタブの答えは残し、聞き直せる', async () => {
    let release: (v: (boolean | null)[]) => void = () => {};
    const calls: string[][] = [];
    const files = new DocFiles({
      folderTab: () => 1,
      list: () => Promise.resolve(null),
      exists: (_tab, paths) => {
        calls.push(paths);
        return calls.length === 1 ? new Promise((r) => (release = r)) : Promise.resolve(paths.map(() => false));
      },
    });
    const first = files.check(1, ['gone.md']);
    files.invalidate(2);
    release([false]);
    expect(await first).toBe(true);
    expect(files.exists(1, 'gone.md')).toBe(false);
    // The same tab forgotten while asking: the answer is dropped, and the path is asked again next time.
    const again = files.check(1, ['other.md']);
    files.invalidate(1);
    expect(await again).toBe(false);
    expect(files.exists(1, 'other.md')).toBeUndefined();
    expect(await files.check(1, ['other.md'])).toBe(true);
    expect(files.exists(1, 'other.md')).toBe(false);
    expect(calls).toEqual([['gone.md'], ['other.md'], ['other.md']]);
  });

  it('未保存の文書では何も聞かない', async () => {
    vi.useFakeTimers();
    try {
      const { host, calls } = fakeHost(TREE, [], null);
      const v = show('![](none.png)', new DocFiles(host));
      await vi.advanceTimersByTimeAsync(300);
      expect(calls.exists).toEqual([]);
      expect(marked(v)).toEqual([]);
    } finally {
      vi.useRealTimers();
    }
  });
});
