//! Looking into folders: what is in them, the places everybody has, small pictures of files, and noticing changes.
use crate::image::{self, Pixels};
use crate::util::{reg_u32, take, to_local};
use smooth_core::files::{self, Entry};
use std::os::windows::fs::MetadataExt;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::{GetDateFormatEx, DATE_SHORTDATE};
use windows::Win32::Graphics::Gdi::DeleteObject;
use windows::Win32::Storage::EnhancedStorage::PKEY_Size;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::{CoCreateInstance, IBindCtx, IPersistFile, CLSCTX_ALL, STGM_READ};
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemServices::{SFGAO_FOLDER, SFGAO_STREAM};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects, INFINITE};
use windows::Win32::UI::Controls::{IImageList, ILD_TRANSPARENT};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::DestroyIcon;

const EXPLORER: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
/// What File Explorer is set to: whether hidden files are shown, and the endings of names.
pub fn habits() -> (bool, bool) {
    (reg_u32(HKEY_CURRENT_USER, EXPLORER, "Hidden") == Some(1), reg_u32(HKEY_CURRENT_USER, EXPLORER, "HideFileExt") == Some(0))
}

/// Does Windows know what files with this ending are? Only then it hides the ending.
fn known(ext: &str) -> bool {
    thread_local!(static KNOWN: std::cell::RefCell<std::collections::HashMap<String, bool>> = Default::default());
    KNOWN.with_borrow_mut(|k| {
        *k.entry(ext.into()).or_insert_with(|| unsafe {
            let mut key = HKEY::default();
            let is = RegOpenKeyExW(HKEY_CLASSES_ROOT, &HSTRING::from(format!(".{ext}")), None, KEY_READ, &mut key).is_ok();
            if is {
                let _ = RegCloseKey(key);
            }
            is
        })
    })
}
/// What Windows calls files with an ending, such as `Text Document`. The file itself is not touched.
pub fn kind(ext: &str, folder: bool) -> String {
    thread_local!(static KINDS: std::cell::RefCell<std::collections::HashMap<String, String>> = Default::default());
    let key = if folder { "\\" } else { ext };
    KINDS.with_borrow_mut(|k| {
        k.entry(key.into())
            .or_insert_with(|| {
                let mut i = SHFILEINFOW::default();
                let what = if folder { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
                let name = if folder { "x".into() } else { format!("x.{ext}") };
                unsafe { SHGetFileInfoW(&HSTRING::from(name), what, Some(&mut i), size_of::<SHFILEINFOW>() as u32, SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES) };
                crate::util::text(&i.szTypeName)
            })
            .clone()
    })
}
/// Give everything the name it has on screen. `endings`: files keep the end of their names.
pub fn dress(v: &mut [Entry], endings: bool) {
    for e in v {
        let ext = e.ext();
        if e.kind.is_empty() {
            e.kind = kind(&ext, e.folder);
        }
        if e.folder {
            // Its own folders have names in the language of Windows.
            if e.special {
                e.shown = title(&e.path);
            }
        } else if matches!(ext.as_str(), "lnk" | "url") || !endings && !ext.is_empty() && known(&ext) {
            e.shown = e.name[..e.name.len() - ext.len().min(e.name.len()) - 1].into();
        }
    }
}

/// Everything in a folder, in no order.
pub fn list(dir: &str) -> std::io::Result<Vec<Entry>> {
    let mut v = vec![];
    let all = match std::fs::read_dir(dir) {
        // A computer with shares, or the inside of an archive.
        Err(e) => return if crate::places::by_shell(dir) { crate::places::inside(dir).map_err(|e| std::io::Error::other(e.message())) } else { Err(e) },
        Ok(all) => all,
    };
    for e in all.flatten() {
        if let Some(e) = entry(&e) {
            v.push(e);
        }
    }
    Ok(v)
}
fn entry(e: &std::fs::DirEntry) -> Option<Entry> {
    // This comes with the list; nothing is opened for it.
    made_of(&e.path(), &e.metadata().ok()?)
}
/// One file, by its path.
pub fn one(path: &str) -> Option<Entry> {
    let p = std::path::Path::new(path);
    made_of(p, &std::fs::metadata(p).ok()?)
}
fn made_of(path: &std::path::Path, m: &std::fs::Metadata) -> Option<Entry> {
    let a = m.file_attributes();
    let is = |f: FILE_FLAGS_AND_ATTRIBUTES| a & f.0 != 0;
    let folder = is(FILE_ATTRIBUTE_DIRECTORY);
    let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
    Some(Entry {
        special: if folder { is(FILE_ATTRIBUTE_READONLY) || is(FILE_ATTRIBUTE_SYSTEM) } else { false },
        // What is both hidden and part of the system is nobody's business.
        hidden: is(FILE_ATTRIBUTE_HIDDEN),
        folder,
        size: if folder { 0 } else { m.file_size() },
        modified: m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| to_local(d.as_secs() as i64)),
        path: path.to_string_lossy().into_owned(),
        name,
        ..Default::default()
    })
    .filter(|e| !(e.hidden && is(FILE_ATTRIBUTE_SYSTEM)))
}

