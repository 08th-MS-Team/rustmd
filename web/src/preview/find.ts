// Find in the preview (design doc 6.10). Searches the rendered text of the active tab's preview block by block,
// counts the matches of sleeping blocks from their worker HTML, and marks matches with the CSS Custom Highlight
// API, so the preview DOM (diffing, export, copy) never changes.
import type { Preview } from './preview';

/** Text of one block for searching, with the text nodes it came from. */
export interface BlockText {
  text: string;
  nodes: Text[];
  /** Offset of each node's text within `text`. */
  starts: number[];
}

/** Rendered by KaTeX / Mermaid (their source or drawing is not prose) or never shown. */
const SKIP = 'script, style, template, svg, .math, .mermaid';
/** Text in different elements of these kinds is not joined into one match. */
const BLOCKISH = 'p, li, td, th, h1, h2, h3, h4, h5, h6, pre, blockquote, dt, dd, div, summary, figcaption';

/** Collects the searchable text under `root`. Text of separate paragraphs, cells, items… is kept apart by "\n". */
export function blockText(root: Node): BlockText {
  const nodes: Text[] = [];
  const starts: number[] = [];
  let text = '';
  let lastBlock: Element | null | undefined;
  const walk = (node: Node) => {
    for (let child = node.firstChild; child; child = child.nextSibling) {
      if (child.nodeType === 3) {
        const value = (child as Text).data;
        if (value.length === 0) continue;
        const block = child.parentElement?.closest(BLOCKISH) ?? null;
        if (lastBlock !== undefined && block !== lastBlock) text += '\n';
        lastBlock = block;
        nodes.push(child as Text);
        starts.push(text.length);
        text += value;
      } else if (child.nodeType === 1) {
        if ((child as Element).matches(SKIP)) continue;
        walk(child);
      } else if (child.nodeType === 11) {
        walk(child);
      }
    }
  };
  walk(root);
  return { text, nodes, starts };
}

const escapeRegExp = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/** [start, end) of each non-overlapping occurrence of `query` in `text`. */
export function findAll(text: string, query: string, matchCase: boolean): [number, number][] {
  if (!query || !text) return [];
  const re = new RegExp(escapeRegExp(query), matchCase ? 'gu' : 'giu');
  const result: [number, number][] = [];
  for (let m = re.exec(text); m; m = re.exec(text)) {
    result.push([m.index, m.index + m[0].length]);
    if (m[0].length === 0) re.lastIndex++;
  }
  return result;
}

/** DOM range of [start, end) in a block's text. */
export function rangeIn(t: BlockText, start: number, end: number): Range {
  const at = (offset: number, isEnd: boolean): [Text, number] => {
    // Last node that starts at or before the offset (for an end, strictly before, so it stays in the same node).
    let lo = 0;
    let hi = t.nodes.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (isEnd ? t.starts[mid]! < offset : t.starts[mid]! <= offset) lo = mid + 1;
      else hi = mid;
    }
    const i = Math.max(lo - 1, 0);
    const node = t.nodes[i]!;
    return [node, Math.min(offset - t.starts[i]!, node.data.length)];
  };
  const range = document.createRange();
  range.setStart(...at(start, false));
  range.setEnd(...at(end, true));
  return range;
}

/** Position of a match: the block and the index of the match within it. */
export interface FindMatch {
  block: number;
  nth: number;
}

export interface FindState {
  query: string;
  /** 1-based position of the current match, 0 when there is none. */
  current: number;
  /** Number of matches; null while the blocks are still being counted. */
  total: number | null;
}

export interface FindOptions {
  /** Preview of the active tab (undefined when there is no tab). */
  preview: () => Preview | undefined;
  /** Called whenever the count or the current match changes. */
  onChange: (state: FindState) => void;
  /** Runs `fn` soon in a new task (tests replace it). */
  defer?: (fn: () => void) => void;
}

/** Time budget per task while the blocks are counted. */
const SLICE_MS = 12;
/** Most ranges highlighted at once (matches near the viewport). */
const MAX_HIGHLIGHTS = 2000;
const HIGHLIGHT = 'rustmd-find';
const HIGHLIGHT_CURRENT = 'rustmd-find-current';
/** A seek that a newer search or step replaced. */
const CANCELLED = Symbol('cancelled');

