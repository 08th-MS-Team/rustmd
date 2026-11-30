// Heading ids shared by the render worker (preview anchors) and the editor (link completion).

/** GitHub-like heading id: lower case, spaces to '-', punctuation removed (non-ASCII letters kept). */
export function slugify(text: string): string {
  return text
    .trim()
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\p{M}\s_-]/gu, '')
    .replace(/\s/g, '-');
}
