// vi mode (@replit/codemirror-vim). The bundle (dist/vim.js) is loaded on first use, so people who
// never turn it on pay only for the small shared-module table (cm-shared.ts).
import type { Extension } from '@codemirror/state';
import { shareCodeMirror } from './cm-shared';

interface VimApi {
  vim: (options?: { status?: boolean }) => Extension;
}

declare global {
  interface Window {
    __rustmdVim?: VimApi;
  }
}

let loading: Promise<VimApi> | null = null;

export function loadVim(): Promise<VimApi> {
  loading ??= new Promise<VimApi>((resolve, reject) => {
    shareCodeMirror();
    const script = document.createElement('script');
    script.src = 'vim.js';
    script.onload = () => (window.__rustmdVim ? resolve(window.__rustmdVim) : reject(new Error('vim missing')));
    script.onerror = () => {
      loading = null;
      reject(new Error('failed to load vim.js'));
    };
    document.head.append(script);
  });
  return loading;
}
