import { describe, expect, it } from 'vitest';

import { pastedImages, toBase64 } from '../src/editor/paste-image';

const png = new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47])], 'image.png', { type: 'image/png' });
const clip = (text: string, files: File[]) => ({
  getData: (type: string) => (type === 'text/plain' ? text : ''),
  files: files as unknown as FileList,
});

describe('pastedImages', () => {
  it('takes image files when the clipboard has no text', () => {
    expect(pastedImages(clip('', [png]))).toEqual([png]);
  });

  it('leaves the paste to the editor when there is text as well', () => {
    expect(pastedImages(clip('A1\tB1', [png]))).toEqual([]);
  });

  it('ignores files that are not supported images', () => {
    const svg = new File(['<svg/>'], 'a.svg', { type: 'image/svg+xml' });
    const txt = new File(['x'], 'a.txt', { type: 'text/plain' });
    expect(pastedImages(clip('', [svg, txt]))).toEqual([]);
    expect(pastedImages(clip('', []))).toEqual([]);
  });
});

describe('toBase64', () => {
  it('encodes the bytes', async () => {
    expect(await toBase64(png)).toBe('iVBORw==');
    expect(await toBase64(new Blob([]))).toBe('');
  });

  it('handles blobs larger than one chunk', async () => {
    const bytes = new Uint8Array(100_000).map((_, i) => i * 7);
    const decoded = Uint8Array.from(atob(await toBase64(new Blob([bytes]))), (c) => c.charCodeAt(0));
    expect(decoded).toEqual(bytes);
  });
});
