// [TOC]: a top-level paragraph of just "[TOC]" (any case) becomes an empty `<nav class="md-toc">`.
// The list itself is built on the UI thread from the document's headings (preview/toc.ts), so the block's HTML
// and cache key do not depend on the rest of the document.
import type { MarkdownIt, StateCore } from 'markdown-it';

const MARKER = /^\[toc\]$/i;

function toc(state: StateCore): void {
  // A link reference definition `[toc]: url` makes it a link, as Markdown says.
  const refs = state.env?.references as Record<string, unknown> | undefined;
  if (refs && 'TOC' in refs) return;
  const tokens = state.tokens;
  for (let i = 0; i + 2 < tokens.length; i++) {
    const open = tokens[i]!;
    if (open.type !== 'paragraph_open' || open.level !== 0) continue;
    if (tokens[i + 2]!.type !== 'paragraph_close' || !MARKER.test(tokens[i + 1]!.content)) continue;
    const nav = new state.Token('toc', 'nav', 0);
    nav.block = true;
    nav.map = open.map;
    tokens.splice(i, 3, nav);
  }
}

export function tocPlugin(md: MarkdownIt): void {
  md.core.ruler.after('block', 'toc', toc);
  md.renderer.rules.toc = () => '<nav class="md-toc"></nav>\n';
}
