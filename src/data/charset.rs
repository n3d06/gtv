//! Bảng mã tiếng Việt. Chữ mã cũ được giữ dưới dạng Unicode như Windows hiểu: byte B8 của TCVN3 là "¸".

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Thứ tự được lưu trong cài đặt: chỉ thêm vào cuối.
pub const NAMES: [&str; 17] = [
    "Unicode",
    "VNI Windows",
    "TCVN3 (ABC)",
    "Unicode tổ hợp",
    "UTF-8 Literal",
    "VIQR",
    "Vietnamese locale CP 1258",
    "NCR Decimal",
    "NCR Hex",
    "VISCII",
    "VPS",
    "BK HCM 1",
    "BK HCM 2",
    "Vietware F",
    "Vietware X",
    "Unicode C String",
    "VNU",
];

pub const UNICODE: usize = 0;
pub const VNI: usize = 1;
pub const TCVN3: usize = 2;
const COMBINED: usize = 3;
const UTF8: usize = 4;
pub const VIQR: usize = 5;
const NCR_DEC: usize = 7;
const NCR_HEX: usize = 8;
pub const VPS: usize = 10;
const C_STRING: usize = 15;

const TABLES: &str = include_str!("charset/tables.txt");

/// Các chữ có dấu, cùng thứ tự với tables.txt.
const LETTERS: &str = "ÁáÀàẢảÃãẠạÂâẤấẦầẨẩẪẫẬậĂăẮắẰằẲẳẴẵẶặĐđÉéÈèẺẻẼẽẸẹÊêẾếỀềỂểỄễỆệÍíÌìỈỉĨĩỊị\
                       ÓóÒòỎỏÕõỌọÔôỐốỒồỔổỖỗỘộƠơỚớỜờỞởỠỡỢợÚúÙùỦủŨũỤụƯưỨứỪừỬửỮữỰựÝýỲỳỶỷỸỹỴỵ";

/// Mỗi dòng: chữ gốc, rồi sắc, huyền, hỏi, ngã, nặng.
const TONES: [&str; 12] = [
    "aáàảãạ",
    "âấầẩẫậ",
    "ăắằẳẵặ",
    "eéèẻẽẹ",
    "êếềểễệ",
    "iíìỉĩị",
    "oóòỏõọ",
    "ôốồổỗộ",
    "ơớờởỡợ",
    "uúùủũụ",
    "ưứừửữự",
    "yýỳỷỹỵ",
];
const TONE_MARKS: [char; 6] = ['\0', '\u{301}', '\u{300}', '\u{309}', '\u{303}', '\u{323}'];
const SHAPES: [(char, char, char); 7] = [
    ('a', '\u{302}', 'â'),
    ('a', '\u{306}', 'ă'),
    ('e', '\u{302}', 'ê'),
    ('o', '\u{302}', 'ô'),
    ('o', '\u{31B}', 'ơ'),
    ('u', '\u{31B}', 'ư'),
    ('d', '\u{335}', 'đ'),
];

const CP1252: [u16; 32] = [
    0x20AC, 0x81, 0x201A, 0x192, 0x201E, 0x2026, 0x2020, 0x2021, 0x2C6, 0x2030, 0x160, 0x2039, 0x152, 0x8D, 0x17D,
    0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x2DC, 0x2122, 0x161, 0x203A, 0x153, 0x9D,
    0x17E, 0x178,
];

pub fn from_byte(b: u8) -> char {
    match b {
        0x80..=0x9F => char::from_u32(CP1252[b as usize - 0x80] as u32).unwrap_or(b as char),
        _ => b as char,
    }
}

pub fn to_byte(c: char) -> Option<u8> {
    match CP1252.iter().position(|&w| w as u32 == c as u32) {
        Some(i) => Some(0x80 + i as u8),
        None => u8::try_from(c as u32).ok(),
    }
}

fn upper(c: char) -> char {
    c.to_uppercase().next().unwrap_or(c)
}

fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

#[derive(Default)]
struct Table {
    encode: HashMap<char, String>,
    decode: HashMap<String, char>,
    longest: usize,
}

