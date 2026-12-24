use std::ptr::null_mut;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::SystemServices::{SS_CENTERIMAGE, SS_LEFT, SS_NOTIFY, SS_RIGHT};
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::OpenThemeDataForDpi;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_BACK, VK_DELETE};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

use crate::data::charset;
use crate::input::engine::{self, *};
use crate::input::{hook, methods};
use crate::sys::update::{self, State};
use crate::sys::{autostart, process, wide};
use crate::ui::window::{self, Class, Ctl, Win, ctl, pal};
use crate::ui::{converter, game_list, list_editor, macro_editor, method_editor, tray};

const ID_CLOSE: i32 = IDOK;
const ID_EXIT: i32 = 10;
const ID_DEFAULT: i32 = 11;
const ID_SAVE: i32 = 12;
const ID_CHARSET: i32 = 13;
const ID_METHOD: i32 = 14;

const ID_CUSTOM: i32 = 63;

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
const ID_SELECT: i32 = 109;
const ID_MACRO_OFF: i32 = 112;
const ID_SPELL: i32 = 105;
const ID_US_ONLY: i32 = 107;
const ID_PAD: i32 = 108;
const ID_MACRO: i32 = 110;
const ID_MACROS: i32 = 111;
const ID_HK_MOD: i32 = 200;
const ID_HK_KEY: i32 = 204;
const ID_RESTORE_KEY: i32 = 208;
const ID_RESTORE_MOD: i32 = 214;
const ID_FUNC_MOD: i32 = 210;
const ID_FUNC: i32 = 220;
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
const KEY_LABEL: u32 = SS_RIGHT | SS_CENTERIMAGE | SS_NOTIFY | WS_GROUP;
const OFF: u32 = WS_DISABLED;

const fn check(text: &'static str, id: i32, x: i32, y: i32, w: i32) -> Ctl {
    ctl(Class::Button, text, CHECK, id, [x, y, w, 20])
}

const fn off(text: &'static str, id: i32, x: i32, y: i32, w: i32) -> Ctl {
    ctl(Class::Button, text, CHECK | OFF, id, [x, y, w, 20])
}

const fn push(text: &'static str, id: i32, rect: [i32; 4]) -> Ctl {
    ctl(Class::Button, text, PUSH, id, rect)
}

