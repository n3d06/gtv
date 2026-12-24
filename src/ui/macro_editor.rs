use std::cell::RefCell;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::SystemServices::SS_LEFT;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus, VK_DELETE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

use crate::data::macros::{self, Macro};
use crate::sys::wide;
use crate::ui::window::{self, Class, Ctl, Win, ctl, send};
use crate::ui::{list_view, settings, tray};

const ID_ADD: i32 = IDOK;
const ID_CLOSE: i32 = IDCANCEL;
const ID_DELETE: i32 = 10;
const ID_SAVE: i32 = 11;
const ID_LOAD: i32 = 12;
const ID_KEY: i32 = 13;
const ID_VALUE: i32 = 14;
const ID_LIST: i32 = 15;
const ID_VARS: i32 = 16;

const GROUP: u32 = WS_GROUP | WS_TABSTOP;
const PUSH: u32 = BS_PUSHBUTTON as u32 | GROUP;
const ADD: u32 = BS_DEFPUSHBUTTON as u32 | GROUP;
const VALUE: u32 = (ES_MULTILINE | ES_WANTRETURN | ES_AUTOVSCROLL | ES_AUTOHSCROLL) as u32 | WS_VSCROLL | WS_HSCROLL;
const LIST: u32 = LVS_REPORT | LVS_SHOWSELALWAYS | LVS_NOCOLUMNHEADER | WS_BORDER | GROUP;

static CTLS: [Ctl; 11] = [
    ctl(Class::Static, "Thay thế:", SS_LEFT, 20, [12, 14, 86, 16]),
    ctl(Class::Static, "Cho:", SS_LEFT, 21, [109, 14, 44, 16]),
    ctl(Class::Edit, "", ES_AUTOHSCROLL as u32 | WS_BORDER | GROUP, ID_KEY, [12, 38, 89, 28]),
    ctl(Class::Edit, "", VALUE | WS_BORDER | GROUP, ID_VALUE, [109, 38, 373, 122]),
    ctl(Class::Button, "&Thêm", ADD, ID_ADD, [494, 170, 58, 32]),
    ctl(Class::Button, "&Xóa", PUSH, ID_DELETE, [494, 208, 58, 32]),
    ctl(Class::Button, "&Lưu", PUSH, ID_SAVE, [494, 384, 58, 32]),
    ctl(Class::Button, "Đó&ng", PUSH, ID_CLOSE, [494, 424, 58, 32]),
    ctl(Class::List, "", LIST, ID_LIST, [12, 170, 471, 284]),
    ctl(Class::Button, "Tải từ &file...", PUSH, ID_LOAD, [12, 466, 93, 32]),
    ctl(Class::Button, "Chèn &biến", PUSH, ID_VARS, [113, 466, 93, 32]),
];

const TIPS: [(i32, &str); 1] =
    [(ID_VARS, "Chèn ngày giờ, nội dung Clipboard, số đếm... Khi gõ tắt, bộ gõ thay biến bằng giá trị lúc đó")];

const VARS: [(&str, &str); 14] = [
    ("Ngày (24/12/2026)", "%dd/MM/yyyy%"),
    ("Giờ (09:05)", "%HH:mm%"),
    ("Thứ trong tuần", "%dddd%"),
    ("Ngày mai", "%+1d%%dd/MM/yyyy%"),
    ("Ngày này tháng sau", "%+1M%%dd/MM/yyyy%"),
    ("Tuần trong năm", "%WEEK%"),
    ("", ""),
    ("Chữ trong Clipboard", "%CLIPBOARD%"),
    ("Đọc số trong Clipboard thành chữ", "%DOCSO%"),
    ("", ""),
    ("Số đếm (1, 2, 3)", "%COUNTER%"),
    ("Số đếm ba chữ số (001, 002)", "%COUNTER:000%"),
    ("Số ngẫu nhiên từ 1 đến 100", "%RANDOM:1-100%"),
    ("Mã GUID mới", "%GUID%"),
];