impl Table {
    fn load(&mut self, name: &str) {
        let row = TABLES.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(' ')).unwrap_or_default();
        for (c, hex) in LETTERS.chars().zip(row.split_ascii_whitespace()) {
            let byte = |p: &[u8]| std::str::from_utf8(p).ok().and_then(|p| u8::from_str_radix(p, 16).ok());
            let code: String = hex.as_bytes().chunks(2).filter_map(byte).map(from_byte).collect();
            self.longest = self.longest.max(code.chars().count());
            // Chữ hoa và chữ thường chung mã thì đọc thành chữ thường.
            let known = self.decode.entry(code.clone()).or_insert(c);
            if lower(*known) == c {
                *known = c;
            }
            self.encode.insert(c, code);
        }
    }

    fn new(cs: usize) -> Self {
        let mut t = Self::default();
        match cs {
            VNI => t.load("VNI"),
            TCVN3 => t.load("TCVN3"),
            VIQR => {
                t.load("VIQR");
                for (code, c) in t.decode.clone() {
                    if code.contains('+') {
                        t.decode.insert(code.replace('+', "*"), c);
                    }
                }
                t.decode.insert("Dd".into(), 'Đ');
            }
            6 => {
                t.load("CP1258_COMBINED");
                t.load("CP1258");
            }
            9 => t.load("VISCII"),
            VPS => t.load("VPS"),
            11 => t.load("BKHCM1"),
            12 => t.load("BKHCM2"),
            13 => t.load("VIETWARE_F"),
            14 => t.load("VIETWARE_X"),
            16 => t.load("VNU"),
            _ => {}
        }
        t
    }

    fn get(cs: usize) -> Option<&'static Self> {
        static ALL: [OnceLock<Table>; NAMES.len()] = [const { OnceLock::new() }; NAMES.len()];
        let t = ALL.get(cs)?.get_or_init(|| Self::new(cs));
        (t.longest > 0).then_some(t)
    }

    fn decode(&self, text: &str, escapes: bool) -> String {
        let chars: Vec<char> = text.chars().map(|c| to_byte(c).map_or(c, from_byte)).collect();
        let mut out = String::with_capacity(text.len());
        let mut i = 0;
        let mut before = None;
        while i < chars.len() {
            if escapes && chars[i] == '\\' && self.joins(before, chars.get(i + 1)) {
                out.push(chars[i + 1]);
                before = None;
                i += 2;
                continue;
            }
            let found = (1..=self.longest.min(chars.len() - i))
                .rev()
                .find_map(|n| Some((n, *self.decode.get(&chars[i..i + n].iter().collect::<String>())?)));
            let (n, c) = found.unwrap_or((1, chars[i]));
            out.push(c);
            before = Some(c);
            i += n;
        }
        out
    }

    fn joins(&self, before: Option<char>, next: Option<&char>) -> bool {
        let (Some(b), Some(n)) = (before, next) else { return false };
        let mut code = self.encode.get(&b).cloned().unwrap_or_else(|| b.into());
        code.push(*n);
        self.decode.contains_key(&code)
    }
}

/// Ghép dấu rời vào chữ đứng trước, theo thứ tự nào cũng được.
fn compose(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for m in text.chars() {
        let joined = ('\u{300}'..='\u{335}').contains(&m).then(|| join(out.chars().next_back()?, m)).flatten();
        if joined.is_some() {
            out.pop();
        }
        out.push(joined.unwrap_or(m));
    }
    out
}

fn split_tone(c: char) -> Option<(usize, usize)> {
    TONES.iter().enumerate().find_map(|(row, s)| Some((row, s.chars().position(|x| x == c)?)))
}

fn join(c: char, mark: char) -> Option<char> {
    let small = lower(c);
    let (base, tone) = split_tone(small).map_or((small, 0), |(r, t)| (TONES[r].chars().next().unwrap_or(small), t));
    let joined = if let Some(t) = TONE_MARKS.iter().position(|&t| t == mark) {
        if tone > 0 {
            return None;
        }
        TONES[split_tone(small)?.0].chars().nth(t)?
    } else {
        let shaped = SHAPES.iter().find(|s| s.0 == base && s.1 == mark)?.2;
        split_tone(shaped).and_then(|(r, _)| TONES[r].chars().nth(tone)).unwrap_or(shaped)
    };
    Some(if small == c { joined } else { upper(joined) })
}

fn split(c: char) -> Option<String> {
    let small = lower(c);
    let (row, tone) = split_tone(small).filter(|t| t.1 > 0)?;
    let base = TONES[row].chars().next()?;
    Some([if small == c { base } else { upper(base) }, TONE_MARKS[tone]].iter().collect())
}

