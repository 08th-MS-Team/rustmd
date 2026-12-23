import { describe, expect, it } from 'vitest';
import { WheelSteps } from '../src/wheel-zoom';

describe('WheelSteps', () => {
  it('takes one step per notch of a mouse wheel', () => {
    const w = new WheelSteps();
    expect([100, 100, 66.7, -100].map((d, i) => w.add(d, i * 20))).toEqual([-1, -1, -1, 1]);
  });

  it('adds up the small movements of a pinch', () => {
    const w = new WheelSteps();
    const steps = Array.from({ length: 20 }, (_, i) => w.add(-4, i * 16));
    expect(steps.filter((s) => s !== 0)).toEqual([1, 1]); // 80 pixels, not 20 steps
  });

  it('starts over after a pause and when the direction changes', () => {
    const w = new WheelSteps();
    expect(w.add(-20, 0)).toBe(0);
    expect(w.add(-20, 1000)).toBe(0);
    expect(w.add(20, 1016)).toBe(0);
    expect(w.add(20, 1032)).toBe(-1);
  });
});
