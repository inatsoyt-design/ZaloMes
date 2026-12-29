const $ = s => document.querySelector(s);
const el = (tag, props = {}, ...kids) => { const e = Object.assign(document.createElement(tag), props); e.append(...kids); return e; };
// Biểu tượng công cụ (tự vẽ)
const PATHS = {
  add: 'M12 5v14M5 12h14',
  up: 'M12 19V5M6 11l6-6 6 6',
  bell: 'M6 9a6 6 0 0 1 12 0c0 6 2 7 2 8H4c0-1 2-2 2-8M10 20a2 2 0 0 0 4 0',
  off: 'M6 9a6 6 0 0 1 12 0c0 6 2 7 2 8H4c0-1 2-2 2-8M10 20a2 2 0 0 0 4 0M4 4l16 16',
  gear: 'M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4'
};
function icon(name) {
  const ns = 'http://www.w3.org/2000/svg', s = document.createElementNS(ns, 'svg'), p = document.createElementNS(ns, 'path');
  s.setAttribute('viewBox', '0 0 24 24'); p.setAttribute('d', PATHS[name]); s.append(p); return s;
}
const NAMES = { zalopc: 'Zalo PC', zalo: 'Zalo Web', messenger: 'Messenger' };
let S, mode = null, tab = 'Riêng tư'; // mode: null | 'settings' | 'add' | id tài khoản
const buttons = new Map();
let dragging = null;
const movePill = () => { const on = buttons.get(S.active); if (on) $('#pill').style.transform = `translateY(${on.offsetTop + 8}px)`; };

// Đổi chỗ trong danh sách, các nút còn lại trượt mượt tới vị trí mới
function moveOver(target, y) {
  const box = $('#accounts'), r = target.getBoundingClientRect();
  const ref = y > r.top + r.height / 2 ? target.nextSibling : target;
  if (ref === dragging || dragging.nextSibling === ref) return;
  const list = [...box.querySelectorAll('.acc')], before = list.map(b => b.getBoundingClientRect().top);
  box.insertBefore(dragging, ref);
  list.forEach((b, i) => {
    const d = before[i] - b.getBoundingClientRect().top;
    if (d) b.animate([{ translate: `0 ${d}px` }, { translate: '0 0' }], { duration: 260, easing: 'cubic-bezier(.22,1,.36,1)' });
  });
  movePill();
}

