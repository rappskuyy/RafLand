const { app, BrowserWindow, ipcMain, screen, Tray, Menu, nativeImage, globalShortcut, powerMonitor,
  clipboard, shell, dialog, desktopCapturer } = require('electron');
const path = require('path');
const fs = require('fs');
const DEFAULTS = require('../shared/defaults');
const Store = require('./store');
const AIBridge = require('./ai');
const { makeIcon } = require('./icon');
const S = require('./services');

if (!app.requestSingleInstanceLock()) { app.quit(); process.exit(0); }
app.setAppUserModelId('id.rafland.app');

const WIN_W = 560, WIN_H = 420;
let island = null, settingsWin = null, tray = null, helper = null, ai = null;
let store, data;            // settings + user data (tasks, shelf, water log)
let hiddenUntil = 0, hideTimer = null, captureOn = false, lastMediaKey = '', originalWall = null;
const iconImg = nativeImage.createFromBuffer(makeIcon(256));

const send = (ch, payload) => { if (island && !island.isDestroyed()) island.webContents.send(ch, payload); };
const sendAll = (ch, payload) => { send(ch, payload); if (settingsWin && !settingsWin.isDestroyed()) settingsWin.webContents.send(ch, payload); };

// ---------------- windows ----------------
function targetDisplay() {
  if (store.get('display') === 'cursor') return screen.getDisplayNearestPoint(screen.getCursorScreenPoint());
  return screen.getPrimaryDisplay();
}
function placeIsland() {
  if (!island) return;
  const b = targetDisplay().bounds, pos = store.get('position');
  const x = pos === 'left' ? b.x + 12 : pos === 'right' ? b.x + b.width - WIN_W - 12 : Math.round(b.x + (b.width - WIN_W) / 2);
  island.setBounds({ x, y: b.y, width: WIN_W, height: WIN_H });
  send('geometry', { winX: x - b.x, winY: 0, screenW: b.width, screenH: b.height });
}
function createIsland() {
  island = new BrowserWindow({
    width: WIN_W, height: WIN_H, frame: false, transparent: true, resizable: false, movable: false, minimizable: false,
    maximizable: false, fullscreenable: false, skipTaskbar: true, hasShadow: false, show: false, alwaysOnTop: true,
    backgroundColor: '#00000000', focusable: true,
    webPreferences: { preload: path.join(__dirname, 'preload.js'), backgroundThrottling: false }
  });
  island.setAlwaysOnTop(true, 'screen-saver');
  island.setVisibleOnAllWorkspaces(true);
  island.setIgnoreMouseEvents(true, { forward: true });
  island.loadFile(path.join(__dirname, '..', 'island', 'index.html'));
  if (!app.isPackaged) island.webContents.on('console-message', (_e, level, msg, line, src) => { if (level >= 2) console.log(`[island] ${msg} (${path.basename(src || '')}:${line})`); });
  island.once('ready-to-show', () => { placeIsland(); applyVisibility(); });
  island.webContents.on('did-finish-load', async () => {
    send('settings', store.get());
    placeIsland();
    send('wallpaper', await S.blurredWallpaper());
    refreshWeather();
  });
}
function openSettings(page) {
  if (settingsWin && !settingsWin.isDestroyed()) { settingsWin.show(); settingsWin.focus(); if (page) settingsWin.webContents.send('goto', page); return; }
  settingsWin = new BrowserWindow({
    width: 1040, height: 720, minWidth: 820, minHeight: 560, title: 'Pengaturan rafLand', icon: iconImg,
    backgroundColor: '#F4F3EF', autoHideMenuBar: true, show: false,
    webPreferences: { preload: path.join(__dirname, 'preload.js') }
  });
  settingsWin.loadFile(path.join(__dirname, '..', 'settings', 'index.html'), page ? { hash: page } : undefined);
  settingsWin.once('ready-to-show', () => settingsWin.show());
  if (!app.isPackaged) settingsWin.webContents.on('console-message', (_e, level, msg, line, src) => { if (level >= 2) console.log(`[settings] ${msg} (${path.basename(src || '')}:${line})`); });
  settingsWin.webContents.on('did-finish-load', () => settingsWin.webContents.send('settings', store.get()));
}
function applyVisibility() {
  if (!island) return;
  const v = store.get('visibility');
  if (v === 'hidden' || Date.now() < hiddenUntil) island.hide(); else island.showInactive();
  updateTray();
}
function hideFor(minutes) {
  hiddenUntil = Date.now() + minutes * 60000;
  clearTimeout(hideTimer);
  hideTimer = setTimeout(() => { hiddenUntil = 0; applyVisibility(); }, minutes * 60000);
  applyVisibility();
}

