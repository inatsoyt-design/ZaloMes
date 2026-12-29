use crate::logic::{self, hex, pin_hash};
use crate::{update, zalopc::ZaloPc};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use global_hotkey::{hotkey::HotKey, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use serde_json::{json, Value};
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tao::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::windows::{IconExtWindows, WindowExtWindows};
use tao::window::{Theme, Window, WindowBuilder};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{take_pwstr, WebResourceRequestedEventHandler};
use windows_core::{w, Interface, PWSTR};
use wry::http::{Request, Response};
use wry::{
    MemoryUsageLevel, NewWindowResponse, PermissionKind, PermissionResponse, Rect, WebContext, WebView,
    WebViewBuilder, WebViewExtWindows,
};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const SIDEBAR: f64 = 76.0;
const PEEK: f64 = 10.0;

enum Ev {
    Ui(String),
    Page(String, String),
    Title(String, String),
    Loaded(String),
    Blocked(&'static str),
    Icon(String, String),
    UpdateFound(String),
    UpdateDone(Result<Option<String>, String>, Option<u64>),
    Hotkey(u32),
    Tray(bool),
    Quit,
}

struct View {
    web: WebView,
    // phải sống lâu bằng webview
    _ctx: WebContext,
}

struct App {
    window: Window,
    ui: WebView,
    views: HashMap<String, View>,
    zalo: ZaloPc,
    proxy: EventLoopProxy<Ev>,
    cfg: Value,
    data: PathBuf,
    local: PathBuf,
    unread: HashMap<String, u64>,
    blocked: HashMap<&'static str, u64>,
    status: HashMap<String, &'static str>,
    update: Value,
    locked: bool,
    overlay: bool,
    blur: bool,
    bar: f64,
    bar_open: bool,
    bar_anim: Option<(Instant, f64, f64)>,
    left_at: Option<Instant>,
    hotkeys: GlobalHotKeyManager,
    keys: Vec<HotKey>,
    tray: TrayIcon,
}

fn defaults() -> Value {
    // ZALOMES_WEB=1: dùng Zalo Web cho tài khoản đầu (để đo RAM so với bản Electron)
    let web = std::env::var_os("ZALOMES_WEB").is_some();
    json!({
        "accounts": [
            {"id": "z1", "platform": if web { "zalo" } else { "zalopc" }, "name": "Zalo"},
            {"id": "m1", "platform": "messenger", "name": "Mes 1"}],
        "active": "z1", "theme": "system", "accent": "#0a7cff", "sidebarRight": false, "zoom": 1,
        "css": {"zalo": "", "messenger": ""}, "privacy": {"seen": false, "typing": false, "online": false},
        "dnd": false, "blurOnHide": false, "alwaysOnTop": false, "autoStart": false, "closeToTray": true,
        "hideKey": "CommandOrControl+Shift+H", "ringtone": null, "pin": null, "autoHide": false,
        "icons": {}, "customIcons": {}
    })
}

fn str_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

fn icon_rgba() -> (Vec<u8>, u32, u32) {
    let mut reader = png::Decoder::new(std::io::Cursor::new(include_bytes!("../ui/icon.png"))).read_info().expect("icon");
    let mut buf = vec![0; reader.output_buffer_size().expect("icon")];
    let info = reader.next_frame(&mut buf).expect("icon");
    buf.truncate(info.buffer_size());
    (buf, info.width, info.height)
}

fn serve(req: Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let (body, mime): (&'static [u8], &str) = match req.uri().path() {
        "/ui/index.html" => (include_bytes!("../ui/index.html"), "text/html"),
        "/ui/ui.css" => (include_bytes!("../ui/ui.css"), "text/css"),
        "/ui/ui.js" => (include_bytes!("../ui/ui.js"), "text/javascript"),
        "/icon.png" => (include_bytes!("../ui/icon.png"), "image/png"),
        _ => (b"", "text/plain"),
    };
    Response::builder().header("Content-Type", format!("{mime}; charset=utf-8")).body(Cow::Borrowed(body)).expect("response")
}

fn url_of(platform: &str) -> &'static str {
    if platform == "messenger" { "https://www.facebook.com/messages/" } else { "https://chat.zalo.me/" }
}

fn is_site(platform: &str, url: &str) -> bool {
    let Some(host) = url.strip_prefix("https://").and_then(|r| r.split(['/', '?']).next()) else { return false };
    let domains: &[&str] = if platform == "messenger" { &["facebook.com", "messenger.com"] } else { &["zalo.me", "zaloapp.com", "zalo.vn"] };
    host != "l.facebook.com" && host != "l.messenger.com" && domains.iter().any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

/// Biểu tượng chính thức do trang của dịch vụ khai báo
fn site_icon(page: &str) -> Option<String> {
    let html = ureq::get(page).header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)").call().ok()?.body_mut().read_to_string().ok()?;
    let links: Vec<&str> = html.split("<link").skip(1).map(|s| s.split('>').next().unwrap_or("")).collect();
    let tag = ["apple-touch-icon", "shortcut icon", "icon"].iter()
        .find_map(|rel| links.iter().find(|l| l.contains(&format!("rel=\"{rel}\""))))?;
    let href = tag.split("href=\"").nth(1)?.split('"').next()?.replace("&amp;", "&");
    let url = if href.starts_with("http") { href } else if href.starts_with("//") { format!("https:{href}") } else {
        format!("{}/{}", page.trim_end_matches('/'), href.trim_start_matches('/'))
    };
    fetch_image(&url)
}

fn fetch_image(url: &str) -> Option<String> {
    if !url.starts_with("https://") {
        return None;
    }
    let mut res = ureq::get(url).call().ok()?;
    let mime = res.headers().get("content-type")?.to_str().ok()?.to_string();
    if !mime.starts_with("image/") {
        return None;
    }
    let data = res.body_mut().with_config().limit(300_000).read_to_vec().ok()?;
    Some(format!("data:{mime};base64,{}", B64.encode(data)))
}

/// Chặn yêu cầu của Zalo Web ở tầng mạng của WebView2
fn block_zalo(web: &WebView, privacy: std::sync::Arc<std::sync::Mutex<[bool; 3]>>, proxy: EventLoopProxy<Ev>) -> windows_core::Result<()> {
    unsafe {
        let core = web.webview();
        let env = web.environment();
        core.AddWebResourceRequestedFilter(w!("*/api/*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
        let handler = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut uri = PWSTR::null();
            args.Request()?.Uri(&mut uri)?;
            let [seen, typing, online] = *privacy.lock().expect("privacy");
            if let Some(kind) = logic::zalo_block_kind(&take_pwstr(uri), seen, typing, online) {
                args.SetResponse(&env.CreateWebResourceResponse(None, 204, w!("No Content"), w!(""))?)?;
                let _ = proxy.send_event(Ev::Blocked(kind));
            }
            Ok(())
        }));
        let mut token = 0;
        core.add_WebResourceRequested(&handler, &mut token)?;
    }
    Ok(())
}

