// Focus mode (design doc 6.12): the block that holds the cursor stays as it is and every other line is dimmed,
// and the line being edited is kept in the vertical middle of the editor (typewriter scrolling).
// Only the lines in the viewport get a decoration, so the cost does not grow with the document.
import { syntaxTree } from '@codemirror/language';
import { type EditorState, RangeSetBuilder, type Transaction } from '@codemirror/state';
import {
  Decoration,
  type DecorationSet,
  EditorView,
  scrollPastEnd,
  ViewPlugin,
  type ViewUpdate,
} from '@codemirror/view';

/** Syntax nodes that count as one block: the whole node stays bright when the cursor is in it. */
const BLOCKS = new Set([
  'Paragraph',
  'ATXHeading1',
  'ATXHeading2',
  'ATXHeading3',
  'ATXHeading4',
  'ATXHeading5',
  'ATXHeading6',
  'SetextHeading1',
  'SetextHeading2',
  'FencedCode',
  'CodeBlock',
  'HTMLBlock',
  'CommentBlock',
  'ProcessingInstructionBlock',
  'LinkReference',
  'HorizontalRule',
  'Table',
]);

/** How far the fallback (no syntax tree there yet) looks for the blank lines around a paragraph. */
const FALLBACK_LINES = 2000;

/** 1-based first and last line of the block that holds line `lineNo`. A blank line outside a block is its own block. */
export function focusBlock(state: EditorState, lineNo: number): { from: number; to: number } {
  const doc = state.doc;
  const line = doc.line(lineNo);
  const tree = syntaxTree(state);
  let best: { from: number; to: number } | null = null;
  // The smallest block that touches the line. A list item's line starts with its marker, outside the paragraph,
  // so looking at the whole line (not only at the cursor) finds the paragraph of the item.
  if (tree.length >= line.to) {
    tree.iterate({
      from: line.from,
      to: line.to,
      enter: (node) => {
        if (!BLOCKS.has(node.name)) return;
        if (node.to < line.from || node.from > line.to) return false;
        // A block that ends at the very start of this line (its trailing newline) does not hold it.
        if (node.to === line.from && line.length > 0 && node.from < line.from) return false;
        if (!best || node.to - node.from < best.to - best.from) best = { from: node.from, to: node.to };
        return false; // blocks do not nest in a way that matters here (a list item's paragraph is found directly)
      },
    });
  }
  if (best) {
    const b = best as { from: number; to: number };
    return { from: doc.lineAt(b.from).number, to: doc.lineAt(Math.max(b.from, b.to)).number };
  }
  if (line.text.trim() === '') return { from: lineNo, to: lineNo };
  // Not parsed yet (far into a large document): the non-blank lines around it.
  let from = lineNo;
  while (from > 1 && lineNo - from < FALLBACK_LINES && doc.line(from - 1).text.trim() !== '') from--;
  let to = lineNo;
  while (to < doc.lines && to - lineNo < FALLBACK_LINES && doc.line(to + 1).text.trim() !== '') to++;
  return { from, to };
}

/** 1-based line ranges that stay bright: the blocks of every selection range (sorted, merged). */
export function focusedLines(state: EditorState): { from: number; to: number }[] {
  const ranges: { from: number; to: number }[] = [];
  for (const r of state.selection.ranges) {
    const first = focusBlock(state, state.doc.lineAt(r.from).number);
    const last = r.empty ? first : focusBlock(state, state.doc.lineAt(r.to).number);
    ranges.push({ from: Math.min(first.from, last.from), to: Math.max(first.to, last.to) });
  }
  ranges.sort((a, b) => a.from - b.from);
  const merged: { from: number; to: number }[] = [];
  for (const r of ranges) {
    const prev = merged[merged.length - 1];
    if (prev && r.from <= prev.to + 1) prev.to = Math.max(prev.to, r.to);
    else merged.push({ ...r });
  }
  return merged;
}

