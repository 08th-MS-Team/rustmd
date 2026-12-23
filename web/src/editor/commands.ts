// Markdown editing commands. Pure functions from an EditorState to a transaction, so they can be unit-tested.
import {
  type ChangeSpec,
  EditorSelection,
  type EditorState,
  type Line,
  type SelectionRange,
  type TransactionSpec,
} from '@codemirror/state';

export type MarkdownCommand = (state: EditorState) => TransactionSpec | null;

/** Number of characters `c` in a row at the start / at the end of `text`. */
function leading(text: string, c: string): number {
  let n = 0;
  while (n < text.length && text[n] === c) n++;
  return n;
}
function trailing(text: string, c: string): number {
  let n = 0;
  while (n < text.length && text[text.length - 1 - n] === c) n++;
  return n;
}

/**
 * Whether `run` marker characters on both sides include `marker`. Bold and italic share the `*`: one is italic,
 * two are bold, three are both.
 */
function hasMarker(marker: string, run: number): boolean {
  return marker === '*' ? run === 1 || run >= 3 : run >= marker.length;
}

/** Wraps the selection in `marker` (e.g. `**`), or removes the markers when they are already there. */
export function toggleInline(marker: string): MarkdownCommand {
  const n = marker.length;
  const c = marker[0]!;
  /** Longest run that matters (`***`), with one more to look at. */
  const reach = 4;
  return (state) =>
    state.changeByRange((range) => {
      const { from, to } = range;
      const inner = state.sliceDoc(from, to);
      // Markers inside the selection: **text**
      const inside = Math.min(leading(inner, c), trailing(inner, c), Math.floor(inner.length / 2));
      if (hasMarker(marker, inside)) {
        return {
          changes: [
            { from, to: from + n },
            { from: to - n, to },
          ],
          range: EditorSelection.range(from, to - 2 * n),
        };
      }
      // Markers just outside the selection: **|text|**
      const before = trailing(state.sliceDoc(Math.max(from - reach, 0), from), c);
      const after = leading(state.sliceDoc(to, to + reach), c);
      if (hasMarker(marker, Math.min(before, after))) {
        return {
          changes: [
            { from: from - n, to: from },
            { from: to, to: to + n },
          ],
          range: EditorSelection.range(from - n, to - n),
        };
      }
      return {
        changes: [
          { from, insert: marker },
          { from: to, insert: marker },
        ],
        range: EditorSelection.range(from + n, to + n),
      };
    });
}

/** Last line of a selection. One that ends at the start of a line (whole lines selected) does not include it. */
function lastLine(state: EditorState, range: SelectionRange): Line {
  const line = state.doc.lineAt(range.to);
  return !range.empty && range.to === line.from ? state.doc.line(line.number - 1) : line;
}

function selectedLines(state: EditorState): Line[] {
  const lines: Line[] = [];
  for (const range of state.selection.ranges) {
    const last = lastLine(state, range).number;
    for (let i = state.doc.lineAt(range.from).number; i <= last; i++) {
      if (!lines.some((l) => l.number === i)) lines.push(state.doc.line(i));
    }
  }
  return lines;
}

/** The selected lines without the blank ones between them (a single blank line counts). */
function selectedTextLines(state: EditorState): Line[] {
  return selectedLines(state).filter((l, _i, all) => all.length === 1 || l.text.trim() !== '');
}

/** The changes with a cursor at the start of a line kept behind what is inserted there, so typing continues. */
function prefixed(state: EditorState, specs: ChangeSpec[]): TransactionSpec {
  const changes = state.changes(specs);
  return { changes, selection: state.selection.map(changes, 1) };
}

