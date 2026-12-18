// The render worker's per-tab state and its answers (design doc 6.4), apart from the worker globals so that the glue
// (outline-only answers, forgetting a tab, recovering from an exception) can be tested.
import type { MarkdownIt } from 'markdown-it';
import { packBlocks, type Heading, type RenderError, type RenderResult, type WorkerRequest } from '../protocol';
import { countLines, scanHeadings } from './blocks';
import { GC_WORK_MS } from './idle-gc';
import { updateDoc, type DocState } from './incremental';

/** Lines of a closed tab above which its freed state is worth an idle GC. */
export const FORGET_GC_LINES = 10_000;

interface TabState {
  /** Null after an `outlineOnly` answer: the preview is empty, so the next render starts from scratch. */
  doc: DocState | null;
  lineCount: number;
  headings: string;
}
const EMPTY: TabState = { doc: null, lineCount: 1, headings: '' };

export interface Answer {
  message: RenderResult | RenderError;
  transfer: Transferable[];
}

type RenderRequest = Extract<WorkerRequest, { type: 'render' }>;

export class RenderTabs {
  private readonly tabs = new Map<number, TabState>();

  constructor(
    private readonly md: MarkdownIt,
    /** Work done (ms), for the idle GC (idle-gc.ts). */
    private readonly noteWork: (ms: number) => void,
    private readonly now: () => number = () => performance.now(),
  ) {}

  /** What to post back for `req`; null for requests without an answer. */
  handle(req: WorkerRequest): Answer | null {
    if (req.type === 'forget') {
      const closed = this.tabs.get(req.tabId);
      this.tabs.delete(req.tabId);
      if (closed && closed.lineCount >= FORGET_GC_LINES) this.noteWork(GC_WORK_MS);
      return null;
    }
    try {
      return this.render(req);
    } catch (err) {
      // The tab's incremental state may be half updated: drop it, so the page's full re-render starts clean.
      this.tabs.delete(req.tabId);
      return { message: { type: 'error', seq: req.seq, tabId: req.tabId, message: String(err) }, transfer: [] };
    }
  }

  /** Whether the worker keeps parsed state for `tabId` (for tests). */
  hasDoc(tabId: number): boolean {
    return !!this.tabs.get(tabId)?.doc;
  }

  private render(req: RenderRequest): Answer {
    const t0 = this.now();
    const prev = this.tabs.get(req.tabId) ?? EMPTY;
    if (req.outlineOnly) {
      // No markdown-it pass: its token stream of a huge document is hundreds of MB. The preview is empty, so the
      // next full render must start from scratch (no kept blocks).
      const found = scanHeadings(req.text);
      const lineCount = countLines(req.text);
      return this.answer(req, prev, { doc: null, lineCount, found }, t0);
    }
    // Only the edited region of a large document is parsed again (incremental.ts). After an outline-only answer
    // `prev.doc` is null: everything is parsed and replaced, so the patch keeps nothing.
    const { state, patch, lineCount } = updateDoc(this.md, prev.doc, req.text);
    return this.answer(req, prev, { doc: state, lineCount, found: state.headings, patch }, t0);
  }

  private answer(
    req: RenderRequest,
    prev: TabState,
    next: { doc: DocState | null; lineCount: number; found: Heading[]; patch?: ReturnType<typeof updateDoc>['patch'] },
    t0: number,
  ): Answer {
    const headings = JSON.stringify(next.found);
    this.tabs.set(req.tabId, { doc: next.doc, lineCount: next.lineCount, headings });
    const blocks = packBlocks(next.patch?.blocks ?? []);
    const result: RenderResult = {
      type: 'result',
      seq: req.seq,
      tabId: req.tabId,
      prefix: next.patch?.prefix ?? 0,
      suffix: next.patch?.suffix ?? 0,
      lineDelta: next.patch?.lineDelta ?? 0,
      blocks,
      lineCount: next.lineCount,
      headings: headings === prev.headings ? null : next.found,
      workerMs: this.now() - t0,
      ...(req.outlineOnly ? { outlineOnly: true } : {}),
    };
    this.noteWork(result.workerMs);
    return { message: result, transfer: req.outlineOnly ? [] : [blocks.offsets.buffer, blocks.lines.buffer] };
  }
}
