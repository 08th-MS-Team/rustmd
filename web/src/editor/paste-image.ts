// Images pasted from the clipboard (design doc 6.6). The host saves them next to the document and
// inserts `![](...)` links, the same way as for dropped image files.

/** Formats the host can save. The host checks the bytes again; the type here only filters. */
const IMAGE_TYPES = new Set(['image/png', 'image/jpeg', 'image/gif', 'image/webp', 'image/bmp']);

/**
 * Image files to save for a paste, or none when the clipboard also has text: Excel and Word put a
 * picture of the copied cells next to the text, and the text is what should be pasted then.
 */
export function pastedImages(data: Pick<DataTransfer, 'getData' | 'files'>): File[] {
  if (data.getData('text/plain') !== '') return [];
  return Array.from(data.files).filter((f) => IMAGE_TYPES.has(f.type));
}

/** Base64 of a blob's bytes, for the JSON bridge. */
export async function toBase64(blob: Blob): Promise<string> {
  const bytes = new Uint8Array(await blob.arrayBuffer());
  const chunk = 0x8000;
  const parts: string[] = [];
  for (let i = 0; i < bytes.length; i += chunk) {
    parts.push(String.fromCharCode(...bytes.subarray(i, i + chunk)));
  }
  return btoa(parts.join(''));
}
