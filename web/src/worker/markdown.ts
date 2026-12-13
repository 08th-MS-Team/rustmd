// The markdown-it instance used by the render worker (and by unit tests).
import MarkdownIt, { type MarkdownIt as MarkdownItInstance } from 'markdown-it';
import deflist from 'markdown-it-deflist';
import footnote from 'markdown-it-footnote';
import taskLists from 'markdown-it-task-lists';
import { highlight } from './highlight';
import { headingSlug } from './blocks';
import { alertsPlugin } from './plugins/alerts';
import { emojiPlugin } from './plugins/emoji';
import { frontMatterPlugin } from './plugins/frontmatter';
import { mathPlaceholder, mathPlugin } from './plugins/math';
import { tocPlugin } from './plugins/toc';

import { slugify } from '../slug';

export { slugify };

export function createMarkdown(): MarkdownItInstance {
  const md = new MarkdownIt({ html: true, linkify: true, breaks: false });
  md.use(frontMatterPlugin)
    .use(mathPlugin)
    .use(alertsPlugin)
    .use(footnote)
    .use(deflist)
    .use(tocPlugin)
    .use(emojiPlugin);
  // Enabled: a click in the preview flips the item in the source (main.ts).
  md.use(taskLists, { enabled: true });

  const escape = md.utils.escapeHtml;
  md.renderer.rules.fence = (tokens, idx) => {
    const token = tokens[idx]!;
    const lang = token.info.trim().split(/\s+/)[0]!.toLowerCase();
    const code = token.content;
    if (lang === 'math') return mathPlaceholder(code.replace(/\n$/, ''), true);
    // Diagrams are rendered on the main thread (design doc 6.7); the source stays visible until then.
    if (lang === 'mermaid') return `<div class="mermaid md-pending">${escape(code)}</div>\n`;
    const highlighted = highlight(code, lang);
    const cls = lang ? ` class="hljs language-${escape(lang)}"` : '';
    return `<pre><code${cls}>${highlighted ?? escape(code)}</code></pre>\n`;
  };

  // <!-- pagebreak --> forces a page break in print / PDF (design doc 6.8).
  const htmlBlock = md.renderer.rules.html_block;
  md.renderer.rules.html_block = (tokens, idx, options, env, self) => {
    if (/^<!--\s*pagebreak\s*-->$/i.test(tokens[idx]!.content.trim())) return '<div class="page-break"></div>\n';
    return htmlBlock ? htmlBlock(tokens, idx, options, env, self) : tokens[idx]!.content;
  };

  // Heading ids for in-document links (#section).
  const headingOpen = md.renderer.rules.heading_open;
  md.renderer.rules.heading_open = (tokens, idx, options, env, self) => {
    const id = headingSlug(tokens[idx + 1]);
    if (id) tokens[idx]!.attrSet('id', id);
    return headingOpen ? headingOpen(tokens, idx, options, env, self) : self.renderToken(tokens, idx, options);
  };
  return md;
}
