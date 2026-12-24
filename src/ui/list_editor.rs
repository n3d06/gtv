use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::SystemServices::SS_LEFT;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SetFocus, VK_DELETE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

use crate::data::exclude;
use crate::sys::{file_name, process, wide};
use crate::ui::window::{self, Class, Ctl, Win, ctl, send};
use crate::ui::{list_view, settings, tray};

const ID_ADD: i32 = IDOK;
const ID_CLOSE: i32 = IDCANCEL;
const ID_DELETE: i32 = 10;
const ID_LIST: i32 = 11;
const ID_ENTRY: i32 = 12;
const ID_LABEL: i32 = 13;
const ID_BROWSE: i32 = 14;

const GROUP: u32 = WS_GROUP | WS_TABSTOP;
const PUSH: u32 = BS_PUSHBUTTON as u32 | GROUP;
const ADD: u32 = BS_DEFPUSHBUTTON as u32 | GROUP;
const ENTRY: u32 = (CBS_DROPDOWN | CBS_SORT | CBS_AUTOHSCROLL) as u32 | WS_VSCROLL | GROUP;
const LIST: u32 = LVS_REPORT | LVS_SHOWSELALWAYS | LVS_NOCOLUMNHEADER | LVS_SORTASCENDING | WS_BORDER | GROUP;

static CTLS: [Ctl; 7] = [
    ctl(Class::Static, "Tên file c.trình (filename.exe)", SS_LEFT, ID_LABEL, [12, 14, 334, 16]),
    ctl(Class::Combo, "", ENTRY, ID_ENTRY, [12, 38, 256, 260]),
    ctl(Class::Button, "...", PUSH, ID_BROWSE, [278, 38, 68, 24]),
    ctl(Class::Button, "&Thêm", ADD, ID_ADD, [278, 74, 68, 28]),
    ctl(Class::Button, "&Xoá", PUSH, ID_DELETE, [278, 110, 68, 28]),
    ctl(Class::List, "", LIST, ID_LIST, [12, 74, 256, 228]),
    ctl(Class::Button, "Đó&ng", PUSH, ID_CLOSE, [278, 274, 68, 28]),
];

const TIPS: [(i32, &str); 1] = [(ID_BROWSE, "Chọn file chương trình")];

static WIN: Win = Win::new(&CTLS, (361, 312), Some(size_column)).with(0, 13);

fn list() -> HWND {
    WIN.item(ID_LIST)
}

fn entry() -> HWND {
    WIN.item(ID_ENTRY)
}

fn size_column(w: &Win) {
    list_view::fill_last_column(w.item(ID_LIST), 0);
}

fn rows() -> Vec<String> {
    (0..list_view::count(list())).map(|i| list_view::text(list(), i)).collect()
}

fn find_row(name: &str) -> Option<usize> {
    let name = name.to_lowercase();
    rows().iter().position(|r| r.to_lowercase() == name)
}

fn load_rows() {
    list_view::clear(list());
    for name in exclude::names() {
        list_view::add(list(), &name);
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
    let Some(name) = exclude::normalize(&window::text_of(entry())) else {
        beep();
        unsafe { SetFocus(entry()) };
        return;
    };
    let i = match find_row(&name) {
        Some(i) => {
            list_view::set(list(), i, 0, &name);
            i
        }
        None => list_view::add(list(), &name),
    };
    if save() {
        list_view::select(list(), i);
        window::set_text(entry(), "");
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

fn browse() {
    let filter = w!("Chương trình (*.exe)\0*.exe\0");
    if let Some(path) = window::pick_file(WIN.hwnd(), w!("Chọn chương trình"), filter) {
        window::set_text(entry(), file_name(&path));
        unsafe { SetFocus(entry()) };
    }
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
    send(entry(), CB_LIMITTEXT, 260, 0);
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
