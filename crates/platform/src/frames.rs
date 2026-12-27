//! Title bars and borders of other programs, in the colours of the shell. Windows draws them and lets anybody say how;
//! nothing is put into the programs themselves.
//!
//! What a window looked like before is noted at the window itself. So whoever puts it back, even after a crash, only
//! touches what we have changed.
use crate::util::{hwnd, id, process_path};
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::sync::Mutex;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Colours are `0xbbggrr`, the way Windows wants them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub dark: bool,
    /// See through the window that is in front. Windows does not do that for the others, so they get the colour.
    pub glass: bool,
    pub bar: u32,
    pub text: u32,
    /// Titles of windows that are not in front.
    pub dim: u32,
    pub border: u32,
}

static LOOK: Mutex<Option<Look>> = Mutex::new(None);
static FRONT: AtomicIsize = AtomicIsize::new(0);

const NOTE: PCWSTR = w!("Clearpane.Frame");
const DEFAULT: u32 = 0xffff_ffff;
const NONE: u32 = 0xffff_fffe;
const ACRYLIC: u32 = 3;

/// What there was before, in a number that is never 0.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Before {
    dark: bool,
    /// The kind of glass the program has asked for itself.
    backdrop: u32,
    /// We changed the title bar too, not only the border.
    bar: bool,
}
impl Before {
    fn pack(self) -> isize {
        1 | (self.dark as isize) << 1 | (self.bar as isize) << 2 | (self.backdrop as isize & 0xf) << 3
    }
    fn unpack(n: isize) -> Option<Self> {
        (n & 1 == 1).then_some(Self { dark: n & 2 != 0, bar: n & 4 != 0, backdrop: (n >> 3 & 0xf) as u32 })
    }
}

fn get(h: HWND, what: DWMWINDOWATTRIBUTE) -> u32 {
    let mut v = 0u32;
    let _ = unsafe { DwmGetWindowAttribute(h, what, &mut v as *mut _ as _, 4) };
    v
}
fn put(h: HWND, what: DWMWINDOWATTRIBUTE, v: u32) {
    let _ = unsafe { DwmSetWindowAttribute(h, what, &v as *const _ as _, 4) };
}

/// None: leave it alone. Otherwise, whether Windows draws its title bar. Many programs draw their own; those only get
/// the border.
fn has_bar(h: HWND) -> Option<bool> {
    unsafe {
        let style = WINDOW_STYLE(GetWindowLongW(h, GWL_STYLE) as u32);
        if style.contains(WS_CHILD) || !style.contains(WS_CAPTION) && !style.contains(WS_THICKFRAME) {
            return None;
        }
        let mut b = [0u16; 32];
        let n = GetClassNameW(h, &mut b).max(0) as usize;
        let class = String::from_utf16_lossy(&b[..n]);
        if class.starts_with("SmoothShell") || class == "ClearpaneFiles" {
            return None;
        }
        let (mut r, mut inside) = (RECT::default(), POINT::default());
        GetWindowRect(h, &mut r).ok()?;
        let known = ClientToScreen(h, &mut inside).as_bool();
        Some(known && style.contains(WS_CAPTION) && inside.y - r.top >= GetSystemMetricsForDpi(SM_CYCAPTION, GetDpiForWindow(h)))
    }
}

fn dress(h: HWND, l: &Look, front: bool) {
    if unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() } {
        dress_any(h, l, front);
    }
}
fn dress_any(h: HWND, l: &Look, front: bool) {
    let Some(mut bar) = has_bar(h) else { return };
    let note = unsafe { GetPropW(h, NOTE) }.0 as isize;
    let before = match Before::unpack(note) {
        Some(b) => {
            bar &= b.backdrop == 0;
            if b.bar && !bar {
                // It has begun to draw its own since we looked last.
                undress_bar(h, b);
            }
            Before { bar, ..b }
        }
        None => {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            // Games are left alone altogether.
            if process_path(pid).is_none_or(|p| crate::wins::listed_game(&p.to_lowercase())) {
                return;
            }
            // A program that asks for a glass of its own draws its title bar too, or is about to.
            let backdrop = get(h, DWMWA_SYSTEMBACKDROP_TYPE);
            bar &= backdrop == 0;
            Before { dark: get(h, DWMWA_USE_IMMERSIVE_DARK_MODE) != 0, backdrop, bar }
        }
    };
    // Programs with more rights than ours do not take the note, and are not to be changed then either.
    if before.pack() != note && unsafe { SetPropW(h, NOTE, Some(HANDLE(before.pack() as _))) }.is_err() {
        return;
    }
    if bar {
        put(h, DWMWA_USE_IMMERSIVE_DARK_MODE, l.dark as u32);
        put(h, DWMWA_SYSTEMBACKDROP_TYPE, if l.glass { ACRYLIC } else { 0 });
        put(h, DWMWA_CAPTION_COLOR, if l.glass && front { NONE } else { l.bar });
        put(h, DWMWA_TEXT_COLOR, if front { l.text } else { l.dim });
    }
    put(h, DWMWA_BORDER_COLOR, l.border);
}
fn undress_bar(h: HWND, b: Before) {
    put(h, DWMWA_CAPTION_COLOR, DEFAULT);
    put(h, DWMWA_TEXT_COLOR, DEFAULT);
    put(h, DWMWA_SYSTEMBACKDROP_TYPE, b.backdrop);
    put(h, DWMWA_USE_IMMERSIVE_DARK_MODE, b.dark as u32);
}
fn undress(h: HWND) {
    let Some(b) = Before::unpack(unsafe { GetPropW(h, NOTE) }.0 as isize) else { return };
    if b.bar {
        undress_bar(h, b);
    }
    put(h, DWMWA_BORDER_COLOR, DEFAULT);
    let _ = unsafe { RemovePropW(h, NOTE) };
}