static CTLS: [Ctl; 69] = [
    ctl(Class::Static, "Bảng mã", LABEL, 60, [30, 38, 84, 20]),
    ctl(Class::Combo, "", COMBO, ID_CHARSET, [121, 37, 230, 330]),
    ctl(Class::Button, "...", PUSH | OFF, 61, [361, 37, 25, 22]),
    ctl(Class::Static, "Kiểu gõ", LABEL, 62, [30, 68, 84, 20]),
    ctl(Class::Combo, "", COMBO, ID_METHOD, [121, 67, 230, 200]),
    ctl(Class::Button, "...", PUSH, ID_CUSTOM, [361, 67, 25, 22]),
    ctl(Class::Button, "Đóng", BS_DEFPUSHBUTTON as u32 | GROUP, ID_CLOSE, [419, 25, 75, 31]),
    push("Thoát", ID_EXIT, [419, 66, 75, 31]),
    ctl(Class::Button, "Cơ bản", TAB | GROUP, ID_TAB, [13, 107, 91, 30]),
    ctl(Class::Button, "Phím tắt", TAB, ID_TAB + 1, [104, 107, 81, 30]),
    ctl(Class::Button, "Hệ thống", TAB, ID_TAB + 2, [185, 107, 85, 30]),
    // Cơ bản
    check("Đặt dấu oà, uý (thay vì òa, úy)", ID_NEW_STYLE, 33, 149, 224),
    check("Đặt dấu tự do", ID_FREE_MARK, 33, 182, 224),
    check("Cho phép 'f j w z' làm phụ âm", ID_FJWZ, 33, 214, 224),
    check("Tự động viết hoa sau \"Enter . ! ?\"", ID_AUTO_CAP, 33, 247, 224),
    check("Sử dụng Clipboard để gửi phím", ID_CLIPBOARD, 33, 279, 224),
    check("Bật kiểm tra chính tả", ID_SPELL, 266, 149, 237),
    check("Tự động khôi phục phím với từ sai", ID_AUTO_RESTORE, 266, 182, 237),
    check("Tắt TV khi Layout bàn phím khác US", ID_US_ONLY, 266, 214, 237),
    check("Sửa lỗi dấu của Gợi ý 1", ID_PAD, 266, 247, 237),
    check("Sửa lỗi dấu của Gợi ý 2", ID_SELECT, 266, 279, 237),
    check("Cho phép gõ tắt", ID_MACRO, 28, 320, 111),
    push("Bảng gõ tắt", ID_MACROS, [140, 316, 84, 26]),
    check("Vẫn cho phép gõ tắt khi tắt gõ Tiếng Việt", ID_MACRO_OFF, 243, 320, 258),
    // Phím tắt
    ctl(Class::Static, "Phím chuyển E/V", KEY_LABEL, 206, [53, 151, 128, 19]),
    check("Ctrl", ID_HK_MOD, 190, 151, 44),
    check("Shift", ID_HK_MOD + 1, 235, 151, 51),
    check("Alt", ID_HK_MOD + 2, 289, 151, 38),
    check("Win", ID_HK_MOD + 3, 332, 151, 44),
    ctl(Class::Edit, "", ES_CENTER as u32 | WS_BORDER | GROUP, ID_HK_KEY, [385, 149, 52, 23]),
    ctl(Class::Static, "Phím phục hồi từ", KEY_LABEL, 207, [53, 177, 128, 20]),
    check("Ctrl", ID_RESTORE_MOD, 190, 177, 44),
    check("Shift", ID_RESTORE_MOD + 1, 235, 177, 51),
    check("Alt", ID_RESTORE_MOD + 2, 289, 177, 38),
    check("Win", ID_RESTORE_MOD + 3, 332, 177, 44),
    ctl(Class::Edit, "", ES_CENTER as u32 | WS_BORDER | GROUP, ID_RESTORE_KEY, [385, 176, 52, 22]),
    check("Ctrl", ID_FUNC_MOD, 31, 206, 42),
    check("Shift", ID_FUNC_MOD + 1, 73, 206, 50),
    check("Alt", ID_FUNC_MOD + 2, 124, 206, 38),
    check("Win", ID_FUNC_MOD + 3, 162, 206, 44),
    check("F1 (Bật TV)", ID_FUNC + 1, 36, 232, 114),
    check("F2 (Tắt TV)", ID_FUNC + 2, 36, 260, 114),
    check("F3 (Unicode)", ID_FUNC + 3, 36, 289, 114),
    check("F4", ID_FUNC + 4, 36, 317, 37),
    ctl(Class::Combo, "", COMBO, ID_FUNC_CHARSET, [74, 317, 196, 330]),
    check("F5 (Cài đặt)", ID_FUNC + 5, 153, 232, 149),
    check("F6 (Tool chuyển mã)", ID_FUNC + 6, 153, 260, 149),
    check("F7 (C.Mã Clipboard)", ID_FUNC + 7, 153, 289, 149),
    check("F8 (Bảng gõ tắt)", ID_FUNC + 8, 307, 232, 186),
    check("F9 (Bật/Tắt Gõ tắt)", ID_FUNC + 9, 307, 260, 186),
    check("F11 (Bật/Tắt loại trừ app.)", ID_FUNC + 11, 307, 289, 186),
    check("F12/Space (Reset bộ gõ)", ID_FUNC + 12, 307, 317, 186),
    // Hệ thống
    check("Chạy với quyền admin", ID_ADMIN, 36, 155, 228),
    check("Khởi động cùng Windows", ID_AUTOSTART, 36, 186, 228),
    check("Hiện hộp thoại này khi khởi động", ID_SHOW_PANEL, 36, 215, 228),
    check("Âm thanh thông báo", ID_SOUND, 36, 244, 228),
    off("Vietnamese interface", ID_VIETNAMESE, 36, 272, 228),
    off("Gửi phím kiểu chuẩn", ID_SEND_KEYS, 287, 155, 211),
    off("Hỗ trợ ứng dụng Metro", ID_METRO, 287, 186, 211),
    off("Tuỳ chỉnh Tray icon", 307, 287, 215, 141),
    ctl(Class::Button, "...", PUSH | OFF, 313, [433, 213, 25, 22]),
    check("Loại trừ ứng dụng", ID_EXCLUDE, 287, 244, 141),
    push("...", ID_EXCLUDES, [433, 242, 25, 22]),
    off("Loại trừ ứng dụng tự động", 309, 287, 272, 211),
    check("Kiểm tra cập nhật lúc khởi động", ID_AUTO_UPDATE, 36, 317, 237),
    push("", ID_UPDATE, [288, 313, 176, 27]),
    push("Th.Lập mặc định", ID_DEFAULT, [13, 370, 107, 31]),
    push("Lưu", ID_SAVE, [132, 370, 73, 31]),
    push("gotiengviet", ID_HOME, [430, 381, 76, 21]),
];

