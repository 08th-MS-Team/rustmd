// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { paletteLabels } from '../src/i18n';
import { foldText, fuzzyMatch } from '../src/palette/match';
import { CommandPalette, rankItems, RECENT_LIMIT, type PaletteItem } from '../src/palette/palette';

const items: PaletteItem[] = [
  { id: 1, name: 'FileSave', title: '保存', category: 'ファイル', keys: ['Ctrl+S'] },
  { id: 2, name: 'FileSaveAs', title: '名前を付けて保存', category: 'ファイル', keys: ['Ctrl+Shift+S'] },
  { id: 3, name: 'ToggleLineNumbers', title: '行番号', category: '表示', keys: [], checked: true },
  { id: 4, name: 'ToggleToolbar', title: 'ツールバー', category: '表示', keys: [], checked: false },
  { id: 5, name: 'FileReload', title: '再読込', category: 'ファイル', keys: [], disabled: true },
  { id: 6, name: 'Tab1', title: '1 番目のタブ', keys: ['Alt+1'] },
  { id: 7, name: 'Bold', title: '太字', category: '挿入', keys: ['Ctrl+B'] },
];

const ids = (query: string, recent: number[] = []) => rankItems(items, query, recent).map((r) => r.item.id);

afterEach(() => {
  vi.restoreAllMocks();
  document.body.replaceChildren();
});

describe('fuzzyMatch', () => {
  it('問い合わせの文字が順に現れれば一致し、位置を返す', () => {
    expect(fuzzyMatch('fs', 'FileSave')?.indices).toEqual([0, 4]);
    expect(fuzzyMatch('sf', 'FileSave')).toBeNull();
    expect(fuzzyMatch('', 'FileSave')).toEqual({ score: 0, indices: [] });
  });

  it('語の頭と連続した文字を高く評価する', () => {
    const start = fuzzyMatch('save', 'FileSave')!.score;
    const scattered = fuzzyMatch('save', 'sxaxvxe')!.score;
    expect(start).toBeGreaterThan(scattered);
    // "ln" picks the word start of "Line" over the "l" inside "Toggle".
    expect(fuzzyMatch('ln', 'ToggleLineNumbers')!.indices).toEqual([6, 10]);
    // A consecutive run beats jumping to a later word start ("Vie" + "W" of "Word").
    expect(fuzzyMatch('view', 'View: Word Wrap')!.indices).toEqual([0, 1, 2, 3]);
  });

  it('大文字小文字・全角半角・ひらがなとカタカナを区別しない', () => {
    expect(foldText('ＡＢｃ')).toBe('abc');
    expect(foldText('つーるばー')).toBe('ツールバー');
    expect(fuzzyMatch('つーる', 'ツールバー')?.indices).toEqual([0, 1, 2]);
    expect(fuzzyMatch('ＳＡＶＥ', 'FileSave')).not.toBeNull();
  });

  it('空白は無視する', () => {
    expect(fuzzyMatch('file save', 'FileSave')).not.toBeNull();
  });
});

describe('rankItems', () => {
  it('問い合わせがなければ登録順、最近使ったものは新しい順に先頭へ', () => {
    expect(ids('')).toEqual([1, 2, 3, 4, 5, 6, 7]);
    const ranked = rankItems(items, '', [7, 3]);
    expect(ranked.map((r) => r.item.id)).toEqual([7, 3, 1, 2, 4, 5, 6]);
    expect(ranked.map((r) => r.recent)).toEqual([true, true, false, false, false, false, false]);
  });

  it('分類とタイトル、[Keys] の名前のどちらでも探せる', () => {
    expect(ids('保存')).toEqual([1, 2]);
    expect(ids('行番号')).toEqual([3]);
    expect(ids('表示')).toEqual([3, 4]);
    expect(ids('bold')).toEqual([7]);
    expect(ids('togglelin')).toEqual([3]);
    expect(ids('存在しない')).toEqual([]);
  });

  it('タイトルで一致した文字の位置を表示用に返す（名前で一致したときは空）', () => {
    const save = rankItems(items, '保存', [])[0]!;
    expect(save.label).toBe('ファイル: 保存');
    expect(save.indices).toEqual([6, 7]);
    const bold = rankItems(items, 'bold', [])[0]!;
    expect(bold.indices).toEqual([]);
  });

  it('連続した一致は語の頭へ飛ぶ一致より上に来る', () => {
    const english: PaletteItem[] = [
      { id: 1, name: 'ToggleWordWrap', title: 'Word Wrap', category: 'View', keys: [] },
      { id: 2, name: 'ToggleWhitespace', title: 'Show Whitespace', category: 'View', keys: [] },
      { id: 3, name: 'ViewSplit', title: 'Split', category: 'View', keys: [] },
      { id: 4, name: 'ViewPreview', title: 'Preview Only', category: 'View', keys: [] },
    ];
    const ranked = rankItems(english, 'view', []);
    // Every item matches "View" from the start with the same score, so registry order remains.
    expect(ranked.map((r) => r.item.id)).toEqual([1, 2, 3, 4]);
    expect(ranked.map((r) => r.indices)).toEqual(english.map(() => [0, 1, 2, 3]));
    expect(rankItems(english, 'viewwr', [])[0]!.item.id).toBe(1);
  });

  it('点数が同じなら最近使ったものを先にする', () => {
    expect(ids('保存')[0]).toBe(1);
    expect(ids('ファイル', [2])[0]).toBe(2);
  });
});

