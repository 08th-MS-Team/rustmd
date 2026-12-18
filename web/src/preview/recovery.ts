// What to do when rendering a tab fails (an exception in the worker or while applying a patch, design doc 6.4):
// the tab's state is dropped and its whole text rendered again once; a second failure in a row gives up until
// the next edit, so a document that always fails does not loop.

/** Renders from scratch after a failure, per tab, before giving up. */
export const MAX_RENDER_RETRIES = 1;

export class RenderFailures {
  private readonly counts = new Map<number, number>();

  /** A render of `tabId` failed. Returns true to render it again from scratch, false to give up. */
  failed(tabId: number): boolean {
    const n = (this.counts.get(tabId) ?? 0) + 1;
    this.counts.set(tabId, n);
    return n <= MAX_RENDER_RETRIES;
  }

  /** A render of `tabId` reached the screen, or the user edited it after giving up: retries are allowed again. */
  reset(tabId: number): void {
    this.counts.delete(tabId);
  }

  /** Whether the last renders of `tabId` failed and no retry is left. */
  gaveUp(tabId: number): boolean {
    return (this.counts.get(tabId) ?? 0) > MAX_RENDER_RETRIES;
  }
}
