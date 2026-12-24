//! Mỗi kiểu gõ là một bảng "phím -> hành động". Chữ cái ghi bằng chữ thường.

use std::sync::{Mutex, RwLock};

use crate::data::list_file::{self, ListFile};
use crate::input::telex::Mark;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Act {
    #[default]
    None,
    /// 0 là xóa dấu.
    Tone(u8),
    /// Mũ cho a, e, o.
    Circ,
    CircOf(u8),
    /// Móc hoặc trăng cho u, o, a.
    Hook,
    /// Móc cho u, o.
    Horn,
    HornOf(u8),
    Breve,
    Stroke,
    /// Như Hook, đứng riêng thì thành ư.
    W,
    /// Như W, trừ đầu từ.
    W2,
    Escape,
    Letter(u8, Mark, bool),
}

#[derive(Clone, Copy, PartialEq)]
pub struct Keys([Act; 128]);

impl Keys {
    const fn with(mut self, list: &[(u8, Act)]) -> Self {
        let mut i = 0;
        while i < list.len() {
            self.0[list[i].0 as usize] = list[i].1;
            i += 1;
        }
        self
    }

    pub fn get(&self, key: u8) -> Act {
        self.0.get(key as usize).copied().unwrap_or_default()
    }

    pub fn set(&mut self, key: char, act: Act) {
        if can_map(key) {
            self.0[key.to_ascii_lowercase() as usize] = act;
        }
    }

    pub fn list(&self) -> impl Iterator<Item = (char, Act)> {
        (0..128u8).map(|k| (k as char, self.get(k))).filter(|(_, a)| *a != Act::None)
    }
}

pub fn can_map(key: char) -> bool {
    key.is_ascii_graphic()
}

pub const EMPTY: Keys = Keys([Act::None; 128]);
pub const TELEX_SIMPLE: Keys = EMPTY.with(&[
    (b'z', Act::Tone(0)),
    (b's', Act::Tone(1)),
    (b'f', Act::Tone(2)),
    (b'r', Act::Tone(3)),
    (b'x', Act::Tone(4)),
    (b'j', Act::Tone(5)),
    (b'w', Act::Hook),
    (b'a', Act::CircOf(b'a')),
    (b'e', Act::CircOf(b'e')),
    (b'o', Act::CircOf(b'o')),
    (b'd', Act::Stroke),
]);
pub const TELEX: Keys = TELEX_SIMPLE.with(&[(b'w', Act::W)]);
const TELEX_SIMPLE_2: Keys = TELEX_SIMPLE.with(&[(b'w', Act::W2)]);
const VNI_KEYS: [(u8, Act); 10] = [
    (b'0', Act::Tone(0)),
    (b'1', Act::Tone(1)),
    (b'2', Act::Tone(2)),
    (b'3', Act::Tone(3)),
    (b'4', Act::Tone(4)),
    (b'5', Act::Tone(5)),
    (b'6', Act::Circ),
    (b'7', Act::Horn),
    (b'8', Act::Breve),
    (b'9', Act::Stroke),
];
pub const VNI: Keys = EMPTY.with(&VNI_KEYS);
pub const TELEX_VNI: Keys = TELEX.with(&VNI_KEYS);
pub const VIQR: Keys = EMPTY.with(&[
    (b'0', Act::Tone(0)),
    (b'\'', Act::Tone(1)),
    (b'`', Act::Tone(2)),
    (b'?', Act::Tone(3)),
    (b'~', Act::Tone(4)),
    (b'.', Act::Tone(5)),
    (b'^', Act::Circ),
    (b'+', Act::Horn),
    (b'*', Act::Horn),
    (b'(', Act::Breve),
    (b'd', Act::Stroke),
    (b'\\', Act::Escape),
]);
const MICROSOFT: Keys = EMPTY.with(&[
    (b'5', Act::Tone(2)),
    (b'%', Act::Tone(2)),
    (b'6', Act::Tone(3)),
    (b'^', Act::Tone(3)),
    (b'7', Act::Tone(4)),
    (b'&', Act::Tone(4)),
    (b'8', Act::Tone(1)),
    (b'*', Act::Tone(1)),
    (b'9', Act::Tone(5)),
    (b'(', Act::Tone(5)),
    (b'1', Act::Letter(b'a', Mark::Breve, false)),
    (b'!', Act::Letter(b'a', Mark::Breve, true)),
    (b'2', Act::Letter(b'a', Mark::Circ, false)),
    (b'@', Act::Letter(b'a', Mark::Circ, true)),
    (b'3', Act::Letter(b'e', Mark::Circ, false)),
    (b'#', Act::Letter(b'e', Mark::Circ, true)),
    (b'4', Act::Letter(b'o', Mark::Circ, false)),
    (b'$', Act::Letter(b'o', Mark::Circ, true)),
    (b'0', Act::Letter(b'd', Mark::Stroke, false)),
    (b')', Act::Letter(b'd', Mark::Stroke, true)),
    (b'[', Act::Letter(b'u', Mark::Horn, false)),
    (b'{', Act::Letter(b'u', Mark::Horn, true)),
    (b']', Act::Letter(b'o', Mark::Horn, false)),
    (b'}', Act::Letter(b'o', Mark::Horn, true)),
]);

pub const CUSTOM: usize = 7;
pub const NAMES: [&str; 8] = [
    "Telex",
    "VNI",
    "VIQR",
    "Microsoft VI Layout",
    "Telex đơn giản",
    "Telex đơn giản 2",
    "Telex + VNI",
    "Tự định nghĩa",
];

