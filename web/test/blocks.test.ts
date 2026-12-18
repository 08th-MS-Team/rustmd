import MarkdownIt from 'markdown-it';
import { describe, expect, it } from 'vitest';
import { countLines, diffBlocks, hashString, parseDoc, scanHeadings } from '../src/worker/blocks';
import type { Heading } from '../src/protocol';
import { createMarkdown } from '../src/worker/markdown';
import basicMd from '../../tests/fixtures/basic.md?raw';
import mathMd from '../../tests/fixtures/math.md?raw';
import mermaidMd from '../../tests/fixtures/mermaid.md?raw';

const md = new MarkdownIt({ html: true });
const render = (text: string, prevText?: string) => {
  const prev = prevText === undefined ? null : parseDoc(md, prevText);
  const doc = parseDoc(md, text);
  const patch = diffBlocks(
    md,
    doc,
    prev ? { keys: prev.blocks.map((b) => b.key), lines: prev.blocks.map((b) => b.line) } : null,
    prev ? countLines(prevText!) : 1,
    countLines(text),
  );
  return { doc, patch };
};

describe('parseDoc', () => {
  it('splits top-level blocks with source lines', () => {
    const { doc } = render('# A\n\ntext\nmore\n\n- x\n- y\n\n```js\ncode\n```\n');
    expect(doc.blocks.map((b) => [b.line, b.endLine])).toEqual([
      [0, 1],
      [2, 4],
      [5, 8], // markdown-it includes the blank line after a list
      [8, 11],
    ]);
  });

  it('extracts headings as plain text', () => {
    const { doc } = render('# Title *em* `code`\n\npara\n\n### Sub [link](http://x)\n\nSetext\n---\n');
    expect(doc.headings).toEqual([
      { level: 1, text: 'Title em code', line: 0 },
      { level: 3, text: 'Sub link', line: 4 },
      { level: 2, text: 'Setext', line: 6 },
    ]);
  });

  it('handles empty input', () => {
    const { doc, patch } = render('');
    expect(doc.blocks).toEqual([]);
    expect(patch).toEqual({ prefix: 0, suffix: 0, lineDelta: 0, blocks: [] });
  });

  it('changes every key when link references change', () => {
    const a = parseDoc(md, 'see [x]\n\n[x]: http://a\n');
    const b = parseDoc(md, 'see [x]\n\n[x]: http://b\n');
    expect(a.blocks[0]!.key).not.toBe(b.blocks[0]!.key);
  });
});

describe('diffBlocks', () => {
  it('renders everything on the first pass', () => {
    const { patch } = render('a\n\nb\n');
    expect(patch.prefix).toBe(0);
    expect(patch.suffix).toBe(0);
    expect(patch.blocks.map((b) => b.html)).toEqual(['<p>a</p>\n', '<p>b</p>\n']);
  });

  it('renders only the edited block', () => {
    const { patch } = render('a\n\nb2\n\nc\n', 'a\n\nb\n\nc\n');
    expect(patch).toMatchObject({ prefix: 1, suffix: 1, lineDelta: 0 });
    expect(patch.blocks).toEqual([{ html: '<p>b2</p>\n', line: 2, endLine: 3 }]);
  });

  it('reports the line shift for inserted blocks', () => {
    const { patch } = render('a\n\nnew\n\nb\n', 'a\n\nb\n');
    expect(patch).toMatchObject({ prefix: 1, suffix: 1, lineDelta: 2 });
    expect(patch.blocks.map((b) => b.line)).toEqual([2]);
  });

  it('handles deletions and identical neighbours', () => {
    const { patch } = render('x\n\nx\n', 'x\n\nx\n\nx\n');
    expect(patch.prefix + patch.suffix).toBe(2);
    expect(patch.blocks).toEqual([]);
    expect(patch.lineDelta).toBe(-2);
  });

  it('keeps only blocks whose line is unchanged as the prefix; the rest shift as the suffix', () => {
    const { patch } = render('para\n\n- [ ] a\n- [ ] b\n', 'para\n\n\n- [ ] a\n- [ ] b\n');
    expect(patch).toEqual({ prefix: 1, suffix: 1, lineDelta: -1, blocks: [] });
  });

  it('produces an empty patch for unchanged text', () => {
    const { patch } = render('a\n\nb\n', 'a\n\nb\n');
    expect(patch).toEqual({ prefix: 2, suffix: 0, lineDelta: 0, blocks: [] });
  });
});

describe('hashString', () => {
  it('is stable and seed dependent', () => {
    expect(hashString('abc')).toBe(hashString('abc'));
    expect(hashString('abc')).not.toBe(hashString('abd'));
    expect(hashString('abc', 1)).not.toBe(hashString('abc'));
  });
});

/** The line scan gives no anchor ids (no preview, so no [TOC]). */
const noIds = (hs: Heading[]) =>
  hs.map((h) => {
    const copy = { ...h };
    delete copy.id;
    return copy;
  });

describe('scanHeadings', () => {
  const full = createMarkdown();
  const sample = [
    '---',
    'title: x',
    '# not a heading (front matter)',
    '---',
    '# One',
    '',
    'Setext two',
    '----------',
    '',
    '```md',
    '# inside a fence',
    '~~~~ (not a closing fence)',
    '```',
    '',
    '~~~',
    '## also inside',
    '~~~',
    '',
    '  ### Three ###',
    '',
    '- item',
    '---',
    '',
    '> # quoted',
    '',
    '    # indented code',
    '',
    'Setext one',
    '===',
    '#hashtag',
    '###### Six',
    '',
  ].join('\r\n');

  it('markdown-it を使わずに、parseDoc と同じ見出しを拾う', () => {
    expect(scanHeadings(sample)).toEqual(noIds(parseDoc(full, sample).headings));
    expect(scanHeadings(sample).map((h) => h.text)).toEqual(['One', 'Setext two', 'Three', 'Setext one', 'Six']);
  });

  it('tests/fixtures の文書で parseDoc と同じ見出しを拾う', () => {
    for (const [name, text] of Object.entries({ basicMd, mathMd, mermaidMd })) {
      expect(scanHeadings(text), name).toEqual(noIds(parseDoc(full, text).headings));
    }
  });

  it('閉じていない front matter は通常の行として扱う', () => {
    const text = '---\n# Head\n';
    expect(scanHeadings(text)).toEqual(noIds(parseDoc(full, text).headings));
  });
});
