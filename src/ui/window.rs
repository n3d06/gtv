use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering::Relaxed};

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CLOAK, DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForWindow, GetSystemMetricsForDpi, SystemParametersInfoForDpi,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::{BOOL, PCWSTR, w};

use crate::sys::{class_of, registry, wide};

const STYLE: u32 = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU;
const IDI_APP: PCWSTR = 1 as PCWSTR;
pub const PERSONALIZE: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");

pub struct Palette {
    pub bg: COLORREF,
    pub text: COLORREF,
    pub dim: COLORREF,
    pub border: COLORREF,
    pub field: COLORREF,
}

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}

const LIGHT: Palette = Palette {
    bg: rgb(243, 243, 243),
    text: rgb(0, 0, 0),
    dim: rgb(140, 140, 140),
    border: rgb(213, 213, 213),
    field: rgb(255, 255, 255),
};
const DARK: Palette = Palette {
    bg: rgb(32, 32, 32),
    text: rgb(255, 255, 255),
    dim: rgb(120, 120, 120),
    border: rgb(70, 70, 70),
    field: rgb(45, 45, 45),
};

pub struct Slot(AtomicPtr<c_void>);

impl Slot {
    pub const fn new() -> Self {
        Self(AtomicPtr::new(null_mut()))
    }
    pub fn get(&self) -> *mut c_void {
        self.0.load(Relaxed)
    }
    pub fn set(&self, p: *mut c_void) -> *mut c_void {
        self.0.swap(p, Relaxed)
    }
}

static IS_DARK: AtomicBool = AtomicBool::new(false);
static BG: Slot = Slot::new();
static FIELD: Slot = Slot::new();

pub fn dark() -> bool {
    IS_DARK.load(Relaxed)
}

pub fn pal() -> &'static Palette {
    if dark() { &DARK } else { &LIGHT }
}

pub fn accent() -> COLORREF {
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent");
    match registry::get_binary::<32>(key, w!("AccentPalette")) {
        Some(p) => {
            let i = if dark() { 4 } else { 16 };
            rgb(p[i], p[i + 1], p[i + 2])
        }
        None if dark() => rgb(76, 194, 255),
        None => rgb(0, 95, 184),
    }
}

pub fn bg_brush() -> HBRUSH {
    BG.get()
}

fn load_theme() {
    let dark = registry::get_dword(PERSONALIZE, w!("AppsUseLightTheme")) == Some(0);
    if !BG.get().is_null() && IS_DARK.load(Relaxed) == dark {
        return;
    }
    IS_DARK.store(dark, Relaxed);
    for (slot, color) in [(&BG, pal().bg), (&FIELD, pal().field)] {
        let old = slot.set(unsafe { CreateSolidBrush(color) });
        if !old.is_null() {
            unsafe { DeleteObject(old) };
        }
    }
}

pub fn send(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe { SendMessageW(h, msg, wp, lp) }
}

pub fn text_of(h: HWND) -> String {
    let mut buf = vec![0u16; unsafe { GetWindowTextLengthW(h) } as usize + 1];
    let n = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) } as usize;
    String::from_utf16_lossy(&buf[..n])
}

pub fn set_text(h: HWND, s: &str) {
    unsafe { SetWindowTextW(h, wide(s).as_ptr()) };
}

pub const SAVE_FAILED: &str = "Không lưu được file danh sách. File có thể đang được chương trình khác mở.";

pub fn warn(owner: HWND, text: &str) {
    unsafe { MessageBoxW(owner, wide(text).as_ptr(), w!("gotiengviet"), MB_OK | MB_ICONWARNING) };
}

pub fn pick_file(owner: HWND, title: PCWSTR, filter: PCWSTR) -> Option<String> {
    pick(owner, title, filter, w!("txt"), OFN_FILEMUSTEXIST | OFN_HIDEREADONLY, GetOpenFileNameW)
}

/// Windows tự hỏi trước khi cho chọn file đã có.
pub fn pick_new_file(owner: HWND, title: PCWSTR, filter: PCWSTR, ext: PCWSTR) -> Option<String> {
    pick(owner, title, filter, ext, OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY, GetSaveFileNameW)
}

type Dialog = unsafe extern "system" fn(*mut OPENFILENAMEW) -> BOOL;