const HEADING = /^(#{1,6})[ \t]+/;

/** Makes the selected lines headings of `level`; a line that already has that level becomes plain text. */
export function setHeading(level: number): MarkdownCommand {
  const prefix = '#'.repeat(level) + ' ';
  return (state) => {
    const changes: ChangeSpec[] = [];
    for (const line of selectedTextLines(state)) {
      const m = HEADING.exec(line.text);
      if (m && m[1]!.length === level) changes.push({ from: line.from, to: line.from + m[0].length });
      else changes.push({ from: line.from, to: line.from + (m ? m[0].length : 0), insert: prefix });
    }
    return prefixed(state, changes);
  };
}

const LIST_PREFIX = /^(\s*)(?:[-*+] \[[ xX]\] |[-*+] |\d+[.)] )/;
const QUOTE_PREFIX = /^(\s*)> ?/;

type LineKind = 'bullet' | 'numbered' | 'task' | 'quote';

function hasPrefix(kind: LineKind, text: string): boolean {
  switch (kind) {
    case 'bullet':
      return /^\s*[-*+] (?!\[[ xX]\] )/.test(text);
    case 'numbered':
      return /^\s*\d+[.)] /.test(text);
    case 'task':
      return /^\s*[-*+] \[[ xX]\] /.test(text);
    case 'quote':
      return QUOTE_PREFIX.test(text);
  }
}

/** Toggles a list / quote prefix on the selected lines. Other list prefixes are replaced. */
export function toggleLinePrefix(kind: LineKind): MarkdownCommand {
  return (state) => {
    const lines = selectedTextLines(state);
    if (lines.length === 0) return null;
    const remove = lines.every((l) => hasPrefix(kind, l.text));
    const pattern = kind === 'quote' ? QUOTE_PREFIX : LIST_PREFIX;
    const changes: ChangeSpec[] = [];
    let number = 1;
    for (const line of lines) {
      const m = pattern.exec(line.text);
      const indent = m ? m[1]!.length : /^\s*/.exec(line.text)![0].length;
      const from = line.from + indent;
      const to = line.from + (m ? m[0].length : indent);
      let insert = '';
      if (!remove) {
        insert = kind === 'bullet' ? '- ' : kind === 'task' ? '- [ ] ' : kind === 'quote' ? '> ' : `${number++}. `;
      }
      changes.push({ from, to, insert });
    }
    return prefixed(state, changes);
  };
}

/** Inserts `[text](url)` / `![text](url)` around the selection and selects the URL placeholder. */
export function insertLink(image: boolean): MarkdownCommand {
  return (state) =>
    state.changeByRange((range) => {
      const text = state.sliceDoc(range.from, range.to);
      const open = image ? '![' : '[';
      const insert = `${open}${text}](url)`;
      const urlFrom = range.from + open.length + text.length + 2;
      return {
        changes: { from: range.from, to: range.to, insert },
        range: EditorSelection.range(urlFrom, urlFrom + 3),
      };
    });
}

/**
 * Wraps the selected lines in `open` / `close` lines (a fence). On an empty line, inserts the fence with `body`
 * between them and selects the body (a cursor when it is empty). `cursorAfterOpen` puts the cursor at the end of
 * the opening line instead, so a language can be typed after a code fence.
 */
function insertFence(open: string, close: string, body: string, cursorAfterOpen: boolean): MarkdownCommand {
  return (state) => {
    const range = state.selection.main;
    const first = state.doc.lineAt(range.from);
    const last = lastLine(state, range);
    if (range.empty && first.text.trim() === '') {
      const bodyFrom = first.from + open.length + 1;
      return {
        changes: { from: first.from, to: first.to, insert: `${open}\n${body}\n${close}` },
        selection: EditorSelection.range(bodyFrom, bodyFrom + body.length),
      };
    }
    return {
      changes: [
        { from: first.from, insert: `${open}\n` },
        { from: last.to, insert: `\n${close}` },
      ],
      selection: cursorAfterOpen
        ? { anchor: first.from + open.length }
        : EditorSelection.range(first.from + open.length + 1, last.to + open.length + 1),
    };
  };
}

/** Wraps the selected lines in a fenced code block. */
export const insertCodeBlock: MarkdownCommand = insertFence('```', '```', '', true);

/** Wraps the selected lines in a `$$` math block. */
export const insertMathBlock: MarkdownCommand = insertFence('$$', '$$', '', false);

