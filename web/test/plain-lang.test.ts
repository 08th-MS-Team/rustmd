import { CompletionContext, type CompletionResult } from '@codemirror/autocomplete';
import { markdown, markdownLanguage } from '@codemirror/lang-markdown';
import { ensureSyntaxTree, syntaxTree } from '@codemirror/language';
import { EditorState } from '@codemirror/state';
import { describe, expect, it } from 'vitest';

const doc = [
  '# 見出し',
  '',
  '<div class="note" onclick="go(1)">本文</div>',
  '',
  '<script>const x = 1 < 2;</script>',
  '',
  '<style>.a { color: red }</style>',
  '',
  'インライン <kbd>Ctrl</kbd> と **太字**',
].join('\n');

function stateOf(text: string): EditorState {
  return EditorState.create({ doc: text, extensions: markdown({ base: markdownLanguage }) });
}

describe('Markdown 中の HTML（JavaScript / CSS の文法を省いた lang-html）', () => {
  it('<script> / <style> / on 属性を含む文書のとき、最後まで構文解析できる', () => {
    const state = stateOf(doc);
    const tree = ensureSyntaxTree(state, state.doc.length, 5000);
    expect(tree).not.toBeNull();
    expect(tree!.length).toBe(state.doc.length);
  });

  it('HTML のタグのとき、HTML の構文ノードとして解析する', () => {
    const state = stateOf(doc);
    ensureSyntaxTree(state, state.doc.length, 5000);
    const at = doc.indexOf('<kbd>') + 2;
    const names: string[] = [];
    for (let node: ReturnType<typeof syntaxTree>['topNode'] | null = syntaxTree(state).resolveInner(at, 1); node;) {
      names.push(node.name);
      node = node.parent;
    }
    expect(names).toContain('TagName');
  });

  it('< を打ったとき、これまでと同じ HTML タグの候補を出す', async () => {
    const text = 'テキスト <de';
    const state = stateOf(text);
    const sources = state.languageDataAt<(c: CompletionContext) => CompletionResult | null>(
      'autocomplete',
      text.length,
    );
    const results = await Promise.all(sources.map((s) => s(new CompletionContext(state, text.length, false))));
    const labels = results.flatMap((r) => r?.options.map((o) => o.label) ?? []);
    expect(labels).toContain('<details');
    expect(labels).toContain('<div');
  });
});
