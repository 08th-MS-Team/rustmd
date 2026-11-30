// Every piece of HTML that enters the preview goes through here.
import DOMPurify from 'dompurify';

const CONFIG = { FORBID_TAGS: ['style', 'form'], RETURN_DOM_FRAGMENT: true as const };
const STRING_CONFIG = { FORBID_TAGS: ['style', 'form'] };
// Mermaid output: SVG only. Its <style> element is scoped to the diagram id by Mermaid.
const SVG_CONFIG = { USE_PROFILES: { svg: true, svgFilters: true }, ADD_TAGS: ['style'] };

export function sanitizeToFragment(html: string): DocumentFragment {
  return DOMPurify.sanitize(html, CONFIG);
}

export function sanitizeToHtml(html: string): string {
  return DOMPurify.sanitize(html, STRING_CONFIG);
}

export function sanitizeSvg(svg: string): string {
  return DOMPurify.sanitize(svg, SVG_CONFIG);
}
