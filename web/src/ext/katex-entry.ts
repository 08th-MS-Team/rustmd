// Separate bundle (dist/katex.js), loaded the first time a document has math so it does not slow
// down start-up.
import katex from 'katex';

window.__mdviewKatex = katex;
