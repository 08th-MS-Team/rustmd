// Entry point: wires the editor, the render worker, the per-tab previews and the host bridge together.
import { Bridge, hostPort } from './bridge';
import {
  copyCodeLabels,
  exportStoppedText,
  findLabels,
  paletteLabels,
  previewFailedText,
  previewStoppedText,
  toLanguage,
  type Language,
} from './i18n';
import { DocFiles, type DirEntry } from './editor/doc-links';
import { Editor, type EditorConfig } from './editor/editor';
import { pastedImages, toBase64 } from './editor/paste-image';
import { exportBody, exportDocument, type ExportOptions } from './export/export';
import { setDiagramTheme } from './ext/diagram';
import { BACKGROUND_LIMIT, Enhancer } from './ext/enhance';
import { LoadProbe } from './load-probe';
import { CommandPalette, type PaletteItem } from './palette/palette';
import { CopyCodeButton } from './preview/copy-code';
import { PreviewFind } from './preview/find';
import { FindBar } from './preview/find-bar';
import { Preview } from './preview/preview';
import { RenderFailures } from './preview/recovery';
import { RenderScheduler } from './preview/scheduler';
import { ScrollSync } from './preview/sync';
import type { Heading, RenderError, RenderResult, WorkerRequest } from './protocol';
import { fragmentId, headingId } from './slug';
import { applyTheme, type ThemeParams } from './theme/theme';
import { hiddenPane, runsIn, VIEW_MODES, ViewMode, type Pane } from './view-mode';
import { WheelSteps } from './wheel-zoom';
import './theme/preview.css';
import './theme/base.css';

interface DocOpenParams {
  tabId: number;
  text: string;
  baseUrl?: string;
  cursor?: number;
  /** 0-based source line at the top (session restore). */
  scroll?: number;
  /** The text is not saved anywhere yet (restored untitled tab). */
  dirty?: boolean;
  /** false: load in the background without switching to the tab. */
  activate?: boolean;
}

interface ConfigParams {
  editor?: Partial<EditorConfig> & { fontFamily?: string; fontSize?: number; lineHeight?: number };
  preview?: {
    fontFamily?: string;
    codeFontFamily?: string;
    fontSize?: number;
    maxWidth?: number;
    syncScroll?: boolean;
    /** Longer documents are not rendered (0 = no limit). */
    maxChars?: number;
  };
  view?: { mode?: string; splitRatio?: number; zoom?: { editor?: number; preview?: number } };
  theme?: ThemeParams;
  /** UI language ('ja' | 'en'); absent means Japanese. */
  language?: string;
}

interface Tab {
  id: number;
  preview: Preview;
  scheduler: RenderScheduler;
  enhancer: Enhancer;
  seq: number;
  headings: Heading[];
  /** Index of the heading the cursor is in, as last reported (-2 = never). */
  currentHeading: number;
  /** Line the document was opened at (session restore), until the preview has been put there. */
  pendingScroll?: number;
  /** The preview is empty (opened, or cleared to be rendered again): it has no position until the next render. */
  emptied: boolean;
  /** Filled by a render but not positioned yet: a hidden tab cannot be scrolled, so it waits until it is shown. */
  unplaced: boolean;
  /** The document is longer than `maxChars`: the preview shows a notice, the worker extracts only headings. */
  stopped: boolean;
  /** The document is saved somewhere (has a base URL), so relative links can be completed and checked. */
  hasFolder: boolean;
  /**
   * Opened in the background (session restore) and not rendered yet: the first render waits until the tab is
   * shown or exported, so the worker parses the tab the user looks at first (design doc 6.4).
   */
  deferred: boolean;
}

/** Index of the last heading at or above `line`, or -1. */
function headingAt(headings: Heading[], line: number): number {
  let lo = 0;
  let hi = headings.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (headings[mid]!.line <= line) lo = mid + 1;
    else hi = mid;
  }
  return lo - 1;
}

async function createWorker(): Promise<Worker> {
  // Loaded through a blob URL so it does not depend on host-side interception of worker script requests.
  const src = await (await fetch('render.worker.js')).text();
  return new Worker(URL.createObjectURL(new Blob([src], { type: 'text/javascript' })));
}

