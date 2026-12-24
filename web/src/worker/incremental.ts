// Partial parsing of large documents (design doc 6.4). Parsing the whole of a large document allocates a token
// stream of hundreds of MB, so:
// - after an edit, only the blocks around the changed text go through markdown-it again (`updateDoc`);
// - a large document that has to be parsed as a whole (when it is opened, or after an edit the partial parse
//   cannot take, such as one touching a footnote) is parsed in slices, each rendered and dropped before the next
//   (`parseInSlices`).
// Pure logic (no worker / DOM APIs) so it can be unit-tested.
import type { MarkdownIt, StateCore, Token } from 'markdown-it';
import type { Heading, RenderedBlock } from '../protocol';
import {
  blockKey,
  hasDanglingMath,
  hashString,
  headingOf,
  lineStarts,
  matchEnds,
  parseDoc,
  type ParsedDoc,
  type Patch,
} from './blocks';

/** What the worker keeps per tab between requests. */
export interface DocState {
  text: string;
  /** Start offset of every line, plus `text.length + 1` (see `lineStarts`). */
  starts: number[];
  keys: Float64Array;
  lines: Int32Array;
  ends: Int32Array;
  headings: Heading[];
  /** Key seed and link references of the whole document (`ParsedDoc`). */
  seed: number;
  references: Record<string, unknown> | undefined;
  /** The last block is the generated footnote list. */
  footnoteTail: boolean;
  /** `ParsedDoc.openEnds`: every edit is parsed in full. */
  fullOnly: boolean;
  /** `ParsedDoc.danglingMath`: edits that touch a `$$` are parsed in full. */
  danglingMath: boolean;
}

export interface UpdateResult {
  state: DocState;
  patch: Patch;
  lineCount: number;
  /** How the text was parsed (for tests and measurements). */
  mode: 'full' | 'slices' | 'partial';
}

export interface UpdateOptions {
  /** Documents shorter than this are always parsed in one go (cheap, and the proven path). */
  minChars?: number;
  /** Approximate size of one slice when a large document is parsed from scratch. */
  sliceChars?: number;
}

const DEFAULT_MIN_CHARS = 20_000;
const DEFAULT_SLICE_CHARS = 256 * 1024;
/** Blocks before and after the edited ones that must parse the same as before; grows on mismatch. */
const MARGINS = [2, 8, 32];
/** Blocks at the end of a slice that are parsed again with the next one (the cut may have changed them). */
const SLICE_OVERLAP = 3;

/** Largest i with a[i] <= v (a is ascending and a[0] <= v). */
function floorIndex(a: ArrayLike<number>, v: number): number {
  let lo = 0;
  let hi = a.length - 1;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (a[mid]! <= v) lo = mid;
    else hi = mid - 1;
  }
  return lo;
}

/** Smallest i < n with a[i] > v, or n. */
function upperIndex(a: ArrayLike<number>, v: number, n: number): number {
  let lo = 0;
  let hi = n;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (a[mid]! > v) hi = mid;
    else lo = mid + 1;
  }
  return lo;
}

/** `text` has one of `patterns` within [from, to). */
function contains(text: string, patterns: string[], from = 0, to = text.length): boolean {
  const part = from === 0 && to === text.length ? text : text.substring(from, to);
  return patterns.some((pat) => part.includes(pat));
}

const CHUNK = 4096;

/** Length of the common prefix of `x` and `y` (compared in chunks first: a large text is mostly unchanged). */
function commonPrefix(x: string, y: string): number {
  const min = Math.min(x.length, y.length);
  let p = 0;
  while (p + CHUNK <= min && x.substring(p, p + CHUNK) === y.substring(p, p + CHUNK)) p += CHUNK;
  while (p < min && x.charCodeAt(p) === y.charCodeAt(p)) p++;
  return p;
}

