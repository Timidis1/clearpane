//! The icons on the desktop. They belong to Explorer, which is asked for everything through the interfaces it offers:
//! nothing of ours runs inside it.
use crate::fileop::alone;
use crate::util::{foreground, id, reg_bytes, reg_keys, reg_names, reg_text, take, thread};
use crate::Post;
use smooth_core::files;
use smooth_core::right::{Answer, Right, Step};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows::Win32::Storage::EnhancedStorage::*;
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::{HKEY_CLASSES_ROOT, HKEY_CURRENT_USER};
use windows::Win32::System::SystemServices::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{AccessibleObjectFromPoint, IAccessible};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Something on the desktop.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thing {
    /// Empty for what is not a file, like the Recycle Bin.
    pub path: String,
    /// The way Windows writes it, for everything.
    pub full: String,
    pub name: String,
    pub folder: bool,
    pub link: bool,
    pub bin: bool,
    pub rename: bool,
    pub delete: bool,
    pub copy: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum By {
    #[default]
    Name,
    Size,
    Kind,
    Date,
}
impl By {
    pub const ALL: [By; 4] = [By::Name, By::Size, By::Kind, By::Date];
    fn key(self) -> PROPERTYKEY {
        match self {
            By::Name => PKEY_ItemNameDisplay,
            By::Size => PKEY_Size,
            By::Kind => PKEY_ItemTypeText,
            By::Date => PKEY_DateModified,
        }
    }
}
/// What the desktop looks like now, and what was clicked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spot {
    pub at: (i32, i32),
    /// What is selected. Nothing: the click was beside the icons.
    pub things: Vec<Thing>,
    /// Of an icon, in pixels.
    pub size: i32,
    pub by: Option<By>,
    pub arranged: bool,
    pub grid: bool,
    pub shown: bool,
    pub paste: bool,
}

/// Is this window the desktop, icons included?
pub fn is_desktop(h: HWND) -> bool {
    use crate::wins::class;
    unsafe { matches!(class(h).as_str(), "SysListView32" | "SHELLDLL_DefView" | "Progman" | "WorkerW") && matches!(class(GetAncestor(h, GA_ROOT)).as_str(), "Progman" | "WorkerW") }
}

struct Desktop {
    shell: IShellView,
    view: IFolderView2,
    win: HWND,
}
impl Desktop {
    fn front(&self) {
        unsafe { foreground(GetAncestor(self.win, GA_ROOT)) };
    }
}
pub(crate) fn windows_of_explorer() -> Result<IShellWindows> {
    unsafe { CoCreateInstance(&ShellWindows, None, CLSCTX_ALL) }
}
/// Fresh every time: Explorer may have been started again since.
fn desktop() -> Result<Desktop> {
    unsafe {
        let all = windows_of_explorer()?;
        let (none, mut h) = (VARIANT::default(), 0);
        let found = all.FindWindowSW(&none, &none, SWC_DESKTOP, &mut h, SWFO_NEEDDISPATCH)?;
        let browser: IShellBrowser = found.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
        let shell = browser.QueryActiveShellView()?;
        let win = shell.GetWindow()?;
        Ok(Desktop { view: shell.cast()?, shell, win })
    }
}

fn things(v: &IFolderView2) -> Vec<Thing> {
    unsafe {
        // Without a selection this is an error.
        let Ok(all) = v.GetSelection(false) else { return vec![] };
        let n = all.GetCount().unwrap_or(0);
        (0..n).filter_map(|i| thing(&all.GetItemAt(i).ok()?)).collect()
    }
}
fn thing(i: &IShellItem) -> Option<Thing> {
    unsafe {
        let name = i.GetDisplayName(SIGDN_NORMALDISPLAY).ok().map(take)?;
        let full = i.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).ok().map(take).unwrap_or_default();
        let ask = SFGAO_FOLDER | SFGAO_STREAM | SFGAO_LINK | SFGAO_FILESYSTEM | SFGAO_CANRENAME | SFGAO_CANDELETE | SFGAO_CANCOPY;
        let has = i.GetAttributes(ask).unwrap_or_default();
        let is = |f: SFGAO_FLAGS| has.0 & f.0 != 0;
        let file = is(SFGAO_FILESYSTEM);
        Some(Thing {
            name,
            // An archive is both a folder and a file.
            folder: is(SFGAO_FOLDER) && !is(SFGAO_STREAM),
            link: is(SFGAO_LINK),
            bin: full.eq_ignore_ascii_case("::{645FF040-5081-101B-9F08-00AA002F954E}"),
            rename: is(SFGAO_CANRENAME),
            delete: file && is(SFGAO_CANDELETE),
            copy: file && is(SFGAO_CANCOPY),
            path: if file { full.clone() } else { String::new() },
            full,
        })
    }
}

