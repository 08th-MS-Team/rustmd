// Markdown syntax colors for the editor, taken from the theme's CSS variables.
import { HighlightStyle } from '@codemirror/language';
import { EditorView } from '@codemirror/view';
import { tags as t } from '@lezer/highlight';

export const markdownHighlight = HighlightStyle.define([
  { tag: t.heading, color: 'var(--syntax-heading)', fontWeight: 'bold' },
  { tag: t.emphasis, color: 'var(--syntax-emphasis)', fontStyle: 'italic' },
  { tag: t.strong, color: 'var(--syntax-emphasis)', fontWeight: 'bold' },
  { tag: t.strikethrough, textDecoration: 'line-through' },
  { tag: t.monospace, color: 'var(--syntax-code)' },
  { tag: [t.link, t.url], color: 'var(--syntax-link)' },
  { tag: t.quote, color: 'var(--editor-muted)', fontStyle: 'italic' },
  { tag: [t.processingInstruction, t.meta, t.contentSeparator, t.labelName], color: 'var(--editor-muted)' },
  { tag: t.list, color: 'var(--syntax-heading)' },
]);

export const editorColors = EditorView.theme({
  '&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection':
    { background: 'var(--editor-selection)' },
  '.cm-cursor, .cm-dropCursor': { borderLeftColor: 'var(--editor-cursor)' },
  '.cm-searchMatch': { backgroundColor: 'color-mix(in srgb, var(--accent) 30%, transparent)' },
  '.cm-panels': { backgroundColor: 'var(--ui-bg)', color: 'var(--ui-fg)' },
});