fn pick(owner: HWND, title: PCWSTR, filter: PCWSTR, ext: PCWSTR, flags: u32, dialog: Dialog) -> Option<String> {
    let mut path = [0u16; 1024];
    let mut o = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: filter,
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        lpstrTitle: title,
        lpstrDefExt: ext,
        Flags: OFN_EXPLORER | OFN_NOCHANGEDIR | flags,
        ..unsafe { std::mem::zeroed() }
    };
    let ok = unsafe { dialog(&mut o) } != 0;
    ok.then(|| String::from_utf16_lossy(&path[..path.iter().position(|&c| c == 0).unwrap_or(0)]))
}

pub fn list_header(lv: HWND) -> HWND {
    send(lv, LVM_GETHEADER, 0, 0) as HWND
}

#[derive(Clone, Copy)]
pub enum Class {
    Button,
    Static,
    Edit,
    Combo,
    List,
}

impl Class {
    fn name(self) -> PCWSTR {
        match self {
            Class::Button => w!("BUTTON"),
            Class::Static => w!("STATIC"),
            Class::Edit => w!("EDIT"),
            Class::Combo => w!("COMBOBOX"),
            Class::List => WC_LISTVIEWW,
        }
    }
}

pub struct Ctl {
    pub class: Class,
    pub text: &'static str,
    pub style: u32,
    pub id: i32,
    pub rect: [i32; 4],
}

pub const fn ctl(class: Class, text: &'static str, style: u32, id: i32, rect: [i32; 4]) -> Ctl {
    Ctl { class, text, style, id, rect }
}

pub struct Win {
    pub ctls: &'static [Ctl],
    pub size: (i32, i32),
    pub on_layout: Option<fn(&Win)>,
    style: u32,
    tahoma: i32,
    hwnd: Slot,
    focus: Slot,
    tips: Slot,
    dpi: AtomicU32,
    font: Slot,
    icon_big: Slot,
    icon_small: Slot,
}

extern "system" fn list_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    if msg == WM_NOTIFY {
        let cd = unsafe { &*(lp as *const NMCUSTOMDRAW) };
        if cd.hdr.code == NM_CUSTOMDRAW && cd.hdr.hwndFrom == list_header(h) {
            if cd.dwDrawStage == CDDS_PREPAINT {
                return CDRF_NOTIFYITEMDRAW as LRESULT;
            }
            if cd.dwDrawStage == CDDS_ITEMPREPAINT {
                unsafe { SetTextColor(cd.hdc, pal().text) };
            }
            return CDRF_DODEFAULT as LRESULT;
        }
    }
    unsafe { DefSubclassProc(h, msg, wp, lp) }
}

extern "system" fn theme_child(h: HWND, _: LPARAM) -> BOOL {
    let d = dark();
    let theme = |name: PCWSTR| unsafe { SetWindowTheme(h, name, null()) };
    match class_of(h).to_ascii_lowercase().as_str() {
        "button" => {
            theme(if d { w!("DarkMode_Explorer") } else { w!("Explorer") });
        }
        "edit" if unsafe { GetWindowLongW(h, GWL_STYLE) } as u32 & WS_VSCROLL != 0 => {
            theme(if d { w!("DarkMode_Explorer") } else { null() });
        }
        "edit" => {
            theme(if d { w!("DarkMode_CFD") } else { null() });
        }
        "combobox" => unsafe {
            theme(if d { w!("DarkMode_CFD") } else { null() });
            let mut info: COMBOBOXINFO = std::mem::zeroed();
            info.cbSize = size_of::<COMBOBOXINFO>() as u32;
            if GetComboBoxInfo(h, &mut info) != 0 {
                SetWindowTheme(info.hwndList, if d { w!("DarkMode_Explorer") } else { null() }, null());
            }
        },
        "syslistview32" => unsafe {
            theme(if d { w!("DarkMode_Explorer") } else { w!("Explorer") });
            SetWindowTheme(list_header(h), if d { w!("DarkMode_ItemsView") } else { null() }, null());
            send(h, LVM_SETBKCOLOR, 0, pal().field as LPARAM);
            send(h, LVM_SETTEXTBKCOLOR, 0, pal().field as LPARAM);
            send(h, LVM_SETTEXTCOLOR, 0, pal().text as LPARAM);
            SetWindowSubclass(h, Some(list_proc), 1, 0);
        },
        _ => {}
    }
    1
}

impl Win {
    pub const fn new(ctls: &'static [Ctl], size: (i32, i32), on_layout: Option<fn(&Win)>) -> Self {
        Self {
            ctls,
            size,
            on_layout,
            style: STYLE,
            tahoma: 0,
            hwnd: Slot::new(),
            focus: Slot::new(),
            tips: Slot::new(),
            dpi: AtomicU32::new(96),
            font: Slot::new(),
            icon_big: Slot::new(),
            icon_small: Slot::new(),
        }
    }