/** Length of the common suffix of `x` and `y`, at most `max`. */
function commonSuffix(x: string, y: string, max: number): number {
  let s = 0;
  while (
    s + CHUNK <= max &&
    x.substring(x.length - s - CHUNK, x.length - s) === y.substring(y.length - s - CHUNK, y.length - s)
  )
    s += CHUNK;
  while (s < max && x.charCodeAt(x.length - 1 - s) === y.charCodeAt(y.length - 1 - s)) s++;
  return s;
}

/** `lineStarts(text)` from those of `old`, when the two differ only in [p, old.length - s). */
function updateStarts(oldStarts: number[], old: string, text: string, p: number, s: number): number[] {
  const keep = floorIndex(oldStarts, p) + 1; // starts at or before p (their newline lies in the common prefix)
  const starts = oldStarts.slice(0, keep);
  const end = text.length - s;
  for (let i = text.indexOf('\n', p); i !== -1 && i < end; i = text.indexOf('\n', i + 1)) starts.push(i + 1);
  const shift = text.length - old.length;
  const oldEnd = old.length - s;
  for (let k = upperIndex(oldStarts, oldEnd, oldStarts.length); k < oldStarts.length; k++) {
    starts.push(oldStarts[k]! + shift);
  }
  return starts;
}

/** Link reference or footnote definitions (and anything else with `]:`). */
const DEFINITION = [']:'];
/** Footnote references (`[^x]`, inline `^[...]`): their numbering runs through the whole document. */
const FOOTNOTE_REF = ['[^', '^['];

function render(md: MarkdownIt, doc: ParsedDoc, k: number, lineOffset: number): RenderedBlock {
  const b = doc.blocks[k]!;
  const html = md.renderer.render(doc.tokens.slice(b.from, b.to), md.options, doc.env);
  return { html, line: b.line + lineOffset, endLine: b.endLine + lineOffset };
}

function lineDeltaFrom(prev: DocState | null, lineCount: number): number {
  return lineCount - (prev ? prev.starts.length - 1 : 1);
}

function fullUpdate(md: MarkdownIt, prev: DocState | null, text: string, starts: number[]): UpdateResult {
  const doc = parseDoc(md, text);
  const state: DocState = {
    text,
    starts,
    keys: Float64Array.from(doc.blocks, (b) => b.key),
    lines: Int32Array.from(doc.blocks, (b) => b.line),
    ends: Int32Array.from(doc.blocks, (b) => b.endLine),
    headings: doc.headings,
    seed: doc.seed,
    references: doc.references,
    footnoteTail: doc.footnoteTail,
    fullOnly: doc.openEnds,
    danglingMath: doc.danglingMath,
  };
  const lineCount = starts.length - 1;
  const lineDelta = lineDeltaFrom(prev, lineCount);
  const { prefix, suffix } = prev
    ? matchEnds(prev.keys, prev.lines, state.keys, state.lines, lineDelta)
    : { prefix: 0, suffix: 0 };
  const blocks: RenderedBlock[] = [];
  for (let k = prefix; k < state.keys.length - suffix; k++) blocks.push(render(md, doc, k, 0));
  return {
    state,
    patch: { prefix, suffix, lineDelta, blocks },
    lineCount,
    mode: 'full',
  };
}

type CoreRule = (state: StateCore) => void;

interface CoreRules {
  /** Core rules before `inline` (normalize, block, ...), without `strip_references`. */
  block: CoreRule[];
  strip: CoreRule | undefined;
  /** `inline` and the rules after it, without `footnote_tail`. */
  inline: CoreRule[];
  tail: CoreRule | undefined;
  /** Rules after `footnote_tail` (they also process the footnote list it builds). */
  post: CoreRule[];
}

const coreRulesCache = new WeakMap<MarkdownIt, CoreRules | null>();

