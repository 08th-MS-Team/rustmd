// Mermaid diagrams (design doc 6.7): the library is loaded on first use, rendering is serialized and the
// resulting SVG is cached by source and theme, so unchanged diagrams are never rendered twice.
import { sanitizeSvg } from '../preview/sanitize';

interface MermaidApi {
  initialize(config: Record<string, unknown>): void;
  render(id: string, text: string): Promise<{ svg: string }>;
}

declare global {
  interface Window {
    __rustmdMermaid?: MermaidApi;
    /** Number of actual Mermaid renders (used by the automated preview checks). */
    __mermaidRenders?: number;
  }
}

let loading: Promise<MermaidApi> | null = null;
let theme = 'default';
/** Theme and font Mermaid was last initialized with. */
let initialized = '';
let queue: Promise<unknown> = Promise.resolve();
let nextId = 0;
const cache = new Map<string, string>();
/** Cached diagrams before the cache is emptied (as for KaTeX, ext/math.ts). */
const CACHE_LIMIT = 500;
const sources = new WeakMap<Element, string>();

function load(): Promise<MermaidApi> {
  loading ??= new Promise<MermaidApi>((resolve, reject) => {
    const script = document.createElement('script');
    // ES module: its chunks (dist/mermaid/*.js) are imported only when a diagram type needs them.
    script.type = 'module';
    script.src = 'mermaid.js';
    script.onload = () =>
      window.__rustmdMermaid ? resolve(window.__rustmdMermaid) : reject(new Error('mermaid missing'));
    script.onerror = () => {
      script.remove();
      reject(new Error('failed to load mermaid.js'));
    };
    document.head.append(script);
  }).catch((e: unknown) => {
    loading = null; // the next diagram tries again
    throw e;
  });
  return loading;
}

function escape(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
}

/** Font of the preview. Mermaid measures labels on a canvas, where `inherit` is not a valid font. */
function previewFont(): string {
  const preview = document.querySelector('.preview');
  return (preview && getComputedStyle(preview).fontFamily) || 'sans-serif';
}

async function renderSvg(source: string, as = theme): Promise<string> {
  const fontFamily = previewFont();
  const config = as + '\n' + fontFamily;
  const key = config + '\n' + source;
  const hit = cache.get(key);
  if (hit !== undefined) return hit;
  const mermaid = await load();
  if (initialized !== config) {
    mermaid.initialize({
      startOnLoad: false,
      securityLevel: 'strict',
      // The look of Mermaid 12 and earlier (13 changed its default colours and line shapes).
      theme: as === 'dark' ? 'classic-dark' : 'classic',
      // ELK is not bundled (licence): a diagram that asks for it is laid out with dagre.
      layout: 'dagre',
      fontFamily,
      // SVG text labels instead of HTML in <foreignObject>, so the output survives SVG sanitizing.
      htmlLabels: false,
      flowchart: { htmlLabels: false },
    });
    initialized = config;
  }
  const id = `rustmd-mermaid-${++nextId}`;
  let html: string;
  try {
    const { svg } = await mermaid.render(id, source);
    html = sanitizeSvg(svg);
  } catch (e) {
    html = `<pre class="mermaid-error">${escape(e instanceof Error ? e.message : String(e))}</pre>`;
  } finally {
    // Mermaid leaves its scratch element behind when parsing fails.
    document.getElementById(id)?.remove();
    document.getElementById('d' + id)?.remove();
  }
  window.__mermaidRenders = (window.__mermaidRenders ?? 0) + 1;
  if (cache.size >= CACHE_LIMIT) cache.clear();
  cache.set(key, html);
  return html;
}

/** Source of a diagram element (rendered or not). */
export function diagramSource(el: Element): string {
  return sources.get(el) ?? el.textContent ?? '';
}

/** Sanitized SVG (or error) markup for a diagram in a given theme, without touching the page. */
export function diagramHtml(source: string, dark: boolean): Promise<string> {
  const job = queue.then(() => renderSvg(source, dark ? 'dark' : 'default'));
  queue = job.catch(() => undefined);
  return job;
}

/** Renders one `.mermaid.md-pending` element. Resolves when done (renders run one at a time). */
export function renderDiagramElement(el: HTMLElement): Promise<void> {
  el.classList.remove('md-pending');
  el.classList.add('md-busy');
  if (!sources.has(el)) sources.set(el, el.textContent ?? '');
  const source = sources.get(el)!;
  const job = queue.then(async () => {
    const html = await renderSvg(source);
    // The block may have been replaced or re-themed meanwhile.
    if (el.isConnected && el.classList.contains('md-busy')) {
      el.innerHTML = html;
      el.classList.remove('md-busy');
      el.dataset.theme = theme;
    }
  });
  queue = job.catch(() => undefined);
  return job;
}

/**
 * Switches the Mermaid theme. Rendered diagrams under `roots` are reset to pending; returns them so
 * the caller can queue them again.
 */
export function setDiagramTheme(dark: boolean, roots: Iterable<Element>): HTMLElement[] {
  const next = dark ? 'dark' : 'default';
  if (next === theme) return [];
  theme = next;
  const reset: HTMLElement[] = [];
  for (const root of roots) {
    for (const el of root.querySelectorAll<HTMLElement>('.mermaid')) {
      const source = sources.get(el);
      if (source === undefined) continue; // still pending: it will use the new theme anyway
      el.classList.remove('md-busy');
      el.classList.add('md-pending');
      el.textContent = source;
      reset.push(el);
    }
  }
  return reset;
}
