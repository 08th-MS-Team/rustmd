import { describe, expect, it } from 'vitest';
import { LoadProbe } from '../src/load-probe';

// A fake clock and frame queue: each `tick(ms)` advances time and runs the pending frame callback.
function setup() {
  let now = 0;
  let pending: ((t: number) => void) | null = null;
  const probe = new LoadProbe(
    () => now,
    (cb) => {
      pending = cb;
      return 1;
    },
    () => (pending = null),
  );
  const tick = (ms: number) => {
    now += ms;
    const cb = pending;
    pending = null;
    cb?.(now);
  };
  const advance = (ms: number) => (now += ms);
  return { probe, tick, advance };
}

describe('LoadProbe', () => {
  it('reports the first frame, the completion time and the longest gap between frames', () => {
    const { probe, tick, advance } = setup();
    probe.begin(1);
    tick(40); // first frame: the editor shows the text
    tick(16);
    tick(250); // the UI thread was blocked for 250 ms
    tick(16);
    advance(30);
    expect(probe.finish(1)).toEqual({ editableMs: 40, previewMs: 352, maxStallMs: 250 });
  });

  it('counts the time since the last frame when the preview completes before any frame', () => {
    const { probe, advance } = setup();
    probe.begin(1);
    advance(500);
    expect(probe.finish(1)).toEqual({ editableMs: 500, previewMs: 500, maxStallMs: 500 });
  });

  it('ignores other tabs and reports once', () => {
    const { probe, tick } = setup();
    probe.begin(2);
    tick(10);
    expect(probe.finish(1)).toBeNull();
    expect(probe.finish(2)).not.toBeNull();
    expect(probe.finish(2)).toBeNull();
  });

  it('stops the frame loop when the measured tab is closed', () => {
    let frames = 0;
    let pending: (() => void) | null = null;
    const probe = new LoadProbe(
      () => 0,
      (cb) => {
        pending = () => {
          frames++;
          cb(0);
        };
        return 1;
      },
      () => (pending = null),
    );
    probe.begin(1);
    probe.cancel(2); // another tab: still measuring
    expect(pending).not.toBeNull();
    probe.cancel(1);
    expect(pending).toBeNull();
    expect(frames).toBe(0);
    expect(probe.finish(1)).toBeNull();
  });
});
