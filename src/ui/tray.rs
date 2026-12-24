use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
use windows_sys::Win32::System::Diagnostics::Debug::{Beep, MessageBeep};
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::Input::{RAWINPUTDEVICE, RIDEV_INPUTSINK, RegisterRawInputDevices};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::{PCSTR, PCWSTR, w};

use crate::data::{charset, exclude, macros, typed_games};
use crate::input::engine::{
    self, CHARSETS_DEFAULT, FUNC_DEFAULT, OPT_AUTO_UPDATE, OPT_DEFAULT, OPT_GAMES, OPT_MACRO, OPT_NO_EXCLUDE,
    OPT_NO_SPELL, OPT_SHOW_PANEL, Pick, RESTORE_DEFAULT, SETTINGS, WM_GTV_FUNC, WM_GTV_STATE,
};
use crate::input::{hook, methods};
use crate::sys::registry::{self, APP_KEY};
use crate::sys::update::{self, State, WM_GTV_UPDATE};
use crate::sys::{autostart, file_name, games, process, title_of, wide, windows_dir};
use crate::ui::window::{self, Slot};
use crate::ui::{converter, game_list, list_editor, macro_editor, settings};

const WM_TRAY: u32 = WM_APP + 1;
const WM_GTV_SHOW: u32 = WM_APP + 5;
const CLASS: PCWSTR = w!("GotiengvietTray");
const ID_SETTINGS: usize = 1;
const ID_EXIT: usize = 2;
const ID_MACROS: usize = 3;
const ID_SPELL: usize = 4;
const ID_MACRO: usize = 5;
const ID_EXCLUDE: usize = 6;
const ID_CONVERT: usize = 7;
const ID_RESTART: usize = 8;
const ID_RESTART_ADMIN: usize = 9;
const ID_ABOUT: usize = 10;
const ID_CONVERT_CLIPBOARD: usize = 11;
const ID_METHOD: usize = 20;
const ID_CHARSET: usize = 40;
const TIMER_TRIM_ONCE: usize = 1;
const TIMER_TRIM: usize = 2;
const TIMER_FILES: usize = 3;
const TIMER_UPDATE: usize = 4;
const TIMER_ICON: usize = 5;
const TIMER_HOOK: usize = 6;
const HOOK_WAIT_MS: u32 = 300;
const UPDATE_FIRST_MS: u32 = 30 * 1000;
const UPDATE_PERIOD_MS: u32 = 24 * 60 * 60 * 1000;
const SS: i32 = 4;

static WND: Slot = Slot::new();
static ICON_V: Slot = Slot::new();
static ICON_E: Slot = Slot::new();
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static TITLE_HOOK: Slot = Slot::new();
static TITLE_PID: AtomicU32 = AtomicU32::new(0);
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
const CHARSETS: PCWSTR = w!("Charsets");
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

fn outline(dc: HDC) -> Vec<POINT> {
    unsafe {
        let n = GetPath(dc, null_mut(), null_mut(), 0).max(0);
        let mut points = vec![POINT { x: 0, y: 0 }; n as usize];
        let mut kinds = vec![0u8; n as usize];
        GetPath(dc, points.as_mut_ptr(), kinds.as_mut_ptr(), n);
        points
    }
}

