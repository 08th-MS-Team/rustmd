// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { exportBody, exportDocument } from '../src/export/export';
import { Preview } from '../src/preview/preview';
import { packBlocks, type RenderResult } from '../src/protocol';

const BASE = 'https://doc.rustmd/1/';

function preview(html: string): Preview {
  const p = new Preview(document.createElement('div'));
  p.setBaseUrl(BASE);
  const r: RenderResult = {
    type: 'result',
    seq: 1,
    tabId: 1,
    prefix: 0,
    suffix: 0,
    lineDelta: 0,
    blocks: packBlocks([{ html, line: 0, endLine: 0 }]),
    lineCount: 1,
    headings: null,
    workerMs: 0,
  };
  p.apply(r, () => {});
  return p;
}

// The document server answers only for files inside the document folder (design doc 10).
// A minimal response whose blob is jsdom's own Blob: jsdom's FileReader cannot read the Blob of Node's
// Response (it fails or loses the type depending on the Node version).
function serveDocumentFolder() {
  vi.stubGlobal(
    'fetch',
    vi.fn(async (url: string) => {
      const ok = url.startsWith(BASE);
      return { ok, status: ok ? 200 : 404, blob: async () => new Blob(['png'], { type: 'image/png' }) };
    }),
  );
}

afterEach(() => vi.unstubAllGlobals());

describe('exportBody images', () => {
  it('embeds images of the document folder as data URLs', async () => {
    serveDocumentFolder();
    const html = await exportBody(preview('<p><img src="same.png" alt="same"><img src="img/sub.png" alt="sub"></p>'), {
      images: 'embed',
    });
    const imgs = [...new DOMParser().parseFromString(html, 'text/html').querySelectorAll('img')];
    expect(imgs.map((i) => i.getAttribute('src')?.startsWith('data:image/png;base64,'))).toEqual([true, true]);
  });

  it('leaves out images outside the document folder when embedding, keeping the alt text', async () => {
    serveDocumentFolder();
    const html = await exportBody(preview('<p>a <img src="../up.png" alt="parent"> b</p>'), { images: 'embed' });
    expect(html).not.toContain('<img');
    expect(html).not.toContain('up.png');
    expect(html).toContain('a parent b');
  });

  it('keeps remote images and relative paths as written when not embedding', async () => {
    serveDocumentFolder();
    const p = preview('<p><img src="https://example.com/r.png" alt="r"><img src="../up.png" alt="u"></p>');
    expect(await exportBody(p, { images: 'relative' })).toContain('src="../up.png"');
    const embedded = await exportBody(p, { images: 'embed' });
    expect(embedded).toContain('src="https://example.com/r.png"');
  });
});

describe('タスクリストの書き出し', () => {
  it('書き出すとき、チェックボックスを操作できないようにする', async () => {
    const html = await exportBody(
      preview('<ul><li><input class="task-list-item-checkbox" type="checkbox"> t</li></ul>'),
      {
        images: 'relative',
      },
    );
    expect(html).toMatch(/<input[^>]*disabled/);
  });

  it('sets the document language of the exported page', async () => {
    const p = preview('<p>x</p>');
    expect(await exportDocument(p, { lang: 'en' })).toContain('<html lang="en"');
    expect(await exportDocument(p)).toContain('<html lang="ja"');
  });

  it('PDF だけに使う文書は、画面では中身を描かない（印刷には出す）', async () => {
    const p = preview('<p>x</p>');
    const printOnly = await exportDocument(p, { printOnly: true });
    expect(printOnly).toContain('@media screen{.preview{display:none}}');
    expect(printOnly).toContain('<p>x</p>');
    expect(await exportDocument(p)).not.toContain('@media screen{.preview{display:none}}');
  });

  it('exports only the blocks on the given lines', async () => {
    const p = new Preview(document.createElement('div'));
    p.apply(
      {
        type: 'result',
        seq: 1,
        tabId: 1,
        prefix: 0,
        suffix: 0,
        lineDelta: 0,
        blocks: packBlocks([
          { html: '<p>one</p>', line: 0, endLine: 1 },
          { html: '<p>two</p>', line: 2, endLine: 3 },
          { html: '<p>three</p>', line: 4, endLine: 5 },
        ]),
        lineCount: 6,
        headings: null,
        workerMs: 0,
      },
      () => {},
    );
    const html = await exportBody(p, { lines: { from: 2, to: 3 } });
    expect(html).toContain('two');
    expect(html).not.toContain('one');
    expect(html).not.toContain('three');
  });
});