static PRIVACY: std::sync::OnceLock<std::sync::Arc<std::sync::Mutex<[bool; 3]>>> = std::sync::OnceLock::new();
fn privacy() -> std::sync::Arc<std::sync::Mutex<[bool; 3]>> {
    PRIVACY.get_or_init(Default::default).clone()
}

impl App {
    fn accounts(&self) -> Vec<Value> {
        self.cfg["accounts"].as_array().cloned().unwrap_or_default()
    }
    fn account(&self, id: &str) -> Option<Value> {
        self.accounts().into_iter().find(|a| a["id"] == id)
    }
    fn active(&self) -> String {
        str_of(&self.cfg, "active").to_string()
    }
    fn flag(&self, k: &str) -> bool {
        self.cfg[k].as_bool().unwrap_or(false)
    }
    fn save(&self) {
        let _ = std::fs::write(self.data.join("settings.json"), serde_json::to_vec_pretty(&self.cfg).unwrap_or_default());
    }

    fn view_config(&self, a: &Value) -> Value {
        let platform = str_of(a, "platform");
        json!({
            "platform": platform, "privacy": self.cfg["privacy"], "ringtone": !self.cfg["ringtone"].is_null(),
            "quiet": self.flag("dnd") || a["muted"].as_bool().unwrap_or(false),
            "css": self.cfg["css"][platform], "blur": self.blur
        })
    }

    fn add_view(&mut self, a: &Value) {
        let (id, platform) = (str_of(a, "id").to_string(), str_of(a, "platform").to_string());
        if platform == "zalopc" {
            self.status.insert(id, if ZaloPc::installed() { "loading" } else { "missing" });
            return;
        }
        let mut ctx = WebContext::new(Some(self.local.join("profiles").join(&id)));
        let init = format!(
            "if(window.top===window){{const module={{}};{}\n;module.exports({});}}\n{}\n{}",
            include_str!("../../src/page-hook.js"), self.view_config(a), include_str!("hook.js"), include_str!("keys.js")
        );
        let (p1, p2, p3, id1, id2, id3, site) = (self.proxy.clone(), self.proxy.clone(), self.proxy.clone(), id.clone(), id.clone(), id.clone(), platform.clone());
        let built = WebViewBuilder::new_with_web_context(&mut ctx)
            .with_visible(false)
            .with_initialization_script(init)
            .with_ipc_handler(move |r: Request<String>| { let _ = p1.send_event(Ev::Page(id1.clone(), r.into_body())); })
            .with_document_title_changed_handler(move |t| { let _ = p2.send_event(Ev::Title(id2.clone(), t)); })
            .with_on_page_load_handler(move |e, _| {
                if matches!(e, wry::PageLoadEvent::Finished) { let _ = p3.send_event(Ev::Loaded(id3.clone())); }
            })
            .with_permission_handler(|k| match k {
                PermissionKind::Camera | PermissionKind::Microphone | PermissionKind::Notifications | PermissionKind::ClipboardRead => PermissionResponse::Allow,
                _ => PermissionResponse::Default,
            })
            .with_new_window_req_handler(move |url, _| {
                if url == "about:blank" || is_site(&site, &url) { return NewWindowResponse::Allow; }
                if url.starts_with("https://") || url.starts_with("http://") || url.starts_with("mailto:") { let _ = open::that_detached(&url); }
                NewWindowResponse::Deny
            })
            .build_as_child(&self.window);
        let Ok(web) = built else {
            self.status.insert(id, "error");
            return;
        };
        if platform == "zalo" {
            let _ = block_zalo(&web, privacy(), self.proxy.clone());
        }
        // Chỉ tải trang sau khi đã gắn bộ lọc
        let _ = web.load_url(url_of(&platform));
        self.status.insert(id.clone(), "loading");
        self.views.insert(id, View { web, _ctx: ctx });
    }

