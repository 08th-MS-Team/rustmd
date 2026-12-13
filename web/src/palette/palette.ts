// Command palette (design doc 6.11). The host sends the commands with `palette.open` (titles, keys and state as
// the menu shows them); the page filters them as the user types and sends the chosen id back with
// `palette.run`, which the host runs like a menu click. Nothing is built until the palette is opened.
import type { PaletteLabels } from '../i18n';
import { fuzzyMatch } from './match';

export interface PaletteItem {
  /** Command id (the WM_COMMAND id on the host). */
  id: number;
  /** Name used in [Keys], matched too ("FileSave"). */
  name: string;
  /** Title from the menu, without its access key. */
  title: string;
  /** Menu the command is in ("表示"), absent for commands that only have keys. */
  category?: string;
  /** Current keys, first one shown. */
  keys: string[];
  /** Cannot run now (shown dimmed, Enter does nothing). */
  disabled?: boolean;
  /** Check mark of the menu item; absent for commands without one. */
  checked?: boolean;
}

export interface RankedItem {
  item: PaletteItem;
  /** "表示: 行番号" — what is shown and matched. */
  label: string;
  /** Matched characters of `label` (empty when the name matched better, or no query). */
  indices: number[];
  /** Among the recently run commands. */
  recent: boolean;
}

/** How many recently run commands are remembered (for this run of the app only). */
export const RECENT_LIMIT = 8;

export const paletteLabel = (item: PaletteItem) => (item.category ? `${item.category}: ${item.title}` : item.title);

/**
 * Order of the list. No query: recently run commands first (newest first), then the rest in menu registry
 * order. With a query: matches only, best score first; ties go to recent commands, then registry order.
 */
export function rankItems(items: readonly PaletteItem[], query: string, recent: readonly number[]): RankedItem[] {
  const recentRank = (id: number) => {
    const i = recent.indexOf(id);
    return i < 0 ? recent.length : i;
  };
  if (!query.trim()) {
    const ranked = items.map((item, order) => ({ item, order, rank: recentRank(item.id) }));
    ranked.sort((a, b) => a.rank - b.rank || a.order - b.order);
    return ranked.map(({ item, rank }) => ({
      item,
      label: paletteLabel(item),
      indices: [],
      recent: rank < recent.length,
    }));
  }
  const found: { ranked: RankedItem; score: number; rank: number; order: number }[] = [];
  items.forEach((item, order) => {
    const label = paletteLabel(item);
    const onLabel = fuzzyMatch(query, label);
    const onName = fuzzyMatch(query, item.name);
    if (!onLabel && !onName) return;
    const useLabel = onLabel !== null && (onName === null || onLabel.score >= onName.score);
    const score = useLabel ? onLabel.score : onName!.score;
    const rank = recentRank(item.id);
    found.push({
      ranked: { item, label, indices: useLabel ? onLabel.indices : [], recent: rank < recent.length },
      score,
      rank,
      order,
    });
  });
  found.sort((a, b) => b.score - a.score || a.rank - b.rank || a.order - b.order);
  return found.map((f) => f.ranked);
}

const PAGE = 8;

export class CommandPalette {
  readonly el: HTMLElement;
  private readonly input: HTMLInputElement;
  private readonly list: HTMLElement;
  private readonly empty: HTMLElement;
  private items: PaletteItem[] = [];
  private shown: RankedItem[] = [];
  private selected = 0;
  private recent: number[] = [];
  /** Where the keyboard was before opening; it goes back there on Esc and before a command runs. */
  private previousFocus: HTMLElement | null = null;
  private closing = false;

