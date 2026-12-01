//! Kiểm tra cập nhật: hỏi GitHub bản phát hành mới nhất (tính cả bản beta) trên luồng
//! riêng, so với phiên bản đang chạy rồi báo về cửa sổ. Không tự tải bản cài: có bản mới
//! thì mở trang phát hành để người dùng tải.

use std::cmp::Ordering;
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::thread;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL, WM_APP};
use windows_sys::core::w;

use crate::sys::wide;

pub const WM_GTV_UPDATE: u32 = WM_APP + 3;

/// build.bat đặt GTV_VERSION (CI lấy từ tag); build tay là 0.0.0-dev.
pub const VERSION: &str = match option_env!("GTV_VERSION") {
    Some(v) => v,
    None => "0.0.0-dev",
};

#[derive(Clone, Copy, PartialEq)]
pub enum State {
    Idle,
    Checking,
    Latest,
    Newer,
    Error,
}

static STATE: AtomicU8 = AtomicU8::new(State::Idle as u8);
static LATEST: Mutex<String> = Mutex::new(String::new());

pub fn state() -> State {
    [State::Idle, State::Checking, State::Latest, State::Newer, State::Error][STATE.load(Relaxed) as usize]
}

pub fn latest() -> String {
    LATEST.lock().unwrap().clone()
}

/// "1.2.3-beta.4" (bỏ chữ v đầu) thành số và hậu tố.
fn parse(s: &str) -> ([u64; 3], &str) {
    let s = s.strip_prefix(['v', 'V']).unwrap_or(s);
    let (core, suffix) = s.split_once('-').unwrap_or((s, ""));
    let mut v = [0; 3];
    for (x, part) in v.iter_mut().zip(core.split('.')) {
        *x = part.parse().unwrap_or(0);
    }
    (v, suffix)
}

/// Như semver: không hậu tố là bản chính thức, mới hơn mọi bản beta; còn lại so từng đoạn,
/// đoạn số so theo giá trị (beta.10 mới hơn beta.9).
fn cmp_suffix(a: &str, b: &str) -> Ordering {
    if a.is_empty() || b.is_empty() {
        return a.is_empty().cmp(&b.is_empty());
    }
    let (mut x, mut y) = (a.split('.'), b.split('.'));
    loop {
        match (x.next(), y.next()) {
            (Some(p), Some(q)) => {
                let o = match (p.parse::<u64>(), q.parse::<u64>()) {
                    (Ok(m), Ok(n)) => m.cmp(&n),
                    _ => p.cmp(q),
                };
                if o != Ordering::Equal {
                    return o;
                }
            }
            (p, q) => return p.is_some().cmp(&q.is_some()),
        }
    }
}

/// `true` nếu `a` mới hơn `b`.
pub fn newer(a: &str, b: &str) -> bool {
    let (x, sa) = parse(a);
    let (y, sb) = parse(b);
    x.cmp(&y).then_with(|| cmp_suffix(sa, sb)) == Ordering::Greater
}

pub fn is_dev() -> bool {
    parse(VERSION).0 == [0; 3]
}

pub fn open_page() {
    let url = w!("https://github.com/n3d06/gtv/releases");
    unsafe { ShellExecuteW(null_mut(), w!("open"), url, null(), null(), SW_SHOWNORMAL) };
}

/// Giá trị chuỗi của "tag_name" trong JSON trả về, bỏ chữ v đầu.
fn find_tag(body: &str) -> Option<String> {
    let rest = &body[body.find("\"tag_name\"")? + 10..];
    let rest = rest.trim_start_matches([' ', ':']).strip_prefix('"')?;
    let rest = rest.strip_prefix(['v', 'V']).unwrap_or(rest);
    let tag = &rest[..rest.find('"')?];
    (!tag.is_empty()).then(|| tag.to_owned())
}

struct Handle(*mut core::ffi::c_void);

impl Handle {
    fn new(h: *mut core::ffi::c_void) -> Option<Self> {
        (!h.is_null()).then_some(Self(h))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn fetch() -> Option<String> {
    let agent = wide(&format!("gotiengviet/{VERSION}"));
    // /latest bỏ qua bản beta.
    let path = w!("/repos/n3d06/gtv/releases?per_page=1");
    unsafe {
        let s = Handle::new(WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0))?;
        let c = Handle::new(WinHttpConnect(s.0, w!("api.github.com"), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let r = Handle::new(WinHttpOpenRequest(c.0, w!("GET"), path, null(), null(), null(), WINHTTP_FLAG_SECURE))?;
        WinHttpSetTimeouts(r.0, 5000, 5000, 10000, 10000);
        let headers = w!("Accept: application/vnd.github+json\r\n");
        let mut status = 0u32;
        let mut size = 4u32;
        let ok = WinHttpSendRequest(r.0, headers, u32::MAX, null(), 0, 0, 0) != 0
            && WinHttpReceiveResponse(r.0, null_mut()) != 0
            && WinHttpQueryHeaders(
                r.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&raw mut status).cast(),
                &mut size,
                null_mut(),
            ) != 0
            && status == 200;
        if !ok {
            return None;
        }
        let mut body = Vec::new();
        let mut buf = [0u8; 8192];
        let mut got = 0u32;
        while body.len() < 65536
            && WinHttpReadData(r.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut got) != 0
            && got > 0
        {
            body.extend_from_slice(&buf[..got as usize]);
        }
        Some(String::from_utf8_lossy(&body).into_owned())
    }
}

/// Kiểm tra trên luồng riêng, xong thì gửi `WM_GTV_UPDATE` tới `notify`.
pub fn check(notify: HWND) {
    if STATE.swap(State::Checking as u8, Relaxed) == State::Checking as u8 {
        return;
    }
    let notify = notify as usize;
    thread::spawn(move || {
        let st = match fetch().as_deref().and_then(find_tag) {
            Some(tag) => {
                let st = if newer(&tag, VERSION) { State::Newer } else { State::Latest };
                *LATEST.lock().unwrap() = tag;
                st
            }
            None => State::Error,
        };
        STATE.store(st as u8, Relaxed);
        unsafe { PostMessageW(notify as HWND, WM_GTV_UPDATE, 0, 0) };
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        let yes = [
            ("0.2.0", "0.1.0"),
            ("0.10.0", "0.9.9"),
            ("1.0", "0.9.9"),
            ("v0.2.0", "0.1.0"),
            ("0.0.1", "0.0.0-dev"),
            ("v0.1.0-beta.2", "0.1.0-beta.1"),
            ("0.1.0-beta.10", "0.1.0-beta.9"),
            ("0.1.0", "0.1.0-beta.2"),
            ("0.2.0-beta.1", "0.1.0"),
        ];
        let no = [("0.2.0", "v0.2.0"), ("0.1.0", "0.1.1"), ("0.1.0-beta.2", "0.1.0"), ("0.1.0-beta.2", "0.1.0-beta.2")];
        for (a, b) in yes {
            assert!(newer(a, b), "{a} mới hơn {b}");
        }
        for (a, b) in no {
            assert!(!newer(a, b), "{a} không mới hơn {b}");
        }
    }

    #[test]
    fn tag() {
        assert_eq!(
            find_tag(r#"[{"url":"x","tag_name": "v0.1.0-beta.6","name":"y"}]"#).as_deref(),
            Some("0.1.0-beta.6")
        );
        assert_eq!(find_tag("[]"), None);
    }
}
