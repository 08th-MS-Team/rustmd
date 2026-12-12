// GFM table editing: Tab / Shift+Tab move between cells and align the columns of the whole table (design doc 6.10).
// Pure functions from an EditorState to a transaction, so they can be unit-tested without a view.
import { ensureSyntaxTree, syntaxTree } from '@codemirror/language';
import type { SyntaxNode } from '@lezer/common';
import { type ChangeSpec, EditorSelection, type EditorState, type TransactionSpec } from '@codemirror/state';
import type { Command, EditorView } from '@codemirror/view';

type Align = 'none' | 'left' | 'center' | 'right';

interface Table {
  /** 1-based line numbers of the header row and the last row. */
  first: number;
  last: number;
  /** Leading whitespace of the header row, given to every row. */
  indent: string;
}

/** Cells of the line (indent and the outer pipes removed, split at unescaped `|`), with offsets into `text`. */
interface Cell {
  text: string;
  /** Offsets of the trimmed content in the line text. */
  from: number;
  to: number;
}

const DELIMITER_CELL = /^:?-+:?$/;
/** Lines in these nodes are never table rows. */
const NOT_TABLE = new Set(['FencedCode', 'CodeBlock', 'HTMLBlock', 'CommentBlock', 'Blockquote']);
/** Pipes are searched at most this many lines away from the cursor, so a huge pipe-filled block stays cheap. */
const SCAN_LIMIT = 20000;

function isEscaped(text: string, at: number): boolean {
  let n = 0;
  while (at - 1 - n >= 0 && text[at - 1 - n] === '\\') n++;
  return n % 2 === 1;
}

/** Splits a row into cells. Returns null when the line has no unescaped pipe (not a row). */
export function splitRow(text: string): Cell[] | null {
  const pipes: number[] = [];
  for (let i = 0; i < text.length; i++) if (text[i] === '|' && !isEscaped(text, i)) pipes.push(i);
  if (pipes.length === 0) return null;
  let start = 0;
  while (start < text.length && (text[start] === ' ' || text[start] === '\t')) start++;
  let end = text.length;
  while (end > start && (text[end - 1] === ' ' || text[end - 1] === '\t')) end--;
  // Outer pipes are optional.
  const begin = text[start] === '|' ? start + 1 : start;
  const stop = end - 1 >= begin && text[end - 1] === '|' && !isEscaped(text, end - 1) ? end - 1 : end;
  const edges = [begin - 1, ...pipes.filter((p) => p >= begin && p < stop), stop];
  const cells: Cell[] = [];
  for (let i = 0; i + 1 < edges.length; i++) {
    let from = edges[i]! + 1;
    let to = edges[i + 1]!;
    while (from < to && (text[from] === ' ' || text[from] === '\t')) from++;
    while (to > from && (text[to - 1] === ' ' || text[to - 1] === '\t')) to--;
    cells.push({ text: text.slice(from, to), from, to });
  }
  return cells;
}

function delimiterAligns(text: string): Align[] | null {
  if (!text.includes('|')) return null; // `---` alone is a thematic break or a setext underline
  const cells = splitRow(text);
  if (!cells || cells.some((c) => !DELIMITER_CELL.test(c.text))) return null;
  return cells.map(({ text: t }) => {
    const l = t.startsWith(':');
    const r = t.endsWith(':');
    return l && r ? 'center' : r ? 'right' : l ? 'left' : 'none';
  });
}

function isRowLine(text: string): boolean {
  return /\S/.test(text) && splitRow(text) !== null;
}

function inExcludedBlock(state: EditorState, pos: number): boolean {
  // The tree around the cursor is normally parsed already; parse a little more if it is not (tests, a jump).
  const tree = ensureSyntaxTree(state, pos, 20) ?? syntaxTree(state);
  for (let node: SyntaxNode | null = tree.resolveInner(pos, 1); node; node = node.parent) {
    if (NOT_TABLE.has(node.name)) return true;
  }
  return false;
}

