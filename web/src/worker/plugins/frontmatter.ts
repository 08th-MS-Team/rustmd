// YAML front matter (--- ... --- at the very top) is parsed as one hidden block.
import type { MarkdownIt, StateBlock } from 'markdown-it';

function frontMatter(state: StateBlock, startLine: number, endLine: number, silent: boolean): boolean {
  if (startLine !== 0 || state.blkIndent !== 0 || (state.env as { noFrontMatter?: boolean }).noFrontMatter)
    return false;
  const line = (n: number) => state.src.slice(state.bMarks[n]! + state.tShift[n]!, state.eMarks[n]!).trimEnd();
  if (line(0) !== '---') return false;
  let next = 1;
  while (next < endLine && line(next) !== '---' && line(next) !== '...') next++;
  if (next >= endLine) return false;
  if (silent) return true;
  const token = state.push('front_matter', '', 0);
  token.hidden = true;
  token.block = true;
  token.map = [0, next + 1];
  state.line = next + 1;
  return true;
}

export function frontMatterPlugin(md: MarkdownIt): void {
  md.block.ruler.before('table', 'front_matter', frontMatter);
  md.renderer.rules.front_matter = () => '';
}
