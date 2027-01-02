//! The windows in which a program asks for a file: *Open*, *Save As*, *Select Folder*. They belong to the program, which waits for
//! them. So they stay, but nobody sees them: ours stands there instead, and what was chosen in it is typed into theirs.
use crate::util::{hwnd, id, text, thread};
use smooth_core::chooser;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::OnceLock;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, IsWindowEnabled, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Whether to take their place.
pub static ON: AtomicBool = AtomicBool::new(false);
/// Left at a window of theirs: that we have seen it, and that ours is there.
const SEEN: PCWSTR = w!("Clearpane.seen");
const STANDS: PCWSTR = w!("Clearpane.stands");
/// What they call their parts.
const NAME: i32 = 1148;
const KINDS: i32 = 1136;
const FOLDER: i32 = 1152;
const ADDRESS: i32 = 1001;
/// TDM_CLICK_BUTTON
const CLICK: u32 = WM_USER + 102;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Open,
    Save,
    Folder,
}
/// What a program wants to know.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub kind: Kind,
    pub title: String,
    pub name: String,
    /// Where it begins: a path, or what Windows calls the place.
    pub at: String,
    pub kinds: Vec<String>,
    pub of: usize,
    /// More than one file will do. To be sure, ask `many`.
    pub many: bool,
    /// What is on its buttons.
    pub yes: String,
    pub no: String,
}
/// How it is going after we have answered.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Now {
    Gone,
    Waits,
    /// Something has to be said about the answer first.
    Says(isize),
}

fn send(h: HWND, m: u32, w: usize, l: isize) -> isize {
    let mut r = 0;
    // A program that hangs does not hang us.
    unsafe { SendMessageTimeoutW(h, m, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG, 1500, Some(&mut r)) };
    r as isize
}
fn says(h: HWND) -> String {
    let n = send(h, WM_GETTEXTLENGTH, 0, 0).clamp(0, 60_000) as usize;
    let mut b = vec![0u16; n + 2];
    send(h, WM_GETTEXT, b.len(), b.as_mut_ptr() as isize);
    text(&b)
}
/// Without the mark for the key that presses it.
fn plain(s: &str) -> String {
    // In some languages it stands behind, in brackets.
    let s = s.split("(&").next().unwrap_or(s);
    s.replace('&', "").trim().to_string()
}
fn class(h: HWND) -> String {
    crate::wins::class(h)
}
fn number(h: HWND) -> i32 {
    unsafe { GetDlgCtrlID(h) }
}
fn seen(h: HWND) -> bool {
    unsafe { IsWindowVisible(h) }.as_bool()
}
/// All there is in a window.
fn inside(h: HWND) -> Vec<HWND> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) };
        true.into()
    }
    let mut v = vec![];
    unsafe {
        let _ = EnumChildWindows(Some(h), Some(each), LPARAM(&mut v as *mut Vec<HWND> as isize));
    }
    v
}
fn up(h: HWND) -> HWND {
    unsafe { GetAncestor(h, GA_PARENT) }
}

struct Parts {
    kind: Kind,
    name: HWND,
    kinds: Option<HWND>,
    address: Option<HWND>,
}
/// What it is made of. `None` if it is another window, an old one, or one the program has put more into: that only Windows can show.
fn parts(h: HWND) -> Option<Parts> {
    let all = inside(h);
    let inner = *all.iter().find(|c| class(**c) == "DUIViewWndClassName")?;
    let (mut name, mut kinds, mut address, mut kind) = (None, None, None, Kind::Save);
    for c in &all {
        let (top, what, n) = (up(*c) == h, class(*c), number(*c));
        if top && seen(*c) && matches!(what.as_str(), "Button" | "ComboBox" | "Edit" | "SysLink" | "#32770") && ![1, 2, 1038, KINDS, FOLDER].contains(&n) {
            return None;
        }
        match (what.as_str(), n) {
            ("Edit", NAME) => (name, kind) = (Some(*c), Kind::Open),
            ("Edit", FOLDER) if top => (name, kind) = (Some(*c), Kind::Folder),
            ("ComboBox", KINDS) if top => kinds = Some(*c),
            ("ToolbarWindow32", ADDRESS) => address = Some(*c),
            _ => {}
        }
        // Those of *Save As* are in another window, which has more of them if the program wants to know more.
        if what == "FloatNotifySink" && unsafe { IsChild(inner, *c) }.as_bool() && seen(*c) {
            let what = inside(*c);
            let edit = what.iter().find(|c| class(**c) == "Edit");
            let list = what.iter().find(|c| class(**c) == "ComboBox");
            match (edit, list) {
                (Some(e), Some(_)) if name.is_none() => name = Some(*e),
                (None, Some(l)) if kinds.is_none() => kinds = Some(*l),
                _ => return None,
            }
        }
    }
    Some(Parts { kind, name: name?, kinds, address })
}

