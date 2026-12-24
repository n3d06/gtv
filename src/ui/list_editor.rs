use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::SystemServices::SS_LEFT;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SetFocus, VK_DELETE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

use crate::data::exclude::{self, Rule};
use crate::input::engine::{OPT_GAMES, SETTINGS};
use crate::sys::{file_name, process, wide};
use crate::ui::window::{self, Class, Ctl, Win, ctl, send};
use crate::ui::{game_list, list_view, settings, tray};

const ID_ADD: i32 = IDOK;
const ID_CLOSE: i32 = IDCANCEL;
const ID_DELETE: i32 = 10;
const ID_LIST: i32 = 11;
const ID_ENTRY: i32 = 12;
const ID_LABEL: i32 = 13;
const ID_BROWSE: i32 = 14;
const ID_TITLE: i32 = 15;
const ID_TITLE_LABEL: i32 = 16;
const ID_GAMES: i32 = 17;
const ID_SHOW_GAMES: i32 = 18;

const GROUP: u32 = WS_GROUP | WS_TABSTOP;
const PUSH: u32 = BS_PUSHBUTTON as u32 | GROUP;
const ADD: u32 = BS_DEFPUSHBUTTON as u32 | GROUP;
const ENTRY: u32 = (CBS_DROPDOWN | CBS_SORT | CBS_AUTOHSCROLL) as u32 | WS_VSCROLL | GROUP;
const EDIT: u32 = ES_AUTOHSCROLL as u32 | WS_BORDER | GROUP;
const LIST: u32 = LVS_REPORT | LVS_SHOWSELALWAYS | LVS_NOCOLUMNHEADER | LVS_SORTASCENDING | WS_BORDER | GROUP;

static CTLS: [Ctl; 11] = [
    ctl(Class::Static, "Tên file c.trình (filename.exe)", SS_LEFT, ID_LABEL, [12, 14, 334, 16]),
    ctl(Class::Combo, "", ENTRY, ID_ENTRY, [12, 38, 256, 260]),
    ctl(Class::Button, "...", PUSH, ID_BROWSE, [278, 38, 68, 24]),
    ctl(Class::Static, "Tiêu đề cửa sổ (không bắt buộc)", SS_LEFT, ID_TITLE_LABEL, [12, 72, 334, 16]),
    ctl(Class::Edit, "", EDIT, ID_TITLE, [12, 94, 256, 24]),
    ctl(Class::Button, "&Thêm", ADD, ID_ADD, [278, 130, 68, 28]),
    ctl(Class::Button, "&Xoá", PUSH, ID_DELETE, [278, 166, 68, 28]),
    ctl(Class::List, "", LIST, ID_LIST, [12, 130, 256, 200]),
    ctl(Class::Button, "Đó&ng", PUSH, ID_CLOSE, [278, 302, 68, 28]),
    ctl(Class::Button, "Tự tắt tiếng Việt trong &game", BS_AUTOCHECKBOX as u32 | GROUP, ID_GAMES, [12, 340, 256, 28]),
    ctl(Class::Button, "X&em", PUSH, ID_SHOW_GAMES, [278, 340, 68, 28]),
];

const TIPS: [(i32, &str); 4] = [
    (ID_BROWSE, "Chọn file chương trình"),
    (ID_TITLE, "Chỉ loại trừ cửa sổ có tiêu đề này. Dùng * thay cho chữ bất kỳ, dấu ; để thêm tiêu đề khác"),
    (ID_GAMES, "Nhận ra game theo danh sách của Windows"),
    (ID_SHOW_GAMES, "Xem các game đã nhận ra, chọn game vẫn gõ tiếng Việt"),
];

static WIN: Win = Win::new(&CTLS, (361, 380), Some(size_column)).with(0, 13);

fn list() -> HWND {
    WIN.item(ID_LIST)
}

fn entry() -> HWND {
    WIN.item(ID_ENTRY)
}

fn size_column(w: &Win) {
    list_view::fill_last_column(w.item(ID_LIST), 0);
}

fn row(i: usize) -> Option<Rule> {
    Rule::parse(&list_view::text(list(), i))
}

fn rows() -> Vec<Rule> {
    (0..list_view::count(list())).filter_map(row).collect()
}