/** The core chain of `md` split around the block and footnote phases, or null if it has no `inline` rule. */
function coreRules(md: MarkdownIt): CoreRules | null {
  if (coreRulesCache.has(md)) return coreRulesCache.get(md)!;
  const rules = md.core.ruler.__rules__.filter((r) => r.enabled);
  const inline = rules.findIndex((r) => r.name === 'inline');
  const tail = rules.findIndex((r) => r.name === 'footnote_tail');
  const result: CoreRules | null =
    inline < 0 || (tail >= 0 && tail < inline)
      ? null
      : {
          block: rules
            .slice(0, inline)
            .filter((r) => r.name !== 'strip_references')
            .map((r) => r.fn),
          strip: rules.find((r) => r.name === 'strip_references')?.fn,
          inline: rules.slice(inline, tail < 0 ? rules.length : tail).map((r) => r.fn),
          tail: tail < 0 ? undefined : rules[tail]!.fn,
          post: tail < 0 ? [] : rules.slice(tail + 1).map((r) => r.fn),
        };
  coreRulesCache.set(md, result);
  return result;
}

/** A top-level block of a slice: token range in `Slice.view`, lines relative to the slice. */
interface SliceBlock {
  from: number;
  to: number;
  line: number;
  endLine: number;
}

/** One slice after the block phase; only the part before `cut` / `next` is kept. */
interface Slice {
  /** First line of the slice in the document. */
  a: number;
  /** First line of the next slice (the line count for the last one). */
  next: number;
  /** Block tokens (reference definitions stripped). The kept ones are [0, cut). */
  tokens: Token[];
  cut: number;
  /** `tokens` outside footnote definitions (a full parse moves those to the footnote list). */
  view: Token[];
  /** Kept top-level blocks over `view`. */
  blocks: SliceBlock[];
  /** Kept footnote definitions: token ranges in `tokens`. */
  notes: { start: number; end: number; label: string }[];
  /** Kept link reference definitions (labels, in document order) and the block-phase env that holds them. */
  refLabels: string[];
  env: Record<string, unknown>;
}

/**
 * Runs the block phase of `md` slice by slice and hands each slice to `visit`. Each slice is cut at a line
 * boundary; its last few blocks are parsed again at the start of the next slice, since the cut may have ended them
 * early. A slice with an unclosed construct is doubled until it closes. The cuts depend only on the text, so two
 * walks over the same text see the same slices. Returns false when the document needs a parse in one go.
 */
