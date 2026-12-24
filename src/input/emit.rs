use std::sync::OnceLock;
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::thread;
use std::time::Duration;

use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput, VK_BACK, VK_INSERT, VK_LEFT, VK_LSHIFT, VK_RETURN, VK_SHIFT,
};

use crate::data::charset;
use crate::data::vars::system::System;
use crate::data::vars::{self, Case};
use crate::input::clip::Clip;
use crate::input::engine::{OPT_CLIPBOARD, SETTINGS};

pub const MAGIC: usize = 0x4754_5621;
pub const MAGIC_END: usize = 0x4754_5622;

const PAD: u16 = b' ' as u16;

/// Explorer và lịch sử clipboard mở clipboard ngay khi nó đổi; dán lúc đó thì app đích không đọc được.
const CLIP_SETTLE: Duration = Duration::from_millis(100);
const PASTE_WAIT: Duration = Duration::from_millis(30);
const SEND_TRIES: usize = 11;
const CLIP_HOLD: Duration = Duration::from_millis(500);

#[derive(Clone, Copy)]
pub struct KeyIn {
    pub vk: u16,
    pub scan: u16,
    pub flags: KEYBD_EVENT_FLAGS,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Fix {
    #[default]
    None,
    Pad,
    Select,
}

#[derive(Default)]
pub struct Req {
    pub backspaces: usize,
    pub text: String,
    /// Bảng mã để gửi `text`; `backspaces` đã tính theo bảng này.
    pub charset: usize,
    pub vars: Option<(String, Case)>,
    pub key: Option<KeyIn>,
    pub fix: Fix,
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
    let mut clip = Clip::default();
    loop {
        let r = if clip.borrowed() {
            rx.recv_timeout(CLIP_HOLD)
        } else {
            rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        match r {
            Ok(r) => send(&r, &mut clip),
            Err(RecvTimeoutError::Timeout) => clip.give_back(),
            Err(RecvTimeoutError::Disconnected) => return,
        }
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

fn paste(ins: &mut Vec<INPUT>) {
    with_shift(ins, VK_INSERT, 0x52, KEYEVENTF_EXTENDEDKEY);
}

fn with_shift(ins: &mut Vec<INPUT>, vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) {
    let held = unsafe { GetAsyncKeyState(VK_SHIFT as i32) } < 0;
    if !held {
        ins.push(input(VK_LSHIFT, 0x2A, 0));
    }
    tap(ins, vk, scan, flags);
    if !held {
        ins.push(input(VK_LSHIFT, 0x2A, KEYEVENTF_KEYUP));
    }
}

fn deliver<T>(ins: &[T], mut send: impl FnMut(&[T]) -> usize) -> usize {
    let mut sent = 0;
    for i in 0..SEND_TRIES {
        if i > 0 {
            thread::sleep(Duration::from_millis(1));
        }
        sent += send(&ins[sent..]);
        if sent >= ins.len() {
            break;
        }
    }
    sent
}

fn send(r: &Req, clip: &mut Clip) {
    let expanded = r.vars.as_ref().map(|(key, case)| vars::expand(&r.text, key, *case, &mut System(clip)));
    let text = charset::encode(r.charset, expanded.as_ref().unwrap_or(&r.text));
    let pasted = SETTINGS.options() & OPT_CLIPBOARD != 0 && !text.is_empty() && clip.set(&text.replace('\n', "\r\n"));
    if pasted {
        thread::sleep(CLIP_SETTLE); // trước khi xem Shift có đang giữ không
    }
    let mut ins = Vec::new();
    match r.fix {
        Fix::None => {}
        Fix::Pad => tap(&mut ins, 0, PAD, KEYEVENTF_UNICODE),
        Fix::Select => with_shift(&mut ins, VK_LEFT, 0x4B, KEYEVENTF_EXTENDEDKEY),
    }
    for _ in 0..r.backspaces + (r.fix == Fix::Pad) as usize {
        tap(&mut ins, VK_BACK, 0x0E, 0);
    }
    if pasted {
        paste(&mut ins);
    } else {
        for u in text.encode_utf16() {
            if u == b'\n' as u16 {
                with_shift(&mut ins, VK_RETURN, 0x1C, 0); // Enter không thì app chat gửi tin đi
            } else {
                tap(&mut ins, 0, u, KEYEVENTF_UNICODE);
            }
        }
    }
    if let Some(k) = r.key {
        ins.push(input(k.vk, k.scan, k.flags));
    }
    let Some(last) = ins.last_mut() else {
        passed();
        return;
    };
    last.Anonymous.ki.dwExtraInfo = MAGIC_END;
    LAST_PUSH.store(unsafe { GetTickCount() }, Relaxed); // hàng đợi còn chạy thì chưa tính là kẹt
    let sent = deliver(&ins, |rest| unsafe { SendInput(rest.len() as u32, rest.as_ptr(), size_of::<INPUT>() as i32) }
        as usize);
    SENT.fetch_add(sent as u32, Relaxed);
    if sent != ins.len() {
        passed();
    }
    if pasted {
        thread::sleep(PASTE_WAIT);
    }
}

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

pub fn passed() {
    if PENDING.fetch_sub(1, Relaxed) <= 0 {
        PENDING.store(0, Relaxed);
    }
}

pub fn pending() -> bool {
    if PENDING.load(Relaxed) <= 0 {
        return false;
    }
    if unsafe { GetTickCount() }.wrapping_sub(LAST_PUSH.load(Relaxed)) > 1000 {
        PENDING.store(0, Relaxed);
        return false;
    }
    true
}

pub fn sent_events() -> u32 {
    SENT.load(Relaxed)
}

#[cfg(test)]
mod tests;
