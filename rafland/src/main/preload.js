const { contextBridge, ipcRenderer, webUtils } = require('electron');

const on = (ch, fn) => { const h = (_e, d) => fn(d); ipcRenderer.on(ch, h); return () => ipcRenderer.removeListener(ch, h); };

contextBridge.exposeInMainWorld('raf', {
  on,
  capture: v => ipcRenderer.send('capture', v),
  focus: () => ipcRenderer.send('focus'),
  media: cmd => ipcRenderer.send('media', cmd),
  openSettings: page => ipcRenderer.send('open-settings', page),
  getSettings: () => ipcRenderer.invoke('settings:get'),
  setSettings: patch => ipcRenderer.invoke('settings:set', patch),
  resetSettings: () => ipcRenderer.invoke('settings:reset'),
  exportSettings: () => ipcRenderer.invoke('settings:export'),
  importSettings: () => ipcRenderer.invoke('settings:import'),
  setData: patch => ipcRenderer.send('data:set', patch),
  hideFor: min => ipcRenderer.send('hide-for', min),
  clipCopy: t => ipcRenderer.send('clip-copy', t),
  openPath: p => ipcRenderer.send('open-path', p),
  showInFolder: p => ipcRenderer.send('show-in-folder', p),
  shelfDrag: f => ipcRenderer.send('shelf-drag', f),
  filePath: file => webUtils.getPathForFile(file),
  phone: () => ipcRenderer.send('phone'),
  shot: mode => ipcRenderer.invoke('shot', mode),
  aiDecide: (id, decision) => ipcRenderer.send('ai:decision', { id, decision }),
  aiStatus: () => ipcRenderer.invoke('ai:status'),
  checkUpdate: () => ipcRenderer.invoke('update:check'),
  wallList: src => ipcRenderer.invoke('wall:list', src),
  wallPickFolder: () => ipcRenderer.invoke('wall:pick-folder'),
  wallSaveGenerated: list => ipcRenderer.invoke('wall:save-generated', list),
  wallSet: item => ipcRenderer.invoke('wall:set', item),
  wallReset: () => ipcRenderer.invoke('wall:reset'),
  theme: mode => ipcRenderer.send('theme', mode)
});