// ---------------- tray ----------------
function updateTray() {
  if (!tray) return;
  const shown = island && island.isVisible();
  tray.setContextMenu(Menu.buildFromTemplate([
    { label: 'rafLand 2.0.0', enabled: false },
    { type: 'separator' },
    { label: shown ? 'Sembunyikan island' : 'Tampilkan island', click: () => {
      if (shown) { store.set({ visibility: 'hidden' }); } else { hiddenUntil = 0; if (store.get('visibility') === 'hidden') store.set({ visibility: 'always' }); }
      sendAll('settings', store.get()); applyVisibility();
    } },
    { label: 'Pengaturan', click: () => openSettings() },
    { type: 'separator' },
    { label: 'Keluar', click: () => app.quit() }
  ]));
}
function createTray() {
  tray = new Tray(iconImg.resize({ width: 16, height: 16 }));
  tray.setToolTip('rafLand');
  tray.on('click', () => { hiddenUntil = 0; if (store.get('visibility') === 'hidden') store.set({ visibility: 'always' }); applyVisibility(); });
  tray.on('double-click', () => openSettings());
  updateTray();
}

// ---------------- polling loops ----------------
function startLoops() {
  // cursor: drives click-through, auto-dodge and eye tracking. ~30 Hz, only sends on change.
  let last = '';
  setInterval(() => {
    if (!island || !island.isVisible()) return;
    const p = screen.getCursorScreenPoint(), b = island.getBounds();
    const d = screen.getDisplayNearestPoint(p).bounds;
    const k = p.x + ',' + p.y;
    if (k === last) return; last = k;
    send('cursor', { x: p.x - b.x, y: p.y - b.y, sx: p.x - d.x, sy: p.y - d.y });
  }, 33);
  // idle time for the robot
  setInterval(() => send('idle', powerMonitor.getSystemIdleTime()), 2000);
  // follow-cursor display
  let lastDisp = null;
  setInterval(() => { if (store.get('display') !== 'cursor') return; const id = targetDisplay().id; if (id !== lastDisp) { lastDisp = id; placeIsland(); } }, 1000);
  // clipboard history
  let lastClip = clipboard.readText();
  setInterval(() => {
    const t = clipboard.readText();
    if (t && t !== lastClip) { lastClip = t; const list = [{ text: t.slice(0, 2000), at: Date.now() }, ...(store.get('clipHistory') || []).filter(x => x.text !== t)].slice(0, 12); store.set({ clipHistory: list }); send('clip', list); }
  }, 1500);
  // weather every 20 minutes
  setInterval(refreshWeather, 20 * 60000);
  // wallpaper may change from Windows settings
  setInterval(async () => send('wallpaper', await S.blurredWallpaper()), 60000);
}
async function refreshWeather() {
  if (!store.get('weatherOnline')) return send('weather', null);
  send('weather', await S.fetchWeather(store.get('lat'), store.get('lon')));
}

// ---------------- helper state ----------------
let dbgN = 0;
async function onHelperState(st) {
  if (process.env.RAF_DEBUG && dbgN++ % 15 === 0) console.log('[helper]', JSON.stringify({ ...st, media: st.media && { ...st.media, thumb: st.media.thumb ? 'yes' : null } }));
  send('state', st);
  const m = st.media;
  if (m && m.key && m.key !== lastMediaKey) {
    lastMediaKey = m.key;
    send('lyrics', { key: m.key, data: null, loading: true });
    const data = store.get('lyricsOnline') ? await S.fetchLyrics(m) : null;
    if (m.key === lastMediaKey) send('lyrics', { key: m.key, data });
  }
}

