// Splits a Markdown document into top-level blocks and computes block-level patches.
// Pure logic (no worker / DOM APIs) so it can be unit-tested.
import type { MarkdownIt, Token } from 'markdown-it';
import type { Heading, RenderedBlock } from '../protocol';
import { slugify } from '../slug';

export interface ParsedBlock {
  /** `blockKey` of the block source (or of its output, for a generated block). */
  key: number;
  line: number;
  endLine: number;
  /** Token range [from, to) in the token stream. */
  from: number;
  to: number;
}

export interface ParsedDoc {
  tokens: Token[];
  env: Record<string, unknown>;
  blocks: ParsedBlock[];
  headings: Heading[];
  /** Seed mixed into every key: link reference definitions and footnote numbering (0 when there are none). */
  seed: number;
  /** Link reference definitions (`env.references`), if any. */
  references: Record<string, unknown> | undefined;
  /** The last block is the generated footnote list (no source range). */
  footnoteTail: boolean;
  /**
   * The text starts with an unclosed `---` (a later `---` line makes it front matter), or has a generated block
   * other than the footnote list. Such documents are always parsed in full (incremental.ts).
   */
  openEnds: boolean;
  /**
   * A `$$` line found no closing `$$`: the math rule looks for one up to the end of the document, so a later line
   * ending in `$$` turns everything in between into one block.
   */
  danglingMath: boolean;
}

export interface ParseOptions {
  /** Do not treat a leading `---` block as front matter (the text is a slice that does not start the document). */
  noFrontMatter?: boolean;
  /** Link reference definitions of the rest of the document (for a slice that defines none itself). */
  references?: Record<string, unknown>;
  /** Key seed of the whole document (for a slice), instead of the one computed from this text. */
  seed?: number;
}

export interface Patch {
  prefix: number;
  suffix: number;
  lineDelta: number;
  blocks: RenderedBlock[];
}

/** 53-bit string hash (cyrb53). */
export function hashString(s: string, seed = 0): number {
  let h1 = 0xdeadbeef ^ seed;
  let h2 = 0x41c6ce57 ^ seed;
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    h1 = Math.imul(h1 ^ c, 2654435761);
    h2 = Math.imul(h2 ^ c, 1597334677);
  }
  h1 = Math.imul(h1 ^ (h1 >>> 16), 2246822507) ^ Math.imul(h2 ^ (h2 >>> 13), 3266489909);
  h2 = Math.imul(h2 ^ (h2 >>> 16), 2246822507) ^ Math.imul(h1 ^ (h1 >>> 13), 3266489909);
  return 4294967296 * (2097151 & h2) + (h1 >>> 0);
}

/**
 * Key of a top-level block. The same source can be a different block depending on the line above it: right after a
 * link reference definition, `2. two` or an indented line is a paragraph (markdown-it 15.2+), so the type is part
 * of the key.
 */
export function blockKey(src: string, type: string, seed: number): number {
  return hashString(src + '\u0000' + type, seed);
}

export function lineStarts(text: string): number[] {
  const starts = [0];
  for (let i = text.indexOf('\n'); i !== -1; i = text.indexOf('\n', i + 1)) starts.push(i + 1);
  starts.push(text.length + 1);
  return starts;
}

export function inlineText(token: Token | undefined): string {
  if (!token) return '';
  if (!token.children) return token.content;
  let s = '';
  for (const c of token.children) {
    if (c.type === 'text' || c.type === 'code_inline' || c.type === 'math_inline' || c.type === 'emoji') s += c.content;
    else if (c.type === 'softbreak' || c.type === 'hardbreak') s += ' ';
    else if (c.type === 'image') s += c.content;
  }
  return s.trim();
}

/**
 * Anchor id of a heading from its inline token: text and code, with emoji as their shortcode (as GitHub does,
 * `## :tada: Release` -> `tada-release`).
 */
export function headingSlug(inline: Token | undefined): string {
  let s = '';
  for (const c of inline?.children ?? []) {
    if (c.type === 'text' || c.type === 'code_inline') s += c.content;
    else if (c.type === 'emoji') s += `:${c.markup}:`;
  }
  return slugify(s);
}

/** Outline entry of a heading block (`open` is its `heading_open` token). */
export function headingOf(open: Token, inline: Token | undefined, line: number): Heading {
  const heading: Heading = { level: Number(open.tag.slice(1)), text: inlineText(inline), line };
  const id = headingSlug(inline);
  if (id !== slugify(heading.text)) heading.id = id;
  return heading;
}

