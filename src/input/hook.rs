use std::cell::RefCell;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};
use std::thread;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::data::macros::Expansion;
use crate::data::{exclude, macros};
use crate::input::emit::{self, Fix, Req};
use crate::input::engine::{Engine, Host, Key, OPT_NO_EXCLUDE, OPT_NO_PAD, OPT_SELECT, OPT_US_ONLY, SETTINGS, Window};
use crate::log::{self, KeyEvent, log};
use crate::sys::process::{self, Process};

const WM_HOOK_PAUSE: u32 = WM_APP + 4;

const PAD_APPS: [&str; 10] = [
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "vivaldi.exe",
    "browser.exe",
    "whale.exe",
    "explorer.exe",
    "excel.exe",
];

const SELECT_APPS: [&str; 7] =
    ["chrome.exe", "msedge.exe", "brave.exe", "opera.exe", "vivaldi.exe", "browser.exe", "whale.exe"];

const SHEET_TITLES: [&str; 4] = ["- google sheets", "- google trang tính", "- microsoft excel", ".xlsx"];

const SILENT_MS: u32 = 500;

const LATIN_LANGS: [usize; 2] = [0x09, 0x2A];

const MOD_VKS: [u16; 8] = [VK_LSHIFT, VK_RSHIFT, VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN];

static THREAD: AtomicU32 = AtomicU32::new(0);
static SKIPPED_SELF: AtomicU32 = AtomicU32::new(0);
static PAUSED: AtomicBool = AtomicBool::new(false);
static SEEN: AtomicU32 = AtomicU32::new(0);
static SEEN_TICK: AtomicU32 = AtomicU32::new(0);
static SUSPECT: AtomicU32 = AtomicU32::new(u32::MAX);

struct System;

impl Host for System {
    fn caps_lock(&self) -> bool {
        unsafe { GetKeyState(VK_CAPITAL as i32) & 1 != 0 }
    }

    fn pending(&self) -> bool {
        emit::pending()
    }

    fn push(&mut self, r: Req) -> bool {
        emit::push(r)
    }

    fn window(&self, w: HWND) -> Window {
        if w.is_null() {
            return Window::default();
        }
        let pid = process::window_pid(w);
        if pid == process::current_pid() {
            return Window::default();
        }
        let elevated = process::is_elevated();
        let Some(p) = Process::open(pid) else {
            return Window { blocked: !elevated, ..Window::default() };
        };
        let exe = p.exe_name().unwrap_or_default();
        let opts = SETTINGS.options();
        let among = |apps: &[&str]| apps.iter().any(|a| a.eq_ignore_ascii_case(&exe));
        Window {
            blocked: !elevated && p.elevated() != Some(false),
            fix: if opts & OPT_SELECT != 0 && among(&SELECT_APPS) {
                Fix::Select
            } else if (opts & OPT_NO_PAD == 0 || opts & OPT_SELECT != 0) && among(&PAD_APPS) {
                Fix::Pad
            } else {
                Fix::None
            },
            excluded: opts & OPT_NO_EXCLUDE == 0 && !exe.is_empty() && exclude::has(&exe),
        }
    }

    fn types_ascii(&self, vk: u16, w: HWND) -> bool {
        unsafe {
            let hkl = GetKeyboardLayout(GetWindowThreadProcessId(w, null_mut()));
            if SETTINGS.options() & OPT_US_ONLY != 0 && !LATIN_LANGS.contains(&(hkl as usize & 0x3FF)) {
                return false;
            }
            MapVirtualKeyExW(vk as u32, MAPVK_VK_TO_CHAR, hkl) & 0x7FFF_FFFF == vk as u32
        }
    }

    fn expand(&self, word: &str) -> Option<Expansion> {
        macros::lookup(word)
    }

    fn is_sheet(&self, w: HWND) -> bool {
        let mut buf = [0u16; 1024];
        let n = unsafe { GetWindowTextW(w, buf.as_mut_ptr(), buf.len() as i32) };
        is_sheet_title(&String::from_utf16_lossy(&buf[..n.max(0) as usize]))
    }
}

fn is_sheet_title(title: &str) -> bool {
    let title = title.to_lowercase();
    SHEET_TITLES.iter().any(|s| title.contains(s))
}

