// @vitest-environment jsdom
// Saving (issue #49): the host writes the text it got from doc.getText and then sends doc.saved. Typing done in
// between is not on disk, so it must stay unsaved, and the host (which marked the tab clean) must hear about it.
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { Editor } from '../src/editor/editor';

let editor: Editor | null = null;
let dirtyEvents: [number, boolean][] = [];

beforeAll(() => {
  const rect = () => ({ x: 0, y: 0, top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0, toJSON: () => ({}) });
  Range.prototype.getClientRects = () => Object.assign([], { item: () => null }) as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = rect;
});

afterEach(() => {
  editor?.view.destroy();
  editor = null;
  dirtyEvents = [];
});

function create(): Editor {
  document.body.innerHTML = '<div id="editor"></div>';
  const e = new Editor(document.getElementById('editor')!, {
    onDocChanged: () => {},
    onDirtyChanged: (tabId, dirty) => dirtyEvents.push([tabId, dirty]),
    onSelectionChanged: () => {},
  });
  e.open(1, 'hello');
  e.activate(1);
  editor = e;
  return e;
}

function type(e: Editor, text: string): void {
  e.view.dispatch({ changes: { from: e.view.state.doc.length, insert: text } });
}

describe('markSaved with the revision of the text that was written', () => {
  it('keeps typing done during the save unsaved and tells the host', () => {
    const e = create();
    type(e, ' a');
    const sent = e.textForHost(1)!;
    expect(sent.text).toBe('hello a');
    type(e, ' b'); // while the host writes the file
    dirtyEvents = [];
    e.markSaved(1, sent.rev);
    expect(dirtyEvents).toEqual([[1, true]]);
    // Undoing back to the written text makes the tab clean again: that text is the saved one.
    e.view.dispatch({ changes: { from: 'hello a'.length, to: e.view.state.doc.length } });
    expect(dirtyEvents.at(-1)).toEqual([1, false]);
  });

  it('marks the tab clean when nothing was typed meanwhile', () => {
    const e = create();
    type(e, ' a');
    const sent = e.textForHost(1)!;
    dirtyEvents = [];
    e.markSaved(1, sent.rev);
    expect(dirtyEvents).toEqual([]);
    type(e, ' b');
    expect(dirtyEvents).toEqual([[1, true]]);
  });

  it('finds the saved text behind a later request (a snapshot)', () => {
    const e = create();
    type(e, ' a');
    const save = e.textForHost(1)!;
    type(e, ' b');
    e.textForHost(1); // snapshot taken while the save is written
    dirtyEvents = [];
    e.markSaved(1, save.rev);
    expect(dirtyEvents).toEqual([[1, true]]);
    e.view.dispatch({ changes: { from: 'hello a'.length, to: e.view.state.doc.length } });
    expect(dirtyEvents.at(-1)).toEqual([1, false]);
  });

  it('stays unsaved for a revision it does not know', () => {
    const e = create();
    type(e, ' a');
    dirtyEvents = [];
    e.markSaved(1, 12345);
    expect(dirtyEvents).toEqual([[1, true]]);
  });

  it('without a revision (older host) treats the current text as saved', () => {
    const e = create();
    type(e, ' a');
    dirtyEvents = [];
    e.markSaved(1);
    expect(dirtyEvents).toEqual([]);
    type(e, ' b');
    expect(dirtyEvents).toEqual([[1, true]]);
  });
});
