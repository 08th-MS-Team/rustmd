// KaTeX rendering for `.math.md-pending` placeholders (main thread, cached by source). KaTeX is a
// separate bundle (dist/katex.js) loaded the first time a document has math, so start-up does not
// parse it (design doc 6.7).
import type Katex from 'katex';
import { sanitizeToHtml } from '../preview/sanitize';

type KatexApi = typeof Katex;

declare global {
  interface Window {
    __mdviewKatex?: KatexApi;
  }
}

const cache = new Map<string, string>();
const CACHE_LIMIT = 5000;
let api: KatexApi | undefined;
let loading: Promise<KatexApi> | null = null;

function escape(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}

/** Uses an already imported KaTeX (tests). */
export function useKatex(katex: KatexApi): void {
  api = katex;
}

/** True once KaTeX is available, so renderTex can be called synchronously. */
export function isMathReady(): boolean {
  return api !== undefined;
}

function loadFile(el: HTMLScriptElement | HTMLLinkElement, name: string): Promise<void> {
  return new Promise<void>((resolve, reject) => {
    el.onload = () => resolve();
    el.onerror = () => {
      el.remove();
      reject(new Error(`failed to load ${name}`));
    };
    document.head.append(el);
  });
}

/** Loads dist/katex.js and katex.css once (formulas are shown only after both are in). */
export function loadMath(): Promise<KatexApi> {
  if (api) return Promise.resolve(api);
  if (!loading) {
    const script = document.createElement('script');
    script.src = 'katex.js';
    const style = document.querySelector<HTMLLinkElement>('link[href="katex.css"]')
      ? null
      : document.createElement('link');
    if (style) {
      style.rel = 'stylesheet';
      style.href = 'katex.css';
    }
    loading = Promise.all([loadFile(script, 'katex.js'), style ? loadFile(style, 'katex.css') : undefined]).then(
      () => {
        api = window.__mdviewKatex;
        if (!api) throw new Error('katex missing');
        return api;
      },
      (e: unknown) => {
        loading = null;
        throw e;
      },
    );
  }
  return loading;
}

/** Sanitized HTML for a formula; errors become `.math-error` showing the source and the message. */
export function renderTex(tex: string, display: boolean): string {
  if (!api) throw new Error('KaTeX is not loaded (call loadMath first)');
  const key = (display ? 'D' : 'I') + tex;
  let html = cache.get(key);
  if (html !== undefined) return html;
  try {
    html = sanitizeToHtml(
      api.renderToString(tex, {
        displayMode: display,
        output: 'html',
        throwOnError: true,
        strict: 'ignore',
        trust: false,
      }),
    );
  } catch (e) {
    const message = e instanceof Error ? e.message : String(e);
    html = `<span class="math-error" title="${escape(message)}">${escape(tex)}</span>`;
  }
  if (cache.size >= CACHE_LIMIT) cache.clear();
  cache.set(key, html);
  return html;
}

export function renderMathElement(el: HTMLElement): void {
  el.innerHTML = renderTex(el.textContent ?? '', el.classList.contains('math-display'));
  el.classList.remove('md-pending');
}
