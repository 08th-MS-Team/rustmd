// Two-way scroll synchronisation between the editor and the preview (design doc 6.3).

export interface SyncPane {
  /** Element whose `scroll` events are observed and whose `scrollTop` is set. */
  scroller(): HTMLElement | null;
  /** Fractional 0-based source line at the top of the viewport. */
  topLine(): number;
  /** Scrolls so that the source line is at the top of the viewport. `settle`: see `Preview.scrollToLine`. */
  scrollToLine(line: number, settle?: boolean): void;
  /**
   * false while the view mode hides the pane (display: none). A hidden pane can be neither measured nor scrolled,
   * so the panes are not synchronised meanwhile; the view mode aligns it when it is shown again. Default: shown.
   */
  shown?(): boolean;
}

/** A programmatic scroll produces scroll events on the target pane; they are ignored for this long. */
const ECHO_MS = 120;

export class ScrollSync {
  enabled = true;
  private readonly ignoreUntil = [0, 0];
  private readonly pending = [false, false];

  constructor(private readonly panes: readonly [SyncPane, SyncPane]) {}

  /** Call from the scroll handler of pane `index` (0 = editor, 1 = preview). */
  scrolled(index: 0 | 1): void {
    if (!this.enabled || performance.now() < this.ignoreUntil[index]! || this.pending[index]) return;
    if (!this.bothShown()) return;
    this.pending[index] = true;
    requestAnimationFrame(() => {
      this.pending[index] = false;
      if (this.enabled) this.follow(index);
    });
  }

  /** Ignores scroll events of both panes for a moment (after both were positioned explicitly). */
  suppress(): void {
    const until = performance.now() + ECHO_MS;
    this.ignoreUntil[0] = until;
    this.ignoreUntil[1] = until;
  }

  private bothShown(): boolean {
    return (this.panes[0].shown?.() ?? true) && (this.panes[1].shown?.() ?? true);
  }

  /**
   * Positions the preview after the render that filled it. While it was empty it could not follow the editor, so
   * if the user has scrolled the editor away from `opened` (the line the document was opened at) meanwhile, it goes
   * to the editor's line, else to `opened`.
   */
  placePreview(opened: number | undefined): void {
    const [editor, preview] = this.panes;
    if (this.enabled && this.bothShown() && Math.abs(editor.topLine() - (opened ?? 0)) >= 1) {
      // The editor's scroll events stay on: one that is still on its way to `opened` brings the preview along.
      this.follow(0, true);
    } else if (opened !== undefined) {
      this.suppress();
      preview.scrollToLine(opened, true);
    }
  }

  /** Aligns the other pane with pane `index` now. */
  follow(index: 0 | 1, settle = false): void {
    const other = index === 0 ? 1 : 0;
    // One pane hidden: following would only measure an element that has no layout (all offsets 0) and, for the
    // editor, move it from where the user just put it (an outline jump in "editor only").
    if (!this.bothShown()) return;
    const source = this.panes[index].scroller();
    const target = this.panes[other].scroller();
    if (!source || !target) return;
    this.ignoreUntil[other] = performance.now() + ECHO_MS;
    const max = source.scrollHeight - source.clientHeight;
    if (max <= 0 || source.scrollTop <= 0) {
      target.scrollTop = 0;
    } else if (source.scrollTop >= max - 1) {
      // Both panes reach their end together even when the line mapping would stop short.
      target.scrollTop = target.scrollHeight - target.clientHeight;
    } else {
      this.panes[other].scrollToLine(this.panes[index].topLine(), settle);
    }
  }
}
