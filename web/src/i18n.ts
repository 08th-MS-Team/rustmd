// UI language of the page (Japanese by default, English optional). The native side sends the
// language in config.apply; the editor's built-in texts (search panel, go to line) are translated
// with CodeMirror's EditorState.phrases.

export type Language = 'ja' | 'en';

export const DEFAULT_LANGUAGE: Language = 'ja';

export function toLanguage(value: unknown): Language {
  return value === 'en' ? 'en' : DEFAULT_LANGUAGE;
}

// Keys are CodeMirror's English phrases (@codemirror/search, @codemirror/view) and our own (state.phrase).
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
  // Read aloud by screen readers.
  Completions: '補完候補',
  'Selection deleted': '選択範囲を削除しました',
  // Mark on a link whose file does not exist (editor/doc-links.ts).
  'File not found': 'ファイルが見つかりません',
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
        '上限は rustmd.ini の [Preview] MaxChars で変えられます（0 で無制限）。'
    : `The preview is off because the document is large (${grouped(chars)} characters; limit ${grouped(max)}).\n` +
        'Change the limit with [Preview] MaxChars in rustmd.ini (0 = no limit).';
}

/** Shown in the preview when rendering failed twice in a row (design doc 6.4); the next edit tries again. */
export function previewFailedText(language: Language): string {
  return language === 'ja'
    ? 'プレビューを作れませんでした。文書を編集すると、もう一度作ります。'
    : 'The preview could not be rendered. Edit the document to try again.';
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

/** Find box of the preview (preview/find-bar.ts). */
export interface FindLabels {
  find: string;
  previous: string;
  next: string;
  matchCase: string;
  close: string;
  none: string;
}

export function findLabels(language: Language): FindLabels {
  return language === 'ja'
    ? {
        find: 'プレビュー内を検索',
        previous: '前へ (Shift+Enter)',
        next: '次へ (Enter)',
        matchCase: '大文字と小文字を区別',
        close: '閉じる (Esc)',
        none: '一致なし',
      }
    : {
        find: 'Find in preview',
        previous: 'Previous (Shift+Enter)',
        next: 'Next (Enter)',
        matchCase: 'Match case',
        close: 'Close (Esc)',
        none: 'No results',
      };
}

/** Command palette (palette/palette.ts). */
export interface PaletteLabels {
  title: string;
  placeholder: string;
  none: string;
  recent: string;
}

export function paletteLabels(language: Language): PaletteLabels {
  return language === 'ja'
    ? {
        title: 'コマンドパレット',
        placeholder: 'コマンド名を入力',
        none: '一致するコマンドはありません',
        recent: '最近使った',
      }
    : {
        title: 'Command palette',
        placeholder: 'Type a command name',
        none: 'No matching commands',
        recent: 'recently used',
      };
}
