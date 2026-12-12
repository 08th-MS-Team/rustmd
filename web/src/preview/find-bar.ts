// Find box of the preview (design doc 6.10): a small bar over the preview's top right corner. Like the copy
// button it is a child of #preview, not of the preview content, so export and print never see it.
import type { FindLabels } from '../i18n';
import type { FindState, PreviewFind } from './find';

export class FindBar {
  readonly el: HTMLElement;
  private readonly input: HTMLInputElement;
  private readonly count: HTMLElement;
  private readonly prev: HTMLButtonElement;
  private readonly next: HTMLButtonElement;
  private readonly matchCase: HTMLButtonElement;
  private readonly closeButton: HTMLButtonElement;

  /**
   * `returnFocus` gets the keyboard back when the box closes with the focus in it; hiding the box would
   * otherwise leave the focus nowhere.
   */
  constructor(
    host: HTMLElement,
    private readonly find: PreviewFind,
    private readonly labels: () => FindLabels,
    private readonly returnFocus: () => void = () => {},
  ) {
    const el = document.createElement('div');
    el.className = 'preview-find';
    el.setAttribute('role', 'search');
    el.hidden = true;
    const input = document.createElement('input');
    input.type = 'text';
    input.className = 'preview-find-input';
    input.spellcheck = false;
    input.autocomplete = 'off';
    const count = document.createElement('span');
    count.className = 'preview-find-count';
    count.setAttribute('aria-live', 'polite');
    const button = (name: string, text: string) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = `preview-find-${name}`;
      b.textContent = text;
      // Clicking a button keeps the caret in the input, so Enter keeps working.
      b.addEventListener('mousedown', (e) => e.preventDefault());
      return b;
    };
    this.prev = button('prev', '↑');
    this.next = button('next', '↓');
    this.matchCase = button('case', 'Aa');
    this.matchCase.setAttribute('aria-pressed', 'false');
    this.closeButton = button('close', '×');
    el.append(input, count, this.prev, this.next, this.matchCase, this.closeButton);
    host.append(el);
    this.el = el;
    this.input = input;
    this.count = count;
    this.applyLabels();

    input.addEventListener('input', () => void this.find.search(input.value));
    input.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && !e.isComposing) {
        e.preventDefault();
        void this.find.step(e.shiftKey ? -1 : 1);
      } else if (e.key === 'Escape') {
        e.preventDefault();
        this.close();
      }
    });
    el.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        this.close();
      }
    });
    this.prev.addEventListener('click', () => void this.find.step(-1));
    this.next.addEventListener('click', () => void this.find.step(1));
    this.matchCase.addEventListener('click', () => {
      const on = !this.find.matchCase;
      this.matchCase.setAttribute('aria-pressed', String(on));
      void this.find.search(this.input.value, on);
    });
    this.closeButton.addEventListener('click', () => this.close());
  }

  get isOpen(): boolean {
    return !this.el.hidden;
  }

  /** Shows the box with the caret in it. `text` (the selected text) replaces the query when given. */
  open(text?: string): void {
    const wasOpen = this.isOpen;
    this.el.hidden = false;
    const changed = text !== undefined && text !== this.input.value;
    if (changed) this.input.value = text;
    this.input.focus();
    this.input.select();
    if (changed || (!wasOpen && this.input.value)) void this.find.search(this.input.value);
  }

  close(): void {
    if (!this.isOpen) return;
    const hadFocus = this.el.contains(document.activeElement);
    this.el.hidden = true;
    this.find.close();
    this.count.textContent = '';
    if (hadFocus) this.returnFocus();
  }

  /** Shows the count ("3 / 12"); called by PreviewFind whenever it changes. */
  update(state: FindState): void {
    const labels = this.labels();
    let text = '';
    if (state.query) {
      if (state.total === null) text = state.current > 0 ? `${state.current} / …` : '…';
      else if (state.total === 0) text = labels.none;
      else text = state.current > 0 ? `${state.current} / ${state.total}` : String(state.total);
    }
    this.count.textContent = text;
    this.el.classList.toggle('preview-find-none', state.total === 0 && !!state.query);
  }

  /** Texts in the current UI language. */
  applyLabels(): void {
    const labels = this.labels();
    this.input.placeholder = labels.find;
    this.input.setAttribute('aria-label', labels.find);
    for (const [b, label] of [
      [this.prev, labels.previous],
      [this.next, labels.next],
      [this.matchCase, labels.matchCase],
      [this.closeButton, labels.close],
    ] as const) {
      b.title = label;
      b.setAttribute('aria-label', label);
    }
  }
}
