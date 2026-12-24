use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
use windows_sys::Win32::System::Diagnostics::Debug::Beep;
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::{PCSTR, PCWSTR, w};

use crate::data::{exclude, macros};
use crate::input::engine::{
    self, FUNC_DEFAULT, OPT_AUTO_UPDATE, OPT_DEFAULT, OPT_MACRO, OPT_NO_EXCLUDE, OPT_SHOW_PANEL, RESTORE_DEFAULT,
    SETTINGS, WM_GTV_FUNC, WM_GTV_STATE,
};
use crate::input::hook;
use crate::sys::registry::{self, APP_KEY};
use crate::sys::update::{self, State, WM_GTV_UPDATE};
use crate::sys::{autostart, process, wide, windows_dir};
use crate::ui::list_editor::{self, Kind};
use crate::ui::settings;
use crate::ui::window::{self, Slot};

const WM_TRAY: u32 = WM_APP + 1;
const WM_GTV_SHOW: u32 = WM_APP + 5;
const CLASS: PCWSTR = w!("GotiengvietTray");
const ID_TOGGLE: usize = 1;
const ID_SETTINGS: usize = 2;
const ID_EXIT: usize = 3;
const TIMER_TRIM_ONCE: usize = 1;
const TIMER_TRIM: usize = 2;
const TIMER_FILES: usize = 3;
const TIMER_UPDATE: usize = 4;
const TIMER_ICON: usize = 5;
const UPDATE_FIRST_MS: u32 = 30 * 1000;
const UPDATE_PERIOD_MS: u32 = 24 * 60 * 60 * 1000;
const SS: i32 = 4;

static WND: Slot = Slot::new();
static ICON_V: Slot = Slot::new();
static ICON_E: Slot = Slot::new();
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static SWITCHING: AtomicBool = AtomicBool::new(false);
static SOUND: AtomicBool = AtomicBool::new(true);
static EXCLUDED: AtomicBool = AtomicBool::new(false);
static AUTO_CHECK: AtomicBool = AtomicBool::new(false);
static NOTIFIED: Mutex<String> = Mutex::new(String::new());

const HOTKEY: PCWSTR = w!("Hotkey");
const SOUND_VALUE: PCWSTR = w!("Sound");
const FUNC: PCWSTR = w!("FuncKeys");
const RESTORE: PCWSTR = w!("RestoreKey");
const OPTIONS: PCWSTR = w!("Options");
const REOPEN_SETTINGS: PCWSTR = w!("ReopenSettings");

fn wnd() -> HWND {
    WND.get()
}

fn trim() {
    unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
}

fn make_dib(dc: HDC, w: i32, bits: &mut *mut u32) -> HBITMAP {
    let mut bi: BITMAPINFO = unsafe { std::mem::zeroed() };
    bi.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: -w,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..unsafe { std::mem::zeroed() }
    };
    unsafe { CreateDIBSection(dc, &bi, DIB_RGB_COLORS, (bits as *mut *mut u32).cast(), null_mut(), 0) }
}

