// Replaces window.chrome.webview so web/dist runs outside WebView2.
// JS->Rust messages are pushed to window.__sent; Rust->JS messages are sent with window.__host(msg).
(() => {
  const listeners = [];
  window.__sent = [];
  window.chrome = window.chrome || {};
  window.chrome.webview = {
    postMessage(m) { window.__sent.push(typeof m === 'string' ? JSON.parse(m) : m); },
    postMessageWithAdditionalObjects(m, objs) {
      window.__sent.push({ ...(typeof m === 'string' ? JSON.parse(m) : m), __objects: objs.length });
    },
    addEventListener(t, f) { if (t === 'message') listeners.push(f); },
    removeEventListener(t, f) { const i = listeners.indexOf(f); if (i >= 0) listeners.splice(i, 1); },
  };
  window.__host = (data) => listeners.forEach((f) => f({ data }));
  // Holds back the results of the render worker (a slow first render): __holdRender(), then __releaseRender().
  let held = null;
  window.Worker = class extends window.Worker {
    set onmessage(f) { super.onmessage = (e) => { if (held) held.push(() => f(e)); else f(e); }; }
  };
  window.__holdRender = () => { held = []; };
  window.__releaseRender = () => { const run = held; held = null; run.forEach((f) => f()); };
})();
