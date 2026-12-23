// @vitest-environment jsdom
import katex from 'katex';
import { describe, expect, it } from 'vitest';
import { renderMathElement, renderTex, useKatex } from '../src/ext/math';
import { sanitizeSvg, sanitizeToFragment, sanitizeToHtml } from '../src/preview/sanitize';

useKatex(katex);

describe('renderTex', () => {
  it('正しい数式のとき、KaTeX の HTML を返す', () => {
    const html = renderTex('E = mc^2', false);
    expect(html).toContain('class="katex"');
    expect(html).not.toContain('math-error');
  });

  it('ディスプレイ数式のとき、katex-display で囲む', () => {
    expect(renderTex('\\int_0^1 x\\,dx', true)).toContain('katex-display');
  });

  it('同じ式でもインラインとディスプレイのとき、別々に描画する', () => {
    expect(renderTex('x', true)).not.toBe(renderTex('x', false));
  });

  it('同じ式を 2 回描画するとき、キャッシュから同じ結果を返す', () => {
    const tex = '\\frac{a}{b} + 1';
    expect(renderTex(tex, false)).toBe(renderTex(tex, false));
  });

  it('構文が誤っているとき、元の式とエラーメッセージを .math-error で示す', () => {
    const html = renderTex('\\frac{1}{', false);
    expect(html).toContain('class="math-error"');
    expect(html).toContain('\\frac{1}{');
    expect(html).toMatch(/title="[^"]+"/);
  });

  it('誤った式に HTML の特殊文字が含まれるとき、エスケープしてタグとして解釈させない', () => {
    const html = renderTex('<img src=x onerror=alert(1)> \\frac{', false);
    expect(html).not.toContain('<img');
    expect(html).toContain('&lt;img');
  });

  it('\\href などの危険なコマンドのとき、リンクを生成しない（trust: false）', () => {
    expect(renderTex('\\href{javascript:alert(1)}{x}', false)).not.toContain('javascript:');
  });
});

describe('renderMathElement', () => {
  it('未描画の目印が付いた要素のとき、数式を描画して目印を外す', () => {
    const el = document.createElement('span');
    el.className = 'math md-pending';
    el.textContent = 'a^2';
    renderMathElement(el);
    expect(el.classList.contains('md-pending')).toBe(false);
    expect(el.querySelector('.katex')).not.toBeNull();
  });

  it('math-display クラスを持つ要素のとき、ディスプレイ数式として描画する', () => {
    const el = document.createElement('div');
    el.className = 'math math-display md-pending';
    el.textContent = 'b^2';
    renderMathElement(el);
    expect(el.querySelector('.katex-display')).not.toBeNull();
  });
});

describe('sanitize', () => {
  it('script やイベント属性を含む HTML のとき、取り除いてからプレビューに渡す', () => {
    const html = sanitizeToHtml('<p onclick="alert(1)">a</p><script>alert(2)</script>');
    expect(html).toBe('<p>a</p>');
  });

  it('style や form のタグのとき、プレビューの見た目や送信を乗っ取らせない', () => {
    expect(sanitizeToHtml('<style>body{display:none}</style><form action="x"><input></form>ok')).toBe('<input>ok');
  });

  it('DocumentFragment を求められたとき、無害化した DOM を返す', () => {
    const fragment = sanitizeToFragment('<a href="javascript:alert(1)">x</a><b>y</b>');
    const a = fragment.querySelector('a');
    expect(a?.getAttribute('href')).toBeNull();
    expect(fragment.querySelector('b')?.textContent).toBe('y');
  });

  it('Mermaid の SVG のとき、図に必要な style は残し script は取り除く', () => {
    const svg = sanitizeSvg('<svg><style>.a{fill:red}</style><script>alert(1)</script><rect class="a"/></svg>');
    expect(svg).toContain('<style>');
    expect(svg).toContain('<rect');
    expect(svg).not.toContain('script');
  });

  it('Mermaid の SVG が mermaid クラスを持つとき、外側の要素と区別できるように外す', () => {
    expect(sanitizeSvg('<svg class="mermaid mermaid-pie"><g class="mermaid"/></svg>')).toBe(
      '<svg class="mermaid-pie"><g class="mermaid"></g></svg>',
    );
    expect(sanitizeSvg('')).toBe('');
  });
});
