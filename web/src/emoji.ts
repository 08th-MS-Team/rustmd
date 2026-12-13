// Emoji shortcodes (:smile:), shared by the render worker (preview) and the editor (completion).
// GitHub's names, from markdown-it-emoji's data (about 1,900).
import data from 'markdown-it-emoji/lib/data/full.mjs';

export const EMOJI: Readonly<Record<string, string>> = data;

/** Characters of a shortcode name. */
export function isNameChar(code: number): boolean {
  return (
    (code >= 0x61 && code <= 0x7a) || // a-z
    (code >= 0x30 && code <= 0x39) || // 0-9
    code === 0x5f || // _
    code === 0x2b || // +
    code === 0x2d // -
  );
}

/** A letter or digit right before the opening colon means it is not a shortcode (12:100:30, std::x). */
export function isWordChar(code: number): boolean {
  return (code >= 0x61 && code <= 0x7a) || (code >= 0x41 && code <= 0x5a) || (code >= 0x30 && code <= 0x39);
}

/** The emoji for a name, or undefined. */
export function emojiFor(name: string): string | undefined {
  return Object.prototype.hasOwnProperty.call(EMOJI, name) ? EMOJI[name] : undefined;
}
