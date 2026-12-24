use std::ptr::null_mut;
use std::thread::sleep;
use std::time::Duration;

use windows_sys::Win32::Foundation::GlobalFree;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowThreadProcessId, SMTO_ABORTIFHUNG, SMTO_BLOCK, SendMessageTimeoutW, WM_NULL,
};
use windows_sys::core::w;

use crate::input::engine;
use crate::sys::wide;

const CF_BITMAP: u32 = 2;
const CF_DIB: u32 = 8;
const CF_PALETTE: u32 = 9;
const CF_UNICODETEXT: u32 = 13;
const CF_DIBV5: u32 = 17;
const MAX_BYTES: usize = 4 << 20;
const MAX_CHARS: usize = 5000;

pub type Formats = Vec<(u32, Vec<u8>)>;

#[derive(Default)]
pub struct Clip {
    saved: Option<(Formats, u32)>,
    refused: Option<u32>,
}

struct Open;

impl Open {
    fn new() -> Option<Self> {
        for _ in 0..5 {
            if unsafe { OpenClipboard(engine::notify_window()) } != 0 {
                return Some(Self);
            }
            sleep(Duration::from_millis(5));
        }
        None
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

fn owner_responds() -> bool {
    unsafe {
        let owner = GetClipboardOwner();
        let mut result = 0;
        owner.is_null()
            || GetWindowThreadProcessId(owner, null_mut()) == 0
            || SendMessageTimeoutW(owner, WM_NULL, 0, 0, SMTO_ABORTIFHUNG | SMTO_BLOCK, 50, &mut result) != 0
    }
}

fn is_ole(format: u32) -> bool {
    let mut buf = [0u16; 32];
    let n = unsafe { GetClipboardFormatNameW(format, buf.as_mut_ptr(), buf.len() as i32) }.max(0) as usize;
    matches!(String::from_utf16_lossy(&buf[..n]).as_str(), "DataObject" | "Ole Private Data")
}

/// None nếu có định dạng không chép lại được (metafile của Office, dữ liệu quá lớn): khi đó không được đụng vào.
fn read_all(_: &Open) -> Option<Formats> {
    let mut all = Formats::new();
    let (mut format, mut total, mut dib, mut bitmap) = (0, 0, false, false);
    loop {
        format = unsafe { EnumClipboardFormats(format) };
        match format {
            0 => break,
            CF_BITMAP | CF_PALETTE => {
                bitmap = true;
                continue;
            }
            3 | 14 | 0x80..=0x8E | 0x200..=0x3FF => return None,
            _ if format >= 0xC000 && is_ole(format) => continue,
            _ => {}
        }
        dib |= format == CF_DIB || format == CF_DIBV5;
        unsafe {
            let h = GetClipboardData(format);
            if h.is_null() {
                return None;
            }
            let size = GlobalSize(h);
            total += size;
            let p = GlobalLock(h);
            if p.is_null() || total > MAX_BYTES {
                GlobalUnlock(h);
                return None;
            }
            all.push((format, std::slice::from_raw_parts(p as *const u8, size).to_vec()));
            GlobalUnlock(h);
        }
    }
    (dib || !bitmap).then_some(all)
}

fn put(format: u32, data: &[u8]) -> bool {
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, data.len().max(1));
        if h.is_null() {
            return false;
        }
        let p = GlobalLock(h) as *mut u8;
        let ok = !p.is_null() && {
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            GlobalUnlock(h);
            !SetClipboardData(format, h).is_null()
        };
        if !ok {
            GlobalFree(h);
        }
        ok
    }
}

fn write_all(_: &Open, all: &[(u32, Vec<u8>)]) -> bool {
    unsafe { EmptyClipboard() };
    let ok = all.iter().fold(true, |ok, (f, d)| put(*f, d) && ok);
    if !all.is_empty() {
        for name in [w!("CanIncludeInClipboardHistory"), w!("ExcludeClipboardContentFromMonitorProcessing")] {
            put(unsafe { RegisterClipboardFormatW(name) }, &[0; 4]);
        }
    }
    ok
}

fn decode(data: &[u8]) -> String {
    let units = data.as_chunks().0.iter().map(|&b| u16::from_le_bytes(b)).take_while(|&u| u != 0);
    let chars = char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER));
    chars.filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).take(MAX_CHARS).collect()
}

