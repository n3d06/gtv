use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering::Relaxed};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use crate::data::charset;
use crate::data::macros::Expansion;
use crate::input::emit::{Fix, KeyIn, Req};
use crate::input::methods;
use crate::input::telex::{Edit, Telex};

pub const WM_GTV_STATE: u32 = WM_APP + 2;
pub const WM_GTV_FUNC: u32 = WM_APP + 6;

pub const LSHIFT: u32 = 1;
pub const RSHIFT: u32 = 2;
pub const LCTRL: u32 = 4;
pub const RCTRL: u32 = 8;
pub const LALT: u32 = 16;
pub const RALT: u32 = 32;
pub const LWIN: u32 = 64;
pub const RWIN: u32 = 128;
const SHIFT: u32 = LSHIFT | RSHIFT;
const CTRL: u32 = LCTRL | RCTRL;
const ALT: u32 = LALT | RALT;
const WIN: u32 = LWIN | RWIN;

pub const HK_CTRL: u32 = 1;
pub const HK_SHIFT: u32 = 2;
pub const HK_ALT: u32 = 4;
pub const HK_WIN: u32 = 8;

pub const fn hotkey(mods: u32, vk: u16) -> u32 {
    (mods << 16) | vk as u32
}

pub const HOTKEY_DEFAULT: u32 = hotkey(HK_CTRL | HK_SHIFT, 0);
pub const RESTORE_DEFAULT: u32 = hotkey(HK_SHIFT | HK_ALT, 0);
pub const HK_NAMES: [(u32, &str); 4] = [(HK_CTRL, "Ctrl"), (HK_SHIFT, "Shift"), (HK_ALT, "Alt"), (HK_WIN, "Win")];

const fn func_bits(keys: &[u32]) -> u32 {
    let (mut bits, mut i) = (0, 0);
    while i < keys.len() {
        bits |= 1 << (keys[i] - 1);
        i += 1;
    }
    bits
}

pub const FUNC_KEYS: u32 = func_bits(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 12]);
pub const FUNC_DEFAULT: u32 = (HK_CTRL | HK_SHIFT | HK_ALT) << 16 | FUNC_KEYS;

pub fn key_name(vk: u16) -> Option<String> {
    match vk {
        VK_SPACE => Some("Space".into()),
        VK_OEM_3 => Some("`".into()),
        VK_0..=VK_9 | VK_A..=VK_Z => Some((vk as u8 as char).into()),
        _ => None,
    }
}

pub fn hotkey_valid(hk: u32) -> bool {
    let mods = hk >> 16;
    if mods & !(HK_CTRL | HK_SHIFT | HK_ALT | HK_WIN) != 0 {
        return false;
    }
    if hk & 0xFFFF != 0 {
        mods & (HK_CTRL | HK_ALT | HK_WIN) != 0 && key_name(hk as u16).is_some()
    } else {
        mods.count_ones() >= 2
    }
}

pub const OPT_OLD_STYLE: u32 = 1;
pub const OPT_W_ALONE: u32 = 2;
pub const OPT_MACRO: u32 = 4;
pub const OPT_AUTO_UPDATE: u32 = 8;
pub const OPT_VNI: u32 = 16;
pub const OPT_FJWZ: u32 = 32;
pub const OPT_US_ONLY: u32 = 64;
pub const OPT_SHOW_PANEL: u32 = 128;
// Hai mục dưới mặc định bật, nên lưu bit tắt để cài đặt của bản cũ vẫn đúng.
pub const OPT_NO_PAD: u32 = 256;
pub const OPT_NO_EXCLUDE: u32 = 512;
pub const OPT_STRICT_MARKS: u32 = 1024;
pub const OPT_NO_SPELL: u32 = 2048;
pub const OPT_AUTO_CAP: u32 = 4096;
pub const OPT_AUTO_RESTORE: u32 = 8192;
pub const OPT_CLIPBOARD: u32 = 16384;
pub const OPT_MACRO_OFF: u32 = 32768;
pub const OPT_SELECT: u32 = 65536;
pub const OPT_GAMES: u32 = 131072;
/// Ba bit: 0 là kiểu gõ cũ (OPT_VNI, OPT_W_ALONE), khác 0 là số của kiểu gõ trong METHOD_BITS.
pub const OPT_METHOD: u32 = 7 << 18;
pub const OPT_ALL: u32 = (1 << 21) - 1;
pub const OPT_DEFAULT: u32 = OPT_MACRO | OPT_AUTO_UPDATE;