    fn apply_view(&self, id: &str) {
        let (Some(v), Some(a)) = (self.views.get(id), self.account(id)) else { return };
        let _ = v.web.zoom(self.cfg["zoom"].as_f64().unwrap_or(1.0));
        let _ = v.web.evaluate_script(&format!("window.__zmUpdate&&window.__zmUpdate({})", self.view_config(&a)));
        let mute = self.flag("dnd") || a["muted"].as_bool().unwrap_or(false);
        unsafe {
            if let Ok(core) = v.web.webview().cast::<ICoreWebView2_8>() {
                let _ = core.SetIsMuted(mute);
            }
        }
    }

    /// Vùng khung chat, tính theo pixel thật
    fn chat_rect(&self) -> (i32, i32, i32, i32) {
        let size = self.window.inner_size();
        let bar = (self.bar * self.window.scale_factor()).round() as i32;
        let x = if self.flag("sidebarRight") { 0 } else { bar };
        (x, 0, (size.width as i32 - bar).max(1), size.height as i32)
    }

    /// Khung chat và giao diện không chồng lên nhau
    fn layout(&mut self) {
        let active = self.active();
        let chat = !self.locked && !self.overlay && self.status.get(&active) == Some(&"ready");
        let size = self.window.inner_size();
        let r = self.chat_rect();
        let bar = size.width as i32 - r.2;
        let ui_rect = if chat {
            (if self.flag("sidebarRight") { r.2 } else { 0 }, bar)
        } else {
            (0, size.width as i32)
        };
        let _ = self.ui.set_bounds(rect(ui_rect.0, 0, ui_rect.1.max(1), size.height as i32));
        for (id, v) in &self.views {
            let show = chat && *id == active;
            if show { let _ = v.web.set_bounds(rect(r.0, r.1, r.2, r.3)); }
            let _ = v.web.set_visible(show);
            let _ = v.web.set_memory_usage_level(if show { MemoryUsageLevel::Normal } else { MemoryUsageLevel::Low });
        }
        self.sync_zalo();
    }

    fn sync_zalo(&mut self) {
        let active = self.active();
        let Some(a) = self.accounts().into_iter().find(|a| a["platform"] == "zalopc") else {
            return self.zalo.release();
        };
        let id = str_of(&a, "id").to_string();
        if !ZaloPc::installed() {
            return;
        }
        let want = id == active && !self.locked && !self.overlay && self.window.is_visible() && !self.window.is_minimized();
        let rect = want.then(|| self.chat_rect());
        let host = self.window.hwnd() as isize;
        let was = self.status.get(&id) == Some(&"ready");
        self.zalo.sync(host, rect);
        let now = self.zalo.embedded();
        if was != now {
            self.status.insert(id, if now { "ready" } else { "loading" });
            self.push();
            self.layout();
        }
    }

    fn state(&self) -> Value {
        let mut s = self.cfg.clone();
        let mut icons = self.cfg["icons"].as_object().cloned().unwrap_or_default();
        let custom = self.cfg["customIcons"].as_object().cloned().unwrap_or_default();
        icons.extend(custom.clone());
        s["icons"] = Value::Object(icons);
        s["custom"] = json!(custom.keys().collect::<Vec<_>>());
        s["customIcons"] = Value::Null;
        s["pin"] = json!(!self.cfg["pin"].is_null());
        s["ringtone"] = json!(self.cfg["ringtone"].as_str().map(|p| p.rsplit(['\\', '/']).next().unwrap_or(p)));
        s["unread"] = json!(self.unread);
        s["blocked"] = json!({"seen": self.blocked.get("seen").unwrap_or(&0), "typing": self.blocked.get("typing").unwrap_or(&0), "online": self.blocked.get("online").unwrap_or(&0)});
        s["status"] = json!(self.status);
        s["update"] = self.update.clone();
        s["locked"] = json!(self.locked);
        s["version"] = json!(VERSION);
        s["hasZaloPc"] = json!(self.accounts().iter().any(|a| a["platform"] == "zalopc"));
        s
    }

