// Post-processing of preview blocks that is too expensive to do for a whole document at once
// (KaTeX, Mermaid). Placeholders carry the class `md-pending`. Blocks in and near the viewport are
// processed first, when they come near it (scrolling, switching tabs, new blocks). The rest is done in
// idle time only for documents with few placeholders, so switching to a tab finds them done; in a large
// document rendering every formula made its DOM several times larger than the rest of the preview, so
// there they wait until scrolled to (design doc 6.7). Export renders whatever is still pending itself.
import { renderDiagramElement } from './diagram';
import { isMathReady, loadMath, renderMathElement } from './math';

/** Supplies the pending elements in or near the viewport. */
export type VisibleProvider = () => Iterable<HTMLElement>;
/** Supplies all pending elements of the document (document order). */
export type AllProvider = () => ArrayLike<HTMLElement>;

/** Documents with at most this many placeholders are completed in idle time. */
export const BACKGROUND_LIMIT = 500;
const SLICE_MS = 8;

const defaultIdle: (cb: () => void) => void =
  typeof requestIdleCallback === 'function'
    ? (cb) => void requestIdleCallback(cb, { timeout: 500 })
    : (cb) => void setTimeout(cb, 16);

export class Enhancer {
  private queued = false;
  private idleQueued = false;
  /** Formulas seen before KaTeX finished loading; looked at again once it has. */
  private mathWaiting = false;

  constructor(
    private readonly visible: VisibleProvider,
    private readonly all: AllProvider = () => [],
    private readonly nextFrame: (cb: () => void) => void = (cb) => void requestAnimationFrame(cb),
    private readonly idle: (cb: () => void) => void = defaultIdle,
  ) {}

  /** Newly inserted placeholders: those near the viewport are processed on the next frame. */
  add(elements: Iterable<HTMLElement>): void {
    void elements;
    this.kick();
  }

  /** The viewport moved (or the preview was shown): process what is now near it. */
  kick(): void {
    if (this.queued) return;
    this.queued = true;
    this.nextFrame(() => {
      this.queued = false;
      for (const el of this.visible()) this.process(el);
      this.scheduleIdle();
    });
  }

  private scheduleIdle(): void {
    if (this.idleQueued) return;
    this.idleQueued = true;
    this.idle(() => {
      this.idleQueued = false;
      const pending = this.all();
      if (pending.length === 0 || pending.length > BACKGROUND_LIMIT) return;
      const t0 = performance.now();
      let i = 0;
      for (; i < pending.length && performance.now() - t0 < SLICE_MS; i++) this.process(pending[i]!);
      if (i < pending.length || this.mathWaiting) this.scheduleIdle();
    });
  }

  private process(el: HTMLElement): void {
    if (!el.isConnected || !el.classList.contains('md-pending')) return;
    if (el.classList.contains('math')) {
      if (isMathReady()) {
        renderMathElement(el);
        return;
      }
      if (this.mathWaiting) return;
      this.mathWaiting = true;
      loadMath().then(
        () => {
          this.mathWaiting = false;
          this.kick();
        },
        (e: unknown) => {
          this.mathWaiting = false;
          console.error(e);
        },
      );
    } else if (el.classList.contains('mermaid')) {
      // Rendered one after another by diagram.ts (it marks the element busy until done).
      void renderDiagramElement(el);
    } else {
      el.classList.remove('md-pending');
    }
  }
}
