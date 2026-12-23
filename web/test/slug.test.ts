import { describe, expect, it } from 'vitest';
import { fragmentId, headingId, slugify } from '../src/slug';

describe('fragmentId', () => {
  it('finds the heading a link points to, escaped or not', () => {
    const heading = { text: '使い方 (基本)' };
    expect(fragmentId('使い方-基本')).toBe(headingId(heading));
    expect(fragmentId(encodeURIComponent(slugify(heading.text)))).toBe(headingId(heading));
  });

  it('keeps a "%" that is not an escape', () => {
    expect(fragmentId('100%')).toBe('100%');
  });
});