    fn emit(&self, channel: &str, v: Value) {
        let _ = self.ui.evaluate_script(&format!("window.__zmEmit&&window.__zmEmit({},{v})", json!(channel)));
    }
    fn push(&self) {
        self.emit("state", self.state());
        let n: u64 = self.unread.values().sum();
        let _ = self.tray.set_tooltip(Some(if n > 0 { format!("ZaloMes ({n} chưa đọc)") } else { "ZaloMes".into() }));
    }

    fn select(&mut self, id: &str) {
        if self.account(id).is_none() {
            return;
        }
        self.cfg["active"] = json!(id);
        self.save();
        self.layout();
        self.push();
        if let (Some(v), false, false) = (self.views.get(id), self.locked, self.overlay) {
            let _ = v.web.focus();
        }
    }

    fn key(&mut self, k: &str) {
        let list = self.accounts();
        let active = self.active();
        let Some(i) = list.iter().position(|a| a["id"] == active.as_str()) else { return };
        let is_zalo = |a: &Value| str_of(a, "platform").starts_with("zalo");
        let next = match k {
            "l" => return self.lock(),
            "tab" => list.get((i + 1) % list.len()),
            "`" => list.iter().find(|a| is_zalo(a) != is_zalo(&list[i])),
            d => d.parse::<usize>().ok().and_then(|n| list.get(n.wrapping_sub(1))),
        };
        if let Some(id) = next.map(|a| str_of(a, "id").to_string()) {
            if !self.locked {
                self.select(&id);
            }
        }
    }

    fn lock(&mut self) {
        if !self.cfg["pin"].is_null() {
            self.locked = true;
            self.layout();
            self.push();
        }
    }

    fn hide(&mut self) {
        self.window.set_visible(false);
        self.lock();
        self.sync_zalo();
    }
    fn show(&mut self) {
        self.window.set_visible(true);
        self.window.set_minimized(false);
        self.window.set_focus();
        self.layout();
    }

    fn register_keys(&mut self) {
        let _ = self.hotkeys.unregister_all(&self.keys);
        self.keys.clear();
        // Ctrl+` đăng ký toàn cục để dùng được cả khi đang ở trong Zalo PC
        for s in [str_of(&self.cfg, "hideKey"), "Control+Backquote"] {
            if let Ok(k) = s.parse::<HotKey>() {
                let _ = self.hotkeys.register(k);
                self.keys.push(k);
            }
        }
    }

    fn apply(&mut self) {
        let theme = match str_of(&self.cfg, "theme") { "light" => Some(Theme::Light), "dark" => Some(Theme::Dark), _ => None };
        self.window.set_theme(theme);
        let web_theme = match theme { Some(Theme::Light) => wry::Theme::Light, Some(Theme::Dark) => wry::Theme::Dark, _ => wry::Theme::Auto };
        for web in self.views.values().map(|v| &v.web).chain([&self.ui]) {
            let _ = web.set_theme(web_theme);
        }
        self.window.set_always_on_top(self.flag("alwaysOnTop"));
        let p = &self.cfg["privacy"];
        *privacy().lock().expect("privacy") = [p["seen"] == true, p["typing"] == true, p["online"] == true];
        self.register_keys();
        set_autostart(self.flag("autoStart"));
        if !self.flag("autoHide") {
            (self.bar, self.bar_open, self.bar_anim) = (SIDEBAR, false, None);
        } else if !self.overlay && !self.bar_open {
            self.bar = PEEK;
        }
        let ids: Vec<String> = self.views.keys().cloned().collect();
        for id in ids {
            self.apply_view(&id);
        }
        self.layout();
    }

    fn set_bar(&mut self, open: bool) {
        self.bar_open = open;
        self.bar_anim = Some((Instant::now(), self.bar, if open { SIDEBAR } else { PEEK }));
        self.emit("bar", json!(open));
    }

    fn tick(&mut self) {
        if let Some((start, from, to)) = self.bar_anim {
            let t = (start.elapsed().as_secs_f64() / 0.24).min(1.0);
            self.bar = from + (to - from) * (1.0 - (1.0 - t).powi(3));
            if t >= 1.0 { self.bar_anim = None; }
            self.layout();
        }
        self.sync_zalo();
        if !self.flag("autoHide") || self.locked || !self.window.is_visible() || self.window.is_minimized() {
            return;
        }
        let Some((x, y)) = cursor_in(self.window.hwnd() as isize) else { return };
        let size = self.window.inner_size();
        let scale = self.window.scale_factor();
        let x = if self.flag("sidebarRight") { size.width as i32 - x } else { x };
        let x = x as f64 / scale;
        let inside = y >= 0 && y <= size.height as i32 && x >= 0.0;
        if !self.bar_open {
            if inside && x <= PEEK + 2.0 { self.set_bar(true); }
        } else if self.overlay || (inside && x <= SIDEBAR + 8.0) {
            self.left_at = None;
        } else if self.left_at.get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(350) {
            self.left_at = None;
            self.set_bar(false);
        }
    }

