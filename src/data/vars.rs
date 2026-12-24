pub mod system;

use crate::data::number;

const DAY: i64 = 86400;
// Tự ghi vì Windows trả về chữ có dấu tách rời.
const WEEKDAYS: [(&str, &str); 7] = [
    ("Chủ Nhật", "CN"),
    ("Thứ Hai", "T2"),
    ("Thứ Ba", "T3"),
    ("Thứ Tư", "T4"),
    ("Thứ Năm", "T5"),
    ("Thứ Sáu", "T6"),
    ("Thứ Bảy", "T7"),
];
const MAX_DEPTH: usize = 4;
const MAX_NESTED: usize = 8192;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Case {
    Keep,
    First,
    Upper,
}

impl Case {
    pub fn of(word: &str) -> Self {
        if word.chars().filter(|c| c.is_alphabetic()).count() > 1 && !word.chars().any(char::is_lowercase) {
            Self::Upper
        } else if word.chars().next().is_some_and(char::is_uppercase) {
            Self::First
        } else {
            Self::Keep
        }
    }

    pub fn apply(self, text: &str) -> String {
        let mut chars = text.chars();
        match (self, chars.next()) {
            (Self::Upper, _) => text.to_uppercase(),
            (Self::First, Some(first)) => first.to_uppercase().chain(chars).collect(),
            _ => text.to_owned(),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Date {
    pub year: i64,
    pub month: i64,
    pub day: i64,
}

pub trait Source {
    /// Giây tính từ 1/1/1970, lần lượt theo giờ máy và giờ UTC.
    fn now(&self) -> (i64, i64);
    /// Theo dạng ngày ngắn của Windows.
    fn date(&self, d: Date) -> String;
    fn time(&self, secs: i64) -> String;
    fn clipboard(&self) -> String;
    fn count(&mut self, key: &str) -> u32;
    fn find_macro(&self, key: &str) -> Option<(String, String)>;
    fn guid(&self) -> [u8; 16];
    fn env(&self, name: &str) -> String;
}

pub fn has(value: &str) -> bool {
    value.matches('%').count() > 1
}

pub fn expand(value: &str, key: &str, case: Case, src: &mut impl Source) -> String {
    let (local, utc) = src.now();
    let mut run = Run { src, out: String::new(), case, secs: local, utc_offset: local - utc };
    run.text(value, key, 0);
    run.out
}

fn days(d: Date) -> i64 {
    let y = d.year - (d.month <= 2) as i64;
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((d.month + 9) % 12) + 2) / 5 + d.day - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

fn date_of(days: i64) -> Date {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    Date { year: yoe + era * 400 + (month <= 2) as i64, month, day: doy - (153 * mp + 2) / 5 + 1 }
}

fn add_months(secs: i64, n: i64) -> i64 {
    let d = date_of(secs.div_euclid(DAY));
    let months = d.year * 12 + d.month - 1 + n;
    let first = Date { year: months.div_euclid(12), month: months.rem_euclid(12) + 1, day: 1 };
    let next = months + 1;
    let length = days(Date { year: next.div_euclid(12), month: next.rem_euclid(12) + 1, day: 1 }) - days(first);
    (days(first) + d.day.min(length) - 1) * DAY + secs.rem_euclid(DAY)
}

fn moved(secs: i64, offset: &str) -> Option<i64> {
    let unit = offset.chars().last()?;
    let digits = offset.get(1..offset.len() - unit.len_utf8())?;
    if !(1..=5).contains(&digits.len()) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n = digits.parse::<i64>().ok()? * if offset.starts_with('-') { -1 } else { 1 };
    let secs = match unit {
        'd' => secs + n * DAY,
        'w' => secs + n * 7 * DAY,
        'M' => add_months(secs, n),
        'y' => add_months(secs, n * 12),
        'h' => secs + n * 3600,
        'm' => secs + n * 60,
        _ => return None,
    };
    // Windows chỉ in được ngày từ năm 1601.
    (1601..=9999).contains(&date_of(secs.div_euclid(DAY)).year).then_some(secs)
}

/// Tuần theo ISO 8601: tuần chứa thứ Năm đầu tiên của năm là tuần 1.
fn week(day: i64) -> i64 {
    let thursday = day - (day + 3).rem_euclid(7) + 3;
    let first = days(Date { year: date_of(thursday).year, month: 1, day: 1 });
    (thursday - first) / 7 + 1
}

/// Tách mẫu ngày giờ thành các đoạn cùng một chữ. `None` là không phải mẫu ngày giờ.
fn parts(picture: &str) -> Option<Vec<&str>> {
    let mut out = Vec::new();
    let mut rest = picture;
    let mut fields = 0;
    while let Some(c) = rest.chars().next() {
        let end = rest.find(|x| x != c).unwrap_or(rest.len());
        let max = match c {
            'd' | 'M' | 'y' => 4,
            'H' | 'h' | 'm' | 's' | 't' => 2,
            _ if c.is_alphanumeric() || c == '\n' => return None,
            _ => 0,
        };
        if max > 0 && (end > max || c == 'y' && end % 2 == 1) {
            return None;
        }
        fields += (max > 0) as usize;
        out.push(&rest[..end]);
        rest = &rest[end..];
    }
    // "giảm 5% s 10%" không phải là mẫu.
    (fields > 0 && picture.trim() == picture).then_some(out)
}

struct Run<'a, S> {
    src: &'a mut S,
    out: String,
    case: Case,
    secs: i64,
    utc_offset: i64,
}

impl<S: Source> Run<'_, S> {
    fn push(&mut self, text: &str) {
        let text = match self.case {
            Case::First if !self.out.is_empty() => text.to_owned(),
            case => case.apply(text),
        };
        self.out += &text;
    }

    fn text(&mut self, value: &str, key: &str, depth: usize) {
        let mut rest = value;
        while let Some(i) = rest.find('%') {
            if let Some(before) = rest[..i].strip_suffix('\\') {
                self.push(before);
                self.push("%");
                rest = &rest[i + 1..];
                continue;
            }
            self.push(&rest[..i]);
            rest = &rest[i + 1..];
            match rest.find('%') {
                Some(end) if self.variable(&rest[..end], key, depth) => rest = &rest[end + 1..],
                _ => self.push("%"),
            }
        }
        self.push(rest);
    }

    fn variable(&mut self, name: &str, key: &str, depth: usize) -> bool {
        let day = self.secs.div_euclid(DAY);
        let date = date_of(day);
        let (name, arg) = name.split_once(':').filter(|(n, _)| is_name(n)).map_or((name, None), |(n, a)| (n, Some(a)));
        let text = match (name, arg) {
            ("DATE", None) => self.src.date(date),
            ("TIME", None) => self.src.time(self.secs),
            ("NOW", None) => self.src.date(date) + " " + &self.src.time(self.secs),
            ("ISODATE", None) => format!("{:04}-{:02}-{:02}", date.year, date.month, date.day),
            ("WEEK", None) => week(day).to_string(),
            ("Q", None) => ((date.month + 2) / 3).to_string(),
            ("DOY", None) => (day - days(Date { month: 1, day: 1, ..date }) + 1).to_string(),
            ("UNIX", None) => (self.secs - self.utc_offset).to_string(),
            ("CLIPBOARD", None) => {
                // Chép sao để vậy: viết hoa sẽ làm hỏng đường dẫn, mã số.
                self.out += &self.src.clipboard();
                return true;
            }
            ("DOCSO", None) => number::read(&self.src.clipboard()).unwrap_or_default(),
            ("COUNTER", None) => self.src.count(key).to_string(),
            ("COUNTER", Some(zeros)) if (1..=9).contains(&zeros.len()) && zeros.bytes().all(|b| b == b'0') => {
                format!("{:0width$}", self.src.count(key), width = zeros.len())
            }
            ("RANDOM", _) => match self.random(arg.unwrap_or("1-100")) {
                Some(n) => n.to_string(),
                None => return false,
            },
            ("GUID", None) => guid_text(self.src.guid()),
            ("USERNAME" | "COMPUTERNAME", None) => self.src.env(name),
            ("MACRO", Some(other)) if depth < MAX_DEPTH && self.out.len() < MAX_NESTED => {
                match self.src.find_macro(other) {
                    Some((key, value)) => {
                        self.text(&value, &key, depth + 1);
                        return true;
                    }
                    None => return false,
                }
            }
            (offset, None) if offset.starts_with(['+', '-']) => match moved(self.secs, offset) {
                Some(secs) => {
                    self.secs = secs;
                    return true;
                }
                None => return false,
            },
            _ => {
                let picture = arg.map_or(name.to_owned(), |a| format!("{name}:{a}"));
                match parts(&picture) {
                    Some(parts) => parts.into_iter().map(|p| self.date_part(p, date)).collect(),
                    None => return false,
                }
            }
        };
        self.push(&text);
        true
    }

    fn date_part(&self, part: &str, d: Date) -> String {
        let secs = self.secs.rem_euclid(DAY);
        let hour = secs / 3600;
        let n = match part.as_bytes()[0] {
            b'd' if part.len() < 3 => d.day,
            b'M' if part.len() < 3 => d.month,
            b'd' => {
                let (long, short) = WEEKDAYS[(days(d) + 4).rem_euclid(7) as usize];
                return if part.len() == 4 { long } else { short }.to_owned();
            }
            b'M' => return format!("{} {}", if part.len() == 4 { "Tháng" } else { "Thg" }, d.month),
            b'y' => return format!("{:0w$}", if part.len() == 2 { d.year % 100 } else { d.year }, w = part.len()),
            b'H' => hour,
            b'h' => (hour + 11) % 12 + 1,
            b'm' => secs / 60 % 60,
            b's' => secs % 60,
            b't' => return if hour < 12 { "SA" } else { "CH" }[..part.len()].to_owned(),
            _ => return part.to_owned(),
        };
        format!("{n:0w$}", w = part.len())
    }

    fn random(&self, range: &str) -> Option<u64> {
        let (from, to) = range.split_once('-')?;
        let (from, to) = (from.parse::<u32>().ok()? as u64, to.parse::<u32>().ok()? as u64);
        let bits = self.src.guid()[..4].iter().fold(0, |n, &b| (n << 8) | b as u64);
        (from <= to).then(|| from + ((bits * (to - from + 1)) >> 32))
    }
}

fn is_name(s: &str) -> bool {
    matches!(s, "COUNTER" | "RANDOM" | "MACRO")
}

fn guid_text(b: [u8; 16]) -> String {
    let hex: String = b.iter().map(|b| format!("{b:02x}")).collect();
    [&hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]].join("-")
}

#[cfg(test)]
mod tests;
