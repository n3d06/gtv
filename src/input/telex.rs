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

#[derive(Clone, Copy, Default, PartialEq)]
enum Mark {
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
    pub backspaces: usize,
    pub text: String,
}

#[derive(Default)]
pub struct Telex {
    pub old_style: bool,
    pub w_alone: bool,
    pub vni: bool,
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
    Edit { backspaces: old.len() - p, text: new[p..].iter().collect() }
}

impl Telex {
    pub fn new() -> Self {
        Self { raw: Some(String::new()), ..Self::default() }
    }

    pub fn reset(&mut self) {
        self.ch.clear();
        self.tone = 0;
        self.dead = false;
        self.gap = 0;
        self.raw = Some(String::new());
        self.head.clear();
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

    fn tone_of(&self, c: u8) -> usize {
        match (self.vni, c) {
            (true, b'1'..=b'5') => (c - b'0') as usize,
            (false, b's') => 1,
            (false, b'f') => 2,
            (false, b'r') => 3,
            (false, b'x') => 4,
            (false, b'j') => 5,
            _ => 0,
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

    fn circ(&mut self, ns: usize, ne: usize, c: u8, up: bool) -> bool {
        if ne == self.ch.len() && ne - ns < 3 && in_set(self.ch[ns..ne].iter().map(|x| x.c).chain([c]), NUCLEI) {
            return false;
        }
        (ns..ne).rev().find(|&i| self.ch[i].c == c && self.near(i)).is_some_and(|i| self.circ_at(ns, i, c, up))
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

    fn w(&mut self, ns: usize, ne: usize, up: bool) -> bool {
        if ne == ns {
            if !self.w_alone {
                return false;
            }
            self.ch.push(Ch { c: b'u', mark: Mark::Horn, up, from_w: true });
            return true;
        }
        if !self.near(ne - 1) {
            return false;
        }
        if self.horn_pair(ns, ne, b'w', up) {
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
            *x = Ch { c: b'w', mark: Mark::None, up: x.up, from_w: false };
        } else {
            x.mark = Mark::None;
            self.append(b'w', up);
        }
        true
    }

    fn vni_key(&mut self, ns: usize, ne: usize, c: u8, up: bool) -> bool {
        if matches!(c, b'6'..=b'8') && ne > ns && !self.near(ne - 1) {
            return false;
        }
        match c {
            b'0' => self.clear_tone(),
            b'6' => (ns..ne)
                .rev()
                .find(|&i| matches!(self.ch[i].c, b'a' | b'e' | b'o'))
                .is_some_and(|i| self.circ_at(ns, i, c, up)),
            b'7' => {
                self.horn_pair(ns, ne, c, up)
                    || (ns..ne)
                        .find(|&i| matches!(self.ch[i].c, b'u' | b'o'))
                        .is_some_and(|i| self.toggle_mark(i, Mark::Horn, c, up))
            }
            b'8' => (ns..ne).find(|&i| self.ch[i].c == b'a').is_some_and(|i| self.toggle_mark(i, Mark::Breve, c, up)),
            b'9' => self.stroke(c, up),
            _ => false,
        }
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
        let (ns, ne, valid) = self.parse();
        if self.literal || !valid && !self.no_spell {
            return false;
        }
        let tone = self.tone_of(c);
        if tone > 0 {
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
            return true;
        }
        if self.vni {
            return self.vni_key(ns, ne, c, up);
        }
        match c {
            b'z' => self.clear_tone(),
            b'a' | b'e' | b'o' => self.circ(ns, ne, c, up),
            b'w' => self.w(ns, ne, up),
            b'd' => self.stroke(c, up),
            _ => false,
        }
    }

    pub fn key(&mut self, wc: char) -> Option<Edit> {
        let digit = wc.is_ascii_digit();
        let (c, up) = match wc {
            'A'..='Z' => (wc.to_ascii_lowercase() as u8, true),
            'a'..='z' => (wc as u8, false),
            '0'..='9' if self.vni => (wc as u8, false),
            _ => {
                self.break_word();
                return None;
            }
        };
        let full = self.ch.len() >= MAX_CHARS - 1;
        if digit && (self.dead || full) {
            self.digit(wc);
            return None;
        }
        if self.dead {
            return None;
        }
        if full {
            self.dead = true;
            self.gap = 0;
            return None;
        }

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