  /**
   * `run` sends the chosen command to the host. `returnFocus` is used when the palette was opened from the
   * menu and nothing in the page had the keyboard.
   */
  constructor(
    host: HTMLElement,
    private readonly labels: () => PaletteLabels,
    private readonly run: (id: number) => void,
    private readonly returnFocus: () => void = () => {},
  ) {
    const el = document.createElement('div');
    el.className = 'palette';
    el.setAttribute('role', 'dialog');
    el.hidden = true;
    const input = document.createElement('input');
    input.type = 'text';
    input.className = 'palette-input';
    input.spellcheck = false;
    input.autocomplete = 'off';
    input.setAttribute('role', 'combobox');
    input.setAttribute('aria-expanded', 'true');
    input.setAttribute('aria-controls', 'palette-list');
    input.setAttribute('aria-autocomplete', 'list');
    const list = document.createElement('ul');
    list.className = 'palette-list';
    list.id = 'palette-list';
    list.setAttribute('role', 'listbox');
    const empty = document.createElement('div');
    empty.className = 'palette-empty';
    empty.hidden = true;
    el.append(input, list, empty);
    host.append(el);
    this.el = el;
    this.input = input;
    this.list = list;
    this.empty = empty;
    this.applyLabels();

    input.addEventListener('input', () => this.render(0));
    // Keys typed here belong to the palette alone (the page's own Ctrl+F / F3 handling listens on window).
    el.addEventListener('keydown', (e) => {
      e.stopPropagation();
      if (e.isComposing) return;
      switch (e.key) {
        case 'ArrowDown':
          this.move(1, true);
          break;
        case 'ArrowUp':
          this.move(-1, true);
          break;
        case 'PageDown':
          this.move(PAGE, false);
          break;
        case 'PageUp':
          this.move(-PAGE, false);
          break;
        case 'Enter':
          this.choose(this.selected);
          break;
        case 'Escape':
          this.close(true);
          break;
        case 'Tab':
          break; // the keyboard stays in the box
        default:
          return;
      }
      e.preventDefault();
    });
    // Choosing with the mouse keeps the caret in the box until the command runs.
    list.addEventListener('mousedown', (e) => e.preventDefault());
    list.addEventListener('click', (e) => {
      const row = (e.target as Element).closest<HTMLElement>('.palette-item');
      if (row) this.choose(Number(row.dataset.index));
    });
    list.addEventListener('mousemove', (e) => {
      const row = (e.target as Element).closest<HTMLElement>('.palette-item');
      if (row && Number(row.dataset.index) !== this.selected) this.select(Number(row.dataset.index), false);
    });
    // Clicking elsewhere, or the window losing the keyboard, closes it without moving the keyboard back.
    el.addEventListener('focusout', (e) => {
      if (!this.el.contains(e.relatedTarget as Node | null)) this.close(false);
    });
  }

  get isOpen(): boolean {
    return !this.el.hidden;
  }

  /** Shows the commands with an empty query; opening again while open refreshes the list. */
  open(items: PaletteItem[]): void {
    this.items = items;
    if (!this.isOpen) {
      const focused = document.activeElement;
      this.previousFocus = focused instanceof HTMLElement && focused !== document.body ? focused : null;
      this.el.hidden = false;
    }
    this.input.value = '';
    this.render(0);
    this.input.focus();
  }

  close(restoreFocus: boolean): void {
    if (!this.isOpen || this.closing) return;
    this.closing = true;
    const previous = this.previousFocus;
    this.previousFocus = null;
    this.el.hidden = true;
    this.list.replaceChildren();
    this.shown = [];
    if (restoreFocus) {
      if (previous?.isConnected && !previous.closest('[hidden]')) previous.focus({ preventScroll: true });
      else this.returnFocus();
    }
    this.closing = false;
  }

  /** Recently run command ids, newest first. */
  get recentIds(): readonly number[] {
    return this.recent;
  }

  /** Texts in the current UI language. */
  applyLabels(): void {
    const labels = this.labels();
    this.el.setAttribute('aria-label', labels.title);
    this.input.placeholder = labels.placeholder;
    this.input.setAttribute('aria-label', labels.placeholder);
    this.empty.textContent = labels.none;
  }

