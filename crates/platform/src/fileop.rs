//! Changing files. All of it goes the way File Explorer goes, so there is a Recycle Bin, a window with the progress of long work,
//! and a question before anything is replaced.
use crate::util::{hwnd, take};
use smooth_core::files;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    Copy(Vec<String>, String),
    Move(Vec<String>, String),
    /// Each to a path of its own, for taking something back.
    Back(Vec<(String, String)>),
    Rename(String, String),
    /// `true`: for good. Windows asks first.
    Delete(Vec<String>, bool),
    NewFolder(String, String),
    /// Where, and the ending.
    NewFile(String, String),
    /// What is in an archive, into a new folder.
    Unzip(String, String),
    /// Out of the Recycle Bin, by the paths there.
    Restore(Vec<String>),
    /// Out of it for good. Windows asks first.
    Destroy(Vec<String>),
}

/// What has become of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Done {
    /// Where things were, and where they are now. Deleted ones are in the Recycle Bin, if anywhere.
    pub made: Vec<(String, String)>,
    /// Things of that name were there before, and may have been replaced or filled up. Undoing it would take those too.
    pub mixed: Vec<String>,
    pub error: Option<String>,
}

use crate::folder::item;
fn path(i: Ref<IShellItem>) -> Option<String> {
    unsafe { i.as_ref()?.GetDisplayName(SIGDN_FILESYSPATH).ok().map(take) }
}

fn full(path: &str) -> Option<String> {
    unsafe { item(path).ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok().map(take) }
}

