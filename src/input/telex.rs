use crate::input::methods::{Act, Keys, TELEX_SIMPLE};

pub const MAX_CHARS: usize = 32;
const MAX_GAP: u8 = 8;

const VOWELS: [&str; 12] = [
    "aáàảãạ",
    "ăắằẳẵặ",
    "âấầẩẫậ",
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

const INITIALS: &[&str] = &[
    "", "b", "c", "ch", "d", "g", "gh", "gi", "h", "k", "kh", "l", "m", "n", "ng", "ngh", "nh", "p", "ph", "q", "qu",
    "r", "s", "t", "th", "tr", "v", "x",
];
const FINALS: &[&str] = &["", "c", "ch", "m", "n", "ng", "nh", "p", "t"];
const NUCLEI: &[&str] = &[
    "a", "e", "i", "o", "u", "y", "ai", "ao", "au", "ay", "eo", "eu", "ia", "ie", "iu", "oa", "oe", "oi", "ua", "ue",
    "ui", "uo", "uu", "uy", "ye", "ieu", "oai", "oay", "oeo", "uay", "uoi", "uou", "uya", "uye", "uyu", "yeu",
];

const OPEN_RIMES: &[&str] = &[
    "a", "e", "ê", "i", "o", "ô", "ơ", "u", "ư", "y", "ai", "ao", "au", "âu", "ay", "ây", "eo", "êu", "ia", "iu",
    "iêu", "yêu", "oa", "oe", "oi", "ôi", "ơi", "oai", "oay", "oeo", "ua", "ưa", "uê", "ui", "ưi", "ưu", "uy", "uơ",
    "uôi", "ươi", "ươu", "uya", "uyu", "uây",
];
const CLOSED_RIMES: &[&str] = &[
    "a", "ă", "â", "e", "ê", "i", "o", "ô", "ơ", "u", "ư", "y", "iê", "yê", "oa", "oă", "oe", "uâ", "uê", "uô", "ươ",
    "uy", "uyê",
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mark {
    #[default]
    None,
    Circ,
    Breve,
    Horn,
    Stroke,
}

#[derive(Clone, Copy)]
struct Ch {
    c: u8,
    mark: Mark,
    up: bool,
    from_w: bool,
}

#[derive(Debug, PartialEq)]
pub struct Edit {
    pub removed: String,
    pub text: String,
}

#[derive(Clone)]
pub struct Telex {
    pub old_style: bool,
    pub keys: Keys,
    pub fjwz: bool,
    pub strict_marks: bool,
    pub no_spell: bool,
    pub literal: bool,
    ch: Vec<Ch>,
    tone: usize,
    dead: bool,
    prev: Vec<Ch>,
    prev_tone: usize,
    gap: u8,
    /// Các phím đã gõ của từ; None khi đã xóa lùi giữa từ có dấu nên không biết phím nào còn.
    raw: Option<String>,
    /// Phần đầu của từ, tới chữ số cuối cùng: "k2" trong "k2a". Chỉ dùng để tra gõ tắt.
    head: String,
    prev_raw: Option<String>,
    /// Phím trước là phím thoát, như `\` của VIQR.
    escaped: bool,
}

fn is_vowel(c: u8) -> bool {
    matches!(c, b'a' | b'e' | b'i' | b'o' | b'u' | b'y')
}

fn in_set(letters: impl Iterator<Item = u8> + Clone, set: &[&str]) -> bool {
    set.iter().any(|s| s.bytes().eq(letters.clone()))
}

fn vowel_index(x: &Ch) -> Option<usize> {
    Some(match (x.c, x.mark) {
        (b'a', Mark::Breve) => 1,
        (b'a', Mark::Circ) => 2,
        (b'a', _) => 0,
        (b'e', Mark::Circ) => 4,
        (b'e', _) => 3,
        (b'i', _) => 5,
        (b'o', Mark::Circ) => 7,
        (b'o', Mark::Horn) => 8,
        (b'o', _) => 6,
        (b'u', Mark::Horn) => 10,
        (b'u', _) => 9,
        (b'y', _) => 11,
        _ => return None,
    })
}

fn upper(c: char) -> char {
    c.to_uppercase().next().unwrap_or(c)
}

fn diff(old: &[char], new: &[char]) -> Edit {
    let p = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    Edit { removed: old[p..].iter().collect(), text: new[p..].iter().collect() }
}

impl Telex {
    pub fn new() -> Self {
        Self {
            old_style: false,
            keys: TELEX_SIMPLE,
            fjwz: false,
            strict_marks: false,
            no_spell: false,
            literal: false,
            ch: Vec::new(),
            tone: 0,
            dead: false,
            prev: Vec::new(),
            prev_tone: 0,
            gap: 0,
            raw: Some(String::new()),
            head: String::new(),
            prev_raw: None,
            escaped: false,
        }
    }

    pub fn reset(&mut self) {
        self.ch.clear();
        self.tone = 0;
        self.dead = false;
        self.gap = 0;
        self.raw = Some(String::new());
        self.head.clear();
        self.escaped = false;
    }

    pub fn restore(&mut self) -> Option<Edit> {
        if self.dead || self.ch.is_empty() {
            return None;
        }
        let (old, new) = (self.render(), self.raw.as_ref()?.chars().collect::<Vec<_>>());
        if old == new {
            return None;
        }
        self.dead = true;
        self.gap = 0;
        Some(diff(&old, &new))
    }

    pub fn is_wrong(&self) -> bool {
        !self.dead && !self.is_syllable() && !self.render().iter().all(char::is_ascii)
    }

    fn is_syllable(&self) -> bool {
        let (ns, ne, valid) = self.parse();
        if ne == ns {
            return true;
        }
        if !valid {
            return false;
        }
        let rime: String =
            self.ch[ns..ne].iter().filter_map(|x| vowel_index(x).and_then(|v| VOWELS[v].chars().next())).collect();
        let end: String = self.ch[ne..].iter().map(|x| x.c as char).collect();
        if end.is_empty() {
            return self.ch.len() == 1 || OPEN_RIMES.contains(&rime.as_str());
        }
        if !CLOSED_RIMES.contains(&rime.as_str()) {
            return false;
        }
        let gi = ns == 2 && self.ch[1].c == b'i'; // giếng: "iê" mất chữ i vào phụ âm đầu
        let fits = match end.as_str() {
            "ch" | "nh" => rime.ends_with(['a', 'ê', 'i', 'y']),
            "c" | "ng" => gi || !matches!(rime.as_str(), "i" | "y" | "ê" | "uê" | "uy"),
            _ => true,
        };
        fits && self.tone_fits(ne, self.tone)
    }

    fn tone_fits(&self, ne: usize, tone: usize) -> bool {
        matches!(tone, 1 | 5) || !in_set(self.ch[ne..].iter().map(|x| x.c), &["c", "ch", "p", "t"])
    }

    pub fn word(&self) -> Option<String> {
        (!self.dead && !self.ch.is_empty()).then(|| self.render().into_iter().collect())
    }

    pub fn last(&self) -> Option<char> {
        if self.dead { None } else { self.render().last().copied() }
    }

    pub fn word_with_digits(&self) -> Option<String> {
        (!self.dead && !self.head.is_empty()).then(|| self.head.chars().chain(self.render()).collect())
    }

    pub fn digit(&mut self, d: char) {
        let head = self.word_with_digits().or_else(|| self.word()).unwrap_or_default();
        self.break_word();
        self.head = head + d.encode_utf8(&mut [0; 4]);
    }

    pub fn break_word(&mut self) {
        self.head.clear();
        self.escaped = false;
        if self.dead {
            self.reset();
            return;
        }
        if !self.ch.is_empty() {
            std::mem::swap(&mut self.prev, &mut self.ch);
            self.prev_tone = self.tone;
            self.prev_raw = self.raw.take();
            self.gap = 1;
        } else if self.gap > 0 {
            self.gap = if self.gap < MAX_GAP { self.gap + 1 } else { 0 };
        }
        self.ch.clear();
        self.tone = 0;
        self.raw = Some(String::new());
    }

    fn parse(&self) -> (usize, usize, bool) {
        let ch = &self.ch;
        let letters = |a: usize, b: usize| ch[a..b].iter().map(|x| x.c);
        let mut ns = ch.iter().take_while(|x| !is_vowel(x.c)).count();
        if ns == 1 && ch.len() > 2 && is_vowel(ch[2].c) && matches!((ch[0].c, ch[1].c), (b'q', b'u') | (b'g', b'i')) {
            ns = 2;
        }
        let ne = ns + ch[ns..].iter().take_while(|x| is_vowel(x.c)).count();
        let foreign = self.fjwz && ns == 1 && matches!(ch[0].c, b'f' | b'j' | b'w' | b'z');
        let valid = (foreign || in_set(letters(0, ns), INITIALS))
            && if ne == ns {
                ne == ch.len()
            } else {
                ne - ns <= 3 && in_set(letters(ns, ne), NUCLEI) && in_set(letters(ne, ch.len()), FINALS)
            };
        (ns, ne, valid)
    }

    fn tone_pos(&self, ns: usize, ne: usize) -> Option<usize> {
        let len = ne - ns;
        if len == 0 {
            return None;
        }
        if let Some(i) = (ns..ne).rev().find(|&i| self.ch[i].mark != Mark::None) {
            return Some(i);
        }
        if len == 1 {
            return Some(ns);
        }
        if len >= 3 || ne < self.ch.len() {
            return Some(ns + 1);
        }
        let new_style = matches!((self.ch[ns].c, self.ch[ns + 1].c), (b'o', b'a' | b'e') | (b'u', b'y'));
        Some(if new_style && !self.old_style { ns + 1 } else { ns })
    }

    pub fn render(&self) -> Vec<char> {
        let (ns, ne, _) = self.parse();
        let tp = if self.tone > 0 { self.tone_pos(ns, ne) } else { None };
        self.ch
            .iter()
            .enumerate()
            .map(|(i, x)| {
                let c = match vowel_index(x) {
                    Some(v) => VOWELS[v].chars().nth(if tp == Some(i) { self.tone } else { 0 }).unwrap(),
                    None if x.c == b'd' && x.mark == Mark::Stroke => 'đ',
                    None => x.c as char,
                };
                if x.up { upper(c) } else { c }
            })
            .collect()
    }

    fn append(&mut self, c: u8, up: bool) {
        self.ch.push(Ch { c, mark: Mark::None, up, from_w: false });
        let n = self.ch.len();
        if n >= 3
            && matches!(
                self.ch[n - 3..n - 1],
                [Ch { c: b'u', mark: Mark::None, .. }, Ch { c: b'o', mark: Mark::Horn, .. }]
            )
            && n - 3 >= self.parse().0
        {
            self.ch[n - 3].mark = Mark::Horn;
        }
    }

    fn toggle_mark(&mut self, i: usize, mark: Mark, c: u8, up: bool) -> bool {
        if self.ch[i].mark == mark {
            self.ch[i].mark = Mark::None;
            self.append(c, up);
        } else {
            self.ch[i].mark = mark;
        }
        true
    }

    fn horn_pair(&mut self, ns: usize, ne: usize, c: u8, up: bool) -> bool {
        let Some(i) = (ns + 1..ne).find(|&i| self.ch[i - 1].c == b'u' && self.ch[i].c == b'o') else {
            return false;
        };
        let open = i + 1 == self.ch.len();
        if self.ch[i].mark == Mark::Horn && (open || self.ch[i - 1].mark == Mark::Horn) {
            self.ch[i - 1].mark = Mark::None;
            self.ch[i].mark = Mark::None;
            self.append(c, up);
        } else {
            self.ch[i].mark = Mark::Horn;
            if !open {
                self.ch[i - 1].mark = Mark::Horn;
            }
        }
        true
    }

    fn circ_at(&mut self, ns: usize, i: usize, c: u8, up: bool) -> bool {
        if self.ch[i].c == b'o' && i > ns && self.ch[i - 1].c == b'u' && self.ch[i - 1].mark == Mark::Horn {
            self.ch[i - 1].mark = Mark::None;
        }
        self.toggle_mark(i, Mark::Circ, c, up)
    }

    fn circ(&mut self, ns: usize, ne: usize, vowels: &[u8], c: u8, up: bool) -> bool {
        if is_vowel(c)
            && ne == self.ch.len()
            && ne - ns < 3
            && in_set(self.ch[ns..ne].iter().map(|x| x.c).chain([c]), NUCLEI)
        {
            return false;
        }
        (ns..ne)
            .rev()
            .find(|&i| vowels.contains(&self.ch[i].c) && self.near(i))
            .is_some_and(|i| self.circ_at(ns, i, c, up))
    }

    fn near(&self, i: usize) -> bool {
        !self.strict_marks || i + 1 == self.ch.len()
    }

    fn w_target(&self, ns: usize, ne: usize) -> Option<usize> {
        if ne - ns >= 2 && self.ch[ns].c == b'o' && self.ch[ns + 1].c == b'a' {
            return Some(ns + 1);
        }
        b"uoa".iter().find_map(|&c| (ns..ne).find(|&i| self.ch[i].c == c))
    }

    fn w(&mut self, ns: usize, ne: usize, alone: bool, c: u8, up: bool) -> bool {
        if ne == ns {
            if !alone {
                return false;
            }
            self.ch.push(Ch { c: b'u', mark: Mark::Horn, up, from_w: true });
            return true;
        }
        if !self.near(ne - 1) {
            return false;
        }
        if self.horn_pair(ns, ne, c, up) {
            return true;
        }
        let Some(i) = self.w_target(ns, ne) else {
            return false;
        };
        let want = if self.ch[i].c == b'a' { Mark::Breve } else { Mark::Horn };
        let x = &mut self.ch[i];
        if x.mark != want {
            x.mark = want;
        } else if x.from_w {
            *x = Ch { c, mark: Mark::None, up: x.up, from_w: false };
        } else {
            x.mark = Mark::None;
            self.append(c, up);
        }
        true
    }

    fn first(&self, ns: usize, ne: usize, vowels: &[u8]) -> Option<usize> {
        (ns..ne).find(|&i| vowels.contains(&self.ch[i].c)).filter(|_| self.near(ne - 1))
    }

    fn stroke(&mut self, c: u8, up: bool) -> bool {
        self.near(0) && self.ch.first().is_some_and(|x| x.c == b'd') && self.toggle_mark(0, Mark::Stroke, c, up)
    }

    fn clear_tone(&mut self) -> bool {
        let had = self.tone > 0;
        self.tone = 0;
        had
    }

    fn apply(&mut self, c: u8, up: bool) -> bool {
        let act = self.keys.get(c);
        if self.literal || act == Act::None {
            return false;
        }
        if let Act::Letter(base, mark, capital) = act {
            self.ch.push(Ch { c: base, mark, up: up || capital, from_w: false });
            return true;
        }
        let (ns, ne, valid) = self.parse();
        if !valid && !self.no_spell {
            return false;
        }
        match act {
            Act::Tone(0) => self.clear_tone(),
            Act::Tone(tone) => self.set_tone(ns, ne, tone as usize, c, up),
            Act::Circ => self.circ(ns, ne, b"aeo", c, up),
            Act::CircOf(v) => self.circ(ns, ne, &[v], c, up),
            Act::Hook => self.w(ns, ne, false, c, up),
            Act::W => self.w(ns, ne, true, c, up),
            Act::W2 => self.w(ns, ne, !self.ch.is_empty(), c, up),
            Act::Horn => {
                ne > ns && self.near(ne - 1) && self.horn_pair(ns, ne, c, up)
                    || self.first(ns, ne, b"uo").is_some_and(|i| self.toggle_mark(i, Mark::Horn, c, up))
            }
            Act::HornOf(v) => self.first(ns, ne, &[v]).is_some_and(|i| self.toggle_mark(i, Mark::Horn, c, up)),
            Act::Breve => self.first(ns, ne, b"a").is_some_and(|i| self.toggle_mark(i, Mark::Breve, c, up)),
            Act::Stroke => self.stroke(c, up),
            Act::None | Act::Escape | Act::Letter(..) => false,
        }
    }

    fn set_tone(&mut self, ns: usize, ne: usize, tone: usize, c: u8, up: bool) -> bool {
        if ne == ns {
            return false;
        }
        if self.tone == tone {
            self.tone = 0;
            self.append(c, up);
        } else if self.no_spell || self.tone_fits(ne, tone) {
            self.tone = tone;
        } else {
            return false;
        }
        true
    }

    fn is_full(&self) -> bool {
        self.ch.len() >= MAX_CHARS - 1
    }

    /// Phím sau phím thoát: nếu đáng lẽ nó bỏ dấu cho từ trước thì thay phím thoát bằng chính nó.
    fn unescape(&mut self, wc: char) -> Option<Edit> {
        if !std::mem::take(&mut self.escaped) || self.gap != 1 || !self.ch.is_empty() {
            return None;
        }
        let mut t = self.clone();
        t.ch.clone_from(&self.prev);
        t.tone = self.prev_tone;
        let (c, up) = (wc.to_ascii_lowercase() as u8, wc.is_ascii_uppercase());
        if !t.apply(c, up) {
            return None;
        }
        if wc.is_ascii_alphabetic() {
            self.ch.clone_from(&self.prev);
            self.tone = self.prev_tone;
            self.append(c, up);
            self.raw = None;
            self.gap = 0;
        }
        Some(Edit { removed: (self.escape_key()?).into(), text: wc.into() })
    }

    fn escape_key(&self) -> Option<char> {
        self.keys.list().find(|k| k.1 == Act::Escape).map(|k| k.0)
    }

    /// Phím không phải chữ cái, chữ số. None là phím không có tác dụng: gọi tiếp `end`.
    pub fn symbol(&mut self, wc: char) -> Option<Edit> {
        if let Some(e) = self.unescape(wc) {
            return Some(e);
        }
        if self.dead || self.is_full() {
            return None;
        }
        let old = self.render();
        if !self.apply(wc as u8, false) {
            return None;
        }
        let new = self.render();
        if self.ch.last().is_some_and(|x| x.c == wc as u8) {
            self.ch.pop();
            let word = self.render();
            self.raw = word.iter().all(char::is_ascii).then(|| word.iter().collect());
            self.break_word();
        } else if let Some(raw) = &mut self.raw {
            raw.push(wc);
        }
        Some(diff(&old, &new))
    }

    pub fn end(&mut self, wc: char) {
        let escape = !self.literal && self.keys.get(wc as u8) == Act::Escape && !self.ch.is_empty();
        self.break_word();
        self.escaped = escape && self.gap == 1;
    }

    pub fn key(&mut self, wc: char) -> Option<Edit> {
        let digit = wc.is_ascii_digit();
        if !wc.is_ascii_alphanumeric() {
            let edit = if wc.is_ascii_graphic() { self.symbol(wc) } else { None };
            if edit.is_none() {
                self.end(wc);
            }
            return edit;
        }
        if let Some(e) = self.unescape(wc) {
            return Some(e);
        }
        if digit && (self.dead || self.is_full() || self.keys.get(wc as u8) == Act::None) {
            self.digit(wc);
            return None;
        }
        if self.dead {
            return None;
        }
        if self.is_full() {
            self.dead = true;
            self.gap = 0;
            return None;
        }

        let (c, up) = (wc.to_ascii_lowercase() as u8, wc.is_ascii_uppercase());
        let old = self.render();
        if !self.apply(c, up) {
            if digit {
                self.digit(wc);
                return None;
            }
            self.append(c, up);
        }
        if let Some(raw) = &mut self.raw {
            raw.push(wc);
        }
        let new = self.render();
        if new.len() == old.len() + 1 && new.starts_with(&old) && new[old.len()] == wc {
            return None;
        }
        Some(diff(&old, &new))
    }

    pub fn backspace(&mut self) -> Option<Edit> {
        self.escaped = false;
        if self.dead {
            self.reset();
            return None;
        }
        if self.ch.is_empty() {
            self.head.pop();
            if self.gap > 0 {
                self.gap -= 1;
                if self.gap == 0 {
                    self.ch.clone_from(&self.prev);
                    self.tone = self.prev_tone;
                    self.raw.clone_from(&self.prev_raw);
                    let word = self.word().unwrap_or_default();
                    if self.head.ends_with(&word) {
                        self.head.truncate(self.head.len() - word.len());
                    }
                }
            }
            return None;
        }

        let old = self.render();
        let (ns, ne, _) = self.parse();
        if self.tone > 0 && self.tone_pos(ns, ne) == Some(self.ch.len() - 1) {
            self.tone = 0;
        }
        self.ch.pop();
        let (ns, ne, _) = self.parse();
        if ne == ns {
            self.tone = 0;
        }
        let new = self.render();
        self.raw = new.iter().all(char::is_ascii).then(|| new.iter().collect());
        if new.len() + 1 == old.len() && old.starts_with(&new) {
            return None;
        }
        Some(diff(&old, &new))
    }
}

#[cfg(test)]
mod tests;
