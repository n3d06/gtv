use std::ptr::null;
use std::time::{SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows_sys::Win32::Globalization::{GetDateFormatEx, GetTimeFormatEx};
use windows_sys::Win32::System::Com::CoCreateGuid;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Time::FileTimeToSystemTime;
use windows_sys::core::GUID;

use crate::data::macros;
use crate::data::vars::{DAY, Date, Source, days};
use crate::input::clip::Clip;
use crate::sys::{registry, wide};

const EPOCH_1601: i64 = 11644473600;

pub struct System<'a>(pub &'a Clip);

fn formatted(call: impl Fn(*mut u16, i32) -> i32) -> String {
    let mut buf = [0u16; 128];
    let n = call(buf.as_mut_ptr(), buf.len() as i32).max(1) as usize;
    String::from_utf16_lossy(&buf[..n - 1])
}

fn system_time(secs: i64) -> SYSTEMTIME {
    let ticks = ((secs + EPOCH_1601) * 10_000_000) as u64;
    let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let mut st = unsafe { std::mem::zeroed() };
    unsafe { FileTimeToSystemTime(&ft, &mut st) };
    st
}

impl Source for System<'_> {
    fn now(&self) -> (i64, i64) {
        let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
        unsafe { GetLocalTime(&mut t) };
        let day = days(Date { year: t.wYear as i64, month: t.wMonth as i64, day: t.wDay as i64 });
        let local = day * DAY + t.wHour as i64 * 3600 + t.wMinute as i64 * 60 + t.wSecond as i64;
        let utc = SystemTime::now().duration_since(UNIX_EPOCH).map_or(local, |d| d.as_secs() as i64);
        // Hai lần hỏi giờ có thể lệch nhau một giây; múi giờ luôn chẵn phút.
        (local, local - (local - utc + 30).div_euclid(60) * 60)
    }

    fn date(&self, d: Date) -> String {
        let st = system_time(days(d) * DAY);
        formatted(|buf, n| unsafe { GetDateFormatEx(null(), 0, &st, null(), buf, n, null()) })
    }

    fn time(&self, secs: i64) -> String {
        let st = system_time(secs);
        formatted(|buf, n| unsafe { GetTimeFormatEx(null(), 0, &st, null(), buf, n) })
    }

    fn clipboard(&self) -> String {
        self.0.text()
    }

    fn count(&mut self, key: &str) -> u32 {
        let name = wide(&key.to_lowercase());
        let n = registry::get_dword(registry::COUNTERS, name.as_ptr()).unwrap_or(0).wrapping_add(1);
        registry::set_dword(registry::COUNTERS, name.as_ptr(), n);
        n
    }

    fn find_macro(&self, key: &str) -> Option<(String, String)> {
        macros::get(key).map(|m| (m.key, m.value))
    }

    fn guid(&self) -> [u8; 16] {
        let mut g = GUID::from_u128(0);
        unsafe { CoCreateGuid(&mut g) };
        let mut out = [0; 16];
        out[..4].copy_from_slice(&g.data1.to_be_bytes());
        out[4..6].copy_from_slice(&g.data2.to_be_bytes());
        out[6..8].copy_from_slice(&g.data3.to_be_bytes());
        out[8..].copy_from_slice(&g.data4);
        out
    }

    fn env(&self, name: &str) -> String {
        std::env::var(name).unwrap_or_default()
    }
}
