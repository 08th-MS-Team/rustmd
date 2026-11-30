// Stand-in for @codemirror/lang-javascript and @codemirror/lang-css as imported by
// @codemirror/lang-html (build.mjs and vitest.config.ts redirect those imports here).
// lang-markdown uses lang-html only for HTML tags written in Markdown; lang-html would pull in the
// JavaScript and CSS grammars (about 110 KB of main.js) just to colour the inside of <script>,
// <style> and on* attributes. Here that content is a single plain node instead.
import { NodeType, Parser, Tree, type Input, type PartialParse, type TreeFragment } from '@lezer/common';

const textType = NodeType.define({ id: 0, name: 'Text', top: true });

class PlainParser extends Parser {
  createParse(
    _input: Input,
    _fragments: readonly TreeFragment[],
    ranges: readonly { from: number; to: number }[],
  ): PartialParse {
    const from = ranges[0]?.from ?? 0;
    const to = ranges[ranges.length - 1]?.to ?? from;
    return {
      parsedPos: to,
      stoppedAt: null,
      stopAt() {},
      advance: () => new Tree(textType, [], [], to - from),
    };
  }

  /** lang-html calls configure({ top }) on these parsers; the options do not matter here. */
  configure(): PlainParser {
    return this;
  }
}

const plain = { parser: new PlainParser() };
const noSupport = { support: [] };

export const javascriptLanguage = plain;
export const typescriptLanguage = plain;
export const jsxLanguage = plain;
export const tsxLanguage = plain;
export const cssLanguage = plain;
export function javascript(): typeof noSupport {
  return noSupport;
}
export function css(): typeof noSupport {
  return noSupport;
}
