use std::sync::{Mutex, RwLock};

use crate::data::list_file::{self, ListFile};
use crate::data::vars::{self, Case};
use crate::sys::{registry, wide};

const HEADER: &str = "# Gõ tắt: mỗi dòng là chữ tắt rồi nội dung, ví dụ: vn Việt Nam hoặc vn - Việt Nam\r\n\
                      # Nội dung nhiều dòng thì viết ⏎ ở chỗ xuống dòng.\r\n\
                      # Gõ chữ tắt rồi dấu cách, dấu câu hoặc Enter là bộ gõ thay bằng nội dung.\r\n\
                      # Gõ chữ tắt viết hoa thì nội dung viết hoa theo. Dòng bắt đầu bằng # là chú thích.\r\n\
                      # Nội dung có thể chứa biến, ví dụ %dd/MM/yyyy% là ngày hôm nay. Nút Chèn biến có danh sách.\r\n\
                      # Sửa trong bảng điều khiển sẽ ghi lại cả file, chú thích riêng sẽ mất.\r\n";

#[derive(Clone, Debug, PartialEq)]
pub struct Macro {
    pub key: String,
    pub value: String,
}

/// Có `vars` thì `text` còn nguyên biến; luồng gửi phím mới tính, vì đọc clipboard có thể chậm.
#[derive(Debug, PartialEq)]
pub struct Expansion {
    pub text: String,
    pub vars: Option<(String, Case)>,
}

const LINE_BREAKS: [char; 2] = ['⏎', '\u{FFFE}'];

impl Macro {
    pub fn new(key: &str, value: &str) -> Option<Self> {
        let ok = !value.is_empty() && key.chars().all(char::is_alphanumeric) && key.chars().any(char::is_alphabetic);
        ok.then(|| Self { key: key.to_owned(), value: value.to_owned() })
    }

    pub fn line(&self) -> String {
        format!("{} - {}", self.key, self.value.replace('\n', "⏎"))
    }
}

static MACROS: RwLock<Vec<Macro>> = RwLock::new(Vec::new());
static FILE: Mutex<Option<ListFile>> = Mutex::new(None);

fn is_blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

pub fn parse_line(s: &str) -> Option<Macro> {
    let s = &s.trim_matches(is_blank).replace(LINE_BREAKS, "\n");
    if let Some(m) = s.split_once("||").and_then(|(k, v)| Macro::new(k, v)) {
        return Some(m);
    }
    let end = s.find(|c| is_blank(c) || c == ':' || c == '=').unwrap_or(s.len());
    let (key, rest) = s.split_at(end);
    let rest = rest.trim_start_matches(is_blank);
    let rest = match rest.strip_prefix(['-']) {
        Some(r) if r.is_empty() || r.starts_with(is_blank) => r,
        _ => rest.strip_prefix([':', '=']).unwrap_or(rest),
    };
    Macro::new(key, rest.trim_start_matches(is_blank))
}

pub fn parse(text: &str) -> Vec<Macro> {
    list_file::lines(text).filter_map(parse_line).collect()
}

fn find<'a>(list: &'a [Macro], word: &str) -> Option<&'a Macro> {
    let w = word.to_lowercase();
    list.iter().find(|m| m.key.to_lowercase() == w)
}

fn expand(m: &Macro, word: &str) -> Expansion {
    let case = Case::of(word);
    if vars::has(&m.value) {
        Expansion { text: m.value.clone(), vars: Some((m.key.clone(), case)) }
    } else {
        Expansion { text: case.apply(&m.value), vars: None }
    }
}

fn load(f: &ListFile) {
    *MACROS.write().unwrap() = parse(&f.read());
}

pub fn init() {
    let f = ListFile::new("macro.txt");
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

pub fn list() -> Vec<Macro> {
    MACROS.read().unwrap().clone()
}

pub fn get(key: &str) -> Option<Macro> {
    find(&MACROS.read().unwrap(), key).cloned()
}

pub fn lookup(word: &str) -> Option<Expansion> {
    find(&MACROS.read().unwrap(), word).map(|m| expand(m, word))
}

fn reset_counters_of_removed(old: &[Macro], new: &[Macro]) {
    for m in old.iter().filter(|m| m.value.contains("%COUNTER") && find(new, &m.key).is_none()) {
        registry::delete(registry::COUNTERS, wide(&m.key.to_lowercase()).as_ptr());
    }
}

pub fn save(list: &[Macro]) -> bool {
    let body: String = list.iter().map(|m| m.line() + "\r\n").collect();
    let mut file = FILE.lock().unwrap();
    let Some(f) = file.as_mut() else { return false };
    let ok = f.write(HEADER, &body);
    if ok {
        reset_counters_of_removed(&MACROS.read().unwrap(), list);
    }
    load(f);
    ok
}

#[cfg(test)]
mod tests;