/// Phóng chữ cao 14/16 icon và đặt nét vào đúng điểm ảnh cho khỏi nhòe.
fn fit_to_pixels(points: &mut [POINT], sz: i32, line: i32) {
    let range =
        |v: fn(&POINT) -> i32| (points.iter().map(v).min().unwrap_or(0), points.iter().map(v).max().unwrap_or(0));
    let ((x0, x1), (y0, y1)) = (range(|p| p.x), range(|p| p.y));
    let from = (y1 - y0).max(1);
    let to = sz * 7 / 8 - line;
    let left = (sz - line) * from - (x1 - x0) * to;
    let snap = |n: i32, d: i32| (2 * n + d).div_euclid(2 * d) * SS + line * SS / 2;
    for p in points {
        p.x = snap(left + 2 * (p.x - x0) * to, 2 * from);
        p.y = snap((p.y - y0) * to + sz / 16 * from, from);
    }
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
            let font = CreateFontW(
                -big * 4,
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
                w!("Tahoma"),
            );
            let line = (sz / 16).max(1);
            let pen = CreatePen(PS_SOLID, line * SS, 0xFFFFFF);
            let oldf = SelectObject(dc, font);
            let oldp = SelectObject(dc, pen);
            SetBkMode(dc, TRANSPARENT as i32);
            BeginPath(dc);
            TextOutW(dc, 0, 0, &(letter as u16), 1);
            EndPath(dc);
            let mut points = outline(dc);
            fit_to_pixels(&mut points, sz, line);
            let oldb = SelectObject(dc, GetStockObject(NULL_BRUSH));
            Polygon(dc, points.as_ptr(), points.len() as i32);
            SelectObject(dc, oldb);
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
    let tip = if excluded {
        "gotiengviet - Đang tắt vì ứng dụng nằm trong danh sách loại trừ".to_owned()
    } else {
        format!(
            "gotiengviet - Kích để {} bàn phím Tiếng Việt ({})",
            if on { "tắt" } else { "mở" },
            SETTINGS.hotkey_name()
        )
    };
    copy_str(&mut n.szTip, &tip);
    unsafe { Shell_NotifyIconW(msg, &n) != 0 }
}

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
    SETTINGS.set_charsets(registry::get_dword(APP_KEY, CHARSETS).unwrap_or(CHARSETS_DEFAULT));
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
    list_editor::refresh();
    check_foreground();
}

pub fn set_charsets(v: u32) {
    SETTINGS.set_charsets(v);
    registry::set_dword(APP_KEY, CHARSETS, v);
}

pub fn set_charset(pick: Pick, cs: usize) {
    SETTINGS.set_charset(pick, cs);
    set_charsets(SETTINGS.charsets());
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
    relaunch(true, || {
        if process::is_elevated() {
            autostart::before_unelevate();
            autostart::relaunch_normal()
        } else {
            autostart::relaunch_elevated()
        }
    });
}

