// CodeMirror 6 setup. One EditorView; each tab keeps its own EditorState (with undo history), and
// switching tabs swaps the state (design doc 6.2).
import { completionKeymap } from '@codemirror/autocomplete';
import { defaultKeymap, history, historyKeymap, indentWithTab, redo, selectAll, undo } from '@codemirror/commands';
import { bracketMatching, indentOnInput, indentUnit, syntaxHighlighting } from '@codemirror/language';
import { getSearchQuery, highlightSelectionMatches, openSearchPanel, search, searchKeymap } from '@codemirror/search';
import { Compartment, EditorState, type Extension, type StateEffect, Text } from '@codemirror/state';
import {
  drawSelection,
  EditorView,
  highlightActiveLine,
  highlightActiveLineGutter,
  highlightTrailingWhitespace,
  highlightWhitespace,
  keymap,
  lineNumbers,
} from '@codemirror/view';
import { DEFAULT_LANGUAGE, editorPhrases, type Language } from '../i18n';
import { insertText, markdownCommands } from './commands';
import { markdownWithLinkPaste } from './paste-link';
import { tableKeymap } from './table';
import { toggleTask } from './tasks';
import { loadVim } from './vim';
import { markdownCompletion } from './completion';
import { docLinks, type DocFiles, refreshLinks } from './doc-links';
import { editorColors, markdownHighlight } from './highlight';
import { centerCursor, focusMode } from './focus-mode';

export interface EditorCallbacks {
  /** The document text of a tab changed. */
  onDocChanged(tabId: number): void;
  /** The modified flag of a tab flipped. */
  onDirtyChanged(tabId: number, dirty: boolean): void;
  /** Cursor / selection of the active tab moved. */
  onSelectionChanged(): void;
  /** Anchor ids of the active tab's headings, for completing `](#`. */
  headingIds?(): string[];
}

export interface EditorConfig {
  tabSize: number;
  useSpaces: boolean;
  wordWrap: boolean;
  lineNumbers: boolean;
  showWhitespace: boolean;
  /** vi key bindings (dist/vim.js is loaded the first time). */
  vim: boolean;
  /** Focus mode: dim all but the cursor's block and keep the cursor line in the middle (focus-mode.ts). */
  focusMode: boolean;
  language: Language;
}

export interface EditorStatus {
  /** 1-based. */
  line: number;
  /** 1-based, in UTF-16 code units. */
  column: number;
  selected: number;
  chars: number;
  lines: number;
}

interface TabState {
  state: EditorState;
  saved: Text;
  dirty: boolean;
  /**
   * Scroll position when the tab was last shown (EditorView.scrollSnapshot). Writing scrollTop after
   * setState does not stick: the view's scroll anchor, taken from the previous tab, overrides it.
   */
  scroll?: StateEffect<unknown>;
  /** 0-based top line, kept while the tab is not shown (session restore / save). */
  topLine: number;
  /** Number of changes to the text; lets the host tell whether its copy of the text is current. */
  rev: number;
  /** Set when the scroll position is known only as a line (restored): applied when the tab is shown. */
  pendingLine?: number;
  /** Texts handed to the host by revision, until doc.saved says which of them reached the disk. */
  sent?: Map<number, Text>;
}

/** Texts kept per tab for doc.saved; older ones are dropped (a save never waits behind that many requests). */
const MAX_SENT_TEXTS = 8;

export interface OpenOptions {
  cursor?: number;
  /** 0-based source line to show at the top. */
  scroll?: number;
  /** Treat the content as unsaved (restored untitled text). */
  dirty?: boolean;
}

const DEFAULT_CONFIG: EditorConfig = {
  tabSize: 4,
  useSpaces: true,
  wordWrap: true,
  lineNumbers: true,
  showWhitespace: false,
  vim: false,
  focusMode: false,
  language: DEFAULT_LANGUAGE,
};

export class Editor {
  readonly view: EditorView;
  private readonly tabs = new Map<number, TabState>();
  private activeId = 0;
  /**
   * Set while the view mode hides the editor (display: none): the top line to show once it is shown again.
   * A hidden scroller can neither be measured nor scrolled, so scrolls asked for meanwhile land here.
   */
  private hiddenTop: number | undefined;
  /** A scroll was asked for while hidden: `hiddenTop` is applied when the editor is shown. */
  private hiddenMoved = false;
  private config = DEFAULT_CONFIG;
  private readonly configurable = new Compartment();
  // First in the extension list: vi bindings must see keys before the default keymaps.
  private readonly keyMode = new Compartment();
  private vimExtension: Extension | null = null;
  private readonly baseExtensions: Extension;

