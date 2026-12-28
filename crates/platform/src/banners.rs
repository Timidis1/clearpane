//! The banners in which Windows shows notifications. All of them appear in one window that is always there. It is put away each
//! time Windows shows it, while it is still empty. Windows shows it again by itself the next time, whether we are there or not.
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;

pub(crate) const CLASS: &str = "Windows.UI.Core.CoreWindow";
/// How wide it is, in units of the interface.
const WIDTH: f32 = 396.0;

static OFF: AtomicBool = AtomicBool::new(false);
/// Those that are to be seen: a call that only the banner can answer, or a program that was picked for it.
static NEEDED: Mutex<Needed> = Mutex::new(Needed { left: 0, last: None });
/// Windows does not show a banner for each notification. One that has not come by then never will.
const LATE: Duration = Duration::from_secs(60);

/// Several can come at once, and Windows shows them one after the other.
struct Needed {
    left: u32,
    last: Option<Instant>,
}
impl Needed {
    fn add(&mut self, now: Instant) {
        self.left = if self.any(now) { self.left + 1 } else { 1 };
        self.last = Some(now);
    }
    fn any(&self, now: Instant) -> bool {
        self.left > 0 && self.last.is_some_and(|t| now.saturating_duration_since(t) < LATE)
    }
    fn gone(&mut self) {
        self.left = self.left.saturating_sub(1);
    }
}
fn needed() -> std::sync::MutexGuard<'static, Needed> {
    NEEDED.lock().unwrap_or_else(|e| e.into_inner())
}
static LAST: AtomicIsize = AtomicIsize::new(0);

/// Whether ours are to be the only ones.
pub fn hide(on: bool) {
    if OFF.swap(on, Relaxed) && !on {
        show();
    }
}
/// Let this one be seen, until it goes away.
pub fn need() {
    if OFF.load(Relaxed) {
        needed().add(Instant::now());
        show();
    }
}
fn show() {
    let h = crate::util::hwnd(LAST.load(Relaxed));
    unsafe {
        if IsWindow(Some(h)).as_bool() && is_banner(h) {
            let _ = ShowWindowAsync(h, SW_SHOWNA);
        }
    }
}

/// Narrow, and at the edge of the screen. The other windows of that program, such as the lists of the taskbar, are not.
fn fits(r: RECT, screen: RECT, dpi: u32) -> bool {
    let wide = (WIDTH * dpi as f32 / 96.0).round() as i32;
    (r.right - r.left - wide).abs() <= 2 && ((r.right - screen.right).abs() <= 2 || (r.left - screen.left).abs() <= 2)
}
fn program(h: HWND) -> Option<String> {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    crate::util::process_path(pid)
}
fn is_banner(h: HWND) -> bool {
    unsafe {
        let mut r = RECT::default();
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        crate::wins::class(h) == CLASS
            && GetWindowRect(h, &mut r).is_ok()
            && GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m).as_bool()
            && fits(r, m.rcMonitor, GetDpiForWindow(h))
            && program(h).is_some_and(|p| p.to_lowercase().ends_with("\\shellexperiencehost.exe"))
    }
}
/// A window of that class has appeared. `true` if it was a banner, which means that there is news.
pub(crate) fn shown(h: HWND) -> bool {
    if !is_banner(h) {
        return false;
    }
    LAST.store(crate::util::id(h), Relaxed);
    if OFF.load(Relaxed) && !needed().any(Instant::now()) {
        unsafe {
            let _ = ShowWindowAsync(h, SW_HIDE);
        }
    }
    true
}
/// It is gone, and whatever needed it as well.
pub(crate) fn gone(h: HWND) {
    if crate::util::id(h) == LAST.load(Relaxed) {
        needed().gone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_banner_that_is_needed_is_let_through_once() {
        let (mut n, t) = (Needed { left: 0, last: None }, Instant::now());
        assert!(!n.any(t));
        n.add(t);
        n.add(t);
        n.gone();
        assert!(n.any(t), "the second one waits for the first to go");
        n.gone();
        assert!(!n.any(t));
        n.gone();
        n.add(t);
        assert!(n.any(t) && !n.any(t + LATE), "one that never came lets no other through");
        n.add(t + LATE);
        n.gone();
        assert!(!n.any(t + LATE));
    }
    #[test]
    fn a_banner_is_told_from_the_lists_of_the_taskbar() {
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        let screen = r(0, 0, 1920, 1080);
        assert!(fits(r(1524, 1080, 1920, 1080), screen, 96) && fits(r(1524, 928, 1920, 1080), screen, 96));
        assert!(!fits(r(1156, 710, 1474, 1032), screen, 96) && !fits(r(0, 0, 1, 1), screen, 96));
        assert!(fits(r(3246, 1800, 3840, 2160), r(0, 0, 3840, 2160), 144));
    }
}
