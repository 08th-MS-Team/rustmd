// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest';
import { CopyCodeButton, codeText } from '../src/preview/copy-code';
import { copyCodeLabels } from '../src/i18n';

function rect(left: number, top: number, width: number, height: number): DOMRect {
  return { left, top, width, height, right: left + width, bottom: top + height, x: left, y: top } as DOMRect;
}

/** A host with one visible pane holding a code block, and a hidden pane holding another. */
function setup(write = vi.fn<(text: string) => Promise<void>>(async () => {})) {
  document.body.innerHTML = `
    <div id="preview">
      <div class="preview" id="a"><p>text</p><pre id="code"><code class="hljs"><span>const</span> x = 1;\nx++;\n</code></pre></div>
      <div class="preview" id="b" hidden><pre id="other"><code>hidden\n</code></pre></div>
    </div>`;
  const host = document.getElementById('preview')!;
  const pane = document.getElementById('a')!;
  const pre = document.getElementById('code')!;
  host.getBoundingClientRect = () => rect(0, 0, 800, 600);
  pane.getBoundingClientRect = () => rect(0, 0, 800, 600);
  Object.defineProperty(pane, 'clientWidth', { value: 780 });
  Object.defineProperty(pane, 'clientHeight', { value: 600 });
  pre.getBoundingClientRect = () => rect(20, 100, 700, 120);
  const button = new CopyCodeButton(host, { labels: () => copyCodeLabels('ja'), write });
  Object.defineProperty(button.el, 'offsetWidth', { value: 60 });
  Object.defineProperty(button.el, 'offsetHeight', { value: 22 });
  const over = (el: Element) => el.dispatchEvent(new MouseEvent('mouseover', { bubbles: true }));
  return { host, pane, pre, button, write, over };
}

describe('codeText', () => {
  it('copies the shown text without the final newline', () => {
    const pre = document.createElement('pre');
    pre.innerHTML = '<code><span class="hljs-keyword">let</span> a = 1;\n\nb\n</code>';
    expect(codeText(pre)).toBe('let a = 1;\n\nb');
  });
});

describe('CopyCodeButton', () => {
  it('appears over the hovered code block, outside the preview content', () => {
    const { host, pre, button, over } = setup();
    expect(button.el.hidden).toBe(true);
    over(pre.querySelector('span')!);
    expect(button.current).toBe(pre);
    expect(button.el.hidden).toBe(false);
    expect(button.el.textContent).toBe('コピー');
    // Top right corner of the block, inside the pane's client area.
    expect(button.el.style.top).toBe('106px');
    expect(button.el.style.right).toBe(`${800 - (720 - 6)}px`);
    // Not part of what export and print take (the panes).
    expect(button.el.parentElement).toBe(host);
    expect(host.querySelector('.preview .code-copy')).toBeNull();
  });

  it('stays in view while the block scrolls under the top of the pane, and hides when it is too short', () => {
    const { pane, pre, button, over } = setup();
    over(pre);
    pre.getBoundingClientRect = () => rect(20, -50, 700, 120);
    pane.dispatchEvent(new Event('scroll'));
    expect(button.el.style.top).toBe('6px');
    pre.getBoundingClientRect = () => rect(20, -100, 700, 120);
    pane.dispatchEvent(new Event('scroll'));
    expect(button.el.hidden).toBe(true);
  });

  it('hides away from code blocks and ignores hidden panes', () => {
    const { host, pre, button, over } = setup();
    over(pre);
    over(host.querySelector('p')!);
    expect(button.current).toBeNull();
    expect(button.el.hidden).toBe(true);
    over(document.getElementById('other')!);
    expect(button.current).toBeNull();
    over(pre);
    host.dispatchEvent(new MouseEvent('mouseleave'));
    expect(button.el.hidden).toBe(true);
  });

  it('copies the code and shows the result', async () => {
    const { pre, button, write, over } = setup();
    over(pre);
    button.el.click();
    await vi.waitFor(() => expect(button.el.dataset.state).toBe('copied'));
    expect(write).toHaveBeenCalledWith('const x = 1;\nx++;');
    expect(button.el.textContent).toBe('コピーしました');
    // Moving to another block resets the label.
    over(document.querySelector('p')!);
    over(pre);
    expect(button.el.textContent).toBe('コピー');
  });

  it('says so when the clipboard refuses', async () => {
    const { pre, button, over } = setup(vi.fn(async () => Promise.reject(new Error('denied'))));
    over(pre);
    await button.copy();
    expect(button.el.dataset.state).toBe('failed');
    expect(button.el.textContent).toBe('コピーできません');
  });

  it('does not let the click reach the preview (links, task boxes)', () => {
    const { host, pre, button, over } = setup();
    const onClick = vi.fn();
    host.addEventListener('click', onClick);
    over(pre);
    button.el.click();
    expect(onClick).not.toHaveBeenCalled();
  });
});
