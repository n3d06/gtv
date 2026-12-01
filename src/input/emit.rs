//! Luồng phát ký tự. `PENDING` đếm số lần phát mà hook chưa thấy `MAGIC_END`: lúc
//! SendInput trả về, phím người dùng gõ trước có thể vẫn xếp hàng phía trước.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;

use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput,
    VK_BACK,
};

/// dwExtraInfo của phím do bộ gõ phát ra; `MAGIC_END` đánh dấu sự kiện cuối của một lần phát.
pub const MAGIC: usize = 0x4754_5621;
pub const MAGIC_END: usize = 0x4754_5622;

/// Thanh địa chỉ không bỏ qua dấu cách, và URL không có dấu cách.
const PAD: u16 = b' ' as u16;

#[derive(Clone, Copy)]
pub struct KeyIn {
    pub vk: u16,
    pub scan: u16,
    pub flags: KEYBD_EVENT_FLAGS,
}

/// Xóa `backspaces` ký tự, gõ `text`, rồi phát lại `key`, trong một lần SendInput.
/// `pad`: gõ ký tự đệm trước để thay phần gợi ý đang bôi đen.
#[derive(Default)]
pub struct Req {
    pub backspaces: usize,
    pub text: String,
    pub key: Option<KeyIn>,
    pub pad: bool,
}

static QUEUE: OnceLock<SyncSender<Req>> = OnceLock::new();
static PENDING: AtomicI32 = AtomicI32::new(0);
static LAST_PUSH: AtomicU32 = AtomicU32::new(0);
static SENT: AtomicU32 = AtomicU32::new(0);

pub fn start() -> bool {
    let (tx, rx) = sync_channel(64);
    QUEUE.set(tx).is_ok() && thread::Builder::new().stack_size(64 * 1024).spawn(move || run(rx)).is_ok()
}

fn run(rx: Receiver<Req>) {
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL) };
    for r in rx {
        send(&r);
    }
}

fn input(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: MAGIC } },
    }
}

fn tap(ins: &mut Vec<INPUT>, vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) {
    ins.push(input(vk, scan, flags));
    ins.push(input(vk, scan, flags | KEYEVENTF_KEYUP));
}

fn send(r: &Req) {
    let mut ins = Vec::new();
    if r.pad {
        tap(&mut ins, 0, PAD, KEYEVENTF_UNICODE);
    }
    for _ in 0..r.backspaces + r.pad as usize {
        tap(&mut ins, VK_BACK, 0x0E, 0);
    }
    for u in r.text.encode_utf16() {
        tap(&mut ins, 0, u, KEYEVENTF_UNICODE);
    }
    if let Some(k) = r.key {
        ins.push(input(k.vk, k.scan, k.flags));
    }
    let Some(last) = ins.last_mut() else {
        passed();
        return;
    };
    last.Anonymous.ki.dwExtraInfo = MAGIC_END;
    let n = ins.len() as u32;
    let sent = unsafe { SendInput(n, ins.as_ptr(), size_of::<INPUT>() as i32) };
    SENT.fetch_add(sent, Relaxed);
    if sent != n {
        passed(); // hook sẽ không thấy sự kiện cuối
    }
}

/// `false` nếu hàng đợi đầy.
pub fn push(r: Req) -> bool {
    let Some(q) = QUEUE.get() else { return false };
    LAST_PUSH.store(unsafe { GetTickCount() }, Relaxed);
    PENDING.fetch_add(1, Relaxed);
    if q.try_send(r).is_err() {
        PENDING.fetch_sub(1, Relaxed);
        return false;
    }
    true
}

/// Hook vừa thấy sự kiện cuối của một lần phát.
pub fn passed() {
    if PENDING.fetch_sub(1, Relaxed) <= 0 {
        PENDING.store(0, Relaxed);
    }
}

pub fn pending() -> bool {
    if PENDING.load(Relaxed) <= 0 {
        return false;
    }
    // Phòng hờ kẹt: không giữ phím mãi.
    if unsafe { GetTickCount() }.wrapping_sub(LAST_PUSH.load(Relaxed)) > 1000 {
        PENDING.store(0, Relaxed);
        return false;
    }
    true
}

pub fn sent_events() -> u32 {
    SENT.load(Relaxed)
}
