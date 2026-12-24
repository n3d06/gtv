use std::fs;
use std::path::Path;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::SystemServices::{SS_CENTERIMAGE, SS_LEFT, SS_NOPREFIX, SS_PATHELLIPSIS};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::{PCWSTR, w};

use crate::data::charset::{self, Case, Job, NAMES};
use crate::input::clip;
use crate::input::engine::{Pick, SETTINGS};
use crate::sys::{file_name, wide};
use crate::ui::tray;
use crate::ui::window::{self, Class, Ctl, Win, ctl, send};

const ID_CLIPBOARD: i32 = IDOK;
const ID_CLOSE: i32 = IDCANCEL;
const ID_FILE: i32 = 10;
const ID_SWAP: i32 = 11;
const ID_FROM: i32 = 12;
const ID_TO: i32 = 13;
const ID_STATUS: i32 = 14;
const ID_CASE: i32 = 20;
const ID_NO_MARKS: i32 = 24;

const GROUP: u32 = WS_GROUP | WS_TABSTOP;
const PUSH: u32 = BS_PUSHBUTTON as u32 | GROUP;
const CHECK: u32 = BS_CHECKBOX as u32 | GROUP;
const COMBO: u32 = CBS_DROPDOWNLIST as u32 | WS_VSCROLL | GROUP;
const LABEL: u32 = SS_LEFT | SS_CENTERIMAGE;

static CTLS: [Ctl; 14] = [
    ctl(Class::Static, "Nguồn", LABEL, 30, [12, 14, 42, 24]),
    ctl(Class::Combo, "", COMBO, ID_FROM, [58, 14, 200, 330]),
    ctl(Class::Static, "Đích", LABEL, 31, [12, 48, 42, 24]),
    ctl(Class::Combo, "", COMBO, ID_TO, [58, 48, 200, 330]),
    ctl(Class::Button, "Đổ&i chỗ", PUSH, ID_SWAP, [58, 82, 84, 28]),
    ctl(Class::Button, "Chữ &thường", CHECK, ID_CASE, [286, 14, 160, 20]),
    ctl(Class::Button, "Chữ &hoa", CHECK, ID_CASE + 1, [286, 38, 160, 20]),
    ctl(Class::Button, "Hoa đầ&u câu", CHECK, ID_CASE + 2, [286, 62, 160, 20]),
    ctl(Class::Button, "Hoa đầu mỗi t&ừ", CHECK, ID_CASE + 3, [286, 86, 160, 20]),
    ctl(Class::Button, "&Bỏ dấu tiếng Việt", CHECK, ID_NO_MARKS, [286, 110, 160, 20]),
    ctl(Class::Static, "", LABEL | SS_NOPREFIX | SS_PATHELLIPSIS, ID_STATUS, [12, 140, 434, 20]),
    ctl(Class::Button, "Chuyển &Clipboard", BS_DEFPUSHBUTTON as u32 | GROUP, ID_CLIPBOARD, [12, 170, 130, 30]),
    ctl(Class::Button, "Chuyển &file", PUSH, ID_FILE, [150, 170, 100, 30]),
    ctl(Class::Button, "Đó&ng", PUSH, ID_CLOSE, [378, 170, 68, 30]),
];

const TIPS: [(i32, &str); 2] = [
    (ID_CLIPBOARD, "Chuyển đoạn chữ vừa chép. Kết quả là chữ thường, không giữ phông và màu"),
    (ID_FILE, "Chuyển một file văn bản sang file khác"),
];

const TEXT_FILES: PCWSTR = w!("File văn bản (*.txt)\0*.txt\0Tất cả (*.*)\0*.*\0");
const MAX_FILE: u64 = 64 << 20;

const CASES: [Case; 4] = [Case::Lower, Case::Upper, Case::Sentence, Case::Words];
const CASE_SHIFT: u32 = 20;
const NO_MARKS: u32 = 1 << 23;

static WIN: Win = Win::new(&CTLS, (458, 212), None).with(0, 13);

/// Số kiểu chữ hoa thường đang chọn; 0 là giữ nguyên.
fn case_index() -> usize {
    (SETTINGS.charsets() >> CASE_SHIFT & 7) as usize
}

fn job() -> Job {
    Job {
        from: SETTINGS.charset(Pick::From),
        to: SETTINGS.charset(Pick::To),
        case: case_index().checked_sub(1).and_then(|i| CASES.get(i)).copied().unwrap_or_default(),
        no_marks: SETTINGS.charsets() & NO_MARKS != 0,
    }
}

fn set_case(index: usize) {
    tray::set_charsets(SETTINGS.charsets() & !(7 << CASE_SHIFT) | (index as u32) << CASE_SHIFT);
}

