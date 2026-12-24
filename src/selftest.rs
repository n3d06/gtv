use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryW};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::w;

use crate::input::engine::{OPT_CLIPBOARD, SETTINGS};
use crate::input::{clip, emit, hook};
use crate::log::log;
use crate::ui::window::{set_text, text_of};

const CASES: [(&str, &str); 11] = [
    ("tieengs vieetj", "tiếng việt"),
    ("Vieetj Nam", "Việt Nam"),
    ("hoaf binhf", "hoà bình"),
    ("nguowif dduowngf quoocs", "người đường quốc"),
    ("vieetj<t", "việt"),
    ("dduwowngf<<", "đườ"),
    ("tieengs<<<<<<", ""),
    ("ass aaa ddd", "as aa dd"),
    ("class fix", "class fix"),
    ("TIEENGS VIEETJ", "TIẾNG VIỆT"),
    ("Tooi yeeu tieengs Vieetj Nam lawms", "Tôi yêu tiếng Việt Nam lắm"),
];

fn pump_for(ms: u32) {
    let end = unsafe { GetTickCount() }.wrapping_add(ms);
    loop {
        let left = end.wrapping_sub(unsafe { GetTickCount() }) as i32;
        if left <= 0 {
            break;
        }
        unsafe {
            MsgWaitForMultipleObjects(0, null(), 0, left as u32, QS_ALLINPUT);
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

fn input(vk: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    }
}

fn send(ins: &[INPUT]) {
    unsafe { SendInput(ins.len() as u32, ins.as_ptr(), size_of::<INPUT>() as i32) };
}

fn type_keys(s: &str, burst: bool) {
    let mut all = Vec::new();
    for c in s.bytes() {
        let vk = match c {
            b'<' => VK_BACK,
            b' ' => VK_SPACE,
            _ => c.to_ascii_uppercase() as u16,
        };
        let shift = c.is_ascii_uppercase();
        let mut ins = Vec::new();
        if shift {
            ins.push(input(VK_LSHIFT, 0));
        }
        ins.extend([input(vk, 0), input(vk, KEYEVENTF_KEYUP)]);
        if shift {
            ins.push(input(VK_LSHIFT, KEYEVENTF_KEYUP));
        }
        if burst { all.extend(ins) } else { send(&ins) }
    }
    if !all.is_empty() {
        send(&all);
    }
}

fn has_focus(wnd: HWND) -> bool {
    let ok = unsafe { GetForegroundWindow() } == wnd;
    if !ok {
        log!("SAI: mất focus, dừng để không gõ nhầm vào app khác");
    }
    ok
}

fn run_cases(wnd: HWND, ctl: HWND, name: &str, burst: bool) -> usize {
    let how = if burst { "gõ dồn 1 lần SendInput" } else { "từng phím" };
    let mut fails = 0;
    for (keys, want) in CASES {
        if !has_focus(wnd) {
            return 100;
        }
        unsafe { SetFocus(ctl) };
        set_text(ctl, "");
        type_keys(" ", burst); // kết thúc từ cũ trong engine
        pump_for(100);
        set_text(ctl, "");
        type_keys(keys, burst);
        pump_for(400);
        let got = text_of(ctl);
        if got != want {
            fails += 1;
            log!("SAI  [{name}, {how}] {keys} -> \"{got}\", mong đợi \"{want}\"");
        }
    }
    log!("{name}, {how}: {}/{} đạt", CASES.len() - fails, CASES.len());
    fails
}

/// Gửi qua clipboard: chữ đúng, và nội dung clipboard của người dùng còn nguyên.
fn check_clipboard(wnd: HWND, ctl: HWND) -> usize {
    let Some(before) = clip::snapshot() else {
        log!("bỏ qua clipboard: nội dung đang có không sao lưu được");
        return 0;
    };
    SETTINGS.set_options(OPT_CLIPBOARD);
    let mut fails = run_cases(wnd, ctl, "clipboard", false) + run_cases(wnd, ctl, "clipboard", true);
    SETTINGS.set_options(0);
    pump_for(1000);
    let after = clip::snapshot().unwrap_or_default();
    let lost: Vec<u32> = before.iter().filter(|x| !after.contains(x)).map(|x| x.0).collect();
    if !lost.is_empty() || before.is_empty() && after.iter().any(|x| x.0 == 13) {
        log!("SAI  clipboard bị đổi, mất định dạng {lost:?}");
        fails += 1;
    }
    log!("clipboard: {} định dạng, còn nguyên {}", before.len(), before.len() - lost.len());
    fails
}

fn check_pause(wnd: HWND, ctl: HWND) -> usize {
    hook::pause(true);
    pump_for(100);
    if !has_focus(wnd) {
        hook::pause(false);
        return 100;
    }
    unsafe { SetFocus(ctl) };
    set_text(ctl, "");
    type_keys("vieetj", false);
    pump_for(300);
    let got = text_of(ctl);
    hook::pause(false);
    pump_for(100);
    if got == "vieetj" {
        return 0;
    }
    log!("SAI  gỡ hook mà chữ vẫn bị đổi: \"{got}\"");
    1
}

pub fn run() -> i32 {
    unsafe {
        LoadLibraryW(w!("msftedit.dll"));
        let inst = GetModuleHandleW(null());
        let class = w!("GtvSelftest");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(DefWindowProcW),
            hInstance: inst,
            lpszClassName: class,
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
        let wnd = CreateWindowExW(
            WS_EX_TOPMOST,
            class,
            w!("gotiengviet selftest"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            200,
            200,
            520,
            140,
            null_mut(),
            null_mut(),
            inst,
            null(),
        );
        let style = WS_CHILD | WS_VISIBLE | WS_BORDER | (ES_LEFT | ES_AUTOHSCROLL) as u32;
        let edit = CreateWindowExW(0, w!("EDIT"), w!(""), style, 10, 10, 480, 28, wnd, null_mut(), inst, null());
        let rich = CreateWindowExW(0, w!("RICHEDIT50W"), w!(""), style, 10, 50, 480, 28, wnd, null_mut(), inst, null());
        SetForegroundWindow(wnd);
        SetFocus(edit);
        pump_for(300);
        if GetForegroundWindow() != wnd {
            log!("SAI: không lấy được focus cho cửa sổ thử, dừng để không gõ nhầm vào app khác");
            return 2;
        }

        let mut fails = check_pause(wnd, edit);
        for burst in [false, true] {
            fails += run_cases(wnd, edit, "EDIT", burst);
        }
        fails += check_clipboard(wnd, edit);
        if rich.is_null() {
            log!("bỏ qua RichEdit: không tạo được control");
        } else {
            for burst in [false, true] {
                fails += run_cases(wnd, rich, "RichEdit", burst);
            }
        }
        DestroyWindow(wnd);

        pump_for(300);
        let (sent, seen) = (emit::sent_events(), hook::skipped_self());
        log!("sự kiện đã phát: {sent}, hook thấy và bỏ qua: {seen}");
        if sent != seen {
            fails += 1;
        }
        log!("{}", if fails > 0 { "selftest SAI" } else { "selftest ĐẠT" });
        (fails > 0) as i32
    }
}
