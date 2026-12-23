// Every piece of HTML that enters the preview goes through here.
import DOMPurify from 'dompurify';

const CONFIG = { FORBID_TAGS: ['style', 'form'], RETURN_DOM_FRAGMENT: true as const };
const STRING_CONFIG = { FORBID_TAGS: ['style', 'form'] };
// Mermaid output: SVG only. Its <style> element is scoped to the diagram id by Mermaid.
const SVG_CONFIG = {
  USE_PROFILES: { svg: true, svgFilters: true },
  ADD_TAGS: ['style'],
  RETURN_DOM_FRAGMENT: true as const,
};

export function sanitizeToFragment(html: string): DocumentFragment {
  // DOMPurify 3.5.1+ types the result as nullable (input it cannot parse); show nothing in that case.
  return DOMPurify.sanitize(html, CONFIG) ?? document.createDocumentFragment();
}

export function sanitizeToHtml(html: string): string {
  return DOMPurify.sanitize(html, STRING_CONFIG);
}

export function sanitizeSvg(svg: string): string {
  const box = document.createElement('div');
  box.append(DOMPurify.sanitize(svg, SVG_CONFIG) ?? '');
  // `.mermaid` is our element around the diagram; Mermaid 13 puts the same class on its <svg>.
  box.firstElementChild?.classList.remove('mermaid');
  return box.innerHTML;
}