fn encode_char(cs: usize, c: char) -> Option<String> {
    if c.is_ascii() {
        return None;
    }
    match cs {
        UNICODE => None,
        COMBINED => split(c),
        UTF8 => Some(c.encode_utf8(&mut [0; 4]).bytes().map(from_byte).collect()),
        NCR_DEC => Some(format!("&#{};", c as u32)),
        NCR_HEX => Some(format!("&#x{:X};", c as u32)),
        C_STRING => Some(c.encode_utf16(&mut [0; 2]).iter().map(|u| format!("\\x{u:04X}")).collect()),
        _ => Table::get(cs)?.encode.get(&c).cloned(),
    }
}

pub fn encode(cs: usize, text: &str) -> Cow<'_, str> {
    if cs == UNICODE || text.is_ascii() {
        return text.into();
    }
    text.chars().map(|c| encode_char(cs, c).unwrap_or_else(|| c.into())).collect::<String>().into()
}

/// Số lần phải bấm Backspace để xóa đoạn chữ này.
pub fn width(cs: usize, text: &str) -> usize {
    encode(cs, text).encode_utf16().count()
}

/// Đọc các mã dạng `prefix` + số + `suffix`; `parse` trả về mã và số ký tự đã dùng.
fn replace_codes(text: &str, prefix: &str, parse: impl Fn(&str) -> Option<(u32, usize)>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(prefix) {
        out.push_str(&rest[..at]);
        rest = &rest[at + prefix.len()..];
        match parse(rest).and_then(|(code, n)| Some((char::from_u32(code)?, n))) {
            Some((c, n)) => {
                out.push(c);
                rest = &rest[n..];
            }
            None => out.push_str(prefix),
        }
    }
    out + rest
}

fn parse_ncr(s: &str) -> Option<(u32, usize)> {
    let end = s.find(';').filter(|&n| n <= 8)?;
    let code = match s[..end].strip_prefix(['x', 'X']) {
        Some(hex) => u32::from_str_radix(hex, 16),
        None => s[..end].parse(),
    };
    Some((code.ok().filter(|&c| c >= 0x80)?, end + 1))
}

fn parse_c_string(s: &str) -> Option<(u32, usize)> {
    let n = s.bytes().take(4).take_while(u8::is_ascii_hexdigit).count();
    Some((u32::from_str_radix(&s[..n], 16).ok().filter(|&c| c >= 0x80)?, n))
}

fn decode_utf8(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let n = match to_byte(c) {
            Some(0xC2..=0xDF) => 2,
            Some(0xE0..=0xEF) => 3,
            Some(0xF0..=0xF4) => 4,
            _ => 1,
        };
        let bytes: Option<Vec<u8>> = text[at..].chars().take(n).map(to_byte).collect();
        match bytes.as_deref().map(std::str::from_utf8) {
            Some(Ok(s)) if n > 1 => {
                out.push_str(s);
                for _ in 1..n {
                    chars.next();
                }
            }
            _ => out.push(c),
        }
    }
    out
}

