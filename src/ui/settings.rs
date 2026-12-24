//! Theme vẽ chữ khung nhóm, và chữ ô chọn khi nền tối, màu đen bất kể WM_CTLCOLOR*, nên tự vẽ.
//! Mục nào bộ gõ chưa làm được thì để mờ, trạng thái đánh dấu nói đúng cách nó đang chạy.

use std::ptr::null_mut;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::SystemServices::{SS_CENTERIMAGE, SS_LEFT, SS_RIGHT};
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::OpenThemeDataForDpi;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_BACK, VK_DELETE};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

use crate::input::engine::{self, *};
use crate::input::hook;
use crate::sys::update::{self, State};
use crate::sys::{autostart, process, wide};
use crate::ui::window::{self, Class, Ctl, Win, ctl, pal};
use crate::ui::{list_editor, tray};

const ID_CLOSE: i32 = IDOK;
const ID_EXIT: i32 = 10;
const ID_DEFAULT: i32 = 11;
const ID_SAVE: i32 = 12;
const ID_CHARSET: i32 = 13;
const ID_METHOD: i32 = 14;

// Từ đây trở đi là các mục tự vẽ.
const ID_DRAWN: i32 = 20;
const ID_HOME: i32 = 20;
const ID_TAB: i32 = 21;

// Mỗi tab một trăm số: tab 0 là 100..200.
const ID_NEW_STYLE: i32 = 100;
const ID_FREE_MARK: i32 = 101;
const ID_FJWZ: i32 = 102;
const ID_AUTO_CAP: i32 = 103;
const ID_CLIPBOARD: i32 = 104;
const ID_AUTO_RESTORE: i32 = 106;
const ID_SELECT: i32 = 108;
const ID_MACRO_OFF: i32 = 112;
const ID_SPELL: i32 = 105;
const ID_US_ONLY: i32 = 107;
const ID_PAD: i32 = 109;
const ID_MACRO: i32 = 110;
const ID_MACROS: i32 = 111;
const ID_HK_MOD: i32 = 200;
const ID_HK_KEY: i32 = 204;
const ID_RESTORE_KEY: i32 = 208;
const ID_RESTORE_MOD: i32 = 214;
const ID_FUNC_MOD: i32 = 210;
const ID_FUNC: i32 = 220; // ID_FUNC + 1 là F1
const ID_FUNC_CHARSET: i32 = 240;
const ID_ADMIN: i32 = 300;
const ID_AUTOSTART: i32 = 301;
const ID_SHOW_PANEL: i32 = 302;
const ID_SOUND: i32 = 303;
const ID_VIETNAMESE: i32 = 304;
const ID_SEND_KEYS: i32 = 305;
const ID_METRO: i32 = 306;
const ID_EXCLUDE: i32 = 308;
const ID_AUTO_UPDATE: i32 = 310;
const ID_UPDATE: i32 = 311;
const ID_EXCLUDES: i32 = 312;

const GROUP: u32 = WS_GROUP | WS_TABSTOP;
const CHECK: u32 = BS_CHECKBOX as u32 | GROUP;
const PUSH: u32 = BS_PUSHBUTTON as u32 | GROUP;
const TAB: u32 = BS_AUTORADIOBUTTON as u32;
const COMBO: u32 = CBS_DROPDOWNLIST as u32 | WS_VSCROLL | GROUP;
const LABEL: u32 = SS_LEFT | SS_CENTERIMAGE | WS_GROUP;
const OFF: u32 = WS_DISABLED;

const fn check(text: &'static str, id: i32, x: i32, y: i32, w: i32) -> Ctl {
    ctl(Class::Button, text, CHECK, id, [x, y, w, 22])
}

/// Mục chưa làm được.
const fn off(text: &'static str, id: i32, x: i32, y: i32, w: i32) -> Ctl {
    ctl(Class::Button, text, CHECK | OFF, id, [x, y, w, 22])
}

const fn push(text: &'static str, id: i32, rect: [i32; 4]) -> Ctl {
    ctl(Class::Button, text, PUSH, id, rect)
}

