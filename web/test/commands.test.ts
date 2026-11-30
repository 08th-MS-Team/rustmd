import { EditorSelection, EditorState } from '@codemirror/state';
import { describe, expect, it } from 'vitest';
import { markdownCommands } from '../src/editor/commands';

/** Runs a command on `doc` where `|` marks the selection ends (one bar = cursor). */
function run(name: string, doc: string): string {
  const a = doc.indexOf('|');
  const b = doc.indexOf('|', a + 1);
  const text = doc.replaceAll('|', '');
  let state = EditorState.create({ doc: text, selection: EditorSelection.single(a, b < 0 ? a : b - 1) });
  const spec = markdownCommands[name]!(state);
  if (spec) state = state.update(spec).state;
  const { from, to } = state.selection.main;
  const out = state.doc.toString();
  return from === to
    ? `${out.slice(0, from)}|${out.slice(from)}`
    : `${out.slice(0, from)}|${out.slice(from, to)}|${out.slice(to)}`;
}

describe('inline toggles', () => {
  it('wraps and unwraps the selection', () => {
    expect(run('Bold', 'a |word| b')).toBe('a **|word|** b');
    expect(run('Bold', 'a **|word|** b')).toBe('a |word| b');
    expect(run('Bold', 'a |**word**| b')).toBe('a |word| b');
    expect(run('Italic', '|x|')).toBe('*|x|*');
    expect(run('Strikethrough', '|x|')).toBe('~~|x|~~');
    expect(run('InlineCode', '|x|')).toBe('`|x|`');
  });
  it('inserts an empty pair at the cursor', () => {
    expect(run('Bold', 'a | b')).toBe('a **|** b');
    expect(run('Bold', 'a **|** b')).toBe('a | b');
  });
});

describe('headings', () => {
  it('sets, changes and removes the level', () => {
    expect(run('Heading2', 'ti|tle')).toBe('## ti|tle');
    expect(run('Heading3', '## ti|tle')).toBe('### ti|tle');
    expect(run('Heading2', '## ti|tle')).toBe('ti|tle');
  });
  it('applies to every selected line', () => {
    expect(run('Heading1', '|a\nb|')).toBe('# |a\n# b|');
  });
});

describe('line prefixes', () => {
  it('toggles bullets', () => {
    expect(run('BulletList', '|a\nb|')).toBe('- |a\n- b|');
    expect(run('BulletList', '|- a\n- b|')).toBe('|a\nb|');
  });
  it('numbers lines and converts between list kinds', () => {
    expect(run('NumberedList', '|a\nb\nc|')).toBe('1. |a\n2. b\n3. c|');
    expect(run('TaskList', '|1. a\n2. b|')).toBe('|- [ ] a\n- [ ] b|');
    expect(run('BulletList', '|- [x] a|')).toBe('|- a|');
    expect(run('TaskList', '|- [ ] a|')).toBe('|a|');
  });
  it('keeps indentation and skips blank lines', () => {
    expect(run('BulletList', '|  a\n\n  b|')).toBe('|  - a\n\n  - b|');
  });
  it('toggles quotes', () => {
    expect(run('Quote', 'a|')).toBe('> a|');
    expect(run('Quote', '> a|')).toBe('a|');
  });
});

describe('insertions', () => {
  it('builds links and selects the url', () => {
    expect(run('Link', 'see |docs| now')).toBe('see [docs](|url|) now');
    expect(run('Image', '|')).toBe('![](|url|)');
  });
  it('wraps lines in a code block', () => {
    expect(run('CodeBlock', '|')).toBe('```\n|\n```');
    expect(run('CodeBlock', 'x\n|a\nb|\ny')).toBe('x\n```|\na\nb\n```\ny');
  });
  it('adds a horizontal rule below the line', () => {
    expect(run('HorizontalRule', 'te|xt')).toBe('text\n\n---\n|');
    expect(run('HorizontalRule', '|')).toBe('---\n|');
  });
});
