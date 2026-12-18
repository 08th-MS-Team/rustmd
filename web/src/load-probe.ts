// How opening a document feels (design doc 6.4), measured from `doc.open`: until the editor shows the text
// (first frame), until the whole preview is applied (`render.done`), and the longest gap between frames
// meanwhile — input waits that long. The host writes the result to the log (perf-probe reads it).

export interface LoadTimes {
  editableMs: number;
  previewMs: number;
  maxStallMs: number;
}

export class LoadProbe {
  private tabId: number | null = null;
  private start = 0;
  private last = 0;
  private editable = -1;
  private maxGap = 0;
  private handle = 0;

  constructor(
    private readonly now: () => number = () => performance.now(),
    private readonly requestFrame: (cb: (t: number) => void) => number = (cb) => requestAnimationFrame(cb),
    private readonly cancelFrame: (handle: number) => void = (h) => cancelAnimationFrame(h),
  ) {}

  /** Starts measuring the load of `tabId` (replacing a measurement still running). */
  begin(tabId: number): void {
    this.cancelFrame(this.handle);
    this.tabId = tabId;
    this.start = this.last = this.now();
    this.editable = -1;
    this.maxGap = 0;
    this.handle = this.requestFrame(this.frame);
  }

  /** `tabId` was closed before its preview was complete: stop measuring (and the frame loop). */
  cancel(tabId: number): void {
    if (this.tabId !== tabId) return;
    this.cancelFrame(this.handle);
    this.tabId = null;
  }

  /** The preview of `tabId` is complete: the result, or null when that tab is not being measured. */
  finish(tabId: number): LoadTimes | null {
    if (this.tabId !== tabId) return null;
    this.cancelFrame(this.handle);
    this.tabId = null;
    const end = this.now();
    const gap = Math.max(this.maxGap, end - this.last);
    const round = (ms: number) => Math.round(ms);
    return {
      editableMs: round((this.editable < 0 ? end : this.editable) - this.start),
      previewMs: round(end - this.start),
      maxStallMs: round(gap),
    };
  }

  private readonly frame = (): void => {
    const t = this.now();
    this.maxGap = Math.max(this.maxGap, t - this.last);
    this.last = t;
    if (this.editable < 0) this.editable = t;
    this.handle = this.requestFrame(this.frame);
  };
}
