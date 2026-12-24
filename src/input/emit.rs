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

use crate::input::clip::Clip;
use crate::input::engine::{OPT_CLIPBOARD, SETTINGS};

pub const MAGIC: usize = 0x4754_5621;
pub const MAGIC_END: usize = 0x4754_5622;

/// Thanh địa chỉ không bỏ qua dấu cách, và URL không có dấu cách.
const PAD: u16 = b' ' as u16;

/// Chờ app dán xong mới ghi chữ kế vào clipboard.
const PASTE_WAIT: Duration = Duration::from_millis(30);
const CLIP_HOLD: Duration = Duration::from_millis(500);

#[derive(Clone, Copy)]
pub struct KeyIn {
    pub vk: u16,
    pub scan: u16,
    pub flags: KEYBD_EVENT_FLAGS,
}

/// Ô có gợi ý bôi đen: Backspace đầu chỉ xóa phần bôi đen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Fix {
    #[default]
    None,
    /// Gõ thêm dấu cách để bỏ gợi ý rồi xóa thêm một chữ.
    Pad,
    /// Shift+Trái để bôi đen thêm chữ cuối, Backspace đầu xóa cả gợi ý lẫn chữ đó.
    Select,
}

#[derive(Default)]
pub struct Req {
    pub backspaces: usize,
    pub text: String,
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
        // Trả lại clipboard khi đã ngừng gõ: app dán có thể đọc clipboard trễ.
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

/// Dán bằng Shift+Insert: cửa sổ dòng lệnh cũng hiểu. Đang giữ sẵn Shift (gõ hoa) thì chỉ cần Insert.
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

fn send(r: &Req, clip: &mut Clip) {
    let mut ins = Vec::new();
    match r.fix {
        Fix::None => {}
        Fix::Pad => tap(&mut ins, 0, PAD, KEYEVENTF_UNICODE),
        Fix::Select => with_shift(&mut ins, VK_LEFT, 0x4B, KEYEVENTF_EXTENDEDKEY),
    }
    for _ in 0..r.backspaces + (r.fix == Fix::Pad) as usize {
        tap(&mut ins, VK_BACK, 0x0E, 0);
    }
    // Không mượn được clipboard thì gửi như thường.
    let pasted =
        SETTINGS.options() & OPT_CLIPBOARD != 0 && !r.text.is_empty() && clip.set(&r.text.replace('\n', "\r\n"));
    if pasted {
        paste(&mut ins);
    } else {
        for u in r.text.encode_utf16() {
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
    let n = ins.len() as u32;
    let sent = unsafe { SendInput(n, ins.as_ptr(), size_of::<INPUT>() as i32) };
    SENT.fetch_add(sent, Relaxed);
    if sent != n {
        passed(); // hook sẽ không thấy sự kiện cuối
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
