// Links to files next to the document (design doc 6.10): completion of the path inside a link target, and a mark
// on links whose file does not exist. The host lists folders and checks files (`fs.list` / `fs.exists`); the
// page never touches the disk. Only the links on screen are checked, and each answer is kept until the files may
// have changed (the window gets the focus again, the document is saved or reloaded, the host inserts a link).
import { startCompletion, type Completion, type CompletionSource } from '@codemirror/autocomplete';
import { syntaxTree } from '@codemirror/language';
import { type EditorState, type Extension, Facet, RangeSetBuilder, StateEffect } from '@codemirror/state';
import { Decoration, type DecorationSet, EditorView, ViewPlugin, type ViewUpdate } from '@codemirror/view';

export interface DirEntry {
  name: string;
  dir: boolean;
}

/** The host side: requests to the native app. */
export interface DocFilesHost {
  /** Tab of the document in the editor, or null when it has no folder yet (untitled). */
  folderTab(): number | null;
  /** Entries of a folder inside the document folder ('' = the folder itself); null when it cannot be read. */
  list(tabId: number, dir: string): Promise<DirEntry[] | null>;
  /** For each path: whether it exists, or null when that cannot be told. */
  exists(tabId: number, paths: string[]): Promise<(boolean | null)[]>;
}

/** Longest wait for the host. A completion or a mark is not worth more; the editor never waits on it. */
const HOST_TIMEOUT_MS = 3000;
/** Paths per `fs.exists` request (the host checks at most 200). */
const EXISTS_BATCH = 100;
/** A listing is reused while the path is typed (each `/` asks again). */
const LIST_REUSE_MS = 5000;

function withTimeout<T>(promise: Promise<T>, fallback: T): Promise<T> {
  return new Promise<T>((resolve) => {
    const timer = setTimeout(() => resolve(fallback), HOST_TIMEOUT_MS);
    promise.then(
      (v) => {
        clearTimeout(timer);
        resolve(v);
      },
      () => {
        clearTimeout(timer);
        resolve(fallback);
      },
    );
  });
}

/** Answers of the host, kept per tab. */
export class DocFiles {
  private readonly lists = new Map<string, { at: number; entries: Promise<DirEntry[] | null> }>();
  private readonly known = new Map<number, Map<string, boolean | null>>();
  private readonly pending = new Map<number, Set<string>>();
  /**
   * Bumped by `invalidate`: answers to older requests are dropped. Kept per tab, so forgetting another tab
   * (its document was saved, reloaded or closed) does not drop this tab's answer and leave its paths pending.
   */
  private epoch = 0;
  private readonly generations = new Map<number, number>();

  constructor(readonly host: DocFilesHost) {}

  folderTab(): number | null {
    return this.host.folderTab();
  }

  list(tabId: number, dir: string): Promise<DirEntry[] | null> {
    const key = `${tabId}\n${dir}`;
    const now = Date.now();
    const hit = this.lists.get(key);
    if (hit && now - hit.at < LIST_REUSE_MS) return hit.entries;
    const entries = withTimeout(this.host.list(tabId, dir), null);
    this.lists.set(key, { at: now, entries });
    return entries;
  }

  /** true / false once the host answered (null: it could not tell); undefined while unknown. */
  exists(tabId: number, path: string): boolean | null | undefined {
    return this.known.get(tabId)?.get(path);
  }

  /** Asks the host about the paths not known yet. Resolves true when an answer arrived that may change marks. */
  async check(tabId: number, paths: Iterable<string>): Promise<boolean> {
    const known = this.known.get(tabId);
    let pending = this.pending.get(tabId);
    const ask: string[] = [];
    for (const path of paths) {
      if (known?.has(path) || pending?.has(path) || ask.includes(path)) continue;
      ask.push(path);
      if (ask.length >= EXISTS_BATCH) break;
    }
    if (ask.length === 0) return false;
    if (!pending) this.pending.set(tabId, (pending = new Set()));
    for (const path of ask) pending.add(path);
    const generation = this.generationOf(tabId);
    const answer = await withTimeout(this.host.exists(tabId, ask), []);
    // Forgotten meanwhile: `invalidate` also dropped the pending paths, so they are asked again.
    if (generation !== this.generationOf(tabId)) return false;
    for (const path of ask) pending.delete(path);
    let map = this.known.get(tabId);
    if (!map) this.known.set(tabId, (map = new Map()));
    // A missing answer is kept as null, so a host that does not answer is not asked again and again.
    ask.forEach((path, i) => map.set(path, typeof answer[i] === 'boolean' ? answer[i] : null));
    return true;
  }