const METHOD_MASK: u32 = OPT_METHOD | OPT_VNI | OPT_W_ALONE;
/// Cùng thứ tự với methods::NAMES.
const METHOD_BITS: [u32; methods::NAMES.len()] = [OPT_W_ALONE, OPT_VNI, 1 << 18, 2 << 18, 0, 3 << 18, 4 << 18, 5 << 18];

pub fn method_of(opts: u32) -> usize {
    let bits = if opts & OPT_METHOD != 0 { opts & OPT_METHOD } else { opts & METHOD_MASK };
    METHOD_BITS.iter().position(|&b| b == bits).unwrap_or(1)
}

pub fn with_method(opts: u32, method: usize) -> u32 {
    METHOD_BITS.get(method).map_or(opts, |bits| opts & !METHOD_MASK | bits)
}

/// Các bảng mã đã chọn, năm bit mỗi bảng.
#[derive(Clone, Copy)]
pub enum Pick {
    Typing = 0,
    FuncKey = 5,
    From = 10,
    To = 15,
}

pub const CHARSETS_DEFAULT: u32 = (charset::VIQR << 5 | charset::TCVN3 << 10) as u32;

pub struct Settings {
    charsets: AtomicU32,
    enabled: AtomicBool,
    hotkey: AtomicU32,
    options: AtomicU32,
    func: AtomicU32,
    restore: AtomicU32,
}

pub static SETTINGS: Settings = Settings::new();
static NOTIFY: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());

pub fn set_notify(w: HWND) {
    NOTIFY.store(w, Relaxed);
}

pub fn notify_window() -> HWND {
    NOTIFY.load(Relaxed)
}

fn notify(msg: u32, wp: usize) {
    let w = NOTIFY.load(Relaxed);
    if !w.is_null() {
        unsafe { PostMessageW(w, msg, wp, 0) };
    }
}

