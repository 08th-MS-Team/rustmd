// Markdown -> HTML conversion off the UI thread. Returns block-level patches (see protocol.ts); the state and the
// answers are in render-tabs.ts.
import type { WorkerRequest } from '../protocol';
import { exposedGc, IdleGc } from './idle-gc';
import { createMarkdown } from './markdown';
import { RenderTabs } from './render-tabs';

const ctx = self as unknown as DedicatedWorkerGlobalScope;
const idleGc = new IdleGc({
  gc: exposedGc(ctx),
  setTimer: (fn, ms) => setTimeout(fn, ms),
  clearTimer: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>),
});
const tabs = new RenderTabs(createMarkdown(), (ms) => idleGc.note(ms));
ctx.onmessage = (e: MessageEvent<WorkerRequest>) => {
  const answer = tabs.handle(e.data);
  if (answer) ctx.postMessage(answer.message, answer.transfer);
};