fn style(h: HWND) -> isize {
    unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) }
}
const AWAY: isize = (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) as isize;
/// It is there for its program, but not for anybody else. `false` if it belongs to somebody with more rights.
fn put_away(h: HWND) -> bool {
    unsafe {
        SetWindowLongPtrW(h, GWL_EXSTYLE, style(h) | AWAY);
        style(h) & AWAY == AWAY && SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA).is_ok()
    }
}
/// Show the one of Windows after all.
pub fn give_back(h: isize) {
    let h = hwnd(h);
    unsafe {
        if IsWindow(Some(h)).as_bool() && style(h) & AWAY == AWAY {
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
            SetWindowLongPtrW(h, GWL_EXSTYLE, style(h) & !AWAY);
            let _ = RemovePropW(h, STANDS);
            crate::util::foreground(h);
        }
    }
}

type Ours = Box<dyn Fn(isize) -> Option<std::process::Child> + Send + Sync>;
static OURS: OnceLock<Ours> = OnceLock::new();
/// How to bring up ours for one of theirs.
pub fn instead(ours: impl Fn(isize) -> Option<std::process::Child> + Send + Sync + 'static) {
    let _ = OURS.set(Box::new(ours));
}
pub(crate) fn on() -> bool {
    ON.load(Relaxed)
}
/// With Shift held it stays the one of Windows, like everything else.
fn wanted(h: HWND) -> bool {
    ON.load(Relaxed) && unsafe { GetAsyncKeyState(VK_SHIFT.0 as i32) >= 0 && GetPropW(h, SEEN).is_invalid() }
}
/// The list inside of a dialog was made, a good moment before the dialog itself is shown. Hidden now, it never flashes up, and ours
/// can get ready. Whether the program has put more into it shows later: then ours ends, and it gets its window back.
pub(crate) fn coming(list: HWND) {
    let h = unsafe { GetAncestor(list, GA_ROOT) };
    if class(h) == "#32770" && !seen(h) && wanted(h) {
        replace(h);
    }
}
/// A dialog of some program was shown. Called for every one, so the class was checked already.
pub(crate) fn shown(h: HWND) {
    if wanted(h) && parts(h).is_some() {
        replace(h);
    }
}
fn replace(h: HWND) {
    let Some(ours) = OURS.get() else { return };
    if unsafe { SetPropW(h, SEEN, Some(HANDLE(1 as _))) }.is_err() {
        return;
    }
    let h = id(h);
    // Its program is busy with it, and hiding it waits for that.
    thread("dialog", move || {
        let ours = ours(h);
        let away = put_away(hwnd(h));
        // Whatever happens to ours: the program must not wait for a window that nobody can see.
        if let Some(mut c) = ours {
            if !away {
                let _ = c.kill();
            }
            let since = std::time::Instant::now();
            while let Ok(None) = c.try_wait() {
                std::thread::sleep(std::time::Duration::from_millis(50));
                if since.elapsed().as_secs() > 8 && unsafe { IsWindow(Some(hwnd(h))).as_bool() && GetPropW(hwnd(h), STANDS).is_invalid() } {
                    let _ = c.kill();
                }
            }
        }
        give_back(h);
    });
}
/// The same for those in our own programs, which are not told of when they are shown, only when they come to the front.
pub(crate) fn front(h: HWND) {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    if pid == unsafe { GetCurrentProcessId() } && class(h) == "#32770" {
        shown(h);
    }
}