static CTLS: [Ctl; 69] = [
    ctl(Class::Static, "Bảng mã", LABEL, 60, [34, 43, 96, 23]),
    ctl(Class::Combo, "", COMBO, ID_CHARSET, [138, 42, 262, 200]),
    ctl(Class::Button, "...", PUSH | OFF, 61, [411, 42, 29, 25]),
    ctl(Class::Static, "Kiểu gõ", LABEL, 62, [34, 77, 96, 23]),
    ctl(Class::Combo, "", COMBO, ID_METHOD, [138, 76, 262, 200]),
    ctl(Class::Button, "...", PUSH | OFF, 63, [411, 76, 29, 25]),
    ctl(Class::Button, "Đóng", BS_DEFPUSHBUTTON as u32 | GROUP, ID_CLOSE, [477, 29, 86, 35]),
    push("Thoát", ID_EXIT, [477, 75, 86, 35]),
    ctl(Class::Button, "Cơ bản", TAB | GROUP, ID_TAB, [15, 122, 104, 34]),
    ctl(Class::Button, "Phím tắt", TAB, ID_TAB + 1, [119, 122, 92, 34]),
    ctl(Class::Button, "Hệ thống", TAB, ID_TAB + 2, [211, 122, 97, 34]),
    // Cơ bản
    check("Đặt dấu oà, uý (thay vì òa, úy)", ID_NEW_STYLE, 38, 170, 255),
    check("Đặt dấu tự do", ID_FREE_MARK, 38, 207, 255),
    check("Cho phép 'f j w z' làm phụ âm", ID_FJWZ, 38, 244, 255),
    check("Tự động viết hoa sau \"Enter . ! ?\"", ID_AUTO_CAP, 38, 281, 255),
    check("Sử dụng Clipboard để gửi phím", ID_CLIPBOARD, 38, 318, 255),
    check("Bật kiểm tra chính tả", ID_SPELL, 303, 170, 270),
    check("Tự động khôi phục phím với từ sai", ID_AUTO_RESTORE, 303, 207, 270),
    check("Tắt TV khi Layout bàn phím khác US", ID_US_ONLY, 303, 244, 270),
    check("Sửa lỗi dấu của Gợi ý 1", ID_SELECT, 303, 281, 270),
    check("Sửa lỗi dấu của Gợi ý 2", ID_PAD, 303, 318, 270),
    check("Cho phép gõ tắt", ID_MACRO, 32, 364, 126),
    push("Bảng gõ tắt", ID_MACROS, [159, 360, 96, 29]),
    check("Vẫn cho phép gõ tắt khi tắt gõ Tiếng Việt", ID_MACRO_OFF, 277, 364, 294),
    // Phím tắt
    ctl(Class::Static, "Phím chuyển E/V", SS_RIGHT | SS_CENTERIMAGE | WS_GROUP, 206, [60, 172, 146, 22]),
    check("Ctrl", ID_HK_MOD, 216, 172, 50),
    check("Shift", ID_HK_MOD + 1, 268, 172, 58),
    check("Alt", ID_HK_MOD + 2, 329, 172, 44),
    check("Win", ID_HK_MOD + 3, 378, 172, 50),
    ctl(Class::Edit, "", ES_CENTER as u32 | WS_BORDER | GROUP, ID_HK_KEY, [438, 170, 60, 26]),
    ctl(Class::Static, "Phím phục hồi từ", SS_RIGHT | SS_CENTERIMAGE | WS_GROUP, 207, [60, 202, 146, 22]),
    check("Ctrl", ID_RESTORE_MOD, 216, 202, 50),
    check("Shift", ID_RESTORE_MOD + 1, 268, 202, 58),
    check("Alt", ID_RESTORE_MOD + 2, 329, 202, 44),
    check("Win", ID_RESTORE_MOD + 3, 378, 202, 50),
    ctl(Class::Edit, "", ES_CENTER as u32 | WS_BORDER | GROUP, ID_RESTORE_KEY, [438, 200, 60, 26]),
    check("Ctrl", ID_FUNC_MOD, 35, 235, 48),
    check("Shift", ID_FUNC_MOD + 1, 83, 235, 57),
    check("Alt", ID_FUNC_MOD + 2, 141, 235, 43),
    check("Win", ID_FUNC_MOD + 3, 185, 235, 50),
    check("F1 (Bật TV)", ID_FUNC + 1, 41, 264, 130),
    check("F2 (Tắt TV)", ID_FUNC + 2, 41, 296, 130),
    off("F3 (Unicode)", ID_FUNC + 3, 41, 329, 130),
    off("F4", ID_FUNC + 4, 41, 361, 42),
    ctl(Class::Combo, "", COMBO | OFF, ID_FUNC_CHARSET, [84, 361, 224, 200]),
    check("F5 (Cài đặt)", ID_FUNC + 5, 174, 264, 170),
    off("F6 (Tool chuyển mã)", ID_FUNC + 6, 174, 296, 170),
    off("F7 (C.Mã Clipboard)", ID_FUNC + 7, 174, 329, 170),
    check("F8 (Bảng gõ tắt)", ID_FUNC + 8, 350, 264, 212),
    check("F9 (Bật/Tắt Gõ tắt)", ID_FUNC + 9, 350, 296, 212),
    check("F11 (Bật/Tắt loại trừ app.)", ID_FUNC + 11, 350, 329, 212),
    check("F12/Space (Reset bộ gõ)", ID_FUNC + 12, 350, 361, 212),
    // Hệ thống
    check("Chạy với quyền admin", ID_ADMIN, 41, 177, 260),
    check("Khởi động cùng Windows", ID_AUTOSTART, 41, 212, 260),
    check("Hiện hộp thoại này khi khởi động", ID_SHOW_PANEL, 41, 245, 260),
    check("Âm thanh thông báo", ID_SOUND, 41, 278, 260),
    off("Vietnamese interface", ID_VIETNAMESE, 41, 310, 260),
    off("Gửi phím kiểu chuẩn", ID_SEND_KEYS, 327, 177, 240),
    off("Hỗ trợ ứng dụng Metro", ID_METRO, 327, 212, 240),
    off("Tuỳ chỉnh Tray icon", 307, 327, 245, 160),
    ctl(Class::Button, "...", PUSH | OFF, 313, [493, 243, 29, 25]),
    check("Loại trừ ứng dụng", ID_EXCLUDE, 327, 278, 160),
    push("...", ID_EXCLUDES, [493, 276, 29, 25]),
    off("Loại trừ ứng dụng tự động", 309, 327, 310, 240),
    check("Kiểm tra cập nhật lúc khởi động", ID_AUTO_UPDATE, 41, 361, 270),
    push("", ID_UPDATE, [328, 357, 200, 30]),
    push("Th.Lập mặc định", ID_DEFAULT, [15, 422, 122, 35]),
    push("Lưu", ID_SAVE, [150, 422, 84, 35]),
    push("gotiengviet", ID_HOME, [490, 434, 86, 24]),
];