function forEachSlice(
  md: MarkdownIt,
  rules: CoreRules,
  text: string,
  starts: number[],
  sliceChars: number,
  visit: (slice: Slice) => void,
): boolean {
  const lineCount = starts.length - 1;
  let a = 0;
  let size = sliceChars;
  for (;;) {
    const c = Math.max(a + 1, floorIndex(starts, starts[a]! + size));
    const last = c >= lineCount;
    const src = last ? text.slice(starts[a]) : text.slice(starts[a], starts[c]);
    const env: Record<string, unknown> = a > 0 ? { noFrontMatter: true } : {};
    const state = new md.core.State(src, md, env);
    for (const fn of rules.block) fn(state);
    const refs: { label: string; line: number }[] = [];
    /** Lines right after a link reference definition. */
    const afterRef = new Set<number>();
    for (const t of state.tokens) {
      if (t.type !== 'reference_definition' || !t.map) continue;
      refs.push({ label: (t.meta as { label: string }).label, line: t.map[0] });
      afterRef.add(t.map[1]);
    }
    if (refs.length && !rules.strip) return false;
    rules.strip?.(state);
    const tokens = state.tokens;

    // Footnote definitions are cut out of the block list, as `footnote_tail` does in a full parse.
    const view: Token[] = [];
    const viewIndex: number[] = [];
    const notes: Slice['notes'] = [];
    for (let i = 0; i < tokens.length; i++) {
      if (tokens[i]!.type === 'footnote_reference_close') return false;
      if (tokens[i]!.type !== 'footnote_reference_open') {
        view.push(tokens[i]!);
        viewIndex.push(i);
        continue;
      }
      let j = i + 1;
      while (j < tokens.length && tokens[j]!.type !== 'footnote_reference_close') {
        // A definition inside a definition: `footnote_tail` would mangle it, so leave it to the full parse.
        if (tokens[j]!.type === 'footnote_reference_open') return false;
        j++;
      }
      if (j === tokens.length) return false;
      notes.push({ start: i, end: j + 1, label: (tokens[i]!.meta as { label: string }).label });
      i = j;
    }

    const local = lineStarts(src);
    const localLines = local.length - 1;
    const blocks: SliceBlock[] = [];
    let open = false;
    for (let i = 0; i < view.length;) {
      const t = view[i]!;
      let j = i + 1;
      if (t.nesting === 1) {
        let depth = 1;
        while (j < view.length && depth > 0) depth += view[j++]!.nesting;
      }
      if (!t.map) open = true;
      const line = Math.min(t.map ? t.map[0] : 0, localLines);
      const endLine = Math.min(Math.max(t.map ? t.map[1] : line, line), localLines);
      blocks.push({ from: i, to: j, line, endLine });
      i = j;
    }
    if (a === 0 && tokens[0]?.type !== 'front_matter') {
      const nl = src.indexOf('\n');
      if ((nl < 0 ? src : src.slice(0, nl)).trim() === '---') open = true;
    }
    open ||= hasDanglingMath(src, local, tokens);
    if (last && open) return false;
    let take = last ? blocks.length : blocks.length - SLICE_OVERLAP;
    // A line right after a definition parses differently without it (`blockKey`): the next slice must not start there.
    while (!last && take > 0 && afterRef.has(blocks[take]!.line)) take--;
    const next = last ? lineCount : take > 0 ? blocks[take]!.line + a : a;
    if (!last && (open || next <= a)) {
      size *= 2;
      continue;
    }
    const cut = last ? tokens.length : viewIndex[blocks[take]!.from]!;
    blocks.length = take;
    visit({
      a,
      next,
      tokens,
      cut,
      view,
      blocks,
      notes: notes.filter((n) => n.start < cut),
      refLabels: refs.filter((r) => r.line + a < next).map((r) => r.label),
      env,
    });
    if (last) return true;
    a = next;
    size = sliceChars;
  }
}

interface FootnoteEnv {
  refs: Record<string, number>;
  list?: { label?: string }[];
}

/**
 * Parses a large document slice by slice and renders every block, with the same result as a full parse. Link
 * reference and footnote definitions apply to the whole document, so a document with any (`]:`) is walked twice:
 * the first walk runs only the block phase and collects them, the second parses the inline content of each slice
 * with them (footnotes are numbered in document order across slices) and builds the footnote list at the end.
 * Returns null when the document needs a parse in one go.
 */