fn refresh() {
    let job = job();
    for (id, cs) in [(ID_FROM, job.from), (ID_TO, job.to)] {
        send(WIN.item(id), CB_SETCURSEL, cs, 0);
    }
    for i in 0..CASES.len() {
        send(WIN.item(ID_CASE + i as i32), BM_SETCHECK, (case_index() == i + 1) as WPARAM, 0);
    }
    send(WIN.item(ID_NO_MARKS), BM_SETCHECK, job.no_marks as WPARAM, 0);
}

fn done(job: Job) -> String {
    format!("Đã chuyển từ {} sang {}", NAMES[job.from], NAMES[job.to])
}

/// Chuyển chữ trong clipboard theo lựa chọn đã lưu; Err là lý do không chuyển được.
pub fn convert_clipboard() -> Result<String, &'static str> {
    let job = job();
    let text = clip::copied_text().ok_or("Clipboard không có chữ")?;
    let new = charset::convert(&text, job);
    if new == text {
        return Ok("Đoạn chữ này không có gì cần chuyển".into());
    }
    if clip::copy(&new) { Ok(done(job)) } else { Err("Không ghi được vào Clipboard") }
}

fn write(path: &str, data: &[u8]) -> bool {
    let tmp = format!("{path}.tmp");
    let ok = !Path::new(&tmp).exists() && fs::write(&tmp, data).and_then(|()| fs::rename(&tmp, path)).is_ok();
    if !ok {
        window::warn(WIN.hwnd(), "Không ghi được file đích.");
    }
    ok
}

fn convert_file() {
    let job = job();
    let Some(source) = window::pick_file(WIN.hwnd(), w!("Chọn file nguồn"), TEXT_FILES) else { return };
    if fs::metadata(&source).is_ok_and(|m| m.len() > MAX_FILE) {
        return window::warn(WIN.hwnd(), "File quá lớn, chỉ chuyển được file dưới 64 MB.");
    }
    let Ok(data) = fs::read(&source) else {
        return window::warn(WIN.hwnd(), "Không đọc được file nguồn.");
    };
    let Some(text) = charset::read_file(job.from, &data) else {
        return window::warn(WIN.hwnd(), "File này không phải file văn bản dùng bảng mã nguồn đã chọn.");
    };
    let Some(target) = window::pick_new_file(WIN.hwnd(), w!("Lưu file đích"), TEXT_FILES) else { return };
    let (data, lost) = charset::write_file(job.to, &charset::convert(&text, job));
    if write(&target, &data) {
        let note = if lost > 0 {
            format!(", {lost} ký tự không có trong bảng mã thành dấu ?")
        } else {
            String::new()
        };
        WIN.set_item_text(ID_STATUS, &format!("Đã lưu {}{note}", file_name(&target)));
    }
}

fn on_command(id: i32) {
    match id {
        ID_CLIPBOARD => match convert_clipboard() {
            Ok(text) => WIN.set_item_text(ID_STATUS, &text),
            Err(text) => WIN.set_item_text(ID_STATUS, text),
        },
        ID_FILE => convert_file(),
        ID_SWAP => {
            let job = job();
            tray::set_charset(Pick::From, job.to);
            tray::set_charset(Pick::To, job.from);
        }
        ID_CASE..ID_NO_MARKS => {
            let i = (id - ID_CASE) as usize + 1;
            set_case(if case_index() == i { 0 } else { i });
        }
        ID_NO_MARKS => tray::set_charsets(SETTINGS.charsets() ^ NO_MARKS),
        ID_CLOSE => return WIN.close(),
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
            let (id, code) = ((wp & 0xFFFF) as i32, (wp >> 16) as u32);
            match id {
                ID_FROM | ID_TO => {
                    if code == CBN_SELCHANGE {
                        let cs = send(WIN.item(id), CB_GETCURSEL, 0, 0) as usize;
                        tray::set_charset(if id == ID_FROM { Pick::From } else { Pick::To }, cs);
                    }
                }
                _ if code == BN_CLICKED => on_command(id),
                _ => {}
            }
            0
        }
        _ => unsafe { DefWindowProcW(w, msg, wp, lp) },
    }
}

pub fn show(owner: HWND) {
    if !WIN.create(w!("GotiengvietConvert"), Some(proc), "Chuyển mã", owner) {
        return;
    }
    for name in NAMES {
        for id in [ID_FROM, ID_TO] {
            send(WIN.item(id), CB_ADDSTRING, 0, wide(name).as_ptr() as LPARAM);
        }
    }
    WIN.add_tips(&TIPS);
    refresh();
    WIN.show(ID_CLIPBOARD);
}

pub fn dialog_message(msg: &MSG) -> bool {
    WIN.dialog_message(msg)
}
