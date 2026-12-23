// Ctrl+wheel zoom (design doc 6.10): turns the wheel's movement into zoom steps.

/** Movement for one step. A notch of a mouse wheel is about 100 (less with display scaling), so it is one step. */
const STEP = 30;
/** After a pause this long (ms) a new gesture starts. */
const PAUSE = 400;

/**
 * Adds up small movements: a pinch on a touchpad arrives as many ctrl+wheel events of a few pixels each, and one
 * step per event would run through all zoom levels at once.
 */
export class WheelSteps {
  private sum = 0;
  private last = -Infinity;

  /** Direction to zoom for this event: 1 in, -1 out, 0 not yet. `time` in ms. */
  add(deltaY: number, time: number): number {
    if (time - this.last > PAUSE || deltaY * this.sum < 0) this.sum = 0;
    this.last = time;
    this.sum += deltaY;
    if (Math.abs(this.sum) < STEP) return 0;
    const direction = this.sum < 0 ? 1 : -1;
    this.sum = 0;
    return direction;
  }
}