struct State {
    engine: Engine<System>,
    mods: u32,
    keyboard: HHOOK,
    mouse: HHOOK,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn mod_bit(vk: u16) -> u32 {
    MOD_VKS.iter().position(|&m| m == vk).map_or(0, |i| 1 << i)
}

fn held_mods() -> u32 {
    MOD_VKS
        .iter()
        .enumerate()
        .filter(|&(_, &vk)| unsafe { GetAsyncKeyState(vk as i32) } < 0)
        .fold(0, |m, (i, _)| m | 1 << i)
}

impl State {
    fn on_key(&mut self, k: &KBDLLHOOKSTRUCT) -> bool {
        let vk = k.vkCode as u16;
        let up = k.flags & LLKHF_UP != 0;
        let bit = mod_bit(vk);
        // Hook có thể không thấy lúc nhả phím (Win+L, UAC), làm Ctrl/Alt/Win bị kẹt.
        if self.mods != 0 && bit == 0 && !up && !emit::pending() {
            self.mods &= held_mods();
        }
        let key = Key { vk, scan: k.scanCode as u16, up, extended: k.flags & LLKHF_EXTENDED != 0 };
        let eaten = self.engine.key(key, self.mods, unsafe { GetForegroundWindow() });
        log::key(KeyEvent { vk: k.vkCode, scan: k.scanCode, flags: k.flags, mods: self.mods, eaten });
        if up {
            self.mods &= !bit;
        } else {
            self.mods |= bit;
        }
        eaten
    }

    fn install(&mut self, on: bool) {
        unsafe {
            for h in [&mut self.keyboard, &mut self.mouse] {
                if !h.is_null() {
                    UnhookWindowsHookEx(*h);
                    *h = null_mut();
                }
            }
            if on {
                let module = GetModuleHandleW(std::ptr::null());
                self.keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0);
                self.mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module, 0);
                self.mods = held_mods();
                self.engine.resume();
            }
        }
    }
}

extern "system" fn keyboard_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        SEEN.fetch_add(1, Relaxed);
        SEEN_TICK.store(unsafe { GetTickCount() }, Relaxed);
        let k = unsafe { &*(lp as *const KBDLLHOOKSTRUCT) };
        if k.dwExtraInfo == emit::MAGIC || k.dwExtraInfo == emit::MAGIC_END {
            SKIPPED_SELF.fetch_add(1, Relaxed);
            if k.dwExtraInfo == emit::MAGIC_END {
                emit::passed();
            }
        } else if STATE.with_borrow_mut(|s| s.as_mut().is_some_and(|s| s.on_key(k))) {
            return 1;
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, wp, lp) }
}

extern "system" fn mouse_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let click = matches!(wp as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN);
    if code == HC_ACTION as i32 && click {
        STATE.with_borrow_mut(|s| s.as_mut().map(|s| s.engine.mouse_click()));
    }
    unsafe { CallNextHookEx(null_mut(), code, wp, lp) }
}

fn run(ready: Sender<bool>) {
    unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let mut msg: MSG = std::mem::zeroed();
        PeekMessageW(&mut msg, null_mut(), WM_USER, WM_USER, PM_NOREMOVE); // tạo hàng đợi message
        THREAD.store(GetCurrentThreadId(), Relaxed);
    }
    let mut state = State { engine: Engine::new(System, &SETTINGS), mods: 0, keyboard: null_mut(), mouse: null_mut() };
    state.install(true);
    let ok = !state.keyboard.is_null();
    STATE.set(Some(state));
    let _ = ready.send(ok);
    if !ok {
        return;
    }
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.hwnd.is_null() && msg.message == WM_HOOK_PAUSE {
                STATE.with_borrow_mut(|s| s.as_mut().map(|s| s.install(msg.wParam == 0)));
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

pub fn start() -> bool {
    let (tx, rx) = channel();
    thread::Builder::new().stack_size(64 * 1024).spawn(move || run(tx)).is_ok() && rx.recv() == Ok(true)
}

pub fn pause(on: bool) {
    PAUSED.store(on, Relaxed);
    let tid = THREAD.load(Relaxed);
    if tid != 0 {
        unsafe { PostThreadMessageW(tid, WM_HOOK_PAUSE, on as usize, 0) };
    }
}

/// Raw Input vừa báo có phím; true là hook đã im lâu, cần gọi recover() sau một nhịp chờ.
pub fn is_silent() -> bool {
    let seen = SEEN.load(Relaxed);
    let silent = unsafe { GetTickCount() }.wrapping_sub(SEEN_TICK.load(Relaxed)) > SILENT_MS;
    !PAUSED.load(Relaxed) && silent && SUSPECT.swap(seen, Relaxed) != seen
}

pub fn recover() {
    if SEEN.load(Relaxed) == SUSPECT.load(Relaxed) && !PAUSED.load(Relaxed) {
        log!("hook im lặng, cài lại");
        pause(false);
    }
}

pub fn skipped_self() -> u32 {
    SKIPPED_SELF.load(Relaxed)
}

#[cfg(test)]
mod tests;
