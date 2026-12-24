use std::cmp::Ordering;
use std::io::Read;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering::Relaxed};
use std::{env, fs, thread};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL, WM_APP};
use windows_sys::core::{PCWSTR, w};

use crate::sys::{autostart, process, wide};

pub const WM_GTV_UPDATE: u32 = WM_APP + 3;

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
    Downloading,
    Installing,
    Failed,
}

static STATE: AtomicU8 = AtomicU8::new(State::Idle as u8);
static LATEST: Mutex<String> = Mutex::new(String::new());
static DIGEST: Mutex<String> = Mutex::new(String::new());
static PERCENT: AtomicU32 = AtomicU32::new(0);

const MAX_SETUP: usize = 64 << 20;

pub fn state() -> State {
    use State::*;
    [Idle, Checking, Latest, Newer, Error, Downloading, Installing, Failed][STATE.load(Relaxed) as usize]
}

pub fn busy() -> bool {
    matches!(state(), State::Checking | State::Downloading | State::Installing)
}

pub fn percent() -> u32 {
    PERCENT.load(Relaxed)
}

/// Chỉ bản cài mới tự cập nhật được; bản chạy lẻ thì mở trang tải.
pub fn can_install() -> bool {
    env::current_exe().is_ok_and(|p| p.with_file_name("unins000.exe").exists()) && !DIGEST.lock().unwrap().is_empty()
}

pub fn latest() -> String {
    LATEST.lock().unwrap().clone()
}

fn parse(s: &str) -> ([u64; 3], &str) {
    let s = s.strip_prefix(['v', 'V']).unwrap_or(s);
    let (core, suffix) = s.split_once('-').unwrap_or((s, ""));
    let mut v = [0; 3];
    for (x, part) in v.iter_mut().zip(core.split('.')) {
        *x = part.parse().unwrap_or(0);
    }
    (v, suffix)
}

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

pub fn newer(a: &str, b: &str) -> bool {
    let (x, sa) = parse(a);
    let (y, sb) = parse(b);
    x.cmp(&y).then_with(|| cmp_suffix(sa, sb)) == Ordering::Greater
}

pub fn is_dev() -> bool {
    parse(VERSION).0 == [0; 3]
}

pub fn open_page() {
    open(w!("https://github.com/n3d06/gtv/releases"));
}

pub fn open_home() {
    open(w!("https://github.com/n3d06/gtv"));
}

fn open(url: PCWSTR) {
    unsafe { ShellExecuteW(null_mut(), w!("open"), url, null(), null(), SW_SHOWNORMAL) };
}

fn find_tag(body: &str) -> Option<String> {
    let rest = &body[body.find("\"tag_name\"")? + 10..];
    let rest = rest.trim_start_matches([' ', ':']).strip_prefix('"')?;
    let rest = rest.strip_prefix(['v', 'V']).unwrap_or(rest);
    let tag = &rest[..rest.find('"')?];
    (!tag.is_empty()).then(|| tag.to_owned())
}

fn setup_name(version: &str) -> String {
    format!("gotiengviet-{version}-setup.exe")
}

fn find_digest(body: &str, version: &str) -> Option<String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '.' || c == '-';
    if !version.chars().all(plain) {
        return None;
    }
    let asset = body.split_once(&format!("\"{}\"", setup_name(version)))?.1;
    let asset = &asset[..asset.find("\"browser_download_url\"")?];
    let hex = asset.split_once("\"sha256:")?.1.get(..64)?;
    hex.chars().all(|c| c.is_ascii_hexdigit()).then(|| hex.to_ascii_lowercase())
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