/// The number of the icon at a place on the screen.
fn icon_at(x: i32, y: i32) -> Option<i32> {
    unsafe {
        let (mut a, mut child): (Option<IAccessible>, _) = (None, VARIANT::default());
        AccessibleObjectFromPoint(POINT { x, y }, &mut a, &mut child).ok()?;
        a?;
        i32::try_from(&child).ok().filter(|n| *n > 0).map(|n| n - 1)
    }
}

/// What a click here is about. Selects what is under it, as every click with the right button does.
/// `keys`: asked for with the keyboard, about whatever is selected.
fn look(x: i32, y: i32, keys: bool) -> Result<Spot> {
    let d = desktop()?;
    // A press here would have brought it to the front.
    d.front();
    unsafe {
        let mut at = (x, y);
        if keys {
            let chosen = d.view.GetSelectedItem(-1).ok().filter(|n| *n >= 0);
            if let Some(p) = chosen.and_then(|n| place(&d, n)) {
                at = p;
            }
        } else {
            match icon_at(x, y) {
                Some(n) => {
                    let p = d.view.Item(n)?;
                    let is = d.view.GetSelectionState(p).unwrap_or(0) & SVSI_SELECT.0 as u32 != 0;
                    CoTaskMemFree(Some(p as _));
                    let how = SVSI_SELECT.0 | SVSI_FOCUSED.0 | if is { 0 } else { SVSI_DESELECTOTHERS.0 };
                    d.view.SelectItem(n, how as u32)?;
                }
                None => d.shell.SelectItem(std::ptr::null(), SVSI_DESELECTOTHERS.0 as u32)?,
            }
        }
        let (mut mode, mut size) = (FOLDERVIEWMODE::default(), 0);
        let _ = d.view.GetViewModeAndIconSize(&mut mode, &mut size);
        let flags = d.view.GetCurrentFolderFlags().unwrap_or(0);
        let mut col = [SORTCOLUMN::default()];
        let by = d.view.GetSortColumns(&mut col).ok().and_then(|_| By::ALL.into_iter().find(|b| b.key() == col[0].propkey));
        Ok(Spot {
            at,
            things: things(&d.view),
            size,
            by,
            arranged: flags & FWF_AUTOARRANGE.0 as u32 != 0,
            grid: flags & FWF_SNAPTOGRID.0 as u32 != 0,
            shown: list(d.win).is_ok_and(|l| IsWindowVisible(l).as_bool()),
            paste: crate::clipboard::has_files(),
        })
    }
}
fn list(view: HWND) -> Result<HWND> {
    unsafe { FindWindowExW(Some(view), None, w!("SysListView32"), None) }
}
/// Somewhere on an icon, on the screen.
fn place(d: &Desktop, n: i32) -> Option<(i32, i32)> {
    unsafe {
        let p = d.view.Item(n).ok()?;
        let at = d.view.GetItemPosition(p);
        CoTaskMemFree(Some(p as _));
        let (mut at, mut each) = (at.ok()?, POINT::default());
        let _ = d.view.GetSpacing(&mut each);
        let _ = ClientToScreen(d.win, &mut at);
        Some((at.x + each.x / 4, at.y + each.y / 4))
    }
}

