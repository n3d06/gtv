//! Game mà người dùng vẫn muốn gõ tiếng Việt. Nhớ theo tên file, vì có game đổi thư mục mỗi lần cập nhật.

use std::sync::{Mutex, RwLock};

use crate::data::list_file::{self, ListFile};
use crate::sys::file_name;

const HEADER: &str =
    "# Game vẫn gõ tiếng Việt khi đang bật Tự tắt tiếng Việt trong game: mỗi dòng một tên file exe\r\n";

static NAMES: RwLock<Vec<String>> = RwLock::new(Vec::new());
static FILE: Mutex<Option<ListFile>> = Mutex::new(None);

fn parse(text: &str) -> Vec<String> {
    list_file::lines(text).map(|l| file_name(l).to_lowercase()).filter(|n| !n.is_empty()).collect()
}

fn with(names: &[String], exe: &str, typed: bool) -> Vec<String> {
    let exe = exe.to_lowercase();
    let mut names: Vec<String> = names.iter().filter(|n| **n != exe).cloned().collect();
    if typed {
        names.push(exe);
    }
    names
}

fn load(f: &ListFile) {
    *NAMES.write().unwrap() = parse(&f.read());
}

pub fn init() {
    let f = ListFile::new("typed_games.txt");
    load(&f);
    *FILE.lock().unwrap() = Some(f);
}

pub fn reload_if_changed() -> bool {
    let mut file = FILE.lock().unwrap();
    let Some(f) = file.as_mut() else { return false };
    if !f.changed() {
        return false;
    }
    load(f);
    true
}

pub fn has(exe: &str) -> bool {
    NAMES.read().unwrap().contains(&exe.to_lowercase())
}

pub fn set(exe: &str, typed: bool) -> bool {
    let body: String = with(&NAMES.read().unwrap(), exe, typed).iter().map(|n| format!("{n}\r\n")).collect();
    let mut file = FILE.lock().unwrap();
    let Some(f) = file.as_mut() else { return false };
    let ok = f.write(HEADER, &body);
    load(f);
    ok
}

#[cfg(test)]
mod tests;