const TIPS: [(i32, &str); 46] = [
    (ID_CHARSET, "Bảng mã kí tự, tuỳ theo bộ Font mà chọn mã phù hợp"),
    (ID_METHOD, "Phương thức đặt dấu tiếng Việt"),
    (ID_CUSTOM, "Người dùng tự định nghĩa phương thức đặt dấu"),
    (ID_NEW_STYLE, "Sử dụng oà, uý thay cho òa, úy, ví dụ Hoà, Thuý thay cho Hòa, Thúy"),
    (ID_FREE_MARK, "Đặt dấu tự do sau nguyên âm hoặc cuối từ"),
    (
        ID_FJWZ,
        "Cho phép gõ được chữ f, w, j, z làm phụ âm tiếng Việt mà không bị lỗi chính tả khi sử dụng chức năng \
         kiểm tra chính tả",
    ),
    (ID_AUTO_CAP, "Tự động viết hoa sau \"Enter . ! ?\" (Viết hoa đầu câu)"),
    (
        ID_CLIPBOARD,
        "Sử dụng chức năng này khi một số cửa sổ không thể gõ kí tự 2 byte như Unicode, hoặc là muốn gửi phím nhanh. \
         Chỉ sử dụng khi thật cần thiết",
    ),
    (ID_SPELL, "Kiểm tra chính tả cơ bản, chỉ đặt dấu được khi đúng chính tả"),
    (
        ID_AUTO_RESTORE,
        "Khi từ đặt dấu bị sai chính tả, chương trình sẽ tự động khôi phục thành nguyên gốc phím nhập, chỉ thực hiện \
         khi sử dụng chung với chức năng kiểm tra chính tả",
    ),
    (
        ID_US_ONLY,
        "Tắt gõ Tiếng Việt khi Layout bàn phím không phải Tiếng Anh hoặc Tiếng Việt, dành cho một số người gõ đa \
         ngôn ngữ như tiếng Nhật",
    ),
    (ID_PAD, "Sửa lỗi dấu tiếng Việt trên thanh địa chỉ của trình duyệt Web, hoặc gợi ý của Excel"),
    (
        ID_SELECT,
        "Sửa lỗi dấu tiếng Việt trên thanh địa chỉ của trình duyệt Web, hỗ trợ Chrome tốt hơn, có thể một số máy \
         không tương thích",
    ),
    (ID_MACRO, "Cho phép gõ tắt"),
    (ID_MACROS, "Bảng định nghĩa gõ tắt"),
    (ID_MACRO_OFF, "Vẫn cho phép gõ tắt khi tắt gõ Tiếng Việt"),
    (206, "Phím tắt để chuyển qua 2 chế độ gõ tiếng Anh và gõ tiếng Việt"),
    (ID_HK_KEY, KEY_TIP),
    (207, "Phím tắt để phục hồi từ tiếng Việt thành từ nguyên gốc phím nhập"),
    (ID_RESTORE_KEY, KEY_TIP),
    (ID_FUNC + 1, "Bật gõ tiếng Việt"),
    (ID_FUNC + 2, "Tắt gõ tiếng Việt"),
    (ID_FUNC + 3, "Chuyển sang mã Unicode"),
    (ID_FUNC + 4, "Chuyển sang mã theo lựa chọn"),
    (ID_FUNC_CHARSET, "Bảng mã tuỳ chọn khi nhấn phím tắt F4"),
    (ID_FUNC + 5, "Hộp thoại cài đặt bộ gõ"),
    (ID_FUNC + 6, "Công cụ chuyển mã"),
    (ID_FUNC + 7, "Chuyển mã cho đoạn text được copy sẵn trong Clipboard, theo bảng mã đã chọn ở công cụ chuyển mã"),
    (ID_FUNC + 8, "Bảng định nghĩa gõ tắt"),
    (ID_FUNC + 9, "Bật/Tắt Gõ tắt"),
    (ID_FUNC + 11, "Bật/Tắt loại trừ ứng dụng"),
    (
        ID_FUNC + 12,
        "Khi bàn phím vật lý bị thay đổi, hoặc thỉnh thoảng bộ gõ không đặt dấu tiếng Việt được, hãy nhấn các phím \
         đã chọn ở trên cùng với F12 hoặc Space",
    ),
    (ID_ADMIN, "Chạy bộ gõ với quyền Admin, để gõ được tiếng Việt trong các chương trình chạy quyền Admin"),
    (ID_AUTOSTART, "Khởi động cùng Windows"),
    (ID_SHOW_PANEL, "Hiện hộp thoại này khi khởi động"),
    (ID_SOUND, "Bật tắt âm thanh thông báo khi chuyển chế độ gõ"),
    (ID_VIETNAMESE, "Giao diện tiếng Việt. Hiện bộ gõ chỉ có tiếng Việt"),
    (ID_SEND_KEYS, "Gửi phím kiểu chuẩn. Bộ gõ luôn chạy theo cách này"),
    (ID_METRO, "Gõ tiếng Việt trong các ứng dụng Metro như Mail. Bộ gõ luôn bật chức năng này"),
    (307, "Tuỳ chỉnh màu Tray icon (chưa hỗ trợ)"),
    (
        ID_EXCLUDE,
        "Loại trừ những ứng dụng không cần nhập tiếng Việt, ví dụ như Game. Để sử dụng, chọn chức năng này và nhấn \
         nút '...' để thêm ứng dụng muốn loại trừ",
    ),
    (ID_EXCLUDES, "Danh sách ứng dụng loại trừ"),
    (309, "Nhớ thiết lập E/V cho mỗi ứng dụng và tự động chuyển theo khi đổi ứng dụng (chưa hỗ trợ)"),
    (ID_AUTO_UPDATE, "Kiểm tra cập nhật lúc khởi động"),
    (ID_DEFAULT, "Mọi thiết lập trở về mặc định"),
    (ID_HOME, "Mở trang của bộ gõ"),
];
const KEY_TIP: &str = "Bấm phím muốn dùng vào ô này, Backspace để bỏ";

