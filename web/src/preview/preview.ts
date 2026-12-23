// Preview pane: applies block-level patches from the render worker to the DOM.
import { blockCount, blockHtml, type Heading, type PackedBlocks, type RenderResult } from '../protocol';
import { sanitizeToFragment } from './sanitize';
import { renderToc, TOC_CLASS, tocKey } from './toc';

const BLOCK_CLASS = 'md-block';
/**
 * Large patches are grouped into section wrappers (CSS `content-visibility: auto`), so the browser can skip
 * style and layout of whole off-screen groups. Sections are only grouping boxes and may nest.
 */
const SECTION_CLASS = 'md-section';
/**
 * Patches above this many blocks get lazily laid-out sections. Smaller documents are laid out completely,
 * which keeps block offsets exact for scroll sync; in huge documents sync positions are approximate.
 */
const LAZY_BLOCKS = 4000;
const LAZY_CLASS = 'md-lazy';
/** Blocks sanitized and inserted per step. */
const CHUNK = 256;
/** Time budget per task when a patch is applied in several steps. */
const SLICE_MS = 12;
/**
 * In lazily laid-out documents, sections farther than this from the viewport are put to sleep: their blocks
 * keep their height but drop their content, which is rebuilt from the worker's HTML when they come near again.
 * `content-visibility` only skips layout; the DOM nodes of a 1 MB document still took most of the memory.
 */
const SLEEP_MARGIN = '200% 0px';
const SLEEP_CLASS = 'md-sleep';
/**
 * Sections built at once when a large document is opened; the others start asleep and are built when they
 * come near the viewport, so the DOM of far-away parts is never created (memory and time to first render).
 */
const AWAKE_SECTIONS = 2;
/** Height estimate of a block that has never been laid out, until real sections have been measured. */
const DEFAULT_BLOCK_HEIGHT = 28;
/** Frames during which a jump keeps correcting its offset while sections on screen get their real height. */
const SETTLE_FRAMES = 8;
/** Worker HTML of a [TOC] block contains this; blocks without it are never searched for one. */
const TOC_MARK = `class="${TOC_CLASS}"`;

export class Preview {
  /** One wrapper element per top-level block, in document order. */
  private els: HTMLElement[] = [];
  /** Source start line of each block (parallel to `els`). */
  private lines: number[] = [];
  /** Number of source lines of the last applied result. */
  private lineCount = 1;
  /** Bumped whenever an in-progress apply must be abandoned. */
  private generation = 0;
  private readonly channel = new MessageChannel();
  /** Placeholders of built but not yet reported blocks. */
  private collected: HTMLElement[] = [];
  private resume: (() => void) | null = null;

  /** Receives the `.md-pending` placeholders of newly inserted blocks. */
  onPending: ((elements: HTMLElement[]) => void) | null = null;

  /** Base for relative image paths (`https://doc.rustmd/<tabId>/`); empty for untitled documents. */
  private baseUrl = '';
  /** Goes up when the document moves to another folder: the base stays the same, but the images are other files. */
  private folderNo = 0;

  /** Worker HTML of each block of a lazily laid-out document, kept so sleeping blocks can be rebuilt. */
  private raw = new Map<HTMLElement, string>();
  /** Blocks whose content is currently dropped (see SLEEP_MARGIN). */
  private sleeping = new Set<HTMLElement>();
  private observer: IntersectionObserver | null = null;
  /** Average height of a laid-out block, for the height of sections that start asleep. */
  private blockHeight = DEFAULT_BLOCK_HEIGHT;
  /** Bumped by each jump, so an older one stops correcting the offset. */
  private jumpGeneration = 0;

  /** Headings of the document, for [TOC] lists. */
  private headings: readonly Heading[] = [];
  /** [TOC] lists built in the preview (detached ones are dropped when the headings change). */
  private tocs = new Set<HTMLElement>();
  /** `tocKey` of the headings the lists show; null when there is no list. */
  private tocShown: string | null = null;

  constructor(readonly root: HTMLElement) {
    this.channel.port1.onmessage = () => this.resume?.();
  }

  /** The tab was closed: drop the content and release the message port and the observer. */
  dispose(): void {
    this.clear();
    this.channel.port1.onmessage = null;
    this.channel.port1.close();
    this.channel.port2.close();
  }

