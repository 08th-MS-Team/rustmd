import { describe, expect, it } from 'vitest';
import { MAX_RENDER_RETRIES, RenderFailures } from '../src/preview/recovery';

describe('RenderFailures', () => {
  it('retries once, then gives up until reset', () => {
    expect(MAX_RENDER_RETRIES).toBe(1);
    const f = new RenderFailures();
    expect(f.gaveUp(1)).toBe(false);
    expect(f.failed(1)).toBe(true);
    expect(f.gaveUp(1)).toBe(false);
    expect(f.failed(1)).toBe(false);
    expect(f.gaveUp(1)).toBe(true);
    f.reset(1);
    expect(f.gaveUp(1)).toBe(false);
    expect(f.failed(1)).toBe(true);
  });

  it('counts each tab on its own', () => {
    const f = new RenderFailures();
    f.failed(1);
    f.failed(1);
    expect(f.gaveUp(1)).toBe(true);
    expect(f.gaveUp(2)).toBe(false);
    expect(f.failed(2)).toBe(true);
  });
});
