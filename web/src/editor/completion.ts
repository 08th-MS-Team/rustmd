// Editor completion (@codemirror/autocomplete): fenced-code languages, TeX commands inside math,
// heading anchors for in-document links, emoji shortcodes, and paths of files next to the document (doc-links.ts,
// the only source that asks the host). The other lists are static, which keeps them light.
import {
  autocompletion,
  type Completion,
  type CompletionContext,
  type CompletionResult,
  type CompletionSource,
} from '@codemirror/autocomplete';
import type { Extension } from '@codemirror/state';
import { EMOJI, isWordChar } from '../emoji';
import { docPathSource } from './doc-links';
import { slugify } from '../slug';

const FENCE_LANGUAGES = (
  'bash c cpp csharp css diff go html ini java javascript json kotlin markdown math mermaid php ' +
  'powershell python ruby rust shell sql swift text toml typescript xml yaml'
).split(' ');

const TEX_COMMANDS = (
  'alpha beta gamma delta epsilon theta lambda mu pi sigma phi omega Gamma Delta Theta Lambda Pi Sigma ' +
  'Phi Omega frac dfrac sqrt sum prod int iint oint lim infty partial nabla cdot times div pm leq geq ' +
  'neq approx equiv in notin subset cup cap to rightarrow Rightarrow leftrightarrow mapsto forall exists ' +
  'left right begin end text mathrm mathbf mathbb mathcal operatorname overline hat vec dot ldots cdots ' +
  'quad qquad sin cos tan log ln exp max min'
).split(' ');

const languageOptions: Completion[] = FENCE_LANGUAGES.map((label) => ({ label, type: 'keyword' }));
const texOptions: Completion[] = TEX_COMMANDS.map((name) => ({ label: `\\${name}`, type: 'function' }));

/** After an opening fence: ```lang */
export const fenceLanguageSource: CompletionSource = (context) => {
  const line = context.state.doc.lineAt(context.pos);
  const before = line.text.slice(0, context.pos - line.from);
  const m = /^\s{0,3}(`{3,}|~{3,})([\w-]*)$/.exec(before);
  if (!m) return null;
  return { from: context.pos - m[2]!.length, options: languageOptions, validFor: /^[\w-]*$/ };
};

/** True when `pos` is inside $...$ on its line or inside a $$ ... $$ block. */
function insideMath(context: CompletionContext): boolean {
  const { doc } = context.state;
  const line = doc.lineAt(context.pos);
  const before = line.text.slice(0, context.pos - line.from).replace(/\\\$/g, '');
  if ((before.match(/\$/g)?.length ?? 0) % 2 === 1) return true;
  let open = false;
  for (let n = 1; n < line.number; n++) {
    const text = doc.line(n).text.trim();
    if (text.startsWith('$$') && !(text.length > 2 && text.endsWith('$$'))) open = !open;
  }
  return open;
}

/** \command inside math. */
export const texCommandSource: CompletionSource = (context) => {
  const word = context.matchBefore(/\\[A-Za-z]*/);
  if (!word || (word.from === word.to && !context.explicit) || !insideMath(context)) return null;
  return { from: word.from, options: texOptions, validFor: /^\\[A-Za-z]*$/ };
};

/** Heading ids of the document, in order, without duplicates. */
export function headingAnchors(text: string): string[] {
  const ids = new Set<string>();
  let fenced = false;
  for (const line of text.split('\n')) {
    if (/^\s{0,3}(`{3,}|~{3,})/.test(line)) fenced = !fenced;
    if (fenced) continue;
    const m = /^\s{0,3}#{1,6}\s+(.*?)\s*#*\s*$/.exec(line);
    if (!m) continue;
    const id = slugify(m[1]!.replace(/[*_`~]/g, ''));
    if (id) ids.add(id);
  }
  return [...ids];
}

/** [text](#anchor) */
export const headingAnchorSource: CompletionSource = (context): CompletionResult | null => {
  const m = context.matchBefore(/\]\(#[^\s)]*/);
  if (!m) return null;
  const options = headingAnchors(context.state.doc.toString()).map((id) => ({ label: id, type: 'constant' }));
  return { from: m.from + 3, options, validFor: /^[^\s)]*$/ };
};

let emojiOptions: Completion[] | null = null;

/**
 * :name: emoji shortcodes, after a colon and two characters of the name (a colon alone is too common), when the
 * colon does not follow a letter, a digit or another colon. Picking
 * one inserts the shortcode, which the preview shows as the emoji (the file stays plain text).
 */
export const emojiSource: CompletionSource = (context) => {
  const m = context.matchBefore(/:[a-z0-9_+-]*/);
  if (!m || (m.to - m.from < 3 && !context.explicit)) return null;
  // Not right after a letter, a digit or another colon (10:30, Note:, std::vector).
  if (m.from > 0) {
    const before = context.state.doc.sliceString(m.from - 1, m.from).charCodeAt(0);
    if (isWordChar(before) || before === 0x3a) return null;
  }
  if (insideMath(context)) return null;
  emojiOptions ??= Object.entries(EMOJI).map(([name, char]) => ({
    label: `:${name}:`,
    detail: char,
    type: 'text',
  }));
  return { from: m.from, options: emojiOptions, validFor: /^:[a-z0-9_+-]*:?$/ };
};

export function markdownCompletion(): Extension {
  return autocompletion({
    override: [fenceLanguageSource, texCommandSource, headingAnchorSource, emojiSource, docPathSource],
    icons: false,
  });
}