/// Everything it asks. It takes a moment until it knows itself where it is.
pub fn read(h: isize) -> Option<Asked> {
    let h = hwnd(h);
    // Ours may be there before it is.
    for _ in 0..1600 {
        if seen(h) || unsafe { !IsWindow(Some(h)) }.as_bool() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let p = parts(h)?;
    let mut at = String::new();
    for _ in 0..40 {
        at = address(&p);
        if !at.is_empty() || unsafe { !IsWindow(Some(h)) }.as_bool() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    let item = |n| unsafe { GetDlgItem(Some(h), n) }.map(|b| plain(&says(b))).unwrap_or_default();
    let (kinds, of) = p.kinds.map(kinds).unwrap_or_default();
    Some(Asked { kind: p.kind, title: says(h), name: says(p.name), at, kinds, of, many: p.kind == Kind::Open, yes: item(1), no: item(2) })
}
fn address(p: &Parts) -> String {
    p.address.map(says).map(|s| chooser::address(&s).to_string()).unwrap_or_default()
}
/// The folder it is in, once it knows.
pub fn at(h: isize) -> Option<String> {
    Some(address(&parts(hwnd(h))?)).filter(|s| !s.is_empty())
}
fn kinds(list: HWND) -> (Vec<String>, usize) {
    let n = send(list, CB_GETCOUNT, 0, 0).clamp(0, 400) as usize;
    let all = (0..n).map(|i| {
        let mut b = vec![0u16; send(list, CB_GETLBTEXTLEN, i, 0).clamp(0, 60_000) as usize + 2];
        send(list, CB_GETLBTEXT, i, b.as_mut_ptr() as isize);
        text(&b)
    });
    (all.collect(), send(list, CB_GETCURSEL, 0, 0).max(0) as usize)
}
/// Whether several can be chosen in its list. Takes up to a second, and needs a thread of its own.
pub fn many(h: isize) -> bool {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let r = can_many(hwnd(h)).unwrap_or(false);
    unsafe { CoUninitialize() };
    r
}
fn can_many(h: HWND) -> Option<bool> {
    let list = inside(h).into_iter().find(|c| class(*c) == "DirectUIHWND" && class(up(*c)) == "SHELLDLL_DefView")?;
    unsafe {
        let ui: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
        if let Ok(ui) = ui.cast::<IUIAutomation2>() {
            let _ = ui.SetConnectionTimeout(1500);
            let _ = ui.SetTransactionTimeout(1500);
        }
        let one = ui.CreatePropertyCondition(UIA_IsSelectionPatternAvailablePropertyId, &true.into()).ok()?;
        let e = ui.ElementFromHandle(list).ok()?.FindFirst(TreeScope_Subtree, &one).ok()?;
        let p: IUIAutomationSelectionPattern = e.GetCurrentPatternAs(UIA_SelectionPatternId).ok()?;
        p.CurrentCanSelectMultiple().ok().map(|b| b.as_bool())
    }
}

/// The window it belongs to.
pub fn owner(h: isize) -> isize {
    unsafe { GetWindow(hwnd(h), GW_OWNER) }.map(id).unwrap_or(0)
}
/// Ours is there now.
pub fn stand(h: isize) {
    unsafe {
        let _ = SetPropW(hwnd(h), STANDS, Some(HANDLE(1 as _)));
    }
}
/// Another kind of file. The program may want another ending for it: what it makes of the name.
pub fn take_kind(h: isize, n: usize) -> Option<String> {
    let p = parts(hwnd(h))?;
    let list = p.kinds?;
    send(list, CB_SETCURSEL, n, 0);
    let w = (CBN_SELCHANGE as usize) << 16 | number(list) as u16 as usize;
    send(up(list), WM_COMMAND, w, list.0 as isize);
    Some(says(p.name))
}
/// Type a name into its field, as it is while ours is being used.
pub fn write(h: isize, name: &str) -> bool {
    let Some(p) = parts(hwnd(h)) else { return false };
    let t = HSTRING::from(name);
    send(p.name, WM_SETTEXT, 0, t.as_ptr() as isize);
    says(p.name) == name
}
/// Answer with a path, or several in quotation marks.
pub fn answer(h: isize, what: &str) -> bool {
    write(h, what) && press(h, IDOK.0)
}
pub fn cancel(h: isize) {
    // A press would be lost while the window is not the active one.
    unsafe {
        if let Ok(b) = GetDlgItem(Some(hwnd(h)), IDCANCEL.0) {
            let _ = PostMessageW(Some(hwnd(h)), WM_COMMAND, WPARAM(IDCANCEL.0 as usize), LPARAM(b.0 as isize));
        }
    }
}
fn press(h: isize, n: i32) -> bool {
    unsafe {
        let Ok(b) = GetDlgItem(Some(hwnd(h)), n) else { return false };
        // Whatever it shows next may come to the front.
        let _ = AllowSetForegroundWindow(crate::wins::pid(hwnd(h)));
        // Only telling the window about it is not enough: it does not look at the name of a folder then.
        PostMessageW(Some(b), BM_CLICK, WPARAM(0), LPARAM(0)).is_ok()
    }
}
pub fn now(h: isize) -> Now {
    let h = hwnd(h);
    unsafe {
        if !IsWindow(Some(h)).as_bool() || !seen(h) {
            return Now::Gone;
        }
        if IsWindowEnabled(h).as_bool() {
            return Now::Waits;
        }
        unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
            unsafe {
                let of = &mut *(l.0 as *mut (HWND, HWND));
                if IsWindowVisible(h).as_bool() && GetWindow(h, GW_OWNER).is_ok_and(|o| o == of.0) && IsWindowEnabled(h).as_bool() {
                    of.1 = h;
                    return false.into();
                }
            }
            true.into()
        }
        let mut of = (h, HWND::default());
        let _ = EnumThreadWindows(GetWindowThreadProcessId(h, None), Some(each), LPARAM(&mut of as *mut (HWND, HWND) as isize));
        if of.1.is_invalid() {
            Now::Waits
        } else {
            Now::Says(id(of.1))
        }
    }
}
/// What it asks is asked by us.
pub fn hush(q: isize) -> bool {
    class(hwnd(q)) == "#32770" && put_away(hwnd(q))
}
pub fn reply(q: isize, yes: bool) {
    push(q, if yes { IDYES } else { IDNO });
}
/// It only had something to say. Whatever really asks has no such button, and stays.
pub fn heard(q: isize) {
    push(q, IDOK);
}
fn push(q: isize, n: MESSAGEBOX_RESULT) {
    unsafe {
        let q = hwnd(q);
        // One kind has real buttons, the other wants to be told.
        let old = GetDlgItem(Some(q), n.0);
        let _ = match old {
            Ok(b) => PostMessageW(Some(q), WM_COMMAND, WPARAM(n.0 as usize), LPARAM(b.0 as isize)),
            Err(_) => PostMessageW(Some(q), CLICK, WPARAM(n.0 as usize), LPARAM(0)),
        };
    }
}
/// Has it come to the front? That happens when somebody clicks into the program that waits for it.
pub fn in_front(h: isize) -> bool {
    unsafe { GetForegroundWindow() == hwnd(h) }
}
/// Where it stands, and whether its program is always above the others.
pub fn place(h: isize) -> ((i32, i32, i32, i32), bool) {
    unsafe {
        let mut r = RECT::default();
        let _ = GetWindowRect(hwnd(h), &mut r);
        let above = GetWindow(hwnd(h), GW_OWNER).is_ok_and(|o| style(o) & WS_EX_TOPMOST.0 as isize != 0);
        ((r.left, r.top, r.right, r.bottom), above)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_on_its_buttons_are_left_out() {
        assert_eq!(plain("&Save"), "Save");
        assert_eq!(plain("\u{4FDD}\u{5B58}(&S)"), "\u{4FDD}\u{5B58}");
        assert_eq!(plain("Select Folder"), "Select Folder");
    }
    #[test]
    fn another_window_is_left_alone() {
        unsafe {
            let h = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("x"), WS_POPUP, 0, 0, 9, 9, None, None, None, None).unwrap();
            assert!(parts(h).is_none());
            assert!(read(id(h)).is_none());
            let _ = DestroyWindow(h);
            assert_eq!(now(id(h)), Now::Gone);
        }
    }
}