// ---------------- IPC ----------------
function setupIPC() {
  ipcMain.on('capture', (_e, on) => {
    if (!island || on === captureOn) return; captureOn = on;
    island.setIgnoreMouseEvents(!on, { forward: true });
  });
  ipcMain.on('focus', () => island && island.focus());
  ipcMain.on('media', (_e, cmd) => helper && helper.send(cmd));
  ipcMain.on('open-settings', (_e, page) => openSettings(page));
  ipcMain.handle('settings:get', () => store.get());
  ipcMain.handle('settings:set', (_e, patch) => applySettings(patch));
  ipcMain.handle('settings:reset', () => { const keep = { tasks: store.get('tasks'), shelf: store.get('shelf') }; store.reset(); store.set(keep); return applySettings({}); });
  ipcMain.handle('settings:export', async () => {
    const r = await dialog.showSaveDialog(settingsWin, { title: 'Simpan cadangan pengaturan', defaultPath: 'rafland-cadangan.json', filters: [{ name: 'JSON', extensions: ['json'] }] });
    if (r.canceled) return false;
    fs.writeFileSync(r.filePath, JSON.stringify(store.get(), null, 2)); return r.filePath;
  });
  ipcMain.handle('settings:import', async () => {
    const r = await dialog.showOpenDialog(settingsWin, { title: 'Pulihkan cadangan', filters: [{ name: 'JSON', extensions: ['json'] }], properties: ['openFile'] });
    if (r.canceled) return false;
    const obj = JSON.parse(fs.readFileSync(r.filePaths[0], 'utf8'));
    const patch = {}; for (const k of Object.keys(DEFAULTS)) if (k in obj) patch[k] = obj[k];
    return applySettings(patch);
  });
  ipcMain.on('data:set', (_e, patch) => store.set(patch));      // tasks, shelf, water log: no broadcast needed
  ipcMain.on('hide-for', (_e, min) => hideFor(min));
  ipcMain.on('clip-copy', (_e, text) => clipboard.writeText(text));
  ipcMain.on('open-path', (_e, p) => shell.openPath(p));
  ipcMain.on('show-in-folder', (_e, p) => shell.showItemInFolder(p));
  ipcMain.on('shelf-drag', (e, file) => { try { e.sender.startDrag({ file, icon: iconImg.resize({ width: 32, height: 32 }) }); } catch {} });
  ipcMain.on('phone', () => shell.openExternal('ms-phone:').catch(() => shell.openPath('explorer.exe')));
  ipcMain.handle('shot', (_e, mode) => takeShot(mode));
  ipcMain.on('ai:decision', (_e, { id, decision }) => ai && ai.decide(id, decision));
  ipcMain.handle('ai:status', () => ({ claude: ai.claudeInstalled(), settingsPath: AIBridge.claudeSettingsPath() }));
  ipcMain.handle('update:check', checkUpdate);

  // wallpapers
  ipcMain.handle('wall:list', async (_e, source) => {
    try {
      if (source === 'bing') return await S.listBing();
      if (source === 'folder') return store.get('wallpaperFolder') ? S.listFolder(store.get('wallpaperFolder')) : [];
      return S.listGenerated();
    } catch { return []; }
  });
  ipcMain.handle('wall:pick-folder', async () => {
    const r = await dialog.showOpenDialog({ title: 'Pilih folder wallpaper', properties: ['openDirectory'] });
    if (r.canceled) return null;
    store.set({ wallpaperFolder: r.filePaths[0], wallpaperSource: 'folder' });
    return r.filePaths[0];
  });
  ipcMain.handle('wall:save-generated', (_e, list) => list.map(({ name, url }) => S.saveDataURL(name, url)));
  ipcMain.handle('wall:set', async (_e, item) => {
    if (!originalWall) originalWall = store.get('originalWallpaper') || await S.currentWallpaperPath();
    if (!store.get('originalWallpaper')) store.set({ originalWallpaper: originalWall });
    let file = item.full;
    if (item.remote) file = await S.downloadTo(item.full, path.join(S.wallDir(), 'bing-' + String(item.id).replace(/\W/g, '') + '.jpg'));
    helper.send('wall ' + file);
    setTimeout(async () => send('wallpaper', await S.blurredWallpaper()), 1200);
    return true;
  });
  ipcMain.handle('wall:reset', async () => {
    const o = store.get('originalWallpaper');
    if (o && fs.existsSync(o)) { helper.send('wall ' + o); setTimeout(async () => send('wallpaper', await S.blurredWallpaper()), 1200); return true; }
    return false;
  });
  ipcMain.on('theme', (_e, mode) => helper.send('theme ' + mode));
}

function applySettings(patch) {
  const before = store.get();
  const s = store.set(patch);
  if ('autostart' in patch) app.setLoginItemSettings({ openAtLogin: !!s.autostart });
  if ('position' in patch || 'display' in patch) placeIsland();
  if ('visibility' in patch) applyVisibility();
  if ('lat' in patch || 'lon' in patch || 'weatherOnline' in patch) refreshWeather();
  if ('aiClaude' in patch && patch.aiClaude !== before.aiClaude) {
    try { patch.aiClaude ? ai.installClaude() : ai.uninstallClaude(); }
    catch (e) { store.set({ aiClaude: false }); sendAll('settings', store.get()); return { ...store.get(), _error: 'Tidak bisa mengubah ' + AIBridge.claudeSettingsPath() + ': ' + e.message }; }
  }
  sendAll('settings', store.get());
  return store.get();
}