const PAGE: [i32; 4] = [15, 155, 567, 253];
/// Khung con trong từng tab.
const FRAMES: [[i32; 4]; 3] = [[22, 346, 550, 53], [29, 246, 536, 154], [21, 346, 552, 52]];

static WIN: Win = Win::new(&CTLS, (598, 471), None).with(WS_MINIMIZEBOX | WS_CLIPCHILDREN, 14);
static CUR_TAB: AtomicUsize = AtomicUsize::new(0);

fn set_check(id: i32, on: bool) {
    window::send(WIN.item(id), BM_SETCHECK, if on { BST_CHECKED } else { BST_UNCHECKED } as WPARAM, 0);
}

fn show_tab(tab: usize) {
    CUR_TAB.store(tab, Relaxed);
    for c in CTLS.iter().filter(|c| c.id >= 100) {
        let on = c.id / 100 == tab as i32 + 1;
        unsafe { ShowWindow(WIN.item(c.id), if on { SW_SHOWNA } else { SW_HIDE }) };
    }
    for i in 0..3 {
        set_check(ID_TAB + i, i == tab as i32);
    }
    unsafe { InvalidateRect(WIN.hwnd(), std::ptr::null(), 1) };
}

fn refresh_update() {
    let st = update::state();
    let text = match st {
        State::Checking => "Đang kiểm tra...".to_owned(),
        State::Latest => "Đã là bản mới nhất".to_owned(),
        State::Newer => format!("Tải bản {}", update::latest()),
        State::Error => "Không kiểm tra được".to_owned(),
        State::Idle => "Kiểm tra cập nhật...".to_owned(),
    };
    WIN.set_item_text(ID_UPDATE, &text);
    WIN.enable(ID_UPDATE, st != State::Checking);
}

