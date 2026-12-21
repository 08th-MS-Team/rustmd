// Builds stand-alone HTML from a tab's preview (design doc 6.8): used for HTML export, PDF, printing
// and "copy as HTML". Math and diagrams are rendered for every block (not only the visible ones),
// styles are inlined, and images can be embedded as data URLs.
import { diagramHtml, diagramSource } from '../ext/diagram';
import { loadMath, renderTex } from '../ext/math';
import { flattenMathOffsets } from './flatten-math';
import type { Preview } from '../preview/preview';
import { themeVariables, type ThemeParams } from '../theme/theme';
import previewCss from '../theme/preview.css?raw';

export interface ExportOptions {
  title?: string;
  /** `lang` of the exported document (the UI language); "ja" when absent. */
  lang?: string;
  /** Colors to use instead of the current ones (print theme). */
  theme?: ThemeParams;
  /** embed: data URLs; relative: the paths written in the document. */
  images?: 'embed' | 'relative';
  /** KaTeX fonts: embed as data URLs or load from the jsDelivr CDN. */
  fonts?: 'embed' | 'cdn';
  /** @page rules for printing, e.g. { size: 'A4 portrait', margin: '15mm 15mm 15mm 15mm' }. */
  page?: { size?: string; margin?: string };
  /** Only blocks touching these 0-based source lines [from, to]; whole document when omitted. */
  lines?: { from: number; to: number };
  /**
   * The document is only printed (the PDF export's hidden view): its content is not laid out for the screen
   * first, which a large document with formulas pays for in memory (design doc 6.8). Web fonts are then not
   * loaded on their own: the host loads them before printing.
   */
  printOnly?: boolean;
}

const escapeHtml = (s: string) =>
  s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

async function toDataUrl(url: string): Promise<string | null> {
  try {
    const response = await fetch(url);
    if (!response.ok) return null;
    const blob = await response.blob();
    return await new Promise<string>((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(reader.result as string);
      reader.onerror = () => reject(reader.error);
      reader.readAsDataURL(blob);
    });
  } catch {
    return null;
  }
}

/**
 * Rendered body markup (no <html> wrapper) of the selected blocks. `standalone` (a whole exported document:
 * HTML, PDF, printing) also moves KaTeX's offset boxes by margins, which prints much faster (flatten-math.ts).
 */
export async function exportBody(preview: Preview, options: ExportOptions = {}, standalone = false): Promise<string> {
  const { elements, lines, lineCount } = preview.blocks();
  const dark = options.theme?.dark ?? document.documentElement.dataset.theme === 'dark';
  // Built in an inert document: images whose src is rewritten below must not be fetched by the app page.
  const inert = document.implementation.createHTMLDocument('');
  const container = inert.createElement('div');
  // Live diagram element for each diagram copied below (null where the block is asleep: its copy is rebuilt
  // from the source and still holds the diagram text).
  const liveDiagrams: (HTMLElement | null)[] = [];
  for (let i = 0; i < elements.length; i++) {
    if (options.lines) {
      const start = lines[i]!;
      const end = (lines[i + 1] ?? lineCount) - 1;
      if (end < options.lines.from || start > options.lines.to) continue;
    }
    const block = elements[i]!;
    const content = preview.contentOf(block);
    if (preview.isSleeping(block)) {
      liveDiagrams.push(...Array.from(content.querySelectorAll('.mermaid'), () => null));
    } else liveDiagrams.push(...Array.from(block.querySelectorAll<HTMLElement>('.mermaid')));
    container.append(inert.importNode(content, true));
  }

  // Math: render whatever is still pending.
  const pendingMath = container.querySelectorAll<HTMLElement>('.math.md-pending');
  if (pendingMath.length > 0) await loadMath();
  for (const el of pendingMath) {
    el.innerHTML = renderTex(el.textContent ?? '', el.classList.contains('math-display'));
  }
  if (standalone) flattenMathOffsets(container);
  // Diagrams: always re-rendered in the export theme (cached), matched to the live elements by order.
  const copies = Array.from(container.querySelectorAll<HTMLElement>('.mermaid'));
  for (let i = 0; i < copies.length; i++) {
    const live = liveDiagrams[i];
    const source = live ? diagramSource(live) : (copies[i]!.textContent ?? '');
    copies[i]!.innerHTML = await diagramHtml(source, dark);
  }
  // Images.
  for (const img of container.querySelectorAll<HTMLImageElement>('img')) {
    const original = img.dataset.src;
    img.removeAttribute('data-src');
    const url = img.getAttribute('src');
    if (options.images === 'embed' && url && /^(?:https?:|blob:)/i.test(url)) {
      const data = await toDataUrl(url);
      if (data) {
        img.src = data;
        continue;
      }
      // A document-relative image the app does not serve (outside the document folder, design doc 10,
      // or missing) is left out rather than written as a path the destination might resolve on its own.
      if (original !== undefined) {
        img.replaceWith(inert.createTextNode(img.alt));
        continue;
      }
    }
    if (original !== undefined) img.setAttribute('src', original);
  }
  for (const el of container.querySelectorAll('.md-pending, .md-busy')) el.classList.remove('md-pending', 'md-busy');
  for (const el of container.querySelectorAll('[data-theme]')) el.removeAttribute('data-theme');
  // Checkboxes are clickable only in the app, where a click edits the source.
  for (const box of container.querySelectorAll('input.task-list-item-checkbox')) box.setAttribute('disabled', '');
  return container.innerHTML;
}