static WIN: Win = Win::new(&CTLS, (565, 510), Some(size_columns)).with(0, 13);

#[derive(Default)]
struct Table {
    rows: Vec<Macro>,
    unsaved: bool,
}

thread_local! {
    static TABLE: RefCell<Table> = const { RefCell::new(Table { rows: Vec::new(), unsaved: false }) };
}

fn list() -> HWND {
    WIN.item(ID_LIST)
}

fn size_columns(w: &Win) {
    let lv = w.item(ID_LIST);
    send(lv, LVM_SETCOLUMNWIDTH, 0, w.scale(97) as LPARAM);
    list_view::fill_last_column(lv, 1);
}

fn find(rows: &[Macro], key: &str) -> Option<usize> {
    let key = key.to_lowercase();
    rows.iter().position(|m| m.key.to_lowercase() == key)
}

fn put(t: &mut Table, m: Macro) -> bool {
    match find(&t.rows, &m.key) {
        Some(i) if t.rows[i] == m => return false,
        Some(i) => t.rows[i] = m,
        None => t.rows.push(m),
    }
    t.unsaved = true;
    true
}

fn show_rows() {
    // Chép ra trước: gửi lệnh cho danh sách sẽ gọi lại proc.
    let rows = TABLE.with_borrow_mut(|t| {
        t.rows.sort_by_cached_key(|m| m.key.to_lowercase());
        t.rows.clone()
    });
    let lv = list();
    list_view::clear(lv);
    for m in rows {
        let i = list_view::add(lv, &m.key);
        list_view::set(lv, i, 1, &m.value.replace('\n', " "));
    }
    size_columns(&WIN);
}

fn load_saved() {
    TABLE.set(Table { rows: macros::list(), unsaved: false });
    show_rows();
}

fn read_entry() -> (String, String) {
    let text = |id| window::text_of(WIN.item(id)).replace("\r\n", "\n").trim().to_owned();
    (text(ID_KEY), text(ID_VALUE))
}

fn update_buttons() {
    let (key, value) = read_entry();
    let (exists, same, unsaved) = TABLE.with_borrow(|t| {
        let old = find(&t.rows, &key).map(|i| &t.rows[i]);
        (old.is_some(), old.is_some_and(|m| m.key == key && m.value == value), t.unsaved)
    });
    WIN.set_item_text(ID_ADD, if exists { "&Sửa" } else { "&Thêm" });
    WIN.enable(ID_ADD, !key.is_empty() && !value.is_empty() && !same);
    WIN.enable(ID_SAVE, unsaved);
}

fn focus_key() {
    let h = WIN.item(ID_KEY);
    unsafe { SetFocus(h) };
    send(h, EM_SETSEL, 0, -1);
}

fn add() {
    let (key, value) = read_entry();
    let Some(m) = Macro::new(&key, &value) else {
        window::warn(WIN.hwnd(), "Chữ tắt chỉ gồm chữ cái và chữ số, có ít nhất một chữ cái.");
        return focus_key();
    };
    TABLE.with_borrow_mut(|t| put(t, m));
    show_rows();
    if let Some(i) = TABLE.with_borrow(|t| find(&t.rows, &key)) {
        list_view::select(list(), i);
    }
    focus_key();
    update_buttons();
}

fn delete_selected() {
    let selected = list_view::selected(list());
    if selected.is_empty() {
        unsafe { MessageBeep(MB_ICONWARNING) };
        return;
    }
    TABLE.with_borrow_mut(|t| {
        for i in selected {
            t.rows.remove(i);
        }
        t.unsaved = true;
    });
    show_rows();
    update_buttons();
}

fn edit_selected() {
    let [i] = list_view::selected(list())[..] else { return };
    if let Some(m) = TABLE.with_borrow(|t| t.rows.get(i).cloned()) {
        WIN.set_item_text(ID_KEY, &m.key);
        WIN.set_item_text(ID_VALUE, &m.value.replace('\n', "\r\n"));
        update_buttons(); // ô nhiều dòng không báo EN_CHANGE khi chữ do mình điền
    }
}