export function parseDoc(md: MarkdownIt, text: string, options: ParseOptions = {}): ParsedDoc {
  const env: Record<string, unknown> = {};
  if (options.noFrontMatter) env.noFrontMatter = true;
  if (options.references) env.references = { ...options.references };
  const tokens = md.parse(text, env);
  const starts = lineStarts(text);
  const lineCount = starts.length - 1;
  // Link reference definitions and footnote numbering change the HTML of other blocks, so they are part of every key.
  const refs = env.references as Record<string, unknown> | undefined;
  const notes = env.footnotes as { list?: { label?: string }[] } | undefined;
  let shared = refs && Object.keys(refs).length ? JSON.stringify(refs) : '';
  if (notes?.list?.length) shared += '\u0000' + notes.list.map((n) => n.label ?? '').join('\u0000');
  const seed = options.seed ?? (shared ? hashString(shared) >>> 0 : 0);

  const blocks: ParsedBlock[] = [];
  const headings: Heading[] = [];
  let openEnds = false;
  let footnoteTail = false;
  let i = 0;
  let prevEnd = 0;
  while (i < tokens.length) {
    const open = tokens[i]!;
    let j = i + 1;
    if (open.nesting === 1) {
      let depth = 1;
      while (j < tokens.length && depth > 0) depth += tokens[j++]!.nesting;
    }
    const line = Math.min(open.map ? open.map[0] : prevEnd, lineCount);
    const endLine = Math.min(Math.max(open.map ? open.map[1] : line, line), lineCount);
    // Generated blocks without a source range (the footnote list) are keyed by their output.
    if (!open.map) {
      if (open.type === 'footnote_block_open' && j === tokens.length) footnoteTail = true;
      else openEnds = true;
    }
    const src = open.map
      ? text.slice(starts[line], Math.min(starts[endLine]!, text.length))
      : '\u0001' + md.renderer.render(tokens.slice(i, j), md.options, env);
    blocks.push({ key: blockKey(src, open.type, seed), line, endLine, from: i, to: j });
    if (open.type === 'heading_open') {
      headings.push(headingOf(open, tokens[i + 1], line));
    }
    prevEnd = endLine;
    i = j;
  }
  if (!options.noFrontMatter && tokens[0]?.type !== 'front_matter') {
    const nl = text.indexOf('\n');
    if ((nl < 0 ? text : text.slice(0, nl)).trim() === '---') openEnds = true;
  }
  const danglingMath = hasDanglingMath(text, starts, tokens);
  const references = refs && Object.keys(refs).length ? refs : undefined;
  return { tokens, env, blocks, headings, seed, references, footnoteTail, openEnds, danglingMath };
}

const MATH_OPEN = /^[ \t>]*\$\$/gm;
const COVERING = new Set(['math_block', 'fence', 'code_block', 'html_block']);

/** A line starting with `$$` outside math, code and HTML blocks (see `ParsedDoc.danglingMath`). */
export function hasDanglingMath(text: string, starts: number[], tokens: Token[]): boolean {
  MATH_OPEN.lastIndex = 0;
  if (!MATH_OPEN.test(text)) return false;
  // Lines inside math blocks, code and HTML blocks (at any depth).
  const covered: [number, number][] = [];
  for (const t of tokens) if (t.map && COVERING.has(t.type)) covered.push([t.map[0], t.map[1]]);
  covered.sort((x, y) => x[0] - y[0]);
  MATH_OPEN.lastIndex = 0;
  let c = 0;
  let line = 0;
  for (let m = MATH_OPEN.exec(text); m; m = MATH_OPEN.exec(text)) {
    while (starts[line + 1]! <= m.index) line++;
    while (c < covered.length && covered[c]![1] <= line) c++;
    let inside = false;
    for (let k = c; k < covered.length && covered[k]![0] <= line; k++) {
      if (line < covered[k]![1]) {
        inside = true;
        break;
      }
    }
    if (!inside) return true;
  }
  return false;
}

/**
 * Blocks kept by a patch: the longest prefix whose blocks have the same key and start line (the preview keeps their
 * lines as they are), and the longest suffix whose blocks have the same key and moved by exactly `lineDelta` lines
 * (the preview shifts them). A key does not include the position, so comparing keys alone would keep a block whose
 * line changed (a blank line added or removed above it) with its old line in the preview.
 */