async function katexCss(fonts: 'embed' | 'cdn'): Promise<string> {
  const { version } = await loadMath();
  let css = await (await fetch('katex.css')).text();
  const urls = [...new Set(css.match(/fonts\/[\w-]+\.woff2/g) ?? [])];
  for (const url of urls) {
    const replacement =
      fonts === 'cdn' ? `https://cdn.jsdelivr.net/npm/katex@${version}/dist/${url}` : await toDataUrl(url);
    if (replacement) css = css.split(`url(${url})`).join(`url(${replacement})`);
  }
  return css;
}

/** Complete HTML document. */
export async function exportDocument(preview: Preview, options: ExportOptions = {}): Promise<string> {
  const body = await exportBody(preview, options, true);
  const root = document.documentElement;
  const dark = options.theme?.dark ?? root.dataset.theme === 'dark';
  const vars = themeVariables(root, options.theme);
  let css = `:root{${vars}}\n${previewCss}\n`;
  if (body.includes('class="katex')) css += (await katexCss(options.fonts ?? 'embed')) + '\n';
  css += document.getElementById('user-css')?.textContent ?? '';
  css += `\nhtml,body{margin:0;background:var(--preview-bg)}\n.preview{max-width:var(--preview-max-width);margin:0 auto;padding:32px 24px}\n`;
  if (options.page) {
    const rules = [
      options.page.size && `size:${options.page.size}`,
      options.page.margin && `margin:${options.page.margin}`,
    ];
    css += `@page{${rules.filter(Boolean).join(';')}}\n@media print{.preview{max-width:none;padding:0}}\n`;
  }
  if (options.printOnly) css += '@media screen{.preview{display:none}}\n';
  const title = escapeHtml(options.title ?? '');
  return (
    `<!doctype html>\n<html lang="${escapeHtml(options.lang ?? 'ja')}" data-theme="${dark ? 'dark' : 'light'}">\n<head>\n<meta charset="utf-8">\n` +
    `<meta name="viewport" content="width=device-width, initial-scale=1">\n<meta name="generator" content="rustmd">\n` +
    `<title>${title}</title>\n<style>\n${css.replace(/<\/style/gi, '<\\/style')}\n</style>\n</head>\n<body>\n` +
    `<main class="preview markdown-body">\n${body}\n</main>\n</body>\n</html>\n`
  );
}