  private choose(index: number): void {
    const ranked = this.shown[index];
    if (!ranked || ranked.item.disabled) return;
    const id = ranked.item.id;
    this.recent = [id, ...this.recent.filter((r) => r !== id)].slice(0, RECENT_LIMIT);
    // The keyboard goes back first, so an editor command acts on the editor that had it.
    this.close(true);
    this.run(id);
  }

  private move(delta: number, wrap: boolean): void {
    const n = this.shown.length;
    if (n === 0) return;
    let next = this.selected + delta;
    if (wrap) next = ((next % n) + n) % n;
    else next = Math.max(0, Math.min(n - 1, next));
    this.select(next, true);
  }

  private select(index: number, reveal: boolean): void {
    const rows = this.list.children;
    rows[this.selected]?.setAttribute('aria-selected', 'false');
    this.selected = index;
    const row = rows[index] as HTMLElement | undefined;
    if (!row) {
      this.input.removeAttribute('aria-activedescendant');
      return;
    }
    row.setAttribute('aria-selected', 'true');
    this.input.setAttribute('aria-activedescendant', row.id);
    if (reveal) row.scrollIntoView?.({ block: 'nearest' });
  }

  private render(selected: number): void {
    const labels = this.labels();
    this.shown = rankItems(this.items, this.input.value, this.recent);
    const rows = this.shown.map((ranked, index) => this.row(ranked, index, labels));
    this.list.replaceChildren(...rows);
    this.list.scrollTop = 0;
    this.empty.hidden = this.shown.length > 0;
    this.select(Math.min(selected, Math.max(0, this.shown.length - 1)), false);
  }

  private row(ranked: RankedItem, index: number, labels: PaletteLabels): HTMLElement {
    const { item } = ranked;
    const li = document.createElement('li');
    li.className = 'palette-item';
    li.id = `palette-item-${index}`;
    li.dataset.index = String(index);
    li.dataset.name = item.name;
    li.setAttribute('role', 'option');
    li.setAttribute('aria-selected', 'false');
    if (item.disabled) li.setAttribute('aria-disabled', 'true');

    const check = document.createElement('span');
    check.className = 'palette-check';
    if (item.checked) {
      check.textContent = '✓';
      li.setAttribute('aria-checked', 'true');
    }
    const label = document.createElement('span');
    label.className = 'palette-label';
    const categoryLength = item.category ? item.category.length + 2 : 0;
    if (item.category) label.append(this.marked('palette-category', ranked.label, 0, categoryLength, ranked.indices));
    label.append(this.marked('palette-title', ranked.label, categoryLength, ranked.label.length, ranked.indices));
    li.append(check, label);
    if (ranked.recent) {
      const recent = document.createElement('span');
      recent.className = 'palette-recent';
      recent.textContent = labels.recent;
      li.append(recent);
    }
    if (item.keys.length > 0) {
      const keys = document.createElement('span');
      keys.className = 'palette-keys';
      keys.textContent = item.keys[0] ?? '';
      li.append(keys);
    }
    return li;
  }

  /** `text[start, end)` in a span, the matched characters in <mark>. Text nodes only, never HTML. */
  private marked(className: string, text: string, start: number, end: number, indices: number[]): HTMLElement {
    const span = document.createElement('span');
    span.className = className;
    let plain = '';
    let hit = '';
    const flush = () => {
      if (plain) span.append(plain);
      if (hit) {
        const mark = document.createElement('mark');
        mark.textContent = hit;
        span.append(mark);
      }
      plain = '';
      hit = '';
    };
    const matched = new Set(indices);
    for (let i = start; i < end; i++) {
      if (matched.has(i)) {
        if (plain) {
          span.append(plain);
          plain = '';
        }
        hit += text.charAt(i);
      } else {
        if (hit) flush();
        plain += text.charAt(i);
      }
    }
    flush();
    return span;
  }
}