fn make_icon(letter: char, rgb: u32) -> HICON {
    unsafe {
        let sz = GetSystemMetrics(SM_CXSMICON).min(64);
        let big = sz * SS;
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return null_mut();
        }
        let (mut bbits, mut bits) = (null_mut(), null_mut());
        let bigbmp = make_dib(dc, big, &mut bbits);
        let color = make_dib(dc, sz, &mut bits);
        let zeros = [0u8; 8 * 64];
        let mask = CreateBitmap(sz, sz, 1, 1, zeros.as_ptr().cast());
        let mut icon = null_mut();
        if !bigbmp.is_null() && !color.is_null() && !mask.is_null() {
            let old = SelectObject(dc, bigbmp);
            let mut r = RECT { left: 0, top: 0, right: big, bottom: big };
            let font = CreateFontW(
                -big,
                0,
                0,
                0,
                FW_BOLD as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                ANTIALIASED_QUALITY as u32,
                0,
                w!("Segoe UI"),
            );
            let pen = CreatePen(PS_SOLID, (SS * sz / 16).max(1), 0xFFFFFF);
            let oldf = SelectObject(dc, font);
            let oldp = SelectObject(dc, pen);
            SetBkMode(dc, TRANSPARENT as i32);
            BeginPath(dc);
            let mut ch = [letter as u16];
            DrawTextW(dc, ch.as_mut_ptr(), 1, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
            EndPath(dc);
            StrokePath(dc);
            GdiFlush();
            SelectObject(dc, oldp);
            SelectObject(dc, oldf);
            DeleteObject(pen);
            DeleteObject(font);
            SelectObject(dc, old);

            let src = std::slice::from_raw_parts(bbits, (big * big) as usize);
            let dst = std::slice::from_raw_parts_mut(bits, (sz * sz) as usize);
            for y in 0..sz {
                for x in 0..sz {
                    let sum: u32 = (0..SS)
                        .flat_map(|dy| (0..SS).map(move |dx| ((y * SS + dy) * big + x * SS + dx) as usize))
                        .map(|i| src[i] & 0xFF)
                        .sum();
                    dst[(y * sz + x) as usize] = (sum / (SS * SS) as u32) << 24 | rgb;
                }
            }
            let ii = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
            icon = CreateIconIndirect(&ii);
        }
        for b in [bigbmp, color, mask] {
            if !b.is_null() {
                DeleteObject(b);
            }
        }
        DeleteDC(dc);
        icon
    }
}

fn taskbar_is_light() -> bool {
    registry::get_dword(window::PERSONALIZE, w!("SystemUsesLightTheme")).is_some_and(|v| v != 0)
}

fn make_icons() {
    let rgb = if taskbar_is_light() { 0 } else { 0xFFFFFF };
    for (slot, letter) in [(&ICON_V, 'V'), (&ICON_E, 'E')] {
        let old = slot.set(make_icon(letter, rgb));
        if !old.is_null() {
            unsafe { DestroyIcon(old) };
        }
    }
}

fn copy_str(dst: &mut [u16], s: &str) {
    let n = dst.len() - 1;
    for (d, c) in dst.iter_mut().zip(s.encode_utf16().take(n).chain([0])) {
        *d = c;
    }
}

fn icon_data() -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: wnd(),
        uID: 1,
        uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
        uCallbackMessage: WM_TRAY,
        ..unsafe { std::mem::zeroed() }
    }
}

fn update_icon(msg: NOTIFY_ICON_MESSAGE) -> bool {
    let on = SETTINGS.enabled();
    let excluded = EXCLUDED.load(Relaxed);
    let mut n = icon_data();
    n.hIcon = if on && !excluded { ICON_V.get() } else { ICON_E.get() };
    let admin = if process::is_elevated() { " (admin)" } else { "" };
    let tip = if excluded {
        format!("gotiengviet{admin}: Tiếng Anh (app loại trừ)")
    } else {
        format!(
            "gotiengviet{admin}: {} ({} để {})",
            if on { "Tiếng Việt" } else { "Tiếng Anh" },
            SETTINGS.hotkey_name(),
            if on { "tắt" } else { "bật" }
        )
    };
    copy_str(&mut n.szTip, &tip);
    unsafe { Shell_NotifyIconW(msg, &n) != 0 }
}

/// Lúc khởi động taskbar có thể chưa sẵn sàng; NIM_ADD có thể báo lỗi dù đã thêm.
fn add_icon() {
    unsafe {
        if update_icon(NIM_MODIFY) || update_icon(NIM_ADD) {
            KillTimer(wnd(), TIMER_ICON);
        } else {
            SetTimer(wnd(), TIMER_ICON, 2000, None);
        }
    }
}

