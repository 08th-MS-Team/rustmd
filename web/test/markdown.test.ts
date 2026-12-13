import { describe, expect, it } from 'vitest';
import { parseDoc } from '../src/worker/blocks';
import { headingId } from '../src/slug';
import { createMarkdown, slugify } from '../src/worker/markdown';
import tocEmojiMd from '../../tests/fixtures/toc-emoji.md?raw';

const md = createMarkdown();
const html = (src: string) => md.render(src);

describe('math', () => {
  it('marks inline and display math as pending placeholders', () => {
    expect(html('a $x^2$ b')).toBe('<p>a <span class="math md-pending">x^2</span> b</p>\n');
    expect(html('$$\n\\int f\n$$\n')).toBe('<div class="math math-display md-pending">\\int f</div>\n');
    expect(html('$$ a < b $$')).toBe('<div class="math math-display md-pending">a &lt; b</div>\n');
    expect(html('```math\nx\n```\n')).toBe('<div class="math math-display md-pending">x</div>\n');
  });
  it('leaves prices and unclosed dollars alone', () => {
    expect(html('$5 and $10')).toBe('<p>$5 and $10</p>\n');
    expect(html('cost $ 5 $')).toBe('<p>cost $ 5 $</p>\n');
    expect(html('\\$x$')).toBe('<p>$x$</p>\n');
    expect(html('$$\nunclosed')).toBe('<p>$$\nunclosed</p>\n');
  });
  it('keeps the source lines of display math', () => {
    const doc = parseDoc(md, 'p\n\n$$\na\nb\n$$\n\nq\n');
    expect(doc.blocks.map((b) => [b.line, b.endLine])).toEqual([
      [0, 1],
      [2, 6],
      [7, 8],
    ]);
  });
});

describe('code fences', () => {
  it('highlights known languages and escapes the rest', () => {
    expect(html('```cpp\nint x;\n```\n')).toContain(
      '<code class="hljs language-cpp"><span class="hljs-type">int</span>',
    );
    expect(html('```nope\n<b>\n```\n')).toBe('<pre><code class="hljs language-nope">&lt;b&gt;\n</code></pre>\n');
    expect(html('```\nplain\n```\n')).toBe('<pre><code>plain\n</code></pre>\n');
  });
  it('turns mermaid into a pending diagram', () => {
    expect(html('```mermaid\nA-->B\n```\n')).toBe('<div class="mermaid md-pending">A--&gt;B\n</div>\n');
  });
});

describe('other extensions', () => {
  it('renders alerts', () => {
    expect(html('> [!NOTE]\n> text')).toBe('<blockquote class="alert alert-note">\n<p>text</p>\n</blockquote>\n');
    expect(html('> [!warning]\n> body')).toBe('<blockquote class="alert alert-warning">\n<p>body</p>\n</blockquote>\n');
    expect(html('> [!OTHER]\n> x')).toContain('<blockquote>\n<p>[!OTHER]');
  });
  it('hides front matter but keeps its lines', () => {
    const doc = parseDoc(md, '---\ntitle: x\n---\n# H\n');
    expect(md.render('---\ntitle: x\n---\n# H\n')).toBe('<h1 id="h">H</h1>\n');
    expect(doc.blocks[0]).toMatchObject({ line: 0, endLine: 3 });
    expect(html('text\n\n---\n\nmore')).toContain('<hr>');
  });
  it('renders task lists, footnotes and definition lists', () => {
    expect(html('- [x] done')).toContain('class="task-list-item-checkbox" checked=""type="checkbox"');
    expect(html('a[^1]\n\n[^1]: note')).toContain('class="footnotes"');
    expect(html('Term\n: Definition')).toBe('<dl>\n<dt>Term</dt>\n<dd>Definition</dd>\n</dl>\n');
  });
  it('gives headings ids', () => {
    expect(html('## Hello, World! `x`')).toBe('<h2 id="hello-world-x">Hello, World! <code>x</code></h2>\n');
    expect(slugify('日本語 の 見出し')).toBe('日本語-の-見出し');
  });
  it('re-keys every block when footnote numbering changes', () => {
    const a = parseDoc(md, 'x[^a] y[^b]\n\n[^a]: 1\n[^b]: 2\n');
    const b = parseDoc(md, 'x[^b] y[^a]\n\n[^a]: 1\n[^b]: 2\n');
    expect(a.blocks.at(-1)!.key).not.toBe(b.blocks.at(-1)!.key);
  });
});