pub fn decode(cs: usize, text: &str) -> String {
    match cs {
        UTF8 => decode_utf8(text),
        NCR_DEC | NCR_HEX => replace_codes(text, "&#", parse_ncr),
        C_STRING => replace_codes(text, "\\x", parse_c_string),
        _ => match Table::get(cs) {
            Some(t) => t.decode(text, cs == VIQR),
            None => compose(text),
        },
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Case {
    #[default]
    Keep,
    Lower,
    Upper,
    Sentence,
    Words,
}

/// `start`: chữ kế tiếp có đứng đầu câu hay đầu từ không.
fn change_case(text: &str, case: Case, start: &mut bool, line_ends: bool) -> String {
    text.chars()
        .map(|c| {
            let big = *start;
            *start = match case {
                Case::Words => !c.is_alphanumeric(),
                _ => matches!(c, '.' | '!' | '?') || line_ends && c == '\n' || big && !c.is_alphanumeric(),
            };
            match case {
                Case::Keep => c,
                Case::Lower => lower(c),
                Case::Upper => upper(c),
                Case::Sentence | Case::Words => {
                    if big {
                        upper(c)
                    } else {
                        lower(c)
                    }
                }
            }
        })
        .collect()
}

fn bare(c: char) -> char {
    let small = lower(c);
    let base = split_tone(small).map_or(small, |(r, _)| TONES[r].chars().next().unwrap_or(small));
    let base = SHAPES.iter().find(|s| s.2 == base).map_or(base, |s| s.0);
    if small == c { base } else { upper(base) }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Job {
    pub from: usize,
    pub to: usize,
    pub case: Case,
    pub no_marks: bool,
}

/// Một đoạn chữ cùng định dạng.
#[derive(Default)]
pub struct Run {
    pub text: String,
    pub from: usize,
    /// Phông chỉ có chữ hoa, như .VnTimeH.
    pub capital: bool,
    /// Đứng đầu dòng.
    pub starts: bool,
    /// Viết liền với đoạn trước.
    pub joined: bool,
}

/// Một chữ nhiều ký tự có thể bị cắt giữa hai đoạn, khi đó dồn về đoạn trước.
fn rejoin(runs: &mut [Run]) {
    for i in 1..runs.len() {
        let (left, right) = runs.split_at_mut(i);
        let (a, b) = (&mut left[i - 1], &mut right[0]);
        if !b.joined || a.from != b.from || b.text.is_ascii() && b.from != VIQR {
            continue;
        }
        let count = |s: &str| decode(b.from, s).chars().count();
        loop {
            let tail = a.text.char_indices().rev().nth(3).map_or(0, |(at, _)| at);
            let head: String = b.text.chars().take(3).collect();
            if a.text.is_empty()
                || head.is_empty()
                || count(&format!("{}{head}", &a.text[tail..])) >= count(&a.text[tail..]) + count(&head)
            {
                break;
            }
            a.text.push(b.text.remove(0));
        }
    }
}

/// `line_ends`: xuống dòng trong chữ là hết câu, không đúng với HTML.
pub fn convert_runs(runs: &mut [Run], job: Job, line_ends: bool) -> Vec<String> {
    rejoin(runs);
    let mut start = true;
    let one = |run: &Run| {
        start |= run.starts;
        let mut text = decode(run.from, &run.text);
        if run.capital {
            text = text.chars().map(upper).collect();
        }
        text = change_case(&text, job.case, &mut start, line_ends);
        if job.no_marks {
            text = text.chars().map(bare).collect();
        }
        write_code(job.to, text)
    };
    runs.iter().map(one).collect()
}

pub fn convert(text: &str, job: Job) -> String {
    let run = Run { text: text.into(), from: job.from, ..Run::default() };
    convert_runs(&mut [run], job, true).concat()
}

fn write_code(to: usize, text: String) -> String {
    let Some(t) = Table::get(to).filter(|_| to == VIQR) else {
        return encode(to, &text).into_owned();
    };
    // "co?" trong VIQR là "cỏ", nên dấu câu đứng sau nguyên âm phải có "\" đằng trước.
    let mut out = String::with_capacity(text.len());
    let mut before = None;
    for c in text.chars() {
        let escape = t.joins(before, Some(&c));
        if escape {
            out.push('\\');
        }
        out.push_str(&encode(VIQR, c.encode_utf8(&mut [0; 4])));
        before = (!escape).then_some(c);
    }
    out
}

/// Bảng mã cũ phải có phông riêng mới đọc được.
pub fn has_own_fonts(cs: usize) -> bool {
    cs != 6 && cs != UTF8 && is_bytes(cs)
}

pub fn is_bytes(cs: usize) -> bool {
    cs == UTF8 || cs != VIQR && Table::get(cs).is_some()
}

/// Đọc file thành chữ, chưa giải mã. None là file nhị phân hoặc không đúng bảng mã.
pub fn read_file(cs: usize, data: &[u8]) -> Option<String> {
    let utf16 = |data: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = data.as_chunks().0.iter().map(|&b| unit(b)).collect();
        String::from_utf16(&units).ok()
    };
    let text = match data {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8(rest.to_vec()).ok(),
        _ => match std::str::from_utf8(data) {
            Ok(s) => Some(s.into()),
            Err(_) if is_bytes(cs) => Some(data.iter().map(|&b| from_byte(b)).collect()),
            Err(_) => None,
        },
    };
    text.filter(|t| !t.contains('\0'))
}

/// Trả về nội dung file, và số chữ không có trong bảng mã nên thành dấu hỏi.
pub fn write_file(cs: usize, text: &str) -> (Vec<u8>, usize) {
    if !is_bytes(cs) {
        return (text.into(), 0);
    }
    let bytes: Vec<Option<u8>> = text.chars().map(to_byte).collect();
    let lost = bytes.iter().filter(|b| b.is_none()).count();
    (bytes.into_iter().map(|b| b.unwrap_or(b'?')).collect(), lost)
}

#[cfg(test)]
mod tests;
