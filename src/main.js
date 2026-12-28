const { app, BrowserWindow, WebContentsView, screen, ipcMain, session, shell, Tray, Menu, globalShortcut, dialog, nativeImage, nativeTheme, Notification } = require('electron');
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const { zaloBlockKind } = require('./privacy');
const pageHook = require('./page-hook');

const SITES = {
  zalo: { url: 'https://chat.zalo.me/', hosts: /(^|\.)(zalo\.me|zaloapp\.com|zadn\.vn|zalo\.vn|zdn\.vn)$/ },
  messenger: { url: 'https://www.facebook.com/messages/', hosts: /(^|\.)(facebook\.com|messenger\.com|fbcdn\.net|fbsbx\.com)$/ }
};
const SIDEBAR = 76;
const DEFAULTS = {
  accounts: [{ id: 'z1', platform: 'zalo', name: 'Zalo 1' }, { id: 'm1', platform: 'messenger', name: 'Mes 1' }],
  active: 'z1',
  theme: 'system', accent: '#0a7cff', sidebarRight: false, zoom: 1, css: { zalo: '', messenger: '' },
  privacy: { seen: false, typing: false, online: false },
  dnd: false, blurOnHide: false, alwaysOnTop: false, autoStart: false, closeToTray: true,
  hideKey: 'CommandOrControl+Shift+H', ringtone: null, pin: null, autoHide: false, icons: {}, customIcons: {}
};

let win, tray, settings, locked = false, overlay = false, quitting = false;
const views = new Map(), unread = {}, blocked = { seen: 0, typing: 0, online: 0 }, status = {};
let update = null, upd, slide, barW = SIDEBAR, barOpen = false, barAnim, leftAt = 0;
const file = () => path.join(app.getPath('userData'), 'settings.json');
const load = () => {
  try {
    const s = JSON.parse(fs.readFileSync(file(), 'utf8'));
    return { ...DEFAULTS, ...s, privacy: { ...DEFAULTS.privacy, ...s.privacy }, css: { ...DEFAULTS.css, ...s.css } };
  } catch { return structuredClone(DEFAULTS); }
};
const save = () => fs.writeFileSync(file(), JSON.stringify(settings, null, 2));
const hash = (pin, salt) => crypto.scryptSync(pin, salt, 32).toString('hex');
const toUI = (ch, v) => win && !win.isDestroyed() && win.webContents.send(ch, v);
const state = () => ({ ...settings, pin: !!settings.pin, ringtone: settings.ringtone && path.basename(settings.ringtone), update, unread, blocked, status, locked, custom: Object.keys(settings.customIcons), icons: { ...settings.icons, ...settings.customIcons }, version: app.getVersion() });
const push = () => toUI('state', state());
const accountOf = wc => [...views].find(([, v]) => v.webContents === wc || v.popups.has(wc))?.[0];
const viewConfig = a => ({ platform: a.platform, privacy: settings.privacy, ringtone: !!settings.ringtone, quiet: settings.dnd || !!a.muted });

// preload chạy sandbox không require được file, nên ghép hook vào một file preload tạm
function buildPreload() {
  const src = fs.readFileSync(path.join(__dirname, 'preload-view.js'), 'utf8')
    .replace('return __PAGE_HOOK__;', () => `return (${pageHook.toString().replace(/^pageHook/, 'function pageHook')});`);
  const out = path.join(app.getPath('userData'), 'preload-view.gen.js');
  fs.writeFileSync(out, src);
  return out;
}

function setupSession(ses, a) {
  const site = SITES[a.platform];
  ses.setUserAgent(ses.getUserAgent().replace(/ (Electron|zalomes|ZaloMes)\/\S+/g, ''));
  const allowed = url => { try { return site.hosts.test(new URL(url).hostname); } catch { return false; } };
  const PERMS = ['notifications', 'media', 'fullscreen', 'clipboard-read', 'clipboard-sanitized-write'];
  ses.setPermissionRequestHandler((wc, perm, cb, d) => cb(PERMS.includes(perm) && allowed(d.requestingUrl)));
  ses.setPermissionCheckHandler((wc, perm, origin) => PERMS.includes(perm) && allowed(origin));
  if (a.platform === 'zalo') ses.webRequest.onBeforeRequest((d, cb) => {
    const kind = zaloBlockKind(d.url, settings.privacy);
    if (kind) { blocked[kind]++; push(); }
    cb({ cancel: !!kind });
  });
}

