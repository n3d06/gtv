use std::collections::HashMap;

use super::{Doc, Piece, charset_of, is_symbol, new_font};
use crate::data::charset::{self, Job, from_byte, to_byte};

/// Các phần không phải chữ của văn bản.
const HIDDEN: [&str; 6] = ["colortbl", "stylesheet", "info", "pict", "objdata", "fldinst"];
const LINES: [&str; 9] = ["par", "pard", "cell", "nestcell", "row", "nestrow", "sect", "page", "line"];
const MARKS: [(&str, char); 7] = [
    ("lquote", '‘'),
    ("rquote", '’'),
    ("ldblquote", '“'),
    ("rdblquote", '”'),
    ("bullet", '•'),
    ("endash", '–'),
    ("emdash", '—'),
];
const SYMBOL: i32 = 2;
/// Nhật, Hàn, Trung: một chữ có thể gồm hai byte.
const TWO_BYTES: [i32; 5] = [128, 129, 130, 134, 136];
const VIETNAMESE: i32 = 163;

fn from_1258(b: u8) -> char {
    match b {
        0xC3 => 'Ă',
        0xCC => '\u{300}',
        0xD0 => 'Đ',
        0xD2 => '\u{309}',
        0xD5 => 'Ơ',
        0xDD => 'Ư',
        0xDE => '\u{303}',
        0xE3 => 'ă',
        0xEC => '\u{301}',
        0xF0 => 'đ',
        0xF2 => '\u{323}',
        0xF5 => 'ơ',
        0xFD => 'ư',
        0xFE => '₫',
        _ => from_byte(b),
    }
}

#[derive(Default)]
struct Font {
    name: String,
    charset: i32,
}

#[derive(Clone, Default)]
struct State {
    font: i32,
    /// Số ký tự thay thế đứng sau mỗi \u.
    uc: usize,
    hidden: bool,
    font_table: bool,
}

/// Đoạn chữ đang đọc dở.
#[derive(Default)]
struct Buffer {
    start: usize,
    units: Vec<u16>,
    unknown: bool,
}

struct Parser<'a> {
    src: &'a [u8],
    job: Job,
    doc: Doc,
    fonts: HashMap<i32, Font>,
    first_font: i32,
    state: State,
    outer: Vec<State>,
    buffer: Option<Buffer>,
    /// "\-" là chữ AD (ư của TCVN3) chứ không phải gạch nối ẩn.
    hyphen_is_letter: bool,
    /// Số ký tự thay thế còn phải bỏ qua.
    skip: usize,
    /// Phông đang khai báo, và chỗ ghi tên, bảng mã của nó.
    new: Font,
    name_at: Option<usize>,
    charset_at: Option<usize>,
}

