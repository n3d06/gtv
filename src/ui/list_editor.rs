//! Cửa sổ sửa danh sách app loại trừ và gõ tắt: một ô nhập, nút Thêm, danh sách một cột.
//! Mỗi dòng gõ tắt hiện đúng như trong file ("vn - Việt Nam"), ô nhập đọc theo cùng quy tắc.
//! Danh sách hiển thị chính là dữ liệu: mỗi lần thêm/sửa/xóa là ghi lại cả file rồi nạp lại.

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::SystemServices::SS_LEFT;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SetFocus, VK_DELETE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::{BOOL, w};

use crate::data::exclude;
use crate::data::macros::{self, Macro};
use crate::sys::{file_name, process, wide};
use crate::ui::settings;
use crate::ui::window::{self, Class, Ctl, Win, send};

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Exclude,
    Macro,
}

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

const fn ctl(class: Class, text: &'static str, style: u32, id: i32, rect: [i32; 4]) -> Ctl {
    Ctl { class, text, style, id, rect }
}

static EXCLUDE_CTLS: [Ctl; 6] = [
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

static MACRO_CTLS: [Ctl; 6] = [
    ctl(Class::Static, "Gõ chữ tắt - nội dung, ví dụ: vn - Việt Nam", SS_LEFT, ID_LABEL, [12, 12, 436, 20]),
    ctl(Class::Edit, "", ES_AUTOHSCROLL as u32 | WS_BORDER | GROUP, ID_ENTRY, [12, 34, 340, 26]),
    ctl(Class::Button, "Thêm", ADD, ID_ADD, [360, 33, 88, 28]),
    ctl(Class::List, "", LIST, ID_LIST, [12, 72, 436, 280]),
    ctl(Class::Button, "Xóa", PUSH, ID_DELETE, [12, 364, 88, 30]),
    ctl(Class::Button, "Đóng", PUSH, ID_CLOSE, [360, 364, 88, 30]),
];

static EXCLUDE_WIN: Win = Win::new(&EXCLUDE_CTLS, (380, 362), Some(size_column), None);
static MACRO_WIN: Win = Win::new(&MACRO_CTLS, (460, 406), Some(size_column), None);

fn win(kind: Kind) -> &'static Win {
    match kind {
        Kind::Exclude => &EXCLUDE_WIN,
        Kind::Macro => &MACRO_WIN,
    }
}

fn list(kind: Kind) -> HWND {
    win(kind).item(ID_LIST)
}

fn entry(kind: Kind) -> HWND {
    win(kind).item(ID_ENTRY)
}

/// Cột duy nhất lấp kín chiều ngang (tính cả khi thanh cuộn hiện/ẩn).
fn size_column(u: &Win) {
    send(u.item(ID_LIST), LVM_SETCOLUMNWIDTH, 0, LVSCW_AUTOSIZE_USEHEADER as LPARAM);
}

fn row_count(lv: HWND) -> usize {
    send(lv, LVM_GETITEMCOUNT, 0, 0) as usize
}

fn lv_item(text: &mut [u16]) -> LVITEMW {
    LVITEMW {
        mask: LVIF_TEXT,
        pszText: text.as_mut_ptr(),
        cchTextMax: text.len() as i32,
        ..unsafe { std::mem::zeroed() }
    }
}

fn add_row(lv: HWND, text: &str) -> usize {
    let mut t = wide(text);
    let it = LVITEMW { iItem: row_count(lv) as i32, ..lv_item(&mut t) };
    send(lv, LVM_INSERTITEMW, 0, &raw const it as LPARAM) as usize
}

fn set_row(lv: HWND, i: usize, text: &str) {
    let mut t = wide(text);
    let it = lv_item(&mut t);
    send(lv, LVM_SETITEMTEXTW, i, &raw const it as LPARAM);
}

fn row(lv: HWND, i: usize) -> String {
    let mut buf = vec![0u16; 2048];
    let it = lv_item(&mut buf);
    let n = send(lv, LVM_GETITEMTEXTW, i, &raw const it as LPARAM) as usize;
    String::from_utf16_lossy(&buf[..n])
}

fn rows(lv: HWND) -> Vec<String> {
    (0..row_count(lv)).map(|i| row(lv, i)).collect()
}

fn is_selected(lv: HWND, i: usize) -> bool {
    send(lv, LVM_GETITEMSTATE, i, LVIS_SELECTED as LPARAM) as u32 & LVIS_SELECTED != 0
}

fn set_state(lv: HWND, i: usize, state: u32, mask: u32) {
    let it = LVITEMW { state, stateMask: mask, ..unsafe { std::mem::zeroed() } };
    send(lv, LVM_SETITEMSTATE, i, &raw const it as LPARAM);
}

