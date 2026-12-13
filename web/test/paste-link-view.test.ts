// @vitest-environment jsdom
// Pastes into a real EditorView with the editor's Markdown setup, so the cases found on the device are checked
// end to end: which paste handler runs, and what the document and the cursor look like afterwards.
import { EditorSelection, EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { markdownWithLinkPaste } from '../src/editor/paste-link';

let view: EditorView | null = null;

// jsdom has no layout: CodeMirror measures text ranges after an update (scrolling the cursor into view).
beforeAll(() => {
  const rect = () => ({ x: 0, y: 0, top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0, toJSON: () => ({}) });
  Range.prototype.getClientRects = () => Object.assign([], { item: () => null }) as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = rect;
});

afterEach(() => {
  view?.destroy();
  view = null;
});

/**
 * Pastes `clip` into `doc`, where `«...»` marks the selection. Returns the document with `^` at the cursor
 * (or `«...»` around a selection that is left).
 */
function paste(doc: string, clip: string): string {
  const from = doc.indexOf('«');
  const to = doc.indexOf('»') - 1;
  const text = doc.replace(/[«»]/g, '');
  view = new EditorView({
    state: EditorState.create({
      doc: text,
      selection: EditorSelection.single(from, to),
      extensions: markdownWithLinkPaste(),
    }),
    parent: document.body,
  });
  const event = new Event('paste', { bubbles: true, cancelable: true });
  Object.defineProperty(event, 'clipboardData', {
    value: { getData: (type: string) => (type === 'text/plain' ? clip : ''), types: ['text/plain'], files: [] },
  });
  view.contentDOM.dispatchEvent(event);
  const out = view.state.doc.toString();
  const sel = view.state.selection.main;
  return sel.empty
    ? `${out.slice(0, sel.from)}^${out.slice(sel.from)}`
    : `${out.slice(0, sel.from)}«${out.slice(sel.from, sel.to)}»${out.slice(sel.to)}`;
}

const URL = 'https://example.com/';

describe('pasting a URL in the editor', () => {
  it('links the selected text and puts the cursor after the link', () => {
    expect(paste('詳しくは«公式サイト»へ', URL)).toBe(`詳しくは[公式サイト](${URL})^へ`);
  });

  it('links with a trailing newline in the clipboard', () => {
    expect(paste('«docs»', `${URL}\n`)).toBe(`[docs](${URL})^`);
  });

  it('puts a URL with unbalanced parentheses in angle brackets', () => {
    expect(paste('«docs»', 'https://example.com/a)')).toBe('[docs](<https://example.com/a)>)^');
  });

  // Cases that CodeMirror's own pasteURLAsLink turned into links on the device: they paste as plain text.
  it.each([
    ['inline code', 'Run `«npm ci»` now', `Run \`${URL}^\` now`],
    ['a fenced code block', '```\n«code»\n```', `\`\`\`\n${URL}^\n\`\`\``],
    ['an HTML block', '<div>\n«text»\n</div>', `<div>\n${URL}^\n</div>`],
    ['a selection over two lines', '«one\ntwo»', `${URL}^`],
  ])('pastes the URL as text in %s', (_name, doc, want) => {
    expect(paste(doc, URL)).toBe(want);
  });

  it.each([
    ['a URL with a space', 'https://example.com/a b'],
    ['a URL followed by more text on a second line', `${URL}\nmore`],
    ['a mailto address', 'mailto:someone@example.com'],
    ['a www address', 'www.example.com'],
  ])('pastes %s as text', (_name, clip) => {
    expect(paste('see «docs»', clip)).toBe(`see ${clip}^`);
  });

  it('links text between inline HTML tags, where a link still works', () => {
    expect(paste('<span>«text»</span>', URL)).toBe(`<span>[text](${URL})^</span>`);
  });

  it('leaves other pastes to CodeMirror', () => {
    expect(paste('«docs»', 'plain text')).toBe('plain text^');
    expect(paste('[«x»](https://a.example/)', URL)).toBe(`[${URL}^](https://a.example/)`);
    expect(paste('«https://old.example/»', URL)).toBe(`${URL}^`);
  });
});
