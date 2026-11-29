// Separate bundle (dist/vim.js), loaded only when vi mode is turned on. Its @codemirror/* imports are
// resolved to the editor's own modules (build.mjs "shared-codemirror", src/editor/cm-shared.ts).
import { Vim, vim } from '@replit/codemirror-vim';

(window as unknown as { __mdviewVim: unknown }).__mdviewVim = { vim, Vim };
