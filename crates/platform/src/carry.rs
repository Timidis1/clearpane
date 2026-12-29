//! Copying, moving and deleting with questions and progress of our own. The work itself stays with Windows: it is told to keep
//! quiet, and everything it would have asked is asked before it begins, or once it has come back with what did not work.
use crate::fileop::{Done, Job};
use crate::folder::item;
use crate::util::{self, hwnd, take};
use smooth_core::files;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::RestartManager::*;
use windows::Win32::System::SystemServices::{SFGAO_FOLDER, SFGAO_STREAM};
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Who shows it. Without one, Windows does.
pub struct Host {
    pub wanted: fn() -> bool,
    /// Called at once, however short the job may be.
    pub open: fn(Arc<Task>),
}
pub static HOST: OnceLock<Host> = OnceLock::new();
pub(crate) fn wanted() -> bool {
    HOST.get().is_some_and(|h| (h.wanted)())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Copy,
    Move,
    /// To the Recycle Bin.
    Delete,
    Destroy,
    Restore,
    Unzip,
    /// So short that only its questions matter.
    Small,
}

/// One of two that want the same name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Side {
    pub path: String,
    pub folder: bool,
    pub size: u64,
    /// Local seconds; 0 if nobody knows.
    pub modified: i64,
}
impl Side {
    /// Drives do not agree on what a second is.
    fn like(&self, o: &Side) -> bool {
        !self.folder && !o.folder && self.size == o.size && self.modified != 0 && (self.modified - o.modified).abs() <= 2
    }
}

