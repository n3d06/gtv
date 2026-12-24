use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering::Relaxed};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use crate::input::emit::{Fix, KeyIn, Req};
use crate::input::telex::{Edit, Telex};

pub const WM_GTV_STATE: u32 = WM_APP + 2;
/// wParam là số của phím chức năng: 1 là F1.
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
/// Shift+Alt: phục hồi từ đang gõ. 0 là tắt.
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

/// Phím chức năng có tác dụng: bit 0 là F1. Nửa trên của giá trị lưu là phím bổ trợ HK_*.
pub const FUNC_KEYS: u32 = func_bits(&[1, 2, 5, 8, 9, 11, 12]);
pub const FUNC_DEFAULT: u32 = (HK_CTRL | HK_SHIFT | HK_ALT) << 16 | FUNC_KEYS;

/// Tên phím thường dùng được trong phím chuyển; None là phím không cho chọn.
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
pub const OPT_ALL: u32 = 131071;
pub const OPT_DEFAULT: u32 = OPT_MACRO | OPT_AUTO_UPDATE;

pub struct Settings {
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

    /// Có thể là tổ hợp dở dang lúc đang chọn trong bảng điều khiển; bộ gõ chỉ dùng khi hợp lệ.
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

    pub fn options(&self) -> u32 {
        self.options.load(Relaxed)
    }

    pub fn set_options(&self, opts: u32) {
        self.options.store(opts & OPT_ALL, Relaxed);
    }
}

#[derive(Clone, Copy, Default)]
pub struct Window {
    /// Quyền thường không gửi được phím vào cửa sổ quyền admin (UIPI).
    pub blocked: bool,
    /// Thanh địa chỉ, ô có gợi ý bôi đen: Backspace đầu chỉ xóa phần bôi đen.
    pub fix: Fix,
    pub excluded: bool,
}

pub trait Host {
    fn caps_lock(&self) -> bool;
    fn pending(&self) -> bool;
    fn push(&mut self, r: Req) -> bool;
    fn window(&self, w: HWND) -> Window;
    /// Phím có ra đúng chữ, số của mã phím không: AZERTY ra é, è, à ở hàng số, bàn phím tiếng Nga ra chữ Kirin.
    fn types_ascii(&self, vk: u16, w: HWND) -> bool;
    fn expand(&self, word: &str) -> Option<String>;
}

#[derive(Clone, Copy, Default)]
pub struct Key {
    pub vk: u16,
    pub scan: u16,
    pub up: bool,
    pub extended: bool,
}

