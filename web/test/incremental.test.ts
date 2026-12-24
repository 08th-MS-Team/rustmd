import { describe, expect, it } from 'vitest';
import { diffBlocks, parseDoc } from '../src/worker/blocks';
import { updateDoc, type DocState } from '../src/worker/incremental';
import { createMarkdown } from '../src/worker/markdown';
import basicMd from '../../tests/fixtures/basic.md?raw';
import mathMd from '../../tests/fixtures/math.md?raw';
import mermaidMd from '../../tests/fixtures/mermaid.md?raw';

const md = createMarkdown();
const opts = { minChars: 0 };

/** Block HTML of the whole document, by a full parse. */
function fullHtml(text: string): string[] {
  const doc = parseDoc(md, text);
  return diffBlocks(md, doc, null, 1, 1).blocks.map((b) => b.html);
}

/** Applies a patch to the previous block HTML list, as the preview does. */
function apply(prev: string[], patch: { prefix: number; suffix: number; blocks: { html: string }[] }): string[] {
  return [
    ...prev.slice(0, patch.prefix),
    ...patch.blocks.map((b) => b.html),
    ...prev.slice(prev.length - patch.suffix),
  ];
}

/** Applies a patch to the preview's block start lines, as `Preview.apply` does (prefix kept, suffix shifted). */
function applyLines(
  prev: number[],
  patch: { prefix: number; suffix: number; lineDelta: number; blocks: { line: number }[] },
): number[] {
  return [
    ...prev.slice(0, patch.prefix),
    ...patch.blocks.map((b) => b.line),
    ...prev.slice(prev.length - patch.suffix).map((l) => l + patch.lineDelta),
  ];
}

function expectSameAsFull(state: DocState, text: string): void {
  const doc = parseDoc(md, text);
  expect(Array.from(state.keys)).toEqual(doc.blocks.map((b) => b.key));
  expect(Array.from(state.lines)).toEqual(doc.blocks.map((b) => b.line));
  expect(Array.from(state.ends)).toEqual(doc.blocks.map((b) => b.endLine));
  expect(state.headings).toEqual(doc.headings);
}