  clear(): void {
    this.generation++;
    this.collected = [];
    this.resume = null;
    this.resetSleep();
    this.root.replaceChildren();
    this.tocs.clear();
    this.tocShown = null;
    this.els = [];
    this.lines = [];
    this.lineCount = 1;
    this.root.scrollTop = 0;
  }

  /** Empties the preview and shows `text` instead of the document (preview stopped for a huge document). */
  showNotice(text: string): void {
    this.clear();
    const notice = document.createElement('div');
    notice.className = 'preview-notice';
    notice.textContent = text;
    this.root.append(notice);
  }

  /** Block elements in document order and their start lines (for export). */
  blocks(): { elements: readonly HTMLElement[]; lines: readonly number[]; lineCount: number } {
    return { elements: this.els, lines: this.lines, lineCount: this.lineCount };
  }

  /** Whether a block's content is dropped; `contentOf` rebuilds it without waking the block. */
  isSleeping(el: HTMLElement): boolean {
    return this.sleeping.has(el);
  }

  /** Content of a block as the preview shows it (a sleeping block is rebuilt, with math and diagrams pending). */
  contentOf(el: HTMLElement): DocumentFragment {
    const raw = this.raw.get(el);
    if (!this.sleeping.has(el) || raw === undefined) {
      const frag = document.createDocumentFragment();
      for (const child of el.childNodes) frag.append(child.cloneNode(true));
      return frag;
    }
    const frag = sanitizeToFragment(raw);
    this.finishContent(frag, raw, false);
    return frag;
  }

  /**
   * Headings of the document (with every worker result that changes them, before its patch is applied): [TOC]
   * lists are redrawn when what they show changes, and new ones are built from these.
   */
  setHeadings(headings: readonly Heading[]): void {
    this.headings = headings;
    if (this.tocs.size === 0) return;
    const key = tocKey(headings);
    if (key === this.tocShown) return;
    this.tocShown = key;
    for (const nav of Array.from(this.tocs)) {
      if (nav.isConnected) renderToc(nav, headings);
      else this.tocs.delete(nav);
    }
  }

  /**
   * The steps after sanitizing Worker HTML (`html`): image paths, [TOC] lists and, for content going into the
   * preview (`live`), tracking those lists and collecting the math / diagram placeholders. A copy for export is
   * not live.
   */
  private finishContent(frag: DocumentFragment, html: string, live: boolean): void {
    this.fixImages(frag);
    if (html.includes(TOC_MARK)) this.fillTocs(frag, live);
    if (live && this.onPending)
      for (const el of frag.querySelectorAll<HTMLElement>('.md-pending')) this.collected.push(el);
  }

  private fillTocs(root: ParentNode, track: boolean): void {
    for (const nav of root.querySelectorAll<HTMLElement>(`nav.${TOC_CLASS}`)) {
      renderToc(nav, this.headings);
      if (!track) continue;
      if (this.tocs.size === 0) this.tocShown = tocKey(this.headings);
      this.tocs.add(nav);
    }
  }

  /** Element with this id (heading anchors, footnotes), waking the block that contains it if needed. */
  elementById(id: string): HTMLElement | null {
    const selector = `[id="${CSS.escape(id)}"]`;
    const found = this.root.querySelector<HTMLElement>(selector);
    if (found) return found;
    // The attribute as the Worker writes it, not the bare id: a short id also appears in plain text, and every
    // block woken for nothing costs a DOM build.
    const attribute = `id="${id.replace(/&/g, '&amp;').replace(/"/g, '&quot;')}"`;
    for (const el of Array.from(this.sleeping)) {
      if (!this.sleeping.has(el) || !this.raw.get(el)?.includes(attribute)) continue;
      this.wake(el);
      const woken = el.querySelector<HTMLElement>(selector);
      if (woken) return woken;
    }
    return null;
  }

  /** Block element at `index` in document order. */
  blockAt(index: number): HTMLElement | undefined {
    return this.els[index];
  }

  /**
   * What to search in a block (preview/find.ts): the block itself, or for a sleeping block an inert parse of its
   * worker HTML. The parse is never inserted, so nothing in it runs or loads; it only has to give the same text.
   */
  searchRoot(el: HTMLElement): Node {
    const raw = this.raw.get(el);
    if (!this.sleeping.has(el) || raw === undefined) return el;
    const template = document.createElement('template');
    template.innerHTML = raw;
    return template.content;
  }

