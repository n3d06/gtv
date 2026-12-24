use std::fmt;
use std::sync::{Mutex, RwLock};

use crate::data::list_file::{self, ListFile};
use crate::sys::file_name;

const HEADER: &str = "# Danh sách app không gõ tiếng Việt: mỗi dòng một tên file exe, ví dụ code.exe\r\n\
                      # Chỉ tắt ở vài cửa sổ thì ghi thêm tiêu đề: code.exe | *.rs - *;Terminal*\r\n\
                      # Dòng bắt đầu bằng # là chú thích. Lưu file là bộ gõ tự cập nhật.\r\n\
                      # Sửa trong bảng điều khiển sẽ ghi lại cả file, chú thích riêng sẽ mất.\r\n";

#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub exe: String,
    /// Mẫu tiêu đề cách nhau bằng dấu chấm phẩy; rỗng là loại trừ cả app.
    pub titles: String,
}

static RULES: RwLock<Vec<Rule>> = RwLock::new(Vec::new());
static FILE: Mutex<Option<ListFile>> = Mutex::new(None);

fn normalize(text: &str) -> Option<String> {
    let name = file_name(text.trim_matches([' ', '\t', '"']));
    if name.is_empty() {
        return None;
    }
    let has_ext = name.len() > 4 && name.to_lowercase().ends_with(".exe");
    Some(if has_ext { name.to_owned() } else { format!("{name}.exe") })
}

fn patterns(titles: &str) -> impl Iterator<Item = &str> {
    titles.split(';').map(str::trim).filter(|p| !p.is_empty())
}

fn wildcard(p: &[char], t: &[char]) -> bool {
    let (mut i, mut j) = (0, 0);
    let mut star = None;
    while j < t.len() {
        match p.get(i) {
            Some('*') => {
                star = Some((i, j));
                i += 1;
            }
            Some(&c) if c == '?' || c == t[j] => {
                i += 1;
                j += 1;
            }
            _ => {
                let Some((si, sj)) = star else { return false };
                star = Some((si, sj + 1));
                i = si + 1;
                j = sj + 1;
            }
        }
    }
    p[i..].iter().all(|&c| c == '*')
}

fn title_matches(pattern: &str, title: &str) -> bool {
    let (pattern, title) = (pattern.to_lowercase(), title.to_lowercase());
    if !pattern.contains(['*', '?']) {
        return title.contains(&pattern);
    }
    wildcard(&pattern.chars().collect::<Vec<_>>(), &title.chars().collect::<Vec<_>>())
}

impl Rule {
    pub fn parse(line: &str) -> Option<Self> {
        let (exe, titles) = line.split_once('|').unwrap_or((line, ""));
        Some(Self { exe: normalize(exe)?, titles: patterns(titles).collect::<Vec<_>>().join(";") })
    }

    pub fn is_for(&self, exe: &str) -> bool {
        self.exe.to_lowercase() == exe.to_lowercase()
    }

    fn matches_title(&self, title: &str) -> bool {
        self.titles.is_empty() || patterns(&self.titles).any(|p| title_matches(p, title))
    }
}

impl fmt::Display for Rule {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.exe)?;
        if self.titles.is_empty() { Ok(()) } else { write!(f, " | {}", self.titles) }
    }
}

fn load(f: &ListFile) {
    *RULES.write().unwrap() = list_file::lines(&f.read()).filter_map(Rule::parse).collect();
}

pub fn init() {
    let f = ListFile::new("exclude.txt");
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

pub fn rules() -> Vec<Rule> {
    RULES.read().unwrap().clone()
}

fn any(test: impl Fn(&Rule) -> bool) -> bool {
    RULES.read().unwrap().iter().any(test)
}

/// Loại trừ cả app, không xét tiêu đề.
pub fn has(exe: &str) -> bool {
    any(|r| r.titles.is_empty() && r.is_for(exe))
}

pub fn has_titles(exe: &str) -> bool {
    any(|r| !r.titles.is_empty() && r.is_for(exe))
}

pub fn matches(exe: &str, title: &str) -> bool {
    any(|r| r.is_for(exe) && r.matches_title(title))
}

pub fn save(rules: &[Rule]) -> bool {
    let body: String = rules.iter().map(|r| format!("{r}\r\n")).collect();
    let mut file = FILE.lock().unwrap();
    let Some(f) = file.as_mut() else { return false };
    let ok = f.write(HEADER, &body);
    load(f);
    ok
}

#[cfg(test)]
mod tests;
