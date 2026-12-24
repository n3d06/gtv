use std::cell::RefCell;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::SystemServices::{SS_CENTERIMAGE, SS_LEFT};
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus, VK_DELETE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

use crate::input::methods::{self, ACTIONS, Act, Keys, NAMES};
use crate::sys::wide;
use crate::ui::window::{self, Class, Ctl, Win, ctl, send};
use crate::ui::{list_view, settings};

const ID_ADD: i32 = IDOK;
const ID_CLOSE: i32 = IDCANCEL;
const ID_DELETE: i32 = 10;
const ID_SAVE: i32 = 11;
const ID_LOAD: i32 = 12;
const ID_KEY: i32 = 13;
const ID_ACTION: i32 = 14;
const ID_LIST: i32 = 15;
const ID_PRESET: i32 = 16;

const GROUP: u32 = WS_GROUP | WS_TABSTOP;
const PUSH: u32 = BS_PUSHBUTTON as u32 | GROUP;
const ADD: u32 = BS_DEFPUSHBUTTON as u32 | GROUP;
const COMBO: u32 = CBS_DROPDOWNLIST as u32 | WS_VSCROLL | GROUP;
const LABEL: u32 = SS_LEFT | SS_CENTERIMAGE;
const LIST: u32 = LVS_REPORT | LVS_SHOWSELALWAYS | LVS_NOCOLUMNHEADER | LVS_SINGLESEL | WS_BORDER | GROUP;

static CTLS: [Ctl; 12] = [
    ctl(Class::Static, "Kiểu gõ sẵn có", LABEL, 20, [12, 12, 96, 24]),
    ctl(Class::Combo, "", COMBO, ID_PRESET, [112, 12, 222, 260]),
    ctl(Class::Button, "Nạ&p kiểu gõ này", PUSH, ID_LOAD, [344, 10, 124, 28]),
    ctl(Class::Static, "Phím", LABEL, 21, [12, 48, 96, 24]),
    ctl(Class::Edit, "", ES_CENTER as u32 | WS_BORDER | GROUP, ID_KEY, [112, 48, 40, 24]),
    ctl(Class::Static, "Dùng cho", LABEL, 22, [12, 82, 96, 24]),
    ctl(Class::Combo, "", COMBO, ID_ACTION, [112, 82, 356, 330]),
    ctl(Class::Button, "&Thêm", ADD, ID_ADD, [400, 118, 68, 28]),
    ctl(Class::Button, "&Xóa", PUSH, ID_DELETE, [400, 154, 68, 28]),
    ctl(Class::List, "", LIST, ID_LIST, [12, 118, 376, 262]),
    ctl(Class::Button, "&Lưu", PUSH, ID_SAVE, [400, 316, 68, 28]),
    ctl(Class::Button, "Đó&ng", PUSH, ID_CLOSE, [400, 352, 68, 28]),
];

const TIPS: [(i32, &str); 3] = [
    (ID_LOAD, "Lấy các phím của kiểu gõ này để sửa tiếp"),
    (ID_KEY, "Một chữ cái, chữ số hoặc dấu trên bàn phím. Chữ hoa và chữ thường như nhau"),
    (ID_SAVE, "Lưu và chuyển sang kiểu gõ tự định nghĩa"),
];

static WIN: Win = Win::new(&CTLS, (480, 392), Some(size_columns)).with(0, 13);

thread_local! {
    static KEYS: RefCell<Keys> = const { RefCell::new(methods::EMPTY) };
}

fn list() -> HWND {
    WIN.item(ID_LIST)
}

fn size_columns(w: &Win) {
    let lv = w.item(ID_LIST);
    send(lv, LVM_SETCOLUMNWIDTH, 0, w.scale(48) as LPARAM);
    list_view::fill_last_column(lv, 1);
}

fn keys() -> Keys {
    KEYS.with_borrow(|k| *k)
}

fn rows() -> Vec<(char, Act)> {
    keys().list().collect()
}

fn action_index(act: Act) -> Option<usize> {
    ACTIONS.iter().position(|a| a.0 == act)
}

fn show_rows() {
    let lv = list();
    list_view::clear(lv);
    for (key, act) in rows() {
        let i = list_view::add(lv, &key.to_uppercase().to_string());
        list_view::set(lv, i, 1, action_index(act).map_or("", |a| ACTIONS[a].2));
    }
    size_columns(&WIN);
}

fn set_keys(keys: Keys) {
    KEYS.set(keys);
    show_rows();
    update_buttons();
}

fn entry() -> Option<char> {
    window::text_of(WIN.item(ID_KEY)).chars().next().map(|c| c.to_ascii_lowercase()).filter(|&c| methods::can_map(c))
}

fn picked(id: i32) -> usize {
    send(WIN.item(id), CB_GETCURSEL, 0, 0) as usize
}