fn select_row(lv: HWND, i: usize) {
    let both = LVIS_SELECTED | LVIS_FOCUSED;
    set_state(lv, usize::MAX, 0, LVIS_SELECTED);
    set_state(lv, i, both, both);
    send(lv, LVM_ENSUREVISIBLE, i, 0);
}

/// Chữ tắt của dòng gõ tắt; app loại trừ thì cả dòng là khóa.
fn key_of(kind: Kind, row: &str) -> Option<String> {
    match kind {
        Kind::Macro => macros::parse_line(row).map(|m| m.key),
        Kind::Exclude => Some(row.to_owned()),
    }
}

/// Dòng có cùng chữ tắt / tên exe (không phân biệt hoa/thường).
fn find_row(kind: Kind, key: &str) -> Option<usize> {
    let key = key.to_lowercase();
    rows(list(kind)).iter().position(|r| key_of(kind, r).is_some_and(|k| k.to_lowercase() == key))
}

/// Danh sách đang có trong bộ nhớ (vừa nạp từ file) lên ListView.
fn load_rows(kind: Kind) {
    let lv = list(kind);
    send(lv, LVM_DELETEALLITEMS, 0, 0);
    let lines = match kind {
        Kind::Macro => macros::list().iter().map(Macro::line).collect(),
        Kind::Exclude => exclude::names(),
    };
    for l in lines {
        add_row(lv, &l);
    }
}

/// Ghi cả danh sách đang hiện ra file. Ghi lỗi (file đang bị chương trình khác giữ) thì báo
/// và hiện lại đúng nội dung trong file.
fn save(kind: Kind) -> bool {
    let rows = rows(list(kind));
    let ok = match kind {
        Kind::Macro => macros::save(&rows.iter().filter_map(|r| macros::parse_line(r)).collect::<Vec<_>>()),
        Kind::Exclude => exclude::save(&rows),
    };
    if !ok {
        load_rows(kind);
        let text = wide("Không lưu được file danh sách. File có thể đang được chương trình khác mở.");
        unsafe { MessageBoxW(win(kind).hwnd(), text.as_ptr(), w!("gotiengviet"), MB_OK | MB_ICONWARNING) };
    }
    size_column(win(kind));
    settings::refresh();
    ok
}

/// Ô nhập thành (dòng, khóa); `None` nếu không hợp lệ.
fn read_entry(kind: Kind) -> Option<(String, String)> {
    let text = window::text_of(entry(kind));
    let text = text.trim_matches([' ', '\t']);
    match kind {
        Kind::Macro => {
            let m = macros::parse_line(text)?;
            Some((m.line(), m.key)) // viết lại cho đều một kiểu
        }
        Kind::Exclude => {
            let name = file_name(text); // dán cả đường dẫn: bộ gõ chỉ so tên file
            if name.is_empty() {
                return None;
            }
            let has_ext = name.len() > 4 && name.to_lowercase().ends_with(".exe");
            let name = if has_ext { name.to_owned() } else { format!("{name}.exe") }; // "abc" là abc.exe
            Some((name.clone(), name))
        }
    }
}

fn beep() {
    unsafe { MessageBeep(MB_ICONWARNING) };
}

fn add(kind: Kind) {
    let lv = list(kind);
    let Some((row, key)) = read_entry(kind) else {
        beep();
        unsafe { SetFocus(entry(kind)) };
        return;
    };
    let i = match find_row(kind, &key) {
        Some(i) => {
            set_row(lv, i, &row);
            i
        }
        None => add_row(lv, &row),
    };
    if save(kind) {
        select_row(lv, i);
        window::set_text(entry(kind), ""); // lưu lỗi thì giữ chữ trong ô để thử lại
    }
    unsafe { SetFocus(entry(kind)) };
}

fn delete_selected(kind: Kind) {
    let lv = list(kind);
    let selected: Vec<usize> = (0..row_count(lv)).rev().filter(|&i| is_selected(lv, i)).collect();
    if selected.is_empty() {
        return beep();
    }
    for i in selected {
        send(lv, LVM_DELETEITEM, i, 0);
    }
    save(kind);
}

/// Chữ tắt đã có thì nút thành "Lưu" (sửa nội dung), chưa có thì "Thêm".
fn update_add_label(kind: Kind) {
    let exists = read_entry(kind).is_some_and(|(_, key)| find_row(kind, &key).is_some());
    win(kind).set_item_text(ID_ADD, if exists { "Lưu" } else { "Thêm" });
}

