use std::sync::{Mutex, RwLock};

use crate::data::list_file::{self, ListFile};

const HEADER: &str = "# Gõ tắt: mỗi dòng là chữ tắt rồi nội dung, ví dụ: vn Việt Nam hoặc vn - Việt Nam\r\n\
                      # Nội dung nhiều dòng thì viết ⏎ ở chỗ xuống dòng.\r\n\
                      # Gõ chữ tắt rồi dấu cách, dấu câu hoặc Enter là bộ gõ thay bằng nội dung.\r\n\
                      # Gõ chữ tắt viết hoa thì nội dung viết hoa theo. Dòng bắt đầu bằng # là chú thích.\r\n\
                      # Sửa trong bảng điều khiển sẽ ghi lại cả file, chú thích riêng sẽ mất.\r\n";

#[derive(Clone, Debug, PartialEq)]
pub struct Macro {
    pub key: String,
    /// Xuống dòng là \n.
    pub value: String,
}

/// Dấu xuống dòng trong file của mình, và trong file của EVKey.
const LINE_BREAKS: [char; 2] = ['⏎', '\u{FFFE}'];

impl Macro {
    /// Bộ gõ coi chữ số, dấu câu là hết từ: chữ tắt như k2 không bao giờ khớp.
    pub fn new(key: &str, value: &str) -> Option<Self> {
        let ok = !key.is_empty() && !value.is_empty() && key.chars().all(char::is_alphabetic);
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

/// Dấu - chỉ ngăn cách khi đứng riêng, để nội dung như "-5 độ" giữ nguyên. File của EVKey ngăn cách bằng ||.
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

fn match_case(word: &str, value: &str) -> String {
    if word.chars().count() > 1 && !word.chars().any(char::is_lowercase) {
        return value.to_uppercase();
    }
    let mut chars = value.chars();
    match (word.chars().next().is_some_and(char::is_uppercase), chars.next()) {
        (true, Some(first)) => first.to_uppercase().chain(chars).collect(),
        _ => value.to_owned(),
    }
}

fn find(list: &[Macro], word: &str) -> Option<String> {
    let w = word.to_lowercase();
    list.iter().find(|m| m.key.to_lowercase() == w).map(|m| match_case(word, &m.value))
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

pub fn lookup(word: &str) -> Option<String> {
    find(&MACROS.read().unwrap(), word)
}

pub fn save(list: &[Macro]) -> bool {
    let body: String = list.iter().map(|m| m.line() + "\r\n").collect();
    let mut file = FILE.lock().unwrap();
    let Some(f) = file.as_mut() else { return false };
    let ok = f.write(HEADER, &body);
    load(f);
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(key: &str, value: &str) -> Option<Macro> {
        Some(Macro { key: key.into(), value: value.into() })
    }

    #[test]
    fn separators() {
        assert_eq!(parse_line("ab  một hai  "), m("ab", "một hai"));
        assert_eq!(parse_line("cd\tba bốn"), m("cd", "ba bốn"));
        assert_eq!(parse_line("ko - không "), m("ko", "không"));
        assert_eq!(parse_line("gh: gi hai"), m("gh", "gi hai"));
        assert_eq!(parse_line("ij=i j"), m("ij", "i j"));
        assert_eq!(parse_line("mn -5 do"), m("mn", "-5 do"), "dấu - dính chữ là nội dung");
        assert_eq!(parse_line("  ab - cd ef  "), m("ab", "cd ef"));
        assert_eq!(parse_line("đc - được"), m("đc", "được"));
        for bad in ["ef", "op -", "ab -", "   ", "k2 - không", "a.b - x"] {
            assert_eq!(parse_line(bad), None, "{bad}");
        }
    }

    #[test]
    fn line_breaks() {
        let two = Macro { key: "ab".into(), value: "một\nhai".into() };
        assert_eq!(two.line(), "ab - một⏎hai");
        assert_eq!(parse_line(&two.line()), Some(two));
    }

    #[test]
    fn evkey_file() {
        let text = "\u{feff}<<dòng làm dấu>>\r\nko||không\r\nab||một\u{fffe}hai || ba\r\n";
        assert_eq!(parse(text), [m("ko", "không").unwrap(), m("ab", "một\nhai || ba").unwrap()]);
        assert_eq!(parse_line("cd - x||y"), m("cd", "x||y"));
    }

    #[test]
    fn lookup_matches_case() {
        let text = "# chu thich\r\nab một hai\nđg được\nef\n";
        let list = parse(text);
        assert_eq!(list.len(), 2);
        assert_eq!(find(&list, "ab").as_deref(), Some("một hai"));
        assert_eq!(find(&list, "Ab").as_deref(), Some("Một hai"));
        assert_eq!(find(&list, "AB").as_deref(), Some("MỘT HAI"));
        assert_eq!(find(&list, "Đg").as_deref(), Some("Được"));
        assert_eq!(find(&list, "a"), None, "không khớp một phần");
        assert_eq!(find(&list, "xy"), None);
    }
}
