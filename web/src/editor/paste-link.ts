// Pasting a URL over selected text makes the text a link: `[text](url)` (design doc 6.10).
// `linkPaste` is a pure function from an EditorState to a transaction, so it can be unit-tested without a view.
import { markdown, markdownLanguage } from '@codemirror/lang-markdown';
import { syntaxTree } from '@codemirror/language';
import { EditorSelection, type EditorState, type Extension, type TransactionSpec } from '@codemirror/state';
import { EditorView } from '@codemirror/view';

/**
 * A single http(s) URL. Spaces, angle brackets and backslashes are left out: a link destination cannot hold the
 * first two, and a backslash would escape the closing `)` or `>`.
 */
const URL_ONLY = /^https?:\/\/[^\s<>\\]+$/i;

/**
 * Selections touching these nodes are pasted as they are: a link in code is shown as code, and a link
 * inside a link or an autolink is not a link.
 */
const NO_LINK = new Set([
  'FencedCode',
  'CodeBlock',
  'InlineCode',
  'HTMLBlock',
  'HTMLTag',
  'CommentBlock',
  'Comment',
  'Link',
  'Image',
  'Autolink',
  'URL',
  'LinkReference',
]);

function isEscaped(text: string, at: number): boolean {
  let n = 0;
  while (at - 1 - n >= 0 && text[at - 1 - n] === '\\') n++;
  return n % 2 === 1;
}

/** True when every unescaped `open` has a matching `close` in order. */
function balanced(text: string, open: string, close: string): boolean {
  let depth = 0;
  for (let i = 0; i < text.length; i++) {
    if (isEscaped(text, i)) continue;
    if (text[i] === open) depth++;
    else if (text[i] === close && --depth < 0) return false;
  }
  return depth === 0;
}

/**
 * Link text for `text`: unbalanced brackets would end the text early, so they are escaped, and a lone `\` at the
 * end would escape the closing `]`, so it is doubled (both still show as before).
 */
export function linkText(text: string): string {
  let out = text;
  if (!balanced(text, '[', ']')) {
    out = '';
    for (let i = 0; i < text.length; i++) {
      const c = text[i]!;
      out += (c === '[' || c === ']') && !isEscaped(text, i) ? `\\${c}` : c;
    }
  }
  return isEscaped(out, out.length) ? `${out}\\` : out;
}

/** Link destination for `url`: unbalanced parentheses would end it early, so it is put in `<...>`. */
export function linkDestination(url: string): string {
  return balanced(url, '(', ')') ? url : `<${url}>`;
}

/** The URL in pasted text, or null when the text is anything else. */
export function pastedUrl(text: string): string | null {
  const url = text.trim();
  return URL_ONLY.test(url) ? url : null;
}

function canLink(state: EditorState, from: number, to: number): boolean {
  const text = state.sliceDoc(from, to);
  if (text.trim() === '' || text.includes('\n') || pastedUrl(text) !== null) return false;
  let ok = true;
  syntaxTree(state).iterate({
    from,
    to,
    enter: (node) => {
      if (!ok) return false;
      // Nodes that only touch the selection (`code`|text|) do not count.
      if (NO_LINK.has(node.name) && node.from < to && node.to > from) ok = false;
      return ok;
    },
  });
  return ok;
}

/**
 * The transaction for pasting `text` when it is a URL and every selection is text that can become a link
 * (one line, not in code, not already a link or a URL). Null leaves the paste to CodeMirror.
 * The cursor ends after each link, and one undo brings the selected text back.
 */
export function linkPaste(state: EditorState, text: string): TransactionSpec | null {
  const url = pastedUrl(text);
  if (url === null || state.readOnly) return null;
  if (!state.selection.ranges.every((r) => !r.empty && canLink(state, r.from, r.to))) return null;
  const destination = linkDestination(url);
  return {
    ...state.changeByRange((range) => {
      const insert = `[${linkText(state.sliceDoc(range.from, range.to))}](${destination})`;
      return {
        changes: { from: range.from, to: range.to, insert },
        range: EditorSelection.cursor(range.from + insert.length),
      };
    }),
    userEvent: 'input.paste',
    scrollIntoView: true,
  };
}

/** Handles pastes in the editor; other pastes (and pasted images, handled in main.ts) are untouched. */
export const pasteLink = EditorView.domEventHandlers({
  paste(event, view) {
    const text = event.clipboardData?.getData('text/plain');
    if (!text) return false;
    const spec = linkPaste(view.state, text);
    if (!spec) return false;
    event.preventDefault();
    view.dispatch(spec);
    return true;
  },
});

/**
 * The Markdown language for the editor, with URL pastes handled by `pasteLink` only. CodeMirror's own
 * `pasteURLAsLink` (on by default) would take the paste first: it only checks the start of the text, so it
 * linked code, URLs with spaces and `mailto:`, and left the text selected instead of putting the cursor after
 * the link.
 */
export function markdownWithLinkPaste(): Extension {
  return [pasteLink, markdown({ base: markdownLanguage, pasteURLAsLink: false })];
}