fn relaunch(reopen: bool, start: fn() -> bool) {
    SWITCHING.store(true, Relaxed);
    if reopen {
        registry::set_dword(APP_KEY, REOPEN_SETTINGS, 1);
    }
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    if start() {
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

pub fn on_update() {
    match update::state() {
        State::Newer if update::can_install() => {
            update::install(wnd());
            settings::refresh();
        }
        State::Newer | State::Failed => update::open_page(),
        _ => check_update(),
    }
}

fn check_update() {
    AUTO_CHECK.store(false, Relaxed);
    update::check(wnd());
    settings::refresh();
}

pub fn quit() {
    unsafe { DestroyWindow(wnd()) };
}

/// Theo dõi tiêu đề của đúng một tiến trình; 0 là thôi theo dõi.
fn watch_titles(pid: u32) {
    if TITLE_PID.swap(pid, Relaxed) == pid {
        return;
    }
    unsafe {
        let new = if pid == 0 {
            null_mut()
        } else {
            let event = EVENT_OBJECT_NAMECHANGE;
            SetWinEventHook(event, event, null_mut(), Some(on_title), pid, 0, WINEVENT_OUTOFCONTEXT)
        };
        let old = TITLE_HOOK.set(new);
        if !old.is_null() {
            UnhookWinEvent(old);
        }
    }
}

fn foreground_excluded() -> bool {
    let w = unsafe { GetForegroundWindow() };
    let opts = SETTINGS.options();
    let path = process::exe_path_of_window(w).filter(|_| opts & OPT_NO_EXCLUDE == 0).unwrap_or_default();
    let exe = file_name(&path);
    let mut pid = 0;
    if exclude::has_titles(exe) {
        unsafe { GetWindowThreadProcessId(w, &mut pid) };
    }
    watch_titles(pid);
    exclude::matches(exe, &title_of(w))
        || opts & OPT_GAMES != 0 && !path.is_empty() && !typed_games::has(exe) && games::has(&path)
}

fn set_excluded(ex: bool) {
    hook::pause(ex);
    if EXCLUDED.swap(ex, Relaxed) != ex {
        update_icon(NIM_MODIFY);
    }
}

fn check_foreground() {
    set_excluded(foreground_excluded());
}

/// Tiêu đề có thể đổi liên tục; chỉ cài lại hook khi kết quả khác đi, kẻo mất từ đang gõ.
fn check_title() {
    let ex = foreground_excluded();
    if ex != EXCLUDED.load(Relaxed) {
        set_excluded(ex);
    }
}

pub fn reload_files() {
    let ex = exclude::reload_if_changed();
    let mac = macros::reload_if_changed();
    if ex {
        list_editor::reload();
        check_foreground();
    }
    methods::reload_if_changed();
    if typed_games::reload_if_changed() {
        game_list::reload();
        check_foreground();
    }
    if mac {
        macro_editor::reload();
    }
    if ex || mac {
        settings::refresh();
    }
}

extern "system" fn on_foreground(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    check_foreground();
}

extern "system" fn on_title(_: HWINEVENTHOOK, _: u32, w: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object == OBJID_WINDOW && w == unsafe { GetForegroundWindow() } {
        check_title();
    }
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
    copy_str(
        &mut n.szInfo,
        &format!("Có bản mới {latest}. Bấm để {}.", if update::can_install() { "cập nhật" } else { "tải" }),
    );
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
pub fn apply_menu_theme(dark: bool) {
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
            set(if dark { 2 } else { 3 });
            if let Some(f) = flush {
                f();
            }
        }
    }
}

enum Item {
    Line,
    Cmd(&'static str, usize),
    Off(&'static str),
    Sub(&'static str, &'static [Item]),
}

use Item::{Cmd, Line, Off, Sub};

static MENU: [Item; 20] = [
    Cmd("Chuyển mã", ID_CONVERT),
    Cmd("Chuyển mã Clipboard", ID_CONVERT_CLIPBOARD),
    Cmd("Bảng gõ tắt", ID_MACROS),
    Sub(
        "Lựa chọn khác",
        &[
            Cmd("Bật kiểm tra chính tả", ID_SPELL),
            Cmd("Cho phép gõ tắt", ID_MACRO),
            Cmd("Cho phép loại trừ ứng dụng", ID_EXCLUDE),
        ],
    ),
    Line,
    Cmd("Gõ kiểu Telex", ID_METHOD),
    Cmd("Gõ kiểu VNI", ID_METHOD + 1),
    Sub(
        "Kiểu gõ khác",
        &[
            Cmd("VIQR", ID_METHOD + 2),
            Cmd("Microsoft VI Layout", ID_METHOD + 3),
            Cmd("Telex đơn giản", ID_METHOD + 4),
            Cmd("Telex đơn giản 2", ID_METHOD + 5),
            Cmd("Telex + VNI", ID_METHOD + 6),
            Cmd("Tự định nghĩa", ID_METHOD + 7),
        ],
    ),
    Line,
    Cmd("Unicode", ID_CHARSET),
    Cmd("VNI Windows", ID_CHARSET + 1),
    Cmd("TCVN3 (ABC)", ID_CHARSET + 2),
    Sub(
        "Bảng mã khác",
        &[
            Cmd("Unicode tổ hợp", ID_CHARSET + 3),
            Cmd("UTF-8 Literal", ID_CHARSET + 4),
            Cmd("VIQR", ID_CHARSET + 5),
            Cmd("Vietnamese locale CP 1258", ID_CHARSET + 6),
            Cmd("NCR Decimal", ID_CHARSET + 7),
            Cmd("NCR Hex", ID_CHARSET + 8),
            Cmd("VISCII", ID_CHARSET + 9),
            Cmd("VPS", ID_CHARSET + 10),
            Cmd("BK HCM 1", ID_CHARSET + 11),
            Cmd("BK HCM 2", ID_CHARSET + 12),
            Cmd("Vietware F", ID_CHARSET + 13),
            Cmd("Vietware X", ID_CHARSET + 14),
            Cmd("Unicode C String", ID_CHARSET + 15),
            Cmd("VNU", ID_CHARSET + 16),
            Off("Tự động thay đổi"),
        ],
    ),
    Line,
    Cmd("Khởi động lại", ID_RESTART),
    Cmd("Khởi động lại quyền Admin", ID_RESTART_ADMIN),
    Cmd("Cài đặt", ID_SETTINGS),
    Cmd("About", ID_ABOUT),
    Line,
    Cmd("Thoát", ID_EXIT),
];

fn is_checked(id: usize) -> bool {
    let opts = SETTINGS.options();
    match id {
        ID_SPELL => opts & OPT_NO_SPELL == 0,
        ID_MACRO => opts & OPT_MACRO != 0,
        ID_EXCLUDE => opts & OPT_NO_EXCLUDE == 0,
        ID_CHARSET.. => id - ID_CHARSET == SETTINGS.charset(Pick::Typing),
        ID_METHOD.. => id - ID_METHOD == engine::method_of(opts),
        _ => false,
    }
}

fn build_menu(items: &[Item]) -> HMENU {
    unsafe {
        let m = CreatePopupMenu();
        for item in items {
            let (flags, id, text) = match item {
                Line => (MF_SEPARATOR, 0, ""),
                Cmd(text, id) => (if is_checked(*id) { MF_CHECKED } else { 0 }, *id, *text),
                Off(text) => (MF_GRAYED, 0, *text),
                Sub(text, items) => (MF_POPUP, build_menu(items) as usize, *text),
            };
            AppendMenuW(m, flags, id, wide(text).as_ptr());
        }
        m
    }
}

fn show_menu() {
    apply_menu_theme(!taskbar_is_light());
    let cmd = unsafe {
        let m = build_menu(&MENU);
        SetMenuDefaultItem(m, ID_SETTINGS as u32, 0);
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(wnd());
        let cmd = TrackPopupMenu(
            m,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY | TPM_NOANIMATION,
            pt.x,
            pt.y,
            0,
            wnd(),
            null(),
        );
        PostMessageW(wnd(), WM_NULL, 0, 0);
        DestroyMenu(m);
        cmd as usize
    };
    on_menu(cmd);
}

fn beep(ok: bool) {
    unsafe { MessageBeep(if ok { MB_OK } else { MB_ICONWARNING }) };
}

fn on_menu(cmd: usize) {
    let flip = |bit| set_options(SETTINGS.options() ^ bit);
    match cmd {
        ID_CONVERT => return converter::show(settings::hwnd()),
        ID_CONVERT_CLIPBOARD => return beep(converter::convert_clipboard().is_ok()),
        ID_MACROS => return macro_editor::show(settings::hwnd()),
        ID_SETTINGS => return settings::show(),
        ID_ABOUT => return about(),
        ID_RESTART => return relaunch(settings::is_open(), autostart::relaunch_same),
        ID_RESTART_ADMIN => return relaunch(settings::is_open(), autostart::relaunch_elevated),
        ID_EXIT => return quit(),
        ID_SPELL => flip(OPT_NO_SPELL),
        ID_MACRO => flip(OPT_MACRO),
        ID_EXCLUDE => flip(OPT_NO_EXCLUDE),
        ID_CHARSET.. => set_charset(Pick::Typing, cmd - ID_CHARSET),
        ID_METHOD.. => settings::set_method(cmd - ID_METHOD),
        _ => {}
    }
    settings::refresh();
    trim();
}

fn about() {
    static OPEN: AtomicBool = AtomicBool::new(false);
    if OPEN.swap(true, Relaxed) {
        return;
    }
    let text = wide(&format!(
        "gotiengviet x64 - {}\nBộ gõ tiếng Việt cho Windows\n\nhttps://github.com/n3d06/gtv",
        update::VERSION
    ));
    unsafe {
        MessageBoxW(null_mut(), text.as_ptr(), w!("About gotiengviet"), MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND)
    };
    OPEN.store(false, Relaxed);
}

fn on_func_key(n: usize) {
    match n {
        1 | 2 if SETTINGS.enabled() != (n == 1) => SETTINGS.toggle(),
        3 | 4 => {
            set_charset(Pick::Typing, if n == 3 { charset::UNICODE } else { SETTINGS.charset(Pick::FuncKey) });
            settings::refresh();
            beep(true);
        }
        5 => settings::show(),
        6 => converter::show(settings::hwnd()),
        7 => beep(converter::convert_clipboard().is_ok()),
        8 => macro_editor::show(settings::hwnd()),
        9 | 11 => {
            set_options(SETTINGS.options() ^ if n == 9 { OPT_MACRO } else { OPT_NO_EXCLUDE });
            settings::refresh();
        }
        12 => check_foreground(),
        _ => {}
    }
}

extern "system" fn wnd_proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY => match lp as u32 {
            WM_LBUTTONUP => SETTINGS.toggle(),
            WM_LBUTTONDBLCLK => settings::show(),
            WM_RBUTTONUP => show_menu(),
            NIN_BALLOONUSERCLICK => {
                if update::can_install() {
                    settings::show();
                }
                on_update();
            }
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
        WM_INPUT => {
            if hook::is_silent() {
                unsafe { SetTimer(w, TIMER_HOOK, HOOK_WAIT_MS, None) };
            }
            return unsafe { DefWindowProcW(w, msg, wp, lp) };
        }
        WM_SETTINGCHANGE if window::is_color_change(lp) => {
            make_icons();
            update_icon(NIM_MODIFY);
        }
        WM_TIMER => match wp {
            TIMER_FILES => {
                reload_files();
                // Có cửa sổ, như console kiểu cũ, không báo khi đổi tiêu đề; Windows ghi game mới sau khi game đã mở.
                if TITLE_PID.load(Relaxed) != 0 || SETTINGS.options() & OPT_GAMES != 0 {
                    check_title();
                }
            }
            TIMER_ICON => add_icon(),
            TIMER_HOOK => {
                unsafe { KillTimer(w, TIMER_HOOK) };
                hook::recover();
            }
            TIMER_UPDATE => {
                unsafe { SetTimer(w, TIMER_UPDATE, UPDATE_PERIOD_MS, None) };
                if !update::busy() {
                    update::clean();
                }
                auto_check_update();
            }
            _ => {
                if wp == TIMER_TRIM_ONCE {
                    unsafe { KillTimer(w, TIMER_TRIM_ONCE) };
                    settings::prepare();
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
        ChangeWindowMessageFilterEx(w, TASKBAR_CREATED.load(Relaxed), MSGFLT_ALLOW, null_mut());
        ChangeWindowMessageFilterEx(w, WM_GTV_SHOW, MSGFLT_ALLOW, null_mut());
        engine::set_notify(w);
        let keyboard = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RIDEV_INPUTSINK, hwndTarget: w };
        RegisterRawInputDevices(&keyboard, 1, size_of::<RAWINPUTDEVICE>() as u32);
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
        watch_titles(0);
        if !fg_hook.is_null() {
            UnhookWinEvent(fg_hook);
        }
        engine::set_notify(null_mut());
        if IsWindow(wnd()) != 0 {
            DestroyWindow(wnd());
        }
    }
    true
}
