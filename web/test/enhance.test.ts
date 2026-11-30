// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest';

vi.mock('../src/ext/math', () => ({
  isMathReady: () => true,
  loadMath: () => Promise.resolve(),
  renderMathElement: (el: HTMLElement) => el.classList.remove('md-pending'),
}));
vi.mock('../src/ext/diagram', () => ({ renderDiagramElement: () => Promise.resolve() }));

const { BACKGROUND_LIMIT, Enhancer } = await import('../src/ext/enhance');

function pending(n: number): HTMLElement[] {
  return Array.from({ length: n }, () => {
    const el = document.createElement('span');
    el.className = 'math md-pending';
    document.body.append(el);
    return el;
  });
}
const isPending = (els: HTMLElement[]) => els.map((el) => el.classList.contains('md-pending'));

function setup(els: HTMLElement[], near: () => HTMLElement[]) {
  const frames: (() => void)[] = [];
  const idles: (() => void)[] = [];
  const e = new Enhancer(
    near,
    () => els.filter((el) => el.classList.contains('md-pending')),
    (cb) => frames.push(cb),
    (cb) => idles.push(cb),
  );
  return { e, frames, idles };
}

describe('Enhancer', () => {
  it('renders what is near the viewport first, and the rest of a small document in idle time', () => {
    const els = pending(4);
    const { e, frames, idles } = setup(els, () => els.slice(0, 1));
    e.add(els);
    frames.shift()!();
    expect(isPending(els)).toEqual([false, true, true, true]);
    idles.shift()!();
    expect(isPending(els)).toEqual([false, false, false, false]);
  });

  it('leaves a large document to the viewport', () => {
    const els = pending(BACKGROUND_LIMIT + 10);
    let near = els.slice(0, 1);
    const { e, frames, idles } = setup(els, () => near);
    e.add(els);
    frames.shift()!();
    idles.shift()!();
    expect(isPending(els).filter((p) => !p)).toHaveLength(1);

    near = els.slice(10, 12); // scrolled
    e.kick();
    e.kick(); // coalesced into one frame
    expect(frames).toHaveLength(1);
    frames.shift()!();
    expect(isPending(els).filter((p) => !p)).toHaveLength(3);
    expect(els[11]!.classList.contains('md-pending')).toBe(false);
  });
});