  private readonly callbacks: EditorCallbacks;

  /** `files` lets the editor complete paths and mark links to missing files (doc-links.ts); null leaves both off. */
  constructor(parent: HTMLElement, callbacks: EditorCallbacks, files: DocFiles | null = null) {
    this.callbacks = callbacks;
    this.baseExtensions = [
      docLinks(files),
      highlightActiveLine(),
      history(),
      drawSelection(),
      indentOnInput(),
      bracketMatching(),
      highlightSelectionMatches(),
      search({ top: true }),
      syntaxHighlighting(markdownHighlight),
      editorColors,
      markdownWithLinkPaste(),
      markdownCompletion(() => callbacks.headingIds?.() ?? []),
      keymap.of([
        ...completionKeymap,
        ...defaultKeymap,
        ...historyKeymap,
        ...searchKeymap,
        ...tableKeymap,
        indentWithTab,
      ]),
      EditorView.updateListener.of((u) => {
        const tab = this.tabs.get(this.activeId);
        if (!tab) return;
        if (u.docChanged) {
          tab.rev++;
          callbacks.onDocChanged(this.activeId);
          const dirty = !u.state.doc.eq(tab.saved);
          if (dirty !== tab.dirty) {
            tab.dirty = dirty;
            callbacks.onDirtyChanged(this.activeId, dirty);
          }
        }
        if (u.docChanged || u.selectionSet) callbacks.onSelectionChanged();
      }),
    ];
    this.view = new EditorView({ state: EditorState.create({ extensions: this.extensions }), parent });
  }

  /** Extensions for a new state; the compartment starts with the current settings. */
  private get extensions(): Extension {
    return [
      this.keyMode.of(this.keyModeExtension()),
      this.configurable.of(this.configExtensions()),
      this.baseExtensions,
    ];
  }

  private configExtensions(): Extension {
    const c = this.config;
    return [
      c.lineNumbers ? [lineNumbers(), highlightActiveLineGutter()] : [],
      c.wordWrap ? EditorView.lineWrapping : [],
      c.showWhitespace ? [highlightWhitespace(), highlightTrailingWhitespace()] : [],
      c.focusMode ? focusMode() : [],
      EditorState.tabSize.of(c.tabSize),
      indentUnit.of(c.useSpaces ? ' '.repeat(c.tabSize) : '\t'),
      EditorState.phrases.of(editorPhrases(c.language)),
    ];
  }

  get activeTab(): number {
    return this.activeId;
  }

  /** Draws the marks of missing link targets again (after the known answers were forgotten). */
  refreshLinks(): void {
    this.view.dispatch({ effects: refreshLinks.of(null) });
  }

  has(tabId: number): boolean {
    return this.tabs.has(tabId);
  }

  /** Creates (or replaces) the document of a tab. It is not activated. */
  open(tabId: number, text: string, options: OpenOptions = {}): void {
    const state = EditorState.create({
      doc: text,
      extensions: this.extensions,
      selection: { anchor: Math.min(Math.max(options.cursor ?? 0, 0), text.length) },
    });
    const saved = options.dirty ? Text.empty : state.doc;
    const line = Math.max(options.scroll ?? 0, 0);
    this.tabs.set(tabId, {
      state,
      saved,
      dirty: !!options.dirty,
      topLine: line,
      pendingLine: line > 0 ? line : undefined,
      rev: 0,
    });
    if (tabId === this.activeId) {
      this.view.setState(state);
      this.restoreScroll(this.tabs.get(tabId)!);
    }
  }

