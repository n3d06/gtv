//! Chuyển mã cho chữ có định dạng (HTML, RTF): chỉ đổi chữ và tên phông, phần còn lại giữ nguyên từng byte.

mod html;
mod rtf;

pub use html::html;
pub use rtf::rtf;

use crate::data::charset::{self, Job, Run, TCVN3, UNICODE, VNI, VPS};

/// Phông có chân, không chân, đều nét.
const FONTS: [(usize, [&str; 3]); 3] = [
    (TCVN3, [".VnTime", ".VnArial", ".VnCourier New"]),
    (VNI, ["VNI-Times", "VNI-Helve", "VNI-Couri"]),
    (VPS, ["VPS Times", "VPS Helv", "VPS Courier"]),
];
const NORMAL: [&str; 3] = ["Times New Roman", "Arial", "Courier New"];
const SANS: [&str; 13] = [
    "arial", "helv", "calibri", "tahoma", "verdana", "segoe", "sans", "avant", "avo", "aptos", "roboto", "univer",
    "swiss",
];
const MONO: [&str; 4] = ["couri", "consol", "mono", "cascadia"];
const SYMBOLS: [&str; 6] = ["symbol", "wingdings", "webdings", "marlett", "mt extra", "zapfdingbats"];

fn has_prefix(name: &str, prefix: &str) -> bool {
    name.get(..prefix.len()).is_some_and(|p| p.eq_ignore_ascii_case(prefix))
}

/// Bảng mã mà phông này dùng, None là phông Unicode bình thường.
fn charset_of(font: &str) -> Option<usize> {
    let known = [(".Vn", TCVN3), ("VNI-", VNI), ("VPS ", VPS)];
    known.iter().find(|(prefix, _)| has_prefix(font, prefix)).map(|k| k.1)
}

fn is_symbol(font: &str) -> bool {
    SYMBOLS.iter().any(|s| has_prefix(font, s))
}

fn only_capitals(font: &str) -> bool {
    match charset_of(font) {
        Some(TCVN3) => font.ends_with('H'),
        Some(VPS) => font.ends_with("Hoa"),
        _ => false,
    }
}

/// Phông thay thế để chữ sau khi chuyển vẫn đọc được.
fn new_font(font: &str, job: &Job) -> Option<&'static str> {
    let old = charset_of(font);
    if job.from == job.to || font.is_empty() || is_symbol(font) || old == Some(job.to) {
        return None;
    }
    let low = font.to_ascii_lowercase();
    let style = |list: &[&str]| list.iter().any(|s| low.contains(s));
    let i = if style(&MONO) {
        2
    } else if style(&SANS) {
        1
    } else {
        0
    };
    match FONTS.iter().find(|f| f.0 == job.to) {
        Some((_, names)) => Some(names[i]),
        None if old.is_some() && !charset::has_own_fonts(job.to) => Some(NORMAL[i]),
        None => None,
    }
}

struct Text {
    text: String,
    font: Option<String>,
    starts: bool,
    joined: bool,
}

enum Piece {
    Raw(Vec<u8>),
    /// Chữ thứ mấy, dạng gốc của nó, và số ký tự thay thế của RTF.
    Text(usize, Vec<u8>, usize),
}

/// Tài liệu đã cắt thành chữ và phần không phải chữ, kèm vị trí trong bản gốc.
struct Doc {
    pieces: Vec<(usize, Piece)>,
    texts: Vec<Text>,
    starts: bool,
    joined: bool,
}

impl Doc {
    fn new() -> Self {
        Self { pieces: Vec::new(), texts: Vec::new(), starts: true, joined: false }
    }

    fn raw(&mut self, at: usize, bytes: &[u8]) {
        self.pieces.push((at, Piece::Raw(bytes.into())));
    }

    fn text(&mut self, at: usize, raw: &[u8], text: String, font: Option<String>, uc: usize) {
        self.pieces.push((at, Piece::Text(self.texts.len(), raw.into(), uc)));
        self.texts.push(Text { text, font, starts: self.starts, joined: self.joined });
        (self.starts, self.joined) = (false, true);
    }

    fn new_line(&mut self) {
        (self.starts, self.joined) = (true, false);
    }

    /// Gọi `write` cho chữ đã đổi. Trả về cả vị trí cũ và mới của từng phần.
    fn convert(
        self,
        job: Job,
        line_ends: bool,
        write: impl Fn(&mut Vec<u8>, &str, usize),
    ) -> (Vec<u8>, Vec<(usize, usize)>) {
        let kind = |t: &Text| t.font.as_deref().and_then(charset_of);
        let mixed = self.texts.iter().any(|t| kind(t) == Some(job.from));
        let mut runs: Vec<Run> = self
            .texts
            .iter()
            .map(|t| Run {
                text: t.text.clone(),
                // Đoạn dùng phông khác trong cùng văn bản thì có bảng mã khác.
                from: match kind(t) {
                    Some(cs) if cs == job.to || job.from == UNICODE => cs,
                    None if mixed && t.font.is_some() => UNICODE,
                    _ => job.from,
                },
                capital: t.font.as_deref().is_some_and(|f| only_capitals(f) && new_font(f, &job).is_some()),
                starts: t.starts,
                joined: t.joined,
            })
            .collect();
        let new = charset::convert_runs(&mut runs, job, line_ends);
        let (mut out, mut places) = (Vec::new(), Vec::new());
        for (at, piece) in self.pieces {
            places.push((at, out.len()));
            match piece {
                Piece::Text(i, _, uc) if new[i] != self.texts[i].text => write(&mut out, &new[i], uc),
                Piece::Text(_, raw, _) | Piece::Raw(raw) => out.extend(raw),
            }
        }
        (out, places)
    }
}

#[cfg(test)]
mod tests;
