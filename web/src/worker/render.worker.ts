// Markdown -> HTML conversion off the UI thread. Returns block-level patches (see protocol.ts).
import { packBlocks, type RenderError, type RenderResult, type WorkerRequest } from '../protocol';
import { countLines, scanHeadings } from './blocks';
import { exposedGc, GC_WORK_MS, IdleGc } from './idle-gc';
import { updateDoc, type DocState } from './incremental';
import { createMarkdown } from './markdown';

const md = createMarkdown();

interface TabState {
  /** Null after an `outlineOnly` answer: the preview is empty, so the next render starts from scratch. */
  doc: DocState | null;
  lineCount: number;
  headings: string;
}
const tabs = new Map<number, TabState>();
const EMPTY: TabState = { doc: null, lineCount: 1, headings: '' };

/** Lines of a closed tab above which its freed state is worth an idle GC. */
const FORGET_GC_LINES = 10_000;

const ctx = self as unknown as DedicatedWorkerGlobalScope;
const idleGc = new IdleGc({
  gc: exposedGc(ctx),
  setTimer: (fn, ms) => setTimeout(fn, ms),
  clearTimer: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>),
});
ctx.onmessage = (e: MessageEvent<WorkerRequest>) => {
  const req = e.data;
  if (req.type === 'forget') {
    const closed = tabs.get(req.tabId);
    tabs.delete(req.tabId);
    if (closed && closed.lineCount >= FORGET_GC_LINES) idleGc.note(GC_WORK_MS);
    return;
  }
  try {
    render(req);
  } catch (err) {
    // The tab's incremental state may be half updated: drop it, so the page's full re-render starts clean.
    tabs.delete(req.tabId);
    const error: RenderError = { type: 'error', seq: req.seq, tabId: req.tabId, message: String(err) };
    ctx.postMessage(error);
  }
};

function render(req: Extract<WorkerRequest, { type: 'render' }>): void {
  const t0 = performance.now();
  const prev = tabs.get(req.tabId) ?? EMPTY;
  if (req.outlineOnly) {
    // No markdown-it pass: its token stream of a huge document is hundreds of MB. The preview is empty, so the
    // next full render must start from scratch (no kept blocks).
    const found = scanHeadings(req.text);
    const headings = JSON.stringify(found);
    const lineCount = countLines(req.text);
    tabs.set(req.tabId, { doc: null, lineCount, headings });
    const result: RenderResult = {
      type: 'result',
      seq: req.seq,
      tabId: req.tabId,
      prefix: 0,
      suffix: 0,
      lineDelta: 0,
      blocks: packBlocks([]),
      lineCount,
      headings: headings === prev.headings ? null : found,
      workerMs: performance.now() - t0,
      outlineOnly: true,
    };
    ctx.postMessage(result);
    idleGc.note(result.workerMs);
    return;
  }
  // Only the edited region of a large document is parsed again (incremental.ts).
  const { state, patch, lineCount } = updateDoc(md, prev.doc, req.text);
  // After an outline-only answer the preview holds no blocks: diff against nothing, as before.
  if (!prev.doc) patch.lineDelta = lineCount - prev.lineCount;
  const headings = JSON.stringify(state.headings);
  tabs.set(req.tabId, { doc: state, lineCount, headings });
  const result: RenderResult = {
    type: 'result',
    seq: req.seq,
    tabId: req.tabId,
    prefix: patch.prefix,
    suffix: patch.suffix,
    lineDelta: patch.lineDelta,
    blocks: packBlocks(patch.blocks),
    lineCount,
    headings: headings === prev.headings ? null : state.headings,
    workerMs: performance.now() - t0,
  };
  ctx.postMessage(result, [result.blocks.offsets.buffer, result.blocks.lines.buffer]);
  idleGc.note(result.workerMs);
}
