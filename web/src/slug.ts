// Heading ids shared by the render worker (preview anchors) and the editor (link completion).

/** GitHub-like heading id: lower case, spaces to '-', punctuation removed (non-ASCII letters kept). */
export function slugify(text: string): string {
  return text
    .trim()
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\p{M}\s_-]/gu, '')
    .replace(/\s/g, '-');
}

/** Anchor id of a heading from the worker (see `Heading.id`). */
export function headingId(h: { text: string; id?: string }): string {
  return h.id ?? slugify(h.text);
}

/** The id a link's fragment (the part after "#") stands for. */
export function fragmentId(fragment: string): string {
  try {
    return decodeURIComponent(fragment);
  } catch {
    return fragment; // a "%" that is not an escape
  }
}
