import { markdown, markdownLanguage } from '@codemirror/lang-markdown';
import { EditorSelection, EditorState } from '@codemirror/state';
import { describe, expect, it } from 'vitest';
import { linkDestination, linkPaste, linkText, pastedUrl } from '../src/editor/paste-link';

/**
 * Pastes `clip` into `doc`, where each `«...»` marks a selection and `^` a cursor.
 * Returns the new document with `^` at each cursor, or null when the paste is left to CodeMirror.
 */
function paste(doc: string, clip: string): string | null {
  const ranges: { from: number; to: number }[] = [];
  let text = '';
  let open = -1;
  for (const c of doc) {
    if (c === '«') open = text.length;
    else if (c === '»') {
      ranges.push({ from: open, to: text.length });
      open = -1;
    } else if (c === '^') ranges.push({ from: text.length, to: text.length });
    else text += c;
  }
  const state = EditorState.create({
    doc: text,
    selection: EditorSelection.create(ranges.map((r) => EditorSelection.range(r.from, r.to))),
    extensions: [markdown({ base: markdownLanguage }), EditorState.allowMultipleSelections.of(true)],
  });
  const spec = linkPaste(state, clip);
  if (!spec) return null;
  const next = state.update(spec).state;
  let out = next.doc.toString();
  for (const r of [...next.selection.ranges].reverse()) out = `${out.slice(0, r.head)}^${out.slice(r.head)}`;
  return out;
}

const URL = 'https://example.com/a?b=1#c';

describe('linkPaste', () => {
  it('makes the selected text a link and puts the cursor after it', () => {
    expect(paste('See «the docs» here.', URL)).toBe(`See [the docs](${URL})^ here.`);
  });

  it('trims the pasted URL', () => {
    expect(paste('«docs»', ` ${URL}\n`)).toBe(`[docs](${URL})^`);
  });

  it('works with Japanese text and inline markup', () => {
    expect(paste('«設計書の**6 章**»を参照', URL)).toBe(`[設計書の**6 章**](${URL})^を参照`);
  });

  it('wraps every selection', () => {
    expect(paste('«a» and «b»', URL)).toBe(`[a](${URL})^ and [b](${URL})^`);
  });

  it('leaves the paste alone without a selection', () => {
    expect(paste('text^', URL)).toBeNull();
    expect(paste('«a» and ^', URL)).toBeNull();
  });

  it('leaves the paste alone when the clipboard is not a single URL', () => {
    expect(paste('«docs»', 'plain text')).toBeNull();
    expect(paste('«docs»', `${URL} ${URL}`)).toBeNull();
    expect(paste('«docs»', `see ${URL}`)).toBeNull();
    expect(paste('«docs»', 'ftp://example.com/')).toBeNull();
    expect(paste('«docs»', 'example.com')).toBeNull();
    expect(paste('«docs»', '')).toBeNull();
  });

  it('replaces a selected URL with the pasted one', () => {
    expect(paste('«https://old.example/»', URL)).toBeNull();
  });

  it('leaves selections over several lines or only spaces alone', () => {
    expect(paste('«one\ntwo»', URL)).toBeNull();
    expect(paste('a«   »b', URL)).toBeNull();
  });

  it('leaves code alone', () => {
    expect(paste('Run `«npm ci»` now', URL)).toBeNull();
    expect(paste('```\n«code»\n```', URL)).toBeNull();
    expect(paste('    «indented»', URL)).toBeNull();
  });

  it('counts code next to the selection as outside it', () => {
    expect(paste('`x`«text»', URL)).toBe(`\`x\`[text](${URL})^`);
  });

  it('leaves existing links and URLs alone', () => {
    expect(paste('[«x»](https://a.example/)', URL)).toBeNull();
    expect(paste('![«alt»](a.png)', URL)).toBeNull();
    expect(paste('[x](https://a.example/) «ok»', URL)).toBe(`[x](https://a.example/) [ok](${URL})^`);
    expect(paste('See https://a.example/«path» now', URL)).toBeNull();
    expect(paste('<https://a.example/«path»>', URL)).toBeNull();
  });

  it('leaves the paste alone in a read-only editor', () => {
    const state = EditorState.create({
      doc: 'docs',
      selection: EditorSelection.single(0, 4),
      extensions: [markdown({ base: markdownLanguage }), EditorState.readOnly.of(true)],
    });
    expect(linkPaste(state, URL)).toBeNull();
  });

  it('is one change that undo can take back', () => {
    const state = EditorState.create({ doc: 'docs', selection: EditorSelection.single(0, 4) });
    const spec = linkPaste(state, URL)!;
    const tr = state.update(spec);
    expect(tr.isUserEvent('input.paste')).toBe(true);
    expect(tr.changes.invert(state.doc).apply(tr.state.doc).toString()).toBe('docs');
  });
});

describe('pastedUrl', () => {
  it('accepts http and https URLs', () => {
    expect(pastedUrl('http://example.com')).toBe('http://example.com');
    expect(pastedUrl('HTTPS://EXAMPLE.COM/')).toBe('HTTPS://EXAMPLE.COM/');
    expect(pastedUrl('https://ja.wikipedia.org/wiki/%E5%A5%88%E8%89%AF')).not.toBeNull();
  });

  it('rejects URLs a link destination cannot hold as they are', () => {
    expect(pastedUrl('https://a.example/<x>')).toBeNull();
    expect(pastedUrl('https://a.example/a\\b')).toBeNull();
    expect(pastedUrl('https://')).toBeNull();
  });
});

describe('linkText', () => {
  it('keeps balanced brackets', () => {
    expect(linkText('see [1]')).toBe('see [1]');
  });

  it('escapes unbalanced brackets', () => {
    expect(linkText('a ] b')).toBe('a \\] b');
    expect(linkText('[a')).toBe('\\[a');
    expect(linkText('\\[a')).toBe('\\[a');
  });

  it('doubles a lone backslash at the end', () => {
    expect(linkText('C:\\')).toBe('C:\\\\');
    expect(linkText('a\\\\')).toBe('a\\\\');
  });
});

describe('linkDestination', () => {
  it('keeps balanced parentheses', () => {
    expect(linkDestination('https://en.wikipedia.org/wiki/Rust_(programming_language)')).toBe(
      'https://en.wikipedia.org/wiki/Rust_(programming_language)',
    );
  });

  it('puts unbalanced parentheses in angle brackets', () => {
    expect(linkDestination('https://a.example/x)')).toBe('<https://a.example/x)>');
  });
});
