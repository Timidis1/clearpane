//! The windows of the programs beside the shell: the one with the glass, its shadow just behind it, and one for a menu.
use crate::win::{self, Ev};
use smooth_compose::Gfx;
use smooth_core::Rect;
use smooth_platform::fileop;
use smooth_platform::util::{hwnd, id};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::Vector2;

pub const CLASS: PCWSTR = w!("ClearpaneFiles");
/// Sent by a second copy that was started for the same thing. The number says what to show.
pub const SHOW: u32 = WM_APP + 60;
/// Which program this is: every one has windows of its own kind.
#[derive(Clone, Copy)]
pub struct Who {
    pub class: PCWSTR,
    pub least: (f32, f32),
    /// The app that its windows belong to on the taskbar.
    pub app: &'static str,
    /// Takes care of everything that has happened.
    pub pump: fn(),
}
/// The width of the edge that resizes, and the height of the row that moves the window, in units of the interface.
const EDGE: f32 = 6.0;
pub const TOP: f32 = 52.0;
pub const LEAST: (f32, f32) = (620.0, 380.0);

/// What only this window hears of. The rest comes the usual way.
#[derive(Clone, Debug, PartialEq)]
pub enum More {
    /// Size or place changed.
    Placed,
    Scale,
    Close,
    /// Something was plugged in or taken out.
    Devices,
    /// The buttons on the side of a mouse.
    Step(bool),
    /// A double click on the button that Windows takes for its own.
    Maximize,
    /// Somebody drags files over the window: where, or that they have left.
    Over(Option<(i32, i32)>),
    /// Another copy was asked for: this one is to come to the front.
    Show(usize),
    /// The files, where to, and whether they move.
    Drop(Vec<String>, String, bool),
    /// The shell has something to say.
    Heard(Vec<u8>),
}

/// What the window has to know when Windows asks what is where.
#[derive(Default)]
pub struct Map {
    pub scale: f32,
    pub main: isize,
    /// Its edges do not resize it.
    pub fixed: bool,
    /// How far down the window can be moved by, in units of the interface.
    pub top: f32,
    /// Everything in the top row that is not for moving the window, in pixels.
    pub solid: Vec<Rect>,
    pub maximize: Rect,
    /// Where files can be dropped, the topmost last, and where they go elsewhere in the window.
    pub drops: Vec<(Rect, String)>,
    pub here: Option<String>,
}
thread_local! {
    static WHO: Cell<Who> = const { Cell::new(Who { class: CLASS, least: LEAST, app: super::APP_ID, pump: || {} }) };
    pub static MAP: RefCell<Map> = RefCell::default();
    static MORE: RefCell<VecDeque<More>> = RefCell::default();
    static SHADE: Cell<(isize, i32)> = const { Cell::new((0, 0)) };
    static OUTSIDE: Cell<bool> = const { Cell::new(false) };
}
pub fn push(m: More) {
    MORE.with_borrow_mut(|q| {
        if q.back() != Some(&m) {
            q.push_back(m)
        }
    });
    // Wakes the loop, and means nothing.
    win::push(Ev::Shell(0, 0));
}
pub fn next() -> Option<More> {
    MORE.with_borrow_mut(|q| q.pop_front())
}