    pub const fn with(mut self, style: u32, tahoma: i32) -> Self {
        self.style |= style;
        self.tahoma = tahoma;
        self
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd.get()
    }

    pub fn exists(&self) -> bool {
        !self.hwnd().is_null()
    }

    pub fn is_open(&self) -> bool {
        self.exists() && unsafe { IsWindowVisible(self.hwnd()) } != 0
    }

    pub fn item(&self, id: i32) -> HWND {
        unsafe { GetDlgItem(self.hwnd(), id) }
    }

    pub fn dpi(&self) -> u32 {
        self.dpi.load(Relaxed)
    }

    pub fn font(&self) -> HFONT {
        self.font.get()
    }

    pub fn scale(&self, v: i32) -> i32 {
        (v * self.dpi() as i32 + 48) / 96
    }

    pub fn set_item_text(&self, id: i32, s: &str) {
        set_text(self.item(id), s);
    }

    pub fn enable(&self, id: i32, on: bool) {
        unsafe { EnableWindow(self.item(id), on as BOOL) };
    }

    pub fn raise(&self) {
        unsafe {
            ShowWindow(self.hwnd(), SW_RESTORE);
            SetForegroundWindow(self.hwnd());
        }
    }

    pub fn hide(&self) {
        unsafe { ShowWindow(self.hwnd(), SW_HIDE) };
    }

    /// Đưa cửa sổ đang ẩn về màn hình có con trỏ chuột.
    pub fn recall(&self) {
        self.place(null_mut());
        self.place(null_mut()); // màn hình khác DPI thì lần đầu mới đổi tỉ lệ
    }

    pub fn close(&self) {
        unsafe { DestroyWindow(self.hwnd()) };
    }

    pub fn dialog_message(&self, msg: &MSG) -> bool {
        self.exists() && unsafe { IsDialogMessageW(self.hwnd(), msg) } != 0
    }

    pub fn add_tips(&self, tips: &[(i32, &str)]) {
        let style = WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX | TTS_BALLOON;
        let h = unsafe {
            let inst = GetModuleHandleW(null());
            CreateWindowExW(0, TOOLTIPS_CLASSW, null(), style, 0, 0, 0, 0, self.hwnd(), null_mut(), inst, null())
        };
        self.tips.set(h);
        for (id, text) in tips {
            let mut text = wide(text);
            let mut tool = self.tool(*id);
            tool.lpszText = text.as_mut_ptr();
            send(h, TTM_ADDTOOLW, 0, &raw const tool as LPARAM);
        }
        send(h, TTM_SETDELAYTIME, TTDT_AUTOPOP as WPARAM, i16::MAX as LPARAM);
        self.theme_tips();
        self.place_tips();
    }

    // Ô bị mờ không nhận chuột, nên mô tả của nó gắn vào vùng tương ứng trên cửa sổ.
    fn tool(&self, id: i32) -> TTTOOLINFOW {
        let item = self.item(id);
        let off = unsafe { GetWindowLongW(item, GWL_STYLE) } as u32 & WS_DISABLED != 0;
        TTTOOLINFOW {
            cbSize: size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_SUBCLASS | if off { 0 } else { TTF_IDISHWND },
            hwnd: self.hwnd(),
            uId: if off { id as usize } else { item as usize },
            ..unsafe { std::mem::zeroed() }
        }
    }

    pub fn place_tips(&self) {
        let h = self.tips.get();
        if h.is_null() {
            return;
        }
        send(h, TTM_SETMAXTIPWIDTH, 0, self.scale(400) as LPARAM);
        for c in self.ctls.iter().filter(|c| c.style & WS_DISABLED != 0) {
            let mut tool = self.tool(c.id);
            if unsafe { GetWindowLongW(self.item(c.id), GWL_STYLE) } as u32 & WS_VISIBLE != 0 {
                let [x, y, w, h] = c.rect.map(|v| self.scale(v));
                tool.rect = RECT { left: x, top: y, right: x + w, bottom: y + h };
            }
            send(h, TTM_NEWTOOLRECTW, 0, &raw const tool as LPARAM);
        }
    }

    fn theme_tips(&self) {
        unsafe { SetWindowTheme(self.tips.get(), if dark() { w!("DarkMode_Explorer") } else { null() }, null()) };
    }

