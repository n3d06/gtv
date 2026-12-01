//! Phần dùng chung của các cửa sổ (bảng điều khiển, danh sách loại trừ, gõ tắt): tạo control
//! theo bảng, bố cục theo 96 DPI rồi nhân theo DPI màn hình, icon nón lá, màu sáng/tối theo
//! chế độ app của Windows. Tất cả chạy trên luồng giao diện.
//!
//! Tối: thanh tiêu đề qua DWM; nút, danh sách dùng theme DarkMode_Explorer; ô nhập và hộp
//! chọn dùng DarkMode_CFD; chữ và nền còn lại đặt qua WM_CTLCOLOR*.

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering::Relaxed};

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForWindow, GetSystemMetricsForDpi, SystemParametersInfoForDpi,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::{BOOL, PCWSTR, w};

use crate::sys::{registry, wide};

pub const STYLE: u32 = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU;
const IDI_APP: PCWSTR = 1 as PCWSTR;

pub struct Palette {
    pub bg: COLORREF,
    pub text: COLORREF,
    pub dim: COLORREF,
    pub border: COLORREF,
    /// Nền ô nhập và danh sách.
    pub field: COLORREF,
}

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}

/// Theo màu hộp thoại của Windows 11.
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

/// Handle Win32 trong biến tĩnh.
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

/// Màu nhấn của Windows, bản sáng trên nền tối và bản đậm trên nền sáng như ô chọn của Windows 11.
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
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let dark = registry::get_dword(key, w!("AppsUseLightTheme")) == Some(0);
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

pub fn class_of(h: HWND) -> String {
    let mut buf = [0u16; 32];
    let n = unsafe { GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32) } as usize;
    String::from_utf16_lossy(&buf[..n])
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

/// Control theo tọa độ 96 DPI.
pub struct Ctl {
    pub class: Class,
    pub text: &'static str,
    pub style: u32,
    pub id: i32,
    pub rect: [i32; 4],
}

pub struct Win {
    pub ctls: &'static [Ctl],
    /// Cỡ vùng trong theo 96 DPI.
    pub size: (i32, i32),
    /// Sau khi xếp control (đổi DPI).
    pub on_layout: Option<fn(&Win)>,
    /// Sau khi đổi sáng/tối.
    pub on_theme: Option<fn(&Win)>,
    hwnd: Slot,
    focus: Slot,
    dpi: AtomicU32,
    font: Slot,
    bold: Slot,
    icon_big: Slot,
    icon_small: Slot,
}

/// Tiêu đề cột của danh sách vẽ chữ màu theme (xám đậm trên nền tối): đổi màu chữ qua custom
/// draw. Thông báo của tiêu đề đi tới danh sách chứ không tới cửa sổ, nên phải subclass danh sách.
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
            let t = unsafe { GetWindowLongW(h, GWL_STYLE) } & BS_TYPEMASK;
            if t == BS_PUSHBUTTON || t == BS_DEFPUSHBUTTON {
                theme(if d { w!("DarkMode_Explorer") } else { w!("Explorer") });
            }
        }
        "edit" | "combobox" => {
            theme(if d { w!("DarkMode_CFD") } else { null() });
        }
        "syslistview32" => unsafe {
            theme(if d { w!("DarkMode_Explorer") } else { w!("Explorer") });
            SetWindowTheme(list_header(h), if d { w!("DarkMode_ItemsView") } else { null() }, null());
            send(h, LVM_SETBKCOLOR, 0, pal().field as LPARAM);
            send(h, LVM_SETTEXTBKCOLOR, 0, pal().field as LPARAM);
            send(h, LVM_SETTEXTCOLOR, 0, pal().text as LPARAM);
            SetWindowSubclass(h, Some(list_proc), 1, 0); // gọi lại nhiều lần vẫn chỉ một subclass
        },
        _ => {}
    }
    1
}

