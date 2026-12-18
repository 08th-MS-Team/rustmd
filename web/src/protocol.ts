// Message types shared between the main thread and the render worker.

export interface Heading {
  level: number;
  text: string;
  /** 0-based source line. */
  line: number;
  /**
   * Anchor id of the heading in the preview, used by the [TOC] list. Left out when it is `slugify(text)`, which is
   * most headings, so large documents do not carry a second string per heading (read it with `headingId`).
   */
  id?: string;
}

export interface RenderedBlock {
  html: string;
  /** 0-based source line range [line, endLine). */
  line: number;
  endLine: number;
}

export type WorkerRequest =
  | {
      type: 'render';
      seq: number;
      tabId: number;
      text: string;
      /** Only the headings: the document is too large for the preview (`[Preview] MaxChars`). */
      outlineOnly?: boolean;
    }
  | { type: 'forget'; tabId: number };

/**
 * Block-level patch against the previous result of the same tab:
 * keep `prefix` leading blocks and `suffix` trailing blocks, replace everything between with `blocks`.
 * Source lines of the kept trailing blocks shift by `lineDelta`.
 */
export interface RenderResult {
  type: 'result';
  seq: number;
  tabId: number;
  prefix: number;
  suffix: number;
  lineDelta: number;
  blocks: PackedBlocks;
  /** Number of lines in the source text. */
  lineCount: number;
  /** null when unchanged since the previous result. */
  headings: Heading[] | null;
  /** Time spent in the worker (ms). */
  workerMs: number;
  /** Answer to an `outlineOnly` request: no blocks, only `headings`. */
  outlineOnly?: boolean;
}

/** The worker threw while rendering `seq` of `tabId`; it has dropped that tab's state (design doc 6.4). */
export interface RenderError {
  type: 'error';
  seq: number;
  tabId: number;
  message: string;
}

/**
 * Replaced blocks in transport form: one string plus offsets, so posting a patch of a huge document
 * clones one large string instead of hundreds of thousands of small objects.
 */
export interface PackedBlocks {
  html: string;
  /** length + 1 entries; block i is html.slice(offsets[i], offsets[i + 1]). */
  offsets: Uint32Array;
  /** 0-based start line of each block. */
  lines: Uint32Array;
}

export function packBlocks(blocks: RenderedBlock[]): PackedBlocks {
  const offsets = new Uint32Array(blocks.length + 1);
  const lines = new Uint32Array(blocks.length);
  const parts: string[] = [];
  let pos = 0;
  blocks.forEach((b, i) => {
    offsets[i] = pos;
    lines[i] = b.line;
    parts.push(b.html);
    pos += b.html.length;
  });
  offsets[blocks.length] = pos;
  return { html: parts.join(''), offsets, lines };
}

export const blockCount = (p: PackedBlocks) => p.lines.length;
export const blockHtml = (p: PackedBlocks, i: number) => p.html.slice(p.offsets[i], p.offsets[i + 1]);