/** Finds the GFM table that contains line `lineNo` (1-based), or null. */
export function findTable(state: EditorState, lineNo: number): Table | null {
  const doc = state.doc;
  if (!isRowLine(doc.line(lineNo).text)) return null;
  let top = lineNo;
  while (top > 1 && lineNo - top < SCAN_LIMIT && isRowLine(doc.line(top - 1).text)) top--;
  let bottom = lineNo;
  while (bottom < doc.lines && bottom - lineNo < SCAN_LIMIT && isRowLine(doc.line(bottom + 1).text)) bottom++;
  // The header is the line just above the first delimiter row whose cell count matches it.
  for (let n = top + 1; n <= bottom; n++) {
    const aligns = delimiterAligns(doc.line(n).text);
    if (!aligns) continue;
    const header = doc.line(n - 1);
    if (splitRow(header.text)!.length !== aligns.length) continue;
    if (lineNo < n - 1) return null; // the cursor is on a paragraph line above the table
    if (inExcludedBlock(state, doc.line(lineNo).from)) return null;
    return { first: n - 1, last: bottom, indent: /^[ \t]*/.exec(header.text)![0] };
  }
  return null;
}

const WIDE: [number, number][] = [
  [0x1100, 0x115f],
  [0x231a, 0x231b],
  [0x2329, 0x232a],
  [0x23e9, 0x23ec],
  [0x25fd, 0x25fe],
  [0x2614, 0x2615],
  [0x2648, 0x2653],
  [0x26a1, 0x26a1],
  [0x26aa, 0x26ab],
  [0x26bd, 0x26be],
  [0x26c4, 0x26c5],
  [0x26d4, 0x26d4],
  [0x26ea, 0x26ea],
  [0x26f2, 0x26f5],
  [0x26fa, 0x26fd],
  [0x2705, 0x2705],
  [0x270a, 0x270b],
  [0x2728, 0x2728],
  [0x274c, 0x274c],
  [0x2753, 0x2755],
  [0x2757, 0x2757],
  [0x2795, 0x2797],
  [0x27b0, 0x27b0],
  [0x27bf, 0x27bf],
  [0x2b1b, 0x2b1c],
  [0x2b50, 0x2b50],
  [0x2b55, 0x2b55],
  [0x2e80, 0x303e],
  [0x3041, 0x33ff],
  [0x3400, 0x4dbf],
  [0x4e00, 0x9fff],
  [0xa000, 0xa4cf],
  [0xa960, 0xa97f],
  [0xac00, 0xd7a3],
  [0xf900, 0xfaff],
  [0xfe10, 0xfe19],
  [0xfe30, 0xfe6f],
  [0xff00, 0xff60],
  [0xffe0, 0xffe6],
  [0x1f004, 0x1f004],
  [0x1f0cf, 0x1f0cf],
  [0x1f18e, 0x1f18e],
  [0x1f191, 0x1f19a],
  [0x1f200, 0x1f251],
  [0x1f300, 0x1f64f],
  [0x1f680, 0x1f6ff],
  [0x1f900, 0x1f9ff],
  [0x1fa70, 0x1faff],
  [0x20000, 0x3fffd],
];

function isWide(cp: number): boolean {
  let lo = 0;
  let hi = WIDE.length - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    const [a, b] = WIDE[mid]!;
    if (cp < a) hi = mid - 1;
    else if (cp > b) lo = mid + 1;
    else return true;
  }
  return false;
}

const COMBINING = /^[\p{Mn}\p{Me}]$/u;

function isZeroWidth(ch: string, cp: number): boolean {
  return (cp >= 0x200b && cp <= 0x200f) || cp === 0x2060 || (cp >= 0xfe00 && cp <= 0xfe0f) || COMBINING.test(ch);
}

/**
 * Columns the text takes in a monospace font: East Asian Wide and Fullwidth characters count 2, combining marks
 * and zero-width characters 0. Ambiguous characters (○, Greek, ...) count 1. Used when the editor font cannot be
 * measured (and in tests); the editor measures its font instead (`fontWidth`).
 */
export function displayWidth(text: string): number {
  let width = 0;
  for (const ch of text) {
    const cp = ch.codePointAt(0)!;
    if (cp < 0x7f) width += cp >= 0x20 ? 1 : 0;
    else if (isZeroWidth(ch, cp)) continue;
    else width += isWide(cp) ? 2 : 1;
  }
  return width;
}

