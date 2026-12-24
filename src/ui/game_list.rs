use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::SystemServices::SS_LEFT;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

use crate::data::typed_games;
use crate::input::engine::{OPT_GAMES, SETTINGS};
use crate::sys::games;
use crate::ui::window::{self, Class, Ctl, Win, ctl, send};
use crate::ui::{list_view, tray};

const ID_CLOSE: i32 = IDCANCEL;
const ID_LABEL: i32 = 10;
const ID_LIST: i32 = 11;

const GROUP: u32 = WS_GROUP | WS_TABSTOP;
const LIST: u32 = LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS | LVS_NOCOLUMNHEADER | WS_BORDER | GROUP;

static CTLS: [Ctl; 3] = [
    ctl(Class::Static, "", SS_LEFT, ID_LABEL, [12, 14, 476, 16]),
    ctl(Class::List, "", LIST, ID_LIST, [12, 38, 476, 292]),
    ctl(Class::Button, "Đó&ng", BS_DEFPUSHBUTTON as u32 | GROUP, ID_CLOSE, [420, 340, 68, 28]),
];

static WIN: Win = Win::new(&CTLS, (500, 380), Some(size_columns)).with(0, 13);
static FILLING: AtomicBool = AtomicBool::new(false);

fn list() -> HWND {
    WIN.item(ID_LIST)
}

fn size_columns(w: &Win) {
    send(w.item(ID_LIST), LVM_SETCOLUMNWIDTH, 0, w.scale(200) as LPARAM);
    list_view::fill_last_column(w.item(ID_LIST), 1);
}

fn sync_checks() {
    FILLING.store(true, Relaxed);
    for i in 0..list_view::count(list()) {
        list_view::check(list(), i, !typed_games::has(&list_view::text(list(), i)));
    }
    FILLING.store(false, Relaxed);
}

pub fn reload() {
    if !WIN.is_open() {
        return;
    }
    fill();
}

fn fill() {
    let found = games::list();
    WIN.set_item_text(
        ID_LABEL,
        if found.is_empty() {
            "Windows chưa nhận ra game nào trên máy này"
        } else if SETTINGS.options() & OPT_GAMES == 0 {
            "Chức năng này đang tắt. Đây là các game Windows đã nhận ra"
        } else {
            "Bỏ dấu game nào thì vẫn gõ tiếng Việt trong game đó"
        },
    );
    FILLING.store(true, Relaxed);
    list_view::clear(list());
    for (folder, exe) in found {
        let i = list_view::add(list(), &exe);
        list_view::set(list(), i, 1, &folder);
    }
    sync_checks();
    size_columns(&WIN);
}

fn on_check(n: &NMLISTVIEW) {
    let image = |state: u32| (state & LVIS_STATEIMAGEMASK) >> 12;
    if FILLING.load(Relaxed) || image(n.uOldState) == 0 || image(n.uOldState) == image(n.uNewState) {
        return;
    }
    let exe = list_view::text(list(), n.iItem as usize);
    let ok = typed_games::set(&exe, image(n.uNewState) == 1);
    sync_checks();
    if !ok {
        window::warn(WIN.hwnd(), window::SAVE_FAILED);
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
        WM_COMMAND if (wp & 0xFFFF) as i32 == ID_CLOSE => {
            WIN.close();
            0
        }
        WM_NOTIFY => {
            let n = unsafe { &*(lp as *const NMHDR) };
            if n.idFrom == ID_LIST as usize && n.code == LVN_ITEMCHANGED {
                on_check(unsafe { &*(lp as *const NMLISTVIEW) });
            }
            0
        }
        _ => unsafe { DefWindowProcW(w, msg, wp, lp) },
    }
}

pub fn show(owner: HWND) {
    if !WIN.create(w!("GotiengvietGames"), Some(proc), "Danh sách game", owner) {
        return;
    }
    list_view::init(list(), &["", ""]);
    let boxes = LVS_EX_CHECKBOXES | LVS_EX_INFOTIP | LVS_EX_LABELTIP;
    send(list(), LVM_SETEXTENDEDLISTVIEWSTYLE, boxes as WPARAM, boxes as LPARAM);
    fill();
    WIN.move_beside(owner);
    WIN.show(ID_LIST);
}

pub fn dialog_message(msg: &MSG) -> bool {
    WIN.dialog_message(msg)
}
