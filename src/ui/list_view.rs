use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::Controls::*;

use crate::sys::wide;
use crate::ui::window::send;

fn item(text: &mut [u16]) -> LVITEMW {
    LVITEMW {
        mask: LVIF_TEXT,
        pszText: text.as_mut_ptr(),
        cchTextMax: text.len() as i32,
        ..unsafe { std::mem::zeroed() }
    }
}

pub fn init(lv: HWND, columns: &[&str]) {
    send(lv, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER) as LPARAM);
    for (i, title) in columns.iter().enumerate() {
        let mut title = wide(title);
        let col = LVCOLUMNW { mask: LVCF_TEXT, pszText: title.as_mut_ptr(), ..unsafe { std::mem::zeroed() } };
        send(lv, LVM_INSERTCOLUMNW, i, &raw const col as LPARAM);
    }
}

pub fn fill_last_column(lv: HWND, column: usize) {
    send(lv, LVM_SETCOLUMNWIDTH, column, LVSCW_AUTOSIZE_USEHEADER as LPARAM);
}

pub fn count(lv: HWND) -> usize {
    send(lv, LVM_GETITEMCOUNT, 0, 0) as usize
}

pub fn clear(lv: HWND) {
    send(lv, LVM_DELETEALLITEMS, 0, 0);
}

pub fn add(lv: HWND, text: &str) -> usize {
    let mut t = wide(text);
    let it = LVITEMW { iItem: count(lv) as i32, ..item(&mut t) };
    send(lv, LVM_INSERTITEMW, 0, &raw const it as LPARAM) as usize
}

pub fn set(lv: HWND, row: usize, column: i32, text: &str) {
    let mut t = wide(text);
    let it = LVITEMW { iSubItem: column, ..item(&mut t) };
    send(lv, LVM_SETITEMTEXTW, row, &raw const it as LPARAM);
}

pub fn text(lv: HWND, row: usize) -> String {
    let mut buf = vec![0u16; 2048];
    loop {
        let it = item(&mut buf);
        let n = send(lv, LVM_GETITEMTEXTW, row, &raw const it as LPARAM) as usize;
        if n + 1 < buf.len() {
            return String::from_utf16_lossy(&buf[..n]);
        }
        buf.resize(buf.len() * 2, 0);
    }
}

pub fn selected(lv: HWND) -> Vec<usize> {
    let on = |&i: &usize| send(lv, LVM_GETITEMSTATE, i, LVIS_SELECTED as LPARAM) as u32 & LVIS_SELECTED != 0;
    (0..count(lv)).rev().filter(on).collect()
}

fn set_state(lv: HWND, row: usize, state: u32, mask: u32) {
    let it = LVITEMW { state, stateMask: mask, ..unsafe { std::mem::zeroed() } };
    send(lv, LVM_SETITEMSTATE, row, &raw const it as LPARAM);
}

pub fn check(lv: HWND, row: usize, on: bool) {
    set_state(lv, row, (on as u32 + 1) << 12, LVIS_STATEIMAGEMASK);
}

pub fn select(lv: HWND, row: usize) {
    let both = LVIS_SELECTED | LVIS_FOCUSED;
    set_state(lv, usize::MAX, 0, LVIS_SELECTED);
    set_state(lv, row, both, both);
    send(lv, LVM_ENSUREVISIBLE, row, 0);
}