impl Settings {
    pub const fn new() -> Self {
        Self {
            charsets: AtomicU32::new(CHARSETS_DEFAULT),
            enabled: AtomicBool::new(true),
            hotkey: AtomicU32::new(HOTKEY_DEFAULT),
            options: AtomicU32::new(0),
            func: AtomicU32::new(0),
            restore: AtomicU32::new(0),
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled.load(Relaxed)
    }

    pub fn toggle(&self) {
        self.enabled.fetch_xor(true, Relaxed);
        notify(WM_GTV_STATE, 0);
    }

    pub fn hotkey(&self) -> u32 {
        self.hotkey.load(Relaxed)
    }

    pub fn set_hotkey(&self, hk: u32) {
        if hotkey_valid(hk) {
            self.hotkey.store(hk, Relaxed);
        }
    }

    pub fn hotkey_name(&self) -> String {
        let hk = self.hotkey();
        let mods = HK_NAMES.iter().filter(|p| hk >> 16 & p.0 != 0).map(|p| p.1.to_owned());
        mods.chain(key_name(hk as u16)).collect::<Vec<_>>().join("+")
    }

    pub fn restore(&self) -> u32 {
        self.restore.load(Relaxed)
    }

    pub fn set_restore(&self, hk: u32) {
        self.restore.store(hk, Relaxed);
    }

    pub fn func(&self) -> u32 {
        self.func.load(Relaxed)
    }

    pub fn set_func(&self, v: u32) {
        self.func.store(v & (0xF << 16 | FUNC_KEYS), Relaxed);
    }

    pub fn charsets(&self) -> u32 {
        self.charsets.load(Relaxed)
    }

    pub fn set_charsets(&self, v: u32) {
        self.charsets.store(v, Relaxed);
    }

    pub fn charset(&self, pick: Pick) -> usize {
        let cs = (self.charsets() >> pick as u32 & 31) as usize;
        if cs < charset::NAMES.len() { cs } else { charset::UNICODE }
    }

    pub fn set_charset(&self, pick: Pick, cs: usize) {
        self.set_charsets(self.charsets() & !(31 << pick as u32) | (cs as u32) << pick as u32);
    }

    pub fn options(&self) -> u32 {
        self.options.load(Relaxed)
    }

    pub fn set_options(&self, opts: u32) {
        self.options.store(opts & OPT_ALL, Relaxed);
    }
}

#[derive(Clone, Copy, Default)]
pub struct Window {
    pub blocked: bool,
    pub fix: Fix,
    pub excluded: bool,
}

pub trait Host {
    fn caps_lock(&self) -> bool;
    fn pending(&self) -> bool;
    fn push(&mut self, r: Req) -> bool;
    fn window(&self, w: HWND) -> Window;
    fn types_ascii(&self, vk: u16, w: HWND) -> bool;
    fn expand(&self, word: &str) -> Option<Expansion>;
    fn is_sheet(&self, w: HWND) -> bool;
}

#[derive(Clone, Copy, Default)]
pub struct Key {
    pub vk: u16,
    pub scan: u16,
    pub up: bool,
    pub extended: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Cap {
    No,
    AfterSpace,
    Next,
}

pub struct Engine<H> {
    pub host: H,
    s: &'static Settings,
    tx: Telex,
    fg: Option<HWND>,
    win: Window,
    combo: u32,
    restore_due: bool,
    cap: Cap,
    caps: bool,
    caps_down: bool,
    was_enabled: bool,
    mouse_reset: bool,
    swallowed: [bool; 256],
}

fn hk_bit(vk: u16) -> u32 {
    match vk {
        VK_CONTROL | VK_LCONTROL | VK_RCONTROL => HK_CTRL,
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT => HK_SHIFT,
        VK_MENU | VK_LMENU | VK_RMENU => HK_ALT,
        VK_LWIN | VK_RWIN => HK_WIN,
        _ => 0,
    }
}

fn hk_mods(mods: u32) -> u32 {
    [(CTRL, HK_CTRL), (SHIFT, HK_SHIFT), (ALT, HK_ALT), (WIN, HK_WIN)]
        .into_iter()
        .filter(|&(m, _)| mods & m != 0)
        .fold(0, |acc, (_, hk)| acc | hk)
}

fn mods_after_up(mods: u32, vk: u16) -> u32 {
    let bit = match vk {
        VK_LSHIFT => LSHIFT,
        VK_RSHIFT => RSHIFT,
        VK_LCONTROL => LCTRL,
        VK_RCONTROL => RCTRL,
        VK_LMENU => LALT,
        VK_RMENU => RALT,
        VK_LWIN => LWIN,
        VK_RWIN => RWIN,
        _ => 0,
    };
    mods & !bit
}

/// Chữ của phím trên bàn phím US.
pub fn us_char(vk: u16, shift: bool) -> Option<char> {
    let pair = match vk {
        VK_A..=VK_Z => return Some(vk as u8 as char),
        VK_0..=VK_9 => [vk as u8, b")!@#$%^&*("[(vk - VK_0) as usize]],
        VK_OEM_1 => *b";:",
        VK_OEM_PLUS => *b"=+",
        VK_OEM_COMMA => *b",<",
        VK_OEM_MINUS => *b"-_",
        VK_OEM_PERIOD => *b".>",
        VK_OEM_2 => *b"/?",
        VK_OEM_3 => *b"`~",
        VK_OEM_4 => *b"[{",
        VK_OEM_5 => *b"\\|",
        VK_OEM_6 => *b"]}",
        VK_OEM_7 => *b"'\"",
        _ => return None,
    };
    Some(pair[shift as usize] as char)
}

fn is_modifier(vk: u16) -> bool {
    hk_bit(vk) != 0
        || matches!(vk, VK_CAPITAL | VK_NUMLOCK | VK_SCROLL)
        || (VK_VOLUME_MUTE..=VK_LAUNCH_APP2).contains(&vk)
}

fn inserts_one_char(vk: u16) -> bool {
    vk == VK_SPACE
        || vk == VK_OEM_102
        || (VK_0..=VK_9).contains(&vk)
        || is_punct(vk)
        || ((VK_NUMPAD0..=VK_DIVIDE).contains(&vk) && vk != VK_SEPARATOR)
}

fn is_punct(vk: u16) -> bool {
    (VK_OEM_1..=VK_OEM_3).contains(&vk) || (VK_OEM_4..=VK_OEM_8).contains(&vk)
}

fn ends_macro(vk: u16) -> bool {
    matches!(vk, VK_SPACE | VK_RETURN | VK_TAB | VK_OEM_102) || is_punct(vk)
}

impl<H: Host> Engine<H> {
    pub fn new(host: H, s: &'static Settings) -> Self {
        let caps = host.caps_lock();
        Self {
            host,
            s,
            tx: Telex::new(),
            fg: None,
            win: Window::default(),
            combo: 0,
            restore_due: false,
            cap: Cap::No,
            caps,
            caps_down: false,
            was_enabled: s.enabled(),
            mouse_reset: false,
            swallowed: [false; 256],
        }
    }