pub fn keys(method: usize) -> Keys {
    match method {
        0 => TELEX,
        1 => VNI,
        2 => VIQR,
        3 => MICROSOFT,
        5 => TELEX_SIMPLE_2,
        6 => TELEX_VNI,
        CUSTOM => custom(),
        _ => TELEX_SIMPLE,
    }
}

/// Tên trong method.txt giống tên của EVKey.
pub const ACTIONS: [(Act, &str, &str); 33] = [
    (Act::Tone(1), "DAU_SAC", "Dấu sắc"),
    (Act::Tone(2), "DAU_HUYEN", "Dấu huyền"),
    (Act::Tone(3), "DAU_HOI", "Dấu hỏi"),
    (Act::Tone(4), "DAU_NGA", "Dấu ngã"),
    (Act::Tone(5), "DAU_NANG", "Dấu nặng"),
    (Act::Tone(0), "XOA_DAU", "Xóa dấu"),
    (Act::Circ, "DAU_MU_CHUNG_AEO", "Dấu mũ: a, e, o thành â, ê, ô"),
    (Act::CircOf(b'a'), "DAU_MU_A", "Dấu mũ: a thành â"),
    (Act::CircOf(b'e'), "DAU_MU_E", "Dấu mũ: e thành ê"),
    (Act::CircOf(b'o'), "DAU_MU_O", "Dấu mũ: o thành ô"),
    (Act::Hook, "DAU_MOC_RAU_AUO", "Dấu móc: a, u, o thành ă, ư, ơ"),
    (Act::W, "TELEX_W", "Dấu móc: a, u, o thành ă, ư, ơ, hoặc là chữ ư"),
    (Act::W2, "TELEX_W_2", "Như trên, nhưng không thành ư ở đầu từ"),
    (Act::Horn, "DAU_RAU_KEP_UO", "Dấu móc: u, o thành ư, ơ"),
    (Act::HornOf(b'u'), "DAU_RAU_U", "Dấu móc: u thành ư"),
    (Act::HornOf(b'o'), "DAU_RAU_O", "Dấu móc: o thành ơ"),
    (Act::Breve, "DAU_CHU_A(", "Dấu trăng: a thành ă"),
    (Act::Stroke, "DAU_CHU_D", "Gạch ngang: d thành đ"),
    (Act::Escape, "THOAT", "Không bỏ dấu cho phím kế tiếp"),
    (Act::Letter(b'a', Mark::Breve, false), "CHU_A(_THUONG", "Chữ ă"),
    (Act::Letter(b'a', Mark::Circ, false), "CHU_A^_THUONG", "Chữ â"),
    (Act::Letter(b'd', Mark::Stroke, false), "CHU_D_THUONG", "Chữ đ"),
    (Act::Letter(b'e', Mark::Circ, false), "CHU_E^_THUONG", "Chữ ê"),
    (Act::Letter(b'o', Mark::Circ, false), "CHU_O^_THUONG", "Chữ ô"),
    (Act::Letter(b'o', Mark::Horn, false), "CHU_O+_THUONG", "Chữ ơ"),
    (Act::Letter(b'u', Mark::Horn, false), "CHU_U+_THUONG", "Chữ ư"),
    (Act::Letter(b'a', Mark::Breve, true), "CHU_A(_HOA", "Chữ Ă"),
    (Act::Letter(b'a', Mark::Circ, true), "CHU_A^_HOA", "Chữ Â"),
    (Act::Letter(b'd', Mark::Stroke, true), "CHU_D_HOA", "Chữ Đ"),
    (Act::Letter(b'e', Mark::Circ, true), "CHU_E^_HOA", "Chữ Ê"),
    (Act::Letter(b'o', Mark::Circ, true), "CHU_O^_HOA", "Chữ Ô"),
    (Act::Letter(b'o', Mark::Horn, true), "CHU_O+_HOA", "Chữ Ơ"),
    (Act::Letter(b'u', Mark::Horn, true), "CHU_U+_HOA", "Chữ Ư"),
];

const HEADER: &str = "# Kiểu gõ tự định nghĩa: mỗi dòng một phím, dạng HÀNH_ĐỘNG = phím\r\n";

static USER: RwLock<Keys> = RwLock::new(TELEX);
static FILE: Mutex<Option<ListFile>> = Mutex::new(None);

fn parse(text: &str) -> Keys {
    let mut keys = EMPTY;
    for line in list_file::lines(text) {
        let Some((name, key)) = line.split_once('=') else { continue };
        let mut key = key.trim().chars();
        if let (Some(k), None) = (key.next(), key.next())
            && let Some(a) = ACTIONS.iter().find(|a| a.1 == name.trim())
        {
            keys.set(k, a.0);
        }
    }
    if keys == EMPTY { TELEX } else { keys }
}

fn write(keys: &Keys) -> String {
    let name = |act| ACTIONS.iter().find(|a| a.0 == act).map(|a| a.1);
    keys.list().filter_map(|(k, a)| Some(format!("{} = {k}\r\n", name(a)?))).collect()
}

pub fn custom() -> Keys {
    *USER.read().unwrap()
}

fn load(f: &ListFile) {
    *USER.write().unwrap() = parse(&f.read());
}

pub fn init() {
    let f = ListFile::new("method.txt");
    load(&f);
    *FILE.lock().unwrap() = Some(f);
}

pub fn reload_if_changed() {
    if let Some(f) = FILE.lock().unwrap().as_mut()
        && f.changed()
    {
        load(f);
    }
}

pub fn save(keys: &Keys) -> bool {
    let mut file = FILE.lock().unwrap();
    let Some(f) = file.as_mut() else { return false };
    let ok = f.write(HEADER, &write(keys));
    load(f);
    ok
}

#[cfg(test)]
mod tests;
