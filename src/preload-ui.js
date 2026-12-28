const { contextBridge, ipcRenderer } = require('electron');
contextBridge.exposeInMainWorld('zm', {
  call: (cmd, arg) => ipcRenderer.invoke('ui', cmd, arg),
  on: (ch, fn) => ipcRenderer.on(ch, (_, v) => fn(v))
});