    pub fn mouse_click(&mut self) {
        self.mouse_reset = true;
        self.cap = Cap::No;
        self.combo = 0;
    }

    pub fn resume(&mut self) {
        self.caps = self.host.caps_lock();
        self.caps_down = false;
        self.fg = None;
        self.combo = 0;
        self.restore_due = false;
        self.cap = Cap::No;
        self.mouse_reset = true;
    }

    fn swallow(&mut self, vk: u16) -> bool {
        if let Some(s) = self.swallowed.get_mut(vk as usize) {
            *s = true;
        }
        true
    }

    fn toggle(&mut self) {
        self.s.toggle();
        self.mouse_reset = true;
    }

    fn track_mod_hotkey(&mut self, k: Key, mods: u32) {
        let bit = hk_bit(k.vk);
        if !k.up {
            self.combo = if bit != 0 { hk_mods(mods) | bit } else { 0 };
        } else if bit != 0 {
            let hk = std::mem::take(&mut self.combo) << 16;
            if hk == self.s.hotkey() {
                self.toggle();
            } else if hk == self.s.restore() && hotkey_valid(hk) {
                self.restore_due = true;
            }
        }
    }

    fn is_key_hotkey(hk: u32, vk: u16, mods: u32) -> bool {
        hk & 0xFFFF != 0 && vk as u32 == hk & 0xFFFF && hk_mods(mods) == hk >> 16
    }

    fn restore_word(&mut self, k: Key) -> bool {
        if std::mem::take(&mut self.mouse_reset) {
            self.tx.reset();
        }
        let Some(e) = self.tx.restore() else {
            return false;
        };
        if hk_bit(k.vk) & (HK_ALT | HK_WIN) != 0 {
            self.mask_alt_win();
        }
        let sent = self.host.push(Req { key: Some(Self::key_in(k)), ..Req::default() });
        self.host.push(self.request(e, None));
        sent
    }

    fn request(&self, e: Edit, key: Option<KeyIn>) -> Req {
        let charset = self.s.charset(Pick::Typing);
        let backspaces = charset::width(charset, &e.removed);
        Req { backspaces, text: e.text, charset, key, fix: self.fix(backspaces), vars: None }
    }

    fn fix(&self, backspaces: usize) -> Fix {
        match self.win.fix {
            _ if backspaces == 0 => Fix::None,
            // Shift+Trái trong bảng tính là chọn ô.
            Fix::Select if self.fg.is_some_and(|w| self.host.is_sheet(w)) => Fix::Pad,
            fix => fix,
        }
    }

    fn restore_wrong(&mut self, k: Key) -> bool {
        let opts = self.s.options();
        if opts & OPT_AUTO_RESTORE == 0 || opts & OPT_NO_SPELL != 0 || !ends_macro(k.vk) || !self.tx.is_wrong() {
            return false;
        }
        let Some(e) = self.tx.restore() else {
            return false;
        };
        let sent = self.host.push(self.request(e, Some(Self::key_in(k))));
        self.tx.reset();
        sent
    }

