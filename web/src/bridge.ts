// The only module allowed to touch chrome.webview (design doc ch.9, ch.16).

export type BridgeMessage =
  | { type: 'request'; id: number; method: string; params?: unknown }
  | { type: 'response'; id: number; result?: unknown; error?: string }
  | { type: 'event'; method: string; params?: unknown };

export interface BridgePort {
  postMessage(message: unknown): void;
  /** WebView2 only: passes DOM objects (dropped `File`s) so the host can resolve their paths. */
  postMessageWithAdditionalObjects?(message: unknown, objects: ArrayLike<unknown>): void;
  addEventListener(type: 'message', listener: (e: { data: unknown }) => void): void;
}

/** A JS -> Rust request not answered by then is rejected (the host may have dropped it). */
export const REQUEST_TIMEOUT_MS = 30_000;

type EventHandler = (params: never) => void;
type RequestHandler = (params: never) => unknown | Promise<unknown>;

export class Bridge {
  private readonly events = new Map<string, EventHandler>();
  private readonly requests = new Map<string, RequestHandler>();
  private readonly pending = new Map<number, { resolve: (v: unknown) => void; reject: (e: Error) => void }>();
  private nextId = 1;

  constructor(private readonly port: BridgePort) {
    port.addEventListener('message', (e) => this.dispatch(e.data));
  }

  /** JS -> Rust notification. */
  send(method: string, params?: unknown): void {
    this.port.postMessage({ type: 'event', method, params });
  }

  /** JS -> Rust notification that carries DOM objects such as dropped files. */
  sendWithObjects(method: string, params: unknown, objects: ArrayLike<unknown>): void {
    const message = { type: 'event', method, params };
    if (this.port.postMessageWithAdditionalObjects) this.port.postMessageWithAdditionalObjects(message, objects);
    else this.port.postMessage(message);
  }

  /** JS -> Rust request; resolves with the response result. */
  request<T>(method: string, params?: unknown, timeoutMs = REQUEST_TIMEOUT_MS): Promise<T> {
    const id = this.nextId++;
    return new Promise<T>((resolve, reject) => {
      const timer = setTimeout(() => {
        if (this.pending.delete(id)) reject(new Error(`no answer to ${method}`));
      }, timeoutMs);
      this.pending.set(id, {
        resolve: (v) => {
          clearTimeout(timer);
          resolve(v as T);
        },
        reject: (e) => {
          clearTimeout(timer);
          reject(e);
        },
      });
      this.port.postMessage({ type: 'request', id, method, params });
    });
  }

  /** Handles a Rust -> JS notification. */
  onEvent<P>(method: string, handler: (params: P) => void): void {
    this.events.set(method, handler as EventHandler);
  }

  /** Handles a Rust -> JS request; the return value is sent back as the response. */
  onRequest<P>(method: string, handler: (params: P) => unknown | Promise<unknown>): void {
    this.requests.set(method, handler as RequestHandler);
  }

  private dispatch(data: unknown): void {
    const msg = parseMessage(data);
    if (!msg) {
      console.error('bridge: ignored a malformed message');
      return;
    }
    if (msg.type === 'event') {
      this.events.get(msg.method)?.(msg.params as never);
    } else if (msg.type === 'response') {
      const p = this.pending.get(msg.id);
      if (!p) return;
      this.pending.delete(msg.id);
      if (msg.error !== undefined) p.reject(new Error(msg.error));
      else p.resolve(msg.result);
    } else if (msg.type === 'request') {
      const { id, method } = msg;
      const handler = this.requests.get(method);
      if (!handler) {
        this.port.postMessage({ type: 'response', id, error: `unknown method: ${method}` });
        return;
      }
      Promise.resolve()
        .then(() => handler(msg.params as never))
        .then(
          (result) => this.port.postMessage({ type: 'response', id, result: result ?? null }),
          (err: unknown) => this.port.postMessage({ type: 'response', id, error: String(err) }),
        );
    }
  }
}

/** The message as a `BridgeMessage` when it has the fields its type needs, else null. */
export function parseMessage(data: unknown): BridgeMessage | null {
  let value = data;
  if (typeof value === 'string') {
    try {
      value = JSON.parse(value);
    } catch {
      return null;
    }
  }
  if (!value || typeof value !== 'object') return null;
  const m = value as Record<string, unknown>;
  const id = typeof m.id === 'number' && Number.isFinite(m.id);
  const method = typeof m.method === 'string';
  switch (m.type) {
    case 'event':
      return method ? (m as BridgeMessage) : null;
    case 'request':
      return method && id ? (m as BridgeMessage) : null;
    case 'response':
      return id && (m.error === undefined || typeof m.error === 'string') ? (m as BridgeMessage) : null;
    default:
      return null;
  }
}

/** Port that drops everything; used when the page is opened outside WebView2 without a mock. */
const nullPort: BridgePort = { postMessage() {}, addEventListener() {} };

export function hostPort(): BridgePort {
  const w = window as unknown as { chrome?: { webview?: BridgePort } };
  return w.chrome?.webview ?? nullPort;
}
