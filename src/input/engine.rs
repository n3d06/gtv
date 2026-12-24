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
mod tests;