fn all() -> Vec<HWND> {
    unsafe extern "system" fn add(h: HWND, l: LPARAM) -> BOOL {
        unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) };
        true.into()
    }
    let mut v: Vec<HWND> = Vec::with_capacity(256);
    let _ = unsafe { EnumWindows(Some(add), LPARAM(&mut v as *mut _ as isize)) };
    v
}
/// People who need strong contrast have chosen their colours with care.
fn high_contrast() -> bool {
    let mut c = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, c.cbSize, Some(&mut c as *mut _ as _), Default::default()) }.is_ok() && c.dwFlags.contains(HCF_HIGHCONTRASTON)
}

/// Give all windows this look, or what they had before. Takes some milliseconds.
pub fn set(look: Option<Look>) {
    let mut now = LOOK.lock().unwrap_or_else(|e| e.into_inner());
    *now = look.filter(|_| !high_contrast());
    let front = unsafe { GetForegroundWindow() };
    FRONT.store(id(front), Relaxed);
    for h in all() {
        match &*now {
            Some(l) => dress(h, l, h == front),
            None => undress(h),
        }
    }
}
/// A window has appeared.
pub(crate) fn shown(h: HWND) {
    if let Some(l) = &*LOOK.lock().unwrap_or_else(|e| e.into_inner()) {
        dress(h, l, id(h) == FRONT.load(Relaxed));
    }
}
/// This one has the keyboard now. Our own panels count as well: the window behind them is not in front any more.
pub(crate) fn front(h: HWND) {
    if let Some(l) = &*LOOK.lock().unwrap_or_else(|e| e.into_inner()) {
        let old = FRONT.swap(id(h), Relaxed);
        if old != id(h) && old != 0 {
            dress(hwnd(old), l, false);
        }
        dress(h, l, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_says_what_was_there() {
        for dark in [false, true] {
            for bar in [false, true] {
                for backdrop in 0..5 {
                    let b = Before { dark, backdrop, bar };
                    assert_eq!(Before::unpack(b.pack()), Some(b));
                }
            }
        }
        assert_eq!(Before::unpack(0), None);
    }
    #[test]
    fn a_window_gets_its_own_look_back() {
        unsafe {
            let make = |style| CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("STATIC"), w!("x"), style, -9000, -9000, 300, 200, None, None, None, None).unwrap();
            let look = Look { dark: true, glass: true, bar: 0x202020, text: 0xffffff, dim: 0xaaaaaa, border: 0x444444 };
            // Never shown, or a Clearpane that is running here would join in.
            let h = make(WS_OVERLAPPEDWINDOW);
            dress(h, &look, true);
            assert!(GetPropW(h, NOTE).is_invalid(), "not to be seen");
            assert_eq!(has_bar(h), Some(true));
            for front in [true, false, true] {
                dress_any(h, &look, front);
            }
            assert_eq!((get(h, DWMWA_USE_IMMERSIVE_DARK_MODE), get(h, DWMWA_SYSTEMBACKDROP_TYPE)), (1, ACRYLIC));
            assert_eq!(Before::unpack(GetPropW(h, NOTE).0 as isize), Some(Before { dark: false, backdrop: 0, bar: true }));
            undress(h);
            assert_eq!((get(h, DWMWA_USE_IMMERSIVE_DARK_MODE), get(h, DWMWA_SYSTEMBACKDROP_TYPE), GetPropW(h, NOTE).0 as isize), (0, 0, 0));
            // One that begins to draw its own title bar gets that part back.
            dress_any(h, &look, true);
            SetWindowLongW(h, GWL_STYLE, (WS_POPUP | WS_THICKFRAME).0 as i32);
            let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            dress_any(h, &look, true);
            assert_eq!((get(h, DWMWA_USE_IMMERSIVE_DARK_MODE), get(h, DWMWA_SYSTEMBACKDROP_TYPE)), (0, 0));
            assert_eq!(Before::unpack(GetPropW(h, NOTE).0 as isize), Some(Before { dark: false, backdrop: 0, bar: false }));
            undress(h);
            // One with a glass of its own keeps it, and its title bar.
            SetWindowLongW(h, GWL_STYLE, WS_OVERLAPPEDWINDOW.0 as i32);
            let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            put(h, DWMWA_SYSTEMBACKDROP_TYPE, 2);
            dress_any(h, &look, true);
            assert_eq!((get(h, DWMWA_USE_IMMERSIVE_DARK_MODE), get(h, DWMWA_SYSTEMBACKDROP_TYPE)), (0, 2));
            undress(h);
            assert_eq!(get(h, DWMWA_SYSTEMBACKDROP_TYPE), 2);
            let bare = make(WS_POPUP);
            assert_eq!(has_bar(bare), None);
            let _ = (DestroyWindow(h), DestroyWindow(bare));
        }
    }
}
