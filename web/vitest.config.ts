import { defineConfig } from 'vitest/config';

import { fileURLToPath } from 'node:url';

// Same as build.mjs: lang-html gets plain stand-ins for the JavaScript and CSS grammars.
const plainLang = fileURLToPath(new URL('./src/editor/plain-lang.ts', import.meta.url));

export default defineConfig({
  resolve: {
    alias: [{ find: /^@codemirror\/lang-(javascript|css)$/, replacement: plainLang }],
  },
  test: {
    include: ['test/**/*.test.ts'],
    coverage: {
      provider: 'v8',
      include: ['src/**/*.ts'],
      reporter: ['text-summary', 'json-summary', 'lcov'],
      // Ratchet: the floor is the current level so coverage never goes down. Raise it as tests are
      // added; the target is 80%.
      thresholds: { lines: 41, statements: 40, functions: 38, branches: 36 },
    },
  },
});
