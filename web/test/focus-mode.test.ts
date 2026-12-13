// @vitest-environment jsdom
// Focus mode (design doc 6.12): which lines stay bright around the cursor, and when the cursor line is brought
// back to the middle of the editor.
import { markdown, markdownLanguage } from '@codemirror/lang-markdown';
import {
  EditorSelection,
  EditorState,
  type Extension,
  type StateEffect,
  type TransactionSpec,
} from '@codemirror/state';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { Editor } from '../src/editor/editor';
import { focusBlock, focusedLines } from '../src/editor/focus-mode';

function state(doc: string, extensions: Extension = markdown({ base: markdownLanguage })): EditorState {
  return EditorState.create({ doc, extensions });
}

/** 1-based block of the line that holds `marker` (the marker itself is taken out of the document). */
function blockAt(doc: string, marker = '^'): { from: number; to: number } {
  const pos = doc.indexOf(marker);
  const s = state(doc.replace(marker, ''));
  return focusBlock(s, s.doc.lineAt(pos).number);
}

describe('focusBlock', () => {
  it('takes the paragraph around the cursor, not its neighbours', () => {
    const doc = ['first', 'para', '', 'sec^ond', 'para', 'here', '', 'third'].join('\n');
    expect(blockAt(doc)).toEqual({ from: 4, to: 6 });
  });

  it('takes a heading alone, even right above a paragraph', () => {
    expect(blockAt(['# Ti^tle', 'text under it', 'more'].join('\n'))).toEqual({ from: 1, to: 1 });
    expect(blockAt(['# Title', 'text ^under it', 'more'].join('\n'))).toEqual({ from: 2, to: 3 });
  });

  it('takes one list item, also with the cursor on its marker', () => {
    const doc = ['- one', '^- two', '  still two', '- three'].join('\n');
    expect(blockAt(doc)).toEqual({ from: 2, to: 3 });
    expect(blockAt(['- one', '  - nes^ted', '- three'].join('\n'))).toEqual({ from: 2, to: 2 });
  });

  it('takes a whole code block, blank lines included', () => {
    const doc = ['text', '', '```js', 'a();', '', 'b(^);', '```', '', 'after'].join('\n');
    expect(blockAt(doc)).toEqual({ from: 3, to: 7 });
  });

  it('takes a whole table', () => {
    const doc = ['| a | b |', '| --- | --- |', '| 1 | ^2 |', '| 3 | 4 |', '', 'after'].join('\n');
    expect(blockAt(doc)).toEqual({ from: 1, to: 4 });
  });

  it('takes the paragraph inside a quote', () => {
    expect(blockAt(['> quo^ted', '> lines', '', 'after'].join('\n'))).toEqual({ from: 1, to: 2 });
  });

  it('keeps only the line itself on a blank line', () => {
    expect(blockAt(['para', '^', 'para'].join('\n'))).toEqual({ from: 2, to: 2 });
  });

  it('falls back to the non-blank lines around it without a syntax tree', () => {
    const s = state(['a', '', 'b', 'c', 'd', '', 'e'].join('\n'), []);
    expect(focusBlock(s, 4)).toEqual({ from: 3, to: 5 });
    expect(focusBlock(s, 2)).toEqual({ from: 2, to: 2 });
  });
});

describe('focusedLines', () => {
  it('joins the blocks of a selection that spans paragraphs, and keeps every cursor', () => {
    const doc = ['p1', '', 'p2a', 'p2b', '', 'p3', '', 'p4'].join('\n');
    let s = state(doc, [markdown({ base: markdownLanguage }), EditorState.allowMultipleSelections.of(true)]);
    s = s.update({ selection: EditorSelection.single(s.doc.line(3).from, s.doc.line(6).to) }).state;
    expect(focusedLines(s)).toEqual([{ from: 3, to: 6 }]);
    s = s.update({
      selection: EditorSelection.create([EditorSelection.cursor(0), EditorSelection.cursor(s.doc.line(8).from)]),
    }).state;
    expect(focusedLines(s)).toEqual([
      { from: 1, to: 1 },
      { from: 8, to: 8 },
    ]);
  });
});

// The editor with the mode on: decorations and the scrolls it asks for.
let editor: Editor | null = null;

beforeAll(() => {
  const rect = () => ({ x: 0, y: 0, top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0, toJSON: () => ({}) });
  Range.prototype.getClientRects = () => Object.assign([], { item: () => null }) as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = rect;
});