function wire(wc, a, view, preload) {
  wc.setWindowOpenHandler(({ url }) => {
    let host = '';
    try { host = new URL(url).hostname; } catch {}
    const isRedirector = /^l\.(facebook|messenger)\.com$/.test(host);
    if (url === 'about:blank' || (SITES[a.platform].hosts.test(host) && !isRedirector))
      return { action: 'allow', overrideBrowserWindowOptions: { autoHideMenuBar: true, webPreferences: { partition: `persist:${a.id}`, preload, sandbox: true } } };
    if (/^(https?|mailto):/.test(url)) shell.openExternal(url);
    return { action: 'deny' };
  });
  wc.on('did-create-window', w => {
    view.popups.add(w.webContents);
    w.on('closed', () => { view.popups.delete(w.webContents); toUI('ring', false); });
    wire(w.webContents, a, view, preload);
  });
}

async function fetchImage(ses, url) {
  const r = await ses.fetch(url);
  const type = r.headers.get('content-type') || '';
  const buf = Buffer.from(await r.arrayBuffer());
  if (!r.ok || !type.startsWith('image/') || buf.length > 300000) return null;
  return `data:${type};base64,${buf.toString('base64')}`;
}
// facebook.com trả icon Facebook, nên lấy icon Messenger do messenger.com khai báo
let mesIcon;
function messengerIcon(ses) {
  return mesIcon ||= (async () => {
    const r = await ses.fetch('https://www.messenger.com/', { credentials: 'omit' });
    if (!new URL(r.url).hostname.endsWith('messenger.com')) return null;
    const links = (await r.text()).match(/<link\b[^>]*>/g) || [];
    const pick = rel => links.find(l => l.includes(`rel="${rel}"`));
    const tag = pick('apple-touch-icon') || pick('icon') || pick('shortcut icon');
    const href = tag && /href="([^"]+)"/.exec(tag)?.[1];
    return href ? fetchImage(ses, new URL(href.replace(/&amp;/g, '&'), r.url).href) : null;
  })().catch(() => null).then(d => { if (!d) mesIcon = undefined; return d; });
}
function addView(a) {
  const preload = buildPreload();
  setupSession(session.fromPartition(`persist:${a.id}`), a);
  const view = new WebContentsView({ webPreferences: { partition: `persist:${a.id}`, preload, sandbox: true, backgroundThrottling: false } });
  view.popups = new Set();
  const wc = view.webContents;
  wire(wc, a, view, preload);
  view.setBackgroundColor(nativeTheme.shouldUseDarkColors ? '#14151a' : '#f4f5fa');
  // Trạng thái tải để giao diện hiện vòng xoay hoặc nút thử lại
  let failed = false;
  const mark = st => { status[a.id] = st; if (win && !win.isDestroyed()) { layout(); push(); } };
  status[a.id] = 'loading';
  wc.on('did-start-navigation', d => { if (d.isMainFrame && !d.isSameDocument) { failed = false; if (status[a.id] === 'error') mark('loading'); } });
  wc.on('did-fail-load', (_, code, desc, url, main) => { if (main && code !== -3) { failed = true; mark('error'); } });
  wc.on('dom-ready', () => { if (!failed) mark('ready'); });
  // Biểu tượng lấy trực tiếp từ trang web của dịch vụ
  if (a.platform === 'messenger') messengerIcon(wc.session).then(d => { if (d) { settings.icons[a.id] = d; save(); push(); } });
  wc.on('page-favicon-updated', async (_, urls) => {
    if (a.platform === 'messenger' && (await messengerIcon(wc.session))) return;
    try {
      const r = await wc.session.fetch(urls[0]);
      const type = r.headers.get('content-type') || 'image/x-icon';
      const buf = Buffer.from(await r.arrayBuffer());
      if (!r.ok || !type.startsWith('image/') || buf.length > 200000) return;
      settings.icons[a.id] = `data:${type};base64,${buf.toString('base64')}`; save(); push();
    } catch {}
  });
  wc.on('page-title-updated', (_, t) => { unread[a.id] = Number(/^\((\d+)/.exec(t)?.[1] || 0); badge(); push(); });
  wc.on('dom-ready', () => applyLook(a.id));
  wc.loadURL(SITES[a.platform].url);
  views.set(a.id, view);
  win.contentView.addChildView(view);
}

async function applyLook(id) {
  const v = views.get(id), a = settings.accounts.find(x => x.id === id);
  if (!v || !a) return;
  const wc = v.webContents;
  wc.setZoomFactor(settings.zoom);
  wc.setAudioMuted(settings.dnd || !!a.muted);
  if (v.cssKey) await wc.removeInsertedCSS(v.cssKey).catch(() => {});
  v.cssKey = await wc.insertCSS(settings.css[a.platform] || '').catch(() => null);
  wc.send('view:update', viewConfig(a));
}

function layout() {
  const [w, h] = win.getContentSize();
  for (const [id, v] of views) {
    v.setVisible(!locked && !overlay && id === settings.active && status[id] === 'ready');
    v.setBounds({ x: settings.sidebarRight ? 0 : barW, y: 0, width: Math.max(0, w - barW), height: h });
  }
}
function select(id) {
  if (!views.has(id)) return;
  const changed = settings.active !== id;
  settings.active = id; save(); layout(); push();
  if (changed) slideIn(views.get(id));
  if (!locked && !overlay) views.get(id).webContents.focus();
}
// Trượt nhẹ khung chat khi chuyển tài khoản
function slideIn(v) {
  clearInterval(slide);
  const end = v.getBounds(), start = Date.now();
  slide = setInterval(() => {
    const t = Math.min(1, (Date.now() - start) / 220);
    v.setBounds({ ...end, y: end.y + Math.round(28 * (1 - t) ** 3) });
    if (t === 1) clearInterval(slide);
  }, 16);
}
// Thanh bên tự ẩn. Khung chat là lớp riêng nằm trên giao diện nên phải co giãn từ đây.
const PEEK = 10;
function setBar(open) {
  barOpen = open; toUI('bar', open);
  clearInterval(barAnim);
  const from = barW, to = open ? SIDEBAR : PEEK, start = Date.now();
  barAnim = setInterval(() => {
    const t = Math.min(1, (Date.now() - start) / 240);
    barW = Math.round(from + (to - from) * (1 - (1 - t) ** 3));
    if (win.isDestroyed()) return clearInterval(barAnim);
    layout();
    if (t === 1) clearInterval(barAnim);
  }, 16);
}
// Theo dõi vị trí chuột: ổn định hơn sự kiện rê chuột khi có nhiều lớp web
function watchMouse() {
  if (!settings.autoHide || locked || !win.isVisible() || win.isMinimized()) return;
  const p = screen.getCursorScreenPoint(), b = win.getContentBounds();
  const x = settings.sidebarRight ? b.x + b.width - p.x : p.x - b.x;
  const inside = p.y >= b.y && p.y <= b.y + b.height && x >= 0;
  if (!barOpen) { if (inside && x <= PEEK && win.isFocused()) setBar(true); return; }
  if (overlay || (inside && x <= SIDEBAR + 8)) leftAt = 0;
  else if (!leftAt) leftAt = Date.now();
  else if (Date.now() - leftAt > 350) { leftAt = 0; setBar(false); }
}
function cycle(sameOtherPlatform) {
  const list = settings.accounts, cur = list.find(a => a.id === settings.active);
  const next = sameOtherPlatform
    ? list.find(a => a.platform !== cur.platform)
    : list[(list.indexOf(cur) + 1) % list.length];
  if (next) select(next.id);
}
function badge() {
  const n = Object.values(unread).reduce((s, x) => s + x, 0);
  tray?.setToolTip(n ? `ZaloMes (${n} chưa đọc)` : 'ZaloMes');
  app.setBadgeCount(n);
}
function lock() { if (settings.pin) { locked = true; for (const v of views.values()) v.popups.forEach(p => BrowserWindow.fromWebContents(p)?.hide()); layout(); push(); } }
function toggleWindow() {
  if (win.isVisible() && win.isFocused()) { win.hide(); lock(); } else { win.show(); win.focus(); }
}
function applyApp() {
  nativeTheme.themeSource = settings.theme;
  win.setAlwaysOnTop(settings.alwaysOnTop);
  if (app.isPackaged) app.setLoginItemSettings({ openAtLogin: settings.autoStart });
  globalShortcut.unregisterAll();
  try { globalShortcut.register(settings.hideKey, toggleWindow); } catch {}
  for (const id of views.keys()) applyLook(id);
  if (!settings.autoHide) { clearInterval(barAnim); barW = SIDEBAR; barOpen = false; }
  else if (!overlay && !barOpen) barW = PEEK;
  layout();
}

function updater() {
  if (!app.isPackaged) return null;
  const { autoUpdater } = require('electron-updater');
  const notify = (title, body) => {
    if (!Notification.isSupported()) return;
    const n = new Notification({ title, body, icon: path.join(__dirname, 'icon.png') });
    n.on('click', () => { win.show(); win.focus(); });
    n.show();
  };
  autoUpdater.on('update-available', i => {
    if (update?.version === i.version) return;
    update = { version: i.version, percent: 0, ready: false }; push();
    notify('ZaloMes có bản mới ' + i.version, 'Đang tải về…');
  });
  autoUpdater.on('download-progress', p => { if (update) { update.percent = Math.round(p.percent); push(); } });
  autoUpdater.on('update-downloaded', async i => {
    if (update?.ready) return;
    update = { version: i.version, percent: 100, ready: true }; push();
    notify('Bản ' + i.version + ' đã sẵn sàng', 'Bấm nút ⬆ trên thanh bên để cài.');
  });
  autoUpdater.on('error', e => console.error(e.message));
  return autoUpdater;
}

const SETTABLE = ['theme', 'accent', 'sidebarRight', 'zoom', 'css', 'privacy', 'dnd', 'blurOnHide', 'alwaysOnTop', 'autoStart', 'closeToTray', 'hideKey', 'autoHide'];
const commands = {
  state: () => state(),
  select: id => select(id),
  overlay: on => { overlay = !!on; layout(); },
  set: patch => {
    for (const k of SETTABLE) if (k in patch) settings[k] = patch[k];
    save(); applyApp(); push();
  },
  add: ({ platform, name }) => {
    if (!SITES[platform]) return;
    const a = { id: platform[0] + Date.now().toString(36), platform, name: String(name || platform).slice(0, 30) };
    settings.accounts.push(a); addView(a); select(a.id);
  },
  rename: ({ id, name }) => { const a = settings.accounts.find(x => x.id === id); if (a && name) { a.name = String(name).slice(0, 30); save(); push(); } },
  mute: id => { const a = settings.accounts.find(x => x.id === id); if (a) { a.muted = !a.muted; save(); applyLook(id); push(); } },
  reload: id => views.get(id)?.webContents.reload(),
  remove: async id => {
    if (settings.accounts.length < 2) return;
    const r = await dialog.showMessageBox(win, { message: 'Xoá tài khoản này khỏi app (đăng xuất và xoá dữ liệu)?', buttons: ['Huỷ', 'Xoá'] });
    if (r.response !== 1) return;
    const v = views.get(id);
    win.contentView.removeChildView(v); v.webContents.close(); views.delete(id); delete unread[id]; delete status[id]; delete settings.icons[id]; delete settings.customIcons[id];
    await session.fromPartition(`persist:${id}`).clearStorageData();
    settings.accounts = settings.accounts.filter(a => a.id !== id);
    if (settings.active === id) settings.active = settings.accounts[0].id;
    save(); badge(); layout(); push();
  },
  reorder: ids => {
    const byId = new Map(settings.accounts.map(a => [a.id, a]));
    if (!Array.isArray(ids) || ids.length !== byId.size || !ids.every(i => byId.has(i)) || new Set(ids).size !== ids.length) return;
    settings.accounts = ids.map(i => byId.get(i)); save(); push();
  },
  icon: async ({ id, clear }) => {
    if (!settings.accounts.some(a => a.id === id)) return;
    if (clear) delete settings.customIcons[id];
    else {
      const r = await dialog.showOpenDialog(win, { filters: [{ name: 'Ảnh', extensions: ['png', 'jpg', 'jpeg', 'webp'] }] });
      if (r.canceled) return;
      const img = nativeImage.createFromPath(r.filePaths[0]);
      if (img.isEmpty()) return;
      settings.customIcons[id] = img.resize({ width: 96, height: 96, quality: 'best' }).toDataURL();
    }
    save(); push();
  },
  ringtone: async clear => {
    if (clear) settings.ringtone = null;
    else {
      const r = await dialog.showOpenDialog(win, { filters: [{ name: 'Âm thanh', extensions: ['mp3', 'wav', 'ogg', 'm4a'] }] });
      if (r.canceled) return;
      const dest = path.join(app.getPath('userData'), 'ringtone' + path.extname(r.filePaths[0]).toLowerCase());
      fs.copyFileSync(r.filePaths[0], dest); settings.ringtone = dest;
    }
    save(); applyApp(); push();
  },
  ringdata: () => settings.ringtone && `data:audio/${path.extname(settings.ringtone).slice(1).replace('mp3', 'mpeg').replace('m4a', 'mp4')};base64,${fs.readFileSync(settings.ringtone).toString('base64')}`,
  setpin: pin => {
    if (locked) return;
    const salt = crypto.randomBytes(16).toString('hex');
    settings.pin = pin ? { salt, hash: hash(String(pin), salt) } : null; save(); push();
  },
  lock: () => lock(),
  unlock: pin => {
    const ok = settings.pin && hash(String(pin), settings.pin.salt) === settings.pin.hash;
    if (ok) { locked = false; layout(); push(); }
    return ok;
  },
  install: async () => {
    if (!update?.ready) return;
    const r = await dialog.showMessageBox(win, { message: `Cài bản ${update.version} và mở lại app ngay?`, buttons: ['Cài ngay', 'Để sau'] });
    if (r.response === 0) { quitting = true; require('electron-updater').autoUpdater.quitAndInstall(); }
  },
  update: () => upd ? upd.checkForUpdates().then(() => 'Đã kiểm tra, có bản mới sẽ tự tải.').catch(e => 'Lỗi: ' + e.message) : 'Chỉ cập nhật được ở bản đã cài đặt.'
};

if (!app.requestSingleInstanceLock()) app.quit();
else app.whenReady().then(() => {
  app.setAppUserModelId('com.inatsoyt.zalomes');
  settings = load();
  locked = !!settings.pin;
  Menu.setApplicationMenu(Menu.buildFromTemplate([
    { label: 'Sửa', role: 'editMenu' },
    { label: 'Chuyển', submenu: [
      { label: 'Zalo ⇄ Messenger', accelerator: 'CommandOrControl+`', click: () => cycle(true) },
      { label: 'Tài khoản kế tiếp', accelerator: 'Control+Tab', click: () => cycle(false) },
      ...[1,2,3,4,5,6,7,8,9].map(n => ({ label: 'Tài khoản ' + n, accelerator: 'CommandOrControl+' + n, click: () => { const a = settings.accounts[n - 1]; if (a) select(a.id); } })),
      { label: 'Khoá app', accelerator: 'CommandOrControl+L', click: lock }
    ] }
  ]));
  win = new BrowserWindow({ width: 1200, height: 800, minWidth: 700, minHeight: 500, title: 'ZaloMes', icon: path.join(__dirname, 'icon.png'), backgroundColor: '#14151a', autoHideMenuBar: true,
    webPreferences: { preload: path.join(__dirname, 'preload-ui.js') } });
  win.loadFile(path.join(__dirname, 'ui/index.html'));
  win.on('resize', layout);
  win.on('close', e => { if (!quitting && settings.closeToTray) { e.preventDefault(); win.hide(); lock(); } });
  win.on('blur', () => { if (settings.blurOnHide) views.get(settings.active)?.webContents.insertCSS('html{filter:blur(12px)}').then(k => { views.get(settings.active).blurKey = k; }); });
  win.on('focus', () => { for (const v of views.values()) if (v.blurKey) { v.webContents.removeInsertedCSS(v.blurKey); v.blurKey = null; } });

  ipcMain.handle('ui', (e, cmd, arg) => {
    if (e.sender !== win.webContents || !Object.hasOwn(commands, cmd)) return;
    if (locked && !['state', 'unlock', 'ringdata'].includes(cmd)) return;
    return commands[cmd](arg);
  });
  ipcMain.on('view:config', e => { const a = settings.accounts.find(x => x.id === accountOf(e.sender)); e.returnValue = a ? viewConfig(a) : null; });
  ipcMain.on('view:event', (e, type, data) => {
    if (!accountOf(e.sender)) return;
    if (type === 'blocked' && Object.hasOwn(blocked, data)) { blocked[data]++; push(); }
    if (type === 'ring') toUI('ring', !!data && !settings.dnd);
  });

  for (const a of settings.accounts) addView(a);
  tray = new Tray(nativeImage.createFromPath(path.join(__dirname, 'icon.png')).resize({ width: 16, height: 16 }));
  tray.setContextMenu(Menu.buildFromTemplate([
    { label: 'Mở ZaloMes', click: () => win.show() },
    { label: 'Thoát', click: () => app.quit() }
  ]));
  tray.on('click', () => win.show());
  badge();
  applyApp();
  setInterval(watchMouse, 80);
  upd = updater();
  upd?.checkForUpdates().catch(() => {});
  if (upd) setInterval(() => upd.checkForUpdates().catch(() => {}), 30 * 60 * 1000);
});
app.on('second-instance', () => { win?.show(); win?.focus(); });
app.on('before-quit', () => { quitting = true; });
app.on('will-quit', () => globalShortcut.unregisterAll());