pub(crate) fn item(path: &str) -> Result<IShellItem> {
    // Somebody whose Videos are a whole disk gets that folder for the disk, unless it is asked for as one.
    if path.len() == 3 && path.ends_with(":\\") {
        let disk = HSTRING::from(format!("{}\\{path}", files::PC));
        if let Ok(i) = unsafe { SHCreateItemFromParsingName(&disk, None::<&IBindCtx>) } {
            return Ok(i);
        }
    }
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(path.replace('/', "\\")), None::<&IBindCtx>) }
}
/// What Windows calls a folder in the language of its user.
pub fn title(path: &str) -> String {
    unsafe { item(path).and_then(|i| i.GetDisplayName(SIGDN_NORMALDISPLAY)) }.map(take).unwrap_or_else(|_| files::last(path).into())
}

/// The places at the side: path and name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    /// What is pinned, in the order it has in Windows.
    pub home: Vec<(String, String)>,
    /// Folders with names of their own, pinned or not.
    pub known: Vec<(String, String)>,
    pub disks: Vec<(String, String)>,
    pub bin: String,
    pub home_name: String,
    pub pc: String,
    pub net: String,
}
pub use files::BIN;

pub fn places() -> Places {
    let folder = |id: &GUID| unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok().map(take).filter(|p| !p.is_empty() && std::path::Path::new(p).is_dir());
    let named = |p: String| (p.clone(), title(&p));
    let ids = [FOLDERID_Desktop, FOLDERID_Downloads, FOLDERID_Documents, FOLDERID_Pictures, FOLDERID_Music, FOLDERID_Videos];
    let mut known: Vec<(String, String)> = ids.iter().filter_map(folder).map(named).collect();
    let cloud = std::env::var("OneDrive").ok().filter(|p| std::path::Path::new(p).is_dir());
    known.extend(cloud.map(named));
    let pins: Vec<_> = crate::places::pins().into_iter().map(named).collect();
    let home = if pins.is_empty() { known.clone() } else { pins };
    Places { home, known, disks: disks().into_iter().map(named).collect(), bin: title(BIN), home_name: title(files::HOME), pc: title(files::PC), net: title(files::NET) }
}
/// Disks with something in them. A drive that is empty or out of reach is left out.
pub(crate) fn disks() -> Vec<String> {
    let bits = unsafe { GetLogicalDrives() };
    let all = (0..26u8).filter(|n| bits >> n & 1 == 1).map(|n| format!("{}:\\", (b'A' + n) as char));
    all.filter(|d| {
        // Asking a network drive that does not answer takes half a minute.
        let kind = unsafe { GetDriveTypeW(&HSTRING::from(d.as_str())) };
        kind == 4 || kind > 1 && unsafe { GetVolumeInformationW(&HSTRING::from(d.as_str()), None, None, None, None, None) }.is_ok()
    })
    .collect()
}
/// Can it be taken out? A stick, a card, a disc.
pub fn removable(path: &str) -> bool {
    path.len() <= 3 && matches!(unsafe { GetDriveTypeW(&HSTRING::from(path)) }, 2 | 5)
}
/// A day as the region writes it, such as `12/24/2026`.
pub fn short_date(d: smooth_core::date::Date) -> String {
    let t = SYSTEMTIME { wYear: d.y as u16, wMonth: d.m as u16, wDay: d.d as u16, ..Default::default() };
    let mut b = [0u16; 40];
    unsafe { GetDateFormatEx(None, DATE_SHORTDATE, Some(&t), None, Some(&mut b), None) };
    crate::util::text(&b)
}
pub fn profile() -> String {
    std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".into())
}