type Made = Rc<RefCell<Vec<(String, String)>>>;
#[implement(IFileOperationProgressSink)]
struct Sink(Made);
impl Sink {
    fn note(&self, from: Option<String>, to: Ref<IShellItem>, r: HRESULT) -> Result<()> {
        if r.is_ok() {
            if let Some(from) = from {
                self.0.borrow_mut().push((from, path(to).unwrap_or_default()));
            }
        }
        Ok(())
    }
}
#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostRenameItem(&self, _: u32, i: Ref<IShellItem>, _: &PCWSTR, r: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.note(path(i), new, r)
    }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostMoveItem(&self, _: u32, i: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, r: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.note(path(i), new, r)
    }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostCopyItem(&self, _: u32, i: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, r: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.note(path(i), new, r)
    }
    fn PreDeleteItem(&self, _: u32, _: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn PostDeleteItem(&self, _: u32, i: Ref<IShellItem>, r: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.note(path(i), new, r)
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, r: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.note(Some(String::new()), new, r)
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}

/// On a thread of its own, in the kind of apartment the shell wants.
pub fn alone(f: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name("files".into()).spawn(move || unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        f();
        if com.is_ok() {
            CoUninitialize();
        }
    });
}
/// Does its work on a thread of its own and tells what came of it. `owner`: the window that questions belong to.
pub fn start(job: Job, owner: isize, done: impl FnOnce(Done) + Send + 'static) {
    let busy = Busy::new();
    alone(move || {
        done(carry_out(&job, owner));
        drop(busy);
    });
}
/// Jobs that are not done yet, for a program that wants to end.
static BUSY: AtomicUsize = AtomicUsize::new(0);
pub fn busy() -> bool {
    BUSY.load(SeqCst) > 0
}
/// Is more than one under way?
pub fn several() -> bool {
    BUSY.load(SeqCst) > 1
}
struct Busy;
impl Busy {
    fn new() -> Busy {
        BUSY.fetch_add(1, SeqCst);
        Busy
    }
}
impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.fetch_sub(1, SeqCst);
    }
}
/// Needs a single-threaded apartment.
pub fn carry_out(job: &Job, owner: isize) -> Done {
    let _busy = Busy::new();
    if let Some(done) = crate::carry::run(job, owner) {
        return done;
    }
    let made = Made::default();
    let goes: Vec<(String, String)> = match job {
        Job::Copy(v, to) | Job::Move(v, to) => v.iter().map(|f| (f.clone(), files::join(to, files::last(f)))).collect(),
        Job::Back(v) => v.clone(),
        _ => vec![],
    };
    // The way Windows will speak of them: it writes out short names such as `PROGRA~1`. Asked before they are gone.
    let known: Vec<String> = goes.iter().map(|g| full(&g.0).unwrap_or_else(|| g.0.clone())).collect();
    let mixed = goes.iter().filter(|(_, to)| std::path::Path::new(to).exists()).map(|g| g.1.clone()).collect();
    let r = match job {
        Job::Restore(v) => in_bin(v, s!("undelete"), owner),
        Job::Destroy(v) => in_bin(v, s!("delete"), owner),
        Job::NewFile(dir, ext) => crate::desktop::new_file(dir, ext).map(|p| made.borrow_mut().push((String::new(), p))),
        Job::Unzip(from, to) => unzip(from, to, owner).map(|_| made.borrow_mut().push((String::new(), to.clone()))),
        _ => operate(job, owner, &made),
    };
    // Whoever cancels knows it.
    let error = r.err().filter(|e| e.code() != ERROR_CANCELLED.to_hresult() && e.code() != COPYENGINE_E_USER_CANCELLED).map(|e| e.message());
    let mut made = made.take();
    if !goes.is_empty() {
        // It also tells about everything inside of folders.
        made.retain(|m| known.iter().any(|k| files::same(k, &m.0)));
    }
    Done { made, mixed, error }
}
fn operate(job: &Job, owner: isize, made: &Made) -> Result<()> {
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        let mut flags = FOF_ALLOWUNDO | FOF_NOCONFIRMMKDIR | FOFX_ADDUNDORECORD | FOFX_SHOWELEVATIONPROMPT;
        let sink: IFileOperationProgressSink = Sink(made.clone()).into();
        op.Advise(&sink)?;
        if owner != 0 {
            op.SetOwnerWindow(hwnd(owner))?;
        }
        match job {
            Job::Copy(v, to) => {
                let dir = item(to)?;
                for f in v {
                    if files::parent(f).is_some_and(|p| files::same(&p, to)) {
                        flags |= FOF_RENAMEONCOLLISION;
                    }
                    op.CopyItem(&item(f)?, &dir, None, None)?;
                }
            }
            Job::Move(v, to) => {
                let dir = item(to)?;
                for f in v {
                    op.MoveItem(&item(f)?, &dir, None, None)?;
                }
            }
            Job::Back(v) => {
                for (now, before) in v {
                    let Some(dir) = files::parent(before) else { continue };
                    op.MoveItem(&item(now)?, &item(&dir)?, &HSTRING::from(files::last(before)), None)?;
                }
            }
            Job::Rename(f, name) => op.RenameItem(&item(f)?, &HSTRING::from(name), None)?,
            Job::Delete(v, forever) => {
                if *forever {
                    flags = FOFX_SHOWELEVATIONPROMPT;
                } else {
                    flags |= FOFX_RECYCLEONDELETE | FOF_WANTNUKEWARNING;
                }
                for f in v {
                    op.DeleteItem(&item(f)?, None)?;
                }
            }
            Job::NewFolder(dir, name) => op.NewItem(&item(dir)?, FILE_ATTRIBUTE_DIRECTORY.0, &HSTRING::from(name), None, None)?,
            _ => return Ok(()),
        }
        if cfg!(test) {
            // Tests move real files, and nobody needs to see that pop up.
            flags |= FOF_SILENT;
        }
        op.SetOperationFlags(flags)?;
        op.PerformOperations()
    }
}

/// Windows treats an archive as a folder, so copying out of it unpacks.
fn unzip(from: &str, to: &str, owner: isize) -> Result<()> {
    std::fs::create_dir(to)?;
    let r = transfer(crate::places::children(&item(from)?), to, owner);
    // Only if nothing has arrived.
    if r.is_err() {
        let _ = std::fs::remove_dir(to);
    }
    r
}
fn transfer(v: Result<Vec<IShellItem>>, to: &str, owner: isize) -> Result<()> {
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        op.SetOperationFlags(FOF_NOCONFIRMMKDIR | FOFX_SHOWELEVATIONPROMPT | if cfg!(test) { FOF_SILENT } else { FILEOPERATION_FLAGS(0) })?;
        if owner != 0 {
            op.SetOwnerWindow(hwnd(owner))?;
        }
        let to = item(to)?;
        for i in v? {
            op.CopyItem(&i, &to, None, None)?;
        }
        op.PerformOperations()?;
        if op.GetAnyOperationsAborted()?.as_bool() {
            return Err(ERROR_CANCELLED.to_hresult().into());
        }
        Ok(())
    }
}

