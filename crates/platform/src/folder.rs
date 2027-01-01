//! Looking into folders: what is in them, the places everybody has, small pictures of files, and noticing changes.
use crate::image::{self, Pixels};
use crate::util::{reg_u32, take, to_local};
use smooth_core::ask::{Ask, Subject};
use smooth_core::date::Date;
use smooth_core::files::{self, By, Entry, View, Way};
use smooth_core::sieve::{self, Kin, Reach, Sieve};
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
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, IBindCtx, IPersistFile, CLSCTX_ALL, STGM_READ};
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemServices::{SFGAO_FOLDER, SFGAO_STREAM};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects, INFINITE};
use windows::Win32::UI::Controls::{IImageList, ILD_TRANSPARENT};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::DestroyIcon;

const EXPLORER: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
/// What File Explorer is set to. It is one setting for everything in Windows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Habits {
    pub hidden: bool,
    /// Hidden files that are a part of Windows, if the other hidden ones are shown.
    pub system: bool,
    /// Files keep the end of their names.
    pub endings: bool,
    /// Boxes to tick.
    pub boxes: bool,
    /// Less room between the rows.
    pub compact: bool,
}
impl Habits {
    pub fn shows(&self, e: &Entry) -> bool {
        !e.hidden || self.hidden && (self.system || !e.system)
    }
}
pub fn habits() -> Habits {
    let is = |name: &str, n: u32| reg_u32(HKEY_CURRENT_USER, EXPLORER, name) == Some(n);
    Habits { hidden: is("Hidden", 1), system: is("ShowSuperHidden", 1), endings: is("HideFileExt", 0), boxes: is("AutoCheckSelect", 1), compact: is("UseCompactMode", 1) }
}
/// Nothing but File Explorer itself looks at this one, whenever it opens a window.
pub fn set_compact(on: bool) {
    let _ = crate::util::reg_set_u32(HKEY_CURRENT_USER, EXPLORER, "UseCompactMode", on as u32);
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
    let local = |t: std::io::Result<std::time::SystemTime>| t.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| to_local(d.as_secs() as i64));
    let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
    Some(Entry {
        special: if folder { is(FILE_ATTRIBUTE_READONLY) || is(FILE_ATTRIBUTE_SYSTEM) } else { false },
        hidden: is(FILE_ATTRIBUTE_HIDDEN),
        system: is(FILE_ATTRIBUTE_HIDDEN) && is(FILE_ATTRIBUTE_SYSTEM),
        created: local(m.created()),
        accessed: local(m.accessed()),
        folder,
        size: if folder { 0 } else { m.file_size() },
        modified: local(m.modified()),
        path: path.to_string_lossy().into_owned(),
        name,
        ..Default::default()
    })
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
    pub gallery: String,
}
pub use files::BIN;