/** Columns a piece of text takes in the editor font. */
export type WidthOf = (text: string) => number;

function pad(text: string, width: number, align: Align, widthOf: WidthOf): string {
  const gap = width - widthOf(text);
  if (gap <= 0) return text;
  if (align === 'right') return ' '.repeat(gap) + text;
  if (align === 'center') return ' '.repeat(gap >> 1) + text + ' '.repeat(gap - (gap >> 1));
  return text + ' '.repeat(gap);
}

function delimiterCell(width: number, align: Align): string {
  const w = Math.max(width, 3);
  switch (align) {
    case 'left':
      return ':' + '-'.repeat(w - 1);
    case 'right':
      return '-'.repeat(w - 1) + ':';
    case 'center':
      return ':' + '-'.repeat(w - 2) + ':';
    default:
      return '-'.repeat(w);
  }
}

interface Layout {
  /** New text of every row, header first. */
  lines: string[];
  /** Offset of each cell's content in the new line, per row. */
  starts: number[][];
  /** Cell contents per row (empty strings for added cells). */
  cells: string[][];
}

/** Aligns the rows. Rows get as many cells as the widest row, so no text is lost. */
function layout(rows: string[][], aligns: Align[], indent: string, widthOf: WidthOf): Layout {
  const columns = Math.max(aligns.length, ...rows.map((r) => r.length));
  const colAligns = Array.from({ length: columns }, (_, i) => aligns[i] ?? 'none');
  const full = rows.map((r) => Array.from({ length: columns }, (_, i) => r[i] ?? ''));
  const widths = colAligns.map((_, i) => {
    let w = 3; // so the delimiter cell (`:-:`) fits
    for (let r = 0; r < full.length; r++) if (r !== 1) w = Math.max(w, widthOf(full[r]![i]!));
    return w;
  });
  const lines: string[] = [];
  const starts: number[][] = [];
  full.forEach((cells, r) => {
    let line = indent + '|';
    const at: number[] = [];
    cells.forEach((cell, i) => {
      line += ' ';
      const text = r === 1 ? delimiterCell(widths[i]!, colAligns[i]!) : pad(cell, widths[i]!, colAligns[i]!, widthOf);
      const lead = r === 1 ? 0 : text.length - text.trimStart().length;
      at.push(line.length + (cell === '' ? 0 : lead));
      line += text + ' |';
    });
    lines.push(line);
    starts.push(at);
  });
  return { lines, starts, cells: full };
}

/** Index of the cell that holds offset `at` of a row's text. */
function cellAt(cells: Cell[], text: string, at: number): number {
  let pipesBefore = 0;
  for (let i = 0; i < at && i < text.length; i++) if (text[i] === '|' && !isEscaped(text, i)) pipesBefore++;
  const leading = /^[ \t]*\|/.test(text) ? 1 : 0;
  return Math.min(Math.max(pipesBefore - leading, 0), cells.length - 1);
}

/**
 * Moves to the next (`dir` 1) or previous (-1) cell of the table at the cursor and aligns the whole table.
 * Returns null outside a table, with more than one selection or a selection across lines, so Tab indents as usual.
 */
