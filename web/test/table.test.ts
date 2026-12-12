import { markdown, markdownLanguage } from '@codemirror/lang-markdown';
import { EditorSelection, EditorState } from '@codemirror/state';
import { describe, expect, it } from 'vitest';
import { markdownCommands } from '../src/editor/commands';
import { displayWidth, findTable, measuredWidth, moveCell, splitRow } from '../src/editor/table';

/**
 * Presses Tab (dir 1) or Shift+Tab (-1) in `doc`, where `^` marks the cursor and `[...]` a selection.
 * Returns the new document with the same marks, or null when the key falls through to indenting.
 */
function press(doc: string, dir: 1 | -1 = 1): string | null {
  const a = doc.search(/[\^[]/);
  const b = doc.indexOf(']');
  const text = doc.replace(/[\^[\]]/g, '');
  const anchor = a;
  const head = b < 0 ? a : b - 1;
  const state = EditorState.create({
    doc: text,
    selection: EditorSelection.single(anchor, head),
    extensions: markdown({ base: markdownLanguage }),
  });
  const spec = moveCell(state, dir);
  if (!spec) return null;
  const next = state.update(spec).state;
  const { from, to } = next.selection.main;
  const out = next.doc.toString();
  return from === to
    ? `${out.slice(0, from)}^${out.slice(from)}`
    : `${out.slice(0, from)}[${out.slice(from, to)}]${out.slice(to)}`;
}

const lines = (...l: string[]) => l.join('\n');

describe('splitRow', () => {
  it('splits with and without outer pipes and keeps escaped pipes', () => {
    expect(splitRow('| a | b |')!.map((c) => c.text)).toEqual(['a', 'b']);
    expect(splitRow('a | b')!.map((c) => c.text)).toEqual(['a', 'b']);
    expect(splitRow('|a|')!.map((c) => c.text)).toEqual(['a']);
    expect(splitRow('| a \\| b | c |')!.map((c) => c.text)).toEqual(['a \\| b', 'c']);
    expect(splitRow('| |  |')!.map((c) => c.text)).toEqual(['', '']);
    expect(splitRow('no pipes')).toBeNull();
  });
});

describe('displayWidth', () => {
  it('counts wide characters as 2 and combining marks as 0', () => {
    expect(displayWidth('abc')).toBe(3);
    expect(displayWidth('日本語')).toBe(6);
    expect(displayWidth('ｶﾅ')).toBe(2); // halfwidth katakana
    expect(displayWidth('ＡＢ')).toBe(4); // fullwidth latin
    expect(displayWidth('é')).toBe(1);
    expect(displayWidth('😀')).toBe(2);
  });
});

describe('table detection', () => {
  const state = (doc: string) => EditorState.create({ doc, extensions: markdown({ base: markdownLanguage }) });
  it('needs a delimiter row with as many cells as the header', () => {
    expect(findTable(state(lines('| a | b |', '|---|---|', '| 1 | 2 |')), 3)).toMatchObject({ first: 1, last: 3 });
    expect(findTable(state(lines('| a | b |', '|---|', '| 1 | 2 |')), 1)).toBeNull();
    expect(findTable(state(lines('a | b', 'c | d')), 1)).toBeNull();
  });
  it('ignores tables in code blocks and quotes', () => {
    expect(findTable(state(lines('```', '| a | b |', '|---|---|', '```')), 2)).toBeNull();
    expect(findTable(state(lines('> | a | b |', '> |---|---|')), 1)).toBeNull();
  });
  it('starts at the header, not at a paragraph line above it', () => {
    const s = state(lines('x | y', '| a | b |', '|---|---|', '| 1 | 2 |'));
    expect(findTable(s, 1)).toBeNull();
    expect(findTable(s, 4)).toMatchObject({ first: 2, last: 4 });
  });
});

describe('Tab in a table', () => {
  it('aligns the columns and selects the next cell', () => {
    expect(press(lines('|a^|b|', '|-|-|', '|long text|x|'))).toBe(
      lines('| a         | [b]   |', '| --------- | --- |', '| long text | x   |'),
    );
  });
  it('moves from the end of a row to the first body cell', () => {
    expect(press(lines('| a | b^ |', '|---|---|', '| 1 | 2 |'))).toBe(
      lines('| a   | b   |', '| --- | --- |', '| [1]   | 2   |'),
    );
  });
  it('adds a row after the last cell', () => {
    expect(press(lines('| a | b |', '|---|---|', '| 1 | 2^ |'))).toBe(
      lines('| a   | b   |', '| --- | --- |', '| 1   | 2   |', '| ^    |     |'),
    );
  });
  it('keeps alignments and pads to them', () => {
    expect(press(lines('| left | center | right |', '|:-|:-:|-:|', '| a^ | b | c |'))).toBe(
      lines('| left | center | right |', '| :--- | :----: | ----: |', '| a    |   [b]    |     c |'),
    );
  });
  it('measures Japanese text as double width', () => {
    expect(press(lines('| 名前^ | x |', '|---|---|', '| 山田太郎 | y |'))).toBe(
      lines('| 名前     | [x]   |', '| -------- | --- |', '| 山田太郎 | y   |'),
    );
  });
  it('keeps extra cells and fills missing ones', () => {
    expect(press(lines('| a^ | b |', '|---|---|', '| 1 |', '| 1 | 2 | 3 |'))).toBe(
      lines('| a   | [b]   |     |', '| --- | --- | --- |', '| 1   |     |     |', '| 1   | 2   | 3   |'),
    );
  });
  it('keeps the indent of the header row (a table in a list item)', () => {
    expect(press(lines('- item', '  | a^ | b |', '  |-|-|'))).toBe(
      lines('- item', '  | a   | [b]   |', '  | --- | --- |'),
    );
  });
  it('leaves escaped pipes in their cell', () => {
    expect(press(lines('| a\\|b^ | c |', '|-|-|'))).toBe(lines('| a\\|b | [c]   |', '| ---- | --- |'));
  });
  it('falls through outside tables and for selections across lines', () => {
    expect(press('plain^ text')).toBeNull();
    expect(press(lines('```', '| a^ | b |', '|---|---|', '```'))).toBeNull();
    expect(press(lines('| [a | b |', '|---|-]--|'))).toBeNull();
  });
  it('is one change: unchanged rows are not rewritten', () => {
    const doc = lines('| a   | b   |', '| --- | --- |', '| 1   | 2   |');
    const state = EditorState.create({ doc, selection: EditorSelection.cursor(2) });
    const spec = moveCell(state, 1)!;
    expect(spec.changes).toEqual([]);
    expect(state.update(spec).state.selection.main).toMatchObject({ from: 8, to: 9 });
  });
});

describe('Shift+Tab in a table', () => {
  it('moves to the previous cell, across the delimiter row', () => {
    expect(press(lines('| a | b |', '|---|---|', '| ^1 | 2 |'), -1)).toBe(
      lines('| a   | [b]   |', '| --- | --- |', '| 1   | 2   |'),
    );
    expect(press(lines('| a | b |', '|---|---|', '| 1 | ^2 |'), -1)).toBe(
      lines('| a   | b   |', '| --- | --- |', '| [1]   | 2   |'),
    );
  });
  it('stays in the first cell', () => {
    expect(press(lines('| a^ | b |', '|---|---|'), -1)).toBe(lines('| [a]   | b   |', '| --- | --- |'));
  });
});

describe('performance', () => {
  it('formats a 5,000-row table quickly', () => {
    const rows = ['| id | name | note |', '|---|---|---|'];
    for (let i = 0; i < 5000; i++) rows.push(`| ${i} | 名前${i} | text ${'x'.repeat(i % 40)} |`);
    const doc = rows.join('\n');
    const state = EditorState.create({
      doc,
      selection: EditorSelection.cursor(3),
      extensions: markdown({ base: markdownLanguage }),
    });
    const t = performance.now();
    const spec = moveCell(state, 1);
    const ms = performance.now() - t;
    expect(spec).not.toBeNull();
    expect(ms).toBeLessThan(500);
  });
  it('gives up at once outside a table in a large document', () => {
    const doc = 'text line\n'.repeat(200_000);
    const state = EditorState.create({ doc, selection: EditorSelection.cursor(doc.length - 5) });
    const t = performance.now();
    expect(moveCell(state, 1)).toBeNull();
    expect(performance.now() - t).toBeLessThan(50);
  });
});

describe('measuredWidth', () => {
  // A Japanese monospace font: half width 7px, full width 14px, and ○ drawn full width.
  const font = (ch: string) => (ch === '0' || ch === 'ｱ' ? 7 : 14);
  it('counts characters by their measured width', () => {
    const width = measuredWidth(font)!;
    expect(width('ab')).toBe(2);
    expect(width('○×')).toBe(4);
    expect(width('名ｱ')).toBe(3);
    expect(width('é')).toBe(1);
  });
  it('lines up ambiguous characters the font draws full width', () => {
    const doc = lines('| 対応 | x |', '|---|---|', '| ○ | y |');
    const state = EditorState.create({ doc, selection: EditorSelection.cursor(3) });
    const next = state.update(moveCell(state, 1, measuredWidth(font)!)!).state;
    expect(next.doc.toString()).toBe(lines('| 対応 | x   |', '| ---- | --- |', '| ○   | y   |'));
  });
  it('gives up on a font it cannot measure', () => {
    expect(measuredWidth(() => 0)).toBeNull();
  });
});

describe('table from the insert menu', () => {
  it('is a table that Tab moves through without reformatting', () => {
    const empty = EditorState.create({ doc: 'text', selection: EditorSelection.cursor(4) });
    let state = empty.update(markdownCommands.Table!(empty)!).state;
    state = EditorState.create({
      doc: state.doc,
      selection: state.selection,
      extensions: markdown({ base: markdownLanguage }),
    });
    const before = state.doc.toString();
    const spec = moveCell(state, 1)!;
    expect(spec).not.toBeNull();
    const next = state.update(spec).state;
    expect(next.doc.toString()).toBe(before);
    // The cursor moved to the second header cell.
    expect(next.selection.main.head).toBe(state.doc.line(3).from + 8);
  });
});
