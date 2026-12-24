use std::collections::HashMap;
use std::ops::Range;

use super::{Doc, is_symbol, new_font};
use crate::data::charset::{Job, from_byte};

const BLOCKS: [&str; 24] = [
    "p",
    "div",
    "br",
    "li",
    "ul",
    "ol",
    "td",
    "th",
    "tr",
    "table",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "pre",
    "hr",
    "blockquote",
    "section",
    "article",
    "dt",
    "dd",
    "title",
];
const VOID: [&str; 10] = ["br", "img", "hr", "input", "meta", "link", "col", "wbr", "base", "area"];
/// Tên của các ký tự từ A0 đến FF.
const ENTITIES: &str = "nbsp iexcl cent pound curren yen brvbar sect uml copy ordf laquo not shy reg macr deg plusmn \
    sup2 sup3 acute micro para middot cedil sup1 ordm raquo frac14 frac12 frac34 iquest Agrave Aacute Acirc Atilde \
    Auml Aring AElig Ccedil Egrave Eacute Ecirc Euml Igrave Iacute Icirc Iuml ETH Ntilde Ograve Oacute Ocirc Otilde \
    Ouml times Oslash Ugrave Uacute Ucirc Uuml Yacute THORN szlig agrave aacute acirc atilde auml aring aelig ccedil \
    egrave eacute ecirc euml igrave iacute icirc iuml eth ntilde ograve oacute ocirc otilde ouml divide oslash \
    ugrave uacute ucirc uuml yacute thorn yuml";
const OFFSETS: [&str; 6] = ["StartHTML", "EndHTML", "StartFragment", "EndFragment", "StartSelection", "EndSelection"];

/// `s` bắt đầu bằng "&".
fn entity(s: &str) -> Option<(char, usize)> {
    let end = s.bytes().take(10).position(|b| b == b';')?;
    let name = &s[1..end];
    let c = match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        _ => match name.strip_prefix('#') {
            Some(n) => {
                let code = match n.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                    None => n.parse().ok()?,
                };
                u8::try_from(code).map_or(char::from_u32(code)?, from_byte)
            }
            None => from_byte(0xA0 + ENTITIES.split_ascii_whitespace().position(|e| e == name)? as u8),
        },
    };
    Some((c, end + 1))
}

/// Phông đầu tiên trong danh sách, bỏ dấu nháy.
fn first_family(s: &str) -> Range<usize> {
    let mut at = s.len() - s.trim_start().len();
    let end = match ["&quot;", "&#39;", "\"", "'"].iter().find(|q| s[at..].starts_with(**q)) {
        Some(q) => {
            at += q.len();
            s[at..].find(q)
        }
        None => s[at..].find([',', ';', '}', '!']),
    };
    let name = &s[at..end.map_or(s.len(), |n| at + n)];
    at..at + name.trim_end().len()
}

/// Các chỗ ghi tên phông trong CSS; `true` là phông của chữ, không phải mso-fareast-font-family.
fn families(css: &str) -> Vec<(bool, Range<usize>)> {
    let low = css.to_ascii_lowercase();
    let found = low.match_indices("font-family").filter_map(|(i, name)| {
        let rest = &css[i + name.len()..];
        let at = css.len() - rest.trim_start().strip_prefix(':')?.len();
        let r = first_family(&css[at..]);
        Some((!low[..i].ends_with('-'), at + r.start..at + r.end))
    });
    found.collect()
}

fn font_in(css: &str) -> Option<String> {
    families(css).into_iter().rfind(|f| f.0).map(|(_, r)| css[r].to_owned())
}

fn rename_css(css: &str, job: &Job) -> String {
    let mut out = css.to_owned();
    for (_, r) in families(css).into_iter().rev() {
        if let Some(new) = new_font(&css[r.clone()], job) {
            out.replace_range(r, new);
        }
    }
    out
}

/// Phông của từng bộ chọn đơn giản: "td", ".xl65", "p.msonormal".
fn read_rules(css: &str, rules: &mut HashMap<String, String>) {
    for (selectors, body) in css.split('}').filter_map(|r| r.split_once('{')) {
        let Some(font) = font_in(body) else { continue };
        let selectors = selectors.rsplit("*/").next().unwrap_or_default();
        for s in selectors.split(',').filter_map(|s| s.split_whitespace().last()) {
            rules.insert(s.to_ascii_lowercase(), font.clone());
        }
    }
}

