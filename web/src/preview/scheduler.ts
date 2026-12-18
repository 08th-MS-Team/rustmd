// Decides when to send the document to the render worker (adaptive debounce, one request in flight).

export interface SchedulerHost {
  /** Starts a render; must call `done()` on the scheduler when the result has been applied. */
  start(): void;
  now(): number;
  setTimer(fn: () => void, ms: number): void;
}

/** Below this cost a render is started without waiting. */
export const IMMEDIATE_COST_MS = 100;
export const MAX_DELAY_MS = 150;

export function debounceDelay(lastCostMs: number): number {
  return lastCostMs < IMMEDIATE_COST_MS ? 0 : Math.min(MAX_DELAY_MS, Math.round(lastCostMs));
}

export class RenderScheduler {
  private busy = false;
  private dirty = false;
  private timer = false;
  private changedAt = 0;
  private inputAt = 0;
  private lastCost = 0;
  private waiters: (() => void)[] = [];

  constructor(private readonly host: SchedulerHost) {}

  /** The document changed. */
  invalidate(): void {
    if (!this.dirty) {
      this.dirty = true;
      this.changedAt = this.host.now();
    }
    this.schedule();
  }

  /** A different document was loaded: abandon the render in flight (its result will be dropped) and timing history. */
  reset(): void {
    this.busy = false;
    this.lastCost = 0;
  }

  /** The tab was closed: nothing will be rendered any more, so whoever waits in `whenIdle()` is let go. */
  dispose(): void {
    this.busy = false;
    this.dirty = false;
    const waiters = this.waiters;
    this.waiters = [];
    for (const w of waiters) w();
  }

  /**
   * The render started by `host.start()` is on screen. `costMs` is what a typical re-render costs (the worker
   * time; the one-off cost of filling an empty preview is deliberately not counted) and drives the debounce.
   * Returns ms since the change that triggered the render.
   */
  done(costMs: number): number {
    this.busy = false;
    this.lastCost = costMs;
    const elapsed = this.host.now() - this.inputAt;
    if (this.dirty) this.schedule();
    this.settle();
    return elapsed;
  }

  /** Resolves once every change so far is rendered and on screen. */
  whenIdle(): Promise<void> {
    if (this.idle) return Promise.resolve();
    return new Promise((resolve) => this.waiters.push(resolve));
  }

  private get idle(): boolean {
    return !this.busy && !this.dirty && !this.timer;
  }

  private settle(): void {
    if (!this.idle || this.waiters.length === 0) return;
    const waiters = this.waiters;
    this.waiters = [];
    for (const w of waiters) w();
  }

  private schedule(): void {
    if (this.busy || this.timer) return;
    this.timer = true;
    this.host.setTimer(() => {
      this.timer = false;
      if (this.busy || !this.dirty) {
        this.settle();
        return;
      }
      this.dirty = false;
      this.busy = true;
      this.inputAt = this.changedAt;
      this.host.start();
    }, debounceDelay(this.lastCost));
  }
}
