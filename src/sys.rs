//! Tích hợp với Windows: tiến trình, registry, khởi động cùng Windows, kiểm tra cập nhật.

pub mod autostart;
pub mod process;
pub mod registry;
pub mod update;

use windows_sys::Win32::System::SystemInformation::GetWindowsDirectoryW;

/// Chuỗi UTF-16 kết thúc bằng 0 cho API Win32.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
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