export function matchEnds(
  prevKeys: ArrayLike<number>,
  prevLines: ArrayLike<number>,
  nextKeys: ArrayLike<number>,
  nextLines: ArrayLike<number>,
  lineDelta: number,
): { prefix: number; suffix: number } {
  const max = Math.min(prevKeys.length, nextKeys.length);
  let prefix = 0;
  while (prefix < max && prevKeys[prefix] === nextKeys[prefix] && prevLines[prefix] === nextLines[prefix]) prefix++;
  let suffix = 0;
  while (suffix < max - prefix) {
    const p = prevKeys.length - 1 - suffix;
    const n = nextKeys.length - 1 - suffix;
    if (prevKeys[p] !== nextKeys[n] || prevLines[p]! + lineDelta !== nextLines[n]) break;
    suffix++;
  }
  return { prefix, suffix };
}

/**
 * Computes the patch that turns the block list `prev` (null: empty) into `doc.blocks`, rendering only replaced
 * blocks. The incremental path (`updateDoc`) uses `matchEnds` the same way.
 */
export function diffBlocks(
  md: MarkdownIt,
  doc: ParsedDoc,
  prev: { keys: ArrayLike<number>; lines: ArrayLike<number> } | null,
  prevLineCount: number,
  lineCount: number,
): Patch {
  const next = doc.blocks;
  const lineDelta = lineCount - prevLineCount;
  const { prefix, suffix } = prev
    ? matchEnds(
        prev.keys,
        prev.lines,
        next.map((b) => b.key),
        next.map((b) => b.line),
        lineDelta,
      )
    : { prefix: 0, suffix: 0 };

  const blocks: RenderedBlock[] = [];
  for (let k = prefix; k < next.length - suffix; k++) {
    const b = next[k]!;
    const html = md.renderer.render(doc.tokens.slice(b.from, b.to), md.options, doc.env);
    blocks.push({ html, line: b.line, endLine: b.endLine });
  }
  return { prefix, suffix, lineDelta, blocks };
}

const ATX = /^ {0,3}(#{1,6})(?:[ \t]+(.*?))?(?:[ \t]+#+)?[ \t]*$/;
const FENCE = /^ {0,3}(`{3,}|~{3,})/;
const SETEXT = /^ {0,3}(=+|-+)[ \t]*$/;
/** Lines that cannot be the text of a setext heading (list items, quotes, tables, HTML, ...). */
const NOT_PARAGRAPH = /^(?: {4}| {0,3}(?:[-+*>|<]|\d+[.)]|#|`{3}|~{3}|\$\$)|[ \t]*$)/;

/**
 * Top-level headings found by a line scan, without markdown-it (used when the document is too large to render).
 * Close to `parseDoc` for ordinary documents: ATX and setext headings outside fenced code and front matter. Inline
 * markup in the heading text is kept as written. No `id`: the preview (and so any [TOC]) is not shown.
 */
export function scanHeadings(text: string): Heading[] {
  const headings: Heading[] = [];
  const lines = text.split('\n');
  let fence = '';
  let prev = ''; // previous line if it can be setext heading text, else ''
  let line = 0;
  // Front matter (same rule as plugins/frontmatter.ts): skipped up to and including its closing line.
  if (lines[0]!.trim() === '---') {
    const close = lines.findIndex((s, i) => i > 0 && (s.trimEnd() === '---' || s.trimEnd() === '...'));
    if (close > 0) line = close + 1;
  }
  for (; line < lines.length; line++) {
    const s = lines[line]!.replace(/\r$/, '');
    const f = FENCE.exec(s);
    if (fence) {
      if (f && f[1]![0] === fence[0] && f[1]!.length >= fence.length && s.trim() === f[1]) fence = '';
      prev = '';
    } else if (f) {
      fence = f[1]!;
      prev = '';
    } else {
      const atx = ATX.exec(s);
      const setext = prev ? SETEXT.exec(s) : null;
      if (atx) {
        headings.push({ level: atx[1]!.length, text: (atx[2] ?? '').trim(), line });
        prev = '';
      } else if (setext) {
        headings.push({ level: setext[1]![0] === '=' ? 1 : 2, text: prev.trim(), line: line - 1 });
        prev = '';
      } else {
        prev = NOT_PARAGRAPH.test(s) ? '' : s;
      }
    }
  }
  return headings;
}

export function countLines(text: string): number {
  let n = 1;
  for (let i = text.indexOf('\n'); i !== -1; i = text.indexOf('\n', i + 1)) n++;
  return n;
}
