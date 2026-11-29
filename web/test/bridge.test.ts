import { describe, expect, it } from 'vitest';
import { Bridge, type BridgePort } from '../src/bridge';

function mockPort() {
  const sent: unknown[] = [];
  let listener: (e: { data: unknown }) => void = () => {};
  const port: BridgePort = {
    postMessage: (m) => void sent.push(m),
    addEventListener: (_t, l) => {
      listener = l;
    },
  };
  return { port, sent, host: (data: unknown) => listener({ data }) };
}

describe('Bridge', () => {
  it('sends events', () => {
    const { port, sent } = mockPort();
    new Bridge(port).send('app.ready');
    expect(sent).toEqual([{ type: 'event', method: 'app.ready', params: undefined }]);
  });

  it('dispatches host events', () => {
    const { port, host } = mockPort();
    const got: unknown[] = [];
    new Bridge(port).onEvent('doc.open', (p) => got.push(p));
    host({ type: 'event', method: 'doc.open', params: { tabId: 1 } });
    host({ type: 'event', method: 'unknown' });
    expect(got).toEqual([{ tabId: 1 }]);
  });

  it('answers host requests', async () => {
    const { port, sent, host } = mockPort();
    const b = new Bridge(port);
    b.onRequest('doc.getText', () => ({ text: 'x' }));
    host({ type: 'request', id: 7, method: 'doc.getText' });
    host({ type: 'request', id: 8, method: 'nope' });
    await new Promise((r) => setTimeout(r, 0));
    expect(sent).toContainEqual({ type: 'response', id: 7, result: { text: 'x' } });
    expect(sent).toContainEqual({ type: 'response', id: 8, error: 'unknown method: nope' });
  });

  it('resolves and rejects its own requests', async () => {
    const { port, sent, host } = mockPort();
    const b = new Bridge(port);
    const ok = b.request<{ ok: boolean }>('file.save', {});
    const ng = b.request('file.save', {});
    const ids = (sent as { id: number }[]).map((m) => m.id);
    host({ type: 'response', id: ids[0], result: { ok: true } });
    host({ type: 'response', id: ids[1], error: 'failed' });
    await expect(ok).resolves.toEqual({ ok: true });
    await expect(ng).rejects.toThrow('failed');
  });
});
