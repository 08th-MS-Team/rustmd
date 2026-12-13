// The list of a [TOC] block (worker/plugins/toc.ts writes an empty `<nav class="md-toc">`), built from the
// document's headings with DOM calls only: nothing here goes through HTML parsing.
import type { Heading } from '../protocol';
import { headingId } from '../slug';

export const TOC_CLASS = 'md-toc';

/** What the list shows of the headings; line numbers do not matter, so moving a heading down redraws nothing. */
export function tocKey(headings: readonly Heading[]): string {
  let key = '';
  for (const h of headings) key += `${h.level}\u0000${h.id ?? ''}\u0000${h.text}\u0001`;
  return key;
}

interface Level {
  list: HTMLUListElement;
  level: number;
  last: HTMLLIElement | null;
}

/** Replaces the content of `nav` with nested lists of links to the headings (a deeper heading nests under the last shallower one). */
export function renderToc(nav: HTMLElement, headings: readonly Heading[]): void {
  const doc = nav.ownerDocument;
  if (headings.length === 0) {
    nav.replaceChildren();
    return;
  }
  let top = 6;
  for (const h of headings) top = Math.min(top, h.level);
  const root = doc.createElement('ul');
  const stack: Level[] = [{ list: root, level: top, last: null }];
  for (const h of headings) {
    while (stack.length > 1 && h.level < stack[stack.length - 1]!.level) stack.pop();
    let cur = stack[stack.length - 1]!;
    if (h.level > cur.level && cur.last) {
      // A deeper heading after a list of even deeper ones (### then ##) joins that list.
      const prev = cur.last.lastElementChild;
      const list = prev instanceof HTMLUListElement ? prev : cur.last.appendChild(doc.createElement('ul'));
      cur = { list, level: h.level, last: (list.lastElementChild as HTMLLIElement | null) ?? null };
      stack.push(cur);
    }
    const item = doc.createElement('li');
    const id = headingId(h);
    const label = doc.createElement(id ? 'a' : 'span');
    if (id) label.setAttribute('href', `#${encodeURIComponent(id)}`);
    label.textContent = h.text;
    item.append(label);
    cur.list.append(item);
    cur.last = item;
  }
  nav.replaceChildren(root);
}