impl Parser<'_> {
    fn raw(&mut self, start: usize, end: usize) {
        self.flush(start);
        let bytes = &self.src[start..end];
        match self.doc.pieces.last_mut() {
            Some((_, Piece::Raw(last))) if !self.state.font_table => last.extend(bytes),
            _ => self.doc.raw(start, bytes),
        }
    }

    fn flush(&mut self, end: usize) {
        self.skip = 0;
        let Some(b) = self.buffer.take() else { return };
        let raw = &self.src[b.start..end];
        let font = self.fonts.get(&self.state.font);
        let symbol = font.is_some_and(|f| f.charset == SYMBOL || is_symbol(&f.name));
        match String::from_utf16(&b.units) {
            Ok(text) if !symbol && !b.unknown => {
                self.doc.text(b.start, raw, text, font.map(|f| f.name.clone()), self.state.uc);
            }
            _ => {
                self.doc.raw(b.start, raw);
                self.doc.joined = false;
            }
        }
    }

    fn push(&mut self, at: usize, c: char) {
        if self.skip > 0 {
            self.skip -= 1;
            return;
        }
        let b = self.buffer.get_or_insert_with(|| Buffer { start: at, ..Buffer::default() });
        b.units.extend(c.encode_utf16(&mut [0; 2]).iter());
    }

    fn push_unit(&mut self, at: usize, unit: u16) {
        let b = self.buffer.get_or_insert_with(|| Buffer { start: at, ..Buffer::default() });
        b.units.push(unit);
        self.skip = self.state.uc;
    }

    fn push_byte(&mut self, at: usize, byte: u8) {
        let charset = self.fonts.get(&self.state.font).map_or(0, |f| f.charset);
        let bytes = charset::is_bytes(self.job.from);
        let c = if charset == VIETNAMESE && !bytes { from_1258(byte) } else { from_byte(byte) };
        let unknown = self.skip == 0
            && byte >= 0x80
            && (TWO_BYTES.contains(&charset) || !bytes && !matches!(charset, 0 | 1 | SYMBOL | VIETNAMESE));
        self.push(at, c);
        if unknown && let Some(b) = &mut self.buffer {
            b.unknown = true;
        }
    }

    fn end_font(&mut self) {
        let font = std::mem::take(&mut self.new);
        let font = Font { name: font.name.trim().to_owned(), ..font };
        let (name_at, charset_at) = (self.name_at.take(), self.charset_at.take());
        // Phông của ngôn ngữ khác thì chữ của nó cần đúng bảng mã đó.
        let ours = matches!(font.charset, 0 | 1 | VIETNAMESE) || charset_of(&font.name).is_some();
        if let (true, Some(at), Some(new)) = (ours, name_at, new_font(&font.name, &self.job)) {
            self.doc.pieces[at].1 = Piece::Raw(new.into());
            if let Some(at) = charset_at {
                self.doc.pieces[at].1 = Piece::Raw(b"\\fcharset0 ".into());
            }
        }
        self.fonts.insert(self.state.font, font);
    }

    /// Trả về số byte nhị phân đi sau.
    fn word(&mut self, at: usize, end: usize, word: &str, value: Option<i32>) -> usize {
        let n = value.unwrap_or(0);
        let shown = !self.state.hidden && !self.state.font_table;
        if shown {
            if word == "u" {
                self.skip = 0;
                self.push_unit(at, n as u16);
                return 0;
            }
            if let Some(&(_, c)) = MARKS.iter().find(|m| m.0 == word) {
                self.push(at, c);
                return 0;
            }
        }
        self.raw(at, end);
        match word {
            "bin" => return n.max(0) as usize,
            "f" => self.state.font = n,
            "deff" => (self.first_font, self.state.font) = (n, n),
            "plain" => self.state.font = self.first_font,
            "uc" => self.state.uc = n.clamp(0, 8) as usize,
            "fonttbl" => self.state.font_table = true,
            "fcharset" if self.state.font_table => {
                self.new.charset = n;
                self.charset_at = Some(self.doc.pieces.len() - 1);
            }
            "shptxt" => self.state.hidden = false,
            "tab" => self.doc.joined = false,
            _ if HIDDEN.contains(&word) => self.state.hidden = true,
            _ if shown && LINES.contains(&word) => self.doc.new_line(),
            _ => {}
        }
        0
    }

    fn run(&mut self) -> Option<()> {
        let src = self.src;
        let mut i = 0;
        while i < src.len() {
            let at = i;
            i += 1;
            let shown = !self.state.hidden && !self.state.font_table;
            match src[at] {
                b'{' => {
                    self.raw(at, i);
                    self.outer.push(self.state.clone());
                }
                b'}' => {
                    self.raw(at, i);
                    self.state = self.outer.pop()?;
                    if self.outer.is_empty() {
                        return (i == src.len()).then_some(());
                    }
                }
                b'\\' => {
                    let c = *src.get(i)?;
                    i += 1;
                    if c.is_ascii_alphabetic() {
                        while src.get(i).is_some_and(u8::is_ascii_alphabetic) {
                            i += 1;
                        }
                        let word = std::str::from_utf8(&src[at + 1..i]).ok()?;
                        let digits = i;
                        i += (src.get(i) == Some(&b'-') && src.get(i + 1).is_some_and(u8::is_ascii_digit)) as usize;
                        while src.get(i).is_some_and(u8::is_ascii_digit) {
                            i += 1;
                        }
                        let value = std::str::from_utf8(&src[digits..i]).ok()?.parse().ok();
                        i += (src.get(i) == Some(&b' ')) as usize;
                        let binary = self.word(at, i, word, value);
                        if binary > 0 {
                            let end = i.checked_add(binary).filter(|&e| e <= src.len())?;
                            self.raw(i, end);
                            i = end;
                        }
                    } else if c == b'\'' {
                        let hex = std::str::from_utf8(src.get(i..i + 2)?).ok()?;
                        let byte = u8::from_str_radix(hex, 16).ok()?;
                        i += 2;
                        if shown {
                            self.push_byte(at, byte);
                        } else {
                            self.raw(at, i);
                            self.name_at = None;
                        }
                    } else if shown && matches!(c, b'\\' | b'{' | b'}') {
                        self.push(at, c as char);
                    } else if shown && c == b'~' {
                        self.push(at, '\u{A0}');
                    } else if shown && c == b'-' && self.hyphen_is_letter {
                        self.push(at, '\u{AD}');
                    } else {
                        self.raw(at, i);
                        self.state.hidden |= c == b'*';
                    }
                }
                b'\r' | b'\n' => {
                    if self.buffer.is_none() {
                        self.raw(at, i);
                    }
                }
                b';' if self.state.font_table && !self.state.hidden => {
                    self.raw(at, i);
                    self.end_font();
                }
                _ if self.state.font_table && !self.state.hidden => {
                    while src.get(i).is_some_and(|b| !b"\\{};\r\n".contains(b)) {
                        i += 1;
                    }
                    self.raw(at, i);
                    let name = String::from_utf8_lossy(&src[at..i]);
                    if !name.trim().is_empty() {
                        self.name_at = self.new.name.is_empty().then(|| self.doc.pieces.len() - 1);
                        self.new.name += &name;
                    }
                }
                b if shown && b >= 0x80 => self.push_byte(at, b),
                b if shown => self.push(at, b as char),
                _ => self.raw(at, i),
            }
        }
        None
    }
}

