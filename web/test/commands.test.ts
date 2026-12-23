import { EditorSelection, EditorState } from '@codemirror/state';
import { describe, expect, it } from 'vitest';
import { formatDate, insertDate, markdownCommands } from '../src/editor/commands';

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
  it('tells bold from italic, which use the same character', () => {
    // Markers outside the selection, as one command after the other leaves them.
    expect(run('Italic', '**|x|**')).toBe('***|x|***');
    expect(run('Bold', '*|x|*')).toBe('***|x|***');
    expect(run('Italic', '***|x|***')).toBe('**|x|**');
    expect(run('Bold', '***|x|***')).toBe('*|x|*');
    // Markers inside the selection.
    expect(run('Italic', '|**x**|')).toBe('*|**x**|*');
    expect(run('Bold', '|*x*|')).toBe('**|*x*|**');
    expect(run('Italic', '|***x***|')).toBe('|**x**|');
    expect(run('Bold', '|***x***|')).toBe('|*x*|');
    // At the cursor.
    expect(run('Italic', '**|**')).toBe('***|***');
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
  it('leaves blank lines and a line the selection only touches alone', () => {
    expect(run('Heading1', '|a\n\nb|')).toBe('# |a\n\n# b|');
    expect(run('Heading1', '|a\n|b')).toBe('# |a\n|b');
    expect(run('Heading1', '|')).toBe('# |');
    expect(run('Heading1', '|text')).toBe('# |text');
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
  it('does not change the line below a selection of whole lines', () => {
    expect(run('BulletList', '|a\nb\n|c')).toBe('- |a\n- b\n|c');
    expect(run('Quote', '|a\n|b')).toBe('> |a\n|b');
    expect(run('CodeBlock', '|a\n|b')).toBe('```|\na\n```\nb');
  });
  it('toggles quotes', () => {
    expect(run('Quote', 'a|')).toBe('> a|');
    expect(run('Quote', '> a|')).toBe('a|');
    expect(run('Quote', '|')).toBe('> |');
  });
  it('keeps the cursor behind the new prefix', () => {
    expect(run('BulletList', '|')).toBe('- |');
    expect(run('TaskList', '  |')).toBe('  - [ ] |');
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
    // Right below text, `---` would turn it into a heading; after spaces it could become code.
    expect(run('HorizontalRule', 'text\n|')).toBe('text\n\n---\n|');
    expect(run('HorizontalRule', 'text\n\n    |')).toBe('text\n\n---\n|');
  });
});

describe('insert menu blocks', () => {
  const table = '|     |     |     |\n| --- | --- | --- |\n|     |     |     |';
  /** The table with the cursor in its first header cell. */
  const cursor = `${table.slice(0, 2)}|${table.slice(2)}`;
  it('inserts an empty table and puts the cursor in the first header cell', () => {
    expect(run('Table', '|')).toBe(cursor);
    expect(run('Table', 'te|xt')).toBe(`text\n\n${cursor}`);
    expect(run('Table', 'te|xt\nmore')).toBe(`text\n\n${cursor}\n\nmore`);
    expect(run('Table', 'above\n|\nbelow')).toBe(`above\n\n${cursor}\n\nbelow`);
    expect(run('Table', 'above\n\n|\n\nbelow')).toBe(`above\n\n${cursor}\n\nbelow`);
  });
  it('inserts or wraps a math block', () => {
    expect(run('MathBlock', '|')).toBe('$$\n|\n$$');
    expect(run('MathBlock', 'x\n|a\nb|\ny')).toBe('x\n$$\n|a\nb|\n$$\ny');
    expect(run('MathBlock', 'e = |mc^2')).toBe('$$\n|e = mc^2|\n$$');
  });
  it('inserts a Mermaid block with a selected sample, or wraps the lines', () => {
    expect(run('Mermaid', '|')).toBe('```mermaid\n|flowchart LR\n  A --> B|\n```');
    expect(run('Mermaid', '|graph TD|')).toBe('```mermaid\n|graph TD|\n```');
  });
});

describe('date', () => {
  it('formats the local date', () => {
    expect(formatDate(new Date(2026, 0, 5))).toBe('2026-01-05');
    expect(formatDate(new Date(2026, 11, 13, 23, 59))).toBe('2026-12-13');
  });
  it('replaces the selection with the date', () => {
    const state = EditorState.create({ doc: 'on X.', selection: EditorSelection.single(3, 4) });
    const spec = insertDate(() => new Date(2026, 11, 13))(state)!;
    const next = state.update(spec).state;
    expect(next.doc.toString()).toBe('on 2026-12-13.');
    expect(next.selection.main.head).toBe(13);
    expect(markdownCommands.InsertDate).toBeTypeOf('function');
  });
});
