use std::ptr::null_mut;

use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_DWORD, REG_SZ, RRF_RT_ANY, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RegDeleteKeyValueW,
    RegGetValueW, RegSetKeyValueW,
};
use windows_sys::core::{PCWSTR, w};

use crate::sys::wide;

pub const APP_KEY: PCWSTR = w!("Software\\gotiengviet");
pub const COUNTERS: PCWSTR = w!("Software\\gotiengviet\\Counters");

pub fn get_dword(key: PCWSTR, name: PCWSTR) -> Option<u32> {
    let mut v = 0u32;
    let mut n = 4u32;
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, null_mut(), (&raw mut v).cast(), &mut n)
    };
    (r == ERROR_SUCCESS).then_some(v)
}

pub fn get_binary<const N: usize>(key: PCWSTR, name: PCWSTR) -> Option<[u8; N]> {
    let mut v = [0u8; N];
    let mut n = N as u32;
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_BINARY, null_mut(), v.as_mut_ptr().cast(), &mut n)
    };
    (r == ERROR_SUCCESS && n as usize == N).then_some(v)
}

pub fn exists(key: PCWSTR, name: PCWSTR) -> bool {
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_ANY, null_mut(), null_mut(), null_mut()) };
    r == ERROR_SUCCESS
}

pub fn set_dword(key: PCWSTR, name: PCWSTR, v: u32) {
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_DWORD, (&raw const v).cast(), 4) };
}

pub fn set_string(key: PCWSTR, name: PCWSTR, v: &str) {
    let s = wide(v);
    let bytes = (s.len() * 2) as u32;
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_SZ, s.as_ptr().cast(), bytes) };
}

pub fn delete(key: PCWSTR, name: PCWSTR) {
    unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name) };
}