/// Chuyển nội dung RTF. None là dữ liệu không đúng dạng.
pub fn rtf(data: &[u8], job: Job) -> Option<Vec<u8>> {
    let end = data.iter().rposition(|&b| b == b'}')? + 1;
    let src = &data[..end];
    if !src.starts_with(b"{\\rtf") {
        return None;
    }
    let mut p = Parser {
        src,
        job,
        doc: Doc::new(),
        fonts: HashMap::new(),
        first_font: 0,
        state: State { uc: 1, ..State::default() },
        outer: Vec::new(),
        buffer: None,
        // RichEdit ghi AD thành "\-", Word thì ghi "\'ad".
        hyphen_is_letter: !src.windows(4).any(|w| w.eq_ignore_ascii_case(b"\\'ad")),
        skip: 0,
        new: Font::default(),
        name_at: None,
        charset_at: None,
    };
    p.run()?;
    let bytes = charset::is_bytes(job.to);
    let write = |out: &mut Vec<u8>, text: &str, uc: usize| {
        // Lệnh đứng ngay trước mà không có dấu cách thì chữ sẽ dính vào tên lệnh.
        if out.last().is_some_and(u8::is_ascii_alphanumeric) && !text.is_empty() {
            out.push(b' ');
        }
        for c in text.chars() {
            match (c, to_byte(c)) {
                ('\\' | '{' | '}', _) => out.extend([b'\\', c as u8]),
                ('\u{A0}', _) => out.extend(b"\\~"),
                ('\u{AD}', _) if !bytes => out.extend(b"\\-"),
                (' '..='~', _) => out.push(c as u8),
                (_, Some(b)) if bytes => out.extend(format!("\\'{b:02x}").bytes()),
                _ => {
                    for u in c.encode_utf16(&mut [0; 2]) {
                        out.extend(format!("\\u{}", *u as i16).bytes());
                        out.extend(if uc == 0 { b" ".to_vec() } else { vec![b'?'; uc] });
                    }
                }
            }
        }
    };
    Some(p.doc.convert(job, true, write).0)
}
