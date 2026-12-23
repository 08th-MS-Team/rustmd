// View modes (design doc 6.3) and where the keyboard goes when they change: never into a pane the view hides,
// where typing would be lost until the user clicks.

export type Pane = 'editor' | 'preview';

export const VIEW_MODES = ['Split', 'SplitVertical', 'EditorOnly', 'PreviewOnly'];

/** The pane `mode` hides, if any. */
export function hiddenPane(mode: string | undefined): Pane | undefined {
  return mode === 'EditorOnly' ? 'preview' : mode === 'PreviewOnly' ? 'editor' : undefined;
}

/** Editor commands that also make sense while the editor is hidden: they do not write at a cursor nobody sees. */
const WITHOUT_EDITOR = new Set(['Undo', 'Redo', 'Find', 'SelectAll']);

/** Whether an `editor.command` runs in `mode`. The others would change text out of sight. */
export function runsIn(mode: string | undefined, command: string): boolean {
  return hiddenPane(mode) !== 'editor' || WITHOUT_EDITOR.has(command);
}

/**
 * The pane to give the keyboard after switching to `mode`, when `holder` had it before (undefined: no pane,
 * the page itself). undefined: leave it where it is.
 */
export function focusAfterSwitch(mode: string, holder: Pane | undefined): Pane | undefined {
  const hidden = hiddenPane(mode);
  if (!hidden || (holder !== undefined && holder !== hidden)) return undefined;
  return hidden === 'editor' ? 'preview' : 'editor';
}

export interface ViewModeOptions {
  /** Carries `data-mode`, which the stylesheet uses to hide a pane. */
  app: HTMLElement;
  editor: HTMLElement;
  preview: HTMLElement;
  /** Gives the keyboard to the pane (the active tab's editor or preview). */
  focus: (pane: Pane) => void;
}

export class ViewMode {
  constructor(private readonly o: ViewModeOptions) {}

  get mode(): string | undefined {
    return this.o.app.dataset.mode;
  }

  /** Switches the view; false for an unknown mode. A pane that gets hidden hands the keyboard to the shown one. */
  set(mode: string): boolean {
    if (!VIEW_MODES.includes(mode)) return false;
    // Read before the switch: once a pane is display:none, the browser moves the focus out of it to the page.
    const holder = this.holder();
    this.o.app.dataset.mode = mode;
    const target = focusAfterSwitch(mode, holder);
    if (target) this.o.focus(target);
    return true;
  }

  /** The pane that takes the keyboard when the host hands it over (open, tab switch, outline): the editor, unless
   * only the preview is shown. */
  shownPane(): Pane {
    return this.mode === 'PreviewOnly' ? 'preview' : 'editor';
  }

  private holder(): Pane | undefined {
    const focused = document.activeElement;
    if (!focused || focused === document.body) return undefined;
    if (this.o.preview.contains(focused)) return 'preview';
    if (this.o.editor.contains(focused)) return 'editor';
    return undefined;
  }
}
