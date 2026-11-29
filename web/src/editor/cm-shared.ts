// CodeMirror exports shared with lazily loaded bundles (dist/vim.js). Those bundles must use the very
// same module instances as the editor (facets and state fields are compared by identity), so build.mjs
// maps their @codemirror/* imports to this object instead of bundling a second copy. Only the names the
// bundles import are listed, so the main bundle keeps tree-shaking everything else.
import {
  cursorCharBackward,
  cursorCharLeft,
  cursorLineBoundaryBackward,
  cursorLineBoundaryForward,
  indentLess,
  indentMore,
  indentSelection,
  insertNewlineAndIndent,
  redo,
  toggleLineComment,
  undo,
} from '@codemirror/commands';
import { ensureSyntaxTree, foldCode, indentUnit, matchBrackets, StringStream } from '@codemirror/language';
import { RegExpCursor, SearchQuery, setSearchQuery } from '@codemirror/search';
import { EditorSelection, MapMode, Prec, RangeSetBuilder, StateEffect, StateField } from '@codemirror/state';
import { Decoration, Direction, EditorView, runScopeHandlers, showPanel, ViewPlugin } from '@codemirror/view';

export const SHARED_MODULES = {
  '@codemirror/commands': {
    cursorCharBackward,
    cursorCharLeft,
    cursorLineBoundaryBackward,
    cursorLineBoundaryForward,
    indentLess,
    indentMore,
    indentSelection,
    insertNewlineAndIndent,
    redo,
    toggleLineComment,
    undo,
  },
  '@codemirror/language': { ensureSyntaxTree, foldCode, indentUnit, matchBrackets, StringStream },
  '@codemirror/search': { RegExpCursor, SearchQuery, setSearchQuery },
  '@codemirror/state': { EditorSelection, MapMode, Prec, RangeSetBuilder, StateEffect, StateField },
  '@codemirror/view': { Decoration, Direction, EditorView, runScopeHandlers, showPanel, ViewPlugin },
};

declare global {
  interface Window {
    __mdviewCodeMirror?: typeof SHARED_MODULES;
  }
}

export function shareCodeMirror(): void {
  window.__mdviewCodeMirror = SHARED_MODULES;
}