/// Something the Recycle Bin can do with what is in it, by the paths there.
fn in_bin(v: &[String], verb: PCSTR, owner: isize) -> Result<()> {
    let mut ids = vec![];
    crate::folder::each_in_bin(|i, p| {
        if v.iter().any(|x| x.eq_ignore_ascii_case(&p)) {
            ids.push(unsafe { SHGetIDListFromObject(i)? } as *const Common::ITEMIDLIST);
        }
        Ok(())
    })?;
    invoke(&menu_for(ids)?, verb, owner)
}
/// Empty the Recycle Bin. Windows asks first.
pub fn empty_bin(owner: isize) {
    let busy = Busy::new();
    alone(move || {
        if !crate::carry::empty(owner) {
            let _ = unsafe { SHEmptyRecycleBinW(Some(hwnd(owner)), None, 0) };
        }
        drop(busy);
    });
}

pub(crate) fn invoke(m: &IContextMenu, verb: PCSTR, owner: isize) -> Result<()> {
    unsafe {
        let menu = CreatePopupMenu()?;
        // The words mean nothing to it before it has made its menu.
        let r = m.QueryContextMenu(menu, 0, 1, 0x7fff, CMF_NORMAL).ok().and_then(|_| {
            let c = CMINVOKECOMMANDINFO { cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32, hwnd: hwnd(owner), lpVerb: verb, nShow: SW_SHOWNORMAL.0, ..Default::default() };
            m.InvokeCommand(&c)
        });
        let _ = DestroyMenu(menu);
        r
    }
}
/// What Windows can do with these files.
pub(crate) fn menu_of(paths: &[String]) -> Result<IContextMenu> {
    unsafe {
        let ids: Vec<_> = paths.iter().filter_map(|p| SHGetIDListFromObject(&item(p).ok()?).ok()).map(|p| p as *const Common::ITEMIDLIST).collect();
        menu_for(ids)
    }
}
pub(crate) fn menu_for(ids: Vec<*const Common::ITEMIDLIST>) -> Result<IContextMenu> {
    unsafe {
        if ids.is_empty() {
            return Err(ERROR_FILE_NOT_FOUND.to_hresult().into());
        }
        let all = SHCreateShellItemArrayFromIDLists(&ids);
        ids.iter().for_each(|p| ILFree(Some(*p)));
        all?.BindToHandler(None, &BHID_SFUIObject)
    }
}
/// For the thread of a window: what comes up needs its messages.
pub fn properties(paths: &[String], owner: isize) -> Result<()> {
    invoke(&menu_of(paths)?, s!("properties"), owner)
}
pub fn share(paths: &[String], owner: isize) -> Result<()> {
    invoke(&menu_of(paths)?, s!("Windows.ModernShare"), owner)
}
/// Open it the way a double click does, in the folder it is in.
pub fn open(path: &str, owner: isize) -> Result<()> {
    unsafe {
        let (p, dir) = (HSTRING::from(path), HSTRING::from(files::parent(path).unwrap_or_default()));
        let mut i = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            hwnd: hwnd(owner),
            lpFile: PCWSTR(p.as_ptr()),
            lpDirectory: PCWSTR(dir.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        ShellExecuteExW(&mut i)
    }
}
/// The same for what only the shell can reach, such as a phone or a file in an archive.
pub fn open_there(path: &str, owner: isize) -> Result<()> {
    invoke(&menu_of(&[path.to_string()])?, s!("open"), owner)
}
/// Windows asks whether that is allowed.
pub fn as_admin(path: &str, owner: isize) -> Result<()> {
    invoke(&menu_of(&[path.to_string()])?, s!("runas"), owner)
}
pub fn eject(path: &str, owner: isize) -> Result<()> {
    invoke(&menu_of(&[path.to_string()])?, s!("eject"), owner)
}
/// Let a program be chosen.
pub fn open_with(path: &str, owner: isize) -> Result<()> {
    unsafe {
        let p = HSTRING::from(path);
        SHOpenWithDialog(Some(hwnd(owner)), &OPENASINFO { pcszFile: PCWSTR(p.as_ptr()), pcszClass: PCWSTR::null(), oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_EXEC })
    }
}

thread_local! {
    /// The menu that is open now, for the ones that draw themselves.
    static OPEN: RefCell<Option<IContextMenu>> = const { RefCell::new(None) };
}
/// Messages of the window while `everything` is up.
pub fn menu_message(m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    if !matches!(m, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
        return None;
    }
    let c = OPEN.with_borrow(|o| o.clone())?;
    unsafe {
        if let Ok(three) = c.cast::<IContextMenu3>() {
            let mut r = LRESULT(0);
            return three.HandleMenuMsg2(m, w, l, Some(&mut r)).is_ok().then_some(r);
        }
        c.cast::<IContextMenu2>().ok()?.HandleMenuMsg(m, w, l).ok().map(|_| LRESULT(0))
    }
}
/// The menu of Windows with whatever other programs have put into it. Returns when it is closed.
pub fn everything(paths: &[String], owner: isize, x: i32, y: i32) -> Result<()> {
    unsafe {
        let m = menu_of(paths)?;
        let menu = CreatePopupMenu()?;
        let r = m.QueryContextMenu(menu, 0, 1, 0x7fff, CMF_NORMAL | CMF_EXPLORE | CMF_EXTENDEDVERBS).ok().and_then(|_| {
            OPEN.set(Some(m.clone()));
            let n = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, x, y, hwnd(owner), None).0;
            OPEN.set(None);
            if n == 0 {
                return Ok(());
            }
            let c =
                CMINVOKECOMMANDINFO { cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32, hwnd: hwnd(owner), lpVerb: PCSTR((n - 1) as usize as *const u8), nShow: SW_SHOWNORMAL.0, ..Default::default() };
            m.InvokeCommand(&c)
        });
        let _ = DestroyMenu(menu);
        r
    }
}

