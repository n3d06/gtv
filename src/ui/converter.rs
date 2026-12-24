use std::fs;
use std::path::Path;
use std::sync::Mutex;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::SystemServices::{SS_CENTERIMAGE, SS_LEFT, SS_NOPREFIX, SS_PATHELLIPSIS};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::{PCWSTR, w};

use crate::data::charset::{self, Case, Job, NAMES};
use crate::data::rich;
use crate::input::clip::{self, Copied};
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
    (ID_CLIPBOARD, "Chuyển đoạn chữ vừa chép, giữ nguyên chữ đậm, màu và bảng"),
    (ID_FILE, "Chuyển một file .txt hoặc .rtf sang file khác"),
];

const TEXT_FILES: PCWSTR = w!("File văn bản (*.txt; *.rtf)\0*.txt;*.rtf\0Tất cả (*.*)\0*.*\0");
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

/// Clipboard do mình vừa chuyển, và bảng mã của nó: chuyển lần nữa thì không giải mã nhầm.
static CONVERTED: Mutex<Option<(u32, usize)>> = Mutex::new(None);

/// Chuyển chữ trong clipboard theo lựa chọn đã lưu; Err là lý do không chuyển được.
pub fn convert_clipboard() -> Result<String, &'static str> {
    let mut job = job();
    let mut last = CONVERTED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((seq, cs)) = *last
        && seq == clip::sequence()
    {
        job.from = cs;
    }
    let old = clip::copied().ok_or("Clipboard không có chữ")?;
    let new = Copied {
        text: charset::convert(&old.text, job),
        html: old.html.as_ref().and_then(|d| rich::html(d, job)),
        rtf: old.rtf.as_ref().and_then(|d| rich::rtf(d, job)),
    };
    let trimmed =
        |d: &Option<Vec<u8>>| d.as_ref().map(|d| d[..d.iter().rposition(|&b| b != 0).map_or(0, |n| n + 1)].to_vec());
    if new.text == old.text && new.html == trimmed(&old.html) && new.rtf == trimmed(&old.rtf) {
        return Ok("Đoạn chữ này không có gì cần chuyển".into());
    }
    if !clip::copy(&new) {
        return Err("Không ghi được vào Clipboard");
    }
    *last = Some((clip::sequence(), job.to));
    let plain = (old.html.is_some() || old.rtf.is_some()) && new.html.is_none() && new.rtf.is_none();
    Ok(done(job) + if plain { ", không giữ được định dạng" } else { "" })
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
    let is_rtf = data.starts_with(b"{\\rtf");
    let new = if is_rtf {
        rich::rtf(&data, job).map(|d| (d, 0))
    } else {
        charset::read_file(job.from, &data).map(|t| charset::write_file(job.to, &charset::convert(&t, job)))
    };
    let Some((data, lost)) = new else {
        return window::warn(WIN.hwnd(), "File này không phải file văn bản dùng bảng mã nguồn đã chọn.");
    };
    let ext = if is_rtf { w!("rtf") } else { w!("txt") };
    let Some(target) = window::pick_new_file(WIN.hwnd(), w!("Lưu file đích"), TEXT_FILES, ext) else { return };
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