export function moveCell(state: EditorState, dir: 1 | -1, widthOf: WidthOf = displayWidth): TransactionSpec | null {
  if (state.selection.ranges.length !== 1) return null;
  const { from, to, head } = state.selection.main;
  const line = state.doc.lineAt(head);
  if (state.doc.lineAt(from).number !== state.doc.lineAt(to).number) return null;
  const table = findTable(state, line.number);
  if (!table) return null;

  const doc = state.doc;
  const rows: string[][] = [];
  let aligns: Align[] = [];
  for (let n = table.first; n <= table.last; n++) {
    const text = doc.line(n).text;
    const cells = splitRow(text)!;
    if (n === table.first + 1) aligns = delimiterAligns(text)!;
    rows.push(cells.map((c) => c.text));
  }
  const rowIndex = line.number - table.first;
  const ownCells = splitRow(line.text)!;
  const col = cellAt(ownCells, line.text, head - line.from);

  // Target cell; the delimiter row is skipped and Tab after the last cell adds an empty row.
  let r = rowIndex;
  let c = col + dir;
  const columns = Math.max(aligns.length, ...rows.map((x) => x.length));
  if (r === 1) {
    r = dir > 0 ? 2 : 0;
    c = dir > 0 ? 0 : columns - 1;
  } else if (c >= columns) {
    r = r === 0 ? 2 : r + 1;
    c = 0;
  } else if (c < 0) {
    if (r === 0) c = 0;
    else {
      r = r === 2 ? 0 : r - 1;
      c = columns - 1;
    }
  }
  const added = r >= rows.length;
  if (added) rows.push([]);

  const out = layout(rows, aligns, table.indent, widthOf);
  const changes: ChangeSpec[] = [];
  for (let n = table.first; n <= table.last; n++) {
    const old = doc.line(n);
    const text = out.lines[n - table.first]!;
    if (old.text !== text) changes.push({ from: old.from, to: old.to, insert: text });
  }
  const end = doc.line(table.last).to;
  if (added) changes.push({ from: end, insert: state.lineBreak + out.lines[out.lines.length - 1]! });

  // Position of the target cell in the new document: lines before it keep their offsets except for the table rows.
  let pos = doc.line(table.first).from;
  for (let i = 0; i < r; i++) pos += out.lines[i]!.length + 1; // line breaks count 1 in document positions
  const start = pos + out.starts[r]![c]!;
  const length = out.cells[r]![c]!.length;
  return {
    changes,
    selection: EditorSelection.single(start, start + length),
    scrollIntoView: true,
    userEvent: 'input',
  };
}

/**
 * Widths from a measuring function (pixels of one character): each character counts the number of `0`s it is as
 * wide as, rounded, so a full-width glyph counts 2 in a Japanese font. ASCII always counts 1 and zero-width
 * characters 0. Results are cached per character. Null when the font cannot be measured.
 */
export function measuredWidth(measure: (ch: string) => number): WidthOf | null {
  const unit = measure('0');
  if (!(unit > 0)) return null;
  const cache = new Map<string, number>();
  return (text) => {
    let width = 0;
    for (const ch of text) {
      const cp = ch.codePointAt(0)!;
      if (cp < 0x7f) {
        width += cp >= 0x20 ? 1 : 0;
        continue;
      }
      let w = cache.get(ch);
      if (w === undefined) {
        w = displayWidth(ch) === 0 ? 0 : Math.max(1, Math.round(measure(ch) / unit));
        cache.set(ch, w);
      }
      width += w;
    }
    return width;
  };
}

let measurer: { font: string; width: WidthOf } | undefined;

/**
 * Widths in the font the editor actually uses, so ambiguous-width characters (○, ×, Greek) line up whichever font
 * the user set: a Japanese font draws them full width, a Latin one half. Falls back to `displayWidth` without a
 * canvas. Kept until the editor font changes.
 */
function fontWidth(view: EditorView): WidthOf {
  const style = getComputedStyle(view.contentDOM);
  const font = `${style.fontSize} ${style.fontFamily}`;
  if (measurer?.font !== font) {
    const ctx = document.createElement('canvas').getContext('2d');
    if (!ctx) return displayWidth;
    ctx.font = font;
    const width = measuredWidth((ch) => ctx.measureText(ch).width);
    if (!width) return displayWidth;
    measurer = { font, width };
  }
  return measurer.width;
}

function command(dir: 1 | -1): Command {
  return (view) => {
    // Measured only once the cursor is known to be in a table: Tab elsewhere must not touch the DOM.
    let widthOf: WidthOf | undefined;
    const spec = moveCell(view.state, dir, (text) => (widthOf ??= fontWidth(view))(text));
    if (!spec) return false;
    view.dispatch(spec);
    return true;
  };
}

/** Tab / Shift+Tab in a table; outside tables the keys fall through to indentWithTab. */
export const tableKeymap = [
  { key: 'Tab', run: command(1) },
  { key: 'Shift-Tab', run: command(-1) },
];
