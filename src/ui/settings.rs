//! Bảng điều khiển: các ô đổi là áp dụng và lưu ngay. Phần cửa sổ, DPI, sáng/tối nằm ở window.rs.
//!
//! Ô chọn và khung nhóm có theme vẽ chữ màu đen bất kể WM_CTLCOLOR*, nên tự vẽ: ô chọn qua
//! NM_CUSTOMDRAW, khung nhóm vẽ trong WM_PAINT.

use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::SystemServices::{SS_CENTER, SS_CENTERIMAGE, SS_LEFT};
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

use crate::data::{exclude, macros};
use crate::input::engine::{
    HOTKEY_DEFAULT, HOTKEY_PRESETS, OPT_AUTO_UPDATE, OPT_DEFAULT, OPT_MACRO, OPT_OLD_STYLE, OPT_VNI, OPT_W_ALONE,
    SETTINGS,
};
use crate::sys::update::{self, State};
use crate::sys::{autostart, process, wide};
use crate::ui::window::{self, Class, Ctl, Win, pal};
use crate::ui::{list_editor, tray};

const ID_CLOSE: i32 = IDOK;
const ID_EXIT: i32 = 10;
const ID_EXCLUDE: i32 = 11;
const ID_MACROS: i32 = 12;
const ID_DEFAULT: i32 = 13;
const ID_UPDATE: i32 = 14;
const ID_UPDATE_TEXT: i32 = 15;
/// Từ đây trở đi là ô chọn và ô tròn, tự vẽ.
const ID_ENABLE: i32 = 20;
const ID_OLD_STYLE: i32 = 21;
const ID_W_ALONE: i32 = 22;
const ID_MACRO: i32 = 23;
const ID_SOUND: i32 = 24;
const ID_AUTOSTART: i32 = 25;
const ID_AUTO_UPDATE: i32 = 26;
const ID_ADMIN: i32 = 27;
/// + chỉ số trong HOTKEY_PRESETS.
const ID_HK: i32 = 40;
const ID_TELEX: i32 = 50;
const ID_VNI: i32 = 51;

const GROUP: u32 = WS_GROUP | WS_TABSTOP;
const CHECK: u32 = BS_CHECKBOX as u32 | GROUP;
const PUSH: u32 = BS_PUSHBUTTON as u32 | GROUP;
const RADIO: u32 = BS_AUTORADIOBUTTON as u32;
const LABEL: u32 = SS_LEFT | SS_CENTERIMAGE | WS_GROUP;

const fn ctl(class: Class, text: &'static str, style: u32, id: i32, rect: [i32; 4]) -> Ctl {
    Ctl { class, text, style, id, rect }
}

/// Thứ tự trong bảng là thứ tự Tab. Ô dài chiếm cả dòng, ô ngắn xếp hai cột.
/// Chữ trên hai nút danh sách có thêm số mục, đặt trong `refresh`.
static CTLS: [Ctl; 22] = [
    ctl(Class::Button, "Đóng", BS_DEFPUSHBUTTON as u32 | GROUP, ID_CLOSE, [378, 14, 122, 30]),
    ctl(Class::Button, "Thoát", PUSH, ID_EXIT, [378, 52, 122, 30]),
    ctl(Class::Button, "Bật gõ tiếng Việt", CHECK, ID_ENABLE, [26, 30, 320, 22]),
    ctl(Class::Static, "Phím chuyển:", LABEL, 60, [26, 60, 82, 22]),
    ctl(Class::Button, "Ctrl+Shift", RADIO | GROUP, ID_HK, [110, 60, 84, 22]),
    ctl(Class::Button, "Alt+Z", RADIO, ID_HK + 1, [196, 60, 62, 22]),
    ctl(Class::Button, "Ctrl+Space", RADIO, ID_HK + 2, [260, 60, 96, 22]),
    ctl(Class::Static, "Kiểu gõ:", LABEL, 61, [26, 124, 82, 22]),
    ctl(Class::Button, "Telex", RADIO | GROUP, ID_TELEX, [110, 124, 84, 22]),
    ctl(Class::Button, "VNI", RADIO, ID_VNI, [196, 124, 62, 22]),
    ctl(Class::Button, "Đặt dấu kiểu cũ (hòa, khỏe, thúy)", CHECK, ID_OLD_STYLE, [26, 148, 330, 22]),
    ctl(Class::Button, "Gõ w thành ư", CHECK, ID_W_ALONE, [26, 172, 164, 22]),
    ctl(Class::Button, "Bật gõ tắt", CHECK, ID_MACRO, [194, 172, 164, 22]),
    ctl(Class::Button, "Âm báo khi bật/tắt", CHECK, ID_SOUND, [26, 196, 164, 22]),
    ctl(Class::Button, "Tự kiểm tra cập nhật", CHECK, ID_AUTO_UPDATE, [194, 196, 164, 22]),
    ctl(Class::Button, "Khởi động cùng Windows", CHECK, ID_AUTOSTART, [26, 220, 164, 22]),
    ctl(Class::Button, "Chạy với quyền admin", CHECK, ID_ADMIN, [194, 220, 164, 22]),
    ctl(Class::Static, "", SS_CENTER | WS_GROUP, ID_UPDATE_TEXT, [372, 176, 134, 38]),
    ctl(Class::Button, "Kiểm tra cập nhật", PUSH, ID_UPDATE, [378, 218, 122, 30]),
    ctl(Class::Button, "", PUSH, ID_EXCLUDE, [12, 262, 196, 30]),
    ctl(Class::Button, "", PUSH, ID_MACROS, [216, 262, 150, 30]),
    ctl(Class::Button, "Mặc định", PUSH, ID_DEFAULT, [378, 262, 122, 30]),
];

