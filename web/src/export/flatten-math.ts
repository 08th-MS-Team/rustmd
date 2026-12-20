// Fewer positioned boxes in exported math (design doc 6.8). Chromium's printing costs grow with pages x
// positioned (or clipping) boxes, and KaTeX places most pieces of a formula with `position: relative; top: X`
// on the children of a `.vlist`. Those children are blocks of zero height stacked in the same spot, so each
// one can be moved by margins instead: `margin-top: X` puts it where the offset put it, and
// `margin-bottom: -X` brings the next child back to the start. The two margins between neighbours collapse
// into their sum (one is positive and one negative, as every X in a .vlist is zero or negative), so each child
// lands on its own X, rounded once as before, without a positioned box. A .vlist with a positive X is left alone.
//
// A child with an absolutely positioned piece inside (KaTeX draws stretchy delimiters, \cancel, wide accents
// and arrows as absolute SVG; \llap, \rlap, \clap, braces and equation tags too) is what that piece is placed
// against, so it keeps its positioning. It starts from the same place as before, so its offset is unchanged.

/** KaTeX's absolutely positioned pieces (katex.css). */
const ABSOLUTE =
  'svg, .clap > .katex-inner, .llap > .katex-inner, .rlap > .katex-inner, .halfarrow-left, .halfarrow-right, ' +
  '.brace-left, .brace-center, .brace-right, .cd-label-left, .cd-label-right, .katex-tag';

const EM = /^(-?\d*\.?\d+)em$/;

/** The `top` of a box in em (0 when it has none); null when it is not written in em. */
function topEm(box: HTMLElement): number | null {
  const match = EM.exec(box.style.top || '0em');
  return match ? Number(match[1]) : null;
}

/** Rewrites KaTeX's offset boxes under `root` to static boxes moved by margins. Returns how many it rewrote. */
export function flattenMathOffsets(root: ParentNode): number {
  let rewritten = 0;
  for (const vlist of root.querySelectorAll<HTMLElement>('.katex .vlist')) {
    const children = Array.from(vlist.children).filter(
      (child): child is HTMLElement => child instanceof HTMLElement && child.tagName === 'SPAN',
    );
    const tops = children.map(topEm);
    if (tops.some((top) => top === null || top > 0)) continue;
    children.forEach((child, i) => {
      if (child.querySelector(ABSOLUTE)) return;
      const top = tops[i]!;
      child.style.top = '';
      child.style.position = 'static';
      if (top !== 0) {
        child.style.marginTop = `${top}em`;
        child.style.marginBottom = `${-top}em`;
      }
      rewritten++;
    });
  }
  // Boxes positioned without an offset (KaTeX writes `top:0em` on small operators and centered delimiters).
  for (const box of root.querySelectorAll<HTMLElement>('.katex :is(.op-symbol, .delimcenter)')) {
    if (topEm(box) !== 0 || box.querySelector(ABSOLUTE)) continue;
    box.style.top = '';
    box.style.position = 'static';
    rewritten++;
  }
  return rewritten;
}