  /** Builds a sleeping block, so its content can be addressed (find, links). */
  wake(el: HTMLElement): void {
    if (!this.sleeping.has(el)) return;
    // Wake the whole section: a lone woken block would sit at the section's top until the rest woke too.
    const section = el.closest<HTMLElement>(`.${SECTION_CLASS}`);
    if (section) this.wakeSection(section);
    else this.wakeBlock(el);
    this.flushPending();
  }

  /**
   * Scrolls so that a rectangle of the preview (viewport coordinates, measured again while the offset settles)
   * is about a third down the pane, unless it is already fully visible.
   */
  reveal(rect: () => DOMRect): void {
    const r = rect();
    const pane = this.root.getBoundingClientRect();
    if (r.height > 0 && r.top >= pane.top && r.bottom <= pane.bottom) return;
    this.jumpTo(
      () => rect().top - this.root.getBoundingClientRect().top + this.root.scrollTop - this.root.clientHeight / 3,
      true,
    );
  }

  /** Changes the base of relative image paths (document saved elsewhere); updates existing images. */
  setBaseUrl(url: string): void {
    if (url && url === this.baseUrl) this.folderNo++;
    this.baseUrl = url;
    for (const img of this.root.querySelectorAll<HTMLImageElement>('img[data-src]')) this.resolveImage(img);
  }