/// Known to Windows by these numbers, but not to the bindings.
const fn displaced(pid: u32) -> PROPERTYKEY {
    PROPERTYKEY { fmtid: GUID::from_u128(0x9B174B33_40FF_11D2_A27E_00C04FC30871), pid }
}
/// What is in the Recycle Bin. `path` is where it is kept now.
pub fn bin() -> Result<Vec<Entry>> {
    let mut v = vec![];
    each_in_bin(|i, path| unsafe {
        let two: IShellItem2 = i.cast()?;
        let kind = i.GetAttributes(SFGAO_FOLDER | SFGAO_STREAM).unwrap_or_default();
        let when = two.GetFileTime(&displaced(3)).map_or(0, |t| (((t.dwHighDateTime as i64) << 32 | t.dwLowDateTime as i64) - 116_444_736_000_000_000) / 10_000_000);
        // Here the name is the whole path from before.
        let name = i.GetDisplayName(SIGDN_NORMALDISPLAY).map(take)?;
        v.push(Entry {
            name: files::last(&name).into(),
            path,
            // An archive says it is both.
            folder: kind.contains(SFGAO_FOLDER) && !kind.contains(SFGAO_STREAM),
            size: two.GetUInt64(&PKEY_Size).unwrap_or(0),
            modified: to_local(when),
            from: two.GetString(&displaced(2)).map(take).unwrap_or_default(),
            ..Default::default()
        });
        Ok(())
    })?;
    Ok(v)
}
pub(crate) fn each_in_bin(mut f: impl FnMut(&IShellItem, String) -> Result<()>) -> Result<()> {
    unsafe {
        let dir: IShellItem = SHGetKnownFolderItem(&FOLDERID_RecycleBinFolder, KF_FLAG_DEFAULT, None)?;
        let all: IEnumShellItems = dir.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let (mut one, mut n) = ([None], 0);
            if all.Next(&mut one, Some(&mut n)).is_err() || n == 0 {
                return Ok(());
            }
            let Some(i) = one[0].take() else { return Ok(()) };
            if let Ok(p) = i.GetDisplayName(SIGDN_FILESYSPATH) {
                let _ = f(&i, take(p));
            }
        }
    }
}

/// The picture in a file, if it has one: a photo, a frame of a film, a page.
pub fn thumbnail(path: &str, px: i32) -> Option<Pixels> {
    let mut p = picture(path, px, SIIGBF_THUMBNAILONLY)?;
    // Some come without saying that they are opaque.
    let quads = p.bgra.as_chunks_mut::<4>().0;
    if quads.iter().all(|q| q[3] == 0) {
        quads.iter_mut().for_each(|q| q[3] = 255);
    }
    Some(p)
}
pub fn icon(path: &str, px: i32) -> Option<Pixels> {
    if files::parent(path).is_some_and(|p| crate::places::archive(&p)) {
        return by_kind(path).map(image::trim);
    }
    picture(path, px, SIIGBF_ICONONLY).map(image::trim)
}
/// The icon of its kind. What is in an archive has no other.
fn by_kind(path: &str) -> Option<Pixels> {
    unsafe {
        let folder = item(path).and_then(|i| i.GetAttributes(SFGAO_FOLDER)).is_ok_and(|a| a.contains(SFGAO_FOLDER)) && !files::packed(&path.rsplit('.').next().unwrap_or("").to_lowercase());
        let what = if folder { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
        let mut i = SHFILEINFOW::default();
        SHGetFileInfoW(&HSTRING::from(files::last(path)), what, Some(&mut i), size_of::<SHFILEINFOW>() as u32, SHGFI_SYSICONINDEX | SHGFI_USEFILEATTRIBUTES);
        let all: IImageList = SHGetImageList(SHIL_JUMBO as i32).ok()?;
        let h = all.GetIcon(i.iIcon, ILD_TRANSPARENT.0).ok()?;
        let p = image::from_hicon(h);
        let _ = DestroyIcon(h);
        p
    }
}
fn picture(path: &str, px: i32, how: SIIGBF) -> Option<Pixels> {
    unsafe {
        let f: IShellItemImageFactory = item(path).ok()?.cast().ok()?;
        let b = f.GetImage(SIZE { cx: px, cy: px }, how).ok()?;
        let p = image::from_hbitmap(b);
        let _ = DeleteObject(b.into());
        p
    }
}

/// Where a shortcut leads, if that is a folder.
pub fn shortcut_folder(path: &str) -> Option<String> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_ALL).ok()?;
        l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(path), STGM_READ).ok()?;
        let mut b = [0u16; 1024];
        l.GetPath(&mut b, std::ptr::null_mut(), 0).ok()?;
        Some(crate::util::text(&b)).filter(|p| !p.is_empty() && std::path::Path::new(p).is_dir())
    }
}

