//! Danh sách app loại trừ.

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::SystemServices::SS_LEFT;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SetFocus, VK_DELETE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::{BOOL, w};

use crate::data::exclude;
use crate::sys::{process, wide};
use crate::ui::window::{self, Class, Ctl, Win, ctl, send};
use crate::ui::{list_view, settings, tray};

const ID_ADD: i32 = IDOK;
const ID_CLOSE: i32 = IDCANCEL;
const ID_DELETE: i32 = 10;
const ID_LIST: i32 = 11;
const ID_ENTRY: i32 = 12;
const ID_LABEL: i32 = 13;

const GROUP: u32 = WS_GROUP | WS_TABSTOP;
const PUSH: u32 = BS_PUSHBUTTON as u32 | GROUP;
const ADD: u32 = BS_DEFPUSHBUTTON as u32 | GROUP;
const LIST: u32 = LVS_REPORT | LVS_SHOWSELALWAYS | LVS_NOSORTHEADER | WS_BORDER | GROUP;

static CTLS: [Ctl; 6] = [
    ctl(Class::Static, "Chọn app đang mở hoặc gõ tên file exe:", SS_LEFT, ID_LABEL, [12, 12, 356, 20]),
    ctl(
        Class::Combo,
        "",
        (CBS_DROPDOWN | CBS_SORT | CBS_AUTOHSCROLL) as u32 | WS_VSCROLL | GROUP,
        ID_ENTRY,
        [12, 34, 260, 240],
    ),
    ctl(Class::Button, "Thêm", ADD, ID_ADD, [280, 33, 88, 28]),
    ctl(Class::List, "", LIST, ID_LIST, [12, 72, 356, 236]),
    ctl(Class::Button, "Xóa", PUSH, ID_DELETE, [12, 320, 88, 30]),
    ctl(Class::Button, "Đóng", PUSH, ID_CLOSE, [280, 320, 88, 30]),
];

static WIN: Win = Win::new(&CTLS, (380, 362), Some(size_column));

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

extern "system" fn add_running_app(w: HWND, _: LPARAM) -> BOOL {
    let visible = unsafe {
        IsWindowVisible(w) != 0
            && GetWindow(w, GW_OWNER).is_null()
            && GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW == 0
            && GetWindowTextLengthW(w) > 0
    };
    if let Some(exe) = visible.then(|| process::exe_of_window(w)).flatten() {
        let name = wide(&exe);
        let known = send(entry(), CB_FINDSTRINGEXACT, usize::MAX, name.as_ptr() as LPARAM) != CB_ERR as LRESULT;
        if !known && find_row(&exe).is_none() {
            send(entry(), CB_ADDSTRING, 0, name.as_ptr() as LPARAM);
        }
    }
    1
}

/// File bị sửa ngoài app: nạp lại để lần lưu sau không ghi đè phần đã sửa.
pub fn reload() {
    if WIN.is_open() {
        load_rows();
        size_column(&WIN);
    }
}

extern "system" fn proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // Quay lại từ trình sửa file thì nạp lại ngay, không chờ nhịp 3 giây.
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

pub fn show(owner: HWND) {
    if !WIN.create(w!("GotiengvietExclude"), Some(proc), "Danh sách app loại trừ", owner) {
        return;
    }
    list_view::init(list(), &["Tên file exe"]);
    // Không cho kéo đổi độ rộng cột: kéo hẹp thì phần trống trông như thêm một cột.
    let hdr = window::list_header(list());
    unsafe { SetWindowLongW(hdr, GWL_STYLE, GetWindowLongW(hdr, GWL_STYLE) | HDS_NOSIZING as i32) };
    load_rows();
    send(entry(), CB_LIMITTEXT, 260, 0);
    unsafe { EnumWindows(Some(add_running_app), 0) };
    size_column(&WIN);
    WIN.show(ID_ENTRY);
}

pub fn dialog_message(msg: &MSG) -> bool {
    WIN.dialog_message(msg)
}
