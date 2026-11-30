// Separate bundle (dist/mermaid.js), loaded on first use so it does not slow down start-up.
import mermaid from 'mermaid';

(window as unknown as { __rustmdMermaid: unknown }).__rustmdMermaid = mermaid;