/// What Windows has written down about how a folder is shown, if somebody has been there with its own file manager.
fn kept_way(path: &str) -> Option<Way> {
    use windows::Win32::System::Com::StructuredStorage::IPropertyBag;
    use windows::Win32::System::Com::{IStream, STREAM_SEEK_SET};
    use windows::Win32::System::Variant::{VARIANT, VT_UNKNOWN};
    // Everything, documents, downloads, pictures, music and films: each kind of folder has its own page.
    const KINDS: [&str; 6] = [
        "885A186E-A440-4ADA-812B-DB871B942259",
        "5C4F28B5-F869-4E84-8E60-F11DB97C5CC7",
        "7D49D726-3C21-4F05-99AA-FDC2C9474656",
        "B3690E58-E961-423B-B687-386EBFD83239",
        "94D6DDCC-4A68-4175-A374-BD584A510B78",
        "5FA96407-7E77-483C-AC93-691D05850DE8",
    ];
    unsafe {
        let mut id = std::ptr::null_mut();
        SHParseDisplayName(&HSTRING::from(path), None, &mut id, 0, None).ok()?;
        let found = KINDS.iter().find_map(|kind| {
            let bag: IPropertyBag = SHGetViewStatePropertyBag(Some(id), &HSTRING::from(format!("Shell\\{{{kind}}}")), SHGVSPB_PERUSER | SHGVSPB_PERFOLDER).ok()?;
            let read = |name: PCWSTR| {
                let mut v = VARIANT::default();
                bag.Read(name, &mut v, None).ok().map(|_| v)
            };
            let number = |name| read(name).and_then(|v| u32::try_from(&v).ok());
            let view = match number(w!("LogicalViewMode"))? {
                2 => View::Tiles,
                3 => match number(w!("IconSize")).unwrap_or(96) {
                    0..32 => View::Small,
                    32..72 => View::Medium,
                    72..176 => View::Large,
                    _ => View::Largest,
                },
                4 => View::List,
                5 => View::Content,
                _ => View::Details,
            };
            let order = read(w!("Sort")).filter(|v| v.vt() == VT_UNKNOWN).and_then(|v| {
                let s: IStream = v.Anonymous.Anonymous.Anonymous.punkVal.as_ref()?.cast().ok()?;
                s.Seek(0, STREAM_SEEK_SET, None).ok()?;
                let (mut b, mut n) = ([0u8; 44], 0);
                s.Read(b.as_mut_ptr().cast(), b.len() as u32, Some(&mut n)).ok().ok()?;
                files::order_kept(&b[..n as usize])
            });
            let (by, down) = order.unwrap_or((By::Name, false));
            let group = number(w!("GroupView")).filter(|on| *on != 0).and_then(|_| files::by_number(number(w!("GroupByKey:PID"))?));
            Some(Way { view, by, down, group })
        });
        CoTaskMemFree(Some(id.cast()));
        found
    }
}
/// How Windows shows a folder nobody has changed here: as it was left there, and otherwise as such a folder comes.
pub fn way(path: &str) -> Way {
    // Another computer that does not answer would hold everything up.
    let near = path.starts_with("::") || !path.starts_with(r"\\") && unsafe { GetDriveTypeW(&HSTRING::from(path.chars().take(3).collect::<String>())) } != 4;
    let is = |id: &GUID| unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.is_ok_and(|p| files::same(&take(p), path));
    near.then(|| kept_way(path)).flatten().unwrap_or_else(|| {
        if is(&FOLDERID_Downloads) {
            Way::DOWNLOADS
        } else if is(&FOLDERID_Pictures) || is(&FOLDERID_Videos) {
            Way::PICTURES
        } else {
            Way::PLAIN
        }
    })
}

