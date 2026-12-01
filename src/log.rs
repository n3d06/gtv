//! Log khi chạy với --log hoặc --selftest: ra stdout nếu là file/pipe, không thì ra console.
//! Sự kiện phím đi qua kênh tới luồng riêng: callback hook không làm I/O.

use std::io::Write;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};
use std::{fmt, thread};

use windows_sys::Win32::Foundation::{GENERIC_WRITE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_WRITE, FILE_TYPE_CHAR, GetFileType, OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AllocConsole, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE, SetStdHandle,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{LLKHF_INJECTED, LLKHF_UP};
use windows_sys::core::w;

static ON: AtomicBool = AtomicBool::new(false);
static KEYS: OnceLock<Sender<KeyEvent>> = OnceLock::new();

pub struct KeyEvent {
    pub vk: u32,
    pub scan: u32,
    pub flags: u32,
    pub mods: u32,
    pub eaten: bool,
}

macro_rules! log {
    ($($t:tt)*) => { $crate::log::line(format_args!($($t)*)) };
}
pub(crate) use log;

pub fn init(enabled: bool) {
    if !enabled {
        return;
    }
    unsafe {
        let h = GetStdHandle(STD_OUTPUT_HANDLE);
        if !h.is_null() && h != INVALID_HANDLE_VALUE && GetFileType(h) != FILE_TYPE_CHAR {
            ON.store(true, Relaxed);
            return;
        }
        if AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
            AllocConsole();
        }
        let out = CreateFileW(w!("CONOUT$"), GENERIC_WRITE, FILE_SHARE_WRITE, null(), OPEN_EXISTING, 0, null_mut());
        if out == INVALID_HANDLE_VALUE {
            return;
        }
        SetStdHandle(STD_OUTPUT_HANDLE, out);
    }
    ON.store(true, Relaxed);
}

pub fn enabled() -> bool {
    ON.load(Relaxed)
}

pub fn line(args: fmt::Arguments) {
    if enabled() {
        let _ = writeln!(std::io::stdout().lock(), "{args}");
    }
}

/// In mọi sự kiện phím (chỉ khi bật log).
pub fn start_keys() {
    if !enabled() {
        return;
    }
    let (tx, rx) = channel::<KeyEvent>();
    let _ = KEYS.set(tx);
    thread::spawn(move || {
        for e in rx {
            log!(
                "{} vk=0x{:02X} sc=0x{:02X} mods=0x{:02X} inj={} {}",
                if e.flags & LLKHF_UP != 0 { "up  " } else { "down" },
                e.vk,
                e.scan,
                e.mods,
                (e.flags & LLKHF_INJECTED != 0) as u8,
                if e.eaten { "CHẶN" } else { "" }
            );
        }
    });
}

pub fn key(e: KeyEvent) {
    if let Some(tx) = KEYS.get() {
        let _ = tx.send(e);
    }
}
