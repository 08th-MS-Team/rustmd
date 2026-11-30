// GitHub-style alerts: a blockquote starting with "[!NOTE]" etc. gets `class="alert alert-note"`.
// The visible title comes from CSS so the label can be localized there.
import type { MarkdownIt, StateCore } from 'markdown-it';

const KINDS = ['note', 'tip', 'important', 'warning', 'caution'];
const MARKER = /^\[!(\w+)\][ \t]*(?:\n|$)/;

function alerts(state: StateCore): void {
  const tokens = state.tokens;
  for (let i = 0; i + 2 < tokens.length; i++) {
    if (tokens[i]!.type !== 'blockquote_open' || tokens[i + 1]!.type !== 'paragraph_open') continue;
    const inline = tokens[i + 2]!;
    const m = MARKER.exec(inline.content);
    if (!m || !KINDS.includes(m[1]!.toLowerCase())) continue;
    tokens[i]!.attrJoin('class', `alert alert-${m[1]!.toLowerCase()}`);
    inline.content = inline.content.slice(m[0].length);
    // A marker on a line of its own leaves an empty paragraph behind.
    if (inline.content.trim() === '') tokens.splice(i + 1, 3);
  }
}

export function alertsPlugin(md: MarkdownIt): void {
  // After block parsing, before inline parsing of the paragraph content.
  md.core.ruler.after('block', 'alerts', alerts);
}
