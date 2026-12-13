// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import { Preview } from '../src/preview/preview';
import { renderToc, tocKey } from '../src/preview/toc';
import { packBlocks, type Heading, type RenderResult } from '../src/protocol';

const h = (level: number, text: string, line = 0, id = text.toLowerCase()): Heading => ({ level, text, id, line });

/** The list as text: one line per item, indented by nesting depth. */
function outline(nav: Element): string[] {
  const lines: string[] = [];
  const walk = (list: Element, depth: number) => {
    for (const li of list.children) {
      const label = li.firstElementChild!;
      lines.push(
        `${'  '.repeat(depth)}${label.textContent}${label.tagName === 'A' ? ` ${label.getAttribute('href')}` : ''}`,
      );
      const sub = li.querySelector(':scope > ul');
      if (sub) walk(sub, depth + 1);
    }
  };
  const root = nav.querySelector(':scope > ul');
  if (root) walk(root, 0);
  return lines;
}

describe('renderToc', () => {
  it('nests deeper headings under the last shallower one', () => {
    const nav = document.createElement('nav');
    renderToc(nav, [h(1, 'A'), h(3, 'B'), h(2, 'C'), h(2, 'D'), h(1, 'E')]);
    expect(outline(nav)).toEqual(['A #a', '  B #b', '  C #c', '  D #d', 'E #e']);
    renderToc(nav, [h(1, 'A'), h(3, 'B'), h(2, 'C'), h(3, 'D')]);
    expect(outline(nav)).toEqual(['A #a', '  B #b', '  C #c', '    D #d']);
  });

  it('starts at the shallowest level, even after deeper headings', () => {
    const nav = document.createElement('nav');
    renderToc(nav, [h(3, 'x'), h(2, 'y'), h(3, 'z')]);
    expect(outline(nav)).toEqual(['x #x', 'y #y', '  z #z']);
  });

  it('encodes ids, keeps text as text and leaves headings without id unlinked', () => {
    const nav = document.createElement('nav');
    renderToc(nav, [h(1, '<b>見出し</b>', 0, '見出し'), h(2, '!!!', 1, '')]);
    expect(outline(nav)).toEqual([`<b>見出し</b> #${encodeURIComponent('見出し')}`, '  !!!']);
    expect(nav.querySelector('b')).toBeNull();
  });

  it('takes the id from the text when the worker leaves it out', () => {
    const nav = document.createElement('nav');
    renderToc(nav, [{ level: 1, text: 'Getting Started!', line: 0 }]);
    expect(outline(nav)).toEqual(['Getting Started! #getting-started']);
  });

  it('is empty without headings', () => {
    const nav = document.createElement('nav');
    nav.textContent = 'old';
    renderToc(nav, []);
    expect(nav.childNodes.length).toBe(0);
  });

  it('keys only what the list shows', () => {
    expect(tocKey([h(1, 'A', 0)])).toBe(tocKey([h(1, 'A', 9)]));
    expect(tocKey([h(1, 'A')])).not.toBe(tocKey([h(2, 'A')]));
  });
});

const result = (htmls: string[], headings: Heading[] | null = null): RenderResult => ({
  type: 'result',
  seq: 1,
  tabId: 1,
  prefix: 0,
  suffix: 0,
  lineDelta: 0,
  blocks: packBlocks(htmls.map((html, i) => ({ html, line: i * 2, endLine: i * 2 + 1 }))),
  lineCount: 100,
  headings,
  workerMs: 0,
});
const apply = (p: Preview, r: RenderResult) => {
  if (r.headings) p.setHeadings(r.headings);
  p.apply(r, () => {});
};

describe('Preview [TOC]', () => {
  it('builds the list of a new [TOC] block and redraws it when the headings change', () => {
    const p = new Preview(document.createElement('div'));
    apply(p, result(['<h1 id="a">A</h1>', '<nav class="md-toc"></nav>'], [h(1, 'A')]));
    const nav = p.root.querySelector('nav.md-toc')!;
    expect(outline(nav)).toEqual(['A #a']);
    document.body.append(p.root); // only connected lists are redrawn
    p.setHeadings([h(1, 'A'), h(2, 'B', 4)]);
    expect(outline(nav)).toEqual(['A #a', '  B #b']);
    // Only the lines moved: the list is left as it is.
    const list = nav.firstElementChild;
    p.setHeadings([h(1, 'A', 1), h(2, 'B', 5)]);
    expect(nav.firstElementChild).toBe(list);
    p.root.remove();
  });

  it('includes the list in the content of a block', () => {
    const p = new Preview(document.createElement('div'));
    apply(p, result(['<nav class="md-toc"></nav>'], [h(2, 'Z')]));
    const frag = p.contentOf(p.blockAt(0)!);
    expect(outline(frag.querySelector('nav.md-toc')!)).toEqual(['Z #z']);
  });

  it('forgets lists when cleared', () => {
    const p = new Preview(document.createElement('div'));
    apply(p, result(['<nav class="md-toc"></nav>'], [h(1, 'A')]));
    const nav = p.root.querySelector('nav.md-toc')!;
    p.clear();
    p.setHeadings([h(1, 'B')]);
    expect(outline(nav)).toEqual(['A #a']);
  });
});
