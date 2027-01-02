//! What other programs have put into the menu of Windows. Their code is loaded for it, and not all of it is good, so that
//! happens in a process of its own: it makes the menu, tells what is in it, and does what is chosen.
use crate::fileop::menu_for;
use crate::image::from_hbitmap;
use crate::util::thread;
use smooth_core::extras::{self, Page, Row};
use std::cell::OnceCell;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The option our program is started with for this.
pub const OPTION: &str = "--extras";
/// Longer than this nobody waits for a menu; the first one after a start of Windows may take longer.
const PATIENCE: Duration = Duration::from_secs(6);
const FIRST: Duration = Duration::from_secs(25);
/// So many seconds without a key or the mouse.
const PAUSE: u32 = 3;

/// What the menu is about.
#[derive(Clone, Debug, PartialEq)]
pub enum Of {
    /// The way Windows writes them; `::{…}` for what is not a file.
    Things(Vec<String>),
    /// The open space in a folder; empty for the desktop.
    Space(String),
}
type Got = Box<dyn FnOnce(Option<Vec<Page>>) + Send>;
enum Say {
    /// Have somebody ready.
    Ready,
    Ask(u64, Of, Got),
    Choose(u64, u32),
    Close(u64),
    /// Nobody will ask any more.
    Stop,
}
/// All of it goes through one thread, one after the other.
fn say(what: Say) {
    static TO: OnceLock<Mutex<Sender<Say>>> = OnceLock::new();
    let to = TO.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        thread("extras", move || {
            let mut one: Option<Helper> = None;
            let mut open = 0;
            for what in rx {
                match what {
                    Say::Ready if one.is_none() => one = Helper::new(),
                    Say::Ready => {}
                    Say::Ask(n, of, got) => {
                        open = n;
                        let mut pages = one.as_mut().and_then(|h| h.ask(&of));
                        if pages.is_none() {
                            // It may have come to grief over the menu before.
                            one = Helper::new();
                            pages = one.as_mut().and_then(|h| h.ask(&of));
                        }
                        got(pages);
                    }
                    Say::Choose(n, id) if n == open => {
                        if let Some(h) = one.take() {
                            h.choose(id);
                        }
                        // The next menu is not to wait for the programs to be loaded again.
                        one = Helper::new();
                    }
                    Say::Choose(..) => {}
                    Say::Close(n) => {
                        if let Some(h) = one.as_mut().filter(|_| n == open) {
                            let _ = h.to.write_all(b"close\n");
                        }
                    }
                    Say::Stop => one = None,
                }
            }
        });
        Mutex::new(tx)
    });
    if let Ok(t) = to.lock() {
        let _ = t.send(what);
    }
}
/// Have what other programs bring along loaded, so that the first menu is as fast as the others.
pub fn ready() {
    say(Say::Ready);
}
pub fn stop() {
    say(Say::Stop);
}
/// The menu while it is open. Gone when this is dropped.
pub struct Extras(u64);
impl Extras {
    pub fn choose(self, id: u32) {
        say(Say::Choose(self.0, id));
    }
}
impl Drop for Extras {
    fn drop(&mut self) {
        say(Say::Close(self.0));
    }
}
/// `None` if it could not be made.
pub fn ask(of: Of, got: impl FnOnce(Option<Vec<Page>>) + Send + 'static) -> Extras {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let n = COUNT.fetch_add(1, Relaxed) + 1;
    say(Say::Ask(n, of, Box::new(got)));
    Extras(n)
}

/// The other process, seen from here. It ends when nobody talks to it any more.
struct Helper {
    child: Child,
    to: ChildStdin,
    from: BufReader<ChildStdout>,
    /// It has answered before.
    warm: bool,
}
impl Helper {
    fn new() -> Option<Helper> {
        let exe = std::env::current_exe().ok()?;
        let mut child = Command::new(exe).arg(OPTION).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).spawn().ok()?;
        let (to, from) = (child.stdin.take()?, child.stdout.take()?);
        Some(Helper { child, to, from: BufReader::new(from), warm: false })
    }
    fn ask(&mut self, of: &Of) -> Option<Vec<Page>> {
        let line = match of {
            Of::Things(v) => format!("things\t{}\n", v.join("\t")),
            Of::Space(d) => format!("space\t{d}\n"),
        };
        self.to.write_all(line.as_bytes()).ok()?;
        let pid = self.child.id();
        let patience = if self.warm { PATIENCE } else { FIRST };
        let (done, late) = std::sync::mpsc::channel::<()>();
        thread("extras late", move || {
            if late.recv_timeout(patience) == Err(RecvTimeoutError::Timeout) {
                crate::wins::end(pid);
            }
        });
        let mut text = String::new();
        loop {
            let from = text.len();
            if self.from.read_line(&mut text).ok()? == 0 {
                return None;
            }
            if extras::is_end(&text[from..]) {
                break;
            }
        }
        drop(done);
        self.warm = true;
        extras::read(&text)
    }
    /// From here on it is on its own, until what it opened is closed.
    fn choose(mut self, id: u32) {
        unsafe {
            let _ = AllowSetForegroundWindow(self.child.id());
        }
        let _ = self.to.write_all(format!("{id}\n").as_bytes());
        thread("extras chosen", move || {
            drop((self.to, self.from));
            let _ = self.child.wait();
        });
    }
}

