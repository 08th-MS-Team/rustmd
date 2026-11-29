// UI language of the page (Japanese by default, English optional). The native side sends the
// language in config.apply; the editor's built-in texts (search panel, go to line) are translated
// with CodeMirror's EditorState.phrases.

export type Language = 'ja' | 'en';

export const DEFAULT_LANGUAGE: Language = 'ja';

export function toLanguage(value: unknown): Language {
  return value === 'en' ? 'en' : DEFAULT_LANGUAGE;
}

// Keys are CodeMirror's English phrases (@codemirror/search, @codemirror/view).
const JA_PHRASES: Record<string, string> = {
  Find: '検索',
  Replace: '置換',
  next: '次へ',
  previous: '前へ',
  all: 'すべて選択',
  'match case': '大文字と小文字を区別',
  regexp: '正規表現',
  'by word': '単語単位',
  replace: '置換',
  'replace all': 'すべて置換',
  close: '閉じる',
  'current match': '現在の一致',
  'replaced $ matches': '$ 件を置換しました',
  'replaced match on line $': '$ 行目を置換しました',
  'on line': '行目',
  'Go to line': '指定行へ移動',
  go: '移動',
  'Control character': '制御文字',
};

/** Phrases for EditorState.phrases; English uses CodeMirror's own texts. */
export function editorPhrases(language: Language): Record<string, string> {
  return language === 'ja' ? JA_PHRASES : {};
}

const grouped = (n: number) => n.toLocaleString('en-US');

/** Shown in the preview instead of a document longer than `[Preview] MaxChars`. */
export function previewStoppedText(language: Language, chars: number, max: number): string {
  return language === 'ja'
    ? `文書が大きいため、プレビューを止めています（${grouped(chars)} 文字。上限 ${grouped(max)} 文字）。\n` +
        '上限は mdview.ini の [Preview] MaxChars で変えられます（0 で無制限）。'
    : `The preview is off because the document is large (${grouped(chars)} characters; limit ${grouped(max)}).\n` +
        'Change the limit with [Preview] MaxChars in mdview.ini (0 = no limit).';
}

/** Export and copy as HTML need the preview, which is off for a document longer than `[Preview] MaxChars`. */
export function exportStoppedText(language: Language): string {
  return language === 'ja'
    ? '文書が大きくプレビューを止めているため、書き出せません（[Preview] MaxChars）。'
    : 'Cannot export: the preview is off because the document is large ([Preview] MaxChars).';
}

/** Copy button over code blocks in the preview (preview/copy-code.ts). */
export function copyCodeLabels(language: Language): { copy: string; copied: string; failed: string } {
  return language === 'ja'
    ? { copy: 'コピー', copied: 'コピーしました', failed: 'コピーできません' }
    : { copy: 'Copy', copied: 'Copied', failed: 'Copy failed' };
}