fn border(dpi: u32) -> i32 {
    unsafe { GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) }
}
fn zoomed(h: HWND) -> bool {
    unsafe { IsZoomed(h).as_bool() }
}
/// Put the shadow around the window and just behind it.
pub fn follow(h: HWND) {
    let (shade, reach) = SHADE.get();
    if shade == 0 {
        return;
    }
    unsafe {
        let s = hwnd(shade);
        let on = IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() && !zoomed(h);
        let mut r = RECT::default();
        let _ = GetWindowRect(h, &mut r);
        let show = if on { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
        let _ = SetWindowPos(s, Some(h), r.left - reach, r.top - reach, r.right - r.left + 2 * reach, r.bottom - r.top + 2 * reach, SWP_NOACTIVATE | SWP_NOOWNERZORDER | show);
    }
}

fn what_is_at(h: HWND, x: i32, y: i32) -> u32 {
    let mut r = RECT::default();
    let _ = unsafe { GetWindowRect(h, &mut r) };
    let (px, py, w, hh) = (x - r.left, y - r.top, r.right - r.left, r.bottom - r.top);
    MAP.with_borrow(|m| {
        let edge = (EDGE * m.scale) as i32;
        let (fx, fy) = (px as f32, py as f32);
        if !zoomed(h) && !m.fixed {
            // A corner is easier to catch than an edge.
            let near = |v: i32, end: i32, by: i32| if v < by { -1 } else { (v >= end - by) as i32 };
            let on = near(px, w, edge) != 0 || near(py, hh, edge) != 0;
            if on {
                return match (near(px, w, edge * 2), near(py, hh, edge * 2)) {
                    (-1, -1) => HTTOPLEFT,
                    (1, -1) => HTTOPRIGHT,
                    (-1, 1) => HTBOTTOMLEFT,
                    (1, 1) => HTBOTTOMRIGHT,
                    (-1, _) => HTLEFT,
                    (1, _) => HTRIGHT,
                    (_, -1) => HTTOP,
                    _ => HTBOTTOM,
                };
            }
        }
        if m.maximize.contains(fx, fy) {
            // Windows offers its layouts over this one.
            HTMAXBUTTON
        } else if fy < (if m.top > 0.0 { m.top } else { TOP }) * m.scale && !m.solid.iter().any(|r| r.contains(fx, fy)) {
            HTCAPTION
        } else {
            HTCLIENT
        }
    })
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let me = id(h);
        let (x, y) = ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
        let main = MAP.with_borrow(|m| m.main == me || m.main == 0);
        if let Some(r) = fileop::menu_message(m, w, l) {
            return r;
        }
        if !main {
            return match m {
                WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
                WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_MOUSEWHEEL => win::proc(h, m, w, l),
                _ => DefWindowProcW(h, m, w, l),
            };
        }
        match m {
            // The real pointer is never over it.
            WM_MOUSELEAVE if aside().is_some() => LRESULT(0),
            WM_NCCALCSIZE if w.0 != 0 => {
                // The whole window is ours. A maximised one sticks out of the screen by its border.
                if zoomed(h) {
                    let r = &mut (*(l.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                    let b = border(GetDpiForWindow(h));
                    (r.left, r.top, r.right, r.bottom) = (r.left + b, r.top + b, r.right - b, r.bottom - b);
                }
                LRESULT(0)
            }
            WM_NCHITTEST => LRESULT(what_is_at(h, x, y) as isize),
            WM_NCMOUSEMOVE => {
                if !OUTSIDE.replace(true) {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: h, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut t);
                }
                win::push(Ev::Move(me, x, y));
                DefWindowProcW(h, m, w, l)
            }
            // WM_NCMOUSELEAVE
            0x02A2 => {
                OUTSIDE.set(false);
                win::push(Ev::Leave(me));
                LRESULT(0)
            }
            WM_NCLBUTTONDOWN if w.0 as u32 == HTMAXBUTTON => LRESULT(0),
            WM_NCLBUTTONUP if w.0 as u32 == HTMAXBUTTON => {
                push(More::Maximize);
                LRESULT(0)
            }
            // The edges need the arrows of Windows.
            WM_SETCURSOR if l.0 as u32 & 0xffff != HTCLIENT => DefWindowProcW(h, m, w, l),
            WM_GETMINMAXINFO => {
                let k = MAP.with_borrow(|m| m.scale).max(1.0);
                (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (WHO.get().least.0 * k) as i32, y: (WHO.get().least.1 * k) as i32 };
                LRESULT(0)
            }
            WM_WINDOWPOSCHANGED => {
                follow(h);
                push(More::Placed);
                // Windows stays in a loop of its own while a window is pulled.
                (WHO.get().pump)();
                LRESULT(0)
            }
            WM_TIMER | win::WAKE => {
                (WHO.get().pump)();
                LRESULT(0)
            }
            WM_DPICHANGED => {
                let r = *(l.0 as *const RECT);
                push(More::Scale);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                LRESULT(0)
            }
            WM_DEVICECHANGE => {
                push(More::Devices);
                LRESULT(1)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_NCACTIVATE => DefWindowProcW(h, m, w, LPARAM(-1)),
            WM_MOUSEACTIVATE | WM_SYSCOMMAND => DefWindowProcW(h, m, w, l),
            WM_XBUTTONUP => {
                push(More::Step(w.0 >> 16 & 0xffff == 2));
                LRESULT(1)
            }
            SHOW => {
                push(More::Show(w.0));
                LRESULT(0)
            }
            WM_COPYDATA => {
                let Some(b) = win::heard(l) else { return LRESULT(0) };
                push(More::Heard(b));
                LRESULT(1)
            }
            WM_CLOSE => {
                push(More::Close);
                LRESULT(0)
            }
            WM_SYSKEYDOWN if matches!(VIRTUAL_KEY(w.0 as u16), VK_SPACE | VK_F4) => DefWindowProcW(h, m, w, l),
            // It would beep.
            WM_SYSCHAR if w.0 != 32 => LRESULT(0),
            WM_QUERYENDSESSION => LRESULT(1),
            WM_ENDSESSION | WM_CLIPBOARDUPDATE | WM_POWERBROADCAST => LRESULT(0),
            _ => win::proc(h, m, w, l),
        }
    }
}

fn flag(h: HWND, what: DWMWINDOWATTRIBUTE, v: u32) {
    unsafe {
        let _ = DwmSetWindowAttribute(h, what, &v as *const u32 as _, 4);
    }
}
pub fn register(who: Who, icon: HICON) -> Result<()> {
    WHO.set(who);
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: who.class, hCursor: LoadCursorW(None, IDC_ARROW)?, hIcon: icon, ..Default::default() };
        // Several windows of a kind may live in one program, each on a thread of its own.
        if RegisterClassW(&c) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(Error::from_thread());
        }
        Ok(())
    }
}

