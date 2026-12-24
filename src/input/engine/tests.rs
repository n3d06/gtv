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
    sheet: bool,
    fixes: Vec<Fix>,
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
            _ if us_char(vk, false).is_some() => self.field.extend(us_char(vk, self.mods & SHIFT != 0)),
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
        self.field.extend(charset::encode(r.charset, &r.text).chars());
        self.fixes.push(r.fix);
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
    fn expand(&self, word: &str) -> Option<Expansion> {
        let text = match word {
            "ko" => "không".into(),
            "k2" => "khóa 2".into(),
            "2a1" => "lớp 2A1".into(),
            "vn" => "Cộng hòa xã hội chủ nghĩa Việt Nam độc lập".into(),
            _ => return None,
        };
        Some(Expansion { text, vars: None })
    }
    fn is_sheet(&self, _: HWND) -> bool {
        self.sheet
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
                b'0'..=b'9' => self.tap(c as u16),
                b'A'..=b'Z' => self.hold(VK_LSHIFT, |t| {
                    t.tap(c as u16);
                }),
                b'a'..=b'z' => self.tap(c.to_ascii_uppercase() as u16),
                _ => {
                    let key = |shift| (0..256).find(|&vk| us_char(vk, shift) == Some(c as char));
                    match key(false) {
                        Some(vk) => self.tap(vk),
                        None => self.hold(VK_LSHIFT, |t| {
                            t.tap(key(true).unwrap());
                        }),
                    }
                }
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
    assert_eq!(t.field(), "a!", "Shift+số không làm dấu");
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
fn macros_with_digits() {
    let cases = [
        ("k2 ", "khóa 2 "),
        ("a k2 ", "a khóa 2 "),
        ("k2<2 ", "khóa 2 "),
        ("k23< ", "khóa 2 "),
        ("k2b< ", "khóa 2 "),
        ("k2<o ", "không "),
        ("k22 ", "k22 "),
        ("ak2 ", "ak2 "),
        ("k 2 ", "k 2 "),
        ("2ko ", "2không "),
    ];
    let mut t = T::new();
    for vni in [0, OPT_VNI] {
        t.opts(OPT_MACRO | vni);
        check(&mut t, &cases);
    }
    t.opts(OPT_MACRO);
    check(&mut t, &[("2a1.", "lớp 2A1.")]);
    assert_eq!(t.fresh().typ("k").tap(VK_NUMPAD2).field(), "k");
    t.0.host.field.push('2');
    assert_eq!(t.typ(" ").field(), "khóa 2 ", "phím số bên phải");
}

#[test]
fn select_fix_not_in_sheets() {
    let mut t = T::new();
    t.0.host.win.fix = Fix::Select;
    t.typ("as");
    t.0.host.sheet = true;
    t.typ(" as");
    assert_eq!(t.0.host.fixes, [Fix::Select, Fix::Pad]);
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
    check(&mut t, &[("ddi. ddaau. a b", "đi. Đâu. A b"), ("a.com", "a.com"), ("a.  as", "a.  Á"), ("a. <b", "a.b")]);
    assert_eq!(t.fresh().tap(VK_RETURN).typ("vieetj nam").field(), "Việt nam");
    t.fresh().typ("a").hold(VK_LSHIFT, |t| {
        t.tap(VK_OEM_2);
    });
    assert_eq!(t.typ(" b").field(), "a? B", "sau dấu ?");
    t.fresh().typ("a.").hold(VK_LSHIFT, |t| {
        t.tap(VK_OEM_7);
    });
    assert_eq!(t.typ(" b").field(), "a.\" B", "sau dấu chấm và nháy đóng");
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
                for (vk, eaten) in [(VK_F5, true), (VK_SPACE, true), (VK_F4, true), (VK_F10, false), (VK_A, false)] {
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

#[test]
fn methods_keep_old_bits() {
    for (opts, method) in [(OPT_W_ALONE, 0), (OPT_VNI, 1), (0, 4), (OPT_VNI | OPT_W_ALONE, 1)] {
        assert_eq!(method_of(opts), method);
    }
    for method in 0..methods::NAMES.len() {
        let opts = with_method(OPT_MACRO | OPT_VNI | OPT_METHOD, method);
        assert_eq!((method_of(opts), opts & OPT_MACRO), (method, OPT_MACRO));
    }
}

#[test]
fn viqr_marks_and_macros() {
    let mut t = T::new();
    t.opts(with_method(OPT_MACRO | OPT_AUTO_CAP, 2));
    check(
        &mut t,
        &[
            ("Vie^.t Nam", "Việt Nam"),
            ("ho.c bai", "học bai"),
            ("ho.c\\. bai", "học. Bai"),
            ("ko.", "kọ"),
            ("vn.", "Cộng hòa xã hội chủ nghĩa Việt Nam độc lập."),
            ("a\\? b", "a? B"),
        ],
    );
}

#[test]
fn legacy_charsets() {
    let mut t = T::new();
    t.opts(OPT_MACRO);
    for (cs, cases) in [
        (1, [("tieesng", "tieáng"), ("ees<", ""), ("tieesng <<<<", "ti"), ("ko ", "khoâng "), ("ddaauf", "ñaàu")]),
        (
            2,
            [
                ("tieesng", "tiÕng"),
                ("ees<", ""),
                ("tieesng <<<<", "ti"),
                ("ko ", "kh«ng "),
                ("dduwowngf", "®\u{AD}êng"),
            ],
        ),
        (3, [("tieesng", "tiê\u{301}ng"), ("ees<", ""), ("tieesng <<<<", "ti"), ("ko ", "không "), ("as", "a\u{301}")]),
    ] {
        t.0.s.set_charset(Pick::Typing, cs);
        check(&mut t, &cases);
    }
}