fn update_buttons() {
    let old = entry().map(|k| keys().get(k as u8));
    let act = ACTIONS.get(picked(ID_ACTION)).map(|a| a.0);
    WIN.set_item_text(ID_ADD, if old.is_some_and(|a| a != Act::None) { "&Sửa" } else { "&Thêm" });
    WIN.enable(ID_ADD, old.is_some() && act.is_some() && old != act);
    WIN.enable(ID_SAVE, keys() != methods::EMPTY && keys() != methods::custom());
}

fn focus_key() {
    let h = WIN.item(ID_KEY);
    unsafe { SetFocus(h) };
    send(h, EM_SETSEL, 0, -1);
}

fn add() {
    let (Some(key), Some(a)) = (entry(), ACTIONS.get(picked(ID_ACTION))) else { return };
    let mut all = keys();
    all.set(key, a.0);
    set_keys(all);
    if let Some(i) = rows().iter().position(|r| r.0 == key) {
        list_view::select(list(), i);
    }
    focus_key();
}

fn delete_selected() {
    let row = list_view::selected(list()).first().and_then(|&i| rows().get(i).copied());
    let Some((key, _)) = row else {
        unsafe { MessageBeep(MB_ICONWARNING) };
        return;
    };
    let mut all = keys();
    all.set(key, Act::None);
    set_keys(all);
}

fn edit_selected() {
    let [i] = list_view::selected(list())[..] else { return };
    if let Some(&(key, act)) = rows().get(i) {
        WIN.set_item_text(ID_KEY, &key.to_uppercase().to_string());
        send(WIN.item(ID_ACTION), CB_SETCURSEL, action_index(act).unwrap_or(usize::MAX), 0);
        update_buttons();
    }
}

fn save() -> bool {
    if !methods::save(&keys()) {
        window::warn(WIN.hwnd(), window::SAVE_FAILED);
        return false;
    }
    settings::set_method(methods::CUSTOM);
    settings::refresh();
    true
}

fn close() {
    unsafe { EnableWindow(GetWindow(WIN.hwnd(), GW_OWNER), 1) };
    WIN.close();
}

fn ask_close() {
    if keys() != methods::custom() && keys() != methods::EMPTY {
        let text = w!("Kiểu gõ có thay đổi chưa lưu. Lưu lại không?");
        match unsafe { MessageBoxW(WIN.hwnd(), text, w!("gotiengviet"), MB_YESNOCANCEL | MB_ICONQUESTION) } {
            IDYES if save() => {}
            IDNO => {}
            _ => return,
        }
    }
    close();
}

extern "system" fn proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_CLOSE {
        ask_close();
        return 0;
    }
    if let Some(r) = WIN.handle(msg, wp, lp) {
        return r;
    }
    match msg {
        WM_COMMAND => {
            match ((wp & 0xFFFF) as i32, (wp >> 16) as u32) {
                (ID_ADD, _) => add(),
                (ID_DELETE, _) => delete_selected(),
                (ID_SAVE, _) if save() => close(),
                (ID_CLOSE, _) => ask_close(),
                (ID_LOAD, _) => set_keys(methods::keys(picked(ID_PRESET))),
                (ID_KEY, EN_CHANGE) | (ID_ACTION, CBN_SELCHANGE) => update_buttons(),
                _ => {}
            }
            0
        }
        WM_NOTIFY => {
            let n = unsafe { &*(lp as *const NMHDR) };
            if n.idFrom == ID_LIST as usize {
                if n.code == LVN_KEYDOWN && unsafe { (*(lp as *const NMLVKEYDOWN)).wVKey } == VK_DELETE {
                    delete_selected();
                } else if n.code == LVN_ITEMCHANGED
                    && unsafe { (*(lp as *const NMLISTVIEW)).uNewState } & LVIS_SELECTED != 0
                {
                    edit_selected();
                }
            }
            0
        }
        _ => unsafe { DefWindowProcW(w, msg, wp, lp) },
    }
}

pub fn show(owner: HWND) {
    if !WIN.create(w!("GotiengvietMethod"), Some(proc), "Kiểu gõ tự định nghĩa", owner) {
        return;
    }
    if !owner.is_null() {
        unsafe { EnableWindow(owner, 0) };
    }
    list_view::init(list(), &["", ""]);
    let add = |id, s: &str| send(WIN.item(id), CB_ADDSTRING, 0, wide(s).as_ptr() as LPARAM);
    for name in &NAMES[..methods::CUSTOM] {
        add(ID_PRESET, name);
    }
    for (_, _, label) in ACTIONS {
        add(ID_ACTION, label);
    }
    send(WIN.item(ID_PRESET), CB_SETCURSEL, 0, 0);
    send(WIN.item(ID_ACTION), CB_SETMINVISIBLE, 12, 0);
    send(WIN.item(ID_KEY), EM_LIMITTEXT, 1, 0);
    WIN.add_tips(&TIPS);
    set_keys(methods::custom());
    WIN.show(ID_KEY);
}

pub fn dialog_message(msg: &MSG) -> bool {
    WIN.dialog_message(msg)
}