const PAGE: [i32; 4] = [13, 136, 498, 222];
const FRAMES: [[i32; 4]; 3] = [[19, 304, 483, 46], [25, 216, 471, 135], [18, 304, 485, 45]];

static WIN: Win = Win::new(&CTLS, (525, 414), None).with(WS_MINIMIZEBOX | WS_CLIPCHILDREN, 13);
static CUR_TAB: AtomicUsize = AtomicUsize::new(0);

fn set_check(id: i32, on: bool) {
    let (h, state) = (WIN.item(id), if on { BST_CHECKED } else { BST_UNCHECKED });
    if window::send(h, BM_GETCHECK, 0, 0) != state as LRESULT {
        window::send(h, BM_SETCHECK, state as WPARAM, 0);
    }
}

fn show_tab(tab: usize) {
    CUR_TAB.store(tab, Relaxed);
    let keep = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW;
    for c in CTLS.iter().filter(|c| c.id >= 100) {
        let on = c.id / 100 == tab as i32 + 1;
        let h = WIN.item(c.id);
        let flags = keep | if on { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
        unsafe {
            if (GetWindowLongW(h, GWL_STYLE) as u32 & WS_VISIBLE != 0) != on {
                SetWindowPos(h, null_mut(), 0, 0, 0, 0, flags);
            }
        }
    }
    for i in 0..3 {
        set_check(ID_TAB + i, i == tab as i32);
    }
    WIN.place_tips();
    let [x, y, w, h] = PAGE.map(|v| WIN.scale(v));
    let r = RECT { left: x, top: y, right: x + w, bottom: y + h };
    unsafe {
        RedrawWindow(WIN.hwnd(), &r, null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW);
    }
}

extern "system" fn tab_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, tab: usize) -> LRESULT {
    let r = unsafe { DefSubclassProc(h, msg, wp, lp) };
    if msg == WM_LBUTTONDOWN && CUR_TAB.load(Relaxed) != tab {
        show_tab(tab);
    }
    r
}

