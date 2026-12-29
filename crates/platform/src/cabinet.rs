//! Windows of File Explorer that somebody else has opened: its own icon, "Show in folder", another program. They are put
//! aside as they appear, and whoever is in charge hears where they were going. What only Explorer can show stays there.
use crate::desktop::windows_of_explorer;
use crate::fileop::alone;
use crate::util::{foreground, hwnd, id, take};
use smooth_core::files;
use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Whether to take them.
pub static ON: AtomicBool = AtomicBool::new(false);
/// How long Explorer may take to say where it is, and then to select something there.
const ANSWER: Duration = Duration::from_millis(2500);
const SELECT: Duration = Duration::from_millis(300);

/// Where a window of Explorer is, and what it has selected.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    /// The way Windows writes it; `::{…}` for places that are not folders.
    pub at: String,
    pub selected: Option<String>,
}
/// What our file manager is to open instead; `None` for what it cannot show.
pub fn ours(s: &Seen) -> Option<String> {
    let at = s.at.to_uppercase();
    // Home and Quick access are one page in ours.
    if crate::places::QUICK.strip_prefix("shell:") == Some(&at) {
        return Some(files::HOME.into());
    }
    if [files::HOME, files::PC, files::NET, files::BIN, files::GALLERY].contains(&at.as_str()) {
        return Some(at);
    }
    let dir = std::path::Path::new(&s.at);
    let real = !at.starts_with("::") && dir.is_dir();
    real.then(|| s.selected.clone().filter(|f| std::path::Path::new(f).exists()).unwrap_or_else(|| s.at.clone()))
}

thread_local! {
    /// Each one is looked at once. Shown again later, it is somebody's window.
    static KNOWN: RefCell<HashSet<isize>> = Default::default();
}
/// A window of Explorer was shown. Called for every window, so the class was checked already.
pub(crate) fn shown(h: HWND) {
    let new = KNOWN.with_borrow_mut(|k| {
        k.retain(|h| unsafe { IsWindow(Some(hwnd(*h))) }.as_bool());
        k.insert(id(h))
    });
    // With Shift held it stays the one of Windows, like the menu of the desktop.
    if !new || !ON.load(Relaxed) || unsafe { GetAsyncKeyState(VK_SHIFT.0 as i32) } < 0 {
        return;
    }
    unsafe {
        let _ = ShowWindowAsync(h, SW_HIDE);
    }
    let h = id(h);
    alone(move || {
        let to = seen(hwnd(h)).as_ref().and_then(ours);
        let open = OPEN.get().filter(|_| ON.load(Relaxed));
        unsafe {
            if to.zip(open).is_some_and(|(p, open)| open(&p)) {
                let _ = PostMessageW(Some(hwnd(h)), WM_CLOSE, WPARAM(0), LPARAM(0));
            } else {
                let _ = ShowWindow(hwnd(h), SW_SHOW);
                foreground(hwnd(h));
            }
        }
    });
}
type Open = Box<dyn Fn(&str) -> bool + Send + Sync>;
static OPEN: std::sync::OnceLock<Open> = std::sync::OnceLock::new();
/// How to open the file manager; `false` if it did not work.
pub fn instead(open: impl Fn(&str) -> bool + Send + Sync + 'static) {
    let _ = OPEN.set(Box::new(open));
}

/// It enters itself in the list of windows a moment after it appears, and selects a moment after that.
fn seen(h: HWND) -> Option<Seen> {
    let start = Instant::now();
    let mut found: Option<(Seen, Instant)> = None;
    while start.elapsed() < ANSWER {
        if let Some(s) = look(h) {
            let since = found.as_ref().map_or_else(Instant::now, |f| f.1);
            if s.selected.is_some() || s.at.starts_with("::") || since.elapsed() >= SELECT {
                return Some(s);
            }
            found = Some((s, since));
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    found.map(|f| f.0)
}
fn look(h: HWND) -> Option<Seen> {
    unsafe {
        let all = windows_of_explorer().ok()?;
        for i in 0..all.Count().ok()? {
            let one = || -> Result<Option<Seen>> {
                let browser: IShellBrowser = all.Item(&i.into())?.cast::<windows::Win32::System::Com::IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
                if GetAncestor(browser.GetWindow()?, GA_ROOT) != h {
                    return Ok(None);
                }
                let view: IFolderView2 = browser.QueryActiveShellView()?.cast()?;
                let dir: IShellItem = view.GetFolder()?;
                let at = take(dir.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING)?);
                let first = view.GetSelection(false).and_then(|s| s.GetItemAt(0)).and_then(|i| i.GetDisplayName(SIGDN_FILESYSPATH));
                Ok(Some(Seen { at, selected: first.ok().map(take) }))
            };
            if let Ok(Some(s)) = one() {
                return Some(s);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_can_be_shown_is_taken() {
        let win = std::env::var("SystemRoot").unwrap();
        let of = |at: &str, selected: Option<&str>| ours(&Seen { at: at.into(), selected: selected.map(Into::into) });
        assert_eq!(of("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}", None).as_deref(), Some(files::PC));
        assert_eq!(of("::{679f85cb-0220-4080-b29b-5540cc05aab6}", None).as_deref(), Some(files::HOME));
        assert_eq!(of("::{645ff040-5081-101b-9f08-00aa002f954e}", None).as_deref(), Some(files::BIN));
        assert_eq!(of(&win, None), Some(win.clone()));
        let file = format!(r"{win}\explorer.exe");
        assert_eq!(of(&win, Some(&file)), Some(file));
        assert_eq!(of(&win, Some(r"C:\gone\nothing.txt")), Some(win));
        // The Control Panel, a phone, an archive.
        assert_eq!(of("::{26EE0668-A00A-44D7-9371-BEB064C98683}", None), None);
        assert_eq!(of(r"::{20D04FE0-3AEA-1069-A2D8-08002B30309D}\\\?\usb#vid", None), None);
        assert_eq!(of(r"C:\nowhere\files.zip", None), None);
    }
}