/// (mục, bit tùy chọn, bật mục là bật bit)
const OPTS: [(i32, u32, bool); 15] = [
    (ID_FREE_MARK, OPT_STRICT_MARKS, false),
    (ID_SPELL, OPT_NO_SPELL, false),
    (ID_AUTO_CAP, OPT_AUTO_CAP, true),
    (ID_AUTO_RESTORE, OPT_AUTO_RESTORE, true),
    (ID_CLIPBOARD, OPT_CLIPBOARD, true),
    (ID_MACRO_OFF, OPT_MACRO_OFF, true),
    (ID_SELECT, OPT_SELECT, true),
    (ID_NEW_STYLE, OPT_OLD_STYLE, false),
    (ID_FJWZ, OPT_FJWZ, true),
    (ID_US_ONLY, OPT_US_ONLY, true),
    (ID_PAD, OPT_NO_PAD, false),
    (ID_MACRO, OPT_MACRO, true),
    (ID_SHOW_PANEL, OPT_SHOW_PANEL, true),
    (ID_EXCLUDE, OPT_NO_EXCLUDE, false),
    (ID_AUTO_UPDATE, OPT_AUTO_UPDATE, true),
];

/// Kiểu gõ theo thứ tự trong hộp chọn.
const METHODS: [(&str, u32); 3] = [("Telex", 0), ("Telex (gõ w thành ư)", OPT_W_ALONE), ("VNI", OPT_VNI)];

pub fn hwnd() -> HWND {
    WIN.hwnd()
}

pub fn refresh() {
    if !WIN.is_open() {
        return;
    }
    let opts = SETTINGS.options();
    for (id, bit, on) in OPTS {
        set_check(id, (opts & bit != 0) == on);
    }
    for id in [ID_VIETNAMESE, ID_SEND_KEYS, ID_METRO] {
        set_check(id, true);
    }
    WIN.enable(ID_AUTO_RESTORE, opts & OPT_NO_SPELL == 0);
    WIN.enable(ID_MACRO_OFF, opts & OPT_MACRO != 0);
    let method = if opts & OPT_VNI != 0 { 2 } else { (opts & OPT_W_ALONE != 0) as usize };
    window::send(WIN.item(ID_METHOD), CB_SETCURSEL, method, 0);

    let (hk, restore, func) = (SETTINGS.hotkey(), SETTINGS.restore(), SETTINGS.func());
    for i in 0..4 {
        set_check(ID_HK_MOD + i, hk >> 16 & 1 << i != 0);
        set_check(ID_RESTORE_MOD + i, restore >> 16 & 1 << i != 0);
        set_check(ID_FUNC_MOD + i, func >> 16 & 1 << i != 0);
    }
    WIN.set_item_text(ID_HK_KEY, &engine::key_name(hk as u16).unwrap_or_default());
    WIN.set_item_text(ID_RESTORE_KEY, &engine::key_name(restore as u16).unwrap_or_default());
    for i in (0..12).filter(|i| FUNC_KEYS >> i & 1 != 0) {
        set_check(ID_FUNC + 1 + i, func >> i & 1 != 0);
    }

    set_check(ID_SOUND, tray::sound());
    set_check(ID_AUTOSTART, autostart::enabled());
    set_check(ID_ADMIN, process::is_elevated());
    refresh_update();
}

fn frame(dc: HDC, [x, y, w, h]: [i32; 4], color: u32) {
    let s = |v| WIN.scale(v);
    unsafe {
        let brush = CreateSolidBrush(color);
        FrameRect(dc, &RECT { left: s(x), top: s(y), right: s(x + w), bottom: s(y + h) }, brush);
        DeleteObject(brush);
    }
}

fn paint(w: HWND) {
    unsafe {
        let mut ps = std::mem::zeroed();
        let dc = BeginPaint(w, &mut ps);
        let of = SelectObject(dc, WIN.font());
        frame(dc, [15, 24, 442, 89], pal().border);
        frame(dc, PAGE, pal().border);
        frame(dc, FRAMES[CUR_TAB.load(Relaxed)], pal().border);

        let title = wide("Điều khiển");
        let len = title.len() as i32 - 1;
        let mut sz = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(dc, title.as_ptr(), len, &mut sz);
        let (x, y, pad) = (WIN.scale(21), WIN.scale(24) - sz.cy / 2, WIN.scale(3));
        let r = RECT { left: x - pad, right: x + sz.cx + pad, top: y, bottom: y + sz.cy };
        SetBkColor(dc, pal().bg);
        SetTextColor(dc, pal().text);
        ExtTextOutW(dc, x, y, ETO_OPAQUE, &r, title.as_ptr(), len as u32, null_mut());
        SelectObject(dc, of);
        EndPaint(w, &ps);
    }
}