/** Sample diagram put in a new Mermaid block (selected, so typing replaces it). */
export const MERMAID_SAMPLE = 'flowchart LR\n  A --> B';

/** Wraps the selected lines in a Mermaid block, or inserts one with a small sample diagram. */
export const insertMermaid: MarkdownCommand = insertFence('```mermaid', '```', MERMAID_SAMPLE, false);

/** Number of columns of a new table. */
const TABLE_COLUMNS = 3;

/**
 * Inserts an empty table (header, delimiter and one row) on its own lines below the cursor line and puts the
 * cursor in the first header cell; Tab then moves between the cells (table.ts). A blank cursor line is replaced.
 */
export const insertTable: MarkdownCommand = (state) => {
  const line = state.doc.lineAt(state.selection.main.head);
  const cell = '|     '.repeat(TABLE_COLUMNS) + '|';
  const delimiter = '| --- '.repeat(TABLE_COLUMNS) + '|';
  const table = `${cell}\n${delimiter}\n${cell}`;
  const blank = line.text.trim() === '';
  const next = line.number < state.doc.lines ? state.doc.line(line.number + 1) : null;
  // Keep a blank line after the table when text follows, so that text does not become a table row.
  const after = next && next.text.trim() !== '' ? '\n' : '';
  if (blank) {
    const prev = line.number > 1 ? state.doc.line(line.number - 1) : null;
    // Likewise a blank line before it, so the text above is not read as part of the table.
    const before = prev && prev.text.trim() !== '' ? '\n' : '';
    return {
      changes: { from: line.from, to: line.to, insert: before + table + after },
      selection: { anchor: line.from + before.length + 2 },
    };
  }
  const insert = `\n\n${table}${after}`;
  return { changes: { from: line.to, insert }, selection: { anchor: line.to + 4 } };
};

/** `YYYY-MM-DD` of `date` in local time. */
export function formatDate(date: Date): string {
  const pad = (n: number): string => String(n).padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

/** Replaces the selection with today's date (`YYYY-MM-DD`). */
export function insertDate(now: () => Date = () => new Date()): MarkdownCommand {
  return (state) => state.replaceSelection(formatDate(now()));
}

/** Inserts a horizontal rule on its own line below the cursor line. A blank cursor line is replaced. */
export const insertHorizontalRule: MarkdownCommand = (state) => {
  const line = state.doc.lineAt(state.selection.main.head);
  const blank = line.text.trim() === '';
  const above = blank ? line.number > 1 && state.doc.line(line.number - 1).text.trim() !== '' : true;
  // `---` right below text would make that text a heading.
  const insert = `${blank ? '' : '\n'}${above ? '\n' : ''}---\n`;
  const from = blank ? line.from : line.to;
  return { changes: { from, to: line.to, insert }, selection: { anchor: from + insert.length } };
};

/** Replaces the selection with `text` and puts the cursor after it. */
export function insertText(text: string): MarkdownCommand {
  return (state) => state.replaceSelection(text);
}

/** Commands addressable by name from the host (`editor.command`). */
export const markdownCommands: Record<string, MarkdownCommand> = {
  Bold: toggleInline('**'),
  Italic: toggleInline('*'),
  Strikethrough: toggleInline('~~'),
  InlineCode: toggleInline('`'),
  Heading1: setHeading(1),
  Heading2: setHeading(2),
  Heading3: setHeading(3),
  Heading4: setHeading(4),
  Heading5: setHeading(5),
  Heading6: setHeading(6),
  Link: insertLink(false),
  Image: insertLink(true),
  BulletList: toggleLinePrefix('bullet'),
  NumberedList: toggleLinePrefix('numbered'),
  TaskList: toggleLinePrefix('task'),
  Quote: toggleLinePrefix('quote'),
  CodeBlock: insertCodeBlock,
  HorizontalRule: insertHorizontalRule,
  Table: insertTable,
  MathBlock: insertMathBlock,
  Mermaid: insertMermaid,
  InsertDate: insertDate(),
};