/// What our own menus have already.
const HAVE: [&str; 14] = ["open", "openas", "runas", "cut", "copy", "paste", "delete", "rename", "properties", "copyaspath", "windows.modernshare", "windows.share", "display", "personalize"];
const LINE: u32 = WM_APP + 1;

/// Every kind of file brings in programs that open hidden windows, and for some PCs each of those holds up everything that is on
/// screen for a moment. So it is done ahead only while nobody is there to notice, and not during a game or a film.
fn nobody_looks() -> bool {
    let free = unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| ![QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE].contains(&s));
    free && crate::util::idle_seconds() >= PAUSE
}

/// The process of its own. Each line it is given is a menu to make, the number of what was chosen, or `close`.
pub fn run() {
    unsafe {
        let _ = OleInitialize(None);
        // Made with the first menu.
        let owner = OnceCell::new();
        let owner = || *owner.get_or_init(|| CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap_or_default());
        let mut msg = MSG::default();
        // There has to be a list of messages before anybody can write to it.
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        let me = GetCurrentThreadId();
        let (tx, rx) = std::sync::mpsc::channel::<Option<String>>();
        thread("lines", move || {
            for l in std::io::stdin().lines().map_while(|l| l.ok()) {
                let _ = tx.send(Some(l));
                let _ = PostThreadMessageW(me, LINE, WPARAM(0), LPARAM(0));
            }
            let _ = tx.send(None);
            let _ = PostThreadMessageW(me, LINE, WPARAM(0), LPARAM(0));
        });
        // What comes with the usual kinds of files is loaded once and stays. The first time after a start of Windows this can
        // take seconds, so it gives way to everything else, and to whoever asks meanwhile.
        let _ = SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
        let win = std::env::var("SystemRoot").unwrap_or_default();
        let mut usual = vec![
            "space\t".to_string(),
            format!("things\t{win}\\Web\\Wallpaper\\Windows\\img0.jpg"),
            format!("things\t{win}"),
            format!("things\t{win}\\win.ini"),
            format!("things\t{win}\\notepad.exe"),
        ];
        let mut wait = SetTimer(None, 0, 300, None);
        let mut open: Option<Open> = None;
        let mut done: Option<Instant> = None;
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if !msg.hwnd.is_invalid() || msg.message != LINE {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            // Asked every time: a window that asks something swallows messages to the thread.
            while let Ok(l) = rx.try_recv() {
                match l.as_deref() {
                    None if done.is_none() => return,
                    None | Some("close") => {
                        if done.is_none() {
                            open = None;
                        }
                    }
                    Some(l) => match l.parse::<usize>() {
                        Ok(n) if n > 0 && done.is_none() => {
                            let Some(o) = &open else { return };
                            let c = CMINVOKECOMMANDINFO {
                                cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
                                hwnd: owner(),
                                lpVerb: PCSTR((n - 1) as *const u8),
                                nShow: SW_SHOWNORMAL.0,
                                ..Default::default()
                            };
                            let _ = o.menu.InvokeCommand(&c);
                            done = Some(Instant::now());
                            SetTimer(None, 0, 500, None);
                        }
                        Ok(_) => {}
                        Err(_) => {
                            let _ = SetPriorityClass(GetCurrentProcess(), NORMAL_PRIORITY_CLASS);
                            let (o, pages) = collect(l, owner()).unwrap_or_default();
                            open = o;
                            let mut out = std::io::stdout();
                            // Without a page it means that there is none.
                            if out.write_all(extras::write(&pages).as_bytes()).and_then(|_| out.flush()).is_err() {
                                return;
                            }
                        }
                    },
                }
            }
            if wait != 0 && open.is_none() && done.is_none() && nobody_looks() {
                if let Some(l) = usual.pop() {
                    let _ = collect(&l, owner());
                }
                if usual.is_empty() {
                    let _ = KillTimer(None, wait);
                    wait = 0;
                }
            }
            // Some of them open a window right here, or go on working for a while.
            if done.is_some_and(|t| t.elapsed() > Duration::from_secs(4)) && !busy() {
                let _ = OleFlushClipboard();
                return;
            }
        }
    }
}
struct Open {
    menu: IContextMenu,
    top: HMENU,
}
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyMenu(self.top);
        }
    }
}
fn collect(line: &str, owner: HWND) -> Result<(Option<Open>, Vec<Page>)> {
    unsafe {
        let menu = menu(line, owner)?;
        let o = Open { menu, top: CreatePopupMenu()? };
        o.menu.QueryContextMenu(o.top, 0, 1, 0x7fff, CMF_NORMAL).ok()?;
        let mut pages = vec![Page::default()];
        fill(&o.menu, o.top, 0, &mut pages);
        Ok((Some(o), pages))
    }
}
/// Does this process still show a window?
fn busy() -> bool {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == GetCurrentProcessId() && IsWindowVisible(h).as_bool() {
                *(l.0 as *mut bool) = true;
                return false.into();
            }
        }
        true.into()
    }
    let mut any = false;
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut any as *mut bool as isize));
    }
    any
}
fn menu(line: &str, owner: HWND) -> Result<IContextMenu> {
    let mut f = line.split('\t');
    let kind = f.next().unwrap_or("");
    unsafe {
        if kind == "space" {
            let dir = f.next().unwrap_or("");
            let folder: IShellFolder =
                if dir.is_empty() { SHGetDesktopFolder()? } else { SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(dir), None::<&IBindCtx>)?.BindToHandler(None, &BHID_SFObject)? };
            return folder.CreateViewObject(owner);
        }
        let ids = f.filter_map(|p| {
            let mut out = std::ptr::null_mut();
            SHParseDisplayName(&HSTRING::from(p), None::<&IBindCtx>, &mut out, 0, None).ok().filter(|_| !out.is_null()).map(|_| out as *const _)
        });
        menu_for(ids.collect())
    }
}
/// Everything in a menu, and in the ones it leads to.
fn fill(m: &IContextMenu, menu: HMENU, page: usize, pages: &mut Vec<Page>) {
    unsafe {
        let mut rows = vec![];
        for n in 0..GetMenuItemCount(Some(menu)).max(0) as u32 {
            let mut text = [0u16; 260];
            let mut i = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_STRING | MIIM_ID | MIIM_SUBMENU | MIIM_FTYPE | MIIM_STATE | MIIM_BITMAP,
                dwTypeData: PWSTR(text.as_mut_ptr()),
                cch: text.len() as u32 - 1,
                ..Default::default()
            };
            if GetMenuItemInfoW(menu, n, true, &mut i).is_err() {
                continue;
            }
            if i.fType.contains(MFT_SEPARATOR) {
                rows.push(None);
                continue;
            }
            let name = extras::name(&crate::util::text(&text));
            if name.is_empty() || i.fState.0 & MFS_DISABLED.0 != 0 {
                continue;
            }
            let mut row = Row { name, id: i.wID, checked: i.fState.0 & MFS_CHECKED.0 != 0, ..Default::default() };
            // Small numbers stand for the signs of a title bar.
            if i.hbmpItem.0 as isize > 11 {
                row.icon = from_hbitmap(i.hbmpItem).filter(|p| p.w <= 64 && p.h <= 64).map(|p| (p.w, p.h, clear(p.bgra)));
            }
            if !i.hSubMenu.is_invalid() {
                // Many are empty until somebody is about to look.
                let (w, l) = (WPARAM(i.hSubMenu.0 as usize), LPARAM(n as isize));
                if let Ok(three) = m.cast::<IContextMenu3>() {
                    let _ = three.HandleMenuMsg2(WM_INITMENUPOPUP, w, l, None);
                } else if let Ok(two) = m.cast::<IContextMenu2>() {
                    let _ = two.HandleMenuMsg(WM_INITMENUPOPUP, w, l);
                }
                let next = pages.len();
                if next > 60 {
                    continue;
                }
                pages.push(Page { title: row.name.clone(), parent: page as u16, rows: vec![] });
                fill(m, i.hSubMenu, next, pages);
                if pages[next].rows.is_empty() {
                    // Nothing came of it, nor of what is below it.
                    pages.truncate(next);
                    continue;
                }
                row.page = Some(next as u16);
            } else if page == 0 && i.wID > 0 {
                let mut verb = [0u16; 128];
                let known = m.GetCommandString(i.wID as usize - 1, GCS_VERBW, None, PSTR(verb.as_mut_ptr() as _), verb.len() as u32 - 1).is_ok();
                if known && HAVE.contains(&crate::util::text(&verb).to_lowercase().as_str()) {
                    continue;
                }
            }
            rows.push(Some(row));
        }
        extras::tidy(&mut rows);
        pages[page].rows = rows;
    }
}
/// Old pictures say nothing about how clear they are, which would make them invisible.
fn clear(mut b: Vec<u8>) -> Vec<u8> {
    if b.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
        b.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shows what this PC has. Not for every run: it loads what other programs have installed.
    #[test]
    #[ignore]
    fn there_is_a_menu() {
        let win = std::env::var("SystemRoot").unwrap();
        for line in [format!("things\t{win}\\notepad.exe"), format!("things\t{}\\", &win[..2]), "space\t".into(), format!("space\t{win}"), "things\t::{645FF040-5081-101B-9F08-00AA002F954E}".into()] {
            let t = Instant::now();
            unsafe {
                let _ = OleInitialize(None);
                let (_open, pages) = collect(&line, HWND::default()).unwrap();
                assert_eq!(extras::read(&extras::write(&pages)).as_ref(), Some(&pages));
                println!("{line} after {:?}", t.elapsed());
                for (n, p) in pages.iter().enumerate() {
                    println!(
                        "  {n} {} < {}: {:?}",
                        p.title,
                        p.parent,
                        p.rows.iter().map(|r| r.as_ref().map_or("--".into(), |r| format!("{}{}", r.name, if r.icon.is_some() { " *" } else { "" }))).collect::<Vec<_>>()
                    );
                }
            }
        }
    }
}