/// The folder that stands for the file manager of Windows, in `imageres.dll`.
pub const FOLDERS: i32 = -5325;
/// An icon from a program of Windows. A negative number is the name it has in there.
pub fn icon_from(file: &str, n: i32) -> HICON {
    let mut i = HICON::default();
    unsafe { ExtractIconExW(&HSTRING::from(file), n, Some(&mut i), None, 1) };
    i
}

/// `w` and `h` are in units of the interface. It stands in the middle of the screen with the pointer, and is not shown yet.
pub fn window(title: &str, w: f32, h: f32, size: f32) -> Result<(isize, f32)> {
    unsafe {
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        // The same variable picks the screens of the shell.
        let screens = smooth_platform::util::monitors();
        if let Some(m) = std::env::var("SMOOTH_SCREEN").ok().and_then(|s| s.parse::<usize>().ok()).and_then(|n| screens.get(n)) {
            at = POINT { x: m.x + m.w / 2, y: m.y + m.h / 2 };
        }
        let screen = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(screen, &mut m);
        let (mut dpi, mut same) = (96, 96);
        let _ = GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
        let k = dpi as f32 / 96.0 * size;
        MAP.with_borrow_mut(|m| m.scale = k);
        let a = m.rcWork;
        let (w, h) = (((w * k) as i32).min(a.right - a.left - 40), ((h * k) as i32).min(a.bottom - a.top - 40));
        // Several at once do not hide each other.
        let step = ((std::process::id() / 4 % 5) as f32 * 26.0 * k) as i32 - (52.0 * k) as i32;
        let place = |low: i32, high: i32, size: i32| (low + (high - low - size) / 2 + step).clamp(low, (high - size).max(low));
        let (x, y) = (place(a.left, a.right, w), place(a.top, a.bottom, h));
        let (x, y) = aside().unwrap_or((x, y));
        let hi = GetModuleHandleW(None)?;
        let win = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_APPWINDOW, WHO.get().class, &HSTRING::from(title), WS_OVERLAPPEDWINDOW, x, y, w, h, None, None, Some(hi.into()), None)?;
        MAP.with_borrow_mut(|m| m.main = id(win));
        let _ = smooth_platform::wins::belongs(id(win), WHO.get().app);
        flag(win, DWMWA_USE_HOSTBACKDROPBRUSH, 1);
        // The corners, the line around them and the shadow are ours.
        flag(win, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND.0 as u32);
        flag(win, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE);
        flag(win, DWMWA_NCRENDERING_POLICY, DWMNCRP_DISABLED.0 as u32);
        let _ = DwmExtendFrameIntoClientArea(win, &MARGINS::default());
        let _ = SetWindowPos(win, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        Ok((id(win), k))
    }
}