// Giữ nguyên nút đã có để animation không chạy lại mỗi lần cập nhật
function accountButton(a) {
  let b = buttons.get(a.id);
  if (!b) {
    b = el('button', { className: 'acc', draggable: true });
    b.dataset.id = a.id;
    b.ondragstart = e => { dragging = b; e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', a.id); requestAnimationFrame(() => b.classList.add('drag')); };
    b.ondragend = () => {
      dragging = null; b.classList.remove('drag');
      zm.call('reorder', [...$('#accounts').querySelectorAll('.acc')].map(x => x.dataset.id));
    };
    b.onclick = () => { open(null); zm.call('select', a.id); };
    b.oncontextmenu = e => { e.preventDefault(); open(a.id); };
    buttons.set(a.id, b);
  }
  const src = S.icons[a.id], n = S.unread[a.id];
  const key = [a.name, src, n, a.muted, S.accounts.length].join('|');
  if (b.dataset.key !== key) {
    b.dataset.key = key;
    b.title = `${a.name} · ${NAMES[a.platform]} (chuột phải để sửa)`;
    b.replaceChildren(src ? el('img', { src, alt: a.name }) : el('b', {}, NAMES[a.platform][0]));
    const same = S.accounts.filter(x => x.platform === a.platform);
    if (same.length > 1) b.append(el('small', {}, String(same.indexOf(a) + 1)));
    if (n) b.append(el('span', { className: 'badge' }, n > 99 ? '99+' : String(n)));
  }
  b.classList.toggle('on', a.id === S.active);
  b.classList.toggle('muted', !!a.muted);
  b.classList.toggle('custom', S.custom.includes(a.id));
  return b;
}

function render(s) {
  S = s;
  document.body.classList.toggle('right', s.sidebarRight);
  document.documentElement.style.setProperty('--accent', s.accent);
  $('#lock').hidden = !s.locked;
  $('#dnd').replaceChildren(icon(s.dnd ? 'off' : 'bell'));
  $('#dnd').classList.toggle('on', s.dnd);

  document.body.classList.toggle('autohide', s.autoHide);
  if (!dragging) {
    const box = $('#accounts');
    const want = [$('#pill'), ...s.accounts.map(accountButton)];
    want.forEach((node, i) => { if (box.children[i] !== node) box.insertBefore(node, box.children[i] || null); });
    while (box.children.length > want.length) box.lastChild.remove();
    movePill();
  }

  const u = s.update, ub = $('#upd');
  ub.hidden = !u;
  if (u) {
    ub.title = u.ready ? `Cài bản ${u.version}` : `Đang tải bản ${u.version}: ${u.percent}%`;
    ub.classList.toggle('on', u.ready);
  }

  const st = s.status[s.active], stage = $('#stage');
  stage.classList.toggle('error', st === 'error');
  const pc = (s.accounts.find(a => a.id === s.active) || {}).platform === 'zalopc';
  if (st === 'missing') stage.classList.add('error');
  stage.querySelector('p').textContent = st === 'missing' ? 'Máy chưa cài Zalo PC. Cài từ zalo.me/pc rồi mở lại ZaloMes.'
    : st === 'error' ? 'Không tải được trang.' : pc ? 'Đang mở Zalo PC…' : 'Đang tải…';
  stage.querySelector('button').hidden = st !== 'error';

  const c = $('#blocked');
  if (c) c.textContent = `Đã chặn từ lúc mở app: đã xem ${s.blocked.seen}, đang soạn tin ${s.blocked.typing}, online ${s.blocked.online}`;
}

const section = (title, ...kids) => el('section', {}, el('h3', {}, title), ...kids);
const row = (text, input) => el('label', {}, el('span', {}, text), input);
const btn = (text, fn, className = '') => el('button', { onclick: fn, className }, text);
const actions = (...kids) => el('div', { className: 'actions' }, ...kids);
const note = (text, id = '') => el('small', { className: 'note', id }, text);
const check = (text, value, fn) => row(text, el('input', { type: 'checkbox', checked: value, onchange: e => fn(e.target.checked) }));
const set = patch => zm.call('set', patch);

function open(next) {
  mode = next;
  const p = $('#panel'); p.replaceChildren(); p.hidden = !mode;
  $('#gear').classList.toggle('on', mode === 'settings');
  $('#add').classList.toggle('on', mode === 'add');
  zm.call('overlay', !!mode);
  if (!mode) return;
  const wrap = el('div', { className: 'wrap' }); p.append(wrap);
  const head = title => wrap.append(el('header', {}, el('h1', {}, title), btn('Đóng', () => open(null))));
  if (mode === 'add') {
    head('Thêm tài khoản');
    const name = el('input', { placeholder: 'Ví dụ: Công việc', maxLength: 30 });
    const choice = platform => btn(NAMES[platform], () => { zm.call('add', { platform, name: name.value.trim() }); open(null); }, 'choice');
    wrap.append(section('Tên hiển thị', row('Tên', name)), el('div', { className: 'choices' }, ...(S.hasZaloPc ? [] : [choice('zalopc')]), choice('zalo'), choice('messenger')));
  } else if (mode === 'settings') { head('Cài đặt'); settingsPage(wrap); }
  else {
    const id = mode, a = S.accounts.find(a => a.id === id);
    head(a.name);
    const name = el('input', { value: a.name, maxLength: 30 });
    const then = fn => () => { fn(); open(null); };
    wrap.append(section(NAMES[a.platform], row('Tên', name),
      actions(btn('Lưu tên', then(() => zm.call('rename', { id, name: name.value.trim() })), 'primary'),
        btn('Chọn ảnh đại diện', () => zm.call('icon', { id })),
        btn('Ảnh mặc định', () => zm.call('icon', { id, clear: true })),
        btn(a.muted ? 'Bật thông báo' : 'Tắt thông báo', then(() => zm.call('mute', id))),
        btn('Tải lại', then(() => zm.call('reload', id))),
        btn('Xoá tài khoản', then(() => zm.call('remove', id)), 'danger'))));
  }
}

const TABS = {
  'Riêng tư': () => {
    const priv = k => v => set({ privacy: { ...S.privacy, [k]: v } });
    return [section('Ẩn hoạt động', check('Ẩn "đã xem" (Zalo ẩn cả "đã nhận")', S.privacy.seen, priv('seen')),
      check('Ẩn "đang soạn tin"', S.privacy.typing, priv('typing')),
      check('Ẩn online (thử nghiệm)', S.privacy.online, priv('online')),
      note('Các mục này không áp dụng cho Zalo PC, chỉ cho Zalo Web và Messenger.'),
      note('Messenger: chat mã hoá đầu cuối có thể không chặn được. Hãy thử bằng tài khoản phụ trước.'),
      note('', 'blocked'))];
  },
  'Giao diện': () => {
    const theme = el('select', { onchange: e => set({ theme: e.target.value }) },
      ...[['system', 'Theo máy'], ['light', 'Sáng'], ['dark', 'Tối']].map(([v, t]) => el('option', { value: v }, t)));
    theme.value = S.theme;
    const css = k => el('textarea', { value: S.css[k], placeholder: `CSS tuỳ chỉnh cho ${NAMES[k]}`, onchange: e => set({ css: { ...S.css, [k]: e.target.value } }) });
    return [section('Hiển thị', row('Chế độ', theme),
      row('Màu nhấn', el('input', { type: 'color', value: S.accent, onchange: e => set({ accent: e.target.value }) })),
      row('Thu phóng khung chat', el('input', { type: 'range', min: 0.7, max: 1.6, step: 0.1, value: S.zoom, onchange: e => set({ zoom: Number(e.target.value) }) })),
      check('Thanh tài khoản bên phải', S.sidebarRight, v => set({ sidebarRight: v })),
      check('Tự ẩn thanh bên (rê chuột vào mép để hiện)', S.autoHide, v => set({ autoHide: v }))),
    section('CSS nâng cao', css('zalo'), css('messenger'))];
  },
  'Âm thanh': () => [section('Nhạc chuông cuộc gọi', note(S.ringtone || 'Đang dùng chuông mặc định'),
    actions(btn('Chọn nhạc chuông', () => zm.call('ringtone', false).then(() => open('settings')), 'primary'),
      btn('Dùng mặc định', () => zm.call('ringtone', true).then(() => open('settings')))))],
  'Tiện ích': () => {
    const pin = el('input', { type: 'password', placeholder: 'PIN mới' });
    return [section('Chung', check('Không làm phiền', S.dnd, v => set({ dnd: v })),
      check('Làm mờ khi chuyển sang cửa sổ khác', S.blurOnHide, v => set({ blurOnHide: v })),
      check('Luôn nổi trên cùng', S.alwaysOnTop, v => set({ alwaysOnTop: v })),
      check('Mở cùng Windows', S.autoStart, v => set({ autoStart: v })),
      check('Đóng cửa sổ thì chạy ngầm', S.closeToTray, v => set({ closeToTray: v })),
      row('Phím ẩn/hiện nhanh', el('input', { value: S.hideKey, onchange: e => set({ hideKey: e.target.value }) }))),
    section('Khoá app', row(S.pin ? 'Đổi PIN (để trống = bỏ khoá)' : 'Đặt PIN', pin),
      actions(btn('Lưu PIN', () => zm.call('setpin', pin.value).then(() => open('settings')), 'primary')),
      note('Ctrl+` đổi Zalo/Mes · Ctrl+Tab tài khoản kế · Ctrl+1..9 · Ctrl+L khoá (trong Zalo PC chỉ dùng được Ctrl+`)'))];
  },
  'Cập nhật': () => {
    const msg = note('');
    return [section('Phiên bản ' + S.version,
      actions(btn('Kiểm tra cập nhật', async () => { msg.textContent = 'Đang kiểm tra…'; msg.textContent = await zm.call('update'); }, 'primary')), msg)];
  }
};

function settingsPage(wrap) {
  const tabs = el('div', { className: 'tabs' }, ...Object.keys(TABS).map(t =>
    btn(t, () => { tab = t; open('settings'); }, t === tab ? 'on' : '')));
  wrap.append(tabs, ...TABS[tab]());
  render(S);
}

$('#add').append(icon('add'));
$('#upd').append(icon('up'));
$('#upd').onclick = () => zm.call('install');
$('#gear').append(icon('gear'));
$('#add').onclick = () => open(mode === 'add' ? null : 'add');
$('#gear').onclick = () => open(mode === 'settings' ? null : 'settings');
$('#dnd').onclick = () => set({ dnd: !S.dnd });
$('#stage button').onclick = () => zm.call('reload', S.active);
$('#lock form').onsubmit = async e => {
  e.preventDefault();
  const ok = await zm.call('unlock', $('#pin').value);
  $('#pin').value = ''; $('#err').textContent = ok ? '' : 'Sai mã PIN';
  $('#lock').classList.remove('shake');
  if (!ok) { void $('#lock').offsetWidth; $('#lock').classList.add('shake'); }
};
$('#accounts').ondragover = e => {
  if (!dragging) return;
  e.preventDefault();
  const t = e.target.closest('.acc');
  if (t && t !== dragging && !t.getAnimations().some(x => x.playState === 'running')) moveOver(t, e.clientY);
};
$('#accounts').ondrop = e => e.preventDefault();
zm.on('bar', on => document.body.classList.toggle('open', on));
zm.on('state', render);
zm.on('ring', async on => {
  const r = $('#ring');
  if (!on) return r.pause();
  r.src = await zm.call('ringdata') || '';
  r.play().catch(() => {});
});
zm.call('state').then(render);
