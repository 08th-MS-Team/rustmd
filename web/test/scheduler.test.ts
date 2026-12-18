import { describe, expect, it } from 'vitest';
import { debounceDelay, RenderScheduler } from '../src/preview/scheduler';

function setup() {
  let now = 0;
  let starts = 0;
  const timers: { fn: () => void; ms: number }[] = [];
  const s = new RenderScheduler({
    start: () => void starts++,
    now: () => now,
    setTimer: (fn, ms) => void timers.push({ fn, ms }),
  });
  return {
    s,
    timers,
    get starts() {
      return starts;
    },
    advance: (ms: number) => void (now += ms),
    fire: () => timers.shift()!.fn(),
  };
}

describe('debounceDelay', () => {
  it('is immediate for cheap renders and capped for slow ones', () => {
    expect(debounceDelay(5)).toBe(0);
    expect(debounceDelay(120)).toBe(120);
    expect(debounceDelay(900)).toBe(150);
  });
});

describe('RenderScheduler', () => {
  it('coalesces changes and keeps one render in flight', () => {
    const t = setup();
    t.s.invalidate();
    t.s.invalidate();
    expect(t.timers.length).toBe(1);
    t.fire();
    expect(t.starts).toBe(1);
    t.s.invalidate();
    expect(t.timers.length).toBe(0);
    t.advance(10);
    t.s.done(10);
    expect(t.timers.length).toBe(1);
    t.fire();
    expect(t.starts).toBe(2);
  });

  it('measures from the first unrendered change and adapts the delay', () => {
    const t = setup();
    t.s.invalidate();
    t.advance(3);
    t.fire();
    t.advance(120);
    expect(t.s.done(120)).toBe(123);
    t.s.invalidate();
    expect(t.timers[0]!.ms).toBe(120);
    t.s.reset();
  });

  it('lets whenIdle() waiters go when the tab is disposed mid-render', async () => {
    const t = setup();
    t.s.invalidate();
    t.fire();
    let resolved = false;
    const idle = t.s.whenIdle().then(() => void (resolved = true));
    await Promise.resolve();
    expect(resolved).toBe(false);
    t.s.dispose();
    await idle;
    expect(resolved).toBe(true);
  });

  it('keeps waiters waiting through a retry started before done()', async () => {
    // main.ts after a failed render: invalidate() (retry from scratch), then done(0).
    const t = setup();
    t.s.invalidate();
    t.fire();
    let resolved = false;
    void t.s.whenIdle().then(() => void (resolved = true));
    t.s.invalidate();
    t.s.done(0);
    await Promise.resolve();
    expect(resolved).toBe(false);
    t.fire();
    expect(t.starts).toBe(2);
    t.s.done(5);
    await Promise.resolve();
    expect(resolved).toBe(true);
  });
});