fn play_toggle(on: bool) {
    if !sound() {
        return;
    }
    let path = windows_dir(if on { "Media\\Speech On.wav" } else { "Media\\Speech Off.wav" });
    let p = wide(&path);
    let played = std::path::Path::new(&path).exists()
        && unsafe { PlaySoundW(p.as_ptr(), null_mut(), SND_FILENAME | SND_ASYNC | SND_NODEFAULT) } != 0;
    if !played {
        unsafe { Beep(if on { 1000 } else { 500 }, 70) };
    }
}

fn load_settings() {
    if let Some(hk) = registry::get_dword(APP_KEY, HOTKEY) {
        SETTINGS.set_hotkey(hk);
    }
    SETTINGS.set_restore(registry::get_dword(APP_KEY, RESTORE).unwrap_or(RESTORE_DEFAULT));
    SETTINGS.set_func(registry::get_dword(APP_KEY, FUNC).unwrap_or(FUNC_DEFAULT));
    SOUND.store(registry::get_dword(APP_KEY, SOUND_VALUE).is_none_or(|v| v != 0), Relaxed);
    SETTINGS.set_options(registry::get_dword(APP_KEY, OPTIONS).unwrap_or(OPT_DEFAULT));
}

pub fn sound() -> bool {
    SOUND.load(Relaxed)
}

pub fn set_sound(on: bool) {
    SOUND.store(on, Relaxed);
    registry::set_dword(APP_KEY, SOUND_VALUE, on as u32);
}

pub fn set_hotkey(hk: u32) {
    SETTINGS.set_hotkey(hk);
    registry::set_dword(APP_KEY, HOTKEY, SETTINGS.hotkey());
    update_icon(NIM_MODIFY);
}

pub fn set_options(opts: u32) {
    SETTINGS.set_options(opts);
    registry::set_dword(APP_KEY, OPTIONS, SETTINGS.options());
    check_foreground(); // có thể vừa đổi mục loại trừ
}

pub fn set_restore(hk: u32) {
    SETTINGS.set_restore(hk);
    registry::set_dword(APP_KEY, RESTORE, hk);
}

pub fn set_func(v: u32) {
    SETTINGS.set_func(v);
    registry::set_dword(APP_KEY, FUNC, SETTINGS.func());
}

pub fn switch_admin() {
    SWITCHING.store(true, Relaxed);
    // Bản mới mở lại bảng điều khiển. Báo qua registry vì chạy qua explorer thì không truyền được tham số.
    registry::set_dword(APP_KEY, REOPEN_SETTINGS, 1);
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    let ok = if process::is_elevated() {
        autostart::before_unelevate();
        autostart::relaunch_normal()
    } else {
        autostart::relaunch_elevated()
    };
    if ok {
        quit();
    } else {
        registry::delete(APP_KEY, REOPEN_SETTINGS);
        SWITCHING.store(false, Relaxed);
    }
}

pub fn show_running() -> bool {
    let w = unsafe { FindWindowW(CLASS, null()) };
    let mut shown = 0;
    !w.is_null()
        && unsafe {
            AllowSetForegroundWindow(ASFW_ANY);
            SendMessageTimeoutW(w, WM_GTV_SHOW, 0, 0, SMTO_ABORTIFHUNG, 2000, &mut shown)
        } != 0
        && shown == 1
}

pub fn check_update() {
    AUTO_CHECK.store(false, Relaxed);
    update::check(wnd());
    settings::refresh();
}

pub fn quit() {
    unsafe { DestroyWindow(wnd()) };
}

fn check_foreground() {
    let exe = process::exe_of_window(unsafe { GetForegroundWindow() });
    let ex = SETTINGS.options() & OPT_NO_EXCLUDE == 0 && exe.is_some_and(|e| exclude::has(&e));
    hook::pause(ex);
    if EXCLUDED.swap(ex, Relaxed) != ex {
        update_icon(NIM_MODIFY);
    }
}