export function parseInSlices(
  md: MarkdownIt,
  text: string,
  starts: number[],
  sliceChars: number,
): { state: DocState; blocks: RenderedBlock[] } | null {
  if (!contains(text, DEFINITION) && !contains(text, FOOTNOTE_REF))
    return parsePlainSlices(md, text, starts, sliceChars);
  const rules = coreRules(md);
  if (!rules) return null;
  const references: Record<string, unknown> = {};
  const footnotes: FootnoteEnv = { refs: {} };
  if (contains(text, DEFINITION)) {
    const collected = forEachSlice(md, rules, text, starts, sliceChars, (s) => {
      const found = s.env.references as Record<string, unknown> | undefined;
      // The first definition of a label wins (markdown-it); a slice's env holds its first one.
      for (const label of s.refLabels) if (references[label] === undefined) references[label] = found![label];
      for (const n of s.notes) footnotes.refs[`:${n.label}`] = -1;
    });
    if (!collected) return null;
  }

  // As in a full parse, only what the document defines: an empty `references` would make markdown-it try every
  // `[` as a reference link (an undefined one ends that early), and `^[` creates `footnotes` when it needs it.
  const env: Record<string, unknown> = {};
  if (Object.keys(references).length) env.references = references;
  if (Object.keys(footnotes.refs).length) env.footnotes = footnotes;
  const lines: number[] = [];
  const ends: number[] = [];
  const types: string[] = [];
  const headings: Heading[] = [];
  const blocks: RenderedBlock[] = [];
  const noteTokens: Token[] = [];
  const parsed = forEachSlice(md, rules, text, starts, sliceChars, (s) => {
    const state = new md.core.State('', md, env);
    state.tokens = s.tokens.slice(0, s.cut);
    // Everything but `footnote_tail`; the footnote definitions get the later rules here, in place.
    for (const fn of rules.inline) fn(state);
    for (const fn of rules.post) fn(state);
    for (const n of s.notes) for (let k = n.start; k < n.end; k++) noteTokens.push(s.tokens[k]!);
    for (const b of s.blocks) {
      const tokens = s.view.slice(b.from, b.to);
      lines.push(b.line + s.a);
      ends.push(b.endLine + s.a);
      types.push(tokens[0]!.type);
      blocks.push({ html: md.renderer.render(tokens, md.options, env), line: b.line + s.a, endLine: b.endLine + s.a });
      if (tokens[0]!.type === 'heading_open') {
        headings.push(headingOf(tokens[0]!, tokens[1], b.line + s.a));
      }
    }
  });
  if (!parsed) return null;

  // Same seed as `parseDoc`: link references and footnote labels in document order.
  const list = (env.footnotes as FootnoteEnv | undefined)?.list;
  let shared = Object.keys(references).length ? JSON.stringify(references) : '';
  if (list?.length) shared += '\u0000' + list.map((n) => n.label ?? '').join('\u0000');
  const seed = shared ? hashString(shared) >>> 0 : 0;
  const keys = lines.map((line, k) =>
    blockKey(text.slice(starts[line], Math.min(starts[ends[k]!]!, text.length)), types[k]!, seed),
  );

  let footnoteTail = false;
  if (list?.length && rules.tail) {
    // The footnote list, built from the definitions of every slice (their content went through the inline rules
    // with their slice). The rules after `footnote_tail` still have to see the inline footnotes (`^[...]`).
    const state = new md.core.State('', md, env);
    state.tokens = noteTokens;
    const seen = new Set(noteTokens);
    rules.tail(state);
    const post = new md.core.State('', md, env);
    post.tokens = state.tokens.filter((t) => t.type === 'inline' && !seen.has(t));
    for (const fn of rules.post) fn(post);
    const html = md.renderer.render(state.tokens, md.options, env);
    const end = ends.length ? ends[ends.length - 1]! : 0;
    lines.push(end);
    ends.push(end);
    keys.push(blockKey('\u0001' + html, state.tokens[0]!.type, seed));
    blocks.push({ html, line: end, endLine: end });
    footnoteTail = true;
  }

  const state: DocState = {
    text,
    starts,
    keys: Float64Array.from(keys),
    lines: Int32Array.from(lines),
    ends: Int32Array.from(ends),
    headings,
    seed,
    references: Object.keys(references).length ? references : undefined,
    footnoteTail,
    fullOnly: false,
    danglingMath: false,
  };
  return { state, blocks };
}

/**
 * `parseInSlices` for a document without definitions or footnote references: each slice is parsed on its own with
 * `parseDoc` (no shared env, no second walk), and the keys come from the slice text.
 */