/// Bấm một dòng gõ tắt thì đưa lên ô nhập để sửa.
fn edit_selected(kind: Kind) {
    let lv = list(kind);
    if send(lv, LVM_GETSELECTEDCOUNT, 0, 0) != 1 {
        return;
    }
    let i = send(lv, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as LPARAM);
    if i >= 0 {
        window::set_text(entry(kind), &row(lv, i as usize));
    }
}

/// Gợi ý tên exe của các cửa sổ đang mở (trừ app đã có trong danh sách).
extern "system" fn add_running_app(w: HWND, _: LPARAM) -> BOOL {
    let visible = unsafe {
        IsWindowVisible(w) != 0
            && GetWindow(w, GW_OWNER).is_null()
            && GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW == 0
            && GetWindowTextLengthW(w) > 0
    };
    if let Some(exe) = visible.then(|| process::exe_of_window(w)).flatten() {
        let box_ = entry(Kind::Exclude);
        let name = wide(&exe);
        let known = send(box_, CB_FINDSTRINGEXACT, usize::MAX, name.as_ptr() as LPARAM) != CB_ERR as LRESULT;
        if !known && find_row(Kind::Exclude, &exe).is_none() {
            send(box_, CB_ADDSTRING, 0, name.as_ptr() as LPARAM);
        }
    }
    1
}

fn fill(kind: Kind) {
    let lv = list(kind);
    send(lv, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER) as LPARAM);
    // Không cho kéo đổi độ rộng cột: kéo hẹp thì phần trống trông như thêm một cột.
    let hdr = window::list_header(lv);
    unsafe { SetWindowLongW(hdr, GWL_STYLE, GetWindowLongW(hdr, GWL_STYLE) | HDS_NOSIZING as i32) };
    let mut title = wide(if kind == Kind::Macro { "Chữ tắt - nội dung" } else { "Tên file exe" });
    let col = LVCOLUMNW { mask: LVCF_TEXT, pszText: title.as_mut_ptr(), ..unsafe { std::mem::zeroed() } };
    send(lv, LVM_INSERTCOLUMNW, 0, &raw const col as LPARAM);
    load_rows(kind);
    match kind {
        Kind::Macro => {
            send(entry(kind), EM_LIMITTEXT, 1024, 0);
        }
        Kind::Exclude => {
            send(entry(kind), CB_LIMITTEXT, 260, 0); // cho dán cả đường dẫn; read_entry cắt lấy tên
            unsafe { EnumWindows(Some(add_running_app), 0) };
        }
    }
    size_column(win(kind));
}

fn proc(kind: Kind, w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(r) = win(kind).handle(msg, wp, lp) {
        return r;
    }
    match msg {
        WM_COMMAND => {
            match (wp & 0xFFFF) as i32 {
                ID_ADD => add(kind),
                ID_DELETE => delete_selected(kind),
                ID_CLOSE => win(kind).close(),
                ID_ENTRY if kind == Kind::Macro && (wp >> 16) as u32 == EN_CHANGE => update_add_label(kind),
                _ => {}
            }
            0
        }
        WM_NOTIFY => {
            let n = unsafe { &*(lp as *const NMHDR) };
            if n.idFrom == ID_LIST as usize {
                if n.code == LVN_KEYDOWN && unsafe { (*(lp as *const NMLVKEYDOWN)).wVKey } == VK_DELETE {
                    delete_selected(kind);
                } else if n.code == LVN_ITEMCHANGED
                    && kind == Kind::Macro
                    && unsafe { (*(lp as *const NMLISTVIEW)).uNewState } & LVIS_SELECTED != 0
                {
                    edit_selected(kind);
                }
            }
            0
        }
        _ => unsafe { DefWindowProcW(w, msg, wp, lp) },
    }
}

extern "system" fn exclude_proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    proc(Kind::Exclude, w, msg, wp, lp)
}

extern "system" fn macro_proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    proc(Kind::Macro, w, msg, wp, lp)
}

pub fn show(kind: Kind, owner: HWND) {
    let created = match kind {
        Kind::Macro => MACRO_WIN.create(w!("GotiengvietMacros"), Some(macro_proc), "Danh sách gõ tắt", owner),
        Kind::Exclude => {
            EXCLUDE_WIN.create(w!("GotiengvietExclude"), Some(exclude_proc), "Danh sách app loại trừ", owner)
        }
    };
    if created {
        fill(kind);
        win(kind).show(ID_ENTRY);
    }
}

pub fn dialog_message(msg: &MSG) -> bool {
    EXCLUDE_WIN.dialog_message(msg) || MACRO_WIN.dialog_message(msg)
}