/// A click on the desktop, or what may be made there.
pub enum Event {
    Asked(Spot),
    /// Ending and name of every kind of file that programs offer.
    Kinds(Vec<(String, String)>),
}

/// One at a time, in case Explorer takes long to answer.
static BUSY: AtomicBool = AtomicBool::new(false);
fn asked(x: i32, y: i32, keys: bool, post: Post<Event>) {
    if BUSY.swap(true, Relaxed) {
        return;
    }
    alone(move || {
        let r = look(x, y, keys);
        BUSY.store(false, Relaxed);
        match r {
            Ok(s) => {
                let beside = s.things.is_empty();
                post(Event::Asked(s));
                if beside {
                    post(Event::Kinds(kinds()));
                }
            }
            // Better the menu of Windows than none.
            Err(_) => {
                let _ = carry_out(&Do::Windows, (x, y));
            }
        }
    });
}
/// The menu key was pressed while the desktop is in front.
pub fn ask(post: Post<Event>) {
    let (x, y) = crate::util::cursor();
    asked(x, y, true, post);
}

const TEMPLATES: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Discardable\PostSetup\ShellNew";
/// Where the registry says how a new file of this kind begins.
fn template(ext: &str) -> Option<String> {
    let of = |k: String| {
        let has = reg_names(HKEY_CLASSES_ROOT, &k);
        has.iter().any(|n| ["NullFile", "Data", "FileName"].iter().any(|x| n.eq_ignore_ascii_case(x))).then_some(k)
    };
    let kind = reg_text(HKEY_CLASSES_ROOT, ext, "").unwrap_or_default();
    of(format!(r"{ext}\ShellNew")).or_else(|| of(format!(r"{ext}\{kind}\ShellNew"))).or_else(|| reg_keys(HKEY_CLASSES_ROOT, ext).into_iter().find_map(|k| of(format!(r"{ext}\{k}\ShellNew"))))
}
/// What Explorer offers under New, except for folders and shortcuts.
pub fn kinds() -> Vec<(String, String)> {
    let Some(b) = reg_bytes(HKEY_CURRENT_USER, TEMPLATES, "Classes") else { return vec![] };
    let w: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    let all = String::from_utf16_lossy(&w);
    let mut v: Vec<_> =
        all.split('\0').filter(|e| e.starts_with('.') && !matches!(*e, ".lnk" | ".library-ms") && template(e).is_some()).map(|e| (e.to_string(), kind_name(e))).filter(|k| !k.1.is_empty()).collect();
    // Notepad says it in a place of its own.
    if !v.iter().any(|k| k.0 == ".txt") {
        v.insert(0, (".txt".into(), kind_name(".txt")));
    }
    v.truncate(12);
    v
}
fn kind_name(ext: &str) -> String {
    let mut i = SHFILEINFOW::default();
    unsafe { SHGetFileInfoW(&HSTRING::from(ext), FILE_ATTRIBUTE_NORMAL, Some(&mut i), size_of::<SHFILEINFOW>() as u32, SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES) };
    crate::util::text(&i.szTypeName)
}
fn home() -> Result<String> {
    unsafe { SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).map(take) }
}
/// A file that is there already is never touched.
pub fn new_file(dir: &str, ext: &str) -> Result<String> {
    let name = kind_name(ext);
    let name = files::free_name(&name, |n| std::path::Path::new(&files::join(dir, &format!("{n}{ext}"))).exists());
    let path = files::join(dir, &format!("{name}{ext}"));
    let key = template(ext).unwrap_or_default();
    let from = reg_text(HKEY_CLASSES_ROOT, &key, "FileName").and_then(|f| {
        let win = std::env::var("SystemRoot").unwrap_or_default();
        [f.clone(), format!(r"{win}\ShellNew\{f}")].into_iter().find(|f| std::path::Path::new(f).is_file())
    });
    let what = match from {
        Some(f) => std::fs::read(f)?,
        None => reg_bytes(HKEY_CLASSES_ROOT, &key, "Data").unwrap_or_default(),
    };
    std::io::Write::write_all(&mut std::fs::File::create_new(&path)?, &what)?;
    Ok(path)
}

