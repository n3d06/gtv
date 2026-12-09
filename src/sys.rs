pub mod autostart;
pub mod process;
pub mod registry;
pub mod update;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::SystemInformation::GetWindowsDirectoryW;
use windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn class_of(h: HWND) -> String {
    let mut buf = [0u16; 32];
    let n = unsafe { GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32) } as usize;
    String::from_utf16_lossy(&buf[..n])
}

pub fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// `file` trong thư mục Windows, hỏi từ hệ thống chứ không qua biến môi trường.
pub fn windows_dir(file: &str) -> String {
    let mut buf = [0u16; 260];
    let n = unsafe { GetWindowsDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    String::from_utf16_lossy(&buf[..n.min(buf.len())]) + "\\" + file
}
