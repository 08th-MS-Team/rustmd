import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ScrollSync, type SyncPane } from '../src/preview/sync';

interface FakeScroller {
  scrollTop: number;
  scrollHeight: number;
  clientHeight: number;
}

interface FakePane extends SyncPane {
  el: FakeScroller;
  line: number;
  scrolledTo: number[];
}

const pane = (scrollTop: number, scrollHeight = 1000, clientHeight = 200, line = 0): FakePane => {
  const el: FakeScroller = { scrollTop, scrollHeight, clientHeight };
  const p: FakePane = {
    el,
    line,
    scrolledTo: [],
    scroller: () => el as unknown as HTMLElement,
    topLine: () => p.line,
    scrollToLine: (n) => p.scrolledTo.push(n),
  };
  return p;
};

let now = 0;
let frames: FrameRequestCallback[] = [];
const runFrames = () => {
  const current = frames;
  frames = [];
  current.forEach((cb) => cb(now));
};

beforeEach(() => {
  now = 1000;
  frames = [];
  vi.spyOn(performance, 'now').mockImplementation(() => now);
  vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => frames.push(cb));
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe('ScrollSync.follow', () => {
  it('エディタが先頭にあるとき、プレビューを先頭に戻す', () => {
    const editor = pane(0);
    const preview = pane(300);
    new ScrollSync([editor, preview]).follow(0);
    expect(preview.el.scrollTop).toBe(0);
    expect(preview.scrolledTo).toEqual([]);
  });

  it('エディタが末尾にあるとき、行の対応に関係なくプレビューも末尾まで送る', () => {
    const editor = pane(800);
    const preview = pane(0, 3000, 500);
    new ScrollSync([editor, preview]).follow(0);
    expect(preview.el.scrollTop).toBe(2500);
  });

  it('エディタが途中にあるとき、先頭行をプレビューの同じ行に合わせる', () => {
    const editor = pane(400, 1000, 200, 42.5);
    const preview = pane(0);
    new ScrollSync([editor, preview]).follow(0);
    expect(preview.scrolledTo).toEqual([42.5]);
  });

  it('プレビュー側を動かしたとき、エディタを同じ行に合わせる', () => {
    const editor = pane(0);
    const preview = pane(400, 1000, 200, 7);
    new ScrollSync([editor, preview]).follow(1);
    expect(editor.scrolledTo).toEqual([7]);
  });

  it('スクロールできない短い文書のとき、相手を先頭に置く', () => {
    const editor = pane(0, 100, 200);
    const preview = pane(50);
    new ScrollSync([editor, preview]).follow(0);
    expect(preview.el.scrollTop).toBe(0);
  });

  it('スクロール要素がまだ無いとき、何もしない', () => {
    const editor = pane(400, 1000, 200, 3);
    const preview: SyncPane = { scroller: () => null, topLine: () => 0, scrollToLine: vi.fn() };
    new ScrollSync([editor, preview]).follow(0);
    expect(preview.scrollToLine).not.toHaveBeenCalled();
  });
});

describe('ScrollSync.placePreview', () => {
  it('プレビューが空の間にエディタを動かしたとき、描画のあとにその行へ合わせる', () => {
    const preview = pane(0);
    new ScrollSync([pane(400, 1000, 200, 42.5), preview]).placePreview(undefined);
    expect(preview.scrolledTo).toEqual([42.5]);
  });

  it('開いた位置から動かしたとき、開いた位置へは戻さない', () => {
    const preview = pane(0);
    new ScrollSync([pane(400, 1000, 200, 42.5), preview]).placePreview(10);
    expect(preview.scrolledTo).toEqual([42.5]);
  });

  it('エディタが開いた位置のままのとき、プレビューを開いた位置へ送る', () => {
    const preview = pane(0);
    new ScrollSync([pane(400, 1000, 200, 10.2), preview]).placePreview(10);
    expect(preview.scrolledTo).toEqual([10]);
  });

  it('先頭で開いて動かしていないとき、何もしない', () => {
    const preview = pane(0);
    new ScrollSync([pane(0), preview]).placePreview(undefined);
    expect(preview.scrolledTo).toEqual([]);
  });

  it('同期が無効のとき、エディタを動かしていても開いた位置へ送る', () => {
    const preview = pane(0);
    const sync = new ScrollSync([pane(400, 1000, 200, 42.5), preview]);
    sync.enabled = false;
    sync.placePreview(10);
    expect(preview.scrolledTo).toEqual([10]);
  });

  it('エディタが隠れているとき、開いた位置へ送る', () => {
    const editor = pane(400, 1000, 200, 42.5);
    editor.shown = () => false;
    const preview = pane(0);
    new ScrollSync([editor, preview]).placePreview(10);
    expect(preview.scrolledTo).toEqual([10]);
  });

  it('エディタがまだ開いた位置へ移る途中のとき、着いた後のスクロールに追従する', () => {
    const editor = pane(0, 1000, 200, 0);
    const preview = pane(0);
    const sync = new ScrollSync([editor, preview]);
    sync.placePreview(10);
    editor.el.scrollTop = 400;
    editor.line = 10;
    sync.scrolled(0);
    runFrames();
    expect(preview.scrolledTo).toEqual([10]);
  });
});

describe('ScrollSync.scrolled', () => {
  it('スクロールイベントが続けて来たとき、1 フレームにつき 1 回だけ追従する', () => {
    const editor = pane(400, 1000, 200, 10);
    const preview = pane(0);
    const sync = new ScrollSync([editor, preview]);
    sync.scrolled(0);
    sync.scrolled(0);
    sync.scrolled(0);
    expect(frames).toHaveLength(1);
    runFrames();
    expect(preview.scrolledTo).toEqual([10]);
  });

  it('追従で動かした側からはね返ってきたスクロールのとき、無視して往復を防ぐ', () => {
    const editor = pane(400, 1000, 200, 10);
    const preview = pane(0);
    const sync = new ScrollSync([editor, preview]);
    sync.follow(0);
    sync.scrolled(1);
    expect(frames).toHaveLength(0);
    now += 200;
    sync.scrolled(1);
    expect(frames).toHaveLength(1);
  });

  it('同期を無効にしているとき、スクロールしても追従しない', () => {
    const editor = pane(400, 1000, 200, 10);
    const preview = pane(0);
    const sync = new ScrollSync([editor, preview]);
    sync.enabled = false;
    sync.scrolled(0);
    expect(frames).toHaveLength(0);
  });

  it('フレームを待つ間に同期が無効になったとき、追従しない', () => {
    const editor = pane(400, 1000, 200, 10);
    const preview = pane(0);
    const sync = new ScrollSync([editor, preview]);
    sync.scrolled(0);
    sync.enabled = false;
    runFrames();
    expect(preview.scrolledTo).toEqual([]);
  });

  it('両方の位置を明示的に決めた直後のとき、どちらのスクロールも一時的に無視する', () => {
    const sync = new ScrollSync([pane(400), pane(400)]);
    sync.suppress();
    sync.scrolled(0);
    sync.scrolled(1);
    expect(frames).toHaveLength(0);
  });

  it('片方のペインが表示モードで隠れているとき、スクロールしても追従しない', () => {
    const editor = pane(400, 1000, 200, 10);
    const preview = pane(0);
    preview.shown = () => false;
    const sync = new ScrollSync([editor, preview]);
    sync.scrolled(0);
    expect(frames).toHaveLength(0);
    sync.follow(0);
    sync.follow(1);
    expect(preview.scrolledTo).toEqual([]);
    expect(editor.scrolledTo).toEqual([]);
  });

  it('フレームを待つ間にペインが隠れたとき、追従しない', () => {
    // An outline jump in "editor only" right after the switch: the editor must stay on the heading.
    const editor = pane(400, 1000, 200, 10);
    const preview = pane(400, 1000, 200, 3);
    let previewShown = true;
    preview.shown = () => previewShown;
    const sync = new ScrollSync([editor, preview]);
    sync.scrolled(1);
    previewShown = false;
    runFrames();
    expect(editor.scrolledTo).toEqual([]);
    expect(editor.el.scrollTop).toBe(400);
  });

  it('隠れていたペインが表示に戻ったとき、また追従する', () => {
    const editor = pane(400, 1000, 200, 10);
    const preview = pane(0);
    let previewShown = false;
    preview.shown = () => previewShown;
    const sync = new ScrollSync([editor, preview]);
    sync.scrolled(0);
    previewShown = true;
    sync.scrolled(0);
    runFrames();
    expect(preview.scrolledTo).toEqual([10]);
  });
});
