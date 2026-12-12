// Markdown editing commands. Pure functions from an EditorState to a transaction, so they can be unit-tested.
import { type ChangeSpec, EditorSelection, type EditorState, type Line, type TransactionSpec } from '@codemirror/state';

export type MarkdownCommand = (state: EditorState) => TransactionSpec | null;

/** Wraps the selection in `marker` (e.g. `**`), or removes the markers when they are already there. */
export function toggleInline(marker: string): MarkdownCommand {
  const n = marker.length;
  return (state) =>
    state.changeByRange((range) => {
      const { from, to } = range;
      const inner = state.sliceDoc(from, to);
      // Markers inside the selection: **text**
      if (inner.length >= 2 * n && inner.startsWith(marker) && inner.endsWith(marker)) {
        return {
          changes: [
            { from, to: from + n },
            { from: to - n, to },
          ],
          range: EditorSelection.range(from, to - 2 * n),
        };
      }
      // Markers just outside the selection: **|text|**
      if (state.sliceDoc(from - n, from) === marker && state.sliceDoc(to, to + n) === marker) {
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

function selectedLines(state: EditorState): Line[] {
  const lines: Line[] = [];
  for (const range of state.selection.ranges) {
    const last = state.doc.lineAt(range.to).number;
    for (let i = state.doc.lineAt(range.from).number; i <= last; i++) {
      if (!lines.some((l) => l.number === i)) lines.push(state.doc.line(i));
    }
  }
  return lines;
}

const HEADING = /^(#{1,6})[ \t]+/;

/** Makes the selected lines headings of `level`; a line that already has that level becomes plain text. */
export function setHeading(level: number): MarkdownCommand {
  const prefix = '#'.repeat(level) + ' ';
  return (state) => {
    const changes: ChangeSpec[] = [];
    for (const line of selectedLines(state)) {
      const m = HEADING.exec(line.text);
      if (m && m[1]!.length === level) changes.push({ from: line.from, to: line.from + m[0].length });
      else changes.push({ from: line.from, to: line.from + (m ? m[0].length : 0), insert: prefix });
    }
    return { changes };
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
    const lines = selectedLines(state).filter((l, _i, all) => all.length === 1 || l.text.trim() !== '');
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
    return { changes };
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
    const last = state.doc.lineAt(range.to);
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

/** Inserts a horizontal rule on its own line below the cursor line. */
export const insertHorizontalRule: MarkdownCommand = (state) => {
  const line = state.doc.lineAt(state.selection.main.head);
  const insert = line.text.trim() === '' ? '---\n' : '\n\n---\n';
  return { changes: { from: line.to, insert }, selection: { anchor: line.to + insert.length } };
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
