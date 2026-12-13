// @vitest-environment jsdom
// The editor while the view mode hides it (display: none, "preview only"): a hidden scroller can be neither
// measured nor scrolled, so a jump made meanwhile must be kept and applied once the editor is shown again.
// Otherwise the cursor sits on the heading while the view still shows the old place, and typing lands off screen.
import type { StateEffect, TransactionSpec } from '@codemirror/state';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { Editor } from '../src/editor/editor';

const doc = Array.from({ length: 300 }, (_, i) => (i % 20 === 0 ? `## H${i}` : `line ${i}`)).join('\n');

let editor: Editor | null = null;

// jsdom has no layout: CodeMirror measures text ranges after an update.
beforeAll(() => {
  const rect = () => ({ x: 0, y: 0, top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0, toJSON: () => ({}) });
  Range.prototype.getClientRects = () => Object.assign([], { item: () => null }) as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = rect;
});

afterEach(() => {
  editor?.view.destroy();
  editor = null;
});

function create(): Editor {
  document.body.innerHTML = '<div id="editor"></div>';
  const e = new Editor(document.getElementById('editor')!, {
    onDocChanged: () => {},
    onDirtyChanged: () => {},
    onSelectionChanged: () => {},
  });
  e.open(1, doc);
  e.activate(1);
  return e;
}

/** Line numbers (1-based) of the positions that dispatched transactions scroll into view. */
function spyScrolls(e: Editor): number[] {
  const lines: number[] = [];
  const dispatch = e.view.dispatch.bind(e.view) as (...specs: TransactionSpec[]) => void;
  vi.spyOn(e.view, 'dispatch').mockImplementation((...specs: unknown[]) => {
    for (const spec of specs as TransactionSpec[]) {
      // The value of a scrollIntoView effect is a scroll target with the range to show.
      for (const effect of [spec.effects ?? []].flat() as StateEffect<{ range?: { head: number } }>[]) {
        const head = effect.value?.range?.head;
        if (head !== undefined) lines.push(e.view.state.doc.lineAt(head).number);
      }
    }
    dispatch(...(specs as TransactionSpec[]));
  });
  return lines;
}

describe('Editor hidden by the view mode', () => {
  it('keeps a jump made while hidden and scrolls there when shown', () => {
    editor = create();
    const scrolls = spyScrolls(editor);
    editor.setHidden(true);
    editor.goToLine(160);
    expect(editor.status().line).toBe(161);
    // Nothing is scrolled while hidden; the line is remembered (and reported, e.g. for the session file).
    expect(scrolls).toEqual([]);
    expect(editor.topLine()).toBe(160);
    expect(editor.position(1)?.scroll).toBe(160);
    editor.setHidden(false);
    expect(scrolls).toEqual([161]);
  });

  it('leaves the view alone when nothing moved while hidden', () => {
    editor = create();
    const scrolls = spyScrolls(editor);
    editor.setHidden(true);
    editor.setHidden(false);
    expect(scrolls).toEqual([]);
  });

  it('applies the last scroll asked for while hidden (scroll sync)', () => {
    editor = create();
    const scrolls = spyScrolls(editor);
    editor.setHidden(true);
    editor.scrollToLine(40.5);
    editor.scrollToLine(220.25);
    expect(editor.topLine()).toBe(220.25);
    editor.setHidden(false);
    expect(scrolls).toEqual([221]);
  });

  it('keeps the place of each tab switched while hidden', () => {
    editor = create();
    editor.open(2, doc, { scroll: 100 });
    const scrolls = spyScrolls(editor);
    editor.setHidden(true);
    editor.goToLine(60);
    editor.activate(2);
    expect(editor.topLine()).toBe(100);
    editor.activate(1);
    // Tab 1 comes back at the jump made while hidden.
    expect(editor.topLine()).toBe(60);
    expect(editor.position(2)?.scroll).toBe(100);
    editor.setHidden(false);
    expect(scrolls).toEqual([61]);
  });

  it('scrolls a jump made while shown with scrollIntoView, which re-measures (no estimated scrollTop)', () => {
    editor = create();
    const scrolls = spyScrolls(editor);
    editor.goToLine(160);
    expect(editor.status().line).toBe(161);
    // One scrollIntoView to the heading line, which CodeMirror re-applies after measuring the lines around it.
    expect(scrolls).toEqual([161]);
  });

  it('shows the padding above line 1 when jumping to it', () => {
    editor = create();
    editor.goToLine(160);
    const margins: number[] = [];
    const dispatch = editor.view.dispatch.bind(editor.view) as (...specs: TransactionSpec[]) => void;
    vi.spyOn(editor.view, 'dispatch').mockImplementation((...specs: unknown[]) => {
      for (const spec of specs as TransactionSpec[])
        for (const effect of [spec.effects ?? []].flat() as StateEffect<{ yMargin?: number }>[])
          if (effect.value?.yMargin !== undefined) margins.push(effect.value.yMargin);
      dispatch(...(specs as TransactionSpec[]));
    });
    editor.goToLine(0);
    expect(editor.status().line).toBe(1);
    expect(margins).toEqual([100]);
  });
});