    fn check_update(&self, reply: Option<u64>) {
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let found = proxy.clone();
            let r = update::check(VERSION, |v| { let _ = found.send_event(Ev::UpdateFound(v.to_string())); }).map_err(|e| e.to_string());
            let _ = proxy.send_event(Ev::UpdateDone(r, reply));
        });
    }

    fn fetch_icons(&self) {
        let proxy = self.proxy.clone();
        let list = self.accounts();
        std::thread::spawn(move || {
            let mut cache: HashMap<&str, Option<String>> = HashMap::new();
            for a in list {
                let page = if a["platform"] == "messenger" { "https://www.messenger.com/" } else { "https://chat.zalo.me/" };
                if let Some(data) = cache.entry(page).or_insert_with(|| site_icon(page)).clone() {
                    let _ = proxy.send_event(Ev::Icon(str_of(&a, "id").into(), data));
                }
            }
        });
    }

    fn reply(&self, id: u64, v: Value) {
        let _ = self.ui.evaluate_script(&format!("window.__zmReply&&window.__zmReply({id},{v})"));
    }

    /// Lệnh từ thanh bên / cài đặt
    fn command(&mut self, id: u64, cmd: &str, arg: Value) {
        if self.locked && !["state", "unlock", "ringdata"].contains(&cmd) {
            return self.reply(id, Value::Null);
        }
        let mut out = Value::Null;
        match cmd {
            "state" => out = self.state(),
            "select" => self.select(arg.as_str().unwrap_or("")),
            "overlay" => { self.overlay = arg == true; self.layout(); }
            "set" => {
                for k in ["theme", "accent", "sidebarRight", "zoom", "css", "privacy", "dnd", "blurOnHide", "alwaysOnTop", "autoStart", "closeToTray", "hideKey", "autoHide"] {
                    if let Some(v) = arg.get(k) { self.cfg[k] = v.clone(); }
                }
                self.save(); self.apply(); self.push();
            }
            "add" => {
                let platform = str_of(&arg, "platform").to_string();
                let has_pc = self.accounts().iter().any(|a| a["platform"] == "zalopc");
                if ["zalo", "messenger"].contains(&platform.as_str()) || (platform == "zalopc" && !has_pc) {
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
                    let new_id = format!("{}{now}", &platform[..1]);
                    let name: String = match str_of(&arg, "name") { "" => platform.clone(), n => n.chars().take(30).collect() };
                    let a = json!({"id": new_id, "platform": platform, "name": name});
                    if let Some(list) = self.cfg["accounts"].as_array_mut() { list.push(a.clone()); }
                    self.add_view(&a); self.apply(); self.fetch_icons(); self.select(&new_id);
                }
            }
            "rename" | "mute" => {
                let target = if cmd == "mute" { arg.as_str().unwrap_or("") } else { str_of(&arg, "id") }.to_string();
                if let Some(a) = self.cfg["accounts"].as_array_mut().and_then(|l| l.iter_mut().find(|a| a["id"] == target.as_str())) {
                    if cmd == "mute" {
                        a["muted"] = json!(a["muted"] != true);
                    } else if !str_of(&arg, "name").is_empty() {
                        a["name"] = json!(str_of(&arg, "name").chars().take(30).collect::<String>());
                    }
                }
                self.save(); self.apply_view(&target); self.push();
            }
            "reorder" => {
                let list = self.accounts();
                let ids: Vec<&str> = arg.as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
                let next: Vec<Value> = ids.iter().filter_map(|i| list.iter().find(|a| a["id"] == *i).cloned()).collect();
                if ids.len() == list.len() && next.len() == list.len() && list.iter().all(|a| next.contains(a)) {
                    self.cfg["accounts"] = json!(next);
                    self.save(); self.push();
                }
            }
            "reload" => {
                let target = arg.as_str().unwrap_or("");
                if let (Some(v), Some(a)) = (self.views.get(target), self.account(target)) {
                    let _ = v.web.load_url(url_of(str_of(&a, "platform")));
                }
                self.sync_zalo();
            }
            "remove" => {
                let target = arg.as_str().unwrap_or("").to_string();
                let ok = self.accounts().len() > 1 && self.account(&target).is_some()
                    && rfd::MessageDialog::new().set_title("ZaloMes").set_description("Xoá tài khoản này khỏi app? Tài khoản web sẽ bị đăng xuất và xoá dữ liệu.")
                        .set_buttons(rfd::MessageButtons::YesNo).set_parent(&self.window).show() == rfd::MessageDialogResult::Yes;
                if ok {
                    let had_view = self.views.get(&target).map(|v| v.web.clear_all_browsing_data()).is_some();
                    self.views.remove(&target);
                    if let Some(list) = self.cfg["accounts"].as_array_mut() { list.retain(|a| a["id"] != target.as_str()); }
                    for k in ["icons", "customIcons"] { if let Some(m) = self.cfg[k].as_object_mut() { m.remove(&target); } }
                    self.unread.remove(&target); self.status.remove(&target);
                    if had_view { let _ = std::fs::remove_dir_all(self.local.join("profiles").join(&target)); }
                    if self.active() == target { self.cfg["active"] = self.accounts()[0]["id"].clone(); }
                    self.save(); self.layout(); self.push();
                }
            }
            "icon" => {
                let target = str_of(&arg, "id").to_string();
                if self.account(&target).is_some() {
                    if arg["clear"] == true {
                        if let Some(m) = self.cfg["customIcons"].as_object_mut() { m.remove(&target); }
                    } else if let Some(p) = rfd::FileDialog::new().add_filter("Ảnh", &["png", "jpg", "jpeg", "webp"]).set_parent(&self.window).pick_file() {
                        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("png").to_lowercase().replace("jpg", "jpeg");
                        if let Ok(d) = std::fs::read(&p) {
                            if d.len() <= 2_000_000 { self.cfg["customIcons"][&target] = json!(format!("data:image/{ext};base64,{}", B64.encode(d))); }
                        }
                    }
                    self.save(); self.push();
                }
            }
            "ringtone" => {
                if arg == true {
                    self.cfg["ringtone"] = Value::Null;
                } else if let Some(p) = rfd::FileDialog::new().add_filter("Âm thanh", &["mp3", "wav", "ogg", "m4a"]).set_parent(&self.window).pick_file() {
                    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("mp3").to_lowercase();
                    let dest = self.data.join(format!("ringtone.{ext}"));
                    if std::fs::copy(&p, &dest).is_ok() { self.cfg["ringtone"] = json!(dest.to_string_lossy()); }
                }
                self.save(); self.apply(); self.push();
            }
            "ringdata" => {
                if let Some(p) = self.cfg["ringtone"].as_str() {
                    let mime = match p.rsplit('.').next() { Some("mp3") => "mpeg", Some("m4a") => "mp4", Some("ogg") => "ogg", _ => "wav" };
                    if let Ok(d) = std::fs::read(p) { out = json!(format!("data:audio/{mime};base64,{}", B64.encode(d))); }
                }
            }
            "setpin" => {
                let pin = arg.as_str().unwrap_or("");
                let mut salt = [0u8; 16];
                if pin.is_empty() {
                    self.cfg["pin"] = Value::Null;
                } else if getrandom::fill(&mut salt).is_ok() {
                    let salt = hex(&salt);
                    self.cfg["pin"] = json!({"hash": pin_hash(pin, &salt), "salt": salt});
                }
                self.save(); self.push();
            }
            "lock" => self.lock(),
            "unlock" => {
                let p = &self.cfg["pin"];
                let ok = !p.is_null() && pin_hash(arg.as_str().unwrap_or(""), str_of(p, "salt")) == str_of(p, "hash");
                if ok { self.locked = false; self.layout(); self.push(); }
                out = json!(ok);
            }
            "update" => return self.check_update(Some(id)),
            "install" => {
                if self.update["ready"] == true {
                    let yes = rfd::MessageDialog::new().set_title("ZaloMes").set_description("Mở lại app để dùng bản mới?")
                        .set_buttons(rfd::MessageButtons::YesNo).set_parent(&self.window).show() == rfd::MessageDialogResult::Yes;
                    if yes {
                        self.zalo.release();
                        if let Ok(exe) = std::env::current_exe() { let _ = std::process::Command::new(exe).arg("--restart").spawn(); }
                        let _ = self.proxy.send_event(Ev::Quit);
                    }
                }
            }
            _ => {}
        }
        self.reply(id, out);
    }
}

fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect { position: PhysicalPosition::new(x, y).into(), size: PhysicalSize::new(w as u32, h as u32).into() }
}

fn cursor_in(hwnd: isize) -> Option<(i32, i32)> {
    use windows_sys::Win32::{Foundation::POINT, Graphics::Gdi::ScreenToClient, UI::WindowsAndMessaging::GetCursorPos};
    let mut p = POINT { x: 0, y: 0 };
    unsafe {
        if GetCursorPos(&mut p) == 0 || ScreenToClient(hwnd as _, &mut p) == 0 {
            return None;
        }
    }
    Some((p.x, p.y))
}

fn set_autostart(on: bool) {
    use std::os::windows::process::CommandExt;
    let Ok(exe) = std::env::current_exe() else { return };
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    let mut c = std::process::Command::new("reg");
    if on {
        c.args(["add", key, "/v", "ZaloMes", "/t", "REG_SZ", "/d", &format!("\"{}\"", exe.display()), "/f"]);
    } else {
        c.args(["delete", key, "/v", "ZaloMes", "/f"]);
    }
    let _ = c.creation_flags(0x0800_0000).spawn(); // không hiện cửa sổ lệnh
}

/// Chỉ cho một bản chạy: bản thứ hai gọi bản đầu lên rồi thoát
fn single_instance() -> bool {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow, ShowWindow, SW_SHOW};
    let name: Vec<u16> = "ZaloMesRustMutex\0".encode_utf16().collect();
    unsafe {
        CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return true;
        }
        let title: Vec<u16> = "ZaloMes\0".encode_utf16().collect();
        let w = FindWindowW(std::ptr::null(), title.as_ptr());
        if !w.is_null() {
            ShowWindow(w, SW_SHOW);
            SetForegroundWindow(w);
        }
    }
    false
}