/// Nạp lại file danh sách bị sửa ngoài app, cả trong cửa sổ danh sách đang mở để lần lưu sau không ghi đè.
pub fn reload_files() {
    let ex = exclude::reload_if_changed();
    let mac = macros::reload_if_changed();
    if ex {
        list_editor::reload(Kind::Exclude);
        check_foreground();
    }
    if mac {
        list_editor::reload(Kind::Macro);
    }
    if ex || mac {
        settings::refresh();
    }
}

extern "system" fn on_foreground(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    check_foreground();
}

fn notify_update() {
    let latest = update::latest();
    let mut notified = NOTIFIED.lock().unwrap();
    if !AUTO_CHECK.load(Relaxed) || update::state() != State::Newer || *notified == latest {
        return;
    }
    let mut n = icon_data();
    n.uFlags = NIF_INFO;
    n.dwInfoFlags = NIIF_INFO;
    copy_str(&mut n.szInfoTitle, "gotiengviet");
    copy_str(&mut n.szInfo, &format!("Có bản mới {latest}. Bấm để tải."));
    *notified = latest;
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &n) };
}

fn auto_check_update() {
    if SETTINGS.options() & OPT_AUTO_UPDATE == 0 || update::is_dev() {
        return;
    }
    AUTO_CHECK.store(true, Relaxed);
    update::check(wnd());
}

/// uxtheme ordinal 135 (SetPreferredAppMode) và 136 (FlushMenuThemes), không có API công khai.
fn apply_menu_theme() {
    type SetMode = unsafe extern "system" fn(i32) -> i32;
    type Flush = unsafe extern "system" fn();
    type Proc = unsafe extern "system" fn() -> isize;
    static FNS: OnceLock<Option<(SetMode, Option<Flush>)>> = OnceLock::new();
    let fns = FNS.get_or_init(|| unsafe {
        let ux = LoadLibraryExW(w!("uxtheme.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if ux.is_null() {
            return None;
        }
        let set = GetProcAddress(ux, 135 as PCSTR)?;
        let flush = GetProcAddress(ux, 136 as PCSTR);
        Some((std::mem::transmute::<Proc, SetMode>(set), flush.map(|f| std::mem::transmute::<Proc, Flush>(f))))
    });
    if let Some((set, flush)) = fns {
        unsafe {
            set(if taskbar_is_light() { 3 } else { 2 });
            if let Some(f) = flush {
                f();
            }
        }
    }
}

fn show_menu() {
    apply_menu_theme();
    unsafe {
        let m = CreatePopupMenu();
        if m.is_null() {
            return;
        }
        let toggle = wide(&format!("Gõ tiếng Việt\t{}", SETTINGS.hotkey_name()));
        let checked = if SETTINGS.enabled() { MF_CHECKED } else { 0 };
        AppendMenuW(m, MF_STRING | checked, ID_TOGGLE, toggle.as_ptr());
        AppendMenuW(m, MF_STRING, ID_SETTINGS, w!("Bảng điều khiển"));
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        AppendMenuW(m, MF_STRING, ID_EXIT, w!("Thoát"));
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(wnd());
        let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, pt.x, pt.y, 0, wnd(), null());
        PostMessageW(wnd(), WM_NULL, 0, 0);
        DestroyMenu(m);
        match cmd as usize {
            ID_TOGGLE => SETTINGS.toggle(),
            ID_SETTINGS => return settings::show(),
            ID_EXIT => return quit(),
            _ => {}
        }
    }
    trim();
}

fn on_func_key(n: usize) {
    match n {
        1 | 2 if SETTINGS.enabled() != (n == 1) => SETTINGS.toggle(),
        5 => settings::show(),
        8 => list_editor::show(Kind::Macro, settings::hwnd()),
        9 | 11 => {
            set_options(SETTINGS.options() ^ if n == 9 { OPT_MACRO } else { OPT_NO_EXCLUDE });
            settings::refresh();
        }
        12 => check_foreground(), // cài lại hook, bỏ từ đang gõ
        _ => {}
    }
}

