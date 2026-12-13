// Declarations for plugins that ship without types.
declare module 'markdown-it-task-lists' {
  import type { PluginWithOptions } from 'markdown-it';
  const plugin: PluginWithOptions<{ enabled?: boolean; label?: boolean; labelAfter?: boolean }>;
  export default plugin;
}
declare module 'markdown-it-deflist' {
  import type { PluginSimple } from 'markdown-it';
  const plugin: PluginSimple;
  export default plugin;
}

declare module '*.css?raw' {
  const text: string;
  export default text;
}

declare module 'markdown-it-emoji/lib/data/full.mjs' {
  const data: Record<string, string>;
  export default data;
}
