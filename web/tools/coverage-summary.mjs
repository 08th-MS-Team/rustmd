// Prints coverage/coverage-summary.json (vitest json-summary reporter) as a Markdown table for the
// GitHub job summary: node tools/coverage-summary.mjs >> "$GITHUB_STEP_SUMMARY"
import { readFileSync } from 'node:fs';

const total = JSON.parse(readFileSync('coverage/coverage-summary.json', 'utf8')).total;
const rows = ['lines', 'statements', 'functions', 'branches'].map((k) => `| ${k} | ${total[k].pct}% |`);
console.log(['### Web coverage', '', '| | |', '|---|---|', ...rows].join('\n'));