/// Let a folder be chosen. Blocks, so it needs a thread of its own.
/// Where to keep something new. `ext` without the dot, with what such files are called.
pub fn choose_file(owner: isize, from: &str, name: &str, ext: &str, kind: &str) -> Option<String> {
    unsafe {
        let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_ALL).ok()?;
        let (kind, mask, ext) = (HSTRING::from(kind), HSTRING::from(format!("*.{ext}")), HSTRING::from(ext));
        d.SetFileTypes(&[Common::COMDLG_FILTERSPEC { pszName: PCWSTR(kind.as_ptr()), pszSpec: PCWSTR(mask.as_ptr()) }]).ok()?;
        d.SetDefaultExtension(&ext).ok()?;
        d.SetFileName(&HSTRING::from(name)).ok()?;
        if let Ok(i) = item(from) {
            let _ = d.SetFolder(&i);
        }
        d.Show(Some(hwnd(owner))).ok()?;
        d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok().map(take)
    }
}
pub fn choose_folder(owner: isize, from: &str) -> Option<String> {
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
        d.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        if let Ok(i) = item(from) {
            let _ = d.SetFolder(&i);
        }
        d.Show(Some(hwnd(owner))).ok()?;
        d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok().map(take)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    fn there(d: &Path, all: &[&str]) -> Vec<bool> {
        all.iter().map(|f| d.join(f).exists()).collect()
    }
    fn setup(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("clearpane-{name}-{}", std::process::id()));
        std::fs::create_dir_all(d.join("to")).unwrap();
        std::fs::write(d.join("a.txt"), "a").unwrap();
        // The folder for such files may itself be given with short names.
        let long = std::fs::canonicalize(&d).unwrap().to_string_lossy().into_owned();
        long.strip_prefix(r"\\?\").map_or(d, PathBuf::from)
    }
    #[test]
    fn short_names_are_understood() {
        let d = setup("short");
        let from = std::env::var("ProgramFiles").unwrap();
        let mut b = [0u16; 512];
        let n = unsafe { windows::Win32::Storage::FileSystem::GetShortPathNameW(&HSTRING::from(from), Some(&mut b)) } as usize;
        // Where a drive has none it is the same path, and that has to work as well.
        let short = String::from_utf16_lossy(&b[..n]);
        alone(move || {
            let r = carry_out(&Job::Copy(vec![format!("{short}\\desktop.ini")], d.join("to").to_string_lossy().into_owned()), 0);
            assert_eq!((r.error, r.made.len()), (None, 1), "{short}");
            assert!(d.join("to/desktop.ini").exists());
            let _ = std::fs::remove_dir_all(&d);
        });
    }
    fn alone<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        std::thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            f()
        })
        .join()
        .unwrap()
    }
    #[test]
    fn copies_moves_and_renames() {
        let d = setup("op");
        let p = move |f: &str| d.join(f).to_string_lossy().into_owned();
        alone(move || {
            let root = PathBuf::from(p(""));
            let r = carry_out(&Job::Copy(vec![p("a.txt")], p("to")), 0);
            assert_eq!((r.error, r.made.len()), (None, 1));
            assert_eq!(there(&root, &["a.txt", "to/a.txt"]), [true, true]);
            // Next to itself it gets another name, and says which.
            let r = carry_out(&Job::Copy(vec![p("a.txt")], root.to_string_lossy().into_owned()), 0);
            assert!(r.made.len() == 1 && Path::new(&r.made[0].1).exists() && r.made[0].1 != p("a.txt"), "{r:?}");
            let r = carry_out(&Job::Rename(p("a.txt"), "b.txt".into()), 0);
            assert_eq!(r.made, [(p("a.txt"), p("b.txt"))]);
            assert_eq!(there(&root, &["a.txt", "b.txt"]), [false, true], "{r:?}");
            let r = carry_out(&Job::Move(vec![p("b.txt")], p("to")), 0);
            assert_eq!(there(&root, &["b.txt", "to/b.txt"]), [false, true], "{r:?}");
            assert_eq!(r.made.iter().map(|m| (m.0.replace('/', "\\"), m.1.replace('/', "\\"))).collect::<Vec<_>>(), [(p("b.txt"), p("to\\b.txt"))]);
            let r = carry_out(&Job::Rename(p("to\\b.txt"), "B.txt".into()), 0);
            assert_eq!(r.made, [(p("to\\b.txt"), p("to\\B.txt"))], "only the size of a letter");
            let r = carry_out(&Job::Back(vec![(p("to/b.txt"), p("a.txt"))]), 0);
            assert_eq!(there(&root, &["a.txt", "to/b.txt"]), [true, false], "{r:?}");
            let r = carry_out(&Job::NewFolder(p("to"), "New".into()), 0);
            assert!(root.join("to/New").is_dir() && r.made[0].1.ends_with("New"), "{r:?}");
            assert!(carry_out(&Job::Copy(vec![p("nothing.txt")], p("to")), 0).error.is_some());
            let _ = std::fs::remove_dir_all(&root);
        });
    }
    /// Uses the Recycle Bin of whoever runs it, and takes its own file out again.
    #[test]
    #[ignore]
    fn deleted_files_come_back() {
        let d = setup("bin");
        alone(move || {
            let f = d.join("a.txt").to_string_lossy().into_owned();
            let r = carry_out(&Job::Delete(vec![f.clone()], false), 0);
            assert!(!d.join("a.txt").exists() && r.made.len() == 1 && !r.made[0].1.is_empty(), "{r:?}");
            let kept = r.made[0].1.clone();
            let e = crate::folder::bin().unwrap().into_iter().find(|e| e.path.eq_ignore_ascii_case(&kept)).expect("it is in the bin");
            assert_eq!(e.from.to_lowercase(), d.to_string_lossy().to_lowercase());
            assert!(e.name.starts_with('a') && !e.folder && (e.modified - crate::util::local_now()).abs() < 120, "{e:?}");
            let r = carry_out(&Job::Restore(vec![kept.clone()]), 0);
            assert_eq!(std::fs::read_to_string(&f).unwrap(), "a", "{r:?}");
            assert!(!crate::folder::bin().unwrap().iter().any(|e| e.path == kept));
            let _ = std::fs::remove_dir_all(&d);
        });
    }
}
