// :name: emoji shortcodes, as an inline rule: it only runs at a colon, so text without colons costs nothing
// (markdown-it-emoji's own plugin tests every text token against one regex of all names).
// Not inside code spans, autolinks or URLs (those rules take the colon first). Emoticons like :) are left as is.
import type { MarkdownIt, StateInline } from 'markdown-it';
import { emojiFor, isNameChar, isWordChar } from '../../emoji';

/** Longest name in the data is 40 characters. */
const MAX_NAME = 64;

function emoji(state: StateInline, silent: boolean): boolean {
  const { src, pos, posMax } = state;
  if (src.charCodeAt(pos) !== 0x3a /* : */) return false;
  if (pos > 0 && isWordChar(src.charCodeAt(pos - 1))) return false;
  let end = pos + 1;
  while (end < posMax && end - pos <= MAX_NAME && isNameChar(src.charCodeAt(end))) end++;
  if (end === pos + 1 || end >= posMax || src.charCodeAt(end) !== 0x3a) return false;
  const name = src.slice(pos + 1, end);
  const char = emojiFor(name);
  if (char === undefined) return false;
  if (!silent) {
    const token = state.push('emoji', '', 0);
    token.markup = name;
    token.content = char;
  }
  state.pos = end + 1;
  return true;
}

export function emojiPlugin(md: MarkdownIt): void {
  // After linkify, so "https://..." is taken as a link before its colon is looked at.
  md.inline.ruler.after('linkify', 'emoji', emoji);
  md.renderer.rules.emoji = (tokens, idx) => tokens[idx]!.content;
}