export class PreviewFind {
  query = '';
  matchCase = false;
  /** Matches per block (undefined: not counted yet). */
  private counts: (number | undefined)[] = [];
  private counted = 0;
  private total = 0;
  private current: FindMatch | null = null;
  private generation = 0;
  private seekGeneration = 0;
  private readonly defer: (fn: () => void) => void;
  private idle: (() => void)[] = [];

  constructor(private readonly options: FindOptions) {
    this.defer = options.defer ?? ((fn) => void setTimeout(fn, 0));
  }

  /** Searches from the top of the viewport and scrolls to the first match below it (typing in the find box). */
  async search(query: string, matchCase = this.matchCase): Promise<void> {
    this.query = query;
    this.matchCase = matchCase;
    this.current = null;
    this.recount();
    const preview = this.options.preview();
    if (!preview || !query) {
      this.seekGeneration++;
      this.paint();
      this.notify();
      return;
    }
    this.notify();
    const m = await this.seek(this.anchor(preview), -1, 1);
    if (m === CANCELLED) return;
    this.current = m;
    this.reveal();
  }

  /** Goes to the next (1) or previous (-1) match, wrapping around at either end. */
  async step(direction: 1 | -1): Promise<void> {
    const preview = this.options.preview();
    if (!preview || !this.query) return;
    if (this.current && this.current.block >= preview.blockCount) this.current = null;
    const from = this.current ?? { block: this.anchor(preview), nth: direction > 0 ? -1 : Infinity };
    const m = await this.seek(from.block, from.nth, direction);
    if (m === CANCELLED) return;
    this.current = m;
    this.reveal();
  }

  /**
   * The preview changed (new render or another tab): counts again and keeps the current match near the same
   * source line, without scrolling. With `keep` false (another tab) no match is current until the next step.
   */
  async refresh(keep = true): Promise<void> {
    if (!this.query) return;
    const preview = this.options.preview();
    const line = keep && this.current && preview ? preview.lineOf(this.current.block) : undefined;
    const nth = this.current?.nth ?? 0;
    this.recount();
    this.current = null;
    if (preview && line !== undefined && preview.blockCount > 0) {
      let block = 0;
      while (block + 1 < preview.blockCount && preview.lineOf(block + 1) <= line) block++;
      const m = await this.seek(block, Math.max(Math.min(nth, this.countAt(preview, block) - 1), 0) - 1, 1);
      if (m === CANCELLED) return;
      this.current = m;
    } else {
      this.seekGeneration++;
    }
    this.paint();
    this.notify();
  }

  /** Clears the query and the highlights (find box closed). */
  close(): void {
    this.query = '';
    this.current = null;
    this.seekGeneration++;
    this.recount();
    this.paint();
  }

  /** Resolves once every block has been counted (tests, export of the count). */
  whenCounted(): Promise<void> {
    return this.counted >= this.counts.length ? Promise.resolve() : new Promise((r) => this.idle.push(r));
  }

  state(): FindState {
    const done = this.counted >= this.counts.length;
    let current = 0;
    if (this.current && done) {
      for (let i = 0; i < this.current.block; i++) current += this.counts[i] ?? 0;
      current += this.current.nth + 1;
    }
    return { query: this.query, current, total: done ? this.total : null };
  }

  /** Highlights the matches in and around the viewport; call after scrolling. */
  paint(): void {
    const registry = typeof CSS !== 'undefined' ? CSS.highlights : undefined;
    if (!registry || typeof Highlight === 'undefined') return;
    const preview = this.options.preview();
    const all = new Highlight();
    const current = new Highlight();
    if (preview && this.query && !preview.root.hidden) {
      const root = preview.root;
      const [from, to] = preview.blocksBetween(
        root.scrollTop - root.clientHeight,
        root.scrollTop + 2 * root.clientHeight,
      );
      for (let i = from; i < to && all.size < MAX_HIGHLIGHTS; i++) {
        const el = preview.blockAt(i)!;
        if (this.counts[i] === 0 || preview.isSleeping(el)) continue;
        const t = blockText(el);
        findAll(t.text, this.query, this.matchCase).forEach(([s, e], nth) => {
          const range = rangeIn(t, s, e);
          if (this.current?.block === i && this.current.nth === nth) current.add(range);
          else all.add(range);
        });
      }
    }
    // The current match is drawn above the others (it is registered last).
    registry.delete(HIGHLIGHT);
    registry.delete(HIGHLIGHT_CURRENT);
    if (all.size) registry.set(HIGHLIGHT, all);
    if (current.size) registry.set(HIGHLIGHT_CURRENT, current);
  }