/// Khung nhóm: tiêu đề, x, y, rộng, cao.
const GROUPS: [(&str, [i32; 4]); 2] = [("Điều khiển", [12, 6, 354, 88]), ("Tùy chọn", [12, 100, 354, 150])];

static WIN: Win = Win::new(&CTLS, (512, 304), None, None);

fn set_check(id: i32, on: bool) {
    window::send(WIN.item(id), BM_SETCHECK, if on { BST_CHECKED } else { BST_UNCHECKED } as WPARAM, 0);
}

/// Hai dòng phía trên nút cập nhật: tình trạng rồi số phiên bản. Có bản mới thì nút thành nút tải.
fn refresh_update() {
    let st = update::state();
    let (what, ver) = match st {
        State::Checking => ("Đang kiểm tra", update::VERSION.to_owned()),
        State::Latest => ("Đã là bản mới nhất", update::VERSION.to_owned()),
        State::Newer => ("Có bản mới", update::latest()),
        State::Error => ("Không kiểm tra được", update::VERSION.to_owned()),
        State::Idle => ("Phiên bản", update::VERSION.to_owned()),
    };
    WIN.set_item_text(ID_UPDATE_TEXT, &format!("{what}\n{ver}"));
    WIN.set_item_text(ID_UPDATE, if st == State::Newer { "Tải bản mới" } else { "Kiểm tra cập nhật" });
    WIN.enable(ID_UPDATE, st != State::Checking);
}

pub fn refresh() {
    if !WIN.is_open() {
        return;
    }
    let opts = SETTINGS.options();
    WIN.set_item_text(ID_EXCLUDE, &format!("Danh sách app loại trừ ({})", exclude::count()));
    WIN.set_item_text(ID_MACROS, &format!("Danh sách gõ tắt ({})", macros::count()));
    set_check(ID_ENABLE, SETTINGS.enabled());
    for (i, p) in HOTKEY_PRESETS.iter().enumerate() {
        set_check(ID_HK + i as i32, p.0 == SETTINGS.hotkey());
    }
    set_check(ID_TELEX, opts & OPT_VNI == 0);
    set_check(ID_VNI, opts & OPT_VNI != 0);
    set_check(ID_OLD_STYLE, opts & OPT_OLD_STYLE != 0);
    set_check(ID_W_ALONE, opts & OPT_W_ALONE != 0);
    WIN.enable(ID_W_ALONE, opts & OPT_VNI == 0); // chỉ có nghĩa với Telex
    set_check(ID_MACRO, opts & OPT_MACRO != 0);
    set_check(ID_SOUND, tray::sound());
    set_check(ID_AUTOSTART, autostart::enabled());
    set_check(ID_AUTO_UPDATE, opts & OPT_AUTO_UPDATE != 0);
    set_check(ID_ADMIN, process::is_elevated());
    refresh_update();
}