fn refresh_update() {
    let st = update::state();
    let text = match st {
        State::Checking => "Đang kiểm tra...".to_owned(),
        State::Latest => "Đã là bản mới nhất".to_owned(),
        State::Newer if update::can_install() => format!("Cập nhật {}", update::latest()),
        State::Newer => format!("Tải bản {}", update::latest()),
        State::Downloading => format!("Đang tải {}%", update::percent()),
        State::Installing => "Đang cài...".to_owned(),
        State::Failed => "Lỗi, mở trang tải".to_owned(),
        State::Error => "Không kiểm tra được".to_owned(),
        State::Idle => "Kiểm tra cập nhật...".to_owned(),
    };
    WIN.set_item_text(ID_UPDATE, &text);
    WIN.enable(ID_UPDATE, !update::busy());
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

pub fn hwnd() -> HWND {
    if WIN.is_open() { WIN.hwnd() } else { null_mut() }
}

pub fn is_open() -> bool {
    WIN.is_open()
}

pub fn set_method(i: usize) {
    tray::set_options(engine::with_method(SETTINGS.options(), i));
}

pub fn refresh() {
    if !WIN.exists() {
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
    for (id, i) in [
        (ID_METHOD, engine::method_of(opts)),
        (ID_CHARSET, SETTINGS.charset(Pick::Typing)),
        (ID_FUNC_CHARSET, SETTINGS.charset(Pick::FuncKey)),
    ] {
        window::send(WIN.item(id), CB_SETCURSEL, i, 0);
    }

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
        frame(dc, [13, 21, 388, 78], pal().border);
        frame(dc, PAGE, pal().border);
        frame(dc, FRAMES[CUR_TAB.load(Relaxed)], pal().border);

        let title = wide("Điều khiển");
        let len = title.len() as i32 - 1;
        let mut sz = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(dc, title.as_ptr(), len, &mut sz);
        let (x, y, pad) = (WIN.scale(18), WIN.scale(21) - sz.cy / 2, WIN.scale(3));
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

fn draw_tab(cd: &NMCUSTOMDRAW) {
    let h = cd.hdr.hwndFrom;
    let i = cd.hdr.idFrom as i32 - ID_TAB;
    let active = window::send(h, BM_GETCHECK, 0, 0) == BST_CHECKED as LRESULT;
    let RECT { left, right, bottom, .. } = cd.rc;
    let top = if active { 0 } else { WIN.scale(2) };
    let line = WIN.scale(PAGE[1]) - WIN.scale(107);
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

fn change_hotkey(hk: u32) {
    if engine::hotkey_valid(hk) && hk != SETTINGS.restore() {
        tray::set_hotkey(hk);
    } else {
        unsafe { MessageBeep(MB_ICONWARNING) };
    }
    refresh();
}

fn change_restore(hk: u32) {
    if hk == SETTINGS.hotkey() {
        unsafe { MessageBeep(MB_ICONWARNING) };
    } else {
        tray::set_restore(hk);
    }
    refresh();
}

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
            hook::pause(false);
            0
        }
        WM_CHAR | WM_PASTE | WM_CONTEXTMENU => 0,
        _ => unsafe { DefSubclassProc(h, msg, wp, lp) },
    }
}

fn fill_boxes() {
    let add = |id, s: &str| window::send(WIN.item(id), CB_ADDSTRING, 0, wide(s).as_ptr() as LPARAM);
    for name in charset::NAMES {
        add(ID_CHARSET, name);
        add(ID_FUNC_CHARSET, name);
    }
    for name in methods::NAMES {
        add(ID_METHOD, name);
    }
    for i in 0..3 {
        unsafe { SetWindowSubclass(WIN.item(ID_TAB + i), Some(tab_proc), 1, i as usize) };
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
        ID_CLOSE | IDCANCEL | ID_SAVE => return hide(),
        ID_EXIT => return tray::quit(),
        ID_HOME => return update::open_home(),
        ID_ADMIN => return tray::switch_admin(),
        ID_EXCLUDES => return list_editor::show(WIN.hwnd()),
        ID_CUSTOM => return method_editor::show(WIN.hwnd()),
        ID_MACROS => return macro_editor::show(WIN.hwnd()),
        ID_UPDATE => return tray::on_update(),
        ID_TAB..=23 => {
            let tab = (id - ID_TAB) as usize;
            if tab != CUR_TAB.load(Relaxed) {
                show_tab(tab);
            }
            return;
        }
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
            tray::set_charsets(CHARSETS_DEFAULT);
            tray::set_sound(true);
        }
        _ => {}
    }
    refresh();
}