async function takeShot(mode) {
  if (mode === 'area' || mode === 'window') { await shell.openExternal('ms-screenclip:'); return { ok: true, tool: true }; }
  if (mode === 'record') { await shell.openExternal('ms-screenclip:?type=recording').catch(() => shell.openExternal('ms-screenclip:')); return { ok: true, tool: true }; }
  // full screen: hide the island first so it isn't in the picture
  const d = targetDisplay();
  island.setOpacity(0);
  await new Promise(r => setTimeout(r, 180));
  try {
    const size = { width: Math.round(d.bounds.width * d.scaleFactor), height: Math.round(d.bounds.height * d.scaleFactor) };
    const sources = await desktopCapturer.getSources({ types: ['screen'], thumbnailSize: size });
    const src = sources.find(s => s.display_id === String(d.id)) || sources[0];
    const dir = path.join(app.getPath('pictures'), 'rafLand');
    fs.mkdirSync(dir, { recursive: true });
    const n = new Date(), p2 = x => String(x).padStart(2, '0');
    const file = path.join(dir, `Tangkapan ${n.getFullYear()}-${p2(n.getMonth() + 1)}-${p2(n.getDate())} ${p2(n.getHours())}.${p2(n.getMinutes())}.${p2(n.getSeconds())}.png`);
    fs.writeFileSync(file, src.thumbnail.toPNG());
    clipboard.writeImage(src.thumbnail);
    return { ok: true, file };
  } catch (e) { return { ok: false, error: e.message }; }
  finally { island.setOpacity(1); }
}

async function checkUpdate() {
  const repo = store.get('updateRepo') || 'rafland/rafland';
  try {
    const r = await fetch(`https://api.github.com/repos/${repo}/releases/latest`, { headers: { 'User-Agent': 'rafLand/2.0.0', Accept: 'application/vnd.github+json' } });
    if (!r.ok) return { ok: false, message: 'Rilis belum ditemukan di GitHub (' + repo + ').' };
    const j = await r.json(); const latest = String(j.tag_name || '').replace(/^v/, '');
    store.set({ lastUpdateCheck: Date.now() });
    return { ok: true, latest, newer: latest && latest !== app.getVersion(), url: j.html_url };
  } catch { return { ok: false, message: 'Tidak bisa terhubung ke GitHub.' }; }
}

// ---------------- boot ----------------
app.whenReady().then(() => {
  store = new Store(path.join(app.getPath('userData'), 'settings.json'), { ...DEFAULTS, tasks: [], shelf: [], clipHistory: [], water: { day: '', ml: 0 } });
  ai = new AIBridge({
    tokenFile: path.join(app.getPath('userData'), 'hook-token'),
    onRequest: req => { if (island && !island.isVisible()) island.showInactive(); send('ai:request', req); },
    onNotify: n => send('ai:notify', n)
  });
  ai.enabled.claude = !!store.get('aiClaude');
  if (store.get('aiClaude') && !ai.claudeInstalled()) { try { ai.installClaude(); } catch {} }
  ai.start();

  createIsland();
  createTray();
  setupIPC();
  helper = new S.Helper(onHelperState); helper.start();
  startLoops();

  globalShortcut.register('Control+Shift+S', () => { hiddenUntil = 0; applyVisibility(); send('shortcut', 'tangkap'); });
  screen.on('display-metrics-changed', placeIsland);
  screen.on('display-added', placeIsland);
  screen.on('display-removed', placeIsland);

  if (!store.get('tourDone')) setTimeout(() => send('tour'), 1500);
  // update check at most every 12 hours
  if (store.get('updateNotify') && Date.now() - (store.get('lastUpdateCheck') || 0) > 12 * 3600e3)
    setTimeout(async () => { const r = await checkUpdate(); if (r.ok && r.newer) send('ai:notify', { kind: 'update', message: 'Versi ' + r.latest + ' tersedia' }); }, 15000);
});
app.on('second-instance', () => openSettings());
app.on('window-all-closed', e => e.preventDefault && e.preventDefault());
app.on('will-quit', () => { globalShortcut.unregisterAll(); helper && helper.stop(); ai && ai.stop(); store && store.flush(); });
