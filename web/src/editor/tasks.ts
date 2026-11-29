// Toggles a task list item ("- [ ] ..." / "- [x] ...") from a click on its checkbox in the preview.
import type { EditorState, TransactionSpec } from '@codemirror/state';

/**
 * List marker of a task item, optionally inside block quotes; group 1 is the state character. As in
 * markdown-it-task-lists a space must follow the brackets, so the n-th match is the n-th checkbox.
 */
const TASK = /^(?:[ \t]*>)*[ \t]*(?:[-*+]|\d{1,9}[.)])[ \t]+\[([ xX])\] /;

/**
 * Flips the `nth` (0-based) task item found in the 0-based source lines [from, to). Returns null when there is no
 * such item, so a stale click never edits the wrong line.
 */
export function toggleTask(state: EditorState, from: number, to: number, nth: number): TransactionSpec | null {
  const last = Math.min(to, state.doc.lines);
  let seen = 0;
  for (let n = Math.max(from, 0) + 1; n <= last; n++) {
    const line = state.doc.line(n);
    const m = TASK.exec(line.text);
    if (!m) continue;
    if (seen++ < nth) continue;
    const at = line.from + m[0].length - 3;
    return { changes: { from: at, to: at + 1, insert: m[1] === ' ' ? 'x' : ' ' }, userEvent: 'input' };
  }
  return null;
}