/// `chunk` nhận từng phần và tổng số byte (0 là không rõ), trả về false thì dừng.
fn get(host: PCWSTR, path: &str, headers: PCWSTR, mut chunk: impl FnMut(&[u8], usize) -> bool) -> Option<()> {
    let agent = wide(&format!("gotiengviet/{VERSION}"));
    let path = wide(path);
    unsafe {
        let s = Handle::new(WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0))?;
        let c = Handle::new(WinHttpConnect(s.0, host, INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let r = WinHttpOpenRequest(c.0, w!("GET"), path.as_ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE);
        let r = Handle::new(r)?;
        WinHttpSetTimeouts(r.0, 5000, 5000, 10000, 10000);
        if WinHttpSendRequest(r.0, headers, u32::MAX, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(r.0, null_mut()) == 0
        {
            return None;
        }
        let number = |what: u32| {
            let (mut v, mut size) = (0u32, 4u32);
            let what = what | WINHTTP_QUERY_FLAG_NUMBER;
            let ok = WinHttpQueryHeaders(r.0, what, null(), (&raw mut v).cast(), &mut size, null_mut());
            if ok != 0 { v } else { 0 }
        };
        if number(WINHTTP_QUERY_STATUS_CODE) != 200 {
            return None;
        }
        let total = number(WINHTTP_QUERY_CONTENT_LENGTH) as usize;
        let mut buf = vec![0u8; 32768];
        loop {
            let mut got = 0u32;
            if WinHttpReadData(r.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut got) == 0 {
                return None;
            }
            if got == 0 || !chunk(&buf[..got as usize], total) {
                return Some(());
            }
        }
    }
}

fn fetch() -> Option<String> {
    let mut body = Vec::new();
    let headers = w!("Accept: application/vnd.github+json\r\n");
    get(w!("api.github.com"), "/repos/n3d06/gtv/releases?per_page=1", headers, |b, _| {
        body.extend_from_slice(b);
        body.len() < 65536
    })?;
    Some(String::from_utf8_lossy(&body).into_owned())
}

fn sha256(data: &[u8]) -> Option<String> {
    let mut h = [0u8; 32];
    let ok = unsafe {
        BCryptHash(BCRYPT_SHA256_ALG_HANDLE, null(), 0, data.as_ptr(), data.len() as u32, h.as_mut_ptr(), 32)
    };
    (ok == 0).then(|| h.iter().map(|b| format!("{b:02x}")).collect())
}

fn post(notify: usize) {
    unsafe { PostMessageW(notify as HWND, WM_GTV_UPDATE, 0, 0) };
}

/// Đang chạy quyền admin thì không để bộ cài ở %TEMP%, nơi quyền thường ghi được.
fn setup_dir() -> PathBuf {
    let safe = if process::is_elevated() { autostart::protected_exe() } else { None };
    let base = safe.and_then(|exe| Some(Path::new(&exe).parent()?.to_owned()));
    base.unwrap_or_else(env::temp_dir).join("gotiengviet-update")
}

fn download(version: &str, notify: usize) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    let path = format!("/n3d06/gtv/releases/download/v{version}/{}", setup_name(version));
    get(w!("github.com"), &path, null(), |b, total| {
        data.extend_from_slice(b);
        let percent = (data.len() * 100).checked_div(total).unwrap_or(0).min(100) as u32;
        if PERCENT.swap(percent, Relaxed) != percent {
            post(notify);
        }
        data.len() <= MAX_SETUP
    })?;
    Some(data)
}

fn run_setup(version: &str, digest: &str, notify: usize) -> Option<()> {
    let data = download(version, notify)?;
    let dir = setup_dir();
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir(&dir).ok()?;
    let path = dir.join(setup_name(version));
    fs::write(&path, data).ok()?;
    // Giữ file mở, không cho ai ghi, từ lúc kiểm tra tới khi cài xong.
    let mut file = fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(&path).ok()?;
    let mut data = Vec::new();
    file.read_to_end(&mut data).ok()?;
    if sha256(&data)? != digest {
        return None;
    }
    STATE.store(State::Installing as u8, Relaxed);
    post(notify);
    // Bộ cài tự tắt app này rồi mở bản mới; chạy tới dòng sau nghĩa là chưa cài.
    Command::new(&path).args(["/SILENT", "/SP-", "/NORESTART"]).status().ok()?;
    Some(())
}

pub fn install(notify: HWND) {
    if state() != State::Newer {
        return;
    }
    PERCENT.store(0, Relaxed);
    STATE.store(State::Downloading as u8, Relaxed);
    let notify = notify as usize;
    thread::spawn(move || {
        let digest = DIGEST.lock().unwrap().clone();
        let st = if run_setup(&latest(), &digest, notify).is_some() { State::Newer } else { State::Failed };
        clean();
        STATE.store(st as u8, Relaxed);
        post(notify);
    });
}

pub fn clean() {
    let _ = fs::remove_dir_all(setup_dir());
}

pub fn check(notify: HWND) {
    if busy() {
        return;
    }
    STATE.store(State::Checking as u8, Relaxed);
    let notify = notify as usize;
    thread::spawn(move || {
        let body = fetch().unwrap_or_default();
        let st = match find_tag(&body) {
            Some(tag) => {
                let st = if newer(&tag, VERSION) { State::Newer } else { State::Latest };
                *DIGEST.lock().unwrap() = find_digest(&body, &tag).unwrap_or_default();
                *LATEST.lock().unwrap() = tag;
                st
            }
            None => State::Error,
        };
        STATE.store(st as u8, Relaxed);
        post(notify);
    });
}

#[cfg(test)]
mod tests;