  /** Relative image paths are kept in data-src and resolved against the document folder. */
  private fixImages(root: ParentNode): void {
    for (const img of root.querySelectorAll<HTMLImageElement>('img[src]')) {
      const src = img.getAttribute('src')!;
      if (/^(?:[a-z][a-z0-9+.-]*:|\/\/|#)/i.test(src)) continue; // absolute URL, data:, fragment
      img.dataset.src = src;
      this.resolveImage(img);
    }
  }

  private resolveImage(img: HTMLImageElement): void {
    const src = img.dataset.src ?? '';
    if (!this.baseUrl) {
      // Nothing to resolve against yet (untitled document): no request at all rather than a 404.
      img.removeAttribute('src');
      return;
    }
    try {
      const target = new URL(src, this.baseUrl);
      // An address of its own per folder, or the browser shows the image it already has. The host ignores it.
      if (this.folderNo > 0) target.searchParams.set('folder', String(this.folderNo));
      img.src = target.href;
    } catch {
      img.removeAttribute('src');
    }
  }

  get blockCount(): number {
    return this.els.length;
  }

  /** Source line of the block at `index` (for scroll sync). */
  lineOf(index: number): number {
    return this.lines[index] ?? 0;
  }

  /**
   * 0-based source lines [from, to) of the block that contains `el`, and the index of `el` among the task list
   * checkboxes of that block; null when `el` is not inside a block.
   */
  taskAt(el: HTMLElement): { from: number; to: number; nth: number } | null {
    const block = el.closest<HTMLElement>(`.${BLOCK_CLASS}`);
    const i = block ? this.els.indexOf(block) : -1;
    if (i < 0) return null;
    const boxes = [...block!.querySelectorAll('input.task-list-item-checkbox')];
    const nth = boxes.indexOf(el);
    if (nth < 0) return null;
    return { from: this.lines[i]!, to: this.lines[i + 1] ?? this.lineCount, nth };
  }

  /** Index of the last block that starts at or before `line`, or -1. */
  private blockAtLine(line: number): number {
    let lo = 0;
    let hi = Math.min(this.els.length, this.lines.length);
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (this.lines[mid]! <= line) lo = mid + 1;
      else hi = mid;
    }
    return lo - 1;
  }

  /**
   * Scroll offset that corresponds to a (fractional, 0-based) source line: linear interpolation between the
   * tops of the two blocks around it (design doc 6.3). `root` must be positioned (offset parent of the sections).
   */
  topForLine(line: number): number {
    const i = this.blockAtLine(line);
    if (i < 0) return 0;
    const el = this.els[i]!;
    const next = this.els[i + 1];
    const line0 = this.lines[i]!;
    const line1 = next ? this.lines[i + 1]! : Math.max(this.lineCount, line0 + 1);
    const top0 = this.blockTop(el);
    const top1 = next ? this.blockTop(next) : top0 + el.offsetHeight;
    const t = line1 > line0 ? Math.min((line - line0) / (line1 - line0), 1) : 0;
    return top0 + t * (top1 - top0);
  }

  /**
   * Offset of a block within `root`. A block inside a section with `content-visibility` (layout containment) has
   * that section as its offset parent in current Chromium (WebView2 159 too), so its offsetTop starts at the
   * section; add the section's offset.
   */
  blockTop(el: HTMLElement): number {
    const parent = el.offsetParent as HTMLElement | null;
    return parent && parent !== this.root && parent.parentElement === this.root
      ? parent.offsetTop + el.offsetTop
      : el.offsetTop;
  }

  /** Index range [from, to) of the blocks that intersect [top, bottom] (offsets within `root`). */
  blocksBetween(top: number, bottom: number): [number, number] {
    const n = this.els.length;
    const firstBelow = (y: number) => {
      let lo = 0;
      let hi = n;
      while (lo < hi) {
        const mid = (lo + hi) >> 1;
        if (this.blockTop(this.els[mid]!) <= y) lo = mid + 1;
        else hi = mid;
      }
      return lo;
    };
    return [Math.max(firstBelow(top) - 1, 0), firstBelow(bottom)];
  }

  /** Pending placeholders in and around the viewport. */
  *visiblePending(margin = 600): Iterable<HTMLElement> {
    if (this.root.hidden || this.els.length === 0) return;
    const [from, to] = this.blocksBetween(
      this.root.scrollTop - margin,
      this.root.scrollTop + this.root.clientHeight + margin,
    );
    for (let i = from; i < to; i++) yield* this.els[i]!.querySelectorAll<HTMLElement>('.md-pending');
  }

  /**
   * Scrolls so that the source line is at the top. Sections around the target are woken first and the offset
   * is recomputed until it settles, because sleeping sections only have an estimated height.
   */
  scrollToLine(line: number, settle = false): void {
    this.jumpTo(() => this.topForLine(line), settle);
  }

  /** Scrolls an element of the preview to the top, waking the sections around it first (see scrollToLine). */
  scrollToElement(el: HTMLElement): void {
    this.jumpTo(() => this.offsetInRoot(el), true);
  }

  /**
   * Sections that come on screen are laid out at the next rendering update (content-visibility), so their real
   * height replaces the estimate only then. With `settle` the offset is corrected for a few frames after a jump
   * (outline, links, session restore); continuous scroll sync does not settle, so it never fights the user.
   */
  private jumpTo(target: () => number, settle: boolean): void {
    const gen = ++this.jumpGeneration;
    const place = () => {
      const top = target();
      this.wakeAround(top);
      const settled = target();
      if (Math.abs(this.root.scrollTop - settled) >= 1) this.root.scrollTop = settled;
      return settled;
    };
    place();
    if (!settle || this.sleeping.size === 0 || typeof requestAnimationFrame === 'undefined') return;
    let frames = 0;
    const step = () => {
      if (gen !== this.jumpGeneration) return;
      place();
      if (++frames < SETTLE_FRAMES) requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  }

  private offsetInRoot(el: HTMLElement): number {
    return el.getBoundingClientRect().top - this.root.getBoundingClientRect().top + this.root.scrollTop;
  }

  /** Wakes the sleeping sections within the observer's margin around a scroll offset (two screens each way). */
  private wakeAround(top: number): void {
    if (this.sleeping.size === 0) return;
    const margin = 2 * this.root.clientHeight;
    for (const section of Array.from(this.root.getElementsByClassName(LAZY_CLASS) as HTMLCollectionOf<HTMLElement>)) {
      const sectionTop = section.offsetTop;
      if (sectionTop > top + this.root.clientHeight + margin) break;
      if (sectionTop + section.offsetHeight < top - margin) continue;
      this.wakeSection(section);
      // Laid out now rather than at the next rendering update, so the offset of the target is final.
      section.style.contentVisibility = 'visible';
    }
  }

  /** Inverse of `topForLine`. */
  lineForTop(top: number): number {
    const n = this.els.length;
    if (n === 0) return 0;
    let lo = 0;
    let hi = n;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (this.blockTop(this.els[mid]!) <= top) lo = mid + 1;
      else hi = mid;
    }
    const i = lo - 1;
    if (i < 0) return 0;
    const el = this.els[i]!;
    const next = this.els[i + 1];
    const line0 = this.lines[i]!;
    const line1 = next ? this.lines[i + 1]! : Math.max(this.lineCount, line0 + 1);
    const top0 = this.blockTop(el);
    const top1 = next ? this.blockTop(next) : top0 + el.offsetHeight;
    const t = top1 > top0 ? Math.min((top - top0) / (top1 - top0), 1) : 0;
    return line0 + t * (line1 - line0);
  }

  /**
   * Applies a patch. Small patches are applied synchronously; large ones are inserted in time slices so the
   * editor stays responsive. `onDone` is called once everything is in the DOM (never, if `clear()` intervenes).
   */
  apply(r: RenderResult, onDone: () => void): void {
    const oldLen = this.els.length;
    const removeTo = oldLen - r.suffix;
    if (r.prefix > removeTo) throw new Error('preview out of sync with worker');

    if (r.prefix === 0 && r.suffix === 0) {
      this.resetSleep();
      this.root.replaceChildren();
    } else {
      for (let i = r.prefix; i < removeTo; i++) this.removeBlock(this.els[i]!);
    }
    const before = this.els[removeTo] ?? null;
    const parent = before?.parentNode ?? this.root;
    const total = blockCount(r.blocks);
    const sectioned = total > CHUNK;
    const head = this.els.slice(0, r.prefix);
    const tail = this.els.slice(removeTo);
    const tailLines = this.lines.slice(removeTo);
    if (r.lineDelta !== 0) for (let i = 0; i < tailLines.length; i++) tailLines[i]! += r.lineDelta;
    const headLines = this.lines.slice(0, r.prefix);
    for (const l of r.blocks.lines) headLines.push(l);
    // Until the patch is complete the arrays describe the blocks that are already in the DOM before `before`.
    this.els = head;
    this.lines = headLines;
    this.lineCount = r.lineCount;

    const gen = ++this.generation;
    let next = 0;
    // The first chunk goes straight into the document so something is visible at once. The rest is collected in
    // a detached fragment: inserting piecewise would re-layout the growing document after every slice.
    const lazy = sectioned && total > LAZY_BLOCKS;
    // Blocks of a large document keep their worker HTML so they can sleep (also those of later small patches).
    const keepRaw = r.prefix + total + tail.length > LAZY_BLOCKS;
    const sections: HTMLElement[] = [];
    const pending = document.createDocumentFragment();
    const step = () => {
      if (gen !== this.generation) return;
      const t0 = performance.now();
      do {
        const end = Math.min(next + CHUNK, total);
        const asleep = lazy && next >= AWAKE_SECTIONS * CHUNK && typeof IntersectionObserver !== 'undefined';
        let node: Node = asleep ? this.buildAsleep(r.blocks, next, end) : this.build(r.blocks, next, end, keepRaw);
        if (sectioned) {
          const section = document.createElement('div');
          section.className = lazy ? `${SECTION_CLASS} ${LAZY_CLASS}` : SECTION_CLASS;
          if (asleep) section.style.height = `${Math.round((end - next) * this.blockHeight)}px`;
          section.append(node);
          node = section;
          if (lazy) sections.push(section);
        }
        if (next === 0) {
          parent.insertBefore(node, before);
          this.flushPending();
        } else {
          pending.append(node);
        }
        next = end;
      } while (next < total && performance.now() - t0 < SLICE_MS);
      if (next < total) {
        this.resume = step;
        this.channel.port2.postMessage(null);
        return;
      }
      this.resume = null;
      parent.insertBefore(pending, before);
      this.flushPending();
      for (const el of tail) this.els.push(el);
      for (const l of tailLines) this.lines.push(l);
      this.observe(sections);
      onDone();
    };
    step();
  }

  /** Reports collected placeholders once they are in the document. */
  private flushPending(): void {
    if (this.collected.length === 0) return;
    const elements = this.collected;
    this.collected = [];
    this.onPending?.(elements);
  }

  private removeBlock(el: HTMLElement): void {
    this.raw.delete(el);
    this.sleeping.delete(el);
    let parent = el.parentElement;
    el.remove();
    // Drop section wrappers that became empty.
    while (parent && parent !== this.root && parent.classList.contains(SECTION_CLASS) && !parent.firstChild) {
      const up = parent.parentElement;
      parent.remove();
      parent = up;
    }
  }

  /** Empty block elements that keep the worker HTML; built by `wakeSection` when they come near. */
  private buildAsleep(blocks: PackedBlocks, from: number, to: number): DocumentFragment {
    const frag = document.createDocumentFragment();
    for (let i = from; i < to; i++) {
      const el = document.createElement('div');
      el.className = `${BLOCK_CLASS} ${SLEEP_CLASS}`;
      this.els.push(el);
      this.raw.set(el, blockHtml(blocks, i));
      this.sleeping.add(el);
      frag.append(el);
    }
    return frag;
  }

  private build(blocks: PackedBlocks, from: number, to: number, keepRaw = false): DocumentFragment {
    // Fast path: sanitize the whole chunk in one pass.
    let html = '';
    for (let i = from; i < to; i++) html += `<div class="${BLOCK_CLASS}">${blockHtml(blocks, i)}</div>`;
    let frag = sanitizeToFragment(html);
    let ok = frag.childNodes.length === to - from;
    if (ok) {
      for (let el = frag.firstElementChild; el; el = el.nextElementSibling) {
        if (el.className !== BLOCK_CLASS) ok = false;
      }
    }
    if (!ok) {
      // Unbalanced raw HTML in some block broke the wrapper structure: sanitize block by block.
      frag = document.createDocumentFragment();
      for (let i = from; i < to; i++) {
        const el = document.createElement('div');
        el.className = BLOCK_CLASS;
        el.append(sanitizeToFragment(blockHtml(blocks, i)));
        frag.append(el);
      }
    }
    let index = from;
    for (let el = frag.firstElementChild; el; el = el.nextElementSibling, index++) {
      this.els.push(el as HTMLElement);
      if (keepRaw) this.raw.set(el as HTMLElement, blockHtml(blocks, index));
    }
    this.finishContent(frag, html, true);
    return frag;
  }

  // --- Sleeping sections (large documents only) ----------------------------------------------------------

  private observe(sections: HTMLElement[]): void {
    if (sections.length === 0 || typeof IntersectionObserver === 'undefined') return;
    this.observer ??= new IntersectionObserver(
      (entries) => {
        for (const e of entries) {
          if (e.isIntersecting) this.wakeSection(e.target as HTMLElement);
          else this.sleepSection(e.target as HTMLElement);
        }
      },
      { root: this.root, rootMargin: SLEEP_MARGIN },
    );
    for (const section of sections) this.observer.observe(section);
  }

  /**
   * Drops the content of the section's blocks. The section keeps its height (for an off-screen section that is
   * the size the browser remembers or the intrinsic placeholder, so no layout is forced); the empty blocks then
   * share the section's offsets, which is fine because scroll sync is approximate in lazily laid-out documents.
   */
  sleepSection(section: HTMLElement): void {
    // A hidden tab cannot be measured; its sections sleep once it is shown and scrolled.
    if (this.root.hidden || !section.isConnected) return;
    const blocks = Array.from(section.getElementsByClassName(BLOCK_CLASS) as HTMLCollectionOf<HTMLElement>).filter(
      (el) => !this.sleeping.has(el) && this.raw.has(el),
    );
    if (blocks.length === 0) return;
    const height = section.offsetHeight;
    if (height <= 0) return;
    // A real measurement: improves the estimate for sections that have never been built.
    this.blockHeight = (this.blockHeight + height / blocks.length) / 2;
    section.style.height = `${height}px`;
    section.style.contentVisibility = '';
    for (const el of blocks) {
      el.classList.add(SLEEP_CLASS);
      el.replaceChildren();
      this.sleeping.add(el);
    }
  }

  /** Rebuilds the content of the section's sleeping blocks from the worker HTML. */
  wakeSection(section: HTMLElement): void {
    if (this.sleeping.size === 0) return;
    for (const el of Array.from(section.getElementsByClassName(BLOCK_CLASS) as HTMLCollectionOf<HTMLElement>)) {
      if (this.sleeping.has(el)) this.wakeBlock(el);
    }
    // Off screen, a woken section is not laid out (content-visibility) and would take the 4000px placeholder;
    // keep the height it had while asleep until it is actually rendered, so nothing around it moves.
    const height = section.style.height;
    section.style.height = '';
    if (height) section.style.containIntrinsicSize = `auto ${height}`;
    this.flushPending();
  }

  private wakeBlock(el: HTMLElement): void {
    const raw = this.raw.get(el);
    this.sleeping.delete(el);
    el.classList.remove(SLEEP_CLASS);
    if (raw === undefined) return;
    const frag = sanitizeToFragment(raw);
    this.finishContent(frag, raw, true);
    el.replaceChildren(frag);
  }

  private resetSleep(): void {
    this.observer?.disconnect();
    this.raw.clear();
    this.sleeping.clear();
    this.blockHeight = DEFAULT_BLOCK_HEIGHT;
  }
}
