import { EditorState } from '@codemirror/state';
import { describe, expect, it } from 'vitest';
import { toggleTask } from '../src/editor/tasks';

/** Applies the toggle to `text` and returns the new text, or null when nothing changes. */
const run = (text: string, from: number, to: number, nth: number): string | null => {
  const state = EditorState.create({ doc: text });
  const spec = toggleTask(state, from, to, nth);
  return spec ? state.update(spec).state.doc.toString() : null;
};

describe('タスクリストの切り替え', () => {
  it('未完了の項目のとき、[x] にする', () => {
    expect(run('- [ ] 買い物', 0, 1, 0)).toBe('- [x] 買い物');
  });

  it('完了した項目のとき、[ ] に戻す', () => {
    expect(run('- [x] 買い物\n- [X] 掃除', 0, 2, 1)).toBe('- [x] 買い物\n- [ ] 掃除');
  });

  it('ブロックの中で n 番目の項目を数えるとき、タスクではない行を飛ばす', () => {
    const text = '- [ ] 一\n- 普通の項目\n  1. [ ] 二\n> - [ ] 引用';
    expect(run(text, 0, 4, 1)).toBe('- [ ] 一\n- 普通の項目\n  1. [x] 二\n> - [ ] 引用');
    expect(run(text, 0, 4, 2)).toBe('- [ ] 一\n- 普通の項目\n  1. [ ] 二\n> - [x] 引用');
  });

  it('範囲の外の行のとき、数えない', () => {
    expect(run('- [ ] 外\n\n- [ ] 中', 2, 3, 0)).toBe('- [ ] 外\n\n- [x] 中');
  });

  it('該当する項目がないとき、何もしない', () => {
    expect(run('- [ ] 一', 0, 1, 3)).toBeNull();
    expect(run('-[ ] 空白なし', 0, 1, 0)).toBeNull();
    expect(run('- [ ]', 0, 1, 0)).toBeNull();
  });
});