impl Win {
    pub const fn new(
        ctls: &'static [Ctl],
        size: (i32, i32),
        on_layout: Option<fn(&Win)>,
        on_theme: Option<fn(&Win)>,
    ) -> Self {
        Self {
            ctls,
            size,
            on_layout,
            on_theme,
            hwnd: Slot::new(),
            focus: Slot::new(),
            dpi: AtomicU32::new(96),
            font: Slot::new(),
            bold: Slot::new(),
            icon_big: Slot::new(),
            icon_small: Slot::new(),
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd.get()
    }

    pub fn is_open(&self) -> bool {
        !self.hwnd().is_null()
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

    pub fn bold(&self) -> HFONT {
        self.bold.get()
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

    pub fn close(&self) {
        unsafe { DestroyWindow(self.hwnd()) };
    }

    /// Đúng khi `msg` là phím điều hướng của cửa sổ này (Tab, Enter, Esc) và đã được xử lý.
    pub fn dialog_message(&self, msg: &MSG) -> bool {
        self.is_open() && unsafe { IsDialogMessageW(self.hwnd(), msg) } != 0
    }

    fn apply_theme(&self) {
        let d: BOOL = dark() as BOOL;
        unsafe {
            DwmSetWindowAttribute(self.hwnd(), DWMWA_USE_IMMERSIVE_DARK_MODE as u32, (&raw const d).cast(), 4);
            EnumChildWindows(self.hwnd(), Some(theme_child), 0);
        }
        if let Some(f) = self.on_theme {
            f(self);
        }
        unsafe {
            RedrawWindow(self.hwnd(), null(), null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME)
        };
    }

    /// Font giao diện của Windows (Segoe UI 9pt) theo DPI, thêm bản đậm cho tiêu đề.
    fn layout(&self) {
        let mut ncm: NONCLIENTMETRICSW = unsafe { std::mem::zeroed() };
        ncm.cbSize = size_of::<NONCLIENTMETRICSW>() as u32;
        let ok = unsafe {
            SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS, ncm.cbSize, (&raw mut ncm).cast(), 0, self.dpi())
        };
        if ok != 0 {
            let font = unsafe { CreateFontIndirectW(&ncm.lfMessageFont) };
            ncm.lfMessageFont.lfWeight = FW_SEMIBOLD as i32;
            let bold = unsafe { CreateFontIndirectW(&ncm.lfMessageFont) };
            for old in [self.font.set(font), self.bold.set(bold)] {
                if !old.is_null() {
                    unsafe { DeleteObject(old) };
                }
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
    }

    /// Icon nón lá đúng cỡ theo DPI cho thanh tiêu đề và Alt+Tab.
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

    /// Tạo cửa sổ ẩn, chưa điền nội dung; `false` nếu đã mở (khi đó đưa lên trước).
    /// Mở trên màn hình có cửa sổ cha, hoặc có con trỏ chuột (nơi vừa bấm icon khay).
    pub fn create(&self, class: PCWSTR, proc: WNDPROC, title: &str, owner: HWND) -> bool {
        if self.is_open() {
            unsafe {
                ShowWindow(self.hwnd(), SW_RESTORE);
                SetForegroundWindow(self.hwnd());
            }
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
            RegisterClassW(&wc); // lần mở sau báo lớp đã có, không sao

            let mut area = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            let mut pt = POINT { x: 0, y: 0 };
            if owner.is_null() {
                GetCursorPos(&mut pt);
            } else {
                GetWindowRect(owner, &mut area);
            }
            let (x, y) = if owner.is_null() { (pt.x, pt.y) } else { (area.left, area.top) };
            let title = wide(title);
            let w = CreateWindowExW(0, class, title.as_ptr(), STYLE, x, y, 1, 1, owner, null_mut(), inst, null());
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

            let mut r = RECT { left: 0, top: 0, right: self.scale(self.size.0), bottom: self.scale(self.size.1) };
            AdjustWindowRectExForDpi(&mut r, STYLE, 0, 0, self.dpi());
            let (cw, ch) = (r.right - r.left, r.bottom - r.top);
            if owner.is_null() {
                let mut mi: MONITORINFO = std::mem::zeroed();
                mi.cbSize = size_of::<MONITORINFO>() as u32;
                GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut mi);
                area = mi.rcWork;
            }
            SetWindowPos(
                w,
                null_mut(),
                (area.left + area.right - cw) / 2,
                (area.top + area.bottom - ch) / 2,
                cw,
                ch,
                SWP_NOZORDER,
            );
        }
        true
    }

    /// Hiện sau khi đã điền nội dung.
    pub fn show(&self, focus_id: i32) {
        unsafe {
            ShowWindow(self.hwnd(), SW_SHOW);
            SetForegroundWindow(self.hwnd());
            SetFocus(self.item(focus_id));
        }
    }

    /// Các message chung; `Some` nếu đã xử lý.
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
                }
                Some(0)
            }
            WM_THEMECHANGED => {
                if let Some(f) = self.on_theme {
                    f(self);
                }
                Some(0)
            }
            // Giữ ô đang chọn khi chuyển qua cửa sổ khác rồi quay lại.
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
                for s in [&self.font, &self.bold] {
                    unsafe { DeleteObject(s.set(null_mut())) };
                }
                for s in [&self.icon_big, &self.icon_small] {
                    unsafe { DestroyIcon(s.set(null_mut())) };
                }
                self.hwnd.set(null_mut());
                self.focus.set(null_mut());
                None // để cửa sổ dọn phần riêng của nó
            }
            _ => None,
        }
    }
}

/// WM_SETTINGCHANGE báo đổi sáng/tối.
pub fn is_color_change(lp: LPARAM) -> bool {
    if lp == 0 {
        return false;
    }
    let s = lp as *const u16;
    let name = wide("ImmersiveColorSet");
    (0..name.len()).all(|i| unsafe { *s.add(i) } == name[i])
}
