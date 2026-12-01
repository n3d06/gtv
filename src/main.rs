//! gotiengviet.exe: bộ gõ tiếng Việt Telex/VNI.
//!
//!   gotiengviet.exe              chạy ngầm, icon dưới khay, Ctrl+Shift bật/tắt
//!   gotiengviet.exe --log        in mọi sự kiện phím ra console, Ctrl+C để thoát
//!   gotiengviet.exe --selftest   tự mở cửa sổ thử, giả lập gõ nhanh, kiểm tra kết quả

#![windows_subsystem = "windows"]

mod data;
mod input;
mod log;
mod selftest;
mod sys;
mod ui;

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::thread;
use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentThreadId};
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, MSG, PostThreadMessageW, TranslateMessage, WM_QUIT,
};
use windows_sys::core::{BOOL, w};

use crate::data::{exclude, macros};
use crate::input::{emit, hook};
use crate::log::log;
use crate::sys::autostart;
use crate::ui::tray;

static MAIN_THREAD: AtomicU32 = AtomicU32::new(0);

extern "system" fn on_ctrl(_: u32) -> BOOL {
    unsafe { PostThreadMessageW(MAIN_THREAD.load(Relaxed), WM_QUIT, 0, 0) };
    1
}

/// Hai bản cùng chạy sẽ thay chữ hai lần. Chờ tối đa 3 giây vì khi chuyển quyền, bản mới
/// khởi động lúc bản cũ đang thoát. `open_panel`: bản đang chạy nhận mở bảng điều khiển
/// thì bản này thoát luôn.
fn single_instance(open_panel: bool) -> bool {
    for _ in 0..30 {
        let m = unsafe { CreateMutexW(std::ptr::null(), 0, w!("Local\\gotiengviet")) };
        if !m.is_null() && unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
            return true; // giữ handle tới khi thoát
        }
        if !m.is_null() {
            unsafe { CloseHandle(m) };
        }
        if open_panel && tray::show_running() {
            std::process::exit(0);
        }
        thread::sleep(Duration::from_millis(100));
    }
    false
}

/// Không tạo được icon khay: vẫn gõ được, thoát bằng Ctrl+C.
fn run_messages() {
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    let test = has("--selftest");
    let logging = test || has("--log");

    MAIN_THREAD.store(unsafe { GetCurrentThreadId() }, Relaxed);
    log::init(logging);
    unsafe { SetConsoleCtrlHandler(Some(on_ctrl), 1) };

    if !single_instance(!logging && !has(autostart::AUTOSTART_ARG)) {
        log!("gotiengviet đang chạy rồi (xem icon dưới khay).");
        std::process::exit(4);
    }
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };

    exclude::init();
    macros::init();
    log::start_keys();
    if !emit::start() || !hook::start() {
        log!("Không khởi động được hook (lỗi {})", unsafe { GetLastError() });
        std::process::exit(3);
    }

    let code = if test {
        selftest::run()
    } else {
        log!("Đang chạy. Thoát bằng menu icon khay hoặc Ctrl+C.");
        if !tray::run() {
            run_messages();
        }
        0
    };
    std::process::exit(code);
}
