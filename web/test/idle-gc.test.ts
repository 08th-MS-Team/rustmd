import { describe, expect, it } from 'vitest';
import { exposedGc, GC_IDLE_MS, GC_WORK_MS, IdleGc } from '../src/worker/idle-gc';

function setup(withGc = true) {
  let gcs = 0;
  let nextId = 1;
  const timers = new Map<number, { fn: () => void; ms: number }>();
  const idle = new IdleGc({
    gc: withGc ? () => void gcs++ : undefined,
    setTimer: (fn, ms) => {
      const id = nextId++;
      timers.set(id, { fn, ms });
      return id;
    },
    clearTimer: (id) => void timers.delete(id as number),
  });
  return {
    idle,
    timers,
    get gcs() {
      return gcs;
    },
    fireAll: () => {
      const list = [...timers.values()];
      timers.clear();
      for (const t of list) t.fn();
    },
  };
}

describe('IdleGc', () => {
  it('collects once the worker has been idle after heavy work', () => {
    const t = setup();
    t.idle.note(GC_WORK_MS + 1);
    expect([...t.timers.values()].map((x) => x.ms)).toEqual([GC_IDLE_MS]);
    t.fireAll();
    expect(t.gcs).toBe(1);
  });

  it('adds up small requests and waits until they stop', () => {
    const t = setup();
    for (let i = 0; i < 9; i++) t.idle.note(GC_WORK_MS / 10);
    expect(t.timers.size).toBe(0);
    t.idle.note(GC_WORK_MS / 10);
    t.idle.note(GC_WORK_MS / 10);
    // A new request restarts the wait: only one timer is pending.
    expect(t.timers.size).toBe(1);
    t.fireAll();
    expect(t.gcs).toBe(1);
    // The count starts again after a GC.
    t.idle.note(GC_WORK_MS - 1);
    expect(t.timers.size).toBe(0);
  });

  it('does nothing without an exposed gc()', () => {
    const t = setup(false);
    t.idle.note(10 * GC_WORK_MS);
    expect(t.timers.size).toBe(0);
  });
});

describe('exposedGc', () => {
  it('finds gc only when it is a function and asks for the memory-reducing GC', () => {
    const calls: unknown[] = [];
    exposedGc({ gc: (o: unknown) => void calls.push(o) })?.();
    expect(calls).toEqual([{ type: 'major', execution: 'sync', flavor: 'last-resort' }]);
    expect(exposedGc({})).toBeUndefined();
    expect(exposedGc({ gc: 1 })).toBeUndefined();
  });
});
