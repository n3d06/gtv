use std::fs;
use std::path::Path;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{CloseHandle, S_OK, WAIT_OBJECT_0};
use windows_sys::Win32::Security::Authentication::Identity::{GetUserNameExW, NameSamCompatible};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{
    FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    SHGetKnownFolderPath, ShellExecuteExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};
use windows_sys::core::{GUID, PCWSTR, w};

use crate::sys::registry::{self, APP_KEY};
use crate::sys::{process, wide, windows_dir};

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("gotiengviet");
const ADMIN_TASK: PCWSTR = w!("AdminTask");
pub const AUTOSTART_ARG: &str = "--autostart";

fn exe_path() -> Option<String> {
    std::env::current_exe().ok().map(|p| p.to_string_lossy().into_owned())
}

fn known_folder(id: &GUID) -> Option<String> {
    let mut p = null_mut();
    let ok = unsafe { SHGetKnownFolderPath(id, 0, null_mut(), &mut p) } == S_OK;
    let dir = ok.then(|| unsafe {
        let n = (0..).take_while(|&i| *p.add(i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    });
    unsafe { CoTaskMemFree(p.cast()) }; // lỗi cũng phải giải phóng
    dir
}

fn inside(exe: &str, dirs: &[String]) -> bool {
    let exe = exe.to_lowercase();
    !exe.contains("..") && dirs.iter().any(|d| exe.starts_with(&(d.to_lowercase() + "\\")))
}

/// Task admin không hỏi UAC: exe ngoài Program Files thì ai cũng thay được để mượn quyền.
fn protected_exe() -> Option<String> {
    let dirs: Vec<String> = [FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86].iter().filter_map(known_folder).collect();
    exe_path().filter(|exe| inside(exe, &dirs))
}

/// "TENMAY\ten" lấy từ token, không qua biến môi trường USERNAME mà quyền thường sửa được.
fn user_name() -> Option<String> {
    let mut buf = [0u16; 512];
    let mut n = buf.len() as u32;
    unsafe { GetUserNameExW(NameSamCompatible, buf.as_mut_ptr(), &mut n) }
        .then(|| String::from_utf16_lossy(&buf[..n as usize]))
}

fn run_key_exists() -> bool {
    registry::exists(RUN_KEY, NAME)
}

fn run_key_set(on: bool) {
    match exe_path() {
        Some(p) if on => registry::set_string(RUN_KEY, NAME, &format!("\"{p}\" {AUTOSTART_ARG}")),
        _ => registry::delete(RUN_KEY, NAME),
    }
}

/// Tự ghi cờ trong HKCU: quyền thường không đọc tin cậy được danh sách task.
fn task_exists() -> bool {
    registry::get_dword(APP_KEY, ADMIN_TASK).is_some_and(|v| v != 0)
}

fn task_mark(on: bool) {
    if on { registry::set_dword(APP_KEY, ADMIN_TASK, 1) } else { registry::delete(APP_KEY, ADMIN_TASK) }
}

fn shell(verb: PCWSTR, file: &str, args: &str, show: i32, wait: bool) -> bool {
    let file = wide(file);
    let args = wide(args);
    let mut sei: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    sei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    sei.fMask = SEE_MASK_NOASYNC | if wait { SEE_MASK_NOCLOSEPROCESS } else { 0 };
    sei.lpVerb = verb;
    sei.lpFile = file.as_ptr();
    sei.lpParameters = args.as_ptr();
    sei.nShow = show;
    unsafe {
        if ShellExecuteExW(&mut sei) == 0 {
            return false;
        }
        if !wait {
            return true;
        }
        if sei.hProcess.is_null() {
            return false;
        }
        let mut code = 1;
        if WaitForSingleObject(sei.hProcess, 15000) == WAIT_OBJECT_0 {
            GetExitCodeProcess(sei.hProcess, &mut code);
        }
        CloseHandle(sei.hProcess);
        code == 0
    }
}

fn schtasks(args: &str) -> bool {
    shell(w!("runas"), &windows_dir("System32\\schtasks.exe"), args, SW_HIDE, true)
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn task_xml(exe: &str) -> Option<Vec<u8>> {
    let cmd = xml_escape(exe);
    let user = xml_escape(&user_name()?);
    let xml = format!(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-16\"?>\r\n\
         <Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\r\n\
         <RegistrationInfo><Description>Bộ gõ tiếng Việt gotiengviet (quyền admin)</Description></RegistrationInfo>\r\n\
         <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>\r\n\
         <Principals><Principal id=\"Author\"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType>\
         <RunLevel>HighestAvailable</RunLevel></Principal></Principals>\r\n\
         <Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\
         <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\
         <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\
         <ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>4</Priority></Settings>\r\n\
         <Actions Context=\"Author\"><Exec><Command>{cmd}</Command><Arguments>{AUTOSTART_ARG}</Arguments></Exec></Actions>\r\n</Task>\r\n"
    );
    Some(xml.encode_utf16().flat_map(u16::to_le_bytes).collect())
}

/// XML ghi cạnh exe, không ở %TEMP% mà quyền thường trỏ đi chỗ khác được.
fn task_create() -> bool {
    let Some(exe) = protected_exe() else { return false };
    let Some(xml) = task_xml(&exe) else { return false };
    let file = Path::new(&exe).with_file_name("gotiengviet-task.xml");
    let ok =
        fs::write(&file, &xml).is_ok() && schtasks(&format!("/Create /TN gotiengviet /F /XML \"{}\"", file.display()));
    let _ = fs::remove_file(&file);
    if ok {
        task_mark(true);
    }
    ok
}

fn task_delete() -> bool {
    let ok = schtasks("/Delete /TN gotiengviet /F");
    if ok {
        task_mark(false);
    }
    ok
}

pub fn enabled() -> bool {
    run_key_exists() || task_exists()
}

pub fn set(on: bool) {
    if !on {
        run_key_set(false);
        if task_exists() {
            task_delete();
        }
    } else if process::is_elevated() && task_create() {
        run_key_set(false);
    } else {
        run_key_set(true);
    }
}

pub fn on_start() {
    if !process::is_elevated() {
        return;
    }
    if protected_exe().is_none() {
        before_unelevate();
    } else if run_key_exists() && task_create() {
        run_key_set(false);
    }
}

pub fn before_unelevate() {
    if task_exists() && task_delete() {
        run_key_set(true);
    }
}

pub fn relaunch_elevated() -> bool {
    exe_path().is_some_and(|p| shell(w!("runas"), &p, "", SW_SHOWNORMAL, false))
}

/// Giữ nguyên quyền đang có.
pub fn relaunch_same() -> bool {
    exe_path().is_some_and(|p| shell(w!("open"), &p, "", SW_SHOWNORMAL, false))
}

/// Nhờ explorer.exe chạy exe để bản mới không thừa hưởng quyền admin.
pub fn relaunch_normal() -> bool {
    exe_path()
        .is_some_and(|p| shell(w!("open"), &windows_dir("explorer.exe"), &format!("\"{p}\""), SW_SHOWNORMAL, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_lookups() {
        let pf = known_folder(&FOLDERID_ProgramFiles).unwrap();
        assert!(pf.to_lowercase().ends_with("program files"), "{pf}");
        assert!(user_name().is_some_and(|u| u.contains('\\')));
        assert!(protected_exe().is_none(), "exe test nằm trong target, không phải Program Files");
    }

    #[test]
    fn only_program_files() {
        let dirs = [r"C:\Program Files".to_owned(), r"C:\Program Files (x86)".to_owned()];
        let yes = [r"C:\Program Files\gotiengviet\gotiengviet.exe", r"c:\program files (x86)\g\a.exe"];
        let no = [
            r"C:\Users\a\AppData\Local\Programs\gotiengviet\gotiengviet.exe",
            r"C:\Program Files Evil\a.exe",
            r"C:\Program Files\..\Users\a\a.exe",
            r"D:\Program Files\a.exe",
        ];
        for exe in yes {
            assert!(inside(exe, &dirs), "{exe}");
        }
        for exe in no {
            assert!(!inside(exe, &dirs), "{exe}");
        }
    }
}
