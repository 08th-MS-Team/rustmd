import { describe, expect, it } from 'vitest';
import type { RenderError, RenderResult } from '../src/protocol';
import { GC_WORK_MS } from '../src/worker/idle-gc';
import { createMarkdown } from '../src/worker/markdown';
import { FORGET_GC_LINES, RenderTabs } from '../src/worker/render-tabs';

function setup() {
  const work: number[] = [];
  const md = createMarkdown();
  const tabs = new RenderTabs(
    md,
    (ms) => void work.push(ms),
    () => 0,
  );
  let seq = 0;
  const render = (text: string, outlineOnly = false) =>
    tabs.handle({ type: 'render', seq: ++seq, tabId: 1, text, ...(outlineOnly ? { outlineOnly } : {}) })!
      .message as RenderResult;
  return { md, tabs, work, render };
}

describe('RenderTabs', () => {
  it('answers an outline-only request with headings and no blocks, and forgets the parsed state', () => {
    const { tabs, render } = setup();
    render('# A\n\ntext\n');
    expect(tabs.hasDoc(1)).toBe(true);
    const r = render('# A\n\n## B\n', true);
    expect(r.outlineOnly).toBe(true);
    expect(r.prefix + r.suffix + r.blocks.offsets.length).toBe(1); // no blocks: one offset, nothing kept
    expect(r.headings?.map((h) => h.text)).toEqual(['A', 'B']);
    expect(tabs.hasDoc(1)).toBe(false);
  });

  it('renders everything from scratch after an outline-only answer, and reports unchanged headings as null', () => {
    const { render } = setup();
    render('# A\n', true);
    const r = render('# A\n\npara\n');
    expect(r.prefix).toBe(0);
    expect(r.suffix).toBe(0);
    expect(r.blocks.offsets.length - 1).toBe(2);
    expect(r.headings).toBeNull(); // the same headings as the outline-only answer
  });

  it('notes extra GC work when a long document is forgotten', () => {
    const { tabs, work, render } = setup();
    render('x\n'.repeat(FORGET_GC_LINES));
    work.length = 0;
    tabs.handle({ type: 'forget', tabId: 1 });
    expect(work).toEqual([GC_WORK_MS]);
    expect(tabs.hasDoc(1)).toBe(false);
    tabs.handle({ type: 'forget', tabId: 1 }); // nothing left: no work
    expect(work).toEqual([GC_WORK_MS]);
  });

  it('answers an exception with an error and drops the tab, so the next render starts clean', () => {
    const { md, tabs, render } = setup();
    render('# A\n');
    const parse = md.parse.bind(md);
    md.parse = () => {
      throw new Error('boom');
    };
    const failed = tabs.handle({ type: 'render', seq: 9, tabId: 1, text: '# A\n\nmore\n' })!.message as RenderError;
    expect(failed).toEqual({ type: 'error', seq: 9, tabId: 1, message: 'Error: boom' });
    expect(tabs.hasDoc(1)).toBe(false);
    md.parse = parse;
    const r = render('# A\n\nmore\n');
    expect(r.type).toBe('result');
    expect(r.prefix + r.suffix).toBe(0);
  });
});
