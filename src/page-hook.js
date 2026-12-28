// Chạy trong trang web (main world). Phải tự chứa, không dùng biến bên ngoài.
module.exports = function pageHook(cfg) {
  const state = window.__zm = { cfg };
  const report = (type, data) => window.postMessage({ __zm: true, type, data }, location.origin);
  const enc = new TextEncoder(), dec = new TextDecoder();

  // Lọc gói MQTT PUBLISH của Messenger. Trả về null = bỏ gói, ngược lại trả về gói cần gửi.
  state.filter = function (data) {
    const p = state.cfg.privacy;
    let b;
    if (data instanceof ArrayBuffer) b = new Uint8Array(data);
    else if (ArrayBuffer.isView(data)) b = new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
    else return data;
    if (b.length < 4 || b[0] >> 4 !== 3) return data;
    let i = 1, len = 0, mul = 1, d;
    do { d = b[i++]; len += (d & 127) * mul; mul *= 128; } while (d & 128 && i < 5);
    if (i + len !== b.length) return data;
    const tl = (b[i] << 8) | b[i + 1];
    const topic = dec.decode(b.subarray(i + 2, i + 2 + tl));
    const start = i + 2 + tl + ((b[0] & 6) ? 2 : 0);
    if (p.online && (topic === '/foreground_state' || topic === '/orca_presence')) { report('blocked', 'online'); return null; }
    if (topic !== '/ls_req') return data;
    let outer, inner;
    try { outer = JSON.parse(dec.decode(b.subarray(start))); inner = JSON.parse(outer.payload); } catch { return data; }
    if (p.typing && /"is_typing":\s*1/.test(outer.payload + String(inner.payload || ''))) { report('blocked', 'typing'); return null; }
    if (!p.seen || !Array.isArray(inner.tasks)) return data;
    const keep = inner.tasks.filter(t => String(t.label) !== '21'); // 21 = đánh dấu đã đọc
    if (keep.length === inner.tasks.length) return data;
    report('blocked', 'seen');
    if (!keep.length) return null;
    inner.tasks = keep;
    outer.payload = JSON.stringify(inner);
    const body = enc.encode(JSON.stringify(outer));
    const head = b.subarray(i, start);
    let rest = head.length + body.length;
    const out = [b[0]];
    do { let x = rest % 128; rest = Math.floor(rest / 128); out.push(rest ? x | 128 : x); } while (rest);
    const res = new Uint8Array(out.length + head.length + body.length);
    res.set(out); res.set(head, out.length); res.set(body, out.length + head.length);
    return res;
  };

  if (cfg.platform === 'messenger') {
    const send = WebSocket.prototype.send;
    WebSocket.prototype.send = function (data) {
      const r = state.filter(data);
      if (r !== null) return send.call(this, r);
    };
  }

  // Nhạc chuông: coi audio phát lặp (loop) là chuông cuộc gọi
  const play = HTMLMediaElement.prototype.play, pause = HTMLMediaElement.prototype.pause;
  let ringing = null;
  const stop = () => { if (ringing) { ringing.muted = false; ringing = null; report('ring', false); } };
  HTMLMediaElement.prototype.play = function () {
    if (state.cfg.ringtone && this.loop && !this.srcObject) {
      this.muted = true; ringing = this; report('ring', true);
    }
    return play.apply(this, arguments);
  };
  HTMLMediaElement.prototype.pause = function () {
    if (this === ringing) stop();
    return pause.apply(this, arguments);
  };
  setInterval(() => { if (ringing && ringing.paused) stop(); }, 1000);

  // Tắt thông báo / không làm phiền
  const N = window.Notification;
  if (N) window.Notification = new Proxy(N, {
    construct(T, args) { return state.cfg.quiet ? { close() {}, addEventListener() {} } : new T(...args); }
  });
};
