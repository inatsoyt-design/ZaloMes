// Phím tắt khi đang gõ trong khung chat
addEventListener('keydown', e => {
  if (!e.ctrlKey || e.altKey) return;
  const k = e.key.toLowerCase();
  if (k === 'tab' || k === 'l' || /^[1-9]$/.test(k)) { e.preventDefault(); window.ipc.postMessage(JSON.stringify({ t: 'key', v: k })); }
}, true);
