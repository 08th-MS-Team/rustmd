import { CompletionContext, type CompletionResult, type CompletionSource } from '@codemirror/autocomplete';
import { EditorState } from '@codemirror/state';
import { describe, expect, it } from 'vitest';
import {
  emojiSource,
  fenceLanguageSource,
  headingAnchors,
  headingAnchorSource,
  texCommandSource,
} from '../src/editor/completion';

/** Runs a source with the cursor at `|` in `text`. */
const complete = (source: CompletionSource, text: string): CompletionResult | null => {
  const pos = text.indexOf('|');
  const state = EditorState.create({ doc: text.replace('|', '') });
  return source(new CompletionContext(state, pos, false)) as CompletionResult | null;
};
const labels = (r: CompletionResult | null) => r?.options.map((o) => o.label) ?? [];

describe('補完', () => {
  it('コードフェンスの直後のとき、言語名を候補に出す', () => {
    const r = complete(fenceLanguageSource, '```py|');
    expect(labels(r)).toContain('python');
    expect(r?.from).toBe(3);
  });

  it('フェンスではない行のとき、言語名を出さない', () => {
    expect(complete(fenceLanguageSource, 'text ```py|')).toBeNull();
  });

  it('インライン数式の中で \\ を打ったとき、TeX のコマンドを候補に出す', () => {
    expect(labels(complete(texCommandSource, '式 $\\fr|'))).toContain('\\frac');
  });

  it('$$ ブロックの中のとき、TeX のコマンドを候補に出す', () => {
    expect(labels(complete(texCommandSource, '$$\n\\sq|'))).toContain('\\sqrt');
  });

  it('数式の外のとき、TeX のコマンドを出さない', () => {
    expect(complete(texCommandSource, '$a$ の後 \\fr|')).toBeNull();
  });

  it('リンクの ](# の後のとき、文書内の見出しのアンカーを候補に出す', () => {
    const r = complete(headingAnchorSource, '# はじめに\n## Getting Started\n[戻る](#|)');
    expect(labels(r)).toEqual(['はじめに', 'getting-started']);
  });

  it('コードブロックの中の # 行のとき、見出しとして数えない', () => {
    expect(headingAnchors('# A\n```sh\n# comment\n```\n## **B** c')).toEqual(['a', 'b-c']);
  });

  it(': と 2 文字を打ったとき、絵文字のショートコードを候補に出す', () => {
    const r = complete(emojiSource, '完了 :sm|');
    expect(labels(r)).toContain(':smile:');
    expect(r?.options.find((o) => o.label === ':smile:')?.detail).toBe('😄');
    expect(r?.from).toBe(3);
  });

  it(': の直後や英数字・コロンの後、数式の中では、絵文字を出さない', () => {
    expect(complete(emojiSource, 'Note:|')).toBeNull();
    expect(complete(emojiSource, 'a :s|')).toBeNull();
    expect(complete(emojiSource, '10:30|')).toBeNull();
    expect(complete(emojiSource, 'std::sm|')).toBeNull(); // the second colon follows a colon
    expect(complete(emojiSource, 'std::vector|')).toBeNull();
    expect(complete(emojiSource, '::sm|')).toBeNull();
    expect(complete(emojiSource, '完了:sm|')).not.toBeNull(); // Japanese text needs no space before the colon
    expect(complete(emojiSource, '(:sm|')).not.toBeNull();
    expect(complete(emojiSource, '$a :sm|')).toBeNull();
  });
});