function parsePlainSlices(
  md: MarkdownIt,
  text: string,
  starts: number[],
  sliceChars: number,
): { state: DocState; blocks: RenderedBlock[] } | null {
  const lineCount = starts.length - 1;
  const keys: number[] = [];
  const lines: number[] = [];
  const ends: number[] = [];
  const headings: Heading[] = [];
  const blocks: RenderedBlock[] = [];
  let a = 0;
  let size = sliceChars;
  for (;;) {
    const c = Math.max(a + 1, floorIndex(starts, starts[a]! + size));
    const last = c >= lineCount;
    const slice = last ? text.slice(starts[a]) : text.slice(starts[a], starts[c]);
    const doc = parseDoc(md, slice, { noFrontMatter: a > 0 });
    if (doc.seed !== 0 || doc.footnoteTail) return null;
    const open = doc.openEnds || doc.danglingMath;
    if (last && open) return null;
    const take = last ? doc.blocks.length : doc.blocks.length - SLICE_OVERLAP;
    const next = last ? lineCount : take > 0 ? doc.blocks[take]!.line + a : a;
    if (!last && (open || next <= a)) {
      size *= 2;
      continue;
    }
    for (let k = 0; k < take; k++) {
      const b = doc.blocks[k]!;
      keys.push(b.key);
      lines.push(b.line + a);
      ends.push(b.endLine + a);
      blocks.push(render(md, doc, k, a));
    }
    for (const h of doc.headings) if (h.line + a < next) headings.push({ ...h, line: h.line + a });
    if (last) break;
    a = next;
    size = sliceChars;
  }
  const state: DocState = {
    text,
    starts,
    keys: Float64Array.from(keys),
    lines: Int32Array.from(lines),
    ends: Int32Array.from(ends),
    headings,
    seed: 0,
    references: undefined,
    footnoteTail: false,
    fullOnly: false,
    danglingMath: false,
  };
  return { state, blocks };
}

/**
 * Parses the whole of `text` and returns the patch against `prev`: in slices when the text is large enough (so an
 * edit that the partial parse cannot take, such as one touching a footnote, does not hold the token stream of the
 * whole document either), else in one go.
 */
function wholeUpdate(
  md: MarkdownIt,
  prev: DocState | null,
  text: string,
  starts: number[],
  sliceChars: number,
): UpdateResult {
  if (text.length >= sliceChars * 2) {
    const sliced = parseInSlices(md, text, starts, sliceChars);
    if (sliced) {
      const lineCount = starts.length - 1;
      const lineDelta = lineDeltaFrom(prev, lineCount);
      const { prefix, suffix } = prev
        ? matchEnds(prev.keys, prev.lines, sliced.state.keys, sliced.state.lines, lineDelta)
        : { prefix: 0, suffix: 0 };
      return {
        state: sliced.state,
        patch: {
          prefix,
          suffix,
          lineDelta,
          blocks: sliced.blocks.slice(prefix, sliced.blocks.length - suffix),
        },
        lineCount,
        mode: 'slices',
      };
    }
  }
  return fullUpdate(md, prev, text, starts);
}

/**
 * Parses `text` (the new content of a tab whose previous state is `prev`) and returns the block patch against
 * `prev`. Equivalent to a full `parseDoc` + `diffBlocks`, but large documents are not parsed in one go.
 */
export function updateDoc(
  md: MarkdownIt,
  prev: DocState | null,
  text: string,
  options: UpdateOptions = {},
): UpdateResult {
  const minChars = options.minChars ?? DEFAULT_MIN_CHARS;
  const sliceChars = options.sliceChars ?? DEFAULT_SLICE_CHARS;
  if (text.length < minChars) return fullUpdate(md, prev, text, lineStarts(text));
  if (!prev || prev.keys.length === 0) return wholeUpdate(md, prev, text, lineStarts(text), sliceChars);
  if (prev.fullOnly) return wholeUpdate(md, prev, text, lineStarts(text), sliceChars);
  const old = prev.text;
  // Changed region: [p, old.length - s) in the old text, [p, text.length - s) in the new one.
  const p = commonPrefix(old, text);
  const s = commonSuffix(old, text, Math.min(old.length, text.length) - p);
  const starts = updateStarts(prev.starts, old, text, p, s);
  return partialUpdate(md, prev, text, starts, p, s) ?? wholeUpdate(md, prev, text, starts, sliceChars);
}

