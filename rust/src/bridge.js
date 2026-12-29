// Cầu nối giao diện thanh bên với Rust
window.zm = (() => {
  let n = 0;
  const waiting = new Map(), handlers = {};
  window.__zmReply = (id, v) => { const f = waiting.get(id); waiting.delete(id); if (f) f(v); };
  window.__zmEmit = (c, v) => { if (handlers[c]) handlers[c](v); };
  return {
    call: (cmd, arg) => new Promise(r => { const id = ++n; waiting.set(id, r); window.ipc.postMessage(JSON.stringify({ id, cmd, arg })); }),
    on: (c, f) => { handlers[c] = f; }
  };
})();