/// Look for names in a folder and everything below it, the nearest first. Reports a few at a time; ends as soon as `turn` is no
/// longer the number it was started with.
pub fn search(dirs: &[String], query: &str, hidden: bool, turn: &Arc<AtomicU64>, mut found: impl FnMut(Vec<Entry>, bool)) {
    const MOST: usize = 2000;
    let mine = turn.load(SeqCst);
    let mut left = std::collections::VecDeque::from(dirs.to_vec());
    let (mut some, mut n, mut last) = (vec![], 0, Instant::now());
    while let Some(d) = left.pop_front() {
        let Ok(all) = std::fs::read_dir(&d) else { continue };
        for f in all.flatten() {
            if turn.load(SeqCst) != mine {
                return;
            }
            let Some(e) = entry(&f).filter(|e| hidden || !e.hidden) else { continue };
            // A link may lead back to where it is.
            let link = f.metadata().is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0);
            if e.folder && !link {
                left.push_back(e.path.clone());
            }
            if files::matches(&e.name, query) {
                some.push(e);
                n += 1;
            }
            if n >= MOST {
                return found(some, true);
            }
        }
        if !some.is_empty() && last.elapsed() > Duration::from_millis(250) {
            found(std::mem::take(&mut some), false);
            last = Instant::now();
        }
    }
    found(some, true);
}

/// Tells when something in a folder changes, until it is dropped.
pub struct Watch(isize);
impl Drop for Watch {
    fn drop(&mut self) {
        // The thread closes it.
        unsafe {
            let _ = SetEvent(HANDLE(self.0 as _));
        }
    }
}
pub fn watch(dir: &str, changed: impl Fn() + Send + 'static) -> Option<Watch> {
    let stop = unsafe { CreateEventW(None, true, false, None) }.ok()?;
    let (dir, handle) = (dir.to_string(), stop.0 as isize);
    crate::util::thread("folder", move || unsafe {
        let stop = HANDLE(handle as _);
        let what = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_ATTRIBUTES;
        if let Ok(news) = FindFirstChangeNotificationW(&HSTRING::from(dir), false, what) {
            while WaitForMultipleObjects(&[news, stop], false, INFINITE) == WAIT_OBJECT_0 {
                changed();
                // A long copy would tell of every piece.
                std::thread::sleep(Duration::from_millis(200));
                if FindNextChangeNotification(news).is_err() {
                    break;
                }
            }
            let _ = FindCloseChangeNotification(news);
        }
        let _ = CloseHandle(stop);
    });
    Some(Watch(handle))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_disk_is_called_what_windows_calls_it() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        for d in disks() {
            let (name, letter) = (title(&d), &d[..2]);
            assert!(name.len() > 3 && name.contains(letter), "{name}");
            assert_eq!(unsafe { item(&d).unwrap().GetDisplayName(SIGDN_FILESYSPATH) }.map(take).unwrap(), d);
        }
    }
    #[test]
    fn a_folder_and_what_is_below_it() {
        let dir = std::env::temp_dir().join(format!("clearpane-list-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Holiday/Photos")).unwrap();
        for f in ["Photo 1.txt", "Holiday/photo 2.txt", "Holiday/Photos/x.txt", "other.txt"] {
            std::fs::write(dir.join(f), "12345").unwrap();
        }
        let d = dir.to_string_lossy().into_owned();
        let mut v = list(&d).unwrap();
        files::sort(&mut v, files::By::Name, false);
        assert_eq!(v.iter().map(|e| (e.name.as_str(), e.folder, e.size)).collect::<Vec<_>>(), [("Holiday", true, 0), ("other.txt", false, 5), ("Photo 1.txt", false, 5)]);
        assert!((v[1].modified - crate::util::local_now()).abs() < 60);
        let (mut got, turn) = (vec![], Arc::new(AtomicU64::new(1)));
        search(std::slice::from_ref(&d), "PHOTO", false, &turn, |v, _| got.extend(v.into_iter().map(|e| e.name)));
        got.sort();
        assert_eq!(got, ["Photo 1.txt", "Photos", "photo 2.txt"]);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(list(&d).is_err());
    }
}