    fn apply_theme(&self) {
        let d: BOOL = dark() as BOOL;
        unsafe {
            DwmSetWindowAttribute(self.hwnd(), DWMWA_USE_IMMERSIVE_DARK_MODE as u32, (&raw const d).cast(), 4);
            EnumChildWindows(self.hwnd(), Some(theme_child), 0);
            RedrawWindow(self.hwnd(), null(), null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME)
        };
    }

    fn layout(&self) {
        let mut ncm: NONCLIENTMETRICSW = unsafe { std::mem::zeroed() };
        ncm.cbSize = size_of::<NONCLIENTMETRICSW>() as u32;
        let ok = unsafe {
            SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS, ncm.cbSize, (&raw mut ncm).cast(), 0, self.dpi())
        };
        if ok != 0 {
            if self.tahoma > 0 {
                let face = &mut ncm.lfMessageFont.lfFaceName;
                face.fill(0);
                face[..6].copy_from_slice(&wide("Tahoma")[..6]);
                ncm.lfMessageFont.lfHeight = -self.scale(self.tahoma);
            }
            let old = self.font.set(unsafe { CreateFontIndirectW(&ncm.lfMessageFont) });
            if !old.is_null() {
                unsafe { DeleteObject(old) };
            }
        }
        for c in self.ctls {
            let [x, y, w, h] = c.rect.map(|v| self.scale(v));
            unsafe {
                let ctl = GetDlgItem(self.hwnd(), c.id);
                SetWindowPos(ctl, null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
                SendMessageW(ctl, WM_SETFONT, self.font() as WPARAM, 1);
            }
        }
        if let Some(f) = self.on_layout {
            f(self);
        }
        self.place_tips();
    }

    fn set_icons(&self) {
        for (slot, metric, kind) in [(&self.icon_big, SM_CXICON, ICON_BIG), (&self.icon_small, SM_CXSMICON, ICON_SMALL)]
        {
            let mut icon = null_mut();
            unsafe {
                let cx = GetSystemMetricsForDpi(metric, self.dpi());
                LoadIconWithScaleDown(GetModuleHandleW(null()), IDI_APP, cx, cx, &mut icon);
                SendMessageW(self.hwnd(), WM_SETICON, kind as WPARAM, icon as LPARAM);
                let old = slot.set(icon);
                if !old.is_null() {
                    DestroyIcon(old);
                }
            }
        }
    }

    fn place(&self, owner: HWND) {
        let mut r = RECT { left: 0, top: 0, right: self.scale(self.size.0), bottom: self.scale(self.size.1) };
        let mut area = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        unsafe {
            AdjustWindowRectExForDpi(&mut r, self.style, 0, 0, self.dpi());
            if owner.is_null() {
                let mut pt = POINT { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                let mut mi: MONITORINFO = std::mem::zeroed();
                mi.cbSize = size_of::<MONITORINFO>() as u32;
                GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut mi);
                area = mi.rcWork;
            } else {
                GetWindowRect(owner, &mut area);
            }
        }
        let (cw, ch) = (r.right - r.left, r.bottom - r.top);
        let (x, y) = ((area.left + area.right - cw) / 2, (area.top + area.bottom - ch) / 2);
        unsafe { SetWindowPos(self.hwnd(), null_mut(), x, y, cw, ch, SWP_NOZORDER | SWP_NOACTIVATE) };
    }