/// Tên và vị trí giá trị của các thuộc tính trong một thẻ.
fn attributes(tag: &str) -> Vec<(String, Range<usize>)> {
    let b = tag.as_bytes();
    let skip = |mut i: usize, f: fn(u8) -> bool| {
        while i < b.len() && f(b[i]) {
            i += 1;
        }
        i
    };
    let space = |c: u8| c.is_ascii_whitespace() || c == b'/';
    let mut all = Vec::new();
    let mut i = skip(1, |c| !c.is_ascii_whitespace() && c != b'>');
    loop {
        let start = skip(i, space);
        let end = skip(start, |c| !c.is_ascii_whitespace() && !matches!(c, b'=' | b'>' | b'/'));
        if end == start {
            return all;
        }
        i = skip(end, |c| c.is_ascii_whitespace());
        if b.get(i) != Some(&b'=') {
            continue;
        }
        i = skip(i + 1, |c| c.is_ascii_whitespace());
        let value = match b.get(i) {
            Some(b'"') => i + 1..skip(i + 1, |c| c != b'"'),
            Some(b'\'') => i + 1..skip(i + 1, |c| c != b'\''),
            _ => i..skip(i, |c| !c.is_ascii_whitespace() && c != b'>'),
        };
        i = if value.start > i { (value.end + 1).min(b.len()) } else { value.end };
        all.push((tag[start..end].to_ascii_lowercase(), value));
    }
}

fn tag_end(s: &str) -> Option<usize> {
    let mut quote = None;
    for (i, b) in s.bytes().enumerate() {
        match (quote, b) {
            (Some(q), _) if q == b => quote = None,
            (None, b'"' | b'\'') if s[..i].trim_end().ends_with('=') => quote = Some(b),
            (None, b'>') => return Some(i + 1),
            _ => {}
        }
    }
    None
}

fn is_tag(s: &str) -> bool {
    s.starts_with('<') && s[1..].starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?'))
}

struct Parser<'a> {
    job: &'a Job,
    doc: Doc,
    rules: HashMap<String, String>,
    open: Vec<(String, Option<String>)>,
}

impl Parser<'_> {
    fn font(&self) -> Option<String> {
        self.open.last().and_then(|o| o.1.clone())
    }

    fn text(&mut self, at: usize, s: &str) {
        let font = self.font();
        if font.as_deref().is_some_and(is_symbol) {
            self.doc.raw(at, s.as_bytes());
            self.doc.joined = false;
            return;
        }
        let (mut start, mut i, mut text) = (0, 0, String::new());
        while let Some(c) = s[i..].chars().next() {
            let (c, n) = if c == '&' { entity(&s[i..]).unwrap_or(('\0', 1)) } else { (c, c.len_utf8()) };
            if c == '\0' {
                // Ký hiệu lạ như "&hellip;": để nguyên cả tên.
                if i > start {
                    self.doc.text(at + start, &s.as_bytes()[start..i], std::mem::take(&mut text), font.clone(), 0);
                }
                let end = s[i + 1..].find(|c: char| !c.is_ascii_alphanumeric() && c != '#');
                start = end.map_or(s.len(), |n| i + 1 + n);
                self.doc.raw(at + i, &s.as_bytes()[i..start]);
                self.doc.joined = false;
                i = start;
                continue;
            }
            text.push(c);
            i += n;
        }
        if start < s.len() {
            self.doc.text(at + start, &s.as_bytes()[start..], text, font, 0);
        }
    }

    fn tag(&mut self, at: usize, tag: &str) -> String {
        let closing = tag.starts_with("</");
        let name = tag.trim_start_matches(['<', '/']);
        let name = name.split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or_default().to_ascii_lowercase();
        if BLOCKS.contains(&name.as_str()) {
            self.doc.new_line();
        }
        if closing || name.is_empty() {
            if let Some(i) = self.open.iter().rposition(|o| closing && o.0 == name) {
                self.open.truncate(i);
            }
            self.doc.raw(at, tag.as_bytes());
            return name;
        }
        let mut new = tag.to_owned();
        let (mut own, mut class) = (None, None);
        for (key, r) in attributes(tag).into_iter().rev() {
            let value = &tag[r.clone()];
            match key.as_str() {
                "style" => {
                    own = font_in(value).or(own);
                    new.replace_range(r, &rename_css(value, self.job));
                }
                "face" => {
                    let f = first_family(value);
                    let font = &value[f.clone()];
                    own = own.or(Some(font.to_owned()));
                    if let Some(name) = new_font(font, self.job) {
                        new.replace_range(r.start + f.start..r.start + f.end, name);
                    }
                }
                "class" => class = Some(value.to_ascii_lowercase()),
                _ => {}
            }
        }
        self.doc.raw(at, new.as_bytes());
        if !VOID.contains(&name.as_str()) && !tag.ends_with("/>") {
            let by_class =
                |c: &str| self.rules.get(&format!("{name}.{c}")).or_else(|| self.rules.get(&format!(".{c}")));
            let ruled = class.iter().flat_map(|c| c.split_whitespace()).find_map(by_class);
            let font = own.or_else(|| ruled.or_else(|| self.rules.get(&name)).cloned()).or_else(|| self.font());
            self.open.push((name.clone(), font));
        }
        name
    }
}

