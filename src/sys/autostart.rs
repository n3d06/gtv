//! Khởi động cùng Windows: quyền thường dùng khóa HKCU\...\Run; quyền admin dùng task
//! "highest privileges" vì khóa Run không nâng quyền được. Task tạo từ XML để tắt các mặc
//! định không hợp: không chạy khi dùng pin, tự dừng sau 3 ngày, ưu tiên thấp.

use std::fs;
use std::io::{Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;

use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
use windows_sys::Win32::System::SystemInformation::GetWindowsDirectoryW;
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};
use windows_sys::core::{PCWSTR, w};

use crate::sys::registry::{self, APP_KEY};
use crate::sys::{process, wide};

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("gotiengviet");
const ADMIN_TASK: PCWSTR = w!("AdminTask");
/// Chạy theo lịch khởi động: thấy bản khác đang chạy thì lặng lẽ thoát, không mở bảng điều khiển.
pub const AUTOSTART_ARG: &str = "--autostart";

fn exe_path() -> Option<String> {
    std::env::current_exe().ok().map(|p| p.to_string_lossy().into_owned())
}

/// Thư mục Windows hỏi từ hệ thống, không qua biến môi trường: đường dẫn này chạy với quyền admin.
fn windows_dir(file: &str) -> String {
    let mut buf = [0u16; 260];
    let n = unsafe { GetWindowsDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    String::from_utf16_lossy(&buf[..n.min(buf.len())]) + "\\" + file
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

/// Chạy `file` qua ShellExecute; `wait` thì chờ xong và trả `true` nếu mã thoát là 0.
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

/// "runas": đang admin thì không hiện UAC, đang quyền thường thì Windows hỏi.
fn schtasks(args: &str) -> bool {
    shell(w!("runas"), &windows_dir("System32\\schtasks.exe"), args, SW_HIDE, true)
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn task_xml() -> Option<Vec<u8>> {
    let cmd = xml_escape(&exe_path()?);
    let user = std::env::var("USERNAME").ok()?;
    let user = xml_escape(&match std::env::var("USERDOMAIN") {
        Ok(d) => format!("{d}\\{user}"),
        Err(_) => user,
    });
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

/// File nằm trong %TEMP%, chương trình quyền thường nào cũng ghi được, mà schtasks đọc nó
/// với quyền admin. Nên ghi xong thì mở lại chỉ cho đọc (không ai sửa được nữa), đọc lại
/// cho chắc nội dung vẫn là của mình, rồi mới chạy schtasks.
fn task_create() -> bool {
    let Some(xml) = task_xml() else { return false };
    let file = std::env::temp_dir().join("gotiengviet-task.xml");
    let ok =
        write_and_lock(&file, &xml, || schtasks(&format!("/Create /TN gotiengviet /F /XML \"{}\"", file.display())));
    let _ = fs::remove_file(&file);
    if ok {
        task_mark(true);
    }
    ok
}

fn write_and_lock(file: &Path, data: &[u8], run: impl FnOnce() -> bool) -> bool {
    let written = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .share_mode(0)
        .open(file)
        .and_then(|mut f| f.write_all(data));
    if written.is_err() {
        return false;
    }
    let Ok(mut f) = fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(file) else {
        return false;
    };
    let mut back = Vec::new();
    f.read_to_end(&mut back).is_ok() && back == data && run()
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
    if process::is_elevated() && run_key_exists() && task_create() {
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

/// Nhờ explorer.exe chạy exe để bản mới không thừa hưởng quyền admin.
pub fn relaunch_normal() -> bool {
    exe_path()
        .is_some_and(|p| shell(w!("open"), &windows_dir("explorer.exe"), &format!("\"{p}\""), SW_SHOWNORMAL, false))
}