  /**
   * Replaces the text of a tab with the file content read again from disk. Only the changed range is
   * replaced, so cursor and scroll position stay where they were; it can be undone. The tab is clean afterwards.
   */
  reload(tabId: number, text: string): void {
    const tab = this.tabs.get(tabId);
    const state = this.stateOf(tabId);
    if (!tab || !state) return;
    const old = state.doc.toString();
    let start = 0;
    const max = Math.min(old.length, text.length);
    while (start < max && old.charCodeAt(start) === text.charCodeAt(start)) start++;
    let endOld = old.length;
    let endNew = text.length;
    while (endOld > start && endNew > start && old.charCodeAt(endOld - 1) === text.charCodeAt(endNew - 1)) {
      endOld--;
      endNew--;
    }
    const tr = state.update({
      changes: { from: start, to: endOld, insert: text.slice(start, endNew) },
      userEvent: 'input.reload',
    });
    tab.saved = tr.state.doc;
    const wasDirty = tab.dirty;
    tab.dirty = false;
    if (tabId === this.activeId) {
      this.view.dispatch(tr);
    } else {
      tab.state = tr.state;
      tab.rev++;
      this.callbacks.onDocChanged(tabId);
    }
    if (wasDirty) this.callbacks.onDirtyChanged(tabId, false);
  }

  /** Shows a tab in the view, remembering state and scroll position of the previous one. */
  activate(tabId: number): void {
    const next = this.tabs.get(tabId);
    if (!next || tabId === this.activeId) return;
    this.stash();
    this.activeId = tabId;
    this.view.setState(next.state);
    this.restoreScroll(next);
  }

  private restoreScroll(tab: TabState): void {
    const line = tab.pendingLine;
    tab.pendingLine = undefined;
    if (this.hiddenTop !== undefined) {
      // Shown later, by setHidden(false).
      this.hiddenTop = line ?? tab.topLine;
      this.hiddenMoved = true;
      return;
    }
    if (line !== undefined) {
      // scrollIntoView re-measures until the line really is at the top (heights of lines not yet drawn are estimates).
      const doc = this.view.state.doc;
      const pos = doc.line(Math.min(Math.floor(line), doc.lines - 1) + 1).from;
      this.view.dispatch({ effects: EditorView.scrollIntoView(pos, { y: 'start', yMargin: 0 }) });
      return;
    }
    // A tab never shown yet starts at the very top (the margin covers the content padding above line 1).
    this.view.dispatch({ effects: tab.scroll ?? EditorView.scrollIntoView(0, { y: 'start', yMargin: 100 }) });
  }

  revision(tabId: number): number {
    return this.tabs.get(tabId)?.rev ?? 0;
  }

  /** Cursor and top line of a tab, for the session file. */
  position(tabId: number): { cursor: number; scroll: number } | undefined {
    const tab = this.tabs.get(tabId);
    const state = this.stateOf(tabId);
    if (!tab || !state) return undefined;
    const scroll = tabId === this.activeId ? this.topLine() : (tab.pendingLine ?? tab.topLine);
    return { cursor: state.selection.main.head, scroll: Math.round(scroll * 100) / 100 };
  }

  close(tabId: number): void {
    this.tabs.delete(tabId);
    if (tabId === this.activeId) {
      this.activeId = 0;
      this.view.setState(EditorState.create({ extensions: this.extensions }));
    }
  }

  /** Copies the live view state back into the active tab record. */
  private stash(): void {
    const tab = this.tabs.get(this.activeId);
    if (!tab) return;
    tab.state = this.view.state;
    tab.topLine = this.topLine();
    if (this.hiddenTop === undefined) tab.scroll = this.view.scrollSnapshot();
    else {
      // A snapshot of a hidden view is meaningless: keep the line instead.
      tab.scroll = undefined;
      tab.pendingLine = this.hiddenTop;
    }
  }

  private stateOf(tabId: number): EditorState | undefined {
    return tabId === this.activeId ? this.view.state : this.tabs.get(tabId)?.state;
  }

  getText(tabId: number): string | undefined {
    return this.stateOf(tabId)?.doc.toString();
  }

  /**
   * The text of a tab for the host (doc.getText) with its revision. The text is remembered, so that doc.saved
   * with that revision marks exactly this text as saved, not what was typed while the file was written.
   */
  textForHost(tabId: number): { text: string; rev: number } | undefined {
    const tab = this.tabs.get(tabId);
    const state = this.stateOf(tabId);
    if (!tab || !state) return undefined;
    const sent = (tab.sent ??= new Map());
    sent.delete(tab.rev);
    sent.set(tab.rev, state.doc);
    if (sent.size > MAX_SENT_TEXTS) sent.delete(sent.keys().next().value!);
    return { text: state.doc.toString(), rev: tab.rev };
  }