/// What a line of the menu does.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    /// With whatever is selected, the way Explorer does it.
    Verb(Verb),
    Rename,
    OpenWith(String),
    Paint(String),
    /// These, to a folder that is still to be chosen.
    MoveTo(Vec<String>),
    EmptyBin,
    Paste,
    /// Whatever is selected. `true`: for good.
    Delete(bool),
    NewFolder(String),
    /// By its ending.
    NewFile(String),
    Icons(i32),
    Sort(By),
    Arrange(bool),
    Grid(bool),
    Show,
    Refresh,
    Terminal,
    /// The menu of Windows, with whatever other programs have put into it.
    Windows,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Open,
    Admin,
    Cut,
    Copy,
    Delete,
    Share,
    Properties,
}

/// On a thread of its own. `failed` gets what went wrong.
pub fn act(what: Do, at: (i32, i32), failed: impl FnOnce(String) + Send + 'static) {
    alone(move || match carry_out(&what, at) {
        // Somebody thought better of it.
        Err(e) if e.code() != ERROR_CANCELLED.to_hresult() && e.code() != COPYENGINE_E_USER_CANCELLED => failed(e.message()),
        _ => {}
    });
}
fn carry_out(what: &Do, at: (i32, i32)) -> Result<()> {
    unsafe {
        let d = desktop()?;
        let explorer = {
            let mut pid = 0;
            GetWindowThreadProcessId(d.win, Some(&mut pid));
            pid
        };
        let flag = |f: FOLDERFLAGS, on: bool| d.view.SetCurrentFolderFlags(f.0 as u32, if on { f.0 as u32 } else { 0 });
        match what {
            // The Recycle Bin and the like are nothing we could delete.
            Do::Delete(_) if things(&d.view).iter().any(|t| !t.delete) => d.view.InvokeVerbOnSelection(s!("delete")),
            Do::Verb(Verb::Delete) if crate::carry::wanted() => carry_out(&Do::Delete(false), at),
            Do::Delete(forever) => {
                let v = things(&d.view).into_iter().map(|t| t.path).collect::<Vec<_>>();
                if !v.is_empty() {
                    crate::fileop::carry_out(&crate::fileop::Job::Delete(v, *forever), id(d.win));
                }
                Ok(())
            }
            Do::Verb(v) => {
                d.front();
                // What opens comes from Explorer, and may come to the front.
                let _ = AllowSetForegroundWindow(explorer);
                d.view.InvokeVerbOnSelection(match v {
                    Verb::Open => PCSTR::null(),
                    Verb::Admin => s!("runas"),
                    Verb::Cut => s!("cut"),
                    Verb::Copy => s!("copy"),
                    Verb::Delete => s!("delete"),
                    Verb::Share => s!("Windows.ModernShare"),
                    Verb::Properties => s!("properties"),
                })
            }
            Do::Rename => {
                d.front();
                d.view.DoRename()
            }
            Do::OpenWith(p) => crate::fileop::open_with(p, id(d.win)),
            Do::Paint(p) => {
                crate::util::run("mspaint.exe", &format!("\"{p}\""), false);
                Ok(())
            }
            Do::MoveTo(v) => {
                d.front();
                let Some(to) = crate::fileop::choose_folder(id(d.win), &home()?) else { return Ok(()) };
                match crate::fileop::carry_out(&crate::fileop::Job::Move(v.clone(), to), id(d.win)).error {
                    Some(e) => Err(Error::new(E_FAIL, e)),
                    None => Ok(()),
                }
            }
            Do::EmptyBin => {
                crate::fileop::empty_bin(id(d.win));
                Ok(())
            }
            Do::Paste => {
                let Some((v, cut)) = crate::clipboard::files(0) else { return Ok(()) };
                let to = home()?;
                let job = if cut { crate::fileop::Job::Move(v, to) } else { crate::fileop::Job::Copy(v, to) };
                let done = crate::fileop::carry_out(&job, id(d.win));
                if cut && done.error.is_none() {
                    crate::clipboard::clear(0);
                }
                match done.error {
                    Some(e) => Err(Error::new(E_FAIL, e)),
                    None => Ok(()),
                }
            }
            Do::NewFolder(name) => {
                let dir = home()?;
                let name = files::free_name(name, |n| std::path::Path::new(&files::join(&dir, n)).exists());
                let path = files::join(&dir, &name);
                std::fs::create_dir(&path)?;
                name_it(&d, &path, at)
            }
            Do::NewFile(ext) => name_it(&d, &new_file(&home()?, ext)?, at),
            Do::Icons(px) => d.view.SetViewModeAndIconSize(FVM_ICON, *px),
            Do::Sort(by) => {
                // The newest and the biggest first, like in Explorer.
                let direction = if matches!(by, By::Date | By::Size) { SORT_DESCENDING } else { SORT_ASCENDING };
                d.view.SetSortColumns(&[SORTCOLUMN { propkey: by.key(), direction }])
            }
            Do::Arrange(on) => flag(FWF_AUTOARRANGE, *on),
            Do::Grid(on) => flag(FWF_SNAPTOGRID, *on),
            // The command behind the line in its own menu, which also remembers it.
            Do::Show => PostMessageW(Some(d.win), WM_COMMAND, WPARAM(0x7402), LPARAM(0)),
            Do::Refresh => d.shell.Refresh(),
            Do::Terminal => {
                crate::util::run("wt.exe", &format!("-d \"{}\"", home()?), false);
                Ok(())
            }
            Do::Windows => {
                d.front();
                let _ = AllowSetForegroundWindow(explorer);
                let from = list(d.win).unwrap_or(d.win);
                let place = (at.1 as u32) << 16 | at.0 as u32 & 0xffff;
                PostMessageW(Some(d.win), WM_CONTEXTMENU, WPARAM(from.0 as usize), LPARAM(place as i32 as isize))
            }
        }
    }
}
/// Put something new where the menu was, ready to be named.
fn name_it(d: &Desktop, path: &str, at: (i32, i32)) -> Result<()> {
    unsafe {
        let whole = ILCreateFromPathW(&HSTRING::from(path));
        if whole.is_null() {
            return Err(ERROR_FILE_NOT_FOUND.to_hresult().into());
        }
        SHChangeNotify(if std::path::Path::new(path).is_dir() { SHCNE_MKDIR } else { SHCNE_CREATE }, SHCNF_IDLIST, Some(whole as _), None);
        d.front();
        let one = ILFindLastID(whole) as *const ITEMIDLIST;
        let how = SVSI_SELECT.0 | SVSI_DESELECTOTHERS.0 | SVSI_FOCUSED.0 | SVSI_POSITIONITEM.0 | SVSI_EDIT.0;
        let mut p = POINT { x: at.0, y: at.1 };
        let _ = ScreenToClient(d.win, &mut p);
        let mut r = Ok(());
        // Explorer has to notice it first.
        for _ in 0..40 {
            std::thread::sleep(std::time::Duration::from_millis(25));
            if d.view.GetItemPosition(one).is_ok() {
                r = d.view.SelectAndPositionItems(1, &one, Some(&p), how as u32);
                break;
            }
        }
        ILFree(Some(whole));
        r
    }
}
/// Is there a Windows Terminal to open?
pub fn has_terminal() -> bool {
    std::env::var("LOCALAPPDATA").is_ok_and(|d| std::fs::symlink_metadata(format!(r"{d}\Microsoft\WindowsApps\wt.exe")).is_ok())
}