pub fn places() -> Places {
    let folder = |id: &GUID| unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok().map(take).filter(|p| !p.is_empty() && std::path::Path::new(p).is_dir());
    let named = |p: String| (p.clone(), title(&p));
    let ids = [FOLDERID_Desktop, FOLDERID_Downloads, FOLDERID_Documents, FOLDERID_Pictures, FOLDERID_Music, FOLDERID_Videos];
    let mut known: Vec<(String, String)> = ids.iter().filter_map(folder).map(named).collect();
    let cloud = std::env::var("OneDrive").ok().filter(|p| std::path::Path::new(p).is_dir());
    known.extend(cloud.map(named));
    let pins: Vec<_> = crate::places::pins().into_iter().map(named).collect();
    let home = if pins.is_empty() { known.clone() } else { pins };
    // Windows 10 has no such page.
    let gallery = Some(title(files::GALLERY)).filter(|t| !t.starts_with(':')).unwrap_or_else(|| smooth_core::i18n::tr("Gallery").into());
    Places { gallery, home, known, disks: disks().into_iter().map(named).collect(), bin: title(BIN), home_name: title(files::HOME), pc: title(files::PC), net: title(files::NET) }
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
/// A folder on another computer that has a letter here.
pub fn mapped(path: &str) -> bool {
    path.len() == 3 && unsafe { GetDriveTypeW(&HSTRING::from(path)) } == 4
}
/// Where the gallery begins.
pub fn pictures() -> String {
    unsafe { SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None) }.map(take).unwrap_or_else(|_| profile())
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
/// Whether the region writes the month before the day.
pub fn month_first() -> bool {
    let s = short_date(Date::new(2026, 11, 22));
    s.find("11").zip(s.find("22")).is_some_and(|(m, d)| m < d)
}
/// Where Windows keeps searches.
pub fn searches() -> String {
    unsafe { SHGetKnownFolderPath(&FOLDERID_SavedSearches, KF_FLAG_CREATE, None) }.map(take).unwrap_or_else(|_| files::join(&profile(), "Searches"))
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
/// What Windows calls a place, such as `SSD (C:)`.
pub fn called(path: &str) -> Option<String> {
    unsafe { item(path).ok()?.GetDisplayName(SIGDN_NORMALDISPLAY).ok().map(take) }
}
/// Where something in the Recycle Bin was before.
pub(crate) fn was_in(i: &IShellItem) -> Option<String> {
    unsafe { i.cast::<IShellItem2>().ok()?.GetString(&displaced(2)).ok().map(take) }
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
        let p = image::from_shell(b);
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

/// What to look for, and where.
#[derive(Clone, Debug, Default)]
pub struct Quest {
    pub dirs: Vec<String>,
    pub query: String,
    /// The same if there is more to it than words.
    pub ask: Option<Ask>,
    pub sieve: Sieve,
    /// Which day it is, and with which one a week begins.
    pub today: Date,
    pub first: usize,
    pub habits: Habits,
}
impl Quest {
    /// `real`: it can be opened, and is not only named in an archive.
    fn wants(&self, e: &Entry, real: bool) -> bool {
        let Some(ask) = &self.ask else {
            return files::matches(&e.name, &self.query) || real && self.sieve.contents && !e.folder && crate::inner::says(&e.path, &self.query);
        };
        // Whatever took long is asked for once.
        let known = std::cell::RefCell::new(vec![]);
        let text = std::cell::OnceCell::new();
        let fact = |by| {
            if !real || e.folder {
                return None;
            }
            if let Some(k) = known.borrow().iter().find(|k: &&(By, Option<(String, i64)>)| k.0 == by) {
                return k.1.clone();
            }
            let f = crate::inner::look(&e.path, &[by]).facts.into_iter().next().map(|f| (f.1, f.2));
            known.borrow_mut().push((by, f.clone()));
            f
        };
        let read = || text.get_or_init(|| if real { crate::inner::text(&e.path).map(std::rc::Rc::from) } else { None }).clone();
        ask.passes(&Subject { e, contents: self.sieve.contents, fact: &fact, text: &read })
    }
}
/// Look for names in a folder and everything below it, the nearest first. Reports a few at a time; ends as soon as `turn` is no
/// longer the number it was started with.
pub fn search(q: &Quest, turn: &Arc<AtomicU64>, mut found: impl FnMut(Vec<Entry>, bool)) {
    const MOST: usize = 5000;
    let mine = turn.load(SeqCst);
    let over = || turn.load(SeqCst) != mine;
    let mut left = std::collections::VecDeque::from(q.dirs.clone());
    let (mut some, mut n, mut last) = (vec![], 0, Instant::now());
    while let Some(d) = left.pop_front() {
        let Ok(all) = std::fs::read_dir(&d) else { continue };
        for f in all.flatten() {
            if over() {
                return;
            }
            let Some(e) = entry(&f).filter(|e| q.habits.shows(e)) else { continue };
            // A link may lead back to where it is.
            let link = f.metadata().is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0);
            if e.folder && !link && q.sieve.reach != Reach::Here {
                left.push_back(e.path.clone());
            }
            if q.sieve.packed && !e.folder && files::packed(&e.ext()) {
                let mut inside = vec![];
                packed_in(&e.path, q, &over, &mut inside);
                n += inside.len();
                some.extend(inside);
            }
            // Reading a file takes longest, so it comes last.
            if q.sieve.passes(&e, q.today, q.first) && q.wants(&e, true) {
                some.push(e);
                n += 1;
            }
            if n >= MOST {
                return found(some, true);
            }
            if !some.is_empty() && last.elapsed() > Duration::from_millis(250) {
                found(std::mem::take(&mut some), false);
                last = Instant::now();
            }
        }
    }
    found(some, true);
}
fn packed_in(dir: &str, q: &Quest, over: &impl Fn() -> bool, v: &mut Vec<Entry>) {
    for mut e in crate::places::inside(dir).unwrap_or_default() {
        if over() || v.len() > 500 {
            return;
        }
        if e.folder {
            packed_in(&e.path, q, over, v);
        }
        if e.kind.is_empty() {
            e.kind = kind(&e.ext(), e.folder);
        }
        if q.sieve.passes(&e, q.today, q.first) && q.wants(&e, false) {
            v.push(e);
        }
    }
}
/// All pictures and films in these folders and below. `only`: just one of the two.
pub fn gallery(dirs: &[String], only: Option<Kin>, habits: Habits, over: impl Fn() -> bool) -> Vec<Entry> {
    const MOST: usize = 50_000;
    let mut left: Vec<String> = dirs.to_vec();
    let (mut v, mut seen) = (vec![], std::collections::HashSet::new());
    while let Some(d) = left.pop() {
        // One of the folders may be in another one.
        if !seen.insert(d.trim_end_matches('\\').to_lowercase()) {
            continue;
        }
        let Ok(all) = std::fs::read_dir(&d) else { continue };
        for f in all.flatten() {
            if over() || v.len() >= MOST {
                return v;
            }
            let Some(e) = entry(&f).filter(|e| habits.shows(e)) else { continue };
            if e.folder {
                if f.metadata().is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0 || m.file_attributes() & CLOUD != 0) {
                    left.push(e.path);
                }
                continue;
            }
            let ext = e.ext();
            let is = sieve::kin(&ext).filter(|k| matches!(k, Kin::Picture | Kin::Video) && !matches!(ext.as_str(), "svg" | "psd"));
            if is.is_some() && only.is_none_or(|o| is == Some(o)) {
                v.push(e);
            }
        }
    }
    v
}
/// Folders of OneDrive look like links, but lead nowhere else.
const CLOUD: u32 = 0x0010_0000 | 0x0008_0000 | 0x0040_0000;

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
/// `deep`: also in the folders below.
pub fn watch(dir: &str, deep: bool, changed: impl Fn() + Send + 'static) -> Option<Watch> {
    let stop = unsafe { CreateEventW(None, true, false, None) }.ok()?;
    let (dir, handle) = (dir.to_string(), stop.0 as isize);
    crate::util::thread("folder", move || unsafe {
        let stop = HANDLE(handle as _);
        let what = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_ATTRIBUTES;
        if let Ok(news) = FindFirstChangeNotificationW(&HSTRING::from(dir), deep, what) {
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
    /// For looking at it: `cargo test -p smooth-platform how_folders_are_left -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn how_folders_are_left() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        for (path, name) in places().known {
            println!("{name}: {:?} {:?}", kept_way(&path), way(&path));
        }
    }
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
    fn who_sees_hidden_files() {
        let e = |hidden, system| Entry { hidden, system, ..Default::default() };
        let h = |hidden, system| Habits { hidden, system, ..Default::default() };
        assert!(h(false, true).shows(&e(false, false)) && !h(false, true).shows(&e(true, false)));
        assert!(h(true, false).shows(&e(true, false)) && !h(true, false).shows(&e(true, true)) && h(true, true).shows(&e(true, true)));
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
        let look = |query: &str, sieve: Sieve| {
            let (mut got, turn) = (vec![], Arc::new(AtomicU64::new(1)));
            let q = Quest { dirs: vec![d.clone()], query: query.into(), sieve, today: Date::of(crate::util::local_now()), ..Default::default() };
            search(&q, &turn, |v, _| got.extend(v.into_iter().map(|e| e.name)));
            got.sort();
            got
        };
        let any = Sieve::default();
        assert_eq!(look("PHOTO", any), ["Photo 1.txt", "Photos", "photo 2.txt"]);
        assert_eq!(look("photo", Sieve { reach: Reach::Here, ..any }), ["Photo 1.txt"]);
        assert_eq!(look("", Sieve { kin: Some(Kin::Folder), ..any }), ["Holiday", "Photos"]);
        assert_eq!(look("234", any).len(), 0);
        assert_eq!(look("234", Sieve { contents: true, ..any }).len(), 4);
        std::fs::write(dir.join("Holiday/a.jpg"), "").unwrap();
        std::fs::write(dir.join("Holiday/b.mp4"), "").unwrap();
        // The same folder twice shows everything once.
        let g = |only| gallery(&[d.clone(), format!("{d}\\Holiday")], only, Habits::default(), || false).len();
        assert_eq!((g(None), g(Some(Kin::Video))), (2, 1));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(list(&d).is_err());
    }
    /// Whatever I save must mean the same to Windows as to me.
    #[test]
    #[ignore = "asks the search of Windows, which is not on every PC"]
    fn windows_opens_our_searches() {
        use smooth_core::{ask, saved};
        let d = std::env::temp_dir().join(format!("clearpane-saved-{}", std::process::id()));
        std::fs::create_dir_all(d.join("in/below")).unwrap();
        for (n, size) in [("Beach one.jpg", 90_000), ("Beach two.jpg", 10), ("Lake.png", 2_000_000), ("Notes beach.txt", 500), ("below/Song.mp3", 40_000), ("below/Lake old.txt", 7)] {
            std::fs::write(d.join("in").join(n), vec![b' '; size]).unwrap();
        }
        let dir = std::fs::canonicalize(d.join("in")).unwrap().to_string_lossy().trim_start_matches(r"\\?\").to_string();
        let clock = ask::Clock { today: Date::of(crate::util::local_now()), first: 0, month_first: true };
        let turn = Arc::new(AtomicU64::new(1));
        for q in [
            "size:>1KB",
            "size:<=500",
            "ext:jpg",
            "NOT ext:jpg",
            "ext:png OR ext:mp3",
            "kind:picture size:<1KB",
            "date:today",
            "date:<today",
            "date:yesterday..today",
            "name:~<lake",
            "name:~>jpg",
            "name:=lake.png",
            "\"beach\"",
            "size:10..600",
        ] {
            let asked = ask::parse(q, clock).unwrap();
            let at = d.join("a.search-ms");
            std::fs::write(&at, saved::write(&Default::default(), std::slice::from_ref(&asked), std::slice::from_ref(&dir), &crate::util::to_utc)).unwrap();
            let mut ours = vec![];
            search(&Quest { dirs: vec![dir.clone()], query: q.into(), ask: Some(asked), today: clock.today, first: 0, ..Default::default() }, &turn, |v, _| ours.extend(v.into_iter().map(|e| e.name)));
            let path = at.to_string_lossy().into_owned();
            let (tell, told) = std::sync::mpsc::channel();
            crate::fileop::alone(move || {
                let all = || -> Result<Vec<String>> {
                    let list: IEnumShellItems = unsafe { item(&path)?.BindToHandler(None, &BHID_EnumItems)? };
                    let mut v = vec![];
                    loop {
                        let mut one = [None];
                        let _ = unsafe { list.Next(&mut one, None) };
                        let Some(i) = one[0].take() else { return Ok(v) };
                        v.push(unsafe { take(i.GetDisplayName(SIGDN_PARENTRELATIVEPARSING)?) });
                    }
                };
                let _ = tell.send(all().map(|v| v.iter().map(|p| files::last(p).to_string()).collect::<Vec<_>>()));
            });
            let mut theirs = told.recv().unwrap().unwrap_or_else(|e| panic!("{q}: {e}"));
            ours.sort();
            theirs.sort();
            println!("{q}: {ours:?}");
            assert_eq!(ours, theirs, "{q}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