/// Khung nhóm bo góc, tiêu đề nằm đè lên cạnh trên như groupbox.
fn paint(w: HWND) {
    let s = |v| WIN.scale(v);
    unsafe {
        let mut ps = std::mem::zeroed();
        let dc = BeginPaint(w, &mut ps);
        let pen = CreatePen(PS_SOLID, 1, pal().border);
        let op = SelectObject(dc, pen);
        let ob = SelectObject(dc, GetStockObject(NULL_BRUSH));
        let of = SelectObject(dc, WIN.bold());
        SetBkMode(dc, OPAQUE as i32);
        SetBkColor(dc, pal().bg);
        SetTextColor(dc, pal().text);
        for (title, [x, y, gw, gh]) in GROUPS {
            let top = s(y + 8);
            let tx = s(x + 12);
            RoundRect(dc, s(x), top, s(x + gw), s(y + gh), s(8), s(8));
            let t = wide(title);
            let len = t.len() as i32 - 1;
            let mut sz = SIZE { cx: 0, cy: 0 };
            GetTextExtentPoint32W(dc, t.as_ptr(), len, &mut sz);
            let r = RECT {
                left: tx - s(4),
                right: tx + sz.cx + s(4),
                top: top - sz.cy / 2,
                bottom: top - sz.cy / 2 + sz.cy,
            };
            ExtTextOutW(dc, tx, r.top, ETO_OPAQUE, &r, t.as_ptr(), len as u32, null_mut());
        }
        SelectObject(dc, of);
        SelectObject(dc, ob);
        SelectObject(dc, op);
        DeleteObject(pen);
        EndPaint(w, &ps);
    }
}

/// Pha `a` về phía `b` theo `step` phần mười.
fn mix(a: u32, b: u32, step: u32) -> u32 {
    let ch = |s: u32| (((a >> s & 0xFF) * (10 - step) + (b >> s & 0xFF) * step) / 10) << s;
    ch(0) | ch(8) | ch(16)
}

/// Segoe Fluent Icons (Windows 11, ô bo góc), máy không có thì Segoe MDL2 Assets (Windows 10).
fn icon_font(dc: HDC, px: i32) -> HFONT {
    let make = |face| unsafe { CreateFontW(-px, 0, 0, 0, 0, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, 0, 0, face) };
    let font = make(w!("Segoe Fluent Icons"));
    let mut face = [0u16; 32];
    let n = unsafe {
        let old = SelectObject(dc, font);
        let n = GetTextFaceW(dc, face.len() as i32, face.as_mut_ptr());
        SelectObject(dc, old);
        n
    };
    if String::from_utf16_lossy(&face[..(n.max(1) - 1) as usize]) == "Segoe Fluent Icons" {
        return font;
    }
    unsafe { DeleteObject(font) };
    make(w!("Segoe MDL2 Assets"))
}

