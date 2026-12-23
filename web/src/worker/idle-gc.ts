// Full GC in the worker once it has gone quiet after heavy parsing (design doc 6.4).
//
// The worker allocates nothing while idle, so V8 never starts a major GC on its own and the token
// stream garbage of the last big parse (about half the memory of a 10 MB document) stays committed.
// WebView2 is started with --js-flags=--expose-gc (web_host.rs), which gives the worker `gc()`.
// Without it (headless Chromium in check-preview, vitest) this does nothing.

/** Parse time since the last GC that makes an idle GC worth it (ms). It stands for the garbage left behind: a
 * 1 MB document takes 400-500 ms on a current laptop and leaves about 100 MB. */
export const GC_WORK_MS = 200;
/** How long the worker must stay idle before the GC (ms): long enough that the page has finished
 * building the preview of a large document, so the GC threads do not compete with it. */
export const GC_IDLE_MS = 5000;

export interface IdleGcDeps {
  gc: (() => void) | undefined;
  setTimer: (fn: () => void, ms: number) => unknown;
  clearTimer: (handle: unknown) => void;
}

export class IdleGc {
  private workMs = 0;
  private timer: unknown = null;

  constructor(private readonly deps: IdleGcDeps) {}

  /** Called after each request with the time it took (ms). */
  note(workMs: number): void {
    const { gc } = this.deps;
    if (!gc) return;
    this.workMs += workMs;
    if (this.timer !== null) {
      this.deps.clearTimer(this.timer);
      this.timer = null;
    }
    if (this.workMs < GC_WORK_MS) return;
    this.timer = this.deps.setTimer(() => {
      this.timer = null;
      this.workMs = 0;
      gc();
    }, GC_IDLE_MS);
  }
}

/**
 * The worker's `gc()` when the engine exposes it. A plain `gc()` frees the garbage but keeps most of
 * the freed heap committed; the last-resort flavour is the memory-reducing GC that V8 runs on a
 * low-memory notification (several rounds, then the empty pages go back to the OS).
 */
export function exposedGc(scope: object): (() => void) | undefined {
  const gc = (scope as { gc?: unknown }).gc;
  if (typeof gc !== 'function') return undefined;
  const options = { type: 'major', execution: 'sync', flavor: 'last-resort' };
  return () => (gc as (o: typeof options) => void)(options);
}