  /**
   * Marks a tab as saved. With `rev` (from textForHost) the text of that revision is what was written: edits made
   * since stay unsaved, and the host hears about it. Without it the current content counts as saved.
   */
  markSaved(tabId: number, rev?: number): void {
    const tab = this.tabs.get(tabId);
    const state = this.stateOf(tabId);
    if (!tab || !state) return;
    if (rev === undefined) {
      tab.saved = state.doc;
    } else {
      const written = tab.sent?.get(rev) ?? (rev === tab.rev ? state.doc : undefined);
      // An unknown revision leaves the last saved text alone: the tab stays unsaved, which is the safe side.
      if (written) tab.saved = written;
      for (const r of [...(tab.sent?.keys() ?? [])]) if (r <= rev) tab.sent!.delete(r);
    }
    // The host marked the tab clean when it sent doc.saved; tell it when that is not true here.
    tab.dirty = !state.doc.eq(tab.saved);
    if (tab.dirty) this.callbacks.onDirtyChanged(tabId, true);
  }

  /** Applies editor settings to every tab. */
  configure(config: Partial<EditorConfig>): void {
    // Keys that are absent (or undefined) keep their current value.
    const defined = Object.fromEntries(Object.entries(config).filter(([, v]) => v !== undefined));
    const focusOn = !this.config.focusMode && defined.focusMode === true;
    this.config = { ...this.config, ...defined };
    this.reconfigureAll([
      this.configurable.reconfigure(this.configExtensions()),
      this.keyMode.reconfigure(this.keyModeExtension()),
    ]);
    // Turning focus mode on brings the cursor line to the middle at once (not while the editor is hidden).
    if (focusOn && this.tabs.has(this.activeId) && this.hiddenTop === undefined) centerCursor(this.view);
    if (this.config.vim && !this.vimExtension) {
      loadVim()
        .then((api) => {
          this.vimExtension = api.vim({ status: true });
          this.reconfigureAll([this.keyMode.reconfigure(this.keyModeExtension())]);
        })
        .catch((e: unknown) => console.error('vi mode is not available:', e));
    }
  }

  private keyModeExtension(): Extension {
    return this.config.vim && this.vimExtension ? this.vimExtension : [];
  }

  private reconfigureAll(effects: StateEffect<unknown>[]): void {
    this.view.dispatch({ effects });
    for (const [id, tab] of this.tabs) {
      if (id !== this.activeId) tab.state = tab.state.update({ effects }).state;
    }
  }

  /** Runs a named command on the active tab. Returns false for unknown names. */
  run(name: string): boolean {
    const view = this.view;
    switch (name) {
      case 'Undo':
        undo(view);
        break;
      case 'Redo':
        redo(view);
        break;
      case 'Find':
        openSearchPanel(view);
        return true; // focus stays in the search panel
      case 'Replace':
        openSearchPanel(view);
        // Something to search for is there (the selected text, or the last search): go on with the replacement.
        if (getSearchQuery(view.state).search) {
          const field = view.dom.querySelector<HTMLInputElement>('.cm-search input[name="replace"]');
          field?.focus();
          field?.select();
        }
        return true;
      case 'SelectAll':
        selectAll(view);
        break;
      default: {
        const command = markdownCommands[name];
        if (!command) return false;
        const spec = command(view.state);
        if (spec) view.dispatch({ ...spec, scrollIntoView: true, userEvent: 'input' });
      }
    }
    view.focus();
    return true;
  }

  /** Inserts text at the cursor of the active tab. */
  insert(text: string): void {
    const spec = insertText(text)(this.view.state);
    if (spec) this.view.dispatch({ ...spec, scrollIntoView: true, userEvent: 'input' });
    this.view.focus();
  }

  /** Flips the `nth` task item in the 0-based lines [from, to) of the active tab; false when there is none. */
  toggleTask(from: number, to: number, nth: number): boolean {
    const spec = toggleTask(this.view.state, from, to, nth);
    if (spec) this.view.dispatch(spec);
    return spec !== null;
  }

