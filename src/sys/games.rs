//! Danh sách game mà Windows (Game Bar) đã nhận ra trên máy này.

use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::Mutex;

use windows_sys::Win32::Foundation::{ERROR_SUCCESS, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows_sys::core::{PCWSTR, w};

use crate::sys::file_name;

const STORE: PCWSTR = w!("System\\GameConfigStore\\Children");

struct Store {
    key: HKEY,
    changed: HANDLE,
    paths: Vec<String>,
}

unsafe impl Send for Store {}

static OPENED: Mutex<Option<Store>> = Mutex::new(None);

fn path_in(key: HKEY, child: PCWSTR) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut bytes = size_of_val(&buf) as u32;
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ;
    let out = buf.as_mut_ptr().cast();
    let r = unsafe { RegGetValueW(key, child, w!("MatchedExeFullPath"), flags, null_mut(), out, &mut bytes) };
    if r != ERROR_SUCCESS {
        return None;
    }
    let text = String::from_utf16_lossy(&buf[..bytes as usize / 2]);
    let path = text.trim_end_matches('\0');
    (!path.is_empty()).then(|| path.to_owned())
}

fn read(key: HKEY) -> Vec<String> {
    let mut paths = Vec::new();
    for i in 0.. {
        let mut name = [0u16; 256];
        let mut len = name.len() as u32;
        let (none, class) = (null(), null_mut());
        let r = unsafe { RegEnumKeyExW(key, i, name.as_mut_ptr(), &mut len, none, class, null_mut(), null_mut()) };
        if r != ERROR_SUCCESS {
            break;
        }
        paths.extend(path_in(key, name.as_ptr()));
    }
    paths
}

impl Store {
    fn open() -> Option<Self> {
        let mut key = null_mut();
        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, STORE, 0, KEY_READ, &mut key) != ERROR_SUCCESS {
                return None;
            }
            let mut s = Self { key, changed: CreateEventW(null(), 0, 0, null()), paths: Vec::new() };
            s.load();
            Some(s)
        }
    }

    fn load(&mut self) {
        let what = REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_THREAD_AGNOSTIC;
        // Đăng ký trước khi đọc để không sót thay đổi xảy ra giữa chừng.
        unsafe { RegNotifyChangeKeyValue(self.key, 1, what, self.changed, 1) };
        self.paths = read(self.key);
    }
}

fn with_paths<T: Default>(use_paths: impl FnOnce(&[String]) -> T) -> T {
    let mut opened = OPENED.lock().unwrap();
    if opened.is_none() {
        *opened = Store::open();
    }
    let Some(s) = opened.as_mut() else { return T::default() };
    if unsafe { WaitForSingleObject(s.changed, 0) } == WAIT_OBJECT_0 {
        s.load();
    }
    use_paths(&s.paths)
}

pub fn has(exe_path: &str) -> bool {
    let path = exe_path.to_lowercase();
    with_paths(|all| all.iter().any(|p| p.to_lowercase() == path))
}

/// Thư mục và tên file của các game còn trên máy.
pub fn list() -> Vec<(String, String)> {
    let mut paths = with_paths(<[String]>::to_vec);
    paths.retain(|p| Path::new(p).is_file());
    paths.sort_by_key(|p| (file_name(p).to_lowercase(), p.to_lowercase()));
    paths.dedup_by_key(|p| p.to_lowercase());
    paths.iter().filter_map(|p| p.rsplit_once('\\')).map(|(d, f)| (d.to_owned(), f.to_owned())).collect()
}