/**
 * Headings after a partial update. Those of kept blocks come from the previous state (the window parse lacks the
 * footnotes, which appear in heading text), those of replaced blocks from the window parse (`windowHeadings`, lines
 * counted from `a`). A kept heading takes the new line of its block (a heading is the start of a top-level block).
 */
function mergeHeadings(
  prev: DocState,
  windowHeadings: readonly Heading[],
  a: number,
  next: { lines: Int32Array; ends: Int32Array },
  prefix: number,
  suffix: number,
): Heading[] {
  const n = prev.lines.length;
  const count = next.lines.length;
  const keptBefore = prefix < n ? prev.lines[prefix]! : Infinity;
  const keptAfter = suffix > 0 ? prev.lines[n - suffix]! : Infinity;
  const newFrom = prefix < count - suffix ? next.lines[prefix]! : Infinity;
  const newTo = prefix < count - suffix ? next.ends[count - suffix - 1]! : -Infinity;
  const headings: Heading[] = [];
  for (const h of prev.headings) {
    if (h.line < keptBefore)
      headings.push({ ...h, line: next.lines[floorIndex(prev.lines.subarray(0, prefix), h.line)]! });
  }
  for (const h of windowHeadings) {
    if (h.line + a >= newFrom && h.line + a < newTo) headings.push({ ...h, line: h.line + a });
  }
  for (const h of prev.headings) {
    if (h.line < keptAfter) continue;
    const i = n - suffix + floorIndex(prev.lines.subarray(n - suffix), h.line);
    headings.push({ ...h, line: next.lines[i - n + count]! });
  }
  return headings;
}