/** Deterministic PRNG (mulberry32). */
function rng(seed: number): () => number {
  return () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const SNIPPETS = [
  '\n',
  '\n\n',
  'x',
  '# Head\n',
  'Setext\n---\n',
  '---\n',
  '- item\n',
  '  - nested\n',
  '1. one\n',
  '> quote\n',
  '```\n',
  '~~~js\n',
  '$$\n',
  '<div>\n',
  '<!--\n',
  '-->\n',
  '| a | b |\n|---|---|\n',
  '    indented\n',
  '> [!NOTE]\n',
  'Term\n: def\n',
];

/** [TOC], its link definition and emoji shortcodes. */
const TOC_EMOJI_SNIPPETS = ['[TOC]\n', '[toc]: http://toc\n', '## :tada: Emoji :nope:\n', ':smile: at 10:30\n'];
const EDIT_SNIPPETS = [...SNIPPETS, ...TOC_EMOJI_SNIPPETS];

/** Link reference and footnote definitions and references (`[^1]` is also defined in basic.md). */
const DEF_SNIPPETS = [
  '[x]: http://a "t"\n',
  'see [x] and [y] and [X]\n',
  '[y]:\n  http://b\n  "title"\n',
  '[^n]: note with [x], www.example.com and ^[nested *em*]\n',
  '[^1]: second definition of 1\n',
  'ref[^n] and[^1] and[^missing]\n',
  'inline ^[foot *note*] www.example.org\n',
  '> [^q]: quoted def\n',
  '- item with[^q]\n',
  '[^long]: first\n\n    second paragraph\n',
  'see[^long]\n',
];

describe('updateDoc', () => {
  it('parses only around the edit and matches a full parse', () => {
    const blocks = Array.from({ length: 200 }, (_, i) => `## H${i}\n\npara ${i}\n`).join('\n');
    const first = updateDoc(md, null, blocks, opts);
    const text = blocks.replace('para 100', 'para 100 edited');
    const r = updateDoc(md, first.state, text, opts);
    expect(r.mode).toBe('partial');
    expect(r.patch.blocks.map((b) => b.html)).toEqual(['<p>para 100 edited</p>\n']);
    expectSameAsFull(r.state, text);
  });

  it('re-synchronises after an unclosed code fence', () => {
    const base = 'a\n\nb\n\nc\n\nd\n\ne\n\nf\n';
    const first = updateDoc(md, null, base, opts);
    const text = base.replace('b\n', '```\nb\n');
    const r = updateDoc(md, first.state, text, opts);
    expectSameAsFull(r.state, text);
    expect(apply(fullHtml(base), r.patch)).toEqual(fullHtml(text));
  });

  it('falls back to a full parse with link references and footnotes', () => {
    for (const extra of ['[x]: http://a\n', '[^1]: note\n']) {
      const base = `see [x] and [^1]\n\n${extra}\nmore\n`;
      const first = updateDoc(md, null, base, opts);
      const r = updateDoc(md, first.state, base + '\nadded\n', opts);
      expect(r.mode).toBe('full');
      // Adding a definition to a document without one is caught in the re-parsed window.
      const plain = updateDoc(md, null, 'see [x]\n\nmore\n', opts);
      const r2 = updateDoc(md, plain.state, `see [x]\n\n${extra}\nmore\n`, opts);
      expect(r2.mode).toBe('full');
      expect(apply(fullHtml('see [x]\n\nmore\n'), r2.patch)).toEqual(fullHtml(`see [x]\n\n${extra}\nmore\n`));
    }
  });

  it('edits away from link references and footnotes stay partial', () => {
    const blocks = Array.from({ length: 50 }, (_, i) => `## H${i}\n\nsee [x] and note[^${i % 3}]\n\npara ${i}\n`);
    const base = blocks.join('\n') + '\n[x]: http://a\n\n[^0]: zero\n[^1]: one\n[^2]: two\n';
    const first = updateDoc(md, null, base, opts);
    expect(first.state.footnoteTail).toBe(true);
    const text = base.replace('para 20', 'para 20 edited');
    const r = updateDoc(md, first.state, text, opts);
    expect(r.mode).toBe('partial');
    expect(r.patch.blocks.map((b) => b.html)).toEqual(['<p>para 20 edited</p>\n']);
    expectSameAsFull(r.state, text);
    expect(apply(fullHtml(base), r.patch)).toEqual(fullHtml(text));
    // Touching a footnote reference renumbers the others: parsed in full.
    const r2 = updateDoc(md, r.state, text.replace('note[^1]', 'note'), opts);
    expect(r2.mode).toBe('full');
  });

  it('parses a large document in slices like a full parse', () => {
    const random = rng(7);
    const parts = [basicMd, mathMd, mermaidMd];
    let sliced = 0;
    let withNotes = 0;
    for (let round = 0; round < 60; round++) {
      let text = Array.from({ length: 6 }, () => parts[Math.floor(random() * parts.length)]).join('\n');
      // Random snippets so that slice cuts land in unclosed fences, lists, HTML, math and definitions.
      const pool = round % 2 ? [...EDIT_SNIPPETS, ...DEF_SNIPPETS] : EDIT_SNIPPETS;
      for (let k = 0; k < 14; k++) {
        const pos = Math.floor(random() * (text.length + 1));
        text = text.slice(0, pos) + pool[Math.floor(random() * pool.length)] + text.slice(pos);
      }
      const r = updateDoc(md, null, text, { minChars: 0, sliceChars: 200 + Math.floor(random() * 800) });
      const ctx = `round ${round} (${r.mode})`;
      expectSameAsFull(r.state, text);
      const doc = parseDoc(md, text);
      expect(r.state.footnoteTail, ctx).toBe(doc.footnoteTail);
      expect(r.state.seed, ctx).toBe(doc.seed);
      expect(
        r.patch.blocks.map((b) => b.html),
        ctx,
      ).toEqual(fullHtml(text));
      if (r.mode === 'slices') {
        sliced++;
        if (r.state.footnoteTail) withNotes++;
      }
    }
    // An unclosed `$$` sends a document to the full parse; most must take the slices, footnotes included.
    expect(sliced).toBeGreaterThan(20);
    expect(withNotes).toBeGreaterThan(10);
  });

  it('edits after a sliced parse with footnotes match a full parse', () => {
    const random = rng(99);
    const blocks = Array.from({ length: 120 }, (_, i) => `## H${i}\n\nsee [x] and note[^${i % 5}]\n\npara ${i}\n`);
    const defs = '\n[x]: http://a\n\n' + Array.from({ length: 5 }, (_, i) => `[^${i}]: note ${i}\n`).join('');
    let text = blocks.slice(0, 60).join('\n') + defs + blocks.slice(60).join('\n');
    const options = { minChars: 0, sliceChars: 300 };
    const first = updateDoc(md, null, text, options);
    expect(first.mode).toBe('slices');
    expect(first.patch.blocks.map((b) => b.html)).toEqual(fullHtml(text));
    let state = first.state;
    let html = fullHtml(text);
    let partial = 0;
    let sliced = 0;
    let full = 0;
    // Edits that add or remove footnote references and definitions cannot be parsed in part: they take the slices.
    const pool = [...SNIPPETS, ...DEF_SNIPPETS, 'note[^2]\n', '[^3]: again\n'];
    for (let step = 0; step < 150; step++) {
      const pos = Math.floor(random() * (text.length + 1));
      const cut = random() < 0.3 ? 1 + Math.floor(random() * 20) : 0;
      const next = text.slice(0, pos) + pool[Math.floor(random() * pool.length)] + text.slice(pos + cut);
      const r = updateDoc(md, state, next, options);
      if (r.mode === 'partial') partial++;
      if (r.mode === 'slices') sliced++;
      if (r.mode === 'full') full++;
      expectSameAsFull(r.state, next);
      html = apply(html, r.patch);
      expect(html, `step ${step}`).toEqual(fullHtml(next));
      text = next;
      state = r.state;
    }
    expect(partial).toBeGreaterThan(20);
    expect(sliced).toBeGreaterThan(20);
    // Only an unclosed `$$` or front matter sends the document to the full parse.
    expect(full).toBeLessThan(sliced);
    // About 6 s with coverage next to the other test files on a 6-core laptop: past the 5 s default.
  }, 30_000);

  // Right after a link reference definition some lines are read as a paragraph (markdown-it 15.2+), so the same
  // source can change its type without being edited.
  it.each(['2. two\n', '    code\n'])('re-renders %j when the blank line below a definition changes', (line) => {
    const joined = `[x]: http://a\n${line}\nsee [x]\n`;
    const apart = `[x]: http://a\n\n${line}\nsee [x]\n`;
    expect(fullHtml(joined)).not.toEqual(fullHtml(apart));
    for (const [from, to] of [
      [apart, joined],
      [joined, apart],
    ] as const) {
      const r = updateDoc(md, updateDoc(md, null, from, opts).state, to, opts);
      expectSameAsFull(r.state, to);
      expect(apply(fullHtml(from), r.patch)).toEqual(fullHtml(to));
    }
  });

  it('does not start a slice right after a link reference definition', () => {
    const text = Array.from({ length: 40 }, (_, i) => `para ${i} [x${i}]\n\n[x${i}]: http://a/${i}\n2. two\n\n`).join(
      '',
    );
    // Every slice size, so that cuts land on each line of the pattern.
    for (let sliceChars = 200; sliceChars < 300; sliceChars++) {
      const r = updateDoc(md, null, text, { minChars: 0, sliceChars });
      expect(r.mode).toBe('slices');
      expectSameAsFull(r.state, text);
      expect(r.patch.blocks.map((b) => b.html)).toEqual(fullHtml(text));
    }
  });

  it('does not take a thematic break in the middle for front matter', () => {
    const base = '---\ntitle: x\n---\n\n# A\n\ntext\n\n---\n\nmore\n';
    const first = updateDoc(md, null, base, opts);
    const text = base.replace('more', 'more!\n---\n');
    const r = updateDoc(md, first.state, text, opts);
    expectSameAsFull(r.state, text);
    expect(apply(fullHtml(base), r.patch)).toEqual(fullHtml(text));
  });

  it('keeps the state for identical text', () => {
    const first = updateDoc(md, null, 'a\n\nb\n', opts);
    const r = updateDoc(md, first.state, 'a\n\nb\n', opts);
    expect(r.patch).toEqual({ prefix: 2, suffix: 0, lineDelta: 0, blocks: [] });
  });

  it('parses small documents in full by default', () => {
    const first = updateDoc(md, null, 'a\n\nb\n');
    expect(updateDoc(md, first.state, 'a\n\nc\n').mode).toBe('full');
  });

  it('matches a full parse after random edits (fixtures)', () => {
    const random = rng(12345);
    let partial = 0;
    const bigMd = Array.from({ length: 4 }, () => [basicMd, mathMd, mermaidMd].join('\n\n')).join('\n\n');
    for (const [name, fixture] of Object.entries({ basicMd, mathMd, mermaidMd, bigMd })) {
      let text = fixture;
      let state = updateDoc(md, null, text, opts).state;
      let html = fullHtml(text);
      let lines = Array.from(state.lines);
      for (let step = 0; step < 200; step++) {
        const pos = Math.floor(random() * (text.length + 1));
        const kind = random();
        let next: string;
        if (kind < 0.5) {
          next = text.slice(0, pos) + EDIT_SNIPPETS[Math.floor(random() * EDIT_SNIPPETS.length)] + text.slice(pos);
        } else if (kind < 0.85) {
          next = text.slice(0, pos) + text.slice(pos + 1 + Math.floor(random() * 30));
        } else {
          const len = Math.floor(random() * 40);
          next =
            text.slice(0, pos) + EDIT_SNIPPETS[Math.floor(random() * EDIT_SNIPPETS.length)] + text.slice(pos + len);
        }
        const r = updateDoc(md, state, next, opts);
        if (r.mode === 'partial') partial++;
        const ctx = `${name} step ${step}`;
        const doc = parseDoc(md, next);
        expect(Array.from(r.state.keys), ctx).toEqual(doc.blocks.map((b) => b.key));
        expect(Array.from(r.state.lines), ctx).toEqual(doc.blocks.map((b) => b.line));
        expect(Array.from(r.state.ends), ctx).toEqual(doc.blocks.map((b) => b.endLine));
        expect(r.state.headings, ctx).toEqual(doc.headings);
        html = apply(html, r.patch);
        expect(html, ctx).toEqual(fullHtml(next));
        lines = applyLines(lines, r.patch);
        expect(lines, ctx).toEqual(Array.from(r.state.lines));
        expect(
          r.patch.blocks.map((b) => [b.line, b.endLine]),
          ctx,
        ).toEqual(doc.blocks.slice(r.patch.prefix, doc.blocks.length - r.patch.suffix).map((b) => [b.line, b.endLine]));
        text = next;
        state = r.state;
      }
    }
    // Most edits must take the incremental path, or the test proves nothing.
    expect(partial).toBeGreaterThan(200);
  });

  it('keeps the preview lines right when blank lines between blocks are removed (issue example)', () => {
    const base = 'para\n\n\n- [ ] a\n- [ ] b\n';
    const first = updateDoc(md, null, base, opts);
    const text = 'para\n\n- [ ] a\n- [ ] b\n';
    const r = updateDoc(md, first.state, text, opts);
    expectSameAsFull(r.state, text);
    // Nothing is replaced: the list only moves up one line.
    expect(r.patch).toMatchObject({ prefix: 1, suffix: 1, lineDelta: -1, blocks: [] });
    expect(applyLines(Array.from(first.state.lines), r.patch)).toEqual(Array.from(r.state.lines));
  });

  it('adds and removes blank lines in a large document without replacing blocks or re-parsing it all', () => {
    const base = Array.from({ length: 2000 }, (_, i) => `## H${i}\n\npara ${i}\n`).join('\n');
    let state = updateDoc(md, null, base, opts).state;
    let lines = Array.from(state.lines);
    let text = base;
    for (const [needle, repl] of [
      ['para 500\n', 'para 500\n\n\n'],
      ['para 1500\n\n', 'para 1500\n'],
      ['## H1\n', '\n## H1\n'],
      ['para 1999\n', 'para 1999\n\n\n'],
    ] as const) {
      const next = text.replace(needle, repl);
      expect(next).not.toBe(text);
      const r = updateDoc(md, state, next, opts);
      expect(r.mode).toBe('partial');
      expect(r.patch.blocks).toEqual([]);
      expectSameAsFull(r.state, next);
      lines = applyLines(lines, r.patch);
      expect(lines).toEqual(Array.from(r.state.lines));
      text = next;
      state = r.state;
    }
  });

  it('applies patches to the preview lines after random edits that add and remove blank lines', () => {
    const random = rng(2026);
    const unit = (i: number) =>
      i % 3 === 0 ? `# H${i}\n` : i % 3 === 1 ? `- [ ] t${i}\n- [ ] u${i}\n` : `para ${i}\n`;
    const base = Array.from({ length: 60 }, (_, i) => unit(i)).join('\n');
    let text = base;
    let state = updateDoc(md, null, text, opts).state;
    let lines = Array.from(state.lines);
    let html = fullHtml(text);
    let partial = 0;
    for (let step = 0; step < 300; step++) {
      let next: string;
      const blank = /\n\n/g;
      const spots: number[] = [];
      for (let m = blank.exec(text); m; m = blank.exec(text)) spots.push(m.index);
      const kind = random();
      if (kind < 0.4 || spots.length === 0) {
        const pos = spots.length ? spots[Math.floor(random() * spots.length)]! + 1 : Math.floor(random() * text.length);
        next = text.slice(0, pos) + '\n'.repeat(1 + Math.floor(random() * 3)) + text.slice(pos);
      } else if (kind < 0.8) {
        const pos = spots[Math.floor(random() * spots.length)]!;
        next = text.slice(0, pos) + text.slice(pos + 1);
      } else {
        const pos = Math.floor(random() * (text.length + 1));
        next = text.slice(0, pos) + EDIT_SNIPPETS[Math.floor(random() * EDIT_SNIPPETS.length)] + text.slice(pos);
      }
      const r = updateDoc(md, state, next, opts);
      if (r.mode === 'partial') partial++;
      const ctx = `step ${step}`;
      expectSameAsFull(r.state, next);
      lines = applyLines(lines, r.patch);
      expect(lines, ctx).toEqual(Array.from(r.state.lines));
      html = apply(html, r.patch);
      expect(html, ctx).toEqual(fullHtml(next));
      text = next;
      state = r.state;
    }
    expect(partial).toBeGreaterThan(150);
  });
});