  /** 0-based line range and text of the selection in a tab, or null when nothing is selected. */
  selection(tabId: number): { from: number; to: number; text: string } | null {
    const state = this.stateOf(tabId);
    if (!state) return null;
    const range = state.selection.main;
    if (range.empty) return null;
    return {
      from: state.doc.lineAt(range.from).number - 1,
      to: state.doc.lineAt(range.to).number - 1,
      text: state.sliceDoc(range.from, range.to),
    };
  }

  /** Puts the cursor at the start of a 0-based line and shows that line at the top. */
  goToLine(line: number): void {
    const doc = this.view.state.doc;
    const n = Math.min(Math.max(line, 0), doc.lines - 1) + 1;
    const pos = doc.line(n).from;
    if (this.hiddenTop !== undefined) {
      this.view.dispatch({ selection: { anchor: pos } });
      this.scrollToLine(n - 1);
      return;
    }
    // scrollIntoView re-measures until the line really is at the top. A scrollTop computed from the height map
    // (scrollToLine) uses estimated heights for the lines not drawn yet, and after a far jump it could stop a few
    // lines past the heading, hiding it just above the viewport. Line 1 also brings the content padding into view.
    this.view.dispatch({
      selection: { anchor: pos },
      effects: EditorView.scrollIntoView(pos, { y: 'start', yMargin: n === 1 ? 100 : 0 }),
    });
  }

  /** Moves the cursor to the document position under a screen point (used before a drop inserts text). */
  setCursorAt(x: number, y: number): void {
    const pos = this.view.posAtCoords({ x, y });
    if (pos !== null) this.view.dispatch({ selection: { anchor: pos } });
  }

  status(): EditorStatus {
    const state = this.view.state;
    const head = state.selection.main.head;
    const line = state.doc.lineAt(head);
    let selected = 0;
    for (const r of state.selection.ranges) selected += r.to - r.from;
    return {
      line: line.number,
      column: head - line.from + 1,
      selected,
      chars: state.doc.length,
      lines: state.doc.lines,
    };
  }

  /**
   * Tells the editor that the view mode hides (true) or shows (false) it. Hide it before the switch, while its
   * position can still be read; show it after, so a scroll asked for while it was hidden (outline jump, scroll
   * sync, tab switch) is applied once it can be measured.
   */
  setHidden(hidden: boolean): void {
    if (hidden) {
      if (this.hiddenTop !== undefined) return;
      this.hiddenTop = this.topLine();
      this.hiddenMoved = false;
      return;
    }
    const line = this.hiddenTop;
    const moved = this.hiddenMoved;
    this.hiddenTop = undefined;
    this.hiddenMoved = false;
    if (line === undefined || !moved) return;
    // scrollIntoView re-measures until the line really is at the top (heights of lines not yet drawn are
    // estimates); line 0 also brings the content padding above it into view.
    const doc = this.view.state.doc;
    const n = Math.min(Math.max(Math.floor(line), 0), doc.lines - 1);
    this.view.dispatch({
      effects: EditorView.scrollIntoView(doc.line(n + 1).from, { y: 'start', yMargin: n === 0 ? 100 : 0 }),
    });
  }

  /** 0-based source line at the top of the viewport, with a fractional part for partially scrolled lines. */
  topLine(): number {
    if (this.hiddenTop !== undefined) return this.hiddenTop;
    const view = this.view;
    const block = view.lineBlockAtHeight(view.scrollDOM.scrollTop);
    const line = view.state.doc.lineAt(block.from).number - 1;
    const fraction = block.height > 0 ? (view.scrollDOM.scrollTop - block.top) / block.height : 0;
    return line + Math.min(Math.max(fraction, 0), 1);
  }

  /** Scrolls so that the (fractional, 0-based) source line is at the top of the viewport. */
  scrollToLine(line: number): void {
    const view = this.view;
    const doc = view.state.doc;
    if (this.hiddenTop !== undefined) {
      this.hiddenTop = Math.min(Math.max(line, 0), doc.lines - 1);
      this.hiddenMoved = true;
      return;
    }
    const n = Math.min(Math.max(Math.floor(line), 0), doc.lines - 1);
    const block = view.lineBlockAt(doc.line(n + 1).from);
    view.scrollDOM.scrollTop = block.top + (line - n) * block.height;
  }

  focus(): void {
    this.view.focus();
  }
}
