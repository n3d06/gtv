//! Tích hợp với Windows: tiến trình, registry, khởi động cùng Windows, kiểm tra cập nhật.

pub mod autostart;
pub mod process;
pub mod registry;
pub mod update;

/// Chuỗi UTF-16 kết thúc bằng 0 cho API Win32.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}