/// Ô chọn/ô tròn vẽ bằng glyph của font biểu tượng, tô màu nhấn của Windows như Windows 11.
fn draw_check(cd: &NMCUSTOMDRAW) -> LRESULT {
    if cd.dwDrawStage != CDDS_PREPAINT {
        return CDRF_DODEFAULT as LRESULT;
    }
    let h = cd.hdr.hwndFrom;
    let kind = unsafe { GetWindowLongW(h, GWL_STYLE) } & BS_TYPEMASK;
    let radio = kind == BS_RADIOBUTTON || kind == BS_AUTORADIOBUTTON;
    let checked = window::send(h, BM_GETCHECK, 0, 0) == BST_CHECKED as LRESULT;
    let st = cd.uItemState;
    let disabled = st & CDIS_DISABLED != 0;
    // Rê chuột thì nhạt bớt, bấm giữ thì nhạt thêm, như ô chọn của Windows 11.
    let fade = if disabled {
        0
    } else if st & CDIS_SELECTED != 0 {
        2
    } else if st & CDIS_HOT != 0 {
        1
    } else {
        0
    };
    let (fill, mark) = match (disabled, window::dark()) {
        (true, _) => (pal().dim, pal().bg),
        (false, true) => (mix(window::accent(), pal().bg, fade), 0),
        (false, false) => (mix(window::accent(), pal().bg, fade), 0xFFFFFF),
    };
    let outline = mix(pal().dim, pal().text, fade);
    let size = WIN.scale(13); // bằng ô chọn gốc của Windows ở 96 DPI
    let tick = size * 3 / 4;
    // Glyph tô kín nhỏ hơn glyph viền: vẽ cả viền cùng màu để ô đã chọn bằng ô trống.
    let glyphs: &[(char, u32, i32)] = match (radio, checked) {
        (false, false) => &[('\u{E739}', outline, size)],
        (false, true) => &[('\u{E739}', fill, size), ('\u{E73B}', fill, size), ('\u{E73E}', mark, tick)],
        (true, false) => &[('\u{ECCA}', outline, size)],
        (true, true) => &[('\u{ECCA}', fill, size), ('\u{EA3B}', fill, size), ('\u{E915}', mark, size)],
    };
    let rc = cd.rc;
    unsafe {
        FillRect(cd.hdc, &rc, window::bg_brush());
        SetBkMode(cd.hdc, TRANSPARENT as i32);
        let top = rc.top + (rc.bottom - rc.top - size) / 2;
        let bx = RECT { left: rc.left, top, right: rc.left + size, bottom: top + size };
        let of = SelectObject(cd.hdc, WIN.font());
        for &(g, color, px) in glyphs {
            let font = icon_font(cd.hdc, px);
            SelectObject(cd.hdc, font);
            let mut s = [g as u16];
            let mut r = bx;
            SetTextColor(cd.hdc, color);
            DrawTextW(cd.hdc, s.as_mut_ptr(), 1, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
            SelectObject(cd.hdc, WIN.font());
            DeleteObject(font);
        }

        let mut text = wide(&window::text_of(h));
        let len = text.len() as i32 - 1;
        SetTextColor(cd.hdc, if disabled { pal().dim } else { pal().text });
        let mut tr = RECT { left: bx.right + WIN.scale(6), ..rc };
        DrawTextW(cd.hdc, text.as_mut_ptr(), len, &mut tr, DT_SINGLELINE | DT_VCENTER | DT_LEFT);
        if st & CDIS_FOCUS != 0 && window::send(h, WM_QUERYUISTATE, 0, 0) as u32 & UISF_HIDEFOCUS == 0 {
            let mut fr = tr;
            DrawTextW(cd.hdc, text.as_mut_ptr(), len, &mut fr, DT_SINGLELINE | DT_CALCRECT);
            OffsetRect(&mut fr, 0, (tr.top + tr.bottom) / 2 - (fr.top + fr.bottom) / 2);
            InflateRect(&mut fr, WIN.scale(2), 1);
            SetTextColor(cd.hdc, pal().text);
            DrawFocusRect(cd.hdc, &fr);
        }
        SelectObject(cd.hdc, of);
    }
    CDRF_SKIPDEFAULT as LRESULT
}

fn flip(bit: u32) {
    tray::set_options(SETTINGS.options() ^ bit);
}

fn on_command(id: i32) {
    if (ID_HK..ID_HK + HOTKEY_PRESETS.len() as i32).contains(&id) {
        tray::set_hotkey(HOTKEY_PRESETS[(id - ID_HK) as usize].0);
        return;
    }
    match id {
        ID_CLOSE | IDCANCEL => return WIN.close(),
        ID_EXIT => return tray::quit(),
        ID_ENABLE => return SETTINGS.toggle(), // WM_GTV_STATE sẽ cập nhật ô
        ID_ADMIN => return tray::switch_admin(),
        ID_EXCLUDE => return list_editor::show(list_editor::Kind::Exclude, WIN.hwnd()),
        ID_MACROS => return list_editor::show(list_editor::Kind::Macro, WIN.hwnd()),
        ID_UPDATE if update::state() == State::Newer => return update::open_page(),
        ID_UPDATE => return tray::check_update(),
        ID_TELEX => tray::set_options(SETTINGS.options() & !OPT_VNI),
        ID_VNI => tray::set_options(SETTINGS.options() | OPT_VNI),
        ID_OLD_STYLE => flip(OPT_OLD_STYLE),
        ID_W_ALONE => flip(OPT_W_ALONE),
        ID_MACRO => flip(OPT_MACRO),
        ID_AUTO_UPDATE => flip(OPT_AUTO_UPDATE),
        ID_SOUND => tray::set_sound(!tray::sound()),
        ID_AUTOSTART => autostart::set(!autostart::enabled()),
        ID_DEFAULT => {
            tray::set_hotkey(HOTKEY_DEFAULT);
            tray::set_options(OPT_DEFAULT);
            tray::set_sound(true);
        }
        _ => {}
    }
    refresh();
}

extern "system" fn proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(r) = WIN.handle(msg, wp, lp) {
        return r;
    }
    match msg {
        WM_COMMAND => {
            if (wp >> 16) as u32 == BN_CLICKED {
                on_command((wp & 0xFFFF) as i32);
            }
            0
        }
        WM_NOTIFY => {
            let cd = unsafe { &*(lp as *const NMCUSTOMDRAW) };
            if cd.hdr.code == NM_CUSTOMDRAW && cd.hdr.idFrom >= ID_ENABLE as usize { draw_check(cd) } else { 0 }
        }
        WM_PAINT => {
            paint(w);
            0
        }
        _ => unsafe { DefWindowProcW(w, msg, wp, lp) },
    }
}

pub fn show() {
    let title = if process::is_elevated() { "gotiengviet (admin)" } else { "gotiengviet" };
    if WIN.create(w!("GotiengvietSettings"), Some(proc), title, null_mut()) {
        refresh();
        WIN.show(ID_CLOSE);
    }
}

/// Tab, Enter, Esc trong bảng điều khiển và các cửa sổ danh sách.
pub fn dialog_message(msg: &MSG) -> bool {
    list_editor::dialog_message(msg) || WIN.dialog_message(msg)
}
