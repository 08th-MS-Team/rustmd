// @vitest-environment jsdom
import katex from 'katex';
import { describe, expect, it } from 'vitest';
import { isMathReady, loadMath, renderTex } from '../src/ext/math';

describe('loadMath', () => {
  it('KaTeX を読み込む前のとき、renderTex は例外を投げる', () => {
    expect(isMathReady()).toBe(false);
    expect(() => renderTex('x', false)).toThrow(/not loaded/);
  });

  it('読み込みに失敗したとき、拒否し、次の呼び出しでもう一度読み込む', async () => {
    const first = loadMath();
    document.head.querySelector('script[src="katex.js"]')!.dispatchEvent(new Event('error'));
    await expect(first).rejects.toThrow(/failed to load katex\.js/);
    expect(document.head.querySelectorAll('script[src="katex.js"]')).toHaveLength(0);
    void loadMath().catch(() => undefined);
    expect(document.head.querySelectorAll('script[src="katex.js"]')).toHaveLength(1);
  });

  it('katex.js と katex.css が読み込まれたとき、同じ API を返し、以後は同期で描画できる', async () => {
    const pending = loadMath();
    window.__rustmdKatex = katex;
    document.head.querySelector('script[src="katex.js"]')!.dispatchEvent(new Event('load'));
    expect(isMathReady()).toBe(false);
    document.head.querySelector('link[href="katex.css"]')!.dispatchEvent(new Event('load'));
    expect(await pending).toBe(katex);
    expect(isMathReady()).toBe(true);
    expect(renderTex('E = mc^2', false)).toContain('class="katex"');
    expect(await loadMath()).toBe(katex);
  });
});