/// Why something is deleted for good.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why {
    Wanted,
    /// It would have gone to the Recycle Bin, but there is none for this drive.
    NoBin,
    TooBig,
    /// Everything in the Recycle Bin.
    All,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Trouble {
    /// A program has it open, perhaps this one.
    Open(Option<String>),
    /// An administrator may.
    Admin,
    Denied,
    /// The name, or the way to it.
    Long,
    /// For the drive it goes to.
    Big,
    Gone,
    /// A folder into itself.
    Inside,
    Same,
    /// The drive or the network.
    Away,
    Protected,
    /// Where it goes there is no room for everything that belongs to it. `true`: for its encryption.
    Bare(bool),
    Other(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// `left`: how many are still to be asked about, with this one. `alike`: how many of them are the same file.
    Taken {
        new: Side,
        old: Side,
        left: usize,
        alike: usize,
        rename: bool,
    },
    /// `size` is missing if it would take long to find out.
    Gone {
        first: String,
        count: usize,
        size: Option<u64>,
        why: Why,
    },
    ToBin {
        first: String,
        count: usize,
    },
    /// The ending of a name changes, to what is in this one.
    Ending {
        path: String,
        name: String,
    },
    Trouble {
        path: String,
        what: Trouble,
        left: usize,
    },
    /// Of the drive, how much is missing and how much is free.
    Full {
        drive: String,
        need: u64,
        free: u64,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Cancel,
    Skip,
    /// Folders are merged.
    Replace,
    Both,
    /// Go on, or once more.
    Yes,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Answer {
    pub what: Choice,
    /// For all of the kind.
    pub all: bool,
    /// Leave out the ones that are the same.
    pub alike: bool,
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub kind: Kind,
    pub count: u64,
    pub from: String,
    pub to: String,
    pub file: String,
    pub points: (u64, u64),
    pub size: (u64, u64),
    pub items: (u64, u64),
    pub paused: bool,
    pub stopped: bool,
    pub over: bool,
    pub ask: Option<Ask>,
    /// How many questions there have been.
    pub asked: u64,
    pub answer: Option<Answer>,
}
/// What the one who works and the one who shows it know of each other.
pub struct Task {
    pub owner: isize,
    state: Mutex<State>,
}
impl Task {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn state(&self) -> State {
        self.lock().clone()
    }
    pub fn pause(&self, on: bool) {
        self.lock().paused = on;
    }
    /// Also what happens if nothing can be shown.
    pub fn stop(&self) {
        self.lock().stopped = true;
    }
    pub fn answer(&self, a: Answer) {
        let mut s = self.lock();
        if s.ask.is_some() {
            s.answer = Some(a);
        }
    }
    fn ask(&self, q: Ask) -> Answer {
        {
            let mut s = self.lock();
            (s.ask, s.answer) = (Some(q), None);
            s.asked += 1;
        }
        loop {
            {
                let mut s = self.lock();
                let a = s.answer.take().or(s.stopped.then_some(Answer { what: Choice::Cancel, all: true, alike: false }));
                if let Some(a) = a {
                    s.ask = None;
                    return a;
                }
            }
            rest();
        }
    }
}

/// Wait a little. The thread may have windows, and others may want something of what it holds.
fn rest() {
    unsafe {
        MsgWaitForMultipleObjectsEx(None, 40, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum How {
    Copy,
    Move,
    Rename,
    Delete,
    NewFolder,
}
#[derive(Clone)]
struct Step {
    how: How,
    from: String,
    /// The thing itself. For a new folder, the one it goes into.
    item: IShellItem,
    dir: String,
    name: String,
}
impl Step {
    fn to(&self) -> String {
        files::join(&self.dir, &self.name)
    }
}

/// What is told while Windows works.
struct Watch {
    task: Arc<Task>,
    made: RefCell<Vec<(String, String)>>,
    bad: RefCell<Vec<(Step, HRESULT)>>,
    /// Stop everything because of this.
    halt: Cell<Option<HRESULT>>,
    /// Bytes that are free where it goes, if that matters.
    room: Cell<Option<u64>>,
    need: Cell<u64>,
    /// Done in passes before this one, and still to do after it.
    before: Cell<(u64, u64)>,
    after: Cell<(u64, u64)>,
    /// The only thing there is to do, for what cannot be told from what is reported.
    only: RefCell<Option<Step>>,
}

fn name_of(i: Option<&IShellItem>, how: SIGDN) -> Option<String> {
    unsafe { i?.GetDisplayName(how).ok().map(take) }
}
fn path_of(i: Option<&IShellItem>) -> String {
    name_of(i, SIGDN_FILESYSPATH).or_else(|| name_of(i, SIGDN_DESKTOPABSOLUTEPARSING)).unwrap_or_default()
}
const STOPS: [HRESULT; 8] = [
    COPYENGINE_E_DISK_FULL,
    COPYENGINE_E_DISK_FULL_CLEAN,
    COPYENGINE_E_REMOVABLE_FULL,
    COPYENGINE_E_NET_DISCONNECT_DEST,
    COPYENGINE_E_NET_DISCONNECT_SRC,
    COPYENGINE_E_CANT_REACH_SOURCE,
    HRESULT(0x80070070u32 as i32),
    HRESULT(0x80070015u32 as i32),
];
fn full_drive(r: HRESULT) -> bool {
    matches!(r, COPYENGINE_E_DISK_FULL | COPYENGINE_E_DISK_FULL_CLEAN | COPYENGINE_E_REMOVABLE_FULL) || r.0 as u32 == 0x80070070
}
fn cancelled(r: HRESULT) -> bool {
    matches!(r, COPYENGINE_E_USER_CANCELLED | COPYENGINE_E_CANCELLED) || r == ERROR_CANCELLED.to_hresult() || r.0 as u32 == 0x80004004
}

#[implement(IFileOperationProgressSink)]
struct Sink(Rc<Watch>);
impl Sink {
    fn note(&self, how: How, i: Option<&IShellItem>, dir: Option<&IShellItem>, name: &PCWSTR, r: HRESULT, new: Option<&IShellItem>) -> Result<()> {
        let from = path_of(i);
        if r.is_ok() {
            // A name that says it was left out is not one of success.
            if r != COPYENGINE_S_USER_IGNORED {
                self.0.made.borrow_mut().push((if how == How::NewFolder { String::new() } else { from }, name_of(new, SIGDN_FILESYSPATH).unwrap_or_default()));
            }
            return Ok(());
        }
        if cancelled(r) {
            return Ok(());
        }
        if STOPS.contains(&r) {
            self.0.halt.set(Some(r));
            return Ok(());
        }
        let step = self.0.only.borrow().clone().or_else(|| {
            let item = i?.clone();
            let name = if name.is_null() { String::new() } else { unsafe { name.to_string() }.unwrap_or_default() };
            let name = if name.is_empty() { files::last(&from).to_string() } else { name };
            Some(Step { how, from: from.clone(), item, dir: path_of(dir), name })
        });
        if let Some(s) = step {
            let mut bad = self.0.bad.borrow_mut();
            // A folder goes wrong along with what is in it. What is in it says more.
            if !bad.iter().any(|b| files::within(&b.0.from, &s.from)) {
                bad.push((s, r));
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
    fn PostRenameItem(&self, _: u32, i: Ref<IShellItem>, name: &PCWSTR, r: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.note(How::Rename, i.as_ref(), None, name, r, new.as_ref())
    }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostMoveItem(&self, _: u32, i: Ref<IShellItem>, dir: Ref<IShellItem>, name: &PCWSTR, r: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.note(How::Move, i.as_ref(), dir.as_ref(), name, r, new.as_ref())
    }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostCopyItem(&self, _: u32, i: Ref<IShellItem>, dir: Ref<IShellItem>, name: &PCWSTR, r: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.note(How::Copy, i.as_ref(), dir.as_ref(), name, r, new.as_ref())
    }
    fn PreDeleteItem(&self, _: u32, _: Ref<IShellItem>) -> Result<()> {
        Ok(())
    }
    fn PostDeleteItem(&self, _: u32, i: Ref<IShellItem>, r: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.note(How::Delete, i.as_ref(), None, &PCWSTR::null(), r, new.as_ref())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostNewItem(&self, _: u32, dir: Ref<IShellItem>, name: &PCWSTR, _: &PCWSTR, _: u32, r: HRESULT, new: Ref<IShellItem>) -> Result<()> {
        self.note(How::NewFolder, dir.as_ref(), dir.as_ref(), name, r, new.as_ref())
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

/// Stands where Windows would have its own window with the progress.
#[implement(IOperationsProgressDialog)]
struct Board(Rc<Watch>);
#[allow(non_snake_case)]
impl IOperationsProgressDialog_Impl for Board_Impl {
    fn StartProgressDialog(&self, _: HWND, _: u32) -> Result<()> {
        Ok(())
    }
    fn StopProgressDialog(&self) -> Result<()> {
        Ok(())
    }
    fn SetOperation(&self, _: SPACTION) -> Result<()> {
        Ok(())
    }
    fn SetMode(&self, _: u32) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, p: u64, pt: u64, s: u64, st: u64, i: u64, it: u64) -> Result<()> {
        let w = &self.0;
        if w.room.get().is_some_and(|r| st > r) {
            w.need.set(st);
            w.halt.set(Some(COPYENGINE_E_DISK_FULL));
        }
        let ((bs, bi), (as_, ai)) = (w.before.get(), w.after.get());
        let mut t = w.task.lock();
        t.points = (p, pt);
        // Several passes are one job to whoever looks at it.
        t.size = (bs + s, bs + st + as_);
        t.items = (bi + i, bi + it + ai);
        // Windows itself would only stop once the file is through, and that may be a big one.
        while t.paused && !t.stopped {
            drop(t);
            rest();
            t = w.task.lock();
        }
        Ok(())
    }
    fn UpdateLocations(&self, _: Ref<IShellItem>, _: Ref<IShellItem>, i: Ref<IShellItem>) -> Result<()> {
        if let Some(n) = name_of(i.as_ref(), SIGDN_NORMALDISPLAY) {
            // In the Recycle Bin that is the whole path.
            self.0.task.lock().file = files::last(&n).into();
        }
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
    fn GetMilliseconds(&self, a: *mut u64, b: *mut u64) -> Result<()> {
        unsafe {
            for p in [a, b] {
                if !p.is_null() {
                    *p = 0;
                }
            }
        }
        Ok(())
    }
    fn GetOperationStatus(&self) -> Result<PDOPSTATUS> {
        let s = self.0.task.lock();
        Ok(if s.stopped || self.0.halt.get().is_some() {
            PDOPS_CANCELLED
        } else if s.paused {
            PDOPS_PAUSED
        } else {
            PDOPS_RUNNING
        })
    }
}

/// `true` in a folder that Windows would call one. Archives are files here.
fn side(path: &str, i: Option<&IShellItem>) -> Side {
    if let Ok(m) = std::fs::symlink_metadata(path) {
        let when = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| util::to_local(d.as_secs() as i64));
        // A link to a folder goes as what it is, not with what is behind it.
        return Side { path: path.into(), folder: m.is_dir(), size: if m.is_dir() { 0 } else { m.len() }, modified: when };
    }
    // In an archive or on a phone.
    let Some(i) = i else { return Side { path: path.into(), ..Default::default() } };
    unsafe {
        let a = i.GetAttributes(SFGAO_FOLDER | SFGAO_STREAM).unwrap_or_default();
        let two = i.cast::<IShellItem2>().ok();
        let when = two.as_ref().and_then(|t| t.GetFileTime(&windows::Win32::Storage::EnhancedStorage::PKEY_DateModified).ok());
        Side {
            path: path.into(),
            folder: a.contains(SFGAO_FOLDER) && !a.contains(SFGAO_STREAM),
            size: two.and_then(|t| t.GetUInt64(&windows::Win32::Storage::EnhancedStorage::PKEY_Size).ok()).unwrap_or(0),
            modified: when.map_or(0, |t| util::to_local((((t.dwHighDateTime as i64) << 32 | t.dwLowDateTime as i64) - 116_444_736_000_000_000) / 10_000_000)),
        }
    }
}
/// What is in a folder, with the way to each.
fn kids(path: &str, i: &IShellItem) -> Result<Vec<(String, IShellItem)>> {
    if let Ok(d) = std::fs::read_dir(path) {
        return d.map(|e| e.map_err(Error::from).and_then(|e| Ok((e.path().to_string_lossy().into_owned(), item(&e.path().to_string_lossy())?)))).collect();
    }
    let all = crate::places::children(i)?;
    Ok(all.into_iter().filter_map(|i| Some((unsafe { i.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING) }.ok().map(take)?, i))).collect())
}
/// `photo (2).jpg` next to `photo.jpg`.
fn other_name(name: &str, folder: bool, taken: impl Fn(&str) -> bool) -> String {
    let n = files::stem(name, folder);
    let cut = name.char_indices().nth(n).map_or(name.len(), |c| c.0);
    let (stem, end) = name.split_at(cut);
    (2..).map(|n| format!("{stem} ({n}){end}")).find(|n| !taken(n)).unwrap_or_default()
}
fn exists(p: &str) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}
fn volume(path: &str) -> String {
    let mut b = [0u16; 512];
    let _ = unsafe { GetVolumePathNameW(&HSTRING::from(path), &mut b) };
    util::text(&b)
}
#[cfg(test)]
thread_local! {
    /// What is free from one look to the next, for trying out a drive that is full.
    static ROOM: RefCell<Vec<u64>> = const { RefCell::new(vec![]) };
}
fn free(dir: &str) -> Option<u64> {
    #[cfg(test)]
    if let Some(n) = ROOM.with_borrow_mut(|r| r.pop()) {
        return Some(n);
    }
    let mut n = 0;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(dir), Some(&mut n), None, None) }.ok().map(|_| n)
}
/// How much there is, unless that takes too long or is more than `most`.
fn weigh(paths: &[String], most: u64, time: Duration) -> (u64, bool) {
    let since = Instant::now();
    let mut sum = 0;
    let mut todo: Vec<std::path::PathBuf> = paths.iter().map(Into::into).collect();
    while let Some(p) = todo.pop() {
        if sum > most || since.elapsed() > time {
            return (sum, false);
        }
        match std::fs::symlink_metadata(&p) {
            Ok(m) if m.is_dir() => todo.extend(std::fs::read_dir(&p).into_iter().flatten().flatten().map(|e| e.path())),
            Ok(m) => sum += m.len(),
            Err(_) => {}
        }
    }
    (sum, true)
}
/// What the Recycle Bin takes on the drive of this file; `None` if it has none there.
fn bin_takes(path: &str) -> Option<u64> {
    let root = volume(path);
    // 3: fixed. Sticks, discs and the network have none.
    if root.starts_with(r"\\") || unsafe { GetDriveTypeW(&HSTRING::from(root.as_str())) } != 3 {
        return None;
    }
    let mut b = [0u16; 64];
    if unsafe { GetVolumeNameForVolumeMountPointW(&HSTRING::from(root.as_str()), &mut b) }.is_err() {
        return Some(u64::MAX);
    }
    let name = util::text(&b);
    let Some(id) = name.find('{').and_then(|a| Some(&name[a..=name.find('}')?])) else { return Some(u64::MAX) };
    let key = format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{id}");
    if util::reg_u32(HKEY_CURRENT_USER, &key, "NukeOnDelete") == Some(1) {
        return None;
    }
    Some(util::reg_u32(HKEY_CURRENT_USER, &key, "MaxCapacity").map_or(u64::MAX, |m| (m as u64) << 20))
}
/// Whether Windows is set to ask before something goes to the Recycle Bin.
fn asks_first() -> bool {
    let mut s = SHELLSTATEA::default();
    unsafe { SHGetSetSettings(Some(&mut s), SSF_NOCONFIRMRECYCLE, false) };
    s._bitfield1 & 1 << 2 == 0
}
/// The setting that merging folders is asked about.
fn asks_to_merge() -> bool {
    util::reg_u32(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "HideMergeConflicts") == Some(0)
}

/// The program that has one of these files open.
fn holder(path: &str) -> Option<Option<String>> {
    let mut all = vec![];
    let mut todo = vec![std::path::PathBuf::from(path)];
    while let Some(p) = todo.pop() {
        if all.len() >= 400 {
            break;
        }
        if p.is_dir() {
            todo.extend(std::fs::read_dir(&p).into_iter().flatten().flatten().map(|e| e.path()));
        } else {
            all.push(HSTRING::from(p.as_os_str()));
        }
    }
    if all.is_empty() {
        return None;
    }
    unsafe {
        let (mut s, mut key) = (0, [0u16; CCH_RM_SESSION_KEY as usize + 1]);
        if RmStartSession(&mut s, None, PWSTR(key.as_mut_ptr())).is_err() {
            return None;
        }
        let names: Vec<PCWSTR> = all.iter().map(|n| PCWSTR(n.as_ptr())).collect();
        let (mut need, mut n, mut why) = (0, 4u32, 0);
        let mut who = vec![RM_PROCESS_INFO::default(); 4];
        let ok = RmRegisterResources(s, Some(&names), None, None).is_ok();
        let r = RmGetList(s, &mut need, &mut n, Some(who.as_mut_ptr()), &mut why);
        let _ = RmEndSession(s);
        // With more than fit it says so, and has not filled in any.
        if !ok || need == 0 && n == 0 || !(r.is_ok() || r == ERROR_MORE_DATA) {
            return None;
        }
        let me = std::process::id();
        let one = who.iter().take(if r.is_ok() { n as usize } else { 0 }).find(|w| w.Process.dwProcessId != me);
        Some(one.map(|w| util::text(&w.strAppName)).filter(|n| !n.is_empty()))
    }
}
fn trouble(r: HRESULT, path: &str, lifted: bool) -> Trouble {
    let open = |t: Trouble| holder(path).map_or(t, Trouble::Open);
    match r {
        COPYENGINE_E_SHARING_VIOLATION_SRC | COPYENGINE_E_SHARING_VIOLATION_DEST => return open(Trouble::Open(None)),
        COPYENGINE_E_REQUIRES_ELEVATION | COPYENGINE_E_ACCESS_DENIED_SRC | COPYENGINE_E_ACCESS_DENIED_DEST | COPYENGINE_E_ACCESSDENIED_READONLY => {
            // Windows says the same if something in a folder is open.
            return open(if lifted { Trouble::Denied } else { Trouble::Admin });
        }
        COPYENGINE_E_NEWFILE_NAME_TOO_LONG | COPYENGINE_E_NEWFOLDER_NAME_TOO_LONG | COPYENGINE_E_PATH_TOO_DEEP_SRC | COPYENGINE_E_PATH_TOO_DEEP_DEST => return Trouble::Long,
        COPYENGINE_E_FILE_TOO_LARGE => return Trouble::Big,
        COPYENGINE_E_PATH_NOT_FOUND_SRC | COPYENGINE_E_PATH_NOT_FOUND_DEST => return Trouble::Gone,
        COPYENGINE_E_DEST_SUBTREE | COPYENGINE_E_DEST_SAME_TREE => return Trouble::Inside,
        COPYENGINE_E_SAME_FILE => return Trouble::Same,
        COPYENGINE_E_STREAM_LOSS | COPYENGINE_E_EA_LOSS | COPYENGINE_E_PROPERTY_LOSS | COPYENGINE_E_PROPERTIES_LOSS => return Trouble::Bare(false),
        COPYENGINE_E_ENCRYPTION_LOSS => return Trouble::Bare(true),
        COPYENGINE_E_NET_DISCONNECT_SRC | COPYENGINE_E_NET_DISCONNECT_DEST | COPYENGINE_E_CANT_REACH_SOURCE => return Trouble::Away,
        COPYENGINE_E_DEST_IS_RO_CD | COPYENGINE_E_DEST_IS_RO_DVD | COPYENGINE_E_SRC_IS_RO_CD | COPYENGINE_E_SRC_IS_RO_DVD => return Trouble::Protected,
        _ => {}
    }
    match r.0 as u32 {
        0x80070020 | 0x80070021 => open(Trouble::Open(None)),
        0x80070005 | 0x800702e4 => open(if lifted { Trouble::Denied } else { Trouble::Admin }),
        0x80070002 | 0x80070003 => Trouble::Gone,
        0x800700ce => Trouble::Long,
        0x80070013 => Trouble::Protected,
        0x80070015 | 0x80070035 | 0x80070040 => Trouble::Away,
        _ => Trouble::Other(r.message()),
    }
}

/// Somebody has thought better of it.
struct Stop;
type Go<T> = std::result::Result<T, Stop>;

/// Two that want the same name.
struct Clash {
    how: How,
    from: String,
    item: IShellItem,
    dir: String,
    name: String,
    new: Side,
    old: Side,
}
#[derive(Default)]
struct Plan {
    free: Vec<Step>,
    /// These take the place of what is there, with permission.
    over: Vec<Step>,
    clash: Vec<Clash>,
    /// Folders that went into others, and where. After a move they are empty.
    merged: Vec<(How, String, String)>,
}

struct Run {
    task: Arc<Task>,
    watch: Rc<Watch>,
    /// What was said about a name, for a second try.
    said: HashMap<String, (Choice, String)>,
    files: Option<Choice>,
    folders: Option<Choice>,
    alike: bool,
    /// Trouble of this kind is passed over from now on.
    passed: HashSet<std::mem::Discriminant<Trouble>>,
    agreed: HashSet<String>,
    /// These may lose what belongs to them.
    bare: HashSet<String>,
}

/// Is there something else to show it? Then it is done here.
pub(crate) fn run(job: &Job, owner: isize) -> Option<Done> {
    let host = HOST.get().filter(|_| wanted())?;
    let task = Arc::new(Task { owner, state: Default::default() });
    /// However it ends, the window has to know.
    struct Over(Arc<Task>);
    impl Drop for Over {
        fn drop(&mut self) {
            self.0.lock().over = true;
        }
    }
    let over = Over(task.clone());
    let watch = Rc::new(Watch {
        task: task.clone(),
        made: Default::default(),
        bad: Default::default(),
        halt: Default::default(),
        room: Default::default(),
        need: Default::default(),
        before: Default::default(),
        after: Default::default(),
        only: Default::default(),
    });
    let mut r = Run { task: task.clone(), watch, said: HashMap::new(), files: None, folders: None, alike: false, passed: HashSet::new(), agreed: HashSet::new(), bare: HashSet::new() };
    {
        let mut s = task.lock();
        s.kind = match job {
            Job::Copy(..) => Kind::Copy,
            Job::Move(..) | Job::Back(..) => Kind::Move,
            Job::Delete(_, false) => Kind::Delete,
            Job::Delete(..) | Job::Destroy(..) => Kind::Destroy,
            Job::Restore(..) => Kind::Restore,
            Job::Unzip(..) => Kind::Unzip,
            _ => Kind::Small,
        };
    }
    (host.open)(task);
    let done = r.job(job);
    drop(over);
    Some(done)
}
/// Everything in the Recycle Bin.
pub(crate) fn empty(owner: isize) -> bool {
    let mut v = vec![];
    if !wanted()
        || crate::folder::each_in_bin(|_, p| {
            v.push(p);
            Ok(())
        })
        .is_err()
    {
        return false;
    }
    v.is_empty() || run(&Job::Destroy(v), owner).is_some()
}

impl Run {
    fn job(&mut self, job: &Job) -> Done {
        let mut done = Done::default();
        // The way Windows will speak of them: it writes out short names such as `PROGRA~1`. Asked before they are gone.
        let known = |p: &str| item(p).and_then(|i| unsafe { i.GetDisplayName(SIGDN_FILESYSPATH) }).map(take).unwrap_or_else(|_| p.into());
        let mut tops: Vec<(String, String)> = vec![];
        let r = match job {
            Job::Copy(v, to) | Job::Move(v, to) => {
                tops = v.iter().map(|f| (f.clone(), files::join(to, files::last(f)))).collect();
                self.show(v, to);
                self.carry(if matches!(job, Job::Copy(..)) { How::Copy } else { How::Move }, tops.iter().map(|t| (t.0.clone(), None, t.1.clone())).collect())
            }
            Job::Back(v) => {
                tops = v.clone();
                self.show(&v.iter().map(|x| x.0.clone()).collect::<Vec<_>>(), &v.first().and_then(|x| files::parent(&x.1)).unwrap_or_default());
                self.carry(How::Move, v.iter().map(|x| (x.0.clone(), None, x.1.clone())).collect())
            }
            Job::Rename(f, name) => self.rename(f, name),
            Job::Delete(v, forever) => self.delete(v, *forever),
            Job::NewFolder(dir, name) => self.new_folder(dir, name),
            Job::NewFile(dir, ext) => self.new_file(dir, ext),
            Job::Unzip(from, to) => self.unzip(from, to),
            Job::Restore(v) => self.restore(v),
            Job::Destroy(v) => self.destroy(v),
        };
        let mut made = self.watch.made.take();
        if !tops.is_empty() {
            // Only where they went to with another name is not known yet; it also tells about everything inside of folders.
            let known: Vec<String> = tops.iter().map(|t| known(&t.0)).collect();
            made.retain(|m| tops.iter().map(|t| &t.0).chain(&known).any(|k| files::same(k, &m.0)));
        }
        let mut seen = HashSet::new();
        // The last word counts, after a second try.
        made.reverse();
        made.retain(|m| m.0.is_empty() || seen.insert(m.0.to_lowercase()));
        made.reverse();
        done.made = made;
        done.mixed = self.agreed.iter().cloned().collect();
        // Everything that went wrong was said where it happened.
        let _ = r;
        done
    }
    fn show(&self, from: &[String], to: &str) {
        let mut s = self.task.lock();
        s.count = from.len() as u64;
        s.from = from.first().and_then(|f| files::parent(f)).unwrap_or_default();
        s.to = to.into();
    }
    fn stopped(&self) -> bool {
        self.task.lock().stopped
    }
    fn oops(&mut self, path: &str, e: &Error) {
        if !cancelled(e.code()) {
            self.task.ask(Ask::Trouble { path: path.into(), what: trouble(e.code(), path, true), left: 1 });
        }
    }

    /// Everything that goes from one place to another: what, the thing itself if its path does not lead to it, and where.
    fn carry(&mut self, how: How, tops: Vec<(String, Option<IShellItem>, String)>) -> Go<()> {
        let mut again = false;
        loop {
            let mut p = Plan::default();
            for (from, it, to) in &tops {
                let Some(dir) = files::parent(to) else { continue };
                if again && !exists(from) && how == How::Move {
                    continue;
                }
                let it = match it.clone().map_or_else(|| item(from), Ok) {
                    Ok(i) => i,
                    Err(e) => {
                        if self.task.ask(Ask::Trouble { path: from.clone(), what: trouble(e.code(), from, true), left: 1 }).what == Choice::Cancel {
                            return Err(Stop);
                        }
                        continue;
                    }
                };
                // Windows would do nothing, and not say so.
                if files::within(&dir, from) && side(from, Some(&it)).folder {
                    if self.task.ask(Ask::Trouble { path: from.clone(), what: Trouble::Inside, left: 1 }).what == Choice::Cancel {
                        return Err(Stop);
                    }
                    continue;
                }
                // Places like that of a phone make what they need themselves.
                if dir.contains(":\\") && !dir.starts_with("::") && !Path::new(&dir).exists() {
                    let _ = std::fs::create_dir_all(&dir);
                }
                self.lay(how, from.clone(), it, dir, files::last(to).into(), &mut p);
            }
            self.settle(&mut p, again)?;
            match self.work(&p)? {
                true => again = true,
                false => {
                    self.tidy(&p, &tops);
                    return Ok(());
                }
            }
        }
    }
    /// Find out what is in the way of this one.
    fn lay(&mut self, how: How, from: String, it: IShellItem, dir: String, name: String, p: &mut Plan) {
        let to = files::join(&dir, &name);
        let new = side(&from, Some(&it));
        let step = |name: String| Step { how, from: from.clone(), item: it.clone(), dir: dir.clone(), name };
        if !exists(&to) {
            p.free.push(step(name));
            return;
        }
        if files::same(&from, &to) {
            if how == How::Copy {
                let planned = |n: &str| p.free.iter().any(|s| files::same(&s.to(), &files::join(&dir, n)));
                let other = other_name(&name, new.folder, |n| exists(&files::join(&dir, n)) || planned(n));
                p.free.push(step(other));
            }
            return;
        }
        let old = side(&to, None);
        let ask = self.folders.is_none() && !self.said.contains_key(&to.to_lowercase()) && asks_to_merge();
        let link = |p: &str| std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink());
        if new.folder && old.folder && !link(&from) && !ask {
            return self.merge(how, from, it, to, p);
        }
        p.clash.push(Clash { how, from, item: it, dir, name, new, old });
    }
    fn merge(&mut self, how: How, from: String, it: IShellItem, to: String, p: &mut Plan) {
        match kids(&from, &it) {
            Ok(v) => {
                self.agreed.insert(to.clone());
                for (path, i) in v {
                    let name = files::last(&path).to_string();
                    self.lay(how, path, i, to.clone(), name, p);
                }
                p.merged.push((how, from, to));
            }
            // Windows will have the same trouble, and say which.
            Err(_) => {
                let (dir, name) = (files::parent(&to).unwrap_or_default(), files::last(&to).to_string());
                p.free.push(Step { how, from, item: it, dir, name });
            }
        }
    }
    /// Ask about everything that is in the way.
    fn settle(&mut self, p: &mut Plan, again: bool) -> Go<()> {
        let mut i = 0;
        while i < p.clash.len() {
            let left = p.clash.len() - i;
            let c = &p.clash[i];
            let to = files::join(&c.dir, &c.name);
            let key = to.to_lowercase();
            let folders = c.new.folder && c.old.folder;
            let odd = c.new.folder != c.old.folder;
            let mut name = String::new();
            let choice = if let Some((c, n)) = self.said.get(&key) {
                name = n.clone();
                *c
            } else if again && c.new.like(&c.old) {
                // The first try got this far.
                if c.how == How::Move {
                    Choice::Replace
                } else {
                    Choice::Skip
                }
            } else if self.alike && c.new.like(&c.old) {
                Choice::Skip
            } else if let Some(k) = if folders { self.folders } else { self.files }.filter(|k| !odd || *k != Choice::Replace) {
                k
            } else {
                let alike = p.clash[i..].iter().filter(|c| c.new.like(&c.old)).count();
                let a = self.task.ask(Ask::Taken { new: c.new.clone(), old: c.old.clone(), left, alike, rename: false });
                if a.what == Choice::Cancel {
                    return Err(Stop);
                }
                self.alike |= a.alike;
                if a.all {
                    *if folders { &mut self.folders } else { &mut self.files } = Some(a.what);
                }
                // This one may be one of those.
                if a.alike && c.new.like(&c.old) {
                    Choice::Skip
                } else {
                    a.what
                }
            };
            let step = |name: String| Step { how: c.how, from: c.from.clone(), item: c.item.clone(), dir: c.dir.clone(), name };
            match choice {
                Choice::Replace if folders => {
                    self.said.insert(key, (Choice::Replace, String::new()));
                    let c = p.clash.remove(i);
                    // What is in it may be in the way as well, and is asked about next.
                    self.merge(c.how, c.from, c.item, to, p);
                    continue;
                }
                Choice::Replace => {
                    self.agreed.insert(to);
                    let s = step(c.name.clone());
                    p.over.push(s);
                }
                Choice::Both => {
                    // After a second try it keeps the name it was given.
                    if name.is_empty() {
                        let planned = |n: &str| p.free.iter().any(|s| files::same(&s.to(), &files::join(&c.dir, n)));
                        name = other_name(&c.name, c.new.folder, |n| exists(&files::join(&c.dir, n)) || planned(n));
                    }
                    let there = exists(&files::join(&c.dir, &name));
                    let s = step(name.clone());
                    if !there {
                        p.free.push(s);
                    }
                    self.said.insert(key, (Choice::Both, name));
                    i += 1;
                    continue;
                }
                _ => {}
            }
            self.said.insert(key, (choice, String::new()));
            i += 1;
        }
        Ok(())
    }
    /// `true`: it had to stop halfway, and is to be tried again from the start.
    fn work(&mut self, p: &Plan) -> Go<bool> {
        let known: u64 = p.over.iter().map(|s| side(&s.from, Some(&s.item)).size).sum();
        let after = (known, p.over.len() as u64);
        if let Some(s) = p.free.first().or(p.over.first()) {
            let far = matches!(s.how, How::Copy) || !volume(&s.from).eq_ignore_ascii_case(&volume(&s.dir));
            self.watch.room.set(if far { free(&s.dir) } else { None });
        }
        self.watch.before.set((0, 0));
        self.watch.after.set(after);
        self.pass(&p.free, false, false)?;
        if self.watch.halt.get().is_none() {
            let s = self.task.state();
            self.watch.before.set((s.size.1.saturating_sub(after.0), s.items.1.saturating_sub(after.1)));
            self.watch.after.set((0, 0));
            self.pass(&p.over, true, false)?;
        }
        if self.halted(p.free.first().or(p.over.first()))? {
            return Ok(true);
        }
        self.mend()?;
        self.halted(p.free.first().or(p.over.first()))
    }
    fn halted(&mut self, first: Option<&Step>) -> Go<bool> {
        let Some(r) = self.watch.halt.take() else { return Ok(false) };
        let dir = first.map(|s| s.dir.clone()).unwrap_or_default();
        let q = if full_drive(r) {
            let free = free(&dir).unwrap_or(0);
            let all = self.watch.need.take().max(self.task.lock().size.1);
            Ask::Full { drive: volume(&dir), need: all.saturating_sub(free), free }
        } else {
            Ask::Trouble { path: dir, what: Trouble::Away, left: 1 }
        };
        if self.task.ask(q).what == Choice::Yes {
            self.watch.bad.take();
            Ok(true)
        } else {
            Err(Stop)
        }
    }
    /// `over`: it may replace. `lifted`: as an administrator, which Windows asks for by itself.
    fn pass(&mut self, v: &[Step], over: bool, lifted: bool) -> Go<()> {
        if v.is_empty() {
            return Ok(());
        }
        let before = self.watch.bad.borrow().len();
        let r = self.perform(v, over, lifted);
        if self.stopped() {
            return Err(Stop);
        }
        if self.watch.halt.get().is_some() {
            return Ok(());
        }
        match r {
            // It has not said what was wrong with which.
            Err(e) if self.watch.bad.borrow().len() == before => {
                if cancelled(e.code()) {
                    return Err(Stop);
                }
                if STOPS.contains(&e.code()) {
                    self.watch.halt.set(Some(e.code()));
                } else {
                    self.watch.bad.borrow_mut().push((v[0].clone(), e.code()));
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
    fn perform(&self, v: &[Step], over: bool, lifted: bool) -> Result<()> {
        unsafe {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            let mut flags = FOF_ALLOWUNDO | FOF_NOCONFIRMMKDIR | FOFX_ADDUNDORECORD | FOF_NOERRORUI;
            let forever = self.task.lock().kind == Kind::Destroy;
            if v[0].how == How::Delete {
                // Whatever does not fit into the Recycle Bin after all is asked about by Windows itself. Nothing is lost unasked.
                flags = if forever { FOF_NOERRORUI | FOF_NOCONFIRMATION } else { flags | FOFX_RECYCLEONDELETE | FOF_WANTNUKEWARNING };
            }
            if over {
                flags |= FOF_NOCONFIRMATION;
            }
            if lifted {
                flags |= FOFX_SHOWELEVATIONPROMPT;
            }
            op.SetOperationFlags(flags)?;
            let sink: IFileOperationProgressSink = Sink(self.watch.clone()).into();
            op.Advise(&sink)?;
            let board: IOperationsProgressDialog = Board(self.watch.clone()).into();
            op.SetProgressDialog(&board)?;
            if self.task.owner != 0 {
                let _ = op.SetOwnerWindow(hwnd(self.task.owner));
            }
            let only = v.len() == 1 && matches!(v[0].how, How::Rename | How::NewFolder);
            *self.watch.only.borrow_mut() = only.then(|| v[0].clone());
            let mut dirs: HashMap<String, IShellItem> = HashMap::new();
            for s in v {
                let dir = match s.how {
                    How::Copy | How::Move if !dirs.contains_key(&s.dir) => {
                        let i = item(&s.dir)?;
                        dirs.insert(s.dir.clone(), i.clone());
                        Some(i)
                    }
                    _ => dirs.get(&s.dir).cloned(),
                };
                let name = HSTRING::from(s.name.as_str());
                match s.how {
                    How::Copy => op.CopyItem(&s.item, dir.as_ref(), &name, None)?,
                    How::Move => op.MoveItem(&s.item, dir.as_ref(), &name, None)?,
                    How::Rename => op.RenameItem(&s.item, &name, None)?,
                    How::Delete => op.DeleteItem(&s.item, None)?,
                    How::NewFolder => op.NewItem(&s.item, FILE_ATTRIBUTE_DIRECTORY.0, &name, None, None)?,
                }
            }
            op.PerformOperations()
        }
    }
    /// Say what did not work, and try again what is to be tried again.
    fn mend(&mut self) -> Go<()> {
        let mut lifted = false;
        loop {
            let bad = self.watch.bad.take();
            if bad.is_empty() {
                return Ok(());
            }
            let all: Vec<(Step, Trouble)> = bad.into_iter().map(|(s, r)| (trouble(r, &s.from, lifted), s)).map(|(t, s)| (s, t)).collect();
            let kind = std::mem::discriminant::<Trouble>;
            let mut again: Vec<(Step, bool)> = vec![];
            let mut same = HashSet::new();
            for (n, (s, t)) in all.iter().enumerate() {
                let admin = *t == Trouble::Admin;
                // It was allowed, and still did not work. Asking for the same again would never end.
                if matches!(t, Trouble::Bare(_)) && self.bare.contains(&s.to()) {
                    self.task.ask(Ask::Trouble { path: s.from.clone(), what: Trouble::Other(String::new()), left: 1 });
                    continue;
                }
                if self.passed.contains(&kind(t)) {
                    continue;
                }
                if same.contains(&kind(t)) {
                    again.push((s.clone(), admin));
                    continue;
                }
                let left = all[n..].iter().filter(|x| kind(&x.1) == kind(t)).count();
                let path = if s.how == How::NewFolder { s.to() } else { s.from.clone() };
                let a = self.task.ask(Ask::Trouble { path, what: t.clone(), left });
                match a.what {
                    Choice::Yes => {
                        again.push((s.clone(), admin));
                        if a.all {
                            same.insert(kind(t));
                        }
                    }
                    Choice::Skip => {
                        if a.all {
                            self.passed.insert(kind(t));
                        }
                    }
                    _ => return Err(Stop),
                }
            }
            lifted = again.iter().any(|a| a.1);
            for (s, _) in again.iter().filter(|a| all.iter().any(|b| b.0.from == a.0.from && matches!(b.1, Trouble::Bare(_)))) {
                self.bare.insert(s.to());
            }
            for admin in [false, true] {
                for over in [false, true] {
                    let v: Vec<Step> = again.iter().filter(|a| a.1 == admin && self.may_replace(&a.0) == over).map(|a| a.0.clone()).collect();
                    self.watch.before.set((0, 0));
                    self.watch.after.set((0, 0));
                    self.pass(&v, over, admin)?;
                }
            }
            if self.watch.halt.get().is_some() {
                return Ok(());
            }
        }
    }
    fn may_replace(&self, s: &Step) -> bool {
        self.bare.contains(&s.to()) || matches!(s.how, How::Copy | How::Move) && self.agreed.contains(&s.to()) && !Path::new(&s.to()).is_dir()
    }
    /// Folders whose contents went into others are left empty by a move.
    fn tidy(&mut self, p: &Plan, tops: &[(String, Option<IShellItem>, String)]) {
        for (how, from, to) in &p.merged {
            // From the inside out, and only what is empty: Windows takes away nothing else this way.
            let gone = *how == How::Move && std::fs::remove_dir(from).is_ok();
            if tops.iter().any(|t| files::same(&t.0, from)) && (gone || *how == How::Copy) {
                self.watch.made.borrow_mut().push((from.clone(), to.clone()));
            }
        }
    }

    fn rename(&mut self, f: &str, name: &str) -> Go<()> {
        let Ok(it) = item(f) else {
            self.oops(f, &ERROR_FILE_NOT_FOUND.to_hresult().into());
            return Ok(());
        };
        let dir = files::parent(f).unwrap_or_default();
        let to = files::join(&dir, name);
        let new = side(f, Some(&it));
        let end = |n: &str| Path::new(n).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let mut name = name.to_string();
        if !new.folder && !end(f).is_empty() && end(f) != end(&name) && self.task.ask(Ask::Ending { path: f.into(), name: name.clone() }).what != Choice::Yes {
            return Err(Stop);
        }
        if exists(&to) && !files::same(f, &to) {
            let old = side(&to, None);
            let merge = new.folder && old.folder;
            match self.task.ask(Ask::Taken { new: new.clone(), old, left: 1, alike: 0, rename: true }).what {
                Choice::Both => name = other_name(&name, new.folder, |n| exists(&files::join(&dir, n))),
                Choice::Replace if merge => {
                    self.said.insert(to.to_lowercase(), (Choice::Replace, String::new()));
                    return self.carry(How::Move, vec![(f.into(), None, to)]);
                }
                _ => return Err(Stop),
            }
        }
        self.pass(&[Step { how: How::Rename, from: f.into(), item: it, dir, name }], false, false)?;
        self.mend()
    }
    fn new_folder(&mut self, dir: &str, name: &str) -> Go<()> {
        match item(dir) {
            Ok(i) => {
                self.pass(&[Step { how: How::NewFolder, from: files::join(dir, name), item: i, dir: dir.into(), name: name.into() }], false, false)?;
                self.mend()
            }
            Err(e) => {
                self.oops(dir, &e);
                Ok(())
            }
        }
    }
    fn new_file(&mut self, dir: &str, ext: &str) -> Go<()> {
        let e = match crate::desktop::new_file(dir, ext) {
            Ok(p) => {
                self.watch.made.borrow_mut().push((String::new(), p));
                return Ok(());
            }
            Err(e) => e,
        };
        if e.code() != E_ACCESSDENIED {
            self.oops(dir, &e);
            return Ok(());
        }
        // Where only an administrator may write, it is made elsewhere and moved there with permission.
        let temp = std::env::temp_dir().join(format!("clearpane-new-{}-{}", std::process::id(), util::now()));
        let made = std::fs::create_dir_all(&temp).map_err(Error::from).and_then(|_| crate::desktop::new_file(&temp.to_string_lossy(), ext));
        let r = match made {
            Ok(p) => {
                let name = files::last(&p).to_string();
                let to = if exists(&files::join(dir, &name)) { other_name(&name, false, |n| exists(&files::join(dir, n))) } else { name };
                let r = self.carry(How::Move, vec![(p.clone(), None, files::join(dir, &to))]);
                let _ = std::fs::remove_file(&p);
                for m in self.watch.made.borrow_mut().iter_mut() {
                    m.0.clear();
                }
                r
            }
            Err(e) => {
                self.oops(dir, &e);
                Ok(())
            }
        };
        let _ = std::fs::remove_dir(&temp);
        r
    }
    /// Windows treats an archive as a folder, so copying out of it unpacks.
    fn unzip(&mut self, from: &str, to: &str) -> Go<()> {
        self.show(&[from.into()], to);
        let (Some(dir), name) = (files::parent(to), files::last(to)) else { return Ok(()) };
        self.new_folder(&dir, name)?;
        self.watch.made.take();
        if !Path::new(to).is_dir() {
            return Ok(());
        }
        let r = match item(from).and_then(|i| crate::places::children(&i)) {
            Ok(v) => {
                let tops = v
                    .into_iter()
                    .filter_map(|i| {
                        let path = unsafe { i.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING) }.ok().map(take)?;
                        let to = files::join(to, files::last(&path));
                        Some((path, Some(i), to))
                    })
                    .collect();
                self.carry(How::Copy, tops)
            }
            Err(e) => {
                self.oops(from, &e);
                Err(Stop)
            }
        };
        self.watch.made.take();
        // Only goes away if nothing has arrived.
        if r.is_err() && std::fs::remove_dir(to).is_ok() {
            return r;
        }
        self.watch.made.borrow_mut().push((String::new(), to.into()));
        r
    }

    fn delete(&mut self, v: &[String], forever: bool) -> Go<()> {
        self.show(v, "");
        let first = v.first().cloned().unwrap_or_default();
        let size = |v: &[String]| Some(weigh(v, u64::MAX, Duration::from_millis(700))).filter(|w| w.1).map(|w| w.0);
        if forever {
            self.sure(Ask::Gone { first, count: v.len(), size: size(v), why: Why::Wanted })?;
            self.task.lock().kind = Kind::Destroy;
            return self.remove(v);
        }
        if asks_first() {
            self.sure(Ask::ToBin { first, count: v.len() })?;
        }
        let mut takes: HashMap<String, Option<u64>> = HashMap::new();
        let (mut bin, mut none, mut big) = (vec![], vec![], vec![]);
        for f in v {
            let most = *takes.entry(files::parent(f).unwrap_or_default().to_lowercase()).or_insert_with(|| bin_takes(f));
            match most {
                // In an archive or on a phone.
                None => none.push(f.clone()),
                Some(u64::MAX) => bin.push(f.clone()),
                Some(m) if weigh(std::slice::from_ref(f), m, Duration::from_millis(1200)).0 > m => big.push(f.clone()),
                _ => bin.push(f.clone()),
            }
        }
        for (v, why) in [(&none, Why::NoBin), (&big, Why::TooBig)] {
            if let Some(f) = v.first() {
                self.sure(Ask::Gone { first: f.clone(), count: v.len(), size: size(v), why })?;
            }
        }
        if !bin.is_empty() {
            self.remove(&bin)?;
        }
        none.extend(big);
        if none.is_empty() {
            return Ok(());
        }
        self.task.lock().kind = Kind::Destroy;
        // These can never come back, so they are not among what can be undone.
        let kept = self.watch.made.take();
        let r = self.remove(&none);
        *self.watch.made.borrow_mut() = kept;
        r
    }
    fn sure(&self, q: Ask) -> Go<()> {
        if self.task.ask(q).what == Choice::Yes {
            Ok(())
        } else {
            Err(Stop)
        }
    }
    fn remove(&mut self, v: &[String]) -> Go<()> {
        let mut steps = vec![];
        for f in v {
            match item(f) {
                Ok(i) => steps.push(Step { how: How::Delete, from: f.clone(), item: i, dir: String::new(), name: String::new() }),
                Err(e) => self.oops(f, &e),
            }
        }
        self.pass(&steps, false, false)?;
        self.mend()
    }
    /// Out of the Recycle Bin for good.
    fn destroy(&mut self, v: &[String]) -> Go<()> {
        let wanted: HashSet<String> = v.iter().map(|p| p.to_lowercase()).collect();
        let (mut steps, mut first, mut others) = (vec![], String::new(), false);
        let mut size = 0;
        let _ = crate::folder::each_in_bin(|i, p| {
            if !wanted.contains(&p.to_lowercase()) {
                others = true;
                return Ok(());
            }
            if first.is_empty() {
                first = unsafe { i.GetDisplayName(SIGDN_NORMALDISPLAY) }.map(take).unwrap_or_default();
            }
            size += side(&p, None).size;
            steps.push(Step { how: How::Delete, from: p, item: i.clone(), dir: String::new(), name: String::new() });
            Ok(())
        });
        if steps.is_empty() {
            return Ok(());
        }
        self.task.lock().count = steps.len() as u64;
        // Folders have to be looked into.
        let weight = Some(weigh(v, u64::MAX, Duration::from_millis(700))).filter(|w| w.1).map(|w| w.0.max(size));
        let why = if others { Why::Wanted } else { Why::All };
        self.sure(Ask::Gone { first, count: steps.len(), size: weight, why })?;
        self.pass(&steps, false, false)?;
        self.mend()
    }
    fn restore(&mut self, v: &[String]) -> Go<()> {
        let wanted: HashSet<String> = v.iter().map(|p| p.to_lowercase()).collect();
        let mut tops = vec![];
        let _ = crate::folder::each_in_bin(|i, p| {
            if wanted.contains(&p.to_lowercase()) {
                let name = unsafe { i.GetDisplayName(SIGDN_NORMALDISPLAY) }.map(take)?;
                if let Some(dir) = crate::folder::was_in(i).filter(|d| !d.is_empty()) {
                    tops.push((p, Some(i.clone()), files::join(&dir, files::last(&name))));
                }
            }
            Ok(())
        });
        self.show(v, &tops.first().and_then(|t| files::parent(&t.2)).unwrap_or_default());
        let all = tops.clone();
        let r = self.carry(How::Move, tops);
        // A folder that was merged has left an entry without anything behind it.
        for (from, _, _) in all {
            let note = files::parent(&from).map(|d| files::join(&d, &files::last(&from).replacen("$R", "$I", 1)));
            if let Some(n) = note.filter(|n| *n != from && !exists(&from) && exists(n)) {
                let _ = std::fs::remove_file(n);
            }
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::mpsc::{channel, Receiver};
    type Replies = Vec<Answer>;
    thread_local! {
        static SCRIPT: RefCell<Option<Replies>> = const { RefCell::new(None) };
        static HEARD: RefCell<Option<Receiver<Ask>>> = const { RefCell::new(None) };
    }
    /// Answers in this order, then cancels.
    fn open(t: Arc<Task>) {
        let mut v = SCRIPT.take().unwrap_or_default().into_iter();
        let (tx, rx) = channel();
        HEARD.set(Some(rx));
        std::thread::spawn(move || {
            let mut seen = 0;
            while !t.state().over {
                let s = t.state();
                if let (Some(a), true) = (s.ask, s.asked > seen) {
                    seen = s.asked;
                    let _ = tx.send(a);
                    t.answer(v.next().unwrap_or(say(Choice::Cancel)));
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        });
    }
    fn say(what: Choice) -> Answer {
        Answer { what, all: false, alike: false }
    }
    fn all(what: Choice) -> Answer {
        Answer { all: true, ..say(what) }
    }
    fn go(job: Job, v: Replies) -> (Done, Vec<Ask>) {
        HOST.get_or_init(|| Host { wanted: || SCRIPT.with_borrow(|s| s.is_some()), open });
        SCRIPT.set(Some(v));
        std::thread::spawn({
            let v = SCRIPT.take();
            move || {
                let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
                SCRIPT.set(v);
                let d = run(&job, 0).expect("there is a host");
                (d, HEARD.take().into_iter().flat_map(|r| r.iter().collect::<Vec<_>>()).collect())
            }
        })
        .join()
        .unwrap()
    }
    struct Dir(PathBuf);
    impl Dir {
        fn new(name: &str) -> Dir {
            let d = std::env::temp_dir().join(format!("clearpane-carry-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&d).unwrap();
            let long = std::fs::canonicalize(&d).unwrap().to_string_lossy().into_owned();
            Dir(PathBuf::from(long.trim_start_matches(r"\\?\")))
        }
        fn p(&self, f: &str) -> String {
            self.0.join(f).to_string_lossy().into_owned()
        }
        fn put(&self, f: &str, what: &str) {
            let p = self.0.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, what).unwrap();
        }
        fn get(&self, f: &str) -> String {
            std::fs::read_to_string(self.0.join(f)).unwrap_or("-".into())
        }
        fn is(&self, f: &str) -> bool {
            self.0.join(f).exists()
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn asks_about_each_that_is_in_the_way() {
        let d = Dir::new("each");
        for f in ["a.txt", "b.txt", "c.txt", "d.txt"] {
            d.put(f, "new one");
            d.put(&format!("to\\{f}"), "old");
        }
        d.put("free.txt", "free");
        let v = ["a.txt", "b.txt", "c.txt", "d.txt", "free.txt"].map(|f| d.p(f)).to_vec();
        let (done, heard) = go(Job::Copy(v, d.p("to")), vec![say(Choice::Replace), say(Choice::Both), all(Choice::Skip)]);
        assert_eq!(heard.len(), 3, "{heard:?}");
        assert!(matches!(&heard[0], Ask::Taken { left: 4, alike: 0, rename: false, new, old } if new.size == 7 && old.size == 3), "{heard:?}");
        assert_eq!(["to\\a.txt", "to\\b.txt", "to\\b (2).txt", "to\\c.txt", "to\\d.txt", "to\\free.txt"].map(|f| d.get(f)), ["new one", "old", "new one", "old", "old", "free"]);
        assert_eq!(done.mixed, [d.p("to\\a.txt")]);
        assert_eq!(done.made.len(), 3, "{done:?}");
    }
    #[test]
    fn merges_folders_and_tidies_up() {
        let d = Dir::new("merge");
        for (f, w) in [("x\\same.txt", "new"), ("x\\in\\deep.txt", "new"), ("x\\only.txt", "new"), ("to\\x\\same.txt", "old"), ("to\\x\\in\\deep.txt", "old"), ("to\\x\\in\\kept.txt", "old")] {
            d.put(f, w);
        }
        let (done, heard) = go(Job::Move(vec![d.p("x")], d.p("to")), vec![all(Choice::Replace)]);
        assert_eq!(heard.len(), 1, "{heard:?}");
        assert_eq!(["to\\x\\same.txt", "to\\x\\in\\deep.txt", "to\\x\\in\\kept.txt", "to\\x\\only.txt"].map(|f| d.get(f)), ["new", "new", "old", "new"]);
        assert!(!d.is("x"));
        assert_eq!(done.made, [(d.p("x"), d.p("to\\x"))]);
        assert!(done.mixed.contains(&d.p("to\\x")));
    }
    #[test]
    fn leaves_out_the_ones_that_are_the_same() {
        let d = Dir::new("alike");
        for f in ["a.txt", "b.txt"] {
            d.put(f, "one");
            std::fs::create_dir_all(d.p("to")).unwrap();
            std::fs::copy(d.p(f), d.p(&format!("to\\{f}"))).unwrap();
        }
        d.put("c.txt", "newer");
        d.put("to\\c.txt", "old");
        let v = ["a.txt", "b.txt", "c.txt"].map(|f| d.p(f)).to_vec();
        let (_, heard) = go(Job::Move(v, d.p("to")), vec![Answer { what: Choice::Replace, all: true, alike: true }]);
        assert!(matches!(heard[..], [Ask::Taken { left: 3, alike: 2, .. }]), "{heard:?}");
        assert_eq!((d.get("to\\c.txt").as_str(), d.is("a.txt"), d.is("b.txt"), d.is("c.txt")), ("newer", true, true, false));
    }
    #[test]
    fn cancelling_a_question_changes_nothing() {
        let d = Dir::new("cancel");
        d.put("a.txt", "new");
        d.put("b.txt", "new");
        d.put("to\\a.txt", "old");
        let (done, _) = go(Job::Move(vec![d.p("a.txt"), d.p("b.txt")], d.p("to")), vec![]);
        assert_eq!((d.get("to\\a.txt").as_str(), d.is("a.txt"), d.is("b.txt"), done.made.len()), ("old", true, true, 0));
        let (_, heard) = go(Job::Delete(vec![d.p("a.txt")], true), vec![]);
        assert!(matches!(&heard[..], [Ask::Gone { count: 1, size: Some(3), why: Why::Wanted, .. }]), "{heard:?}");
        assert!(d.is("a.txt"));
        let (_, heard) = go(Job::Delete(vec![d.p("a.txt")], true), vec![say(Choice::Yes)]);
        assert!(!d.is("a.txt") && heard.len() == 1);
    }
    #[test]
    fn waits_for_what_is_open() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = Dir::new("open");
        d.put("a.txt", "a");
        d.put("b.txt", "b");
        d.put("dir\\in.txt", "in");
        d.put("to\\x", "");
        let hold = |f: &str| std::fs::OpenOptions::new().read(true).share_mode(0).open(d.p(f)).unwrap();
        let held = hold("a.txt");
        let (_, heard) = go(Job::Move(vec![d.p("a.txt"), d.p("b.txt")], d.p("to")), vec![say(Choice::Yes), say(Choice::Skip)]);
        assert!(heard.len() == 2 && heard.iter().all(|h| matches!(h, Ask::Trouble { what: Trouble::Open(_), left: 1, .. })), "{heard:?}");
        assert!(d.is("a.txt") && d.is("to\\b.txt"));
        drop(held);
        let held = hold("dir\\in.txt");
        let (_, heard) = go(Job::Move(vec![d.p("dir")], d.p("to")), vec![say(Choice::Skip)]);
        assert!(matches!(&heard[..], [Ask::Trouble { what: Trouble::Open(_), .. }]), "{heard:?}");
        assert_eq!(d.get("to\\dir\\in.txt"), "-");
        drop(held);
        let held = hold("a.txt");
        let (_, heard) = go(Job::Delete(vec![d.p("a.txt")], true), vec![say(Choice::Yes), say(Choice::Skip)]);
        assert!(matches!(&heard[1], Ask::Trouble { what: Trouble::Open(_), .. }), "{heard:?}");
        drop(held);
    }
    #[test]
    fn says_what_is_wrong() {
        let d = Dir::new("wrong");
        d.put("dir\\in\\a.txt", "a");
        d.put("a.txt", "a");
        let (_, heard) = go(Job::Copy(vec![d.p("nothing.txt")], d.p("dir")), vec![]);
        assert!(matches!(&heard[..], [Ask::Trouble { what: Trouble::Gone, .. }]), "{heard:?}");
        let (_, heard) = go(Job::Move(vec![d.p("dir")], d.p("dir\\in")), vec![]);
        assert!(matches!(&heard[..], [Ask::Trouble { what: Trouble::Inside, .. }]), "{heard:?}");
        if crate::wins::elevated(std::process::id()) {
            // An administrator may do the rest, and it would really happen.
            return;
        }
        let win = std::env::var("SystemRoot").unwrap();
        let (_, heard) = go(Job::Copy(vec![d.p("a.txt")], win.clone()), vec![]);
        assert!(matches!(&heard[..], [Ask::Trouble { what: Trouble::Admin, .. }]), "{heard:?}");
        let (_, heard) = go(Job::NewFolder(win, "clearpane-test".into()), vec![]);
        assert!(matches!(&heard[..], [Ask::Trouble { what: Trouble::Admin, .. }]), "{heard:?}");
    }
    #[test]
    fn a_full_drive_can_be_made_room_on() {
        let d = Dir::new("full");
        d.put("dir\\a.txt", "some text");
        d.put("b.txt", "more text");
        std::fs::create_dir_all(d.p("to")).unwrap();
        let _ = go(Job::Copy(vec![], d.p("to")), vec![]);
        let (v, to) = (vec![d.p("dir"), d.p("b.txt")], d.p("to"));
        let heard = std::thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            SCRIPT.set(Some(vec![say(Choice::Yes)]));
            // Once before it begins, and once for the question.
            ROOM.set(vec![3, 3]);
            run(&Job::Copy(v, to), 0);
            HEARD.take().unwrap().iter().collect::<Vec<_>>()
        })
        .join()
        .unwrap();
        assert!(matches!(&heard[..], [Ask::Full { free: 3, need, .. }] if *need > 0), "{heard:?}");
        assert_eq!((d.get("to\\dir\\a.txt"), d.get("to\\b.txt")), ("some text".into(), "more text".into()));
    }
    #[test]
    fn renames() {
        let d = Dir::new("rename");
        d.put("a.txt", "a");
        d.put("b.txt", "b");
        d.put("one\\x.txt", "1");
        d.put("two\\y.txt", "2");
        let (done, heard) = go(Job::Rename(d.p("a.txt"), "c.txt".into()), vec![]);
        assert_eq!((done.made, heard.len()), (vec![(d.p("a.txt"), d.p("c.txt"))], 0));
        let (_, heard) = go(Job::Rename(d.p("c.txt"), "b.txt".into()), vec![say(Choice::Both)]);
        assert!(d.is("b (2).txt") && matches!(&heard[..], [Ask::Taken { rename: true, .. }]), "{heard:?}");
        let (_, heard) = go(Job::Rename(d.p("b.txt"), "b.md".into()), vec![]);
        assert!(d.is("b.txt") && matches!(&heard[..], [Ask::Ending { .. }]), "{heard:?}");
        let (_, heard) = go(Job::Rename(d.p("b.txt"), "B.txt".into()), vec![]);
        assert!(heard.is_empty());
        go(Job::Rename(d.p("one"), "two".into()), vec![say(Choice::Replace)]);
        assert_eq!((d.get("two\\x.txt"), d.get("two\\y.txt"), d.is("one")), ("1".into(), "2".into(), false));
        let (done, _) = go(Job::Copy(vec![d.p("b (2).txt")], d.p("")), vec![]);
        assert!(done.made.len() == 1 && d.is("b (2) (2).txt"), "{done:?}");
        let (done, _) = go(Job::NewFolder(d.p("two"), "New".into()), vec![]);
        assert!(d.is("two\\New") && done.made == [(String::new(), d.p("two\\New"))], "{done:?}");
    }
    #[test]
    fn tells_how_far_it_is_and_can_be_held() {
        let d = Dir::new("held");
        std::fs::create_dir_all(d.p("to")).unwrap();
        for i in 0..3 {
            std::fs::write(d.p(&format!("{i}.bin")), vec![i as u8; 90 << 20]).unwrap();
        }
        thread_local!(static SEEN: RefCell<Option<Receiver<String>>> = const { RefCell::new(None) });
        let task = Arc::new(Mutex::new(None::<Arc<Task>>));
        let (t2, v, to) = (task.clone(), (0..3).map(|i| d.p(&format!("{i}.bin"))).collect::<Vec<_>>(), d.p("to"));
        let watch = std::thread::spawn(move || loop {
            let Some(t) = t2.lock().unwrap().clone() else {
                std::thread::sleep(Duration::from_millis(1));
                continue;
            };
            let s = t.state();
            if s.over {
                return None;
            }
            if s.size.0 > 0 && s.size.1 > 0 {
                t.pause(true);
                std::thread::sleep(Duration::from_millis(400));
                let a = t.state();
                std::thread::sleep(Duration::from_millis(500));
                let b = t.state();
                t.stop();
                return Some((a, b));
            }
            std::thread::sleep(Duration::from_millis(1));
        });
        let slot = task.clone();
        let done = std::thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let t = Arc::new(Task { owner: 0, state: Default::default() });
            *slot.lock().unwrap() = Some(t.clone());
            let watch = Rc::new(Watch {
                task: t.clone(),
                made: Default::default(),
                bad: Default::default(),
                halt: Default::default(),
                room: Default::default(),
                need: Default::default(),
                before: Default::default(),
                after: Default::default(),
                only: Default::default(),
            });
            let mut r = Run { task: t.clone(), watch, said: HashMap::new(), files: None, folders: None, alike: false, passed: HashSet::new(), agreed: HashSet::new(), bare: HashSet::new() };
            let d = r.job(&Job::Copy(v, to));
            t.lock().over = true;
            d
        })
        .join()
        .unwrap();
        let (a, b) = watch.join().unwrap().expect("it told how far it was");
        assert_eq!(a.size.0, b.size.0, "held: {a:?}");
        assert!(b.size.1 == 270 << 20 && !b.file.is_empty(), "{b:?}");
        assert!(done.made.len() < 3, "{done:?}");
    }
    /// Uses the Recycle Bin of whoever runs it, and takes its own files out again.
    #[test]
    #[ignore]
    fn the_bin_gives_back_and_forgets() {
        let d = Dir::new("bin");
        d.put("a.txt", "a");
        d.put("dir\\x.txt", "x");
        d.put("b.txt", "b");
        let (done, heard) = go(Job::Delete(["a.txt", "dir", "b.txt"].map(|f| d.p(f)).to_vec(), false), vec![say(Choice::Yes)]);
        assert!(heard.len() <= 1 && done.made.len() == 3 && !d.is("a.txt"), "{done:?} {heard:?}");
        let kept = |n: &str| done.made.iter().find(|m| m.0 == d.p(n)).unwrap().1.clone();
        let note = |n: &str| kept(n).replace("$R", "$I");
        d.put("a.txt", "in the way");
        d.put("dir\\y.txt", "y");
        let (back, heard) = go(Job::Restore(vec![kept("a.txt"), kept("dir")]), vec![say(Choice::Both)]);
        assert!(matches!(&heard[..], [Ask::Taken { .. }]), "{heard:?} {back:?}");
        assert_eq!(["a.txt", "a (2).txt", "dir\\x.txt", "dir\\y.txt"].map(|f| d.get(f)), ["in the way", "a", "x", "y"]);
        assert!(!exists(&note("a.txt")) && !exists(&kept("dir")) && !exists(&note("dir")));
        let (_, heard) = go(Job::Destroy(vec![kept("b.txt")]), vec![say(Choice::Yes)]);
        assert!(matches!(&heard[..], [Ask::Gone { count: 1, .. }]), "{heard:?}");
        assert!(!exists(&kept("b.txt")) && !exists(&note("b.txt")));
    }
}
