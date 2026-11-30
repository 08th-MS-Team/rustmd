// Builds web/dist (embedded into the exe as RCDATA):
//   index.html, main.js, main.css, render.worker.js  - always loaded
//   mermaid.js, mermaid/*.js                        - loaded on first diagram (ES module split by
//                                                     diagram type: only what a diagram needs is read)
//   vim.js                                          - loaded when vi mode is turned on
//   katex.js, katex.css, fonts/*.woff2              - loaded on first math
import { build } from 'esbuild';
import { resolve } from 'node:path';
import { cpSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';

const dev = process.argv.includes('--dev');
rmSync('dist', { recursive: true, force: true });
mkdirSync('dist/fonts', { recursive: true });

// Mermaid's optional ELK layout pulls in elkjs (EPL-2.0 / GPL-3.0). It is replaced by a stub so no
// copyleft code ends up in the bundle (design doc 12.3); diagrams use the default dagre layout.
const noElk = {
  name: 'no-elk',
  setup(b) {
    b.onResolve({ filter: /^elkjs(\/.*)?$/ }, () => ({ path: 'elkjs-stub', namespace: 'stub' }));
    b.onLoad({ filter: /.*/, namespace: 'stub' }, () => ({
      contents: 'export default class ELK { constructor() { throw new Error("ELK layout is not available"); } }',
      loader: 'js',
    }));
  },
};

// `import text from './x.css?raw'`: the file's text as a string (same convention as Vite / vitest).
const raw = {
  name: 'raw',
  setup(b) {
    b.onResolve({ filter: /\?raw$/ }, (args) => ({
      path: resolve(args.resolveDir, args.path.replace(/\?raw$/, '')),
      namespace: 'raw',
    }));
    b.onLoad({ filter: /.*/, namespace: 'raw' }, (args) => ({
      contents: readFileSync(args.path, 'utf8'),
      loader: 'text',
    }));
  },
};

// dist/vim.js uses the CodeMirror instances of main.js (published by src/editor/cm-shared.ts):
// two copies of @codemirror/state would not recognize each other's facets and fields.
const sharedCodeMirror = {
  name: 'shared-codemirror',
  setup(b) {
    b.onResolve({ filter: /^@codemirror\/(commands|language|search|state|view)$/ }, (args) =>
      args.importer.includes('codemirror-vim') ? { path: args.path, namespace: 'shared-cm' } : undefined,
    );
    b.onLoad({ filter: /.*/, namespace: 'shared-cm' }, (args) => ({
      contents: `module.exports = window.__rustmdCodeMirror[${JSON.stringify(args.path)}];`,
      loader: 'js',
    }));
  },
};

// lang-html (pulled in by lang-markdown for HTML tags in Markdown) gets plain stand-ins for the
// JavaScript and CSS grammars; see src/editor/plain-lang.ts.
const plainLang = {
  name: 'plain-lang',
  setup(b) {
    b.onResolve({ filter: /^@codemirror\/lang-(javascript|css)$/ }, (args) =>
      args.importer.includes('lang-html') ? { path: resolve('src/editor/plain-lang.ts') } : undefined,
    );
  },
};

const result = await build({
  metafile: true,
  entryPoints: {
    main: 'src/main.ts',
    'render.worker': 'src/worker/render.worker.ts',
    vim: 'src/ext/vim-entry.ts',
    katex: 'src/ext/katex-entry.ts',
  },
  outdir: 'dist',
  bundle: true,
  format: 'iife',
  target: 'chrome120',
  minify: !dev,
  sourcemap: dev ? 'inline' : false,
  legalComments: 'none',
  logLevel: 'warning',
  plugins: [noElk, raw, sharedCodeMirror, plainLang],
});

// Mermaid as an ES module with code splitting: its diagram types (and its own KaTeX for math in
// labels) become separate chunks under dist/mermaid/, imported only when a diagram needs them.
const mermaidResult = await build({
  metafile: true,
  entryPoints: { mermaid: 'src/ext/mermaid-entry.ts' },
  outdir: 'dist',
  chunkNames: 'mermaid/[name]-[hash]',
  bundle: true,
  format: 'esm',
  splitting: true,
  target: 'chrome120',
  minify: !dev,
  sourcemap: dev ? 'inline' : false,
  legalComments: 'none',
  logLevel: 'warning',
  plugins: [noElk],
});
cpSync('src/index.html', 'dist/index.html');

// Third-party notices for exactly the npm packages that ended up in the bundles (design doc 12.3).
// Written next to dist/ and merged into THIRD-PARTY-NOTICES.txt by `npm run notices`.
const packages = new Set(['katex']);
for (const input of [...Object.keys(result.metafile.inputs), ...Object.keys(mermaidResult.metafile.inputs)]) {
  const m = /node_modules\/((?:@[^/]+\/)?[^/]+)\//.exec(input);
  if (m) packages.add(m[1]);
}
writeFileSync('dist-packages.json', JSON.stringify([...packages].sort(), null, 1) + '\n');

// KaTeX: stylesheet plus the woff2 fonts only (every browser engine WebView2 can be uses woff2).
const katexDir = 'node_modules/katex/dist';
const css = readFileSync(`${katexDir}/katex.min.css`, 'utf8').replace(
  /src:url\((fonts\/[^)]+\.woff2)\) format\("woff2"\)[^;}]*/g,
  'src:url($1) format("woff2")',
);
writeFileSync('dist/katex.css', css);
for (const f of readdirSync(`${katexDir}/fonts`))
  if (f.endsWith('.woff2')) cpSync(`${katexDir}/fonts/${f}`, `dist/fonts/${f}`);
