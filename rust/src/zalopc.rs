//! Đưa cửa sổ Zalo PC thật vào trong cửa sổ app. Chỉ di chuyển cửa sổ, không can thiệp bên trong Zalo.
use std::ptr::null_mut;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Default)]
pub struct ZaloPc {
    child: isize,
    style: isize,
    launched: Option<Instant>,
    shown: Option<(i32, i32, i32, i32)>,
}

fn exe_path() -> Option<std::path::PathBuf> {
    let p = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Programs/Zalo/Zalo.exe");
    p.exists().then_some(p)
}

unsafe fn exe_of(hwnd: HWND) -> String {
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if process.is_null() {
        return String::new();
    }
    let mut buf = [0u16; 520];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len);
    CloseHandle(process);
    if ok == 0 { String::new() } else { String::from_utf16_lossy(&buf[..len as usize]) }
}

/// Cửa sổ Zalo đang hiện và đủ lớn (bỏ qua thông báo nhỏ)
unsafe extern "system" fn find(hwnd: HWND, out: LPARAM) -> BOOL {
    let best = &mut *(out as *mut (isize, i32));
    if IsWindowVisible(hwnd) != 0 && exe_of(hwnd).to_lowercase().ends_with("\\zalo.exe") {
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(hwnd, &mut r);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w >= 400 && h >= 400 && w * h > best.1 {
            *best = (hwnd as isize, w * h);
        }
    }
    1
}

impl ZaloPc {
    pub fn installed() -> bool {
        exe_path().is_some()
    }

    pub fn embedded(&self) -> bool {
        self.child != 0 && unsafe { IsWindow(self.child as HWND) != 0 }
    }

    /// Mở Zalo (nó tự đưa cửa sổ đang chạy ngầm lên), tối đa 10 giây một lần
    fn launch(&mut self) {
        if self.launched.is_some_and(|t| t.elapsed() < Duration::from_secs(10)) {
            return;
        }
        if let Some(p) = exe_path() {
            self.launched = Some(Instant::now());
            let _ = std::process::Command::new(p).spawn();
        }
    }

    /// Gọi định kỳ. `rect` = vùng hiển thị (None = ẩn)
    pub fn sync(&mut self, host: isize, rect: Option<(i32, i32, i32, i32)>) {
        unsafe {
            if !self.embedded() {
                self.child = 0;
                self.shown = None;
                if rect.is_none() {
                    return;
                }
                let mut best: (isize, i32) = (0, 0);
                EnumWindows(Some(find), &mut best as *mut _ as LPARAM);
                if best.0 == 0 {
                    self.launch();
                    return;
                }
                self.child = best.0;
                let child = self.child as HWND;
                self.style = GetWindowLongPtrW(child, GWL_STYLE);
                let style = (self.style as u32 & !(WS_POPUP | WS_CAPTION | WS_THICKFRAME | WS_MINIMIZE | WS_MAXIMIZE)) | WS_CHILD;
                SetWindowLongPtrW(child, GWL_STYLE, style as isize);
                SetParent(child, host as HWND);
            }
            let child = self.child as HWND;
            match rect {
                Some(r) => {
                    // Zalo có thể tự ẩn cửa sổ (nút đóng): hiện lại
                    if self.shown != Some(r) || IsWindowVisible(child) == 0 {
                        MoveWindow(child, r.0, r.1, r.2, r.3, 1);
                        ShowWindow(child, SW_SHOW);
                        self.shown = Some(r);
                    }
                }
                None => {
                    if self.shown.take().is_some() {
                        ShowWindow(child, SW_HIDE);
                    }
                }
            }
        }
    }

    /// Trả cửa sổ lại cho Zalo trước khi thoát
    pub fn release(&mut self) {
        if self.embedded() {
            unsafe {
                let child = self.child as HWND;
                SetParent(child, null_mut());
                SetWindowLongPtrW(child, GWL_STYLE, self.style);
                ShowWindow(child, SW_SHOW);
            }
        }
        self.child = 0;
    }
}
