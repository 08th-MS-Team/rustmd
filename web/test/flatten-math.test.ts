// @vitest-environment jsdom
import katex from 'katex';
import { describe, expect, it } from 'vitest';
import { flattenMathOffsets } from '../src/export/flatten-math';

const render = (tex: string, displayMode = false) => {
  const div = document.createElement('div');
  div.innerHTML = katex.renderToString(tex, { displayMode, output: 'html' });
  return div;
};

/**
 * The offset of each child of every .vlist: its `top`, or after the rewrite its top margin. The margins between
 * neighbours collapse into their sum, so the flow returns to the start after each child (its bottom margin undoes
 * its top margin), and a child that kept its `top` starts there too.
 */
function placements(root: HTMLElement): number[][] {
  return Array.from(root.querySelectorAll<HTMLElement>('.vlist'), (vlist) =>
    Array.from(vlist.children as HTMLCollectionOf<HTMLElement>, (child) => {
      const top = parseFloat(child.style.marginTop || '0');
      expect(parseFloat(child.style.marginBottom || '0')).toBeCloseTo(-top, 6);
      return top + parseFloat(child.style.top || '0');
    }),
  );
}

describe('書き出しの数式の位置指定を余白に置き換える', () => {
  it('ずらした箱を余白で同じ位置に置き、位置指定を外す', () => {
    const root = render('\\frac{a+b}{c} + x_{i_j}^{k^2} + \\sum_{i=1}^{n} i^2', true);
    const before = placements(root);
    const withTop = () => Array.from(root.querySelectorAll<HTMLElement>('.vlist > span')).filter((s) => s.style.top);
    const offsetBoxes = withTop().length;
    expect(offsetBoxes).toBeGreaterThan(5);
    expect(flattenMathOffsets(root)).toBeGreaterThanOrEqual(offsetBoxes);
    expect(placements(root)).toEqual(before);
    expect(withTop()).toHaveLength(0);
    for (const box of root.querySelectorAll<HTMLElement>('.vlist > span[style*="margin-top"]')) {
      expect(box.style.position).toBe('static');
    }
  });

  it('絶対位置の部品を含む箱（伸びる括弧・\\cancel・アクセント）は、位置指定とずらしをそのまま残す', () => {
    const root = render('\\sqrt{\\frac{1}{2}} \\cancel{x} \\widehat{ABC} \\overleftarrow{AB} \\xrightarrow{abc}', true);
    const before = placements(root);
    flattenMathOffsets(root);
    expect(placements(root)).toEqual(before);
    const kept = Array.from(root.querySelectorAll<HTMLElement>('.vlist > span')).filter((s) => s.querySelector('svg'));
    expect(kept.length).toBeGreaterThan(0);
    for (const box of kept) expect(box.style.position).not.toBe('static');
  });

  it('ずらしが正の箱を含む .vlist は書き換えない', () => {
    const root = document.createElement('div');
    root.innerHTML =
      '<span class="katex"><span class="vlist"><span style="top:-1em">a</span><span style="top:0.5em">b</span></span></span>';
    const before = root.innerHTML;
    expect(flattenMathOffsets(root)).toBe(0);
    expect(root.innerHTML).toBe(before);
  });

  it('ずらしの無い演算子・括弧の位置指定を外し、少しでもずれたものは残す', () => {
    const root = render('\\left(\\sum x\\right) \\int_0^1 f', false);
    flattenMathOffsets(root);
    for (const box of root.querySelectorAll<HTMLElement>('.op-symbol, .delimcenter')) {
      const top = parseFloat(box.style.top || '0');
      expect(box.style.position === 'static').toBe(top === 0 && !box.style.top);
    }
  });

  it('数式が無ければ何もしない', () => {
    const root = document.createElement('div');
    root.innerHTML = '<p>text</p>';
    expect(flattenMathOffsets(root)).toBe(0);
    expect(root.innerHTML).toBe('<p>text</p>');
  });
});
