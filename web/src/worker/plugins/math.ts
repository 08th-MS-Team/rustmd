// $inline$, $$display$$ and ```math blocks. The worker only marks them up as pending placeholders
// (`.math.md-pending`, source as text); KaTeX runs on the main thread for visible blocks first
// (design doc 6.4 "viewport priority"), which keeps huge documents with many formulas responsive.
import type { MarkdownIt, StateBlock, StateInline } from 'markdown-it';

const escape = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

export function mathPlaceholder(tex: string, display: boolean): string {
  return display
    ? `<div class="math math-display md-pending">${escape(tex)}</div>\n`
    : `<span class="math md-pending">${escape(tex)}</span>`;
}

function isSpace(c: number): boolean {
  return c === 0x20 || c === 0x09 || c === 0x0a;
}

function inlineMath(state: StateInline, silent: boolean): boolean {
  const src = state.src;
  const start = state.pos;
  if (src.charCodeAt(start) !== 0x24 /* $ */) return false;
  const display = src.charCodeAt(start + 1) === 0x24;
  const open = display ? 2 : 1;
  if (start + open >= state.posMax) return false;
  const first = src.charCodeAt(start + open);
  if (!display && isSpace(first)) return false;

  let pos = start + open;
  while (pos < state.posMax) {
    const c = src.charCodeAt(pos);
    if (c === 0x5c /* \ */) {
      pos += 2;
      continue;
    }
    if (c === 0x24) {
      if (display) {
        if (src.charCodeAt(pos + 1) === 0x24) break;
      } else if (!isSpace(src.charCodeAt(pos - 1))) {
        // "$5 and $10" is not math: the closing $ must not be followed by a digit.
        const next = src.charCodeAt(pos + 1);
        if (!(next >= 0x30 && next <= 0x39)) break;
      }
    }
    pos++;
  }
  if (pos >= state.posMax) return false;
  const content = src.slice(start + open, pos);
  if (content.trim() === '') return false;
  if (!silent) {
    const token = state.push('math_inline', 'math', 0);
    token.content = content;
    token.markup = display ? '$$' : '$';
  }
  state.pos = pos + open;
  return true;
}

function blockMath(state: StateBlock, startLine: number, endLine: number, silent: boolean): boolean {
  let pos = state.bMarks[startLine]! + state.tShift[startLine]!;
  let max = state.eMarks[startLine]!;
  if (state.sCount[startLine]! - state.blkIndent >= 4) return false;
  if (state.src.slice(pos, pos + 2) !== '$$') return false;
  if (silent) return true;

  pos += 2;
  let first = state.src.slice(pos, max);
  let last = '';
  let next = startLine;
  let found = false;
  if (first.trim().endsWith('$$')) {
    // $$ ... $$ on one line
    first = first.trim().slice(0, -2).trim();
    found = true;
  }
  while (!found) {
    next++;
    if (next >= endLine) break;
    pos = state.bMarks[next]! + state.tShift[next]!;
    max = state.eMarks[next]!;
    if (pos < max && state.tShift[next]! < state.blkIndent) break;
    const line = state.src.slice(pos, max);
    if (line.trim().endsWith('$$')) {
      last = line.trim().slice(0, -2).trim();
      found = true;
    }
  }
  if (!found) return false; // an unclosed $$ stays a paragraph

  state.line = next + 1;
  const token = state.push('math_block', 'math', 0);
  token.block = true;
  const middle = next > startLine + 1 ? state.getLines(startLine + 1, next, state.tShift[startLine]!, true) : '';
  token.content = [first, middle, last]
    .filter((s) => s.trim() !== '')
    .join('\n')
    .replace(/\n+$/, '');
  token.map = [startLine, state.line];
  token.markup = '$$';
  return true;
}

export function mathPlugin(md: MarkdownIt): void {
  md.inline.ruler.after('escape', 'math_inline', inlineMath);
  md.block.ruler.after('blockquote', 'math_block', blockMath, {
    alt: ['paragraph', 'reference', 'blockquote', 'list'],
  });
  md.renderer.rules.math_inline = (tokens, idx) => mathPlaceholder(tokens[idx]!.content, tokens[idx]!.markup === '$$');
  md.renderer.rules.math_block = (tokens, idx) => mathPlaceholder(tokens[idx]!.content, true);
}
