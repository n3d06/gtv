//! Quyết định chặn hay cho phím đi qua, chạy ngay trong callback hook: muốn thay chữ thì
//! phím gốc phải bị chặn trước khi tới app.
//!
//! Khi còn lần phát chưa đi qua hook, mọi sự kiện khác (kể cả nhả phím, Shift, Ctrl) được
//! phát lại phía sau qua cùng hàng đợi để app nhận đúng thứ tự.

use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering::Relaxed};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use crate::input::emit::{KeyIn, Req};
use crate::input::telex::Telex;

pub const WM_GTV_STATE: u32 = WM_APP + 2;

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

/// Phím tắt gói trong một số: (phím bổ trợ << 16) | vk; vk = 0 là chỉ phím bổ trợ.
pub const HK_CTRL: u32 = 1;
pub const HK_SHIFT: u32 = 2;
pub const HK_ALT: u32 = 4;
pub const HK_WIN: u32 = 8;

pub const fn hotkey(mods: u32, vk: u16) -> u32 {
    (mods << 16) | vk as u32
}

pub const HOTKEY_DEFAULT: u32 = hotkey(HK_CTRL | HK_SHIFT, 0);
pub const HOTKEY_PRESETS: [(u32, &str); 3] =
    [(HOTKEY_DEFAULT, "Ctrl+Shift"), (hotkey(HK_ALT, b'Z' as u16), "Alt+Z"), (hotkey(HK_CTRL, VK_SPACE), "Ctrl+Space")];

/// Phím tắt chỉ có phím bổ trợ cần từ 2 phím; có phím thường thì cần Ctrl, Alt hoặc Win.
pub fn hotkey_valid(hk: u32) -> bool {
    let mods = hk >> 16;
    if mods & !(HK_CTRL | HK_SHIFT | HK_ALT | HK_WIN) != 0 {
        return false;
    }
    if hk & 0xFFFF != 0 { mods & (HK_CTRL | HK_ALT | HK_WIN) != 0 } else { mods.count_ones() >= 2 }
}

pub const OPT_OLD_STYLE: u32 = 1;
pub const OPT_W_ALONE: u32 = 2;
pub const OPT_MACRO: u32 = 4;
pub const OPT_AUTO_UPDATE: u32 = 8;
pub const OPT_VNI: u32 = 16;
pub const OPT_ALL: u32 = OPT_OLD_STYLE | OPT_W_ALONE | OPT_MACRO | OPT_AUTO_UPDATE | OPT_VNI;
pub const OPT_DEFAULT: u32 = OPT_MACRO | OPT_AUTO_UPDATE;

/// Cài đặt luồng giao diện đặt, luồng hook đọc ở phím kế tiếp.
pub struct Settings {
    enabled: AtomicBool,
    hotkey: AtomicU32,
    options: AtomicU32,
}

pub static SETTINGS: Settings = Settings::new();
static NOTIFY: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());

/// Cửa sổ nhận `WM_GTV_STATE` khi bật/tắt.
pub fn set_notify(w: HWND) {
    NOTIFY.store(w, Relaxed);
}

impl Settings {
    pub const fn new() -> Self {
        Self { enabled: AtomicBool::new(true), hotkey: AtomicU32::new(HOTKEY_DEFAULT), options: AtomicU32::new(0) }
    }

    pub fn enabled(&self) -> bool {
        self.enabled.load(Relaxed)
    }

    pub fn toggle(&self) {
        self.enabled.fetch_xor(true, Relaxed);
        let w = NOTIFY.load(Relaxed);
        if !w.is_null() {
            unsafe { PostMessageW(w, WM_GTV_STATE, 0, 0) };
        }
    }

    pub fn hotkey(&self) -> u32 {
        self.hotkey.load(Relaxed)
    }

    pub fn set_hotkey(&self, hk: u32) {
        if hotkey_valid(hk) {
            self.hotkey.store(hk, Relaxed);
        }
    }

    pub fn hotkey_name(&self) -> &'static str {
        let hk = self.hotkey();
        HOTKEY_PRESETS.iter().find(|p| p.0 == hk).unwrap_or(&HOTKEY_PRESETS[0]).1
    }

    pub fn options(&self) -> u32 {
        self.options.load(Relaxed)
    }

    pub fn set_options(&self, opts: u32) {
        self.options.store(opts & OPT_ALL, Relaxed);
    }
}