function setup() {
  const run = vi.fn();
  const returnFocus = vi.fn();
  const editor = document.body.appendChild(document.createElement('textarea'));
  const palette = new CommandPalette(document.body, () => paletteLabels('ja'), run, returnFocus);
  const input = palette.el.querySelector<HTMLInputElement>('.palette-input')!;
  const rows = () => [...palette.el.querySelectorAll<HTMLElement>('.palette-item')];
  const selected = () => palette.el.querySelector<HTMLElement>('[aria-selected="true"]')?.dataset.name;
  const key = (k: string, init: KeyboardEventInit = {}) =>
    input.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...init }));
  const type = (text: string) => {
    input.value = text;
    input.dispatchEvent(new Event('input'));
  };
  return { run, returnFocus, editor, palette, input, rows, selected, key, type };
}

describe('CommandPalette', () => {
  it('開くと一覧を出して入力欄にフォーカスし、Esc で閉じて元の場所へ戻す', () => {
    const { palette, input, editor, rows, key, run } = setup();
    editor.focus();
    palette.open(items);
    expect(palette.isOpen).toBe(true);
    expect(document.activeElement).toBe(input);
    expect(input.placeholder).toBe('コマンド名を入力');
    expect(rows()).toHaveLength(items.length);
    key('Escape');
    expect(palette.isOpen).toBe(false);
    expect(document.activeElement).toBe(editor);
    expect(run).not.toHaveBeenCalled();
  });

  it('入力で絞り込み、矢印で選び、Enter で実行する', () => {
    const { palette, rows, selected, key, type, run, editor } = setup();
    editor.focus();
    palette.open(items);
    type('保存');
    expect(rows().map((r) => r.dataset.name)).toEqual(['FileSave', 'FileSaveAs']);
    expect(selected()).toBe('FileSave');
    expect(rows()[0]!.querySelectorAll('mark')).toHaveLength(1);
    key('ArrowDown');
    expect(selected()).toBe('FileSaveAs');
    key('ArrowDown'); // wraps
    expect(selected()).toBe('FileSave');
    key('ArrowUp');
    expect(selected()).toBe('FileSaveAs');
    key('Enter');
    expect(run).toHaveBeenCalledWith(2);
    expect(palette.isOpen).toBe(false);
    expect(document.activeElement).toBe(editor);
  });

  it('変換中の Enter と無効なコマンドは実行しない', () => {
    const { palette, key, type, run } = setup();
    palette.open(items);
    type('再読込');
    key('Enter');
    expect(run).not.toHaveBeenCalled();
    expect(palette.isOpen).toBe(true);
    type('保存');
    key('Enter', { isComposing: true });
    expect(run).not.toHaveBeenCalled();
  });

  it('一致がなければ案内を出す', () => {
    const { palette, type } = setup();
    palette.open(items);
    const empty = palette.el.querySelector<HTMLElement>('.palette-empty')!;
    expect(empty.hidden).toBe(true);
    type('zzzz');
    expect(empty.hidden).toBe(false);
    expect(empty.textContent).toBe('一致するコマンドはありません');
  });

  it('チェック・ショートカット・最近使ったを表示し、実行したものを先頭に覚える', () => {
    const { palette, rows, type, key } = setup();
    palette.open(items);
    const line = rows().find((r) => r.dataset.name === 'ToggleLineNumbers')!;
    expect(line.querySelector('.palette-check')!.textContent).toBe('✓');
    expect(rows()[0]!.querySelector('.palette-keys')!.textContent).toBe('Ctrl+S');
    type('太字');
    key('Enter');
    palette.open(items);
    expect(rows()[0]!.dataset.name).toBe('Bold');
    expect(rows()[0]!.querySelector('.palette-recent')!.textContent).toBe('最近使った');
    expect(palette.recentIds).toEqual([7]);
  });

  it('最近使ったものは上限まで覚える', () => {
    const { palette, type, key } = setup();
    const many: PaletteItem[] = Array.from({ length: RECENT_LIMIT + 3 }, (_, i) => ({
      id: 100 + i,
      name: `Cmd${i}x`,
      title: `cmd${i}x`,
      keys: [],
    }));
    for (const item of many) {
      palette.open(many);
      type(item.name);
      key('Enter');
    }
    expect(palette.recentIds).toHaveLength(RECENT_LIMIT);
    expect(palette.recentIds[0]).toBe(100 + RECENT_LIMIT + 2);
  });

  it('クリックで実行し、外へフォーカスが移ると閉じる', () => {
    const { palette, rows, run, editor } = setup();
    palette.open(items);
    rows()[6]!.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    expect(run).toHaveBeenCalledWith(7);
    palette.open(items);
    editor.focus();
    expect(palette.isOpen).toBe(false);
  });

  it('ページ内に元のフォーカスがなければ文書へ戻す', () => {
    const { palette, key, returnFocus } = setup();
    (document.activeElement as HTMLElement | null)?.blur();
    palette.open(items);
    key('Escape');
    expect(returnFocus).toHaveBeenCalled();
  });

  it('キーは外へ伝えない', () => {
    const { palette, key } = setup();
    const outside = vi.fn();
    window.addEventListener('keydown', outside);
    palette.open(items);
    key('f', { ctrlKey: true });
    window.removeEventListener('keydown', outside);
    expect(outside).not.toHaveBeenCalled();
  });

  it('PageDown / PageUp は端で止まる', () => {
    const { palette, selected, key } = setup();
    palette.open(items);
    key('PageDown');
    expect(selected()).toBe('Bold');
    key('PageUp');
    expect(selected()).toBe('FileSave');
  });
});