/// Đoạn đầu của "HTML Format" ghi vị trí tính bằng byte, phải tính lại.
fn write_header(old: &str, places: &[(usize, usize)], src_len: usize, body: &[u8]) -> Option<Vec<u8>> {
    let place = |at: usize| match places.iter().find(|p| p.0 == at) {
        Some(p) => Some(p.1),
        None => (at == src_len).then_some(body.len()),
    };
    fn known(line: &str) -> Option<(&str, &str)> {
        let key = line.split(':').next().filter(|k| OFFSETS.contains(k))?;
        Some((key, line.trim_end()))
    }
    let len: usize = old.split_inclusive('\n').map(|l| known(l).map_or(l.len(), |(k, _)| k.len() + 13)).sum();
    let mut out = String::with_capacity(len);
    let mut fragment = [0; 2];
    for line in old.split_inclusive('\n') {
        let Some((key, text)) = known(line) else {
            out += line;
            continue;
        };
        let value = match text[key.len() + 1..].trim().parse::<usize>() {
            // Phần đang chọn có thể nằm giữa chữ, khi đó lấy cả đoạn.
            Ok(at) => match (key, at.checked_sub(old.len()).and_then(place)) {
                (_, Some(n)) => len + n,
                ("StartHTML", None) => len,
                ("StartSelection", None) => fragment[0],
                ("EndSelection", None) => fragment[1],
                _ => return None,
            },
            Err(_) => {
                out += &format!("{key}:{:>10}\r\n", "-1");
                continue;
            }
        };
        match key {
            "StartFragment" => fragment[0] = value,
            "EndFragment" => fragment[1] = value,
            _ => {}
        }
        out += &format!("{key}:{value:010}\r\n");
    }
    (out.len() == len).then(|| [out.as_bytes(), body].concat())
}

fn write(out: &mut Vec<u8>, text: &str, _: usize) {
    for c in text.chars() {
        match c {
            '&' => out.extend(b"&amp;"),
            '<' => out.extend(b"&lt;"),
            '>' => out.extend(b"&gt;"),
            '\u{A0}' => out.extend(b"&nbsp;"),
            _ => out.extend(c.encode_utf8(&mut [0; 4]).as_bytes()),
        }
    }
}

/// Chuyển nội dung "HTML Format" của clipboard. None là dữ liệu không đúng dạng.
pub fn html(data: &[u8], job: Job) -> Option<Vec<u8>> {
    let end = data.iter().rposition(|&b| b != 0)? + 1;
    let src = std::str::from_utf8(&data[..end]).ok()?;
    let (header, body) = src.split_at(src.find('<')?);
    let mut p = Parser { job: &job, doc: Doc::new(), rules: HashMap::new(), open: Vec::new() };
    let mut i = 0;
    while i < body.len() {
        let rest = &body[i..];
        if rest.starts_with("<!--") {
            let n = rest.find("-->")? + 3;
            p.doc.raw(i, &rest.as_bytes()[..n]);
            i += n;
        } else if is_tag(rest) {
            let n = tag_end(rest)?;
            let name = p.tag(i, &rest[..n]);
            i += n;
            if matches!(name.as_str(), "style" | "script") && !rest.starts_with("</") {
                let rest = &body[i..];
                let n = rest.to_ascii_lowercase().find(&format!("</{name}"))?;
                if name == "style" {
                    read_rules(&rest[..n], &mut p.rules);
                    p.doc.raw(i, rename_css(&rest[..n], &job).as_bytes());
                } else {
                    p.doc.raw(i, &rest.as_bytes()[..n]);
                }
                i += n;
            }
        } else {
            let next = rest.match_indices('<').map(|(n, _)| n).find(|&n| n > 0 && is_tag(&rest[n..]));
            let n = next.unwrap_or(rest.len());
            p.text(i, &rest[..n]);
            i += n;
        }
    }
    let (new, places) = p.doc.convert(job, false, write);
    write_header(header, &places, body.len(), &new)
}
