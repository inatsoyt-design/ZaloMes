// Chạy trước mọi script của trang chat
(() => {
  if (window.top !== window) return;
  const post = o => window.ipc.postMessage(JSON.stringify(o));
  window.addEventListener('message', e => {
    if (e.source === window && e.data && e.data.__zm) post({ t: e.data.type, v: e.data.data });
  });
  const style = () => {
    const c = window.__zm && window.__zm.cfg;
    if (!c || !document.documentElement) return;
    let s = document.getElementById('__zmcss');
    if (!s) { s = document.createElement('style'); s.id = '__zmcss'; document.documentElement.append(s); }
    s.textContent = (c.css || '') + (c.blur ? 'html{filter:blur(12px)!important}' : '');
  };
  window.__zmUpdate = c => { if (window.__zm) { window.__zm.cfg = c; style(); } };
  document.addEventListener('DOMContentLoaded', () => {
    style();
    const l = document.querySelector('link[rel="apple-touch-icon"],link[rel~="icon"]');
    if (l) post({ t: 'icon', v: l.href });
  });
})();