async function main(): Promise<void> {
  const bridge = new Bridge(hostPort());
  const worker = await createWorker();
  const post = (m: WorkerRequest) => worker.postMessage(m);
  const app = document.getElementById('app')!;
  const previewHost = document.getElementById('preview')!;
  const root = document.documentElement;
  const tabs = new Map<number, Tab>();
  const failures = new RenderFailures();
  const loadProbe = new LoadProbe();
  // [Preview] MaxChars (design doc 6.4). The host sends it with the first config.apply.
  let maxChars = 2_000_000;
  let language: Language = toLanguage(undefined);
  // Shown over the code block under the mouse; it lives outside the panes, so export and print never see it.
  new CopyCodeButton(previewHost, { labels: () => copyCodeLabels(language) });
  // Font sizes from the settings and the zoom of each pane (percent).
  const fontSize = { editor: 14, preview: 16 };
  const zoom = { editor: 100, preview: 100 };
  const applyFontSizes = () => {
    root.style.setProperty('--editor-font-size', `${(fontSize.editor * zoom.editor) / 100}px`);
    // The preview zoom is a separate factor (base.css), so exported HTML keeps the configured size.
    root.style.setProperty('--preview-font-size', `${fontSize.preview}px`);
    root.style.setProperty('--preview-zoom', String(zoom.preview / 100));
    editor.view.requestMeasure();
  };
  const active = () => tabs.get(editor.activeTab);
  const focusPane = (pane: Pane) =>
    pane === 'preview' ? active()?.preview.root.focus({ preventScroll: true }) : editor.focus();
  const view = new ViewMode({
    app,
    editor: document.getElementById('editor')!,
    preview: previewHost,
    focus: focusPane,
  });
  /** Hands the keyboard to the document after the host acted on it: the editor, or the preview if only it shows. */
  const focusDocument = () => focusPane(view.shownPane());

  // Find in the preview (design doc 6.10); the editor keeps CodeMirror's own search panel.
  const find = new PreviewFind({
    preview: () => active()?.preview,
    onChange: (state) => findBar.update(state),
  });
  // Closing the box gives the keyboard to the preview it searched (arrow keys scroll it), or to the editor
  // when the preview is no longer shown.
  const findBar: FindBar = new FindBar(
    previewHost,
    find,
    () => findLabels(language),
    () => {
      const pane = active()?.preview.root;
      if (pane && !pane.hidden && app.dataset.mode !== 'EditorOnly') pane.focus({ preventScroll: true });
      else editor.focus();
    },
  );
  // Command palette (design doc 6.11): the host sends the list, the page searches it and sends back the choice.
  const palette = new CommandPalette(
    document.body,
    () => paletteLabels(language),
    (id) => bridge.send('palette.run', { id }),
    () => focusDocument(),
  );
  bridge.onEvent<{ items?: PaletteItem[] }>('palette.open', (p) => {
    if (Array.isArray(p.items)) palette.open(p.items);
  });
  let findPaintQueued = false;
  let findPaintTimer: ReturnType<typeof setTimeout> | undefined;
  /** Highlights follow the viewport; once more after scrolling stops, for sections woken meanwhile. */
  const paintFind = () => {
    if (!findBar.isOpen) return;
    if (!findPaintQueued) {
      findPaintQueued = true;
      requestAnimationFrame(() => {
        findPaintQueued = false;
        find.paint();
      });
    }
    clearTimeout(findPaintTimer);
    findPaintTimer = setTimeout(() => find.paint(), 150);
  };
  let findRefreshTimer: ReturnType<typeof setTimeout> | undefined;
  /** The preview was rendered again (typing): count again once the renders pause. */
  const refreshFind = () => {
    if (!findBar.isOpen) return;
    clearTimeout(findRefreshTimer);
    findRefreshTimer = setTimeout(() => void find.refresh(), 150);
  };

  let statusQueued = false;
  const sendStatus = () => {
    if (statusQueued) return;
    statusQueued = true;
    requestAnimationFrame(() => {
      statusQueued = false;
      const tab = active();
      if (!tab) return;
      const status = editor.status();
      bridge.send('status.update', { tabId: tab.id, ...status, rev: editor.revision(tab.id) });
      // The sidebar follows the cursor (design doc 6.5).
      const current = headingAt(tab.headings, status.line - 1);
      if (current !== tab.currentHeading) {
        tab.currentHeading = current;
        bridge.send('outline.current', { tabId: tab.id, index: current });
      }
    });
  };

  let editorRef: Editor | null = null;
  // Files next to the document, for path completion and the mark on missing link targets (design doc 6.10).
  const docFiles: DocFiles = new DocFiles({
    // The editor asks while it is being constructed, before `editor` is assigned.
    folderTab: (): number | null => {
      const id = editorRef?.activeTab;
      return id !== undefined && tabs.get(id)?.hasFolder ? id : null;
    },
    list: (tabId, dir) =>
      bridge.request<{ entries?: DirEntry[] | null }>('fs.list', { tabId, dir }).then((r) => r?.entries ?? null),
    exists: (tabId, paths) =>
      bridge.request<{ exists?: (boolean | null)[] }>('fs.exists', { tabId, paths }).then((r) => r?.exists ?? []),
  });
  /** Files of the tab's folder may have changed: ask the host again. */
  const forgetFiles = (tabId?: number) => {
    docFiles.invalidate(tabId);
    if (tabId === undefined || tabId === editor.activeTab) editor.refreshLinks();
  };

  const editor = new Editor(
    document.getElementById('editor')!,
    {
      onDocChanged: (tabId) => {
        failures.reset(tabId);
        const tab = tabs.get(tabId);
        if (tab) render(tab);
      },
      onDirtyChanged: (tabId, dirty) => bridge.send('doc.changed', { tabId, dirty }),
      onSelectionChanged: sendStatus,
      headingIds: (): string[] => (editorRef ? (tabs.get(editorRef.activeTab)?.headings ?? []).map(headingId) : []),
    },
    docFiles,
  );
  editorRef = editor;
  // Back from another app (or from the tab bar, the sidebar): files may have been added or removed meanwhile.
  window.addEventListener('focus', () => forgetFiles());

  const sync = new ScrollSync([
    {
      scroller: () => editor.view.scrollDOM,
      topLine: () => editor.topLine(),
      scrollToLine: (l) => editor.scrollToLine(l),
      shown: () => hiddenPane(view.mode) !== 'editor',
    },
    {
      scroller: () => active()?.preview.root ?? null,
      topLine: () => {
        const p = active()?.preview;
        return p ? p.lineForTop(p.root.scrollTop) : 0;
      },
      scrollToLine: (l, settle) => {
        const p = active()?.preview;
        p?.scrollToLine(l, settle);
      },
      shown: () => hiddenPane(view.mode) !== 'preview',
    },
  ]);
  editor.view.scrollDOM.addEventListener('scroll', () => sync.scrolled(0), { passive: true });

  /** The tab's text changed: render it again, unless its first render still waits to be shown (`deferred`). */
  const render = (tab: Tab) => {
    if (!tab.deferred) tab.scheduler.invalidate();
  };

  const createTab = (id: number): Tab => {
    const pane = document.createElement('div');
    pane.className = 'preview markdown-body';
    pane.hidden = true;
    // Focusable from script and by clicking (not by Tab), so the keyboard can scroll it.
    pane.tabIndex = -1;
    previewHost.append(pane);
    const preview = new Preview(pane);
    const tab: Tab = {
      id,
      preview,
      enhancer: new Enhancer(
        () => preview.visiblePending(),
        () => {
          // The live count is cheap; the static list (safe to change while iterating) only for small documents.
          const live = preview.root.getElementsByClassName('md-pending') as HTMLCollectionOf<HTMLElement>;
          return live.length > BACKGROUND_LIMIT ? live : preview.root.querySelectorAll<HTMLElement>('.md-pending');
        },
      ),
      headings: [],
      currentHeading: -2,
      seq: 0,
      emptied: true,
      unplaced: false,
      stopped: false,
      hasFolder: false,
      deferred: false,
      scheduler: new RenderScheduler({
        start: () => {
          const text = editor.getText(id) ?? '';
          const stopped = maxChars > 0 && text.length > maxChars;
          if (stopped) preview.showNotice(previewStoppedText(language, text.length, maxChars));
          else if (tab.stopped) preview.clear();
          if (stopped || tab.stopped) tab.emptied = true;
          tab.stopped = stopped;
          post({ type: 'render', seq: ++tab.seq, tabId: id, text, ...(stopped ? { outlineOnly: true } : {}) });
        },
        now: () => performance.now(),
        setTimer: (fn, ms) => void setTimeout(fn, ms),
      }),
    };
    preview.onPending = (elements) => tab.enhancer.add(elements);
    pane.addEventListener(
      'scroll',
      () => {
        tab.enhancer.kick();
        if (id === editor.activeTab) {
          sync.scrolled(1);
          paintFind();
        }
      },
      { passive: true },
    );
    tabs.set(id, tab);
    return tab;
  };

  /** Positions a preview that was empty until its last render (scroll sync could not move it meanwhile). */
  const place = (tab: Tab) => {
    if (!tab.unplaced || tab.id !== editor.activeTab) return;
    tab.unplaced = false;
    sync.placePreview(tab.pendingScroll);
    tab.pendingScroll = undefined;
  };

  const activate = (id: number) => {
    const tab = tabs.get(id);
    if (!tab) return;
    editor.activate(id);
    if (tab.deferred) {
      tab.deferred = false;
      tab.scheduler.invalidate();
    }
    for (const t of tabs.values()) t.preview.root.hidden = t.id !== id;
    place(tab);
    tabs.get(id)!.enhancer.kick();
    sendStatus();
    if (findBar.isOpen) void find.refresh(false);
  };

  // A render that threw (in the worker or while applying the patch) drops the tab's state and renders the whole
  // text again once; if that fails too, the preview shows a notice until the next edit (design doc 6.4).
  const renderFailed = (tab: Tab, message: string) => {
    console.error(`render failed (tab ${tab.id}): ${message}`);
    post({ type: 'forget', tabId: tab.id });
    tab.seq++;
    tab.headings = [];
    tab.preview.setHeadings([]);
    tab.emptied = true;
    if (failures.failed(tab.id)) {
      tab.preview.clear();
      tab.scheduler.invalidate();
    } else {
      tab.preview.showNotice(previewFailedText(language));
    }
    tab.scheduler.done(0);
  };

  worker.onmessage = (e: MessageEvent<RenderResult | RenderError>) => {
    const r = e.data;
    const tab = tabs.get(r.tabId);
    // A result for a document that has been replaced or closed meanwhile is dropped.
    if (!tab || r.seq !== tab.seq) return;
    if (r.type === 'error') {
      renderFailed(tab, r.message);
      return;
    }
    const finish = () => {
      failures.reset(tab.id);
      if (tab.emptied && !r.outlineOnly) {
        tab.emptied = false;
        tab.unplaced = true;
        place(tab);
      }
      if (r.headings) {
        tab.headings = r.headings;
        tab.currentHeading = -2;
        // The anchor ids are only for [TOC] lists in the page; the sidebar does not need them.
        const items = r.headings.map(({ level, text, line }) => ({ level, text, line }));
        bridge.send('outline.changed', { tabId: r.tabId, items });
        if (tab.id === editor.activeTab) sendStatus();
      }
      if (tab.id === editor.activeTab) refreshFind();
      const renderMs = Math.round(tab.scheduler.done(r.workerMs) * 10) / 10;
      bridge.send('render.done', { tabId: r.tabId, seq: r.seq, renderMs });
      const load = loadProbe.finish(r.tabId);
      if (load) bridge.send('perf.load', { tabId: r.tabId, ...load });
    };
    // Also for an outline-only result: the worker compares the next headings with these, so the preview must
    // hold them for [TOC] lists once the document is short enough again.
    if (r.headings) tab.preview.setHeadings(r.headings);
    if (r.outlineOnly) finish();
    else {
      try {
        tab.preview.apply(r, finish);
      } catch (err) {
        renderFailed(tab, String(err));
      }
    }
  };
  worker.onerror = (e) => console.error(`render worker: ${e.message}`);

  bridge.onEvent<DocOpenParams>('doc.open', (p) => {
    post({ type: 'forget', tabId: p.tabId });
    if (p.activate !== false) loadProbe.begin(p.tabId);
    const tab = tabs.get(p.tabId) ?? createTab(p.tabId);
    tab.seq++;
    tab.preview.clear();
    tab.headings = [];
    tab.scheduler.reset();
    failures.reset(p.tabId);
    tab.preview.setBaseUrl(p.baseUrl ?? '');
    tab.hasFolder = !!p.baseUrl;
    docFiles.invalidate(p.tabId);
    editor.open(p.tabId, p.text, { cursor: p.cursor, scroll: p.scroll, dirty: p.dirty });
    tab.pendingScroll = p.scroll && p.scroll > 0 ? p.scroll : undefined;
    tab.emptied = true;
    tab.unplaced = false;
    tab.deferred = p.activate === false;
    render(tab);
    if (p.activate !== false) {
      activate(p.tabId);
      focusDocument();
    }
  });
  bridge.onEvent<{ tabId: number }>('doc.activate', (p) => {
    activate(p.tabId);
    focusDocument();
  });
  bridge.onEvent<{ tabId: number }>('doc.close', (p) => {
    const tab = tabs.get(p.tabId);
    if (!tab) return;
    post({ type: 'forget', tabId: p.tabId });
    loadProbe.cancel(p.tabId);
    tab.seq++;
    tab.preview.dispose();
    tab.preview.root.remove();
    tabs.delete(p.tabId);
    tab.scheduler.dispose();
    failures.reset(p.tabId);
    docFiles.invalidate(p.tabId);
    editor.close(p.tabId);
  });
  bridge.onEvent<{ tabId: number; rev?: number }>('doc.saved', (p) => {
    editor.markSaved(p.tabId, typeof p.rev === 'number' ? p.rev : undefined);
    // Saved under another name maybe, so the folder may be another one.
    forgetFiles(p.tabId);
  });
  // The file changed on disk and was read again (design doc 6.9).
  bridge.onEvent<{ tabId: number; text: string }>('doc.reload', (p) => editor.reload(p.tabId, p.text));
  // Tab positions (and the text of the listed tabs) for session.json, collected when the app exits.
  bridge.onRequest<{ withText?: number[] }>('session.get', (p) => {
    const withText = new Set(p.withText ?? []);
    const result: { tabId: number; cursor: number; scroll: number; text?: string }[] = [];
    for (const id of tabs.keys()) {
      const position = editor.position(id);
      if (!position) continue;
      result.push({ tabId: id, ...position, ...(withText.has(id) ? { text: editor.getText(id) ?? '' } : {}) });
    }
    return { tabs: result };
  });
  bridge.onEvent<{ tabId: number; baseUrl: string }>('doc.baseUrl', (p) => {
    const tab = tabs.get(p.tabId);
    if (!tab) return;
    tab.preview.setBaseUrl(p.baseUrl);
    tab.hasFolder = !!p.baseUrl;
    forgetFiles(p.tabId);
  });

  // Export / print / copy as HTML (design doc 6.8). With `fragment`, only the body markup is returned,
  // limited to the selected lines when there is a selection, together with the selected source text.
  bridge.onRequest<ExportOptions & { tabId: number; fragment?: boolean }>('export.getHtml', async (p) => {
    const tab = tabs.get(p.tabId);
    if (!tab) throw new Error(`unknown tab ${p.tabId}`);
    if (tab.deferred) {
      tab.deferred = false;
      tab.scheduler.invalidate();
    }
    await tab.scheduler.whenIdle();
    if (tabs.get(p.tabId) !== tab) throw new Error(`tab ${p.tabId} was closed`);
    if (tab.stopped) throw new Error(exportStoppedText(language));
    if (failures.gaveUp(p.tabId)) throw new Error(previewFailedText(language));
    if (p.fragment) {
      const selection = editor.selection(p.tabId);
      const options = { ...p, lines: selection ? { from: selection.from, to: selection.to } : undefined };
      return { html: await exportBody(tab.preview, options), text: selection?.text ?? editor.getText(p.tabId) ?? '' };
    }
    return { html: await exportDocument(tab.preview, { lang: language, ...p }) };
  });
  bridge.onRequest<{ tabId: number }>('doc.getText', (p) => {
    const sent = editor.textForHost(p.tabId);
    if (sent === undefined) throw new Error(`unknown tab ${p.tabId}`);
    return { tabId: p.tabId, text: sent.text, rev: sent.rev };
  });

  /** Heading line the hidden preview was sent to (outline jump): applied once it is shown, if sync is off. */
  let previewJump: { tabId: number; line: number } | undefined;
  const jumpToLine = (tab: Tab, line: number) => {
    // Both panes go to the heading, whether scroll sync is on or not. A hidden pane goes there once it is shown
    // (the editor keeps the line itself; see setMode).
    sync.suppress();
    editor.goToLine(line);
    if (hiddenPane(view.mode) === 'preview') previewJump = { tabId: tab.id, line };
    else tab.preview.scrollToLine(line, true);
    focusDocument();
  };
  bridge.onEvent<{ tabId: number; line: number }>('outline.jump', (p) => {
    const tab = tabs.get(p.tabId);
    if (tab && p.tabId === editor.activeTab) jumpToLine(tab, p.line);
  });
  // A link to a place in another document ("notes.md#heading"): the host has opened the document. Its headings
  // are known once it is rendered.
  bridge.onEvent<{ tabId: number; fragment: string }>('link.jump', (p) => {
    const tab = tabs.get(p.tabId);
    if (!tab) return;
    const id = fragmentId(p.fragment);
    void tab.scheduler.whenIdle().then(() => {
      if (tabs.get(p.tabId) !== tab || p.tabId !== editor.activeTab) return;
      const heading = tab.headings.find((h) => headingId(h) === id);
      if (heading) {
        jumpToLine(tab, heading.line);
        return;
      }
      const target = tab.preview.elementById(id);
      if (target) tab.preview.scrollToElement(target);
    });
  });

  // Zoom (design doc 6.10): editor and preview separately. The commands act on the pane used last; Ctrl+wheel on
  // the pane under the pointer. The host stores the result.
  const ZOOM_STEPS = [50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300];
  let lastPane: Pane = 'editor';
  app.addEventListener('focusin', (e) => (lastPane = previewHost.contains(e.target as Node) ? 'preview' : 'editor'));
  app.addEventListener(
    'pointerdown',
    (e) => (lastPane = previewHost.contains(e.target as Node) ? 'preview' : 'editor'),
  );
  const changeZoom = (pane: Pane, direction: number) => {
    const current = zoom[pane];
    const next =
      direction === 0
        ? 100
        : direction > 0
          ? (ZOOM_STEPS.find((z) => z > current) ?? ZOOM_STEPS[ZOOM_STEPS.length - 1]!)
          : ([...ZOOM_STEPS].reverse().find((z) => z < current) ?? ZOOM_STEPS[0]!);
    if (next === current) return;
    // Keep the same source line at the top of the zoomed pane.
    const top =
      pane === 'editor' ? editor.topLine() : (active()?.preview.lineForTop(active()!.preview.root.scrollTop) ?? 0);
    zoom[pane] = next;
    applyFontSizes();
    requestAnimationFrame(() => {
      sync.suppress();
      if (pane === 'editor') editor.scrollToLine(top);
      else {
        const p = active()?.preview;
        p?.scrollToLine(top);
      }
    });
    bridge.send('view.zoomChanged', { editor: zoom.editor, preview: zoom.preview });
  };
  const wheelSteps = new WheelSteps();
  app.addEventListener(
    'wheel',
    (e) => {
      if (!e.ctrlKey || e.deltaY === 0) return;
      e.preventDefault();
      const direction = wheelSteps.add(e.deltaY, e.timeStamp);
      if (direction !== 0) changeZoom(previewHost.contains(e.target as Node) ? 'preview' : 'editor', direction);
    },
    { passive: false },
  );
  const zoomCommands: Record<string, number> = { ZoomIn: 1, ZoomOut: -1, ZoomReset: 0 };

  /** Find goes to the preview when it is the pane in use (or the only one shown). */
  const findInPreview = () =>
    app.dataset.mode === 'PreviewOnly' || (app.dataset.mode !== 'EditorOnly' && lastPane === 'preview');
  const openFind = () => {
    // The text selected in the preview, if it is a short single line, becomes the query.
    const selected = window.getSelection();
    let text: string | undefined;
    if (selected && !selected.isCollapsed && previewHost.contains(selected.anchorNode)) {
      const s = selected.toString();
      if (s.trim() && s.length <= 200 && !/[\r\n]/.test(s)) text = s;
    }
    findBar.open(text);
  };
  window.addEventListener('keydown', (e) => {
    if (e.defaultPrevented || editor.view.dom.contains(e.target as Node)) return;
    const ctrlOnly = e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey;
    if (ctrlOnly && e.key.toLowerCase() === 'f' && findInPreview()) {
      e.preventDefault();
      openFind();
    } else if (e.key === 'F3' && !e.ctrlKey && !e.altKey && findBar.isOpen && findInPreview()) {
      e.preventDefault();
      void find.step(e.shiftKey ? -1 : 1);
    }
  });

  bridge.onEvent<{ name: string }>('editor.command', (p) => {
    const direction = zoomCommands[p.name];
    if (direction !== undefined) changeZoom(lastPane, direction);
    else if (!runsIn(view.mode, p.name)) return;
    else if (p.name === 'Find' && findInPreview()) openFind();
    else if (p.name === 'SelectAll' && hiddenPane(view.mode) === 'editor') {
      const root = active()?.preview.root;
      if (root) window.getSelection()?.selectAllChildren(root);
    } else void editor.run(p.name);
  });
  bridge.onEvent<{ tabId: number; text: string }>('editor.insert', (p) => {
    // A link to a file the host just saved (pasted image) or that was dropped.
    forgetFiles(p.tabId);
    if (p.tabId === editor.activeTab) editor.insert(p.text);
  });

  // A pane hidden by the view mode can neither be measured nor scrolled. When it is shown again it goes to the
  // other pane's position (scroll sync on) or to where an outline jump sent it meanwhile (off), so the cursor
  // and the heading are on screen and typing never lands out of sight.
  const setMode = (mode: string) => {
    if (!VIEW_MODES.includes(mode)) return;
    const before = hiddenPane(view.mode);
    const after = hiddenPane(mode);
    const tab = active();
    // Positions are read before the switch, while both panes can still be measured. A preview with nothing to
    // scroll (not rendered yet, stopped by MaxChars, short) gives no position to follow.
    const root = tab?.preview.root;
    const previewTop =
      tab && root && before !== 'preview' && !tab.stopped && root.scrollHeight > root.clientHeight
        ? tab.preview.lineForTop(root.scrollTop)
        : undefined;
    const editorTop = editor.topLine();
    if (after === 'editor') editor.setHidden(true);
    view.set(mode);
    if (before === 'editor' && after !== 'editor') {
      if (sync.enabled && previewTop !== undefined) editor.scrollToLine(previewTop);
      editor.setHidden(false);
      sync.suppress();
    }
    if (before === 'preview' && after !== 'preview' && tab) {
      const jump = previewJump?.tabId === tab.id ? previewJump.line : undefined;
      const line = sync.enabled ? editorTop : jump;
      if (line !== undefined) {
        sync.suppress();
        tab.preview.scrollToLine(line, true);
      }
    }
    if (after !== 'preview') previewJump = undefined;
    editor.view.requestMeasure();
  };
  bridge.onEvent<{ mode: string }>('view.setMode', (p) => setMode(p.mode));
  bridge.onEvent<ConfigParams>('config.apply', (c) => {
    const px = (n: number) => `${n}px`;
    const e = c.editor;
    if (e) {
      if (e.fontFamily) root.style.setProperty('--editor-font', e.fontFamily);
      if (e.fontSize) fontSize.editor = e.fontSize;
      if (e.lineHeight) root.style.setProperty('--editor-line-height', String(e.lineHeight));
      editor.configure({
        tabSize: e.tabSize,
        useSpaces: e.useSpaces,
        wordWrap: e.wordWrap,
        lineNumbers: e.lineNumbers,
        showWhitespace: e.showWhitespace,
        vim: e.vim,
        focusMode: e.focusMode,
      });
    }
    language = toLanguage(c.language);
    editor.configure({ language });
    findBar.applyLabels();
    palette.applyLabels();
    document.documentElement.lang = language;
    const p = c.preview;
    if (p) {
      if (p.fontFamily) root.style.setProperty('--preview-font', p.fontFamily);
      if (p.codeFontFamily) root.style.setProperty('--preview-code-font', p.codeFontFamily);
      if (p.fontSize) fontSize.preview = p.fontSize;
      if (p.maxWidth !== undefined)
        root.style.setProperty('--preview-max-width', p.maxWidth > 0 ? px(p.maxWidth) : '100000px');
      if (p.syncScroll !== undefined) {
        sync.enabled = p.syncScroll;
        if (p.syncScroll) sync.follow(0);
      }
      if (p.maxChars !== undefined && p.maxChars !== maxChars) {
        maxChars = p.maxChars;
        for (const t of tabs.values()) render(t);
      }
    }
    if (c.theme && applyTheme(c.theme)) {
      const reset = setDiagramTheme(
        document.documentElement.dataset.theme === 'dark',
        [...tabs.values()].map((t) => t.preview.root),
      );
      for (const t of tabs.values()) t.enhancer.add(reset.filter((el) => t.preview.root.contains(el)));
    }
    if (c.view?.zoom?.editor) zoom.editor = c.view.zoom.editor;
    if (c.view?.zoom?.preview) zoom.preview = c.view.zoom.preview;
    applyFontSizes();
    if (c.view?.mode) setMode(c.view.mode);
    if (c.view?.splitRatio) app.style.setProperty('--split', `${(c.view.splitRatio * 100).toFixed(2)}%`);
    editor.view.requestMeasure();
  });

  // Links never navigate the app page; the host decides what to do with them.
  previewHost.addEventListener('click', (e) => {
    const box = (e.target as Element).closest?.('input.task-list-item-checkbox');
    if (box instanceof HTMLInputElement) {
      // The source is the truth: undo the browser's toggle and flip "[ ]" / "[x]"; the re-render shows it.
      e.preventDefault();
      const task = active()?.preview.taskAt(box);
      if (task) editor.toggleTask(task.from, task.to, task.nth);
      return;
    }
    const a = (e.target as Element).closest?.('a[href]');
    if (!a) return;
    e.preventDefault();
    const href = a.getAttribute('href') ?? '';
    if (href.startsWith('#')) {
      // In-document link (heading id or footnote).
      const preview = active()?.preview;
      const target = preview?.elementById(fragmentId(href.slice(1)));
      if (preview && target) preview.scrollToElement(target);
      return;
    }
    bridge.send('link.open', { tabId: editor.activeTab, href });
  });

  // Splitter between editor and preview (inside the page so resizing needs no native layout).
  const splitter = document.getElementById('splitter')!;
  splitter.addEventListener('pointerdown', (down) => {
    splitter.setPointerCapture(down.pointerId);
    let ratio = 0;
    const move = (e: PointerEvent) => {
      const r = app.getBoundingClientRect();
      const vertical = app.dataset.mode === 'SplitVertical';
      const raw = vertical ? (e.clientY - r.top) / r.height : (e.clientX - r.left) / r.width;
      ratio = Math.min(0.9, Math.max(0.1, raw));
      app.style.setProperty('--split', `${(ratio * 100).toFixed(2)}%`);
    };
    const up = () => {
      splitter.removeEventListener('pointermove', move);
      splitter.removeEventListener('pointerup', up);
      if (ratio) bridge.send('view.splitChanged', { ratio: Math.round(ratio * 1000) / 1000 });
    };
    splitter.addEventListener('pointermove', move);
    splitter.addEventListener('pointerup', up);
  });

  // Dropped files are resolved by the host (design doc 6.6); CodeMirror must not insert their content.
  const hasFiles = (e: DragEvent) => Array.from(e.dataTransfer?.types ?? []).includes('Files');
  window.addEventListener(
    'dragover',
    (e) => {
      if (!hasFiles(e)) return;
      e.preventDefault();
      e.stopPropagation();
      if (e.dataTransfer) e.dataTransfer.dropEffect = 'copy';
    },
    true,
  );
  window.addEventListener(
    'drop',
    (e) => {
      const files = e.dataTransfer?.files;
      if (!hasFiles(e) || !files || files.length === 0) return;
      e.preventDefault();
      e.stopPropagation();
      const onEditor = editor.view.dom.contains(e.target as Node);
      if (onEditor) editor.setCursorAt(e.clientX, e.clientY);
      const params = { tabId: editor.activeTab, shift: e.shiftKey, onEditor, names: Array.from(files, (f) => f.name) };
      bridge.sendWithObjects('drop.files', params, files);
    },
    true,
  );

  // Pasted images are saved by the host, which inserts the links (design doc 6.6). Text pastes,
  // including Office copies that carry a picture as well, stay with CodeMirror.
  window.addEventListener(
    'paste',
    (e) => {
      if (!e.clipboardData || !editor.view.dom.contains(e.target as Node)) return;
      const images = pastedImages(e.clipboardData);
      if (images.length === 0) return;
      e.preventDefault();
      e.stopPropagation();
      const tabId = editor.activeTab;
      void Promise.all(images.map(toBase64)).then((data) => bridge.send('paste.image', { tabId, images: data }));
    },
    true,
  );

  setMode('Split');
  bridge.send('app.ready');
}

// A failure before `app.ready` would leave an empty window: say so in the page.
main().catch((e: unknown) => {
  console.error('start-up failed', e);
  const message = document.createElement('pre');
  message.className = 'startup-error';
  message.textContent = `rustmd: the page failed to start.\n${e instanceof Error ? (e.stack ?? e.message) : String(e)}`;
  document.body.replaceChildren(message);
});