// ---- The right button

/// On what we press ourselves.
const OURS: usize = 0x434c_5052;
static THREAD: AtomicU32 = AtomicU32::new(0);
thread_local! {
    static RIGHT: RefCell<Right> = Default::default();
    static POST: RefCell<Option<Post<Event>>> = const { RefCell::new(None) };
    static HELD: Cell<bool> = const { Cell::new(false) };
}
/// Every movement of the mouse waits for this, so it does nothing unless the right button was pressed on the desktop.
unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let m = w.0 as u32;
        if code != HC_ACTION as i32 || !HELD.get() && m != WM_RBUTTONDOWN {
            return CallNextHookEx(None, code, w, l);
        }
        let e = &*(l.0 as *const MSLLHOOKSTRUCT);
        if e.dwExtraInfo == OURS {
            return CallNextHookEx(None, code, w, l);
        }
        let step = match m {
            WM_RBUTTONDOWN => Step::Down { ours: GetAsyncKeyState(VK_SHIFT.0 as i32) >= 0 && GetAsyncKeyState(VK_LBUTTON.0 as i32) >= 0 && is_desktop(WindowFromPoint(e.pt)) },
            WM_MOUSEMOVE => Step::Move,
            WM_RBUTTONUP => Step::Up,
            _ => Step::Other,
        };
        let a = RIGHT.with_borrow_mut(|r| r.step(step, e.pt.x, e.pt.y, GetSystemMetrics(SM_CXDRAG).max(4)));
        HELD.set(a == Answer::Keep || a == Answer::Pass && HELD.get() && m == WM_MOUSEMOVE);
        match a {
            Answer::Pass => {}
            Answer::Keep => return LRESULT(1),
            Answer::HandOn => {
                // Windows swaps the buttons after this, for those who want them swapped.
                let press = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { MOUSEEVENTF_LEFTDOWN } else { MOUSEEVENTF_RIGHTDOWN };
                let i = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: press, dwExtraInfo: OURS, ..Default::default() } } };
                SendInput(&[i], size_of::<INPUT>() as i32);
            }
            Answer::Click(x, y) => {
                if let Some(p) = POST.with_borrow(|p| p.clone()) {
                    asked(x, y, false, p);
                }
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}
/// Take clicks with the right button on the desktop. Does nothing if that is so already.
pub fn start(post: Post<Event>) {
    if THREAD.load(Relaxed) != 0 {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    thread("right button", move || unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        POST.set(Some(post));
        // The first answer takes Explorer up to a second. Nobody waits for it now.
        alone(|| {
            let _ = desktop().map(|d| things(&d.view));
            crate::clipboard::has_files();
        });
        let h = SetWindowsHookExW(WH_MOUSE_LL, Some(hook), None, 0);
        THREAD.store(GetCurrentThreadId(), Relaxed);
        let _ = tx.send(());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {}
        if let Ok(h) = h {
            let _ = UnhookWindowsHookEx(h);
        }
        // Unless the next one is there already.
        let _ = THREAD.compare_exchange(GetCurrentThreadId(), 0, Relaxed, Relaxed);
    });
    let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
}
/// Remove the hook entirely.
pub fn stop() {
    let t = THREAD.load(Relaxed);
    if t != 0 {
        unsafe {
            let _ = PostThreadMessageW(t, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        THREAD.store(0, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Changes nothing. Tells what it sees on the desktop of whoever runs it.
    #[test]
    #[ignore]
    fn the_desktop_answers() {
        std::thread::spawn(|| unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let t = std::time::Instant::now();
            let d = desktop().unwrap();
            println!("found after {:?}, window {}", t.elapsed(), crate::wins::class(d.win));
            println!("{} selected, new: {:?}", things(&d.view).len(), kinds());
            let n = d.view.ItemCount(SVGIO_ALLVIEW).unwrap();
            let mut same = 0;
            for i in 0..n {
                let Some((x, y)) = place(&d, i) else { continue };
                let hit = icon_at(x, y);
                same += (hit == Some(i)) as i32;
                if i < 3 {
                    println!("icon {i} at {x},{y} is desktop {} hit {hit:?}", is_desktop(WindowFromPoint(POINT { x, y })));
                }
            }
            println!("{same} of {n} found at their places");
        })
        .join()
        .unwrap();
    }
}
