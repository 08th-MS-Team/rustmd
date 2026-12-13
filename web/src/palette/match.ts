// Fuzzy matching of the command palette (design doc 6.11). The query's characters must appear in order in the
// target; the score favours runs of consecutive characters and characters at the start of a word, so "fs"
// finds "FileSave" ahead of titles that merely contain an f and an s.

export interface Match {
  score: number;
  /** Indices (in UTF-16 units of the target) of the matched characters, ascending. */
  indices: number[];
}

const HIRAGANA_FIRST = 0x3041;
const HIRAGANA_LAST = 0x3096;
const KATAKANA_OFFSET = 0x60;

/**
 * One character folded for comparison: NFKC (full-width letters and half-width kana), lower case, and
 * hiragana as katakana, so text typed without converting still finds katakana titles. A character whose
 * folded form is longer than one unit is kept as it is, so indices stay those of the original text.
 */
function fold(ch: string): string {
  let c = ch.normalize('NFKC').toLowerCase();
  if (c.length !== 1) c = ch.toLowerCase();
  if (c.length !== 1) return ch;
  const code = c.charCodeAt(0);
  if (code >= HIRAGANA_FIRST && code <= HIRAGANA_LAST) return String.fromCharCode(code + KATAKANA_OFFSET);
  return c;
}

export function foldText(text: string): string {
  let out = '';
  for (const ch of text) out += ch.length === 1 ? fold(ch) : ch;
  return out;
}

const isSeparator = (c: string) => /[\s:：\-_/.・()（）「」"]/.test(c);
const isUpper = (c: string) => c !== c.toLowerCase() && c === c.toUpperCase();
const isDigit = (c: string) => c >= '0' && c <= '9';

/** Character `i` of `text` begins a word: start, after a separator, a camelCase hump or a digit run. */
function wordStart(text: string, i: number): boolean {
  if (i === 0) return true;
  const prev = text.charAt(i - 1);
  const cur = text.charAt(i);
  if (isSeparator(prev)) return true;
  if (isUpper(cur) && !isUpper(prev)) return true;
  return isDigit(cur) !== isDigit(prev);
}

const MATCH = 1;
const CONSECUTIVE = 10;
const WORD_START = 8;
const FIRST_CHARACTER = 4;
const GAP = 0.05;

/**
 * Best way to match `query` (whitespace ignored) inside `target`, or null when it does not occur in order.
 * An empty query matches everything with score 0.
 */
export function fuzzyMatch(query: string, target: string): Match | null {
  const q = foldText(query.replace(/\s+/g, ''));
  if (!q) return { score: 0, indices: [] };
  const t = foldText(target);
  const n = q.length;
  const m = t.length;
  if (n > m) return null;
  // best[i * m + j]: best score with q[0..=i] matched and q[i] at t[j]; -Infinity when impossible.
  const best = new Float64Array(n * m).fill(-Infinity);
  const from = new Int32Array(n * m).fill(-1);
  for (let i = 0; i < n; i++) {
    const qc = q.charAt(i);
    for (let j = i; j < m; j++) {
      if (t.charAt(j) !== qc) continue;
      let bonus = MATCH;
      if (wordStart(target, j)) bonus += WORD_START;
      if (j === 0) bonus += FIRST_CHARACTER;
      if (i === 0) {
        best[j] = bonus - j * GAP;
        continue;
      }
      const prev = (i - 1) * m;
      for (let k = i - 1; k < j; k++) {
        const p = best[prev + k]!;
        if (p === -Infinity) continue;
        const score = p + bonus + (k === j - 1 ? CONSECUTIVE : -(j - k - 1) * GAP);
        if (score > best[i * m + j]!) {
          best[i * m + j] = score;
          from[i * m + j] = k;
        }
      }
    }
  }
  const last = (n - 1) * m;
  let end = -1;
  for (let j = 0; j < m; j++) {
    const score = best[last + j]!;
    if (score !== -Infinity && (end < 0 || score > best[last + end]!)) end = j;
  }
  if (end < 0) return null;
  const indices = new Array<number>(n);
  for (let i = n - 1, j = end; i >= 0; i--) {
    indices[i] = j;
    j = from[i * m + j]!;
  }
  return { score: best[last + end]!, indices };
}
