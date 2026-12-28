//! Thử nghiệm: đưa cửa sổ Zalo PC (đang chạy) vào trong cửa sổ của app.
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

static mut CHILD: HWND = null_mut();

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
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

/// Tìm cửa sổ lớn nhất đang hiện của Zalo.exe
unsafe extern "system" fn find(hwnd: HWND, out: LPARAM) -> BOOL {
    let best = &mut *(out as *mut (HWND, i32));
    if IsWindowVisible(hwnd) != 0 && exe_of(hwnd).to_lowercase().ends_with("\\zalo.exe") {
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(hwnd, &mut r);
        let area = (r.right - r.left) * (r.bottom - r.top);
        if area > best.1 {
            *best = (hwnd, area);
        }
    }
    1
}

unsafe fn fit(host: HWND) {
    if !CHILD.is_null() {
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(host, &mut r);
        MoveWindow(CHILD, 0, 0, r.right, r.bottom, 1);
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_SIZE => fit(hwnd),
        WM_CLOSE => {
            // Trả cửa sổ lại cho Zalo trước khi thoát
            if !CHILD.is_null() {
                SetParent(CHILD, null_mut());
                SetWindowLongPtrW(CHILD, GWL_STYLE, (WS_OVERLAPPEDWINDOW | WS_VISIBLE) as isize);
            }
            DestroyWindow(hwnd);
        }
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    0
}

fn main() {
    let test = std::env::args().any(|a| a == "--test");
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = wide("ZaloHost");
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(proc);
        wc.hInstance = instance;
        wc.lpszClassName = class.as_ptr();
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        RegisterClassW(&wc);
        let title = wide("ZaloMes - thử nghiệm Zalo PC");
        let host = CreateWindowExW(0, class.as_ptr(), title.as_ptr(), WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_CLIPCHILDREN,
            20, 20, 960, 700, null_mut(), null_mut(), instance, null());

        let mut found: (HWND, i32) = (null_mut(), 0);
        EnumWindows(Some(find), &mut found as *mut _ as LPARAM);
        if found.0.is_null() {
            println!("RESULT: khong tim thay cua so Zalo (hay mo Zalo PC truoc)");
            std::process::exit(2);
        }
        CHILD = found.0;
        let style = GetWindowLongPtrW(CHILD, GWL_STYLE) as u32;
        let style = (style & !(WS_POPUP | WS_CAPTION | WS_THICKFRAME)) | WS_CHILD;
        SetWindowLongPtrW(CHILD, GWL_STYLE, style as isize);
        let previous = SetParent(CHILD, host);
        println!("SetParent previous={:?} error={}", previous, GetLastError());
        fit(host);
        ShowWindow(CHILD, SW_SHOW);

        let start = Instant::now();
        let mut msg: MSG = std::mem::zeroed();
        loop {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    return;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if test && start.elapsed() > Duration::from_secs(20) {
                let mut r: RECT = std::mem::zeroed();
                GetClientRect(CHILD, &mut r);
                println!("RESULT: alive={} embedded={} visible={} hung={} size={}x{}",
                    IsWindow(CHILD), GetParent(CHILD) == host, IsWindowVisible(CHILD), IsHungAppWindow(CHILD), r.right, r.bottom);
                return;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    }
}