pub fn run() {
    if std::env::args().any(|a| a == "--restart") {
        std::thread::sleep(Duration::from_secs(2));
    }
    if !single_instance() {
        return;
    }
    let data = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("ZaloMesRust");
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("ZaloMesRust");
    let _ = std::fs::create_dir_all(&data);
    let mut cfg = defaults();
    if let Some(saved) = std::fs::read(data.join("settings.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
        if let (Some(c), Some(s)) = (cfg.as_object_mut(), saved.as_object()) {
            c.extend(s.clone());
        }
    }

    let event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let (rgba, w, h) = icon_rgba();
    let window = WindowBuilder::new()
        .with_title("ZaloMes")
        .with_inner_size(LogicalSize::new(1200.0, 800.0))
        .with_min_inner_size(LogicalSize::new(700.0, 500.0))
        .with_window_icon(tao::window::Icon::from_rgba(rgba.clone(), w, h).ok().or_else(|| tao::window::Icon::from_resource(1, None).ok()))
        .build(&event_loop)
        .expect("window");

    let mut ui_ctx = WebContext::new(Some(local.join("profiles").join("ui")));
    let p = proxy.clone();
    let ui = WebViewBuilder::new_with_web_context(&mut ui_ctx)
        .with_custom_protocol("app".into(), |_, req| serve(req))
        .with_initialization_script(format!("{}\n{}", include_str!("bridge.js"), include_str!("keys.js")))
        .with_ipc_handler(move |r: Request<String>| { let _ = p.send_event(Ev::Ui(r.into_body())); })
        .with_navigation_handler(|u| u.starts_with("http://app.localhost/"))
        .with_permission_handler(|k| if matches!(k, PermissionKind::Notifications) { PermissionResponse::Allow } else { PermissionResponse::Default })
        .with_url("app://localhost/ui/index.html")
        .build_as_child(&window)
        .expect("không mở được WebView2 (cần Microsoft Edge WebView2 Runtime)");

    let p = proxy.clone();
    GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
        if e.state == HotKeyState::Pressed { let _ = p.send_event(Ev::Hotkey(e.id)); }
    }));
    let p = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |e| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e { let _ = p.send_event(Ev::Tray(false)); }
    }));
    let open_item = MenuItem::with_id("open", "Mở ZaloMes", true, None);
    let quit_item = MenuItem::with_id("quit", "Thoát", true, None);
    let menu = Menu::new();
    let _ = menu.append_items(&[&open_item, &quit_item]);
    let p = proxy.clone();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| { let _ = p.send_event(Ev::Tray(e.id.0 == "quit")); })));
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip("ZaloMes")
        .with_icon(tray_icon::Icon::from_rgba(rgba, w, h).expect("icon"))
        .build()
        .expect("tray");

    let locked = !cfg["pin"].is_null();
    let mut app = App {
        window, ui, views: HashMap::new(), zalo: ZaloPc::default(), proxy: proxy.clone(), cfg, data, local,
        unread: HashMap::new(), blocked: HashMap::new(), status: HashMap::new(), update: Value::Null,
        locked, overlay: false, blur: false, bar: SIDEBAR, bar_open: false, bar_anim: None, left_at: None,
        hotkeys: GlobalHotKeyManager::new().expect("hotkey"), keys: Vec::new(), tray,
    };
    let test_log = std::env::var_os("ZALOMES_LOG").map(PathBuf::from);
    let mut last_update = Instant::now();
    let mut last_log = Instant::now();

    event_loop.run(move |event, _, flow| {
        let _keep = &ui_ctx;
        let wait = if app.bar_anim.is_some() { 16 } else if app.flag("autoHide") { 80 } else { 500 };
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(wait));
        match event {
            Event::NewEvents(StartCause::Init) => {
                for a in app.accounts() { app.add_view(&a); }
                app.apply();
                app.fetch_icons();
                app.check_update(None);
            }
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                app.tick();
                if last_update.elapsed() > Duration::from_secs(30 * 60) { last_update = Instant::now(); app.check_update(None); }
                // Ghi trạng thái cho bài thử tự động
                if let Some(log) = &test_log {
                    if last_log.elapsed() > Duration::from_secs(2) {
                        last_log = Instant::now();
                        let _ = std::fs::write(log, json!({"status": app.status, "active": app.active(), "zaloEmbedded": app.zalo.embedded()}).to_string());
                    }
                }
            }
            Event::WindowEvent { event, .. } => match event {
                WindowEvent::Resized(_) => app.layout(),
                WindowEvent::Focused(f) => {
                    let blur = !f && app.flag("blurOnHide");
                    if blur != app.blur {
                        app.blur = blur;
                        let id = app.active();
                        app.apply_view(&id);
                    }
                }
                WindowEvent::CloseRequested => {
                    if app.flag("closeToTray") { app.hide(); } else { app.zalo.release(); *flow = ControlFlow::Exit; }
                }
                _ => {}
            },
            Event::UserEvent(ev) => match ev {
                Ev::Ui(msg) => {
                    let Ok(mut m) = serde_json::from_str::<Value>(&msg) else { return };
                    if m["t"] == "key" { return app.key(str_of(&m, "v")); }
                    let arg = m["arg"].take();
                    app.command(m["id"].as_u64().unwrap_or(0), str_of(&m, "cmd"), arg);
                }
                // Trang web chỉ được gửi 4 loại thông báo này
                Ev::Page(id, msg) => {
                    let Ok(m) = serde_json::from_str::<Value>(&msg) else { return };
                    match str_of(&m, "t") {
                        "blocked" => {
                            if let Some(k) = ["seen", "typing", "online"].into_iter().find(|k| m["v"] == *k) {
                                *app.blocked.entry(k).or_default() += 1;
                                app.push();
                            }
                        }
                        "ring" => app.emit("ring", json!(m["v"] == true && !app.flag("dnd"))),
                        "key" => app.key(str_of(&m, "v")),
                        "icon" => {
                            if app.account(&id).is_some_and(|a| a["platform"] == "zalo") && app.cfg["icons"][&id].is_null() {
                                let (url, proxy) = (str_of(&m, "v").to_string(), app.proxy.clone());
                                std::thread::spawn(move || { if let Some(d) = fetch_image(&url) { let _ = proxy.send_event(Ev::Icon(id, d)); } });
                            }
                        }
                        _ => {}
                    }
                }
                Ev::Title(id, t) => { app.unread.insert(id, logic::unread(&t)); app.push(); }
                Ev::Loaded(id) => {
                    if app.views.contains_key(&id) {
                        app.status.insert(id.clone(), "ready");
                        app.apply_view(&id);
                        app.layout();
                        app.push();
                    }
                }
                Ev::Blocked(k) => { *app.blocked.entry(k).or_default() += 1; app.push(); }
                Ev::Icon(id, data) => {
                    if app.account(&id).is_some() { app.cfg["icons"][&id] = json!(data); app.save(); app.push(); }
                }
                Ev::UpdateFound(v) => {
                    app.update = json!({"version": v, "percent": 0, "ready": false});
                    app.push();
                }
                Ev::UpdateDone(result, reply) => {
                    let text = match result {
                        Ok(Some(v)) => {
                            app.update = json!({"version": v, "percent": 100, "ready": true});
                            app.push();
                            let body = json!("Bấm nút ⬆ trên thanh bên để mở lại app.");
                            let title = json!(format!("ZaloMes {v} đã sẵn sàng"));
                            let _ = app.ui.evaluate_script(&format!("Notification.requestPermission().then(()=>new Notification({title},{{body:{body},icon:'/icon.png'}}))"));
                            "Đã tải bản mới, bấm nút ⬆ để dùng.".to_string()
                        }
                        Ok(None) => "Bạn đang dùng bản mới nhất.".to_string(),
                        Err(e) => { if app.update["ready"] != true { app.update = Value::Null; app.push(); } format!("Lỗi: {e}") }
                    };
                    if let Some(id) = reply { app.reply(id, json!(text)); }
                }
                Ev::Hotkey(id) => {
                    if app.keys.get(0).is_some_and(|k| k.id() == id) && app.keys.len() > 1 {
                        if app.window.is_visible() && app.window.is_focused() { app.hide(); } else { app.show(); }
                    } else if app.window.is_visible() {
                        app.key("`");
                    }
                }
                Ev::Tray(quit) => {
                    if quit { app.zalo.release(); *flow = ControlFlow::Exit; } else { app.show(); }
                }
                Ev::Quit => { app.zalo.release(); *flow = ControlFlow::Exit; }
            },
            _ => {}
        }
    });
}