describe('[TOC]', () => {
  it('turns a top-level [TOC] paragraph into an empty nav (any case)', () => {
    expect(html('[TOC]')).toBe('<nav class="md-toc"></nav>\n');
    expect(html('# A\n\n  [toc]  \n\ntext')).toBe('<h1 id="a">A</h1>\n<nav class="md-toc"></nav>\n<p>text</p>\n');
  });
  it('leaves [TOC] alone inside other text, lists and quotes', () => {
    expect(html('see [TOC] here')).toBe('<p>see [TOC] here</p>\n');
    expect(html('- [TOC]')).toBe('<ul>\n<li>[TOC]</li>\n</ul>\n');
    expect(html('> [TOC]')).toBe('<blockquote>\n<p>[TOC]</p>\n</blockquote>\n');
    expect(html('`[TOC]`')).toBe('<p><code>[TOC]</code></p>\n');
  });
  it('keeps a [toc] link when the document defines it', () => {
    expect(html('[TOC]\n\n[toc]: http://x')).toBe('<p><a href="http://x">TOC</a></p>\n');
  });
  it('is one block with its source lines', () => {
    const doc = parseDoc(md, '# A\n\n[TOC]\n\n## B\n');
    expect(doc.blocks.map((b) => [b.line, b.endLine])).toEqual([
      [0, 1],
      [2, 3],
      [4, 5],
    ]);
  });
});

describe('emoji', () => {
  it('replaces known shortcodes', () => {
    expect(html(':smile: and :+1: :sweat_smile:')).toBe('<p>😄 and 👍 😅</p>\n');
    expect(html('**:tada:** done:rocket:')).toBe('<p><strong>🎉</strong> done:rocket:</p>\n');
  });
  it('leaves unknown names, code, URLs and times alone', () => {
    expect(html(':nope: :Smile: : smile:')).toBe('<p>:nope: :Smile: : smile:</p>\n');
    expect(html('`:smile:`')).toBe('<p><code>:smile:</code></p>\n');
    expect(html('at 10:100:20')).toBe('<p>at 10:100:20</p>\n');
    expect(html('<https://x.test/:smile:>')).toBe(
      '<p><a href="https://x.test/:smile:">https://x.test/:smile:</a></p>\n',
    );
    expect(html('https://x.test/:smile:/a')).toContain('href="https://x.test/:smile:/a"');
    expect(html(':)')).toBe('<p>:)</p>\n');
  });
  it('gives headings the shortcode in their id and the emoji in their text', () => {
    expect(html('## :tada: Release')).toBe('<h2 id="tada-release">🎉 Release</h2>\n');
    expect(parseDoc(md, '## :tada: Release').headings).toEqual([
      { level: 2, text: '🎉 Release', id: 'tada-release', line: 0 },
    ]);
  });
});

describe('tests/fixtures/toc-emoji.md', () => {
  it('has one [TOC] list, emoji in text and headings, and leaves the counter-examples alone', () => {
    const out = html(tocEmojiMd);
    expect(out.match(/<nav class="md-toc"><\/nav>/g)).toHaveLength(1);
    expect(out).toContain('<h1 id="目次と絵文字-tada">目次と絵文字 🎉</h1>');
    expect(out).toContain('😄 👍 😅 🚀 🇯🇵');
    expect(out).toContain('10:30:00');
    expect(out).toContain(':nope:');
    expect(out).toContain('<code>:smile:</code>');
    expect(out).toContain('<li>顔文字 :) と、リストの中の [TOC]</li>');
    expect(out).toContain('<a href="#%E3%81%AF%E3%81%98%E3%82%81%E3%81%AB-wave">');
    const headings = parseDoc(md, tocEmojiMd).headings;
    expect(headings.map((h) => h.id)).toContain('はじめに-wave');
    // Every heading's anchor in the preview is what the [TOC] list links to.
    const anchors = [...out.matchAll(/<h[1-6] id="([^"]*)"/g)].map((m) => m[1]);
    expect(headings.map(headingId)).toEqual(anchors);
  });
});
