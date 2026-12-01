//! Lõi gõ Telex và VNI, không phụ thuộc Windows.

pub const MAX_CHARS: usize = 32;
const MAX_GAP: u8 = 8;

/// Thứ tự dấu: không, sắc, huyền, hỏi, ngã, nặng.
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
/// Nguyên âm theo chữ gốc, bỏ qua mũ/móc (ie gồm cả iê, ua gồm cả ưa).
const NUCLEI: &[&str] = &[
    "a", "e", "i", "o", "u", "y", "ai", "ao", "au", "ay", "eo", "eu", "ia", "ie", "iu", "oa", "oe", "oi", "ua", "ue",
    "ui", "uo", "uu", "uy", "ye", "ieu", "oai", "oay", "oeo", "uay", "uoi", "uou", "uya", "uye", "uyu", "yeu",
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
    /// Chữ gốc a..z, hoặc chữ số VNI giữ lại khi hủy dấu.
    c: u8,
    mark: Mark,
    up: bool,
    /// ư sinh từ phím w đứng riêng.
    from_w: bool,
}

/// Xóa `backspaces` ký tự cuối rồi gõ `text`.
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
    ch: Vec<Ch>,
    tone: usize,
    dead: bool,
    /// Từ vừa kết thúc: xóa hết dấu cách phía sau thì sửa tiếp được.
    prev: Vec<Ch>,
    prev_tone: usize,
    gap: u8,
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
        Self::default()
    }

    /// Bỏ cả từ đang gõ và từ trước.
    pub fn reset(&mut self) {
        self.ch.clear();
        self.tone = 0;
        self.dead = false;
        self.gap = 0;
    }

    /// Từ đang gõ, nếu có và chưa tràn.
    pub fn word(&self) -> Option<String> {
        (!self.dead && !self.ch.is_empty()).then(|| self.render().into_iter().collect())
    }

    /// Kết thúc từ bằng một ký tự vừa chèn (dấu cách, dấu câu).
    pub fn break_word(&mut self) {
        if self.dead {
            self.reset();
            return;
        }
        if !self.ch.is_empty() {
            std::mem::swap(&mut self.prev, &mut self.ch);
            self.prev_tone = self.tone;
            self.gap = 1;
        } else if self.gap > 0 {
            self.gap = if self.gap < MAX_GAP { self.gap + 1 } else { 0 };
        }
        self.ch.clear();
        self.tone = 0;
    }

    /// Âm đầu, nguyên âm [ns, ne), âm cuối; `valid` nếu là âm tiết (đang gõ) hợp lệ.
    fn parse(&self) -> (usize, usize, bool) {
        let ch = &self.ch;
        let letters = |a: usize, b: usize| ch[a..b].iter().map(|x| x.c);
        let mut ns = ch.iter().take_while(|x| !is_vowel(x.c)).count();
        if ns == 1 && ch.len() > 2 && is_vowel(ch[2].c) && matches!((ch[0].c, ch[1].c), (b'q', b'u') | (b'g', b'i')) {
            ns = 2;
        }
        let ne = ns + ch[ns..].iter().take_while(|x| is_vowel(x.c)).count();
        let valid = in_set(letters(0, ns), INITIALS)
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
        // Có âm cuối thì dấu ở nguyên âm thứ hai: hoàn, toán, huỳnh.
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

    /// Gõ lại đúng phím thì hủy và giữ phím đó như chữ thường (a66 → a6).
    fn toggle_mark(&mut self, i: usize, mark: Mark, c: u8, up: bool) -> bool {
        if self.ch[i].mark == mark {
            self.ch[i].mark = Mark::None;
            self.append(c, up);
        } else {
            self.ch[i].mark = mark;
        }
        true
    }

    /// uo → ươ cùng lúc; gõ lần nữa thì hủy.
    fn horn_pair(&mut self, ns: usize, ne: usize, c: u8, up: bool) -> bool {
        let Some(i) = (ns + 1..ne).find(|&i| self.ch[i - 1].c == b'u' && self.ch[i].c == b'o') else {
            return false;
        };
        let both = self.ch[i - 1].mark == Mark::Horn && self.ch[i].mark == Mark::Horn;
        let mark = if both { Mark::None } else { Mark::Horn };
        self.ch[i - 1].mark = mark;
        self.ch[i].mark = mark;
        if both {
            self.append(c, up);
        }
        true
    }

    /// aa → â, ee → ê, oo → ô; gõ lần nữa thì hủy.
    fn circ(&mut self, ns: usize, ne: usize, c: u8, up: bool) -> bool {
        // Thêm chữ này vào cuối vẫn là vần hợp lệ (oe + o → oeo) thì để là chữ thường.
        if ne == self.ch.len() && ne - ns < 3 && in_set(self.ch[ns..ne].iter().map(|x| x.c).chain([c]), NUCLEI) {
            return false;
        }
        let Some(i) = (ns..ne).rev().find(|&i| self.ch[i].c == c) else {
            return false;
        };
        if self.ch[i].mark == Mark::Circ {
            self.ch[i].mark = Mark::None;
            self.append(c, up);
        } else {
            self.ch[i].mark = Mark::Circ;
        }
        true
    }

    fn w_target(&self, ns: usize, ne: usize) -> Option<usize> {
        if ne - ns >= 2 && self.ch[ns].c == b'o' && self.ch[ns + 1].c == b'a' {
            return Some(ns + 1);
        }
        b"uoa".iter().find_map(|&c| (ns..ne).find(|&i| self.ch[i].c == c))
    }

    /// aw → ă, ow → ơ, uw → ư, uow → ươ, w đứng riêng → ư; gõ lần nữa thì hủy.
    fn w(&mut self, ns: usize, ne: usize, up: bool) -> bool {
        if ne == ns {
            if !self.w_alone {
                return false;
            }
            self.ch.push(Ch { c: b'u', mark: Mark::Horn, up, from_w: true });
            return true;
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

    /// VNI: 0 xóa dấu thanh, 6 mũ, 7 móc (uo7 → ươ), 8 trăng, 9 đ.
    fn vni_key(&mut self, ns: usize, ne: usize, c: u8, up: bool) -> bool {
        match c {
            b'0' => self.clear_tone(),
            b'6' => {
                let Some(i) = (ns..ne).rev().find(|&i| matches!(self.ch[i].c, b'a' | b'e' | b'o')) else {
                    return false;
                };
                if self.ch[i].c == b'o' && i > ns && self.ch[i - 1].c == b'u' && self.ch[i - 1].mark == Mark::Horn {
                    self.ch[i - 1].mark = Mark::None; // ươ6 → uô
                }
                self.toggle_mark(i, Mark::Circ, c, up)
            }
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

    /// Như Unikey: d gõ ở đâu trong từ cũng đổi d đầu từ thành đ (did → đi).
    fn stroke(&mut self, c: u8, up: bool) -> bool {
        self.ch.first().is_some_and(|x| x.c == b'd') && self.toggle_mark(0, Mark::Stroke, c, up)
    }

    fn clear_tone(&mut self) -> bool {
        let had = self.tone > 0;
        self.tone = 0;
        had
    }

    fn apply(&mut self, c: u8, up: bool) -> bool {
        let (ns, ne, valid) = self.parse();
        if !valid {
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
            } else {
                self.tone = tone;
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

    /// `Some`: chặn phím gốc và thực hiện lệnh sửa. `None`: cho phím đi qua.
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
        // Chữ số không làm dấu thì kết thúc từ, như khi gõ Telex.
        if digit && (self.dead || full) {
            self.break_word();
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
                self.break_word();
                return None;
            }
            self.append(c, up);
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
            // Đang xóa dấu cách sau từ trước: xóa hết thì quay lại từ đó.
            if self.gap > 0 {
                self.gap -= 1;
                if self.gap == 0 {
                    self.ch.clone_from(&self.prev);
                    self.tone = self.prev_tone;
                }
            }
            return None;
        }

        let old = self.render();
        // Xóa chữ đang mang dấu thanh thì xóa luôn dấu.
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
        if new.len() + 1 == old.len() && old.starts_with(&new) {
            return None;
        }
        Some(diff(&old, &new))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ô văn bản mô phỏng: áp lệnh sửa của lõi; `false` nếu lõi xóa nhiều hơn ô đang có.
    fn type_key(t: &mut Telex, field: &mut Vec<char>, k: char) -> bool {
        let edit = if k == '<' { t.backspace() } else { t.key(k) };
        match edit {
            Some(e) => {
                if e.backspaces > field.len() {
                    return false;
                }
                field.truncate(field.len() - e.backspaces);
                field.extend(e.text.chars());
            }
            None if k == '<' => {
                field.pop();
            }
            None => field.push(k),
        }
        true
    }

    fn run(input: &str, telex: Telex) -> String {
        let mut t = telex;
        let mut field = Vec::new();
        for k in input.chars() {
            assert!(type_key(&mut t, &mut field, k), "{input}: lệnh xóa vượt quá ô");
        }
        field.into_iter().collect()
    }

    fn check(cases: &[(&str, &str)], make: fn() -> Telex) {
        let bad: Vec<_> = cases
            .iter()
            .filter_map(|&(i, want)| {
                let got = run(i, make());
                (got != want).then(|| format!("{i} -> \"{got}\", mong đợi \"{want}\""))
            })
            .collect();
        assert!(bad.is_empty(), "\n{}", bad.join("\n"));
    }

    #[test]
    fn telex() {
        check(
            &[
                // Biến đổi cơ bản
                ("aa", "â"),
                ("aw", "ă"),
                ("ow", "ơ"),
                ("uw", "ư"),
                ("ee", "ê"),
                ("oo", "ô"),
                ("dd", "đ"),
                ("w", "w"),
                ("as", "á"),
                ("af", "à"),
                ("ar", "ả"),
                ("ax", "ã"),
                ("aj", "ạ"),
                ("asz", "a"),
                ("asf", "à"),
                ("z", "z"),
                ("az", "az"),
                // Gõ lặp để hủy
                ("ass", "as"),
                ("aff", "af"),
                ("aaa", "aa"),
                ("aww", "aw"),
                ("ooo", "oo"),
                ("ddd", "dd"),
                ("ww", "ww"),
                ("uww", "uw"),
                ("asss", "ass"),
                ("awa", "â"),
                // Đặt dấu
                ("quoocs", "quốc"),
                ("tieengs", "tiếng"),
                ("tuooir", "tuổi"),
                ("hoaf", "hoà"),
                ("khoer", "khoẻ"),
                ("thuys", "thuý"),
                ("hoanf", "hoàn"),
                ("toans", "toán"),
                ("huynhf", "huỳnh"),
                ("nguowif", "người"),
                ("dduowngf", "đường"),
                ("dduwowcj", "được"),
                ("vieetj", "việt"),
                ("gias", "giá"),
                ("gif", "gì"),
                ("ginf", "gìn"),
                ("quas", "quá"),
                ("quys", "quý"),
                ("muaw", "mưa"),
                ("muas", "múa"),
                ("mias", "mía"),
                ("cuar", "của"),
                ("quar", "quả"),
                ("giuwax", "giữa"),
                ("hoawcj", "hoặc"),
                ("khuyeen", "khuyên"),
                ("chuyeenj", "chuyện"),
                ("khuyur", "khuỷu"),
                ("ngoaif", "ngoài"),
                ("xoays", "xoáy"),
                ("tw", "tw"),
                ("tuw", "tư"),
                ("www", "www"),
                ("windows", "windows"),
                ("tooi", "tôi"),
                ("toois", "tối"),
                ("muoons", "muốn"),
                ("nghieeng", "nghiêng"),
                ("ddi", "đi"),
                ("yeeu", "yêu"),
                ("yeeus", "yếu"),
                ("huwu", "hưu"),
                ("huwuu", "hưuu"),
                ("thuee", "thuê"),
                ("hueej", "huệ"),
                ("dduwowng", "đương"),
                ("duowng", "dương"),
                ("buwowms", "bướm"),
                ("ruwowuj", "rượu"),
                ("khuyas", "khuýa"),
                ("ngoeof", "ngoèo"),
                ("xooong", "xoong"),
                ("xoong", "xông"),
                ("tuoon", "tuôn"),
                ("khuaay", "khuây"),
                ("quaay", "quây"),
                ("tuaan", "tuân"),
                // Gõ dấu ở cuối hoặc giữa từ
                ("tiengse", "tiếng"),
                ("tieesng", "tiếng"),
                ("tana", "tân"),
                ("nguoiwf", "người"),
                ("dduongwf", "đường"),
                ("did", "đi"),
                ("dongd", "đong"),
                ("duongwfd", "đường"),
                ("dieend", "điên"),
                ("Did", "Đi"),
                ("DID", "ĐI"),
                ("didd", "did"),
                ("dids", "đí"),
                // Chữ hoa
                ("VIEETJ", "VIỆT"),
                ("Vieetj", "Việt"),
                ("DDaay", "Đây"),
                ("Ddi", "Đi"),
                ("AA", "Â"),
                ("Aa", "Â"),
                ("NGUOWIF", "NGƯỜI"),
                ("W", "W"),
                // Kết thúc từ
                ("as as", "á á"),
                ("Vieetj Nam", "Việt Nam"),
                ("tieengs Vieetj.", "tiếng Việt."),
                ("a1s", "a1s"),
                // Tiếng Anh: không biến đổi khi từ không còn hợp lệ
                ("fix", "fix"),
                ("jazz", "jazz"),
                ("class", "class"),
                ("print", "print"),
                // Backspace
                ("tieengs<", "tiến"),
                ("as<", ""),
                ("tas<a", "ta"),
                ("tas<", "t"),
                ("vieetj<<t", "vit"),
                ("vieetj<t", "việt"),
                ("dd<dd", "đ"),
                ("quoocs<", "quố"),
                ("quoocs<<", "qu"),
                ("quoocs<<oocs", "quốc"),
                ("aa<", ""),
                ("ass<", "a"),
                ("hoaf<", "ho"),
                ("tieengs<<<<", "t"),
                ("ab<<<<", ""),
                // Xóa dấu cách để quay lại sửa từ trước
                ("bawts <f", "bằt"),
                ("vieet <j", "việt"),
                ("as  <<s", "as"),
                ("as b<<s", "as"),
                ("tieengs Vieetj<<<<<< <j", "tiện"),
                ("hoa. <<f", "hoà"),
                ("as <a", "ấ"),
                ("as < f", "á f"),
                ("ddi <<<d", "d"),
                ("bawts <<", "bắ"),
            ],
            Telex::new,
        );
    }

    #[test]
    fn old_style() {
        check(
            &[("hoaf", "hòa"), ("khoer", "khỏe"), ("thuys", "thúy"), ("hoafn", "hoàn"), ("tuys", "túy")],
            || Telex { old_style: true, ..Telex::new() },
        );
    }

    #[test]
    fn w_alone() {
        check(&[("w", "ư"), ("ww", "w"), ("tw", "tư"), ("W", "Ư"), ("tws", "tứ")], || Telex {
            w_alone: true,
            ..Telex::new()
        });
    }

    #[test]
    fn vni() {
        check(
            &[
                ("a1", "á"),
                ("a2", "à"),
                ("a3", "ả"),
                ("a4", "ã"),
                ("a5", "ạ"),
                ("a6", "â"),
                ("a8", "ă"),
                ("o6", "ô"),
                ("o7", "ơ"),
                ("u7", "ư"),
                ("e6", "ê"),
                ("d9", "đ"),
                ("a10", "a"),
                ("a11", "a1"),
                ("a66", "a6"),
                ("d99", "d9"),
                ("uo77", "uo7"),
                ("vie65t", "việt"),
                ("viet65", "việt"),
                ("tie61ng", "tiếng"),
                ("nguoi72", "người"),
                ("d9uong72", "đường"),
                ("duong927", "đường"),
                ("qua6n", "quân"),
                ("hoa85c", "hoặc"),
                ("hoa2", "hoà"),
                ("di9", "đi"),
                ("Vie65t Nam", "Việt Nam"),
                ("VIE65T", "VIỆT"),
                ("D9i", "Đi"),
                ("2010", "2010"),
                ("a b1", "a b1"),
                ("as aa dd w", "as aa dd w"),
                ("vie65t<", "việ"),
                ("a1 <2", "à"),
                ("muo76", "muô"),
                ("muo76n1", "muốn"),
                ("u7o6", "uô"),
            ],
            || Telex { vni: true, ..Telex::new() },
        );
    }

    /// Phím ngẫu nhiên: lõi không bao giờ xóa quá ô, và ô luôn kết thúc bằng từ lõi đang giữ.
    fn fuzz(vni: bool) {
        let keys: Vec<char> =
            if vni { "aeiouydqgnhtcmpAEOUD0123456789<<< ." } else { "aeiouydwsfrxjzqgnhtcmpAEOUWDS<<< .1" }
                .chars()
                .collect();
        let mut t = Telex { vni, ..Telex::new() };
        let mut field = Vec::new();
        let mut rng = 12345u32;
        for step in 0..300_000 {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            if field.len() > 4000 {
                field.clear();
                t.reset();
            }
            assert!(type_key(&mut t, &mut field, keys[rng as usize % keys.len()]), "bước {step}");
            assert!(t.ch.len() <= MAX_CHARS, "bước {step}");
            if !t.dead {
                assert!(field.ends_with(&t.render()), "bước {step}");
            }
        }
    }

    #[test]
    fn fuzz_telex() {
        fuzz(false);
    }

    #[test]
    fn fuzz_vni() {
        fuzz(true);
    }
}
