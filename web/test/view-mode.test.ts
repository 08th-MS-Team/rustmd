// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { focusAfterSwitch, hiddenPane, runsIn, ViewMode, type Pane } from '../src/view-mode';

describe('focusAfterSwitch', () => {
  it('moves the keyboard out of the pane the mode hides', () => {
    expect(focusAfterSwitch('EditorOnly', 'preview')).toBe('editor');
    expect(focusAfterSwitch('PreviewOnly', 'editor')).toBe('preview');
  });

  it('gives the page-level keyboard to the only pane shown', () => {
    expect(focusAfterSwitch('EditorOnly', undefined)).toBe('editor');
    expect(focusAfterSwitch('PreviewOnly', undefined)).toBe('preview');
  });

  it('leaves the keyboard alone when its pane stays shown', () => {
    expect(focusAfterSwitch('EditorOnly', 'editor')).toBeUndefined();
    expect(focusAfterSwitch('PreviewOnly', 'preview')).toBeUndefined();
    for (const mode of ['Split', 'SplitVertical'])
      for (const holder of ['editor', 'preview', undefined] as const)
        expect(focusAfterSwitch(mode, holder)).toBeUndefined();
  });

  it('knows which pane each mode hides', () => {
    expect(hiddenPane('EditorOnly')).toBe('preview');
    expect(hiddenPane('PreviewOnly')).toBe('editor');
    expect(hiddenPane('Split')).toBeUndefined();
    expect(hiddenPane(undefined)).toBeUndefined();
  });

  it('runs no command that writes at the cursor of a hidden editor', () => {
    for (const name of ['Bold', 'Table', 'Replace']) expect(runsIn('PreviewOnly', name)).toBe(false);
    for (const name of ['Undo', 'Redo', 'Find', 'SelectAll']) expect(runsIn('PreviewOnly', name)).toBe(true);
    for (const mode of ['Split', 'EditorOnly', undefined]) expect(runsIn(mode, 'Bold')).toBe(true);
  });
});

describe('ViewMode', () => {
  let focused: Pane[];
  let view: ViewMode;
  const el = (id: string) => document.getElementById(id)!;

  beforeEach(() => {
    document.body.innerHTML = `
      <div id="app">
        <div id="editor"><div id="content" contenteditable="true"></div><input id="search" /></div>
        <div id="preview"><div class="preview" id="pane" tabindex="-1"><p>text</p></div><input id="find" /></div>
      </div>`;
    focused = [];
    // Like the app: the pane given the keyboard really takes the focus.
    const focus = vi.fn((pane: Pane) => {
      focused.push(pane);
      el(pane === 'editor' ? 'content' : 'pane').focus();
    });
    view = new ViewMode({ app: el('app'), editor: el('editor'), preview: el('preview'), focus });
    view.set('Split');
  });

  it('gives the editor the keyboard when EditorOnly hides the preview in use', () => {
    el('pane').focus();
    expect(view.set('EditorOnly')).toBe(true);
    expect(el('app').dataset.mode).toBe('EditorOnly');
    expect(focused).toEqual(['editor']);
    expect(document.activeElement).toBe(el('content'));
  });

  it('does the same from the preview find box', () => {
    el('find').focus();
    view.set('EditorOnly');
    expect(focused).toEqual(['editor']);
  });

  it('gives the preview the keyboard when PreviewOnly hides the editor or its search panel', () => {
    el('content').focus();
    view.set('PreviewOnly');
    expect(focused).toEqual(['preview']);
    expect(document.activeElement).toBe(el('pane'));
    view.set('Split');
    el('search').focus();
    view.set('PreviewOnly');
    expect(focused).toEqual(['preview', 'preview']);
  });

  it('takes the keyboard back from the page itself in a single-pane mode', () => {
    (document.activeElement as HTMLElement | null)?.blur();
    view.set('EditorOnly');
    expect(focused).toEqual(['editor']);
  });

  it('leaves the keyboard where it is when its pane stays shown', () => {
    el('content').focus();
    view.set('EditorOnly');
    view.set('SplitVertical');
    el('pane').focus();
    view.set('Split');
    view.set('PreviewOnly');
    expect(focused).toEqual([]);
  });

  it('ignores an unknown mode', () => {
    el('pane').focus();
    expect(view.set('Nope')).toBe(false);
    expect(el('app').dataset.mode).toBe('Split');
    expect(focused).toEqual([]);
  });

  it('hands the document to the editor unless only the preview shows', () => {
    expect(view.shownPane()).toBe('editor');
    view.set('EditorOnly');
    expect(view.shownPane()).toBe('editor');
    view.set('PreviewOnly');
    expect(view.shownPane()).toBe('preview');
  });
});
