use std::ptr::null_mut;
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM};
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows_sys::Win32::System::ProcessStatus::K32EnumProcesses;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumChildWindows, GetWindowThreadProcessId};
use windows_sys::core::BOOL;

use crate::sys::{class_of, file_name};

pub struct Process(HANDLE);

impl Process {
    pub fn open(pid: u32) -> Option<Self> {
        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        (!h.is_null()).then_some(Self(h))
    }

    pub fn current() -> Self {
        Self(unsafe { GetCurrentProcess() })
    }

    pub fn exe_path(&self) -> Option<String> {
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(self.0, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len) };
        (ok != 0).then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }

    pub fn exe_name(&self) -> Option<String> {
        self.exe_path().map(|p| file_name(&p).to_owned())
    }

    pub fn elevated(&self) -> Option<bool> {
        let mut tok = null_mut();
        if unsafe { OpenProcessToken(self.0, TOKEN_QUERY, &mut tok) } == 0 {
            return None;
        }
        let mut te = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut n = 0;
        let size = size_of::<TOKEN_ELEVATION>() as u32;
        let ok = unsafe { GetTokenInformation(tok, TokenElevation, (&raw mut te).cast(), size, &mut n) };
        unsafe { CloseHandle(tok) };
        (ok != 0).then_some(te.TokenIsElevated != 0)
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

pub fn is_elevated() -> bool {
    static ELEVATED: OnceLock<bool> = OnceLock::new();
    *ELEVATED.get_or_init(|| Process::current().elevated() == Some(true))
}

pub fn current_pid() -> u32 {
    unsafe { GetCurrentProcessId() }
}

extern "system" fn find_app_child(w: HWND, lp: LPARAM) -> BOOL {
    let pids = unsafe { &mut *(lp as *mut [u32; 2]) };
    let mut p = 0;
    unsafe { GetWindowThreadProcessId(w, &mut p) };
    if p == 0 || p == pids[0] {
        return 1;
    }
    pids[1] = p;
    0
}

pub fn window_pid(w: HWND) -> u32 {
    let mut pids = [0u32; 2];
    unsafe { GetWindowThreadProcessId(w, &mut pids[0]) };
    if class_of(w) == "ApplicationFrameWindow" {
        unsafe { EnumChildWindows(w, Some(find_app_child), (&raw mut pids) as LPARAM) };
        if pids[1] != 0 {
            return pids[1];
        }
    }
    pids[0]
}

pub fn exe_path_of_window(w: HWND) -> Option<String> {
    let pid = window_pid(w);
    if pid == 0 || pid == current_pid() {
        return None;
    }
    Process::open(pid)?.exe_path()
}

pub fn running() -> Vec<String> {
    let mut pids = vec![0u32; 4096];
    let mut used = 0;
    if unsafe { K32EnumProcesses(pids.as_mut_ptr(), (pids.len() * 4) as u32, &mut used) } == 0 {
        return Vec::new();
    }
    let own = current_pid();
    let pids = pids[..used as usize / 4].iter().filter(|&&p| p != 0 && p != own);
    let mut names: Vec<String> = pids.filter_map(|&p| Process::open(p)?.exe_name()).map(|n| n.to_lowercase()).collect();
    names.sort();
    names.dedup();
    names
}