fn on_select(id: i32) {
    let i = window::send(WIN.item(id), CB_GETCURSEL, 0, 0) as usize;
    match id {
        ID_METHOD => set_method(i),
        ID_CHARSET => tray::set_charset(Pick::Typing, i),
        _ => tray::set_charset(Pick::FuncKey, i),
    }
}

extern "system" fn proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_CLOSE {
        hide();
        return 0;
    }
    if let Some(r) = WIN.handle(msg, wp, lp) {
        return r;
    }
    match msg {
        WM_COMMAND => {
            let (id, code) = ((wp & 0xFFFF) as i32, (wp >> 16) as u32);
            if matches!(id, ID_METHOD | ID_CHARSET | ID_FUNC_CHARSET) {
                if code == CBN_SELCHANGE {
                    on_select(id);
                }
            } else if code == BN_CLICKED {
                on_command(id);
            }
            0
        }
        WM_NOTIFY => {
            let cd = unsafe { &*(lp as *const NMCUSTOMDRAW) };
            let id = cd.hdr.idFrom as i32;
            let drawn = cd.hdr.hwndFrom == WIN.item(id)
                && id >= ID_DRAWN
                && !matches!(id, ID_MACROS | ID_UPDATE | ID_EXCLUDES | 61 | ID_CUSTOM | 313);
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

fn hide() {
    list_editor::close();
    WIN.hide();
}

/// Dựng sẵn cửa sổ ở trạng thái ẩn, vì tạo hơn 50 ô mất lâu hơn hẳn việc hiện ra.
pub fn prepare() {
    if WIN.exists() {
        return;
    }
    let admin = if process::is_elevated() { " - Admin" } else { "" };
    let title = format!("gotiengviet x64 - {}{admin}", update::VERSION);
    if WIN.create(w!("GotiengvietSettings"), Some(proc), &title, null_mut()) {
        fill_boxes();
        WIN.add_tips(&TIPS);
        refresh();
        show_tab(CUR_TAB.load(Relaxed));
    }
}

pub fn show() {
    if WIN.is_open() {
        return WIN.raise();
    }
    prepare();
    WIN.recall();
    refresh();
    WIN.show(ID_CLOSE);
}

pub fn dialog_message(msg: &MSG) -> bool {
    game_list::dialog_message(msg)
        || converter::dialog_message(msg)
        || method_editor::dialog_message(msg)
        || list_editor::dialog_message(msg)
        || macro_editor::dialog_message(msg)
        || WIN.dialog_message(msg)
}