/// Let the compositor draw in a window.
pub fn target(gfx: &Gfx, win: isize, root: &ContainerVisual) -> Result<DesktopWindowTarget> {
    let t = unsafe { gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd(win), false)? };
    t.SetRoot(root)?;
    Ok(t)
}

pub struct Shade {
    win: isize,
    _target: DesktopWindowTarget,
    sprite: SpriteVisual,
}
impl Shade {
    pub fn new(gfx: &Gfx) -> Result<Shade> {
        unsafe {
            let hi = GetModuleHandleW(None)?;
            let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
            let win = CreateWindowExW(ex, WHO.get().class, w!(""), WS_POPUP, 0, 0, 1, 1, None, None, Some(hi.into()), None)?;
            let _ = SetLayeredWindowAttributes(win, COLORREF(0), 255, LWA_ALPHA);
            flag(win, DWMWA_EXCLUDED_FROM_PEEK, 1);
            let root = gfx.compositor.CreateContainerVisual()?;
            root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
            let sprite = gfx.compositor.CreateSpriteVisual()?;
            sprite.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
            root.Children()?.InsertAtTop(&sprite)?;
            Ok(Shade { win: id(win), _target: target(gfx, id(win), &root)?, sprite })
        }
    }
    pub fn style(&self, gfx: &Rc<Gfx>, scale: f32, corner: f32, strength: f32) -> Result<()> {
        let (brush, reach) = smooth_compose::glass::window_shadow(gfx, scale, corner, strength)?;
        self.sprite.SetBrush(&brush)?;
        SHADE.set((self.win, reach as i32));
        Ok(())
    }
}

/// A window for a menu. It never takes the keyboard.
pub fn popup(owner: isize, x: i32, y: i32, w: i32, h: i32) -> Result<isize> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        let win = CreateWindowExW(ex, WHO.get().class, w!(""), WS_POPUP, x, y, w, h, Some(hwnd(owner)), None, Some(hi.into()), None)?;
        flag(win, DWMWA_USE_HOSTBACKDROPBRUSH, 1);
        flag(win, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND.0 as u32);
        flag(win, DWMWA_NCRENDERING_POLICY, DWMNCRP_DISABLED.0 as u32);
        Ok(id(win))
    }
}
/// While something is being tried out it can stand where nobody sees it: `SMOOTH_TEST=-6000,0`. With two more numbers it
/// takes that much for the whole screen, such as `SMOOTH_TEST=0,0,1366,768`.
fn aside() -> Option<(i32, i32)> {
    let all = tried()?;
    Some((*all.first()?, *all.get(1)?))
}
fn tried() -> Option<Vec<i32>> {
    std::env::var("SMOOTH_TEST").ok()?.split(',').map(|n| n.trim().parse().ok()).collect()
}
/// The part of the screen without bars, around a point.
pub fn work_area(x: i32, y: i32) -> (i32, i32, i32, i32) {
    if let Some([l, t, w, h]) = tried().as_deref() {
        return (*l, *t, l + w, t + h);
    }
    // The menus of a window that stands beside every screen stay with it.
    if aside().is_some() && unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL) }.is_invalid() {
        return (x - 2000, 0, x + 2000, 2000);
    }
    unsafe {
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST), &mut m);
        (m.rcWork.left, m.rcWork.top, m.rcWork.right, m.rcWork.bottom)
    }
}
pub fn client(h: isize) -> (i32, i32, i32, i32) {
    unsafe {
        let (mut r, mut p) = (RECT::default(), POINT::default());
        let _ = GetClientRect(hwnd(h), &mut r);
        let _ = ClientToScreen(hwnd(h), &mut p);
        (p.x, p.y, r.right, r.bottom)
    }
}
pub fn scale_of(h: isize) -> f32 {
    unsafe { GetDpiForWindow(hwnd(h)) as f32 / 96.0 }
}