  /** Forgets what is known (of one tab, or of all): files may have been added, removed or renamed. */
  invalidate(tabId?: number): void {
    if (tabId === undefined) {
      this.epoch++;
      this.known.clear();
      this.pending.clear();
      this.lists.clear();
      return;
    }
    this.generations.set(tabId, (this.generations.get(tabId) ?? 0) + 1);
    this.known.delete(tabId);
    this.pending.delete(tabId);
    for (const key of [...this.lists.keys()]) if (key.startsWith(`${tabId}\n`)) this.lists.delete(key);
  }

  private generationOf(tabId: number): string {
    return `${this.epoch}/${this.generations.get(tabId) ?? 0}`;
  }
}

export const docFilesFacet = Facet.define<DocFiles | null, DocFiles | null>({
  combine: (values) => values[0] ?? null,
});

/** Dispatched to redraw the marks after the host answered or the answers were forgotten. */
export const refreshLinks = StateEffect.define<null>();

const SCHEME = /^[a-z][a-z0-9+.-]*:/i;

function decodePercent(text: string): string | null {
  try {
    return decodeURIComponent(text);
  } catch {
    return null;
  }
}

/**
 * The file a link target points to, relative to the document folder: '/'-separated, percent-decoded, `.` and
 * inner `..` resolved (leading `..` kept). null for targets that are not local relative paths: URLs (`https:`,
 * `mailto:`, `C:`), `#anchor`, absolute paths (`/x`, `\\server`), empty targets and characters a file name
 * cannot have. `?query` and `#fragment` are dropped.
 */