fn fill(dc: HDC, r: RECT, color: u32) {
    unsafe {
        let brush = CreateSolidBrush(color);
        FillRect(dc, &r, brush);
        DeleteObject(brush);
    }
}

fn focus_visible(cd: &NMCUSTOMDRAW) -> bool {
    cd.uItemState & CDIS_FOCUS != 0 && window::send(cd.hdr.hwndFrom, WM_QUERYUISTATE, 0, 0) as u32 & UISF_HIDEFOCUS == 0
}

/// Tab đang chọn cao hơn và liền với trang bên dưới; cạnh dưới của tab khác là cạnh trên của trang.
fn draw_tab(cd: &NMCUSTOMDRAW) {
    let h = cd.hdr.hwndFrom;
    let i = cd.hdr.idFrom as i32 - ID_TAB;
    let active = window::send(h, BM_GETCHECK, 0, 0) == BST_CHECKED as LRESULT;
    let RECT { left, right, bottom, .. } = cd.rc;
    let top = if active { 0 } else { WIN.scale(2) };
    let line = WIN.scale(PAGE[1]) - WIN.scale(122);
    let back = if window::dark() { mix(pal().bg, 0, 3) } else { 0xE6E6E6 };
    let border = pal().border;
    fill(cd.hdc, cd.rc, pal().bg);
    if !active {
        let hot = cd.uItemState & CDIS_HOT != 0;
        fill(cd.hdc, RECT { left, top, right, bottom: line }, if hot { mix(back, pal().bg, 5) } else { back });
        fill(cd.hdc, RECT { left, top: line, right, bottom: line + 1 }, border);
    }
    fill(cd.hdc, RECT { left, top, right, bottom: top + 1 }, border);
    fill(cd.hdc, RECT { left: right - 1, top, right, bottom: line + 1 }, border);
    if i == 0 {
        fill(cd.hdc, RECT { left, top, right: left + 1, bottom }, border);
    }
    let mut text = wide(&window::text_of(h));
    let len = text.len() as i32 - 1;
    let mut r = RECT { left, top, right, bottom: line };
    unsafe {
        let of = SelectObject(cd.hdc, WIN.font());
        SetBkMode(cd.hdc, TRANSPARENT as i32);
        SetTextColor(cd.hdc, pal().text);
        DrawTextW(cd.hdc, text.as_mut_ptr(), len, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(cd.hdc, of);
        if focus_visible(cd) {
            InflateRect(&mut r, -WIN.scale(4), -WIN.scale(4));
            DrawFocusRect(cd.hdc, &r);
        }
    }
}

fn draw_link(cd: &NMCUSTOMDRAW) {
    let color = if window::dark() { window::accent() } else { 0xCC6600 };
    let mut text = wide(&window::text_of(cd.hdr.hwndFrom));
    let len = text.len() as i32 - 1;
    let mut r = cd.rc;
    fill(cd.hdc, r, pal().bg);
    unsafe {
        let mut lf: LOGFONTW = std::mem::zeroed();
        GetObjectW(WIN.font(), size_of::<LOGFONTW>() as i32, (&raw mut lf).cast());
        lf.lfUnderline = 1;
        let font = CreateFontIndirectW(&lf);
        let of = SelectObject(cd.hdc, font);
        SetBkMode(cd.hdc, TRANSPARENT as i32);
        SetTextColor(cd.hdc, color);
        DrawTextW(cd.hdc, text.as_mut_ptr(), len, &mut r, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(cd.hdc, of);
        DeleteObject(font);
        if focus_visible(cd) {
            DrawFocusRect(cd.hdc, &cd.rc);
        }
    }
}

fn mix(a: u32, b: u32, step: u32) -> u32 {
    let ch = |s: u32| (((a >> s & 0xFF) * (10 - step) + (b >> s & 0xFF) * step) / 10) << s;
    ch(0) | ch(8) | ch(16)
}

fn draw_item(cd: &NMCUSTOMDRAW) -> LRESULT {
    if cd.dwDrawStage != CDDS_PREPAINT {
        return CDRF_DODEFAULT as LRESULT;
    }
    match cd.hdr.idFrom as i32 {
        ID_HOME => {
            draw_link(cd);
            return CDRF_SKIPDEFAULT as LRESULT;
        }
        100.. => {}
        _ => {
            draw_tab(cd);
            return CDRF_SKIPDEFAULT as LRESULT;
        }
    }
    if !window::dark() {
        return CDRF_DODEFAULT as LRESULT;
    }
    // Nền tối: ô chọn vẫn là hình của theme Windows, chỉ tự vẽ chữ vì theme luôn vẽ chữ đen.
    let h = cd.hdr.hwndFrom;
    let st = cd.uItemState;
    let disabled = st & CDIS_DISABLED != 0;
    let hover = if disabled {
        3
    } else if st & CDIS_SELECTED != 0 {
        2
    } else if st & CDIS_HOT != 0 {
        1
    } else {
        0
    };
    let checked = window::send(h, BM_GETCHECK, 0, 0) == BST_CHECKED as LRESULT;
    let state = if checked { CBS_CHECKEDNORMAL } else { CBS_UNCHECKEDNORMAL } + hover;
    let rc = cd.rc;
    unsafe {
        let theme = OpenThemeDataForDpi(h, w!("Button"), WIN.dpi());
        if theme == 0 {
            return CDRF_DODEFAULT as LRESULT;
        }
        FillRect(cd.hdc, &rc, window::bg_brush());
        let mut size = SIZE { cx: 0, cy: 0 };
        GetThemePartSize(theme, cd.hdc, BP_CHECKBOX, state, std::ptr::null(), TS_DRAW, &mut size);
        let top = rc.top + (rc.bottom - rc.top - size.cy) / 2;
        let bx = RECT { left: rc.left, top, right: rc.left + size.cx, bottom: top + size.cy };
        DrawThemeBackground(theme, cd.hdc, BP_CHECKBOX, state, &bx, std::ptr::null());
        CloseThemeData(theme);

        SetBkMode(cd.hdc, TRANSPARENT as i32);
        let of = SelectObject(cd.hdc, WIN.font());
        let mut text = wide(&window::text_of(h));
        let len = text.len() as i32 - 1;
        SetTextColor(cd.hdc, if disabled { pal().dim } else { pal().text });
        let mut tr = RECT { left: bx.right + WIN.scale(3), ..rc };
        DrawTextW(cd.hdc, text.as_mut_ptr(), len, &mut tr, DT_SINGLELINE | DT_VCENTER | DT_LEFT);
        if focus_visible(cd) {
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

/// Tổ hợp không dùng được (chỉ một phím bổ trợ) thì giữ tổ hợp cũ.
fn change_hotkey(hk: u32) {
    if engine::hotkey_valid(hk) && hk != SETTINGS.restore() {
        tray::set_hotkey(hk);
    } else {
        unsafe { MessageBeep(MB_ICONWARNING) };
    }
    refresh();
}

/// Nhận cả tổ hợp dở dang để bỏ tick hết là tắt; trùng phím chuyển thì không.
fn change_restore(hk: u32) {
    if hk == SETTINGS.hotkey() {
        unsafe { MessageBeep(MB_ICONWARNING) };
    } else {
        tray::set_restore(hk);
    }
    refresh();
}

/// Ô phím chuyển, phím phục hồi: bấm phím nào nhận phím đó, Backspace để bỏ.
extern "system" fn key_box_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, restore: usize) -> LRESULT {
    match msg {
        WM_KEYDOWN => {
            let vk = wp as u16;
            let (now, change): (u32, fn(u32)) =
                if restore != 0 { (SETTINGS.restore(), change_restore) } else { (SETTINGS.hotkey(), change_hotkey) };
            let mods = now & 0xFFFF_0000;
            if vk == VK_BACK || vk == VK_DELETE {
                change(mods);
            } else if engine::key_name(vk).is_some() {
                change(mods | vk as u32);
            } else {
                return unsafe { DefSubclassProc(h, msg, wp, lp) };
            }
            hook::pause(false); // bỏ từ đang gõ: phím sau không bị ghép dấu với phím này
            0
        }
        WM_CHAR | WM_PASTE | WM_CONTEXTMENU => 0,
        _ => unsafe { DefSubclassProc(h, msg, wp, lp) },
    }
}

fn fill_boxes() {
    let add = |id, s: &str| window::send(WIN.item(id), CB_ADDSTRING, 0, wide(s).as_ptr() as LPARAM);
    add(ID_CHARSET, "Unicode");
    add(ID_FUNC_CHARSET, "VIQR");
    for (name, _) in METHODS {
        add(ID_METHOD, name);
    }
    for id in [ID_CHARSET, ID_FUNC_CHARSET] {
        window::send(WIN.item(id), CB_SETCURSEL, 0, 0);
    }
    for (id, restore) in [(ID_HK_KEY, 0), (ID_RESTORE_KEY, 1)] {
        unsafe { SetWindowSubclass(WIN.item(id), Some(key_box_proc), 1, restore) };
    }
}

fn on_command(id: i32) {
    if let Some((_, bit, _)) = OPTS.iter().find(|o| o.0 == id) {
        tray::set_options(SETTINGS.options() ^ bit);
        return refresh();
    }
    match id {
        ID_CLOSE | IDCANCEL | ID_SAVE => return WIN.close(), // đổi mục nào đã lưu ngay mục đó
        ID_EXIT => return tray::quit(),
        ID_HOME => return update::open_home(),
        ID_ADMIN => return tray::switch_admin(),
        ID_EXCLUDES => return list_editor::show(list_editor::Kind::Exclude, WIN.hwnd()),
        ID_MACROS => return list_editor::show(list_editor::Kind::Macro, WIN.hwnd()),
        ID_UPDATE if update::state() == State::Newer => return update::open_page(),
        ID_UPDATE => return tray::check_update(),
        ID_TAB..=23 => return show_tab((id - ID_TAB) as usize),
        ID_HK_MOD..=203 => return change_hotkey(SETTINGS.hotkey() ^ 1 << (id - ID_HK_MOD + 16)),
        ID_RESTORE_MOD..=217 => return change_restore(SETTINGS.restore() ^ 1 << (id - ID_RESTORE_MOD + 16)),
        ID_FUNC_MOD..=213 => tray::set_func(SETTINGS.func() ^ 1 << (id - ID_FUNC_MOD + 16)),
        221..=232 => tray::set_func(SETTINGS.func() ^ 1 << (id - ID_FUNC - 1)),
        ID_SOUND => tray::set_sound(!tray::sound()),
        ID_AUTOSTART => autostart::set(!autostart::enabled()),
        ID_DEFAULT => {
            tray::set_hotkey(HOTKEY_DEFAULT);
            tray::set_restore(RESTORE_DEFAULT);
            tray::set_func(FUNC_DEFAULT);
            tray::set_options(OPT_DEFAULT);
            tray::set_sound(true);
        }
        _ => {}
    }
    refresh();
}

fn on_method() {
    let i = window::send(WIN.item(ID_METHOD), CB_GETCURSEL, 0, 0) as usize;
    if let Some((_, bits)) = METHODS.get(i) {
        tray::set_options(SETTINGS.options() & !(OPT_VNI | OPT_W_ALONE) | bits);
    }
}

extern "system" fn proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(r) = WIN.handle(msg, wp, lp) {
        return r;
    }
    match msg {
        WM_COMMAND => {
            let (id, code) = ((wp & 0xFFFF) as i32, (wp >> 16) as u32);
            if id == ID_METHOD {
                if code == CBN_SELCHANGE {
                    on_method();
                }
            } else if code == BN_CLICKED {
                on_command(id);
            }
            0
        }
        WM_NOTIFY => {
            let cd = unsafe { &*(lp as *const NMCUSTOMDRAW) };
            let id = cd.hdr.idFrom as i32;
            let drawn = id >= ID_DRAWN && !matches!(id, ID_MACROS | ID_UPDATE | ID_EXCLUDES | 61 | 63 | 313);
            if cd.hdr.code == NM_CUSTOMDRAW && drawn { draw_item(cd) } else { 0 }
        }
        WM_SETCURSOR if wp as HWND == WIN.item(ID_HOME) => unsafe {
            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            1
        },
        WM_PAINT => {
            paint(w);
            0
        }
        _ => unsafe { DefWindowProcW(w, msg, wp, lp) },
    }
}

pub fn show() {
    let admin = if process::is_elevated() { " - Admin" } else { "" };
    let title = format!("gotiengviet x64 - {}{admin}", update::VERSION);
    if WIN.create(w!("GotiengvietSettings"), Some(proc), &title, null_mut()) {
        fill_boxes();
        refresh();
        show_tab(CUR_TAB.load(Relaxed));
        WIN.show(ID_CLOSE);
    }
}

pub fn dialog_message(msg: &MSG) -> bool {
    list_editor::dialog_message(msg) || WIN.dialog_message(msg)
}