  private notify(): void {
    this.options.onChange(this.state());
  }

  /** First block that reaches the top of the viewport. */
  private anchor(preview: Preview): number {
    const top = preview.root.scrollTop;
    if (top <= 0) return 0;
    const [from] = preview.blocksBetween(top, top);
    // blocksBetween starts at the block that begins above `top`; skip it when it ends above `top` too.
    const el = preview.blockAt(from);
    return el && preview.blockTop(el) + el.offsetHeight <= top && from + 1 < preview.blockCount ? from + 1 : from;
  }

  private countAt(preview: Preview, block: number): number {
    let n = this.counts[block];
    if (n === undefined) {
      const el = preview.blockAt(block);
      n = el ? findAll(blockText(preview.searchRoot(el)).text, this.query, this.matchCase).length : 0;
      this.counts[block] = n;
    }
    return n;
  }

  /**
   * Next (direction 1) match after match `nth` of `block`, or previous (-1) before it, wrapping around (nth -1
   * starts at the top of the block, Infinity at its end). Blocks are counted in time slices, so a search in a
   * huge document never stalls the page; a newer seek cancels this one.
   */
  private seek(block: number, nth: number, direction: 1 | -1): Promise<FindMatch | null | typeof CANCELLED> {
    const gen = ++this.seekGeneration;
    const preview = this.options.preview();
    const n = preview?.blockCount ?? 0;
    return new Promise((resolve) => {
      if (!preview || n === 0) {
        resolve(null);
        return;
      }
      let k = 0;
      const run = () => {
        if (gen !== this.seekGeneration || preview !== this.options.preview()) {
          resolve(CANCELLED);
          return;
        }
        const t0 = performance.now();
        // k = n visits the starting block again: the matches on the other side of `nth`.
        for (; k <= n; k++) {
          if (performance.now() - t0 > SLICE_MS) {
            this.defer(run);
            return;
          }
          const i = (((block + direction * k) % n) + n) % n;
          const count = this.countAt(preview, i);
          if (direction > 0) {
            const first = k === 0 ? nth + 1 : 0;
            if (first < count) return resolve({ block: i, nth: first });
          } else {
            const last = k === 0 ? Math.min(nth, count) - 1 : count - 1;
            if (last >= 0) return resolve({ block: i, nth: last });
          }
        }
        resolve(null);
      };
      run();
    });
  }

  /** Scrolls the current match into view, waking its block, and updates the highlights and the count. */
  private reveal(): void {
    const preview = this.options.preview();
    const m = this.current;
    const el = preview && m ? preview.blockAt(m.block) : undefined;
    // The block can be gone (the document got shorter since the count): only repaint and update the count.
    if (preview && m && el) {
      preview.wake(el);
      const t = blockText(el);
      const found = findAll(t.text, this.query, this.matchCase);
      if (found.length > 0) {
        // The live block can differ from the count (it changed since); stay inside it.
        m.nth = Math.min(m.nth, found.length - 1);
        const [s, e] = found[m.nth]!;
        const range = rangeIn(t, s, e);
        preview.reveal(() =>
          typeof range.getBoundingClientRect === 'function'
            ? range.getBoundingClientRect()
            : el.getBoundingClientRect(),
        );
      }
    }
    this.paint();
    this.notify();
  }

  /** Counts the matches of every block in time slices; `state().total` is null until done. */
  private recount(): void {
    const gen = ++this.generation;
    const preview = this.options.preview();
    const n = preview && this.query ? preview.blockCount : 0;
    this.counts = new Array<number | undefined>(n);
    this.counted = 0;
    this.total = 0;
    const finish = () => {
      const idle = this.idle;
      this.idle = [];
      for (const resolve of idle) resolve();
    };
    if (!preview || n === 0) {
      finish();
      return;
    }
    const step = () => {
      if (gen !== this.generation) return;
      const t0 = performance.now();
      while (this.counted < n && performance.now() - t0 < SLICE_MS) {
        this.total += this.countAt(preview, this.counted++);
      }
      if (this.counted < n) {
        this.defer(step);
        return;
      }
      this.notify();
      finish();
    };
    this.defer(step);
  }
}