afterEach(() => {
  editor?.view.destroy();
  editor = null;
});

const text = Array.from({ length: 40 }, (_, i) => (i % 4 === 3 ? '' : `para ${Math.floor(i / 4)} line ${i}`)).join(
  '\n',
);

function create(focusMode: boolean): Editor {
  document.body.innerHTML = '<div id="editor"></div>';
  const e = new Editor(document.getElementById('editor')!, {
    onDocChanged: () => {},
    onDirtyChanged: () => {},
    onSelectionChanged: () => {},
  });
  e.configure({ focusMode });
  e.open(1, text, { cursor: 0 });
  e.activate(1);
  return e;
}

/** "y" of every scrollIntoView effect dispatched from now on ('center' for the focus mode's). */
function spyScrolls(e: Editor): string[] {
  const ys: string[] = [];
  const dispatch = e.view.dispatch.bind(e.view) as (...specs: TransactionSpec[]) => void;
  vi.spyOn(e.view, 'dispatch').mockImplementation((...specs: unknown[]) => {
    for (const spec of specs as TransactionSpec[])
      for (const effect of [spec.effects ?? []].flat() as StateEffect<{ y?: string }>[])
        if (effect.value?.y) ys.push(effect.value.y);
    dispatch(...(specs as TransactionSpec[]));
  });
  return ys;
}

const flush = () => new Promise<void>((resolve) => queueMicrotask(resolve));

function dimmedLines(e: Editor): number[] {
  const lines = [...e.view.contentDOM.querySelectorAll('.cm-line')];
  return lines.flatMap((el, i) => (el.classList.contains('cm-focus-dim') ? [i + 1] : []));
}

describe('Editor in focus mode', () => {
  it('dims every drawn line but the cursor paragraph', () => {
    editor = create(true);
    editor.view.dispatch({ selection: { anchor: editor.view.state.doc.line(6).from } });
    const dimmed = dimmedLines(editor);
    expect(dimmed).toContain(1);
    expect(dimmed).toContain(9);
    for (const n of [5, 6, 7]) expect(dimmed).not.toContain(n);
  });

  it('dims nothing when the mode is off, and stops dimming when it is turned off', () => {
    editor = create(false);
    expect(dimmedLines(editor)).toEqual([]);
    editor.configure({ focusMode: true });
    expect(dimmedLines(editor).length).toBeGreaterThan(0);
    editor.configure({ focusMode: false });
    expect(dimmedLines(editor)).toEqual([]);
  });

  it('centers the cursor line after typing and moving by key, once per key press', async () => {
    editor = create(true);
    const ys = spyScrolls(editor);
    editor.view.dispatch({ changes: { from: 0, insert: 'x' }, userEvent: 'input.type', scrollIntoView: true });
    editor.view.dispatch({ selection: { anchor: 30 }, userEvent: 'select', scrollIntoView: true });
    await flush();
    expect(ys).toEqual(['center']);
  });

  it('does not center after a mouse click, a reload from disk or a tab switch', async () => {
    editor = create(true);
    editor.open(2, text, { cursor: 50 });
    const ys = spyScrolls(editor);
    editor.view.dispatch({ selection: { anchor: 40 }, userEvent: 'select.pointer' });
    editor.reload(1, `${text}\nmore`);
    editor.activate(2);
    await flush();
    expect(ys.filter((y) => y === 'center')).toEqual([]);
  });

  it('centers when an IME conversion is committed, not while it is being composed', async () => {
    editor = create(true);
    const ys = spyScrolls(editor);
    const input = (editor.view as unknown as { inputState: { composing: number } }).inputState;
    input.composing = 1; // composing: the candidate window follows the text, so the view stays where it is
    editor.view.dispatch({ changes: { from: 0, insert: 'へんかん' }, userEvent: 'input.type.compose' });
    await flush();
    expect(ys).toEqual([]);
    // Committing (Enter in MS-IME) often changes nothing in the text, so only compositionend is left to act on.
    editor.view.contentDOM.dispatchEvent(new CompositionEvent('compositionend', { data: '変換' }));
    await new Promise<void>((resolve) => setTimeout(resolve, 0));
    await flush();
    expect(input.composing).toBe(-1);
    expect(ys).toEqual(['center']);
  });

  it('centers once when the mode is turned on', () => {
    editor = create(false);
    const ys = spyScrolls(editor);
    editor.configure({ focusMode: true });
    editor.configure({ focusMode: true });
    expect(ys).toEqual(['center']);
  });
});