extern "system" fn wnd_proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY => match lp as u32 {
            WM_LBUTTONUP => SETTINGS.toggle(),
            WM_RBUTTONUP => show_menu(),
            NIN_BALLOONUSERCLICK => update::open_page(),
            _ => {}
        },
        WM_GTV_UPDATE => {
            settings::refresh();
            notify_update();
        }
        WM_GTV_STATE => {
            update_icon(NIM_MODIFY);
            settings::refresh();
            play_toggle(SETTINGS.enabled());
        }
        WM_GTV_FUNC => on_func_key(wp),
        WM_SETTINGCHANGE if window::is_color_change(lp) => {
            make_icons();
            update_icon(NIM_MODIFY);
        }
        WM_TIMER => match wp {
            TIMER_FILES => reload_files(),
            TIMER_ICON => add_icon(),
            TIMER_UPDATE => {
                unsafe { SetTimer(w, TIMER_UPDATE, UPDATE_PERIOD_MS, None) };
                auto_check_update();
            }
            _ => {
                if wp == TIMER_TRIM_ONCE {
                    unsafe { KillTimer(w, TIMER_TRIM_ONCE) };
                }
                trim();
            }
        },
        WM_GTV_SHOW if !SWITCHING.load(Relaxed) => {
            settings::show();
            return 1;
        }
        WM_DESTROY => unsafe {
            Shell_NotifyIconW(NIM_DELETE, &icon_data());
            PostQuitMessage(0);
        },
        // Explorer khởi động lại.
        _ if msg != 0 && msg == TASKBAR_CREATED.load(Relaxed) => add_icon(),
        _ => return unsafe { DefWindowProcW(w, msg, wp, lp) },
    }
    0
}

pub fn run(manual: bool) -> bool {
    autostart::on_start();
    load_settings();
    make_icons();
    unsafe {
        TASKBAR_CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Relaxed);
        let inst = GetModuleHandleW(null());
        let wc = WNDCLASSW { lpfnWndProc: Some(wnd_proc), hInstance: inst, lpszClassName: CLASS, ..std::mem::zeroed() };
        if RegisterClassW(&wc) == 0 {
            return false;
        }
        // Cửa sổ ẩn thường, không phải message-only, để nhận được TaskbarCreated.
        let w = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASS,
            w!("gotiengviet"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            inst,
            null(),
        );
        if w.is_null() {
            return false;
        }
        WND.set(w);
        // Bản admin vẫn nhận TaskbarCreated từ Explorer quyền thường.
        ChangeWindowMessageFilterEx(w, TASKBAR_CREATED.load(Relaxed), MSGFLT_ALLOW, null_mut());
        ChangeWindowMessageFilterEx(w, WM_GTV_SHOW, MSGFLT_ALLOW, null_mut());
        engine::set_notify(w);
        add_icon();
        SetTimer(w, TIMER_TRIM_ONCE, 3000, None);
        SetTimer(w, TIMER_TRIM, 60 * 1000, None);
        SetTimer(w, TIMER_FILES, 3000, None);
        SetTimer(w, TIMER_UPDATE, UPDATE_FIRST_MS, None);
        let fg_hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            null_mut(),
            Some(on_foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        check_foreground();
        let reopen = registry::exists(APP_KEY, REOPEN_SETTINGS);
        registry::delete(APP_KEY, REOPEN_SETTINGS);
        if reopen && manual || SETTINGS.options() & OPT_SHOW_PANEL != 0 {
            settings::show();
        }

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if settings::dialog_message(&msg) {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if !fg_hook.is_null() {
            UnhookWinEvent(fg_hook);
        }
        engine::set_notify(null_mut());
        if IsWindow(wnd()) != 0 {
            DestroyWindow(wnd()); // thoát bằng Ctrl+C vẫn gỡ icon
        }
    }
    true
}
