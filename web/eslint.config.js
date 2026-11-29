import js from '@eslint/js';
import tseslint from 'typescript-eslint';

export default tseslint.config(
  js.configs.recommended,
  ...tseslint.configs.recommended,
  {
    rules: {
      // chrome.webview must only be touched in bridge.ts (design doc ch.16).
      'no-restricted-syntax': ['error', { selector: "MemberExpression[property.name='webview']", message: 'Use bridge.ts instead of chrome.webview.' }],
    },
  },
  { files: ['src/bridge.ts'], rules: { 'no-restricted-syntax': 'off' } },
);