fn save() -> bool {
    let ok = TABLE.with_borrow_mut(|t| {
        let ok = macros::save(&t.rows);
        t.unsaved &= !ok;
        ok
    });
    if !ok {
        window::warn(WIN.hwnd(), window::SAVE_FAILED);
    }
    settings::refresh();
    ok
}

fn close() {
    unsafe { EnableWindow(GetWindow(WIN.hwnd(), GW_OWNER), 1) };
    WIN.close();
}

fn ask_close() {
    if TABLE.with_borrow(|t| t.unsaved) {
        let text = w!("Bảng gõ tắt có thay đổi chưa lưu. Lưu lại không?");
        match unsafe { MessageBoxW(WIN.hwnd(), text, w!("gotiengviet"), MB_YESNOCANCEL | MB_ICONQUESTION) } {
            IDYES if save() => {}
            IDNO => {}
            _ => return,
        }
    }
    close();
}

fn insert_variable() {
    let button = WIN.item(ID_VARS);
    let mut r = RECT::default();
    tray::apply_menu_theme(window::dark());
    let picked = unsafe {
        let menu = CreatePopupMenu();
        for (i, (label, value)) in VARS.iter().enumerate() {
            let kind = if value.is_empty() { MF_SEPARATOR } else { MF_STRING };
            AppendMenuW(menu, kind, i + 1, wide(label).as_ptr());
        }
        GetWindowRect(button, &mut r);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_NOANIMATION | TPM_BOTTOMALIGN;
        let cmd = TrackPopupMenu(menu, flags, r.left, r.top, 0, WIN.hwnd(), std::ptr::null());
        DestroyMenu(menu);
        cmd as usize
    };
    let Some((_, value)) = picked.checked_sub(1).and_then(|i| VARS.get(i)) else { return };
    let h = WIN.item(ID_VALUE);
    unsafe { SetFocus(h) };
    send(h, EM_REPLACESEL, 1, wide(value).as_ptr() as LPARAM);
    update_buttons();
}

fn load_file() {
    let filter = w!("File văn bản (*.txt)\0*.txt\0Tất cả (*.*)\0*.*\0");
    let Some(path) = window::pick_file(WIN.hwnd(), w!("Chọn file gõ tắt"), filter) else { return };
    let new = std::fs::read(path).map(|b| macros::parse(&String::from_utf8_lossy(&b))).unwrap_or_default();
    if new.is_empty() {
        return window::warn(WIN.hwnd(), "Không đọc được dòng gõ tắt nào trong file này.");
    }
    TABLE.with_borrow_mut(|t| {
        for m in new {
            put(t, m);
        }
    });
    show_rows();
    update_buttons();
}

pub fn reload() {
    if WIN.is_open() && !TABLE.with_borrow(|t| t.unsaved) {
        load_saved();
        update_buttons();
    }
}

extern "system" fn proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ACTIVATE if wp & 0xFFFF != WA_INACTIVE as usize => tray::reload_files(),
        WM_CLOSE => {
            ask_close();
            return 0;
        }
        _ => {}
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
                (ID_LOAD, _) => load_file(),
                (ID_VARS, _) => insert_variable(),
                (ID_KEY | ID_VALUE, EN_CHANGE) => update_buttons(),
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
    if !WIN.create(w!("GotiengvietMacros"), Some(proc), "Bảng gõ tắt", owner) {
        return;
    }
    if !owner.is_null() {
        unsafe { EnableWindow(owner, 0) };
    }
    list_view::init(list(), &["", ""]);
    send(WIN.item(ID_KEY), EM_LIMITTEXT, 31, 0);
    send(WIN.item(ID_VALUE), EM_LIMITTEXT, 2048, 0);
    WIN.add_tips(&TIPS);
    load_saved();
    update_buttons();
    WIN.show(ID_KEY);
}

pub fn dialog_message(msg: &MSG) -> bool {
    WIN.dialog_message(msg)
}