export function linkPath(raw: string): string | null {
  let target = raw.trim();
  if (target.startsWith('<') && target.endsWith('>')) target = target.slice(1, -1);
  // Backslash escapes of punctuation (CommonMark); other backslashes are not part of a relative path.
  target = target.replace(/\\([!-/:-@[-`{-~])/g, '$1');
  if (!target || target.startsWith('#') || target.startsWith('/') || target.includes('\\') || SCHEME.test(target))
    return null;
  target = target.replace(/[?#].*$/s, '');
  const decoded = decodePercent(target);
  if (!decoded) return null;
  const parts: string[] = [];
  let up = 0;
  for (const segment of decoded.split('/')) {
    if (segment === '' || segment === '.') continue;
    if (segment === '..') {
      if (parts.length > 0) parts.pop();
      else up++;
      continue;
    }
    // eslint-disable-next-line no-control-regex
    if (/[\x00-\x1f\\:*?"<>|]/.test(segment)) return null;
    parts.push(segment);
  }
  if (parts.length === 0) return null;
  return '../'.repeat(up) + parts.join('/');
}

/** Percent-encodes a file name for a link target the way dropped files are written (`path_util.rs`). */
export function encodeName(name: string): string {
  let out = '';
  for (const ch of name) {
    const code = ch.codePointAt(0)!;
    out +=
      code > 0x7f || /[A-Za-z0-9\-_.~!$&'+,;=@]/.test(ch) ? ch : `%${code.toString(16).toUpperCase().padStart(2, '0')}`;
  }
  return out;
}

const IMAGE_EXTENSIONS = /\.(?:png|jpe?g|gif|webp|svg|bmp|avif|ico)$/i;

/** Inline code, code blocks and HTML: Markdown there is shown as it is. */
const VERBATIM = new Set(['InlineCode', 'FencedCode', 'CodeBlock', 'CodeText', 'HTMLBlock', 'Comment']);

/** True when `pos` is in text that is not read as Markdown (a link or an emoji shortcode there is neither). */
export function insideVerbatim(state: EditorState, pos: number): boolean {
  const node = syntaxTree(state).resolveInner(pos, -1);
  for (let n: typeof node | null = node; n; n = n.parent) if (VERBATIM.has(n.name)) return true;
  return false;
}

/**
 * Paths inside a link target: `](` of a link or an image, or `[label]: ` of a link reference definition. Lists the
 * folder of the part typed so far (inside the document folder only, as the preview serves nothing outside it).
 * Images offer folders and image files. Picking a folder continues with its content.
 */
export const docPathSource: CompletionSource = async (context) => {
  const files = context.state.facet(docFilesFacet);
  const tabId = files?.folderTab() ?? null;
  if (!files || tabId === null) return null;
  const m = context.matchBefore(/(?:(!?)\[[^\]\n]*\]\(|^ {0,3}\[(?!\^)[^\]\n]+\]:[ \t]+)<?[^\s()<>#?:]*/);
  if (!m) return null;
  const image = m.text.startsWith('!');
  const typed = /(?:\]\(|\]:[ \t]+)<?([^\s()<>#?:]*)$/.exec(m.text)?.[1] ?? '';
  if (insideVerbatim(context.state, context.pos)) return null;

  const slash = typed.lastIndexOf('/');
  const dirPart = typed.slice(0, slash + 1);
  const dir = dirPart ? decodePercent(dirPart.replace(/\/$/, '')) : '';
  if (dir === null || dir.split('/').some((s) => s === '..' || s === '.')) return null;
  const entries = await files.list(tabId, dir);
  if (!entries) return null;
  const options: Completion[] = [];
  for (const e of entries) {
    if (!e.dir && image && !IMAGE_EXTENSIONS.test(e.name)) continue;
    const label = encodeName(e.name) + (e.dir ? '/' : '');
    options.push({
      label,
      displayLabel: e.name + (e.dir ? '/' : ''),
      type: e.dir ? 'namespace' : 'variable',
      boost: e.dir ? 1 : 0,
      apply: e.dir
        ? (view, _c, from, to) => {
            view.dispatch({
              changes: { from, to, insert: label },
              selection: { anchor: from + label.length },
              userEvent: 'input.complete',
            });
            setTimeout(() => startCompletion(view), 0);
          }
        : label,
    });
  }
  return { from: m.to - (typed.length - dirPart.length), options, validFor: /^[^\s()<>#?:/]*$/ };
};

const missingMark = (title: string) => Decoration.mark({ class: 'cm-missing-link', attributes: { title } });

/** Waits this long after the last change of the visible links before asking the host. */
const CHECK_DELAY_MS = 300;

class MissingLinks {
  decorations: DecorationSet = Decoration.none;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private destroyed = false;

  constructor(private readonly view: EditorView) {
    this.decorations = this.build();
  }

  update(u: ViewUpdate): void {
    if (
      u.docChanged ||
      u.viewportChanged ||
      syntaxTree(u.startState) !== syntaxTree(u.state) ||
      u.transactions.some((t) => t.effects.some((e) => e.is(refreshLinks)))
    )
      this.decorations = this.build();
  }

  destroy(): void {
    this.destroyed = true;
    clearTimeout(this.timer);
  }

  private build(): DecorationSet {
    const { state } = this.view;
    const files = state.facet(docFilesFacet);
    const tabId = files?.folderTab() ?? null;
    if (!files || tabId === null) return Decoration.none;
    const builder = new RangeSetBuilder<Decoration>();
    const unknown: string[] = [];
    let mark: Decoration | null = null;
    const tree = syntaxTree(state);
    for (const { from, to } of this.view.visibleRanges) {
      tree.iterate({
        from,
        to,
        enter: (n) => {
          if (n.name !== 'URL') return;
          const parent = n.node.parent?.name;
          if (parent !== 'Link' && parent !== 'Image' && parent !== 'LinkReference') return;
          const path = linkPath(state.sliceDoc(n.from, n.to));
          if (path === null) return;
          const exists = files.exists(tabId, path);
          if (exists === undefined) unknown.push(path);
          else if (exists === false) {
            mark ??= missingMark(state.phrase('File not found'));
            builder.add(n.from, n.to, mark);
          }
        },
      });
    }
    if (unknown.length > 0) this.schedule(files, tabId, unknown);
    return builder.finish();
  }

  private schedule(files: DocFiles, tabId: number, paths: string[]): void {
    clearTimeout(this.timer);
    this.timer = setTimeout(() => {
      void files.check(tabId, paths).then((changed) => {
        if (changed && !this.destroyed) this.view.dispatch({ effects: refreshLinks.of(null) });
      });
    }, CHECK_DELAY_MS);
  }
}

const missingLinksPlugin = ViewPlugin.fromClass(MissingLinks, { decorations: (v) => v.decorations });

const missingLinkTheme = EditorView.baseTheme({
  '.cm-missing-link': {
    textDecoration: 'underline wavy #d1242f',
    textDecorationSkipInk: 'none',
    textUnderlineOffset: '3px',
  },
});

/** Facet value and the mark of missing files; the completion source is registered in `completion.ts`. */
export function docLinks(files: DocFiles | null): Extension {
  return [docFilesFacet.of(files), missingLinksPlugin, missingLinkTheme];
}
