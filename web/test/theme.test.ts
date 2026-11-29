// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import { applyTheme } from '../src/theme/theme';

describe('applyTheme', () => {
  it('sets known colors, ignores invalid ones and reports dark changes', () => {
    const root = document.createElement('div');
    expect(
      applyTheme({ dark: true, colors: { EditorBackground: '#112233', Accent: 'red;', Bogus: '#000000' } }, root),
    ).toBe(true);
    expect(root.dataset.theme).toBe('dark');
    expect(root.style.getPropertyValue('--editor-bg')).toBe('#112233');
    expect(root.style.getPropertyValue('--accent')).toBe('');
    expect(applyTheme({ dark: true }, root)).toBe(false);
    expect(applyTheme({ dark: false }, root)).toBe(true);
  });
  it('injects user css once', () => {
    applyTheme({ css: 'p{}' });
    applyTheme({ css: 'h1{}' });
    const styles = document.querySelectorAll('#user-css');
    expect(styles.length).toBe(1);
    expect(styles[0]!.textContent).toBe('h1{}');
  });
});