    fn next_cap(&self, vk: u16, shift: bool) -> Cap {
        match (vk, shift) {
            (VK_RETURN, _) => Cap::Next,
            (VK_OEM_PERIOD, false) | (VK_1 | VK_OEM_2, true) => Cap::AfterSpace,
            (VK_SPACE, _) if self.cap != Cap::No => Cap::Next,
            (VK_0 | VK_OEM_7, true) | (VK_OEM_6 | VK_OEM_7, false) if self.cap == Cap::AfterSpace => Cap::AfterSpace,
            _ => Cap::No,
        }
    }

    fn func_key(&self, vk: u16, mods: u32) -> Option<usize> {
        let func = self.s.func();
        let i = if vk == VK_SPACE { 11 } else { vk.checked_sub(VK_F1).filter(|i| *i < 12)? };
        (func >> 16 != 0 && hk_mods(mods) == func >> 16 && func >> i & 1 != 0).then_some(i as usize + 1)
    }

    fn key_in(k: Key) -> KeyIn {
        let flags = if k.extended { KEYEVENTF_EXTENDEDKEY } else { 0 } | if k.up { KEYEVENTF_KEYUP } else { 0 };
        KeyIn { vk: k.vk, scan: k.scan, flags }
    }

    fn replay_if_pending(&mut self, k: Key) -> bool {
        self.host.pending() && !self.win.blocked && self.host.push(Req { key: Some(Self::key_in(k)), ..Req::default() })
    }

    /// Chặn phím thường của tổ hợp Alt/Win thì app mở thanh menu hoặc Start: chèn phím ảo.
    fn mask_alt_win(&mut self) {
        for flags in [0, KEYEVENTF_KEYUP] {
            self.host.push(Req { key: Some(KeyIn { vk: 0xE8, scan: 0, flags }), ..Req::default() });
        }
    }

    fn expand_macro(&mut self, k: Key) -> bool {
        if self.s.options() & OPT_MACRO == 0 || !ends_macro(k.vk) {
            return false;
        }
        let words = [self.tx.word_with_digits(), self.tx.word()];
        let found = words.into_iter().flatten().find_map(|w| {
            let expansion = self.host.expand(&w)?;
            Some((w, expansion))
        });
        let Some((removed, Expansion { text, vars })) = found else {
            return false;
        };
        let req = Req { vars, ..self.request(Edit { removed, text }, Some(Self::key_in(k))) };
        if !self.host.push(req) {
            return false;
        }
        self.tx.reset();
        true
    }

