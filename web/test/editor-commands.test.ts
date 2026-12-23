// @vitest-environment jsdom
// Named commands run on the live editor (`editor.command`): where the keyboard goes.
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { Editor } from '../src/editor/editor';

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

function create(text: string): Editor {
  document.body.innerHTML = '<div id="editor"></div>';
  editor = new Editor(document.getElementById('editor')!, {
    onDocChanged: () => {},
    onDirtyChanged: () => {},
    onSelectionChanged: () => {},
  });
  editor.open(1, text);
  editor.activate(1);
  return editor;
}

const focusedField = () => (document.activeElement as HTMLInputElement).name;

describe('search panel', () => {
  it('Replace goes to the replacement when there is something to search for', () => {
    const e = create('one two');
    e.view.dispatch({ selection: { anchor: 0, head: 3 } });
    e.run('Replace');
    expect(focusedField()).toBe('replace');
    e.run('Find');
    expect(focusedField()).toBe('search');
  });

  it('Replace starts with the search text when it is empty', () => {
    create('one two').run('Replace');
    expect(document.querySelector('.cm-search')).not.toBeNull();
    expect(focusedField()).not.toBe('replace'); // left to the panel, which selects the search field
  });
});
