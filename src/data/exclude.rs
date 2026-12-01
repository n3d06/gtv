//! App loại trừ: %APPDATA%\gotiengviet\exclude.txt, mỗi dòng một tên exe.
//! Luồng giao diện đọc/ghi file; luồng hook chỉ tra danh sách trong bộ nhớ.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, RwLock};

use crate::data::list_file::{self, ListFile};

const HEADER: &str = "# Danh sách app không gõ tiếng Việt: mỗi dòng một tên file exe, ví dụ code.exe\r\n\
                      # Dòng bắt đầu bằng # là chú thích. Lưu file là bộ gõ tự cập nhật.\r\n";

static APPS: RwLock<Vec<String>> = RwLock::new(Vec::new());
static VERSION: AtomicU32 = AtomicU32::new(0);
static FILE: Mutex<Option<ListFile>> = Mutex::new(None);

fn load(f: &ListFile) {
    *APPS.write().unwrap() = list_file::lines(&f.read()).map(str::to_owned).collect();
    VERSION.fetch_add(1, Relaxed);
}

pub fn init() {
    let f = ListFile::new("exclude.txt");
    load(&f);
    *FILE.lock().unwrap() = Some(f);
}

/// `true` nếu file đã đổi và vừa nạp lại.
pub fn reload_if_changed() -> bool {
    let mut file = FILE.lock().unwrap();
    let Some(f) = file.as_mut() else { return false };
    if !f.changed() {
        return false;
    }
    load(f);
    true
}

/// Đổi mỗi lần nạp lại, để engine xét lại cửa sổ đang gõ.
pub fn version() -> u32 {
    VERSION.load(Relaxed)
}

pub fn names() -> Vec<String> {
    APPS.read().unwrap().clone()
}

pub fn count() -> usize {
    APPS.read().unwrap().len()
}

pub fn has(exe: &str) -> bool {
    let exe = exe.to_lowercase();
    APPS.read().unwrap().iter().any(|a| a.to_lowercase() == exe)
}

/// Ghi file rồi nạp lại.
pub fn save(names: &[String]) -> bool {
    let body: String = names.iter().map(|n| format!("{n}\r\n")).collect();
    let mut file = FILE.lock().unwrap();
    let Some(f) = file.as_mut() else { return false };
    let ok = f.write(HEADER, &body);
    load(f);
    ok
}