function partialUpdate(
  md: MarkdownIt,
  prev: DocState,
  text: string,
  starts: number[],
  p: number,
  s: number,
): UpdateResult | null {
  const old = prev.text;
  const lineCount = starts.length - 1;
  const oldLineCount = prev.starts.length - 1;
  const lineDelta = lineCount - oldLineCount;
  const n = prev.keys.length;
  if (p === old.length && p === text.length) {
    return {
      state: { ...prev, text, starts },
      patch: { prefix: n, suffix: 0, lineDelta: 0, blocks: [] },
      lineCount,
      mode: 'partial',
    };
  }
  const oldStartLine = floorIndex(prev.starts, p);
  const oldEndLine = floorIndex(prev.starts, old.length - s);
  // Blocks with a source range; the generated footnote list (if any) stays last.
  const real = prev.footnoteTail ? n - 1 : n;
  // First block that ends after the start of the change, and first block that starts after its end.
  const firstTouched = upperIndex(prev.ends, oldStartLine, real);
  const after = upperIndex(prev.lines, oldEndLine, real);
  // Adding or removing a footnote reference renumbers the others (adding one is caught in the rendered blocks).
  const oldChangeEnd = Math.min(prev.starts[oldEndLine + 1]!, old.length);
  if (contains(old, FOOTNOTE_REF, prev.starts[oldStartLine]!, oldChangeEnd)) return null;
  if (prev.danglingMath) {
    // A `$$` without a closing line: any line ending in `$$` below it would close it.
    const newEndLine = floorIndex(starts, text.length - s);
    const newChangeEnd = Math.min(starts[newEndLine + 1]!, text.length);
    if (contains(old, ['$$'], prev.starts[oldStartLine]!, oldChangeEnd)) return null;
    if (contains(text, ['$$'], starts[oldStartLine]!, newChangeEnd)) return null;
  }

  for (const margin of MARGINS) {
    // Re-parse from a few blocks before the change (an edit can join a block to the ones before it: a setext
    // underline, a definition list item) up to a few unchanged blocks after it (an opened code fence swallows
    // everything below). The first and last re-parsed blocks must come out as before, or the window grows.
    const ws = Math.max(0, firstTouched - margin);
    const a = ws === 0 ? 0 : prev.lines[ws]!;
    const ve = Math.min(real, after + margin);
    const b = ve < real ? prev.lines[ve]! + lineDelta : lineCount;
    const oldB = ve < real ? prev.lines[ve]! : oldLineCount;
    const from = starts[a]!;
    const to = b >= lineCount ? text.length : starts[b]!;
    const oldTo = oldB >= oldLineCount ? old.length : prev.starts[oldB]!;
    // A definition in the window may be what the edit changes (its title can sit on the next line, a paragraph
    // above can swallow it); other blocks would then render differently.
    if (contains(text, DEFINITION, from, to) || contains(old, DEFINITION, from, oldTo)) return null;
    const doc = parseDoc(md, text.slice(from, to), {
      noFrontMatter: a > 0,
      references: prev.references,
      seed: prev.seed,
    });
    if (doc.openEnds || doc.danglingMath || doc.footnoteTail) return null;
    const wn = doc.blocks.length;
    const head = ws > 0 ? 1 : 0;
    const check = ve - after;
    let synced = wn >= check + head;
    if (synced && head) {
      const nb = doc.blocks[0]!;
      synced = nb.key === prev.keys[ws] && nb.endLine + a === prev.ends[ws];
    }
    for (let k = 0; synced && k < check; k++) {
      const nb = doc.blocks[wn - check + k]!;
      const o = after + k;
      synced =
        nb.key === prev.keys[o] &&
        nb.line + a === prev.lines[o]! + lineDelta &&
        nb.endLine + a === prev.ends[o]! + lineDelta;
    }
    if (!synced) continue;

    const count = ws + wn + (n - ve);
    const keys = new Float64Array(count);
    const lines = new Int32Array(count);
    const ends = new Int32Array(count);
    keys.set(prev.keys.subarray(0, ws));
    lines.set(prev.lines.subarray(0, ws));
    ends.set(prev.ends.subarray(0, ws));
    for (let k = 0; k < wn; k++) {
      const nb = doc.blocks[k]!;
      keys[ws + k] = nb.key;
      lines[ws + k] = nb.line + a;
      ends[ws + k] = nb.endLine + a;
    }
    keys.set(prev.keys.subarray(ve), ws + wn);
    for (let k = ve; k < n; k++) {
      lines[ws + wn + k - ve] = prev.lines[k]! + lineDelta;
      ends[ws + wn + k - ve] = prev.ends[k]! + lineDelta;
    }
    if (prev.footnoteTail) {
      // The footnote list sits at the end of the last real block.
      const end = count > 1 ? ends[count - 2]! : 0;
      lines[count - 1] = end;
      ends[count - 1] = end;
    }

    const { prefix, suffix } = matchEnds(prev.keys, prev.lines, keys, lines, lineDelta);
    // Everything outside the window is unchanged, so the replaced range lies inside it.
    if (prefix < ws || count - suffix > ws + wn) return null;
    const blocks: RenderedBlock[] = [];
    for (let k = prefix; k < count - suffix; k++) {
      // The window parse numbers footnotes from scratch: a block that refers to one needs the full parse.
      const end = ends[k]! + 1 < starts.length ? starts[ends[k]!]! : text.length;
      if (contains(text, FOOTNOTE_REF, starts[lines[k]!]!, end)) return null;
      blocks.push(render(md, doc, k - ws, a));
    }

    const headings = mergeHeadings(prev, doc.headings, a, { lines, ends }, prefix, suffix);
    return {
      state: { ...prev, text, starts, keys, lines, ends, headings },
      patch: { prefix, suffix, lineDelta, blocks },
      lineCount,
      mode: 'partial',
    };
  }
  return null;
}