    /// Đặt sát bên phải `other`, hết chỗ thì sang trái, không đủ cả hai thì nép vào mép màn hình.
    pub fn move_beside(&self, other: HWND) {
        unsafe {
            let mut o = std::mem::zeroed();
            let mut r = std::mem::zeroed();
            GetWindowRect(other, &mut o);
            GetWindowRect(self.hwnd(), &mut r);
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(MonitorFromWindow(other, MONITOR_DEFAULTTONEAREST), &mut mi);
            let area = mi.rcWork;
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let x = if o.right + w <= area.right {
                o.right
            } else if o.left - w >= area.left {
                o.left - w
            } else {
                (area.right - w).max(area.left)
            };
            let y = o.top.min(area.bottom - h).max(area.top);
            SetWindowPos(self.hwnd(), null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }

    pub fn create(&self, class: PCWSTR, proc: WNDPROC, title: &str, owner: HWND) -> bool {
        if self.is_open() {
            self.raise();
            return false;
        }
        unsafe {
            let inst = GetModuleHandleW(null());
            let icc = INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_STANDARD_CLASSES | ICC_LISTVIEW_CLASSES,
            };
            InitCommonControlsEx(&icc);
            let wc = WNDCLASSW {
                lpfnWndProc: proc,
                hInstance: inst,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                lpszClassName: class,
                ..std::mem::zeroed()
            };
            RegisterClassW(&wc);

            let mut area = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            let mut pt = POINT { x: 0, y: 0 };
            if owner.is_null() {
                GetCursorPos(&mut pt);
            } else {
                GetWindowRect(owner, &mut area);
            }
            let (x, y) = if owner.is_null() { (pt.x, pt.y) } else { (area.left, area.top) };
            let title = wide(title);
            let w = CreateWindowExW(0, class, title.as_ptr(), self.style, x, y, 1, 1, owner, null_mut(), inst, null());
            if w.is_null() {
                return false;
            }
            self.hwnd.set(w);
            for c in self.ctls {
                let text = wide(c.text);
                CreateWindowExW(
                    0,
                    c.class.name(),
                    text.as_ptr(),
                    WS_CHILD | WS_VISIBLE | c.style,
                    0,
                    0,
                    0,
                    0,
                    w,
                    c.id as isize as HMENU,
                    inst,
                    null(),
                );
            }
            self.dpi.store(GetDpiForWindow(w), Relaxed);
            load_theme();
            self.layout();
            self.set_icons();
            self.apply_theme();

            let instant: BOOL = 1;
            DwmSetWindowAttribute(w, DWMWA_TRANSITIONS_FORCEDISABLED as u32, (&raw const instant).cast(), 4);
        }
        self.place(owner);
        true
    }

    fn cloak(&self, on: bool) {
        let on = on as BOOL;
        unsafe { DwmSetWindowAttribute(self.hwnd(), DWMWA_CLOAK as u32, (&raw const on).cast(), 4) };
    }

    pub fn show(&self, focus_id: i32) {
        // Vẽ xong mới cho thấy, không thì nháy trắng ở nền tối.
        self.cloak(true);
        unsafe {
            if IsIconic(self.hwnd()) != 0 {
                ShowWindow(self.hwnd(), SW_RESTORE);
            }
            let keep = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW;
            SetWindowPos(self.hwnd(), null_mut(), 0, 0, 0, 0, keep | SWP_SHOWWINDOW);
            let all = RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN | RDW_UPDATENOW;
            RedrawWindow(self.hwnd(), null(), null_mut(), all);
        }
        self.cloak(false);
        unsafe {
            SetForegroundWindow(self.hwnd());
            SetFocus(self.item(focus_id));
        }
    }

    pub fn handle(&self, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        let hdc = wp as HDC;
        let colors = |bg: COLORREF, brush: &Slot| unsafe {
            SetTextColor(hdc, pal().text);
            SetBkColor(hdc, bg);
            Some(brush.get() as LRESULT)
        };
        match msg {
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => colors(pal().bg, &BG),
            WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => colors(pal().field, &FIELD),
            WM_ERASEBKGND => unsafe {
                let mut r = std::mem::zeroed();
                GetClientRect(self.hwnd(), &mut r);
                FillRect(hdc, &r, BG.get());
                Some(1)
            },
            WM_SETTINGCHANGE => {
                if is_color_change(lp) {
                    load_theme();
                    self.apply_theme();
                    self.theme_tips();
                }
                Some(0)
            }
            WM_ACTIVATE => unsafe {
                if wp & 0xFFFF == WA_INACTIVE as usize {
                    self.focus.set(GetFocus());
                } else if !self.focus.get().is_null() && IsChild(self.hwnd(), self.focus.get()) != 0 {
                    SetFocus(self.focus.get());
                }
                Some(0)
            },
            WM_DPICHANGED => unsafe {
                let r = &*(lp as *const RECT);
                self.dpi.store((wp >> 16) as u32 & 0xFFFF, Relaxed);
                self.layout();
                self.set_icons();
                SetWindowPos(
                    self.hwnd(),
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                InvalidateRect(self.hwnd(), null(), 1);
                Some(0)
            },
            WM_CLOSE => {
                self.close();
                Some(0)
            }
            WM_DESTROY => {
                unsafe { DeleteObject(self.font.set(null_mut())) };
                for s in [&self.icon_big, &self.icon_small] {
                    unsafe { DestroyIcon(s.set(null_mut())) };
                }
                self.hwnd.set(null_mut());
                self.focus.set(null_mut());
                self.tips.set(null_mut());
                None
            }
            _ => None,
        }
    }
}

pub fn is_color_change(lp: LPARAM) -> bool {
    if lp == 0 {
        return false;
    }
    let s = lp as *const u16;
    let name = wide("ImmersiveColorSet");
    (0..name.len()).all(|i| unsafe { *s.add(i) } == name[i])
}
