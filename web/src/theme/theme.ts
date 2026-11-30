// Applies a theme sent by the host: color palette (INI key -> CSS variable), dark flag, extra CSS.

export interface ThemeParams {
  dark?: boolean;
  /** INI key -> "#RRGGBB". */
  colors?: Record<string, string>;
  /** Theme / user CSS appended to the page (design doc 7.3 CustomCss). */
  css?: string;
}

const VARS: Record<string, string> = {
  EditorBackground: '--editor-bg',
  EditorForeground: '--editor-fg',
  EditorSelection: '--editor-selection',
  EditorCursor: '--editor-cursor',
  SyntaxHeading: '--syntax-heading',
  SyntaxEmphasis: '--syntax-emphasis',
  SyntaxCode: '--syntax-code',
  SyntaxLink: '--syntax-link',
  PreviewBackground: '--preview-bg',
  PreviewForeground: '--preview-fg',
  PreviewLink: '--preview-link',
  UiBackground: '--ui-bg',
  UiForeground: '--ui-fg',
  Accent: '--accent',
};
const COLOR = /^#[0-9a-fA-F]{6}$/;

/** Returns true when the dark flag changed. */
export function applyTheme(theme: ThemeParams, root: HTMLElement = document.documentElement): boolean {
  const wasDark = root.dataset.theme === 'dark';
  if (theme.dark !== undefined) root.dataset.theme = theme.dark ? 'dark' : 'light';
  for (const [key, value] of Object.entries(theme.colors ?? {})) {
    const name = VARS[key];
    if (name && COLOR.test(value)) root.style.setProperty(name, value);
  }
  if (theme.css !== undefined) {
    let style = document.getElementById('user-css');
    if (!style) {
      style = document.createElement('style');
      style.id = 'user-css';
      document.head.append(style);
    }
    style.textContent = theme.css;
  }
  return (root.dataset.theme === 'dark') !== wasDark;
}

/**
 * `--name:value;` declarations for exported documents: the colors of `theme` when given, otherwise the
 * current page's custom properties (colors and fonts set by config.apply).
 */
export function themeVariables(root: HTMLElement, theme?: ThemeParams): string {
  const values = new Map<string, string>();
  for (let i = 0; i < root.style.length; i++) {
    const name = root.style.item(i);
    if (name.startsWith('--') && name !== '--split' && name !== '--preview-zoom')
      values.set(name, root.style.getPropertyValue(name).trim());
  }
  if (theme?.colors) {
    for (const [key, value] of Object.entries(theme.colors)) {
      const name = VARS[key];
      if (name && COLOR.test(value)) values.set(name, value);
    }
  }
  return [...values].map(([k, v]) => `${k}:${v}`).join(';');
}