const dimLine = Decoration.line({ class: 'cm-focus-dim' });

function dimDecorations(view: EditorView): DecorationSet {
  const { state } = view;
  const doc = state.doc;
  const bright = focusedLines(state);
  const builder = new RangeSetBuilder<Decoration>();
  let lastLine = 0;
  for (const { from, to } of view.visibleRanges) {
    let n = Math.max(doc.lineAt(from).number, lastLine + 1);
    const end = doc.lineAt(to).number;
    let i = 0;
    for (; n <= end; n++) {
      while (i < bright.length && bright[i]!.to < n) i++;
      const b = bright[i];
      if (b && b.from <= n) {
        n = b.to; // skip the bright block
        continue;
      }
      builder.add(doc.line(n).from, doc.line(n).from, dimLine);
    }
    lastLine = Math.max(lastLine, end);
  }
  return builder.finish();
}

/** True when the update should bring the cursor line back to the middle. */
export function wantsCenter(update: ViewUpdate): boolean {
  if (!update.docChanged && !update.selectionSet) return false;
  return !update.transactions.some(
    (tr: Transaction) =>
      tr.isUserEvent('select.pointer') ||
      tr.isUserEvent('input.reload') || // the file changed on disk: keep the view where it was
      tr.isUserEvent('input.drop'),
  );
}

class FocusMode {
  decorations: DecorationSet;
  private centerQueued = false;

  constructor(private readonly view: EditorView) {
    // Not centered here: the plugin is also created when a tab is shown (setState), which keeps its own scroll
    // position. Turning the mode on centers once (centerCursor, from Editor.configure).
    this.decorations = dimDecorations(view);
  }

  update(u: ViewUpdate): void {
    if (u.docChanged || u.selectionSet || u.viewportChanged || syntaxTree(u.state) !== syntaxTree(u.startState)) {
      this.decorations = dimDecorations(u.view);
    }
    if (wantsCenter(u)) this.queueCenter();
  }

  /**
   * Centers the cursor line after the current dispatches are over. Doing it from a later task rather than from a
   * transaction extender lets it come after every dispatch of one key press: vi mode moves the cursor and then asks
   * for a scroll of its own, which would replace a "center" target given with the first one.
   */
  queueCenter(): void {
    if (this.centerQueued) return;
    this.centerQueued = true;
    queueMicrotask(() => {
      this.centerQueued = false;
      const view = this.view;
      // Not while the IME is composing (the candidate window follows the text); compositionend asks again.
      if (view.composing || !view.dom.isConnected || !view.plugin(focusModePlugin)) return;
      centerCursor(view);
    });
  }
}

/** Scrolls so that the main cursor is in the vertical middle of the editor. */
export function centerCursor(view: EditorView): void {
  view.dispatch({ effects: EditorView.scrollIntoView(view.state.selection.main.head, { y: 'center' }) });
}

const focusModePlugin = ViewPlugin.fromClass(FocusMode, {
  decorations: (v) => v.decorations,
  eventObservers: {
    // Committing a conversion (MS-IME's Enter) often changes neither the text nor the selection, so no update
    // comes after it and the line would stay where it was until the next key. Center once the composition is over.
    // From a later task: the editor reads the IME's last DOM changes right after this event, and a dispatch
    // before that would drop them.
    compositionend(this: FocusMode) {
      setTimeout(() => this.queueCenter(), 0);
    },
  },
});

const focusModeTheme = EditorView.baseTheme({
  // Opacity rather than a color, so every theme (and the syntax colors) dims the same way.
  '.cm-line.cm-focus-dim': { opacity: '0.3', transition: 'opacity 0.12s' },
  '.cm-line': { transition: 'opacity 0.12s' },
});

/** The focus mode extension; leave it out to turn the mode off (it costs nothing then). */
export function focusMode() {
  // scrollPastEnd lets the last lines come up to the middle too.
  return [focusModePlugin, focusModeTheme, scrollPastEnd()];
}