/// Cửa sổ đang nhận phím.
#[derive(Clone, Copy, Default)]
pub struct Window {
    /// Quyền thường không gửi được phím vào cửa sổ quyền admin (UIPI).
    pub blocked: bool,
    /// Thanh địa chỉ, ô có gợi ý bôi đen: Backspace đầu chỉ xóa phần bôi đen.
    pub pad: bool,
    /// App loại trừ (thường là game): không gõ, không nhận phím tắt bật/tắt.
    pub excluded: bool,
}

/// Những gì engine cần từ hệ thống; test thay bằng bản giả.
pub trait Host {
    fn caps_lock(&self) -> bool;
    fn pending(&self) -> bool;
    fn push(&mut self, r: Req) -> bool;
    fn window(&self, w: HWND) -> Window;
    /// Phím số hàng trên có ra đúng chữ số không (AZERTY ra é, è, à khi không giữ Shift).
    fn types_digit(&self, vk: u16, w: HWND) -> bool;
    fn expand(&self, word: &str) -> Option<String>;
}

#[derive(Clone, Copy, Default)]
pub struct Key {
    pub vk: u16,
    pub scan: u16,
    pub up: bool,
    pub extended: bool,
}

pub struct Engine<H> {
    pub host: H,
    s: &'static Settings,
    tx: Telex,
    fg: Option<HWND>,
    win: Window,
    /// Đang giữ đúng tổ hợp phím tắt chỉ có phím bổ trợ, chưa có phím nào khác.
    combo: bool,
    caps: bool,
    caps_down: bool,
    was_enabled: bool,
    mouse_reset: bool,
    /// Chặn lúc nhấn thì chặn luôn lúc nhả.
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

fn is_modifier(vk: u16) -> bool {
    hk_bit(vk) != 0
        || matches!(vk, VK_CAPITAL | VK_NUMLOCK | VK_SCROLL)
        || (VK_VOLUME_MUTE..=VK_LAUNCH_APP2).contains(&vk)
}

/// Phím chèn đúng một ký tự, Backspace một lần là xóa được.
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

/// Phím kết thúc chữ tắt: dấu cách, dấu câu, Enter, Tab (không tính chữ số).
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
            combo: false,
            caps,
            caps_down: false,
            was_enabled: s.enabled(),
            mouse_reset: false,
            swallowed: [false; 256],
        }
    }

    /// Click có thể dời con trỏ văn bản: bỏ từ đang gõ ở phím kế tiếp.
    pub fn mouse_click(&mut self) {
        self.mouse_reset = true;
        self.combo = false; // Ctrl+Shift+click (chọn, kéo) không phải phím tắt
    }

    /// Hook vừa cài lại: bỏ từ đang gõ, xét lại cửa sổ, đọc lại Caps Lock.
    pub fn resume(&mut self) {
        self.caps = self.host.caps_lock();
        self.caps_down = false;
        self.fg = None;
        self.combo = false;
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

    /// Phím tắt chỉ có phím bổ trợ: nhấn đủ rồi nhả, không kèm phím nào khác.
    fn track_mod_hotkey(&mut self, k: Key, mods: u32) {
        let hk = self.s.hotkey();
        if hk & 0xFFFF != 0 {
            return;
        }
        let bit = hk_bit(k.vk);
        if !k.up {
            self.combo = bit != 0 && hk_mods(mods) | bit == hk >> 16;
        } else if bit != 0 && self.combo {
            self.combo = false;
            self.toggle();
        }
    }

    fn is_key_hotkey(&self, vk: u16, mods: u32) -> bool {
        let hk = self.s.hotkey();
        hk & 0xFFFF != 0 && vk as u32 == hk & 0xFFFF && hk_mods(mods) == hk >> 16
    }

    fn key_in(k: Key) -> KeyIn {
        let flags = if k.extended { KEYEVENTF_EXTENDEDKEY } else { 0 } | if k.up { KEYEVENTF_KEYUP } else { 0 };
        KeyIn { vk: k.vk, scan: k.scan, flags }
    }

    fn replay_if_pending(&mut self, k: Key) -> bool {
        self.host.pending() && !self.win.blocked && self.host.push(Req { key: Some(Self::key_in(k)), ..Req::default() })
    }

    /// Chặn phím thường của tổ hợp thì app thấy Alt/Win nhấn rồi nhả trơn và mở thanh menu
    /// hoặc Start; chèn một phím ảo để tránh.
    fn mask_alt_win(&mut self) {
        for flags in [0, KEYEVENTF_KEYUP] {
            self.host.push(Req { key: Some(KeyIn { vk: 0xE8, scan: 0, flags }), ..Req::default() });
        }
    }

    /// Từ vừa gõ là chữ tắt: xóa nó, gửi nội dung rồi phát lại phím kết thúc.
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
        let req = Req { backspaces: word.chars().count(), text, key: Some(Self::key_in(k)), pad: self.win.pad };
        if !self.host.push(req) {
            return false;
        }
        self.tx.reset();
        true
    }

    /// `true` nếu chặn phím.
    pub fn key(&mut self, k: Key, mods: u32, fg: HWND) -> bool {
        // Danh sách loại trừ đổi thì khay gỡ/cài lại hook, resume() xóa fg nên cũng xét lại.
        if self.fg != Some(fg) {
            self.fg = Some(fg);
            self.win = self.host.window(fg);
            self.tx.reset();
            self.combo = false;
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
            return self.replay_if_pending(k);
        }
        if let Some(s) = self.swallowed.get_mut(vk as usize) {
            *s = false; // lần nhả trước có thể đã bị mất
        }
        if !self.win.excluded && self.is_key_hotkey(vk, mods) {
            self.toggle();
            if (self.s.hotkey() >> 16) & (HK_ALT | HK_WIN) != 0 {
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

        let shift = mods & SHIFT != 0;
        let edit = if !enabled || self.win.blocked || self.win.excluded || mods & (CTRL | ALT | WIN) != 0 {
            self.tx.reset();
            None
        } else if vk == VK_BACK {
            self.tx.backspace()
        } else if (VK_A..=VK_Z).contains(&vk) {
            // Caps Lock có thể đổi mà hook không thấy (màn hình khóa, Shift tắt Caps, app khác
            // chặn): đọc lại trạng thái thật, trừ khi còn phím chờ phát lại.
            if !self.host.pending() {
                self.caps = self.host.caps_lock();
            }
            let c = vk as u8 as char;
            self.tx.key(if shift ^ self.caps { c } else { c.to_ascii_lowercase() })
        } else if self.tx.vni && (VK_0..=VK_9).contains(&vk) && !shift && self.host.types_digit(vk, fg) {
            self.tx.key(vk as u8 as char) // số hàng trên; Shift+số là ký hiệu
        } else if self.expand_macro(k) {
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
        let pad = self.win.pad && e.backspaces > 0;
        if self.host.push(Req { backspaces: e.backspaces, text: e.text, key: None, pad }) {
            return self.swallow(vk);
        }
        self.tx.reset(); // hàng đợi đầy: bỏ từ đang gõ, cho phím gốc đi qua
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ô văn bản và "hệ thống" mô phỏng: lệnh phát áp thẳng lên ô, phím engine cho đi qua
    /// thì app tự gõ ra chữ.
    #[derive(Default)]
    struct Fake {
        field: Vec<char>,
        mods: u32,
        caps: bool,
        pending: bool,
        replays: usize,
        win: Window,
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
        fn types_digit(&self, _: u16, _: HWND) -> bool {
            true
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

        /// Một sự kiện phím; `true` nếu engine chặn.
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

        /// '<' Backspace, chữ hoa thì giữ Shift.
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

        /// Ca mới: Esc kết thúc từ đang gõ, xóa ô.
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
                ("bawts <f", "bằt"),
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
        t.fresh().0.host.caps = true; // Caps đổi mà hook không thấy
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
        t.0.resume(); // như khi khay cài lại hook: xét lại cửa sổ
        assert_eq!(t.fresh().typ("as").field(), "as", "app loại trừ: không gõ dấu");
        t.ctrl_shift();
        assert!(t.enabled(), "app loại trừ: phím tắt không bật/tắt");
        t.0.host.win = Window { blocked: true, ..Window::default() };
        t.0.resume();
        assert_eq!(t.fresh().typ("as").field(), "as", "cửa sổ admin: không gõ dấu");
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
        for hk in [hotkey(0, VK_A), hotkey(HK_SHIFT, VK_A), hotkey(HK_CTRL, 0)] {
            s.set_hotkey(hk);
            assert_eq!(s.hotkey(), HOTKEY_DEFAULT);
        }
    }
}
