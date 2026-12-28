const { ipcRenderer, contextBridge } = require('electron');
const cfg = ipcRenderer.sendSync('view:config');
if (cfg) {
  contextBridge.executeInMainWorld({ func: require_hook(), args: [cfg] });
  window.addEventListener('message', e => {
    if (e.source === window && e.data && e.data.__zm) ipcRenderer.send('view:event', e.data.type, e.data.data);
  });
  ipcRenderer.on('view:update', (_, c) => contextBridge.executeInMainWorld({
    func: n => { if (window.__zm) window.__zm.cfg = n; }, args: [c]
  }));
}
function require_hook() {
  // preload chạy sandbox nên hàm hook được ghép vào lúc build (xem scripts trong main.js)
  return __PAGE_HOOK__;
}
