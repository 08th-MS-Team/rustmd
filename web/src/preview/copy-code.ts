// Copy button for code blocks in the preview (design doc 6.7). One button for every tab, laid over the <pre>
// under the mouse from outside the preview content: export, print and scroll sync never see it.

export interface CopyLabels {
  copy: string;
  copied: string;
  failed: string;
}

export interface CopyCodeOptions {
  /** Labels in the current UI language. */
  labels: () => CopyLabels;
  /** Writes text to the clipboard (tests replace it). */
  write?: (text: string) => Promise<void>;
}

/** Gap between the button and the corner of the code block, in px. */
const INSET = 6;
const FEEDBACK_MS = 1500;

/** The text a code block copies: what it shows, without the newline that ends every fenced block. */
export function codeText(pre: HTMLElement): string {
  return (pre.textContent ?? '').replace(/\r?\n$/, '');
}

async function writeClipboard(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
    return;
  } catch {
    // Not allowed without focus or permission: fall back to the selection-based copy.
  }
  const area = document.createElement('textarea');
  area.value = text;
  area.setAttribute('readonly', '');
  area.style.position = 'fixed';
  area.style.opacity = '0';
  document.body.append(area);
  area.select();
  const ok = document.execCommand('copy');
  area.remove();
  if (!ok) throw new Error('copy failed');
}

export class CopyCodeButton {
  readonly el: HTMLButtonElement;
  private target: HTMLElement | null = null;
  private resetTimer: ReturnType<typeof setTimeout> | undefined;

  constructor(
    private readonly host: HTMLElement,
    private readonly options: CopyCodeOptions,
  ) {
    const el = document.createElement('button');
    el.type = 'button';
    el.className = 'code-copy';
    // Mouse only: tabbing into it would take the focus away from the editor for a button that is not shown.
    el.tabIndex = -1;
    el.hidden = true;
    this.el = el;
    this.reset();
    host.append(el);
    host.addEventListener('mouseover', (e) => this.hover(e.target));
    host.addEventListener('mouseleave', () => this.hover(null));
    // Panes scroll inside the host (scroll does not bubble, so listen while capturing).
    host.addEventListener('scroll', () => this.place(), { capture: true, passive: true });
    // Keep the focus (and the selection) where it is.
    el.addEventListener('mousedown', (e) => e.preventDefault());
    el.addEventListener('click', (e) => {
      e.stopPropagation();
      void this.copy();
    });
  }

  /** The code block the button is over, if any. */
  get current(): HTMLElement | null {
    return this.target;
  }

  private hover(node: EventTarget | null): void {
    if (node instanceof Node && this.el.contains(node)) return;
    const pre = node instanceof Element ? node.closest('pre') : null;
    const pane = pre?.closest<HTMLElement>('.preview');
    const target = pre && pane && !pane.hidden && this.host.contains(pane) ? pre : null;
    if (target !== this.target) {
      this.target = target;
      this.reset();
    }
    this.place();
  }

  /** Puts the button in the top right corner of the visible part of the code block, or hides it. */
  place(): void {
    const pre = this.target;
    const pane = pre?.closest<HTMLElement>('.preview');
    if (!pre || !pane || !pre.isConnected || pane.hidden) {
      this.el.hidden = true;
      return;
    }
    const box = pre.getBoundingClientRect();
    const view = pane.getBoundingClientRect();
    const host = this.host.getBoundingClientRect();
    // The pane's client area (without its scroll bar).
    const viewRight = view.left + pane.clientLeft + pane.clientWidth;
    const viewBottom = view.top + pane.clientTop + pane.clientHeight;
    this.el.hidden = false;
    const top = Math.max(box.top, view.top) + INSET;
    const right = Math.min(box.right, viewRight) - INSET;
    if (top + this.el.offsetHeight > Math.min(box.bottom, viewBottom) || right - this.el.offsetWidth < box.left) {
      this.el.hidden = true;
      return;
    }
    this.el.style.top = `${top - host.top}px`;
    this.el.style.right = `${host.right - right}px`;
  }

  async copy(): Promise<void> {
    const pre = this.target;
    if (!pre) return;
    const labels = this.options.labels();
    try {
      await (this.options.write ?? writeClipboard)(codeText(pre));
      this.show(labels.copied, 'copied');
    } catch {
      this.show(labels.failed, 'failed');
    }
  }

  private show(text: string, state: string): void {
    this.el.textContent = text;
    this.el.dataset.state = state;
    clearTimeout(this.resetTimer);
    this.resetTimer = setTimeout(() => this.reset(), FEEDBACK_MS);
    this.place();
  }

  private reset(): void {
    clearTimeout(this.resetTimer);
    const labels = this.options.labels();
    this.el.textContent = labels.copy;
    this.el.title = labels.copy;
    this.el.setAttribute('aria-label', labels.copy);
    delete this.el.dataset.state;
  }
}