    pub fn key(&mut self, k: Key, mods: u32, fg: HWND) -> bool {
        if self.fg != Some(fg) {
            self.fg = Some(fg);
            self.win = self.host.window(fg);
            self.tx.reset();
            self.combo = 0;
            self.restore_due = false;
            self.cap = Cap::No;
        }
        if !self.win.excluded {
            self.track_mod_hotkey(k, mods);
        }

        let vk = k.vk;
        if k.up {
            if vk == VK_CAPITAL {
                self.caps_down = false;
            }
            if let Some(s) = self.swallowed.get_mut(vk as usize).filter(|s| **s) {
                *s = false;
                return true;
            }
            if self.restore_due && hk_bit(vk) != 0 && mods_after_up(mods, vk) == 0 {
                self.restore_due = false;
                if self.restore_word(k) {
                    return true;
                }
            }
            return self.replay_if_pending(k);
        }
        if let Some(s) = self.swallowed.get_mut(vk as usize) {
            *s = false;
        }
        if !is_modifier(vk) {
            self.restore_due = false;
        }
        let restore = self.s.restore();
        if !self.win.excluded
            && hotkey_valid(restore)
            && restore != self.s.hotkey()
            && Self::is_key_hotkey(restore, vk, mods)
        {
            self.restore_due = true;
            if (restore >> 16) & (HK_ALT | HK_WIN) != 0 {
                self.mask_alt_win();
            }
            return self.swallow(vk);
        }
        if !self.win.excluded && Self::is_key_hotkey(self.s.hotkey(), vk, mods) {
            self.toggle();
            if (self.s.hotkey() >> 16) & (HK_ALT | HK_WIN) != 0 {
                self.mask_alt_win();
            }
            return self.swallow(vk);
        }
        if let Some(n) = self.func_key(vk, mods).filter(|_| !self.win.excluded) {
            notify(WM_GTV_FUNC, n);
            if hk_mods(mods) & (HK_ALT | HK_WIN) != 0 {
                self.mask_alt_win();
            }
            return self.swallow(vk);
        }
        if vk == VK_CAPITAL {
            if !self.caps_down {
                self.caps = !self.caps;
            }
            self.caps_down = true;
            return self.replay_if_pending(k);
        }

        let enabled = self.s.enabled();
        if std::mem::take(&mut self.mouse_reset) || enabled != self.was_enabled {
            self.was_enabled = enabled;
            self.tx.reset();
        }
        if is_modifier(vk) {
            return self.replay_if_pending(k);
        }
        let opts = self.s.options();
        self.tx.old_style = opts & OPT_OLD_STYLE != 0;
        self.tx.keys = methods::keys(method_of(opts));
        self.tx.fjwz = opts & OPT_FJWZ != 0;
        self.tx.strict_marks = opts & OPT_STRICT_MARKS != 0;
        self.tx.no_spell = opts & OPT_NO_SPELL != 0;
        self.tx.literal = !enabled;
        let active = enabled || opts & (OPT_MACRO | OPT_MACRO_OFF) == OPT_MACRO | OPT_MACRO_OFF;

        let shift = mods & SHIFT != 0;
        let typing = active && !self.win.blocked && !self.win.excluded && mods & (CTRL | ALT | WIN) == 0;
        let cap = if typing && enabled && opts & OPT_AUTO_CAP != 0 { self.next_cap(vk, shift) } else { Cap::No };
        let cap = std::mem::replace(&mut self.cap, cap);
        let symbol = us_char(vk, shift).filter(|c| typing && !c.is_alphanumeric() && self.host.types_ascii(vk, fg));
        let edit = if !typing {
            self.tx.reset();
            None
        } else if vk == VK_BACK {
            let last = self.tx.last().map(String::from).unwrap_or_default();
            let wide = charset::width(self.s.charset(Pick::Typing), &last) > 1;
            self.tx.backspace().or(wide.then_some(Edit { removed: last, text: String::new() }))
        } else if (VK_A..=VK_Z).contains(&vk) && self.host.types_ascii(vk, fg) {
            if !self.host.pending() {
                self.caps = self.host.caps_lock();
            }
            let c = vk as u8 as char;
            if shift ^ self.caps {
                self.tx.key(c)
            } else if cap == Cap::Next {
                self.tx.key(c).or(Some(Edit { removed: String::new(), text: c.into() }))
            } else {
                self.tx.key(c.to_ascii_lowercase())
            }
        } else if (VK_0..=VK_9).contains(&vk) && !shift && self.host.types_ascii(vk, fg) {
            self.tx.key(vk as u8 as char)
        } else if (VK_NUMPAD0..=VK_NUMPAD9).contains(&vk) {
            self.tx.digit((b'0' + (vk - VK_NUMPAD0) as u8) as char);
            None
        } else if let Some(e) = symbol.and_then(|c| self.tx.symbol(c)) {
            if !e.text.ends_with(symbol.unwrap_or_default()) {
                self.cap = Cap::No; // dấu chấm vừa thành dấu nặng, không phải hết câu
            }
            Some(e)
        } else if self.expand_macro(k) || self.restore_wrong(k) {
            return true;
        } else if inserts_one_char(vk) {
            self.tx.end(symbol.unwrap_or(' '));
            None
        } else {
            self.tx.reset();
            None
        };

        let Some(e) = edit else {
            return self.replay_if_pending(k);
        };
        if self.host.push(self.request(e, None)) {
            return self.swallow(vk);
        }
        self.tx.reset();
        false
    }
}

#[cfg(test)]
mod tests;