fn load_rows() {
    list_view::clear(list());
    for rule in exclude::rules() {
        list_view::add(list(), &rule.to_string());
    }
}

fn save() -> bool {
    let ok = exclude::save(&rows());
    if !ok {
        load_rows();
        window::warn(WIN.hwnd(), window::SAVE_FAILED);
    }
    size_column(&WIN);
    settings::refresh();
    ok
}

fn beep() {
    unsafe { MessageBeep(MB_ICONWARNING) };
}

fn add() {
    let line = format!("{} | {}", window::text_of(entry()), window::text_of(WIN.item(ID_TITLE)));
    let Some(rule) = Rule::parse(&line) else {
        beep();
        unsafe { SetFocus(entry()) };
        return;
    };
    if let Some(i) = rows().iter().position(|r| r.is_for(&rule.exe)) {
        send(list(), LVM_DELETEITEM, i, 0);
    }
    let i = list_view::add(list(), &rule.to_string());
    if save() {
        list_view::select(list(), i);
        window::set_text(entry(), "");
        WIN.set_item_text(ID_TITLE, "");
    }
    unsafe { SetFocus(entry()) };
}

fn delete_selected() {
    let selected = list_view::selected(list());
    if selected.is_empty() {
        return beep();
    }
    for i in selected {
        send(list(), LVM_DELETEITEM, i, 0);
    }
    save();
}

fn edit_selected() {
    if let Some(rule) = list_view::selected(list()).first().and_then(|&i| row(i)) {
        window::set_text(entry(), &rule.exe);
        WIN.set_item_text(ID_TITLE, &rule.titles);
        unsafe { SetFocus(WIN.item(ID_TITLE)) };
    }
}

fn browse() {
    let filter = w!("Chương trình (*.exe)\0*.exe\0");
    if let Some(path) = window::pick_file(WIN.hwnd(), w!("Chọn chương trình"), filter) {
        window::set_text(entry(), file_name(&path));
        unsafe { SetFocus(entry()) };
    }
}

pub fn refresh() {
    let on = SETTINGS.options() & OPT_GAMES != 0;
    send(WIN.item(ID_GAMES), BM_SETCHECK, on as WPARAM, 0);
}

pub fn reload() {
    if WIN.is_open() {
        load_rows();
        size_column(&WIN);
    }
}

extern "system" fn proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_ACTIVATE && wp & 0xFFFF != WA_INACTIVE as usize {
        tray::reload_files();
    }
    if let Some(r) = WIN.handle(msg, wp, lp) {
        return r;
    }
    match msg {
        WM_COMMAND => {
            match (wp & 0xFFFF) as i32 {
                ID_ADD => add(),
                ID_DELETE => delete_selected(),
                ID_BROWSE => browse(),
                ID_GAMES => tray::set_options(SETTINGS.options() ^ OPT_GAMES),
                ID_SHOW_GAMES => game_list::show(w),
                ID_CLOSE => WIN.close(),
                _ => {}
            }
            0
        }
        WM_NOTIFY => {
            let n = unsafe { &*(lp as *const NMHDR) };
            if n.idFrom == ID_LIST as usize
                && n.code == LVN_KEYDOWN
                && unsafe { (*(lp as *const NMLVKEYDOWN)).wVKey } == VK_DELETE
            {
                delete_selected();
            }
            if n.idFrom == ID_LIST as usize && n.code == NM_DBLCLK {
                edit_selected();
            }
            0
        }
        _ => unsafe { DefWindowProcW(w, msg, wp, lp) },
    }
}

pub fn close() {
    WIN.close();
}

pub fn show(owner: HWND) {
    if !WIN.create(w!("GotiengvietExclude"), Some(proc), "Loại trừ ứng dụng", owner) {
        return;
    }
    list_view::init(list(), &[""]);
    load_rows();
    refresh();
    send(entry(), CB_LIMITTEXT, 260, 0);
    send(WIN.item(ID_TITLE), EM_LIMITTEXT, 1000, 0);
    WIN.add_tips(&TIPS);
    size_column(&WIN);
    WIN.show(ID_ENTRY);
    for name in process::running() {
        send(entry(), CB_ADDSTRING, 0, wide(&name).as_ptr() as LPARAM);
    }
}

pub fn dialog_message(msg: &MSG) -> bool {
    WIN.dialog_message(msg)
}
