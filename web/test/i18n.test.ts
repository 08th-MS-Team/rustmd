import { describe, expect, it } from 'vitest';
import { editorPhrases, toLanguage } from '../src/i18n';

describe('i18n', () => {
  it('言語の指定が無いか未知の値のとき、日本語にする', () => {
    expect(toLanguage(undefined)).toBe('ja');
    expect(toLanguage('fr')).toBe('ja');
    expect(toLanguage('en')).toBe('en');
  });

  it('日本語のとき、検索パネルの文言を日本語にし、英語のときは CodeMirror の英語のままにする', () => {
    expect(editorPhrases('ja')['Find']).toBe('検索');
    expect(editorPhrases('ja')['replace all']).toBe('すべて置換');
    expect(editorPhrases('ja')['Completions']).toBe('補完候補');
    expect(editorPhrases('en')).toEqual({});
  });
});