fn read_text() -> Option<String> {
    let open = Open::new()?;
    if !owner_responds() {
        return None;
    }
    read(&open, CF_UNICODETEXT, decode)
}

/// Đoạn người dùng đã chép, để chuyển mã.
#[derive(Default, PartialEq)]
pub struct Copied {
    pub text: String,
    pub html: Option<Vec<u8>>,
    pub rtf: Option<Vec<u8>>,
}

fn rich_formats() -> [u32; 2] {
    [w!("HTML Format"), w!("Rich Text Format")].map(|name| unsafe { RegisterClipboardFormatW(name) })
}

pub fn copied() -> Option<Copied> {
    let open = Open::new()?;
    if !owner_responds() {
        return None;
    }
    let units = |data: Vec<u8>| data.as_chunks().0.iter().map(|&b| u16::from_le_bytes(b)).collect::<Vec<_>>();
    let text = units(read(&open, CF_UNICODETEXT, <[u8]>::to_vec)?);
    let text = String::from_utf16_lossy(text.split(|&u| u == 0).next()?);
    let [html, rtf] = rich_formats().map(|f| read(&open, f, <[u8]>::to_vec));
    (!text.is_empty()).then_some(Copied { text, html, rtf })
}

fn bytes_of(text: &str) -> Vec<u8> {
    wide(text).iter().flat_map(|u| u.to_le_bytes()).collect()
}

pub fn copy(new: &Copied) -> bool {
    let Some(_open) = Open::new() else { return false };
    unsafe { EmptyClipboard() };
    let rich = rich_formats().into_iter().zip([&new.html, &new.rtf]);
    let ok = rich.fold(true, |ok, (f, data)| data.as_ref().is_none_or(|d| put(f, &[d, &[0][..]].concat())) && ok);
    put(CF_UNICODETEXT, &bytes_of(&new.text)) && ok
}

/// Số này đổi mỗi khi nội dung clipboard đổi.
pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

fn read<T>(_: &Open, format: u32, get: impl Fn(&[u8]) -> T) -> Option<T> {
    unsafe {
        let h = GetClipboardData(format);
        let p = if h.is_null() { null_mut() } else { GlobalLock(h) };
        if p.is_null() {
            return None;
        }
        let data = get(std::slice::from_raw_parts(p as *const u8, GlobalSize(h)));
        GlobalUnlock(h);
        Some(data)
    }
}

impl Clip {
    /// Chữ người dùng đã chép, kể cả khi clipboard đang bị mượn để dán.
    pub fn text(&self) -> String {
        match &self.saved {
            Some((old, seq)) if *seq == unsafe { GetClipboardSequenceNumber() } => {
                old.iter().find(|(f, _)| *f == CF_UNICODETEXT).map(|(_, d)| decode(d)).unwrap_or_default()
            }
            _ => read_text().unwrap_or_default(),
        }
    }

    pub fn borrowed(&self) -> bool {
        self.saved.is_some()
    }

    pub fn set(&mut self, text: &str) -> bool {
        let seq = unsafe { GetClipboardSequenceNumber() };
        if self.refused == Some(seq) {
            return false;
        }
        let ok = self.replace(text);
        self.refused = (!ok).then_some(seq);
        ok
    }

    fn replace(&mut self, text: &str) -> bool {
        let Some(open) = Open::new() else { return false };
        let old = match self.saved.take() {
            Some((old, seq)) if seq == unsafe { GetClipboardSequenceNumber() } => old,
            _ if !owner_responds() => return false,
            _ => match read_all(&open) {
                Some(all) => all,
                None => return false,
            },
        };
        let ok = write_all(&open, &[(CF_UNICODETEXT, bytes_of(text))]);
        if !ok {
            write_all(&open, &old);
            return false;
        }
        drop(open);
        self.saved = Some((old, unsafe { GetClipboardSequenceNumber() }));
        true
    }

    pub fn give_back(&mut self) {
        let Some((old, seq)) = self.saved.take() else { return };
        if seq != unsafe { GetClipboardSequenceNumber() } {
            return;
        }
        match Open::new() {
            Some(open) => {
                write_all(&open, &old);
            }
            None => self.saved = Some((old, seq)),
        }
    }
}

pub fn snapshot() -> Option<Formats> {
    read_all(&Open::new()?)
}