/// Tự viết hoa: sau Enter thì ngay chữ kế, sau . ! ? thì phải có dấu cách (a.com không viết hoa).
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
    /// Các phím bổ trợ HK_* vừa bấm cùng nhau, chưa kèm phím nào khác.
    combo: u32,
    /// Chờ nhả hết phím bổ trợ mới phục hồi từ: Backspace lúc còn giữ Ctrl, Alt là lệnh khác.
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
        self.combo = 0; // Ctrl+Shift+click (chọn, kéo) không phải phím tắt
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

    /// Phím bổ trợ cuối cùng vừa nhả: phát lại lần nhả rồi mới sửa từ, để đúng thứ tự.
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
        self.host.push(Req { backspaces: e.backspaces, text: e.text, key: None, fix: self.fix(e.backspaces) });
        sent
    }

    fn fix(&self, backspaces: usize) -> Fix {
        if backspaces > 0 { self.win.fix } else { Fix::None }
    }

    /// Từ vừa gõ xong sai chính tả thì trả về các phím đã gõ, kèm phím kết thúc từ.
    fn restore_wrong(&mut self, k: Key) -> bool {
        let opts = self.s.options();
        if opts & OPT_AUTO_RESTORE == 0 || opts & OPT_NO_SPELL != 0 || !ends_macro(k.vk) || !self.tx.is_wrong() {
            return false;
        }
        let Some(e) = self.tx.restore() else {
            return false;
        };
        let fix = self.fix(e.backspaces);
        let sent = self.host.push(Req { backspaces: e.backspaces, text: e.text, key: Some(Self::key_in(k)), fix });
        self.tx.reset();
        sent
    }

    /// Trạng thái tự viết hoa sau phím này (không phải chữ cái).
    fn next_cap(&self, vk: u16, shift: bool) -> Cap {
        match (vk, shift) {
            (VK_RETURN, _) => Cap::Next,
            (VK_OEM_PERIOD, false) | (VK_1 | VK_OEM_2, true) => Cap::AfterSpace,
            (VK_SPACE, _) if self.cap != Cap::No => Cap::Next,
            // Dấu đóng ngoặc, nháy sau dấu chấm: vẫn là hết câu.
            (VK_0 | VK_OEM_7, true) | (VK_OEM_6 | VK_OEM_7, false) if self.cap == Cap::AfterSpace => Cap::AfterSpace,
            _ => Cap::No,
        }
    }

    /// Số của phím chức năng (F1 là 1); dấu cách tính như F12.
    fn func_key(&self, vk: u16, mods: u32) -> Option<usize> {
        let func = self.s.func();
        let i = if vk == VK_SPACE { 11 } else { vk.checked_sub(VK_F1).filter(|i| *i < 12)? };
        // Không có phím bổ trợ thì thôi: không chiếm F1, dấu cách khi gõ thường.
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
        let Some(word) = self.tx.word() else {
            return false;
        };
        let Some(text) = self.host.expand(&word) else {
            return false;
        };
        let req = Req { backspaces: word.chars().count(), text, key: Some(Self::key_in(k)), fix: self.win.fix };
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
            *s = false; // lần nhả trước có thể đã bị mất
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
        self.tx.w_alone = opts & OPT_W_ALONE != 0;
        self.tx.vni = opts & OPT_VNI != 0;
        self.tx.fjwz = opts & OPT_FJWZ != 0;
        self.tx.strict_marks = opts & OPT_STRICT_MARKS != 0;
        self.tx.no_spell = opts & OPT_NO_SPELL != 0;
        // Tắt tiếng Việt mà vẫn gõ tắt: chỉ ghi lại từ để tra bảng gõ tắt.
        self.tx.literal = !enabled;
        let active = enabled || opts & (OPT_MACRO | OPT_MACRO_OFF) == OPT_MACRO | OPT_MACRO_OFF;

        let shift = mods & SHIFT != 0;
        let typing = active && !self.win.blocked && !self.win.excluded && mods & (CTRL | ALT | WIN) == 0;
        let cap = if typing && enabled && opts & OPT_AUTO_CAP != 0 { self.next_cap(vk, shift) } else { Cap::No };
        let cap = std::mem::replace(&mut self.cap, cap);
        let edit = if !typing {
            self.tx.reset();
            None
        } else if vk == VK_BACK {
            self.tx.backspace()
        } else if (VK_A..=VK_Z).contains(&vk) && self.host.types_ascii(vk, fg) {
            // Caps Lock có thể đổi mà hook không thấy: đọc lại, trừ khi còn phím chờ phát lại.
            if !self.host.pending() {
                self.caps = self.host.caps_lock();
            }
            let c = vk as u8 as char;
            if shift ^ self.caps {
                self.tx.key(c)
            } else if cap == Cap::Next {
                self.tx.key(c).or(Some(Edit { backspaces: 0, text: c.into() }))
            } else {
                self.tx.key(c.to_ascii_lowercase())
            }
        } else if self.tx.vni && (VK_0..=VK_9).contains(&vk) && !shift && self.host.types_ascii(vk, fg) {
            self.tx.key(vk as u8 as char)
        } else if self.expand_macro(k) || self.restore_wrong(k) {
            return true;
        } else if inserts_one_char(vk) {
            self.tx.break_word();
            None
        } else {
            self.tx.reset();
            None
        };

        let Some(e) = edit else {
            return self.replay_if_pending(k);
        };
        let fix = self.fix(e.backspaces);
        if self.host.push(Req { backspaces: e.backspaces, text: e.text, key: None, fix }) {
            return self.swallow(vk);
        }
        self.tx.reset(); // hàng đợi đầy: bỏ từ đang gõ, cho phím gốc đi qua
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        field: Vec<char>,
        mods: u32,
        caps: bool,
        pending: bool,
        replays: usize,
        win: Window,
        non_latin: bool,
    }

    impl Fake {
        fn app_key(&mut self, vk: u16) {
            if self.mods & (CTRL | ALT) != 0 {
                return;
            }
            match vk {
                VK_BACK => {
                    self.field.pop();
                }
                VK_A..=VK_Z => {
                    let c = vk as u8 as char;
                    let upper = (self.mods & SHIFT != 0) ^ self.caps;
                    self.field.push(if upper { c } else { c.to_ascii_lowercase() });
                }
                VK_SPACE => self.field.push(' '),
                VK_OEM_PERIOD => self.field.push('.'),
                VK_0..=VK_9 => self.field.push(vk as u8 as char),
                _ => {}
            }
        }
    }

    impl Host for Fake {
        fn caps_lock(&self) -> bool {
            self.caps
        }
        fn pending(&self) -> bool {
            self.pending
        }
        fn push(&mut self, r: Req) -> bool {
            let n = self.field.len().saturating_sub(r.backspaces);
            self.field.truncate(n);
            self.field.extend(r.text.chars());
            if let Some(k) = r.key {
                self.replays += 1;
                if k.flags & KEYEVENTF_KEYUP == 0 {
                    self.app_key(k.vk);
                }
            }
            true
        }
        fn window(&self, _: HWND) -> Window {
            self.win
        }
        fn types_ascii(&self, _: u16, _: HWND) -> bool {
            !self.non_latin
        }
        fn expand(&self, word: &str) -> Option<String> {
            match word {
                "ko" => Some("không".into()),
                "vn" => Some("Cộng hòa xã hội chủ nghĩa Việt Nam độc lập".into()),
                _ => None,
            }
        }
    }

    fn mod_bit(vk: u16) -> u32 {
        match vk {
            VK_LSHIFT => LSHIFT,
            VK_LCONTROL => LCTRL,
            VK_LMENU => LALT,
            _ => 0,
        }
    }

    struct T(Engine<Fake>);

    impl T {
        fn new() -> Self {
            Self(Engine::new(Fake::default(), Box::leak(Box::new(Settings::new()))))
        }

        fn opts(&mut self, o: u32) -> &mut Self {
            self.0.s.set_options(o);
            self
        }

        fn key(&mut self, vk: u16, up: bool) -> bool {
            let mods = self.0.host.mods;
            let eat = self.0.key(Key { vk, up, ..Key::default() }, mods, std::ptr::null_mut());
            let h = &mut self.0.host;
            if !eat && !up {
                h.app_key(vk);
            }
            if vk == VK_CAPITAL && !up {
                h.caps = !h.caps;
            }
            let bit = mod_bit(vk);
            h.mods = if up { h.mods & !bit } else { h.mods | bit };
            eat
        }

        fn tap(&mut self, vk: u16) -> &mut Self {
            self.key(vk, false);
            self.key(vk, true);
            self
        }

        fn hold(&mut self, m: u16, f: impl FnOnce(&mut Self)) -> &mut Self {
            self.key(m, false);
            f(self);
            self.key(m, true);
            self
        }

        fn typ(&mut self, s: &str) -> &mut Self {
            for c in s.bytes() {
                match c {
                    b'<' => self.tap(VK_BACK),
                    b' ' => self.tap(VK_SPACE),
                    b'.' => self.tap(VK_OEM_PERIOD),
                    b'0'..=b'9' => self.tap(c as u16),
                    b'A'..=b'Z' => self.hold(VK_LSHIFT, |t| {
                        t.tap(c as u16);
                    }),
                    _ => self.tap(c.to_ascii_uppercase() as u16),
                };
            }
            self
        }

        fn fresh(&mut self) -> &mut Self {
            self.tap(VK_ESCAPE);
            self.0.host.field.clear();
            self
        }

        fn field(&self) -> String {
            self.0.host.field.iter().collect()
        }

        fn ctrl_shift(&mut self) -> &mut Self {
            self.hold(VK_LCONTROL, |t| {
                t.tap(VK_LSHIFT);
            })
        }

        fn enabled(&self) -> bool {
            self.0.s.enabled()
        }
    }

    fn check(t: &mut T, cases: &[(&str, &str)]) {
        for &(keys, want) in cases {
            assert_eq!(t.fresh().typ(keys).field(), want, "{keys}");
        }
    }

    #[test]
    fn typing() {
        let mut t = T::new();
        check(
            &mut t,
            &[
                ("tieengs vieetj", "tiếng việt"),
                ("Vieetj Nam", "Việt Nam"),
                ("hoaf binhf.", "hoà bình."),
                ("class fix www", "class fix www"),
                ("dd vieetj<t", "đ việt"),
                ("bawts <j", "bặt"),
                ("hoa.<f", "hoà"),
                ("a1 2010", "a1 2010"),
            ],
        );
        t.opts(OPT_OLD_STYLE);
        check(&mut t, &[("hoaf", "hòa")]);
        t.opts(OPT_W_ALONE);
        check(&mut t, &[("w ww", "ư w")]);
    }

    #[test]
    fn vni() {
        let mut t = T::new();
        t.opts(OPT_VNI);
        check(&mut t, &[("tie61ng Vie65t", "tiếng Việt"), ("aa as 2010", "aa as 2010")]);
        t.fresh().typ("a").hold(VK_LSHIFT, |t| {
            t.tap(VK_1);
        });
        assert_eq!(t.field(), "a1", "Shift+số không làm dấu");
    }

    #[test]
    fn macros() {
        let mut t = T::new();
        t.opts(OPT_MACRO);
        check(
            &mut t,
            &[
                ("ko ", "không "),
                ("ko.", "không."),
                ("toi ko di", "toi không di"),
                ("kos ", "kó "),
                ("ko1", "ko1"),
                ("vn ", "Cộng hòa xã hội chủ nghĩa Việt Nam độc lập "),
            ],
        );
        assert_eq!(t.fresh().typ("ko").tap(VK_RETURN).field(), "không");
        t.opts(0);
        check(&mut t, &[("ko ", "ko ")]);
    }

    #[test]
    fn caps_lock() {
        let mut t = T::new();
        assert_eq!(t.fresh().tap(VK_CAPITAL).typ("vieetj").tap(VK_CAPITAL).field(), "VIỆT");
        assert_eq!(t.fresh().tap(VK_CAPITAL).typ("Vieetj").tap(VK_CAPITAL).field(), "vIỆT");
        t.fresh().0.host.caps = true;
        t.typ("vieetj").0.host.caps = false;
        assert_eq!(t.field(), "VIỆT");
        t.fresh().tap(VK_CAPITAL).0.host.caps = false;
        assert_eq!(t.typ("nos").field(), "nó", "Caps tắt mà hook không thấy");
    }

    #[test]
    fn word_breaks() {
        let mut t = T::new();
        t.fresh().typ("a").hold(VK_LCONTROL, |t| {
            t.tap(VK_C);
        });
        assert_eq!(t.typ("s").field(), "as", "Ctrl+C kết thúc từ");
        t.fresh().typ("a").hold(VK_LMENU, |t| {
            t.tap(VK_F);
        });
        assert_eq!(t.typ("s").field(), "as", "Alt+F kết thúc từ");
        assert_eq!(t.fresh().typ("a").tap(VK_LEFT).typ("s").field(), "as", "mũi tên kết thúc từ");
        t.fresh().typ("a").0.mouse_click();
        assert_eq!(t.typ("s").field(), "as", "click chuột kết thúc từ");
    }

    #[test]
    fn ctrl_shift_toggle() {
        let mut t = T::new();
        t.fresh().ctrl_shift();
        assert!(!t.enabled());
        assert_eq!(t.typ("as").field(), "as");
        t.ctrl_shift();
        assert!(t.enabled());
        assert_eq!(t.fresh().typ("as").field(), "á");

        t.fresh().hold(VK_LCONTROL, |t| {
            t.hold(VK_LSHIFT, |t| {
                t.tap(VK_T);
            });
        });
        assert!(t.enabled(), "Ctrl+Shift+T không bật/tắt");
        t.fresh().hold(VK_LSHIFT, |t| {
            t.tap(VK_LCONTROL);
        });
        assert!(!t.enabled(), "Shift rồi Ctrl cũng bật/tắt");
        t.fresh().hold(VK_LCONTROL, |t| {
            t.key(VK_LSHIFT, false);
            t.0.mouse_click();
            t.key(VK_LSHIFT, true);
        });
        assert!(!t.enabled(), "Ctrl+Shift+click không bật/tắt");
    }

    #[test]
    fn excluded_and_blocked() {
        let mut t = T::new();
        t.0.host.win.excluded = true;
        t.0.resume();
        assert_eq!(t.fresh().typ("as").field(), "as", "app loại trừ: không gõ dấu");
        t.ctrl_shift();
        assert!(t.enabled(), "app loại trừ: phím tắt không bật/tắt");
        t.0.host.win = Window { blocked: true, ..Window::default() };
        t.0.resume();
        assert_eq!(t.fresh().typ("as").field(), "as", "cửa sổ admin: không gõ dấu");
    }

    #[test]
    fn non_latin_layout() {
        let mut t = T::new();
        t.0.host.non_latin = true;
        assert_eq!(t.fresh().typ("as").field(), "as", "bàn phím tiếng Nga: không gõ dấu");
        t.fresh().0.host.non_latin = false;
        t.typ("a").0.host.non_latin = true;
        assert_eq!(t.typ("s").field(), "as", "đổi bàn phím giữa từ: không đặt dấu vào chữ cũ");
        t.0.host.non_latin = false;
        assert_eq!(t.fresh().typ("as").field(), "á");
    }

    #[test]
    fn swallow_and_replay() {
        let mut t = T::new();
        t.fresh().typ("a");
        assert!(t.key(VK_S, false) && t.key(VK_S, true), "phím bị thay thì nhả cũng bị chặn");
        assert!(!t.key(VK_B, false) && !t.key(VK_B, true), "phím đi qua thì nhả cũng đi qua");

        t.fresh().typ("a");
        t.0.host.pending = true;
        t.0.host.replays = 0;
        assert!(t.key(VK_B, false) && t.key(VK_B, true), "đang chờ phát: phím được phát lại");
        assert!(t.key(VK_LSHIFT, false), "đang chờ phát: Shift cũng được phát lại");
        t.key(VK_LSHIFT, true);
        t.0.host.pending = false;
        assert_eq!(t.0.host.replays, 4);
        assert_eq!(t.field(), "ab");
    }

    #[test]
    fn alt_z() {
        let mut t = T::new();
        t.0.s.set_hotkey(hotkey(HK_ALT, VK_Z));
        t.fresh().ctrl_shift();
        assert!(t.enabled(), "Ctrl+Shift không còn bật/tắt");
        t.0.host.replays = 0;
        t.key(VK_LMENU, false);
        assert!(t.key(VK_Z, false) && t.key(VK_Z, true));
        t.key(VK_LMENU, true);
        assert!(!t.enabled());
        assert_eq!(t.0.host.replays, 2, "chèn phím ảo để app không nhảy lên thanh menu");
        assert_eq!(t.typ("as").field(), "as");
        t.hold(VK_LMENU, |t| {
            t.tap(VK_Z);
        });
        assert!(t.enabled());
        check(&mut t, &[("az", "az")]);
    }

    #[test]
    fn ctrl_space() {
        let mut t = T::new();
        t.0.s.set_hotkey(hotkey(HK_CTRL, VK_SPACE));
        t.fresh().hold(VK_LCONTROL, |t| {
            t.tap(VK_SPACE);
        });
        assert!(!t.enabled());
        assert_eq!(t.field(), "", "Ctrl+Space không chèn dấu cách");
        t.hold(VK_LCONTROL, |t| {
            t.tap(VK_SPACE);
        });
        assert!(t.enabled());
        check(&mut t, &[("as as", "á á")]);
    }

    #[test]
    fn invalid_hotkeys() {
        let s = Settings::new();
        for hk in [hotkey(0, VK_A), hotkey(HK_SHIFT, VK_A), hotkey(HK_CTRL, 0), hotkey(HK_CTRL, VK_RETURN)] {
            s.set_hotkey(hk);
            assert_eq!(s.hotkey(), HOTKEY_DEFAULT);
        }
        assert_eq!(s.hotkey_name(), "Ctrl+Shift");
        s.set_hotkey(hotkey(HK_CTRL | HK_ALT, VK_SPACE));
        assert_eq!(s.hotkey_name(), "Ctrl+Alt+Space");
    }

    #[test]
    fn auto_cap() {
        let mut t = T::new();
        t.opts(OPT_AUTO_CAP);
        check(
            &mut t,
            &[("ddi. ddaau. a b", "đi. Đâu. A b"), ("a.com", "a.com"), ("a.  as", "a.  Á"), ("a. <b", "a.b")],
        );
        assert_eq!(t.fresh().tap(VK_RETURN).typ("vieetj nam").field(), "Việt nam");
        t.fresh().typ("a").hold(VK_LSHIFT, |t| {
            t.tap(VK_OEM_2);
        });
        assert_eq!(t.typ(" b").field(), "a B", "sau dấu ?");
        t.fresh().typ("a.").hold(VK_LSHIFT, |t| {
            t.tap(VK_OEM_7);
        });
        assert_eq!(t.typ(" b").field(), "a. B", "sau dấu chấm và nháy đóng");
        t.fresh().typ("a. ").0.mouse_click();
        assert_eq!(t.typ("b").field(), "a. b", "click chuột thì thôi");
        t.opts(0);
        check(&mut t, &[("a. b", "a. b")]);
    }

    #[test]
    fn auto_restore() {
        let mut t = T::new();
        t.opts(OPT_AUTO_RESTORE);
        check(
            &mut t,
            &[
                ("user data ", "user data "),
                ("tieengs vieetj.", "tiếng việt."),
                ("user", "ủe"),
                ("user.as", "user.á"),
                ("ddc ", "đc "),
                ("ass ", "as "),
            ],
        );
        t.opts(OPT_AUTO_RESTORE | OPT_NO_SPELL);
        check(&mut t, &[("heet ", "hêt ")]);
        t.opts(0);
        check(&mut t, &[("heet ", "hêt ")]);
    }

    #[test]
    fn restore_hotkey() {
        let mut t = T::new();
        t.0.s.set_restore(RESTORE_DEFAULT);
        let alt_shift = |t: &mut T| {
            t.hold(VK_LMENU, |t| {
                t.tap(VK_LSHIFT);
            });
        };
        t.fresh().typ("vieetj");
        alt_shift(&mut t);
        assert_eq!(t.field(), "vieetj");
        assert_eq!(t.typ("s as").field(), "vieetjs á", "hết từ thì gõ dấu lại");
        assert_eq!(t.0.host.mods, 0);
        t.fresh().typ("as ");
        alt_shift(&mut t);
        assert_eq!(t.field(), "á ", "không có từ đang gõ thì không làm gì");
        assert!(t.enabled());
        t.fresh().typ("as");
        t.hold(VK_LMENU, |t| {
            t.tap(VK_LSHIFT).tap(VK_F);
        });
        assert_eq!(t.field(), "á", "bấm thêm phím khác thì thôi");

        t.0.s.set_restore(hotkey(HK_CTRL, VK_SPACE));
        t.fresh().typ("as").hold(VK_LCONTROL, |t| {
            t.tap(VK_SPACE);
            assert_eq!(t.field(), "á", "còn giữ Ctrl thì chưa xóa");
        });
        assert_eq!(t.field(), "as");
        t.0.s.set_restore(hotkey(HK_SHIFT, 0));
        t.fresh().typ("as").tap(VK_LSHIFT);
        assert_eq!(t.field(), "á", "tổ hợp dở dang không có tác dụng");
    }

    #[test]
    fn macros_when_off() {
        let mut t = T::new();
        t.0.s.toggle();
        t.opts(OPT_MACRO | OPT_MACRO_OFF);
        check(&mut t, &[("ko as ", "không as "), ("a. b", "a. b")]);
        t.opts(OPT_MACRO);
        check(&mut t, &[("ko ", "ko ")]);
        t.opts(OPT_MACRO_OFF);
        check(&mut t, &[("ko ", "ko ")]);
    }

    #[test]
    fn func_keys() {
        let mut t = T::new();
        t.0.s.set_func(FUNC_DEFAULT);
        assert!(!t.key(VK_F5, false), "F5 thường đi qua");
        t.key(VK_F5, true);
        t.hold(VK_LCONTROL, |t| {
            assert!(!t.key(VK_F5, false), "Ctrl+F5 đi qua");
            t.key(VK_F5, true);
            t.hold(VK_LSHIFT, |t| {
                t.hold(VK_LMENU, |t| {
                    for (vk, eaten) in [(VK_F5, true), (VK_SPACE, true), (VK_F4, false), (VK_F7, false), (VK_A, false)]
                    {
                        assert_eq!(t.key(vk, false), eaten, "{vk}");
                        assert_eq!(t.key(vk, true), eaten, "{vk}");
                    }
                });
            });
        });
        assert!(t.enabled(), "Ctrl+Shift+Alt+F5 không bật/tắt");
        t.0.s.set_func(FUNC_KEYS);
        assert!(!t.key(VK_F5, false), "không có phím bổ trợ thì không chiếm F5");
    }
}
